using System.Diagnostics;
using System.Runtime.InteropServices;
using Windfall.Core.Audit;
using Windfall.Core.FastPath;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Capture;
using Windfall.Native.Hooks;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Native.Input;

public sealed class InputExecutor
{
    private readonly ElementRegistry _registry;
    private readonly UiTreeInspector _inspector;
    private readonly ScreenCapturer _capturer;
    private readonly RiskPolicyEngine _riskEngine;
    private readonly GlobalInputGuard _guard;
    private readonly AuditLogger _audit;
    private readonly MacroStore _macros;

    public Func<ActionStep, RiskDecision, string, Task<bool>>? ConfirmationHandler { get; set; }

    /// <summary>
    /// Non-blocking 60fps AI Virtual Cursor overlay callback (targetBounds, label, usedDirectUia).
    /// Animates smoothly on the overlay canvas without hijacking the physical mouse on Direct UIA actions.
    /// </summary>
    public Action<ScreenRect, string, bool>? VirtualCursorHandler { get; set; }

    public Action<AgentVisualState, string>? StateChangedHandler { get; set; }

    public InputExecutor(
        ElementRegistry registry,
        UiTreeInspector inspector,
        ScreenCapturer capturer,
        RiskPolicyEngine riskEngine,
        GlobalInputGuard guard,
        AuditLogger audit,
        MacroStore macros)
    {
        _registry = registry;
        _inspector = inspector;
        _capturer = capturer;
        _riskEngine = riskEngine;
        _guard = guard;
        _audit = audit;
        _macros = macros;
    }

    public async Task<ActionBatchResult> ExecuteBatchAsync(
        ActionBatchRequest request,
        SafetyMode activeMode,
        WindfallConfig config,
        CancellationToken ct = default)
    {
        var batchClock = Stopwatch.StartNew();

        if (_guard.IsEmergencyStopped)
        {
            return new ActionBatchResult(
                false, false, true, false, false, 0,
                "Emergency stop is latched (Esc x2). Click Resume on the Windfall pill to continue.",
                []);
        }

        var effectiveMode = request.DryRunOverride == true ? SafetyMode.DryRun : activeMode;
        var outcomes = new List<ActionStepOutcome>(request.Steps.Count);
        var executedStepsForRecorder = new List<ActionStep>();

        StateChangedHandler?.Invoke(AgentVisualState.Acting, request.IntentSummary ?? $"Running {request.Steps.Count} step(s)");
        _guard.BeginAgentActionWindow();

        try
        {
            for (var i = 0; i < request.Steps.Count; i++)
            {
                if (ct.IsCancellationRequested || _guard.IsEmergencyStopped)
                    return Finish(false, false, true, false, false, batchClock.ElapsedMilliseconds, "Halted by emergency stop (Esc x2).", outcomes);

                if (_guard.IsHumanInterrupted)
                    return Finish(false, true, false, false, false, batchClock.ElapsedMilliseconds, "Paused — Human Wins.", outcomes);

                var step = request.Steps[i];
                var targetEl = ResolveTargetElement(step, config);
                var fgWin = WindowEnumerator.GetForegroundWindowInfo(config);
                var decision = _riskEngine.Evaluate(step, targetEl, fgWin, effectiveMode, config);

                if (decision.HardBlocked)
                {
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "hard_blocked", decision.Reason, targetEl?.Bounds));
                    _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "action_blocked", effectiveMode.ToString(), fgWin?.Title ?? "", fgWin?.ProcessName ?? "", step.Kind.ToString(), false, decision.Reason));
                    return Finish(false, false, false, false, false, batchClock.ElapsedMilliseconds, decision.Reason, outcomes);
                }

                if (effectiveMode != SafetyMode.DryRun &&
                    fgWin is { IsElevated: true } &&
                    !IsCurrentProcessElevated() &&
                    IsInputMutation(step.Kind))
                {
                    var uacMsg = $"Target window '{fgWin.Title}' ({fgWin.ProcessName}) is running elevated (Administrator); blocked by Windows UIPI.";
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "uac_blocked", uacMsg, targetEl?.Bounds));
                    return Finish(false, false, false, false, true, batchClock.ElapsedMilliseconds, uacMsg, outcomes);
                }

                if (effectiveMode == SafetyMode.DryRun)
                {
                    outcomes.Add(new ActionStepOutcome(i, step.Kind, false, true, false, "dry_run_preview", decision.Reason, targetEl?.Bounds));
                    continue;
                }

                if (decision.RequiresConfirmation)
                {
                    _guard.EndAgentActionWindow();
                    StateChangedHandler?.Invoke(AgentVisualState.AwaitingConfirmation, decision.Reason);

                    var approved = false;
                    if (ConfirmationHandler is not null)
                        approved = await ConfirmationHandler(step, decision, DescribeStep(step, targetEl, fgWin));

                    if (!approved)
                    {
                        outcomes.Add(new ActionStepOutcome(i, step.Kind, false, false, true, "confirmation_denied", decision.Reason, targetEl?.Bounds));
                        _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "confirmation_denied", effectiveMode.ToString(), fgWin?.Title ?? "", fgWin?.ProcessName ?? "", decision.Reason, false));
                        return Finish(false, false, false, true, false, batchClock.ElapsedMilliseconds, $"Denied: {decision.Reason}", outcomes);
                    }

                    StateChangedHandler?.Invoke(AgentVisualState.Acting, "Approved");
                    _guard.BeginAgentActionWindow();
                }

                var stepOutcome = await ExecuteSingleStepAsync(i, step, targetEl, config, ct);
                outcomes.Add(stepOutcome);

                if (stepOutcome.Executed)
                {
                    executedStepsForRecorder.Add(step);
                    _audit.Log(new AuditEntry(DateTimeOffset.UtcNow, "action_executed", effectiveMode.ToString(), fgWin?.Title ?? "", fgWin?.ProcessName ?? "", DescribeStep(step, targetEl, fgWin), true, stepOutcome.Detail));
                }
                else
                {
                    return Finish(false, _guard.IsHumanInterrupted, _guard.IsEmergencyStopped, false, false, batchClock.ElapsedMilliseconds, stepOutcome.Detail ?? "Step failed.", outcomes);
                }
            }

            if (executedStepsForRecorder.Count > 0)
                _macros.RecordSuccessfulSteps(executedStepsForRecorder);

            var ms = batchClock.ElapsedMilliseconds;
            var doneLabel = request.IntentSummary is not null
                ? $"✓ {request.IntentSummary} ({ms} ms)"
                : $"✓ Done ({ms} ms)";

            return Finish(true, false, false, false, false, ms, doneLabel, outcomes);
        }
        finally
        {
            _guard.EndAgentActionWindow();
            GlobalInputGuard.ReleaseAllModifierKeys();
        }
    }

    private UiElementNode? ResolveTargetElement(ActionStep step, WindfallConfig config)
    {
        if (step.ElementId is int eid && _registry.TryGetElement(eid, out var byId))
            return byId;

        if (step.Kind is ActionKind.ClickSemantic or ActionKind.InvokeOrClickId or ActionKind.ClickId or ActionKind.SetValueOrType or ActionKind.TypeText &&
            !string.IsNullOrWhiteSpace(step.TargetName))
        {
            var match = LocalIntentRouter.FindMatchingUiaElement(step.TargetName, _registry.LatestSnapshot, step.ControlType);
            if (match is not null)
                return match;

            // Refresh live UIA snapshot (~15ms) and retry once.
            var fresh = _inspector.InspectWindow(step.WindowHandle, config, maxDepth: 20, maxElements: 220);
            return LocalIntentRouter.FindMatchingUiaElement(step.TargetName, fresh, step.ControlType);
        }

        return null;
    }

    private ActionBatchResult Finish(
        bool succeeded,
        bool interruptedByHuman,
        bool emergencyStopped,
        bool confirmationDenied,
        bool uacBlocked,
        long elapsedMs,
        string summary,
        IReadOnlyList<ActionStepOutcome> outcomes)
    {
        if (emergencyStopped)
            StateChangedHandler?.Invoke(AgentVisualState.EmergencyStopped, summary);
        else if (interruptedByHuman)
            StateChangedHandler?.Invoke(AgentVisualState.Paused, summary);
        else
            StateChangedHandler?.Invoke(AgentVisualState.Idle, summary);

        return new ActionBatchResult(succeeded, interruptedByHuman, emergencyStopped, confirmationDenied, uacBlocked, elapsedMs, summary, outcomes);
    }

    private async Task<ActionStepOutcome> ExecuteSingleStepAsync(
        int index,
        ActionStep step,
        UiElementNode? targetEl,
        WindfallConfig config,
        CancellationToken ct)
    {
        switch (step.Kind)
        {
            case ActionKind.ClickId:
            case ActionKind.InvokeOrClickId:
            case ActionKind.ClickSemantic:
            {
                if (targetEl is null || targetEl.Bounds.IsEmpty)
                {
                    var label = step.TargetName ?? $"ID {step.ElementId}";
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "element_not_found", $"Control '{label}' not found in active UIA tree.");
                }

                // Fast path: 2ms Direct UIA invocation (zero physical mouse hijack, smooth 60fps AI Virtual Cursor!).
                if (_registry.TryInvokeDirect(targetEl.Id, out var patternUsed))
                {
                    VirtualCursorHandler?.Invoke(targetEl.Bounds, $"Click '{targetEl.Name}'", true);
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_direct_uia", patternUsed, targetEl.Bounds);
                }

                // Fallback: physical mouse click via SendInput.
                await PreviewPhysicalClickAsync(targetEl.Bounds, $"Click '{targetEl.Name}'", config, ct);
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);

                MoveMouseAbsolute(targetEl.Bounds.CenterX, targetEl.Bounds.CenterY);
                SendMouseClick(rightButton: false, doubleClick: false);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_sendinput", null, targetEl.Bounds);
            }

            case ActionKind.DoubleClickId:
            case ActionKind.RightClickId:
            case ActionKind.HoverId:
            {
                if (targetEl is null || targetEl.Bounds.IsEmpty)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "element_not_found", $"Element ID {step.ElementId} not found.");

                await PreviewPhysicalClickAsync(targetEl.Bounds, $"{step.Kind} '{targetEl.Name}'", config, ct);
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);

                MoveMouseAbsolute(targetEl.Bounds.CenterX, targetEl.Bounds.CenterY);
                if (step.Kind == ActionKind.DoubleClickId) SendMouseClick(rightButton: false, doubleClick: true);
                else if (step.Kind == ActionKind.RightClickId) SendMouseClick(rightButton: true, doubleClick: false);

                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", null, targetEl.Bounds);
            }

            case ActionKind.ClickXy:
            case ActionKind.DoubleClickXy:
            case ActionKind.RightClickXy:
            case ActionKind.HoverXy:
            {
                if (step.X is null || step.Y is null)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "X and Y are required.");

                var rect = new ScreenRect(step.X.Value - 16, step.Y.Value - 16, 32, 32);
                await PreviewPhysicalClickAsync(rect, $"{step.Kind} ({step.X},{step.Y})", config, ct);
                if (CheckInterrupted()) return InterruptedOutcome(index, step.Kind);

                MoveMouseAbsolute(step.X.Value, step.Y.Value);
                if (step.Kind == ActionKind.ClickXy) SendMouseClick(rightButton: false, doubleClick: false);
                else if (step.Kind == ActionKind.DoubleClickXy) SendMouseClick(rightButton: false, doubleClick: true);
                else if (step.Kind == ActionKind.RightClickXy) SendMouseClick(rightButton: true, doubleClick: false);

                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", null, rect);
            }

            case ActionKind.TypeText:
            case ActionKind.SetValueOrType:
            {
                var text = step.EffectiveText;

                // Try 2ms Direct UIA ValuePattern when an ElementId/TargetName is provided and ClearFirst is not forcing keyboard replacement.
                if (step.Kind == ActionKind.SetValueOrType &&
                    targetEl is not null &&
                    !step.ClearFirst &&
                    _registry.TrySetValueDirect(targetEl.Id, text))
                {
                    VirtualCursorHandler?.Invoke(targetEl.Bounds, $"Set '{targetEl.Name}'", true);
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_direct_uia", $"Set {text.Length} chars via ValuePattern.", targetEl.Bounds);
                }

                // For React/Electron/ProseMirror contenteditable boxes (or explicit coordinates), ensure focus is inside the target input first!
                if (targetEl is not null && !targetEl.Bounds.IsEmpty)
                {
                    if (!_registry.TryFocusDirect(targetEl.Id))
                    {
                        MoveMouseAbsolute(targetEl.Bounds.CenterX, targetEl.Bounds.CenterY);
                        SendMouseClick(rightButton: false, doubleClick: false);
                    }
                    else
                    {
                        VirtualCursorHandler?.Invoke(targetEl.Bounds, $"Focus '{targetEl.Name}'", true);
                    }
                    await Task.Delay(30, ct);
                }
                else if (step.X is int tx && step.Y is int ty)
                {
                    MoveMouseAbsolute(tx, ty);
                    SendMouseClick(rightButton: false, doubleClick: false);
                    await Task.Delay(30, ct);
                }

                if (step.ClearFirst)
                {
                    SendKeyCombo("ctrl+a");
                    await Task.Delay(22, ct);
                    SendKeyCombo("backspace");
                    await Task.Delay(22, ct);
                }
                SendUnicodeText(text);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Typed {text.Length} chars.", targetEl?.Bounds);
            }

            case ActionKind.OpenUrl:
            {
                var rawUrl = step.EffectiveText;
                if (string.IsNullOrWhiteSpace(rawUrl))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "Url or Text is required for OpenUrl.");

                if (!Windfall.Core.Memory.WindfallMemoryStore.TryNormalizeUrlOrDomain(rawUrl, out var finalUrl))
                    finalUrl = rawUrl;

                var browserExe = ResolveBrowserExecutable(step.AppOrTitle, config);
                if (!string.IsNullOrWhiteSpace(browserExe))
                {
                    var psi = new ProcessStartInfo { FileName = browserExe, UseShellExecute = true };
                    psi.ArgumentList.Add(finalUrl);
                    Process.Start(psi);
                }
                else
                {
                    Process.Start(new ProcessStartInfo { FileName = finalUrl, UseShellExecute = true });
                }

                await Task.Delay(60, ct);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Opened {finalUrl}");
            }

            case ActionKind.KeyCombo:
            {
                if (string.IsNullOrWhiteSpace(step.Keys))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "Keys is required.");

                // Resilient fallback: if an LLM mistakenly passes literal sentence text into KeyCombo instead of SetValueOrType, paste it cleanly!
                if (step.Keys.Contains(' ') && !step.Keys.Contains('+'))
                {
                    SendUnicodeText(step.Keys);
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "ok_typed_fallback", $"Typed {step.Keys.Length} chars.");
                }

                SendKeyCombo(step.Keys);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Sent {step.Keys}.");
            }

            case ActionKind.Scroll:
            {
                if (step.X is int sx && step.Y is int sy)
                    MoveMouseAbsolute(sx, sy);
                var delta = step.ScrollDelta ?? -360;
                SendMouseWheel(delta);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Scrolled {delta}.");
            }

            case ActionKind.Drag:
            {
                if (step.X is null || step.Y is null || step.ToX is null || step.ToY is null)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "X, Y, ToX, ToY required for drag.");

                MoveMouseAbsolute(step.X.Value, step.Y.Value);
                SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTDOWN);
                await Task.Delay(30, ct);
                MoveMouseAbsolute(step.ToX.Value, step.ToY.Value);
                await Task.Delay(30, ct);
                SendMouseButton(NativeMethods.MOUSEEVENTF_LEFTUP);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok");
            }

            case ActionKind.FocusWindow:
            {
                var hWnd = FindTargetWindowHandle(step.WindowHandle, step.AppOrTitle, config);
                if (hWnd == nint.Zero)
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "window_not_found", $"Could not find open window '{step.AppOrTitle}'.");

                var ok = WindowEnumerator.FocusWindow(hWnd);
                await WaitUntilForegroundAsync(hWnd, 250, ct);
                return new ActionStepOutcome(index, step.Kind, ok, false, false, ok ? "ok" : "focus_failed");
            }

            case ActionKind.OpenOrFocusApp:
            {
                var hint = step.TargetName ?? step.AppOrTitle ?? string.Empty;
                var existing = FindTargetWindowHandle(step.WindowHandle, hint, config);

                if (existing != nint.Zero)
                {
                    WindowEnumerator.FocusWindow(existing);
                    await WaitUntilForegroundAsync(existing, 300, ct);

                    if (step.OpenNewTabIfRunning)
                    {
                        SendKeyCombo("ctrl+n");
                        await Task.Delay(65, ct);
                    }
                    return new ActionStepOutcome(index, step.Kind, true, false, false, "focused_existing", $"Focused running '{hint}'.");
                }

                // Not running yet — launch and event-poll at 25ms ticks until foreground window appears!
                if (string.IsNullOrWhiteSpace(step.AppOrTitle))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "AppOrTitle is required.");

                var prevFg = NativeMethods.GetForegroundWindow();
                Process.Start(new ProcessStartInfo { FileName = step.AppOrTitle, UseShellExecute = true });

                var sw = Stopwatch.StartNew();
                var maxWait = Math.Clamp(step.TimeoutMs ?? 1400, 150, 5000);
                while (sw.ElapsedMilliseconds < maxWait && !ct.IsCancellationRequested)
                {
                    await Task.Delay(25, ct);
                    var curFg = NativeMethods.GetForegroundWindow();
                    if (curFg != nint.Zero && curFg != prevFg)
                    {
                        await Task.Delay(75, ct);
                        break;
                    }
                }
                return new ActionStepOutcome(index, step.Kind, true, false, false, "launched_new", $"Launched {step.AppOrTitle} in {sw.ElapsedMilliseconds}ms.");
            }

            case ActionKind.LaunchApp:
            {
                if (string.IsNullOrWhiteSpace(step.AppOrTitle))
                    return new ActionStepOutcome(index, step.Kind, false, false, false, "invalid_args", "AppOrTitle is required.");

                var prevFg = NativeMethods.GetForegroundWindow();
                Process.Start(new ProcessStartInfo { FileName = step.AppOrTitle, UseShellExecute = true });

                var maxWait = Math.Clamp(step.TimeoutMs ?? 1400, 150, 5000);
                var sw = Stopwatch.StartNew();
                while (sw.ElapsedMilliseconds < maxWait && !ct.IsCancellationRequested)
                {
                    await Task.Delay(25, ct);
                    var curFg = NativeMethods.GetForegroundWindow();
                    if (curFg != nint.Zero && curFg != prevFg)
                    {
                        await Task.Delay(75, ct);
                        break;
                    }
                }
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok", $"Launched {step.AppOrTitle} ({sw.ElapsedMilliseconds}ms).");
            }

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
                await Task.Delay(Math.Clamp(step.TimeoutMs ?? 120, 10, 10000), ct);
                return new ActionStepOutcome(index, step.Kind, true, false, false, "ok");
            }

            case ActionKind.WaitUiChange:
            {
                var fg = WindowEnumerator.GetForegroundWindowInfo(config);
                var bounds = fg?.Bounds ?? WindowEnumerator.GetVirtualScreenBounds();
                var baseline = _capturer.CaptureCurrentHash(bounds);
                var timeout = Math.Clamp(step.TimeoutMs ?? 1200, 80, 8000);
                var sw = Stopwatch.StartNew();

                while (sw.ElapsedMilliseconds < timeout && !ct.IsCancellationRequested && !CheckInterrupted())
                {
                    await Task.Delay(55, ct);
                    var current = _capturer.CaptureCurrentHash(bounds);
                    if (ScreenCapturer.HammingDistance(baseline, current) > 2)
                        return new ActionStepOutcome(index, step.Kind, true, false, false, "changed", $"UI updated in {sw.ElapsedMilliseconds}ms.");
                }

                return new ActionStepOutcome(index, step.Kind, true, false, false, "timeout_no_change", $"No visual delta within {timeout}ms.");
            }

            default:
                return new ActionStepOutcome(index, step.Kind, false, false, false, "unsupported", $"Unsupported action {step.Kind}.");
        }
    }

    private static nint FindTargetWindowHandle(long? explicitHandle, string? appOrTitle, WindfallConfig config)
    {
        if (explicitHandle is > 0)
            return new nint(explicitHandle.Value);

        if (string.IsNullOrWhiteSpace(appOrTitle))
            return nint.Zero;

        var windows = WindowEnumerator.ListVisibleWindows(config);
        var match = windows.FirstOrDefault(w =>
                        w.ProcessName.Equals(appOrTitle, StringComparison.OrdinalIgnoreCase)) ??
                    windows.FirstOrDefault(w =>
                        w.ProcessName.Contains(appOrTitle, StringComparison.OrdinalIgnoreCase) ||
                        w.Title.Contains(appOrTitle, StringComparison.OrdinalIgnoreCase));

        return match is not null ? new nint(match.Handle) : nint.Zero;
    }

    private static async Task WaitUntilForegroundAsync(nint targetHwnd, int maxWaitMs, CancellationToken ct)
    {
        var sw = Stopwatch.StartNew();
        while (sw.ElapsedMilliseconds < maxWaitMs && !ct.IsCancellationRequested)
        {
            if (NativeMethods.GetForegroundWindow() == targetHwnd)
                return;
            await Task.Delay(20, ct);
        }
    }

    private async Task PreviewPhysicalClickAsync(ScreenRect rect, string label, WindfallConfig config, CancellationToken ct)
    {
        VirtualCursorHandler?.Invoke(rect, label, false);
        if (config.GhostCursorPreviewMs > 0)
            await Task.Delay(Math.Clamp(config.GhostCursorPreviewMs, 15, 250), ct);
    }

    private bool CheckInterrupted() => _guard.IsEmergencyStopped || _guard.IsHumanInterrupted;

    private static ActionStepOutcome InterruptedOutcome(int index, ActionKind kind) =>
        new(index, kind, false, false, false, "interrupted", "Interrupted before execution.");

    private void MoveMouseAbsolute(int physicalX, int physicalY)
    {
        var virt = WindowEnumerator.GetVirtualScreenBounds();
        var normX = (int)Math.Round((physicalX - virt.X) * 65535.0 / Math.Max(1, virt.Width - 1));
        var normY = (int)Math.Round((physicalY - virt.Y) * 65535.0 / Math.Max(1, virt.Height - 1));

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

        NativeMethods.SendInput(1, inputs, Marshal.SizeOf<NativeMethods.INPUT>());
    }

    private static void SendMouseClick(bool rightButton, bool doubleClick)
    {
        var down = rightButton ? NativeMethods.MOUSEEVENTF_RIGHTDOWN : NativeMethods.MOUSEEVENTF_LEFTDOWN;
        var up = rightButton ? NativeMethods.MOUSEEVENTF_RIGHTUP : NativeMethods.MOUSEEVENTF_LEFTUP;

        var count = doubleClick ? 2 : 1;
        for (var i = 0; i < count; i++)
        {
            var inputs = new[]
            {
                new NativeMethods.INPUT { Type = NativeMethods.INPUT_MOUSE, U = new NativeMethods.InputUnion { mi = new NativeMethods.MOUSEINPUT { dwFlags = down } } },
                new NativeMethods.INPUT { Type = NativeMethods.INPUT_MOUSE, U = new NativeMethods.InputUnion { mi = new NativeMethods.MOUSEINPUT { dwFlags = up } } }
            };
            NativeMethods.SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<NativeMethods.INPUT>());
            if (doubleClick && i == 0) Thread.Sleep(35);
        }
    }

    private static void SendMouseButton(uint flag)
    {
        var inputs = new[]
        {
            new NativeMethods.INPUT { Type = NativeMethods.INPUT_MOUSE, U = new NativeMethods.InputUnion { mi = new NativeMethods.MOUSEINPUT { dwFlags = flag } } }
        };
        NativeMethods.SendInput(1, inputs, Marshal.SizeOf<NativeMethods.INPUT>());
    }

    private static void SendMouseWheel(int delta)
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
        NativeMethods.SendInput(1, inputs, Marshal.SizeOf<NativeMethods.INPUT>());
    }

    private static void SendUnicodeText(string text)
    {
        if (string.IsNullOrEmpty(text)) return;

        if (text.Length >= 2 && TryPastePreservingClipboard(text))
            return;

        foreach (var ch in text)
        {
            if (ch == '\r') continue;
            if (ch == '\n')
            {
                var nl = new[] { MakeKey(NativeMethods.VK_RETURN, false), MakeKey(NativeMethods.VK_RETURN, true) };
                NativeMethods.SendInput(2, nl, Marshal.SizeOf<NativeMethods.INPUT>());
                Thread.Sleep(5);
                continue;
            }
            if (ch == '\t')
            {
                var tab = new[] { MakeKey(NativeMethods.VK_TAB, false), MakeKey(NativeMethods.VK_TAB, true) };
                NativeMethods.SendInput(2, tab, Marshal.SizeOf<NativeMethods.INPUT>());
                Thread.Sleep(5);
                continue;
            }

            var pair = new[]
            {
                new NativeMethods.INPUT
                {
                    Type = NativeMethods.INPUT_KEYBOARD,
                    U = new NativeMethods.InputUnion
                    {
                        ki = new NativeMethods.KEYBDINPUT { wVk = 0, wScan = ch, dwFlags = NativeMethods.KEYEVENTF_UNICODE }
                    }
                },
                new NativeMethods.INPUT
                {
                    Type = NativeMethods.INPUT_KEYBOARD,
                    U = new NativeMethods.InputUnion
                    {
                        ki = new NativeMethods.KEYBDINPUT { wVk = 0, wScan = ch, dwFlags = NativeMethods.KEYEVENTF_UNICODE | NativeMethods.KEYEVENTF_KEYUP }
                    }
                }
            };
            NativeMethods.SendInput(2, pair, Marshal.SizeOf<NativeMethods.INPUT>());
            Thread.Sleep(4);
        }
    }

    private static bool TryPastePreservingClipboard(string text)
    {
        string? previousText = null;
        var hadPreviousText = false;
        var setOk = false;

        RunOnStaThread(() =>
        {
            try
            {
                if (System.Windows.Clipboard.ContainsText())
                {
                    previousText = System.Windows.Clipboard.GetText();
                    hadPreviousText = true;
                }
                System.Windows.Clipboard.SetText(text);
                setOk = true;
            }
            catch
            {
                setOk = false;
            }
        });

        if (!setOk)
            return false;

        SendKeyCombo("ctrl+v");
        Thread.Sleep(45);

        if (hadPreviousText && previousText is not null)
        {
            RunOnStaThread(() =>
            {
                try { System.Windows.Clipboard.SetText(previousText); } catch { }
            });
        }

        return true;
    }

    private static void RunOnStaThread(Action action)
    {
        if (Thread.CurrentThread.GetApartmentState() == ApartmentState.STA)
        {
            action();
            return;
        }

        var t = new Thread(() =>
        {
            try { action(); } catch { }
        });
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
        t.Join(TimeSpan.FromSeconds(1));
    }

    private static void SendKeyCombo(string combo)
    {
        var tokens = combo.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        var vks = tokens.Select(ParseVirtualKey).Where(vk => vk != 0).ToArray();
        if (vks.Length == 0) return;

        var inputs = new List<NativeMethods.INPUT>(vks.Length * 2);
        foreach (var vk in vks) inputs.Add(MakeKey(vk, false));
        for (var i = vks.Length - 1; i >= 0; i--) inputs.Add(MakeKey(vks[i], true));

        NativeMethods.SendInput((uint)inputs.Count, inputs.ToArray(), Marshal.SizeOf<NativeMethods.INPUT>());
    }

    private static NativeMethods.INPUT MakeKey(ushort vk, bool keyUp) => new()
    {
        Type = NativeMethods.INPUT_KEYBOARD,
        U = new NativeMethods.InputUnion
        {
            ki = new NativeMethods.KEYBDINPUT
            {
                wVk = vk,
                dwFlags = keyUp ? NativeMethods.KEYEVENTF_KEYUP : 0
            }
        }
    };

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
            "space" => NativeMethods.VK_SPACE,
            "backspace" or "back" => NativeMethods.VK_BACK,
            "delete" or "del" => NativeMethods.VK_DELETE,
            "insert" or "ins" => NativeMethods.VK_INSERT,
            "home" => NativeMethods.VK_HOME,
            "end" => NativeMethods.VK_END,
            "pageup" or "pgup" => NativeMethods.VK_PRIOR,
            "pagedown" or "pgdn" => NativeMethods.VK_NEXT,
            "up" => NativeMethods.VK_UP,
            "down" => NativeMethods.VK_DOWN,
            "left" => NativeMethods.VK_LEFT,
            "right" => NativeMethods.VK_RIGHT,
            "f1" => 0x70, "f2" => 0x71, "f3" => 0x72, "f4" => 0x73,
            "f5" => 0x74, "f6" => 0x75, "f7" => 0x76, "f8" => 0x77,
            "f9" => 0x78, "f10" => 0x79, "f11" => 0x7A, "f12" => 0x7B,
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

    private static string? ResolveBrowserExecutable(string? explicitBrowser, WindfallConfig config)
    {
        if (!string.IsNullOrWhiteSpace(explicitBrowser))
        {
            var b = explicitBrowser.Trim().ToLowerInvariant();
            if (b.Contains("chrome")) return "chrome.exe";
            if (b.Contains("edge")) return "msedge.exe";
            if (b.Contains("firefox")) return "firefox.exe";
            return explicitBrowser;
        }

        // If user is already inside a browser window, open the tab right inside that browser!
        var fg = WindowEnumerator.GetForegroundWindowInfo(config);
        if (fg is not null)
        {
            var p = fg.ProcessName.ToLowerInvariant();
            if (p is "chrome" or "msedge" or "firefox" or "brave")
                return p + ".exe";
        }

        return null;
    }

    private static bool IsInputMutation(ActionKind kind) =>
        kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.FocusWindow or ActionKind.OpenOrFocusApp or ActionKind.OpenUrl or ActionKind.LaunchApp or ActionKind.SnapWindow);

    private static bool IsCurrentProcessElevated() =>
        WindowEnumerator.IsProcessElevated((uint)Environment.ProcessId);

    private static string DescribeStep(ActionStep step, UiElementNode? el, WindowInfo? win)
    {
        var target = el is not null ? $"[{el.Id}] {el.ControlType} '{el.Name}'" : step.TargetName ?? step.AppOrTitle ?? step.Keys ?? $"({step.X},{step.Y})";
        var w = win is not null ? $" in '{win.Title}'" : "";
        return $"{step.Kind} {target}{w}";
    }
}
