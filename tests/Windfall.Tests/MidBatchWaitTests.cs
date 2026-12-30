using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Threading;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.World;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// Verifies Trick 2: waiting mid-batch for a named control (waitMs) in a single desktop_act_batch call,
/// ensuring the safety check (confirmation, PasswordBox hard block, Privacy Shield hard block) always runs
/// once the control is actually found, and that ordinary clicks add zero extra UIA walks.
/// </summary>
[Collection("RealWindow")]
public sealed class MidBatchWaitTests : IDisposable
{
    private readonly DelayedControlWindow _window = new();
    private readonly ElementRegistry _registry = new();
    private readonly UiTreeInspector _inspector;
    private readonly InputExecutor _executor;
    private readonly MacroStore _macros = new();
    private readonly GlobalInputGuard _guard = new();
    private readonly string _auditPath = Path.Combine(Path.GetTempPath(), $"windfall-midwait-{Guid.NewGuid():N}.jsonl");

    private Func<ActionStep, RiskDecision, Question, CancellationToken, Task<bool>>? _confirm;

    public MidBatchWaitTests()
    {
        _inspector = new UiTreeInspector(_registry);
        _executor = new InputExecutor(_registry, _inspector, new RiskPolicyEngine(), _guard, new AuditLogger(_auditPath), _macros)
        {
            OpensPrograms = _ => true,
            ConfirmationHandler = (step, decision, q, ct) =>
            {
                if (Environment.IsPrivilegedProcess && decision.Reason.Contains("runs as administrator")) return Task.FromResult(true);
                return _confirm is not null ? _confirm(step, decision, q, ct) : Task.FromResult(false);
            }
        };
    }

    public void Dispose()
    {
        _window.Dispose();
        if (File.Exists(_auditPath)) File.Delete(_auditPath);
    }

    private UiTreeSnapshot Look() => _inspector.InspectWindow(_window.Handle, new WindfallConfig());
    private static UiElementNode Find(UiTreeSnapshot tree, string name) => tree.Elements.Single(e => e.Name == name);

    private Task<ActionBatchResult> Do(SafetyMode mode, CancellationToken ct, params ActionStep[] steps) =>
        _executor.ExecuteBatchAsync(new ActionBatchRequest(steps), mode, new WindfallConfig(), ct);

    [Fact]
    public async Task MidBatchWait_FindsAndClicksDelayedNamedControlInSingleBatch()
    {
        var openId = Find(Look(), "Öppna panel").Id;

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openId, TargetName: "Öppna panel"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Visa detaljer", WaitMs: 3000));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.True(res.Outcomes[0].Executed);
        Assert.True(res.Outcomes[1].Executed);
        Assert.Contains("Visa detaljer", _window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_IgnoresNearMatchThatAppearsFirstAndWaitsForExactName()
    {
        Look();
        // Start from neither control present: near match "Save as…" appears first (80 ms),
        // and exact "Save" appears later (650 ms) after multiple poll ticks have already seen "Save as…".
        _window.RevealLater("Save as…", delayMs: 80);
        _window.RevealLater("Save", delayMs: 650);

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Save", ControlType: "Button", WaitMs: 3500));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Single(res.Outcomes);
        Assert.Contains("Save", _window.PressedSoFar());
        Assert.DoesNotContain("Save as…", _window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_TimesOutRatherThanClickingNearMatchWhenExactNeverAppears()
    {
        Look();
        _window.RevealLater("Save as…", delayMs: 50);

        // Near match "Save as…" appears right away, but exact "Save" never arrives.
        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Save", ControlType: "Button", WaitMs: 500));

        Assert.False(res.Succeeded);
        Assert.Equal("element_not_found", Assert.Single(res.Outcomes).Status);
        Assert.DoesNotContain("Save as…", _window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_TakesWhatIsCalledJustThat_WhenAnotherKindWasGuessed()
    {
        Look();
        _window.RevealLater("Options", delayMs: 100);

        var clock = Stopwatch.StartNew();
        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Options", ControlType: "MenuItem", WaitMs: 8000));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Contains("Options", _window.PressedSoFar());
        Assert.InRange(clock.ElapsedMilliseconds, 0, 7000);
    }

    [Fact]
    public async Task WhatComesUpOnlySometimes_IsPressedWhenItIsThere_AndLeftOutWhenItIsNot()
    {
        Look();
        _window.RevealLater("Replace it", delayMs: 300);

        var clock = Stopwatch.StartNew();
        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.WaitMs, TimeoutMs: 50),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Replace it", ControlType: "Button", IfThere: true, WaitMs: 5000),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Keep both", ControlType: "Button", IfThere: true),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Skip it", ControlType: "Button", IfThere: true),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Replace it", ControlType: "Button"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Equal(["Replace it", "Replace it"], _window.PressedSoFar().Where(p => p == "Replace it"));
        Assert.Equal(["not_there", "not_there"], res.Outcomes.Where(o => o.Index is 2 or 3).Select(o => o.Status));
        Assert.All(res.Outcomes.Where(o => o.Index is 2 or 3), o => Assert.False(o.Executed));
        Assert.InRange(clock.ElapsedMilliseconds, 0, 20000);
    }

    [Fact]
    public async Task MidBatchWait_DoesNotTakeTheButtonBesideAFieldForTheField()
    {
        Look();
        _window.RevealLater("Search", delayMs: 50);

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Search", ControlType: "Edit", WaitMs: 2000));

        Assert.False(res.Succeeded);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_FindsAFieldWithoutTheColonOfItsLabel()
    {
        Look();
        // As in the Run box, whose arrow is called just that.
        _window.RevealLater("Öppna", delayMs: 50);
        _window.RevealFieldLater("Öppna:", delayMs: 300);

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.SetValueOrType, TargetName: "Öppna", ControlType: "Edit", Text: "vinter", WaitMs: 3000));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Equal("vinter", Find(Look(), "Öppna:").Value);
    }

    [Fact]
    public async Task MidBatchWait_FindsAndClicksControlInDelayedOwnedDialog()
    {
        var openDialogId = Find(Look(), "Visa dialog").Id;

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openDialogId, TargetName: "Visa dialog"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Fortsätt", WaitMs: 3000));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.Contains("Fortsätt", _window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_RunsSafetyConfirmationAfterDelayedDestructiveButtonIsFound()
    {
        var openId = Find(Look(), "Öppna filalternativ").Id;
        var askedReasons = new List<string>();
        _confirm = (_, decision, _, _) =>
        {
            askedReasons.Add(decision.Reason);
            return Task.FromResult(false);
        };

        var denied = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openId, TargetName: "Öppna filalternativ"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Delete all files", WaitMs: 3000));

        Assert.False(denied.Succeeded);
        Assert.True(denied.ConfirmationDenied);
        Assert.Equal(2, denied.Outcomes.Count);
        Assert.True(denied.Outcomes[0].Executed);
        Assert.Equal("confirmation_denied", denied.Outcomes[1].Status);
        Assert.Single(askedReasons);
        Assert.DoesNotContain("Delete all files", _window.PressedSoFar());

        // Now approve when asked; the button should be clicked cleanly after confirmation.
        _confirm = (_, _, _, _) => Task.FromResult(true);
        var approved = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Delete all files", WaitMs: 1500));

        Assert.True(approved.Succeeded, approved.Summary);
        Assert.Contains("Delete all files", _window.PressedSoFar());
    }

    /// <summary>Whoever reads "hands off" is to have something done on the screen, and not only asked about or refused.</summary>
    [Fact]
    public async Task ItIsSaidToActOnlyWhenItDoes()
    {
        List<string> told = [];
        var wasOnScreen = false;
        _executor.Acts = what => { told.Add(what); wasOnScreen = _executor.IsOnScreen; };
        // Not there.
        await Do(SafetyMode.TieredLive, CancellationToken.None, new ActionStep(ActionKind.ClickSemantic, TargetName: "Finns inte", WaitMs: 1));
        // Only told of.
        var open = new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Öppna filalternativ").Id, TargetName: "Öppna filalternativ");
        await Do(SafetyMode.DryRun, CancellationToken.None, open);
        Assert.Empty(told);
        await _executor.ExecuteBatchAsync(new ActionBatchRequest([open, new ActionStep(ActionKind.WaitMs, TimeoutMs: 700)], IntentSummary: "Opening"), SafetyMode.TieredLive, new WindfallConfig());
        Assert.Equal("Opening", Assert.Single(told));
        Assert.Equal((true, false), (wasOnScreen, _executor.IsOnScreen));

        // Asked about, and a no.
        told.Clear();
        var atTheQuestion = -1;
        var yes = false;
        _confirm = (_, _, _, _) => { atTheQuestion = told.Count; return Task.FromResult(yes); };
        var delete = new ActionStep(ActionKind.ClickSemantic, TargetName: "Delete all files", WaitMs: 1500);
        Assert.True((await Do(SafetyMode.TieredLive, CancellationToken.None, delete)).ConfirmationDenied);
        Assert.Equal((0, 0), (atTheQuestion, told.Count));
        yes = true;
        Assert.True((await Do(SafetyMode.TieredLive, CancellationToken.None, delete)).Succeeded);
        Assert.Equal((0, 1), (atTheQuestion, told.Count));
    }

    [Fact]
    public async Task MidBatchWait_ChecksNearbyDestructiveQuestionWhenDelayedOkButtonAppears()
    {
        var openId = Find(Look(), "Öppna varning").Id;
        var confirmationAsked = false;
        _confirm = (_, decision, _, _) =>
        {
            confirmationAsked = true;
            Assert.Equal(RiskTier.Destructive, decision.Tier);
            return Task.FromResult(false);
        };

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openId, TargetName: "Öppna varning"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "OK", WaitMs: 3000));

        Assert.False(res.Succeeded);
        Assert.True(res.ConfirmationDenied);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.True(res.Outcomes[0].Executed);
        Assert.Equal("confirmation_denied", res.Outcomes[1].Status);
        Assert.True(confirmationAsked, "Safety confirmation must run after the delayed OK button and its destructive question are found.");
        Assert.DoesNotContain("Dangerous OK", _window.PressedSoFar());
    }

    [Fact]
    public async Task MidBatchWait_HardBlocksDelayedPasswordFieldEvenInFullLive()
    {
        var openId = Find(Look(), "Öppna inloggning").Id;

        var res = await Do(SafetyMode.FullLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openId, TargetName: "Öppna inloggning"),
            new ActionStep(ActionKind.SetValueOrType, TargetName: "Hemligt lösenord", Text: "hunter2", WaitMs: 3000));

        Assert.False(res.Succeeded);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.True(res.Outcomes[0].Executed);
        Assert.True(res.Outcomes[1].Blocked);
        Assert.Equal("hard_blocked", res.Outcomes[1].Status);
        Assert.Equal(string.Empty, _window.PasswordText());
    }

    [Fact]
    public async Task MidBatchWait_HardBlocksDelayedPrivateDialogImmediatelyWithoutTitleLeak()
    {
        var openId = Find(Look(), "Visa privat dialog").Id;
        var sw = Stopwatch.StartNew();

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: openId, TargetName: "Visa privat dialog"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Fortsätt", WaitMs: 4000));
        sw.Stop();

        Assert.False(res.Succeeded);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.True(res.Outcomes[1].Blocked);
        Assert.Equal("hard_blocked", res.Outcomes[1].Status);
        Assert.DoesNotContain("Acme Bank", res.Summary);
        Assert.DoesNotContain("InPrivate", res.Summary);
    }

    [Fact]
    public async Task MidBatchWait_StopsPromptlyOnCancellationAndClampsBounds()
    {
        Assert.Equal(0, InputExecutor.StepControlWaitMs(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 1, TargetName: "Save", WaitMs: 2000), SafetyMode.TieredLive));
        Assert.Equal(0, InputExecutor.StepControlWaitMs(new ActionStep(ActionKind.ClickSemantic, TargetName: "Save", WaitMs: 2000), SafetyMode.DryRun));
        Assert.Equal(InputExecutor.MaxControlWaitMs, InputExecutor.StepControlWaitMs(new ActionStep(ActionKind.ClickSemantic, TargetName: "Save", WaitMs: 60000), SafetyMode.TieredLive));

        Look();
        using var cts = new CancellationTokenSource(TimeSpan.FromMilliseconds(350));
        var sw = Stopwatch.StartNew();
        var res = await Do(SafetyMode.TieredLive, cts.Token,
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Kommer aldrig", WaitMs: 5000));
        sw.Stop();

        Assert.False(res.Succeeded);
        Assert.True(sw.ElapsedMilliseconds < 2500, $"Expected cancellation well before 5000 ms waitMs, took {sw.ElapsedMilliseconds} ms.");
    }

    [Fact]
    public async Task OrdinaryClickWithoutWaitMs_AddsZeroExtraUiaWalks()
    {
        var before = Look();
        var quietId = Find(before, "Stilla knapp").Id;
        var snapBefore = before.SnapshotId;

        var res = await Do(SafetyMode.TieredLive, CancellationToken.None,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: quietId, TargetName: "Stilla knapp"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Equal(snapBefore, _registry.LatestSnapshot!.SnapshotId);
        Assert.Contains("Stilla knapp", _window.PressedSoFar());
    }

    [Theory]
    [InlineData("Thunderbird", "thunderbird", true)]
    [InlineData("Blender 5.3", "blender", true)]
    [InlineData("VLC media player", "VLC media player", true)]
    [InlineData("Word", "Microsoft Word", true)]
    [InlineData("LibreOffice Writer", "LibreOffice", true)]
    [InlineData("Task", "backgroundTaskHost", false)]
    [InlineData("Back", "Background helper", false)]
    [InlineData("OK", "okta", false)]
    [InlineData(null, "thunderbird", false)]
    [InlineData("Thunderbird", null, false)]
    public void AProgram_IsKnownByWhatWasPressed(string? pressed, string? program, bool isIt) => Assert.Equal(isIt, StartingProgram.IsCalled(pressed, program));

    [Fact]
    public async Task AProgramThatIsSlowToStart_IsWaitedFor()
    {
        var before = DateTime.Now;
        Assert.Null(StartingProgram.OnItsWay("Slowpoke", before));
        var slow = Find(Look(), "Slowpoke").Id;
        var steps = new ActionStep[] { new(ActionKind.InvokeOrClickId, ElementId: slow, TargetName: "Slowpoke"), new(ActionKind.WaitMs, TimeoutMs: 1000) };
        Assert.All((await Do(SafetyMode.TieredLive, CancellationToken.None, [steps[1]])).Outcomes, o => Assert.DoesNotContain("slow to start", o.Detail ?? ""));
        var said = new List<ActionStepOutcome>();
        // On a slow computer the wait can take longer than one turn. Then it is told that it is on its way.
        for (var turn = 0; turn < 4 && !said.Any(o => o.Detail?.Contains("was slow to start") == true); turn++)
        {
            var res = await Do(SafetyMode.TieredLive, CancellationToken.None, turn == 0 ? steps : [steps[1]]);
            Assert.True(res.Succeeded || res.Outcomes[^1].Status == "still_starting", res.Summary);
            said.AddRange(res.Outcomes);
        }
        Assert.Contains(said, o => o is { Status: "ok", Verified: true } && o.Detail!.Contains("'Slowpoke' was slow to start"));
    }

    [Fact]
    public async Task WhatWasToBeWrittenInASlowProgram_IsNotWrittenElsewhere()
    {
        _executor.SlowProgramMs = 200;
        var slow = Find(Look(), "Slowpoke").Id;
        var res = await Do(SafetyMode.TieredLive, CancellationToken.None, new(ActionKind.InvokeOrClickId, ElementId: slow, TargetName: "Slowpoke"), new(ActionKind.WaitMs, TimeoutMs: 100), new(ActionKind.TypeText, Text: "hi"));
        Assert.False(res.Succeeded);
        Assert.Equal("still_starting", res.Outcomes[^1].Status);
        Assert.DoesNotContain(res.Outcomes, o => o.Kind == ActionKind.TypeText);
        Assert.Contains("do not open it again. The steps after it were not done.", res.Summary);
    }

    [Fact]
    public async Task CtrlEnter_WhereNoMessageIsWritten_PointsToTheButtonFirst_AndAsksTheSecondTime()
    {
        var asked = new List<string>();
        _confirm = (_, decision, _, _) => { asked.Add(decision.Reason); return Task.FromResult(false); };
        ActionStep[] steps = [new(ActionKind.FocusWindow, WindowHandle: _window.Handle), new(ActionKind.KeyCombo, Keys: "Ctrl+Enter")];

        var first = await Do(SafetyMode.TieredLive, CancellationToken.None, steps);
        Assert.Equal("press_the_button", first.Outcomes[^1].Status);
        Assert.False(first.Succeeded);
        Assert.False(first.ConfirmationDenied);
        Assert.Empty(asked);

        var second = await Do(SafetyMode.TieredLive, CancellationToken.None, steps);
        Assert.Equal("confirmation_denied", second.Outcomes[^1].Status);
        Assert.Single(asked);
    }

    private sealed class DelayedControlWindow : IDisposable
    {
        private readonly Thread _thread;
        private readonly ManualResetEventSlim _ready = new();
        private Window _window = null!;
        private Window? _dialog;
        private StackPanel _dynamicHost = null!;
        private PasswordBox? _passwordBox;
        private TextBlock _status = null!;
        private readonly List<string> _pressed = [];
        private static readonly string Slowpoke = Path.Combine(Path.GetTempPath(), $"windfall-slow-{Guid.NewGuid():N}", "Slowpoke.exe");
        private Process? _slow;

        public long Handle { get; private set; }

        public DelayedControlWindow()
        {
            _thread = new Thread(() =>
            {
                _window = new Window
                {
                    Title = "Windfall MidBatchWait Test",
                    Width = 500,
                    Height = 520,
                    Left = 100,
                    Top = 100,
                    WindowStartupLocation = WindowStartupLocation.Manual
                };

                var root = new StackPanel { Margin = new Thickness(12) };
                _status = new TextBlock { Text = "Ready", Margin = new Thickness(0, 0, 0, 8) };
                root.Children.Add(_status);

                Button AddBtn(string label, Action onClick)
                {
                    var b = new Button { Content = label, Height = 28, Margin = new Thickness(0, 0, 0, 4) };
                    b.Click += (_, _) =>
                    {
                        lock (_pressed) _pressed.Add(label);
                        _status.Text = $"Pressed {label}";
                        onClick();
                    };
                    root.Children.Add(b);
                    return b;
                }

                AddBtn("Stilla knapp", () => { });

                // Starts a program that shows its window after four seconds, and says nothing until then. It is PowerShell under another name, as what lies in Windows' own folder is not looked at.
                var slow = new Button { Content = "Slowpoke", Height = 28 };
                slow.Click += (_, _) =>
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(Slowpoke)!);
                    File.Copy(Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"), Slowpoke, true);
                    _slow = Process.Start(new ProcessStartInfo(Slowpoke,
                        "-NoProfile -Command \"Start-Sleep 4; Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.Form; $f.Text = 'Slow'; [void]$f.ShowDialog()\"")
                        { CreateNoWindow = true, UseShellExecute = false });
                };
                root.Children.Add(slow);

                AddBtn("Öppna panel", () => After(280, () =>
                {
                    var delayed = new Button { Content = "Visa detaljer", Height = 28, Margin = new Thickness(0, 4, 0, 0) };
                    delayed.Click += (_, _) => { lock (_pressed) _pressed.Add("Visa detaljer"); _status.Text = "Detaljer"; };
                    _dynamicHost.Children.Add(delayed);
                }));

                AddBtn("Visa dialog", () => After(250, () => OpenOwnedDialog("Steg 2", "Vill du fortsätta?", "Fortsätt", "Fortsätt")));

                AddBtn("Öppna filalternativ", () => After(250, () =>
                {
                    var del = new Button { Content = "Delete all files", Height = 28, Margin = new Thickness(0, 4, 0, 0) };
                    del.Click += (_, _) => { lock (_pressed) _pressed.Add("Delete all files"); _status.Text = "Deleted"; };
                    _dynamicHost.Children.Add(del);
                }));

                AddBtn("Öppna varning", () => After(250, () =>
                    OpenOwnedDialog("Bekräfta radering", "Permanently delete your account and all files?", "OK", "Dangerous OK")));

                AddBtn("Öppna inloggning", () => After(250, () =>
                {
                    _passwordBox = new PasswordBox { Height = 28, Margin = new Thickness(0, 4, 0, 0) };
                    AutomationProperties.SetName(_passwordBox, "Hemligt lösenord");
                    _dynamicHost.Children.Add(_passwordBox);
                }));

                AddBtn("Visa privat dialog", () => After(200, () =>
                    OpenOwnedDialog("Acme Bank - InPrivate", "Sign in", "Fortsätt", "Private Fortsätt")));

                _dynamicHost = new StackPanel { Margin = new Thickness(0, 6, 0, 0) };
                root.Children.Add(_dynamicHost);
                _window.Content = root;

                _window.ContentRendered += (_, _) =>
                {
                    Handle = new WindowInteropHelper(_window).Handle.ToInt64();
                    _window.Activate();
                    _ready.Set();
                };
                _window.Show();
                Dispatcher.Run();
            });
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.IsBackground = true;
            _thread.Start();
            Assert.True(_ready.Wait(TimeSpan.FromSeconds(10)), "DelayedControlWindow did not open in time.");
        }

        public void RevealLater(string label, int delayMs) => _window.Dispatcher.Invoke(() => After(delayMs, () =>
        {
            var btn = new Button { Content = label, Height = 28, Margin = new Thickness(0, 4, 0, 0) };
            btn.Click += (_, _) => { lock (_pressed) _pressed.Add(label); _status.Text = $"Pressed {label}"; };
            _dynamicHost.Children.Add(btn);
        }));

        public void RevealFieldLater(string label, int delayMs) => _window.Dispatcher.Invoke(() => After(delayMs, () =>
        {
            var field = new TextBox { Height = 28 };
            System.Windows.Automation.AutomationProperties.SetName(field, label);
            _dynamicHost.Children.Add(field);
        }));

        private void After(int delayMs, Action action)
        {
            var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(delayMs) };
            timer.Tick += (_, _) =>
            {
                timer.Stop();
                action();
            };
            timer.Start();
        }

        private void OpenOwnedDialog(string title, string prompt, string buttonLabel, string recordAs)
        {
            _dialog?.Close();
            var panel = new StackPanel { Margin = new Thickness(12) };
            panel.Children.Add(new TextBlock { Text = prompt, Margin = new Thickness(0, 0, 0, 8) });
            var btn = new Button { Content = buttonLabel, Height = 30 };
            btn.Click += (_, _) => { lock (_pressed) _pressed.Add(recordAs); _status.Text = recordAs; };
            panel.Children.Add(btn);
            _dialog = new Window
            {
                Owner = _window,
                Title = title,
                Width = 360,
                Height = 180,
                Left = 140,
                Top = 140,
                WindowStartupLocation = WindowStartupLocation.Manual,
                Content = panel
            };
            _dialog.Show();
            _dialog.Activate();
        }

        public IReadOnlyList<string> PressedSoFar() { lock (_pressed) return [.. _pressed]; }

        public string PasswordText() => _window.Dispatcher.Invoke(() => _passwordBox?.Password ?? string.Empty);

        public void Dispose()
        {
            if (_slow is { } slow)
            {
                slow.Kill();
                slow.WaitForExit(5000);
                slow.Dispose();
                Directory.Delete(Path.GetDirectoryName(Slowpoke)!, true);
            }
            try
            {
                _window.Dispatcher.Invoke(() =>
                {
                    _dialog?.Close();
                    _window.Close();
                    _window.Dispatcher.InvokeShutdown();
                });
            }
            catch { }
            _thread.Join(TimeSpan.FromSeconds(3));
            _ready.Dispose();
        }
    }
}
