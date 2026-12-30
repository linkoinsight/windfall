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
    private JobStop _jobStop = null!;
    private ScreenLease _screen = null!;
    // How many of the pages in the browser beside the screen are being used for it just now.
    private int _besideForJob;
    // The question of its own that is on the screen, or waits for somebody to come.
    private CancellationTokenSource? _jobAsks;
    private long _remarkedAtMs;
    // What has been stopped for as long as everything stands still. "Resume" takes that up again, and whatever else ends the stop leaves it stopped.
    private StoppedWork? _stoppedJobs;
    private readonly Lock _stopping = new();

    // What was said lately and what came of it, for a conversation that begins afresh. Never written down.
    private readonly Queue<(DateTimeOffset At, string Said, string Answered)> _talk = new();
    // Whether the assistant has asked something that has not been answered yet.
    private volatile bool _isOpen;
    // The latest job when they last said something. That is the one it is about, however long the assistant thinks, and not one that has begun by itself since.
    private volatile Job? _spokenOf;

    // Nobody was there when it was asked. The next time it waits for them.
    private readonly ConcurrentDictionary<string, bool> _askedInVain = new();
    private int _nobodyCame;
    // Two can have ended while nobody was there, and one covers no other.
    private readonly SemaphoreSlim _oneIsTold = new(1, 1);
    private const string NobodyCame = "Nobody is at the computer to answer that. Do everything that can be done without it first, and then try this again: the next time it waits until they come.";

    private void SetUpJobs()
    {
        _undo = new Windfall.Core.Undo.UndoStore(WindfallPaths.UndoDir);
        _screen = new ScreenLease(ct => AskForJobAsync(PlainWords.AskScreen(_jobs.Latest?.Title ?? "", _spokenLanguage), ct),
            () => _voice.IsSessionActive ? TimeSpan.Zero : _inputGuard.Untouched, () => _inputGuard.UsedAtMs,
            // Whoever watches a film touches nothing for two hours. What the work itself has put over the whole screen is no reason to wait.
            () => _assistant.IsBusy || Volatile.Read(ref _routine) is not null || _dictation.IsActive || _capsule.OffersToGoOn || _visualState == AgentVisualState.GuideMode || (!_screen.Has && FullScreen.IsShown));
        _jobStop = new JobStop(() => _inputGuard.IsEmergencyStopped);
        _jobs = new JobDesk(AssistantDesk.ToolsFile(AppContext.BaseDirectory), WindfallPaths.JobsDir, WindfallPaths.JobPath,
            () => new AssistantChoice(_config.Assistant, _config.AssistantCommand, _config.AssistantModel))
        {
            MayDo = (name, step, ct) => MayDoAsync(name, step, ct, forJob: true),
            MayJudge = () => _safetyMode != SafetyMode.DryRun,
            Known = () => _memory.FormatCompactPromptHeader(),
            Remarked = RemarkOnJob,
            Followed = FollowJob,
            HasFirst = job => _ = TellFirstAsync(job),
            Ended = job => _ = TellEndAsync(job),
            LineIsDue = GoOnWithLine,
            WhyNot = () => _safetyMode == SafetyMode.DryRun ? OnlyLooks : _jobStop.Holds ? AllStopped : null
        };
        _showingJob.Tick += (_, _) => ShowJob();
    }

    /// <summary>What the capsule knows the work by, from one step to the next. It is the same however much has been noted about it meanwhile.</summary>
    /// <param name="onScreen">The work in the background, when it has the screen.</param>
    internal static object? ShownAs(object? request, Job? onScreen) => request ?? onScreen?.Id;

    private bool IsSomeoneHere => HasBeenHere(TimeSpan.FromMinutes(1));

    /// <summary>True when somebody has used the computer or spoken to Windfall in that time, and has not locked it since. That Windfall listens on says nothing about it.</summary>
    private bool HasBeenHere(TimeSpan lately) => ((_voice.IsSessionActive && _voice.Unspoken < lately) || (_inputGuard.IsTouched && _inputGuard.Untouched < lately)) && !SecureScreen.IsShown;

    /// <summary>One that was going on when Windfall was closed goes on by itself. After a day or more, the user may have forgotten it.</summary>
    private void GoOnWithJob()
    {
        if (_jobs.Interrupted is { } left && DateTimeOffset.Now - left.Begun <= TimeSpan.FromHours(24) && _jobs.GoOn())
        {
            Say(Face.Notice, GoingOnWith(left));
            RefreshTray();
            return;
        }
        GoOnWithLine();
    }

    private static string GoingOnWith(Job job) => $"Going on with “{job.Title}”";

    private static string NowOn(Job job) => $"Now working on “{job.Title}”";

    /// <summary>What kept those in line from being begun may be over: the time has come, somebody has signed in or chosen another assistant, or Windfall may do things again. What is still not begun without them gets a button.</summary>
    private void GoOnWithLine()
    {
        var (begun, next) = (BeginNextJob(), _jobs.Next);
        if (begun is null && (next is null || _jobs.HeldUntil is not null)) return;
        _ = Dispatcher.BeginInvoke(() =>
        {
            if (_capsule.Face is not (Face.Rest or Face.Listening)) return;
            if (begun is not null) _capsule.Say(Face.Notice, NowOn(begun));
            else _capsule.Say(Face.Notice, $"“{next!.Title}” {(next.IsOld(DateTimeOffset.Now) ? "has waited for more than a day" : "still waits")}", help: (CapsuleWindow.ToBegin, () => BeginPressed(next)));
        });
    }

    private void BeginPressed(Job? wanted)
    {
        if (BeginNextJob(wanted) is null && _jobs is { IsWorking: true, Latest: { } on }) Say(Face.Notice, NowOn(on));
    }

    /// <summary>One goes on without a press, and never without a word. It is told once, when there is room for it.</summary>
    private async Task TellGoingOnAsync(Job job)
    {
        bool IsGoingOn() => _jobs.Latest is { IsWorking: true } now && now.Begun == job.Begun;
        await WhenItMayAsync(() => !IsGoingOn() || (MayTell && _capsule.HasRoomForWork), may => Dispatcher.InvokeAsync(may).Task, () => { if (IsGoingOn()) _capsule.Say(Face.Notice, GoingOnWith(job)); });
    }

    /// <summary>The next one in line gets nothing of what the one before it had: not the screen, and not a yes.</summary>
    /// <param name="wanted">The one they pressed the button for. That begins whatever holds the others, and no other in its place.</param>
    private Job? BeginNextJob(Job? wanted = null)
    {
        if (_jobs.BeginNext(wanted) is not { } next) return null;
        BeginAfresh();
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "job_begun", _safetyMode.ToString(), "", "", next.Title, true));
        _ = Dispatcher.BeginInvoke(RefreshTray);
        return next;
    }

    private void BeginAfresh()
    {
        _screen.Release();
        _askedInVain.Clear();
        _executor.NewRequest(forWork: true);
    }

    /// <summary>The assistant has stopped one, and the next begins. What was stopped takes a moment to end, and nothing it still does may count as the next one's.</summary>
    private async Task BeginNextSoonAsync()
    {
        await Task.Delay(1500);
        BeginNextJob();
    }

    private const string OnlyLooks = "Windfall is set to do nothing now, so no work can be begun. The user can change that in its settings. Tell them so, and what you can say about it in a few sentences.",
        AllStopped = "The user has stopped everything, so no work can be begun until they say otherwise.";

    private async Task<IpcResponse> HandJobAsync(IpcRequest req)
    {
        // Any program running as the user can write to this pipe, and none of them may begin work in the user's name.
        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy || _assistant.Stopping.IsCancellationRequested) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can hand work over.");
        string? Given(string name) => req.Params?[name]?.GetValue<string>();
        var (action, title) = (Given("action"), Given("title"));
        // What came of it is told by the one that did it. One can end and the next begin at any moment, so what it looks like afterwards says nothing.
        Job? begun = null, stopped = null;
        var problem = action switch
        {
            "start" => _jobs.Begin(title ?? "", Given("goal") ?? "", SaidNow(), out begun),
            "tell" => await _jobs.TellAsync(Given("text") ?? "", SaidNow(), title, _spokenOf),
            "stop" => _jobs.Stop(title, out stopped, _spokenOf),
            "status" => null,
            _ => "action is start, tell, status or stop."
        };
        if (action is "start" or "tell" or "stop")
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, $"job_{action}", _safetyMode.ToString(), "", "", title ?? Given("text") ?? stopped?.Title ?? "", problem is null, problem ?? ""));
            // One that is put in line or taken out of it changes nothing for the one that is being worked on: that keeps its screen and what it may do.
            if (begun is not null || stopped is not null) BeginAfresh();
            if (begun is not null) _spokenOf = begun;
            if (problem is null && (begun ?? stopped ?? (action == "tell" && _jobs.Latest is { IsWorking: true } now ? now : null)) is { } done) _lastDone = (done.Title, true);
            if (stopped is not null) _ = BeginNextSoonAsync();
            _saidNo |= problem == OnlyLooks;
            _ = Dispatcher.BeginInvoke(RefreshTray);
        }
        return problem is not null ? new IpcResponse(req.Id, false, null, problem)
            : new IpcResponse(req.Id, true, new JsonObject { ["now"] = AssistantPrompt.AboutWork(_jobs, DateTimeOffset.Now) ?? "Nothing has been handed over." });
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
            if (!stopping.IsCancellationRequested && _jobs.Latest is { } job) _ = Dispatcher.BeginInvoke(() => { if (!_capsule.OffersToGoOn) _capsule.Say(Face.Working, job.Title, TimeSpan.FromSeconds(8), turn: result.Outcomes.Any(o => o.Executed) ? Turn.Windfalls : null); });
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
        // What is offered to them stands for a moment, and no question comes over it.
        while (!IsSomeoneHere || _capsule.OffersToGoOn)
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
        _screen.Release();
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "job_ended", _safetyMode.ToString(), "", "", job.Title, job.State == JobState.Done, $"{(job.Ended - job.Begun)?.TotalMinutes:F0} min"));
        _ = Dispatcher.BeginInvoke(() => { RefreshTray(); Look.IsInRecordings = false; });
        // In the order they ended. The next one can end at once, such as when somebody has to sign in.
        var isMyTurn = _oneIsTold.WaitAsync();
        // Now, for they can have signed in again before they come to read this.
        if (job.SignInTo is { } who && Connector.All.Any(c => c.Id == who)) KeepSignIn(who, false);
        // Some do not tell whether anybody has signed in. This one has shown it.
        if (job.State == JobState.Done && AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is { } did && Connector.All.Any(c => c.Id == did.Id)) KeepSignIn(did.Id, true);
        // What this one changed. The next one's takes its place when that has ended, which can be before anybody comes to read this.
        var changes = _jobIsOver;
        BeginNextJob();
        await isMyTurn;
        try { await TellAsync(job, changes); }
        finally { _oneIsTold.Release(); Interlocked.Decrement(ref _untold); }
    }

    private async Task TellAsync(Job job, Task<Windfall.Core.Undo.UndoRecord?> changes)
    {
        // Before anybody is looked for, or they could be gone again when it is known.
        var changed = await Task.WhenAny(changes, Task.Delay(400)) is Task<Windfall.Core.Undo.UndoRecord?> { Result: { } record } && record.Changes.Any(c => !c.Path.StartsWith(job.Folder, StringComparison.OrdinalIgnoreCase)) ? record : null;
        var (isShown, hasOne, toSignInTo) = (false, false, (Assistant?)null);
        await WhenItMayAsync(() => MayTell, may =>
        {
            // Looked for here: a folder on a network that is away takes its time, and the thread that draws is not to wait for it.
            if (job.State != JobState.Done) (hasOne, toSignInTo) = (AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is not null, job.SignInTo is { } who ? AssistantCatalog.Installed().FirstOrDefault(a => a.Id == who) : null);
            return Dispatcher.InvokeAsync(may).Task;
        }, () =>
        {
            // The same one goes on, and there is another end to come of it. That another one has begun since is no reason to say nothing of this.
            if (new[] { _jobs.Latest, _jobs.Before }.Any(j => j?.Begun == job.Begun && j.Ended != job.Ended)) return;
            isShown = true;
            var end = PlainWords.EndOf(job, _jobs, job.State == JobState.Done ? changed : null, _undo.Latest(), _safetyMode == SafetyMode.DryRun, DateTimeOffset.Now);
            if (job.State != JobState.Done)
            {
                _capsule.Say(Face.Trouble, $"“{job.Title}” could not go on. {PlainWords.Reading(job.Answer)} {end}".Trim(), help: Mending(job, hasOne, toSignInTo));
                return;
            }
            var shown = $"{(PlainWords.Reading(job.Answer, links: true) is { Length: > 0 } answer ? answer.Trim() : "It is finished.")}\n\n{end}".Trim();
            _hasAsked = false;
            _voice.KeepAwake();
            if (_tts.Enabled && !_inputGuard.IsEmergencyStopped) _tts.SpeakAsync(AnswerLinks.Read(shown));
            _capsule.Answer(job.Title, shown, TimeSpan.FromSeconds(30), ("Open", () => Open(Made(job))), job);
        });
        if (isShown) await WhileAsync(() => job.State == JobState.Done ? ReferenceEquals(_capsule.Topic, job) : _capsule.Face == Face.Trouble);

        async Task WhileAsync(Func<bool> isUp)
        {
            do await Task.Delay(500);
            while (await Dispatcher.InvokeAsync(isUp));
        }
    }

    /// <summary>Tells something when there is somebody to read it, and not in the middle of something else or while everything is stopped: then nothing would be shown, and it would be lost.</summary>
    /// <param name="may">Whether it may be told just now. Asked once more on the thread that shows it, for that can have changed on the way there.</param>
    /// <param name="onScreen">Does something on that thread.</param>
    internal static async Task WhenItMayAsync(Func<bool> may, Func<Func<bool>, Task<bool>> onScreen, Action tell)
    {
        while (!may() || !await onScreen(() =>
        {
            if (!may()) return false;
            tell();
            return true;
        })) await Task.Delay(500);
    }

    /// <summary>What can be done about one that could not go on. Once another has begun, that is worked on, and there is only what was made to look at.</summary>
    /// <param name="hasOne">Whether there is an assistant to try it with.</param>
    /// <param name="toSignInTo">The one somebody has to sign in to first, when it is there.</param>
    private (string, Action) Mending(Job job, bool hasOne, Assistant? toSignInTo)
    {
        bool IsLast() => _jobs.Latest is { IsWorking: false } last && last.Begun == job.Begun;
        void TryAgain()
        {
            if (_safetyMode == SafetyMode.DryRun) Say(Face.Notice, DoesNothing);
            else
            {
                if (IsLast()) _jobs.GoOn();
                // It can have gone on by itself, or another one begun, while this stood there. No press is without an answer.
                if (_jobs is { IsWorking: true, Latest: { } on }) Say(Face.Notice, on.Begun == job.Begun ? GoingOnWith(on) : NowOn(on));
                else if (IsLast()) Say(Face.Stopped, "Stopped");
                else Open(Made(job));
            }
            RefreshTray();
        }
        if (!IsLast()) return ("Open", () => Open(Made(job)));
        // To try again is no use before there is one.
        if (!hasOne)
            return string.IsNullOrWhiteSpace(_config.Assistant) && string.IsNullOrWhiteSpace(_config.AssistantCommand) ? Connecting : ("Open settings", OpenSettings);
        // Windfall gets to know when somebody has signed in to one of these, and goes on by itself.
        return toSignInTo is { SignIn: not null } its && Connector.All.Any(c => c.Id == its.Id) ? SigningIn(its, TryAgain) : ("Try again", TryAgain);
    }

    /// <summary>What came of the work: the finished thing when there is one of it, and otherwise the folder with all of it.</summary>
    private static string Made(Job job) => job.Made ?? job.Folder;

    private bool MayTell => IsSomeoneHere && !_jobStop.Holds && _card is null && !_capsule.OffersToGoOn && !_assistant.IsBusy && _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode);

    /// <summary>Whoever can use it already need not wait for the best it can be.</summary>
    private async Task TellFirstAsync(Job job)
    {
        var ended = Volatile.Read(ref _jobsEnded);
        bool IsGoingOn() => _jobs.Latest is { IsWorking: true, Made: not null } now && now.Begun == job.Begun && Volatile.Read(ref _jobsEnded) == ended;
        // The last thing to be done can be to write it. Then there is no better version coming, and the end is told of instead.
        await Task.Delay(TimeSpan.FromSeconds(20));
        while (IsGoingOn() && (!MayTell || Volatile.Read(ref _untold) > 0)) await Task.Delay(500);
        const string text = "There is a first version to try. I am still making it better.";
        _ = Dispatcher.BeginInvoke(() =>
        {
            // What tells of the end comes this way too, after it.
            if (!IsGoingOn() || !MayTell || Volatile.Read(ref _untold) > 0 || _inputGuard.IsEmergencyStopped) return;
            _remarkedAtMs = Environment.TickCount64;
            if (_tts.Enabled) _tts.SpeakAsync(text);
            _voice.KeepAwake();
            _capsule.Answer(job.Title, text, TimeSpan.FromSeconds(30), ("Open", () => Open(Made(job))));
        });
    }

    /// <summary>
    /// Whether a stop is about the work in the background. Esc twice is about everything, also what only waits. Any other is about what is worked on, when that is what can be seen, or when there is nothing else that could be meant.
    /// </summary>
    private bool IsAboutJob(bool isAll) => isAll ? _jobs.IsWorking || _jobs.Waiting.Count > 0 || _jobs.Latest is { State: JobState.Failed, SignInTo: not null }
        : _jobs.IsWorking && (_executor.IsActingForWork || Volatile.Read(ref _jobAsks) is not null || (!_assistant.IsBusy && Volatile.Read(ref _routine) is null && _besideNow == _besideForJob &&
        (_besideForJob > 0 || _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode))));

    /// <summary>A stop of the user's own is about all of it, for nothing may begin right after that.</summary>
    private StoppedWork StopJobs()
    {
        // Those that wait first, or the next one would begin.
        var gone = _jobs.EmptyLine();
        _jobs.Stop(null, out var stopped);
        _screen.Release();
        _ = Dispatcher.BeginInvoke(() => { RefreshTray(); Look.IsInRecordings = false; });
        return new StoppedWork(stopped, gone);
    }

    /// <summary>For a stop that has a button to undo it.</summary>
    /// <returns>What has been stopped since everything stands still, by this press or one before it, or null.</returns>
    private StoppedWork? StopJobsForNow(bool isAll)
    {
        // A second press can come before the first one is done with.
        lock (_stopping)
        {
            if (!IsAboutJob(isAll)) return _stoppedJobs;
            var what = StopJobs();
            return _stoppedJobs = _stoppedJobs?.And(what) ?? what;
        }
    }

    /// <summary>The button beside "Stopped", which says what was stopped: all of that goes on. Anything else that lifts a stop is about something new, and what was stopped stays so.</summary>
    private void ResumePressed()
    {
        var stopped = Interlocked.Exchange(ref _stoppedJobs, null);
        LiftStop();
        TakeUp(stopped);
    }

    private void TakeUp(StoppedWork? stopped)
    {
        var on = stopped is null ? null : _jobs.TakeUpAgain(stopped);
        RefreshTray();
        if (on is not null)
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "job_resumed", _safetyMode.ToString(), "", "", on.Title, true));
            Say(Face.Notice, GoingOnWith(on));
        }
        else if (stopped?.Job is { } its && _safetyMode == SafetyMode.DryRun) Say(Face.Notice, $"“{its.Title}” does not go on in a dry run");
        else GoOnWithLine();
    }

    private void OnJobItem()
    {
        if (_jobs.IsWorking || _jobs.Waiting.Count > 0)
        {
            var stopped = StopJobs();
            Say(Face.Done, PlainWords.Stopped(stopped), ("Resume", () =>
            {
                if (_inputGuard.IsEmergencyStopped) LiftStop();
                TakeUp(stopped);
            }));
        }
        else if (_jobs.Latest is { } job) Open(Made(job));
    }

    /// <param name="goesOn">Whether it answers what the assistant asked, or was said while it worked. Anything else is a new request, and what was wanted before is no part of it.</param>
    private void Heard(string said, bool goesOn) => _oneBegins.Said.Take(OnItsWay(said, goesOn));

    /// <summary>It counts as said, and nobody has heard it yet.</summary>
    private SaidTogether.Sentence OnItsWay(string said, bool goesOn)
    {
        _isOpen = false;
        // A word more, and the answer to a question, are about the same as what was said before.
        if (!goesOn) _spokenOf = _jobs.Latest;
        return _oneBegins.Said.Add(said, goesOn);
    }

    private IReadOnlyList<string> SaidNow() => _oneBegins.Said.Now;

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
