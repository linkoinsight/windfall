using System.IO;
using System.Text.Json.Nodes;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;

namespace Windfall.Daemon;

/// <summary>Work in the background: what it may do, when it may use the screen, and what is told about it.</summary>
public partial class App
{
    private static readonly TimeSpan BetweenRemarks = TimeSpan.FromMinutes(4);

    private JobDesk _jobs = null!;
    private ScreenLease _screen = null!;
    // How many of the pages in the browser beside the screen are being used for it just now.
    private int _besideForJob;
    // What is called on the way from its tools is about it, and not about what the user has asked for just now.
    private readonly AsyncLocal<bool> _forJob = new();
    // The question of its own that is on the screen.
    private CancellationTokenSource? _jobAsks;
    private long _remarkedAtMs;

    // What was said lately and what came of it, for a conversation that begins afresh. Never written down.
    private readonly Queue<(DateTimeOffset At, string Said, string Answered)> _talk = new();
    // What was said to the assistant lately, word for word. It goes with the work that is handed over: only that is what the user has asked for.
    private readonly Queue<(DateTimeOffset At, string Said)> _said = new();

    private void SetUpJobs()
    {
        _screen = new ScreenLease(ct => AskForJobAsync(PlainWords.AskScreen(_jobs.Latest?.Title ?? "", _spokenLanguage), ct),
            () => _inputGuard.Untouched, () => _inputGuard.UsedAtMs,
            () => _assistant.IsBusy || Volatile.Read(ref _routine) is not null || _dictation.IsActive || _visualState == AgentVisualState.GuideMode);
        _jobs = new JobDesk(AssistantDesk.ToolsFile(AppContext.BaseDirectory), WindfallPaths.JobsDir, WindfallPaths.JobPath,
            () => new AssistantChoice(_config.Assistant, _config.AssistantCommand, _config.AssistantModel))
        {
            MayDo = (name, step, ct) => MayDoAsync(name, step, ct, forJob: true),
            MayJudge = () => _safetyMode != SafetyMode.DryRun,
            Remarked = RemarkOnJob,
            Ended = job => _ = TellEndAsync(job)
        };
    }

    private bool IsSomeoneHere => _voice.IsSessionActive || _inputGuard.Untouched < TimeSpan.FromMinutes(1);

    /// <summary>One that was going on when Windfall was closed goes on by itself. After a day or more, the user may have forgotten it.</summary>
    private void GoOnWithJob()
    {
        if (_jobs.Interrupted is not { } left || _safetyMode == SafetyMode.DryRun || DateTimeOffset.Now - left.Begun > TimeSpan.FromHours(24) || !_jobs.GoOn()) return;
        Say(Face.Notice, $"Going on with “{left.Title}”");
        RefreshTray();
    }

    private async Task<IpcResponse> HandJobAsync(IpcRequest req)
    {
        // Any program running as the user can write to this pipe, and none of them may begin work in the user's name.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can hand work over.");
        string? Given(string name) => req.Params?[name]?.GetValue<string>();
        var action = Given("action");
        var problem = action switch
        {
            "start" => _safetyMode == SafetyMode.DryRun ? "Windfall is set to do nothing now, so no work can be begun. The user can change that in its settings."
                : _jobs.Begin(Given("title") ?? "", Given("goal") ?? "", SaidLately(TimeSpan.FromMinutes(15), 6)),
            "tell" => await _jobs.TellAsync(Given("text") ?? "", SaidLately(TimeSpan.FromMinutes(3), 3)),
            "stop" => _jobs.Stop() ? null : "Nothing is being worked on.",
            "status" => null,
            _ => "action is start, tell, status or stop."
        };
        if (action is "start" or "tell" or "stop")
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, $"job_{action}", _safetyMode.ToString(), "", "", Given("title") ?? Given("text") ?? _jobs.Latest?.Title ?? "", problem is null, problem ?? ""));
            if (action != "tell") _screen.Release();
            if (problem is null) _lastDone = (_jobs.Latest!.Title, true);
            _ = Dispatcher.BeginInvoke(RefreshTray);
        }
        return problem is not null ? new IpcResponse(req.Id, false, null, problem)
            : new IpcResponse(req.Id, true, new JsonObject { ["now"] = AssistantPrompt.AboutWork(_jobs.Latest, DateTimeOffset.Now) ?? "Nothing has been handed over." });
    }

    private static bool UsesScreen(string method) => method is IpcMethods.GetWorld or IpcMethods.ListWindows or IpcMethods.Inspect or IpcMethods.Screenshot
        or IpcMethods.ActBatch or IpcMethods.MacroRun or IpcMethods.OverlayGuide or IpcMethods.OverlayClear;

    /// <returns>Why the work in the background cannot use that now, or null.</returns>
    private async Task<string?> MayNotAsync(string method, CancellationToken ct)
    {
        if (!_jobs.IsWorking) return "This work has been stopped by the user.";
        if (!UsesScreen(method)) return null;
        if (_inputGuard.IsEmergencyStopped) return "The user has stopped what goes on on the screen. Do what can be done without it.";
        return await _screen.TakeAsync(mustAsk: _safetyMode == SafetyMode.TieredLive, ct);
    }

    /// <summary>Does something on the screen for the work in the background. It is no answer to anything the user has asked for just now.</summary>
    private async Task<ActionBatchResult> ActForJobAsync(ActionBatchRequest what, WindfallConfig config, CancellationToken gone)
    {
        var stopping = _jobs.Stopping;
        using var either = CancellationTokenSource.CreateLinkedTokenSource(gone, stopping);
        var result = await _executor.ExecuteBatchAsync(what with { ForWork = true }, _safetyMode, config, either.Token);
        // Before the next step can come, which would take the screen again.
        if (result.InterruptedByHuman) _screen.TakenBack();
        if (!_assistant.IsBusy && !_inputGuard.IsEmergencyStopped && !result.InterruptedByHuman)
        {
            _visualState = RestingState;
            // Between two steps it thinks. That is one piece of work to whoever sees it.
            if (!stopping.IsCancellationRequested && _jobs.Latest is { } job) _ = Dispatcher.BeginInvoke(() => _capsule.Say(Face.Working, job.Title, TimeSpan.FromSeconds(8)));
        }
        return result.InterruptedByHuman ? result with { Summary = $"{result.Summary} The person has taken the screen back. Go on with what can be done without it, and try again in a few minutes." } : result;
    }

    /// <summary>Asks something for the work in the background. The user may have left: then it waits for them, so that nothing is a no only because nobody was there.</summary>
    private async Task<bool> AskForJobAsync(Question question, CancellationToken ct)
    {
        _forJob.Value = true;
        using var mine = CancellationTokenSource.CreateLinkedTokenSource(ct, _jobs.Stopping);
        try
        {
            // Not while it keeps everything else from being done.
            await SomeoneAsync(mine.Token);
            return await AskAloneAsync(question, null, mine.Token);
        }
        catch (OperationCanceledException) { return false; }
    }

    private async Task SomeoneAsync(CancellationToken ct) { while (!IsSomeoneHere) await Task.Delay(500, ct); }

    /// <summary>How it goes, now and then, when there is somebody to see it and nothing else is on the screen.</summary>
    private void RemarkOnJob(Job job)
    {
        if (!IsSomeoneHere || _assistant.IsBusy || Environment.TickCount64 - _remarkedAtMs < BetweenRemarks.TotalMilliseconds) return;
        _remarkedAtMs = Environment.TickCount64;
        Dispatcher.BeginInvoke(() => { if (_capsule.Face is Face.Rest or Face.Listening) _capsule.Say(Face.Notice, PlainWords.Short(PlainWords.Reading(job.Latest), 160)); });
    }

    private async Task TellEndAsync(Job job)
    {
        _screen.Release();
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "job_ended", _safetyMode.ToString(), "", "", job.Title, job.State == JobState.Done, $"{(job.Ended - job.Begun)?.TotalMinutes:F0} min"));
        _ = Dispatcher.BeginInvoke(() => { RefreshTray(); Look.IsInRecordings = false; });
        // It is told when there is somebody to read it, and not in the middle of something else.
        while (!IsSomeoneHere || _assistant.IsBusy || _visualState is AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode) await Task.Delay(500);
        if (_jobs.Latest is not { IsWorking: false } last || last.Begun != job.Begun || last.Ended != job.Ended) return;
        var text = PlainWords.Reading(job.Answer);
        if (job.State != JobState.Done)
        {
            Say(Face.Trouble, $"“{job.Title}” could not go on. {text}", ("Try again", () => { _jobs.GoOn(); RefreshTray(); }));
            return;
        }
        if (_tts.Enabled && text.Length > 0) _tts.SpeakAsync(text);
        _hasAsked = false;
        _voice.KeepAwake();
        _ = Dispatcher.BeginInvoke(() => _capsule.Answer(job.Title, text.Length > 0 ? text : "It is finished.", TimeSpan.FromSeconds(30), ("Open", () => Open(Made(job)))));
    }

    /// <summary>What came of the work: the finished thing when there is one of it, and otherwise the folder with all of it.</summary>
    private static string Made(Job job)
    {
        try { return Directory.EnumerateFiles(job.Folder).Where(f => !Path.GetFileName(f).Equals("NOTES.md", StringComparison.OrdinalIgnoreCase)).Take(2).ToArray() is [var one] && RiskPolicyEngine.IsToLookAt(one) ? one : job.Folder; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return job.Folder; }
    }

    /// <summary>
    /// Whether a stop is about the work in the background. Esc twice is about everything. Any other is when that is what can be seen, or when there is nothing else that could be meant.
    /// </summary>
    private bool IsAboutJob(bool isAll) => _jobs.IsWorking && (isAll || _executor.IsActingForWork || (!_assistant.IsBusy && Volatile.Read(ref _routine) is null && _besideNow == _besideForJob &&
        (_besideForJob > 0 || _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode))));

    private void StopJob()
    {
        _jobs.Stop();
        _screen.Release();
        _ = Dispatcher.BeginInvoke(() => { RefreshTray(); Look.IsInRecordings = false; });
    }

    private void OnJobItem()
    {
        if (_jobs.IsWorking) { StopJob(); Say(Face.Done, "Stopped. What was done so far is kept"); }
        else if (_jobs.Latest is { } job) Open(Made(job));
    }

    private void Heard(string said)
    {
        lock (_said)
        {
            _said.Enqueue((DateTimeOffset.Now, said));
            while (_said.Count > 6) _said.Dequeue();
        }
    }

    private IReadOnlyList<string> SaidLately(TimeSpan within, int most)
    {
        lock (_said) return [.. _said.Where(s => DateTimeOffset.Now - s.At < within).Select(s => s.Said).TakeLast(most)];
    }

    private void Remember(string said, string answered)
    {
        lock (_talk)
        {
            _talk.Enqueue((DateTimeOffset.Now, said, answered));
            while (_talk.Count > 6) _talk.Dequeue();
        }
    }

    private string? EarlierTalk()
    {
        lock (_talk) return AssistantPrompt.Earlier([.. _talk.Where(t => DateTimeOffset.Now - t.At < TimeSpan.FromHours(12))], DateTimeOffset.Now);
    }
}
