namespace Windfall.Core.Assistants;

/// <summary>What became of something said while the assistant worked.</summary>
public enum Said
{
    /// <summary>It has heard it.</summary>
    Heard,
    /// <summary>Nothing was going on, or it is one that cannot be told. It has to be asked.</summary>
    NotHeard,
    /// <summary>The work was stopped at that moment, or something else was asked, and that is what counts.</summary>
    Overtaken
}

/// <summary>Which assistant to use. Two that are equal can share the same running program.</summary>
public sealed record AssistantChoice(string? Id = null, string? Command = null, string? Model = null);

/// <summary>
/// The assistant in use: has it ready when the user begins to talk, gives it one request at a time, and lets it go when it has not been
/// needed for a while.
/// </summary>
public sealed class AssistantDesk : IAsyncDisposable, IDisposable
{
    private readonly string _toolsFile, _folder;
    private readonly Func<AssistantChoice> _choice;
    private readonly Func<AssistantChoice, Assistant?> _find;
    private readonly Func<Assistant, string, AssistantClient.Line>? _start;
    private readonly TimeSpan _restAfter;
    private readonly Timer _rest;

    // Held for a moment at a time, for a stop has to get through at once: nothing is started, looked for or told while it is.
    private readonly Lock _gate = new();
    private (AssistantChoice Choice, AssistantClient Client)? _current;
    private CancellationTokenSource? _request;
    // Who the request was put to, once that is known.
    private AssistantClient? _askedOf;
    private int _preparing;
    private bool _disposed;

    /// <param name="choice">What the user has chosen, asked for anew each time.</param>
    public AssistantDesk(string toolsFile, string folder, Func<AssistantChoice> choice, Func<AssistantChoice, Assistant?>? find = null,
        Func<Assistant, string, AssistantClient.Line>? start = null, TimeSpan? restAfter = null)
    {
        (_toolsFile, _folder, _choice, _start) = (toolsFile, folder, choice, start);
        _find = find ?? (c => AssistantCatalog.Choose(c.Id, c.Command));
        _restAfter = restAfter ?? TimeSpan.FromMinutes(20);
        _rest = new Timer(_ => Rest());
    }

    /// <summary>Asked before the assistant does something by itself, such as running a command.</summary>
    public Func<string, OutsideStep, CancellationToken, Task<bool>>? MayDo { get; init; }

    /// <summary>Whether it may judge by itself what is safe, for those that can.</summary>
    public Func<bool>? MayJudge { get; init; }

    /// <summary>Finds out whether somebody is signed in to it without starting it, or null when that cannot be told.</summary>
    public Func<Assistant, CancellationToken, Task<bool?>>? IsSignedIn { get; init; }

    /// <summary>Whether it may go on waiting when nobody has needed it for a while. Otherwise it is let go, and the next request has to wait until it has been started.</summary>
    public Func<bool>? MayStay { get; init; }

    /// <summary>What the assistant is doing by itself, in its own words.</summary>
    public Action<OwnStep>? Doing { get; init; }

    /// <summary>The answer so far.</summary>
    public Action<string>? Writing { get; init; }

    /// <summary>What it said before it went on with the work.</summary>
    public Action<string>? Remarked { get; init; }
    public Action<StepSeen>? Stepped { get; init; }

    public bool IsBusy { get { lock (_gate) return _request is not null; } }

    /// <summary>The one that is asked just now.</summary>
    public string? NameOfAsked { get { lock (_gate) return _askedOf?.Name; } }

    /// <summary>Goes off when what the assistant is doing just now is stopped or replaced.</summary>
    public CancellationToken Stopping { get { lock (_gate) return _request?.Token ?? CancellationToken.None; } }

    /// <summary>From its next step on it asks, also in the middle of what it does.</summary>
    public void AskFromNowOn()
    {
        AssistantClient? client;
        lock (_gate) client = _askedOf;
        client?.AskFromNowOn();
    }

    /// <summary>Starts the program in the background. Nobody waits for it, so what goes wrong is told when something is asked.</summary>
    public void GetReady() => _ = Task.Run(ModelsAsync);

    /// <summary>
    /// How long it may take before it has heard something that is said while it works. Mostly that takes no time at all. In the first seconds, on a computer that had much to do,
    /// it took 8.5 seconds, and giving up then costs all that was asked before.
    /// </summary>
    internal TimeSpan HearsWithin { get; init; } = TimeSpan.FromSeconds(45);

    /// <summary>Tells the assistant something while it works, so that it can answer or change what it does without beginning again.</summary>
    /// <param name="cannotHear">True while it waits for an answer from the user, and hears nothing until then.</param>
    /// <param name="isAsking">True while it asks the user something that was not there when this was said. As long as they think about it, this waits too.</param>
    public async Task<Said> TellAsync(string text, Func<bool>? cannotHear = null, Func<bool>? isAsking = null)
    {
        CancellationTokenSource? request;
        lock (_gate) request = _request;
        if (request is null) return Said.NotHeard;
        try
        {
            while (IsGoingOn(out var client))
            {
                if (client?.CanBeTold(request.Token) is { } can)
                {
                    var isHeard = can && await client.TellAsync(text, request.Token, HearsWithin, cannotHear, isAsking);
                    return request.IsCancellationRequested ? Said.Overtaken : isHeard ? Said.Heard : Said.NotHeard;
                }
                // What was asked is still on its way there: the screen is read, or a conversation is opened first. That is no reason to forget it for what is said now.
                await Task.Delay(25, request.Token);
            }
            return request.IsCancellationRequested ? Said.Overtaken : Said.NotHeard;
        }
        catch (OperationCanceledException) { return Said.Overtaken; }

        bool IsGoingOn(out AssistantClient? client)
        {
            lock (_gate)
            {
                client = _askedOf;
                return _request == request;
            }
        }
    }

    /// <summary>Asks. Something asked while an answer is on its way takes its place.</summary>
    /// <param name="make">Puts the request together. Done when it can already be stopped, so that a stop while the screen is being read is not lost.</param>
    /// <param name="begun">Called as soon as it can be told something, and before anything takes time.</param>
    /// <exception cref="OperationCanceledException">It was stopped, or something else was asked.</exception>
    public async Task<(string Name, AssistantReply Reply)> AskAsync(Func<AssistantRequest> make, Action? begun = null)
    {
        var mine = new CancellationTokenSource();
        CancellationTokenSource? before;
        lock (_gate) (before, _request, _askedOf) = (_request, mine, null);
        // What it asked is over before anybody else has something to say about it.
        before?.Cancel();
        begun?.Invoke();
        try
        {
            var client = Client(mine) ?? throw Missing(_choice());
            var request = make();
            mine.Token.ThrowIfCancellationRequested();
            return (client.Name, await client.AskAsync(request, mine.Token));
        }
        // It went wrong, but only after it was stopped, and then there is nobody to tell.
        catch (AssistantProblem) when (mine.IsCancellationRequested) { throw new OperationCanceledException(mine.Token); }
        finally
        {
            lock (_gate)
            {
                if (_request == mine) (_request, _askedOf) = (null, null);
                RestLater();
            }
        }
    }

    internal static AssistantProblem Missing(AssistantChoice choice) =>
        !string.IsNullOrWhiteSpace(choice.Command) ? new AssistantProblem("The assistant in your configuration file was not found.")
        : !string.IsNullOrWhiteSpace(choice.Id) ? new AssistantProblem($"{AssistantCatalog.NameOf(choice.Id)} was not found on this computer. Choose another in the settings.") { ChosenIsGone = true }
        : new AssistantProblem("Windfall needs an AI for this. Connect the one you already have.") { NothingInstalled = true };

    /// <summary>Stops what is being done, if anything is.</summary>
    public void Cancel()
    {
        CancellationTokenSource? request;
        lock (_gate) request = _request;
        request?.Cancel();
    }

    /// <summary>What has been said so far is forgotten.</summary>
    public void StartOver()
    {
        lock (_gate) _current?.Client.StartOver();
    }

    /// <inheritdoc cref="AssistantClient.WasToldOf"/>
    public void WasToldOf(string id)
    {
        lock (_gate) _current?.Client.WasToldOf(id);
    }

    /// <summary>The models of the assistant in use, which has to be started to tell.</summary>
    public async Task<IReadOnlyList<AssistantModel>> ModelsAsync()
    {
        try { return await ReadyAsync(); }
        catch (Exception ex) when (ex is AssistantProblem or ObjectDisposedException) { return []; /* Told when something is asked. */ }
    }

    /// <summary>The same, and what is wrong is told.</summary>
    /// <exception cref="AssistantProblem">It could not be started, or nobody is signed in to it.</exception>
    public async Task<IReadOnlyList<AssistantModel>> ReadyAsync()
    {
        lock (_gate) _preparing++;
        try
        {
            if (Client() is not { } client) throw Missing(_choice());
            await client.PrepareAsync();
            return client.Models;
        }
        finally
        {
            lock (_gate)
            {
                _preparing--;
                RestLater();
            }
        }
    }

    /// <summary>How much of the user's plan is used just now. Empty for an assistant that does not tell, or that has not been started.</summary>
    public async Task<IReadOnlyList<PlanLimit>> PlanAsync()
    {
        AssistantClient? client;
        lock (_gate) client = _current?.Client;
        return client is null ? [] : await client.PlanAsync();
    }

    /// <param name="request">What it is wanted for, so that it is known who to stop if another assistant is chosen meanwhile.</param>
    private AssistantClient? Client(CancellationTokenSource? request = null)
    {
        var choice = _choice();
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            if (_current is { } current && current.Choice == choice)
            {
                RestLater();
                return Asked(current.Client);
            }
        }

        if (_find(choice) is not { } assistant) return null;
        var client = new AssistantClient(assistant, _toolsFile, _folder, choice.Model, start: _start)
        {
            MayDo = async (step, ct) => MayDo is { } ask && await ask(assistant.Name, step, ct), MayJudge = MayJudge, IsSignedIn = IsSignedIn
        };
        client.Doing += what => Doing?.Invoke(what);
        client.Writing += text => Writing?.Invoke(text);
        client.Remarked += text => Remarked?.Invoke(text);
        client.Stepped += step => Stepped?.Invoke(step);

        AssistantClient? old;
        CancellationTokenSource? orphan;
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            // Somebody else was quicker. This one has not been started, so there is nothing to clear away.
            if (_current is { } other && other.Choice == choice) return Asked(other.Client);
            old = _current?.Client;
            // What the old one is working on ends with it. What has come since is for the new one.
            orphan = old is not null && _askedOf == old ? _request : null;
            _current = (choice, client);
            Asked(client);
            RestLater();
        }
        orphan?.Cancel();
        if (old is not null) _ = old.DisposeAsync().AsTask();
        return client;

        AssistantClient Asked(AssistantClient of)
        {
            if (request is not null && _request == request) _askedOf = of;
            return of;
        }
    }

    private void RestLater() { if (!_disposed) _rest.Change(_restAfter, Timeout.InfiniteTimeSpan); }

    private void Rest()
    {
        var mayStay = MayStay?.Invoke() == true;
        AssistantClient? client;
        lock (_gate)
        {
            if (_disposed) return;
            if (_request is not null || _preparing > 0) { RestLater(); return; }
            client = _current?.Client;
            if (mayStay) RestLater();
            else _current = null;
        }
        if (client is null) return;
        if (mayStay) _ = BeginAnewAsync(client);
        else _ = client.DisposeAsync().AsTask();
    }

    private static async Task BeginAnewAsync(AssistantClient client)
    {
        try { await client.BeginAnewAsync(); }
        catch (Exception ex) when (ex is AssistantProblem or ObjectDisposedException) { /* Told when something is asked. */ }
    }

    private AssistantClient? End()
    {
        AssistantClient? client;
        CancellationTokenSource? request;
        lock (_gate)
        {
            _disposed = true;
            (client, _current, request) = (_current?.Client, null, _request);
        }
        _rest.Dispose();
        request?.Cancel();
        return client;
    }

    public async ValueTask DisposeAsync() { if (End() is { } client) await client.DisposeAsync(); }

    /// <summary>For when Windfall itself is ending: the assistant's program has ended when this returns.</summary>
    public void Dispose() => End()?.Dispose();

    /// <summary>Windfall.Mcp.exe, which gives the assistant its hands: beside Windfall, where the installers put it, or where it is built.</summary>
    public static string ToolsFile(string programFolder)
    {
        string[] places =
        [
            Path.Combine(programFolder, "Windfall.Mcp.exe"),
            Path.GetFullPath(Path.Combine(programFolder, "..", "mcp", "Windfall.Mcp.exe")),
            Path.GetFullPath(Path.Combine(programFolder, "..", "..", "..", "..", "Windfall.Mcp", "bin", Path.GetFileName(Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(programFolder))) ?? "Release", "net10.0", "Windfall.Mcp.exe"))
        ];
        return places.FirstOrDefault(File.Exists) ?? places[0];
    }
}
