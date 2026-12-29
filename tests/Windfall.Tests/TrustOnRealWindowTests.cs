using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;
using Windfall.Core.Audit;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Capture;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// Drives a small real window through the same code the app uses. No keys are sent and the mouse is not moved, but Windows
/// brings the little window forward for a moment when its buttons are pressed.
/// </summary>
[Collection("RealWindow")]
public sealed class TrustOnRealWindowTests : IDisposable
{
    private readonly TestWindow _window = new();
    private readonly ElementRegistry _registry = new();
    private readonly UiTreeInspector _inspector;
    private readonly InputExecutor _executor;
    private readonly MacroStore _macros = new();
    private readonly GlobalInputGuard _guard = new();
    private readonly string _auditPath = Path.Combine(Path.GetTempPath(), $"windfall-test-{Guid.NewGuid():N}.jsonl");
    private readonly List<string> _questions = [];
    private bool _answer;

    public TrustOnRealWindowTests()
    {
        _inspector = new UiTreeInspector(_registry);
        _executor = new InputExecutor(_registry, _inspector, new RiskPolicyEngine(), _guard, new AuditLogger(_auditPath), _macros)
        {
            ConfirmationHandler = (_, decision, _, _) =>
            {
                // The build server runs everything as administrator, and then Windfall asks before touching any window. That comes after all other questions.
                if (Environment.IsPrivilegedProcess && decision.Reason.Contains("runs as administrator")) return Task.FromResult(true);
                _questions.Add(decision.Reason);
                return Task.FromResult(_answer);
            }
        };
    }

    public void Dispose()
    {
        _window.Dispose();
        if (File.Exists(_auditPath)) File.Delete(_auditPath);
    }

    [Fact]
    public void WhatLiesBehind_IsNotTakenForWhatIsInFront()
    {
        var mine = new nint(_window.Handle);
        Assert.True(LiveElementReader.IsBehind(GetDesktopWindow(), mine, "ListItem"));
        Assert.False(LiveElementReader.IsBehind(mine, mine, "Button"));
        Assert.False(LiveElementReader.IsBehind(nint.Zero, mine, "Button"));
        // What is in a list that has come down is told about by the window it came from. A button there lies behind the dialog.
        var list = _window.OpenDialog("", WindowStyle.None);
        Assert.False(LiveElementReader.IsBehind(mine, list, "ListItem"));
        Assert.True(LiveElementReader.IsBehind(mine, list, "Button"));
        // A dialog has a title row, and then nothing of the window it came from lies in front of it.
        Assert.True(LiveElementReader.IsBehind(mine, _window.OpenDialog("Spara som"), "ListItem"));
        // Two windows of the same program are still two windows, as the taskbar and a folder are.
        using var other = new TestWindow();
        Assert.True(LiveElementReader.IsBehind(mine, new nint(other.Handle), "ListItem"));
    }

    [Fact]
    public void TheControlUnderAPoint_IsFoundBelowWhatLiesEmptyOverIt()
    {
        var button = _window.Get(w => w.Save.PointToScreen(new Point(w.Save.ActualWidth / 2, w.Save.ActualHeight / 2)));
        var found = Islands.At(new nint(_window.Handle), (int)button.X, (int)button.Y, askWindow: true);
        Assert.Equal("Spara", found?.Current.Name);
        // A part is only asked about what lies where it does, and one that nobody can place is asked all the same.
        Assert.True(Islands.ReachesTo(new nint(_window.Handle), (int)button.X, (int)button.Y));
        Assert.False(Islands.ReachesTo(new nint(_window.Handle), (int)button.X, -5000));
        Assert.True(Islands.ReachesTo(new nint(1), 5, 5));
        Assert.Null(Islands.Read(new nint(1)));
    }

    [Theory]
    [InlineData("Window", "Figma", 800, 600, false)]
    [InlineData("Pane", "", 80, 30, false)]
    [InlineData("Pane", "Figma", 80, 30, false)]
    [InlineData("Pane", "Chrome Legacy Window", 790, 560, false)]
    [InlineData("Pane", "Radera", 80, 30, true)]
    [InlineData("Image", "", 80, 30, false)]
    [InlineData("Image", "Radera", 80, 30, true)]
    [InlineData("Custom", "Ritområde", 790, 560, false)]
    [InlineData("Document", "Booli", 800, 560, false)]
    [InlineData("Button", "", 80, 30, true)]
    [InlineData("Text", "Radera", 80, 30, true)]
    public void AFrame_IsNoNameForWhatIsInIt(string type, string name, int width, int height, bool says)
    {
        var node = new UiElementNode(1, type, name, null, null, new ScreenRect(0, 0, width, height), true, false, false, false, 1, null);
        Assert.Equal(says, InputExecutor.SaysWhatIsThere(node, new WindowInfo(1, "Figma", "figma", 1, new ScreenRect(0, 0, 800, 600), true, false, false, false)));
        Assert.False(InputExecutor.SaysWhatIsThere(null, null));
    }

    [Fact]
    public async Task APlaceWithoutAName_IsJudgedByWhatItIsSaidToBe()
    {
        // Below everything, where there is only the window itself.
        var place = _window.Get(w => w.Free.PointToScreen(new Point(0, 0)));
        var at = WindowEnumerator.GetWindowInfo(new nint(_window.Handle), new WindfallConfig())!.Bounds;
        var click = new ActionStep(ActionKind.ClickXy, X: at.CenterX, Y: at.Bottom - 12);
        Assert.True(click.Y > place.Y);
        // The build server runs everything as administrator.
        if (!Environment.IsPrivilegedProcess) Assert.Equal("name_needed", Assert.Single((await Do(click)).Outcomes).Status);
        Assert.Empty(_questions);
        // "OK" is the answer to a question nobody has been able to read.
        foreach (var seen in new[] { "Betala nu", "OK" })
        {
            _questions.Clear();
            var result = await Do(click with { TargetName = seen });
            Assert.True(result.ConfirmationDenied, result.Summary);
            Assert.Single(_questions);
        }
    }

    [Fact]
    public void TheTaskbar_CanBeRead()
    {
        var bar = FindWindow("Shell_TrayWnd", null);
        // There is none on a desktop of its own, such as the one these tests can be run on.
        if (bar == nint.Zero || Islands.In(bar).Count == 0) return;
        var read = _inspector.InspectWindow(bar, new WindfallConfig(), maxDepth: 30);
        Assert.Contains(read.Elements, e => e.ControlType == "Button");
        var button = read.Elements.First(e => e.ControlType == "Button" && e.Bounds.Width > 10);
        Assert.Equal(button.Name, LiveElementReader.FromPoint(button.Bounds.CenterX, button.Bounds.CenterY)?.Node.Name);
    }

    [Fact]
    public async Task AWindowThatWasNotReadToTheEnd_SaysSo()
    {
        Assert.False(Look().Truncated);
        Assert.True(_inspector.InspectWindow(_window.Handle, new WindfallConfig(), maxDepth: 1).Truncated);
        // Only a browser is waited for.
        var seen = await _inspector.InspectWithPageAsync(_window.Handle, new WindfallConfig(), 30, 220, false);
        Assert.Contains(seen.Elements, e => e.Name == "Spara");
    }

    [Fact]
    public async Task ABrowserThatHasNotToldOfItsPage_SaysSo_UntilItHasBeenWaitedFor()
    {
        bool Misses(long window) => _inspector.InspectWindow(window, new WindfallConfig()).MissesPage;
        Assert.False(Misses(_window.Handle));
        // A bubble of the browser's own, which has no place for a page.
        Assert.False(Misses(_window.OpenEmptyBrowser(hasPlaceForPage: false)));
        var browser = _window.OpenEmptyBrowser(hasPlaceForPage: true);
        Assert.True(Misses(browser));
        await _inspector.InspectWithPageAsync(browser, new WindfallConfig(), 30, 220, false);
        Assert.False(Misses(browser));
    }

    private UiTreeSnapshot Look() => _inspector.InspectWindow(_window.Handle, new WindfallConfig());
    private static UiElementNode Find(UiTreeSnapshot tree, string name) => tree.Elements.Single(e => e.Name == name);
    private Task<ActionBatchResult> Do(params ActionStep[] steps) => _executor.ExecuteBatchAsync(new ActionBatchRequest(steps), SafetyMode.TieredLive, new WindfallConfig());

    [Fact]
    public async Task TheButtonThatWasShown_IsTheOnePressed_AfterTheWindowHasChanged()
    {
        var save = Find(Look(), "Spara").Id;
        _window.Run(w => w.Cancel.Visibility = Visibility.Visible);
        Look();

        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: save));

        Assert.True(result.Succeeded, result.Summary);
        Assert.Equal(["Spara"], _window.PressedSoFar());
    }

    [Fact]
    public async Task ANumberWhoseControlHasGone_PressesNothing()
    {
        var save = Find(Look(), "Spara").Id;
        _window.Run(w => w.Save.Visibility = Visibility.Collapsed);
        Look();

        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: save));

        Assert.False(result.Succeeded);
        Assert.Equal("element_gone", result.Outcomes[0].Status);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task AControlThatNowSaysSomethingElse_IsNotPressed()
    {
        var save = Find(Look(), "Spara").Id;
        _window.Run(w => w.Save.Content = "Ta bort alla");

        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: save));

        Assert.False(result.Succeeded);
        Assert.Contains("Ta bort alla", result.Summary);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task ANumberAndANameThatDoNotBelongTogether_PressNothing()
    {
        var send = Find(Look(), "Skicka").Id;
        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: send, TargetName: "Spara"));
        Assert.Equal("name_mismatch", result.Outcomes[0].Status);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task ASwedishSendButton_WaitsForAYes()
    {
        var send = Find(Look(), "Skicka").Id;

        var refused = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: send));
        Assert.True(refused.ConfirmationDenied);
        Assert.Empty(_window.PressedSoFar());

        _answer = true;
        var approved = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: send));
        Assert.True(approved.Succeeded, approved.Summary);
        Assert.Equal(["Skicka"], _window.PressedSoFar());
        Assert.Equal(2, _questions.Count);
    }

    [Theory]
    [InlineData(false, 1)]
    [InlineData(true, 2)]
    public async Task WhatTheProgramAsksAfterAYes_IsOnlyAnsweredByIt_WhenItWasNotThereBefore(bool stoodThere, int questions)
    {
        _answer = true;
        void ShowQuestion() => _window.Run(w => { w.Asks.Text = "Vill du ta bort 3 filer?"; w.Question.Visibility = Visibility.Visible; });
        _window.Run(w => w.Send.Content = "Ta bort");
        if (stoodThere) ShowQuestion();
        Assert.Contains(stoodThere ? "Vill du ta bort 3 filer?" : "Fritext", LiveElementReader.AllWordsIn(new nint(_window.Handle)) + "Fritext");

        Assert.True((await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Ta bort").Id))).Succeeded);
        Assert.Single(_questions);
        if (!stoodThere) ShowQuestion();
        var answered = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "OK").Id));
        Assert.True(answered.Succeeded, answered.Summary);
        Assert.Equal(["Ta bort", "OK"], _window.PressedSoFar());
        Assert.Equal(questions, _questions.Count);
    }

    [Fact]
    public async Task YesToAll_IsOfferedTheSecondTime_AndThenNobodyIsAsked()
    {
        var offered = new List<bool>();
        _executor.ConfirmationHandler = (_, decision, question, _) =>
        {
            if (Environment.IsPrivilegedProcess && decision.Reason.Contains("runs as administrator")) return Task.FromResult(true);
            offered.Add(question.All is not null);
            question.All?.Do();
            return Task.FromResult(true);
        };
        _window.Run(w => w.Send.Content = "Ta bort");
        for (var i = 0; i < 4; i++) Assert.True((await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Ta bort").Id))).Succeeded);
        Assert.Equal([false, true], offered);
        Assert.Equal(4, _window.PressedSoFar().Length);

        // What is asked for next is something else.
        _executor.NewRequest();
        Assert.True((await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Ta bort").Id))).Succeeded);
        Assert.Equal([false, true, false], offered);
    }

    [Fact]
    public async Task AYes_DoesNotCoverAButtonThatChangedWhileTheQuestionWasOpen()
    {
        var send = Find(Look(), "Skicka").Id;
        _executor.ConfirmationHandler = (_, _, _, _) =>
        {
            _window.Run(w => w.Send.Content = "Skicka till alla");
            return Task.FromResult(true);
        };

        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: send));

        Assert.False(result.Succeeded);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task AYes_IsNotAskedForTwice_WhenTheProgramWasOnlyBusyForAMoment()
    {
        var send = Find(Look(), "Skicka").Id;
        _executor.ConfirmationHandler = (_, _, _, _) =>
        {
            _window.Run(w => w.Send.Content = "Vänta");
            _ = Task.Delay(500).ContinueWith(_ => _window.Run(w => w.Send.Content = "Skicka"), TaskScheduler.Default);
            return Task.FromResult(true);
        };

        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: send));

        Assert.True(result.Succeeded, result.Summary);
        Assert.Equal(["Skicka"], _window.PressedSoFar());
    }

    [Fact]
    public async Task NothingElseRuns_WhileAQuestionIsOpen()
    {
        var tree = Look();
        var open = new TaskCompletionSource();
        var answer = new TaskCompletionSource<bool>();
        _executor.ConfirmationHandler = (_, _, _, _) => { open.SetResult(); return answer.Task; };

        var asking = Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(tree, "Skicka").Id));
        await open.Task.WaitAsync(TimeSpan.FromSeconds(5));
        var other = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(tree, "Spara").Id));
        answer.SetResult(false);
        await asking;

        Assert.False(other.Succeeded);
        Assert.Contains("waiting", other.Summary);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task AButtonThatDoesNothing_IsNotReportedAsDone()
    {
        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Uppdatera").Id));
        // The little window comes forward when it is pressed; that must not be taken for a result.
        Assert.NotEqual(true, result.Outcomes[0].Verified);
        Assert.DoesNotContain("changed", result.Outcomes[0].Detail!.Replace("nothing changed", ""));
    }

    [Fact]
    public async Task AfterAButtonThatDidNothing_TextIsNotTypedIntoTheOldWindow()
    {
        // Reading back says "no" only when the little window was in front from the start, so it is brought there first.
        Windfall.Native.Win32.WindowEnumerator.FocusWindow(new nint(_window.Handle));
        await Task.Delay(300);
        var result = await Do(
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Uppdatera").Id),
            new ActionStep(ActionKind.KeyCombo, Keys: "F13"));

        Assert.False(result.Succeeded);
        Assert.Single(result.Outcomes);
        Assert.False(result.Outcomes[0].Verified);
        Assert.Contains("not done", result.Summary);
    }

    [Fact]
    public async Task ATickBox_IsReadBack()
    {
        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Kom ihåg mig").Id));
        Assert.True(result.Outcomes[0].Verified, $"{result.Summary} {result.Outcomes[0].Status}: {result.Outcomes[0].Detail}");
        Assert.True(_window.Get(w => w.Remember.IsChecked == true));
    }

    [Fact]
    public async Task TextIsReadBack_AndANameThatDoesNotExist_TypesNowhere()
    {
        Look();
        var typed = await Do(new ActionStep(ActionKind.SetValueOrType, TargetName: "Fritext", WindowHandle: _window.Handle, Text: "Hej på dig"));
        Assert.True(typed.Outcomes[0].Verified, typed.Summary);
        Assert.Equal("Hej på dig", _window.Get(w => w.Free.Text));

        var nowhere = await Do(new ActionStep(ActionKind.SetValueOrType, TargetName: "Finns inte", WindowHandle: _window.Handle, Text: "borta"));
        Assert.False(nowhere.Succeeded);
        Assert.Equal("element_not_found", nowhere.Outcomes[0].Status);
    }

    [Fact]
    public async Task APasswordBox_IsNeverWrittenTo()
    {
        var box = Look().Elements.Single(e => e.IsPassword);
        var result = await Do(new ActionStep(ActionKind.SetValueOrType, ElementId: box.Id, Text: "hunter2"));
        Assert.True(result.Outcomes[0].Blocked);
        Assert.Equal(0, _window.Get(w => w.Secret.Password.Length));
    }

    [Fact]
    public async Task TextMeantForAButton_DoesNotPressIt()
    {
        var result = await Do(new ActionStep(ActionKind.SetValueOrType, ElementId: Find(Look(), "Spara").Id, Text: "hej"));
        Assert.False(result.Succeeded);
        Assert.Contains("not a text field", result.Summary);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task AnOk_IsReadWithTheQuestionAboveIt_AndNotOnlyWithWhatStandsNextToIt()
    {
        _window.Run(w => w.Question.Visibility = Visibility.Visible);
        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "OK").Id));
        Assert.True(result.ConfirmationDenied, result.Summary);
        Assert.Contains("raderas", Assert.Single(_questions));
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task WindfallsOwnWindows_CannotBePressed()
    {
        _executor.IsOwnWindow = w => w.ProcessId == Environment.ProcessId;
        var result = await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Spara").Id));
        Assert.Equal("hard_blocked", result.Outcomes[0].Status);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task WhatWasDone_IsRememberedByName()
    {
        await Do(new ActionStep(ActionKind.InvokeOrClickId, ElementId: Find(Look(), "Spara").Id));
        var step = Assert.Single(_macros.LastSteps());
        Assert.Equal("Spara", step.TargetName);
        Assert.Equal(System.Diagnostics.Process.GetCurrentProcess().ProcessName, step.Program);
        Assert.Null(step.ElementId);
    }

    private Task<ActionBatchResult> Again(int patience, params ActionStep[] steps) => Again(patience, CancellationToken.None, steps);
    private Task<ActionBatchResult> Again(int patience, CancellationToken stop, params ActionStep[] steps) =>
        _executor.ExecuteBatchAsync(new ActionBatchRequest(steps, PatienceMs: patience), SafetyMode.TieredLive, new WindfallConfig(), stop);

    [Fact]
    public async Task ARoutine_WaitsForAButtonThatIsNotThereYet()
    {
        _window.Run(w => w.Save.Visibility = Visibility.Collapsed);
        var step = new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle);
        Assert.Equal("element_not_found", (await Again(0, step)).Outcomes[0].Status);

        var running = Again(8000, step);
        await Task.Delay(700);
        Assert.Empty(_window.PressedSoFar());
        _window.Run(w => w.Save.Visibility = Visibility.Visible);
        Assert.True((await running).Succeeded);
        Assert.Equal(["Spara"], _window.PressedSoFar());
    }

    [Fact]
    public async Task ARoutine_PressesOnlyWhatIsCalledJustThat()
    {
        _window.Run(w => w.Save.Content = "Spara som");
        var close = new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle);
        Assert.Equal("element_not_found", (await Again(300, close)).Outcomes[0].Status);
        Assert.Equal("element_not_found", (await Again(300, close with { TargetName = "Spara som", ControlType = "CheckBox" })).Outcomes[0].Status);
        Assert.Empty(_window.PressedSoFar());
        Assert.True((await Again(300, close with { TargetName = "Spara som" })).Succeeded);
        Assert.Equal(["Spara som"], _window.PressedSoFar());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task ARoutineThatIsTakenBackWhileItWaits_PressesNothing(bool byEsc)
    {
        _window.Run(w => w.Save.Visibility = Visibility.Collapsed);
        using var stop = new CancellationTokenSource();
        var running = Again(8000, stop.Token, new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle));
        await Task.Delay(500);
        if (byEsc) _guard.TriggerEmergencyStop("test"); else stop.Cancel();
        _window.Run(w => w.Save.Visibility = Visibility.Visible);
        var came = await running;
        Assert.False(came.Succeeded);
        Assert.Equal(byEsc, came.EmergencyStopped);
        Assert.Empty(came.Outcomes);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task EscTwiceDuringTheLastWait_IsToldAsAStop()
    {
        var running = Do(new ActionStep(ActionKind.WaitMs, TimeoutMs: 5000));
        await Task.Delay(400);
        _guard.TriggerEmergencyStop("test");
        var came = await running;
        Assert.False(came.Succeeded);
        Assert.True(came.EmergencyStopped);
        Assert.Empty(came.Outcomes);
    }

    [Fact]
    public async Task WhatWasDoneBeforeItStopped_CanStillBeSaved()
    {
        _macros.NewRequest();
        Assert.False((await Do(new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle), new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Finns inte", WindowHandle: _window.Handle))).Succeeded);
        Assert.Equal("Spara", Assert.Single(_macros.LastSteps()).TargetName);
    }

    [Fact]
    public async Task ARoutine_IsDoneInItsOwnProgramAndByName()
    {
        var waited = System.Diagnostics.Stopwatch.StartNew();
        var elsewhere = await Again(5000, new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle, Program: "SomethingElse"));
        Assert.Equal("wrong_window", elsewhere.Outcomes[0].Status);
        Assert.Contains("is not open", elsewhere.Summary);
        Assert.True(waited.ElapsedMilliseconds < 2500, $"{waited.ElapsedMilliseconds} ms");
        var place = await Again(300, new ActionStep(ActionKind.ClickXy, X: 5, Y: 5));
        Assert.Equal("only_a_place", place.Outcomes[0].Status);
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public async Task APrivateWindow_TellsNobodyItsName()
    {
        _window.Run(w => w.Rename("Acme Bank, konto 1234 - InPrivate"));
        var told = WindowEnumerator.GetWindowInfo(new nint(_window.Handle), new WindfallConfig())!;
        Assert.Equal(WindowInfo.Private, told.Title);
        Assert.True(told.IsPrivacyExcluded);
        Assert.Equal(WindowInfo.Private, Look().TargetWindow.Title);
        Assert.Empty(Look().Elements);

        var outcome = await Do(new ActionStep(ActionKind.FocusWindow, WindowHandle: _window.Handle), new ActionStep(ActionKind.InvokeOrClickId, TargetName: "Spara", WindowHandle: _window.Handle));
        Assert.DoesNotContain("Acme", System.Text.Json.JsonSerializer.Serialize(outcome));
        Assert.DoesNotContain("Acme", File.Exists(_auditPath) ? File.ReadAllText(_auditPath) : "");
        Assert.Empty(_window.PressedSoFar());
    }

    [Fact]
    public void ADialogOfAPrivateWindow_IsPrivateToo()
    {
        var dialog = _window.OpenDialog("Spara som");
        Assert.False(WindowEnumerator.GetWindowInfo(dialog, new WindfallConfig())!.IsPrivacyExcluded);

        _window.Run(w => w.Rename("Acme Bank, konto 1234 - InPrivate"));
        var told = WindowEnumerator.GetWindowInfo(dialog, new WindfallConfig())!;
        Assert.True(told.IsPrivacyExcluded);
        Assert.Equal(WindowInfo.Private, told.Title);
    }

    [Fact]
    public void WhatIsMarked_IsRead_ButNotInAFieldForSecrets()
    {
        _window.Run(w => { w.Free.Text = "Hej Anna, vi ses på måndag"; w.Free.Select(4, 4); });
        AutomationElement Field() => AutomationElement.FromHandle(new nint(_window.Handle)).FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ClassNameProperty, "TextBox"));
        Assert.Equal("Anna", UiTreeInspector.SelectedText(Field()));

        _window.Run(w => AutomationProperties.SetName(w.Free, "PIN-kod"));
        Assert.Null(UiTreeInspector.SelectedText(Field()));
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern nint GetDesktopWindow();

    [System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern nint FindWindow(string kind, string? title);

    private sealed class TestWindow : IDisposable
    {
        private readonly Thread _thread;
        private Window _form = null!;

        public Button Cancel = null!, Save = null!, Send = null!, Dead = null!;
        public CheckBox Remember = null!;
        public GroupBox Question = null!;
        public TextBlock Asks = null!;
        public TextBox Free = null!;
        public PasswordBox Secret = null!;
        private readonly List<string> _pressed = [];
        public long Handle { get; private set; }

        public TestWindow()
        {
            var ready = new ManualResetEventSlim();
            _thread = new Thread(() =>
            {
                NativeMethods.EnablePerMonitorDpiV2();
                Button Make(string name, bool works = true)
                {
                    var b = new Button { Content = name, Margin = new Thickness(4), Padding = new Thickness(6, 2, 6, 2) };
                    if (works) b.Click += (_, _) => _pressed.Add((string)b.Content);
                    return b;
                }

                Cancel = Make("Avbryt");
                Cancel.Visibility = Visibility.Collapsed;
                Save = Make("Spara");
                Send = Make("Skicka");
                Dead = Make("Uppdatera", works: false);
                Remember = new CheckBox { Content = "Kom ihåg mig", Margin = new Thickness(4) };
                Free = new TextBox { Margin = new Thickness(4) };
                System.Windows.Automation.AutomationProperties.SetName(Free, "Fritext");
                Secret = new PasswordBox { Margin = new Thickness(4) };

                // A question the way dialogs are built: the text on top, and a row of its own with a hint and the button.
                var row = new StackPanel();
                row.Children.Add(new TextBlock { Text = "Visa inte det här igen" });
                row.Children.Add(Make("OK"));
                var question = new StackPanel();
                Asks = new TextBlock { Text = "Alla filer raderas." };
                question.Children.Add(Asks);
                question.Children.Add(new GroupBox { Content = row });
                Question = new GroupBox { Content = question, Visibility = Visibility.Collapsed };

                var panel = new StackPanel();
                foreach (var c in new UIElement[] { Question, Cancel, Save, Send, Dead, Remember, Free, Secret }) panel.Children.Add(c);
                _form = new Window
                {
                    Title = "Windfall testyta", Content = panel, Width = 260, Height = 300, ShowActivated = false, ShowInTaskbar = false, Topmost = true,
                    WindowStartupLocation = WindowStartupLocation.Manual,
                    Left = SystemParameters.WorkArea.Right - 270, Top = SystemParameters.WorkArea.Bottom - 310
                };
                _form.ContentRendered += (_, _) =>
                {
                    Handle = new WindowInteropHelper(_form).Handle.ToInt64();
                    ready.Set();
                };
                _form.Closed += (_, _) => System.Windows.Threading.Dispatcher.CurrentDispatcher.InvokeShutdown();
                _form.Show();
                System.Windows.Threading.Dispatcher.Run();
            }) { IsBackground = true };
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.Start();
            // Longer than GitHub lets a test stand still (90 seconds), so that what the program was doing is kept before this gives up.
            if (!ready.Wait(TimeSpan.FromSeconds(120))) throw new TimeoutException("The test window did not open.");
        }

        public void Run(Action<TestWindow> change)
        {
            _form.Dispatcher.Invoke(() => { change(this); _form.UpdateLayout(); });
            // Let the window tell UI Automation about the change before it is read again.
            _form.Dispatcher.Invoke(() => { }, System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        }

        /// <summary>WPF answers a press before it has run the button, so what is waiting is let through first.</summary>
        public string[] PressedSoFar() => _form.Dispatcher.Invoke(() => _pressed.ToArray(), System.Windows.Threading.DispatcherPriority.ApplicationIdle);

        public void Rename(string title) => _form.Title = title;

        /// <summary>A window that belongs to this one, the way a "Save as" does. It closes with it.</summary>
        public nint OpenDialog(string title, WindowStyle style = WindowStyle.SingleBorderWindow) => _form.Dispatcher.Invoke(() =>
        {
            var dialog = new Window { Owner = _form, Title = title, WindowStyle = style, Width = 200, Height = 120, ShowActivated = false, ShowInTaskbar = false };
            dialog.Show();
            return new WindowInteropHelper(dialog).Handle;
        });

        /// <summary>A window of the kind Chrome and Edge have, with no page in it. It closes with this one.</summary>
        public long OpenEmptyBrowser(bool hasPlaceForPage) => _form.Dispatcher.Invoke(() =>
        {
            const uint visible = 0x10000000, popup = 0x80000000, child = 0x40000000, neverInFront = 0x08000000;
            nint Open(string name, uint style, nint over)
            {
                var kind = new WindowKind { Answers = System.Runtime.InteropServices.Marshal.GetFunctionPointerForDelegate(Answers), Name = name };
                RegisterClass(ref kind);
                return CreateWindowEx(neverInFront, name, "Windfall testyta utan sida", visible | style, 0, 0, 200, 120, over, 0, 0, 0);
            }
            var browser = Open("Chrome_WidgetWin_1", popup, new WindowInteropHelper(_form).Handle);
            if (hasPlaceForPage) Open("Chrome_RenderWidgetHostHWND", child, browser);
            return browser.ToInt64();
        });

        [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential, CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
        private struct WindowKind
        {
            public uint Style;
            public nint Answers;
            public int ClassExtra, WindowExtra;
            public nint Instance, Icon, Cursor, Background;
            public string? Menu;
            public string Name;
        }

        private delegate nint Answer(nint window, uint message, nint w, nint l);
        /// <summary>Kept for as long as the program runs, since Windows calls it.</summary>
        private static readonly Answer Answers = DefWindowProc;

        [System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint = "DefWindowProcW")]
        private static extern nint DefWindowProc(nint window, uint message, nint w, nint l);

        [System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint = "RegisterClassW", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
        private static extern ushort RegisterClass(ref WindowKind kind);

        [System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint = "CreateWindowExW", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
        private static extern nint CreateWindowEx(uint extra, string kind, string title, uint style, int x, int y, int width, int height, nint owner, nint menu, nint instance, nint own);

        public T Get<T>(Func<TestWindow, T> read) => _form.Dispatcher.Invoke(() => read(this));

        public void Dispose()
        {
            _form.Dispatcher.Invoke(_form.Close);
            _thread.Join(TimeSpan.FromSeconds(5));
        }
    }
}
