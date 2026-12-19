using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text.Json.Nodes;
using System.Windows;
using Windfall.Audio;
using Windfall.Audio.Tts;
using Windfall.Core.Audit;
using Windfall.Core.Brain;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Languages;
using Windfall.Core.Macros;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Daemon.Bridge;
using Windfall.Daemon.Ipc;
using Windfall.Daemon.UI;
using Windfall.Native.Capture;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Windfall.Native.World;
using Application = System.Windows.Application;
using Forms = System.Windows.Forms;

namespace Windfall.Daemon;

public partial class App : Application
{
    private Mutex? _singleInstanceMutex;
    private WindfallConfig _config = new();
    private SafetyMode _safetyMode = SafetyMode.TieredLive;
    private BrainGear _brainGear = BrainGear.Auto;
    private AgentVisualState _visualState = AgentVisualState.Idle;
    private volatile bool _isUiHidden;
    private string? _lastInterruptReason;

    private ElementRegistry _registry = null!;
    private UiTreeInspector _inspector = null!;
    private DesktopWorldModel _worldModel = null!;
    private ScreenCapturer _capturer = null!;
    private RiskPolicyEngine _riskEngine = null!;
    private AuditLogger _audit = null!;
    private MacroStore _macros = null!;
    private WindfallMemoryStore _memory = null!;
    private GlobalInputGuard _inputGuard = null!;
    private InputExecutor _executor = null!;
    private LocalTtsEngine _tts = null!;
    private InstalledApps _apps = null!;
    private volatile bool _stoppedByVoice;
    private VoiceSessionController _voice = null!;
    private AntigravityVoiceBridge _bridge = null!;
    private WindfallPipeServer _pipeServer = null!;

    private OverlayWindow _overlay = null!;
    private StatusPillWindow _pill = null!;
    private Forms.NotifyIcon _trayIcon = null!;
    private Forms.ToolStripMenuItem? _wakeTrayItem;

    private ConfirmDialogWindow? _openQuestion;
    private (long Window, long AtMs)? _askedIn;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        NativeMethods.EnablePerMonitorDpiV2();
        WindfallPaths.EnsureDirectories();

        _singleInstanceMutex = new Mutex(true, @"Local\WindfallDesktopDaemon", out var isNew);
        if (!isNew)
        {
            Shutdown(0);
            return;
        }

        _config = ConfigLoader.LoadEffective();
        _safetyMode = _config.DefaultSafetyMode;
        _brainGear = _config.DefaultBrainGear;

        _registry = new ElementRegistry();
        _inspector = new UiTreeInspector(_registry);
        _worldModel = new DesktopWorldModel(_inspector, () => _config);
        _capturer = new ScreenCapturer(_registry);
        _riskEngine = new RiskPolicyEngine();
        _audit = new AuditLogger();
        _macros = new MacroStore();
        _memory = new WindfallMemoryStore();
        _inputGuard = new GlobalInputGuard(_config.DoubleEscWindowMs, _config.HumanInterruptMouseDeltaPx);
        _executor = new InputExecutor(_registry, _inspector, _capturer, _riskEngine, _inputGuard, _audit, _macros);

        _tts = new LocalTtsEngine { Enabled = _config.EnableLocalTts };
        _apps = new InstalledApps();
        _voice = new VoiceSessionController(_tts, new WakePhrase(_config.WakePhrase, _config.WakeHeardAs), _config.EnableWakeWord)
        {
            EndAfterSilence = TimeSpan.FromSeconds(_config.EndSessionAfterSeconds),
            IsBusy = () => _visualState is AgentVisualState.Thinking or AgentVisualState.Acting or AgentVisualState.AwaitingConfirmation or AgentVisualState.GuideMode
        };
        _bridge = new AntigravityVoiceBridge();

        _overlay = new OverlayWindow();
        _pill = new StatusPillWindow();
        _overlay.Show();
        _pill.Show();

        WireEvents();
        SetupTrayIcon();

        _inputGuard.Start();
        _worldModel.Start();
        _pipeServer = new WindfallPipeServer(HandleIpcRequestAsync);
        _pipeServer.Start();

        if (_config.EnableWakeWord)
        {
            _ = Task.Run(async () => await _voice.SetWakeWordEnabledAsync(true));
        }

        RefreshUi(AgentVisualState.Idle, _voice.RestingText);
        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "daemon_started", _safetyMode.ToString(), "", "Windfall.Daemon", "Windfall v3 Singularity ready", true));
    }

    private void WireEvents()
    {
        _executor.VirtualCursorHandler = (rect, label, isDirectUia) =>
            Dispatcher.BeginInvoke(() => _overlay.AnimateVirtualCursor(rect, label, isDirectUia));

        _executor.StateChangedHandler = (state, msg) =>
            RefreshUi(state, msg);

        _executor.ConfirmationHandler = async (_, decision, prompt) =>
        {
            return await Dispatcher.InvokeAsync(() =>
            {
                var dlg = new ConfirmDialogWindow(decision, prompt);
                _openQuestion = dlg;
                try { dlg.ShowDialog(); }
                finally { _openQuestion = null; }
                return dlg.Approved;
            }).Task;
        };

        _executor.IsOwnWindow = w => w.ProcessId == Environment.ProcessId;

        _inputGuard.PhysicalLeftClickObserved += (x, y) =>
            Dispatcher.BeginInvoke(() => _overlay.NotifyPhysicalClick(x, y));

        // Single Escape immediately dismisses any floating Reply Card or Guide annotations on screen!
        _inputGuard.SingleEscapePressed += () =>
            Dispatcher.BeginInvoke(() =>
            {
                _openQuestion?.Deny();
                _overlay.HideHudCard();
                _overlay.ClearGuideAnnotations();
            });

        _inputGuard.EmergencyStopTriggered += reason =>
        {
            _lastInterruptReason = reason;
            _tts.Stop();
            Dispatcher.BeginInvoke(() =>
            {
                _openQuestion?.Deny();
                _overlay.HideHudCard();
            });
            RefreshUi(AgentVisualState.EmergencyStopped, "Stopped (Esc x2) — click Resume");
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "emergency_stop", _safetyMode.ToString(), "", "", reason, true));
        };

        _inputGuard.HumanInterruptTriggered += reason =>
        {
            _lastInterruptReason = reason;
            RefreshUi(AgentVisualState.Paused, "Paused — Human Wins");
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "human_interrupt", _safetyMode.ToString(), "", "", reason, true));
        };

        _inputGuard.VoiceHotkeyTriggered += () =>
            _ = Task.Run(async () =>
            {
                if (_isUiHidden)
                    await ShowWindfallUiAsync(startActiveListening: true);
                else
                    await _voice.ToggleSessionAsync();
            });

        _inputGuard.HideToggleHotkeyTriggered += () =>
            _ = Task.Run(async () =>
            {
                if (_isUiHidden)
                    await ShowWindfallUiAsync(startActiveListening: false);
                else
                    await HideWindfallUiAsync();
            });

        _voice.PartialTranscriptChanged += partial =>
            Dispatcher.BeginInvoke(() => _pill.ShowStreamingPartialTranscript(partial));

        _voice.StatusChanged += msg =>
            RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : _visualState, msg);

        _voice.SessionStateChanged += active =>
            RefreshUi(active ? AgentVisualState.Listening : AgentVisualState.Idle,
                active ? "Listening" : _voice.RestingText);

        _voice.WakeWordTriggered += rawWake =>
            _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "wake_word_triggered", _safetyMode.ToString(), "", "Windfall.Audio", rawWake, true));

        _voice.LocalStopWordTriggered += word =>
        {
            _inputGuard.TriggerEmergencyStop($"Voice stop '{word}'");
            _stoppedByVoice = true;
            RefreshUi(AgentVisualState.EmergencyStopped, "Stopped. Say what to do next.");
        };

        _voice.NewWakePhraseRequested += ChangeWakePhrase;

        _voice.HideUiRequested += () =>
            _ = Task.Run(async () => await HideWindfallUiAsync());

        _voice.UtteranceRecognized += evt => _ = HandleVoiceUtteranceAsync(evt);

        // 3-state Pill Mic cycle: Wake On -> Mic Live -> Mic Off (full hardware mute) -> Wake On
        _pill.MicToggleRequested += () => _ = Task.Run(async () =>
        {
            if (_voice.IsSessionActive)
            {
                await _voice.SetWakeWordEnabledAsync(false);
                _voice.StopSession();
            }
            else if (_voice.IsWakeWordEnabled)
            {
                await _voice.StartSessionAsync();
            }
            else
            {
                await _voice.SetWakeWordEnabledAsync(true);
            }

            SyncWakeTrayCheckbox();
            RefreshUi(
                _voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle,
                _voice.IsSessionActive ? "Listening" : _voice.RestingText);
        });
        _pill.GearCycleRequested += () =>
        {
            _brainGear = _brainGear switch
            {
                BrainGear.Auto => BrainGear.Lite,
                BrainGear.Lite => BrainGear.Pro,
                _ => BrainGear.Auto
            };
            RefreshUi(_visualState, $"Brain Gear: {_brainGear}");
        };
        _pill.ModeCycleRequested += () =>
        {
            _safetyMode = _safetyMode switch
            {
                SafetyMode.TieredLive => SafetyMode.DryRun,
                SafetyMode.DryRun => SafetyMode.FullLive,
                _ => SafetyMode.TieredLive
            };
            RefreshUi(_visualState, $"Safety: {_safetyMode}");
        };
        _pill.StopOrResetRequested += () =>
        {
            if (_inputGuard.IsEmergencyStopped)
            {
                _inputGuard.ResetSafetyLatches();
                RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, "Resumed");
            }
            else
            {
                _inputGuard.TriggerEmergencyStop("Stop button clicked on Windfall pill.");
            }
        };
        _pill.ClosePillRequested += () => _ = Task.Run(async () => await HideWindfallUiAsync());
    }

    private async Task HideWindfallUiAsync()
    {
        _isUiHidden = true;
        _tts.Stop();
        await _voice.SetWakeWordEnabledAsync(false);
        _voice.StopSession();
        SyncWakeTrayCheckbox();

        await Dispatcher.InvokeAsync(() =>
        {
            _overlay.ClearGuideAnnotations();
            _overlay.HideHudCard();
            _overlay.SetVisualState(AgentVisualState.Idle);
            _pill.Hide();
            _overlay.Hide();
        });
    }

    private async Task ShowWindfallUiAsync(bool startActiveListening)
    {
        _isUiHidden = false;
        _inputGuard.ResetSafetyLatches();

        await Dispatcher.InvokeAsync(() =>
        {
            _overlay.Show();
            _pill.Show();
        });

        await _voice.SetWakeWordEnabledAsync(true);
        SyncWakeTrayCheckbox();

        if (startActiveListening)
            await _voice.StartSessionAsync();
        else
            RefreshUi(AgentVisualState.Idle, _voice.RestingText);
    }

    private void ChangeWakePhrase(string phrase)
    {
        if (WakePhrase.Problem(phrase) is { } problem)
        {
            Dispatcher.BeginInvoke(() => _overlay.ShowHudCard(new HudCardRequest($"\"{phrase}\" does not work as a wake phrase", problem, 7000)));
            return;
        }
        _voice.SetWakePhrase(new WakePhrase(phrase));
        // Spelled the way the speech engine heard it, so it will recognise it again.
        ConfigLoader.Change((nameof(WindfallConfig.WakePhrase), phrase), (nameof(WindfallConfig.WakeHeardAs), Array.Empty<string>()));
        _config = _config with { WakePhrase = phrase, WakeHeardAs = [] };
        Dispatcher.BeginInvoke(() => _overlay.ShowHudCard(new HudCardRequest("New wake phrase", $"From now on, say \"{phrase}\" to wake me.", 7000)));
    }

    private async Task HandleVoiceUtteranceAsync(VoiceUtteranceEvent evt)
    {
        var totalSw = Stopwatch.StartNew();

        // Having said stop, the next thing the user asks for is also leave to go on. Nothing else lifts it except the button.
        if (_stoppedByVoice)
        {
            _stoppedByVoice = false;
            _inputGuard.ResetSafetyLatches();
        }

        // 0A. Voice Brain Gear Switch ("switch to Pro mode" / "use Auto mode") — 0 tokens!
        if (AdaptiveBrainClassifier.TryMatchGearSwitchVoiceCommand(evt.Transcript, out var switchedGear))
        {
            _brainGear = switchedGear;
            RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, $"✓ Brain Gear: {_brainGear}", totalSw.ElapsedMilliseconds);
            return;
        }

        // 0B. Voice Memory Teach ("remember my blog is example.com") — 0 tokens!
        if (LocalIntentRouter.TryMatchMemoryTeach(evt.Transcript, out var memKey, out var memVal))
        {
            var fact = _memory.RememberFact(memKey, memVal);
            await Dispatcher.InvokeAsync(() =>
                _overlay.ShowHudCard(new HudCardRequest("Memory Saved", $"Remembered: {fact.Key} = {fact.Value}", 6000)));
            RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, $"✓ Remembered '{fact.Key}'", totalSw.ElapsedMilliseconds);
            return;
        }

        // 0.0ms perception: read pre-warmed continuous World Model from RAM!
        var world = _worldModel.Current;
        if (world.ActiveWindow is null || (DateTimeOffset.UtcNow - world.CapturedAtUtc).TotalSeconds > 4)
            world = _worldModel.ForceRefreshNow();

        // Tier 0: Saved zero-token deterministic macro
        var matchedMacro = _macros.MatchVoiceTrigger(evt.Transcript);
        if (matchedMacro is not null)
        {
            RefreshUi(AgentVisualState.Acting, $"Macro: {matchedMacro.Name}");
            var steps = MacroStore.BindParameters(matchedMacro, null);
            var res = await _executor.ExecuteBatchAsync(
                new ActionBatchRequest(steps, IntentSummary: matchedMacro.Name),
                _safetyMode,
                _config);
            RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, res.Summary, totalSw.ElapsedMilliseconds);
            return;
        }

        // Tier 1: Zero-token <90-150ms Semantic UIA, Browser/URL & Conversational Reflex Engine
        var fastMatch = LocalIntentRouter.TryMatch(evt.Transcript, world.VisibleWindows, world.ActiveUiTree, _memory, _apps.Current);
        if (fastMatch is not null)
        {
            RefreshUi(AgentVisualState.Acting, fastMatch.Description);
            var res = await _executor.ExecuteBatchAsync(
                new ActionBatchRequest(fastMatch.Steps, IntentSummary: fastMatch.Description),
                _safetyMode,
                _config);

            totalSw.Stop();
            _audit.Log(new AuditEntry(
                DateTimeOffset.UtcNow,
                "voice_tier1_fastpath",
                _safetyMode.ToString(),
                world.ActiveWindow?.Title ?? "",
                world.ActiveWindow?.ProcessName ?? "",
                $"{evt.Transcript} -> {fastMatch.Description}",
                res.Succeeded,
                $"{totalSw.ElapsedMilliseconds}ms: {res.Summary}"));

            _ = Task.Run(() => _worldModel.ForceRefreshNow());

            RefreshUi(
                _voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle,
                res.Succeeded && res.Unconfirmed == 0 ? $"✓ {fastMatch.Description}" : res.Summary,
                totalSw.ElapsedMilliseconds);
            return;
        }

        // Tier 2: Adaptive 3-Gear Brain (`flash_lite` / `flash`+Vision / `pro` Deep)
        var route = AdaptiveBrainClassifier.Classify(evt.Transcript, _brainGear, world.ActiveUiTree);
        RefreshUi(AgentVisualState.Thinking, $"{route.GearBadge} · {evt.Transcript}");

        DeleteLiveFrame();
        string? liveFramePath = null;
        if (route.AttachScreenshot)
        {
            try
            {
                var snapImg = _capturer.Capture(
                    new ScreenshotRequest(Scope: "active_window", MaxEdge: 1152, JpegQuality: 74, AnnotateSetOfMark: true, SkipIfUnchanged: false),
                    _config);
                if (!string.IsNullOrEmpty(snapImg.ImageBase64))
                {
                    liveFramePath = Path.Combine(WindfallPaths.DataDir, "live_frame.jpg");
                    await File.WriteAllBytesAsync(liveFramePath, Convert.FromBase64String(snapImg.ImageBase64));
                    // A picture of the screen is kept only for as long as it takes to answer the question it was taken for.
                    _ = Task.Delay(TimeSpan.FromMinutes(2)).ContinueWith(_ => DeleteLiveFrame(), TaskScheduler.Default);
                }
            }
            catch { }
        }

        var uiaSummary = world.ActiveUiTree is { Elements.Count: > 0 }
            ? UiTreeFormatter.ToCompactText(world.ActiveUiTree)
            : null;

        var winSummary = string.Join(Environment.NewLine,
            world.VisibleWindows.Take(12).Select(w => $"- \"{w.Title}\" ({w.ProcessName}, hwnd={w.Handle}{(w.IsForeground ? ", FG" : "")})"));

        var memoryHeader = _memory.FormatCompactPromptHeader();

        // The answer comes back seconds later through the pipe. Until then, remember which window the user was talking about.
        _askedIn = world.ActiveWindow is { } asked && asked.ProcessId != Environment.ProcessId ? (asked.Handle, Environment.TickCount64) : null;

        var dispatch = await _bridge.SendVoiceCommandAsync(
            evt.Transcript,
            world.ActiveWindow,
            _config,
            route,
            uiaSummary,
            winSummary,
            world.SelectedText,
            memoryHeader,
            liveFramePath,
            world.FocusedInput);

        _audit.Log(new AuditEntry(
            DateTimeOffset.UtcNow,
            dispatch.Dispatched ? "voice_tier2_dispatched" : "voice_dispatch_failed",
            _safetyMode.ToString(),
            world.ActiveWindow?.Title ?? "",
            world.ActiveWindow?.ProcessName ?? "",
            evt.Transcript,
            dispatch.Dispatched,
            $"{route.GearBadge} ({totalSw.ElapsedMilliseconds}ms): {dispatch.Message}"));

        if (dispatch.Dispatched)
        {
            RefreshUi(AgentVisualState.Thinking, $"{route.GearBadge} · {evt.Transcript}", totalSw.ElapsedMilliseconds);
        }
        else
        {
            RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, dispatch.Message);
        }
    }

    private async Task<IpcResponse> HandleIpcRequestAsync(IpcRequest req, CancellationToken ct)
    {
        try
        {
            switch (req.Method)
            {
                case IpcMethods.Ping:
                    return new IpcResponse(req.Id, true, new JsonObject { ["status"] = "ok", ["version"] = "0.3.0" });

                case IpcMethods.GetWorld:
                {
                    var refresh = req.Params?["forceRefresh"]?.GetValue<bool>() ?? false;
                    var world = refresh ? _worldModel.ForceRefreshNow() : _worldModel.Current;
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(world));
                }

                case IpcMethods.ListWindows:
                {
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var cfg = ConfigLoader.LoadEffective(ws);
                    var windows = WindowEnumerator.ListVisibleWindows(cfg);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(windows));
                }

                case IpcMethods.Inspect:
                {
                    var hwnd = req.Params?["windowHandle"]?.GetValue<long?>();
                    var maxDepth = req.Params?["maxDepth"]?.GetValue<int>() ?? 10;
                    var maxElements = req.Params?["maxElements"]?.GetValue<int>() ?? 220;
                    var includeText = req.Params?["includeText"]?.GetValue<bool>() ?? false;
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var cfg = ConfigLoader.LoadEffective(ws);

                    var snap = _inspector.InspectWindow(hwnd, cfg, maxDepth, maxElements, includeText);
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
                    var breq = IpcSerializer.FromNode<ActionBatchRequest>(req.Params);
                    if (breq is null || breq.Steps.Count == 0)
                        return new IpcResponse(req.Id, false, null, "ActionBatchRequest requires at least one step.");

                    var cfg = ConfigLoader.LoadEffective(breq.WorkspacePath);
                    var asked = _askedIn;
                    _askedIn = null;
                    breq = breq with { ExpectedWindow = asked is { } a && Environment.TickCount64 - a.AtMs < 45_000 ? a.Window : null };
                    var res = await _executor.ExecuteBatchAsync(breq, _safetyMode, cfg, ct);
                    _ = Task.Run(() => _worldModel.ForceRefreshNow());
                    RefreshUi(
                        _voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle,
                        res.Summary,
                        res.ElapsedMs);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(res));
                }

                case IpcMethods.OverlayGuide:
                {
                    var greq = IpcSerializer.FromNode<OverlayGuideRequest>(req.Params);
                    if (greq is null)
                        return new IpcResponse(req.Id, false, null, "Invalid OverlayGuideRequest.");

                    await Dispatcher.InvokeAsync(() => _overlay.ShowGuideAnnotations(greq)).Task;
                    RefreshUi(AgentVisualState.GuideMode, greq.BannerText ?? "Guide Mode");
                    return new IpcResponse(req.Id, true, new JsonObject { ["shown"] = greq.Annotations.Count, ["autoAdvance"] = greq.AutoAdvanceSteps });
                }

                case IpcMethods.OverlayClear:
                {
                    await Dispatcher.InvokeAsync(() =>
                    {
                        _overlay.ClearGuideAnnotations();
                        _overlay.HideHudCard();
                        _overlay.SetVisualState(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle);
                    }).Task;
                    return new IpcResponse(req.Id, true, new JsonObject { ["cleared"] = true });
                }

                case IpcMethods.ShowHudCard:
                {
                    var card = IpcSerializer.FromNode<HudCardRequest>(req.Params);
                    if (card is null || string.IsNullOrWhiteSpace(card.Body))
                        return new IpcResponse(req.Id, false, null, "HudCardRequest requires body text.");

                    await Dispatcher.InvokeAsync(() => _overlay.ShowHudCard(card)).Task;
                    RefreshUi(_voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle, $"✓ {card.Title}");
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
                        WakeWordEnabled: _voice.IsWakeWordEnabled,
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
                        return new IpcResponse(req.Id, false, null, "Only the user can loosen the safety mode, on the Windfall pill.");
                    _safetyMode = newMode;
                    RefreshUi(_visualState, $"Safety: {_safetyMode}");
                    return new IpcResponse(req.Id, true, new JsonObject { ["mode"] = _safetyMode.ToString() });
                }

                case IpcMethods.ResetEmergencyStop:
                    return new IpcResponse(req.Id, false, null, "Only the user can lift the emergency stop, on the Windfall pill.");

                case IpcMethods.Speak:
                {
                    var text = req.Params?["text"]?.GetValue<string>() ?? "";
                    var userRequestedAloud = req.Params?["userRequestedAloud"]?.GetValue<bool>() ?? false;

                    // Strict Silent Lock: never speak unless Accessibility TTS is toggled on in Tray OR user explicitly asked aloud!
                    if (!_tts.Enabled && !userRequestedAloud)
                    {
                        return new IpcResponse(req.Id, true, new JsonObject
                        {
                            ["spoken"] = false,
                            ["suppressedBySilentMode"] = true
                        });
                    }

                    var prev = _tts.Enabled;
                    _tts.Enabled = true;
                    _tts.SpeakAsync(text);
                    _tts.Enabled = prev;
                    return new IpcResponse(req.Id, true, new JsonObject { ["spoken"] = text.Length > 0 });
                }

                case IpcMethods.VoiceToggle:
                {
                    await _voice.ToggleSessionAsync();
                    return new IpcResponse(req.Id, true, new JsonObject { ["voiceSessionActive"] = _voice.IsSessionActive });
                }

                case IpcMethods.MacroList:
                {
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var list = _macros.ListAll(ws);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(list));
                }

                case IpcMethods.MacroRun:
                {
                    var name = req.Params?["name"]?.GetValue<string>();
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    if (string.IsNullOrWhiteSpace(name))
                        return new IpcResponse(req.Id, false, null, "Macro name is required.");

                    var macro = _macros.FindByName(name, ws);
                    if (macro is null)
                        return new IpcResponse(req.Id, false, null, $"Macro '{name}' not found.");

                    var argsDict = IpcSerializer.FromNode<Dictionary<string, string>>(req.Params?["args"]);
                    var boundSteps = MacroStore.BindParameters(macro, argsDict);
                    var cfg = ConfigLoader.LoadEffective(ws);
                    var res = await _executor.ExecuteBatchAsync(
                        new ActionBatchRequest(boundSteps, IntentSummary: macro.Name, WorkspacePath: ws),
                        _safetyMode,
                        cfg,
                        ct);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(res));
                }

                case IpcMethods.MacroSaveLast:
                {
                    var name = req.Params?["name"]?.GetValue<string>() ?? "recorded-macro";
                    var desc = req.Params?["description"]?.GetValue<string>() ?? "Distilled Windfall macro";
                    var triggers = IpcSerializer.FromNode<List<string>>(req.Params?["voiceTriggers"]) ?? [];
                    var ws = req.Params?["workspacePath"]?.GetValue<string>();
                    var saveToProject = req.Params?["saveToProject"]?.GetValue<bool>() ?? false;
                    var steps = _macros.GetRecentRecordedSteps();
                    if (steps.Count == 0)
                        return new IpcResponse(req.Id, false, null, "No recent executed steps available to distill.");

                    var saved = _macros.SaveMacro(name, desc, triggers, steps, ws, saveToProject);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(saved));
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
                    var key = req.Params?["key"]?.GetValue<string>();
                    var val = req.Params?["value"]?.GetValue<string>();
                    if (string.IsNullOrWhiteSpace(key) || string.IsNullOrWhiteSpace(val))
                        return new IpcResponse(req.Id, false, null, "Both key and value are required.");

                    var fact = _memory.RememberFact(key, val);
                    return new IpcResponse(req.Id, true, IpcSerializer.ToNode(fact));
                }

                case IpcMethods.MemoryForget:
                {
                    var key = req.Params?["key"]?.GetValue<string>() ?? "";
                    var removed = _memory.ForgetFact(key);
                    return new IpcResponse(req.Id, true, new JsonObject { ["removed"] = removed });
                }

                default:
                    return new IpcResponse(req.Id, false, null, $"Unknown method '{req.Method}'.");
            }
        }
        catch (Exception ex)
        {
            return new IpcResponse(req.Id, false, null, ex.Message);
        }
    }

    private void SetupTrayIcon()
    {
        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("Show / Hide Windfall Bar (Ctrl+Shift+Space)", null, (_, _) => _ = Task.Run(async () =>
        {
            if (_isUiHidden) await ShowWindfallUiAsync(startActiveListening: false);
            else await HideWindfallUiAsync();
        }));
        menu.Items.Add("Toggle Hands-Free Voice (Ctrl+Space)", null, (_, _) => _ = Task.Run(async () =>
        {
            if (_isUiHidden) await ShowWindfallUiAsync(startActiveListening: true);
            else await _voice.ToggleSessionAsync();
        }));

        _wakeTrayItem = new Forms.ToolStripMenuItem("Listen for the wake phrase")
        {
            Checked = _config.EnableWakeWord,
            CheckOnClick = true
        };
        _wakeTrayItem.Click += (_, _) => _ = Task.Run(async () =>
        {
            await _voice.SetWakeWordEnabledAsync(_wakeTrayItem.Checked);
            RefreshUi(
                _voice.IsSessionActive ? AgentVisualState.Listening : AgentVisualState.Idle,
                _voice.IsSessionActive ? "Listening" : _voice.RestingText);
        });
        menu.Items.Add(_wakeTrayItem);

        var ttsItem = new Forms.ToolStripMenuItem("Accessibility Spoken TTS (Off = Silent Skydive Mode)")
        {
            Checked = _tts.Enabled,
            CheckOnClick = true
        };
        ttsItem.Click += (_, _) => _tts.Enabled = ttsItem.Checked;
        menu.Items.Add(ttsItem);

        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Brain Gear: Auto (Lite / Vision / Pro)", null, (_, _) => { _brainGear = BrainGear.Auto; RefreshUi(_visualState, "Gear: Auto"); });
        menu.Items.Add("Brain Gear: Lite (Fastest)", null, (_, _) => { _brainGear = BrainGear.Lite; RefreshUi(_visualState, "Gear: Lite"); });
        menu.Items.Add("Brain Gear: Pro (Deep Reasoning)", null, (_, _) => { _brainGear = BrainGear.Pro; RefreshUi(_visualState, "Gear: Pro"); });

        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Safety: Tiered Live (Recommended)", null, (_, _) => { _safetyMode = SafetyMode.TieredLive; RefreshUi(_visualState, "Safety: TieredLive"); });
        menu.Items.Add("Safety: Dry-Run Preview Only", null, (_, _) => { _safetyMode = SafetyMode.DryRun; RefreshUi(_visualState, "Safety: DryRun"); });
        menu.Items.Add("Safety: Full Live (Confirm Destructive)", null, (_, _) => { _safetyMode = SafetyMode.FullLive; RefreshUi(_visualState, "Safety: FullLive"); });
        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Reset Emergency Stop", null, (_, _) => { _inputGuard.ResetSafetyLatches(); RefreshUi(AgentVisualState.Idle, "Safety latch cleared"); });
        menu.Items.Add("Clear Overlay & Cards", null, (_, _) => Dispatcher.BeginInvoke(() => { _overlay.ClearGuideAnnotations(); _overlay.HideHudCard(); }));
        menu.Items.Add("Start Fresh Antigravity Voice Thread", null, (_, _) => { _bridge.ResetSession(); RefreshUi(_visualState, "Next AI command starts a fresh thread"); });
        menu.Items.Add("Open Windfall Data Folder", null, (_, _) => Process.Start(new ProcessStartInfo { FileName = WindfallPaths.DataDir, UseShellExecute = true }));
        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Exit Windfall", null, (_, _) => Shutdown(0));

        _trayIcon = new Forms.NotifyIcon
        {
            Icon = SystemIcons.Application,
            Text = "Windfall v3 Singularity (Ctrl+Space · Silent Mode)",
            Visible = true,
            ContextMenuStrip = menu
        };
        _trayIcon.DoubleClick += (_, _) => _ = Task.Run(async () =>
        {
            if (_isUiHidden) await ShowWindfallUiAsync(startActiveListening: false);
            else await _voice.ToggleSessionAsync();
        });
    }

    private void SyncWakeTrayCheckbox()
    {
        if (_wakeTrayItem is null) return;
        Dispatcher.BeginInvoke(() => _wakeTrayItem.Checked = _voice.IsWakeWordEnabled);
    }

    private void RefreshUi(AgentVisualState state, string detail, long? latencyMs = null)
    {
        _visualState = state;
        var sessionActive = _voice.IsSessionActive;
        var wakeEnabled = _voice.IsWakeWordEnabled;
        Dispatcher.BeginInvoke(() =>
        {
            _overlay.SetVisualState(state);
            _pill.UpdateState(state, detail, _safetyMode, sessionActive, latencyMs, _brainGear, wakeEnabled);
        });
    }

    private static void DeleteLiveFrame()
    {
        try { File.Delete(Path.Combine(WindfallPaths.DataDir, "live_frame.jpg")); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Still being read; the next question or the exit removes it. */ }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        DeleteLiveFrame();
        _pipeServer?.Dispose();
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
