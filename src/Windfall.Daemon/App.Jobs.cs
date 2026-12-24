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
    // The work in the background is doing something on the screen just now.
    private volatile bool _jobActs;
    // What is called on the way from its tools is about it, and not about what the user has asked for just now.
    private readonly AsyncLocal<bool> _forJob = new();
    // The question of its own that is on the screen.
    private CancellationTokenSource? _jobAsks;
    private long _remarkedAtMs;

    // What was said lately and what came of it, for a conversation that begins afresh. Never written down.
    private readonly Queue<(DateTimeOffset At, string Said, string Answered)> _talk = new();

    private void SetUpJobs()
    {
        _screen = new ScreenLease(ct => AskForJobAsync(PlainWords.AskScreen(_jobs.Latest?.Title ?? "", _spokenLanguage), ct),
            () => _inputGuard.Untouched, () => _inputGuard.UsedAtMs, () => _assistant.IsBusy);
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
            "start" => _safetyMode == SafetyMode.DryRun ? "Windfall is set to do nothing now, so no work can be begun. The user can change that in its settings." : _jobs.Begin(Given("title") ?? "", Given("goal") ?? ""),
            "tell" => await _jobs.TellAsync(Given("text") ?? ""),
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
        ActionBatchResult result;
        _jobActs = true;
        try { result = await _executor.ExecuteBatchAsync(what, _safetyMode, config, either.Token); }
        finally { _jobActs = false; }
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
        using var mine = CancellationTokenSource.CreateLinkedTokenSource(ct, _jobs.Stopping);
        try
        {
            await SomeoneAsync(mine.Token);
            Volatile.Write(ref _jobAsks, mine);
            return await AskAloneAsync(question, null, mine.Token);
        }
        catch (OperationCanceledException) { return false; }
        finally { Interlocked.CompareExchange(ref _jobAsks, null, mine); }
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
        if (_jobs.Latest is not { IsWorking: false } last || last.Begun != job.Begun) return;
        var text = PlainWords.Reading(job.Answer);
        if (job.State != JobState.Done)
        {
            Say(Face.Trouble, $"“{job.Title}” could not go on. {text}", ("Try again", () => { _jobs.GoOn(); RefreshTray(); }));
            return;
        }
        if (_tts.Enabled && text.Length > 0) _tts.SpeakAsync(text);
        _hasAsked = false;
        _voice.KeepAwake();
        _ = Dispatcher.BeginInvoke(() => _capsule.Answer(job.Title, text.Length > 0 ? text : "It is finished.", TimeSpan.FromSeconds(30), ("Open", () => Open(job.Folder))));
    }

    /// <summary>Whether a stop is about the work in the background: when that is on the screen, or when there is nothing else that could be meant.</summary>
    private bool IsAboutJob(bool byVoice) => _jobs.IsWorking && (_jobActs || (!_assistant.IsBusy && Volatile.Read(ref _routine) is null && _besideNow == 0 &&
        _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode) && (byVoice || _screen.Has)));

    private void StopJob()
    {
        _jobs.Stop();
        _screen.Release();
        _ = Dispatcher.BeginInvoke(RefreshTray);
    }

    private void OnJobItem()
    {
        if (_jobs.IsWorking) { StopJob(); Say(Face.Done, "Stopped. What was done so far is kept"); }
        else if (_jobs.Latest is { } job) Open(job.Folder);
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
