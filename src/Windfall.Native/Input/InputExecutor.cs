using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Windows.Automation;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.FastPath;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Capture;
using Windfall.Native.Hooks;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Windfall.Native.World;

namespace Windfall.Native.Input;

public sealed partial class InputExecutor
{
    private readonly ElementRegistry _registry;
    private readonly UiTreeInspector _inspector;
    private readonly RiskPolicyEngine _riskEngine;
    private readonly GlobalInputGuard _guard;
    private readonly AuditLogger _audit;
    private readonly MacroStore _macros;
    private readonly ScreenCapturer? _capturer;

    private const int BusyWaitMs = 15000;
    internal const int MaxControlWaitMs = 5000;
    private readonly SemaphoreSlim _turn = new(1, 1);
    private volatile bool _awaitingApproval;
    private volatile bool _isHeldStill;

    public Func<ActionStep, RiskDecision, Question, CancellationToken, Task<bool>>? ConfirmationHandler { get; set; }

    /// <summary>
    /// Non-blocking 60fps AI Virtual Cursor overlay callback (targetBounds, label, usedDirectUia).
    /// Animates smoothly on the overlay canvas without hijacking the physical mouse on Direct UIA actions.
    /// </summary>
    public Action<ScreenRect, string, bool>? VirtualCursorHandler { get; set; }

    public Action<AgentVisualState, string>? StateChangedHandler { get; set; }

    /// <summary>Told once for what is done together, right before the first of it is really done, and with what it is about.</summary>
    public Action<string>? Acts { get; set; }

    /// <summary>Tells Windfall's own windows apart, so that no action can press the buttons on them.</summary>
    public Func<WindowInfo, bool>? IsOwnWindow { get; set; }

    // The window whose own button was to be pressed instead of Ctrl+Enter, and when that was said. The second time the user is asked.
    private (long Window, long At) _toldOfButton;
    // What was opened last from the desktop, a folder or the Start menu: a program can take its time before it shows itself.
    private (string? Name, DateTime At) _opened;
    internal Func<WindowInfo?, bool> OpensPrograms { get; init; } = StartingProgram.IsOpenedFrom;

    /// <summary>How long into its turn it goes on waiting for a program that is slow to start. Whoever else wants to do something waits fifteen seconds for its turn.</summary>
    internal long SlowProgramMs { get; set; } = 11_000;
    private readonly GivenYes _given = new(look: window => new(WindowEnumerator.ListVisibleWindows(new WindfallConfig()).Select(w => w.Handle).ToHashSet(), LiveElementReader.AllWordsIn(new nint(window))));

    /// <summary>The user has asked for something new, and what they said yes to before was for something else.</summary>
    public void NewRequest(bool forWork = false) => _given.Forget(forWork);

    /// <summary>Has the window of Windfall's own that stood aside for a press (<see cref="LiveElementReader.StandAside"/>) take the mouse again.</summary>
    public Action? StandBack { get; set; }

    /// <summary>The language the user last spoke, as a two-letter code, so questions appear in that language.</summary>
    public Func<string>? QuestionLanguage { get; set; }

    /// <summary>For tests that check OpenUrl post-action reading without opening the user's real browser.</summary>
    internal Func<ActionStep, CancellationToken, Task<ActionStepOutcome>>? OpenUrlRunner { get; set; }

    /// <summary>For tests running on a non-interactive desktop where GDI screen capture is unavailable.</summary>
    internal Func<ScreenshotRequest, WindfallConfig, ScreenshotResult>? ScreenshotRunner { get; set; }

    public InputExecutor(
        ElementRegistry registry,
        UiTreeInspector inspector,
        RiskPolicyEngine riskEngine,
        GlobalInputGuard guard,
        AuditLogger audit,
        MacroStore macros,
        ScreenCapturer? capturer = null)
    {
        _registry = registry;
        _inspector = inspector;
        _riskEngine = riskEngine;
        _guard = guard;
        _audit = audit;
        _macros = macros;
        _capturer = capturer;
        // Nothing says no more clearly.
        _guard.EmergencyStopTriggered += _ => _given.Forget();
    }

    /// <summary>Asks about something that is done elsewhere. Nothing here moves while the question is open, and there is one question at a time.</summary>
    public async Task<bool> AskAloneAsync(Func<Task<bool>> ask, CancellationToken ct)
    {
        await _turn.WaitAsync(ct);
        _awaitingApproval = true;
        try { return await ask(); }
        finally
        {
            _awaitingApproval = false;
            _turn.Release();
        }
    }

    /// <summary>
    /// Nothing is done on the screen until what comes back is disposed. For as long as somebody writes to Windfall: what it typed itself would end up among their words.
    /// Waits for what is being done to be over.
    /// </summary>
    /// <returns>Null while a question is on the screen. Nothing is done then anyway, and what is written may be the answer.</returns>
    public async Task<IDisposable?> HoldStillAsync()
    {
        while (!await _turn.WaitAsync(50))
            if (_awaitingApproval) return null;
        _isHeldStill = true;
        return new Held(() => { _isHeldStill = false; _turn.Release(); });
    }

    private sealed class Held(Action letGo) : IDisposable
    {
        private Action? _letGo = letGo;
        public void Dispose() => Interlocked.Exchange(ref _letGo, null)?.Invoke();
    }

    public async Task<ActionBatchResult> ExecuteBatchAsync(
        ActionBatchRequest request,
        SafetyMode activeMode,
        WindfallConfig config,
        CancellationToken ct = default)
    {
        // One batch at a time: two at once would type into each other's windows, and while a question
        // is on the screen nothing else may act, least of all on the answer.
        // A question that was just taken back needs a moment to go away.
        if (!await _turn.WaitAsync(_awaitingApproval ? 500 : BusyWaitMs, ct))
        {
            return new ActionBatchResult(
                false, false, false, false, false, 0,
                _awaitingApproval ? "Nothing done: Windfall is waiting for the user to answer a question on the screen."
                    : _isHeldStill ? "Nothing done: the user is writing something to Windfall just now. Try again in a moment." : "Nothing done: another action is still running.",
                []);
        }

        try
        {
            IsActingForWork = request.ForWork;
            _toldWindows ??= [.. WindowEnumerator.ListVisibleWindows(config).Select(w => w.Handle)];
            var result = await RunBatchAsync(request, activeMode, config, ct);
            return result with { AlsoOpened = AlsoOpened(WindowEnumerator.ListVisibleWindows(config)) };
        }
        finally
        {
            IsActingForWork = false;
            _turn.Release();
        }
    }

    /// <summary>
    /// Writes what the user has just said, where their cursor is. It is their own text for their own field: nobody is asked, it is not remembered for a routine or in what has been
    /// done, and a hand on the mouse meanwhile is no wish to stop. Passwords and windows that are not to be touched are left alone as always.
    /// </summary>
    /// <param name="textNow">What to write, asked for when nothing is in the way any more, or null when the cursor is not where it was.</param>
    /// <param name="window">The one it was said for. Something else may have come in front since.</param>
    public async Task<ActionStepOutcome> WriteAsync(Func<string?> textNow, long window, WindfallConfig config, CancellationToken ct = default)
    {
        var step = new ActionStep(ActionKind.TypeText, InTheirText: true);
        if (!await _turn.WaitAsync(_awaitingApproval ? 500 : BusyWaitMs, ct)) return Refusal(0, step, "busy", "Nothing typed: something else is being done.");
        try
        {
            _guard.GoOn();
            _isForWork = false;
            SeeWhereTheyAre();
            // A key that is held is pressed again by Windows, whatever Windfall lets go of, and a letter with Ctrl is a command.
            for (var since = Environment.TickCount64; GlobalInputGuard.IsModifierDown; await Task.Delay(15, ct))
                // They are saying the next thing already.
                if (_guard.IsTalkHeld) since = Environment.TickCount64;
                else if (Environment.TickCount64 - since > 5000) return Refusal(0, step, "keys_held", "Nothing typed: Ctrl, Shift, Alt or the Windows key is held down.");
            if (textNow() is not { } text) return Refusal(0, step, "wrong_field", "Nothing typed: the cursor is somewhere else now.");
            step = step with { Text = text };
            var target = ResolveTarget(step, config);
            if (target.Refusal is { } refusal) return Refusal(0, step, target.Status, refusal);
            if (target.Window?.Handle != window) return Refusal(0, step, "wrong_window", "Nothing typed: another window has come in front.");
            var judged = _riskEngine.Evaluate(step, target.Element, target.Window, SafetyMode.TieredLive, config, target.Context);
            return judged.HardBlocked ? Refusal(0, step, "hard_blocked", judged.Reason) : await TypeTextAsync(0, step, target, config, ct);
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or COMException or TimeoutException) { return Refusal(0, step, "window_gone", "The window went away."); }
        finally { _turn.Release(); }
    }

    /// <summary>Whether what is being done now, or asked about on the way, is for the work in the background.</summary>
    public bool IsActingForWork { get => _isActingForWork; private set => _isActingForWork = value; }

    private volatile bool _isActingForWork;

    /// <summary>Whether something is being done on the screen now. What is refused, asked about or only told of has not come that far.</summary>
    public bool IsOnScreen { get => _isOnScreen; private set => _isOnScreen = value; }

    private volatile bool _isOnScreen;

    private HashSet<long>? _toldWindows;

    /// <summary>The assistant has been told which windows there are. Only those that come after are news.</summary>
    public void WindowsWereTold(IEnumerable<WindowInfo> windows) => _toldWindows = [.. windows.Select(w => w.Handle)];

    /// <summary>
    /// Windows that have opened since the assistant last heard, and are not in front. Some programs open theirs behind or a second too late, and then the picture shows
    /// the old window and it looks as if nothing had happened.
    /// </summary>
    internal string? AlsoOpened(IReadOnlyList<WindowInfo> now)
    {
        var known = _toldWindows ?? [];
        var came = now.Where(w => !known.Contains(w.Handle) && w is { IsForeground: false, IsMinimized: false, IsPrivacyExcluded: false } && !string.IsNullOrWhiteSpace(w.Title) && w.Title != "PopupHost" && IsOwnWindow?.Invoke(w) != true).Take(4).ToArray();
        WindowsWereTold(now);
        return came.Length == 0 ? null : string.Join("; ", came.Select(w => $"\"{PlainWords.Short(w.Title, 80)}\" (windowHandle {w.Handle}), not in front"));
    }

    /// <summary>The picture an assistant looks at. Only a test has another one than the last that was taken.</summary>
    internal Func<PictureTaken?>? LastPicture { get; set; }

    /// <summary>
    /// A picture shows one window, and mostly made smaller. Where something in it is on the screen takes a sum that assistants now and then get wrong, and then they press
    /// something else. Windfall knows what the picture showed.
    /// </summary>
    internal static (IReadOnlyList<ActionStep> Steps, string? Problem) FromPicture(IReadOnlyList<ActionStep> steps, PictureTaken? picture, WindfallConfig config, Func<long, ScreenRect?>? whereIs = null, Func<ScreenPoint, long>? topAt = null)
    {
        if (picture is null) return (steps, "Nothing done: there is no picture yet for inPicture to go by. Take one with desktop_screenshot.");
        whereIs ??= window => WindowEnumerator.GetWindowInfo(new nint(window), config)?.Bounds;
        topAt ??= place => LiveElementReader.RootWindowAt(place.X, place.Y).ToInt64();
        if (picture.Window is { } of && whereIs(of) != picture.Of) return (steps, "Nothing done: the window in the latest picture has been moved, made larger or closed since. Take a new picture.");
        var placed = new List<ActionStep>(steps.Count);
        foreach (var step in steps)
        {
            if (!step.InPicture) { placed.Add(step); continue; }
            var places = new List<(int X, int Y)>();
            if (step is { X: { } x, Y: { } y }) places.Add((x, y));
            if (step is { ToX: { } toX, ToY: { } toY }) places.Add((toX, toY));
            places.AddRange((step.Points ?? []).Select(p => (p.X, p.Y)));
            if (places.Where(p => !picture.Holds(p.X, p.Y)).Take(1).ToArray() is [var beside])
                return (steps, $"Nothing done: ({beside.X},{beside.Y}) lies outside the latest picture, which is {picture.Width} wide and {picture.Height} high. Give the place as it is in the picture, or leave inPicture out for a place on the screen.");
            // Something that has come up since is not in the picture, and nobody has looked at it.
            if (picture is { Window: { } shown, Over: { } over } && places.Select(p => topAt(picture.OnScreen(p.X, p.Y))).Any(top => top != 0 && top != shown && !over.Any(o => o.Window == top && whereIs(top) == o.At)))
                return (steps, "Nothing done: another window has come up over that place since the latest picture. Take a new picture.");
            var from = step is { X: { } fx, Y: { } fy } ? picture.OnScreen(fx, fy) : (ScreenPoint?)null;
            var to = step is { ToX: { } tx, ToY: { } ty } ? picture.OnScreen(tx, ty) : (ScreenPoint?)null;
            placed.Add(step with { X = from?.X ?? step.X, Y = from?.Y ?? step.Y, ToX = to?.X ?? step.ToX, ToY = to?.Y ?? step.ToY, Points = step.Points?.Select(p => picture.OnScreen(p.X, p.Y)).ToArray(), InPicture = false });
        }
        return (placed, null);
    }

    private async Task<ActionBatchResult> RunBatchAsync(
        ActionBatchRequest request,
        SafetyMode activeMode,
        WindfallConfig config,
        CancellationToken ct)
    {
        var batchClock = Stopwatch.StartNew();
        // Before anything is judged, so that what is judged is what is done.
        var menu = InstalledPrograms?.Invoke();
        if (request.Steps.Any(s => s.InPicture))
        {
            var (placed, problem) = FromPicture(request.Steps, (LastPicture ?? (() => _capturer?.Last))(), config);
            StandBack?.Invoke();
            if (problem is not null) return new ActionBatchResult(false, false, false, false, false, 0, problem, []);
            request = request with { Steps = placed };
        }
        request = request with { Steps = OneShortcutAtATime([.. request.Steps.Select(s => AsInStartMenu(s, menu?.Offered, menu?.All))]) };

        if (_guard.IsEmergencyStopped)
        {
            return new ActionBatchResult(
                false, false, true, false, false, 0,
                "The user has stopped Windfall. It goes on when they click Resume or ask for something new.",
                []);
        }

        var effectiveMode = request.DryRunOverride == true ? SafetyMode.DryRun : activeMode;
        var outcomes = new List<ActionStepOutcome>(request.Steps.Count);
        var executedStepsForRecorder = new List<ActionStep>();
        var expectedWindow = request.ExpectedWindow is > 0 ? new nint(request.ExpectedWindow.Value) : nint.Zero;

        StateChangedHandler?.Invoke(AgentVisualState.Acting, request.IntentSummary ?? "");
        _guard.BeginAgentActionWindow(request.ForWork);
        _isForWork = request.ForWork;
        SeeWhereTheyAre();
        var wasInFront = NativeMethods.GetForegroundWindow().ToInt64();
        var isRoutine = request.PatienceMs > 0;
        // What was marked before it began is not for a routine.
        if (isRoutine) _placedIn = 0;
        var thenLook = ParseThenLook(request.ThenLook);
        var i = 0;
        BeforeUi? beforeUi = null;
        ActionStep? lastOpeningStep = null;
        ActionStepOutcome? lastOpeningOutcome = null;
        var hadWaitAfterOpen = false;
        var lastWindowHandle = 0L;
        ScreenWait.Look? beforeKey = null;
        using var ahead = isRoutine || thenLook == ThenLookMode.None || effectiveMode == SafetyMode.DryRun ? null : new ReadAhead<(long Window, UiTreeSnapshot? Controls)>(async until =>
        {
            var window = ResolveLookWindow(lastWindowHandle, beforeUi, config);
            return (window, window == 0 ? null : thenLook == ThenLookMode.Screenshot ? _inspector.InspectWindow(window, config, inBackground: true, atMostMs: NumbersMs, ct: until)
                : await InspectAfterTransitionAsync(window, thenLook == ThenLookMode.Text, waitIfSparse: lastOpeningStep is not null && MaySwitchWindow(lastOpeningStep), config, until));
        }, ct);

        try
        {
            for (; i < request.Steps.Count; i++)
            {
                if (Halted() is { } before) return before;

                var step = AsTypedText(request.Steps[i]);
                // Which browser it was shows in the steps after it, and they belong in the same one.
                if (isRoutine && step.Kind == ActionKind.OpenUrl && string.IsNullOrWhiteSpace(step.AppOrTitle))
                    step = step with { AppOrTitle = RiskPolicyEngine.BrowserProgram(request.Steps.Skip(i + 1).Select(s => s.Program).FirstOrDefault(p => p is not null) ?? "") };

                if (ShutOut(step) is { } behind) return behind;

                // Nothing before it was done, so what it is about may not be there yet, and what is there now has nothing to do with it. A routine says itself what it does.
                var isAhead = effectiveMode == SafetyMode.DryRun && (i > 0 || isRoutine);
                if (isAhead && step is { Kind: ActionKind.TypeText or ActionKind.SetValueOrType, ElementId: null } && string.IsNullOrWhiteSpace(step.TargetName))
                {
                    outcomes.Add(Ahead(i, step));
                    continue;
                }

                // What is pressed or typed while a program is stuck is lost. Most come back by themselves.
                if (effectiveMode != SafetyMode.DryRun && await WaitWhileStuckAsync(step, expectedWindow, config, () => Halted() is not null, ct) is { } silent)
                {
                    if (Halted() is { } whileStuck) return whileStuck;
                    outcomes.Add(Refusal(i, step, "not_answering", silent));
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, silent, outcomes);
                }

                // Keys and text without a target go to the window the user was in when they asked, not to whatever came up since.
                if (effectiveMode != SafetyMode.DryRun && await BringBackAsync(step, expectedWindow, config, ct) is { } lost)
                {
                    outcomes.Add(Refusal(i, step, "wrong_window", lost));
                    var stoppedLook = !isRoutine ? await LookWhereItStoppedAsync(thenLook, lastWindowHandle, beforeUi, config, ct) : default;
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, lost, outcomes, stoppedLook.Appeared, stoppedLook.Screenshot);
                }

                // In a routine, a place on the screen says nothing about what is there today.
                if (isRoutine && step.X is not null && step.Kind is not (ActionKind.Scroll or ActionKind.HoverXy))
                {
                    const string place = "Nothing done: this step was a place on the screen without a name, and what is there today is not known.";
                    outcomes.Add(Refusal(i, step, "only_a_place", place));
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, place, outcomes);
                }

                var program = effectiveMode != SafetyMode.DryRun && step.Program is { Length: > 0 } its ? its : null;
                var stepPatienceMs = isRoutine && effectiveMode != SafetyMode.DryRun ? request.PatienceMs : StepControlWaitMs(step, effectiveMode);
                // While waiting in a window that is still being built, match the name exactly
                // so a near match that paints first ("Save as…") is never pressed instead of "Save".
                var matchExactly = isRoutine || stepPatienceMs > 0;
                var waited = Stopwatch.StartNew();
                var pollAttempt = 0;
                if (stepPatienceMs > 0 && beforeKey is not null && !string.IsNullOrWhiteSpace(step.TargetName))
                    await ScreenWait.UntilItCameAsync(beforeKey, Math.Min(stepPatienceMs, 3000), () => Halted() is not null, ct);
                // Nothing is on its way, so what is not there has to be out of sight.
                var isStill = i == 0 || stepPatienceMs == 0 || outcomes.LastOrDefault()?.Status == NotThere;
                Target target;
                while (true)
                {
                    // Looked at every time: something else can have come in front since the last.
                    if (program is not null && await ComeToAsync(program, i > 0, Math.Max(0, request.PatienceMs - (int)waited.ElapsedMilliseconds), config, ct) is { } elsewhere)
                    {
                        if (Halted() is { } there) return there;
                        if (ShutOut(step) is { } behindThere) return behindThere;
                        outcomes.Add(Refusal(i, step, "wrong_window", elsewhere));
                        return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, elsewhere, outcomes);
                    }
                    // The window gets the time it needs once it can be expected to have settled.
                    var isExpected = stepPatienceMs > 0 && !isRoutine && waited.ElapsedMilliseconds < Math.Min(stepPatienceMs, StepControlSettledMs);
                    target = ResolveTarget(step, config, matchExactly, forceRefresh: pollAttempt > 0, isExpected, isRoutine || !IsClick(step.Kind) ? OtherKind.No : isStill ? OtherKind.Anywhere : OtherKind.InMenu);
                    // It may be further down in the window. All of the window has to be searched for it, so not while something is still coming.
                    if (target.Status == "element_not_found" && effectiveMode != SafetyMode.DryRun && isStill && !step.IfThere && Halted() is null && ScrolledTo(step, target.Window, config, matchExactly) is var (inView, many))
                        target = inView ? ResolveTarget(step, config, matchExactly, forceRefresh: true)
                            : many > 1 ? Target.Refuse("ambiguous", $"Nothing done: {many} controls called '{step.TargetName}' are out of sight in '{target.Window?.Title}'. Scroll to the right one and use its number.", window: target.Window) : target;
                    if (program is not null && target.Refusal is null && !program.Equals(target.Window?.ProcessName, StringComparison.OrdinalIgnoreCase))
                        target = Target.Refuse("element_not_found", $"Nothing done: {program} is no longer in front.", target.Element, target.Window);
                    if (target.Status is not ("element_not_found" or "element_gone") || (waited.ElapsedMilliseconds >= stepPatienceMs && !isExpected) || (step.IfThere && isStill)) break;
                    pollAttempt++;
                    // Seeing that something came takes no time, and asking a program what is in its window does. It is asked all the same when nothing came: not all can be seen.
                    // Where something moves all the time, such as a film, it never stands still.
                    isStill = !await ScreenWait.UntilChangedAsync((int)Math.Clamp(stepPatienceMs - waited.ElapsedMilliseconds, 60, 700), () => Halted() is not null, ct) || pollAttempt % 6 == 0;
                    if (Halted() is { } meanwhile) return meanwhile;
                    if (ShutOut(step) is { } behindNow) return behindNow;
                }
                if (Halted() is { } byNow) return byNow;
                if (ShutOut(step) is { } behindIt) return behindIt;
                // What is never done, and a step that says too little, is told as that.
                if (isAhead && target is { Refusal: not null, Status: not ("hard_blocked" or "invalid_args") })
                {
                    outcomes.Add(Ahead(i, step));
                    continue;
                }
                if (step.IfThere && target.Status is "element_not_found" or "element_gone")
                {
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, false, NotThere, $"'{step.TargetName}' did not come up, so this step was left out."));
                    continue;
                }
                if (target.Refusal is not null)
                {
                    StandBack?.Invoke();
                    outcomes.Add(Refusal(i, step, target.Status, target.Refusal, target.Element?.Bounds));
                    _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "action_refused", effectiveMode.ToString(), target.Window?.Title ?? "", target.Window?.ProcessName ?? "", PlainWords.Step(step, target.Element, target.Window), false, target.Refusal));
                    var stoppedLook = !isRoutine && effectiveMode != SafetyMode.DryRun && ShouldLookAfterRefusal(target.Status)
                        ? await LookWhereItStoppedAsync(thenLook, target.Window?.Handle ?? lastWindowHandle, beforeUi, config, ct)
                        : default;
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, target.Refusal, outcomes, stoppedLook.Appeared, stoppedLook.Screenshot);
                }

                var targetEl = target.Element;
                var window = target.Window;
                if (window is { Handle: > 0 })
                    lastWindowHandle = window.Handle;
                if (window is not null && IsOwnWindow?.Invoke(window) == true && IsInputMutation(step.Kind))
                {
                    const string own = "Windfall does not press its own buttons or answer its own questions.";
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "hard_blocked", own, targetEl?.Bounds));
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, own, outcomes);
                }

                var decision = _riskEngine.Evaluate(step, targetEl, window, effectiveMode, config, target.Context);

                if (decision.HardBlocked)
                {
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "hard_blocked", decision.Reason, targetEl?.Bounds));
                    _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "action_blocked", effectiveMode.ToString(), window?.Title ?? "", window?.ProcessName ?? "", PlainWords.Step(step, targetEl, window), false, decision.Reason));
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, decision.Reason, outcomes);
                }

                if (effectiveMode != SafetyMode.DryRun &&
                    window is { IsElevated: true } &&
                    !IsCurrentProcessElevated() &&
                    IsInputMutation(step.Kind))
                {
                    var uacMsg = $"Target window '{window.Title}' ({window.ProcessName}) is running elevated (Administrator); blocked by Windows UIPI.";
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "uac_blocked", uacMsg, targetEl?.Bounds));
                    return Finish(false, false, false, false, true, batchClock.ElapsedMilliseconds, uacMsg, outcomes);
                }

                if (effectiveMode == SafetyMode.DryRun)
                {
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, true, false, ActionBatchResult.OnlyTold, decision.Reason, targetEl?.Bounds));
                    continue;
                }

                var yes = decision.RequiresConfirmation ? _given.For(step, targetEl, window, decision, target.Context, request.ForWork) : null;
                if (decision.RequiresConfirmation && yes is null && !isRoutine && RiskPolicyEngine.IsBetterPressed(decision, window, target.Context.Focused) &&
                    (_toldOfButton.Window != window!.Handle || Environment.TickCount64 - _toldOfButton.At > 120_000))
                {
                    _toldOfButton = (window.Handle, Environment.TickCount64);
                    const string press = "Not pressed: Ctrl+Enter sends what is written in many programs, so the user would have to be asked. Press the button that does it instead, by its name. If there is none, press the keys once more, and the user is asked.";
                    outcomes.Add(Refusal(i, step, "press_the_button", press, targetEl?.Bounds));
                    var there = await LookWhereItStoppedAsync(thenLook, window.Handle, beforeUi, config, ct);
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, press, outcomes, there.Appeared, there.Screenshot);
                }

                if (decision.RequiresConfirmation && yes is null)
                {
                    var question = PlainWords.Ask(step, decision.About ?? targetEl, window, decision, QuestionLanguage?.Invoke(), said: request.Said);
                    var forAll = false;
                    if (_given.CanGoForAll(step, targetEl, window, decision, target.Context, request.ForWork))
                        question = question with { All = (QuestionWords.For(QuestionLanguage?.Invoke()).Yes.All, () => forAll = true) };
                    var approved = await AskUserAsync(step, decision, question, ct);

                    if (_guard.IsEmergencyStopped)
                        return Finish(false, false, true, false, false, batchClock.ElapsedMilliseconds, "Halted by emergency stop (Esc x2).", outcomes);

                    if (!approved)
                    {
                        _given.Forget(request.ForWork);
                        outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "confirmation_denied", decision.Reason, targetEl?.Bounds));
                        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "confirmation_denied", effectiveMode.ToString(), window?.Title ?? "", window?.ProcessName ?? "", PlainWords.Step(step, targetEl, window), false, decision.Reason));
                        return Finish(false, false, false, true, false, batchClock.ElapsedMilliseconds, $"Denied: {decision.Reason}", outcomes);
                    }

                    StateChangedHandler?.Invoke(AgentVisualState.Acting, request.IntentSummary ?? "");
                    _guard.BeginAgentActionWindow(request.ForWork);

                    // The yes was for what was on the screen when the question came up. Anything else needs a new question.
                    var again = await SameTargetAfterWaitAsync(step, target, config, matchExactly, ct);
                    if (again.Refusal is null && _riskEngine.Evaluate(step, again.Element, again.Window, effectiveMode, config, again.Context) is var afterwards &&
                        (afterwards.HardBlocked || afterwards.Tier != decision.Tier || afterwards.Reason != decision.Reason || afterwards.Command != decision.Command))
                        again = Target.Refuse("changed_while_waiting", "Nothing done: what the question was about changed while it was open. Look at the window again.", targetEl, window);
                    if (again.Refusal is not null)
                    {
                        outcomes.Add(Refusal(i, step, again.Status, again.Refusal, targetEl?.Bounds));
                        var stoppedLook = !isRoutine && ShouldLookAfterRefusal(again.Status)
                            ? await LookWhereItStoppedAsync(thenLook, again.Window?.Handle ?? lastWindowHandle, beforeUi, config, ct)
                            : default;
                        return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, again.Refusal, outcomes, stoppedLook.Appeared, stoppedLook.Screenshot);
                    }
                    yes = _given.Said(step, targetEl, window, decision, target.Context, request.ForWork, forAll);
                    target = again;
                }

                // Before anything is remembered of how it was: what lies behind the Start menu is not what the step has opened.
                if (step.Kind is ActionKind.OpenOrFocusApp or ActionKind.LaunchApp or ActionKind.OpenUrl && WindowEnumerator.PutAwayPanel(CheckInterrupted))
                {
                    target = target with { Window = WindowEnumerator.GetForegroundWindowInfo(config) };
                    lastWindowHandle = target.Window?.Handle ?? 0;
                }

                // The last moment at which a hand on the mouse still counts.
                if (Halted() is { } last) return last;
                var canOpenMenu = !isRoutine && CanOpenPopupOrMenu(step, target.Element);
                var tracksWindow = !isRoutine && (canOpenMenu || MaySwitchWindow(step) || IsClick(step.Kind));
                if ((tracksWindow || (!isRoutine && thenLook != ThenLookMode.None)) &&
                    (beforeUi is null || (beforeUi.ElementIds is null && canOpenMenu && thenLook == ThenLookMode.None && target.Window?.Handle == beforeUi.WindowHandle)))
                {
                    // Whoever asked for a look gets all of the window as it is then, and what was there before makes no difference.
                    beforeUi = CaptureBeforeUi(step, target, canOpenMenu && thenLook == ThenLookMode.None, isLast: request.Steps.Skip(i + 1).All(s => s.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange), config);
                }

                var menusBefore = OpensMenu(step) && target.Window is { Handle: > 0 } over ? Islands.MenusOf(new nint(over.Handle)) : null;
                var openBefore = RiskPolicyEngine.StartsFromRunBox(step, target.Element, target.Context) is null ? null : WindowEnumerator.ListVisibleWindows(config);
                if (step.Kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange)) _opened = OpensPrograms(window) ? (WhatIsOpened(step, target) ?? _opened.Name, DateTime.Now) : default;
                if (!IsOnScreen && step.Kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange))
                {
                    IsOnScreen = true;
                    Acts?.Invoke(request.IntentSummary ?? "");
                }
                var inFront = NativeMethods.GetForegroundWindow().ToInt64();
                // A menu has been waited for by the time it is there.
                beforeKey = step.Kind == ActionKind.KeyCombo && !OpensMenu(step) && i + 1 < request.Steps.Count && StepControlWaitMs(request.Steps[i + 1], effectiveMode) > 0 ? ScreenWait.Look.Now() : null;
                var meant = step;
                var stepOutcome = await DoAsync();
                if (isRoutine && stepOutcome.Status == "holds_their_text" && MacroStore.IsForTheirText(request.Steps, i))
                {
                    meant = step with { InTheirText = true };
                    stepOutcome = await DoAsync();
                }
                Task<ActionStepOutcome> DoAsync() => ExecuteSingleStepAsync(i, meant, target, i + 1 < request.Steps.Count, isLookNext: !isRoutine && i + 1 == request.Steps.Count, outcomes.LastOrDefault(), config, ct, i + 1 == request.Steps.Count && ahead is not null ? ahead.Saw : null);
                StandBack?.Invoke();
                if (openBefore is not null && stepOutcome.Executed)
                    stepOutcome = await WithWhatStartedAsync(stepOutcome, new nint(target.Window!.Handle), openBefore, request.Steps.Skip(i + 1).FirstOrDefault(s => s.Kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange)), config, ct);
                NoteWhatIsWritten(meant, target, stepOutcome, inFront);
                if (menusBefore is not null && stepOutcome.Executed) stepOutcome = await WithMenuAsync(stepOutcome, target, menusBefore, ct);
                if (!isRoutine && _opened.Name is not null && stepOutcome.Executed && (step.Kind == ActionKind.WaitMs || stepOutcome.Status == "no_visible_change"))
                {
                    var waitedFor = await WithSlowProgramAsync(stepOutcome, SlowProgramMs - batchClock.ElapsedMilliseconds, config, ct);
                    // Its window has come up since the screen was last looked at.
                    if (!ReferenceEquals(waitedFor, stepOutcome)) ahead?.Saw(true);
                    stepOutcome = waitedFor;
                    if (Halted() is { } whileItStarts) return whileItStarts;
                }
                // A hand on the mouse, or Esc twice, during the very last wait: whoever asked is told of it as after any other step.
                if (step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange && Halted() is { } whileWaiting) return whileWaiting;
                outcomes.Add(stepOutcome);
                if (stepOutcome.Executed) _given.Did(step, yes);

                if (beforeUi is not null && stepOutcome.Executed)
                {
                    if (tracksWindow)
                    {
                        lastOpeningStep = step;
                        lastOpeningOutcome = stepOutcome;
                        hadWaitAfterOpen = false;
                    }
                    else if (step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange)
                    {
                        hadWaitAfterOpen = true;
                    }
                }

                _audit.Log(new AuditEntry(
                    DateTimeOffset.UtcNow,
                    !stepOutcome.Executed ? "action_failed" : stepOutcome.Verified == false ? "action_unconfirmed" : "action_executed",
                    effectiveMode.ToString(), window?.Title ?? "", window?.ProcessName ?? "", PlainWords.Step(step, target.Element, window),
                    stepOutcome.Executed && stepOutcome.Verified != false, stepOutcome.Detail));

                if (!stepOutcome.Executed)
                {
                    var stoppedLook = !isRoutine && effectiveMode != SafetyMode.DryRun &&
                                      !_guard.IsHumanInterrupted && !_guard.IsEmergencyStopped &&
                                      ShouldLookAfterFailure(stepOutcome)
                        ? await LookWhereItStoppedAsync(thenLook, lastWindowHandle, beforeUi, config, ct)
                        : default;
                    return Finish(false, _guard.IsHumanInterrupted, _guard.IsEmergencyStopped, false, false, batchClock.ElapsedMilliseconds, stepOutcome.Detail ?? "Step failed.", outcomes, stoppedLook.Appeared, stoppedLook.Screenshot);
                }

                // What follows was planned for the screen this click was meant to bring up.
                if (i + 1 < request.Steps.Count && (stepOutcome.Status == "still_starting" || (stepOutcome.Verified == false && IsClick(step.Kind) && GoesWhereverThingsAre(request.Steps[i + 1]))))
                {
                    var stopped = $"{stepOutcome.Detail} The steps after it were not done.";
                    var stoppedLook = !isRoutine && effectiveMode != SafetyMode.DryRun
                        ? await LookWhereItStoppedAsync(thenLook, lastWindowHandle, beforeUi, config, ct)
                        : default;
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, stopped, outcomes, stoppedLook.Appeared, stoppedLook.Screenshot);
                }

                executedStepsForRecorder.Add(Recordable(step, target));
                if (ChangesWindow(step.Kind) || openBefore is not null)
                    expectedWindow = nint.Zero;
            }

            string? appeared = null;
            ScreenshotResult? screenshot = null;
            if (!isRoutine && effectiveMode != SafetyMode.DryRun && !CheckInterrupted())
            {
                if (thenLook != ThenLookMode.None)
                {
                    // What was done last can still be on its way to the screen. A look that comes too early costs one more turn, and that takes ten times as long.
                    if (outcomes.LastOrDefault() is { Executed: true } latest && GoesOnAfterwards(request.Steps[^1]))
                    {
                        await ScreenWait.UntilRestsAsync(SettleMs, MovesAtMostMs, hasChanged: latest.Verified == true || latest.Kind == ActionKind.Scroll || HasShown(latest), CheckInterrupted, ct, ahead!.Saw);
                        // What it opens has had its time by now. Only a page can take longer.
                        hadWaitAfterOpen |= lastOpeningStep?.Kind != ActionKind.OpenUrl;
                    }
                    (appeared, screenshot) = await CaptureThenLookAsync(thenLook, lastWindowHandle, beforeUi, lastOpeningStep, hadWaitAfterOpen, config, ct, ahead);
                }
                else if (beforeUi is not null && lastOpeningStep is { Kind: ActionKind.OpenUrl })
                {
                    appeared = await CaptureAfterOpenUrlAsync(beforeUi, hadWaitAfterOpen, config, ct);
                }
                else if (beforeUi is not null && lastOpeningStep is not null)
                {
                    // Keep the step's own outcome as it was; only report newly-appeared controls alongside it.
                    appeared = await WhatAppearedAsync(beforeUi, lastOpeningStep, lastOpeningOutcome, hadWaitAfterOpen, config, ct);
                }
            }

            var ms = batchClock.ElapsedMilliseconds;
            var unseen = outcomes.LastOrDefault(o => o.Verified == false);
            var doneLabel = activeMode == SafetyMode.DryRun ? AssistantPrompt.OnlyTells
                : effectiveMode == SafetyMode.DryRun ? "Nothing was done: this only looked at what would be."
                : unseen is not null ? $"{unseen.Detail} ({ms} ms)"
                : request.IntentSummary is not null ? $"✓ {request.IntentSummary} ({ms} ms)"
                : $"✓ Done ({ms} ms)";
            if (SecureScreen.IsShown) doneLabel += $". {AssistantPrompt.ShutOut}";

            return Finish(true, false, false, false, false, ms, doneLabel, outcomes, appeared, screenshot);
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or TimeoutException)
        {
            // The program closed or redrew itself halfway. What had been done by then is in the outcomes.
            var gone = $"Stopped: the window went away or stopped answering ({ex.Message.Trim()}).";
            if (outcomes.Count == i && i < request.Steps.Count) outcomes.Add(Refusal(i, request.Steps[i], "window_gone", gone));
            return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, gone, outcomes);
        }
        catch (OperationCanceledException)
        {
            return Halted() ?? Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, "Stopped.", outcomes);
        }
        finally
        {
            IsOnScreen = false;
            // What a job in the background has fetched is no more theirs than anything else. Where they went while it worked is not its business.
            if (NativeMethods.GetForegroundWindow().ToInt64() is var isInFront && (!_isForWork || isInFront != wasInFront)) _leftInFront = isInFront;
            if (!_isForWork) _seenTimes = _guard.Placed.Times;
            // Also when it did not come all the way: what was done was done, and the rest comes in the next round.
            if (executedStepsForRecorder.Count > 0) _macros.RecordSuccessfulSteps(executedStepsForRecorder);
            _guard.EndAgentActionWindow();
            StandBack?.Invoke();
            GlobalInputGuard.ReleaseAllModifierKeys();
        }

        // Nothing gets through while Windows shows a screen of its own, and a question of Windfall's would lie where nobody can see it.
        ActionBatchResult? ShutOut(ActionStep step)
        {
            if (effectiveMode == SafetyMode.DryRun || step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange || !SecureScreen.IsShown) return null;
            outcomes.Add(InputBlocked(i, step.Kind));
            return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, AssistantPrompt.ShutOut, outcomes);
        }

        ActionBatchResult? Halted() =>
            _guard.IsEmergencyStopped ? Finish(false, false, true, false, false, batchClock.ElapsedMilliseconds, "Halted by emergency stop (Esc x2).", outcomes)
            : _guard.IsHumanInterrupted ? Finish(false, true, false, false, false, batchClock.ElapsedMilliseconds, "Paused — Human Wins.", outcomes)
            : ct.IsCancellationRequested ? Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, "Stopped: the user has taken back what they asked for.", outcomes)
            : null;
    }

    /// <summary>Waits until the program a step belongs to is in front, and brings it there if it is open somewhere else.</summary>
    /// <param name="mayBeStarting">True when the step before may have started it.</param>
    /// <returns>Null when it is in front, otherwise why nothing may be done.</returns>
    private async Task<string?> ComeToAsync(string program, bool mayBeStarting, int patienceMs, WindfallConfig config, CancellationToken ct)
    {
        var waited = Stopwatch.StartNew();
        var fetched = false;
        while (true)
        {
            if (ct.IsCancellationRequested || CheckInterrupted()) return "Stopped.";
            if (SecureScreen.IsShown) return AssistantPrompt.ShutOut;
            if (WindowEnumerator.GetForegroundWindowInfo(config) is { IsPrivacyExcluded: false } front && front.ProcessName.Equals(program, StringComparison.OrdinalIgnoreCase) && Answers(front)) return null;
            // One that was just started comes by itself. After a moment it is looked for among the others.
            if (!fetched && (!mayBeStarting || waited.ElapsedMilliseconds >= Math.Min(700, patienceMs)))
            {
                fetched = true;
                if (!IsRunning(program)) return $"Nothing done: {program} is not open, and that is where this step belongs.";
                if (WindowEnumerator.OfProgram(WindowEnumerator.ListVisibleWindows(config), w => !w.IsPrivacyExcluded && w.ProcessName.Equals(program, StringComparison.OrdinalIgnoreCase)) is { } there &&
                    WindowEnumerator.FocusWindow(new nint(there.Handle)) && await WaitUntilForegroundAsync(new nint(there.Handle), 500, ct) && Answers(there)) return null;
            }
            if (waited.ElapsedMilliseconds >= patienceMs) return $"Nothing done: {program} is not in front and answering, and that is where this step belongs.";
            await Task.Delay(120, ct);
        }

        static bool Answers(WindowInfo window) => !WindowEnumerator.IsStuckOrSilent(new nint(window.Handle));
    }

    private static bool IsRunning(string program)
    {
        var processes = Process.GetProcessesByName(program);
        foreach (var process in processes) process.Dispose();
        return processes.Length > 0;
    }

    private static bool IsClick(ActionKind kind) => kind is
        ActionKind.ClickId or ActionKind.InvokeOrClickId or ActionKind.ClickSemantic or ActionKind.DoubleClickId or ActionKind.RightClickId or
        ActionKind.ClickXy or ActionKind.DoubleClickXy or ActionKind.RightClickXy;

    /// <summary>True for a step that names no control of its own: keys and text go to the cursor, and coordinates to whatever is there.</summary>
    private static bool GoesWhereverThingsAre(ActionStep step) =>
        step.ElementId is null && string.IsNullOrWhiteSpace(step.TargetName) &&
        (RiskPolicyEngine.UsesKeyboard(step) || (step.X is not null && step.Kind is not (ActionKind.HoverXy or ActionKind.Scroll)));

    private async Task<bool> AskUserAsync(ActionStep step, RiskDecision decision, Question question, CancellationToken ct)
    {
        _guard.EndAgentActionWindow();
        StandBack?.Invoke();
        StateChangedHandler?.Invoke(AgentVisualState.AwaitingConfirmation, decision.Reason);
        if (ConfirmationHandler is null)
            return false;

        _awaitingApproval = true;
        try { return await ConfirmationHandler(step, decision, question, ct); }
        finally { _awaitingApproval = false; }
    }

    /// <param name="Element">The control the step acts on; null when it goes to whatever has the keyboard, or to no control at all.</param>
    /// <param name="Refusal">Why nothing may be done, in words for the user. Null when the target is clear.</param>
    private sealed record Target(
        UiElementNode? Element,
        WindowInfo? Window,
        ActionContext Context,
        string Status = "ok",
        string? Refusal = null)
    {
        public static Target Refuse(string status, string why, UiElementNode? element = null, WindowInfo? window = null) =>
            new(element, window, new ActionContext(), status, why);
    }

    /// <summary>Bounded wait budget for a live step that waits mid-batch for a named control to appear.</summary>
    internal static int StepControlWaitMs(ActionStep step, SafetyMode effectiveMode)
    {
        if (effectiveMode == SafetyMode.DryRun || (step.WaitMs ?? (step.IfThere ? MayComeWithinMs : 0)) is not (> 0 and var asked))
            return 0;
        if (!TakesElement(step.Kind) || step.ElementId is not null || string.IsNullOrWhiteSpace(step.TargetName))
            return 0;
        return Math.Clamp(asked, 0, MaxControlWaitMs);
    }

    private (bool InView, int Many) ScrolledTo(ActionStep step, WindowInfo? window, WindfallConfig config, bool exactly)
    {
        if (window is null || step.ElementId is not null || !TakesElement(step.Kind) || step.TargetName is not { Length: > 0 } name) return (false, 0);
        // In a window that is not to be touched nothing is scrolled either.
        if (window.IsPrivacyExcluded || (window.IsElevated && !IsCurrentProcessElevated()) || IsOwnWindow?.Invoke(window) == true) return (false, 0);
        var (at, many) = _inspector.BringIntoView(new nint(window.Handle), name, step.ControlType, config, exactly);
        return (at is not null, many);
    }

    /// <param name="exactly">For a step nobody has looked at since it was saved: the control has to be called just that, and "Send feedback" is not "Send".</param>
    /// <param name="forceRefresh">True on subsequent poll ticks while waiting mid-batch so UIA is read fresh once instead of re-checking a stale snapshot.</param>
    /// <param name="isExpected">It is still on its way, and is looked for again soon.</param>
    private Target ResolveTarget(ActionStep step, WindfallConfig config, bool exactly = false, bool forceRefresh = false, bool isExpected = false, OtherKind other = OtherKind.No)
    {
        var target = FindTarget(step, config, exactly, forceRefresh, isExpected, other);
        if (target is not { Refusal: null, Window: { } window } || !(IsClick(step.Kind) || RiskPolicyEngine.UsesKeyboard(step)) || RunBox.Read(new nint(window.Handle)) is not { } box) return target;
        // Said before the user is asked: a command that can not start is nothing to say yes to.
        var length = step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType ? step.EffectiveText.Trim().Length : 0;
        return length > 0 && RunBox.Room(new nint(window.Handle)) is { } room && length > room
            ? Target.Refuse("cut_short", $"Nothing typed: the Run box starts commands of up to {room} characters, and this has {length}. Put it in a file and start that, or do it somewhere else.", target.Element, window)
            : target with { Context = target.Context with { RunBox = box } };
    }

    /// <summary>
    /// Whoever asks may have taken a line in a menu for a button, or a button for a link. In a menu that is open, what is called just that is what was meant. Anywhere else it is so
    /// only once nothing more is coming.
    /// </summary>
    private enum OtherKind { No, InMenu, Anywhere }

    private Target FindTarget(ActionStep step, WindfallConfig config, bool exactly, bool forceRefresh, bool isExpected, OtherKind other)
    {
        if (TakesElement(step.Kind) && step.ElementId is int id)
            return ResolveNumber(step, id, config);

        if (TakesElement(step.Kind) && !string.IsNullOrWhiteSpace(step.TargetName))
            return ResolveName(step.TargetName, step.ControlType, step.WindowHandle, config, exactly, forceRefresh, isExpected, other);

        if (step.Kind is ActionKind.ClickId or ActionKind.InvokeOrClickId or ActionKind.ClickSemantic or ActionKind.DoubleClickId or ActionKind.RightClickId or ActionKind.HoverId)
            return Target.Refuse("invalid_args", "Nothing done: the step does not say which control to use. Give its number or its name.");

        if (step.Kind == ActionKind.DrawPath)
        {
            if (step.Points is not { Count: >= 2 and <= 64 } pts)
                return Target.Refuse("invalid_args", "DrawPath requires between 2 and 64 points.");

            var firstUnder = LiveElementReader.FromPoint(pts[0].X, pts[0].Y);
            var firstTop = firstUnder?.TopWindow ?? LiveElementReader.RootWindowAt(pts[0].X, pts[0].Y);
            var from = WindowEnumerator.GetWindowInfo(firstTop, config) ?? WindowEnumerator.GetForegroundWindowInfo(config);
            var cache = new Dictionary<nint, WindowInfo?>();
            var refusal = CheckPathSafety(
                pts,
                (px, py) =>
                {
                    var h = LiveElementReader.RootWindowAt(px, py);
                    if (h == nint.Zero) return null;
                    if (!cache.TryGetValue(h, out var cached))
                        cache[h] = cached = WindowEnumerator.GetWindowInfo(h, config);
                    return cached;
                },
                IsOwnWindow,
                blockElevated: !IsCurrentProcessElevated());
            if (refusal is not null)
                return Target.Refuse("hard_blocked", refusal, firstUnder?.Node, from);

            var lastUnder = LiveElementReader.FromPoint(pts[^1].X, pts[^1].Y);
            if (lastUnder is not null && RiskPolicyEngine.IsPasswordTarget(lastUnder.Node))
                return Target.Refuse("hard_blocked", $"Hard-blocked: '{lastUnder.Node.Name}' is a password or secret field.", lastUnder.Node, from);

            return new Target(firstUnder?.Node, from, new ActionContext(DropTarget: lastUnder?.Node));
        }

        if (step.X is int x && step.Y is int y && step.Kind is not (ActionKind.Scroll or ActionKind.KeyCombo))
        {
            var under = LiveElementReader.FromPoint(x, y);
            if (under is null && RiskPolicyEngine.UsesKeyboard(step))
                return Target.Refuse("element_not_found", $"Nothing typed: the program does not say what is at ({x},{y}). Click there first, then type without coordinates.");

            // A program can tell about what lies behind its own question. Whoever saw the place in a picture has said what is there, and when there is a control that is called
            // just that, it is the one that is meant. The other is still judged too.
            AlsoThere? behind = null;
            if (under is { Node.IsPassword: false } told && IsClick(step.Kind) && step.TargetName is { Length: > 0 } seen && !LocalIntentRouter.NamesAgree(seen, told.Node) &&
                WindowEnumerator.GetWindowInfo(told.TopWindow, config) is { IsPrivacyExcluded: false } its && IsOwnWindow?.Invoke(its) != true &&
                LiveElementReader.CalledAt(told.TopWindow, seen, x, y) is { } meant)
            {
                var next = WithQuestion(new ActionContext(), told.Node, told.Handle, told.TopWindow);
                (behind, under) = (new AlsoThere(told.Node, next.NearbyText, next.NearbyUnknown), meant);
            }

            var top = under?.TopWindow ?? LiveElementReader.RootWindowAt(x, y);
            var from = WindowEnumerator.GetWindowInfo(top, config) ?? WindowEnumerator.GetForegroundWindowInfo(config);
            if (from is null && RiskPolicyEngine.UsesKeyboard(step)) return Target.Refuse("window_unknown", NoWindow);
            // What the window as a whole is called says nothing about the place that is pressed in it. Then whoever sees it in the picture has to say what it is, and that is judged.
            if (IsClick(step.Kind) && !SaysWhatIsThere(under?.Node, from))
                // A window that is not to be touched at all is turned down for that further on.
                return string.IsNullOrWhiteSpace(step.TargetName) && from is not ({ IsPrivacyExcluded: true } or { IsElevated: true }) && (from is null || IsOwnWindow?.Invoke(from) != true)
                    ? Target.Refuse("name_needed", $"Nothing clicked: the program does not say what is at ({x},{y}). Look at a picture (desktop_screenshot) and send the step again with targetName set to what it shows there: the words on the button, or what it is, such as \"empty area\".", window: from)
                    : new Target(null, from, OldControls.WordsIn(top) is { } kept ? new ActionContext(NearbyText: kept) : new ActionContext(NearbyUnknown: true));
            if (step.Kind != ActionKind.Drag || step.ToX is not int dx || step.ToY is not int dy)
            {
                // An "OK" that is only drawn answers a question too.
                var node = under?.Node is { } drawn && !LiveElementReader.IsPressable(drawn.ControlType) && RiskLexicon.IsPlainYes(step.TargetName ?? "") ? drawn with { Name = step.TargetName! } : under?.Node;
                return new Target(under?.Node, from, WithQuestion(new ActionContext(AlsoThere: behind), node, under?.Handle, top));
            }

            // Where something is dropped is held to the same rules as where it was taken.
            var over = LiveElementReader.FromPoint(dx, dy);
            var into = WindowEnumerator.GetWindowInfo(over?.TopWindow ?? LiveElementReader.RootWindowAt(dx, dy), config);
            if (into is { IsPrivacyExcluded: true } || (into is not null && IsOwnWindow?.Invoke(into) == true))
                return Target.Refuse("hard_blocked", $"Nothing moved: '{into.Title}' is a window Windfall keeps its hands off.", under?.Node, from);
            return new Target(under?.Node, from, new ActionContext(DropTarget: over?.Node));
        }

        // The wheel turns what lies there, whatever is in front.
        if (step is { Kind: ActionKind.Scroll, X: int wheelX, Y: int wheelY, WindowHandle: not > 0 } && WindowEnumerator.GetWindowInfo(LiveElementReader.RootWindowAt(wheelX, wheelY), config) is { } lies)
            return lies.IsPrivacyExcluded || IsOwnWindow?.Invoke(lies) == true
                ? Target.Refuse("hard_blocked", $"Nothing scrolled: '{lies.Title}' is a window Windfall keeps its hands off.", window: lies)
                : new Target(null, lies, new ActionContext());
        if (step is { Kind: ActionKind.Scroll, WindowHandle: > 0 and var asked })
            return WindowEnumerator.GetWindowInfo(new nint(asked), config) is { } which ? new Target(null, which, new ActionContext()) : Target.Refuse("window_unknown", $"Nothing scrolled: there is no window with the handle {asked}.");

        var fg = WindowEnumerator.GetForegroundWindowInfo(config);
        if (!RiskPolicyEngine.UsesKeyboard(step))
            return new Target(null, fg, new ActionContext());

        // A new window has the keyboard some hundredths of a second before Windows shows it, and nothing can be told about it in that time. Whether it is a terminal, a chat or
        // a private window decides what may be typed, so nothing is typed until that is known.
        fg ??= WaitForFront(() => WindowEnumerator.GetForegroundWindowInfo(config), 1500, CheckInterrupted);
        if (fg is null && !(step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.IsForWindows(step.Keys)))
            return Target.Refuse("window_unknown", NoWindow);

        // On the desktop, letters pick an icon and Enter opens it. What has been opened there may be on its way.
        if (step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType && IsNowhereToWrite() && WaitForFront(() => IsNowhereToWrite() ? null : WindowEnumerator.GetForegroundWindowInfo(config), 3000, CheckInterrupted) is var inFront)
        {
            if (inFront is null) return Target.Refuse("wrong_window", "Nothing typed: only the desktop is in front, and there is nothing to write in. Open or focus a window first.", window: fg);
            fg = inFront;
        }

        // It can also take a moment before it says where the cursor is.
        var looking = Stopwatch.StartNew();
        var focused = LiveElementReader.Focused();
        // One that has just got stuck says nothing at all, and that is no reason to ask the user whether it could be a password. It is asked once more when it is back.
        var isSilent = fg is { IsPrivacyExcluded: false } && !(step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.IsForWindows(step.Keys));
        while (focused is null && !CheckInterrupted() && (looking.ElapsedMilliseconds < 300 || (isSilent && looking.ElapsedMilliseconds < StuckPatienceMs)))
        {
            isSilent = isSilent && WindowEnumerator.IsStuckOrSilent(new nint(fg!.Handle));
            Thread.Sleep(80);
            focused = LiveElementReader.Focused();
        }
        if (focused is null && isSilent) return Target.Refuse("not_answering", NotAnswering(new nint(fg!.Handle), config), window: fg);
        // In a message from an older program a letter alone presses the button it stands for: the n in a sentence says No.
        if (step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType && step.EffectiveText.Trim().Length > 1 && focused is { Node: { ControlType: "Button" } button } &&
            fg is not { IsPrivacyExcluded: true } && Islands.IsDialog(focused.TopWindow) && !RunBox.Is(focused.TopWindow))
            return Target.Refuse("not_a_text_field", $"Nothing typed: the cursor is on the button '{Label(button)}' in a message, where letters can press buttons. Answer it, or click the field that is meant.", button, fg);
        // A field of the older kind, such as a file being given a new name, is known to Windows also when its program has no time to answer.
        var known = focused?.Node ?? OldControls.FieldInUse(new nint(fg?.Handle ?? 0));
        var context = new ActionContext(known, FocusUnknown: known is null);
        if (step.Kind == ActionKind.KeyCombo &&
            focused is not null &&
            fg is not { IsPrivacyExcluded: true } &&
            !RiskPolicyEngine.IsPasswordTarget(focused.Node) &&
            !RiskPolicyEngine.IsTextField(focused.Node))
        {
            var keyNorm = RiskPolicyEngine.NormalizeKeyCombo(step.Keys ?? string.Empty);
            if (keyNorm == "delete" || (keyNorm == "ctrl+d" && fg?.ProcessName.Equals("explorer", StringComparison.OrdinalIgnoreCase) == true))
            {
                var (selectedNames, selectedCount) = LiveElementReader.SelectedItems(focused.Handle);
                if (selectedCount > 0)
                    context = context with { SelectedNames = selectedNames, SelectedCount = selectedCount };
            }
        }
        return new Target(null, fg, WithQuestion(context, focused?.Node, focused?.Handle, focused?.TopWindow ?? nint.Zero));
    }

    /// <summary>The desktop or the taskbar has the keyboard, and no icon there is being given a name.</summary>
    private static bool IsNowhereToWrite() => Islands.IsOfTheDesktop(NativeMethods.GetForegroundWindow()) && !RiskPolicyEngine.IsTextField(LiveElementReader.Focused(250)?.Node);

    // The window that last came because something was started, and when.
    private (long Window, long At) _started;

    /// <summary>
    /// The window they went to themselves. There they mean the place where the cursor is. What stands in one that Windfall has fetched was left open, or has come back by itself with its
    /// program, often with some of it marked, and whoever asks for something new does not mean there. It becomes theirs when they type or click in it.
    /// </summary>
    private long _theirs;
    private long _seenTimes = -1;

    // What was in front when Windfall had done the last thing.
    private long _leftInFront;

    // A job in the background is never about the place where their cursor is.
    private bool _isForWork;

    // Where Windfall has put the cursor, or marked something, since then.
    private long _placedIn;

    // What Windfall has written and left in a document of its own, for each window. Where the program does not say what stands there, the name of the document.
    private readonly Dictionary<long, string> _own = [];

    private void SeeWhereTheyAre()
    {
        if (_isForWork) return;
        var (times, where) = _guard.Placed;
        var front = NativeMethods.GetForegroundWindow();
        // The Start menu, the taskbar or a locked screen is only on the way to somewhere.
        if (front == nint.Zero || Islands.IsOfTheDesktop(front) || WindowEnumerator.IsPanel(front)) return;
        var left = new nint(_leftInFront);
        if (_seenTimes < 0 || (times != _seenTimes && WentThere(front, where, left, NativeMethods.IsWindowVisible(left) && !NativeMethods.IsIconic(left))))
            (_theirs, _placedIn) = (front.ToInt64(), 0);
        _seenTimes = times;
    }

    /// <summary>
    /// Whether they went to the window in front themselves, when they last typed or clicked in another. The one that comes forward because they closed what Windfall had left in front is only what lay behind it.
    /// </summary>
    internal static bool WentThere(nint front, nint where, nint left, bool isLeftStillShown) => front == where || (front != left && (where != left || isLeftStillShown));

    private void NoteWhatIsWritten(ActionStep step, Target target, ActionStepOutcome done, long before)
    {
        // To ask for a program that is in front already is to ask for something of its own there.
        if (!_isForWork && step.Kind is (ActionKind.OpenOrFocusApp or ActionKind.LaunchApp) && done.Executed && before == _theirs && NativeMethods.GetForegroundWindow().ToInt64() == before) _theirs = 0;
        if (target.Window is not { } window) return;
        if (!_isForWork && done.Executed && (step.Kind == ActionKind.KeyCombo ? RiskPolicyEngine.PlacesCursor(step.Keys)
            : step.Kind == ActionKind.Drag || (IsClick(step.Kind) && step.Kind is not (ActionKind.RightClickId or ActionKind.RightClickXy) && target.Element is { } pressed && RiskPolicyEngine.HoldsWholeTexts(window, pressed)))) _placedIn = window.Handle;
        // What was marked to be copied is not marked to be written over. "Copy all" marks everything.
        if (_placedIn == window.Handle && step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.NormalizeKeyCombo(step.Keys ?? "") == "ctrl+c") _placedIn = 0;

        // What has been added to a text of theirs is still theirs.
        var isWritten = step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType || (step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.ChangesText(step.Keys));
        if (!isWritten || step.InTheirText || IsTheirs(window.Handle) || !(done.Executed || done.Status is "text_differs" or "cut_short")) return;
        var field = target.Element is { Id: > 0 } its && _registry.GetHandle(its.Id) is { } handle ? new LiveElement(its, handle, new nint(window.Handle)) : LiveElementReader.Focused(250);
        if (field is not null && field.TopWindow.ToInt64() == window.Handle && RiskPolicyEngine.HoldsWholeTexts(window, field.Node)) ItIsOurs(window.Handle, Text(field));
    }

    private bool IsTheirs(long window) => window == _theirs && !_isForWork;

    private void ItIsOurs(long window, string? text)
    {
        if (_own.Count >= 12 && !_own.ContainsKey(window)) _own.Clear();
        _own[window] = text ?? WindowEnumerator.GetWindowTitle(new nint(window));
    }

    // All of it, without what differs between one way of reading and another. One that is too long to be read whole is known by its beginning and by nothing else, which is not enough.
    private static string? Text(LiveElement field) => LiveElementReader.ReadText(field.Handle, OwnLimit, out var cut) is { } text ? (cut ? "\0" : Squeeze(text)) : null;

    private const int OwnLimit = 20000;

    /// <summary>What to say of a text of theirs that would be written in, or null when there is none.</summary>
    private string? HoldsTheirs(WindowInfo? window, LiveElement field)
    {
        if (window is null || IsTheirs(window.Handle) || !RiskPolicyEngine.HoldsWholeTexts(window, field.Node)) return null;
        // What can only be read is not written in.
        if (field.Node.ControlType is "Edit" or "Document" && !AcceptsText(field)) return null;
        var text = LiveElementReader.ReadText(field.Handle, OwnLimit, out var cut);
        if (text is null ? !RiskPolicyEngine.IsTextEditor(window) : string.IsNullOrWhiteSpace(text)) return null;
        if (!cut && _own.TryGetValue(window.Handle, out var own) && own == (text is null ? WindowEnumerator.GetWindowTitle(new nint(window.Handle)) : Squeeze(text))) return null;
        return text is null ? "may hold a text of theirs, and does not say" : $"already holds a text of theirs, {(cut ? "more than " : "")}{text.Trim().Length} characters";
    }

    /// <summary>
    /// Where the cursor is. A program that has just come up has the keyboard before any of its fields has it, and what is written in that time ends up in what it brings back:
    /// Notepad shows an unsaved note again up to a second after its window, with some of it marked.
    /// </summary>
    private async Task<LiveElement?> CursorAsync(WindowInfo? window, CancellationToken ct)
    {
        var field = LiveElementReader.Focused();
        if (window is null || IsTheirs(window.Handle) || !IsNoField(field) || _askedIn == window.Handle || RiskPolicyEngine.IsBrowser(window.ProcessName) || RiskPolicyEngine.IsTerminal(window, field?.Node)) return field;
        await WaitForAsync(() => !IsNoField(field = LiveElementReader.Focused(250)), window.Handle == _started.Window && Environment.TickCount64 - _started.At < 10_000 ? 3000 : 400, ct);
        // A game or a drawing program never says more than that, and is not asked again.
        if (IsNoField(field)) _askedIn = window.Handle;
        return field;
    }

    private long _askedIn;

    private static bool IsNoField(LiveElement? field) => field is null or { Node.ControlType: "Window" } or { TopWindow: 0 } || field.TopWindow == NativeMethods.GetDesktopWindow() || Islands.IsOfTheDesktop(field.TopWindow);

    /// <summary>What happens to be marked in a text of theirs would be gone, so what comes there comes at the end. Where Windfall has put the cursor itself, that is the place.</summary>
    /// <returns>False when Windows did not take the key.</returns>
    private async Task<bool> SpareMarkedAsync(WindowInfo window, LiveElement field, CancellationToken ct)
    {
        if (_placedIn == window.Handle || (LiveElementReader.ReadText(field.Handle, 16, out _) is not null && !LiveElementReader.HasMarked(field.Handle))) return true;
        if (!SendKeyCombo("ctrl+end")) return false;
        await Task.Delay(22, ct);
        return true;
    }

    private static ActionStepOutcome LeftAlone(int index, ActionStep step, WindowInfo window, string holds, ScreenRect? at) => new(index, step.Kind, false, false, false, "holds_their_text",
        $"Nothing written: '{window.Title}' {holds}. For something new, open a new tab or document there first, mostly with Ctrl+N, and write in that. " +
        "Only to add to or change this very text because they asked for it, or in a new one you have just made, send the step again with inTheirText: true.", at);

    private static bool IsBlankDocument(WindowInfo window, LiveElement? field) =>
        field is not null && RiskPolicyEngine.HoldsWholeTexts(window, field.Node) && LiveElementReader.ReadText(field.Handle, 256, out _) is { } text && string.IsNullOrWhiteSpace(text);

    /// <summary>
    /// A new tab or document takes a moment. What is written before it is there ends up in the old one. An editor that does not say what stands in it changes its title.
    /// </summary>
    private async Task<bool> NewDocumentAsync(WindowInfo window, CancellationToken ct)
    {
        var isUnread = false;
        var isAsked = false;
        var came = await WaitForAsync(() =>
        {
            // Whether to keep the old one is a question to them, and no new document.
            if (NativeMethods.GetForegroundWindow() is var front && front.ToInt64() != window.Handle) return front != nint.Zero && ((isAsked = Islands.IsDialog(front) || WindowEnumerator.QuestionOver(new nint(window.Handle)) == front) || true);
            var field = LiveElementReader.Focused(250);
            isUnread = field is not null && RiskPolicyEngine.HoldsWholeTexts(window, field.Node) && LiveElementReader.ReadText(field.Handle, 16, out _) is null && WindowEnumerator.GetWindowTitle(front) != window.Title;
            return isUnread || IsBlankDocument(window, field);
        }, 2000, ct) && !isAsked;
        if (isUnread) ItIsOurs(window.Handle, null);
        // They wanted something new, and it is still the old one that lies there.
        if (!came && !_isForWork && _theirs == window.Handle) _theirs = 0;
        return came;
    }

    private const string NoWindow = "Nothing typed: no window is in front, so nobody can tell where it would end up. Open or focus a window first.";

    internal static WindowInfo? WaitForFront(Func<WindowInfo?> read, int timeoutMs, Func<bool>? stop = null)
    {
        var waiting = Stopwatch.StartNew();
        while (true)
        {
            if (read() is { } window) return window;
            if (waiting.ElapsedMilliseconds >= timeoutMs || stop?.Invoke() == true) return null;
            Thread.Sleep(15);
        }
    }

    /// <summary>False for the window itself, and for a frame, a page or a drawing that has no name or fills the window: whatever that is called, it is not what is pressed.</summary>
    internal static bool SaysWhatIsThere(UiElementNode? node, WindowInfo? window) => node switch
    {
        null or { ControlType: "Window" } => false,
        { ControlType: "Pane" or "Group" or "Custom" or "Document" or "Image" } => node.Name.Length > 0 && node.Name != window?.Title &&
            (window is null || (long)node.Bounds.Width * node.Bounds.Height * 2 < (long)window.Bounds.Width * window.Bounds.Height),
        _ => true
    };

    private Target ResolveNumber(ActionStep step, int id, WindfallConfig config)
    {
        var found = _registry.Check(id);
        if (found.State == ElementState.Unknown)
        {
            return string.IsNullOrWhiteSpace(step.TargetName)
                ? Target.Refuse("element_not_found", $"Nothing done: [{id}] is not a number Windfall has given out. Read the window again and use the number shown there.")
                : ResolveName(step.TargetName, step.ControlType, step.WindowHandle, config);
        }

        var shown = found.Shown!;
        if (!string.IsNullOrWhiteSpace(step.TargetName) && !LocalIntentRouter.NamesAgree(step.TargetName, shown))
        {
            return Target.Refuse("name_mismatch",
                $"Nothing done: [{id}] is '{shown.Name}', not '{step.TargetName}'. Read the window again and use the number next to the right name.", shown, found.Window);
        }

        if (found.State == ElementState.Present)
            return OnElement(id, found.Now!, found.Window, config);

        // The window has been redrawn. If exactly one control is called the same, that is the one that was meant.
        if (shown.Name.Length > 0 && found.Window is not null &&
            _inspector.InspectWindow(found.Window.Handle, config) is var fresh && SameTitle(fresh.TargetWindow.Title, found.Window.Title))
        {
            var same = fresh.Elements.Where(e => e.Name == shown.Name && e.ControlType == shown.ControlType && e.AutomationId == shown.AutomationId).ToArray();
            if (same.Length == 1 && _registry.Check(same[0].Id) is { State: ElementState.Present } now)
                return OnElement(same[0].Id, now.Now!, now.Window, config);
        }

        return Target.Refuse("element_gone",
            found.State == ElementState.Changed && found.Now is { Name.Length: > 0 } other
                ? $"Nothing done: '{Label(shown)}' is no longer there; '{other.Name}' is in its place."
                : $"Nothing done: '{Label(shown)}' is no longer on the screen.",
            shown, found.Window);
    }

    private Target ResolveName(string name, string? controlType, long? windowHandle, WindfallConfig config, bool exactly = false, bool forceRefresh = false, bool isExpected = false, OtherKind other = OtherKind.No)
    {
        var snapshot = _registry.LatestSnapshot;
        var wanted = windowHandle is > 0 ? windowHandle.Value : NativeMethods.GetForegroundWindow().ToInt64();
        if (windowHandle is not > 0)
        {
            // In between two windows there is none for a moment. All of the desktop would be read then, which takes a second and tells of nothing that was meant.
            for (var began = Environment.TickCount64; wanted == 0 && !isExpected && Environment.TickCount64 - began < NoneInFrontMs && !CheckInterrupted(); wanted = NativeMethods.GetForegroundWindow().ToInt64()) Thread.Sleep(40);
            if (wanted == 0 && snapshot is not null && NativeMethods.IsWindowVisible(new nint(snapshot.TargetWindow.Handle)))
                wanted = snapshot.TargetWindow.Handle;
            else if (wanted != 0 && WindowEnumerator.GetWindowInfo(new nint(wanted), config) is { } front && IsOwnWindow?.Invoke(front) == true)
                wanted = snapshot?.TargetWindow.Handle ?? wanted;
            // Behind a question nothing can be used before it is answered, and while it is on its way the window behind it is too busy to tell about itself.
            if (WindowEnumerator.QuestionOver(new nint(wanted)) is var question && question != nint.Zero && WindowEnumerator.GetWindowInfo(question, config) is { } over && IsOwnWindow?.Invoke(over) != true)
                wanted = question.ToInt64();
            if (wanted == 0) return Target.Refuse("element_not_found", $"Nothing done: no window is in front just now, so there is no control called '{name}' to be found. Look at the screen.");
        }

        // Stop immediately on a Privacy Shield window without polling or leaking its title.
        if (wanted != 0 && WindowEnumerator.GetWindowInfo(new nint(wanted), config) is { IsPrivacyExcluded: true } priv)
            return Target.Refuse("hard_blocked", "Nothing done: this window is protected by Privacy Shield.", window: priv);

        var maxAttempts = forceRefresh ? 1 : 2;
        for (var attempt = 0; attempt < maxAttempts; attempt++)
        {
            if (forceRefresh || attempt > 0 || snapshot is null || snapshot.TargetWindow.Handle != wanted || (!snapshot.IsMenuOpen && Islands.MenusOver(new nint(wanted), snapshot.TargetWindow.ProcessId).Any(Islands.IsMenuWindow)))
            {
                // One of the fields or buttons of a dialog is mostly what is meant, and those are known at once.
                if (InFields(wanted) is { } field) return field;
                // What is not in the menu that is open can still be in the window under it.
                snapshot = _inspector.InspectWindow(wanted, config, maxDepth: 20, maxElements: 220, underMenu: attempt > 0 || forceRefresh, atMostMs: isExpected ? ExpectedMs : null);
            }

            if (snapshot.TargetWindow.IsPrivacyExcluded)
                return Target.Refuse("hard_blocked", "Nothing done: this window is protected by Privacy Shield.", window: snapshot.TargetWindow);

            var found = MatchInSnapshot(name, controlType, snapshot, config, exactly, isFresh: forceRefresh || attempt > 0, other);
            if (found is not null)
                return found;
        }

        // When no specific window was pinned, also check any visible dialog owned by the target window (e.g. modeless or delayed dialog).
        if (windowHandle is not > 0 && wanted != 0)
        {
            foreach (var dlg in ListOwnedDialogs(new nint(wanted)))
            {
                var dlgInfo = WindowEnumerator.GetWindowInfo(new nint(dlg), config);
                if (dlgInfo is null || IsOwnWindow?.Invoke(dlgInfo) == true)
                    continue;
                if (dlgInfo.IsPrivacyExcluded)
                    return Target.Refuse("hard_blocked", "Nothing done: this window is protected by Privacy Shield.", window: dlgInfo);
                if (InFields(dlg) is { } field) return field;

                var dlgSnap = _inspector.InspectWindow(dlg, config, maxDepth: 20, maxElements: 120);
                if (dlgSnap.TargetWindow.IsPrivacyExcluded)
                    return Target.Refuse("hard_blocked", "Nothing done: this window is protected by Privacy Shield.", window: dlgSnap.TargetWindow);

                var found = MatchInSnapshot(name, controlType, dlgSnap, config, exactly, isFresh: true, other);
                if (found is not null)
                    return found;
            }
        }

        return Target.Refuse("element_not_found", snapshot is { RanOutOfTime: true }
            ? $"Nothing done: no control called '{name}' among what '{snapshot.TargetWindow.Title}' has told about so far. It is slow to answer, so it can still be there: try again, or look at a picture."
            : $"Nothing done: no control called '{name}' in '{snapshot?.TargetWindow.Title}'.", window: snapshot?.TargetWindow);

        // Only when it was said to be one of them: what else is called the same is not known then. And nothing in the dialog is meant while a menu is open over it.
        Target? InFields(long dialog)
        {
            if (controlType?.ToLowerInvariant() is not ("edit" or "button" or "combobox") || !Islands.IsDialog(new nint(dialog))) return null;
            NativeMethods.GetWindowThreadProcessId(new nint(dialog), out var pid);
            return Islands.PopupsOf(new nint(dialog), (int)pid).Any(Islands.IsMenuWindow) || _inspector.InspectFields(dialog, config) is not { } fields ? null : MatchInSnapshot(name, controlType, fields, config, exactly: true, isFresh: false);
        }
    }

    // While something is on its way, the window that was there before is busy with it. What it says soon is enough, and then it is asked again.
    private const int ExpectedMs = 500;
    private const int NoneInFrontMs = 600;
    private const int StepControlSettledMs = 2500;

    private Target? MatchInSnapshot(string name, string? controlType, UiTreeSnapshot snapshot, WindfallConfig config, bool exactly, bool isFresh, OtherKind other = OtherKind.No)
    {
        var wantedName = name.Trim();
        var matches = LocalIntentRouter.FindBestMatches(name, snapshot, controlType)
            .Where(m => !exactly || ((LocalIntentRouter.IsCalled(m.Name, wantedName) || m.AutomationId == wantedName) && IsKind(m)))
            .Select(m => _registry.Check(m.Id))
            .Where(c => c.State == ElementState.Present)
            .ToArray();

        bool IsKind(UiElementNode m) => controlType is null || m.ControlType.Equals(controlType, StringComparison.OrdinalIgnoreCase) ||
            // Not a field beside a button of the same name, nor a slider or a box to tick: those are other things.
            ((other == OtherKind.Anywhere || (other == OtherKind.InMenu && m.IsOnTop)) && IsToPress(controlType) && IsToPress(m.ControlType));

        static bool IsToPress(string kind) => kind.ToLowerInvariant() is "button" or "splitbutton" or "menuitem" or "hyperlink";

        if (matches.Length == 1)
        {
            var matched = matches[0];
            var handle = _registry.GetHandle(matched.Now!.Id);
            // An owned child dialog (such as an InPrivate dialog) can appear inside its parent's UIA subtree;
            // always judge the found control against its actual hosting top-level window.
            var hostingHwnd = handle is not null ? LiveElementReader.TopWindowOf(handle) : nint.Zero;
            var hostingWindow = hostingHwnd != nint.Zero ? WindowEnumerator.GetWindowInfo(hostingHwnd, config) : null;
            if (hostingWindow is { IsPrivacyExcluded: true })
                return Target.Refuse("hard_blocked", "Nothing done: this window is protected by Privacy Shield.", window: hostingWindow);

            return OnElement(matched.Now.Id, matched.Now, hostingWindow ?? matched.Window, config);
        }

        if (matches.Length > 1 && isFresh)
        {
            var list = string.Join(", ", matches.Take(6).Select(m => $"[{m.Now!.Id}] {m.Now.ControlType} '{m.Now.Name}' at ({m.Now.Bounds.CenterX},{m.Now.Bounds.CenterY})"));
            return Target.Refuse("ambiguous", $"Nothing done: {matches.Length} controls are called '{name}': {list}. Say which one by its number.", window: matches[0].Window);
        }

        // LocalIntentRouter skips password controls; if the requested name explicitly matches a named password field, hard-block immediately instead of timing out.
        var secret = snapshot.Elements.FirstOrDefault(el =>
            el.IsPassword &&
            !el.Bounds.IsEmpty &&
            ((el.Name.Length > 0 && el.Name.Equals(name.Trim(), StringComparison.OrdinalIgnoreCase)) ||
             (!string.IsNullOrEmpty(el.AutomationId) && el.AutomationId.Equals(name.Trim(), StringComparison.OrdinalIgnoreCase))));
        if (secret is not null)
            return Target.Refuse("hard_blocked", "Nothing done: password and secret fields are protected. Fill it in yourself.", secret, snapshot.TargetWindow);

        return null;
    }

    private Target OnElement(int id, UiElementNode node, WindowInfo? window, WindfallConfig config)
    {
        var handle = _registry.GetHandle(id);
        var current = window is null ? null : WindowEnumerator.GetWindowInfo(new nint(window.Handle), config) ?? window;
        return new Target(node, current, WithQuestion(new ActionContext(), node, handle, new nint(current?.Handle ?? 0)));
    }

    // Only "OK", "Yes" and "Approve" need the question next to them; reading it costs time.
    private static ActionContext WithQuestion(ActionContext context, UiElementNode? node, AutomationElement? handle, nint top)
    {
        if (node is null || handle is null) return context;
        if (!(RiskLexicon.IsPlainYes(node.Name) || RiskLexicon.IsApproval(node.Name)))
            return LiveElementReader.IsPressable(node.ControlType) && RiskLexicon.MatchLabel(node.Name, anywhereWhenLong: true) is { Tier: RiskTier.Destructive } ? context with { Around = LiveElementReader.NearbyText(handle, out _) } : context;
        // A slow program is no reason to ask the user about "OK" in what lies open and plain to read.
        var text = LiveElementReader.NearbyText(handle, out var inTime, () => OldControls.WordsIn(top));
        return context with { NearbyText = text, NearbyUnknown = !inTime };
    }

    /// <summary>Checks, after the user has said yes, that the yes still applies to what is on the screen.</summary>
    private async Task<Target> SameTargetAfterWaitAsync(ActionStep step, Target before, WindfallConfig config, bool exactly, CancellationToken ct)
    {
        if (RiskPolicyEngine.UsesKeyboard(step) && before.Element is null && before.Window is not null)
        {
            var hWnd = new nint(before.Window.Handle);
            if (NativeMethods.GetForegroundWindow() != hWnd)
            {
                WindowEnumerator.FocusWindow(hWnd);
                if (!await WaitUntilForegroundAsync(hWnd, 400, ct))
                    return Target.Refuse("wrong_window", $"Nothing done: '{before.Window.Title}' could not be brought back to the front.");
            }
        }

        // While the question was there the program can have been too busy to say what it said before. A yes is not asked for twice because of that.
        for (var asking = Stopwatch.StartNew(); ; await Task.Delay(150, ct))
        {
            // It can be of another kind than was asked for, and the question was about what it is.
            var now = ResolveTarget(before.Element is { } its && step.ControlType is not null ? step with { ControlType = its.ControlType } : step, config, exactly);
            // What is opened is the same whatever window is in front, and that can be one that was just closing.
            if (now.Refusal is null && (step.Kind is ActionKind.OpenUrl or ActionKind.LaunchApp || IsWhatWasAskedAbout(step, now, before))) return now;
            if (asking.ElapsedMilliseconds >= AskAgainForMs || now.Status == "hard_blocked" || CheckInterrupted())
                return now.Refusal is not null ? now : Target.Refuse("changed_while_waiting", "Nothing done: the window changed while the question was open. Ask again.", before.Element, before.Window);
        }
    }

    private const int AskAgainForMs = 1500;

    private static bool IsWhatWasAskedAbout(ActionStep step, Target now, Target before)
    {
        // It did not say what lies there when the user was asked, so the question gave the name it has in the picture. Now it says that it is called just that.
        var hasOnlyNowSaid = before.Element is null && now.Element is { } told && IsCalledJust(step.TargetName, told.Name);
        return now.Window?.Handle == before.Window?.Handle && SameTitle(now.Window?.Title, before.Window?.Title) &&
            (hasOnlyNowSaid || (now.Element?.Name == before.Element?.Name && now.Element?.ControlType == before.Element?.ControlType)) &&
            now.Context.Focused?.Name == before.Context.Focused?.Name && now.Context.Focused?.ControlType == before.Context.Focused?.ControlType &&
            now.Context.AlsoThere?.Node.Name == before.Context.AlsoThere?.Node.Name && now.Context.AlsoThere?.Node.ControlType == before.Context.AlsoThere?.Node.ControlType &&
            SameTitle(now.Context.AlsoThere?.NearbyText, before.Context.AlsoThere?.NearbyText) &&
            now.Context.DropTarget?.Name == before.Context.DropTarget?.Name &&
            SameTitle(now.Context.NearbyText, before.Context.NearbyText) &&
            now.Context.SelectedCount == before.Context.SelectedCount &&
            (before.Context.SelectedNames ?? []).SequenceEqual(now.Context.SelectedNames ?? [], StringComparer.Ordinal);
    }

    /// <summary>A yes to "Delete" is no yes to "Delete all", and none to a button that does not say what it is.</summary>
    internal static bool IsCalledJust(string? asked, string? told) => Bare(asked) is { Length: > 0 } name && name.Equals(Bare(told), StringComparison.OrdinalIgnoreCase);

    private static string Bare(string? name) => (name ?? string.Empty).Replace("&", string.Empty).Trim().TrimEnd('.', '\u2026').TrimEnd();

    /// <summary>
    /// The same page or document, whatever has been added to its title since: a count of new messages, how far something has come, a clock, a
    /// mark for unsaved changes. Other numbers count: order 10 is not order 99.
    /// </summary>
    internal static bool SameTitle(string? a, string? b) => Essence(a) == Essence(b);

    private static string Essence(string? title) => string.Concat(Counter().Replace(title ?? string.Empty, " ").Where(char.IsLetterOrDigit)).ToLowerInvariant();

    [GeneratedRegex(@"[(\[]\s*\d+\+?\s*[)\]]|\d+(?:[.,]\d+)?\s*%|\d{1,2}:\d{2}(?::\d{2})?")]
    private static partial Regex Counter();

    /// <summary>Waits for a program that is stuck, as somebody at the computer would.</summary>
    /// <returns>Null when it answers, otherwise why nothing was done.</returns>
    private async Task<string?> WaitWhileStuckAsync(ActionStep step, nint expectedWindow, WindfallConfig config, Func<bool> isStopped, CancellationToken ct)
    {
        // Going to another window, and looking at this one, is possible all the time. A step of a routine waits for its program in its own way.
        if ((!IsInputMutation(step.Kind) && step.Kind != ActionKind.SnapWindow) || step.Kind is ActionKind.HoverId or ActionKind.HoverXy || step.Program is not null ||
            (step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.IsForWindows(step.Keys))) return null;

        var wasStuck = false;
        for (var waited = Stopwatch.StartNew(); ; await Task.Delay(200, ct))
        {
            var window = AimedAt();
            var isStuck = WindowEnumerator.IsStuckOrSilent(window);
            // For a moment between the picture and the program itself nothing is in front.
            if (!isStuck && (window != nint.Zero || !wasStuck)) return null;
            // These are not Windfall's to use whether they answer or not, and that is what is told.
            if (!wasStuck && WindowEnumerator.GetWindowInfo(window, config) is var its && (its is null or { IsPrivacyExcluded: true } || (its.IsElevated && !IsCurrentProcessElevated()))) return null;
            wasStuck = true;
            if (waited.ElapsedMilliseconds >= StuckPatienceMs || isStopped())
                return NotAnswering(window, config);
        }

        nint AimedAt() =>
            step.WindowHandle is > 0 and var named ? new nint(named)
            : step is { X: int x, Y: int y } ? LiveElementReader.RootWindowAt(x, y)
            : step.Points is { Count: > 0 } line ? LiveElementReader.RootWindowAt(line[0].X, line[0].Y)
            : step.Kind == ActionKind.SnapWindow && !string.IsNullOrWhiteSpace(step.AppOrTitle) ? FindTargetWindowHandle(null, step.AppOrTitle, config)
            : step.ElementId is int id && _registry.SeenIn(id) is > 0 and var seenIn ? new nint(seenIn)
            : expectedWindow != nint.Zero && RiskPolicyEngine.UsesKeyboard(step) && string.IsNullOrWhiteSpace(step.TargetName) ? expectedWindow
            : NativeMethods.GetForegroundWindow();
    }

    private const int StuckPatienceMs = 10_000;

    private static string NotAnswering(nint window, WindfallConfig config) =>
        $"Nothing done: '{WindowEnumerator.GetTitleToTell(window, config)}' is not answering just now, and has been given {StuckPatienceMs / 1000} seconds. That often passes: wait (WaitMs) and look again. Do not close it unasked, since what is not saved would be lost.";

    /// <returns>Null when the right window is in front, otherwise why nothing may be typed.</returns>
    private static async Task<string?> BringBackAsync(ActionStep step, nint expectedWindow, WindfallConfig config, CancellationToken ct)
    {
        if (!RiskPolicyEngine.UsesKeyboard(step) || step.ElementId is not null || !string.IsNullOrWhiteSpace(step.TargetName) || step.X is not null)
            return null;

        var hWnd = step.WindowHandle is > 0 ? new nint(step.WindowHandle.Value) : expectedWindow;
        if (hWnd == nint.Zero || NativeMethods.GetForegroundWindow() == hWnd)
            return null;

        WindowEnumerator.FocusWindow(hWnd);
        return await WaitUntilForegroundAsync(hWnd, 500, ct)
            ? null
            : $"Nothing typed: the window this was meant for ('{WindowEnumerator.GetTitleToTell(hWnd, config)}') is not in front and could not be brought there.";
    }

    /// <summary>"Page Down" is a key with a space in its name. A sentence sent as a key combination is text; it is judged and typed as text.</summary>
    internal static ActionStep AsTypedText(ActionStep step)
    {
        if (step.Kind != ActionKind.KeyCombo || step.Keys is not { } keys || !keys.Trim().Contains(' ') || keys.Contains('+'))
            return step;
        var asOneKey = keys.Replace(" ", "");
        return ParseVirtualKey(asOneKey) != 0
            ? step with { Keys = asOneKey }
            : step with { Kind = ActionKind.TypeText, Text = keys, Keys = null };
    }

    /// <summary>A program by the name people see, "LibreOffice Calc" or "Paint", as the Start menu knows it. Windows itself starts programs only by the names of their files.</summary>
    /// <param name="all">All of the menu, with what is not offered by name, such as uninstallers.</param>
    /// <param name="isFile">Whether Windows starts something by this one word, such as "calc" or "code".</param>
    internal static ActionStep AsInStartMenu(ActionStep step, IReadOnlyList<KnownApp>? apps, IReadOnlyList<KnownApp>? all = null, Func<string, bool>? isFile = null)
    {
        if (step.Kind is not (ActionKind.LaunchApp or ActionKind.OpenOrFocusApp) || step.AppOrTitle?.Trim() is not { Length: > 1 } name) return step;
        // Asked for by its address, it still is what the menu calls it.
        if ((all ?? apps)?.FirstOrDefault(a => a.Address.Equals(name, StringComparison.OrdinalIgnoreCase)) is { } there) return step with { InStartMenu = there.Name };
        if (name.IndexOfAny([':', '\\', '/', '"']) >= 0) return step;
        if (KnownApp.Find(name, apps) is not { } app) return step;
        var isItsName = name.Contains(' ') || Letters.Fold(name) == Letters.Fold(app.Name);
        // "Blender" is called "Blender 5.3" in the menu. Windows does not know that word, and can take more than a minute to say so.
        if (!isItsName && (!HasWord(app.Name, name) || (isFile ?? ProgramFiles.IsKnown)(name))) return step;
        // Its window, when it is open already, is found by the word that was asked for: the version is seldom in the title.
        return step with { AppOrTitle = app.Address, TargetName = string.IsNullOrWhiteSpace(step.TargetName) ? isItsName ? app.Name : name : step.TargetName, InStartMenu = app.Name };
    }

    private static bool HasWord(string inMenu, string word) => $" {Letters.Fold(Letters.Plain(inMenu))} ".Contains($" {Letters.Fold(Letters.Plain(word))} ", StringComparison.Ordinal);

    /// <summary>"Ctrl+K Ctrl+T" is two shortcuts, one after the other, and "Alt+H B" the way to a button on a ribbon. Each is judged and pressed by itself.</summary>
    internal static IReadOnlyList<ActionStep> OneShortcutAtATime(IReadOnlyList<ActionStep> steps) =>
        steps.Any(s => InTurn(s) is not null) ? [.. steps.SelectMany(s => InTurn(s) is { } keys ? keys.Select(k => s with { Keys = k }) : [s])] : steps;

    private static string[]? InTurn(ActionStep step)
    {
        if (step.Kind != ActionKind.KeyCombo || step.Keys is not { } keys || !keys.Contains('+')) return null;
        var parts = AroundPlus().Replace(keys.Trim(), "+").Split(' ', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(p => p.Length > 1 && p.EndsWith(',') && p[^2] != '+' ? p[..^1] : p).ToArray();
        return parts.Length is >= 2 and <= 5 && parts[0].Contains('+') && parts.All(IsWhole) ? parts : null;

        // One key, with or without others held down. A piece of a shortcut that was written in an unusual way is not taken for one of its own.
        static bool IsWhole(string part) => UnknownKey(part) is null && RiskPolicyEngine.IsOneKey(part) && RiskPolicyEngine.KeyParts(part).Any(k => !IsModifier(ParseVirtualKey(k)));
    }

    [GeneratedRegex(@"(?<=\w)\s*\+\s*(?=\S)")]
    private static partial Regex AroundPlus();

    /// <summary>The step as a saved routine should remember it: by what the control is called.</summary>
    private static ActionStep Recordable(ActionStep step, Target target)
    {
        // "Press Send" is something else in another program.
        if (IsInputMutation(step.Kind) && target.Window is { IsPrivacyExcluded: false, ProcessName.Length: > 0 } window) step = step with { Program = window.ProcessName };
        if (target.Element is { } el && (el.Name.Length > 0 || el.AutomationId is not null) && step.Kind is not (ActionKind.Drag or ActionKind.DrawPath))
        {
            var kind = step.Kind switch
            {
                ActionKind.ClickXy => ActionKind.ClickSemantic,
                ActionKind.DoubleClickXy => ActionKind.DoubleClickId,
                ActionKind.RightClickXy => ActionKind.RightClickId,
                ActionKind.HoverXy => ActionKind.HoverId,
                var k => k
            };
            return MacroStore.Portable(step with
            {
                Kind = kind,
                TargetName = el.Name.Length > 0 ? el.Name : el.AutomationId,
                ControlType = el.ControlType,
                X = null,
                Y = null
            });
        }
        if (step.Kind is ActionKind.FocusWindow or ActionKind.SnapWindow && string.IsNullOrWhiteSpace(step.AppOrTitle) && step.WindowHandle is > 0)
        {
            NativeMethods.GetWindowThreadProcessId(new nint(step.WindowHandle.Value), out var pid);
            return MacroStore.Portable(step with { AppOrTitle = WindowEnumerator.GetProcessName((int)pid) });
        }
        return MacroStore.Portable(step);
    }

    private static bool TakesElement(ActionKind kind) => kind is
        ActionKind.ClickId or ActionKind.InvokeOrClickId or ActionKind.ClickSemantic or ActionKind.DoubleClickId or ActionKind.RightClickId or
        ActionKind.HoverId or ActionKind.TypeText or ActionKind.SetValueOrType;

    // After these another window may rightly be in front.
    private static bool ChangesWindow(ActionKind kind) =>
        kind is not (ActionKind.TypeText or ActionKind.SetValueOrType or ActionKind.Scroll or ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.HoverId or ActionKind.HoverXy);

    private static string Label(UiElementNode el) => el.Name.Length > 0 ? el.Name : el.AutomationId ?? el.ControlType;

    private const string NotThere = "not_there";
    private const int MayComeWithinMs = 2000;

    private static ActionStepOutcome Ahead(int index, ActionStep step) =>
        new(index, step.Kind, false, true, false, ActionBatchResult.OnlyTold, "What is there by then is not known.");

    private static ActionStepOutcome Refusal(int index, ActionStep step, string status, string why, ScreenRect? bounds = null) =>
        new(index, step.Kind, false, false, status == "hard_blocked", status, why, bounds);

    private ActionBatchResult Finish(
        bool succeeded,
        bool interruptedByHuman,
        bool emergencyStopped,
        bool confirmationDenied,
        bool uacBlocked,
        long elapsedMs,
        string summary,
        IReadOnlyList<ActionStepOutcome> outcomes,
        string? appeared = null,
        ScreenshotResult? screenshot = null)
    {
        if (emergencyStopped)
            StateChangedHandler?.Invoke(AgentVisualState.EmergencyStopped, summary);
        else if (interruptedByHuman)
            StateChangedHandler?.Invoke(AgentVisualState.Paused, summary);
        else
            StateChangedHandler?.Invoke(AgentVisualState.Idle, summary);

        return new ActionBatchResult(
            succeeded, interruptedByHuman, emergencyStopped, confirmationDenied, uacBlocked, elapsedMs, summary, outcomes,
            outcomes.Count(o => o.Verified == false), appeared, screenshot);
    }

    private enum ThenLookMode { None, Controls, Text, Screenshot }

    private static ThenLookMode ParseThenLook(string? value) => value?.Trim().ToLowerInvariant() switch
    {
        "controls" => ThenLookMode.Controls,
        "text" => ThenLookMode.Text,
        "screenshot" => ThenLookMode.Screenshot,
        _ => ThenLookMode.None
    };

    private static bool ShouldLookAfterRefusal(string status) => status is
        "element_not_found" or "element_gone" or "name_mismatch" or "ambiguous" or "name_needed" or "wrong_window" or "window_unknown" or "not_a_text_field" or "changed_while_waiting";

    private static bool ShouldLookAfterFailure(ActionStepOutcome outcome) =>
        !outcome.Blocked && outcome.Status is not ("hard_blocked" or "uac_blocked" or "confirmation_denied" or "interrupted" or "input_blocked" or "invalid_args");

    private sealed record BeforeUi(
        nint Foreground,
        long WindowHandle,
        HashSet<int>? ElementIds,
        HashSet<long> OwnedDialogs,
        string? ForegroundTitle = null,
        Dictionary<long, string>? KnownWindows = null,
        bool IsForMenu = false);

    /// <summary>
    /// True only when the target or key is the kind that opens a menu, popup, flyout or dialog inside the same window,
    /// so ordinary clicks that open nothing never pay for a before-and-after UIA tree walk.
    /// </summary>
    internal static bool CanOpenPopupOrMenu(ActionStep step, UiElementNode? target)
    {
        if (step.Kind is ActionKind.RightClickId or ActionKind.RightClickXy)
            return true;

        if (step.Kind is ActionKind.ClickId or ActionKind.InvokeOrClickId or ActionKind.ClickSemantic or
            ActionKind.DoubleClickId or ActionKind.ClickXy or ActionKind.DoubleClickXy)
        {
            if (target is not null)
            {
                if (target.Capabilities.HasFlag(UiaCapabilities.ExpandCollapse))
                    return true;
                if (target.ControlType is "MenuItem" or "SplitButton" or "ComboBox")
                    return true;
            }
            var label = (target is { Name.Length: > 0 } ? target.Name : step.TargetName)?.TrimEnd();
            return label is not null && (label.EndsWith('…') || label.EndsWith("...", StringComparison.Ordinal));
        }

        if (step.Kind == ActionKind.KeyCombo && !string.IsNullOrWhiteSpace(step.Keys))
        {
            var norm = RiskPolicyEngine.NormalizeKeyCombo(step.Keys);
            if (norm is "alt" or "f10" or "shift+f10" or "apps" or "contextmenu")
                return true;
            if (norm.StartsWith("alt+", StringComparison.Ordinal) &&
                norm is not ("alt+tab" or "alt+left" or "alt+right" or "alt+f4" or "alt+esc"))
                return true;
        }

        return false;
    }

    private const int SettleMs = 800;
    /// <summary>For as long as something still moves. An assistant that waits by itself asks for about this much.</summary>
    private const int MovesAtMostMs = 1800;
    private const string WindowChanged = "the window changed";
    private const string MenuIsOpen = "A menu is open.";

    /// <summary>What a click was for has been seen. The first thing seen after a double click is only that the item was picked.</summary>
    private static bool HasShown(ActionStepOutcome outcome) =>
        outcome.Kind is not (ActionKind.DoubleClickId or ActionKind.DoubleClickXy) && outcome.Detail?.Contains(WindowChanged, StringComparison.Ordinal) == true;

    /// <summary>Whether a program can still be busy with a step when it has been done. What was typed has been read back, and a wait has been waited.</summary>
    internal static bool GoesOnAfterwards(ActionStep step) => step.Kind switch
    {
        ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.HoverId or ActionKind.HoverXy => false,
        ActionKind.TypeText or ActionKind.SetValueOrType => RiskPolicyEngine.EndsWithEnter(step.EffectiveText),
        _ => true
    };

    /// <summary>Whether the step is there to bring up a menu.</summary>
    internal static bool OpensMenu(ActionStep step) =>
        step.Kind is ActionKind.RightClickId or ActionKind.RightClickXy ||
        (step.Kind == ActionKind.KeyCombo && RiskPolicyEngine.NormalizeKeyCombo(step.Keys ?? "") is "shift+f10" or "apps" or "contextmenu");

    /// <summary>
    /// A menu can take more than a second to come, and most of all the first. Until then the old window is what there is to see, and the next key goes there.
    /// </summary>
    private async Task<ActionStepOutcome> WithMenuAsync(ActionStepOutcome outcome, Target target, IReadOnlyList<nint> before, CancellationToken ct)
    {
        var window = new nint(target.Window!.Handle);
        // Where a program does not say what is in its window, something that has come up in it can be a menu too.
        var hasOwn = DrawsItsOwnMenus(target.Window) || (!SaysWhatIsClicked(target, outcome.Kind) && HasShown(outcome));
        var wasInMenu = target.Element?.ControlType is "MenuItem" or "Menu" || target.Context.Focused?.ControlType is "MenuItem" or "Menu";
        var clock = Stopwatch.StartNew();
        if (!await WaitForAsync(() => CheckInterrupted() || Islands.MenusOf(window).Except(before).Any() || (!hasOwn && !wasInMenu && clock.ElapsedMilliseconds > 400 && IsInMenuOf(window)), hasOwn ? 600 : MenuMs, ct) || CheckInterrupted())
            return hasOwn || outcome.Verified == false ? outcome : outcome with { Detail = $"{outcome.Detail} No menu was seen." };
        // It is there before what is in it.
        await Task.Delay(120, ct);
        return outcome with { Status = outcome.Verified == false ? "ok" : outcome.Status, Verified = true, Detail = outcome.Kind == ActionKind.KeyCombo ? $"{outcome.Detail} {MenuIsOpen}" : MenuIsOpen };
    }

    private const int MenuMs = 2500;

    /// <summary>A page can draw a menu of its own, which is no window.</summary>
    private static bool DrawsItsOwnMenus(WindowInfo window) =>
        RiskPolicyEngine.IsBrowser(window.ProcessName) || UiTreeInspector.IsChromiumOrElectronWindow(new nint(window.Handle), window.ProcessName);

    /// <summary>Some of the newer programs draw their menus inside the window. The cursor is in it as soon as it is open.</summary>
    private static bool IsInMenuOf(nint window) => LiveElementReader.Focused(250) is { Node.ControlType: "MenuItem" or "Menu" } at && at.TopWindow == window;

    private static bool SaysWhatIsClicked(Target target, ActionKind kind) => target.Element is not null || kind == ActionKind.KeyCombo;

    internal static bool MaySwitchWindow(ActionStep step) =>
        step.Kind is ActionKind.OpenOrFocusApp or ActionKind.LaunchApp or ActionKind.FocusWindow or ActionKind.OpenUrl;

    private BeforeUi CaptureBeforeUi(ActionStep step, Target target, bool needsControls, bool isLast, WindfallConfig config)
    {
        var fg = NativeMethods.GetForegroundWindow();
        var windowHandle = target.Window?.Handle ?? fg.ToInt64();
        var ownedDialogs = windowHandle != 0 ? ListOwnedDialogs(new nint(windowHandle)) : [];
        // Only read foreground title and visible windows for OpenUrl so ordinary clicks pay nothing.
        var fgTitle = step.Kind == ActionKind.OpenUrl && fg != nint.Zero ? WindowEnumerator.GetWindowTitle(fg) : null;
        Dictionary<long, string>? knownWindows = null;
        if (step.Kind == ActionKind.OpenUrl)
        {
            knownWindows = new Dictionary<long, string>();
            foreach (var w in WindowEnumerator.ListVisibleWindows(config, includeOwnProcess: IsOwnWindow is null))
                knownWindows[w.Handle] = w.Title;
        }

        // Only read the window's controls beforehand when the target can open a menu, popup or dialog inside it.
        if (!needsControls || windowHandle == 0)
            return new BeforeUi(fg, windowHandle, null, ownedDialogs, fgTitle, knownWindows);

        var info = WindowEnumerator.GetWindowInfo(new nint(windowHandle), config);
        if (info is null || info.IsPrivacyExcluded || IsOwnWindow?.Invoke(info) == true)
            return new BeforeUi(fg, windowHandle, null, ownedDialogs, fgTitle, knownWindows);

        // Reuse the snapshot that was just taken to look up this control instead of walking the tree twice.
        var latest = _registry.LatestSnapshot;
        if (latest is not null &&
            !latest.TargetWindow.IsPrivacyExcluded &&
            latest.TargetWindow.Handle == windowHandle &&
            (DateTimeOffset.UtcNow - latest.CapturedAtUtc).TotalSeconds < 5)
        {
            return new BeforeUi(fg, windowHandle, latest.Elements.Select(e => e.Id).ToHashSet(), ownedDialogs, fgTitle, knownWindows);
        }

        // A menu tells by itself what is new. In a slow program the window under it would take longer to read than everything else.
        if (isLast && OpensMenu(step) && SaysWhatIsClicked(target, step.Kind) && !DrawsItsOwnMenus(info))
            return new BeforeUi(fg, windowHandle, [], ownedDialogs, fgTitle, knownWindows, IsForMenu: true);

        var snap = _inspector.InspectWindow(windowHandle, config, maxDepth: 25, maxElements: 220);
        var ids = snap.TargetWindow.IsPrivacyExcluded ? null : snap.Elements.Select(e => e.Id).ToHashSet();
        return new BeforeUi(fg, windowHandle, ids, ownedDialogs, fgTitle, knownWindows);
    }

    /// <summary>
    /// Chooses which window to read for thenLook or early-stop recovery, never touching a Privacy Shield or Windfall window.
    /// Returns 0 when nothing safe can be read.
    /// </summary>
    private long ResolveLookWindow(long fallbackWindowHandle, BeforeUi? before, WindfallConfig config)
    {
        // The windows behind such a screen are still there, and nothing in them can be used.
        if (SecureScreen.IsShown) return 0;
        var fg = NativeMethods.GetForegroundWindow();
        WindowInfo? fgInfo = null;
        if (fg != nint.Zero && NativeMethods.IsWindowVisible(fg))
        {
            fgInfo = WindowEnumerator.GetWindowInfo(fg, config);
            // If a private window is in front, never leak controls from it or peek behind it.
            if (fgInfo is { IsPrivacyExcluded: true })
                return 0;
        }

        var fgUsable = fgInfo is not null && IsOwnWindow?.Invoke(fgInfo) != true;
        if (fgUsable && before is not null && fg != before.Foreground && fg.ToInt64() != before.WindowHandle)
            return fg.ToInt64();

        var baseHandle = fallbackWindowHandle != 0 ? fallbackWindowHandle : before?.WindowHandle ?? 0;
        if (baseHandle != 0 && before is not null && FindNewOwnedDialog(new nint(baseHandle), before.OwnedDialogs) is var dlg && dlg != nint.Zero)
        {
            var dlgInfo = WindowEnumerator.GetWindowInfo(dlg, config);
            if (dlgInfo is null || dlgInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(dlgInfo) == true)
                return 0;
            return dlg.ToInt64();
        }

        if (baseHandle != 0 && NativeMethods.IsWindowVisible(new nint(baseHandle)))
        {
            var baseInfo = WindowEnumerator.GetWindowInfo(new nint(baseHandle), config);
            if (baseInfo is not null && !baseInfo.IsPrivacyExcluded && IsOwnWindow?.Invoke(baseInfo) != true)
                return baseHandle;
        }

        return fgUsable ? fg.ToInt64() : 0;
    }

    private async Task<(string? Appeared, ScreenshotResult? Screenshot)> LookWhereItStoppedAsync(ThenLookMode asked, long fallbackWindowHandle, BeforeUi? before, WindfallConfig config, CancellationToken ct)
    {
        // Whoever asked for a picture of how it went needs it most when it went wrong. Without one, the next round is spent on asking for it.
        if (asked == ThenLookMode.Screenshot && !CheckInterrupted())
        {
            // What stopped it, such as a message, can still be on its way to the screen.
            await ScreenWait.UntilSettledAsync(SettleMs, hasChanged: true, isLookNext: true, CheckInterrupted, ct);
            if (await CaptureThenLookAsync(asked, fallbackWindowHandle, before, null, hadWaitAfterOpen: true, config, ct) is { Screenshot: not null } picture) return picture;
        }

        if (CheckInterrupted() || ct.IsCancellationRequested)
            return (null, null);

        var hwnd = ResolveLookWindow(fallbackWindowHandle, before, config);
        if (hwnd == 0)
            return (null, null);

        var snap = await _inspector.InspectWithPageAsync(hwnd, config, maxDepth: 25, maxElements: 100, includeNonInteractiveText: false, ct);
        return (snap.TargetWindow.IsPrivacyExcluded ? null : UiTreeFormatter.FormatWindowControls(snap, maxElements: 60), null);
    }

    private async Task<string?> CaptureAfterOpenUrlAsync(BeforeUi before, bool hadWaitAfterOpen, WindfallConfig config, CancellationToken ct)
    {
        var maxWaitMs = hadWaitAfterOpen ? 0 : 1200;
        var sw = Stopwatch.StartNew();
        long detectedHwnd = 0;
        var detectedIsNewWindow = false;

        // Give the browser or Settings page a moment to focus, appear, or switch tabs, returning immediately once it does.
        while (true)
        {
            if (CheckInterrupted() || ct.IsCancellationRequested)
                return null;

            var fg = NativeMethods.GetForegroundWindow();
            if (fg != nint.Zero && NativeMethods.IsWindowVisible(fg))
            {
                if (fg != before.Foreground)
                {
                    detectedHwnd = fg.ToInt64();
                    detectedIsNewWindow = true;
                    break;
                }
                if (before.ForegroundTitle is not null && WindowEnumerator.GetWindowTitle(fg) != before.ForegroundTitle)
                {
                    detectedHwnd = fg.ToInt64();
                    detectedIsNewWindow = false;
                    break;
                }
            }

            // Also detect a newly opened or title-changed window when Windows holds foreground focus elsewhere.
            if (before.KnownWindows is not null)
            {
                var visible = WindowEnumerator.ListVisibleWindows(config, includeOwnProcess: IsOwnWindow is null);
                var newWin = visible.FirstOrDefault(w => !before.KnownWindows.ContainsKey(w.Handle) && IsOwnWindow?.Invoke(w) != true);
                if (newWin is not null)
                {
                    // If a newly opened window is private, stop immediately and leak nothing.
                    if (newWin.IsPrivacyExcluded)
                        return null;
                    detectedHwnd = newWin.Handle;
                    detectedIsNewWindow = true;
                    break;
                }

                var updated = visible.FirstOrDefault(w =>
                    before.KnownWindows.TryGetValue(w.Handle, out var oldTitle) &&
                    oldTitle != w.Title &&
                    IsOwnWindow?.Invoke(w) != true);
                if (updated is not null)
                {
                    if (updated.IsPrivacyExcluded)
                        return null;
                    detectedHwnd = updated.Handle;
                    detectedIsNewWindow = false;
                    break;
                }
            }

            if (sw.ElapsedMilliseconds >= maxWaitMs)
                break;

            await Task.Delay(45, ct);
        }

        if (CheckInterrupted() || ct.IsCancellationRequested)
            return null;

        if (detectedHwnd == 0)
        {
            var fg = NativeMethods.GetForegroundWindow();
            if (fg == nint.Zero || !NativeMethods.IsWindowVisible(fg))
                return null;
            detectedHwnd = fg.ToInt64();
            detectedIsNewWindow = fg != before.Foreground;
        }

        var targetInfo = WindowEnumerator.GetWindowInfo(new nint(detectedHwnd), config);
        if (targetInfo is null || targetInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(targetInfo) == true)
            return null;

        var snap = await InspectAfterTransitionAsync(detectedHwnd, includeText: false, waitIfSparse: detectedIsNewWindow, config, ct);
        if (snap is null || snap.TargetWindow.IsPrivacyExcluded)
            return null;

        return detectedIsNewWindow
            ? UiTreeFormatter.FormatAppearedWindow(snap)
            : UiTreeFormatter.FormatWindowControls(snap, maxElements: 60);
    }

    private async Task<(string? Appeared, ScreenshotResult? Screenshot)> CaptureThenLookAsync(
        ThenLookMode mode,
        long fallbackWindowHandle,
        BeforeUi? before,
        ActionStep? lastOpeningStep,
        bool hadWaitAfterOpen,
        WindfallConfig config,
        CancellationToken ct,
        ReadAhead<(long Window, UiTreeSnapshot? Controls)>? ahead = null)
    {
        if (lastOpeningStep is not null && MaySwitchWindow(lastOpeningStep) && !hadWaitAfterOpen && before is not null)
        {
            var waitBudget = lastOpeningStep.Kind == ActionKind.OpenUrl ? 1200 : 180;
            var sw = Stopwatch.StartNew();
            while (sw.ElapsedMilliseconds < waitBudget)
            {
                if (CheckInterrupted() || ct.IsCancellationRequested)
                    return (null, null);

                var fg = NativeMethods.GetForegroundWindow();
                if (fg != nint.Zero && NativeMethods.IsWindowVisible(fg) &&
                    (fg != before.Foreground || (before.ForegroundTitle is not null && WindowEnumerator.GetWindowTitle(fg) != before.ForegroundTitle)))
                {
                    break;
                }

                await Task.Delay(45, ct);
            }
            // A page can come in the window that was there.
            ahead?.Saw(true);
        }

        if (CheckInterrupted() || ct.IsCancellationRequested)
            return (null, null);

        var hwnd = ResolveLookWindow(fallbackWindowHandle, before, config);
        if (hwnd == 0)
            return (null, null);

        var isRead = false;
        UiTreeSnapshot? read = null;
        if (ahead is not null && (mode != ThenLookMode.Screenshot || _capturer is not null) && await ahead.ResultAsync() is var (window, controls) && window == hwnd) (isRead, read) = (true, controls);
        if (mode == ThenLookMode.Screenshot) return (null, TakePicture(read));

        var includeText = mode == ThenLookMode.Text;
        var waitIfSparse = lastOpeningStep is not null && MaySwitchWindow(lastOpeningStep);
        var snap = isRead ? read : await InspectAfterTransitionAsync(hwnd, includeText, waitIfSparse, config, ct);
        if (snap is null || snap.TargetWindow.IsPrivacyExcluded)
            return (null, null);

        var text = UiTreeFormatter.FormatWindowControls(snap, maxElements: includeText ? 120 : 60);
        // What the program was too slow to tell can be seen instead, without another turn.
        return (text, snap.RanOutOfTime ? TakePicture(snap) : null);

        ScreenshotResult? TakePicture(UiTreeSnapshot? known)
        {
            var shownBefore = _capturer?.Last;
            var capture = ScreenshotRunner ?? (_capturer is not null ? (asked, with) => _capturer.Capture(asked, with, known) : null);
            if (capture is null)
                return null;

            ScreenshotResult shot;
            try
            {
                shot = capture(new ScreenshotRequest(
                    Scope: "active_window",
                    WindowHandle: hwnd,
                    MaxEdge: config.DefaultScreenshotMaxEdge,
                    JpegQuality: config.DefaultJpegQuality,
                    AnnotateSetOfMark: true,
                    SkipIfUnchanged: false), config);
            }
            catch (Exception ex) when (ex is ExternalException or InvalidOperationException or ArgumentException)
            {
                // Non-interactive desktop or UAC transition: never fail an already-executed batch.
                return null;
            }

            if (shot.TargetWindow is not ({ IsPrivacyExcluded: true }) && (shot.TargetWindow is null || IsOwnWindow?.Invoke(shot.TargetWindow) != true)) return shot;
            // Nobody gets to see this one, so places are still given in the one before.
            if (_capturer is not null) _capturer.Last = shownBefore;
            return null;
        }
    }

    // A picture says the most by itself, and a place in it can be pressed as well as a number. So it is not kept waiting for the numbers for long.
    private const int NumbersMs = 600;
    // Of what a program was too slow to tell there is a picture.
    private const int ListMs = 1200;

    /// <summary>
    /// Reads controls after a navigation or window switch. UWP/WinUI frames such as Windows 11 Settings often
    /// appear as empty shells for ~200-600 ms before populating their controls; polling briefly avoids returning
    /// an empty tree that forces wasted recovery turns.
    /// </summary>
    internal async Task<UiTreeSnapshot?> InspectAfterTransitionAsync(
        long hwnd,
        bool includeText,
        bool waitIfSparse,
        WindfallConfig config,
        CancellationToken ct)
    {
        var maxElements = includeText ? 160 : 100;
        var snap = await _inspector.InspectWithPageAsync(hwnd, config, maxDepth: 25, maxElements: maxElements, includeNonInteractiveText: includeText, ct, atMostMs: ListMs);
        // It can take a while on a busy computer.
        ct.ThrowIfCancellationRequested();
        if (snap.TargetWindow.IsPrivacyExcluded)
            return null;

        if (!waitIfSparse || snap.Truncated || snap.Elements.Count >= 6)
            return snap;

        var sw = Stopwatch.StartNew();
        while (sw.ElapsedMilliseconds < 750)
        {
            ct.ThrowIfCancellationRequested();
            if (CheckInterrupted())
                return null;

            await Task.Delay(125, ct);
            if (CheckInterrupted())
                return null;

            if (!NativeMethods.IsWindowVisible(new nint(hwnd)))
                break;

            var info = WindowEnumerator.GetWindowInfo(new nint(hwnd), config);
            if (info is null || info.IsPrivacyExcluded || IsOwnWindow?.Invoke(info) == true)
                return null;

            // Use synchronous InspectWindow on retries so we never nest InspectWithPageAsync's 1500 ms wait inside this 750 ms loop.
            snap = _inspector.InspectWindow(hwnd, config, maxDepth: 25, maxElements: maxElements, includeNonInteractiveText: includeText, looksFurther: true, atMostMs: ListMs, ct: ct);
            if (snap.TargetWindow.IsPrivacyExcluded)
                return null;
            if (snap.Truncated || snap.Elements.Count >= 6)
                break;
        }

        return snap;
    }

    private async Task<string?> WhatAppearedAsync(
        BeforeUi before,
        ActionStep lastStep,
        ActionStepOutcome? lastOutcome,
        bool hadWaitAfterOpen,
        WindfallConfig config,
        CancellationToken ct)
    {
        var maxWaitMs = PollBudgetMs(before, lastStep, lastOutcome, hadWaitAfterOpen);
        var sw = Stopwatch.StartNew();

        while (true)
        {
            if (CheckInterrupted() || ct.IsCancellationRequested)
                return null;

            var fg = NativeMethods.GetForegroundWindow();
            if (fg != nint.Zero && fg != before.Foreground && fg.ToInt64() != before.WindowHandle)
            {
                // A new dialog has keyboard focus ~30 ms before Windows marks it visible; give it a beat instead of dropping it.
                if (!NativeMethods.IsWindowVisible(fg))
                {
                    if (sw.ElapsedMilliseconds >= Math.Max(maxWaitMs, 150)) return null;
                    await Task.Delay(35, ct);
                    continue;
                }

                var fgInfo = WindowEnumerator.GetWindowInfo(fg, config);
                if (fgInfo is null || fgInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(fgInfo) == true)
                    return null;

                var snap = _inspector.InspectWindow(fg.ToInt64(), config, maxDepth: 25, maxElements: 120, looksFurther: true);
                if (snap.TargetWindow.IsPrivacyExcluded)
                    return null;
                if (snap.Elements.Count > 0 || sw.ElapsedMilliseconds >= Math.Min(Math.Max(maxWaitMs, 120), 180))
                    return UiTreeFormatter.FormatAppearedWindow(snap);
            }
            else
            {
                // Check for a newly-opened owned dialog (cheap Win32 EnumWindows; catches dialogs that do not steal focus).
                if (before.WindowHandle != 0 && FindNewOwnedDialog(new nint(before.WindowHandle), before.OwnedDialogs) is var dlg && dlg != nint.Zero)
                {
                    var dlgInfo = WindowEnumerator.GetWindowInfo(dlg, config);
                    if (dlgInfo is null || dlgInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(dlgInfo) == true)
                        return null;

                    var snap = _inspector.InspectWindow(dlg.ToInt64(), config, maxDepth: 25, maxElements: 120, looksFurther: true);
                    if (snap.TargetWindow.IsPrivacyExcluded)
                        return null;
                    if (snap.Elements.Count > 0 || sw.ElapsedMilliseconds >= Math.Min(Math.Max(maxWaitMs, 120), 180))
                        return UiTreeFormatter.FormatAppearedWindow(snap);
                }

                // Same window: only walk UIA when the target could open a menu, popup or flyout inside it.
                if (before.WindowHandle != 0 && before.ElementIds is not null)
                {
                    var winInfo = WindowEnumerator.GetWindowInfo(new nint(before.WindowHandle), config);
                    if (winInfo is null || winInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(winInfo) == true)
                        return null;
                    // None was seen, and that has been said.
                    if (before.IsForMenu && lastOutcome?.Detail?.Contains(MenuIsOpen, StringComparison.Ordinal) != true) return null;

                    var snap = _inspector.InspectWindow(before.WindowHandle, config, maxDepth: 25, maxElements: 220);
                    if (snap.TargetWindow.IsPrivacyExcluded)
                        return null;

                    // The line of menus that a window always has is not what came up.
                    var isOver = before.IsForMenu && snap.Elements.Any(e => e.IsOnTop);
                    var added = snap.Elements.Where(e => isOver ? e.IsOnTop : before.IsForMenu ? e.ControlType == "MenuItem" : !before.ElementIds.Contains(e.Id)).ToList();
                    if (added.Count > 0)
                    {
                        // A dialog owned by this window may have finished opening during the parent tree walk.
                        // Report it as its own window (and drop it if private) rather than attributing its controls to the parent.
                        if (FindNewOwnedDialog(new nint(before.WindowHandle), before.OwnedDialogs) is var appearedDlg && appearedDlg != nint.Zero)
                        {
                            var dlgInfo = WindowEnumerator.GetWindowInfo(appearedDlg, config);
                            if (dlgInfo is null || dlgInfo.IsPrivacyExcluded || IsOwnWindow?.Invoke(dlgInfo) == true)
                                return null;
                            var dlgSnap = _inspector.InspectWindow(appearedDlg.ToInt64(), config, maxDepth: 25, maxElements: 120, looksFurther: true);
                            if (dlgSnap.TargetWindow.IsPrivacyExcluded)
                                return null;
                            if (dlgSnap.Elements.Count > 0)
                                return UiTreeFormatter.FormatAppearedWindow(dlgSnap);
                        }
                        return UiTreeFormatter.FormatAppearedControls(snap.TargetWindow, added);
                    }
                }
            }

            if (sw.ElapsedMilliseconds >= maxWaitMs)
                return null;

            await Task.Delay(45, ct);
        }
    }

    private static int PollBudgetMs(BeforeUi before, ActionStep lastStep, ActionStepOutcome? lastOutcome, bool hadWaitAfterOpen)
    {
        if (hadWaitAfterOpen) return 0;
        // When ClickWatch already saw no visible change (or waited 450 ms without seeing the window), never poll again.
        if (lastOutcome is { Status: "no_visible_change" } or { Verified: false }) return 0;
        if (lastOutcome is { Verified: null } && lastOutcome.Detail?.Contains("so the result was not seen", StringComparison.Ordinal) == true)
            return 0;
        if (MaySwitchWindow(lastStep))
            return 120;
        // Ordinary clicks that are not menu/popup triggers only check once for a new window/dialog, never polling.
        if (before.ElementIds is null)
            return 0;
        // Menu/popup triggers (ExpandCollapse, MenuItem, RightClick, Shift+F10, "…") may take a moment to render.
        if (lastStep.Kind == ActionKind.KeyCombo || lastOutcome is { Verified: true })
            return 220;
        return 120;
    }

    private static HashSet<long> ListOwnedDialogs(nint ownerWindow)
    {
        var found = new HashSet<long>();
        NativeMethods.EnumWindows((hWnd, _) =>
        {
            if (IsOwnedDialog(hWnd, ownerWindow))
                found.Add(hWnd.ToInt64());
            return true;
        }, nint.Zero);
        return found;
    }

    private static nint FindNewOwnedDialog(nint ownerWindow, HashSet<long> known)
    {
        var found = nint.Zero;
        NativeMethods.EnumWindows((hWnd, _) =>
        {
            if (!known.Contains(hWnd.ToInt64()) && IsOwnedDialog(hWnd, ownerWindow))
            {
                found = hWnd;
                return false;
            }
            return true;
        }, nint.Zero);
        return found;
    }

    private static bool IsOwnedDialog(nint hWnd, nint ownerWindow)
    {
        if (hWnd == ownerWindow || !NativeMethods.IsWindowVisible(hWnd) || NativeMethods.IsIconic(hWnd) || !NativeMethods.IsWindowEnabled(hWnd))
            return false;
        if ((NativeMethods.GetWindowLong(hWnd, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) != NativeMethods.WS_CAPTION)
            return false;
        if (NativeMethods.GetWindow(hWnd, NativeMethods.GW_OWNER) != ownerWindow &&
            NativeMethods.GetAncestor(hWnd, NativeMethods.GA_ROOTOWNER) != ownerWindow)
            return false;
        if (NativeMethods.DwmGetWindowAttribute(hWnd, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0)
            return false;
        var bounds = WindowEnumerator.GetAccurateWindowBounds(hWnd);
        return bounds.Width > 20 && bounds.Height > 20;
    }

    private async Task<ActionStepOutcome> ExecuteSingleStepAsync(
        int index,
        ActionStep step,
        Target target,
        bool hasFollowUp,
        bool isLookNext,
        ActionStepOutcome? previous,
        WindfallConfig config,
        CancellationToken ct,
        Action<bool>? saw = null)
    {
        var targetEl = target.Element;
        switch (step.Kind)
        {
            case ActionKind.ClickId:
            case ActionKind.InvokeOrClickId:
            case ActionKind.ClickSemantic:
            {
                var watch = ClickWatch.Start(targetEl!, target.Window, _registry.GetHandle(targetEl!.Id));

                // Fast path: 2ms Direct UIA invocation (zero physical mouse hijack, smooth 60fps AI Virtual Cursor!).
                var report = _registry.InvokeDirect(targetEl.Id);
                if (report.Outcome == InvokeOutcome.Refused)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "refused_by_app", $"'{Label(targetEl)}' could not be pressed: {report.Detail}", targetEl.Bounds);

                if (report.Outcome is InvokeOutcome.Done or InvokeOutcome.Uncertain)
                {
                    VirtualCursorHandler?.Invoke(targetEl.Bounds, $"Click '{targetEl.Name}'", true);
                    if (report is { Pattern: ElementRegistry.Selected, Confirmed: true })
                        return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_direct_uia", $"Selected '{Label(targetEl)}'. To open it, use DoubleClickId, or press Enter.", targetEl.Bounds, report.Confirmed);
                    if (report.Confirmed is bool confirmed)
                    {
                        return new ActionStepOutcome(index, step.Kind, true, false, false, confirmed ? "ok_direct_uia" : "not_confirmed",
                            confirmed ? $"'{Label(targetEl)}' is now {HowItIs(report.Pattern, targetEl)}." : $"Pressed '{Label(targetEl)}', but it did not change.",
                            targetEl.Bounds, confirmed);
                    }
                    if (report.Outcome == InvokeOutcome.Done)
                        return await DescribeClickAsync(index, step.Kind, targetEl, watch, "ok_direct_uia", report.Detail, ct);

                    // A slow program can have done it all the same, and a box says so itself.
                    if (targetEl.State?.Split(',')[0] is "on" or "off" or "partly on" && _registry.GetHandle(targetEl.Id) is { } box)
                    {
                        var was = targetEl.State.Split(',')[0];
                        string? tick = null;
                        if (await WaitForAsync(() => (tick = LiveElementReader.TickOf(box)) is not null && tick != was, 700, ct))
                            return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_direct_uia", $"'{Label(targetEl)}' is now {tick}.", targetEl.Bounds, true);
                    }

                    // A button that opens a question often does not answer until the question is closed.
                    var described = await DescribeClickAsync(index, step.Kind, targetEl, watch, "ok_direct_uia", null, ct);
                    return described.Verified is null && described.Detail?.Contains(WindowChanged, StringComparison.Ordinal) != true
                        ? described with { Status = "uncertain", Verified = false, Detail = $"'{Label(targetEl)}' may have been pressed: the program did not answer, and nothing could be seen. Look at the window before going on." }
                        : described;
                }

                // Fallback: physical mouse click via SendInput.
                return await PhysicalClickAsync(index, step.Kind, targetEl, target.Window, right: false, twice: false, watch, config, ct);
            }

            case ActionKind.DoubleClickId:
            case ActionKind.RightClickId:
                return await PhysicalClickAsync(index, step.Kind, targetEl!, target.Window,
                    right: step.Kind == ActionKind.RightClickId, twice: step.Kind == ActionKind.DoubleClickId,
                    ClickWatch.Start(targetEl!, target.Window, _registry.GetHandle(targetEl!.Id), right: step.Kind == ActionKind.RightClickId), config, ct);

            case ActionKind.HoverId:
            {
                await PreviewPhysicalClickAsync(targetEl!.Bounds, $"{step.Kind} '{targetEl.Name}'", config, ct);
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                return MoveMouseAbsolute(targetEl.Bounds.CenterX, targetEl.Bounds.CenterY)
                    ? new ActionStepOutcome(index, step.Kind, true, false, false, "ok", null, targetEl.Bounds)
                    : InputBlocked(index, step.Kind);
            }

            case ActionKind.ClickXy:
            case ActionKind.DoubleClickXy:
            case ActionKind.RightClickXy:
            case ActionKind.HoverXy:
            {
                if (step.X is not int cx || step.Y is not int cy)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "X and Y are required.");

                var rect = new ScreenRect(cx - 16, cy - 16, 32, 32);
                var what = targetEl is { Name.Length: > 0 } ? $"'{targetEl.Name}'" : $"({cx},{cy})";
                await PreviewPhysicalClickAsync(rect, $"{step.Kind} {what}", config, ct);
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);

                // What was judged must still be what gets clicked.
                var root = LiveElementReader.RootWindowAt(cx, cy);
                if (target.Window is not null && root != nint.Zero && root.ToInt64() != target.Window.Handle)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Nothing clicked: another window came in front of '{target.Window.Title}'.", rect);

                var pressed = targetEl is { Bounds.IsEmpty: false } ? targetEl : new UiElementNode(0, ClickWatch.NotKnown, "", null, null, rect, true, false, false, false, 0, null);
                var watch = ClickWatch.Start(pressed, target.Window, null, right: step.Kind == ActionKind.RightClickXy, at: (cx, cy));
                if (!MoveMouseAbsolute(cx, cy)) return InputBlocked(index, step.Kind);
                if (step.Kind == ActionKind.HoverXy)
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", null, rect);

                if (!SendMouseClick(rightButton: step.Kind == ActionKind.RightClickXy, doubleClick: step.Kind == ActionKind.DoubleClickXy))
                    return InputBlocked(index, step.Kind);
                return await DescribeClickAsync(index, step.Kind, pressed, watch, "ok", null, ct);
            }

            case ActionKind.TypeText:
            case ActionKind.SetValueOrType:
                return await TypeAsync(index, step, target, config, ct);

            case ActionKind.OpenUrl:
                return await OpenUrlAsync(index, step, hasFollowUp, config, ct);

            case ActionKind.KeyCombo:
            {
                if (string.IsNullOrWhiteSpace(step.Keys))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "Keys is required.");

                if (UnknownKey(step.Keys) is { } unknown)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "unknown_key", $"Nothing pressed: there is no key called '{unknown}'.");

                if (!RiskPolicyEngine.IsOneKey(step.Keys))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", $"Nothing pressed: '{step.Keys}' is more than one key. Press them one step at a time.");

                // Windows takes its own shortcuts whichever window is in front.
                if (!RiskPolicyEngine.IsForWindows(step.Keys) && InFrontOfTarget(target, config) is { } moved)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "wrong_window", moved);

                if (RiskPolicyEngine.NormalizeKeyCombo(step.Keys) == "win+r")
                    return await OpenRunBoxAsync(index, step, ct);

                if (RiskPolicyEngine.ChangesText(step.Keys) && target.Window is { } its && !IsTheirs(its.Handle) && await CursorAsync(its, ct) is { } has && HoldsTheirs(its, has) is { } holds)
                {
                    if (!step.InTheirText) return LeftAlone(index, step, its, holds, null);
                    // Those that only take away are for what is marked.
                    if (RiskPolicyEngine.NormalizeKeyCombo(step.Keys) is not ("delete" or "backspace" or "ctrl+x") && !await SpareMarkedAsync(its, has, ct)) return InputBlocked(index, step.Kind);
                }

                if (RiskPolicyEngine.NormalizeKeyCombo(step.Keys) == "enter" && target.Context.Focused is { ControlType: "Edit", IsPassword: false })
                {
                    var (unsent, nothing) = await PressEnterAsync(index, step, target, config, judgedInField: true, ct);
                    return unsent ?? (nothing is null ? new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Sent {step.Keys} to '{target.Window?.Title}'.")
                        : new ActionStepOutcome(index, step.Kind, true, false, false, "no_visible_change", nothing, null, false));
                }

                if (!SendKeyCombo(step.Keys)) return InputBlocked(index, step.Kind);

                if (RiskPolicyEngine.NormalizeKeyCombo(step.Keys) == "ctrl+n" && target is { Window: { } old, Context.Focused: { } from } && RiskPolicyEngine.HoldsWholeTexts(old, from) && !await NewDocumentAsync(old, ct))
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "no_visible_change", $"Sent Ctrl+N to '{old.Title}', but no new document has come. Look for how one is begun there.", null, false);

                // Explorer takes a moment to open the box for a new name, or to go to the one for where it is. A key that comes before it goes to the list of files instead.
                if (RiskPolicyEngine.NormalizeKeyCombo(step.Keys) is "f2" or "f3" or "f4" or "ctrl+l" or "alt+d" or "ctrl+f" or "ctrl+e" && "explorer".Equals(target.Window?.ProcessName, StringComparison.OrdinalIgnoreCase))
                    await WaitForAsync(() => LiveElementReader.Focused(250)?.Node.ControlType == "Edit", 1500, ct);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Sent {step.Keys} to '{target.Window?.Title}'.");
            }

            case ActionKind.Scroll:
            {
                ScreenRect? over = null;
                var said = "";
                if (step.X is null && step.TargetName is { Length: > 0 } wanted && target.Window is { } inside)
                {
                    var isSeen = ResolveName(wanted, step.ControlType, step.WindowHandle, config, exactly: false, forceRefresh: true);
                    if (isSeen.Status == "hard_blocked") return Refusal(index, step, isSeen.Status, isSeen.Refusal!);
                    // It is scrolled to, however far away it is. A heading is no control, and is found by what it says. Of several in view there is nothing to scroll to.
                    var there = isSeen is { Refusal: null, Element: { } already } ? already.Bounds : (ScreenRect?)null;
                    var isInView = there is not null || isSeen.Status == "ambiguous";
                    if (!isInView) there = _inspector.BringIntoView(new nint(inside.Handle), wanted, step.ControlType, config, anything: true).At;
                    if (!isInView && there is null && step.ControlType is null) (there, isInView) = _inspector.BringTextIntoView(new nint(inside.Handle), wanted, config);
                    if (step.ScrollDelta is null)
                        return there is not null || isInView ? new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"'{wanted}' is in view.", there, true)
                            : new ActionStepOutcome(index, step.Kind, false, false, false, "element_not_found", $"Nothing scrolled: there is no '{wanted}' in '{inside.Title}'.");
                    // How far was said as well: then it is the list or the box to scroll in, or the place to scroll on from.
                    over = there;
                    if (there is null) said = isSeen.Status == "ambiguous" ? $" There are several '{wanted}' in '{inside.Title}', so it was scrolled where the pointer is." : isInView ? "" : $" There is no '{wanted}' in '{inside.Title}', so it was scrolled where the pointer is.";
                }

                // The wheel turns whatever lies under the pointer. After a yes on a question that is a toolbar, and nothing would move.
                var (sx, sy) = step.X is int atX && step.Y is int atY ? (atX, atY) : over is { IsEmpty: false } box ? (box.CenterX, box.CenterY) : ScrollPlace(target.Window);
                if (step.WindowHandle is > 0 && target.Window is { } its && its.Handle != LiveElementReader.RootWindowAt(sx ?? its.Bounds.CenterX, sy ?? its.Bounds.CenterY).ToInt64())
                {
                    WindowEnumerator.FocusWindow(new nint(its.Handle));
                    if (!await WaitForAsync(() => LiveElementReader.RootWindowAt(sx ?? its.Bounds.CenterX, sy ?? its.Bounds.CenterY).ToInt64() == its.Handle, 400, ct))
                        return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Nothing scrolled: '{its.Title}' is covered by another window.");
                }
                // An open list belongs to the program and is scrolled. What belongs to another one can have come on top since the window was judged.
                var (wheelAtX, wheelAtY) = sx is int px && sy is int py ? (px, py) : NativeMethods.GetCursorPos(out var pointer) ? (pointer.X, pointer.Y) : (0, 0);
                if (LiveElementReader.RootWindowAt(wheelAtX, wheelAtY) is var top && top != nint.Zero && WindowEnumerator.GetWindowInfo(top, config) is { } onTop)
                {
                    if (onTop.IsPrivacyExcluded || IsOwnWindow?.Invoke(onTop) == true || (onTop.IsElevated && !IsCurrentProcessElevated()))
                        return Refusal(index, step, "hard_blocked", "Nothing scrolled: the window that lies there is one Windfall keeps its hands off.");
                    if (target.Window is { } aim && onTop.Handle != aim.Handle && (onTop.ProcessId != aim.ProcessId || WindowEnumerator.HasTitleBar(top)))
                        return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Nothing scrolled: '{aim.Title}' is covered by another window.");
                }
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                if (sx is not null)
                    MoveMouseAbsolute(wheelAtX, wheelAtY);
                var delta = step.ScrollDelta ?? -360;
                return SendMouseWheel(delta)
                    ? new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Scrolled {delta}.{said}")
                    : InputBlocked(index, step.Kind);
            }

            case ActionKind.Drag:
            {
                if (step.X is null || step.Y is null || step.ToX is null || step.ToY is null)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "X, Y, ToX, ToY required for drag.");

                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                if (target.Window is not null && LiveElementReader.RootWindowAt(step.X.Value, step.Y.Value) is var grabbed && grabbed != nint.Zero && grabbed.ToInt64() != target.Window.Handle)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Nothing moved: another window came in front of '{target.Window.Title}'.");

                if (!MoveMouseAbsolute(step.X.Value, step.Y.Value) || !SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTDOWN))
                    return InputBlocked(index, step.Kind);
                try
                {
                    await Task.Delay(16, ct);
                    const int dragSteps = 7;
                    for (var s = 1; s <= dragSteps; s++)
                    {
                        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                        var ix = step.X.Value + (int)Math.Round((step.ToX.Value - step.X.Value) * (s / (double)dragSteps));
                        var iy = step.Y.Value + (int)Math.Round((step.ToY.Value - step.Y.Value) * (s / (double)dragSteps));
                        if (!MoveMouseAbsolute(ix, iy))
                            return InputBlocked(index, step.Kind);
                        await Task.Delay(7, ct);
                    }
                    await Task.Delay(16, ct);
                }
                finally
                {
                    SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTUP);
                }
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok");
            }

            case ActionKind.DrawPath:
            {
                if (step.Points is not { Count: >= 2 and <= 64 } pts)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "DrawPath requires between 2 and 64 points.");

                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                if (target.Window is not null && LiveElementReader.RootWindowAt(pts[0].X, pts[0].Y) is var startWin && startWin != nint.Zero && startWin.ToInt64() != target.Window.Handle)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Nothing drawn: another window came in front of '{target.Window.Title}'.");

                if (!MoveMouseAbsolute(pts[0].X, pts[0].Y) || !SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTDOWN))
                    return InputBlocked(index, step.Kind);
                try
                {
                    await Task.Delay(16, ct);
                    var stepIndex = 0;
                    // A program that is busy drawing only sees where the pen is when it next looks. It has to see the places that were asked for, or a corner is cut off.
                    var asked = pts.ToHashSet();
                    foreach (var pt in Stroke.Through(pts).Skip(1))
                    {
                        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                        var midWin = LiveElementReader.RootWindowAt(pt.X, pt.Y);
                        if (target.Window is not null && midWin != nint.Zero && midWin.ToInt64() != target.Window.Handle)
                        {
                            var other = WindowEnumerator.GetWindowInfo(midWin, config);
                            if (other is { IsPrivacyExcluded: true } or { IsElevated: true } || (other is not null && IsOwnWindow?.Invoke(other) == true))
                                return new ActionStepOutcome(index, step.Kind, false, false, true, "hard_blocked", $"Stopped drawing: '{other.Title}' is a window Windfall keeps its hands off.");
                            return new ActionStepOutcome(index, step.Kind, false, false, false, "covered", $"Stopped drawing: another window came in front of '{target.Window.Title}'.");
                        }
                        if (!MoveMouseAbsolute(pt.X, pt.Y))
                            return InputBlocked(index, step.Kind);
                        if (asked.Contains(pt)) await Task.Delay(24, ct);
                        else if (++stepIndex % 2 == 0) await Task.Delay(1, ct);
                    }
                }
                finally
                {
                    SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTUP);
                }
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Drew path through {pts.Count} points.");
            }

            case ActionKind.FocusWindow:
            {
                var hWnd = FindTargetWindowHandle(step.WindowHandle, step.AppOrTitle, config);
                if (hWnd == nint.Zero)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "window_not_found", $"Could not find open window '{step.AppOrTitle}'.");

                return await FocusAndCheckAsync(index, step.Kind, hWnd, "ok", config, ct);
            }

            case ActionKind.OpenOrFocusApp:
            {
                var hint = step.TargetName ?? step.AppOrTitle ?? string.Empty;
                var existing = FindTargetWindowHandle(step.WindowHandle, hint, config);
                var isStarted = existing == nint.Zero;
                var focus = isStarted ? await LaunchAsync(index, step, hasFollowUp, config, ct) : await FocusAndCheckAsync(index, step.Kind, existing, "focused_existing", config, ct);
                if (focus is { Executed: true, Verified: true } && step.OpenNewTabIfRunning && WindowEnumerator.GetForegroundWindowInfo(config) is { IsPrivacyExcluded: false } front)
                {
                    // It says where the cursor is a moment after it has come. A program that has just started brings back what was open in it the last time.
                    // Only an editor is waited for until it has its text. A browser or a spreadsheet has none to wait for.
                    LiveElement? field = null;
                    if (RiskPolicyEngine.IsTextEditor(front)) await WaitForAsync(() => (field = LiveElementReader.Focused(250)) is { } now && RiskPolicyEngine.HoldsWholeTexts(front, now.Node), isStarted ? 3000 : 800, ct);
                    else field = await CursorAsync(front, ct);
                    if (IsBlankDocument(front, field) || (isStarted && (field is null || !RiskPolicyEngine.HoldsWholeTexts(front, field.Node)))) return focus;
                    if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
                    if (!SendKeyCombo("ctrl+n")) return InputBlocked(index, step.Kind);
                    await NewDocumentAsync(front, ct);
                }
                return focus;
            }

            case ActionKind.LaunchApp:
                return await LaunchAsync(index, step, hasFollowUp, config, ct);

            case ActionKind.SnapWindow:
            {
                if (step.Snap is null)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "Snap position is required.");

                var hWnd = !string.IsNullOrWhiteSpace(step.AppOrTitle) || step.WindowHandle is > 0
                    ? FindTargetWindowHandle(step.WindowHandle, step.AppOrTitle, config)
                    : NativeMethods.GetForegroundWindow();

                if (hWnd == nint.Zero)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "window_not_found", $"Window '{step.AppOrTitle}' not found.");

                var ok = WindowEnumerator.SnapWindowToMonitor(hWnd, step.Snap.Value);
                return new ActionStepOutcome(index, step.Kind, ok, false, false, ok ? "ok" : "snap_failed", $"Snapped {step.Snap}.");
            }

            case ActionKind.WaitMs:
            {
                var asked = Math.Clamp(step.TimeoutMs ?? 120, 10, 10000);
                var sw = Stopwatch.StartNew();
                // What the click brought up counts as a change only when the assistant looks next. A step that follows blindly gets its time, unless something is seen to happen in it.
                var hasChanged = !hasFollowUp && previous is { Verified: true } && IsClick(previous.Kind);
                // A wait that follows no step is for something that goes on by itself, such as a download, and is as long as was asked for.
                var followsAStep = previous is { Kind: not (ActionKind.WaitMs or ActionKind.WaitUiChange) };
                return await ScreenWait.UntilSettledAsync(asked, hasChanged, isLookNext && followsAStep, () => CheckInterrupted(), ct, saw) switch
                {
                    ScreenWait.Ending.StoodStill => new ActionStepOutcome(index, step.Kind, true, false, false, "settled", $"The window stood still after {sw.ElapsedMilliseconds} ms."),
                    ScreenWait.Ending.NothingSeen => new ActionStepOutcome(index, step.Kind, true, false, false, "nothing_seen", $"The window in front did not change in {sw.ElapsedMilliseconds} ms, so the wait ended early. Look before doing anything over again; wait once more if it is still at work."),
                    _ => new ActionStepOutcome(index, step.Kind, true, false, false, "ok")
                };
            }

            case ActionKind.WaitUiChange:
            {
                var timeout = Math.Clamp(step.TimeoutMs ?? 1200, 80, 8000);
                var sw = Stopwatch.StartNew();
                return await ScreenWait.UntilChangedAsync(timeout, () => CheckInterrupted(), ct)
                    ? new ActionStepOutcome(index, step.Kind, true, false, false, "changed", $"The window changed after {sw.ElapsedMilliseconds} ms.", null, true)
                    : new ActionStepOutcome(index, step.Kind, true, false, false, "timeout_no_change", $"Nothing changed within {timeout} ms.", null, false);
            }

            default:
                return new ActionStepOutcome(index, step.Kind, false, false, false, "unsupported", $"Unsupported action {step.Kind}.");
        }
    }

    private async Task<ActionStepOutcome> DescribeClickAsync(
        int index, ActionKind kind, UiElementNode pressed, ClickWatch watch, string okStatus, string? detail, CancellationToken ct)
    {
        var name = pressed.Name.Length > 0 ? $"'{pressed.Name}'" : "there";
        var sees = watch.SawChangeAsync(ct);
        // The press has to have arrived. After that the user can need the buttons of Windfall's own window again.
        await Task.WhenAny(sees, Task.Delay(60, ct));
        StandBack?.Invoke();
        return await sees switch
        {
            true => new ActionStepOutcome(index, kind, true, false, false, okStatus, detail ?? (watch.PutCursor ? $"Clicked {name}; the cursor was put there." : $"Clicked {name}; {WindowChanged}."), pressed.Bounds),
            false => new ActionStepOutcome(index, kind, true, false, false, "no_visible_change",
                $"Clicked {name}, but nothing changed on the screen.{SeenInstead(pressed, pressed.Bounds.CenterX, pressed.Bounds.CenterY)} Look before clicking again.", pressed.Bounds, false),
            null => new ActionStepOutcome(index, kind, true, false, false, okStatus, detail ?? $"Clicked {name}; the window was not in view or only came forward, so the result was not seen.", pressed.Bounds)
        };
    }

    private async Task<ActionStepOutcome> PhysicalClickAsync(
        int index, ActionKind kind, UiElementNode el, WindowInfo? window, bool right, bool twice, ClickWatch watch, WindfallConfig config, CancellationToken ct)
    {
        await PreviewPhysicalClickAsync(el.Bounds, $"{(twice ? "Double-click" : right ? "Right-click" : "Click")} '{el.Name}'", config, ct);
        if (CheckInterrupted()) return InterruptedOutcome(index, kind);

        var handle = _registry.GetHandle(el.Id);
        if (el.IsOffscreen && handle is not null && UiTreeInspector.ScrollTo(handle) is { } nowAt) el = el with { Bounds = nowAt, IsOffscreen = false };
        for (var hasMoved = false; ; hasMoved = true)
        {
            // Beside its window there is something else, and that would get the click.
            if (el.IsOffscreen && handle is not null && LiveElementReader.TopWindowOf(handle) is var its && its != nint.Zero && !WindowEnumerator.GetAccurateWindowBounds(its).Contains(el.Bounds.CenterX, el.Bounds.CenterY))
                return new ActionStepOutcome(index, kind, false, false, false, "out_of_sight", $"Nothing clicked: '{Label(el)}' is out of sight, and could not be scrolled to.", el.Bounds);
            if (await ExposeAsync(el, handle, window, ct) is { } covered)
                return new ActionStepOutcome(index, kind, false, false, false, "covered", covered, el.Bounds);
            if (!MoveMouseAbsolute(el.Bounds.CenterX, el.Bounds.CenterY))
                return InputBlocked(index, kind);
            if (InTheWay(el, el.Bounds.CenterX, el.Bounds.CenterY) is { } inTheWay)
                return new ActionStepOutcome(index, kind, false, false, false, "covered", inTheWay, el.Bounds);
            // It says itself that it is out of sight, and some that say so are not. What lies in its place tells.
            if (el.IsOffscreen && handle is not null && !LiveElementReader.IsAt(handle, el.Bounds.CenterX, el.Bounds.CenterY))
                return new ActionStepOutcome(index, kind, false, false, false, "out_of_sight", $"Nothing clicked: '{Label(el)}' is out of sight, and could not be scrolled to.", el.Bounds);
            if (handle is null) break;
            // A menu can have closed since, and a page can have moved on. What is there instead has not been judged.
            var still = _registry.Check(el.Id);
            if (still.State != ElementState.Present)
                return new ActionStepOutcome(index, kind, false, false, false, "element_gone", $"Nothing clicked: '{Label(el)}' is no longer there.", el.Bounds);
            if (still.Now is not { Bounds: var at, IsOffscreen: var isAway } || at.Contains(el.Bounds.CenterX, el.Bounds.CenterY)) break;
            if (hasMoved)
                return new ActionStepOutcome(index, kind, false, false, false, "element_gone", $"Nothing clicked: '{Label(el)}' is moving. Look again when it stands still.", el.Bounds);
            el = el with { Bounds = at, IsOffscreen = isAway };
        }
        if (!SendMouseClick(right, twice))
            return InputBlocked(index, kind);
        return !right && !twice && handle is not null && el.ControlType == "TreeItem" && ElementRegistry.IsOfWindows(handle) &&
            (el.Capabilities.HasFlag(UiaCapabilities.Toggle) || (el.Capabilities.HasFlag(UiaCapabilities.SelectionItem) && el.State?.Contains("selected") != true))
            ? await SetInTreeAsync(index, kind, el, handle, window, ct)
            : await DescribeClickAsync(index, kind, el, watch, "ok_sendinput", null, ct);
    }

    /// <summary>
    /// The box of a line in a tree lies beside its name. In some trees a click on the name sets it, and in others that only marks the line. The space bar sets it in both.
    /// A line that is one of several to choose from says that it is selected only when it is the one chosen, and any other line as soon as it has been clicked.
    /// </summary>
    private async Task<ActionStepOutcome> SetInTreeAsync(int index, ActionKind kind, UiElementNode el, AutomationElement handle, WindowInfo? window, CancellationToken ct)
    {
        var hasBox = el.Capabilities.HasFlag(UiaCapabilities.Toggle);
        var before = hasBox ? el.State?.Split(',')[0] : "not selected";
        string? now = null;
        bool Changed() => (now = hasBox ? LiveElementReader.TickOf(handle) : LiveElementReader.IsPicked(handle) ? "selected" : before) is not null && now != before;
        // A question can come up first. Then it is the user's turn, and no key is pressed.
        bool IsStillHere() => window is null || NativeMethods.GetForegroundWindow().ToInt64() == window.Handle;

        var changed = await WaitForAsync(Changed, 350, ct);
        if (!changed && IsStillHere() && LiveElementReader.Focused(250) is { } focused && (LiveElementReader.IsSameOrInside(focused.Handle, handle) || LiveElementReader.IsSameOrInside(handle, focused.Handle)))
        {
            if (CheckInterrupted()) return InterruptedOutcome(index, kind);
            if (SendKeyCombo("space")) changed = await WaitForAsync(Changed, 500, ct);
        }
        return changed ? new ActionStepOutcome(index, kind, true, false, false, "ok_sendinput", $"'{Label(el)}' is now {now}.", el.Bounds, true)
            : IsStillHere() ? new ActionStepOutcome(index, kind, true, false, false, "not_confirmed", $"Clicked '{Label(el)}', but it is still {now ?? before}.", el.Bounds, false)
            : new ActionStepOutcome(index, kind, true, false, false, "ok_sendinput", $"Clicked '{Label(el)}', and another window came up.", el.Bounds);
    }

    private string HowItIs(string? pattern, UiElementNode el) => pattern switch
    {
        "SelectionItemPattern" => "selected",
        _ => State(_registry.GetHandle(el.Id)) ?? (pattern == "ExpandCollapsePattern" ? "closed" : "changed")
    };

    // What was pressed can have gone away with it.
    private static string? State(AutomationElement? handle)
    {
        try { return handle is null ? null : LiveElementReader.ReadNode(handle).State; }
        catch (Exception ex) when (ex is ElementNotAvailableException or ExternalException or InvalidOperationException) { return null; }
    }

    /// <summary>Makes sure a mouse click at the control lands in the window that actually holds it (including an open popup or menu) and not in one lying on top.</summary>
    private static async Task<string?> ExposeAsync(UiElementNode el, AutomationElement? handle, WindowInfo? window, CancellationToken ct)
    {
        var host = handle is not null ? LiveElementReader.TopWindowOf(handle) : nint.Zero;
        var expected = host != nint.Zero ? host : window is { Handle: > 0 } ? new nint(window.Handle) : nint.Zero;
        if (expected == nint.Zero)
            return null;
        bool IsOnTop()
        {
            var front = LiveElementReader.RootWindowAt(el.Bounds.CenterX, el.Bounds.CenterY);
            return front == expected || (front != nint.Zero && !LiveElementReader.IsBehind(expected, front, el.ControlType));
        }
        if (IsOnTop())
            return null;
        // A menu that something else is brought forward beside closes, and then there is another thing in its place.
        if (el.ControlType == "MenuItem" && Islands.IsMenuWindow(expected)) return $"Nothing clicked: '{Label(el)}' is covered by another window.";

        WindowEnumerator.FocusWindow(expected);
        return await WaitForAsync(IsOnTop, 400, ct) ? null : $"Nothing clicked: '{Label(el)}' is covered by another window.";
    }

    /// <summary>A banner or a pop-up in the same window can lie over the control. Its own button has not been judged, so it is not clicked.</summary>
    private string? InTheWay(UiElementNode el, int x, int y) =>
        el.Id > 0 && _registry.GetHandle(el.Id) is { } handle && LiveElementReader.InTheWayOf(handle, x, y) is { } other
            ? $"Nothing clicked: '{Label(other.Node)}' lies on top of '{Label(el)}'."
            : null;

    /// <summary>Why a click or a text did not arrive, when that is to be seen: something without a button of its own there, such as a dialog, lies over the control.</summary>
    private string SeenInstead(UiElementNode el, int x, int y) =>
        el.Id > 0 && _registry.GetHandle(el.Id) is { } handle && LiveElementReader.SeenInsteadOf(handle, x, y) is { } other && other != el.Name
            ? $" What lies there is '{(other.Length > 80 ? other[..80].TrimEnd() + "…" : other)}'."
            : string.Empty;

    /// <summary>Where to scroll when the step does not say: where the pointer is, if that is in the window and below its toolbars, otherwise the middle of the window.</summary>
    private static (int? X, int? Y) ScrollPlace(WindowInfo? window)
    {
        if (window is null || window.Bounds.IsEmpty) return (null, null);
        var inside = window.Bounds;
        if (NativeMethods.GetCursorPos(out var at) && inside.Contains(at.X, at.Y) && at.Y > inside.Y + (inside.Height / 4) && LiveElementReader.RootWindowAt(at.X, at.Y).ToInt64() == window.Handle)
            return (null, null);
        return (inside.CenterX, inside.CenterY);
    }

    /// <summary>Win+R, and which window it was that came. What is written there is judged when it is about to start.</summary>
    private static async Task<ActionStepOutcome> OpenRunBoxAsync(int index, ActionStep step, CancellationToken ct)
    {
        // One that was just closed with Esc can still be in front.
        if (RunBox.Is(NativeMethods.GetForegroundWindow())) await Task.Delay(150, ct);
        var before = NativeMethods.GetForegroundWindow();
        if (NativeMethods.IsWindowVisible(before) && RunBox.Is(before)) return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", "The Run box is open already.", null, true);
        if (!SendKeyCombo("win+r")) return InputBlocked(index, step.Kind);
        var came = nint.Zero;
        var opened = await WaitForAsync(() => (came = NativeMethods.GetForegroundWindow()) != nint.Zero && came != before && NativeMethods.IsWindowVisible(came) && WindowEnumerator.GetWindowTitle(came).Length > 0, 2000, ct);
        if (!opened) return new ActionStepOutcome(index, step.Kind, false, false, false, "window_not_seen", "Pressed Win+R, but the Run box did not come.", null, false);
        RunBox.Came(came, before);
        // It is there a moment before the cursor is in it, and what is asked about the next step is asked about where the cursor is.
        await WaitForAsync(() => LiveElementReader.Focused(300) is { } now && now.TopWindow == came && AcceptsText(now), 1000, ct);
        return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"'{WindowEnumerator.GetWindowTitle(came)}' is open. Text that ends with a line break runs at once.", null, true);
    }

    /// <summary>Types the text. A line break at the end of it is the Enter key, pressed once the text is in place.</summary>
    private async Task<ActionStepOutcome> TypeAsync(int index, ActionStep step, Target target, WindfallConfig config, CancellationToken ct)
    {
        if (target is { Context.RunBox: { } box, Window: { } window }) return WriteInRunBox(index, step, box, new nint(window.Handle));
        // Text has no place in a slider, and a click to put the cursor there would move it.
        if (target.Element is { ControlType: "Slider" } slider)
        {
            var (stands, say) = _registry.SetSlider(slider.Id, step.EffectiveText.Trim()) ?? (null, "cannot be set to a number. Select it and use the arrow keys, or drag it.");
            if (stands is not null) VirtualCursorHandler?.Invoke(slider.Bounds, $"Set '{slider.Name}'", true);
            return new ActionStepOutcome(index, step.Kind, stands is not null, false, false, stands switch { null => "invalid_args", true => "ok_direct_uia", _ => "not_confirmed" }, $"{(stands is null ? "Nothing done: " : "")}'{Label(slider)}' {say}", slider.Bounds, stands);
        }
        if (TwiceEnded(step.EffectiveText, target.Window?.ProcessName) is not { } about) return await TypeAndEnterAsync(index, step, target, config, ct);

        var meant = step.EffectiveText.Trim();
        var field = target.Element is { Id: > 0 } el ? _registry.GetHandle(el.Id) : LiveElementReader.Focused()?.Handle;
        var shown = field is null ? null : LiveElementReader.ReadText(field, 260, out _);
        var file = shown is null ? null : NameBox.FileOf(new nint(target.Window!.Handle), shown);
        if (file is null || NameBox.HiddenEnding(shown!, file) is not { } ending)
        {
            // When the file is known, its box shows the whole name. What the setting says is only a guess about what the window shows.
            var typed = await TypeAndEnterAsync(index, step, target, config, ct);
            return typed.Executed && file is null && HidesEndings() ? typed with { Detail = $"{typed.Detail} {about}" } : typed;
        }

        var written = NameBox.Without(meant, ending);
        var hasEnter = RiskPolicyEngine.EndsWithEnter(step.EffectiveText);
        var done = await TypeAndEnterAsync(index, step with { Text = hasEnter ? written + "\n" : written, Value = null }, target, config, ct);
        if (!done.Executed) return done;
        if (!hasEnter) return done with { Detail = $"{done.Detail} Windows hides file endings here and keeps {ending} by itself, so '{written}' was written. With Enter the file is called '{meant}'." };

        var renamed = Path.Combine(Path.GetDirectoryName(file)!, written + ending);
        // A file with the new name may have been there all along. Then Windows asks, and nothing has got a new name yet.
        var isSame = file.Equals(renamed, StringComparison.OrdinalIgnoreCase);
        var isThere = await WaitForAsync(() => File.Exists(renamed) && (isSame || !File.Exists(file)), 1500, ct);
        return done with
        {
            Verified = isThere,
            Detail = isThere
                ? $"The file is now called '{written}{ending}'. Windows hides file endings here, so the screen shows '{written}'." +
                  (written == meant ? $" It keeps {ending}: what kind of file it is does not change with its name." : "")
                : $"Wrote '{written}' as the name ({ending} is hidden, and Windows keeps it), but the file is still called '{Path.GetFileName(file)}'. Windows may be asking something: look at the window."
        };
    }

    /// <summary>Writes a command in the box that Win+R opens, and starts it when the text has a line break at the end. Only what was judged is started, word for word.</summary>
    private ActionStepOutcome WriteInRunBox(int index, ActionStep step, RunBoxText before, nint box)
    {
        ActionStepOutcome Not(string status, string why) => new(index, step.Kind, false, false, false, status, why, null, false);
        var command = step.EffectiveText.Trim();
        if (command.IndexOfAny(['\n', '\r']) >= 0) return Not("invalid_args", "Nothing typed: the Run box takes one line.");
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (NativeMethods.GetForegroundWindow() != box) return Not("wrong_window", "Nothing typed: another window came in front of the Run box.");
        if (command.Length > 0 && !RunBox.Write(box, command))
            return RunBox.Read(box)?.Text is { Length: > 0 } took && took.Length < command.Length && command.StartsWith(took, StringComparison.Ordinal)
                ? Not("cut_short", $"The Run box took only the first {took.Length} of {command.Length} characters, and nothing was started. This has to be done somewhere else.")
                : Not("text_not_seen", "The text does not show in the Run box. Look at it before trying again.");
        if (step.EffectiveText.IndexOfAny(['\n', '\r']) < 0) return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"The Run box now holds \"{command}\". Press Enter to start it.", null, true);

        if (command.Length == 0 && RunBox.Read(box)?.Text != before.Text) return Not("not_the_same", "Enter was not pressed: the Run box holds something else now.");
        if (NativeMethods.GetForegroundWindow() != box) return Not("wrong_window", "Enter was not pressed: another window came in front of the Run box.");
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        return SendKeyCombo("enter") ? new ActionStepOutcome(index, step.Kind, true, false, false, "ok", "Wrote the command in the Run box and pressed Enter.") : InputBlocked(index, step.Kind);
    }

    /// <summary>A file called "a" on the screen is often "a.txt", since Windows leaves the ending out. Given the name "b.txt", it becomes "b.txt.txt", and the screen says "b.txt".</summary>
    internal static string? TwiceEnded(string name, string? program) =>
        "explorer".Equals(program, StringComparison.OrdinalIgnoreCase) && name.Trim().IndexOfAny(['\\', '/', ':', '*']) < 0 && Path.GetExtension(name.Trim()) is { Length: > 1 and < 6 } ending
            ? $"Windows hides file endings on this computer. If this gave a file its name, it may now end with {ending}{ending}: look at its properties, or name it without the ending." : null;

    private static bool HidesEndings()
    {
        try
        {
            using var settings = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
            return settings?.GetValue("HideFileExt") is not 0;
        }
        catch (Exception ex) when (ex is System.Security.SecurityException or IOException or UnauthorizedAccessException) { return false; }
    }

    private async Task<ActionStepOutcome> TypeAndEnterAsync(int index, ActionStep step, Target target, WindfallConfig config, CancellationToken ct)
    {
        if (!RiskPolicyEngine.EndsWithEnter(step.EffectiveText)) return await TypeTextAsync(index, step, target, config, ct);

        var typed = await TypeTextAsync(index, step with { Text = step.EffectiveText.TrimEnd(), Value = null }, target, config, ct, thenEnter: true);
        // A choice or a date has been set without typing. As with a slider, there is nothing for Enter to set going.
        if (!typed.Executed || typed.Verified == false || typed.Status == "ok_direct_uia") return typed;
        var (unsent, nothing) = await PressEnterAsync(index, step, target, config, judgedInField: false, ct);
        return unsent is { Status: "wrong_window" or "focus_moved" } ? unsent with { Detail = $"{typed.Detail} {unsent.Detail}", TargetBounds = typed.TargetBounds }
            : unsent is not null ? unsent
            : nothing is null ? typed with { Detail = $"{typed.Detail} Then pressed Enter." }
            : typed with { Status = "no_visible_change", Detail = $"{typed.Detail} {nothing}", Verified = false };
    }

    /// <summary>Presses Enter. In a field with a single line that is to set something going, so it is told when nothing came of it.</summary>
    /// <param name="judgedInField">What was judged is an Enter in a field, and not on a button.</param>
    /// <returns>Why it was not pressed, or what to say when nothing came of it.</returns>
    private async Task<(ActionStepOutcome? Unsent, string? Nothing)> PressEnterAsync(int index, ActionStep step, Target target, WindfallConfig config, bool judgedInField, CancellationToken ct)
    {
        (ActionStepOutcome?, string?) Not(string status, string why) => (new(index, step.Kind, false, false, false, status, $"Enter was not pressed: {why}", null, false), null);
        var has = LiveElementReader.Focused(250);
        var field = has is { Node: { ControlType: "Edit", IsPassword: false } } ? has : null;
        var look = field is null ? null : ScreenWait.Look.Now();
        var text = field is null ? null : LiveElementReader.ReadText(field.Handle, 1024, out _);

        // The looks above take a moment, and another window or a button can have got the keyboard since. Nothing comes between this and the key.
        if (field is not null) has = LiveElementReader.Focused(250);
        if ((judgedInField || field is not null) && has is not null && has.Node.ControlType != "Edit") return Not("focus_moved", "the cursor is no longer in the field.");
        if (InFrontOfTarget(target, config) is { } moved) return Not("wrong_window", $"another window came in front. {moved}");
        if (CheckInterrupted()) return (InterruptedOutcome(index, step.Kind), null);
        if (!SendKeyCombo("enter")) return (InputBlocked(index, step.Kind), null);
        // Where no picture could be taken, or the field does not say what is in it, nothing is known.
        if (look?.Frame is null || text is null || await ScreenWait.DiffersWithinAsync(look, 700, ct) || LiveElementReader.ReadText(field!.Handle, 1024, out _) != text) return (null, null);
        return (null, "Pressed Enter, but nothing changed in the window. If the field is a setting, it may be saved only when the field is left: press Tab, then look whether it was.");
    }

    /// <param name="thenEnter">Enter comes next, so the field must have the keyboard and not only the text.</param>
    private async Task<ActionStepOutcome> TypeTextAsync(int index, ActionStep step, Target target, WindfallConfig config, CancellationToken ct, bool thenEnter = false)
    {
        var text = step.EffectiveText;
        var targetEl = target.Element;
        var handle = targetEl is { Id: > 0 } ? _registry.GetHandle(targetEl.Id) : null;
        if ((handle ?? (targetEl is null ? LiveElementReader.Focused()?.Handle : null)) is { } at && await SetWithoutTextAsync(index, step, target, at, config, ct) is { } set) return set;

        // A 7 in a field for a number that says 1 is 7, and not 71.
        var isNumber = targetEl is { ControlType: "Spinner" } && handle is not null && double.TryParse(text.Trim().Replace(',', '.'), System.Globalization.CultureInfo.InvariantCulture, out _);
        // Before the click that would put the cursor in it.
        if (!step.InTheirText && targetEl is not null && handle is not null && target.Window is { } its && HoldsTheirs(its, new LiveElement(targetEl, handle, new nint(its.Handle))) is { } holds)
            return LeftAlone(index, step, its, holds, targetEl.Bounds);
        // Setting the value directly replaces all of it, so it is used only for an empty field. A web page's own editor is written
        // to with real keys, since the page is not told when its value is set from outside. Some fields of Windows do not tell their program either.
        if (step.Kind == ActionKind.SetValueOrType && !thenEnter && targetEl is not null && handle is not null && (!step.ClearFirst || isNumber) &&
            !LiveElementReader.IsWebRichEditor(handle) && !LiveElementReader.IsSetInSilence(handle) &&
            (isNumber || LiveElementReader.ReadText(handle, 64, out _) is "") &&
            _registry.TrySetValueDirect(targetEl.Id, text) &&
            await WaitForAsync(() => SameText(LiveElementReader.ReadText(handle, text.Length + 64, out _), text), 300, ct))
        {
            if (!LiveElementReader.IsWebRichEditor(handle))
            {
                VirtualCursorHandler?.Invoke(targetEl.Bounds, $"Set '{targetEl.Name}'", true);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_direct_uia", $"'{Label(targetEl)}' now holds the text.", targetEl.Bounds, true);
            }
            // It turned out to be an editor once it had contents: write it again in a way the page notices.
            step = step with { ClearFirst = true };
        }
        else if (isNumber && step.Kind == ActionKind.SetValueOrType && LiveElementReader.ReadText(handle!, 64, out _) is { Length: > 0 }) step = step with { ClearFirst = true };

        if (targetEl is not null && !targetEl.Bounds.IsEmpty)
        {
            if (await FocusFieldAsync(step, targetEl, handle, target.Window, ct) is { } problem)
                return new ActionStepOutcome(index, step.Kind, false, false, false, "focus_failed", problem, targetEl.Bounds);
        }
        else if (InFrontOfTarget(target, config) is { } moved)
        {
            return new ActionStepOutcome(index, step.Kind, false, false, false, "wrong_window", moved);
        }
        else if (targetEl is not null && !(handle is not null && _registry.TryFocusDirect(targetEl.Id) && await WaitForAsync(() => LiveElementReader.Focused() is { } has && LiveElementReader.IsSameOrInside(has.Handle, handle), 200, ct)))
        {
            // It has no place on the screen, so nobody can see whether the text ends up in it.
            return new ActionStepOutcome(index, step.Kind, false, false, false, "focus_failed", $"Nothing typed: '{Label(targetEl)}' is not on the screen right now. Scroll to it, or read the window again.");
        }

        // The last look before anything is typed: whatever has the keyboard now is what gets the text.
        var field = await CursorAsync(target.Window, ct);
        var front = new nint(target.Window?.Handle ?? 0);
        var known = field?.Node ?? OldControls.FieldInUse(front);
        if (known is null && !target.Context.FocusUnknown)
        {
            await Task.Delay(120, ct);
            field = LiveElementReader.Focused();
            known = field?.Node ?? OldControls.FieldInUse(front);
            if (known is null)
                return new ActionStepOutcome(index, step.Kind, false, false, false, "focus_unknown", "Nothing typed: the program stopped saying where the cursor is.", targetEl?.Bounds);
        }
        if (known is not null && RiskPolicyEngine.IsPasswordTarget(known))
            return new ActionStepOutcome(index, step.Kind, false, false, true, "hard_blocked", "Nothing typed: the cursor is in a password or secret field. Fill it in yourself.", known.Bounds);
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (field is not null && target.Window is { } window && HoldsTheirs(window, field) is { } theirs)
        {
            if (!step.InTheirText) return LeftAlone(index, step, window, theirs, targetEl?.Bounds);
            if (!step.ClearFirst && !await SpareMarkedAsync(window, field, ct)) return InputBlocked(index, step.Kind);
        }

        if (step.ClearFirst)
        {
            // Ctrl+A and Backspace select and delete files or mails when they land outside a text field.
            if (known is null || (field is not null && !AcceptsText(field)))
                return new ActionStepOutcome(index, step.Kind, false, false, false, "not_a_text_field", "Nothing typed: the cursor is not in a text field, so its contents cannot be replaced.", targetEl?.Bounds);
            SendKeyCombo("ctrl+a");
            await Task.Delay(22, ct);
            SendKeyCombo("backspace");
            await Task.Delay(22, ct);
        }

        const int readLimit = 20000;
        var cutBefore = false;
        var before = field is null ? null : LiveElementReader.ReadText(field.Handle, readLimit, out cutBefore);
        var look = before is null ? null : ScreenWait.Look.Now();

        // What a terminal writes while it starts is its own, and no sign that it has taken anything in.
        var seen = Squeeze(text);
        var isStarting = before is not null && RiskPolicyEngine.IsTerminal(target.Window, field!.Node) &&
            (Squeeze(before).Length == 0 || (target.Window?.Handle == _started.Window && Environment.TickCount64 - _started.At < 10_000));
        var stands = before;

        bool? Arrived()
        {
            if (field is null || before is null) return null;
            stands = LiveElementReader.ReadText(field.Handle, readLimit, out var cut);
            if (stands is null) return null;
            // A line break alone has nothing in it that can be found again.
            if (stands != before && (seen.Length > 0 ? Squeeze(stands).Contains(seen, StringComparison.Ordinal) : !isStarting)) return true;
            if (cut || cutBefore) return null;
            return stands == before || (isStarting && seen.Length > 0 && !ShowsSomeOf(stands, text)) ? false : null;
        }

        // Pasted text is not taken by the hours of a timer, nor by a name that is being changed while another program looks at the clipboard. With keys it is. Only a
        // short one that nothing at all came of, and only in a field for text: in a list of mails every letter is a command. A browser takes what is pasted, only sometimes late.
        var canUseKeys = text.Length is > 1 and <= 60 && text.IndexOfAny(['\n', '\r', '\t']) < 0 && field is not null && look?.Frame is not null && LiveElementReader.MayTakeText(field.Node) && AcceptsText(field) && !IsInWebPage(field);

        // One that has only just opened takes in what was typed when it is ready. Where something has happened, all of it is over and the text still is not there, it will not come.
        async Task<bool> SettledAsync()
        {
            if (await WaitForAsync(() => Arrived() == true, 500, ct)) return true;
            var waiting = Stopwatch.StartNew();
            var stood = before;
            long? moved = null;
            long nextLook = 0;
            ScreenWait.Look? spare = null;
            return await WaitForAsync(() =>
            {
                var arrived = Arrived();
                if (CheckInterrupted() || arrived == true) return true;
                if (isStarting && arrived == false) return false;
                var at = waiting.ElapsedMilliseconds;
                if (stands != stood) (stood, moved) = (stands, at);
                else if (moved is null && at >= nextLook)
                {
                    nextLook = at + 60;
                    if ((spare = ScreenWait.Look.Now(spare)).DiffersFrom(look!)) moved = at;
                }
                return moved is { } since ? at - since > 700 : canUseKeys && at > 1500 && IsAnswering(front);
            }, 3500, ct) && Arrived() == true;
        }

        var readable = before is not null;
        Task<bool>? settled = null;
        if (!await SendUnicodeTextAsync(text, readable ? () => settled ??= SettledAsync() : null, CheckInterrupted, ct))
            return CheckInterrupted() ? InterruptedOutcome(index, step.Kind) : InputBlocked(index, step.Kind);

        if (readable) await (settled ?? SettledAsync());
        if (settled is not null && canUseKeys && Arrived() == false && !CheckInterrupted() && InFrontOfTarget(target, config) is null && IsAnswering(front) &&
            LiveElementReader.Focused() is { } still && LiveElementReader.IsSameOrInside(still.Handle, field!.Handle) && !RiskPolicyEngine.IsPasswordTarget(still.Node) && !ScreenWait.Look.Now().DiffersFrom(look!))
        {
            canUseKeys = false;
            if (!await SendUnicodeTextAsync(text, null, CheckInterrupted, ct)) return CheckInterrupted() ? InterruptedOutcome(index, step.Kind) : InputBlocked(index, step.Kind);
            // What was pasted can have come after all, only late.
            if (await SettledAsync() && !Squeeze(before!).Contains(seen, StringComparison.Ordinal) && Squeeze(stands!).Contains(seen + seen, StringComparison.Ordinal))
                return new ActionStepOutcome(index, step.Kind, false, false, false, "text_differs", "The text stands there twice: the program was slow to take it in. Clear the field and write it again.", targetEl?.Bounds, false);
        }
        var where = field is { Node.Name.Length: > 0 } ? $"'{field.Node.Name}'" : $"'{target.Window?.Title}'";
        var arrived = Arrived();
        if (arrived == null && readable && Held() is int took)
        {
            // A slow program may still be taking the text in.
            await Task.Delay(350, ct);
            arrived = Arrived();
            if (arrived == null && Held() == took) return new ActionStepOutcome(index, step.Kind, false, false, false, "cut_short", $"Only the first {took} of {text.Length} characters are in {where}: it takes no more.", targetEl?.Bounds, false);
        }
        if (arrived == false && look is not null)
        {
            // Some programs tell about another field than the one the text went to, or tell nothing of what is in it. The field that has the keyboard now is asked, and then the screen.
            // Only in the same window: when another one has come in front, the text is not where it was meant to be.
            var now = ScreenWait.Look.Now();
            if (now.Front == look.Front && now.Front != nint.Zero && WindowEnumerator.GetWindowInfo(now.Front, config) is { IsPrivacyExcluded: false })
            {
                if (LiveElementReader.Focused(400) is { } other && other.TopWindow == now.Front && !RiskPolicyEngine.IsPasswordTarget(other.Node) &&
                    seen.Length > 0 && LiveElementReader.ReadText(other.Handle, readLimit, out _) is { } there && Squeeze(there).Contains(seen, StringComparison.Ordinal))
                    (arrived, where) = (true, other.Node.Name.Length > 0 ? $"'{other.Node.Name}'" : where);
                else if (!isStarting && now.DiffersFrom(look))
                    arrived = null;
            }
        }
        if (arrived is null && stands is not null && !cutBefore && !RiskPolicyEngine.IsTerminal(target.Window, field!.Node) &&
            KeyWriter.CameThrough(Squeeze(before!), Squeeze(stands), seen) is { } share and < 0.9)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "text_differs",
                $"Typed {text.Length} characters in {where}, but only about {share * 100:F0} % of them stand there in the right order: the program mixed them up, or wrote them its own way. Read the field. If it is wrong, clear it and write the text again.", targetEl?.Bounds, false);
        return arrived switch
        {
            true => new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Typed {text.Length} characters in {where} and read them back.", targetEl?.Bounds, true),
            false => new ActionStepOutcome(index, step.Kind, false, false, false, "text_not_seen", $"Typed in {where}, but the text does not show there. Look at the window before trying again.", targetEl?.Bounds, false),
            null => new ActionStepOutcome(index, step.Kind, true, false, false, "ok", stands is null || cutBefore
                ? $"Typed {text.Length} characters in {where}; this program does not show its text, so it was not read back."
                : $"Typed {text.Length} characters in {where}. Something was written there, but not found word for word: read it before going on.", targetEl?.Bounds)
        };

        // Of a long document only the beginning is read, and that is not the field being full.
        int? Held() => LiveElementReader.ReadText(field!.Handle, readLimit, out var cut) is { } now && !cut && !cutBefore ? HeldOnlyTheStart(before!, now, text) : null;
    }

    /// <summary>Sets a field that holds a choice, or a date in parts. Text that is pasted there is ignored.</summary>
    /// <returns>Null when it is a field for text.</returns>
    private async Task<ActionStepOutcome?> SetWithoutTextAsync(int index, ActionStep step, Target target, AutomationElement field, WindfallConfig config, CancellationToken ct)
    {
        var text = step.EffectiveText.Trim();
        if (text.Length == 0) return null;
        var isChoice = FieldsWithoutText.IsChoice(field);
        var parted = isChoice ? null : FieldsWithoutText.InParts(field, text);
        if (!isChoice && parted is null) return null;

        var name = target.Element is { } el ? Label(el) : target.Context.Focused?.Name ?? "";
        var place = target.Element?.Bounds ?? target.Context.Focused?.Bounds;
        ActionStepOutcome Told(bool? stands, string say) => new(index, step.Kind, stands is not null, false, false, stands switch { null => "invalid_args", true => "ok_direct_uia", _ => "not_confirmed" }, $"{(stands is null ? "Nothing done: " : "")}'{name}' {say}", place, stands);

        if (parted is { Parts.Count: 0 }) return Told(null, parted.Takes);
        if (target.Window is { } window && NativeMethods.GetForegroundWindow().ToInt64() != window.Handle)
        {
            WindowEnumerator.FocusWindow(new nint(window.Handle));
            if (!await WaitUntilForegroundAsync(new nint(window.Handle), 400, ct)) return new ActionStepOutcome(index, step.Kind, false, false, false, "focus_failed", $"Nothing done: '{window.Title}' could not be brought to the front.", place);
        }
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (place is { IsEmpty: false } there) VirtualCursorHandler?.Invoke(there, $"Set '{name}'", true);

        if (isChoice)
        {
            // What it is called in the list was not known when the step was judged. What holds for the whole window, such as that it runs as administrator, was.
            var judged = _riskEngine.Evaluate(step, target.Element, target.Window, SafetyMode.TieredLive, config, target.Context);
            bool MayTake(UiElementNode item) => _riskEngine.Evaluate(new ActionStep(ActionKind.InvokeOrClickId, TargetName: item.Name), item, target.Window, SafetyMode.TieredLive, config,
                WithQuestion(new ActionContext(), item, field, new nint(target.Window?.Handle ?? 0))) is { HardBlocked: false } asks && (!asks.RequiresConfirmation || (judged.RequiresConfirmation && judged.Reason == asks.Reason));
            (bool? Stands, string Say)? chosen;
            try { chosen = await Task.Run(() => FieldsWithoutText.Choose(field, text, new nint(target.Window?.Handle ?? 0), MayTake, CheckInterrupted), ct); }
            catch (Exception ex) when (ex is ElementNotAvailableException or COMException or InvalidOperationException) { chosen = (false, "went away while a choice was taken in it. Look at the window."); }
            return CheckInterrupted() ? InterruptedOutcome(index, step.Kind) : chosen is { } done ? Told(done.Stands, done.Say) : null;
        }

        foreach (var part in parted!.Parts)
        {
            if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
            if (!await GetsKeyboardAsync(part.Handle))
                return Told(part == parted.Parts[0] ? null : false, "did not get the cursor. Look at it, click the part that is wrong and type the number.");
            if (InFrontOfTarget(target, config) is { } moved) return new ActionStepOutcome(index, step.Kind, false, false, false, "wrong_window", moved);
            if (!await SendUnicodeTextAsync(part.Keys, null, CheckInterrupted, ct)) return CheckInterrupted() ? InterruptedOutcome(index, step.Kind) : InputBlocked(index, step.Kind);
            if (part.Number is not { } number) continue;
            bool IsThere() => FieldsWithoutText.StandsAt(part.Handle, number);
            // What before and after noon are called is different in every language. The arrow goes through them.
            for (var again = 0; !await WaitForAsync(IsThere, again == 0 ? 400 : 200, ct) && part.Keys is "a" or "p" && again < 2 && !CheckInterrupted(); again++) SendKeyCombo("up");
        }
        // A browser says nothing of the whole, only of the parts.
        var says = string.Join(' ', parted.Parts.Select(p => LiveElementReader.ReadText(p.Handle, 32, out _)));
        return parted.Parts.All(p => p.Number is not { } number || FieldsWithoutText.StandsAt(p.Handle, number))
            ? Told(true, $"now says '{says}'.{(parted.IsAll ? "" : " Its other parts are as they were.")}")
            : Told(false, $"was given '{text}', but now says '{says}'. Look at it.");

        async Task<bool> GetsKeyboardAsync(AutomationElement part)
        {
            try { return LiveElementReader.GiveKeyboard(part) && await WaitForAsync(() => LiveElementReader.Focused() is { } has && LiveElementReader.IsSameOrInside(has.Handle, part), 400, ct); }
            // A page can put a new field in its place.
            catch (Exception ex) when (ex is ElementNotAvailableException or COMException) { return false; }
        }
    }

    /// <summary>Whether the beginning of any of the lines can be seen. A program puts signs of its own between them, and breaks long ones.</summary>
    internal static bool ShowsSomeOf(string now, string typed)
    {
        var all = Squeeze(now);
        return typed.Split(['\n', '\r', '\t']).Select(Squeeze).Any(line => line.Length > 0 && all.Contains(line[..Math.Min(12, line.Length)], StringComparison.Ordinal));
    }

    /// <returns>How many characters a field that is full took, or null when that is not what happened.</returns>
    internal static int? HeldOnlyTheStart(string before, string? now, string typed)
    {
        // Enter at the end sends the text away or is not shown.
        typed = typed.TrimEnd();
        if (now is null || now.Length <= before.Length || !now.StartsWith(before, StringComparison.Ordinal)) return null;
        var took = now[before.Length..].TrimEnd();
        return took.Length > 0 && took.Length < typed.Length && typed.StartsWith(took, StringComparison.Ordinal) ? took.Length : null;
    }

    /// <returns>Null when the keyboard is in the field, otherwise why nothing may be typed.</returns>
    private async Task<string?> FocusFieldAsync(ActionStep step, UiElementNode el, AutomationElement? handle, WindowInfo? window, CancellationToken ct)
    {
        bool HasKeyboard()
        {
            if (window is not null && NativeMethods.GetForegroundWindow().ToInt64() != window.Handle) return false;
            if (LiveElementReader.Focused() is not { } now) return false;
            if (handle is not null && LiveElementReader.IsSameOrInside(now.Handle, handle)) return true;
            return el.Bounds.Contains(now.Node.Bounds.CenterX, now.Node.Bounds.CenterY) && AcceptsText(now);
        }

        if (el.ControlType is "Button" or "SplitButton" or "Hyperlink" or "MenuItem" or "CheckBox" or "RadioButton" or "TabItem")
            return $"Nothing typed: '{Label(el)}' is not a text field.";

        if (window is not null && NativeMethods.GetForegroundWindow().ToInt64() != window.Handle)
        {
            WindowEnumerator.FocusWindow(new nint(window.Handle));
            if (!await WaitUntilForegroundAsync(new nint(window.Handle), 400, ct))
                return $"Nothing typed: '{window.Title}' could not be brought to the front.";
        }

        if (handle is not null && _registry.TryFocusDirect(el.Id) && await WaitForAsync(HasKeyboard, 200, ct))
        {
            VirtualCursorHandler?.Invoke(el.Bounds, $"Focus '{el.Name}'", true);
            return null;
        }

        if (await ExposeAsync(el, handle, window, ct) is { } covered)
            return covered;
        var (x, y) = step.X is int px && step.Y is int py && el.Bounds.Contains(px, py) ? (px, py) : (el.Bounds.CenterX, el.Bounds.CenterY);
        if (!MoveMouseAbsolute(x, y))
            return "Nothing typed: Windows did not accept the click.";
        if (InTheWay(el, x, y) is { } inTheWay)
            return inTheWay;
        if (!SendMouseClick(rightButton: false, doubleClick: false))
            return "Nothing typed: Windows did not accept the click.";
        return await WaitForAsync(HasKeyboard, 400, ct) ? null : $"Nothing typed: the cursor did not land in '{Label(el)}'.{SeenInstead(el, x, y)}";
    }

    private static bool IsInWebPage(LiveElement el)
    {
        try { return el.Handle.Current.FrameworkId is "Chrome" or "Gecko"; }
        catch (Exception ex) when (ex is ElementNotAvailableException or COMException or InvalidOperationException) { return true; }
    }

    private static bool IsAnswering(nint window) =>
        window != nint.Zero && NativeMethods.SendMessageTimeout(window, 0, nint.Zero, nint.Zero, NativeMethods.SMTO_ABORTIFHUNG, 100, out _) != nint.Zero;

    private static bool AcceptsText(LiveElement el)
    {
        try
        {
            // A page in a browser is a document too, but a read-only one: there Ctrl+A and Backspace would work on the page.
            if (el.Handle.TryGetCurrentPattern(ValuePattern.Pattern, out var v) && v is ValuePattern vp) return !vp.Current.IsReadOnly;
        }
        catch { return false; }
        return el.Node.ControlType is "Edit" or "Document" or "ComboBox" or "Spinner" && !RiskPolicyEngine.IsWebPage(el.Node);
    }

    private static string Squeeze(string s) => string.Concat(s.Where(c => !char.IsWhiteSpace(c) && c != '\uFFFC' && c != '\u200B'));

    private static bool SameText(string? a, string b) => a is not null && Squeeze(a) == Squeeze(b);

    /// <returns>Null while the window that was judged is still in front, otherwise why nothing is sent.</returns>
    private static string? InFrontOfTarget(Target target, WindfallConfig config)
    {
        if (target.Window is null) return null;
        var fg = NativeMethods.GetForegroundWindow();
        return fg.ToInt64() == target.Window.Handle ? null : $"Nothing typed: '{WindowEnumerator.GetTitleToTell(fg, config)}' came in front of '{target.Window.Title}'.";
    }

    private static async Task<ActionStepOutcome> FocusAndCheckAsync(int index, ActionKind kind, nint hWnd, string status, WindfallConfig config, CancellationToken ct)
    {
        ActionStepOutcome InFront() => new(index, kind, true, false, false, status, $"'{WindowEnumerator.GetTitleToTell(hWnd, config)}' is in front.", null, true);

        WindowEnumerator.FocusWindow(hWnd);
        var isInFront = await WaitUntilForegroundAsync(hWnd, 400, ct);

        // While a question is open, the window behind it cannot be used, also when Windows says that it is in front.
        if (WindowEnumerator.QuestionOver(hWnd) is var question && question != nint.Zero)
        {
            if (WindowEnumerator.GetWindowInfo(question, config) is { IsPrivacyExcluded: false })
            {
                WindowEnumerator.FocusWindow(question);
                await WaitUntilForegroundAsync(question, 400, ct);
            }
            return new ActionStepOutcome(index, kind, false, false, false, "question_open",
                $"'{WindowEnumerator.GetTitleToTell(hWnd, config)}' is open, but its question '{WindowEnumerator.GetTitleToTell(question, config)}' has to be answered or closed first.", null, false);
        }
        if (isInFront) return InFront();

        var holder = HoldsTheFront(config);
        var putAway = "";
        if (!SecureScreen.IsShown)
        {
            WindowEnumerator.SwitchTo(hWnd);
            if (await WaitUntilForegroundAsync(hWnd, 500, ct)) return InFront();
            // Task Manager, the Magnifier and what else has more rights than Windfall gives way to no other program than the taskbar, which puts all windows away.
            // That helps only when the one in the way can be put away, and when Windfall may bring the wanted one back.
            var inTheWay = NativeMethods.GetForegroundWindow();
            if (inTheWay != nint.Zero && WindowEnumerator.HasMoreRights(inTheWay) && WindowEnumerator.CanBePutAway(inTheWay) && !WindowEnumerator.HasMoreRights(hWnd)
                && WindowEnumerator.PutAllAway())
            {
                if (await WaitForAsync(() => NativeMethods.GetForegroundWindow() != inTheWay, 1500, ct))
                {
                    await Task.Delay(150, ct);
                    WindowEnumerator.FocusWindow(hWnd);
                    if (await WaitUntilForegroundAsync(hWnd, 700, ct))
                        return InFront() with { Detail = $"'{WindowEnumerator.GetTitleToTell(hWnd, config)}' is in front. The one that was in front lets no program by, so other windows were put away on the taskbar." };
                }
                holder = HoldsTheFront(config);
                putAway = " Other windows were put away on the taskbar.";
            }
        }
        holder ??= "Windows did not let it come to the front.";
        return new ActionStepOutcome(index, kind, false, false, false, "focus_failed", $"'{WindowEnumerator.GetTitleToTell(hWnd, config)}' is open, but {(holder.StartsWith("Windows", StringComparison.Ordinal) ? holder[0] : char.ToLowerInvariant(holder[0]))}{holder[1..]}{putAway}", null, false);
    }

    /// <summary>Why nothing gets through right now: what runs as administrator takes no input from other programs, and as long as it is in front, neither does Windows.</summary>
    private static string? HoldsTheFront(WindfallConfig? config = null) =>
        SecureScreen.IsShown ? AssistantPrompt.ShutOut
        : !IsCurrentProcessElevated() && WindowEnumerator.GetForegroundWindowInfo(config ?? new WindfallConfig()) is { IsElevated: true } front
            ? $"A program that runs as administrator is in front{(config is null || front.IsPrivacyExcluded ? "" : $" ('{front.Title}')")}, and Windows lets nobody but the user use the computer until it is closed or put away."
            : null;

    /// <summary>
    /// A browser's own page, such as edge://settings. Windows does not know such an address and the browser does not take it from another program, so it is typed in the
    /// address bar of a new tab, as a person would.
    /// </summary>
    private async Task<ActionStepOutcome> OpenInnerPageAsync(int index, ActionStep step, string browser, string address, WindfallConfig config, CancellationToken ct)
    {
        ActionStepOutcome Not(string status, string why) => new(index, step.Kind, false, false, false, status, $"Nothing opened: {why}", null, false);
        nint Find() => new nint(WindowEnumerator.OfProgram(WindowEnumerator.ListVisibleWindows(config), w => w.ProcessName.Equals(browser, StringComparison.OrdinalIgnoreCase) && w is { IsPrivacyExcluded: false, IsElevated: false })?.Handle ?? 0);

        var hWnd = Find();
        if (hWnd == nint.Zero)
        {
            try
            {
                WindowEnumerator.EarnTheFront();
                // The only one that is open can be a private one, and nothing is to be put in that.
                Process.Start(new ProcessStartInfo { FileName = browser + ".exe", Arguments = NewWindow, UseShellExecute = true });
            }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or FileNotFoundException or InvalidOperationException)
            {
                return Not("open_failed", $"{browser} could not be started. {ex.Message}");
            }
            if (!await WaitForAsync(() => (hWnd = Find()) != nint.Zero, 8000, ct)) return Not("window_not_seen", $"{browser} was started, but its window has not come.");
            await Task.Delay(400, ct);
        }

        WindowEnumerator.FocusWindow(hWnd);
        if (!await WaitUntilForegroundAsync(hWnd, 800, ct)) return Not("focus_failed", "Windows did not let the browser come to the front.");

        // A new tab, so that the page the user has open stays. Its address bar has the keyboard from the start.
        var before = WindowEnumerator.GetWindowTitle(hWnd);
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (!SendKeyCombo("ctrl+t")) return InputBlocked(index, step.Kind);
        await WaitForAsync(() => WindowEnumerator.GetWindowTitle(hWnd) != before, 1200, ct);
        await Task.Delay(150, ct);

        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (NativeMethods.GetForegroundWindow() != hWnd || !SendKeyCombo("ctrl+l")) return Not("wrong_window", "another window came in front of the browser.");
        // With a question open in the browser neither key does anything, and the address would be typed as an answer to it.
        if (!await WaitForAsync(() => LiveElementReader.IsAddressBar(LiveElementReader.Focused(300), hWnd), 900, ct))
            return Not("focus_failed", "the address bar did not get the keyboard. The browser may be showing a question, or have none.");

        before = WindowEnumerator.GetWindowTitle(hWnd);
        foreach (var part in new Func<Task<bool>>[]
        {
            () => SendUnicodeTextAsync(address, null, CheckInterrupted, ct),
            // Takes away what the browser itself adds after what has been typed, which is another address.
            () => Task.FromResult(SendKeyCombo("delete")),
            () => Task.FromResult(SendKeyCombo("enter"))
        })
        {
            if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
            if (NativeMethods.GetForegroundWindow() != hWnd) return Not("wrong_window", $"'{WindowEnumerator.GetTitleToTell(NativeMethods.GetForegroundWindow(), config)}' came in front of the browser.");
            if (!await part()) return InputBlocked(index, step.Kind);
            await Task.Delay(40, ct);
        }

        var shown = await WaitForAsync(() => WindowEnumerator.GetWindowTitle(hWnd) != before, 3000, ct);
        return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Opened {address} in a new tab.", null, shown ? true : null);
    }

    /// <summary>Windows can take "C:\Tools" for "Tools.exe" when both are there. Only a folder ends with a stroke.</summary>
    internal static string AsFolder(string address) =>
        RiskPolicyEngine.LocalFile(address) is not { } path ? address
        : !Path.EndsInDirectorySeparator(path) && Directory.Exists(path) ? path + Path.DirectorySeparatorChar
        // Not every program that is given it knows Windows' own way of writing it.
        : address.StartsWith("shell:", StringComparison.OrdinalIgnoreCase) ? path : address;

    private async Task<ActionStepOutcome> OpenUrlAsync(int index, ActionStep step, bool hasFollowUp, WindfallConfig config, CancellationToken ct)
    {
        if (OpenUrlRunner is not null)
            return await OpenUrlRunner(step, ct);

        var rawUrl = step.EffectiveText.Trim();
        if (rawUrl.Length == 0)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "Url or Text is required for OpenUrl.");

        if (InnerPages.BrowserOf(rawUrl) is { } browser)
            return await OpenInnerPageAsync(index, step, browser, rawUrl, config, ct);

        if (!Windfall.Core.Memory.WindfallMemoryStore.TryNormalizeUrlOrDomain(rawUrl, out var finalUrl))
            finalUrl = rawUrl;
        finalUrl = AsFolder(finalUrl);

        // A page in Settings and a new mail are opened by Windows, also when a browser is in front. No browser knows a page in Settings, whatever the step says.
        bool Is(string scheme) => rawUrl.StartsWith(scheme, StringComparison.OrdinalIgnoreCase);
        if (Is(SettingsPage) || RiskPolicyEngine.IsOwnFolder(rawUrl) || (RiskPolicyEngine.LocalFile(rawUrl) is { } folder && Directory.Exists(folder))) return await LaunchAsync(index, step with { AppOrTitle = rawUrl, TargetName = null }, hasFollowUp, config, ct);
        var browserExe = Is("mailto:") && string.IsNullOrWhiteSpace(step.AppOrTitle) ? null : BrowserFor(rawUrl, step.AppOrTitle, config, UsualBrowser);
        var before = NativeMethods.GetForegroundWindow();
        var title = WindowEnumerator.GetWindowTitle(before);
        // A page is put beside the one that was used last. Beside the bank or in a private browser window it does not belong, so there it gets a window of its own.
        var closed = WindowEnumerator.GetWindowInfo(before, config) is { IsPrivacyExcluded: true } ? RiskPolicyEngine.BrowserProgram(WindowEnumerator.GetProgramShownIn(before)) : null;
        if (closed is not null) browserExe ??= closed;
        var isApart = closed is not null && closed.Equals(browserExe, StringComparison.OrdinalIgnoreCase);
        while (true)
        {
            try
            {
                var psi = new ProcessStartInfo { FileName = browserExe ?? finalUrl, UseShellExecute = true };
                if (isApart) psi.ArgumentList.Add(NewWindow);
                if (browserExe is not null) psi.ArgumentList.Add(finalUrl);
                WindowEnumerator.EarnTheFront();
                Process.Start(psi);
                break;
            }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or FileNotFoundException or InvalidOperationException)
            {
                // Not every browser that is open can be started by its name. Unless it was asked for, Windows chooses.
                if (browserExe is null || closed is not null || !string.IsNullOrWhiteSpace(step.AppOrTitle)) return new ActionStepOutcome(index, step.Kind, false, false, false, "open_failed", $"Could not open {finalUrl}: {ex.Message}");
                browserExe = null;
            }
        }

        // Steps that follow belong on the new page, so wait for it to show before going on.
        var shown = await WaitForAsync(() =>
        {
            var fg = NativeMethods.GetForegroundWindow();
            return fg != nint.Zero && (fg != before || WindowEnumerator.GetWindowTitle(fg) != title);
        }, hasFollowUp ? 3000 : 60, ct);
        // Windows can ask which program is to open it, and then nothing is open yet.
        if (shown && WindowEnumerator.GetForegroundWindowInfo(config) is { ProcessName: "OpenWith" or "PickerHost" })
            return new ActionStepOutcome(index, step.Kind, !hasFollowUp, false, false, "question_open", $"{finalUrl} is not open yet: Windows asks which program to open it with. Answer that, or press Esc and name the browser in appOrTitle.", null, false);
        return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Opened {finalUrl}", null, shown ? true : null);
    }

    /// <summary>The programs in the Start menu, so that one can be started by the name people see, and all that is in it, so that each is judged by what it is.</summary>
    public Func<(IReadOnlyList<KnownApp> Offered, IReadOnlyList<KnownApp> All)>? InstalledPrograms { get; set; }

    /// <returns>Null when it was started, otherwise why not.</returns>
    private static Task<string?> StartAsync(string program) =>
        Task.Run(() =>
        {
            try
            {
                WindowEnumerator.EarnTheFront();
                using var started = Process.Start(new ProcessStartInfo { FileName = AsFolder(program), UseShellExecute = true });
                return null;
            }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or FileNotFoundException or InvalidOperationException) { return ex.Message; }
        });

    // Edge, Chrome, Firefox and the browsers built like them all know this one.
    private const string NewWindow = "--new-window";
    private const string SettingsPage = "ms-settings:";
    // Settings that was in front already shows another page in the same window, and nothing at all when that page was there before.
    private const int SamePageMs = 1000;
    private const int SameFolderMs = 500;

    private async Task<ActionStepOutcome> LaunchAsync(int index, ActionStep step, bool hasFollowUp, WindfallConfig config, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(step.AppOrTitle))
            return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "appOrTitle is missing: the name of the program, as the Start menu has it.");

        var known = WindowEnumerator.ListVisibleWindows(config).Select(w => w.Handle).ToHashSet();
        var previous = NativeMethods.GetForegroundWindow();
        var isSettings = step.AppOrTitle.StartsWith(SettingsPage, StringComparison.OrdinalIgnoreCase);
        bool ShowsSettings(nint window) => WindowEnumerator.GetProgramShownIn(window).Equals("SystemSettings", StringComparison.OrdinalIgnoreCase);
        var pageBefore = isSettings && ShowsSettings(previous) ? ScreenWait.Look.Now() : null;
        ScreenWait.Look? pageNow = null;
        var sw = Stopwatch.StartNew();
        // Windows can take most of a minute to say that it does not know a name, and stands still for as long as it asks the user about an administrator.
        var called = step.InStartMenu ?? step.AppOrTitle;
        var starting = StartAsync(step.AppOrTitle);
        await WaitForAsync(() => starting.IsCompleted || SecureScreen.IsShown || CheckInterrupted(), 8000, ct);
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (starting.IsCompleted && await starting is { } unknown)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "launch_failed", $"Could not start {called}: {unknown}");

        // Steps that follow are meant for the new window; give a slow program time to show it. A program that
        // was already running may show a window it had open before.
        var maxWait = Math.Clamp(step.TimeoutMs ?? (hasFollowUp ? 6000 : 1400), 150, 10000);
        var opened = false;
        var nextLook = 700L;
        var folder = (RiskPolicyEngine.LocalFile(step.AppOrTitle) ?? (RiskPolicyEngine.IsOwnFolder(step.AppOrTitle) ? UserFolders.Named(step.AppOrTitle.Trim()) : null)) is { } place && Directory.Exists(place) ? OpenFolders.NameOf(place) : null;
        nint behind = 0, seenBehind = 0;
        await WaitForAsync(() => CheckInterrupted() || SecureScreen.IsShown || starting is { IsCompletedSuccessfully: true, Result: not null } || (opened = HasOpened()) || (behind = OpenedBehind()) != nint.Zero, maxWait, ct);
        if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);
        if (starting.IsCompleted && await starting is { } failed)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "launch_failed", $"Could not start {called}: {failed}");
        // Either Windows asks before it starts, or what was started asks a moment later.
        if (!opened && SecureScreen.IsShown)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "launch_pending", $"{called} is not open yet. {AssistantPrompt.ShutOut}", null, false);

        bool HasOpened()
        {
            // As long as Windows has not started it, a window that comes in front is another one.
            if (!starting.IsCompleted) return false;
            var fg = NativeMethods.GetForegroundWindow();
            if (pageBefore is not null && fg == previous) return sw.ElapsedMilliseconds >= Math.Min(SamePageMs, maxWait - 100) || (pageNow = ScreenWait.Look.Now(pageNow)).DiffersFrom(pageBefore);
            if (fg == nint.Zero || WindowEnumerator.GetWindowTitle(fg).Length == 0) return false;
            if (fg != previous && ((isSettings && ShowsSettings(fg)) || !known.Contains(fg.ToInt64()))) return true;
            // A folder that is open already comes forward in the window it has, and when it was in front nothing is to be seen.
            if (folder is not null && (fg != previous || sw.ElapsedMilliseconds >= SameFolderMs) && OpenFolders.IsWindowOfOne(fg) && WholeWords(WindowEnumerator.GetWindowTitle(fg), folder)) return true;
            // One that only has a single window may show the one that was in front all the time.
            return (fg != previous || sw.ElapsedMilliseconds >= SamePageMs) &&
                (BelongsTo(fg, step.AppOrTitle) || (step.TargetName is { Length: > 2 } name && WholeWords(WindowEnumerator.GetWindowTitle(fg), name)));
        }

        // It is there, and Windows does not let it come forward by itself.
        nint OpenedBehind()
        {
            if (!starting.IsCompleted || sw.ElapsedMilliseconds < nextLook) return nint.Zero;
            var isSecond = nextLook > 700;
            nextLook = sw.ElapsedMilliseconds + 400;
            var file = Path.IsPathRooted(step.AppOrTitle) && !step.AppOrTitle.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? Path.GetFileNameWithoutExtension(step.AppOrTitle) : "";
            var its = WindowEnumerator.ListVisibleWindows(config).FirstOrDefault(w => !known.Contains(w.Handle) && w is { IsForeground: false, IsMinimized: false, IsPrivacyExcluded: false, Title.Length: > 0 } &&
                (BelongsTo(new nint(w.Handle), step.AppOrTitle) || (file.Length > 2 && WholeWords(w.Title, file))));
            // One that has just been made comes in front a moment later as a rule.
            var was = seenBehind;
            seenBehind = its is null ? nint.Zero : new nint(its.Handle);
            return isSecond && seenBehind != nint.Zero && was == seenBehind ? seenBehind : nint.Zero;
        }

        if (!opened && behind != nint.Zero && await FocusAndCheckAsync(index, step.Kind, behind, "launched_new", config, ct) is { Executed: true } brought)
        {
            _started = (behind.ToInt64(), Environment.TickCount64);
            return brought;
        }

        if (opened)
        {
            await Task.Delay(75, ct);
            _started = (NativeMethods.GetForegroundWindow().ToInt64(), Environment.TickCount64);
            return new ActionStepOutcome(index, step.Kind, true, false, false, "launched_new",
                $"'{WindowEnumerator.GetTitleToTell(NativeMethods.GetForegroundWindow(), config)}' opened in {sw.ElapsedMilliseconds} ms.", null, true);
        }

        if (!starting.IsCompleted)
            return new ActionStepOutcome(index, step.Kind, false, false, false, "launch_pending", $"Windows has not started {called} after {sw.ElapsedMilliseconds} ms and may be asking the user about it. Look at the screen before trying again.", null, false);

        // Going on would type into whatever window happens to be in front.
        return new ActionStepOutcome(index, step.Kind, !hasFollowUp, false, false, "window_not_seen",
            $"Started {called}, but no new window has come to the front after {sw.ElapsedMilliseconds} ms.", null, false);
    }

    /// <summary>
    /// What the Run box has started comes in front a moment later. Until then the desktop is there, or the window that lay behind the box, and the next step would go to that.
    /// </summary>
    /// <param name="next">What is to be done after it and after any waiting.</param>
    private async Task<ActionStepOutcome> WithWhatStartedAsync(ActionStepOutcome outcome, nint box, IReadOnlyList<WindowInfo> openBefore, ActionStep? next, WindfallConfig config, CancellationToken ct)
    {
        var goesToTheFront = next is not null && GoesWhereverThingsAre(next);
        var clock = Stopwatch.StartNew();
        // One of these comes forward by itself when the box closes. Any other window comes because of the command, also one that was open before.
        var behind = openBefore.Where(w => w.Handle == RunBox.CameOver(box).ToInt64()).Concat(openBefore.Where(w => !w.IsMinimized && w.Handle != box.ToInt64()).Take(1)).ToList();
        (nint Window, long Since)? unnamed = null;
        bool HasCome()
        {
            var front = NativeMethods.GetForegroundWindow();
            if (front == nint.Zero || front == box || Islands.IsOfTheDesktop(front)) return false;
            // One without a name is mostly on its way to become something else.
            if (WindowEnumerator.GetWindowTitle(front) is not { Length: > 0 } title)
            {
                if (unnamed?.Window != front) unnamed = (front, clock.ElapsedMilliseconds);
                return clock.ElapsedMilliseconds - unnamed.Value.Since > 1000 && WindowEnumerator.GetWindowInfo(front, config) is { Bounds: { Width: > 40, Height: > 20 } };
            }
            return !behind.Any(w => w.Handle == front.ToInt64() && (w.IsPrivacyExcluded || w.Title == title));
        }

        if (await WaitForAsync(() => CheckInterrupted() || SecureScreen.IsShown || HasCome(), goesToTheFront ? 6000 : 1500, ct) && !CheckInterrupted() && !SecureScreen.IsShown)
        {
            await Task.Delay(75, ct);
            _started = (NativeMethods.GetForegroundWindow().ToInt64(), Environment.TickCount64);
            return outcome with { Detail = $"{outcome.Detail} '{WindowEnumerator.GetTitleToTell(NativeMethods.GetForegroundWindow(), config)}' came in front after {clock.ElapsedMilliseconds} ms.", Verified = true };
        }
        return !goesToTheFront || CheckInterrupted() || SecureScreen.IsShown ? outcome
            : outcome with { Executed = false, Status = "window_not_seen", Detail = $"{outcome.Detail} No new window has come in front after {clock.ElapsedMilliseconds} ms, so what was to be done in it was not done. Look at the screen.", Verified = false };
    }

    // What is pressed, has the keyboard when Enter is pressed, or is written in the Start menu's search.
    private static string? WhatIsOpened(ActionStep step, Target target) => step.Kind switch
    {
        ActionKind.TypeText or ActionKind.SetValueOrType => step.Text,
        ActionKind.KeyCombo => target.Context.Focused is { ControlType: not "Edit" } item ? item.Name : null,
        _ when IsClick(step.Kind) => target.Element?.Name ?? step.TargetName,
        _ => null
    };

    /// <summary>The program that was opened is on its way: then its window is waited for, so that nobody opens it once more.</summary>
    private async Task<ActionStepOutcome> WithSlowProgramAsync(ActionStepOutcome outcome, long mostMs, WindfallConfig config, CancellationToken ct)
    {
        var (name, since) = _opened;
        if (DateTime.Now - since > TimeSpan.FromMinutes(1) || StartingProgram.OnItsWay(name, since) is not { } program) return outcome;
        for (var clock = Stopwatch.StartNew(); ; await Task.Delay(250, ct))
        {
            if (StartingProgram.HasWindow(WindowEnumerator.ListVisibleWindows(config), name, since))
            {
                _opened = default;
                return outcome with { Status = "ok", Verified = true, Detail = $"'{name}' was slow to start. Its window came up after {(DateTime.Now - since).TotalSeconds:0} seconds." };
            }
            // Some hand over to another of their programs and end.
            if (!StartingProgram.IsRunning(program))
            {
                if (StartingProgram.OnItsWay(name, since) is not { } next) return outcome;
                program = next;
            }
            if (clock.ElapsedMilliseconds >= mostMs || CheckInterrupted()) break;
        }
        return outcome with { Status = "still_starting", Verified = null, Detail = $"'{name}' has started and has not shown its window yet. Wait for it, and do not open it again." };
    }

    private static bool BelongsTo(nint hWnd, string app)
    {
        NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
        return WindowEnumerator.GetProcessName((int)pid).Equals(Path.GetFileNameWithoutExtension(app), StringComparison.OrdinalIgnoreCase);
    }

    private static async Task<bool> WaitForAsync(Func<bool> condition, int timeoutMs, CancellationToken ct)
    {
        var sw = Stopwatch.StartNew();
        while (true)
        {
            if (condition()) return true;
            if (sw.ElapsedMilliseconds >= timeoutMs || ct.IsCancellationRequested) return false;
            await Task.Delay(20, ct);
        }
    }

    private static ActionStepOutcome InputBlocked(int index, ActionKind kind) =>
        new(index, kind, false, false, false, "input_blocked", HoldsTheFront() ?? "Windows did not accept the input.");

    private static nint FindTargetWindowHandle(long? explicitHandle, string? appOrTitle, WindfallConfig config)
    {
        if (explicitHandle is > 0)
            return new nint(explicitHandle.Value);

        if (string.IsNullOrWhiteSpace(appOrTitle))
            return nint.Zero;

        var windows = WindowEnumerator.ListVisibleWindows(config);
        var match = WindowEnumerator.OfProgram(windows, w =>
                        w.ProcessName.Equals(appOrTitle, StringComparison.OrdinalIgnoreCase)) ??
                    // "Report - Word" is Word; a page about crosswords is not.
                    windows.FirstOrDefault(w => w.Title.EndsWith(appOrTitle, StringComparison.OrdinalIgnoreCase) && WholeWords(w.Title, appOrTitle)) ??
                    windows.FirstOrDefault(w =>
                        w.ProcessName.Contains(appOrTitle, StringComparison.OrdinalIgnoreCase) ||
                        WholeWords(w.Title, appOrTitle));

        return match is not null ? new nint(match.Handle) : nint.Zero;
    }

    private static bool WholeWords(string text, string part)
    {
        if (part.Length == 0) return false;
        for (var at = text.IndexOf(part, StringComparison.OrdinalIgnoreCase); at >= 0; at = text.IndexOf(part, at + 1, StringComparison.OrdinalIgnoreCase))
        {
            var end = at + part.Length;
            if ((at == 0 || !char.IsLetterOrDigit(text[at - 1]) || !char.IsLetterOrDigit(part[0])) && (end == text.Length || !char.IsLetterOrDigit(text[end]) || !char.IsLetterOrDigit(part[^1])))
                return true;
        }
        return false;
    }

    private static Task<bool> WaitUntilForegroundAsync(nint targetHwnd, int maxWaitMs, CancellationToken ct) =>
        WaitForAsync(() => NativeMethods.GetForegroundWindow() == targetHwnd, maxWaitMs, ct);

    private async Task PreviewPhysicalClickAsync(ScreenRect rect, string label, WindfallConfig config, CancellationToken ct)
    {
        VirtualCursorHandler?.Invoke(rect, label, false);
        if (config.GhostCursorPreviewMs > 0)
            await Task.Delay(Math.Clamp(config.GhostCursorPreviewMs, 15, 250), ct);
    }

    private bool CheckInterrupted() => _guard.IsEmergencyStopped || _guard.IsHumanInterrupted;

    private static ActionStepOutcome InterruptedOutcome(int index, ActionKind kind) =>
        new(index, kind, false, false, false, "interrupted", "Interrupted before execution.");

    /// <summary>Maps a physical desktop pixel (including negative secondary-monitor coordinates) into Win32 VIRTUALDESK [0..65535] coordinates.</summary>
    internal static (int NormX, int NormY) NormalizeVirtualMouse(int physicalX, int physicalY, ScreenRect virtualScreen)
    {
        var normX = (int)Math.Round((physicalX - virtualScreen.X) * 65535.0 / Math.Max(1, virtualScreen.Width - 1));
        var normY = (int)Math.Round((physicalY - virtualScreen.Y) * 65535.0 / Math.Max(1, virtualScreen.Height - 1));
        return (Math.Clamp(normX, 0, 65535), Math.Clamp(normY, 0, 65535));
    }

    private bool MoveMouseAbsolute(int physicalX, int physicalY)
    {
        var virt = WindowEnumerator.GetVirtualScreenBounds();
        var (normX, normY) = NormalizeVirtualMouse(physicalX, physicalY, virt);

        _guard.UpdateSyntheticMouseAnchor(physicalX, physicalY);

        var inputs = new[]
        {
            new NativeMethods.INPUT
            {
                Type = NativeMethods.INPUT_MOUSE,
                U = new NativeMethods.InputUnion
                {
                    mi = new NativeMethods.MOUSEINPUT
                    {
                        dx = normX,
                        dy = normY,
                        dwFlags = NativeMethods.MOUSEEVENTF_MOVE | NativeMethods.MOUSEEVENTF_ABSOLUTE | NativeMethods.MOUSEEVENTF_VIRTUALDESK
                    }
                }
            }
        };

        return Send(inputs);
    }

    /// <returns>False when Windows did not take all of it.</returns>
    private static bool Send(NativeMethods.INPUT[] inputs) =>
        NativeMethods.SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<NativeMethods.INPUT>()) == inputs.Length;

    private static bool SendMouseClick(bool rightButton, bool doubleClick)
    {
        var down = rightButton ? NativeMethods.MOUSEEVENTF_RIGHTDOWN : NativeMethods.MOUSEEVENTF_LEFTDOWN;
        var up = rightButton ? NativeMethods.MOUSEEVENTF_RIGHTUP : NativeMethods.MOUSEEVENTF_LEFTUP;

        var count = doubleClick ? 2 : 1;
        for (var i = 0; i < count; i++)
        {
            if (!Send([MakeButton(down), MakeButton(up)])) return false;
            if (doubleClick && i == 0) Thread.Sleep(35);
        }
        return true;
    }

    private static bool SendMouseButton(uint flag) => Send([MakeButton(flag)]);

    private static NativeMethods.INPUT MakeButton(uint flag) => new()
    {
        Type = NativeMethods.INPUT_MOUSE,
        U = new NativeMethods.InputUnion { mi = new NativeMethods.MOUSEINPUT { dwFlags = OnTheMouse(flag, NativeMethods.GetSystemMetrics(NativeMethods.SM_SWAPBUTTON) != 0) } }
    };

    /// <summary>What is sent is a press on the mouse itself. Whoever has the mouse in the left hand has often had Windows change its buttons round, and then the right one is what others call left.</summary>
    internal static uint OnTheMouse(uint flag, bool isTurnedRound) => !isTurnedRound ? flag : flag switch
    {
        NativeMethods.MOUSEEVENTF_LEFTDOWN => NativeMethods.MOUSEEVENTF_RIGHTDOWN,
        NativeMethods.MOUSEEVENTF_LEFTUP => NativeMethods.MOUSEEVENTF_RIGHTUP,
        NativeMethods.MOUSEEVENTF_RIGHTDOWN => NativeMethods.MOUSEEVENTF_LEFTDOWN,
        NativeMethods.MOUSEEVENTF_RIGHTUP => NativeMethods.MOUSEEVENTF_LEFTUP,
        _ => flag
    };

    private static bool SendMouseWheel(int delta)
    {
        var inputs = new[]
        {
            new NativeMethods.INPUT
            {
                Type = NativeMethods.INPUT_MOUSE,
                U = new NativeMethods.InputUnion
                {
                    mi = new NativeMethods.MOUSEINPUT
                    {
                        mouseData = unchecked((uint)delta),
                        dwFlags = NativeMethods.MOUSEEVENTF_WHEEL
                    }
                }
            }
        };
        return Send(inputs);
    }

    /// <param name="settled">Waits until the text can be seen in its field, or will not come any more, so the clipboard is given back only then. Null when the field cannot be read.</param>
    /// <param name="isStopped">Looked at before each character: a text can take seconds.</param>
    private static async Task<bool> SendUnicodeTextAsync(string text, Func<Task<bool>>? settled, Func<bool> isStopped, CancellationToken ct)
    {
        if (string.IsNullOrEmpty(text)) return true;

        // Where the result cannot be seen, nobody can tell when the program has read the clipboard, so a short text is typed out instead.
        var typeItOut = text.Length < 2 || (settled is null && text.Length <= 300 && text.IndexOfAny(['\n', '\r', '\t']) < 0);
        if (!typeItOut && await TryPasteAsync(text, settled, ct) is bool pasted)
            return pasted;

        var justEnter = text.Trim('\r', '\n').Length == 0;
        var layout = LayoutInFront();
        var capsLock = layout != nint.Zero && KeyWriter.CapsLockIsOn();

        foreach (var ch in text)
        {
            if (ct.IsCancellationRequested || isStopped()) return false;
            if (ch == '\r') continue;
            if (ch == '\n')
            {
                // Inside a text a line break is Shift+Enter: plain Enter would send the first line of a chat message.
                if (!SendKeyCombo(justEnter ? "enter" : "shift+enter")) return false;
                await Task.Delay(5, ct);
                continue;
            }
            if (ch == '\t')
            {
                var tab = new[] { MakeKey(NativeMethods.VK_TAB, false, layout), MakeKey(NativeMethods.VK_TAB, true, layout) };
                if (!Send(tab)) return false;
                await Task.Delay(5, ct);
                continue;
            }

            if (KeyWriter.KeyFor(ch, layout, capsLock) is { } key)
            {
                var (down, up) = (MakeKey(key.Vk, false, layout), MakeKey(key.Vk, true, layout));
                if (!Send(key.Shift ? [MakeKey(NativeMethods.VK_SHIFT, false, layout), down, up, MakeKey(NativeMethods.VK_SHIFT, true, layout)] : [down, up])) return false;
                Thread.Sleep(4);
                continue;
            }

            if (!Send([MakeCharacter(ch, false), MakeCharacter(ch, true)])) return false;
            // Without a key of its own it has to be taken in before the next one comes, or some programs mix them up.
            Thread.Sleep(layout == nint.Zero ? 4 : 15);
        }
        return true;
    }

    /// <returns>The keyboard of the field that has the cursor, or 0 where characters are better sent without keys.</returns>
    private static nint LayoutInFront()
    {
        var front = NativeMethods.GetForegroundWindow();
        // A console window says it belongs to the program that runs in it, whose keyboard may be another.
        var name = new System.Text.StringBuilder(64);
        if (NativeMethods.GetClassName(front, name, name.Capacity) > 0 && name.ToString() == "ConsoleWindowClass") return nint.Zero;
        var typing = new NativeMethods.GUITHREADINFO { cbSize = Marshal.SizeOf<NativeMethods.GUITHREADINFO>() };
        return KeyWriter.LayoutOf(NativeMethods.GetGUIThreadInfo(0, ref typing) && typing.hwndFocus != nint.Zero ? typing.hwndFocus : front);
    }

    /// <returns>Null when the clipboard could not be borrowed and nothing was sent.</returns>
    private static async Task<bool?> TryPasteAsync(string text, Func<Task<bool>>? settled, CancellationToken ct)
    {
        if (!ClipboardGuard.TryBorrow(text, out var previous))
            return null;

        var ours = NativeMethods.GetClipboardSequenceNumber();
        try
        {
            if (!SendKeyCombo("ctrl+v")) return false;
            // A slow program reads the clipboard late; giving it back too soon would paste the old contents instead. That is so as well when the user takes over just then.
            var sent = Stopwatch.StartNew();
            if (settled is null || !await settled()) await Task.Delay((int)Math.Max(0, (settled is null ? 800 : 1200) - sent.ElapsedMilliseconds), ct);
            return true;
        }
        finally
        {
            // If the user has copied something in the meantime, that is what they want there.
            if (NativeMethods.GetClipboardSequenceNumber() == ours) ClipboardGuard.GiveBack(previous);
        }
    }

    /// <returns>The first part of the combination that is not a key, or null when all are.</returns>
    private static string? UnknownKey(string combo)
    {
        var tokens = RiskPolicyEngine.KeyParts(combo);
        return tokens.Length == 0 ? combo : tokens.FirstOrDefault(t => ParseVirtualKey(t) == 0);
    }

    private static bool SendKeyCombo(string combo)
    {
        var tokens = RiskPolicyEngine.KeyParts(combo);
        // Modifiers go down first whatever order they were written in, or "Delete+Shift" would press Delete alone.
        var vks = tokens.Select(ParseVirtualKey).Where(vk => vk != 0).OrderBy(vk => IsModifier(vk) ? 0 : 1).ToArray();
        if (vks.Length == 0) return false;

        // Some windows do not say. Then it is the one Windfall itself was started with.
        var layout = NativeMethods.GetKeyboardLayout(NativeMethods.GetWindowThreadProcessId(NativeMethods.GetForegroundWindow(), out _)) is not 0 and var its ? its : NativeMethods.GetKeyboardLayout(0);
        return Send([.. vks.Select(vk => MakeKey(vk, false, layout)), .. vks.Reverse().Select(vk => MakeKey(vk, true, layout))]);
    }

    private static bool IsModifier(ushort vk) =>
        vk is NativeMethods.VK_CONTROL or NativeMethods.VK_SHIFT or NativeMethods.VK_MENU or NativeMethods.VK_LWIN;

    private static NativeMethods.INPUT MakeCharacter(char ch, bool keyUp) => new()
    {
        Type = NativeMethods.INPUT_KEYBOARD,
        U = new NativeMethods.InputUnion
        {
            ki = new NativeMethods.KEYBDINPUT { wScan = ch, dwFlags = NativeMethods.KEYEVENTF_UNICODE | (keyUp ? NativeMethods.KEYEVENTF_KEYUP : 0) }
        }
    };

    private static NativeMethods.INPUT MakeKey(ushort vk, bool keyUp, nint layout)
    {
        var (scan, marked) = KeyWriter.AsPressed(vk, layout);
        return new()
        {
            Type = NativeMethods.INPUT_KEYBOARD,
            U = new NativeMethods.InputUnion
            {
                ki = new NativeMethods.KEYBDINPUT
                {
                    wVk = vk,
                    wScan = scan,
                    dwFlags = (keyUp ? NativeMethods.KEYEVENTF_KEYUP : 0) | (marked ? NativeMethods.KEYEVENTF_EXTENDEDKEY : 0)
                }
            }
        };
    }

    public static ushort ParseVirtualKey(string token)
    {
        var t = token.Trim().ToLowerInvariant();
        return t switch
        {
            "ctrl" or "control" => NativeMethods.VK_CONTROL,
            "shift" => NativeMethods.VK_SHIFT,
            "alt" or "menu" => NativeMethods.VK_MENU,
            "win" or "windows" or "meta" or "super" => NativeMethods.VK_LWIN,
            "enter" or "return" => NativeMethods.VK_RETURN,
            "esc" or "escape" => NativeMethods.VK_ESCAPE,
            "tab" => NativeMethods.VK_TAB,
            "space" or "spacebar" => NativeMethods.VK_SPACE,
            "backspace" or "back" => NativeMethods.VK_BACK,
            "delete" or "del" => NativeMethods.VK_DELETE,
            "insert" or "ins" => NativeMethods.VK_INSERT,
            "home" => NativeMethods.VK_HOME,
            "end" => NativeMethods.VK_END,
            "pageup" or "pgup" => NativeMethods.VK_PRIOR,
            "pagedown" or "pgdn" => NativeMethods.VK_NEXT,
            "up" or "arrowup" or "uparrow" => NativeMethods.VK_UP,
            "down" or "arrowdown" or "downarrow" => NativeMethods.VK_DOWN,
            "left" or "arrowleft" or "leftarrow" => NativeMethods.VK_LEFT,
            "right" or "arrowright" or "rightarrow" => NativeMethods.VK_RIGHT,
            "capslock" => 0x14, "printscreen" or "prtsc" or "prtscn" => 0x2C, "numlock" => 0x90, "scrolllock" => 0x91,
            "apps" or "contextmenu" => 0x5D,
            "f1" => 0x70, "f2" => 0x71, "f3" => 0x72, "f4" => 0x73,
            "f5" => 0x74, "f6" => 0x75, "f7" => 0x76, "f8" => 0x77,
            "f9" => 0x78, "f10" => 0x79, "f11" => 0x7A, "f12" => 0x7B,
            "volumemute" => 0xAD, "volumedown" => 0xAE, "volumeup" => 0xAF, "nexttrack" => 0xB0, "previoustrack" => 0xB1, "playpause" => 0xB3,
            "." or "period" or "dot" => 0xBE,
            "," or "comma" => 0xBC,
            "-" or "minus" or "hyphen" => 0xBD,
            "=" or "+" or "plus" or "equals" => 0xBB,
            "/" or "slash" => 0xBF,
            ";" or "semicolon" => 0xBA,
            "'" or "quote" => 0xDE,
            "[" => 0xDB,
            "]" => 0xDD,
            "\\" or "backslash" => 0xDC,
            _ when t.Length == 1 && char.IsAsciiLetter(t[0]) => (ushort)char.ToUpperInvariant(t[0]),
            _ when t.Length == 1 && char.IsAsciiDigit(t[0]) => (ushort)t[0],
            _ => 0
        };
    }

    /// <summary>
    /// A file on this computer opens in the program for its kind: a browser would only save a copy of a document. A page belongs in the browser, and is taken there directly.
    /// After a new browser has been installed Windows asks which one is to open such a file, and what was just made would stay behind that question.
    /// </summary>
    internal static string? BrowserFor(string address, string? named, WindfallConfig config, Func<string?> usual)
    {
        if (RiskPolicyEngine.LocalFile(address) is not { } file) return ResolveBrowserExecutable(named, config);
        var isPage = Path.GetExtension(file).ToLowerInvariant() is ".html" or ".htm" && !Directory.Exists(file);
        if (!isPage && string.IsNullOrWhiteSpace(named)) return null;
        return ResolveBrowserExecutable(named, config) ?? (isPage ? usual() : null);
    }

    /// <summary>The browser that web addresses open in on this computer, when it is one that is known.</summary>
    internal static string? UsualBrowser()
    {
        const int executable = 2, isProtocol = 0x1000;
        var length = 1024;
        var found = new System.Text.StringBuilder(length);
        return NativeMethods.AssocQueryString(isProtocol, executable, "https", "open", found, ref length) == 0 ? RiskPolicyEngine.BrowserProgram(found.ToString()) : null;
    }

    private static string? ResolveBrowserExecutable(string? explicitBrowser, WindfallConfig config)
    {
        if (!string.IsNullOrWhiteSpace(explicitBrowser))
        {
            // By its own name only: anything else would start that program with the address as its argument.
            return RiskPolicyEngine.BrowserProgram(explicitBrowser);
        }

        // If user is already inside a browser window, open the tab right inside that browser!
        var fg = WindowEnumerator.GetForegroundWindowInfo(config);
        if (fg is not null)
        {
            var p = fg.ProcessName.ToLowerInvariant();
            if (p is "chrome" or "msedge" or "firefox" or "brave")
                return p + ".exe";
        }

        // One that is open is the one the user is signed in to and has their pages in, also when something else is in front. Windows names the windows from the top down.
        return WindowEnumerator.ListVisibleWindows(config).Where(w => !w.IsPrivacyExcluded).Select(w => RiskPolicyEngine.BrowserProgram(w.ProcessName)).FirstOrDefault(b => b is not null);
    }

    internal static string? CheckPathSafety(
        IReadOnlyList<ScreenPoint> pts,
        Func<int, int, WindowInfo?> windowAt,
        Func<WindowInfo, bool>? isOwnWindow,
        bool blockElevated = true)
    {
        var checkedHandles = new HashSet<long>();
        foreach (var p in Stroke.Through(pts))
        {
            var win = windowAt(p.X, p.Y);
            if (win is null || !checkedHandles.Add(win.Handle)) continue;
            if (win.IsPrivacyExcluded || (blockElevated && win.IsElevated) || isOwnWindow?.Invoke(win) == true)
                return $"Nothing drawn: '{win.Title}' is a window Windfall keeps its hands off.";
        }
        return null;
    }

    private static bool IsInputMutation(ActionKind kind) =>
        kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.FocusWindow or ActionKind.OpenOrFocusApp or ActionKind.OpenUrl or ActionKind.LaunchApp or ActionKind.SnapWindow);

    private static bool IsCurrentProcessElevated() =>
        WindowEnumerator.IsProcessElevated((uint)Environment.ProcessId);

}
