namespace Windfall.Core.Assistants;

/// <summary>Which assistant to use. Two that are equal can share the same running program.</summary>
public sealed record AssistantChoice(string? Id = null, string? Command = null, string? Model = null);

/// <summary>
/// The assistant in use: has it ready when the user begins to talk, gives it one request at a time, and lets it go when it has not been
/// needed for a while.
/// </summary>
public sealed class AssistantDesk : IAsyncDisposable
{
    private readonly string _toolsFile, _folder;
    private readonly Func<AssistantChoice> _choice;
    private readonly Func<AssistantChoice, Assistant?> _find;
    private readonly Func<Assistant, string, AssistantClient.Line>? _start;
    private readonly TimeSpan _restAfter;
    private readonly Timer _rest;
    private readonly Lock _gate = new();

    private (AssistantChoice Choice, AssistantClient Client)? _current;
    private CancellationTokenSource? _request;

    /// <param name="choice">What the user has chosen, asked for anew each time.</param>
    public AssistantDesk(string toolsFile, string folder, Func<AssistantChoice> choice, Func<AssistantChoice, Assistant?>? find = null,
        Func<Assistant, string, AssistantClient.Line>? start = null, TimeSpan? restAfter = null)
    {
        (_toolsFile, _folder, _choice, _start) = (toolsFile, folder, choice, start);
        _find = find ?? (c => AssistantCatalog.Choose(c.Id, c.Command));
        _restAfter = restAfter ?? TimeSpan.FromMinutes(20);
        _rest = new Timer(_ => { if (!IsBusy) Drop(); });
    }

    /// <summary>Asked before the assistant does something by itself, such as running a command.</summary>
    public Func<string, OutsideStep, CancellationToken, Task<bool>>? MayDo { get; init; }

    /// <summary>What the assistant is doing by itself, in its own words.</summary>
    public Action<string>? Doing { get; init; }

    /// <summary>The answer so far.</summary>
    public Action<string>? Writing { get; init; }

    public bool IsBusy => _request is not null;

    /// <summary>Starts the program in the background. Nobody waits for it, so what goes wrong is told when something is asked.</summary>
    public void GetReady() => _ = Task.Run(async () =>
    {
        if (Client() is not { } client) return;
        try { await client.PrepareAsync(); }
        catch (Exception ex) when (ex is AssistantProblem or ObjectDisposedException) { /* Told when it matters. */ }
    });

    /// <summary>Asks. Something asked while an answer is on its way takes its place.</summary>
    /// <exception cref="OperationCanceledException">It was stopped, or something else was asked.</exception>
    public async Task<(string Name, AssistantReply Reply)> AskAsync(AssistantRequest request)
    {
        var client = Client() ?? throw new AssistantProblem(
            "Windfall needs an assistant for this, such as Antigravity, GitHub Copilot or Claude Code.") { NothingInstalled = true };
        var mine = new CancellationTokenSource();
        CancellationTokenSource? before;
        lock (_gate) (before, _request) = (_request, mine);
        before?.Cancel();
        try { return (client.Name, await client.AskAsync(request, mine.Token)); }
        finally
        {
            lock (_gate) if (_request == mine) _request = null;
            _rest.Change(_restAfter, Timeout.InfiniteTimeSpan);
        }
    }

    /// <summary>Stops what is being done, if anything is.</summary>
    public void Cancel()
    {
        lock (_gate) _request?.Cancel();
    }

    /// <summary>What has been said so far is forgotten.</summary>
    public void StartOver()
    {
        lock (_gate) _current?.Client.StartOver();
    }

    /// <summary>The models of the assistant in use, which has to be started to tell.</summary>
    public async Task<IReadOnlyList<AssistantModel>> ModelsAsync()
    {
        if (Client() is not { } client) return [];
        try { await client.PrepareAsync(); }
        catch (Exception ex) when (ex is AssistantProblem or ObjectDisposedException) { return []; }
        return client.Models;
    }

    private AssistantClient? Client()
    {
        lock (_gate)
        {
            var choice = _choice();
            if (_current is { } current && current.Choice == choice) return current.Client;
            if (_find(choice) is not { } assistant) return null;
            Drop();
            var client = new AssistantClient(assistant, _toolsFile, _folder, choice.Model, start: _start)
            {
                MayDo = async (step, ct) => MayDo is { } ask && await ask(assistant.Name, step, ct)
            };
            client.Doing += what => Doing?.Invoke(what);
            client.Writing += text => Writing?.Invoke(text);
            _current = (choice, client);
            return client;
        }
    }

    private void Drop()
    {
        lock (_gate)
        {
            if (_current is { } old) _ = old.Client.DisposeAsync().AsTask();
            _current = null;
        }
    }

    public async ValueTask DisposeAsync()
    {
        await _rest.DisposeAsync();
        Cancel();
        AssistantClient? client;
        lock (_gate) (client, _current) = (_current?.Client, null);
        if (client is not null) await client.DisposeAsync();
    }

    /// <summary>Windfall.Mcp.exe, which gives the assistant its hands: beside Windfall, where the installers put it, or where it is built.</summary>
    public static string ToolsFile(string programFolder)
    {
        string[] places =
        [
            Path.Combine(programFolder, "Windfall.Mcp.exe"),
            Path.GetFullPath(Path.Combine(programFolder, "..", "mcp", "Windfall.Mcp.exe")),
            Path.GetFullPath(Path.Combine(programFolder, "..", "..", "..", "..", "Windfall.Mcp", "bin", Path.GetFileName(Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(programFolder))) ?? "Release", "net9.0", "Windfall.Mcp.exe"))
        ];
        return places.FirstOrDefault(File.Exists) ?? places[0];
    }
}
