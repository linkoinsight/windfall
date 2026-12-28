using System.IO;
using System.Text.Json.Nodes;

namespace Windfall.Native.Beside;

/// <summary>One part of a page. Those from another site run by themselves, and have to be spoken to separately.</summary>
/// <param name="Session">Which of them to speak to.</param>
/// <param name="World">Where Windfall's own script runs in it.</param>
/// <param name="X">Where it begins on the page.</param>
/// <param name="Within">The part it sits in, or null for the page itself.</param>
/// <param name="Owner">What it sits in there, as the browser numbers it.</param>
internal sealed record Part(string Session, string Frame, int World, double X, double Y, Part? Within = null, int Owner = 0, string Address = "");

/// <summary>The pages that are open in Windfall's own browser, and what is going on in them.</summary>
internal sealed class WebPages(DevTools tools)
{
    private static readonly string Script = Load();

    // There is one clipboard on a computer, and the user may have something in it. What a page wants to put there goes nowhere.
    private const string KeepOff = "for (const what of ['copy', 'cut']) addEventListener(what, e => { e.preventDefault(); e.stopImmediatePropagation(); }, true);";

    private sealed class Page(string target, string session)
    {
        public string Target => target;
        public string Session => session;
        public bool IsOpenedByAnother { get; init; }
        public bool IsLoading { get; set; }
        /// <summary>When all of the page itself had come, though pictures and parts may still be on their way.</summary>
        public long? ReadAt { get; set; }
        /// <summary>Since when another page is on its way in its place, of which nothing has come yet. Until then it is still the one before, and that can be asked nothing.</summary>
        public long? AwaySince { get; set; }
        /// <summary>What it is on its way with is something that was sent, and not only asked for. Nobody knows whether that has been taken care of before there is an answer.</summary>
        public bool IsSending { get; set; }
        /// <summary>It has a question up, and waits for the answer.</summary>
        public bool IsAsking { get; set; }
        /// <summary>When something came last, of whatever there is on the page.</summary>
        public long CameAt { get; set; }
        /// <summary>The page itself, without all that belongs to it: its number, and whether all of it has come.</summary>
        public string? Document { get; set; }
        public bool HasDocument { get; set; }
        /// <summary>All of the page itself has come, and it waits for something in it that says nothing.</summary>
        public bool IsSilent => IsLoading && ReadAt is null && HasDocument && Environment.TickCount64 - CameAt > 4000;
        /// <summary>An advertisement that never comes does not keep the page from being used.</summary>
        public bool IsToBeWaitedFor => IsLoading && !(ReadAt is { } at && Environment.TickCount64 - at > (Waiting.Count == 0 ? 2000 : 5000));
        public bool IsNew { get; set; } = true;
        public bool IsReady { get; set; }
        public string Address { get; set; } = "";
        public string Title { get; set; } = "";
        public HashSet<string> Waiting { get; } = [];
        // Parts from other sites: which frame each is, who it sits in, and in which frame there.
        public Dictionary<string, (string Frame, string Parent, string? Within)> Guests { get; } = [];
    }

    // How long a site gets for each step on the way to a page before it is given up: one that something was sent to gets as long as there is, for that is not to be sent twice.
    private const int MostAwayMs = 15_000, MostSendingMs = 40_000;
    /// <summary>How long all of it may take, whatever the site does. Some assistants give up on a tool after a minute.</summary>
    public const int MostOfAllMs = 45_000;

    private readonly Lock _gate = new();
    private readonly List<Page> _pages = [];
    private readonly Dictionary<string, (Page Page, string Parent)> _owners = [];

    /// <summary>A message from the page that has to be answered before anything else can happen there: "alert", "confirm", "prompt" or "beforeunload", and the words.</summary>
    public Action<string, string, string>? Asks { get; set; }

    /// <summary>The page wants to save a file: its number, and the name it is given.</summary>
    public Action<string, string>? Fetches { get; set; }

    /// <summary>A file has come, or not.</summary>
    public Action<string, bool>? Fetched { get; set; }


    /// <summary>A picture of the page, and when it was taken.</summary>
    public Action<string, double>? Frame { get; set; }

    /// <summary>How long to wait between pictures. Each costs the computer something, and the page is to have most of it.</summary>
    public int PaceMs { get; set; }

    private bool? _givenUp;

    /// <summary>Whether a page that was on its way never began to come and was given up, and then whether it was on its way with something that was sent. Told once.</summary>
    public bool? TakeGivenUp() { lock (_gate) { var was = _givenUp; _givenUp = null; return was; } }

    /// <summary>Another page is asked for in its place.</summary>
    public void Leave() { lock (_gate) if (_pages.Count > 0) (_pages[^1].AwaySince, _pages[^1].IsSending) = (Environment.TickCount64, false); }

    /// <summary>Nothing more is on its way.</summary>
    public void Stay() { lock (_gate) if (_pages.Count > 0) _pages[^1].AwaySince = null; }

    public bool IsAwayFor(int ms) { lock (_gate) return _pages.Count > 0 && _pages[^1] is { IsAsking: false, AwaySince: { } since } && Environment.TickCount64 - since > ms; }

    /// <summary>Gives up a page that is on its way. The one before stays, and can be used again.</summary>
    public async Task GiveUpAsync(CancellationToken ct)
    {
        int visit;
        bool wasSending;
        lock (_gate) (visit, wasSending) = (_visit, _pages.Count > 0 && _pages[^1].IsSending);
        await CallAsync("Page.stopLoading", null, ct, 5000);
        // It may have come at the last moment.
        lock (_gate) if (_visit == visit) _givenUp = wasSending;
        Stay();
    }

    /// <summary>Whether there is nothing at all in the page, or null when it does not answer.</summary>
    public async Task<bool?> IsEmptyAsync(CancellationToken ct) => await AskAsync("!document.body || document.body.childElementCount === 0 && !document.body.innerText.trim()", ct);

    private async Task<bool?> AskAsync(string what, CancellationToken ct)
    {
        try { return (await RunAsync(await MainAsync(2000, ct), what, ct, 2000)) is JsonValue value && value.TryGetValue(out bool isSo) ? isSo : null; }
        catch (DevToolsProblem) { return null; }
    }

    /// <summary>The page itself, without what sits in it.</summary>
    private async Task<Part> MainAsync(int patienceMs, CancellationToken ct)
    {
        var session = Session;
        var frame = (string)(await CallAsync("Page.getFrameTree", null, ct, patienceMs))["frameTree"]!["frame"]!["id"]!;
        var world = (int)(await CallAsync("Page.createIsolatedWorld", new() { ["frameId"] = frame, ["worldName"] = "windfall" }, ct, patienceMs))["executionContextId"]!;
        return new Part(session!, frame, world, 0, 0);
    }

    /// <summary>The first answer comes when the browser has started, which takes its time on a computer that is busy or slow. One that cannot start closes at once, and is not waited for.</summary>
    private const int StartMs = 45_000;

    /// <param name="fetched">Where files are put until it is clear whether they are wanted.</param>
    public async Task BeginAsync(string fetched, CancellationToken ct)
    {
        tools.Happened = Take;
        var only = new JsonArray(new JsonObject { ["type"] = "page" });
        await tools.CallAsync("Target.setAutoAttach", new() { ["autoAttach"] = true, ["waitForDebuggerOnStart"] = false, ["flatten"] = true, ["filter"] = only }, ct: ct, patienceMs: StartMs);
        await tools.CallAsync("Target.setDiscoverTargets", new() { ["discover"] = true, ["filter"] = only.DeepClone() }, ct: ct);
        await tools.CallAsync("Browser.setDownloadBehavior", new() { ["behavior"] = "allowAndName", ["downloadPath"] = fetched, ["eventsEnabled"] = true }, ct: ct);
        foreach (var name in new[] { "clipboard-read", "clipboard-write" })
            try { await tools.CallAsync("Browser.setPermission", new() { ["permission"] = new JsonObject { ["name"] = name }, ["setting"] = "denied" }, ct: ct); }
            catch (DevToolsProblem) { /* Not every browser has both. */ }
        for (var i = 0; i < 750 && !IsReady && !tools.IsOver; i++) await Task.Delay(20, ct);
        if (Session is null) throw new DevToolsProblem("The browser opened no page.");
    }

    /// <summary>The one that is worked in: the latest to be opened.</summary>
    public string? Session { get { lock (_gate) return _pages.Count > 0 ? _pages[^1].Session : null; } }

    private bool IsReady { get { lock (_gate) return _pages.Count > 0 && _pages[^1].IsReady; } }

    private int _visit;
    private double _since;

    /// <summary>Counts the pages that have been worked in. What is known about one says nothing about the next, also when that has the same address.</summary>
    public int Visit { get { lock (_gate) return _visit; } }

    /// <summary>From when a picture is of the page as it is now. One that was on its way when the page changed is of the one before.</summary>
    public double Since { get { lock (_gate) return _since; } }

    /// <summary>The time as the browser gives it: seconds since 1970.</summary>
    public static double Now => (DateTime.UtcNow - DateTime.UnixEpoch).TotalSeconds;

    // Both are called with the gate held.
    private void Moved(bool isAnother)
    {
        if (isAnother) _visit++;
        _since = Now + 0.1;
    }

    private void Remove(Predicate<Page> which)
    {
        var last = _pages.LastOrDefault();
        foreach (var page in _pages.FindAll(which))
        {
            _pages.Remove(page);
            foreach (var its in _owners.Where(o => o.Value.Page == page).Select(o => o.Key).ToArray()) _owners.Remove(its);
        }
        if (_pages.LastOrDefault() != last) Moved(isAnother: true);
    }

    public int Count { get { lock (_gate) return _pages.Count; } }

    /// <summary>The page that is worked in was opened by another, in a tab of its own.</summary>
    public bool IsInNewTab { get { lock (_gate) return _pages.Count > 1 && _pages[^1].IsOpenedByAnother; } }

    /// <summary>The address of the page, as the browser itself has it.</summary>
    public string Address { get { lock (_gate) return _pages.Count > 0 ? _pages[^1].Address : ""; } }

    /// <summary>The page that is worked in, when that is the one the part belongs to. Another may have come on top of it.</summary>
    public string? PageOf(string session) { lock (_gate) return _pages.Count > 0 && (_pages[^1].Session == session || _pages[^1].Guests.ContainsKey(session)) ? _pages[^1].Session : null; }

    /// <summary>Goes back to the page before, when the latest was opened by it.</summary>
    public async Task<bool> CloseLatestAsync(CancellationToken ct)
    {
        string? target;
        lock (_gate) target = _pages.Count > 1 && _pages[^1].IsOpenedByAnother ? _pages[^1].Target : null;
        if (target is null) return false;
        await tools.CallAsync("Target.closeTarget", new() { ["targetId"] = target }, ct: ct);
        for (var i = 0; i < 50; i++)
        {
            lock (_gate) if (_pages.All(p => p.Target != target)) return true;
            await Task.Delay(20, ct);
        }
        return true;
    }

    public Task<JsonObject> CallAsync(string method, JsonObject? with = null, CancellationToken ct = default, int patienceMs = 15_000) =>
        tools.CallAsync(method, with, Session ?? throw new DevToolsProblem("The page has closed."), ct, patienceMs);

    /// <summary>The page and everything in it, the page itself first.</summary>
    public async Task<IReadOnlyList<Part>> PartsAsync(CancellationToken ct)
    {
        var parts = new List<Part>();
        string main;
        (string Session, string Frame, string Parent, string? Within)[] guests;
        lock (_gate)
        {
            if (_pages.Count == 0) throw new DevToolsProblem("The page has closed.");
            main = _pages[^1].Session;
            guests = [.. _pages[^1].Guests.Select(g => (g.Key, g.Value.Frame, g.Value.Parent, g.Value.Within))];
        }
        await AddAsync(main, new Place(0, 0, null, 0), 0);
        return parts;

        // One part that does not answer must not keep the rest waiting.
        Task<JsonObject> AskAsync(string method, JsonObject? with, string session, int depth) => tools.CallAsync(method, with, session, ct, depth == 0 ? 15_000 : 2500);

        async Task AddAsync(string session, Place at, int depth)
        {
            var tree = (await AskAsync("Page.getFrameTree", null, session, depth))["frameTree"]!.AsObject();
            await AddFrameAsync(session, tree, at, depth);
        }

        async Task AddFrameAsync(string session, JsonObject tree, Place place, int depth)
        {
            var frame = (string)tree["frame"]!["id"]!;
            var world = (int)(await AskAsync("Page.createIsolatedWorld", new() { ["frameId"] = frame, ["worldName"] = "windfall" }, session, depth))["executionContextId"]!;
            await AskAsync("Runtime.evaluate", new() { ["expression"] = Script, ["contextId"] = world, ["returnByValue"] = true }, session, depth);
            var part = new Part(session, frame, world, place.X, place.Y, place.Within, place.Owner, (string?)tree["frame"]!["url"] ?? "");
            parts.Add(part);
            if (depth > 4 || parts.Count > 25) return;

            foreach (var inner in tree["childFrames"]?.AsArray() ?? [])
                if (await PlaceAsync(part, (string)inner!["frame"]!["id"]!) is { } at) await TryAsync(() => AddFrameAsync(session, inner.AsObject(), at, depth + 1));
            foreach (var guest in guests.Where(g => g.Parent == session && (g.Within ?? parts.First(p => p.Session == session).Frame) == frame))
                if (await PlaceAsync(part, guest.Frame) is { } at) await TryAsync(() => AddAsync(guest.Session, at, depth + 1));
        }

        // An advertisement that goes away meanwhile must not take the whole page with it.
        async Task TryAsync(Func<Task> add) { try { await add(); } catch (DevToolsProblem) { } }

        async Task<Place?> PlaceAsync(Part within, string frame)
        {
            try
            {
                var owner = (int)(await AskAsync("DOM.getFrameOwner", new() { ["frameId"] = frame }, within.Session, 1))["backendNodeId"]!;
                var box = (await AskAsync("DOM.getBoxModel", new() { ["backendNodeId"] = owner }, within.Session, 1))["model"]!;
                // Ones that cannot be seen are for counting visitors.
                if ((double)box["width"]! < 30 || (double)box["height"]! < 20) return null;
                var corner = box["content"]!.AsArray();
                // The place is given from the corner of the part that the session looks after, which the parts inside it share.
                var root = parts.First(p => p.Session == within.Session);
                return new Place(root.X + (double)corner[0]!, root.Y + (double)corner[1]!, within, owner);
            }
            catch (DevToolsProblem) { return null; }
        }
    }

    private sealed record Place(double X, double Y, Part? Within, int Owner);

    /// <summary>Whether a press there lands in that part, and not on something that lies over it on the page around it.</summary>
    public async Task<bool> LiesOnTopAsync(Part part, double x, double y, CancellationToken ct)
    {
        for (var p = part; p.Within is { } within; p = within)
            if (!await AskAboutAsync(p, "lies", [x - within.X, y - within.Y], ct)) return false;
        return true;
    }

    public Task<bool> HasKeyboardAsync(Part part, CancellationToken ct) => AskAboutAsync(part, "hasKeyboard", [], ct);

    /// <summary>Scrolls the pages around a part until a place in it can be seen.</summary>
    /// <param name="box">The place, as the part itself has it: left, top, width and height.</param>
    public async Task BringIntoViewAsync(Part part, double[] box, CancellationToken ct)
    {
        for (var p = part; p.Within is { } within; p = within)
        {
            try { await tools.CallAsync("DOM.scrollIntoViewIfNeeded", new() { ["backendNodeId"] = p.Owner, ["rect"] = new JsonObject { ["x"] = box[0], ["y"] = box[1], ["width"] = box[2], ["height"] = box[3] } }, within.Session, ct, 5000); }
            catch (DevToolsProblem) { return; }
            box = [p.X - within.X + box[0], p.Y - within.Y + box[1], box[2], box[3]];
        }
    }

    /// <summary>Asks the page around a part about it.</summary>
    private async Task<bool> AskAboutAsync(Part part, string what, double[] with, CancellationToken ct)
    {
        try
        {
            var its = await tools.CallAsync("DOM.resolveNode", new() { ["backendNodeId"] = part.Owner, ["executionContextId"] = part.Within!.World }, part.Within.Session, ct, 5000);
            var came = await tools.CallAsync("Runtime.callFunctionOn", new()
            {
                ["objectId"] = (string)its["object"]!["objectId"]!, ["functionDeclaration"] = $"function(...at) {{ return windfall.{what}(this, ...at); }}", ["returnByValue"] = true,
                ["arguments"] = new JsonArray([.. with.Select(w => (JsonNode)new JsonObject { ["value"] = w })])
            }, part.Within.Session, ct, 5000);
            return came["result"]?["value"] is JsonValue value && value.TryGetValue(out bool isSo) && isSo;
        }
        catch (DevToolsProblem) { return false; }
    }

    /// <summary>Runs one of Windfall's own lines in a part of the page.</summary>
    public async Task<JsonNode?> RunAsync(Part part, string line, CancellationToken ct, int patienceMs = 15_000)
    {
        var came = await tools.CallAsync("Runtime.evaluate", new() { ["expression"] = line, ["contextId"] = part.World, ["returnByValue"] = true, ["awaitPromise"] = true }, part.Session, ct, patienceMs);
        if (came["exceptionDetails"] is { } wrong) throw new DevToolsProblem((string?)wrong["exception"]?["description"] ?? "The page could not be read.");
        return came["result"]?["value"]?.DeepClone();
    }

    /// <summary>Waits until a page that is on its way is there, and has stopped moving.</summary>
    /// <param name="mostMs">How long to wait for a page that is loading. One that is there but never stands still gets two and a half seconds.</param>
    public async Task SettleAsync(int mostMs, CancellationToken ct)
    {
        // A page that sends itself on to the next one, over and over, is not waited for either.
        var (until, end, last) = (Environment.TickCount64 + mostMs, Environment.TickCount64 + mostMs + 2500, Environment.TickCount64 + MostOfAllMs);
        var (isThere, isNew, wasAway, moves) = (false, false, false, 0);
        // Something in it may never come, such as a script of somebody else's. What is there can be read all the same, once there is something.
        var (isEnough, askedAt) = (false, 0L);
        await Task.Delay(60, ct);
        while (Environment.TickCount64 < until)
        {
            bool isLoading, isFetching, isSilent, isAway, isSending;
            lock (_gate) (isLoading, isFetching, isSilent, isAway, isSending) = _pages.Count > 0
                ? (_pages[^1].IsToBeWaitedFor, _pages[^1].Waiting.Count > 0, _pages[^1].IsSilent, _pages[^1] is { AwaySince: not null, IsAsking: false }, _pages[^1].IsSending) : (false, false, false, false, false);
            // The page before can be asked nothing while another is on its way.
            if (isAway)
            {
                var isOver = Environment.TickCount64 > last;
                if (isOver || IsAwayFor(isSending ? MostSendingMs : MostAwayMs)) await GiveUpAsync(ct);
                else await Task.Delay(40, ct);
                if (isOver) return;
                // One that took long to begin gets as long as any other to come.
                (wasAway, until, end) = (true, Math.Max(until, Environment.TickCount64 + 1000), Math.Max(end, Environment.TickCount64 + 8000));
                continue;
            }
            if (HasMoved())
            {
                if (++moves > 6) return;
                isNew = true;
                (isThere, isEnough) = (false, false);
                until = Math.Min(end, Math.Max(until, Environment.TickCount64 + (wasAway ? 8000 : 2500)));
                wasAway = false;
            }
            else if (isSilent && !isEnough && Environment.TickCount64 - askedAt > 1000)
            {
                askedAt = Environment.TickCount64;
                isEnough = await AskAsync("document.title.length > 0 && !!document.body && document.body.innerText.trim().length > 0", ct) == true;
            }
            if (isEnough) isLoading = false;
            if (!isLoading && !isThere) { isThere = true; until = Math.Min(until, Environment.TickCount64 + 2500); }
            if (isLoading || (isFetching && until - Environment.TickCount64 > 900)) { await Task.Delay(40, ct); continue; }
            try
            {
                var patience = (int)Math.Clamp(end - Environment.TickCount64, 1000, 15_000);
                var main = await MainAsync(patience, ct);
                var left = (int)Math.Clamp(until - Environment.TickCount64, 100, 1500);
                await RunAsync(main, $"{Script}, windfall.quiet({(isNew ? 450 : 200)}, {left})", ct, patience);
                lock (_gate) if (_pages.Count == 0 || (_pages[^1].Session == main.Session && (isEnough || !_pages[^1].IsToBeWaitedFor) && _pages[^1].AwaySince is null && !HasMoved())) return;
            }
            catch (DevToolsProblem)
            {
                if (tools.IsOver || Session is null) return;
                // It went somewhere else while it was being waited for.
                await Task.Delay(50, ct);
            }
        }
    }

    // A page that has just come often fetches the rest of itself a moment later.
    private bool HasMoved()
    {
        lock (_gate)
        {
            if (_pages.Count == 0 || !_pages[^1].IsNew) return false;
            _pages[^1].IsNew = false;
            return true;
        }
    }

    private void Take(string what, JsonObject with, string? session)
    {
        if (session is not null && what.StartsWith("Network.", StringComparison.Ordinal))
            lock (_gate) if (_owners.TryGetValue(session, out var its)) its.Page.CameAt = Environment.TickCount64;
        switch (what)
        {
            case "Target.attachedToTarget":
            {
                var (its, info) = ((string)with["sessionId"]!, with["targetInfo"]!);
                var (kind, target) = ((string)info["type"]!, (string)info["targetId"]!);
                lock (_gate)
                {
                    if (kind == "page" && session is null && !IsItsOwn(info))
                    {
                        var page = new Page(target, its) { Address = (string?)info["url"] ?? "", IsOpenedByAnother = info["openerId"] is not null };
                        // One that no page asked for is the browser's own doing, and does not come on top of what is worked in.
                        _pages.Insert(page.IsOpenedByAnother ? _pages.Count : 0, page);
                        _owners[its] = (page, its);
                        if (page == _pages[^1]) Moved(isAnother: true);
                    }
                    else if (kind == "iframe" && session is not null && _owners.TryGetValue(session, out var owner))
                    {
                        owner.Page.Guests[its] = (target, session, (string?)info["parentFrameId"]);
                        _owners[its] = (owner.Page, session);
                        if (owner.Page == _pages.LastOrDefault()) Moved(isAnother: false);
                    }
                    else return;
                }
                _ = PrepareAsync(its, kind == "page");
                break;
            }
            case "Target.detachedFromTarget" when (string?)with["sessionId"] is { } gone:
                lock (_gate)
                {
                    if (_owners.Remove(gone, out var was) && was.Page.Guests.Remove(gone) && was.Page == _pages.LastOrDefault()) Moved(isAnother: false);
                    Remove(p => p.Session == gone);
                }
                break;
            case "Target.targetInfoChanged":
                lock (_gate)
                {
                    if (_pages.FirstOrDefault(p => p.Target == (string?)with["targetInfo"]!["targetId"]) is not { } known) break;
                    var (address, title) = ((string?)with["targetInfo"]!["url"] ?? "", (string?)with["targetInfo"]!["title"] ?? "");
                    if ((address != known.Address || title != known.Title) && known == _pages[^1]) Moved(isAnother: false);
                    (known.Address, known.Title) = (address, title);
                    if (IsItsOwn(with["targetInfo"]!)) Remove(p => p == known);
                }
                break;
            // It is of no use any more, and would never answer again.
            case "Target.targetCrashed":
                lock (_gate) Remove(p => p.Target == (string?)with["targetId"]);
                break;
            case "Page.frameNavigated" when session is not null:
                lock (_gate)
                    if (_owners.TryGetValue(session, out var went) && _pages.Count > 0 && _pages[^1] == went.Page)
                        Moved(isAnother: session == went.Page.Session && with["frame"]!["parentId"] is null);
                lock (_gate)
                    if (with["frame"]!["parentId"] is null && _pages.FirstOrDefault(p => p.Session == session) is { } came) (came.AwaySince, came.CameAt) = (null, Environment.TickCount64);
                break;
            // Within one and the same page nothing has to come.
            case "Page.frameStartedNavigating" when session is not null && ((string?)with["navigationType"])?.Contains("SameDocument", StringComparison.OrdinalIgnoreCase) != true:
                lock (_gate) if (_pages.FirstOrDefault(p => p.Session == session) is { } goes && (string?)with["frameId"] == goes.Target) (goes.AwaySince, goes.IsSending) = (Environment.TickCount64, false);
                break;
            case "Page.frameStartedLoading" or "Page.frameStoppedLoading" when session is not null:
                lock (_gate)
                    if (_pages.FirstOrDefault(p => p.Session == session) is { } page && (string?)with["frameId"] == page.Target)
                    {
                        page.IsLoading = what == "Page.frameStartedLoading";
                        if (page.IsLoading) { page.Waiting.Clear(); page.IsNew = true; page.ReadAt = null; page.CameAt = Environment.TickCount64; page.HasDocument = false; }
                        // It was a file, or it came to nothing.
                        else page.AwaySince = null;
                    }
                break;
            case "Page.domContentEventFired" when session is not null:
                lock (_gate) if (_pages.FirstOrDefault(p => p.Session == session) is { } read) read.ReadAt = Environment.TickCount64;
                break;
            case "Network.requestWillBeSent" when session is not null && (string?)with["type"] is "XHR" or "Fetch" or "Document" or "Script" or "Stylesheet":
                lock (_gate)
                    if (_owners.TryGetValue(session, out var sends))
                    {
                        sends.Page.Waiting.Add((string)with["requestId"]!);
                        // A site that sends one on to the next, as when one signs in, has answered each time.
                        if ((string?)with["type"] == "Document" && (string?)with["frameId"] == sends.Page.Target)
                        {
                            (sends.Page.Document, sends.Page.HasDocument) = ((string)with["requestId"]!, false);
                            if (sends.Page.AwaySince is not null) sends.Page.AwaySince = Environment.TickCount64;
                            // What was sent first has been sent, wherever it leads to.
                            sends.Page.IsSending |= (string?)with["request"]?["method"] is not ("GET" or "HEAD" or null);
                        }
                    }
                break;
            case "Network.loadingFinished" or "Network.loadingFailed" when session is not null:
                lock (_gate)
                    if (_owners.TryGetValue(session, out var got))
                    {
                        got.Page.Waiting.Remove((string)with["requestId"]!);
                        got.Page.HasDocument |= (string)with["requestId"]! == got.Page.Document;
                    }
                break;
            case "Page.javascriptDialogClosed" when session is not null:
                lock (_gate)
                    if (_pages.FirstOrDefault(p => p.Session == session) is { } answered)
                    {
                        answered.IsAsking = false;
                        if (answered.AwaySince is not null) answered.AwaySince = Environment.TickCount64;
                    }
                break;
            case "Page.javascriptDialogOpening" when session is not null:
                lock (_gate) if (_pages.FirstOrDefault(p => p.Session == session) is { } asks) asks.IsAsking = true;
                Asks?.Invoke(session, (string)with["type"]!, (string?)with["message"] ?? "");
                break;
            case "Browser.downloadWillBegin":
                Fetches?.Invoke((string)with["guid"]!, (string?)with["suggestedFilename"] ?? "");
                break;
            case "Browser.downloadProgress" when (string?)with["state"] is "completed" or "canceled":
                Fetched?.Invoke((string)with["guid"]!, (string?)with["state"] == "completed");
                break;
            case "Page.screencastFrame" when session is not null:
                // The next one is not sent before this one is answered for.
                _ = Task.Delay(PaceMs).ContinueWith(_ => tools.CallAsync("Page.screencastFrameAck", new() { ["sessionId"] = (int)with["sessionId"]! }, session), TaskScheduler.Default).Unwrap().ContinueWith(t => _ = t.Exception, TaskScheduler.Default);
                if (session == Session) Frame?.Invoke((string)with["data"]!, (double?)with["metadata"]?["timestamp"] ?? 0);
                break;
        }
    }

    // Edge opens a page of its own when a file has been fetched, for one.
    private static bool IsItsOwn(JsonNode info) => (string?)info["type"] == "browser_ui" || ((string?)info["url"] ?? "") is var address && (address.StartsWith("edge:", StringComparison.Ordinal) || address.StartsWith("chrome:", StringComparison.Ordinal));

    /// <summary>What the page and everything in it are called and where they are, the page itself first, and whether they have come far enough to know. They are asked themselves.</summary>
    public async Task<IReadOnlyList<(string Title, string Address, bool IsKnown)>> WhereAsync(CancellationToken ct)
    {
        var parts = await PartsAsync(ct);
        return await Task.WhenAll(parts.Select(async part =>
        {
            try
            {
                var came = await RunAsync(part, "({ ...windfall.where(), isLoading: document.readyState === 'loading' })", ct, part.Within is null ? 15_000 : 2500);
                var (title, address) = ((string?)came?["title"] ?? "", (string?)came?["address"] ?? "");
                // A part that the page has written itself may be "loading" for ever. It has no address, or that of the page.
                var isItsOwn = part.Within is not null && (address.StartsWith("about:", StringComparison.Ordinal) || address.Split('#')[0] == parts[0].Address.Split('#')[0]);
                return (title, address, title.Length > 0 || (bool?)came?["isLoading"] != true || isItsOwn);
            }
            // An advertisement that goes away meanwhile says nothing about the page. Where it was from is known all the same.
            catch (DevToolsProblem ex) when (part.Within is not null) { return ("", part.Address, !ex.IsLate); }
        }));
    }

    private async Task PrepareAsync(string session, bool isPage)
    {
        try
        {
            await Task.WhenAll(
                tools.CallAsync("Page.enable", null, session),
                tools.CallAsync("DOM.enable", null, session),
                // The page is asked for the names of things a hundred times over. Without this the browser works out the whole page for each one: 12 seconds on a long page.
                tools.CallAsync("Accessibility.enable", null, session),
                tools.CallAsync("Network.enable", null, session),
                tools.CallAsync("Page.addScriptToEvaluateOnNewDocument", new() { ["source"] = KeepOff, ["worldName"] = "windfall", ["runImmediately"] = true }, session),
                tools.CallAsync("Target.setAutoAttach", new() { ["autoAttach"] = true, ["waitForDebuggerOnStart"] = false, ["flatten"] = true, ["filter"] = new JsonArray(new JsonObject { ["type"] = "iframe" }) }, session));
            // Nobody is there to choose a file, and the page is to behave as if somebody sat in front of it.
            await tools.CallAsync("Page.setInterceptFileChooserDialog", new() { ["enabled"] = true }, session);
            if (isPage) await tools.CallAsync("Emulation.setFocusEmulationEnabled", new() { ["enabled"] = true }, session);
            // Nobody scrolls by hand there, and in the picture a bar would look as if they could.
            if (isPage) await tools.CallAsync("Emulation.setScrollbarsHidden", new() { ["hidden"] = true }, session);
        }
        catch (DevToolsProblem) { /* It has closed already. */ }
        finally
        {
            // One that a script has opened stands still until it is told to go on, and the page that opened it stands still with it.
            try { await tools.CallAsync("Runtime.runIfWaitingForDebugger", null, session); }
            catch (DevToolsProblem) { /* Nor is there anything to wait for then. */ }
            lock (_gate) if (_pages.FirstOrDefault(p => p.Session == session) is { } page) page.IsReady = true;
        }
    }

    private static string Load()
    {
        using var reader = new StreamReader(typeof(WebPages).Assembly.GetManifestResourceStream("page.js")!);
        return reader.ReadToEnd().Trim().TrimEnd(';');
    }
}
