using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Windfall.Core.Formatting;
using Windfall.Core.Safety;
using Windfall.Core.Ipc;

namespace Windfall.Core.Assistants;

/// <summary>How much thought a request is worth.</summary>
public enum Thought { Quick, Thorough }

/// <param name="Text">What the user said and what is on the screen.</param>
/// <param name="Rules">What the assistant has to know before the first request of a conversation.</param>
/// <param name="Picture">The window as a JPEG picture, when the question is about how something looks.</param>
/// <param name="Earlier">What was said in the conversation before this one. Told only when a new one begins.</param>
/// <param name="Computer">What seldom changes about the computer. Told only then too.</param>
public sealed record AssistantRequest(string Text, string Rules, Thought Thought, byte[]? Picture = null, string? Earlier = null, string? Computer = null)
{
    /// <summary>
    /// Called once when it begins on something after what was taken for its last word, and is stopped. Without this it is listened to until its turn is over, also when it seems to have
    /// said its last word before that.
    /// </summary>
    public Action? HadMore { get; init; }
}

/// <summary>What an assistant is wanted for: to talk with and do what is asked at once, or to do a piece of work that takes its time.</summary>
public enum AssistantRole { Talk, Work }

/// <param name="Text">What the assistant wrote last, after everything it did.</param>
/// <param name="Acted">True when it used Windfall's tools to do something.</param>
/// <param name="ShowedAnswer">True when it has already shown its answer with the tool for that.</param>
/// <param name="Rests">True when it has not finished and rests, as it was told to (<see cref="AssistantPrompt.WorkRest"/>).</param>
public sealed record AssistantReply(string Text, bool Acted, bool ShowedAnswer, bool Rests = false);

/// <summary>Something the assistant wants to do by other means than Windfall's own tools.</summary>
/// <param name="What">The command, file or address, in full.</param>
/// <param name="IsDoubted">A judge of the assistant's own has looked at it and would not let it through.</param>
public sealed record OutsideStep(string Kind, string What, bool IsDoubted = false)
{
    /// <summary>What it is without what is in it, for what is written down: a letter is nobody's but the user's. Null when all of it may be.</summary>
    public string? Name { get; init; }

    /// <summary>What the assistant said about it, where nothing else tells what it is: a letter it answers is only a number. These are its words, and are shown as such.</summary>
    public string? Said { get; init; }
}

/// <summary>What the assistant does by itself, without Windfall's tools, told of when it begins.</summary>
/// <param name="What">For the person to read, in the assistant's words. Empty when it says nothing they would understand.</param>
/// <param name="IsBeside">True when it needs neither their screen nor a program they have open, so that they can go on meanwhile.</param>
public sealed record OwnStep(string What, bool IsCommand, bool IsBeside);

/// <summary>One step of the assistant's, told of when it begins, is known better, has been asked about, and is over. It acts when it can run a command or change a file: Windfall's own tools and connected services do not.</summary>
public sealed record StepSeen(string Id, bool Acts, string Given, bool IsOver = false, bool? IsAllowed = null);

public sealed record AssistantModel(string Id, string Name);

/// <summary>Why the assistant could not be asked, in words for the user.</summary>
public sealed class AssistantProblem(string message, Assistant? signInTo = null, Exception? inner = null) : Exception(message, inner)
{
    /// <summary>The assistant that has to be signed in to first, when that is what is wrong.</summary>
    public Assistant? SignInTo { get; } = signInTo;

    /// <summary>True when there is no assistant on the computer.</summary>
    public bool NothingInstalled { get; init; }

    /// <summary>True when the one the user has chosen is not there any more.</summary>
    public bool ChosenIsGone { get; init; }

    /// <summary>True when the user's plan gives nothing more for now.</summary>
    public bool PlanIsUsedUp { get; init; }

    /// <summary>When it does again, if that is known.</summary>
    public DateTimeOffset? FillsUp { get; init; }
}

/// <summary>
/// Windfall's side of the conversation with the user's own assistant. The program is started when it is first needed and kept, since
/// starting it takes a second or two and an answer should not have to wait for that.
/// </summary>
public sealed partial class AssistantClient : IAsyncDisposable, IDisposable
{
    /// <summary>The two ends of the conversation, and the program behind them.</summary>
    /// <param name="Spoiled">What is to be done when it ends without having said hello, so that it is started in another way after that.</param>
    public sealed record Line(Stream To, Stream From, IDisposable Program, Action? Spoiled = null);

    // Quick enough for "press Save", in the order they were measured on 19 December 2026, and Claude's on the 23rd. Other assistants choose for themselves.
    private static readonly string[] Quickest = ["gemini-helium", "gemini-4-hydrogen", "sonnet"];

    // What the assistants call it when they ask before they change something: Antigravity, Claude, Gemini and Qwen; Goose; Codex.
    private static readonly string[] AsksFirst = ["default", "approve", "read-only"];

    private readonly Assistant _assistant;
    private readonly string _toolsFile, _folder, _version;
    private readonly string? _model;
    private readonly int _requestsPerConversation;
    private readonly AssistantRole _role;
    private readonly Func<Assistant, string, Line> _start;
    private readonly TimeSpan _silence;
    // It has a judge of its own look at each step, so that what it asks about is what that one would not let through.
    private volatile bool _isJudged;
    // It runs Windfall's command before each step that can change something. An older one may not know the word for it, and does not start with it.
    private volatile bool _asksBefore;
    private volatile bool _cannotAskBefore;
    private readonly ConcurrentDictionary<string, bool> _toldOf = new();
    private readonly SemaphoreSlim _one = new(1, 1);

    // The program, and whether there may be one. Somebody can let go of this while it is being started.
    private readonly Lock _life = new();
    private Line? _line;
    private bool _disposed;
    private Task? _opening;
    private volatile AcpConnection? _connection;
    private volatile string? _conversation;
    private int _asked;
    private volatile bool _startOver;
    // The conversation before this one. With some each is a program of its own, which goes on taking memory until it is told that it is over.
    private string? _before;
    private volatile bool _canBeOver;
    // It could not be started the way it was, and can be in another.
    private volatile bool _hasAnotherWay;
    private volatile bool _seesPictures, _takesRules, _hearsMeanwhile, _hasSaidHello, _tellsPlan;
    private long _planAt = long.MinValue / 2;
    private volatile IReadOnlyList<PlanLimit> _plan = [];
    // Some are signed in by way of their settings, and then it has to come with those after all.
    private bool _withTheirSettings;
    // Nobody was signed in to it when it was last asked. Only looked at by the one whose turn it is.
    private bool _wasSignedOut;
    private bool _knowsTheRules;
    private volatile JsonArray _options = [];
    private volatile JsonObject? _modes;
    private string? _ownModel;
    private volatile Turn? _turn;
    // A request that has had its answer while the assistant was still busy with something of its own.
    private volatile Task? _after;
    private Action? _hadMore;
    // What it has begun and not waited for, such as a film that is put together, by the number it goes by. A turn it takes by itself afterwards is one of them.
    private readonly ConcurrentDictionary<string, (string Name, bool IsTurn)> _running = new();

    /// <param name="toolsFile">Windfall.Mcp.exe, which gives the assistant its hands.</param>
    /// <param name="folder">The folder the assistant works in. Not one with the user's own files.</param>
    /// <param name="model">The model the user has chosen, or null to let Windfall choose.</param>
    /// <param name="silence">How long it may be quiet in the middle of a request before it is given up.</param>
    public AssistantClient(Assistant assistant, string toolsFile, string folder, string? model = null, int requestsPerConversation = 25, Func<Assistant, string, Line>? start = null, TimeSpan? silence = null,
        AssistantRole role = AssistantRole.Talk)
    {
        _silence = silence ?? TimeSpan.FromMinutes(10);
        (_assistant, _toolsFile, _folder, _model, _start, _role) = (assistant, toolsFile, folder, model, start ?? ((who, where) => Start(who, where, role)), role);
        _requestsPerConversation = Math.Max(1, requestsPerConversation);
        _version = typeof(AssistantClient).Assembly.GetName().Version?.ToString(3) ?? "0";
    }

    public string Name => _assistant.Name;

    /// <summary>Where what it is to run before a step is put down.</summary>
    internal string Beside { get; init; } = Path.Combine(Safety.WindfallPaths.DataDir, "beside");

    public Assistant Assistant => _assistant;

    /// <summary>Asked before the assistant does something by itself, such as running a command. Windfall's own tools have their own questions.</summary>
    public Func<OutsideStep, CancellationToken, Task<bool>>? MayDo { get; set; }

    /// <summary>Whether it may judge by itself what is safe, for those that can, and ask only about the rest. Otherwise it asks about everything.</summary>
    public Func<bool>? MayJudge { get; set; }

    /// <summary>Finds out whether somebody is signed in without starting it, or null when that cannot be told.</summary>
    public Func<Assistant, CancellationToken, Task<bool?>>? IsSignedIn { get; set; }

    /// <summary>What the assistant is doing by itself just now, in its own words.</summary>
    public event Action<OwnStep>? Doing;

    /// <summary>The answer so far, while it is being written.</summary>
    public event Action<string>? Writing;

    /// <summary>What it said before it went on with the work: what it is about to do, or an answer to something the user said meanwhile.</summary>
    public event Action<string>? Remarked;
    public event Action<StepSeen>? Stepped;

    /// <summary>The models the assistant offers. Empty until it has been started.</summary>
    public IReadOnlyList<AssistantModel> Models { get; private set; } = [];

    /// <summary>How much of the user's plan was used when it last told. Empty until then, and for one that does not tell.</summary>
    public IReadOnlyList<PlanLimit> Plan => _plan;

    // "Default" says which one it is in its description.
    private string ModelInUse => Option("model") is { } o && Offered(o).FirstOrDefault(v => v["value"].Text() == o["currentValue"].Text()) is { } model
        ? $"{model["name"].Text()} {model["description"].Text()}" : "";

    /// <summary>How old that may be when the user asks something. A job, or another computer, uses the same plan.</summary>
    internal TimeSpan PlanHolds { get; init; } = TimeSpan.FromMinutes(1);

    /// <summary>Asks it how much of the user's plan is used. That uses nothing of it.</summary>
    public async Task<IReadOnlyList<PlanLimit>> PlanAsync(CancellationToken ct = default)
    {
        // Before there is a conversation it does not know.
        if (!_tellsPlan || _connection is not { } connection || _conversation is null) return [];
        try { _plan = PlanLimit.Read(await connection.CallAsync("quota/status", [], ct).WaitAsync(TimeSpan.FromSeconds(15), ct), DateTimeOffset.Now, ModelInUse); }
        catch (Exception ex) when (ex is AcpException or IOException or TimeoutException) { /* What it told last still stands. */ }
        // Also when it could not say, or every request would wait for it.
        Volatile.Write(ref _planAt, Awake.Ms);
        return [.. _plan.Where(l => !l.IsPast(DateTimeOffset.Now))];
    }

    /// <summary>Gets everything ready, so that the first request does not have to wait for it.</summary>
    public async Task PrepareAsync(CancellationToken ct = default)
    {
        await OneAtATimeAsync(async () =>
        {
            await OpenConversationAsync(ct);
            return true;
        }, ct);
        // Nobody waits for this one.
        Forgive(PlanAsync(ct));
    }

    /// <summary>Nobody has needed it for a while. What was said is over, and whatever comes next finds a new conversation waiting for it.</summary>
    public Task BeginAnewAsync(CancellationToken ct = default) => OneAtATimeAsync(async () =>
    {
        if (!await IsDoneAsync(ct)) return false;
        _startOver |= _asked > 0;
        IsOver(await OpenConversationAsync(ct));
        return true;
    }, ct);

    // What it has begun, such as a page that is shown from this computer, ends with the conversation. So the last one is kept until there is another, or nobody has needed it for a while.
    private void IsOver(AcpConnection connection)
    {
        if (_before is { } over && _canBeOver) Forgive(connection.CallAsync("session/close", new JsonObject { ["sessionId"] = over }, CancellationToken.None));
        _before = null;
    }

    /// <summary>In the middle of a request, for when it may no longer judge by itself: what it has not done yet it asks about.</summary>
    public void AskFromNowOn()
    {
        if (_isJudged && _turn is { } turn && _connection is { } connection) Forgive(MakeItAskAsync(connection, turn.Stopped));
    }

    /// <summary>The next request begins a new conversation.</summary>
    public void StartOver() => _startOver = true;

    /// <summary>It has told of a step before taking it, as <see cref="BeforeAStep"/> has it do.</summary>
    public void WasToldOf(string id) => _toldOf[id] = true;

    public Task<AssistantReply> AskAsync(AssistantRequest request, CancellationToken ct = default)
    {
        return OneAtATimeAsync(async () =>
        {
            try { return await PutAsync(request, ct); }
            catch (AcpException ex) when (ex.Code == AcpException.SignInNeeded && _assistant.Afresh is not null && !_withTheirSettings)
            {
                (_withTheirSettings, _startOver) = (true, true);
                var isBetter = false;
                try
                {
                    var reply = await PutAsync(request, ct);
                    isBetter = true;
                    return reply;
                }
                // It was not that. Once somebody has signed in, it can come without them again.
                finally { _withTheirSettings = isBetter; }
            }
        }, ct);
    }

    /// <summary>Whether it can be told something about the request that goes by this token. Null while the request is still on its way to it.</summary>
    public bool? CanBeTold(CancellationToken request) => _hasSaidHello && !_hearsMeanwhile ? false : _turn is { IsPut: true } turn && turn.Stopped == request ? true : null;

    /// <summary>Tells it something the user says while it works. It hears it as soon as the step it is on is done, and goes on from there.</summary>
    /// <param name="ct">The token of the request it is about.</param>
    /// <param name="within">How long it may take before it has heard it, five seconds when nothing is said.</param>
    /// <param name="cannotHear">True while it waits for an answer from the user, and hears nothing until then.</param>
    /// <param name="isAsking">True while the time does not count, since it is the user it waits for.</param>
    /// <returns>False when it is not one that can be told, or has just finished. What was said is then a request like any other.</returns>
    public async Task<bool> TellAsync(string text, CancellationToken ct = default, TimeSpan? within = null, Func<bool>? cannotHear = null, Func<bool>? isAsking = null)
    {
        if (CanBeTold(ct) != true || ct.IsCancellationRequested || _connection is not { } connection || _conversation is not { } conversation || _turn?.GoesOn() != true) return false;
        // What it says next is about this, and not whether it is done.
        if (_turn is { IsAnswering: true } asked) asked.AskAgain();
        try
        {
            var hears = connection.CallAsync("_session/steering", new JsonObject
            {
                ["sessionId"] = conversation, ["prompt"] = new JsonArray(Text(text)), ["_meta"] = new JsonObject { ["steering"] = new JsonObject { ["idleBehavior"] = "promptRequired" } }
            }, ct);
            Forgive(hears);
            var (began, most) = (Awake.Ms, (within ?? AMoment).TotalMilliseconds);
            for (long? over = null; !hears.IsCompleted; await Task.WhenAny(hears, Task.Delay(100, ct)))
            {
                ct.ThrowIfCancellationRequested();
                // A request that has ended hears no more, and neither does one that asks the user something.
                if (_turn?.Stopped != ct || cannotHear?.Invoke() == true) over ??= Awake.Ms;
                else over = null;
                if (isAsking?.Invoke() == true) began = Awake.Ms;
                if (Awake.Ms - began > most || Awake.Ms - over > AMoment.TotalMilliseconds) return false;
            }
            if ((await hears).At("outcome").Text() == "injected") return true;
        }
        catch (Exception ex) when (ex is AcpException or IOException or TimeoutException) { return false; }
        // It waits for something it has begun, and hears it as a request of its own.
        return _turn is { } waiting && waiting.Stopped == ct && waiting.Say(text);
    }

    private static readonly TimeSpan AMoment = TimeSpan.FromSeconds(5);

    private static JsonObject Text(string text) => new() { ["type"] = "text", ["text"] = text };

    private async Task<AssistantReply> PutAsync(AssistantRequest request, CancellationToken ct)
    {
        var connection = await OpenConversationAsync(ct);
        if (!await IsDoneAsync(ct)) connection = await OpenConversationAsync(ct);
        await MakeItAskAsync(connection, ct);
        await SetThoughtAsync(connection, request.Thought, ct);

        var said = _asked == 0 ? string.Join("\n\n", new[] { request.Text, request.Computer, request.Earlier }.Where(t => t is { Length: > 0 })) : request.Text;
        // The one that talks with the user is asked how much of their plan is used. It is usually known already, from when they began to speak. Otherwise that takes a moment, and uses nothing.
        if (_role == AssistantRole.Talk && _tellsPlan)
        {
            if (Awake.Ms - Volatile.Read(ref _planAt) > PlanHolds.TotalMilliseconds)
            {
                var plan = PlanAsync(ct);
                Forgive(plan);
                await Task.WhenAny(plan, Task.Delay(1000, ct));
                ct.ThrowIfCancellationRequested();
            }
            if (PlanLimit.InWords(_plan, Name, DateTimeOffset.Now) is { } used) said += $"\n\n{used}";
        }
        var content = new JsonArray { Text(_asked == 0 && !_knowsTheRules ? $"{request.Rules}{(_hearsMeanwhile ? AssistantPrompt.WhileAtWork : "")}\n\n{said}" : said) };
        if (request.Picture is { } picture && _seesPictures)
            content.Add(new JsonObject { ["type"] = "image", ["mimeType"] = "image/jpeg", ["data"] = Convert.ToBase64String(picture) });

        var turn = new Turn(_assistant.Id == "codex", _role == AssistantRole.Work, ct) { IsHeardOut = request.HadMore is null };
        // Known before anything is asked: what it begins on can come in the very moment its last word has been taken.
        (_hadMore, _turn) = (request.HadMore, turn);
        _asked++;
        var isEarly = false;
        Task answer = Task.CompletedTask;
        try
        {
            // Since it was asked above they may have said that nothing is to be done.
            if (_isJudged && MayJudge?.Invoke() != true) await MakeItAskAsync(connection, ct);
            while (true)
            {
                answer = connection.CallAsync("session/prompt", new JsonObject { ["sessionId"] = _conversation, ["prompt"] = content }, CancellationToken.None);
                turn.IsPut = true;
                Forgive(answer);
                while (await Task.WhenAny(answer, turn.SaidAll, Task.Delay(_silence / 4, ct)) is var first && first != answer)
                {
                    ct.ThrowIfCancellationRequested();
                    if (first == turn.SaidAll)
                    {
                        (isEarly, _after) = (true, answer);
                        return await turn.SaidAll;
                    }
                    if (turn.SilentFor < _silence) continue;
                    _ = Close();
                    throw new AssistantProblem($"{Name} stopped answering. Try again.");
                }
                await answer;
                if (await WhatIsLeftAsync(connection, turn, ct) is not { } more) break;
                // It says its last words anew after this, and they are not to stand there twice.
                if (turn.PutAside() is { Length: > 0 } meanwhile) Remarked?.Invoke(meanwhile);
                content = [Text(more)];
            }
        }
        catch (OperationCanceledException)
        {
            // It has a moment to stop by itself. One that does not is started afresh, or the next request would have to wait for this one.
            await Task.WhenAny(TellToStopAsync(), Task.Delay(1000));
            if (await Task.WhenAny(answer, Task.Delay(4000)) != answer) _ = Close();
            throw;
        }
        finally
        {
            _turn = null;
            if (!isEarly) _hadMore = null;
        }
        return turn.Reply();
    }

    /// <summary>
    /// Its last word is not the end of the work while something it has begun is going on. When that has ended it goes on by itself, and this waits for it to do so.
    /// </summary>
    /// <returns>What it is to be told next, or null when it has finished.</returns>
    private async Task<string?> WhatIsLeftAsync(AcpConnection connection, Turn turn, CancellationToken ct)
    {
        // One that rests is not held up by a command it has left running.
        if (_role != AssistantRole.Work || turn.Rests) return null;
        if (!turn.HasBegunSomething && _running.IsEmpty) return turn.EndsWaiting ? turn.TellNothingRuns() : null;
        // Asked about it, it has said its last words once more: the work is done, and what is still on is left on.
        if (turn.IsAnswering && !turn.IsWaiting && !_running.Values.Any(r => r.IsTurn)) return null;
        turn.IsAnswering = false;
        var (waits, isLast) = (turn.IsWaiting, turn.EndsWaiting);
        if (waits) turn.IsAskedWhy = true;
        if (!isLast) turn.HasGoneOn();
        // What it waits for can have ended while it was saying so, and then it is about to go on, unless it has begun to already.
        turn.IsToGoOn = isLast && !_running.Values.Any(r => r.IsTurn);
        turn.Hold();
        if (turn.PutAside() is { Length: > 0 } remark) Remarked?.Invoke(remark);
        for (var quietSince = Awake.Ms; ; await Task.Delay(100, ct))
        {
            if (connection.Closed.IsCompleted) throw new IOException("It has closed.");
            if (turn.IsTold) return turn.LetGo();
            // Looked at once, and before what it has said: when its turn is over, all of that has come.
            var isInTurn = _running.Values.Any(r => r.IsTurn);
            // Told to rest while it waited for something: that goes on meanwhile.
            if (turn.Rests && !isInTurn) return turn.LetGo();
            if (_running.IsEmpty)
            {
                // It takes a moment to notice that something has ended, and longer on a computer that has just put a film together.
                if (Awake.Ms - quietSince < (turn.IsToGoOn && !turn.HasFallen ? 15_000 : 3_000)) continue;
                var hasFallen = turn.HasFallen;
                turn.HasFallen = false;
                // Asked in the usual way it says what went wrong, such as a plan that is used up.
                return turn.LetGo() ?? (hasFallen ? AssistantPrompt.WorkFell : turn.IsToGoOn && turn.HasSaidNothingSince ? turn.TellNothingRuns() : null);
            }
            quietSince = Awake.Ms;
            // Only it knows whether it waits for that or has left it behind, such as a server it tried a page with.
            if (!turn.IsAskedWhy && !isInTurn)
            {
                // Sometimes it says so without being asked.
                if (turn.IsWaiting)
                {
                    turn.IsAskedWhy = true;
                    if (turn.PutAside() is { Length: > 0 } news) Remarked?.Invoke(news);
                    continue;
                }
                // What the user has just said comes first, and then it is asked afterwards.
                if (turn.LetGo() is { } said) return said;
                turn.Ask();
                return AssistantPrompt.WorkStillRunning(_running.Values.Select(r => r.Name));
            }
            if (turn.SilentFor < _silence) continue;
            if (isInTurn) return turn.LetGo();
            // A command can take hours without a word. The longest time a job may take ends one that never does.
            turn.IsAskedWhy = false;
        }
    }

    // How long each step of a start may take, or what the user asked would be thrown away when a job has the computer to itself.
    private static readonly TimeSpan Patience = AcpConnection.Patience;

    private async Task<T> OneAtATimeAsync<T>(Func<Task<T>> work, CancellationToken ct)
    {
        await _one.WaitAsync(ct);
        try
        {
            // It ended when it said so. To start it only to hear the same again would let the user wait, long on a slow computer, for what they know already.
            if (_wasSignedOut && await IsStillSignedOutAsync(ct)) throw new AcpException(AcpException.SignInNeeded, "Nobody is signed in.");
            var came = await work();
            _wasSignedOut = false;
            return came;
        }
        catch (Exception ex) when (ex is IOException or AcpException or TimeoutException)
        {
            _wasSignedOut = ex is AcpException { Code: AcpException.SignInNeeded };
            // Whatever went wrong, the next request gets a program that has just been started. That a plan is used up is nothing wrong with the program.
            if (ex is not AcpException { Code: AcpException.PlanUsedUp }) _ = Close();
            throw ex switch
            {
                AcpException { Code: AcpException.SignInNeeded } => new AssistantProblem($"Sign in to {Name} once, and ask again.", _assistant, ex),
                AcpException { Code: AcpException.PlanUsedUp } used => new AssistantProblem($"{Name} could not answer. {ex.Message}", inner: ex) { PlanIsUsedUp = true, FillsUp = PlanLimit.At(used.Details.At("resetsAt")) },
                TimeoutException => new AssistantProblem($"{Name} took too long to start. Try again.", inner: ex),
                _ => new AssistantProblem($"{Name} could not answer. {ex.Message}", inner: ex)
            };
        }
        finally { _one.Release(); }
    }

    private async Task<bool> IsStillSignedOutAsync(CancellationToken ct)
    {
        if (IsSignedIn is not { } ask) return false;
        using var enough = CancellationTokenSource.CreateLinkedTokenSource(ct);
        enough.CancelAfter(TimeSpan.FromSeconds(10));
        try { return await ask(_assistant, enough.Token) == false; }
        // Then it is asked itself.
        catch (OperationCanceledException) when (!ct.IsCancellationRequested) { return false; }
    }

    /// <summary>What goes wrong when nobody waits for it any more is nobody's problem.</summary>
    private static void Forgive(Task task) => _ = task.ContinueWith(t => _ = t.Exception, CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted, TaskScheduler.Default);

    private async Task TellToStopAsync()
    {
        try { if (_connection is { } c && _conversation is { } id) await c.TellAsync("session/cancel", new JsonObject { ["sessionId"] = id }); }
        catch (IOException) { /* It has closed, which is a way of stopping too. */ }
    }

    /// <summary>True for the one that goes on by itself when something it has in the background has ended.</summary>
    private bool IsWoken => _role == AssistantRole.Work && _assistant.Id == "claude";

    /// <summary>Starts the program and shakes hands with it. Goes on also when the one who asked for it has been stopped, for the next one needs it too.</summary>
    private async Task StartProgramAsync()
    {
        Line line;
        var before = _assistant.AsksBefore && !_cannotAskBefore ? BeforeAStep.Told(Beside, _toolsFile, _role) : null;
        _asksBefore = before is not null;
        try { line = _start(before is null ? _assistant : _assistant with { Arguments = [.. _assistant.Arguments, .. before] }, _folder); }
        catch (System.ComponentModel.Win32Exception ex) { throw new IOException(ex.Message, ex); }
        var connection = new AcpConnection(line.To, line.From) { Told = OnTold, Asked = OnAskedAsync };
        bool isWanted;
        lock (_life)
        {
            isWanted = !_disposed;
            if (isWanted) (_line, _connection) = (line, connection);
        }
        if (!isWanted)
        {
            await End(connection, line);
            throw new IOException("Windfall has let go of it.");
        }

        connection.Open();
        var can = new JsonObject { ["fs"] = new JsonObject { ["readTextFile"] = false, ["writeTextFile"] = false }, ["terminal"] = false };
        // Its bridge tells of commands in the background only to those that say they know of them. The words are those of the ones who made that up.
        if (IsWoken)
            can["_meta"] = new JsonObject { ["jetbrains"] = new JsonObject { ["air"] = new JsonObject { ["version"] = 1, ["capabilities"] = new JsonArray("asyncTasks") } } };
        var who = new JsonObject
        {
            ["protocolVersion"] = 1,
            ["clientCapabilities"] = can,
            ["clientInfo"] = new JsonObject { ["name"] = "windfall", ["title"] = "Windfall", ["version"] = _version }
        };
        JsonNode? hello;
        try
        {
            // The first start can include fetching the program itself.
            hello = await connection.CallAsync("initialize", who).WaitAsync(TimeSpan.FromSeconds(90));
        }
        catch (Exception ex)
        {
            // It ended by itself, and nobody here had let go of it.
            if (ex is IOException && _line == line && (line.Spoiled is not null || before is not null))
            {
                line.Spoiled?.Invoke();
                _cannotAskBefore |= before is not null;
                _hasAnotherWay = true;
            }
            // Perhaps nobody waits for it any more, and then nobody else would clear it away.
            _ = Close(line);
            throw;
        }
        _seesPictures = Is(hello.At("agentCapabilities").At("promptCapabilities").At("image"));
        _takesRules = hello.At("agentCapabilities").At("sessionCapabilities").At("systemPrompt").At("mode").At("override") is JsonObject;
        _hearsMeanwhile = Is(hello.At("_meta").At("steering").At("supported"));
        _tellsPlan = hello.At("agentCapabilities").At("quota") is JsonObject;
        _canBeOver = hello.At("agentCapabilities").At("sessionCapabilities").At("close") is JsonObject;
        _hasSaidHello = true;

        static bool Is(JsonNode? said) => said is JsonValue value && value.TryGetValue<bool>(out var can) && can;
    }

    private async Task<AcpConnection> OpenConversationAsync(CancellationToken ct)
    {
        try { return await TryConversationAsync(ct); }
        catch (IOException) when (_hasAnotherWay)
        {
            _hasAnotherWay = false;
            return await TryConversationAsync(ct);
        }
    }

    /// <summary>What is asked while it is still busy with the last request would be taken for more about that one. So it is let finish first, which is nearly always over before anybody has said something new.</summary>
    /// <returns>False when it never was, and had to be closed.</returns>
    private async Task<bool> IsDoneAsync(CancellationToken ct)
    {
        if (_after is not { } after) return true;
        await Task.WhenAny(after, Task.Delay(8000, ct));
        ct.ThrowIfCancellationRequested();
        var isDone = after.IsCompleted;
        if (!isDone)
        {
            await Task.WhenAny(TellToStopAsync(), Task.Delay(1000, ct));
            isDone = await Task.WhenAny(after, Task.Delay(4000, ct)) == after;
            ct.ThrowIfCancellationRequested();
            if (!isDone) _ = Close();
        }
        _after = null;
        return isDone;
    }

    private async Task<AcpConnection> TryConversationAsync(CancellationToken ct)
    {
        Task opening;
        lock (_life)
        {
            if (_disposed) throw new IOException("Windfall has let go of it.");
            if (_opening is { IsFaulted: true } || _connection is { Closed.IsCompleted: true }) _ = Close();
            if (_opening is null) Forgive(_opening = Task.Run(StartProgramAsync, CancellationToken.None));
            opening = _opening;
        }
        await opening.WaitAsync(ct);
        var connection = _connection ?? throw new IOException("It has closed.");

        if (_conversation is not null && !_startOver && _asked < _requestsPerConversation) return connection;
        if (_conversation is { } last)
        {
            IsOver(connection);
            _before = last;
        }
        // If this is stopped half-way, the old conversation must not be taken for the new one.
        (_startOver, _conversation, _after) = (false, null, null);
        Directory.CreateDirectory(_folder);
        await ToolsProgram.ReadyAsync(_toolsFile).WaitAsync(ct);
        // It is read anew with each conversation, and a command of the last one could have written in it.
        if (_asksBefore && BeforeAStep.Told(Beside, _toolsFile, _role) is null) _asksBefore = false;
        var wanted = new JsonObject
        {
            ["cwd"] = _folder,
            ["mcpServers"] = new JsonArray(new JsonObject
            {
                ["name"] = "windfall", ["command"] = _toolsFile, ["args"] = new JsonArray(), ["env"] = new JsonArray(new JsonObject { ["name"] = WindfallTools.RoleVariable, ["value"] = _role.ToString() })
            })
        };
        // Told this way, the rules take the place of its own for writing code, and stay when a long conversation is made shorter. For work that takes its time its own are good, and Windfall's are added.
        if (_takesRules) wanted["systemPrompt"] = _role == AssistantRole.Work
            ? new JsonObject { ["mode"] = "append", ["content"] = new JsonArray(Text((IsWoken ? AssistantPrompt.WorkRulesForOneThatIsWoken : AssistantPrompt.WorkRules) + (_withTheirSettings ? "" : TheirSkills.Told(_assistant.SkillFolders)))) }
            : new JsonObject { ["mode"] = "override", ["content"] = new JsonArray(Text(AssistantPrompt.Rules + (_assistant.Judges is not null && !_withTheirSettings ? AssistantPrompt.InDocuments : "") + (_assistant.HasServices && !_withTheirSettings ? AssistantPrompt.WithServices : "") + (_hearsMeanwhile ? AssistantPrompt.WhileAtWork : ""))) };
        if ((_role == AssistantRole.Work ? _assistant.AfreshForWork : _assistant.Afresh) is { } afresh && !_withTheirSettings) wanted["_meta"] = JsonNode.Parse(afresh);
        var opened = await connection.CallAsync("session/new", wanted, ct).WaitAsync(Patience, ct);
        var conversation = opened.At("sessionId").Text() ?? throw new IOException("It did not open a conversation.");
        (_asked, _knowsTheRules) = (0, _takesRules);
        KeepOptions(opened.At("configOptions") as JsonArray);
        _modes = opened.At("modes") as JsonObject;
        _conversation = conversation;
        _running.Clear();
        _toldOf.Clear();
        _ownModel = Option("model").At("currentValue").Text();
        Models = [.. Values(Option("model")).Select(v => new AssistantModel(v.Id, v.Name))];
        return connection;
    }

    // Assistants describe what can be chosen with the same few categories, whatever they call them.
    private JsonObject? Option(string category) => _options.OfType<JsonObject>().FirstOrDefault(o => o["category"].Text() == category && o["type"].Text() == "select");

    private static IEnumerable<JsonObject> Offered(JsonObject? option) =>
        (option?["options"] as JsonArray ?? []).OfType<JsonObject>().SelectMany(v => v["options"] is JsonArray group ? group.OfType<JsonObject>() : [v]);

    private static IEnumerable<(string Id, string Name)> Values(JsonObject? option) =>
        Offered(option).Where(v => v["value"].Text() is not null)
            .Select(v => (v["value"].Text()!, v["name"].Text() ?? v["value"].Text()!));

    /// <summary>
    /// Many have been told to go on without asking, for work with code where that is safe. It is not when what they read on the screen is somebody else's words.
    /// Looked at before every request, since they can change it themselves. One that offers it and does not do it is not used. One that has no such thing follows
    /// its own settings. One that has a second model judge each step, and asks when that says no, may do so: the user was asked about every harmless command otherwise.
    /// </summary>
    private async Task MakeItAskAsync(AcpConnection connection, CancellationToken ct)
    {
        var option = Option("mode");
        var offered = option is not null ? [.. Values(option).Select(v => v.Id)] : (_modes?["availableModes"] as JsonArray ?? []).Select(m => m.At("id").Text()).ToArray();
        // With the user's own settings it knows nothing of what stands on the screen, and has been allowed things for other work. Then nobody judges but the user.
        var judges = _assistant.Judges is { } own && offered.Contains(own) && !_withTheirSettings && (_asksBefore || !_assistant.AsksBefore) && MayJudge?.Invoke() == true ? own : null;
        _isJudged = judges is not null;
        if ((judges ?? AsksFirst.FirstOrDefault(m => offered.Contains(m))) is not { } mode || (option is not null ? option["currentValue"] : _modes?["currentModeId"]).Text() == mode) return;
        try
        {
            if (option?["id"].Text() is { } id)
                try
                {
                    var now = await connection.CallAsync("session/set_config_option", new JsonObject { ["sessionId"] = _conversation, ["configId"] = id, ["value"] = mode }, ct).WaitAsync(Patience, ct);
                    KeepOptions(now.At("configOptions") as JsonArray);
                    return;
                }
                catch (AcpException) when (_modes is not null) { /* It tells of the new way and knows only the old one. */ }
            await connection.CallAsync("session/set_mode", new JsonObject { ["sessionId"] = _conversation, ["modeId"] = mode }, ct).WaitAsync(Patience, ct);
            KeepMode(mode);
        }
        catch (AcpException ex) { throw new AssistantProblem($"{Name} could not be set to ask before it does something, so nothing was asked of it.", inner: ex); }
    }

    private void KeepMode(string mode)
    {
        if (_modes is { } modes) _modes = new JsonObject { ["availableModes"] = modes["availableModes"]?.DeepClone(), ["currentModeId"] = mode };
        if (Option("mode") is null) return;
        var options = (JsonArray)_options.DeepClone();
        foreach (var option in options.OfType<JsonObject>().Where(o => o["category"].Text() == "mode")) option["currentValue"] = mode;
        _options = options;
    }

    private async Task SetThoughtAsync(AcpConnection connection, Thought thought, CancellationToken ct)
    {
        var models = Values(Option("model")).Select(v => v.Id).ToArray();
        var model = _model is not null && models.Contains(_model) ? _model
            : thought == Thought.Quick ? Quickest.FirstOrDefault(models.Contains) ?? _ownModel
            : _ownModel;
        await ChooseAsync(connection, "model", model, ct);

        // Read again: another model can have other levels.
        var levels = Values(Option("thought_level")).Select(v => v.Id).ToArray();
        string[] wanted = thought == Thought.Quick ? ["low", "minimal", "none", "off", "medium"]
            // Claude's strongest does best at the level its maker recommends, and takes much longer above that.
            : _assistant.Id == "claude" ? ["default", "high"]
            : ["high", "xhigh", "max", "medium"];
        await ChooseAsync(connection, "thought_level", wanted.FirstOrDefault(w => levels.Contains(w, StringComparer.OrdinalIgnoreCase)), ct);
    }

    private async Task ChooseAsync(AcpConnection connection, string category, string? value, CancellationToken ct)
    {
        if (value is null || Option(category) is not { } option || option["id"].Text() is not { } id || option["currentValue"].Text() == value) return;
        try
        {
            var now = await connection.CallAsync("session/set_config_option", new JsonObject { ["sessionId"] = _conversation, ["configId"] = id, ["value"] = value }, ct)
                .WaitAsync(Patience, ct);
            KeepOptions(now.At("configOptions") as JsonArray);
        }
        catch (AcpException) { /* The plan does not include it, perhaps. It answers all the same. */ }
    }

    private void KeepOptions(JsonArray? options)
    {
        if (options is not null) _options = (JsonArray)options.DeepClone();
    }

    private void OnTold(string method, JsonObject parameters)
    {
        if (method == "quota/status_update") _plan = PlanLimit.Read(parameters, DateTimeOffset.Now, ModelInUse);
        if (method != "session/update" || parameters["update"] is not JsonObject update || parameters["sessionId"].Text() is not { } conversation || conversation != _conversation) return;
        // What comes after a stop is about something nobody waits for any more.
        var turn = _turn is { Stopped.IsCancellationRequested: false } going ? going : null;
        var kind = update["sessionUpdate"].Text();
        if (kind is "agent_message_chunk" or "agent_thought_chunk" or "tool_call" or "tool_call_update")
        {
            var isOver = turn is null ? _turn is null && _after is { IsCompleted: false } : !turn.GoesOn();
            if (isOver) turn = null;
            // The user has had the answer. What it begins on after that nobody has asked for, and nobody would see.
            if (isOver && kind == "tool_call")
            {
                Forgive(TellToStopAsync());
                Interlocked.Exchange(ref _hadMore, null)?.Invoke();
            }
        }
        switch (kind)
        {
            // Gemini tells what an answer has cost as soon as the last word of it is written, and is then busy with something of its own for three to five seconds more.
            case "usage_update" when _assistant.Id == "antigravity" && _role == AssistantRole.Talk && turn is { IsHeardOut: false }:
                turn.IsCounted();
                break;
            case "agent_message_chunk":
                var words = update["content"].At("text").Text();
                if (turn is null || string.IsNullOrEmpty(words)) break;
                var soFar = turn.Add(words, update["messageId"].Text());
                Writing?.Invoke(soFar);
                break;
            case "tool_call" or "tool_call_update":
                if (turn?.Add(update) is not { } begun) break;
                if (begun.Remark.Length > 0) Remarked?.Invoke(begun.Remark);
                if (begun.Own is { } own) Doing?.Invoke(own);
                break;
            case "async_task_spawned" when update["asyncTaskId"].Text() is { } id:
                _running[id] = (update["description"].Text() is { Length: > 0 } about ? about : update["name"].Text() ?? "a command", update["taskType"].Text() == "turn");
                if (_running[id].IsTurn && turn is not null) turn.IsToGoOn = false;
                turn?.HasBegun();
                // It was not asked about this one.
                turn?.AskAgain();
                Stepped?.Invoke(new StepSeen(id, true, _running[id].Name));
                break;
            case "async_task_progress":
                turn?.HasBegun();
                break;
            case "async_task_state_update" when update["asyncTaskId"].Text() is { } id && update["state"].Text() is "completed" or "failed" or "stopped":
                if (_running.TryRemove(id, out var was) && turn is not null)
                {
                    if (was.IsTurn) turn.HasFallen = update["state"].Text() == "failed";
                    // What is left after a turn of its own is asked about anew: the film is done, and the server it was shown with is not needed any more.
                    if (was.IsTurn)
                    {
                        turn.IsAskedWhy = false;
                        if (turn.EndsWaiting) turn.IsToGoOn = true;
                    }
                    else turn.IsToGoOn = (turn.IsHeld || turn.EndsWaiting) && update["state"].Text() != "stopped";
                }
                turn?.HasBegun();
                Stepped?.Invoke(new StepSeen(id, true, "", IsOver: true));
                break;
            case "current_mode_update" when update["currentModeId"].Text() is { } mode:
                KeepMode(mode);
                break;
            case "config_option_update":
                KeepOptions(update["configOptions"] as JsonArray);
                break;
        }
        if (update["toolCallId"].Text() is { Length: > 0 } call && turn?.Find(update) is { } step)
        {
            var seen = step.Seen(call) with { IsOver = update["status"].Text() is "completed" or "failed" };
            // Something has been done that Windfall was not told of first. From here on it asks before it does anything, also in the middle of a long piece of work, and if that cannot be then from the next request on.
            if (_asksBefore && seen.Acts && update["status"].Text() == "completed" && !_toldOf.ContainsKey(call))
            {
                (_asksBefore, _cannotAskBefore) = (false, true);
                if (_connection is { } on) Forgive(MakeItAskAsync(on, turn.Stopped));
            }
            Stepped?.Invoke(seen);
        }
    }

    private async Task<JsonNode?> OnAskedAsync(string method, JsonObject parameters)
    {
        if (method != "session/request_permission") return null;
        var turn = _turn;
        var options = (parameters["options"] as JsonArray ?? []).OfType<JsonObject>().ToArray();
        // A question left over from a conversation that has ended is nobody's to answer.
        if (turn is null || turn.Stopped.IsCancellationRequested || parameters["sessionId"].Text() is not { } conversation || conversation != _conversation || !turn.GoesOn()) return Outcome(null);

        var step = turn.Find(parameters["toolCall"] as JsonObject ?? []);
        var allowed = step.IsWindfalls;
        if (!allowed && MayDo is { } ask)
        {
            turn.IsAsking = true;
            var what = step.Outside();
            // That a connected service is asked about is Windfall's own doing and no doubt of its judge's. Gemini's judge looks at commands alone, and about each page the program asks without it (antigravity.google/docs/cli/permissions).
            var isDoubted = _isJudged && !(_assistant.AsksBefore && what.Kind is "read" or "search" or "fetch");
            try { allowed = await ask(step.Service is null ? what with { IsDoubted = isDoubted } : what, turn.Stopped); }
            catch (OperationCanceledException) { return Outcome(null); }
            finally { turn.IsAsking = false; }
            if (parameters["toolCall"].At("toolCallId").Text() is { Length: > 0 } id)
            {
                await Task.Run(() => Stepped?.Invoke(step.Seen(id) with { IsAllowed = allowed }));
                if (turn.Answered(id, allowed) is { } own) Doing?.Invoke(own);
            }
        }
        if (turn.Stopped.IsCancellationRequested) return Outcome(null);

        // "Always" is the user's to say and not Windfall's, so only this once is ever answered.
        var kind = allowed ? "allow_once" : "reject_once";
        return Outcome(options.FirstOrDefault(o => o["kind"].Text() == kind)?["optionId"].Text());

        static JsonObject Outcome(string? option) => new()
        {
            ["outcome"] = option is null ? new JsonObject { ["outcome"] = "cancelled" } : new JsonObject { ["outcome"] = "selected", ["optionId"] = option }
        };
    }

    /// <summary>One request and what came of it.</summary>
    private sealed class Turn(bool isCodex, bool isWork, CancellationToken stopped)
    {
        private readonly Dictionary<string, Step> _steps = [];
        private readonly Dictionary<string, string> _toldOf = [];
        private readonly StringBuilder _all = new(), _last = new();
        private readonly Lock _gate = new();
        private long _heardAt = Awake.Ms;
        private int _asking;
        private string? _message, _told;
        private string _before = "";
        private bool _isHeld, _hasBegun;

        public CancellationToken Stopped { get; } = stopped;

        public bool IsHeardOut { get; init; }

        /// <summary>True when the request is on its way, so that nothing said after it can come before it.</summary>
        public bool IsPut { get => _isPut; set => _isPut = value; }

        private volatile bool _isPut;

        /// <summary>True while the user is thinking about a question, which is no silence of the assistant's.</summary>
        public bool IsAsking { set { lock (_gate) { _asking += value ? 1 : -1; _heardAt = Awake.Ms; } } }

        public TimeSpan SilentFor { get { lock (_gate) return _asking > 0 ? TimeSpan.Zero : TimeSpan.FromMilliseconds(Awake.Ms - _heardAt); } }

        private readonly TaskCompletionSource<AssistantReply> _saidAll = new(TaskCreationOptions.RunContinuationsAsynchronously);
        private int _heard;

        /// <summary>The answer when it has said its last word, for one that lets that be known before it is ready for the next request.</summary>
        public Task<AssistantReply> SaidAll => _saidAll.Task;

        /// <summary>What it has written so far has been counted. A step it is about to take follows at once, and when none does that was the answer.</summary>
        public void IsCounted()
        {
            int heard;
            lock (_gate)
            {
                if (Said(_last).Length == 0) return;
                heard = _heard;
            }
            _ = Task.Delay(400).ContinueWith(_ =>
            {
                lock (_gate) if (_heard == heard && _asking == 0) _saidAll.TrySetResult(Reply());
            }, TaskScheduler.Default);
        }

        /// <summary>Something more has come, and what it said before that was not its last word.</summary>
        /// <returns>False when the answer has been given already. Nothing can change it then.</returns>
        public bool GoesOn()
        {
            lock (_gate)
            {
                if (_saidAll.Task.IsCompleted) return false;
                (_heard, _heardAt) = (_heard + 1, Awake.Ms);
                return true;
            }
        }

        /// <summary>True when something has gone on beside the request itself.</summary>
        public bool HasBegunSomething { get { lock (_gate) return _hasBegun; } }

        public void HasBegun() { lock (_gate) (_hasBegun, _heardAt) = (true, Awake.Ms); }

        /// <summary>It is asked why something it began is still going on, and what it says next is the answer.</summary>
        public void Ask() => _isAskedWhy = _isAnswering = true;

        public void AskAgain() => _isAskedWhy = _isAnswering = false;

        /// <summary>True when it has been asked why something it began is still going on.</summary>
        public bool IsAskedWhy { get => _isAskedWhy; set => _isAskedWhy = value; }

        /// <summary>True when what it says next is the answer to that.</summary>
        public bool IsAnswering { get => _isAnswering; set => _isAnswering = value; }

        /// <summary>True when it said that it waits. That is no news for the user, and not its last word.</summary>
        public bool IsWaiting { get { lock (_gate) return AssistantPrompt.SaysItWaits(_last.ToString()); } }

        /// <summary>True when that is the last it said.</summary>
        public bool EndsWaiting { get { lock (_gate) return AssistantPrompt.EndsWaiting(_last.ToString()); } }

        /// <summary>True when it has said no more than that it waits since it was last listened to.</summary>
        public bool HasSaidNothingSince { get { lock (_gate) return Said(_last).Length == 0 || AssistantPrompt.EndsWaiting(_last.ToString()); } }

        /// <summary>One that says so again and again is let be: nothing more will come of it.</summary>
        public string? TellNothingRuns()
        {
            _isToGoOn = false;
            return _timesTold++ < 2 ? AssistantPrompt.NothingIsRunning : null;
        }

        /// <summary>It has said something else since, and a word about waiting later on is a new one.</summary>
        public void HasGoneOn() => _timesTold = 0;

        private int _timesTold;

        /// <summary>True when it said that it rests.</summary>
        public bool Rests { get { lock (_gate) return isWork && AssistantPrompt.SaysItRests(_last.ToString()); } }

        private string Said(StringBuilder words) => isWork ? AssistantPrompt.WithoutWaiting(words.ToString()) : words.ToString().Trim();

        /// <summary>True when what it waited for has ended and it has not gone on yet.</summary>
        public bool IsToGoOn { get => _isToGoOn; set => _isToGoOn = value; }

        public bool IsHeld { get { lock (_gate) return _isHeld; } }

        /// <summary>True when something went wrong in what it did by itself afterwards.</summary>
        public bool HasFallen { get => _hasFallen; set => _hasFallen = value; }

        private volatile bool _hasFallen, _isAskedWhy, _isAnswering, _isToGoOn;

        /// <summary>It has said its last word for now, and something it began is still going on.</summary>
        public void Hold() { lock (_gate) (_isHeld, _heardAt) = (true, Awake.Ms); }

        /// <summary>What it has said is its answer only if nothing comes after it.</summary>
        /// <returns>What that was.</returns>
        public string PutAside()
        {
            lock (_gate)
            {
                var said = Said(_last);
                if (said.Length > 0) _before = said;
                _last.Clear();
                return said;
            }
        }

        /// <summary>Something the user says while it waits.</summary>
        /// <returns>False when it does not wait any more.</returns>
        public bool Say(string text)
        {
            lock (_gate)
            {
                if (!_isHeld) return false;
                _told = _told is null ? text : $"{_told}\n\n{text}";
                return true;
            }
        }

        public bool IsTold { get { lock (_gate) return _told is not null; } }

        /// <summary>It does not wait any more.</summary>
        /// <returns>What the user said meanwhile.</returns>
        public string? LetGo()
        {
            lock (_gate)
            {
                var told = _told;
                (_isHeld, _told, _heardAt) = (false, null, Awake.Ms);
                return told;
            }
        }

        /// <param name="message">Which message the words are part of, from those that tell.</param>
        public string Add(string words, string? message = null)
        {
            lock (_gate)
            {
                _heardAt = Awake.Ms;
                // The answer to something said at the last moment comes right after the answer to the request.
                if (message is not null && _message is not null && message != _message)
                    foreach (var text in new[] { _all, _last }.Where(t => t.Length > 0)) text.Append("\n\n");
                _message = message ?? _message;
                _all.Append(words);
                return _last.Append(words).ToString();
            }
        }

        /// <returns>
        /// When it has begun on something new: what it said before that, and what to show when it is not one of Windfall's tools.
        /// </returns>
        public (string Remark, OwnStep? Own)? Add(JsonObject update)
        {
            lock (_gate)
            {
                var id = update["toolCallId"].Text() ?? string.Empty;
                var isNew = !_steps.ContainsKey(id);
                var step = Keep(update);
                // What a command is, and what it is for, is told a little after that there is one. One that takes minutes has nothing else to show for it.
                var own = step.IsCommand ? update["status"].Text() is "completed" or "failed" ? null : Told(id, step)
                    // Its own housekeeping is nothing to show, and "Terminal" tells nobody anything: what they asked for goes on being shown.
                    : !isNew ? null : step.Service is { } service ? new OwnStep(service.What, false, true) : step.IsWindfalls || step.Title.Length == 0 || step.Kind is "other" or "think" or "execute" ? null : new OwnStep(step.Title, false, true);
                return isNew ? (step.Remark, own) : own is null ? null : ("", own);
            }
        }

        public Step Find(JsonObject call) { lock (_gate) return Keep(call); }

        /// <summary>What to show of a command they were asked about, now that they have answered. After a no there is nothing, not even when it is told that it is over.</summary>
        public OwnStep? Answered(string id, bool isAllowed)
        {
            lock (_gate)
            {
                if (!_steps.TryGetValue(id, out var step) || !step.IsCommand) return null;
                if (isAllowed) return Told(id, step);
                _refused.Add(id);
                return null;
            }
        }

        private readonly HashSet<string> _refused = [];

        // The command itself is told first, and what it is for a moment later.
        private OwnStep? Told(string id, Step step)
        {
            if (step.Input is not { Count: > 0 } || _refused.Contains(id)) return null;
            var purpose = step.Purpose;
            if (_toldOf.TryGetValue(id, out var before) && (purpose.Length == 0 || purpose == before)) return null;
            _toldOf[id] = purpose;
            return new OwnStep(purpose, true, step.IsBeside);
        }

        private Step Keep(JsonObject call)
        {
            _heardAt = Awake.Ms;
            // Without a number of its own nothing said before can be about this one.
            if (call["toolCallId"].Text() is not { Length: > 0 } id) return Begun().With(call);
            return _steps[id] = (_steps.GetValueOrDefault(id) ?? Begun()).With(call);

            // "I'll open it now" was said before the work and is not the answer.
            Step Begun()
            {
                var step = new Step(isCodex) { Remark = Said(_last) };
                _last.Clear();
                return step;
            }
        }

        public AssistantReply Reply()
        {
            lock (_gate)
            {
                var tools = _steps.Values.Select(s => s.Tool).OfType<string>().ToArray();
                var text = Said(_last) is { Length: > 0 } last ? last : _before.Length > 0 ? _before : tools.Length == 0 ? Said(_all) : "";
                return new AssistantReply(text, tools.Any(t => t is "desktop_act_batch" or "desktop_macro_run" or "desktop_overlay_guide"), tools.Contains("desktop_show_card"), Rests);
            }
        }
    }

    /// <summary>A tool the assistant uses. What is known about it arrives bit by bit.</summary>
    private sealed partial record Step(bool IsCodex, string Name = "", string Title = "", string Kind = "other", JsonObject? Input = null, string Place = "")
    {
        /// <summary>What was said just before it, and after what was done before that.</summary>
        public string Remark { get; init; } = "";

        private static readonly JsonSerializerOptions AsItIs = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

        /// <summary>The name of the Windfall tool this is, or null when it is something else. The title is the assistant's own text and proves nothing.</summary>
        public string? Tool => Named is { } name && WindfallTools.Names.Contains(name) ? name : null;

        private string? Named =>
            // Codex gives no name, and wraps what every such tool is given in the same three. From others it would be the model's own words.
            IsCodex && Name.Length == 0 && Input is { Count: 3 } codex && codex["server"]?.ToString() == "windfall" && codex.ContainsKey("arguments") ? codex["tool"].Text()
            : Name == "call_mcp_tool" && Input?["ServerName"]?.ToString() is "windfall" or "windfall_windfall" ? Input["ToolName"].Text()
            : Prefixed().Match(Name) is { Success: true } match ? match.Groups["tool"].Value
            : null;

        public bool IsWindfalls => Tool is not null;

        public bool IsCommand => Kind == "execute" && !IsWindfalls && Service is null;

        /// <summary>What a command is for, in the assistant's own words, such as "Looking for devices on your network". Empty when it says nothing about that, or something that is not to be seen.</summary>
        public string Purpose
        {
            get
            {
                // Signs that cannot be seen can make it look like something else.
                var said = PlainWords.WithoutHidden(Input?["description"].Text() ?? "");
                return SecretFields.MayHold(said) ? "" : said;
            }
        }

        /// <summary>Whether they can use the computer meanwhile. A command that starts a program, or works in one they have open, needs it for itself.</summary>
        public bool IsBeside => (Input?["command"] ?? Input?["CommandLine"] ?? Input?["cmd"])?.ToString() is { } command && !NeedsTheScreen().IsMatch(command);

        // "Explorer" is also a place in the registry, and LibreOffice can work without a window.
        [GeneratedRegex(@"ComObject|ActiveObject|InvokeMember|Start-Process|Invoke-Item|SendKeys|AppActivate|SetCursorPos|mouse_event|SendInput|(?<![\w\\-])(?:start|ii|saps|explorer|wscript|cscript|excel|winword|powerpnt|outlook)(?![\w\\-])|\\(?:explorer|wscript|cscript|excel|winword|powerpnt|outlook)\.exe|(?<![\w-])soffice(?!.*--headless)", RegexOptions.IgnoreCase | RegexOptions.Singleline | RegexOptions.CultureInvariant)]
        private static partial Regex NeedsTheScreen();

        // mcp__windfall__desktop_inspect (Claude, Codex), windfall-desktop_inspect (Copilot), windfall_desktop_inspect (OpenCode), windfall__desktop_inspect (Goose)
        [GeneratedRegex(@"^(?:mcp_+)?windfall[-_./:]+(?<tool>desktop_[a-z_]+)$")]
        private static partial Regex Prefixed();

        /// <summary>
        /// What is done in a service the user has connected in Claude, such as "Google Calendar: list events", what kind of thing that is, and whether a spoken yes is too little for it,
        /// as it is for what costs money, for what is not understood and for what they cannot see. Null for everything else.
        /// </summary>
        public (string What, string Kind, bool IsSerious, bool IsUnseen)? Service
        {
            get
            {
                if (Connected().Match(Name) is not { Success: true } match) return null;
                var (service, tool) = (match.Groups["service"].Value.Replace('_', ' '), string.Join(' ', Words().Matches(match.Groups["tool"].Value).Select(w => w.Value.ToLowerInvariant())));
                // Some say the name of the service once more: "slack_read_channel".
                var does = tool.StartsWith($"{service} ", StringComparison.OrdinalIgnoreCase) ? tool[(service.Length + 1)..] : tool;
                var isUnseen = Input is null || Points(Input);
                return Deletes().IsMatch(does) ? ($"{service}: {does}", "delete", false, isUnseen)
                    : Reads().IsMatch(does) && !Changes().IsMatch(does) ? ($"{service}: {does}", "search", false, false)
                    : ($"{service}: {does}", "other", !Everyday().IsMatch(does) || Weighs().IsMatch(does) || isUnseen, isUnseen);
            }
        }

        // A letter, an event or a draft that is told by its number is not to be seen in the question.
        private static bool Points(JsonNode? node) => node switch
        {
            JsonObject parts => parts.Any(p => Number().IsMatch(p.Key) ? Plain(p.Value) is not ("" or "primary") : Points(p.Value)),
            JsonArray list => list.Any(Points),
            _ => false
        };

        // id, draftId, message_ids, task_gid, issueIdOrKey, issue_number, and thread_ts, which is how Slack counts. "primary" is one's own calendar.
        [GeneratedRegex("(?i:(?:^|[_-])(?:(?:uu|gu|g|u)?ids?|ts|numbers?)$)|[a-zA-Z0-9](?:I[Dd]|[GU][Uu]?[Ii][Dd]|Ts|Number)(?:[sS]|OrKey)?$")]
        private static partial Regex Number();

        // mcp__claude_ai_Google_Calendar__list_events. The name is Claude Code's own.
        [GeneratedRegex("^mcp__claude_ai_(?<service>.+?)__(?<tool>.+)$")]
        private static partial Regex Connected();

        [GeneratedRegex(@"\p{Lu}?[\p{Ll}\p{N}]+|\p{Lu}+(?!\p{Ll})")]
        private static partial Regex Words();

        // What it says about itself is not told here, only what it is called. One that is not understood is asked about.
        [GeneratedRegex("^(?:get|list|search|read|find|fetch|count|view|show|describe|lookup)\\b| search$")]
        private static partial Regex Reads();

        [GeneratedRegex(@"\b(?:delet|remov|trash|eras|purg|empty|clear)\w*")]
        private static partial Regex Deletes();

        [GeneratedRegex(@"^(?:send|reply|respond|forward|create|make|draft|add|insert|update|edit|write|save|copy|move|rename|label|mark|archive|post|comment|react|suggest|download|schedule|untrash|unmark|unlabel)\b")]
        private static partial Regex Everyday();

        // It costs money, lets somebody in, or can be anything at all.
        [GeneratedRegex(@"\b(?:pay|paid|purchas|buy|order|charg|refund|invoic|transfer|subscri|checkout|price|coupon|money|fund|bill|permission|access|collaborat|member|key|token|secret|password|webhook|shar(?!epoint)|invit|api|request)\w*")]
        private static partial Regex Weighs();

        [GeneratedRegex(@"\b(?:and|or|then|create|make|add|insert|update|edit|change|set|save|write|send|reply|respond|forward|post|publish|invite|delete|remove|trash|clear|move|archive|mark|apply|run|execute|trigger|start|stop|cancel|upload|import|export|copy|replace|reset|grant|revoke|assign|pay|charge|refund)\b|\bshar(?:e|ing)")]
        private static partial Regex Changes();

        public Step With(JsonObject call) => this with
        {
            Name = Or(call["_meta"].At("claudeCode").At("toolName"), Or(call["name"], Name)),
            Title = Or(call["title"], Title),
            Kind = Or(call["kind"], Kind),
            Input = call["rawInput"] as JsonObject is { Count: > 0 } input ? (JsonObject)input.DeepClone() : Input,
            Place = Or((call["locations"] as JsonArray)?.OfType<JsonObject>().FirstOrDefault()?["path"], Place)
        };

        // Said again without words is not taken back.
        private static string Or(JsonNode? now, string before) => now.Text() is { Length: > 0 } text ? text : before;

        public StepSeen Seen(string id) => new(id, Tool is null && Service is null && Kind is "execute" or "edit" or "delete" or "move", Input?.ToJsonString(AsItIs) ?? $"{Title}\n{Place}");

        /// <summary>What the user is asked about. Everything that decides what happens has to be in it: a title can say something else.</summary>
        public OutsideStep Outside()
        {
            if (Service is { } service)
                // A line of its own for each thing, as in a letter, with a text of several lines last, or it would have who gets it out of sight. It is set in, so that it
                // cannot look like one of them.
                return new OutsideStep(service.Kind, string.Join('\n', [service.What, .. (Input ?? []).Select(p => $"{p.Key}: {Plain(p.Value).Replace("\n", "\n    ")}").OrderBy(line => line.Contains('\n')).ThenBy(line => line.Length)]), service.IsSerious)
                    { Name = service.What, Said = service.IsUnseen && Remark.Length > 0 ? Remark : null };
            string? Given(params string[] names) => names.Select(n => Input?[n]?.ToString()).FirstOrDefault(v => !string.IsNullOrWhiteSpace(v));
            var what = Kind switch
            {
                "execute" => Given("CommandLine", "command", "cmd"),
                "fetch" => Given("url", "Url", "URL"),
                "edit" or "delete" or "move" or "read" => Place.Length > 0 ? Place : Given("file_path", "path", "Path", "TargetFile"),
                _ => null
            };
            var said = what ?? (Title.Length > 0 ? Title : Name);
            // The same words do different things in different places.
            if (Kind == "execute" && what is not null && Given("Cwd", "cwd", "workdir") is { } place) said = $"{said}\n(in {place})";
            // "python" is not all there is to know when a script came along with it.
            var isAll = Input is null || (what is not null && !Input.Any(p => p.Key.ToLowerInvariant() is "args" or "arguments" or "argv" or "script" or "code" or "env" or "input" or "stdin" or "method" or "headers" or "body" or "data"));
            return new OutsideStep(Kind, isAll ? said : $"{said}\n{Input!.ToJsonString(AsItIs)}".Trim());
        }

        private static string Plain(JsonNode? value) => value switch
        {
            null => "",
            JsonValue => value.ToString(),
            JsonArray list when list.All(v => v is JsonValue) => string.Join(", ", list.Select(v => v!.ToString())),
            _ => value.ToJsonString(AsItIs)
        };
    }

    /// <param name="which">Only this one, when another can have taken its place meanwhile.</param>
    /// <returns>Done when the program has ended.</returns>
    private Task Close(Line? which = null)
    {
        AcpConnection? connection;
        Line? line;
        lock (_life)
        {
            if (which is not null && _line != which) return Task.CompletedTask;
            (connection, line) = (_connection, _line);
            (_connection, _line, _opening, _conversation, _before) = (null, null, null, null, null);
            _running.Clear();
        }
        return connection is null || line is null ? Task.CompletedTask : End(connection, line);
    }

    // Its input is closed, which is how it is told to end, and then it has a moment to do so. Each on its own, since closing has to wait for a program that does not read.
    private static Task End(AcpConnection connection, Line line)
    {
        Forgive(Task.Run(connection.Dispose));
        var ended = Task.Run(line.Program.Dispose);
        Forgive(ended);
        return ended;
    }

    private async Task LetGo()
    {
        Task? opening;
        lock (_life) (_disposed, opening) = (true, _opening);
        await Close();
        // One that was being started is ended by whoever started it.
        if (opening is not null) await Task.WhenAny(opening);
    }

    public async ValueTask DisposeAsync()
    {
        await Task.WhenAny(TellToStopAsync(), Task.Delay(500));
        await Task.WhenAny(LetGo(), Task.Delay(TimeSpan.FromSeconds(4)));
    }

    public void Dispose() => Task.WaitAny(LetGo(), Task.Delay(TimeSpan.FromSeconds(4)));

    internal static Line Start(Assistant assistant, string folder, AssistantRole role)
    {
        Directory.CreateDirectory(folder);
        var straight = AssistantCatalog.Straight(assistant);
        var start = new ProcessStartInfo(straight?.Node ?? assistant.File)
        {
            WorkingDirectory = folder, UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
        };
        foreach (var argument in straight is { } its ? [its.Script] : assistant.Arguments) start.ArgumentList.Add(argument);
        if (assistant.AskFirst is { } told) start.Environment[told.Name] = told.Value;
        // Somebody who has already said which one to use has a reason for it.
        if (assistant.Uses is { } uses) start.Environment.TryAdd(uses.Name, uses.Value);
        // Claude Code gives Windfall's tools 30 seconds to start, and does without them for the whole conversation after that (code.claude.com/docs/en/mcp).
        // A slow computer that has just been switched on needs longer. The first answer waits for them, so a fast one loses nothing.
        if (assistant.Id == "claude") start.Environment.TryAdd("MCP_TIMEOUT", "120000");
        if (assistant.Id == "codex") start.Environment["CODEX_CONFIG"] = AssistantCatalog.CodexSettings(start.Environment.TryGetValue("CODEX_CONFIG", out var theirs) ? theirs : null);
        AssistantCatalog.LetFindItsOwn(start);
        AssistantCatalog.LetKeepItsOwn(start);
        var process = Process.Start(start) ?? throw new IOException("Windows did not start it.");
        if (role == AssistantRole.Work) GiveWay(process);
        // What it writes to its log has to go somewhere, or it stops when the pipe is full.
        process.ErrorDataReceived += (_, _) => { };
        process.BeginErrorReadLine();
        return new Line(process.StandardInput.BaseStream, process.StandardOutput.BaseStream, new Running(process), straight is { } used ? () => LetGoOf(used.Script) : null);
    }

    /// <summary>A film that is put together takes all the computer has. What the user does themselves goes first, and everything this one starts is given the same place in the line by Windows.</summary>
    private static void GiveWay(Process process)
    {
        try { process.PriorityClass = ProcessPriorityClass.BelowNormal; }
        catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception) { /* Then it works as it did before. */ }
    }

    // Something in it can have been damaged or taken away. Without its script it counts as not being here, and is fetched again.
    private static void LetGoOf(string script)
    {
        try { File.Delete(script); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* It is tried once more, then. */ }
    }

    private sealed class Running(Process process) : IDisposable
    {
        public void Dispose()
        {
            // One that ends by itself leaves alone what it has opened for the user. Npx and its kind start the real program as a child of their own.
            try { if (!process.WaitForExit(1500)) process.Kill(entireProcessTree: true); }
            catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception or AggregateException) { /* It ended by itself just now. */ }
            process.Dispose();
        }
    }
}
