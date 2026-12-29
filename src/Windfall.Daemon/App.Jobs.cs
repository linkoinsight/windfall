using System.Collections.Concurrent;
using System.IO;
using System.Text.Json.Nodes;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Windfall.Native.Win32;

namespace Windfall.Daemon;

/// <summary>Work in the background: what it may do, when it may use the screen, and what is told about it.</summary>
public partial class App
{
    private static readonly TimeSpan BetweenRemarks = TimeSpan.FromMinutes(4), ForThem = TimeSpan.FromMinutes(1);

    private JobDesk _jobs = null!;
    private ScreenLease _screen = null!;
    // How many of the pages in the browser beside the screen are being used for it just now.
    private int _besideForJob;
    // The question of its own that is on the screen, or waits for somebody to come.
    private CancellationTokenSource? _jobAsks;
    private long _remarkedAtMs;

    // What was said lately and what came of it, for a conversation that begins afresh. Never written down.
    private readonly Queue<(DateTimeOffset At, string Said, string Answered)> _talk = new();
    private readonly SaidTogether _said = new();
    // Whether the assistant has asked something that has not been answered yet.
    private volatile bool _isOpen;

    // Nobody was there when it was asked. The next time it waits for them.
    private readonly ConcurrentDictionary<string, bool> _askedInVain = new();
    private int _nobodyCame;
    private const string NobodyCame = "Nobody is at the computer to answer that. Do everything that can be done without it first, and then try this again: the next time it waits until they come.";

    private void SetUpJobs()
    {
        _undo = new Windfall.Core.Undo.UndoStore(WindfallPaths.UndoDir);
        _screen = new ScreenLease(ct => AskForJobAsync(PlainWords.AskScreen(_jobs.Latest?.Title ?? "", _spokenLanguage), ct),
            () => _voice.IsSessionActive ? TimeSpan.Zero : _inputGuard.Untouched, () => _inputGuard.UsedAtMs,
            // Whoever watches a film touches nothing for two hours. What the work itself has put over the whole screen is no reason to wait.
            () => _assistant.IsBusy || Volatile.Read(ref _routine) is not null || _dictation.IsActive || _visualState == AgentVisualState.GuideMode || (!_screen.Has && FullScreen.IsShown));
        _jobs = new JobDesk(AssistantDesk.ToolsFile(AppContext.BaseDirectory), WindfallPaths.JobsDir, WindfallPaths.JobPath,
            () => new AssistantChoice(_config.Assistant, _config.AssistantCommand, _config.AssistantModel))
        {
            MayDo = (name, step, ct) => MayDoAsync(name, step, ct, forJob: true),
            MayJudge = () => _safetyMode != SafetyMode.DryRun,
            Known = () => _memory.FormatCompactPromptHeader(),
            Remarked = RemarkOnJob,
            Followed = FollowJob,
            HasFirst = job => _ = TellFirstAsync(job),
            Ended = job => _ = TellEndAsync(job)
        };
        _showingJob.Tick += (_, _) => ShowJob();
    }

    private bool IsSomeoneHere => HasBeenHere(TimeSpan.FromMinutes(1));

    /// <summary>True when somebody has used the computer or spoken to Windfall in that time, and has not locked it since. That Windfall listens on says nothing about it.</summary>
    private bool HasBeenHere(TimeSpan lately) => ((_voice.IsSessionActive && _voice.Unspoken < lately) || (_inputGuard.IsTouched && _inputGuard.Untouched < lately)) && !SecureScreen.IsShown;

    /// <summary>One that was going on when Windfall was closed goes on by itself. After a day or more, the user may have forgotten it.</summary>
    private void GoOnWithJob()
    {
        if (_jobs.Interrupted is not { } left || _safetyMode == SafetyMode.DryRun || DateTimeOffset.Now - left.Begun > TimeSpan.FromHours(24) || !_jobs.GoOn()) return;
        Say(Face.Notice, $"Going on with “{left.Title}”");
        RefreshTray();
    }

    private const string OnlyLooks = "Windfall is set to do nothing now, so no work can be begun. The user can change that in its settings. Tell them so, and what you can say about it in a few sentences.";

    private async Task<IpcResponse> HandJobAsync(IpcRequest req)
    {
        // Any program running as the user can write to this pipe, and none of them may begin work in the user's name.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can hand work over.");
        string? Given(string name) => req.Params?[name]?.GetValue<string>();
        var action = Given("action");
        var problem = action switch
        {
            "start" => _safetyMode == SafetyMode.DryRun ? OnlyLooks
                : _jobs.Begin(Given("title") ?? "", Given("goal") ?? "", SaidNow()),
            "tell" => !_jobs.IsWorking && _safetyMode == SafetyMode.DryRun ? OnlyLooks : await _jobs.TellAsync(Given("text") ?? "", SaidNow()),
            "stop" => _jobs.Stop() ? null : "Nothing is being worked on.",
            "status" => null,
            _ => "action is start, tell, status or stop."
        };
        if (action is "start" or "tell" or "stop")
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, $"job_{action}", _safetyMode.ToString(), "", "", Given("title") ?? Given("text") ?? _jobs.Latest?.Title ?? "", problem is null, problem ?? ""));
            if (action != "tell") { _screen.Release(); _askedInVain.Clear(); _executor.NewRequest(forWork: true); }
            if (problem is null) _lastDone = (_jobs.Latest!.Title, true);
            _saidNo |= problem == OnlyLooks;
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
        if (Interlocked.Exchange(ref _nobodyCame, 0) == 1) result = result with { Summary = $"{result.Summary} {NobodyCame}" };
        if (!_assistant.IsBusy && !_inputGuard.IsEmergencyStopped && !result.InterruptedByHuman)
        {
            _visualState = RestingState;
            // Between two steps it thinks. That is one piece of work to whoever sees it.
            if (!stopping.IsCancellationRequested && _jobs.Latest is { } job) _ = Dispatcher.BeginInvoke(() => _capsule.Say(Face.Working, job.Title, TimeSpan.FromSeconds(8), turn: result.Outcomes.Any(o => o.Executed) ? Turn.Windfalls : null));
        }
        return result.InterruptedByHuman ? result with { Summary = $"{result.Summary} The person has taken the screen back. Go on with what can be done without it, and try again in a few minutes." } : result;
    }

    /// <summary>Asks something for the work in the background. The user may have left: then it waits for them, so that nothing is a no only because nobody was there.</summary>
    /// <param name="orLater">Whether it can be left for later the first time, so that everything else is done meanwhile.</param>
    private async Task<bool> AskForJobAsync(Question question, CancellationToken ct, bool orLater = false)
    {
        using var mine = CancellationTokenSource.CreateLinkedTokenSource(ct, _jobs.Stopping);
        try
        {
            // Not while it keeps everything else from being done.
            return await SomeoneAsync(orLater ? question.Text : null, mine.Token) && await AskAloneAsync(question, null, mine.Token);
        }
        catch (OperationCanceledException) { return false; }
    }

    /// <param name="orLater">What it is about, when it can be left for later the first time.</param>
    /// <returns>False when nobody came, and it is left for later.</returns>
    private async Task<bool> SomeoneAsync(string? orLater, CancellationToken ct)
    {
        var until = !IsSomeoneHere && orLater is not null && _askedInVain.TryAdd(orLater, true) ? Environment.TickCount64 + (long)ForThem.TotalMilliseconds : long.MaxValue;
        while (!IsSomeoneHere)
        {
            if (Environment.TickCount64 > until)
            {
                Volatile.Write(ref _nobodyCame, 1);
                return false;
            }
            await Task.Delay(500, ct);
        }
        return true;
    }

    /// <summary>How it goes, now and then, when there is somebody to see it and nothing else is on the screen.</summary>
    private void RemarkOnJob(Job job)
    {
        if (!IsSomeoneHere || _assistant.IsBusy || Environment.TickCount64 - _remarkedAtMs < BetweenRemarks.TotalMilliseconds) return;
        _remarkedAtMs = Environment.TickCount64;
        Dispatcher.BeginInvoke(() => { if (_capsule.Face is Face.Rest or Face.Listening) _capsule.Say(Face.Notice, PlainWords.Short(PlainWords.Reading(job.Latest), 160)); });
    }

    // What the leaf shows is being made. Looked at again while there is work: it can rest for hours until the plan gives something again, and a film or a game can begin and end
    // meanwhile, and the leaf has no business on top of those.
    private string? _shownJob;
    private readonly DispatcherTimer _showingJob = new() { Interval = TimeSpan.FromSeconds(3) };

    private void ShowJob()
    {
        _showingJob.IsEnabled = _jobs.IsWorking;
        var title = _jobs.IsWorking && !_jobs.IsResting && !FullScreen.IsShown ? _jobs.Latest?.Title : null;
        if (title == _shownJob) return;
        _shownJob = title;
        if (_capsule.Face == Face.Rest) _capsule.Say(Face.Rest);
    }

    // How many ended jobs the user has not been told about yet.
    private int _untold;

    private int _jobsEnded;

    private async Task TellEndAsync(Job job)
    {
        Interlocked.Increment(ref _untold);
        Interlocked.Increment(ref _jobsEnded);
        try { await TellAsync(job); }
        finally { Interlocked.Decrement(ref _untold); }
    }

    private async Task TellAsync(Job job)
    {
        _screen.Release();
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "job_ended", _safetyMode.ToString(), "", "", job.Title, job.State == JobState.Done, $"{(job.Ended - job.Begun)?.TotalMinutes:F0} min"));
        _ = Dispatcher.BeginInvoke(() => { RefreshTray(); Look.IsInRecordings = false; });
        // It is told when there is somebody to read it, and not in the middle of something else.
        while (!MayTell) await Task.Delay(500);
        if (_jobs.Latest is not { IsWorking: false } last || last.Begun != job.Begun || last.Ended != job.Ended) return;
        var text = PlainWords.Reading(job.Answer);
        if (job.State != JobState.Done)
        {
            Say(Face.Trouble, $"“{job.Title}” could not go on. {text}", ("Try again", () => { if (_safetyMode == SafetyMode.DryRun) Say(Face.Notice, DoesNothing); else _jobs.GoOn(); RefreshTray(); }));
            return;
        }
        var shown = PlainWords.Reading(job.Answer, links: true);
        if (await Task.WhenAny(_jobIsOver, Task.Delay(400)) is Task<Windfall.Core.Undo.UndoRecord?> { Result: { } record } && record.Changes.Any(c => !c.Path.StartsWith(job.Folder, StringComparison.OrdinalIgnoreCase))) shown += "\n\nFiles of your own were changed too. Say “undo the last job” to have them back as they were.";
        _hasAsked = false;
        _voice.KeepAwake();
        _ = Dispatcher.BeginInvoke(() =>
        {
            if (_tts.Enabled && shown.Length > 0 && !_inputGuard.IsEmergencyStopped) _tts.SpeakAsync(AnswerLinks.Read(shown));
            _capsule.Answer(job.Title, shown.Length > 0 ? shown.Trim() : "It is finished.", TimeSpan.FromSeconds(30), ("Open", () => Open(Made(job))));
        });
    }

    /// <summary>What came of the work: the finished thing when there is one of it, and otherwise the folder with all of it.</summary>
    private static string Made(Job job) => job.Made ?? job.Folder;

    private bool MayTell => IsSomeoneHere && _card is null && !_assistant.IsBusy && _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode);

    /// <summary>Whoever can use it already need not wait for the best it can be.</summary>
    private async Task TellFirstAsync(Job job)
    {
        var ended = Volatile.Read(ref _jobsEnded);
        bool IsGoingOn() => _jobs.Latest is { IsWorking: true, Made: not null } now && now.Begun == job.Begun && Volatile.Read(ref _jobsEnded) == ended;
        // The last thing to be done can be to write it. Then there is no better version coming, and the end is told of instead.
        await Task.Delay(TimeSpan.FromSeconds(20));
        while (IsGoingOn() && !MayTell) await Task.Delay(500);
        const string text = "There is a first version to try. I am still making it better.";
        _ = Dispatcher.BeginInvoke(() =>
        {
            // What tells of the end comes this way too, after it.
            if (!IsGoingOn() || !MayTell || _inputGuard.IsEmergencyStopped) return;
            _remarkedAtMs = Environment.TickCount64;
            if (_tts.Enabled) _tts.SpeakAsync(text);
            _voice.KeepAwake();
            _capsule.Answer(job.Title, text, TimeSpan.FromSeconds(30), ("Open", () => Open(Made(job))));
        });
    }

    /// <summary>
    /// Whether a stop is about the work in the background. Esc twice is about everything. Any other is when that is what can be seen, or when there is nothing else that could be meant.
    /// </summary>
    private bool IsAboutJob(bool isAll) => _jobs.IsWorking && (isAll || _executor.IsActingForWork || Volatile.Read(ref _jobAsks) is not null || (!_assistant.IsBusy && Volatile.Read(ref _routine) is null && _besideNow == _besideForJob &&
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

    /// <param name="goesOn">Whether it answers what the assistant asked, or was said while it worked. Anything else is a new request, and what was wanted before is no part of it.</param>
    private void Heard(string said, bool goesOn) => _said.Take(OnItsWay(said, goesOn));

    /// <summary>It counts as said, and nobody has heard it yet.</summary>
    private SaidTogether.Sentence OnItsWay(string said, bool goesOn)
    {
        _isOpen = false;
        return _said.Add(said, goesOn);
    }

    private IReadOnlyList<string> SaidNow() => _said.Now;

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
