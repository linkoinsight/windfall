using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using System.Windows;
using System.Windows.Interop;
using Microsoft.Win32;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Languages;
using Windfall.Core.Macros;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.Ipc;
using Windfall.Daemon.UI;
using Windfall.Native.Beside;
using Windfall.Native.Capture;
using Windfall.Native.Facts;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Windfall.Native.World;
using Application = System.Windows.Application;
using Forms = System.Windows.Forms;
using Point = System.Windows.Point;
using Shortcut = Windfall.Native.Hooks.Shortcut;

namespace Windfall.Daemon;

public partial class App : Application, ISettingsHost
{
    private Mutex? _singleInstanceMutex;
    private EventWaitHandle? _shown;
    private Updates? _updates;
    private WindfallConfig _config = new();
    private SafetyMode _safetyMode = SafetyMode.TieredLive;
    private volatile AgentVisualState _visualState = AgentVisualState.Idle;
    private string? _lastInterruptReason;

    private ElementRegistry _registry = null!;
    private UiTreeInspector _inspector = null!;
    private DesktopWorldModel _worldModel = null!;
    private ScreenCapturer _capturer = null!;
    private RiskPolicyEngine _riskEngine = null!;
    private AuditLogger _audit = null!;
    private TaskTimingTracker _timings = null!;
    private string? _lastToolFailure;
    private MacroStore _macros = null!;
    private WindfallMemoryStore _memory = null!;
    private GlobalInputGuard _inputGuard = null!;
    private InputExecutor _executor = null!;
    private LocalTtsEngine _tts = null!;
    private InstalledApps _apps = null!;
    private VoiceSessionController _voice = null!;
    private AssistantDesk _assistant = null!;
    private ComputerFacts _facts = null!;
    private readonly Connector _connector = new();
    private WindfallPipeServer _pipeServer = null!;
    private WebBeside _beside = null!;
    private volatile WebView? _seen;
    private int _isSeenNew, _besideNow, _isHearingBetter, _isVoiceComing;
    private long _voiceAgainMs;
    private double? _voiceCame;
    // The assistant has read something aloud, which what it says of that would cut short.
    private volatile bool _hasRead;
    private volatile string _besideWhat = "";
    private volatile bool _isSignInAwaited;
    // Goes off when everything is stopped, for work that another program has asked for.
    private CancellationTokenSource _halt = new();
    // Goes off when the user chooses which languages Windfall hears.
    private CancellationTokenSource _otherSpeechChosen = new();

    private CapsuleWindow _capsule = null!;
    private PointerWindow _pointer = null!;
    private OverlayWindow _overlay = null!;
    private SettingsWindow? _settings;
    private ActivityWindow? _activity;
    private AppsWindow? _appsWindow;
    private RoutinesWindow? _routinesWindow;
    private Forms.NotifyIcon _trayIcon = null!;
    private Forms.ToolStripMenuItem _listenItem = null!;
    private Forms.ToolStripMenuItem _typeItem = null!;
    private Forms.ToolStripMenuItem _wakeItem = null!;
    private Forms.ToolStripMenuItem _jobItem = null!, _beginItem = null!;
    private Forms.ToolStripMenuItem _laterItem = null!;

    // Stopped by voice: the next thing asked for lifts it.
    private volatile bool _stoppedByVoice;
    // Continuous offline voice typing ("dictate until I say stop"), locked to the window and field where it started.
    private readonly DictationSession _dictation = new();
    // What the assistant said last was a question.
    private volatile bool _hasAsked;
    // The language the user last spoke, so confirmation questions appear in that language.
    private volatile string _spokenLanguage = SpokenLanguage.FromCulture(CultureInfo.CurrentUICulture);
    private const string VoiceStop = "Voice stop", StopPressed = "Stop was clicked.";

    // Told to close. Ctrl+Space brings it back.
    private volatile bool _switchedOff;
    private volatile bool _voiceWaits;

    // New keys are being chosen, and pressing them must not start anything.
    private volatile bool _shortcutPaused;
    private readonly Lock _changing = new();

    // Somebody has pressed the keys and is looking at the screen.
    private volatile bool _someoneWaits;
    private (long Window, long AtMs)? _askedIn;

    // The last thing done for the request the assistant is working on, and whether it went well.
    // Well is null when it was carried out, but could not be seen to happen.
    private (string What, bool? Well)? _lastDone;
    private volatile bool _saidNo;

    // What the assistant is working on just now. Each request has one of its own, so that one that ends late does not take away the next one's.
    /// <param name="Arranged">What it is, when it was asked for before, for now.</param>
    private sealed record Work(string Text, Arranged? Arranged = null)
    {
        /// <summary>What they had said for it when something in it took a yes and nobody was there to give it. They are asked again when they are back, and what they say then is no part of it.</summary>
        public volatile IReadOnlyList<string>? Left;

        public bool IsLeft => Left is not null;

        /// <summary>What they asked for, when it can be gone on with after they have stopped it by taking over. Null for what is no request of their own from just now.</summary>
        public string? Asked { get; init; }
    }

    // The request a step belongs to, when it is one of the assistant's that talks with the user. A program of its own that asks for something at the same time has none.
    private readonly AsyncLocal<Work?> _stepOf = new();

    private sealed record RoutineRescue(MacroDefinition Routine, string Name, int RecordedBeforeRescue);
    private Work? _work;
    private CancellationTokenSource? _routine;
    // The quick command that is being done, for what is called on its way, and the one whose question is on the screen.
    private readonly AsyncLocal<CancellationTokenSource?> _quick = new();
    private CancellationTokenSource? _quickAsks;
    // The one that talks with the user has a question on the screen, and hears nothing until it is answered.
    private volatile Asks? _talkAsks;
    // Whether something filled the whole screen when they asked.
    private bool _wasFilled;

    /// <summary>A question that a request has asked, until that request is over. The next one it asks is another, so no record.</summary>
    private sealed class Asks(CancellationToken request)
    {
        public CancellationToken Request { get; } = request;
    }

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        NativeMethods.EnablePerMonitorDpiV2();
        WindfallPaths.EnsureDirectories();

        _singleInstanceMutex = new Mutex(true, Program.OneName, out var isNew);
        _shown = Program.Shown();
        if (!isNew)
        {
            // Somebody who opens Windfall when it is already there wants to see it. An assistant that starts it only wants it to be there.
            if (!e.Args.Contains(Program.Quietly))
            {
                NativeMethods.AllowSetForegroundWindow(NativeMethods.ASFW_ANY);
                _shown.Set();
            }
            Shutdown(0);
            return;
        }
        ThreadPool.RegisterWaitForSingleObject(_shown, (_, _) => Dispatcher.BeginInvoke(() => { if (_capsule is not null) OpenSettings(); }), null, Timeout.Infinite, executeOnlyOnce: false);

        _config = ConfigLoader.LoadEffective();
        _safetyMode = _config.DefaultSafetyMode;

        _registry = new ElementRegistry();
        _inspector = new UiTreeInspector(_registry);
        _worldModel = new DesktopWorldModel(_inspector, () => _config) { IsListening = () => _voice.IsSessionActive || (_config.EnableWakeWord && !_switchedOff && !_voiceWaits) };
        _capturer = new ScreenCapturer(_registry) { Reader = _inspector };
        _riskEngine = new RiskPolicyEngine();
        _audit = new AuditLogger();
        _timings = new TaskTimingTracker(new TaskTimingLogger());
        _macros = new MacroStore();
        _memory = new WindfallMemoryStore();
        _inputGuard = new GlobalInputGuard(_config.DoubleEscWindowMs, _config.HumanInterruptMouseDeltaPx) { Talk = TalkKeys };
        _executor = new InputExecutor(_registry, _inspector, _riskEngine, _inputGuard, _audit, _macros, _capturer);

        _beside = new WebBeside(_riskEngine, _audit, WindfallPaths.BrowserDir)
        {
            IsStopped = () => _inputGuard.IsEmergencyStopped,
            QuestionLanguage = () => _spokenLanguage,
            Asks = (question, ct) => _beside!.IsActingForWork ? AskForJobAsync(question, ct, orLater: true) : AskAloneAsync(question, AgentVisualState.Acting, ct),
            Looks = view =>
            {
                // The last picture of a page may come when something is being done on the screen already.
                if (view is not null && _besideNow == 0 && _visualState == AgentVisualState.Acting) return;
                // Only the latest one is worth drawing.
                _seen = view;
                if (Interlocked.Exchange(ref _isSeenNew, 1) == 0)
                    Dispatcher.BeginInvoke(() => { Interlocked.Exchange(ref _isSeenNew, 0); if (_seen is null || _besideNow > 0 || _visualState != AgentVisualState.Acting) _capsule.ShowPage(_seen); }, System.Windows.Threading.DispatcherPriority.Background);
            },
            Waits = isWaiting =>
            {
                var was = _isSignInAwaited;
                _isSignInAwaited = isWaiting;
                if (_inputGuard.IsEmergencyStopped || !(was || isWaiting)) return;
                if (isWaiting) Say(Face.Working, "Waiting for you to sign in", turn: Turn.Unknown);
                else if (_besideNow > 0) Say(Face.Working, _besideWhat, turn: Turn.Theirs);
                // Whoever asked for it has gone on without it.
                else if (!_assistant.IsBusy) Say(Face.Rest);
            }
        };

        _tts = new LocalTtsEngine { Enabled = _config.EnableLocalTts };
        if (_config.EnableLocalTts) HaveVoice(isAsked: false);
        _apps = new InstalledApps();
        _executor.InstalledPrograms = () => (_apps.Current, _apps.All);
        _voice = new VoiceSessionController(_tts, new WakePhrase(_config.WakePhrase, _config.WakeHeardAs), _config.EnableWakeWord)
        {
            HasMicrophone = () => VoiceSessionController.IsMicrophoneThere,
            Model = () => SpeechModel.For(_config.SpeechLanguages, UserLanguages.InWindows),
            ComingModel = () => SpeechModel.Better(_config.SpeechLanguages, UserLanguages.InWindows),
            IsName = said => !_dictation.IsActive && (_macros.MatchVoiceTrigger(said) ?? _macros.MatchStarted(said)) is not null,
            EndAfterSilence = TimeSpan.FromSeconds(_config.EndSessionAfterSeconds),
            IsBusy = () => _visualState is AgentVisualState.Thinking or AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode,
            MayDoze = () => _assistant?.IsBusy == true && !_dictation.IsActive && _visualState is not (AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode),
            HasAsked = () => _hasAsked,
            IsDictating = () => _dictation.IsActive,
            Answers = (said, begun) => _capsule.Hear(said, begun, AnswerLanguages)
        };
        _assistant = new AssistantDesk(
            AssistantDesk.ToolsFile(AppContext.BaseDirectory), WindfallPaths.WorkDir, () => new AssistantChoice(_config.Assistant, _config.AssistantCommand, _config.AssistantModel))
        {
            MayDo = (name, step, ct) => MayDoAsync(name, step, ct),
            MayJudge = () => _safetyMode != SafetyMode.DryRun,
            MayStay = () => HasBeenHere(Lately) && ComputerFacts.HasRoomToSpare,
            IsSignedIn = async (who, ct) => Connector.All.FirstOrDefault(c => c.Id == who.Id) is { } what ? await _connector.IsSignedInAsync(what, ct) : null,
            Doing = ShowOwnStep,
            Stepped = step => _trail?.Saw(step),
            Remarked = text => Remark(PlainWords.Reading(text), aloud: true)
        };
        _facts = new ComputerFacts(() => _config is { TellAboutComputer: true } and ({ KnowsWhatGoesAlong: true } or { Introduced: false }), name => ConfigLoader.IsPrivateName(name, _config));
        SetUpJobs();
        SetUpLater();
        if (_config is { Introduced: true, KnowsWhatGoesAlong: false, TellAboutComputer: true }) _ = TellWhatGoesAlongAsync();

        _overlay = new OverlayWindow();
        _pointer = new PointerWindow();
        _capsule = new CapsuleWindow
        {
            IsAwake = () => _voice.IsSessionActive,
            IsStopped = () => _inputGuard.IsEmergencyStopped && !_stoppedByVoice,
            WorkingOn = () => Volatile.Read(ref _work)?.Text,
            // Not while the work in the background has a page beside the screen: whose turn it is changes with that.
            Request = () => ShownAs(Volatile.Read(ref _work), _screen.Has && Volatile.Read(ref _besideForJob) == 0 ? _jobs.Latest : null),
            IsScreenUsed = () => _executor.IsOnScreen || _dictation.IsActive,
            MakingMeanwhile = () => _shownJob,
            StaysOnScreen = _config.KeepLeafOnScreen,
            IsPageFolded = _config.FoldBackgroundPage,
            Spot = _config.CapsuleAt is [var x, var y] ? new Point(x, y) : null,
            IsFullLive = _safetyMode == SafetyMode.FullLive
        };

        SetUpTray();
        WireEvents();

        // An assistant that starts Windfall wants its hands and not its voice. What the voice needs is fetched when the user opens Windfall or talks to it.
        _voiceWaits = _config.EnableWakeWord && e.Args.Contains(Program.Quietly) && !_voice.Model().IsBegun;
        _switchedOff = _voiceWaits || (_config.EnableWakeWord && e.Args.Contains(Program.MicrophoneOff));
        _inputGuard.Start();
        _worldModel.Start();
        _pipeServer = new WindfallPipeServer(HandleIpcRequestAsync);
        _pipeServer.Start();
        // For the assistants that start it themselves.
        _ = ToolsProgram.ReadyAsync(AssistantDesk.ToolsFile(AppContext.BaseDirectory));

        if (_switchedOff) RefreshTray();
        else if (_config.EnableWakeWord) _ = Task.Run(() => _voice.SetWakeWordEnabledAsync(true));
        else if (!_config.Introduced) Introduce();
        _capsule.Say(Face.Rest);
        // The voice takes a while to fetch the first time. Nobody has to wait for it to see what this is.
        if (!_config.Introduced && !_switchedOff && _config.EnableWakeWord && !_voice.Model().IsHere)
            Offer("Try Windfall. Pick one of these and watch. Speech is being downloaded, just this once.");
        Dispatcher.BeginInvoke(GetTypingReady, System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        GoOnWithJob();
        _updates = new Updates(() => _config.KeepUpToDate);
        _updates.Waits += () => Dispatcher.BeginInvoke(OnUpdateWaits);
        if (e.Args.FirstOrDefault(a => a.StartsWith(Program.InsteadOf, StringComparison.Ordinal)) is { } before)
        {
            _cannotTakeOver = before == Program.InsteadOf + WindfallPaths.Version;
            if (!e.Args.Contains(Program.Quietly)) Say(_cannotTakeOver ? Face.Trouble : Face.Done, _cannotTakeOver ? NotInPlace : $"Windfall is now {WindfallPaths.Version}");
        }
        _ = Task.Run(Program.LetAppsFollowAsync);
        _ = Task.Run(LookForSignInsAsync);
        if (!_voiceWaits && string.IsNullOrWhiteSpace(_config.AssistantCommand)) _ = Task.Run(CompleteAsync);
        // The first time takes longer than the others, and somebody will be waiting then.
        _ = Task.Run(() => Glass.IsOn ? Glass.Source(new Int32Rect(0, 0, 48, 48)) : null);

        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "daemon_started", _safetyMode.ToString(), "", "Windfall.Daemon", "Windfall is ready", true));
    }

    private async Task CompleteAsync()
    {
        if (AssistantCatalog.Choose(_config.Assistant, null) is not { } its)
        {
            await _connector.CompleteAsync(_config.Assistant, CancellationToken.None);
            return;
        }
        // It works without this, and Windows has enough to do when it has just been started.
        await Task.Delay(TimeSpan.FromMinutes(1));
        await _connector.KeepAtHandAsync(its.Id, CancellationToken.None);
    }

    private Shortcut TalkKeys => Shortcut.Parse(_config.Hotkey) ?? Shortcut.Default;

    private string TalkKeysText => TalkKeys.ToString().Replace("+", " + ");

    private void WireEvents()
    {
        _executor.VirtualCursorHandler = (target, _, _) => Dispatcher.BeginInvoke(() => _pointer.PointAt(target));
        _executor.IsOwnWindow = w => w.ProcessId == Environment.ProcessId;
        LiveElementReader.StandAside = _capsule.StandAside;
        LiveElementReader.StandAsideAt = _capsule.StandAsideAt;
        LiveElementReader.StandBack = _capsule.StandBack;
        _inputGuard.TakesPress = _capsule.TakesPress;
        _inputGuard.PressTaken += _capsule.Press;
        _executor.StandBack = _capsule.StandBack;
        _executor.QuestionLanguage = () => _spokenLanguage;
        _executor.ConfirmationHandler = (_, _, question, ct) => AskOnScreenAsync(question, _executor.IsActingForWork, ct, orLater: true);
        _executor.StateChangedHandler = (state, text) =>
        {
            // What has been taken back ends while the next thing is already being thought about.
            if (state == AgentVisualState.Idle && _visualState is not (AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation)) return;
            _visualState = state;
            if (state != AgentVisualState.Acting) return;
            // What is done on the screen has nothing to do with the page in the background.
            if (_besideNow == 0) { _seen = null; _ = Dispatcher.BeginInvoke(() => _capsule.ShowPage(null)); }
            SayOnScreen(text);
        };
        // Not before: what was refused or got a no has not touched anything. Most of what needs no thought is over before anybody could read whose turn it is, and what they
        // dictate they do themselves.
        _executor.Acts = text => SayOnScreen(text, _quick.Value is not null || _dictation.IsActive ? null : Turn.Windfalls);
        void SayOnScreen(string text, Turn? turn = null)
        {
            var forJob = _executor.IsActingForWork;
            if (text.Length == 0) text = (forJob ? _jobs.Latest?.Title : Volatile.Read(ref _work)?.Text) ?? "Working";
            // The work in the background does not take away what is offered to them.
            _ = Dispatcher.BeginInvoke(() => { if (!forJob || !_capsule.OffersToGoOn) _capsule.Say(Face.Working, text, turn: turn); });
        }

        _inputGuard.PhysicalLeftClickObserved += (x, y) => Dispatcher.BeginInvoke(() => _overlay.NotifyPhysicalClick(x, y));
        _inputGuard.SingleEscapePressed += () =>
        {
            // In the line they write in, it takes away that line and nothing else.
            if (_typing?.HasEscape == true) return;
            Dispatcher.BeginInvoke(() =>
            {
                if (_dictation.IsActive) StopDictation("Stopped dictating");
                // An answer to a question they had about a step leaves the step where it is.
                if (_capsule.Face == Face.Answer && _overlay.IsGuiding) { _capsule.Dismiss(); _overlay.TellAgain(); return; }
                _capsule.Deny();
                _capsule.Dismiss();
                EndLesson();
                _overlay.Clear();
            });
        };
        _inputGuard.EmergencyStopTriggered += reason =>
        {
            _jobStop.Reset();
            _dictation.Stop();
            var byVoice = reason.StartsWith(VoiceStop, StringComparison.Ordinal);
            if (!byVoice) _stoppedByVoice = false;
            var stopped = StopJobsForNow(isAll: !byVoice && reason != StopPressed);
            if (byVoice && _stoppedByVoice && stopped is null) _jobStop.IsForTalk(() => _jobs.IsWorking);
            TakeBack(ref _jobAsks);
            _lastInterruptReason = reason;
            _visualState = AgentVisualState.EmergencyStopped;
            _lesson = null;
            Volatile.Write(ref _work, null);
            TakeBack(ref _routine);
            _assistant.Cancel();
            Interlocked.Exchange(ref _halt, new CancellationTokenSource()).Cancel();
            _tts.Stop();
            Dispatcher.BeginInvoke(() =>
            {
                _capsule.Deny();
                _overlay.Clear();
                _capsule.Say(Face.Stopped, stopped is not null ? PlainWords.Stopped(stopped) : (_stoppedByVoice ? "Stopped. What would you like instead?" : "Stopped"));
            });
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "emergency_stop", _safetyMode.ToString(), "", "", reason, true));
        };
        _inputGuard.HumanInterruptTriggered += (reason, forWork) =>
        {
            if (forWork)
            {
                _screen.TakenBack();
                _visualState = RestingState;
                Say(Face.Paused, "The screen is yours again");
                _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "screen_taken_back", _safetyMode.ToString(), "", "", reason, true));
                return;
            }
            var wasDictating = _dictation.Stop();
            _lastInterruptReason = reason;
            _visualState = AgentVisualState.Paused;
            _lesson = null;
            var work = Interlocked.Exchange(ref _work, null);
            TakeBack(ref _routine);
            _assistant.Cancel();
            // It may have been a bump, and nobody should have to say it all again for that. When nothing was to be done anyway there is nothing to go on with.
            if (work?.Asked is { } asked && !wasDictating && _safetyMode != SafetyMode.DryRun && SaidNow() is { Count: > 0 } said)
            {
                if (!SecretFields.MayHold(said)) Remember(string.Join(" ", said), AssistantPrompt.StoppedByHand);
                var since = _oneBegins.Begun;
                Dispatcher.BeginInvoke(() => _capsule.Say(Face.Paused, TookOver, TimeSpan.FromSeconds(12), help: ("Go on", () => _ = Task.Run(() => GoOnAsync(asked, said, since)))));
            }
            else Say(Face.Paused, TookOver);
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "human_interrupt", _safetyMode.ToString(), "", "", reason, true));
        };
        _inputGuard.TalkPressed += letGo => _ = Task.Run(() => TalkAsync(letGo));

        _voice.PartialTranscriptChanged += words => Say(Face.Hearing, words);
        _voice.LevelChanged += level => Dispatcher.BeginInvoke(() => _capsule.Hear(level), System.Windows.Threading.DispatcherPriority.Background);
        _voice.Preparing += done =>
        {
            Dispatcher.BeginInvoke(() => _settings?.TellSpeech(done));
            // Another one is being fetched while this one goes on hearing: that is no reason to cover an answer.
            if (_voice.IsModelLoaded) return;
            // Somebody who types meanwhile wants to read the answer.
            if (done is { } share) Dispatcher.BeginInvoke(() =>
            {
                if (_capsule.Face is Face.Rest or Face.Notice or Face.Listening && !_capsule.IsOffering) _capsule.Say(Face.Notice, $"Getting the voice ready, {share:P0}. Only needed once. Press {TypeKeysText} to type meanwhile");
            });
            else if (_someoneWaits) Say(Face.Notice, "One moment…");
        };
        _voice.Ready += () =>
        {
            Dispatcher.BeginInvoke(() => _settings?.TellSpeech());
            if (!_config.Introduced) Introduce();
            _ = Task.Run(HearBetterAsync);
        };
        _voice.Trouble += text =>
        {
            Dispatcher.BeginInvoke(() => _settings?.TellSpeech());
            Say(Face.Trouble, text);
        };
        _voice.NoMicrophone += () =>
        {
            if (MicrophoneIsOff) Say(Face.Trouble, $"Windfall cannot hear you. Windows is not letting apps use the microphone. Press {TypeKeysText} to type instead.", ("Turn it on", () => Open("ms-settings:privacy-microphone")));
            // Somebody has pressed the keys to ask for something, and can do that without one.
            else if (_someoneWaits) _ = Task.Run(() => TypeAsync(Interlocked.Exchange(ref _isToldOfNone, 1) == 0 ? "No microphone was found, so type it instead." : null));
            else if (!_config.Introduced) Introduce(inWriting: true);
            else Say(Face.Notice, $"No microphone found. Press {TalkKeysText} to type to Windfall");
        };
        _voice.SessionStateChanged += active =>
        {
            _lastUsed = Environment.TickCount64;
            if (!active) _dictation.Stop();
            if (active && !_isTalkUndecided) GetReady();
            // What was asked in the conversation before this one is not what the next "no" is about.
            _hasAsked = _isOpen = false;
            if (active && _visualState == AgentVisualState.Idle) _visualState = AgentVisualState.Listening;
            if (!active && _visualState == AgentVisualState.Listening) _visualState = AgentVisualState.Idle;
            Dispatcher.BeginInvoke(() =>
            {
                if (active) _capsule.Say(Face.Listening);
                else if (_capsule.Face is Face.Listening or Face.Hearing) _capsule.Say(Face.Rest);
                RefreshTray();
            });
        };
        _voice.WakeWordTriggered += heard =>
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "wake_word_triggered", _safetyMode.ToString(), "", "Windfall.Audio", heard, true));
        _voice.LocalStopWordTriggered += word =>
        {
            // Stopped with the keys or the button already: then saying it too does not make it any easier to lift.
            if (!_inputGuard.IsEmergencyStopped) _stoppedByVoice = true;
            _inputGuard.TriggerEmergencyStop($"{VoiceStop} '{word}'");
        };
        _voice.DictationStopRequested += () => StopDictation("Stopped dictating");
        _voice.NewWakePhraseRequested += ChangeWakePhrase;
        _voice.Thanked += () => { if (Volatile.Read(ref _work) is { } work) Say(Face.Working, work.Text); };
        _voice.HideUiRequested += () => _ = Task.Run(SwitchOffAsync);
        _voice.UtteranceRecognized += said => _ = HandleVoiceUtteranceAsync(said);

        _capsule.StopClicked += () => _inputGuard.TriggerEmergencyStop(StopPressed);
        _capsule.ResumeClicked += ResumePressed;
        _capsule.LeafClicked += () => _ = Task.Run(ToggleListeningAsync);
        _capsule.TypeClicked += () => _ = Task.Run(() => TypeAsync());
        _capsule.Tried += words => _ = Task.Run(() => SentAsync(words));
        _capsule.LinkClicked += link => Open(link.AbsoluteUri);
        _capsule.TypeHint = $"Type instead ({TypeKeysText})";
        _capsule.Sized += () => _typing?.MakeRoom(_capsule.Taken);
        // An answer to a question they had about a step leaves the step where it is.
        _capsule.Dismissed += closed => { if (closed == Face.Answer) _overlay.TellAgain(); else _overlay.Clear(); };
        _capsule.PageFolded += folded => Change(c => c with { FoldBackgroundPage = folded }, nameof(WindfallConfig.FoldBackgroundPage));
        _capsule.Moved += at => Change(c => c with { CapsuleAt = [Math.Round(at.X, 4), Math.Round(at.Y, 4)] }, nameof(WindfallConfig.CapsuleAt));
        (_overlay.Read, _overlay.UsedAt) = (ReadGuided, () => Math.Max(_inputGuard.UsedAtMs, Volatile.Read(ref _dictatedMs)));
        _overlay.StepChanged += TellStep;
        _overlay.Ended += GuideEnded;

        SystemEvents.UserPreferenceChanged += OnLooksChanged;
    }

    /// <summary>Nothing of the conversation goes along with what is asked next, nor of those before it.</summary>
    private void StartOver()
    {
        _assistant.StartOver();
        lock (_talk) _talk.Clear();
    }

    private AgentVisualState RestingState => _voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle;

    private void Say(Face face, string text = "", (string Label, Action Do)? help = null, Turn? turn = null) => Dispatcher.BeginInvoke(() => _capsule.Say(face, text, help: help, turn: turn));

    private const string TookOver = "Stopped because you took over", DoesNothing = "Windfall is set to do nothing now";

    private (string Label, Action Do) Connecting => ("Connect", () => { OpenSettings(); _settings?.OfferAssistants(); });

    /// <param name="then">What waited for it, and comes before anything else that did.</param>
    private async void SignIn(Connectable what, Action? then = null)
    {
        try
        {
            await _connector.SignInAsync(what, _halt.Token);
            var isSignedIn = await _connector.IsSignedInAsync(what, _halt.Token);
            // One that does not tell is tried.
            if (isSignedIn == false) return;
            then?.Invoke();
            KeepSignIn(what.Id, true);
        }
        catch (OperationCanceledException) { }
        catch (AssistantProblem ex) { Say(Face.Trouble, ex.Message); }
    }

    /// <summary>Somebody can have signed in outside Windfall, or while it was closed.</summary>
    private async Task LookForSignInsAsync()
    {
        try
        {
            foreach (var what in Connector.All.Where(c => _config.NotSignedIn.Contains(c.Id)))
            {
                if (await _connector.IsSignedInAsync(what, _halt.Token) != true) continue;
                KeepSignIn(what.Id, true);
                _ = Dispatcher.BeginInvoke(() => { if (_connecting is null) _settings?.TellConnected(null); });
            }
        }
        catch (OperationCanceledException) { }
    }

    private void KeepSignIn(string id, bool isSignedIn)
    {
        if (_config.NotSignedIn.Contains(id) == isSignedIn) Change(c => c with { NotSignedIn = isSignedIn ? [.. c.NotSignedIn.Where(n => n != id)] : [.. c.NotSignedIn, id] }, nameof(WindfallConfig.NotSignedIn));
        if (!isSignedIn || !_jobs.SignedIn(id)) return;
        if (_jobs is not { IsWorking: true, Latest: { } on }) { GoOnWithLine(); return; }
        _ = Dispatcher.BeginInvoke(RefreshTray);
        _ = TellGoingOnAsync(on);
    }

    private (string, Action) SigningIn(Assistant who, Action? then = null) =>
        ("Sign in", () => { if (Connector.All.FirstOrDefault(c => c.Id == who.Id) is { } known) SignIn(known, then); else Open(who.SignIn!, WindfallPaths.WorkDir); });

    private long _lastUsed = Environment.TickCount64;
    private long _slept = Slept;
    private DateTime? _waitsSince;
    // Tried again only when the user asks for it, or Windfall would go on starting over.
    private bool _cannotTakeOver;
    private const string NotInPlace = "The new version could not be put in place. Restart the computer and try again.";

    // Since the computer was started.
    private static long Slept => Environment.TickCount64 - Awake.Ms;

    /// <summary>A new version is here. It takes the place of this one while nobody is there to notice. Where that never happens, the user is asked once.</summary>
    private void OnUpdateWaits()
    {
        _settings?.TellVersion();
        var isFirst = _waitsSince is null;
        _waitsSince ??= DateTime.UtcNow;
        if (_cannotTakeOver) return;
        // Somebody who has just opened the lid is there, although nothing has been touched for as long as it was closed.
        if (Slept - _slept > 60_000) (_slept, _lastUsed) = (Slept, Environment.TickCount64);
        if (IsDoingNothing && IsLeftAlone) { if (TakeOver(Program.Quietly)) Shutdown(0); }
        else if (!isFirst && _waitsSince != DateTime.MaxValue && IsDoingNothing && IsSomeoneHere && DateTime.UtcNow - _waitsSince > TimeSpan.FromHours(24))
        {
            _waitsSince = DateTime.MaxValue;
            _capsule.Say(Face.Notice, $"Windfall {_updates!.Waiting} is here. It takes a few seconds.", help: ("Update", Update));
        }
    }

    private void Update()
    {
        if (TakeOver()) Shutdown(0);
        else Say(Face.Trouble, NotInPlace);
    }

    // A microphone that has been switched off stays off.
    private bool TakeOver(params string[] arguments) =>
        _updates?.TakeOver([.. arguments, Program.InsteadOf + WindfallPaths.Version, .. _config.EnableWakeWord && _switchedOff && !_voiceWaits ? [Program.MicrophoneOff] : Array.Empty<string>()]) == true;

    /// <summary>Whether nothing of the user's would be lost or forgotten if Windfall were started again.</summary>
    private bool IsDoingNothing => _capsule.Face == Face.Rest && _visualState == AgentVisualState.Idle && !_voice.IsSessionActive && !_assistant.IsBusy && !_jobs.IsWorking && Volatile.Read(ref _untold) == 0 && _doing is null or { IsCompleted: true } && _connecting is null
        && !_inputGuard.IsEmergencyStopped && !_beside.IsShown && new Window?[] { _settings, _activity, _appsWindow, _routinesWindow, _memoryWindow }.All(w => w is null);

    /// <summary>Whether nobody has touched the computer for a while, and neither the user nor another app has used Windfall.</summary>
    private bool IsLeftAlone => Math.Min(Environment.TickCount64 - _lastUsed, _inputGuard.Untouched.TotalMilliseconds) > TimeSpan.FromMinutes(10).TotalMilliseconds;

    private void Open(string what, string? folder = null)
    {
        try { Process.Start(new ProcessStartInfo(what) { UseShellExecute = true, WorkingDirectory = folder ?? "" })?.Dispose(); }
        catch (System.ComponentModel.Win32Exception ex) { Say(Face.Trouble, ex.Message); }
    }

    /// <summary>Shows what came of something, and starts the silence over: the user may have more to say now.</summary>
    /// <param name="byVoice">True for what the user asked for directly, which can be done while the assistant works on something else.</param>
    /// <param name="command">What it does, for when Windfall is set to do nothing and just tell.</param>
    private void Finish(ActionBatchResult result, string what, bool byVoice = false, string? command = null)
    {
        var onlyTold = result.IsOnlyTold ? command is null ? "Nothing was done" : $"{PlainWords.Short(PlainWords.Would(command), 160)}. Nothing was done" : null;
        if (_assistant.IsBusy && byVoice)
        {
            if (_visualState == AgentVisualState.Acting) _visualState = AgentVisualState.Thinking;
            // That stops the assistant too, and has been told.
            if (result.InterruptedByHuman || result.EmergencyStopped) return;
            // Done is done and can be seen. The assistant's work, with its Stop button, goes on.
            if (result.Succeeded || result.ConfirmationDenied) Say(Face.Working, Volatile.Read(ref _work)?.Text ?? "Working");
            else Say(Face.Trouble, PlainWords.Trouble(result));
            if (onlyTold is not null) Remark(onlyTold);
            return;
        }
        if (_assistant.IsBusy && onlyTold is not null)
        {
            // It tells the user itself what it would have done, and that is no tick.
            if (_visualState == AgentVisualState.Acting) _visualState = AgentVisualState.Thinking;
            return;
        }
        if (_assistant.IsBusy)
        {
            // There may be more to do. What came of it all is told when the assistant has finished.
            _lastDone = (result.Succeeded ? what : result.Summary, Went(result.Succeeded, result.Unconfirmed));
            _saidNo |= result.ConfirmationDenied;
            if (_visualState == AgentVisualState.Acting) _visualState = AgentVisualState.Thinking;
            return;
        }
        _visualState = RestingState;
        _voice.KeepAwake();
        // These have said so themselves.
        if (result.InterruptedByHuman || result.EmergencyStopped || result.ConfirmationDenied) return;
        if (onlyTold is not null) Say(Face.Notice, onlyTold);
        else if (result.Succeeded && result.Unconfirmed == 0) Say(Face.Done, what);
        else if (result.Succeeded) Say(Face.Notice, $"{what}, but I could not see it happen");
        else Say(Face.Trouble, PlainWords.Trouble(result));
    }

    /// <summary>What the assistant does without Windfall's tools: a command of its own, a page it reads, a service they have connected.</summary>
    private void ShowOwnStep(OwnStep step)
    {
        // In a dry run a command is refused, so nothing is done that could be told of.
        if (Volatile.Read(ref _work) is not { } work || _safetyMode == SafetyMode.DryRun && step.IsCommand) return;
        // What was said about the step before does not hold for one that opens something or works in a program they have open.
        var turn = _safetyMode == SafetyMode.DryRun ? (Turn?)null : step.IsBeside ? Turn.Theirs : Turn.Unknown;
        Dispatcher.BeginInvoke(() => { if (ReferenceEquals(Volatile.Read(ref _work), work)) _capsule.GoOnWith(PlainWords.Short(step.What, 60), turn); });
    }

    /// <summary>Something to read while the work goes on, below what is being done.</summary>
    private void Remark(string text, bool aloud = false)
    {
        if (text.Length == 0 || Volatile.Read(ref _work) is not { } work) return;
        // Nothing else can be heard while it is read aloud, not even "stop", so a long one is only shown.
        if (aloud && _tts.Enabled && !_hasRead && text.Length <= 160 && _visualState != AgentVisualState.AwaitingConfirmation) _tts.SpeakAsync(text);
        Dispatcher.BeginInvoke(() => _capsule.Remark(text, work.Text));
    }

    /// <param name="mayReply">True for what the assistant says, which can be answered.</param>
    private void Answer(string? title, string body, int atLeastMs = 0, bool mayReply = false)
    {
        _visualState = RestingState;
        _voice.KeepAwake();
        // Nobody listens for the answer of somebody who types, so a question is there until they have found the time to answer it.
        if (mayReply && _isWritten && _hasAsked) atLeastMs = Math.Max(atLeastMs, 60_000);
        Dispatcher.BeginInvoke(() => _capsule.Answer(title, body, TimeSpan.FromMilliseconds(atLeastMs), mayReply: mayReply && _isWritten));
    }

    /// <param name="inWriting">Whether there is no microphone to speak into.</param>
    private void Introduce(bool inWriting = false) => Dispatcher.BeginInvoke(() =>
    {
        // Whoever pressed one of the things to try while the speech was fetched is busy with that. Then this waits for the next time Windfall starts.
        if (_capsule.Face is not (Face.Rest or Face.Notice or Face.Listening)) return;
        Offer(inWriting ? $"Try Windfall. Pick one of these and watch. No microphone was found, so for everything else press {TalkKeysText} and type it."
            : $"Try Windfall. Pick one of these and watch, or {(_config.EnableWakeWord ? $"say “{_config.WakePhrase}”" : $"press {TalkKeysText}")} and say what you want done.");
        Change(c => c with { Introduced = true, KnowsWhatGoesAlong = true }, nameof(WindfallConfig.Introduced), nameof(WindfallConfig.KnowsWhatGoesAlong));
    });

    /// <summary>For somebody who had Windfall before it told the assistant about the computer: said once, when they are there to see it. Until then nothing of it goes along.</summary>
    private async Task TellWhatGoesAlongAsync()
    {
        const int ReadMs = 5000;
        var stays = TimeSpan.FromMinutes(1);
        // They may find the switch in the settings meanwhile, and know then.
        while (_config is { TellAboutComputer: true, KnowsWhatGoesAlong: false })
        {
            await Task.Delay(TimeSpan.FromSeconds(3));
            if (!HasBeenHere(TimeSpan.FromSeconds(10)) || !await Dispatcher.InvokeAsync(Tell)) continue;
            var shown = Environment.TickCount64;
            Face face;
            do await Task.Delay(200);
            while ((face = _capsule.Face) == Face.Notice && _inputGuard.UsedAtMs < shown + ReadMs);
            // Read, or closed by them. When nobody was there after all, or something else came over it at once, it is said another time.
            var stood = Environment.TickCount64 - shown;
            // Escape closes it too, and uses nothing.
            var isClosed = face == Face.Rest && _inputGuard.IsTouched && _inputGuard.Untouched.TotalMilliseconds < stood && stood < stays.TotalMilliseconds - ReadMs;
            if (isClosed || _inputGuard.UsedAtMs >= shown + ReadMs) Change(c => c with { KnowsWhatGoesAlong = true }, nameof(WindfallConfig.KnowsWhatGoesAlong));
        }

        bool Tell()
        {
            if (!IsDoingNothing) return false;
            _capsule.Say(Face.Notice, "Your AI now gets to know this computer. Disk space, sound, network and which programs run go along with what you ask, so that it answers faster.", stays,
                help: ("Turn off", () => Change(c => c with { TellAboutComputer = false, KnowsWhatGoesAlong = true }, nameof(WindfallConfig.TellAboutComputer), nameof(WindfallConfig.KnowsWhatGoesAlong))));
            return true;
        }
    }

    // Seen in seconds, and nothing that anybody would want undone.
    private static readonly string[] TriesByItself = ["Search YouTube for calm piano music", "Open Paint"];
    private static string[] TriesWithAssistant => ["Draw an orange cat in Paint", "Make a quick Snake game I can play", $"Show me how to turn on {(Look.IsDark ? "light" : "dark")} mode"];

    /// <summary>For somebody who is new here: a few things that are done when they are pressed, so that nobody has to think of something first.</summary>
    /// <param name="text">What it is, a full stop, and what to do.</param>
    private void Offer(string text)
    {
        // Nobody should have to ask for something first to learn that it takes one.
        var lacksOne = AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is not { } own || _config.NotSignedIn.Contains(own.Id);
        Dispatcher.Invoke(() => _capsule.Say(Face.Notice, lacksOne ? $"{text}\n\nFor more than everyday things, connect the AI you already have." : text, TimeSpan.FromMinutes(3),
            help: lacksOne ? Connecting : ("Type something else", () => _ = Task.Run(() => TypeAsync())), tries: lacksOne ? TriesByItself : TriesWithAssistant));
    }

    // Longer than a press, and shorter than anybody waits before they speak.
    private const int HeldAfterMs = 300;
    private volatile bool _isTalkUndecided;
    private readonly SemaphoreSlim _talkTurn = new(1, 1);

    /// <summary>Pressed, the talk keys start and end listening. Pressed twice, there is a line to write in. Held, what is said until they are let go is written where the cursor is.</summary>
    /// <param name="letGo">False when Escape was pressed before that.</param>
    private async Task TalkAsync(Task<bool> letGo)
    {
        var now = Environment.TickCount64;
        if (now - Interlocked.Exchange(ref _pressedMs, now) < TwiceWithinMs)
        {
            // A third press is not the second one of another pair.
            Interlocked.Exchange(ref _pressedMs, 0);
            await TypeAsync();
            return;
        }
        // Counted from the press, also when the words before it are still being found.
        var decided = Task.WhenAny(letGo, Task.Delay(HeldAfterMs));
        await _talkTurn.WaitAsync();
        try
        {
            if (letGo.IsCompleted && await decided != letGo)
            {
                // Said and over before the words before it had been found. Nobody heard it.
                Say(Face.Notice, "That was a little too soon. Say it again");
                return;
            }
            // Whoever has switched the microphone off and presses twice wants to type, and it is not to open for that.
            if (_switchedOff && await decided == letGo) await Task.Delay((int)Math.Clamp(now + TwiceWithinMs - Environment.TickCount64, 0, TwiceWithinMs));
            // The second press has come, now or while the words before were being found.
            if (Volatile.Read(ref _isTyping) == 1 || Interlocked.Read(ref _pressedMs) == 0) return;
            var wasListening = _voice.IsSessionActive;
            // Windfall would not hear anybody while it speaks itself.
            _tts.Stop();
            _voice.ForgetSound();
            // The microphone opens at once, so that the first word is not lost to finding out which of the two it is.
            _isTalkUndecided = true;
            var opening = wasListening ? Task.CompletedTask : ToggleListeningAsync();
            var isPress = await decided == letGo;
            // A headset can take a moment to wake up.
            while (!isPress && !_voice.IsSessionActive && !opening.IsCompleted && !letGo.IsCompleted) await Task.Delay(20);
            _isTalkUndecided = false;
            if (!isPress && _voice.IsSessionActive) await WriteWhatIsSaidAsync(letGo, wasListening);
            else if (!isPress || !await letGo)
            {
                // Escape, or let go before the voice was ready. The microphone is not to open for it later.
                if (!wasListening) _voice.StopSession();
            }
            else if (wasListening) await ToggleListeningAsync();
            else if (_voice.IsSessionActive) GetReady();
        }
        finally
        {
            _isTalkUndecided = false;
            _talkTurn.Release();
        }
    }

    private async Task WriteWhatIsSaidAsync(Task<bool> letGo, bool wasListening)
    {
        if (_inputGuard.IsEmergencyStopped) Resume();
        Say(Face.Listening, "Let go to write it, Esc to drop it");
        var held = Stopwatch.StartNew();
        var hearing = _voice.HearUntilAsync(letGo, thenStop: !wasListening);
        var field = CaptureDictationTarget();
        var isMeant = await letGo;
        var isShort = held.ElapsedMilliseconds < 700;
        var clock = Stopwatch.StartNew();
        if (isMeant && !isShort) Say(Face.Working, "Writing");
        var spoken = Tidied(await hearing);
        var heardAfter = clock.ElapsedMilliseconds;
        if (!isMeant || _inputGuard.IsEmergencyStopped)
        {
            if (!isMeant) Say(Face.Notice, "Nothing was written");
            return;
        }
        if (string.IsNullOrEmpty(spoken))
        {
            // A finger that was slow to come up. They meant to start or end listening.
            if (isShort && spoken is not null) await ToggleListeningAsync();
            else Say(Face.Notice, spoken is null ? "Windfall cannot hear you yet. Try again in a moment" : "I did not hear anything");
            return;
        }
        // Whoever says one thing after another presses again before the first has been written. The next is heard meanwhile, and written after it.
        _writing = WriteAfterAsync(_writing, field, spoken, clock, heardAfter, wasListening);
    }

    private Task _writing = Task.CompletedTask;
    // What they have Windfall write for them is their doing too.
    private long _dictatedMs;

    private async Task WriteAfterAsync(Task before, DictationTarget? field, string spoken, Stopwatch clock, long heardAfter, bool wasListening)
    {
        await before.ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);
        var written = field is null ? null : await _executor.WriteAsync(() => field.TextFor(spoken, CaptureDictationTarget()), field.WindowHandle, _config);
        Volatile.Write(ref _dictatedMs, Environment.TickCount64);
        // The text itself is never in the log.
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "voice_dictation", _safetyMode.ToString(), "", "", "Dictate", written?.Executed == true,
            $"{clock.ElapsedMilliseconds}ms after the keys were let go, heard after {heardAfter}ms: {written?.Status ?? "no field"}"));
        if (written?.Executed == true)
        {
            if (_inputGuard.IsTalkHeld) return;
            if (Volatile.Read(ref _work) is { } work) Say(Face.Working, work.Text);
            else Say(wasListening ? Face.Listening : Face.Rest);
        }
        // What was meant for a password is not shown.
        else if (field is null or { IsPassword: true }) Say(Face.Notice, "Windfall does not write here");
        // Nobody should have to say it again: it can be copied from there.
        else Answer(field.TakesText ? written?.Status is "wrong_field" or "wrong_window" ? "The cursor is somewhere else now" : "It could not be written here" : "There is no text field here", spoken);
    }

    private async Task ToggleListeningAsync()
    {
        // Turning the microphone off is not a way of going on.
        if (_inputGuard.IsEmergencyStopped && !_voice.IsSessionActive) Resume();
        _someoneWaits = true;
        try
        {
            // It is not open either when the voice could not be fetched the last time.
            var restoreWake = _config.EnableWakeWord && (_switchedOff || !_voice.IsHearing);
            _switchedOff = _voiceWaits = false;
            // Start the session first so the microphone opens at once even if the speech model is reloading from disk.
            var session = _voice.ToggleSessionAsync();
            if (restoreWake) await _voice.SetWakeWordEnabledAsync(true);
            await session;
        }
        finally { _someoneWaits = false; }
        _ = Dispatcher.BeginInvoke(RefreshTray);
    }

    private async Task SwitchOffAsync()
    {
        _dictation.Stop();
        _switchedOff = true;
        _tts.Stop();
        // End the active session before turning off the wake word so the speech model (~700 MB) is freed immediately.
        _voice.StopSession();
        await _voice.SetWakeWordEnabledAsync(false);
        _ = Dispatcher.BeginInvoke(() =>
        {
            _overlay.Clear();
            _capsule.Say(Face.Notice, $"The microphone is off. {TalkKeysText} brings me back.");
            RefreshTray();
        });
    }

    private void Resume()
    {
        LiftStop();
        // Nothing began meanwhile.
        GoOnWithLine();
    }

    private void LiftStop()
    {
        _stoppedJobs = null;
        _stoppedByVoice = false;
        _jobStop.Reset();
        _inputGuard.ResetSafetyLatches();
        _visualState = RestingState;
        Say(_voice.IsSessionActive ? Face.Listening : Face.Rest);
    }

    private void ChangeWakePhrase(string phrase)
    {
        if (WakePhrase.Problem(phrase) is { } problem)
        {
            Answer($"“{phrase}” does not work as a wake phrase", problem);
            return;
        }
        // Spelled the way the speech engine heard it, so it will recognise it again.
        Change(c => c with { WakePhrase = phrase, WakeHeardAs = [] }, nameof(WindfallConfig.WakePhrase), nameof(WindfallConfig.WakeHeardAs));
        Say(Face.Done, $"From now on, say “{phrase}”");
    }

    /// <summary>Stops what is going on there, if there is anything. It may be over in the same moment.</summary>
    /// <returns>Whether there was anything.</returns>
    private static bool TakeBack(ref CancellationTokenSource? what)
    {
        if (Interlocked.Exchange(ref what, null) is not { } it) return false;
        try { it.Cancel(); }
        catch (ObjectDisposedException) { return false; }
        return true;
    }

    private async Task HandleVoiceUtteranceAsync(VoiceUtteranceEvent evt)
    {
        var clock = Stopwatch.StartNew();
        // Known before anything takes time: a question that comes up afterwards is not what this is an answer to, and stands until they have answered it.
        var asked = _talkAsks;
        bool IsNo() => asked is { Request.IsCancellationRequested: false } && _talkAsks == asked;
        _hasAsked = false;
        _isWritten = evt.IsWritten;
        _spokenLanguage = SpokenLanguage.Detect(evt.Transcript, _spokenLanguage, UserLanguages.InWindows.Languages);

        // Having said stop, the next thing the user asks for is also leave to go on. Nothing else lifts it except the button.
        if (_stoppedByVoice)
        {
            _stoppedJobs = null;
            _stoppedByVoice = false;
            _jobStop.Reset();
            _inputGuard.ResetSafetyLatches();
            GoOnWithLine();
        }
        if (_inputGuard.IsEmergencyStopped) return;
        // A routine that is waiting for something gives way to what the user asks for now.
        TakeBack(ref _routine);
        // To talk of something else while a quick command asks is a no to it.
        TakeBack(ref _quickAsks);
        TakeBack(ref _jobAsks);

        if (_dictation.IsActive)
        {
            await DictateChunkAsync(evt.Transcript, clock);
            return;
        }

        if (await UndoesAsync(evt.Transcript)) return;
        if (SpokenCommands.TryMatchStartDictation(evt.Transcript, out var initialText))
        {
            var target = CaptureDictationTarget();
            if (!_dictation.Start(target))
            {
                Say(Face.Notice, "Click in a text field first");
                return;
            }
            // Whoever has typed it is not being listened to yet.
            if (!_voice.IsSessionActive) await ToggleListeningAsync();
            _voice.KeepAwake();
            if (!string.IsNullOrWhiteSpace(initialText))
                await DictateChunkAsync(initialText, clock);
            // Without a microphone there is nothing more to come, and nobody to say when it is over.
            if (!_voice.IsSessionActive) _dictation.Stop();
            if (_dictation.IsActive)
                Say(Face.Listening, "Dictating — say “stop” to finish");
            return;
        }

        if (ThoughtSwitch.TryMatch(evt.Transcript, out var gear))
        {
            Change(c => c with { DefaultBrainGear = gear }, nameof(WindfallConfig.DefaultBrainGear));
            Say(Face.Done, gear switch { BrainGear.Lite => "Quick thinking", BrainGear.Pro => "Thorough thinking", _ => "Automatic thinking" });
            return;
        }

        if (LocalIntentRouter.TryMatchMemoryTeach(evt.Transcript, out var memKey, out var memVal))
        {
            var before = _memory.Find(memKey);
            var fact = _memory.RememberFact(memKey, memVal);
            MemoryChanged();
            var (told, takeBack) = Told((fact, before));
            Say(Face.Done, told, takeBack);
            return;
        }

        var worldRead = TimeSpan.Zero;
        var world = _worldModel.Current;
        // The line they wrote in was in front a moment ago.
        if (evt.IsWritten || world.ActiveWindow is null || world.ActiveUiTree is null || (DateTimeOffset.UtcNow - world.CapturedAtUtc).TotalSeconds > 4)
        {
            var readClock = Stopwatch.StartNew();
            // For the one who speaks it may be on its way already.
            world = evt.IsWritten ? _worldModel.ForceRefreshNow() : _worldModel.Fresh();
            worldRead = readClock.Elapsed;
        }

        // 1. A routine: saving what was just done as one, or doing one that has been saved. A name that does not work can be followed by another one.
        if (SpokenCommands.RoutineName(evt.Transcript) is { } called)
        {
            SaveRoutine(called, _macros.LastSteps(isAskedFor: false), world);
            return;
        }
        if (_macros.MatchVoiceTrigger(evt.Transcript) is { } routine)
        {
            NewRequest();
            await RunRoutineAsync(routine, evt.Transcript);
            return;
        }

        // 2. Something everyday that needs no model. What it would have to guess is for the assistant, when there is one.
        var known = LocalIntentRouter.TryMatch(evt.Transcript, world.VisibleWindows, world.ActiveUiTree, _memory, _apps.Current);
        var started = _macros.MatchStarted(evt.Transcript);
        // What it goes by can have come up since the window was read, and a browser tells of a page that has just been opened a moment after it was first asked.
        // The assistant has to see the page as well, or it guesses.
        var isPageMissed = started is null && !_assistant.IsBusy && world.ActiveUiTree is { MissesPage: true };
        if (known is null && (isPageMissed || LocalIntentRouter.IsPress(evt.Transcript)) && world.ActiveWindow is { IsPrivacyExcluded: false } front)
        {
            var readClock = Stopwatch.StartNew();
            world = world with { ActiveUiTree = await _inspector.InspectWithPageAsync(front.Handle, _config, maxDepth: 20, maxElements: 220, includeNonInteractiveText: false) };
            worldRead += readClock.Elapsed;
            if (_inputGuard.IsEmergencyStopped) return;
            known = LocalIntentRouter.TryMatch(evt.Transcript, world.VisibleWindows, world.ActiveUiTree, _memory, _apps.Current);
        }
        if (known is not null &&
            (!known.IsGuess || AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is null))
        {
            NewRequest();
            using var timing = _timings.BeginTask("fastpath", hasAi: false, initialReading: worldRead);
            var quick = _quick.Value = new CancellationTokenSource();
            ActionBatchResult result;
            // Most of it is done before there is anything to read. A program can take its time to open.
            using var slow = CancellationTokenSource.CreateLinkedTokenSource(quick.Token);
            if (!_assistant.IsBusy)
                _ = Task.Delay(700, slow.Token).ContinueWith(_ => { if (!slow.IsCancellationRequested) Say(Face.Working, known.Description, turn: _executor.IsOnScreen ? Turn.Windfalls : null); }, slow.Token, TaskContinuationOptions.OnlyOnRanToCompletion, TaskScheduler.Default);
            try
            {
                using (_timings.Measure(TaskTimeKind.WindfallActing))
                    result = await _executor.ExecuteBatchAsync(new ActionBatchRequest(known.Steps, IntentSummary: known.Description), _safetyMode, _config, quick.Token);
            }
            catch (OperationCanceledException) { return; }
            finally { await slow.CancelAsync(); }
            // What was asked for instead is on the leaf now.
            if (quick.IsCancellationRequested) return;
            timing.Complete(result.Succeeded ? "done" : "failed", result.Succeeded);
            _audit.Log(new AuditEntry(
                DateTimeOffset.UtcNow, "voice_tier1_fastpath", _safetyMode.ToString(), world.ActiveWindow?.Title ?? "", world.ActiveWindow?.ProcessName ?? "",
                $"{ForTheLog(evt.Transcript)} -> {(SecretFields.MayHold(evt.Transcript) ? "…" : known.Description)}", result.Succeeded, $"{clock.ElapsedMilliseconds}ms: {result.Summary}"));
            // What could not be done without thinking is thought about, before the user is troubled with it.
            if (IsStuck(result) && !_assistant.IsBusy && AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is not null &&
                _worldModel.ForceRefreshNow() is { ActiveWindow: not { IsPrivacyExcluded: true } } after)
            {
                Heard(evt.Transcript, goesOn: false);
                await AskAssistantAsync(evt.Transcript, after, AssistantPrompt.AfterTrying(known.Steps, result.Summary));
                return;
            }
            _ = Task.Run(() => _worldModel.ForceRefreshNow(inBackground: true));
            Finish(result, PlainWords.Done(known.Description), byVoice: true, known.Description);
            return;
        }

        // 3. "Start the morning report". A program that is called that comes first.
        if (started is not null)
        {
            NewRequest();
            await RunRoutineAsync(started, evt.Transcript);
            return;
        }

        // 4. The assistant. While it works it is told, and answers or changes what it does. One that can not be told begins again with this, and so does
        // one that waits for the user to answer a question: it hears nothing until then, and to talk of something else is a no.
        var isAnswer = _isOpen && (!evt.IsWritten || Environment.TickCount64 - Volatile.Read(ref _openedMs) < StaysOpen.TotalMilliseconds);
        SaidTogether.Sentence? mine = null;
        try
        {
            while (true)
            {
                CancellationToken goingOn;
                bool isMore;
                Task<Said> tells;
                await _oneBegins.WaitAsync();
                try
                {
                    goingOn = _assistant.Stopping;
                    // Not what was arranged, which goes on by itself afterwards, nor what a question stands about, for this is a no to that.
                    isMore = _assistant.IsBusy && !IsNo() && Volatile.Read(ref _work) is null or { Arranged: null };
                    mine ??= OnItsWay(evt.Transcript, goesOn: isAnswer || _assistant.IsBusy);
                    // Something else they said has begun a request and taken this along.
                    if (_oneBegins.Said.IsTaken(mine)) return;
                    // Meant for the one that goes on now, and no other.
                    tells = IsNo() ? Task.FromResult(Said.NotHeard) : _assistant.TellAsync(AssistantPrompt.Meanwhile(evt.Transcript, world, AssistantPrompt.AboutWork(_jobs, DateTimeOffset.Now), SpokenLanguage.Told(evt.Transcript, UserLanguages.InWindows.Languages)), IsNo, () => !IsNo() && _talkAsks is not null);
                }
                finally { _oneBegins.Release(); }

                var said = await tells;
                if (said == Said.Heard)
                {
                    _askedMeanwhile = evt.Transcript;
                    _hasRead = false;
                    // Seen at once, since the answer has to wait for the step it is on.
                    Remark($"“{PlainWords.Short(evt.Transcript, 90)}”");
                    _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "assistant_told", _safetyMode.ToString(), world.ActiveWindow?.Title ?? "", world.ActiveWindow?.ProcessName ?? "", ForTheLog(evt.Transcript), true, $"{clock.ElapsedMilliseconds}ms"));
                    return;
                }

                Task asks;
                var isHeld = true;
                void Begun() { if (isHeld) { isHeld = false; _oneBegins.Release(); } }
                await _oneBegins.WaitAsync();
                try
                {
                    if (_oneBegins.Said.IsTaken(mine)) return;
                    var isAnother = _assistant.IsBusy && _assistant.Stopping != goingOn;
                    // Stopped by them, and not for something else they said.
                    if (said == Said.Overtaken && !isAnother) return;
                    // It began before this was said to it. This belongs there and does not take its place.
                    if (isAnother && !IsNo()) continue;
                    var all = _oneBegins.Said.Begin(mine, isCut: isMore && _assistant.IsBusy, goesOn: isAnswer);
                    NewRequest();
                    asks = AskAssistantAsync(evt.Transcript, world, initialReading: worldRead, all: all, begun: Begun);
                }
                finally { Begun(); }
                await asks;
                return;
            }
        }
        // However it ended, nobody is to wait for it.
        finally { if (mine is not null) _oneBegins.Said.Take(mine); }
    }

    private readonly RequestGate _oneBegins = new();

    /// <summary>
    /// While the user is still talking. The assistant takes a moment to start, and a browser tells what is on its page only a moment after it was first asked.
    /// </summary>
    private void GetReady()
    {
        _assistant.GetReady();
        _ = _facts.Refresh();
        _ = Task.Run(() => _worldModel.ForceRefreshNow(inBackground: true));
    }

    /// <summary>What they asked for is kept in the log on this computer. A password is not, whoever says or types one.</summary>
    private static string ForTheLog(string said) => SecretFields.MayHold(said) ? "Something with a password, a code or a card number in it" : said;

    /// <summary>Nothing is to be done any more. What works just now, also in the background, asks about its next step, and gets a no.</summary>
    private void AskFromNowOn()
    {
        _assistant.AskFromNowOn();
        _jobs.AskFromNowOn();
    }

    private void NewRequest()
    {
        _oneBegins.Begins();
        Volatile.Write(ref _movedOnMs, Environment.TickCount64);
        // With nothing pointed out just now, what they ask for has nothing to do with what they were shown before.
        if (!_overlay.IsGuiding) _lesson = null;
        _isHandLeaving = 0;
        _macros.NewRequest();
        _executor.NewRequest();
    }

    // They have just pressed Go on, and the first step waits until that hand is still.
    private int _isHandLeaving;

    private async Task HandLeavesAsync(CancellationToken ct)
    {
        var isLeaving = Interlocked.Exchange(ref _isHandLeaving, 0) == 1;
        // They were told to go on using the computer, and need more than a moment to see that this is over.
        if (await Dispatcher.InvokeAsync(_capsule.AsksForTheScreen)) await _inputGuard.UntilStillAsync(TimeSpan.FromSeconds(15), ct);
        else if (isLeaving) await _inputGuard.UntilStillAsync(TimeSpan.FromSeconds(3), ct);
    }

    /// <summary>Goes on with a request that a hand on the mouse stopped. A yes they gave for it then is not one for now.</summary>
    /// <param name="asked">The one it was shown as.</param>
    /// <param name="said">All that they had said for it.</param>
    /// <param name="since">How many requests there had been when it was offered.</param>
    /// <param name="byMistake">True when nobody stopped it but Windfall.</param>
    private async Task GoOnAsync(string asked, IReadOnlyList<string> said, int since, bool byMistake = false)
    {
        if (_safetyMode == SafetyMode.DryRun) { Say(Face.Notice, DoesNothing); return; }
        WorldSnapshot world = null!;
        await _oneBegins.GoOnAsync(since, HasMovedOn, () => world = _worldModel.ForceRefreshNow(), begun =>
        {
            _inputGuard.GoOn();
            _oneBegins.Said.Replace(said);
            NewRequest();
            _isHandLeaving = 1;
            return AskAssistantAsync(asked, world, all: said, again: AssistantPrompt.TakenOver(said, byMistake), begun: begun);
        });

        // They have stopped it for good, dictate, or have something else done. What was stopped may still be ending, and that is no reason to wait.
        bool HasMovedOn() => _inputGuard.IsEmergencyStopped || _dictation.IsActive || Volatile.Read(ref _work) is not null || Volatile.Read(ref _routine) is not null ||
            (_assistant.IsBusy && !_assistant.Stopping.IsCancellationRequested);
    }

    /// <summary>The assistant said something and seemed to be done, and then it began on what it had just said that it would do. It goes on, and is heard to the end this time.</summary>
    /// <param name="since">How many requests there had been when this one began.</param>
    private async Task HearOutAsync(Work work, string asked, int since)
    {
        // What it said is on its way to the screen.
        for (var i = 0; i < 200 && Volatile.Read(ref _work) == work; i++) await Task.Delay(25);
        if (_safetyMode != SafetyMode.DryRun && SaidNow() is { Count: > 0 } all) await GoOnAsync(asked, all, since, byMistake: true);
    }

    private DictationTarget? CaptureDictationTarget() =>
        DictationFocus.Capture(_config, w => w.ProcessId == Environment.ProcessId);

    private void StopDictation(string message)
    {
        if (!_dictation.Stop()) return;
        _visualState = RestingState;
        _voice.KeepAwake();
        Say(Face.Done, message);
    }

    /// <summary>What was said to be written, without what nobody would have written.</summary>
    private string? Tidied(string? spoken) => spoken is null ? null : DictatedText.Tidy(spoken, SpokenLanguage.Detect(spoken, _spokenLanguage, UserLanguages.InWindows.Languages), UserLanguages.InWindows.Languages);

    private async Task DictateChunkAsync(string spoken, Stopwatch clock)
    {
        spoken = Tidied(spoken) ?? "";
        var step = _dictation.NextChunk(spoken, CaptureDictationTarget(), VoiceSessionController.IsLocalStopWord(spoken));
        if (step.Kind == DictationStepKind.Stopped)
        {
            _visualState = RestingState;
            _voice.KeepAwake();
            Say(Face.Done, step.Message ?? "Stopped dictating");
            return;
        }
        if (step.Kind != DictationStepKind.Type || string.IsNullOrEmpty(step.Text))
            return;

        var result = await _executor.ExecuteBatchAsync(
            new ActionBatchRequest([new ActionStep(ActionKind.TypeText, Text: step.Text, InTheirText: true)], IntentSummary: "Dictate"),
            _safetyMode, _config);
        Volatile.Write(ref _dictatedMs, Environment.TickCount64);
        // Never write the dictated text itself to the audit log.
        _audit.Log(new AuditEntry(
            DateTimeOffset.UtcNow, "voice_dictation", _safetyMode.ToString(), "", "",
            "Dictate", result.Succeeded, $"{clock.ElapsedMilliseconds}ms: {result.Summary}"));

        if (result.IsOnlyTold)
        {
            _dictation.Stop();
            Finish(result, "Dictated", byVoice: true, "Type that");
            return;
        }
        if (!result.Succeeded || result.EmergencyStopped || result.InterruptedByHuman || result.UacBlocked || result.ConfirmationDenied)
        {
            var leftField = result.Outcomes.Any(o => o.Status == "wrong_window") ||
                            (_dictation.LockedTarget is { } locked && !locked.Matches(CaptureDictationTarget()));
            _dictation.Stop();
            if (leftField && !result.EmergencyStopped && !result.InterruptedByHuman)
            {
                _visualState = RestingState;
                _voice.KeepAwake();
                Say(Face.Done, DictationTarget.LeftFieldMessage);
            }
            else
            {
                Finish(result, "Dictated", byVoice: true);
            }
            return;
        }

        _visualState = RestingState;
        _voice.KeepAwake();
        if (_dictation.IsActive) Say(Face.Listening, "Dictating — say “stop” to finish");
    }

    /// <summary>It could not be done like that, and nobody has said no to it.</summary>
    private static bool IsStuck(ActionBatchResult came) =>
        came is { Succeeded: false, InterruptedByHuman: false, EmergencyStopped: false, ConfirmationDenied: false, UacBlocked: false, Outcomes: [.., { Status: not "hard_blocked" }] };

    private async Task RunRoutineAsync(MacroDefinition routine, string said)
    {
        var clock = Stopwatch.StartNew();
        var (steps, name) = (MacroStore.BindParameters(routine, null), MacroStore.Phrases(routine)[0]);
        var stop = new CancellationTokenSource();
        Interlocked.Exchange(ref _routine, stop)?.Cancel();

        // Two at once would fight over the windows, and this is what the user wants now.
        var work = new Work(name);
        Volatile.Write(ref _work, work);
        Say(Face.Working, name);
        _assistant.Cancel();
        try
        {
            for (var i = 0; i < 120 && _assistant.IsBusy && !stop.IsCancellationRequested; i++) await Task.Delay(25);
            if (stop.IsCancellationRequested) return;

            ActionBatchResult came;
            using (var routineTiming = _timings.BeginTask("routine", hasAi: false))
            {
                using (_timings.Measure(TaskTimeKind.WindfallActing))
                    came = await _executor.ExecuteBatchAsync(new ActionBatchRequest(steps, IntentSummary: name, PatienceMs: MacroStore.PatienceMs), _safetyMode, _config, stop.Token);
                routineTiming.Complete(came.Succeeded ? "done" : "failed", came.Succeeded);
            }
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "routine_run", _safetyMode.ToString(), "", "", name, came.Succeeded, $"{clock.ElapsedMilliseconds}ms: {came.Summary}"));
            Interlocked.CompareExchange(ref _work, null, work);

            var isStuck = IsStuck(came);
            var rescueRead = TimeSpan.Zero;
            WorldSnapshot? now = null;
            if (isStuck && !stop.IsCancellationRequested && AssistantCatalog.Choose(_config.Assistant, _config.AssistantCommand) is not null)
            {
                var readClock = Stopwatch.StartNew();
                now = _worldModel.ForceRefreshNow();
                rescueRead = readClock.Elapsed;
            }
            // It has been stopped, or something else has been asked since, and the screen is for that.
            if (Interlocked.CompareExchange(ref _routine, null, stop) != stop) return;

            if (now is { ActiveWindow: not { IsPrivacyExcluded: true } })
            {
                // Programs change. The assistant sees what is there now, and finds another way for the rest.
                // Never overwrite the saved routine silently; record how many steps ran before the rescue so we can ask afterwards.
                var well = came.Outcomes.TakeWhile(o => o.Executed).Count();
                int? unsure = came.Outcomes[^1] is { Status: "window_gone" } or { Executed: true, Verified: false } ? came.Outcomes.Count - 1 : null;
                var rescue = new RoutineRescue(routine, name, _macros.LastSteps(isAskedFor: false).Count);
                Heard(said, goesOn: false);
                await AskAssistantAsync(said, now, AssistantPrompt.Rest(name, steps, well, came.Summary, unsure), rescue, rescueRead);
            }
            else Finish(came, name, byVoice: true, PlainWords.Steps(steps));
        }
        catch (OperationCanceledException) { /* Taken back before its turn came. */ }
        finally
        {
            Interlocked.CompareExchange(ref _routine, null, stop);
            Interlocked.CompareExchange(ref _work, null, work);
        }
    }

    /// <summary>Why a routine cannot be started by saying this, or null.</summary>
    private string? RoutineProblem(string phrase, WorldSnapshot world) =>
        MacroStore.Problem(phrase, _config.WakePhrase) ??
        (LocalIntentRouter.TryMatch(phrase, world.VisibleWindows, null, _memory, _apps.Current) is not null ? $"“{phrase.Trim()}” already means something else. Take another name." : null);

    private void SaveRoutine(string phrase, IReadOnlyList<ActionStep> steps, WorldSnapshot world)
    {
        if (steps.Count == 0)
        {
            Answer("There is nothing to save yet", "Ask Windfall to do something first. Then save it as a routine.");
            return;
        }
        if (RoutineProblem(phrase, world) is { } problem)
        {
            Answer($"“{phrase}” does not work as a name", problem);
            return;
        }
        var before = _macros.MatchVoiceTrigger(phrase);
        MacroDefinition saved;
        try { saved = _macros.SaveMacro(phrase, PlainWords.Steps(steps), [phrase], steps); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Say(Face.Trouble, "The routine could not be saved. Try again."); return; }
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "routine_saved", _safetyMode.ToString(), "", "", phrase, true));
        _visualState = RestingState;
        _voice.KeepAwake();
        Say(Face.Done, $"{(before is null ? "Saved as a routine" : "Saved instead of the old routine")}. Say “{phrase}” to have it done again.", ("Undo", () =>
        {
            try
            {
                if (!_macros.TakeBack(saved, before)) Say(Face.Notice, "The routine has been changed since, and is left as it is");
                else Say(Face.Done, before is null ? "Not saved" : "The old routine is back");
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Say(Face.Trouble, "That could not be undone. Try again in the settings, under Saved routines."); }
            RoutinesChanged();
        }));
        RoutinesChanged();
    }

    private void SaveHealedRoutine(MacroDefinition before, string phrase, IReadOnlyList<ActionStep> steps)
    {
        MacroDefinition? saved;
        try { saved = _macros.UpdateIfUnchanged(before, steps, PlainWords.Steps(steps)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Say(Face.Trouble, "The routine could not be saved. Try again."); return; }
        if (saved is null)
        {
            Say(Face.Notice, "The routine has been changed since, and is left as it is");
            return;
        }
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "routine_updated", _safetyMode.ToString(), "", "", phrase, true));
        _visualState = RestingState;
        _voice.KeepAwake();
        Say(Face.Done, $"Updated “{phrase}”. The new steps will be used next time.", ("Undo", () =>
        {
            try
            {
                if (!_macros.TakeBack(saved, before)) Say(Face.Notice, "The routine has been changed since, and is left as it is");
                else Say(Face.Done, "The old routine is back");
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Say(Face.Trouble, "That could not be undone. Try again in the settings, under Saved routines."); }
            RoutinesChanged();
        }));
        RoutinesChanged();
    }

    private void RoutinesChanged() => Dispatcher.BeginInvoke(() => _routinesWindow?.Refresh());

    /// <param name="more">What the assistant has to know besides, such as how far a routine came.</param>
    /// <param name="arranged">What was asked for before, for now, and what was said of it when it was begun once already.</param>
    /// <param name="shown">What is said instead when they have done a step they were shown (<see cref="AssistantPrompt.Shown"/>).</param>
    /// <param name="all">All they have said for it, when it takes the place of what they said before (<see cref="AssistantPrompt.CutShort"/>).</param>
    /// <param name="again">What is said instead when it was stopped in the middle, and goes on (<see cref="AssistantPrompt.TakenOver"/>).</param>
    /// <param name="begun">Called as soon as what else they say can be told to this one.</param>
    private async Task<HowItEnded> AskAssistantAsync(string said, WorldSnapshot world, string? more = null, RoutineRescue? rescue = null, TimeSpan initialReading = default, (Arranged What, string? Before)? arranged = null, string? shown = null, IReadOnlyList<string>? all = null, string? again = null, Action? begun = null)
    {
        (_askedNow, _isNextStep) = (said, shown is not null);
        var clock = Stopwatch.StartNew();
        var trail = _trail = Follow(PlainWords.Short(ForTheLog(said), 60));
        DateTime? stopped = null;
        if (Interlocked.Exchange(ref _undone, null) is { } undone) more = more is null ? undone : $"{more}\n\n{undone}";
        var work = new Work(PlainWords.Short(said, 60), arranged?.What) { Asked = arranged is null && rescue is null && shown is null ? said : null };
        var whole = all is null ? said : string.Join(" ", all);
        var since = _oneBegins.Begun;
        var thought = ThoughtSwitch.For(whole, _config.DefaultBrainGear);
        using var timing = _timings.BeginTask("assistant", thoughtGear: thought.ToString(), hasAi: true, initialReading: initialReading);

        AssistantRequest Make()
        {
            // Stopped while this was on its way here, when there was nothing to stop yet.
            if (_inputGuard.IsEmergencyStopped) throw new OperationCanceledException();
            _assistant.Stopping.Register(() => stopped = DateTime.UtcNow);
            _visualState = AgentVisualState.Thinking;
            _lastDone = null;
            _saidNo = _hasGuided = _hasRead = false;
            _wasFilled = FullScreen.IsShown;
            if (_tts.Enabled) HaveVoice(isAsked: false);
            _tts.GetReady();
            Volatile.Write(ref _work, work);
            Say(Face.Working, work.Text);

            // The actions come back seconds later through the pipe. Until then, remember which window the user was talking about.
            _askedIn = world.ActiveWindow is { } asked && asked.ProcessId != Environment.ProcessId ? (asked.Handle, Environment.TickCount64) : null;

            // Beside what is read on the screen, so that it takes no time of its own.
            var facts = _facts.Refresh(forMessage: true);
            using var reading = _timings.Measure(TaskTimeKind.ReadingScreen);
            // Few controls to read means that what matters is drawn and not described. Of a private window there is nothing to see.
            var controls = world.ActiveUiTree is { } tree && (tree.Elements.Count > 0 || tree.RanOutOfTime) ? UiTreeFormatter.ToCompactText(tree) : null;
            var picture = world.ActiveWindow is { IsPrivacyExcluded: false } && (Questions.IsAboutLooks(whole) || world.ActiveUiTree is not { Elements.Count: >= 6, RanOutOfTime: false }) ? Photograph() : null;
            var (once, always) = _facts.Told(facts);
            var request = AssistantPrompt.Request(said, world, _memory.FormatCompactPromptHeader(), controls, picture is not null, [.. _macros.ListAll().Select(m => MacroStore.Phrases(m)[0])],
                AssistantPrompt.AboutWork(_jobs, DateTimeOffset.Now), arranged is { } then ? AssistantPrompt.Then(then.What, DateTime.Now, IsSomeoneHere, then.Before) : again ?? (all is null ? shown : AssistantPrompt.CutShort(all)), SpokenLanguage.Told(arranged?.What.Asked ?? whole, UserLanguages.InWindows.Languages), always);
            return new AssistantRequest(request + (more is null ? "" : $"\n\n{more}"), AssistantPrompt.Rules, thought, picture, EarlierTalk(), once)
            {
                HadMore = again is null && work.Asked is { } what ? () => _ = Task.Run(() => HearOutAsync(work, what, since)) : null
            };
        }

        void Log(string what, bool well, string came) => _audit.Log(new AuditEntry(
            DateTimeOffset.UtcNow, what, _safetyMode.ToString(), world.ActiveWindow?.Title ?? "", world.ActiveWindow?.ProcessName ?? "", ForTheLog(said), well, $"{clock.ElapsedMilliseconds}ms: {came}"));

        try
        {
            var (name, reply) = await _assistant.AskAsync(Make, begun);
            var changes = _isOver = EndAsync(trail, reply.Acted);
            timing.Complete("answered", true, assistant: name);
            Log("assistant_answered", true, $"{name}, {thought}{(_saidNo && _safetyMode == SafetyMode.DryRun ? Windfall.Core.Audit.Activity.OnlyTold : reply.Acted ? ", acted" : "")}");
            if (Connector.All.FirstOrDefault(c => AssistantCatalog.NameOf(c.Id) == name) is { } works) KeepSignIn(works.Id, true);
            Remember(arranged?.What.Asked ?? whole, reply.Text.Length > 0 ? reply.Text : _lastDone?.What ?? "");
            // Asked something in the middle of what was arranged, the assistant has answered that too, and they are there to hear it.
            // What is left takes a button.
            var asked = arranged is null || work.IsLeft ? null : _askedMeanwhile;
            if (arranged is { } done && asked is null) Hold(done.What, reply.Text.Length > 0 ? PlainWords.Reading(reply.Text, links: true) : _lastDone?.What ?? "It is done.", work.IsLeft);
            // Something else has been asked since, and that is what the screen is for now.
            if (Interlocked.CompareExchange(ref _work, null, work) != work) return HowItEnded.Answered;
            // They had gone when it took their yes. It is told like any other answer, and once more when they are back, with a button that goes on with it.
            if (work.Left is { Count: > 0 } words && arranged is null && shown is null && !_hasGuided && !SecretFields.MayHold(words))
                Hold(Arranged.ForWhenTheyAreBack(words, DateTime.Now), PlainWords.Reading(reply.Text, links: true), isLeft: true);
            // Nobody waits for that when there is much to look through. It can be undone all the same.
            if (arranged is null || asked is not null) Show(name, asked ?? said, reply, rescue, await Task.WhenAny(changes, Task.Delay(400)) == changes && await changes is { Changes.Count: > 0 } it ? ("Undo", () => _ = UndoAsync(it)) : null);
            else
            {
                _visualState = RestingState;
                _ = Dispatcher.BeginInvoke(() => _capsule.Say(Face.Rest));
            }
            return HowItEnded.Answered;
        }
        catch (OperationCanceledException)
        {
            timing.Complete("stopped", false);
            _isOver = EndAsync(trail, acted: false, stopped ?? DateTime.UtcNow);
            // Whoever stopped it, or asked for something else instead, is already on the screen.
            Log("assistant_stopped", true, "stopped");
            var isTheirs = Interlocked.CompareExchange(ref _work, null, work) != work;
            if (_inputGuard.IsEmergencyStopped || _inputGuard.IsHumanInterrupted) return HowItEnded.Stopped;
            // Nothing but another request ends what was arranged without a stop.
            if (isTheirs || arranged is not null) return HowItEnded.Replaced;
            _visualState = RestingState;
            Say(Face.Notice, "Stopped");
            return HowItEnded.Stopped;
        }
        catch (AssistantProblem ex)
        {
            timing.Complete("failed", false);
            _isOver = EndAsync(trail, acted: false);
            Log("assistant_failed", false, ex.Message);
            // Without an assistant the work was never begun.
            if (Interlocked.CompareExchange(ref _work, null, work) is { } other && other != work) return HowItEnded.Replaced;
            _visualState = RestingState;
            if (arranged is not null)
            {
                _whyNot = ex.Message;
                _ = Dispatcher.BeginInvoke(() => _capsule.Say(Face.Rest));
                return HowItEnded.Failed;
            }
            _voice.KeepAwake();
            Say(Face.Trouble, ex.Message, ex switch
            {
                { ChosenIsGone: true } => ("Open settings", OpenSettings),
                { NothingInstalled: true } => Connecting,
                { SignInTo: { SignIn: not null } who } => SigningIn(who),
                _ => null
            });
            return HowItEnded.Failed;
        }
    }

    /// <summary>What came of a request: a tick when something was done, and words when there is something to read.</summary>
    private void Show(string name, string said, AssistantReply reply, RoutineRescue? rescue = null, (string, Action)? undo = null)
    {
        var isUp = _visualState == AgentVisualState.GuideMode;
        // Somebody quick has done the step before the assistant had ended its turn.
        var guiding = isUp || _hasGuided;
        var hasAsked = reply.ShowedAnswer && _hasAsked;
        // First of all: a conversation that begins knows of no question.
        _voice.GoOn();
        // Known before Windfall counts as ready for the answer to it.
        _hasAsked = _isOpen = Questions.IsAsked(reply.Text) || hasAsked;
        Volatile.Write(ref _openedMs, Environment.TickCount64);
        _visualState = isUp ? AgentVisualState.GuideMode : RestingState;
        _voice.KeepAwake();
        var (text, shown) = (PlainWords.Reading(reply.Text), PlainWords.Reading(reply.Text, links: true));
        // They asked to look at something, and now it fills the screen: a card would lie over it, and others may be looking and listening too. What went wrong is told at once all the same.
        var isInTheWay = !_wasFilled && !_hasAsked && !_saidNo && _lastDone is not { Well: false } && FullScreen.IsShown;
        if (_tts.Enabled && text.Length > 0 && !reply.ShowedAnswer && !_hasRead) _tts.SpeakAsync(isInTheWay ? PlainWords.First(text) : text);
        // The guide is on the screen already, and what was arranged is told when it has gone.
        if (guiding) { RestCapsule(); return; }
        // Nothing is remembered behind their back.
        var changed = ChangedNow();
        var all = string.Join("\n\n", new[] { shown, changed?.Text ?? "" }.Where(t => t.Length > 0));
        // They get to see what was arranged when they are back, if they have gone.
        if (IsSomeoneHere && ShowArranged(all, changed?.TakeBack.Do)) return;
        if (changed is var (told, takeBack))
        {
            if (text.Length == 0) Say(Face.Done, told, takeBack);
            else Dispatcher.BeginInvoke(() => _capsule.Answer(PlainWords.Short(said, 90), all, TimeSpan.Zero, takeBack));
            return;
        }
        if (reply.ShowedAnswer) { RestCapsule(); return; }

        var last = _lastDone;
        if (rescue is not null && !_saidNo && !_hasAsked && last is { Well: true } &&
            MacroStore.TryBuildUpdatedSteps(rescue.Routine, _macros.LastSteps(isAskedFor: false), rescue.RecordedBeforeRescue) is { } updated)
        {
            // Show the new steps plainly and let the user opt in, never rewriting a saved routine on its own.
            var headline = $"Finished “{rescue.Name}” another way";
            var summary = PlainWords.Steps(updated);
            var body = text.Length > 0 && text.Length <= 140 && !text.Contains('\n') ? $"{text.TrimEnd('.')}. {summary}" : summary;
            Say(Face.Done, $"{headline}. {body}", ("Save the new way?", () => SaveHealedRoutine(rescue.Routine, rescue.Name, updated)));
            return;
        }
        // A link can only be pressed on the card.
        var isShort = text.Length <= 70 && !text.Contains('\n') && shown == text;
        if (text.Length == 0)
        {
            if (_saidNo) Say(Face.Notice, "Nothing was done");
            else if (last is { } done) Say(Sign(done.Well), done.Well is null ? $"{done.What}, but I could not see it happen" : done.What, undo);
            else Say(Face.Trouble, $"{name} had no answer. Try asking in another way.");
        }
        // Whoever types needs something to press to answer.
        else if (_isWritten && _hasAsked) Answer(PlainWords.Short(said, 90), shown, mayReply: true);
        else if (isInTheWay)
        {
            // One line, that goes by itself. With something to press it would be a card.
            Say(last is null ? Face.Done : Sign(last.Value.Well), (isShort ? text : PlainWords.Short(PlainWords.First(text), 70)).TrimEnd('.'));
            if (!isShort || undo is not null) _ = TellAfterwardsAsync(PlainWords.Short(said, 90), shown, undo, _isWritten);
        }
        else if (last is { Well: true } && isShort) Say(Face.Done, text.TrimEnd('.'), undo);
        else if (_saidNo && isShort) Say(Face.Notice, text);
        // The assistant has looked and says what came of it. Only what could not be done is trouble.
        else if (last is { Well: null or false } seen && isShort) Say(Sign(seen.Well), text, undo);
        else Dispatcher.BeginInvoke(() => _capsule.Answer(PlainWords.Short(said, 90), shown, TimeSpan.Zero, undo, mayReply: _isWritten));
    }

    /// <summary>What was pointed out or shown can be closed before the work is over, and then the capsule tells of the work again. Nothing else tells it that it is over.</summary>
    private void RestCapsule() => Dispatcher.BeginInvoke(() =>
    {
        if (_capsule.Face == Face.Working && Volatile.Read(ref _work) is null && !_assistant.IsBusy) _capsule.Say(_voice.IsSessionActive ? Face.Listening : Face.Rest);
    });

    /// <summary>Whether it went well: null when it was carried out, but not all of it could be seen to happen.</summary>
    internal static bool? Went(bool succeeded, int unconfirmed) => !succeeded ? false : unconfirmed == 0 ? true : null;

    /// <summary>The sign beside what was done: done, not seen to happen, or not done.</summary>
    internal static Face Sign(bool? well) => well switch { true => Face.Done, null => Face.Notice, false => Face.Trouble };

    /// <summary>The whole answer, when what fills the screen is over and somebody is there. Not when they have gone on to something else by then, or stopped everything.</summary>
    private async Task TellAfterwardsAsync(string title, string shown, (string, Action)? undo, bool mayReply)
    {
        var (since, halt) = (Volatile.Read(ref _movedOnMs), _halt.Token);
        bool IsStill() => Volatile.Read(ref _movedOnMs) == since && !halt.IsCancellationRequested;
        bool MayShow() => MayTell && !FullScreen.IsShown;
        bool Shows()
        {
            if (!IsStill() || !MayShow()) return false;
            _capsule.Answer(title, shown, TimeSpan.Zero, undo, mayReply: mayReply);
            return true;
        }
        // Its first sentence is on the screen just now, and can be read there.
        await Task.Delay(TimeSpan.FromSeconds(3));
        while (IsStill() && !(MayShow() && await Dispatcher.InvokeAsync(Shows))) await Task.Delay(500);
    }

    private byte[]? Photograph()
    {
        try
        {
            var picture = _capturer.Capture(new ScreenshotRequest(Scope: "active_window", MaxEdge: 1152, JpegQuality: 74, AnnotateSetOfMark: true, SkipIfUnchanged: false), _config);
            return string.IsNullOrEmpty(picture.ImageBase64) ? null : Convert.FromBase64String(picture.ImageBase64);
        }
        catch (Exception ex) when (ex is ExternalException or InvalidOperationException or ArgumentException) { return null; }
    }

    /// <summary>Windfall's own tools ask for themselves, step by step. Anything else the assistant wants to do is asked about here, in full.</summary>
    /// <param name="forJob">True for the work in the background.</param>
    private async Task<bool> MayDoAsync(string name, OutsideStep step, CancellationToken ct, bool forJob = false)
    {
        bool Log(bool yes, string how)
        {
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, yes ? "assistant_step_allowed" : "assistant_step_denied", _safetyMode.ToString(), "", name, $"{step.Kind}: {step.Name ?? step.What}", yes, how));
            return yes;
        }

        if (step.Kind == "think") return true;
        _stepOf.Value = forJob ? null : Volatile.Read(ref _work);
        if (_safetyMode == SafetyMode.DryRun)
        {
            _saidNo |= !forJob;
            return Log(false, "does nothing in this mode");
        }
        // Looking things up changes nothing. An address the assistant has thought of itself can tell somebody something, so that is asked about unless the user has chosen
        // to be asked only about what is serious. What its own judge would not let through is always asked about.
        if (!step.IsDoubted && (step.Kind is "read" or "search" || (_safetyMode == SafetyMode.FullLive && step.Kind == "fetch"))) return Log(true, "only looks something up");

        var question = PlainWords.Ask(name, step, _spokenLanguage);
        var yes = forJob ? await AskForJobAsync(question, ct) : await AskAloneAsync(question, AgentVisualState.Thinking, ct);
        return Log(yes, yes ? "the user said yes" : "no yes");
    }

    /// <summary>Asks about something that is done elsewhere than on the screen, while nothing moves there.</summary>
    /// <param name="after">What goes on again when it has been answered. Null for the work in the background, which has nothing to do with what goes on here.</param>
    private async Task<bool> AskAloneAsync(Question question, AgentVisualState? after, CancellationToken ct)
    {
        var yes = await _executor.AskAloneAsync(async () =>
        {
            _visualState = AgentVisualState.AwaitingConfirmation;
            try { return await AskOnScreenAsync(question, after is null, ct); }
            finally { if (_visualState == AgentVisualState.AwaitingConfirmation) _visualState = after ?? (_assistant.IsBusy ? AgentVisualState.Thinking : _besideNow > 0 ? AgentVisualState.Acting : RestingState); }
        }, ct);
        if (!yes && after is not null && !ct.IsCancellationRequested) _saidNo = true;
        return yes;
    }

    // What to say instead of pressing the button, when Windfall can hear it.
    private string[] AnswerLanguages => [_spokenLanguage, "en", .. UserLanguages.InWindows.Languages];

    private string? SayYes => YesOrNo.Yes(_spokenLanguage) is var yes && _voice.IsSessionActive ? yes : _voice.IsWakeWordEnabled && _voice.IsHearing ? $"{_config.WakePhrase}, {yes}" : null;

    /// <summary>Asks on the screen and waits for the answer. What has been stopped already is not asked about.</summary>
    private async Task<bool> AskOnScreenAsync(Question question, bool forJob, CancellationToken ct, bool orLater = false)
    {
        var asker = forJob ? null : _stepOf.Value;
        // Known before it can be seen, so that what is said in between is not missed.
        using var job = forJob ? CancellationTokenSource.CreateLinkedTokenSource(ct, _jobs.Stopping) : null;
        if (job is not null)
        {
            ct = job.Token;
            Volatile.Write(ref _jobAsks, job);
        }
        var quick = _quick.Value;
        if (quick is not null) Volatile.Write(ref _quickAsks, quick);
        var talk = !forJob && quick is null ? new Asks(ct) : null;
        if (talk is not null) _talkAsks = talk;
        try
        {
            // The work in the background can wait for somebody to come, and gives way to what the user asks for then.
            if (forJob && !await SomeoneAsync(orLater ? question.Text : null, ct)) return false;
            // What was arranged for a time when nobody is there does the rest and leaves this for them, for nothing else could be done until they come.
            if (asker is { Arranged.IsLeft: false } && !IsSomeoneHere) return LeaveIt();
            var answer = await Dispatcher.InvokeAsync(() => ct.IsCancellationRequested || _inputGuard.IsEmergencyStopped
                ? (Asked: false, Task: Task.FromResult(false))
                : (Asked: true, Task: _capsule.AskAsync(question.Text, question.Why, question.Yes, question.IsSerious, question.Code, question.Page, question.Cancel, question.CancelIn, SayYes, question.All, [.. AnswerLanguages.Select(l => SpokenLanguage.Normalize(l)).Distinct().Select(SpelledNumbers.In)])));
            if (!answer.Asked) return false;
            using var _ = ct.Register(() => Dispatcher.BeginInvoke(() => _capsule.Deny(answer.Task)));
            using var waiting = _timings.MeasureWaitingForUser();
            var since = Environment.TickCount64;
            var isYes = await answer.Task;
            // They had begun to write, and pressed the button after all. What goes on now needs the window they were in. After a no they can go on writing.
            if (Volatile.Read(ref _isTyping) == 1) { if (isYes) await GiveBackAsync(); else HoldStillAgain(); }
            // They had gone before it was asked, and it went out by itself. A no that is said comes sooner.
            return isYes || (asker is not null && !IsSomeoneHere && Environment.TickCount64 - since > 50_000 && LeaveIt());
        }
        // Nobody came before something else was asked for, or it was stopped.
        catch (OperationCanceledException) when (forJob) { return false; }
        finally
        {
            if (talk is not null) Interlocked.CompareExchange(ref _talkAsks, null, talk);
            if (quick is not null) Interlocked.CompareExchange(ref _quickAsks, null, quick);
            if (job is not null) Interlocked.CompareExchange(ref _jobAsks, null, job);
        }

        bool LeaveIt()
        {
            asker!.Left ??= SaidNow();
            return false;
        }
    }

    /// <summary>Whether the user, or whoever looks after the computer, has switched the microphone off for all programs, or for Windfall when it comes from the Store and has a switch of its own.</summary>
    private static bool MicrophoneIsOff => new[] { @"HKEY_CURRENT_USER\", @"HKEY_LOCAL_MACHINE\" }
        .SelectMany(root => new[] { "", @"\" + (StoreApp.Family ?? "NonPackaged") }.Select(part => $@"{root}Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone{part}"))
        .Any(key => Registry.GetValue(key, "Value", null) is "Deny");

    private void SyncModeLook() => Dispatcher.BeginInvoke(() =>
    {
        _capsule.IsFullLive = _safetyMode == SafetyMode.FullLive;
        if (_safetyMode == SafetyMode.DryRun) _capsule.ForgetTurn();
    });

    // As things are now, which an assistant may have made more careful and the user may have switched off.
    WindfallConfig ISettingsHost.Config => _config with { DefaultSafetyMode = _safetyMode, EnableWakeWord = _config.EnableWakeWord && !_switchedOff };

    Task<string?> ISettingsHost.HearOnceAsync(CancellationToken ct) => Task.Run(() => _voice.HearOnceAsync(ct), CancellationToken.None);

    IReadOnlyList<Assistant> ISettingsHost.Assistants => [.. AssistantCatalog.Installed().Where(a => !_config.NotSignedIn.Contains(a.Id))];

    // These are used on the thread of the windows only. The settings can be closed and opened again while it goes on.
    private (Connectable What, string Text)? _connecting;

    string? ISettingsHost.NewVersion => _updates?.Waiting;

    void ISettingsHost.LookForNewVersion() => _ = Task.Run(() => _updates?.LookAsync(TimeSpan.FromMinutes(10)) ?? Task.CompletedTask);

    void ISettingsHost.Update() => Update();

    (Connectable What, string Text)? ISettingsHost.Connecting => _connecting;

    async void ISettingsHost.Connect(Connectable what)
    {
        if (_connecting is not null) return;
        _connecting = (what, $"Connecting {what.Program}…");
        _settings?.TellConnecting();
        var wrong = await ConnectAsync(what, (text, isForUser) => Dispatcher.BeginInvoke(() =>
        {
            if (_connecting is null) return;
            _connecting = (what, text);
            _settings?.TellConnecting();
            if (isForUser && _settings is null) Say(Face.Notice, text);
        }));
        _connecting = null;
        if (wrong is null) Offer($"Connected to {what.Name}. Now ask for anything in your own words, or try one of these.");
        else if (_settings is null) Say(Face.Trouble, wrong, Connecting);
        _settings?.TellConnected(wrong);
    }

    /// <param name="tell">What is going on, and whether it is for the user to do something.</param>
    /// <returns>What went wrong, or null.</returns>
    private async Task<string?> ConnectAsync(Connectable what, Action<string, bool> tell)
    {
        var before = _config;
        // The first there is, when nothing has been chosen. That could be the new one from now on.
        var inUse = AssistantCatalog.Choose(before.Assistant, null)?.Id;
        if (inUse != what.Id) before = before with { Assistant = before.Assistant ?? inUse };
        var isConnected = false;
        try
        {
            using var enough = CancellationTokenSource.CreateLinkedTokenSource(_halt.Token);
            enough.CancelAfter(TimeSpan.FromMinutes(30));
            await Task.Run(() => _connector.GetAsync(what, text => tell(text, false), enough.Token));
            for (var tries = 0; ; tries++)
            {
                if (await IsSignedInAsync()) break;
                if (tries == 1) throw new AssistantProblem($"Nobody has signed in to {what.Program} yet. Choose it again to do so.");
                KeepSignIn(what.Id, false);
                tell(what.SignIn.Length > 0 ? $"Sign in to {what.Program} in the window that has opened." : $"Sign in to {what.Program} in the window that has opened, and close it.", true);
                await Task.Run(() => _connector.SignInAsync(what, enough.Token));
            }
            isConnected = true;
            // It can be another one, or another plan of the same one.
            _jobs.LetLineGo();
            KeepSignIn(what.Id, true);
            GoOnWithLine();
            return null;

            async Task<bool> IsSignedInAsync()
            {
                if (await Task.Run(() => _connector.IsSignedInAsync(what, enough.Token)) == false) return false;
                // Not before: what is asked for meanwhile goes to the one that works.
                if (_config.Assistant != what.Id) Change(c => c with { Assistant = what.Id, AssistantModel = null }, nameof(WindfallConfig.Assistant), nameof(WindfallConfig.AssistantModel));
                try { await Task.Run(_assistant.ReadyAsync).WaitAsync(enough.Token); return true; }
                catch (AssistantProblem ex) when (ex.SignInTo is not null) { return false; }
            }
        }
        catch (AssistantProblem ex) { return ex.Message; }
        catch (Exception ex) when (ex is OperationCanceledException or ObjectDisposedException) { return $"{what.Program} was not connected."; }
        finally
        {
            // The one that worked goes on working. Another may have been chosen meanwhile.
            if (!isConnected && _config.Assistant == what.Id && before.Assistant != what.Id)
                Change(c => c with { Assistant = before.Assistant, AssistantModel = before.AssistantModel }, nameof(WindfallConfig.Assistant), nameof(WindfallConfig.AssistantModel));
        }
    }

    Task<IReadOnlyList<AssistantModel>> ISettingsHost.ModelsAsync() => Task.Run(_assistant.ModelsAsync);

    Task<IReadOnlyList<PlanLimit>> ISettingsHost.PlanAsync() => Task.Run(_assistant.PlanAsync);

    bool ISettingsHost.StartsWithWindows
    {
        get => StartWithWindows.IsOn;
        set
        {
            try
            {
                if (StartWithWindows.Set(value, Environment.ProcessPath!)) return;
                Open("ms-settings:startupapps");
                Say(Face.Notice, "Switch Windfall on here. It was switched off in Windows' settings, so only you can.");
            }
            catch (Exception ex) when (ex is UnauthorizedAccessException or System.Security.SecurityException or IOException) { Say(Face.Trouble, "Windows did not allow that to be changed."); }
        }
    }

    void ISettingsHost.ReportProblem() => Open("https://github.com/linkoinsight/windfall/issues/new?body=" + Uri.EscapeDataString($"\n\n(Windfall {WindfallPaths.Version}{(StoreApp.Family is null ? "" : " from the Store")})"));

    void ISettingsHost.ShowActivity()
    {
        if (_activity is null)
        {
            _activity = new ActivityWindow(Windfall.Core.Audit.Activity.From(_audit.ReadLines()), () => { _audit.Forget(); _timings.Forget(); _undo.Clear(); });
            _activity.Closed += (_, _) => _activity = null;
            _activity.Show();
        }
        Forward(_activity);
    }

    /// <summary>Shows what came of something an assistant did, unless it was taken back meanwhile.</summary>
    private void Came(ActionBatchResult result, string what, CancellationToken stopping, CancellationToken gone)
    {
        if (stopping.IsCancellationRequested) return;
        // Whether it could have been done or not.
        _saidNo |= _safetyMode == SafetyMode.DryRun;
        if (!gone.IsCancellationRequested) { Finish(result, what); return; }
        // The one who asked has gone, and nobody else will say that it is over.
        if (!_assistant.IsBusy) Say(Face.Rest);
    }

    private async Task<WebResult> WorkBesideAsync(WebRequest request, string? workspace, CancellationToken gone)
    {
        var forJob = request.ForWork;
        var stopping = forJob ? _jobs.Stopping : _assistant.Stopping;
        var what = string.IsNullOrWhiteSpace(request.Label) ? "Using the web" : PlainWords.Short(request.Label, 60);
        Turn? turn = _safetyMode == SafetyMode.DryRun ? null : Turn.Theirs;
        // One at a time is worked on, and a second one that has to wait does not change what is said about the first.
        if (forJob) Interlocked.Increment(ref _besideForJob);
        var isFirst = Interlocked.Increment(ref _besideNow) == 1;
        using var either = CancellationTokenSource.CreateLinkedTokenSource(gone, stopping, _halt.Token);
        if (isFirst && !_inputGuard.IsEmergencyStopped && !(forJob && _assistant.IsBusy))
        {
            _besideWhat = what;
            // A question may stand meanwhile, and goes on doing so.
            if (_visualState != AgentVisualState.AwaitingConfirmation) _visualState = AgentVisualState.Acting;
            // The work in the background does not take away what is offered to them.
            _ = Dispatcher.BeginInvoke(() => { if (!forJob || !_capsule.OffersToGoOn) _capsule.Say(Face.Working, what, turn: turn); });
        }
        WebResult? result = null;
        try
        {
            result = await _beside.DoAsync(request, _safetyMode, ConfigLoader.LoadEffective(workspace), either.Token);
            _saidNo |= !forJob && _assistant.IsBusy && result.Text == AssistantPrompt.OnlyTells;
            return forJob && Interlocked.Exchange(ref _nobodyCame, 0) == 1 ? result with { Text = $"{result.Text}\n{NobodyCame}" } : result;
        }
        finally
        {
            if (forJob) Interlocked.Decrement(ref _besideForJob);
            if (Interlocked.Decrement(ref _besideNow) > 0) { }
            else if (_assistant.IsBusy)
            {
                // Pages that were only looked at are no news. What was found there is told by the assistant.
                if (!forJob && result is { Changed: true }) _lastDone = (result.Succeeded ? what : "That could not be done on the page", result.Succeeded);
                if (_visualState == AgentVisualState.Acting) _visualState = AgentVisualState.Thinking;
            }
            else if (!stopping.IsCancellationRequested && !_inputGuard.IsEmergencyStopped)
            {
                if (_visualState != AgentVisualState.AwaitingConfirmation) _visualState = RestingState;
                if (!forJob) _voice.KeepAwake();
                // An app that uses Windfall looks at one page after the other, and thinks in between. That is one piece of work to whoever sees it.
                // After a no, or when it could not be done, there is nothing more to see. While the user signs in, it goes on saying so.
                var goesOn = result is { Succeeded: true } && !gone.IsCancellationRequested;
                if (!_isSignInAwaited) _ = Dispatcher.BeginInvoke(() => { if (forJob && _capsule.OffersToGoOn) return; if (goesOn) _capsule.Say(Face.Working, what, TimeSpan.FromSeconds(8), turn: turn); else _capsule.Say(Face.Rest); });
            }
        }
    }

    bool ISettingsHost.CanWorkBeside => WebBeside.IsPossible;

    IReadOnlyList<string>? ISettingsHost.BrowserSignIns => _beside.SignIns;

    Task ISettingsHost.ShowBrowserAsync() => Task.Run(_beside.ShowAsync);

    Task ISettingsHost.ClearBrowserAsync() => Task.Run(_beside.ForgetAsync);

    /// <summary>A routine as an assistant may know it: what it does, and not what is typed.</summary>
    private static JsonNode ToTell(MacroDefinition routine) => new JsonObject
    {
        ["name"] = routine.Name,
        ["say"] = new JsonArray([.. MacroStore.Phrases(routine).Select(p => (JsonNode)p)]),
        ["description"] = routine.Description,
        ["steps"] = new JsonArray([.. routine.Steps.Select(s => (JsonNode)PlainWords.Step(s, null, null))])
    };

    void ISettingsHost.ShowRoutines()
    {
        if (_routinesWindow is null)
        {
            _routinesWindow = new RoutinesWindow(_macros);
            _routinesWindow.Closed += (_, _) => _routinesWindow = null;
            _routinesWindow.Show();
        }
        Forward(_routinesWindow);
    }

    async void ISettingsHost.ShowApps()
    {
        if (_appsWindow is null) await Task.Run(Program.HaveToolsForApps);
        if (_appsWindow is null)
        {
            _appsWindow = new AppsWindow(Program.Apps);
            _appsWindow.Closed += (_, _) => _appsWindow = null;
            _appsWindow.Show();
        }
        Forward(_appsWindow);
    }

    bool ISettingsHost.ShortcutPaused { set { _shortcutPaused = value; _inputGuard.Talk = value ? null : TalkKeys; } }

    int ISettingsHost.SpeechToFetch(SpokenLanguages chosen) => SpeechModel.For(chosen, UserLanguages.InWindows).MegabytesToFetch;

    SpokenLanguages ISettingsHost.Hears(SpokenLanguages chosen) => SpeechModel.For(chosen, UserLanguages.InWindows) is var model && model == SpeechModel.English ? SpokenLanguages.English : model == SpeechModel.Swedish ? SpokenLanguages.Swedish : SpokenLanguages.Many;

    /// <summary>Fetches a speech model that hears this user better, while the one there is goes on hearing.</summary>
    private async Task HearBetterAsync()
    {
        if (SpeechModel.Better(_config.SpeechLanguages, UserLanguages.InWindows) is not { } better || Interlocked.Exchange(ref _isHearingBetter, 1) == 1) return;
        try { await better.FetchAsync(null, _otherSpeechChosen.Token); }
        // What the user has chosen meanwhile is fetched instead, with something to see.
        catch (OperationCanceledException) { _isHearingBetter = 0; return; }
        catch (Exception ex) when (ex is HttpRequestException or TimeoutException or IOException or UnauthorizedAccessException or InvalidDataException) { return; /* The next time Windfall starts. */ }
        while (_voice.IsSessionActive) await Task.Delay(1000);
        await _voice.ChangeModelAsync();
    }

    /// <summary>Fetches the voice that is read aloud in, once. What there is to read waits for it, and is read by the one that comes with Windows when it cannot be fetched.</summary>
    /// <param name="isAsked">They have just asked to hear something.</param>
    private void HaveVoice(bool isAsked)
    {
        if (SpeechModel.Voice.IsHere || (!isAsked && Environment.TickCount64 < Volatile.Read(ref _voiceAgainMs)) || Interlocked.Exchange(ref _isVoiceComing, 1) == 1) return;
        _tts.Waits = true;
        _ = Task.Run(async () =>
        {
            var shown = -1;
            void Tell(double? share) { _voiceCame = share; Dispatcher.BeginInvoke(() => _settings?.TellAloud()); }
            try { await SpeechModel.Voice.FetchAsync(new Telling(share => { if ((int)(share * 100) is var percent && percent != shown) { shown = percent; Tell(share); } }), CancellationToken.None); }
            catch (Exception ex) when (ex is HttpRequestException or TimeoutException or IOException or UnauthorizedAccessException or InvalidDataException)
            {
                // Where it is not let through, answers are not to wait for it each time.
                Volatile.Write(ref _voiceAgainMs, Environment.TickCount64 + 3_600_000);
                if (isAsked) Say(Face.Trouble, "The voice could not be fetched, so Windows' own reads for now.");
            }
            finally
            {
                _tts.Waits = false;
                Tell(null);
                _isVoiceComing = 0;
            }
        });
    }

    int ISettingsHost.VoiceToFetch => SpeechModel.Voice.MegabytesToFetch;

    double? ISettingsHost.VoiceCame => _voiceCame;

    public void Change(Func<WindfallConfig, WindfallConfig> change, params string[] names)
    {
        WindfallConfig before;
        // The voice and the settings window each have their own thread.
        lock (_changing)
        {
            before = _config;
            _config = change(_config);
            try { ConfigLoader.Change([.. names.Select(n => (n, typeof(WindfallConfig).GetProperty(n)!.GetValue(_config)))]); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Say(Face.Trouble, "That could not be saved, and lasts until Windfall is closed."); }
        }

        // What was told of the computer stands in the conversation, and goes with every message in it.
        if (before.TellAboutComputer && !_config.TellAboutComputer) StartOver();
        var didNothing = _safetyMode == SafetyMode.DryRun;
        _safetyMode = names.Contains(nameof(WindfallConfig.DefaultSafetyMode)) ? _config.DefaultSafetyMode : _safetyMode;
        SyncModeLook();
        if (!didNothing && _safetyMode == SafetyMode.DryRun) AskFromNowOn();
        // One that is being connected is chosen before it is known to work, and those in line wait for that.
        var isOther = _connecting is null && (before.Assistant, before.AssistantCommand, before.AssistantModel) != (_config.Assistant, _config.AssistantCommand, _config.AssistantModel);
        if (isOther) _jobs.LetLineGo();
        if (isOther || (didNothing && _safetyMode != SafetyMode.DryRun)) GoOnWithLine();
        _tts.Enabled = _config.EnableLocalTts;
        if (before.EnableLocalTts != _config.EnableLocalTts)
        {
            // Nothing is read once it is off, also not what waited for the voice.
            _tts.Stop();
            if (_config.EnableLocalTts)
            {
                HaveVoice(isAsked: true);
                _tts.SpeakAsync("This is how I sound.");
            }
            Dispatcher.BeginInvoke(() => _settings?.TellAloud());
        }
        if (before.Hotkey != _config.Hotkey && !_shortcutPaused)
        {
            _inputGuard.Talk = TalkKeys;
            Dispatcher.BeginInvoke(() => _capsule.TypeHint = $"Type instead ({TypeKeysText})");
        }
        _voice.EndAfterSilence = TimeSpan.FromSeconds(_config.EndSessionAfterSeconds);
        if (before.WakePhrase != _config.WakePhrase || before.WakeHeardAs != _config.WakeHeardAs) _voice.SetWakePhrase(new WakePhrase(_config.WakePhrase, _config.WakeHeardAs));
        if (before.SpeechLanguages != _config.SpeechLanguages)
        {
            Interlocked.Exchange(ref _otherSpeechChosen, new CancellationTokenSource()).Cancel();
            _ = Task.Run(_voice.ChangeModelAsync);
        }
        if (names.Contains(nameof(WindfallConfig.EnableWakeWord)))
        {
            if (_config.EnableWakeWord) _switchedOff = false;
            _ = Task.Run(() => _voice.SetWakeWordEnabledAsync(_config.EnableWakeWord));
        }
        _ = Dispatcher.BeginInvoke(() =>
        {
            if (before.KeepLeafOnScreen != _config.KeepLeafOnScreen)
            {
                _capsule.StaysOnScreen = _config.KeepLeafOnScreen;
                if (_capsule.Face == Face.Rest) _capsule.Say(Face.Rest);
            }
            RefreshTray();
        });
    }

    /// <summary>To the front, also when it lies on the taskbar: nothing happened when Windfall was opened again then.</summary>
    private static void Forward(Window window)
    {
        if (window.WindowState == WindowState.Minimized) window.WindowState = WindowState.Normal;
        window.Activate();
    }

    private void OpenSettings()
    {
        VoiceIsWanted();
        if (_settings is null)
        {
            _settings = new SettingsWindow(this);
            _settings.Closed += (_, _) => _settings = null;
            _settings.Show();
            _ = Task.Run(LookForSignInsAsync);
        }
        Forward(_settings);
    }

    /// <summary>The user is here. What was left for later begins now, and so does what could not be fetched the last time.</summary>
    private void VoiceIsWanted()
    {
        var waited = _voiceWaits;
        _voiceWaits = false;
        // Turned off by the user, it is left as it is.
        if (!_config.EnableWakeWord || (_switchedOff && !waited)) return;
        _switchedOff = false;
        if (_voice.IsWithEarlierModel) _ = Task.Run(_voice.ChangeModelAsync);
        else if (_voice.IsHearing) return;
        else _ = Task.Run(() => _voice.SetWakeWordEnabledAsync(true));
        Dispatcher.BeginInvoke(RefreshTray);
    }

    private void OnLooksChanged(object sender, UserPreferenceChangedEventArgs e)
    {
        if (e.Category is not (UserPreferenceCategory.General or UserPreferenceCategory.Color or UserPreferenceCategory.Accessibility)) return;
        Dispatcher.BeginInvoke(() =>
        {
            Look.IsDark = Look.ReadIsDark();
            foreach (var window in new Window?[] { _capsule, _typing, _pointer, _overlay, _settings, _activity, _appsWindow, _routinesWindow, _memoryWindow }) if (window is not null) Look.Dress(window);
            _capsule?.Shade();
        });
    }

    private void SetUpTray()
    {
        _listenItem = new Forms.ToolStripMenuItem("Listen", null, (_, _) => _ = Task.Run(ToggleListeningAsync));
        _typeItem = new Forms.ToolStripMenuItem("Type to Windfall", null, (_, _) => _ = Task.Run(() => TypeAsync()));
        _wakeItem = new Forms.ToolStripMenuItem("", null, (_, _) =>
        {
            var on = !(_config.EnableWakeWord && !_switchedOff);
            Change(c => c with { EnableWakeWord = on }, nameof(WindfallConfig.EnableWakeWord));
        });
        var menu = new Forms.ContextMenuStrip { Font = new Font("Segoe UI", 9.5f) };
        menu.Items.AddRange([
            _listenItem,
            _typeItem,
            _wakeItem,
            new Forms.ToolStripSeparator(),
            _beginItem = new Forms.ToolStripMenuItem("", null, (_, _) => BeginPressed(_beginItem.Tag as Job)),
            _jobItem = new Forms.ToolStripMenuItem("", null, (_, _) => OnJobItem()),
            _laterItem = new Forms.ToolStripMenuItem(""),
            new Forms.ToolStripMenuItem("Start over with the assistant", null, (_, _) => { StartOver(); Say(Face.Done, "The next thing you ask starts afresh"); }),
            new Forms.ToolStripMenuItem("Settings…", null, (_, _) => OpenSettings()),
            new Forms.ToolStripSeparator(),
            new Forms.ToolStripMenuItem("Quit Windfall", null, (_, _) => Shutdown(0))
        ]);
        menu.Opening += (_, _) => RefreshTray();

        using var icon = GetResourceStream(new Uri("pack://application:,,,/Windfall;component/Assets/windfall.ico")).Stream;
        _trayIcon = new Forms.NotifyIcon { Icon = new Icon(icon, Forms.SystemInformation.SmallIconSize), ContextMenuStrip = menu, Visible = true };
        _trayIcon.MouseClick += (_, e) => { if (e.Button == Forms.MouseButtons.Left) OpenSettings(); };
        RefreshTray();
    }

    private void RefreshTray()
    {
        var wakes = _config.EnableWakeWord && !_switchedOff;
        _listenItem.Text = _voice.IsSessionActive ? "Stop listening" : "Listen";
        _listenItem.ShortcutKeyDisplayString = TalkKeysText;
        _typeItem.ShortcutKeyDisplayString = TypeKeysText;
        _wakeItem.Text = $"Wake when I say “{_config.WakePhrase}”";
        _wakeItem.Checked = wakes;
        var works = _jobs.IsWorking;
        var job = _jobs.Latest is { } last && (works || DateTimeOffset.Now - last.Ended < TimeSpan.FromHours(24)) ? last : null;
        var waiting = _jobs.Waiting;
        _jobItem.Text = PlainWords.InMenu(job, waiting);
        _jobItem.Visible = _jobItem.Text.Length > 0;
        // The one that is named, also when another has come first by the time it is pressed.
        var next = _jobs.Next;
        (_beginItem.Text, _beginItem.Tag) = (PlainWords.ToBegin(next), next);
        _beginItem.Visible = _beginItem.Text.Length > 0;
        ShowComingUp();
        ShowJob();
        var state = works && job is not null ? $"Working on “{PlainWords.Short(job.Title, 60)}”{PlainWords.Waits(waiting.Count)}" : _voice.IsSessionActive ? "Listening" : wakes ? $"Say “{_config.WakePhrase}”" : "Microphone off";
        // Windows allows 127 characters here.
        _trayIcon.Text = PlainWords.Short($"Windfall. {state}", 120);
    }

    private async Task<IpcResponse> HandleIpcRequestAsync(IpcRequest req, CancellationToken ct)
    {
        _lastUsed = Environment.TickCount64;
        // Work in the background is no part of what the user has asked for just now, and neither is the time it takes.
        var forJob = req.Role == nameof(AssistantRole.Work);
        _stepOf.Value = req.Role == nameof(AssistantRole.Talk) ? Volatile.Read(ref _work) : null;
        if (forJob && await MayNotAsync(req.Method, ct) is { } mayNot) return new IpcResponse(req.Id, false, null, mayNot);
        using var ipcTiming = forJob ? null : _timings.TrackIpc(req.Method);
        using var inUse = req.Method is IpcMethods.ActBatch or IpcMethods.Inspect or IpcMethods.Screenshot or IpcMethods.MacroRun ? _worldModel.InUse() : null;
        try
        {
            switch (req.Method)
            {
                case IpcMethods.Ping:
                    return new IpcResponse(req.Id, true, new JsonObject { ["status"] = "ok", ["version"] = WindfallPaths.Version });

                case IpcMethods.GetWorld:
                {
                    var world = _worldModel.Fresh(req.Params?["forceRefresh"]?.GetValue<bool>() ?? false);
                    _executor.WindowsWereTold(world.VisibleWindows);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(world));
                }

                case IpcMethods.ListWindows:
                {
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var cfg = ConfigLoader.LoadEffective(ws);
                    var windows = WindowEnumerator.ListVisibleWindows(cfg);
                    _executor.WindowsWereTold(windows);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(windows));
                }

                case IpcMethods.Inspect:
                {
                    var hwnd = req.Params?["windowHandle"]?.GetValue<long?>();
                    var maxDepth = req.Params?["maxDepth"]?.GetValue<int>() ?? 30;
                    var maxElements = req.Params?["maxElements"]?.GetValue<int>() ?? 220;
                    var includeText = req.Params?["includeText"]?.GetValue<bool>() ?? false;
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var cfg = ConfigLoader.LoadEffective(ws);

                    var snap = await _inspector.InspectWithPageAsync(hwnd, cfg, maxDepth, maxElements, includeText, ct);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(snap));
                }

                case IpcMethods.Screenshot:
                {
                    var sreq = IpcSerializer.FromNode<ScreenshotRequest>(req.Params) ?? new ScreenshotRequest();
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var cfg = ConfigLoader.LoadEffective(ws);
                    var result = _capturer.Capture(sreq, cfg);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(result));
                }

                case IpcMethods.ActBatch:
                {
                    ActionBatchRequest.TakeAsMeant(req.Params);
                    if (ActionBatchRequest.Problem(req.Params) is { } problem) return new IpcResponse(req.Id, false, null, problem);
                    var breq = IpcSerializer.FromNode<ActionBatchRequest>(req.Params);
                    if (breq?.Steps is not { Count: > 0 } || breq.Steps.Any(s => s is null))
                        return new IpcResponse(req.Id, false, null, "ActionBatchRequest requires at least one step.");
                    // It does it for them now, and what was pointed out is not theirs to press any more.
                    if (!forJob)
                    {
                        _hasGuided = false;
                        // To scroll to the next step is a part of showing it.
                        var lesson = _lesson;
                        if (_overlay.IsGuiding) await Dispatcher.InvokeAsync(() => _overlay.Clear()).Task;
                        _lesson = lesson;
                    }

                    if (req.Role == nameof(AssistantRole.Talk)) breq = breq with { Assistant = _assistant.NameOfAsked };
                    var cfg = ConfigLoader.LoadEffective(breq.WorkspacePath);
                    if (forJob)
                    {
                        var done = await ActForJobAsync(breq with { ExpectedWindow = null }, cfg, ct);
                        _ = Task.Run(() => _worldModel.ForceRefreshNow(inBackground: true));
                        return new IpcResponse(req.Id, true, IpcSerializer.ToNode(done));
                    }
                    var asked = _askedIn;
                    _askedIn = null;
                    breq = breq with { ExpectedWindow = asked is { } a && Environment.TickCount64 - a.AtMs < 45_000 ? a.Window : null };
                    // What was asked for has been taken back when the request is, half-way through or not.
                    var stopping = _assistant.Stopping;
                    using var either = CancellationTokenSource.CreateLinkedTokenSource(ct, stopping);
                    await HandLeavesAsync(either.Token);
                    var res = await _executor.ExecuteBatchAsync(breq, _safetyMode, cfg, either.Token);
                    _ = Task.Run(() => _worldModel.ForceRefreshNow(inBackground: true));
                    Came(res, breq.IntentSummary ?? "Done", stopping, ct);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(res));
                }

                case IpcMethods.WebBeside:
                {
                    var wreq = IpcSerializer.FromNode<WebRequest>(req.Params);
                    if (wreq?.Steps is not { Count: > 0 })
                        return new IpcResponse(req.Id, false, null, "Give at least one step, such as {\"do\":\"open\",\"url\":\"https://...\"}.");
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(await WorkBesideAsync(wreq with { ForWork = forJob }, req.Params?["workspacePath"]?.GetValue<string>(), ct)));
                }

                case IpcMethods.OverlayGuide:
                {
                    var greq = IpcSerializer.FromNode<OverlayGuideRequest>(req.Params);
                    if (greq?.Annotations is null)
                        return new IpcResponse(req.Id, false, null, "Invalid OverlayGuideRequest.");
                    return await GuideAsync(req.Id, greq, isOurs: req.Role == nameof(AssistantRole.Talk) && _assistant.IsBusy);
                }

                case IpcMethods.OverlayClear:
                {
                    await Dispatcher.InvokeAsync(() =>
                    {
                        _overlay.Clear();
                        _capsule.Dismiss();
                    }).Task;
                    return new IpcResponse(req.Id, true, new JsonObject { ["cleared"] = true });
                }

                case IpcMethods.ShowHudCard:
                {
                    var card = IpcSerializer.FromNode<HudCardRequest>(req.Params);
                    if (card is null || string.IsNullOrWhiteSpace(card.Body))
                        return new IpcResponse(req.Id, false, null, "HudCardRequest requires body text.");

                    _hasAsked = Questions.IsAsked(card.Body) || Questions.IsAsked(card.Title ?? "");
                    Answer(card.Title, PlainWords.Reading(card.Body, links: true), card.DurationMs, mayReply: true);
                    if (_tts.Enabled) _tts.SpeakAsync(PlainWords.Reading(card.Body));
                    return new IpcResponse(req.Id, true, new JsonObject { ["shown"] = true });
                }

                case IpcMethods.SafetyStatus:
                {
                    var fg = _worldModel.Current.ActiveWindow ?? WindowEnumerator.GetForegroundWindowInfo(_config);
                    var status = new SafetyStatus(
                        Mode: _safetyMode,
                        VisualState: _visualState,
                        IsPaused: _inputGuard.IsHumanInterrupted,
                        EmergencyStopLatched: _inputGuard.IsEmergencyStopped,
                        VoiceSessionActive: _voice.IsSessionActive,
                        WakeWordEnabled: _voice.IsWakeWordEnabled && !_switchedOff,
                        LastInterruptReason: _lastInterruptReason,
                        ActiveWindowTitle: fg?.Title ?? "",
                        ActiveWindowElevated: fg?.IsElevated ?? false);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(status));
                }

                case IpcMethods.SetSafetyMode:
                {
                    var modeStr = req.Params?["mode"]?.GetValue<string>();
                    if (!Enum.TryParse<SafetyMode>(modeStr, true, out var newMode))
                        return new IpcResponse(req.Id, false, null, $"Unknown safety mode '{modeStr}'.");
                    // Any program running as the user can write to this pipe. It may make Windfall more careful, never less.
                    if (newMode > _safetyMode)
                        return new IpcResponse(req.Id, false, null, "Only the user can loosen the safety mode, in Windfall's settings.");
                    _safetyMode = newMode;
                    if (newMode == SafetyMode.DryRun) AskFromNowOn();
                    SyncModeLook();
                    return new IpcResponse(req.Id, true, new JsonObject { ["mode"] = _safetyMode.ToString() });
                }

                case IpcMethods.ResetEmergencyStop:
                    return new IpcResponse(req.Id, false, null, "Only the user can lift the stop, with Resume on the screen.");

                case IpcMethods.Speak:
                {
                    var text = req.Params?["text"]?.GetValue<string>() ?? "";
                    var userRequestedAloud = req.Params?["userRequestedAloud"]?.GetValue<bool>() ?? false;
                    var toFetch = SpeechModel.Voice.MegabytesToFetch is > 0 and var size ? $"The voice for it, {size} MB, is fetched first, this once. What there is to read is read when it is here, and your answer too, so do not write it as something yet to come." : null;
                    if (req.Params?["always"]?.GetValue<bool>() is { } always)
                    {
                        if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy || _assistant.Stopping.IsCancellationRequested) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can do that.");
                        Change(c => c with { EnableLocalTts = always }, nameof(WindfallConfig.EnableLocalTts));
                        if (always) HaveVoice(isAsked: true);
                        // What the assistant says next is heard instead, in the language they speak.
                        _tts.Stop();
                        return new IpcResponse(req.Id, true, new JsonObject { ["always"] = always, ["note"] = always ? toFetch : null });
                    }

                    // Strict Silent Lock: never speak unless Accessibility TTS is toggled on in Tray OR user explicitly asked aloud!
                    if (!_tts.Enabled && !userRequestedAloud)
                    {
                        return new IpcResponse(req.Id, true, new JsonObject
                        {
                            ["spoken"] = false,
                            ["suppressedBySilentMode"] = true
                        });
                    }

                    var aloud = PlainWords.Reading(text);
                    if (aloud.Length == 0) return new IpcResponse(req.Id, true, new JsonObject { ["spoken"] = false });
                    HaveVoice(isAsked: true);
                    _tts.SpeakAsync(aloud, evenIfOff: true);
                    if (req.Role == nameof(AssistantRole.Talk)) _hasRead = true;
                    return new IpcResponse(req.Id, true, new JsonObject { ["spoken"] = true, ["note"] = toFetch });
                }

                case IpcMethods.VoiceToggle:
                {
                    if (_voiceWaits) VoiceIsWanted();
                    await _voice.ToggleSessionAsync();
                    return new IpcResponse(req.Id, true, new JsonObject { ["voiceSessionActive"] = _voice.IsSessionActive });
                }

                case IpcMethods.SessionControl when WindfallTools.Recording(req.Params?["action"]?.ToString()) is { } isSeen:
                    await Dispatcher.InvokeAsync(() => Look.IsInRecordings = isSeen);
                    return new IpcResponse(req.Id, true, new JsonObject { ["seenInRecordings"] = isSeen });

                case IpcMethods.SessionControl when req.Role == nameof(AssistantRole.Work):
                    return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can do that.");

                case IpcMethods.Keep:
                    var (isWork, stepId) = (req.Role == nameof(AssistantRole.Work), req.Params?["id"]?.ToString() ?? "");
                    if (isWork) _jobs.WasToldOf(stepId); else if (req.Role == nameof(AssistantRole.Talk)) _assistant.WasToldOf(stepId); else return new IpcResponse(req.Id, true, new JsonObject());
                    (isWork ? _jobTrail : _trail)?.Before(stepId, req.Params?["given"]?.ToString() ?? "");
                    return new IpcResponse(req.Id, true, new JsonObject());
                case IpcMethods.SessionControl when (req.Params?["action"]?.ToString() is WindfallTools.OpenSettings or WindfallTools.ShowMemory):
                    if (req.Role != nameof(AssistantRole.Talk) || !_assistant.IsBusy || _assistant.Stopping.IsCancellationRequested) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can do that.");
                    var opened = await Dispatcher.InvokeAsync(() =>
                    {
                        var isMemory = req.Params["action"]!.ToString() == WindfallTools.ShowMemory;
                        if (isMemory) ((ISettingsHost)this).ShowMemory();
                        else OpenSettings();
                        return new WindowInteropHelper(isMemory ? _memoryWindow! : _settings!).Handle;
                    });
                    // Nobody clicked on Windfall just now, and then Windows only lets the button on the taskbar blink.
                    await Task.Run(() => WindowEnumerator.FocusWindow(opened));
                    return new IpcResponse(req.Id, true, new JsonObject { ["opened"] = true });

                case IpcMethods.SessionControl:
                    return await RunSessionControlAsync(
                        req.Id,
                        req.Params,
                        isVoiceActive: () => _voice.IsSessionActive,
                        startVoiceAsync: () =>
                        {
                            if (_voiceWaits) VoiceIsWanted();
                            return _voice.StartSessionAsync();
                        },
                        stopVoice: () => _voice.StopSession(),
                        keepVoiceAwake: () => _voice.KeepAwake(),
                        captureTarget: CaptureDictationTarget,
                        startDictation: _dictation.Start,
                        stopDictation: () => _dictation.Stop(),
                        isDictating: () => _dictation.IsActive,
                        dictateInitialAsync: text => DictateChunkAsync(text, Stopwatch.StartNew()),
                        resetUi: () => { _visualState = RestingState; Say(Face.Rest); },
                        showDictationStopped: () => StopDictation("Stopped dictating"),
                        showDictating: () => Say(Face.Listening, "Dictating — say “stop” to finish"));

                case IpcMethods.MacroList:
                {
                    return new IpcResponse(req.Id, true, new JsonArray([.. _macros.ListAll().Select(ToTell)]));
                }

                case IpcMethods.MacroRun:
                {
                    var name = req.Params?["name"]?.GetValue<string>();
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    if (string.IsNullOrWhiteSpace(name))
                        return new IpcResponse(req.Id, false, null, "Macro name is required.");

                    var macro = _macros.FindByName(name);
                    if (macro is null)
                        return new IpcResponse(req.Id, false, null, $"Macro '{name}' not found.");

                    var argsDict = IpcSerializer.FromNode<Dictionary<string, string>>(req.Params?["args"]);
                    var boundSteps = MacroStore.BindParameters(macro, argsDict);
                    var cfg = ConfigLoader.LoadEffective(ws);
                    var steps = new ActionBatchRequest(boundSteps, IntentSummary: MacroStore.Phrases(macro)[0], WorkspacePath: ws, PatienceMs: MacroStore.PatienceMs);
                    if (forJob) return new IpcResponse(req.Id, true, IpcSerializer.ToNode(await ActForJobAsync(steps, cfg, ct)));
                    var stopping = _assistant.Stopping;
                    using var either = CancellationTokenSource.CreateLinkedTokenSource(ct, stopping);
                    await HandLeavesAsync(either.Token);
                    var res = await _executor.ExecuteBatchAsync(steps, _safetyMode, cfg, either.Token);
                    Came(res, MacroStore.Phrases(macro)[0], stopping, ct);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(res));
                }

                case IpcMethods.MacroSaveLast:
                {
                    var name = req.Params?["name"]?.GetValue<string>() ?? "recorded-macro";
                    var desc = req.Params?["description"]?.GetValue<string>() ?? "Distilled Windfall macro";
                    var triggers = IpcSerializer.FromNode<List<string>>(req.Params?["voiceTriggers"]) ?? [];
                    var steps = _macros.LastSteps(req.Params?["requests"]?.GetValue<int>() ?? 1);
                    if (steps.Count == 0)
                        return new IpcResponse(req.Id, false, null, "Nothing was done on the screen for their last request, so there is nothing to save. If they mean an earlier one, give a larger number in requests.");
                    if (triggers.Count == 0) triggers = [name];
                    if (triggers.Select(t => RoutineProblem(t, _worldModel.Current)).FirstOrDefault(p => p is not null) is { } problem)
                        return new IpcResponse(req.Id, false, null, problem);

                    var saved = _macros.SaveMacro(name, desc, triggers, steps);
                    RoutinesChanged();
                    return new IpcResponse(req.Id, true, ToTell(saved));
                }

                case IpcMethods.MemoryList:
                {
                    return new IpcResponse(req.Id, true, new JsonObject
                    {
                        ["facts"] = IpcSerializer.ToNode(_memory.ListFacts()),
                        ["siteShortcuts"] = IpcSerializer.ToNode(_memory.ListCustomSites())
                    });
                }

                case IpcMethods.MemoryRemember:
                {
                    return await RememberAsync(req, ct);
                }

                case IpcMethods.MemoryForget:
                {
                    return Forget(req);
                }

                case IpcMethods.Job:
                    return await HandJobAsync(req);

                case IpcMethods.Later:
                    return Arrange(req);

                case IpcMethods.Facts:
                    // It goes to the user's own assistant and to nobody else.
                    if (req.Role != nameof(AssistantRole.Talk)) return new IpcResponse(req.Id, false, null, "Only the assistant that talks with the user can ask for that.");
                    return new IpcResponse(req.Id, true, await _facts.AnswerAsync(IpcSerializer.FromNode<string[]>(req.Params?["about"]) ?? []));

                default:
                    return new IpcResponse(req.Id, false, null, $"Unknown method '{req.Method}'.");
            }
        }
        catch (Exception ex)
        {
            // Only the assistant is told otherwise, and what it makes of it is "a technical error". The message itself can hold what was typed or where a file is, so it
            // is left out, and an assistant that tries again and again does not fill the log.
            var failure = $"{req.Method}: {ex.GetType().Name}";
            if (ex is not OperationCanceledException && Interlocked.Exchange(ref _lastToolFailure, failure) != failure)
                _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "tool_failed", _safetyMode.ToString(), "", "", req.Method, false, ex.GetType().Name));
            return new IpcResponse(req.Id, false, null, ex.Message);
        }
    }

    internal static async Task<IpcResponse> RunSessionControlAsync(
        string id,
        JsonNode? @params,
        Func<bool> isVoiceActive,
        Func<Task> startVoiceAsync,
        Action stopVoice,
        Action keepVoiceAwake,
        Func<DictationTarget?> captureTarget,
        Func<DictationTarget?, bool> startDictation,
        Func<bool> stopDictation,
        Func<bool> isDictating,
        Func<string, Task> dictateInitialAsync,
        Action resetUi,
        Action showDictationStopped,
        Action showDictating)
    {
        var action = @params?["action"]?.GetValue<string>()?.Trim().ToLowerInvariant();
        switch (action)
        {
            case "stop_listening":
            case "sleep":
            {
                var wasDictating = stopDictation();
                var wasActive = isVoiceActive();
                stopVoice();
                if (wasDictating && !wasActive) resetUi();
                return new IpcResponse(id, true, new JsonObject
                {
                    ["action"] = action,
                    ["voiceSessionActive"] = isVoiceActive(),
                    ["dictating"] = false
                });
            }

            case "stop_dictation":
                showDictationStopped();
                return new IpcResponse(id, true, new JsonObject
                {
                    ["action"] = "stop_dictation",
                    ["voiceSessionActive"] = isVoiceActive(),
                    ["dictating"] = false
                });

            case "start_dictation":
            {
                var target = captureTarget();
                if (!startDictation(target))
                    return new IpcResponse(id, false, null, "No editable text field is focused (or the target is protected by Privacy Shield). Focus an editable field first.");

                if (!isVoiceActive())
                    await startVoiceAsync();

                if (!isVoiceActive())
                {
                    stopDictation();
                    return new IpcResponse(id, false, null, "Could not start the microphone. Try pressing Ctrl+Space or checking microphone permissions.");
                }

                keepVoiceAwake();
                if (@params?["initialText"]?.GetValue<string>() is { Length: > 0 } initial && !string.IsNullOrWhiteSpace(initial))
                    await dictateInitialAsync(initial);
                if (isDictating())
                    showDictating();

                return new IpcResponse(id, true, new JsonObject
                {
                    ["action"] = "start_dictation",
                    ["voiceSessionActive"] = isVoiceActive(),
                    ["dictating"] = isDictating(),
                    ["targetName"] = target?.Name ?? ""
                });
            }

            default:
                return new IpcResponse(id, false, null, $"Unknown session action '{action}'.");
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        SystemEvents.UserPreferenceChanged -= OnLooksChanged;
        _updates?.Dispose();
        _clock?.Stop();
        _assistant?.Dispose();
        _jobs?.Dispose();
        _pipeServer?.Dispose();
        _timings?.Dispose();
        // It goes when Windfall goes in any case. Given a moment, it saves what the user has signed in to.
        if (_beside is not null) Task.Run(async () => await _beside.DisposeAsync()).Wait(TimeSpan.FromSeconds(3));
        _worldModel?.Dispose();
        _voice?.Dispose();
        _apps?.Dispose();
        _tts?.Dispose();
        _inputGuard?.Dispose();
        if (_trayIcon is not null)
        {
            _trayIcon.Visible = false;
            _trayIcon.Dispose();
        }
        _singleInstanceMutex?.Dispose();
        base.OnExit(e);
    }
}
