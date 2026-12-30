using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Audit;
using Windfall.Core.Formatting;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>What an assistant can know and do without a picture: how a control is set, what is further down in a list, and where a slider stands.</summary>
[Collection("RealWindow")]
public sealed class HowControlsAreSetTests
{
    static HowControlsAreSetTests() => UiTreeInspector.LookFurtherMs = 5000;

    [Fact]
    public void WhetherSomethingIsOn_IsToldInWords()
    {
        using var window = new TestWindow(() => Stack(
            new CheckBox { Content = "Ljud", IsChecked = true }, new CheckBox { Content = "Bild", IsChecked = false }, new CheckBox { Content = "Delvis", IsThreeState = true, IsChecked = null },
            new RadioButton { Content = "Mörkt", IsChecked = true }, new RadioButton { Content = "Ljust" }, new Button { Content = "Spara" },
            new Slider { Minimum = 0, Maximum = 200, Value = 40, Width = 200 }));
        var told = UiTreeFormatter.ToCompactText(new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig()));

        Assert.Contains("[on]", Row(told, "Ljud"), StringComparison.Ordinal);
        Assert.Contains("[off]", Row(told, "Bild"), StringComparison.Ordinal);
        Assert.Contains("[partly on]", Row(told, "Delvis"), StringComparison.Ordinal);
        Assert.Contains("[selected]", Row(told, "Mörkt"), StringComparison.Ordinal);
        Assert.DoesNotContain("[selected]", Row(told, "Ljust"), StringComparison.Ordinal);
        Assert.EndsWith("{inv}", Row(told, "Spara"), StringComparison.Ordinal);
        Assert.Contains("40 (0 to 200)", told, StringComparison.Ordinal);
    }

    [Fact]
    public async Task AClickOnABox_SaysHowItIsNow()
    {
        using var window = new TestWindow(() => Stack(new CheckBox { Content = "Ljud" }));
        var (executor, inspector, audit) = Hands();
        try
        {
            var box = inspector.InspectWindow(window.Handle, new WindfallConfig()).Elements.Single(e => e.Name == "Ljud");
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.ClickId, box.Id)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal("'Ljud' is now on.", Assert.Single(result.Outcomes).Detail);
            Assert.True(result.Outcomes[0].Verified);
            Assert.True(window.Read(c => ((CheckBox)((StackPanel)c).Children[0]).IsChecked));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>The arrows of the number pad and those beside it have one name in Windows. With Num Lock on, Shift is let go of for the first, and nothing was selected.</summary>
    [Fact]
    public async Task ShiftAndAnArrow_Select_AlsoWithNumLockOn()
    {
        const ushort numLock = 0x90;
        using var window = new TestWindow(() => Stack(new TextBox { Text = "one two", Width = 200 }));
        WindowEnumerator.FocusWindow(new nint(window.Handle));
        await Task.Delay(250);
        // On a screen nobody sees no window comes to the front.
        if (NativeMethods.GetForegroundWindow().ToInt64() != window.Handle) return;
        window.Read(c => { var box = (TextBox)((StackPanel)c).Children[0]; box.Focus(); box.CaretIndex = box.Text.Length; return true; });
        var (executor, _, audit) = Hands();
        Task<ActionBatchResult> Press(string keys) => executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.KeyCombo, Keys: keys, WindowHandle: window.Handle)]), SafetyMode.TieredLive, new WindfallConfig());
        var wasOn = KeyWriter.IsOn(numLock);
        try
        {
            if (!wasOn) await Press("NumLock");
            Assert.True(KeyWriter.IsOn(numLock));
            Assert.True((await Press("Shift+Left")).Succeeded);
            Assert.Equal("o", window.Read(c => ((TextBox)((StackPanel)c).Children[0]).SelectedText));
            Assert.True((await Press("Shift+Home")).Succeeded);
            Assert.Equal("one two", window.Read(c => ((TextBox)((StackPanel)c).Children[0]).SelectedText));
        }
        finally
        {
            if (KeyWriter.IsOn(numLock) != wasOn) await Press("NumLock");
            File.Delete(audit);
        }
    }

    /// <summary>Only for a window that lets no other in front of it are all the others put away. One of the user's own programs is never that.</summary>
    [Fact]
    public void AnOrdinaryWindow_HasNoMoreRightsThanWindfall()
    {
        using var window = new TestWindow(() => Stack(new Button { Content = "Spara" }));
        Assert.False(WindowEnumerator.HasMoreRights(new nint(window.Handle)));
        Assert.False(WindowEnumerator.HasMoreRights(nint.Zero));
        Assert.True(WindowEnumerator.CanBePutAway(new nint(window.Handle)));
        // The desktop has no button to be put away with, as questions have none.
        Assert.False(WindowEnumerator.CanBePutAway(NativeMethods.FindWindow("Progman", null)));
        // Windows' own first process, which nobody else is told much about.
        if (!WindowEnumerator.IsProcessElevated((uint)Environment.ProcessId)) Assert.True(WindowEnumerator.IsProcessElevated(4));
    }

    /// <summary>The hours in the timer of Windows' own clock. They were not told about at all, so nobody knew that there was anything to write in.</summary>
    [Fact]
    public void AFieldOfItsOwnKind_IsToldAbout()
    {
        using var window = new TestWindow(() => Stack(new Wheel("Hours", "12", isField: true), new Wheel("Mere decoration", "1", isField: false), new Dial("Volume")));
        var told = UiTreeFormatter.ToCompactText(new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig()));

        Assert.Contains("Custom", Row(told, "Hours"), StringComparison.Ordinal);
        Assert.Contains("12", Row(told, "Hours"), StringComparison.Ordinal);
        Assert.DoesNotContain("Mere decoration", told, StringComparison.Ordinal);
        Assert.Contains("30 (0 to 80)", Row(told, "Volume"), StringComparison.Ordinal);
    }

    private sealed class Dial : Control
    {
        private readonly string _name;
        public Dial(string name) => (_name, Focusable, Width, Height) = (name, true, 60, 40);
        protected override AutomationPeer OnCreateAutomationPeer() => new Told(this);

        private sealed class Told(Dial owner) : FrameworkElementAutomationPeer(owner), IRangeValueProvider
        {
            public bool IsReadOnly => false;
            public double Value => 30;
            public double Minimum => 0;
            public double Maximum => 80;
            public double SmallChange => 1;
            public double LargeChange => 10;
            public void SetValue(double value) { }
            protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
            protected override string GetNameCore() => owner._name;
            public override object? GetPattern(PatternInterface pattern) => pattern == PatternInterface.RangeValue ? this : base.GetPattern(pattern);
        }
    }

    private sealed class Wheel : Control
    {
        private readonly string _name, _value;
        public Wheel(string name, string value, bool isField) => (_name, _value, Focusable, Width, Height) = (name, value, isField, 60, 40);
        protected override AutomationPeer OnCreateAutomationPeer() => new Told(this);

        private sealed class Told(Wheel owner) : FrameworkElementAutomationPeer(owner), IValueProvider
        {
            public bool IsReadOnly => false;
            public string Value => owner._value;
            public void SetValue(string value) { }
            protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
            protected override string GetNameCore() => owner._name;
            public override object? GetPattern(PatternInterface pattern) => pattern == PatternInterface.Value ? this : base.GetPattern(pattern);
        }
    }

    /// <summary>The hours of a timer, or a name that is being changed while another program has the clipboard. In a list, where a letter can be a command, no key is pressed for it.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task WhereNothingCanBePasted_TextIsTypedWithKeys_ButOnlyInAField(bool isReadOnly)
    {
        var pressed = 0;
        using var window = new TestWindow(() =>
        {
            var box = new TextBox { Width = 200, IsReadOnly = isReadOnly, IsReadOnlyCaretVisible = true };
            AutomationProperties.SetName(box, "Hours");
            CommandManager.AddPreviewExecutedHandler(box, (_, e) => e.Handled = e.Command == ApplicationCommands.Paste);
            box.PreviewKeyDown += (_, e) => { if (e.Key is Key.D1 or Key.D2) pressed++; };
            return Stack(box);
        });
        WindowEnumerator.FocusWindow(new nint(window.Handle));
        await Task.Delay(250);
        if (NativeMethods.GetForegroundWindow().ToInt64() != window.Handle) return;
        window.Read(c => ((TextBox)((StackPanel)c).Children[0]).Focus());
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.TypeText, Text: "12", WindowHandle: window.Handle)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal(isReadOnly ? "" : "12", window.Read(c => ((TextBox)((StackPanel)c).Children[0]).Text));
            Assert.Equal(isReadOnly ? 0 : 2, pressed);
            Assert.Equal(isReadOnly ? "text_not_seen" : "ok", Assert.Single(result.Outcomes).Status);
        }
        finally { File.Delete(audit); }
    }

    /// <summary>A program that is opened brings back what was in it the last time, with some of it marked. A list that was asked for took the place of the beginning of somebody's note.</summary>
    [Theory]
    [InlineData(false, false, "holds_their_text", "Their own note")]
    [InlineData(false, true, "holds_their_text", "Their own note")]
    [InlineData(true, false, "ok", "Their own note Milk")]
    [InlineData(true, true, "ok", " Milk")]
    public async Task WhatAlreadyStoodInAProgramThatIsOpened_IsLeftAlone_UnlessTheyAskedForIt(bool inTheirText, bool clearFirst, string status, string stands)
    {
        using var window = await NoteAsync("Their own note");
        if (window is null) return;
        window.Read(c => { ((TextBox)c).Select(0, 5); return true; });
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.OpenOrFocusApp, WindowHandle: window.Handle), new ActionStep(ActionKind.SetValueOrType, Text: " Milk", ClearFirst: clearFirst, InTheirText: inTheirText)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal(status, result.Outcomes[^1].Status);
            Assert.Equal(stands, window.Read(c => ((TextBox)c).Text));
            Assert.Equal(inTheirText, result.Succeeded);
        }
        finally { File.Delete(audit); }
    }

    /// <summary>A routine they have saved, and what they order themselves, is written there. What happened to be marked still stands, and nothing takes the place of all of it.</summary>
    [Theory]
    [InlineData(true, "ok", "Their own note Milk", "type")]
    [InlineData(true, "holds_their_text", "Their own note", "over")]
    [InlineData(true, "holds_their_text", "Their own note", "Ctrl+A", "type")]
    [InlineData(true, "holds_their_text", "Their own note", "Ctrl+A", "Delete")]
    [InlineData(false, "ok", "Their own note Milk", "type")]
    [InlineData(false, "ok", "Their own note\r\n", "Enter")]
    [InlineData(false, "ok", " Milk", "Ctrl+A", "type")]
    [InlineData(false, "ok", "", "Ctrl+A", "Backspace")]
    // To copy it, all of it was marked.
    [InlineData(false, "ok", "Their own note Milk", "Ctrl+A", "Ctrl+C", "type")]
    public async Task WhatTheyHaveSavedOrOrder_IsWrittenThere_AndSparesWhatIsMarked(bool isRoutine, string status, string stands, params string[] does)
    {
        using var window = await NoteAsync("Their own note");
        if (window is null) return;
        window.Read(c => { ((TextBox)c).Select(0, 5); return true; });
        var (executor, _, audit) = Hands();
        try
        {
            var steps = does.Select(d => d is "type" or "over" ? new ActionStep(ActionKind.SetValueOrType, Text: " Milk", ClearFirst: d == "over", InTheirText: !isRoutine) : new ActionStep(ActionKind.KeyCombo, Keys: d, InTheirText: !isRoutine));
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.OpenOrFocusApp, WindowHandle: window.Handle), .. steps], PatienceMs: isRoutine ? MacroStore.PatienceMs : 0), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal(status, result.Outcomes[^1].Status);
            Assert.Equal(stands, window.Read(c => ((TextBox)c).Text));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>What is written there afterwards is Windfall's own, and there is no more to ask about.</summary>
    [Fact]
    public async Task ABlankOne_IsWrittenIn_AndSoIsTheRestOfIt()
    {
        using var window = await NoteAsync("");
        if (window is null) return;
        var (executor, _, audit) = Hands();
        Task<ActionBatchResult> Do(params ActionStep[] steps) => executor.ExecuteBatchAsync(new ActionBatchRequest(steps), SafetyMode.TieredLive, new WindfallConfig());
        try
        {
            Assert.True((await Do(new ActionStep(ActionKind.OpenOrFocusApp, WindowHandle: window.Handle), new ActionStep(ActionKind.SetValueOrType, Text: "Milk"), new ActionStep(ActionKind.SetValueOrType, Text: " and eggs"))).Succeeded);
            Assert.True((await Do(new ActionStep(ActionKind.SetValueOrType, Text: " and flour"))).Succeeded);
            Assert.Equal("Milk and eggs and flour", window.Read(c => ((TextBox)c).Text));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>Where they are and have the cursor, they mean there, also when some of it is marked.</summary>
    [Fact]
    public async Task InTheWindowTheyAreIn_ItIsWrittenWhereTheCursorIs()
    {
        using var window = await NoteAsync("Their own note");
        if (window is null) return;
        window.Read(c => { ((TextBox)c).Select(0, 5); return true; });
        var (executor, _, audit) = Hands();
        try
        {
            Assert.True((await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.FocusWindow, WindowHandle: window.Handle), new ActionStep(ActionKind.SetValueOrType, Text: "My")]), SafetyMode.TieredLive, new WindfallConfig())).Succeeded);
            Assert.Equal("My own note", window.Read(c => ((TextBox)c).Text));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>The new one takes a moment to come. What was written before that ended up in the old one.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task ANewDocument_IsWaitedFor(bool byItself)
    {
        using var window = await NoteAsync("Their own note");
        if (window is null) return;
        var kept = "";
        window.Read(c =>
        {
            c.PreviewKeyDown += async (_, e) =>
            {
                if (e.Key != Key.N || Keyboard.Modifiers != ModifierKeys.Control) return;
                e.Handled = true;
                await Task.Delay(400);
                (kept, ((TextBox)c).Text) = (((TextBox)c).Text, "");
            };
            return true;
        });
        var (executor, _, audit) = Hands();
        try
        {
            var open = new ActionStep(ActionKind.OpenOrFocusApp, WindowHandle: window.Handle, OpenNewTabIfRunning: byItself);
            var write = new ActionStep(ActionKind.SetValueOrType, Text: "Milk");
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest(byItself ? [open, write] : [open, new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+N"), write]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.True(result.Succeeded, result.Summary);
            Assert.Equal(("Their own note", "Milk"), (kept, window.Read(c => ((TextBox)c).Text)));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>A window that is all text, as a note is, or null on a screen nobody sees, where no window comes to the front.</summary>
    private static async Task<TestWindow?> NoteAsync(string text)
    {
        var window = new TestWindow(() => new TextBox { Text = text, AcceptsReturn = true });
        WindowEnumerator.FocusWindow(new nint(window.Handle));
        await Task.Delay(250);
        if (NativeMethods.GetForegroundWindow().ToInt64() != window.Handle) { window.Dispose(); return null; }
        window.Read(c => c.Focus());
        return window;
    }

    /// <summary>The window they are in is theirs to write in. Another that is fetched has something of its own in it.</summary>
    [Fact]
    public async Task InAnotherWindowThanTheirs_NothingIsWritten_InWhatStandsThere()
    {
        using var other = new TestWindow(() => new TextBox { Text = "Their own note", AcceptsReturn = true });
        // To give a field the keyboard brings its window to the front, so this comes before the one they are in.
        other.Read(c => c.Focus());
        using var theirs = await NoteAsync("Where they are");
        if (theirs is null) return;
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.FocusWindow, WindowHandle: other.Handle), new ActionStep(ActionKind.SetValueOrType, Text: "Milk")]), SafetyMode.TieredLive, new WindfallConfig());
            if (NativeMethods.GetForegroundWindow().ToInt64() != other.Handle) return;
            Assert.True(result.Outcomes[^1].Status == "holds_their_text", string.Join(" / ", result.Outcomes.Select(o => $"{o.Status}: {o.Detail}")));
            Assert.Equal("Their own note", other.Read(c => ((TextBox)c).Text));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>To mark it all and press a key is to write over it too.</summary>
    [Theory]
    [InlineData("Delete")]
    [InlineData("Enter")]
    [InlineData("Ctrl+X")]
    public async Task AKeyThatTakesTextAway_IsNotPressedThereEither(string keys)
    {
        using var window = await NoteAsync("Their own note");
        if (window is null) return;
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.OpenOrFocusApp, WindowHandle: window.Handle), new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+A"), new ActionStep(ActionKind.KeyCombo, Keys: keys)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal("holds_their_text", result.Outcomes[^1].Status);
            Assert.Equal("Their own note", window.Read(c => ((TextBox)c).Text));
        }
        finally { File.Delete(audit); }
    }

    [Theory]
    [InlineData("notepad", "Document", 20, true)]
    [InlineData("notepad", "Edit", 400, true)]
    [InlineData("notepad", "Edit", 32, false)]
    [InlineData("notepad", "ComboBox", 400, false)]
    // It draws its text itself, and says nothing of what stands there.
    [InlineData("notepad++", "Pane", 400, true)]
    [InlineData("paint", "Pane", 400, false)]
    [InlineData("msedge", "Edit", 400, false)]
    public void APlaceForAWholeText_IsNoneForAWord(string process, string kind, int height, bool expected) =>
        Assert.Equal(expected, RiskPolicyEngine.HoldsWholeTexts(new WindowInfo(1, "", process, 1, new ScreenRect(0, 0, 800, 600), true, false, false, false),
            new UiElementNode(0, kind, "", null, null, new ScreenRect(0, 0, 300, height), true, true, false, false, 0, null)));

    [Theory]
    [InlineData("Ctrl+V", true, false)]
    [InlineData("Enter", true, false)]
    [InlineData("Del", true, false)]
    [InlineData("Ctrl+End", false, true)]
    [InlineData("Shift+Down", false, true)]
    [InlineData("Ctrl+A", false, true)]
    [InlineData("Ctrl+S", false, false)]
    [InlineData("Ctrl+N", false, false)]
    [InlineData("A", true, false)]
    [InlineData("Shift+Enter", true, false)]
    [InlineData("Shift++", true, false)]
    [InlineData("Minus", true, false)]
    [InlineData("Ctrl+Plus", false, false)]
    [InlineData("Ctrl+Shift+V", true, false)]
    // It sends a mail, and is asked about for that.
    [InlineData("Ctrl+Enter", false, false)]
    [InlineData("Alt+F", false, false)]
    public void WhatAKeyDoesToAText_IsKnown(string keys, bool changes, bool places) =>
        Assert.Equal((changes, places), (RiskPolicyEngine.ChangesText(keys), RiskPolicyEngine.PlacesCursor(keys)));

    // 1 is what Windfall left in front, 2 and 3 are others.
    [Theory]
    [InlineData(1, 1, true, true)]
    [InlineData(2, 2, true, true)]
    // From one to the other with Alt+Tab, or with a click on the taskbar.
    [InlineData(2, 1, true, true)]
    [InlineData(2, 3, true, true)]
    [InlineData(2, 0, true, true)]
    // They locked the computer, or looked at another window and came back.
    [InlineData(1, 0, true, false)]
    // They closed what Windfall had left there.
    [InlineData(2, 1, false, false)]
    // They were somewhere else in between, and Windfall's is in front again.
    [InlineData(1, 3, true, false)]
    public void AWindowIsTheirs_WhenTheyWentToItThemselves(int front, int where, bool isLeftStillShown, bool expected) =>
        Assert.Equal(expected, InputExecutor.WentThere(front, where, 1, isLeftStillShown));

    [Theory]
    [InlineData("150", 150, true)]
    [InlineData(" 12,5 % ", 12.5, true)]
    [InlineData("300", 40, null)]
    [InlineData("högre", 40, null)]
    // Enter after it has nothing to set going, and no key is pressed.
    [InlineData("150\n", 150, true)]
    public async Task ASlider_GoesToTheNumber_AndNowhereElse(string text, double stands, bool? verified)
    {
        using var window = new TestWindow(() => { var s = new Slider { Minimum = 0, Maximum = 200, Value = 40, Width = 200 }; AutomationProperties.SetName(s, "Volym"); return Stack(s); });
        var (executor, inspector, audit) = Hands();
        try
        {
            var slider = inspector.InspectWindow(window.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "Slider");
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.SetValueOrType, slider.Id, Text: text)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal(verified, result.Outcomes[0].Verified);
            Assert.Equal(stands, window.Read(c => ((Slider)((StackPanel)c).Children[0]).Value), 1);
            Assert.Contains(verified is null ? "from 0 to 200" : "stands at", result.Outcomes[0].Detail, StringComparison.Ordinal);
        }
        finally { File.Delete(audit); }
    }

    /// <summary>Text pasted into a drop-down list went nowhere. The list is opened instead, and the one of its choices that is meant is taken.</summary>
    [Theory]
    [InlineData("Sverige", "Sverige (+46)", true, "now says 'Sverige (+46)'")]
    // Enter after it has nothing to set going.
    [InlineData("danmark\n", "Danmark", true, "now says 'Danmark'")]
    [InlineData("Norge", "Norge", true, "already says 'Norge'")]
    [InlineData("4", "Norge", null, "has no '4'. It has: Danmark, Norge, Sverige (+46), 4.5, Ta bort allt, Stängd.")]
    [InlineData("Stängd", "Norge", null, "cannot be chosen now")]
    // What a choice is called is not known when the step is judged. One that has to be asked about is left to a click.
    [InlineData("Ta bort", "Norge", null, "has to be asked about")]
    public async Task ADropDownList_GetsTheChoiceThatIsMeant_InOneStep(string text, string stands, bool? verified, string said)
    {
        var changes = 0;
        using var window = new TestWindow(() =>
        {
            var list = new ComboBox { Width = 200 };
            AutomationProperties.SetName(list, "Land");
            foreach (var one in new[] { "Danmark", "Norge", "Sverige (+46)", "4.5", "Ta bort allt", "Stängd" }) list.Items.Add(new ComboBoxItem { Content = one, IsEnabled = one != "Stängd" });
            list.SelectedIndex = 1;
            list.SelectionChanged += (_, _) => changes++;
            return Stack(list);
        });
        var (executor, inspector, audit) = Hands();
        try
        {
            var list = inspector.InspectWindow(window.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "ComboBox");
            var done = (await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.SetValueOrType, list.Id, Text: text)]), SafetyMode.TieredLive, new WindfallConfig())).Outcomes[0];
            Assert.Contains(said, done.Detail, StringComparison.Ordinal);
            Assert.Equal((verified, verified is not null), (done.Verified, done.Executed));
            Assert.Equal(stands, window.Read(c => ((ComboBoxItem)((ComboBox)((StackPanel)c).Children[0]).SelectedItem).Content));
            Assert.Equal(stands == "Norge" ? 0 : 1, changes);
            Assert.Equal(said.Contains("asked about", StringComparison.Ordinal), window.Read(c => ((ComboBox)((StackPanel)c).Children[0]).IsDropDownOpen));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>The program must hear of it, as when the user has chosen. It hears of nothing when only what the list shows is changed.</summary>
    [Theory]
    [InlineData("ComboBox")]
    [InlineData("ComboBoxEx32")] // With pictures in it, and one of the other kind inside.
    public async Task AnOldStyleDropDownList_TellsItsProgram(string kind)
    {
        using var old = new OldTree("Rad", (kind, 0x50210003));
        var isPlain = kind == "ComboBox";
        // No letter may be lost on the way, whatever language Windows speaks.
        foreach (var one in new[] { "Danmark", "Norge", "Łódź 東京 €", "Sverige" })
        {
            if (isPlain) SendText(old.Field, 0x0143, 0, one);
            else { var item = new PictureItem { Mask = 1, Which = -1, Text = one }; SendItem(old.Field, 0x040B, 0, ref item); }
        }
        Assert.Equal(["Danmark", "Norge", "Łódź 東京 €", "Sverige"], OldControls.ChoicesIn(old.Field));
        var (executor, inspector, audit) = Hands();
        try
        {
            var list = inspector.InspectWindow(old.Handle, new WindfallConfig()).Elements.First(e => e.ControlType == "ComboBox");
            var done = (await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.SetValueOrType, list.Id, Text: "Sverige")]), SafetyMode.TieredLive, new WindfallConfig())).Outcomes[0];
            Assert.Equal((true, 3), (done.Verified, (int)SendText(old.Field, 0x0147, 0, null)));
            Assert.Contains("0111:1", old.Heard);
        }
        finally { File.Delete(audit); }
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] private static extern nint SendText(nint window, uint message, nint w, string? l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] private static extern nint SendItem(nint window, uint message, nint w, ref PictureItem l);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct PictureItem { public uint Mask; public nint Which; [MarshalAs(UnmanagedType.LPWStr)] public string Text; public int Max, Image, Chosen, Over, Indent; public nint Data; }

    /// <summary>One that can be written in as well takes the text as it is, also when it is not among the choices.</summary>
    [Fact]
    public void AListOneCanWriteIn_IsAFieldForText()
    {
        using var window = new TestWindow(() => Stack(new ComboBox { IsEditable = true, ItemsSource = new[] { "Lund" } }, new ComboBox { ItemsSource = new[] { "Lund" } }));
        var lists = AutomationElement.FromHandle(new nint(window.Handle)).FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ComboBox));
        Assert.Equal([false, true], lists.Cast<AutomationElement>().Select(FieldsWithoutText.IsChoice));
    }

    /// <summary>A date in a browser is shown in parts, in the order of the country, and each is written for itself.</summary>
    [Theory]
    [InlineData("1998-04-23", "1998 04 23", "1-275760 1-12 1-31")]
    [InlineData("1998-04-23", "04 23 1998", "1-12 1-31 1-275760")]
    [InlineData("23 April 1998", "04 23 1998", "1-12 1-31 1-275760")]
    [InlineData("April 23, 1998", "23 04 1998", "1-31 1-12 1-275760")]
    [InlineData("14:30", "14 30", "0-23 0-59")]
    [InlineData("14:30", "02 30 p", "1-12 0-59 1-2")]
    [InlineData("2:30 pm", "14 30", "0-23 0-59")]
    [InlineData("12:05 am", "12 05 a", "1-12 0-59 1-2")]
    [InlineData("14:30", "14 30 00", "0-23 0-59 0-59")]
    [InlineData("1998-04-23T14:30", "04 23 1998 02 30 p", "1-12 1-31 1-275760 1-12 0-59 1-2")]
    [InlineData("1998-04-23", "04 23 1998 - - -", "1-12 1-31 1-275760 1-12 0-59 1-2")]
    [InlineData("14:30", "- - - 02 30 p", "1-12 1-31 1-275760 1-12 0-59 1-2")]
    // A page can let only some months or days be chosen.
    [InlineData("2026-05-07", "05 07 2026", "2-6 1-31 2026-2026")]
    [InlineData("2026-05-07", "05 07 2026", "5-5 2-12 2026-2026")]
    [InlineData("2026-05-07", "07 05 2026", "2-12 5-5 2026-2026")]
    [InlineData("2026-05-07", null, "4-8 2-12 2026-2026")]
    [InlineData("2026-05-05", "05 05 2026", "4-8 2-12 2026-2026")]
    [InlineData("2026-07-07", null, "2-6 1-31 2026-2026")]
    [InlineData("2026-W12", "12 2026", "1-20 2026-2026")]
    [InlineData("2026-W12", null, "1-12 1-275760")]
    [InlineData("01:30:00", "01 30 00", "1-2 0-59 0-59")]
    [InlineData("09:00:02", "09 00 02", "9-9 0-0 1-2")]
    [InlineData("1:05 pm", "p 01 05", "1-2 1-12 0-59")]
    [InlineData("01:05:30", "01 05 30", "1-1 0-10 0-59")]
    [InlineData("01:05", "01 05 00", "1-1 0-10 0-59")]
    [InlineData("9:05", "09 05 a", "9-11 0-59 1-1")]
    [InlineData("2026-12", null, "1-53 1-275760")]
    [InlineData("2:30 pm", "p 02 30", "1-2 1-12 0-59")]
    [InlineData("12:05", "p 00 05", "1-2 0-11 0-59")]
    [InlineData("14:30", "14 30 00 000", "0-23 0-59 0-59 0-999")]
    [InlineData("14:30:15", null, "0-23 0-59")]
    [InlineData("25:00", null, "1-12 0-59 1-2")]
    [InlineData("13:30 am", null, "1-12 0-59 1-2")]
    [InlineData("08:00", null, "9-17 0-59")]
    [InlineData("April 23, 1998 14:30:45", null, "1-12 1-31 1-275760 1-12 0-59 1-2")]
    [InlineData("2026-12", "12 2026", "1-12 1-275760")]
    [InlineData("2026-W52", "52 2026", "1-53 1-275760")]
    // Which is the day and which the month nobody can tell, and what has no place there is not left out in silence.
    [InlineData("03/04/1998", null, "1-12 1-31 1-275760")]
    [InlineData("1998-04-23 14:30", null, "1-12 1-31 1-275760")]
    [InlineData("1998-13-01", null, "1-12 1-31 1-275760")]
    [InlineData("2026-02-30", null, "1-12 1-31 1-275760")]
    [InlineData("2024-02-29", "02 29 2024", "1-12 1-31 1-275760")]
    [InlineData("2027-W53", null, "1-53 1-275760")]
    [InlineData("0000-01-01", null, "1-12 1-31 1-275760")]
    [InlineData("i morgon", null, "1-12 1-31 1-275760")]
    [InlineData("", null, "1-12 1-31 1-275760")]
    public void ADateInParts_GetsEachPartWhereItBelongs(string text, string? expected, string parts) =>
        Assert.Equal(expected, FieldsWithoutText.Shared(text, Limits(parts)) is { } keys ? string.Join(' ', keys.Select(k => k ?? "-")) : null);

    [Theory]
    [InlineData("04231998", "04 23 1998", "1-12 1-31 1-275760")]
    [InlineData("19980423", "1998 04 23", "1-275760 1-12 1-31")]
    [InlineData("1430", "14 30", "0-23 0-59")]
    [InlineData("23041998", null, "1-12 1-31 1-275760")]
    [InlineData("0423", null, "1-12 1-31 1-275760")]
    public void DigitsInARow_GoOnFromPartToPart(string text, string? expected, string parts) =>
        Assert.Equal(expected, FieldsWithoutText.InARow(text, Limits(parts)) is { } keys ? string.Join(' ', keys) : null);

    private static (int, int)[] Limits(string parts) => [.. parts.Split(' ').Select(p => p.Split('-')).Select(p => (int.Parse(p[0]), int.Parse(p[1])))];

    [Fact]
    public async Task WhatIsFurtherDown_IsNamed_AndScrolledToByItsName()
    {
        using var window = new TestWindow(() => Rows(80));
        var (executor, inspector, audit) = Hands();
        try
        {
            var tree = inspector.InspectWindow(window.Handle, new WindfallConfig(), looksFurther: true);
            Assert.DoesNotContain(tree.Elements, e => e.Name == "Rad 60");
            Assert.Contains("out of sight", UiTreeFormatter.ToCompactText(tree), StringComparison.Ordinal);
            Assert.InRange(tree.OutOfSightCount, 40, 80);
            Assert.All(tree.OutOfSight!, o => Assert.Equal("ListItem", o.ControlType));

            var step = new ActionStep(ActionKind.ClickSemantic, TargetName: "Rad 60", WindowHandle: window.Handle);
            // To look at what would be done moves nothing.
            var dry = await executor.ExecuteBatchAsync(new ActionBatchRequest([step]), SafetyMode.DryRun, new WindfallConfig());
            Assert.Equal("element_not_found", dry.Outcomes[0].Status);
            Assert.False(dry.IsOnlyTold);
            // After something that was not done either, what is there by then is not known, and neither is it for a routine.
            var opens = new ActionStep(ActionKind.LaunchApp, AppOrTitle: "notepad.exe");
            var after = await executor.ExecuteBatchAsync(new ActionBatchRequest([opens, step], IntentSummary: "Open and pick"), SafetyMode.DryRun, new WindfallConfig());
            Assert.True(after.IsOnlyTold, after.Summary);
            Assert.All(after.Outcomes, o => Assert.False(o.Executed));
            Assert.Equal((2, AssistantPrompt.OnlyTells), (after.Outcomes.Count, after.Summary));
            var routine = await executor.ExecuteBatchAsync(new ActionBatchRequest([step, step], PatienceMs: MacroStore.PatienceMs), SafetyMode.DryRun, new WindfallConfig());
            Assert.True(routine.IsOnlyTold);
            Assert.True(routine.ElapsedMs < MacroStore.PatienceMs, $"{routine.ElapsedMs} ms");
            // To type is for the window that would have come, so nothing is waited for.
            var typed = await executor.ExecuteBatchAsync(new ActionBatchRequest([opens, new ActionStep(ActionKind.TypeText, Text: "hello")]), SafetyMode.DryRun, new WindfallConfig());
            Assert.True(typed.IsOnlyTold, typed.Summary);
            // What is never done, and what cannot be done, is told as that.
            var wrong = await executor.ExecuteBatchAsync(new ActionBatchRequest([opens, new ActionStep(ActionKind.ClickSemantic)]), SafetyMode.DryRun, new WindfallConfig());
            Assert.Equal((false, "invalid_args"), (wrong.Succeeded, wrong.Outcomes[^1].Status));
            // Asked to look first by the assistant itself, which may well go on afterwards.
            var looked = await executor.ExecuteBatchAsync(new ActionBatchRequest([opens], DryRunOverride: true), SafetyMode.TieredLive, new WindfallConfig());
            Assert.True(looked.IsOnlyTold);
            Assert.DoesNotContain("the user has set", looked.Summary);
            Assert.Equal(0, window.Read(c => ((ListBox)c).SelectedIndex + 1));

            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([step]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.True(result.Succeeded, result.Summary);
            Assert.Equal(60, window.Read(c => ((ListBox)c).SelectedIndex));
            Assert.Contains(inspector.InspectWindow(window.Handle, new WindfallConfig()).Elements, e => e.Name == "Rad 60");
        }
        finally { File.Delete(audit); }
    }

    [Theory]
    [InlineData("12,5", 100, 12.5)]
    [InlineData("80 %", 100, 80.0)]
    [InlineData("1,000", 5000, 1000.0)]
    [InlineData("1,000", 100, 1.0)]
    [InlineData("NaN", 100, null)]
    [InlineData("∞", 100, null)]
    public void ANumberForASlider_IsReadAsItWasMeant(string text, double most, double? number) => Assert.Equal(number, ElementRegistry.NumberIn(text, most));

    [Fact]
    public async Task APartOfAName_IsEnough_WhenOnlyOneOutOfSightHasIt()
    {
        using var window = new TestWindow(() => Rows(80, i => i == 40 ? "Skicka synpunkter till oss" : $"Rad {i}"));
        var (executor, inspector, audit) = Hands();
        try
        {
            // What is out of sight is known from the reading that told about it, also when the window has been read since by somebody who did not ask for that.
            inspector.InspectWindow(window.Handle, new WindfallConfig(), looksFurther: true);
            Assert.Null(inspector.InspectWindow(window.Handle, new WindfallConfig()).OutOfSight);
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.ClickSemantic, TargetName: "synpunkter", WindowHandle: window.Handle)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.True(result.Succeeded, result.Summary);
            Assert.Equal(40, window.Read(c => ((ListBox)c).SelectedIndex));
        }
        finally { File.Delete(audit); }
    }

    [Fact]
    public async Task OneOfSeveralOutOfSight_IsNotGuessed()
    {
        using var window = new TestWindow(() => Rows(80, i => i is 50 or 70 ? "Samma" : $"Rad {i}"));
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.ClickSemantic, TargetName: "Samma", WindowHandle: window.Handle)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal("ambiguous", result.Outcomes[0].Status);
            Assert.Equal(-1, window.Read(c => ((ListBox)c).SelectedIndex));
        }
        finally { File.Delete(audit); }
    }

    [Fact]
    public void EverythingInAWindow_IsReadOnce_AndInOrder()
    {
        // A quick window is read a part at a time, and a list a line at a time. Both have to come to the same as asking one by one.
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 12).Select(p => (UIElement)Stack([.. Enumerable.Range(0, 5).Select(i => new Button { Content = $"Knapp {p}.{i}", Height = 8, Padding = new Thickness(0), FontSize = 4 })]))]));
        var told = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig()).Elements.Where(e => e.Name.StartsWith("Knapp", StringComparison.Ordinal)).Select(e => e.Name).ToArray();
        Assert.Equal(Enumerable.Range(0, 12).SelectMany(p => Enumerable.Range(0, 5).Select(i => $"Knapp {p}.{i}")), told);
    }

    [Fact]
    public void AProgramWithOneQuickControlAndManySlowOnes_StillTellsAboutSome()
    {
        using var window = new TestWindow(() => Stack([new Button { Content = "Snabb", Height = 8 }, .. Enumerable.Range(0, 20).Select(i => new SlowBox(300) { Content = $"Trög {i}", Height = 8 })]));
        var tree = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig());
        Assert.True(tree.RanOutOfTime);
        Assert.InRange(tree.Elements.Count(e => e.Name.StartsWith("Trög", StringComparison.Ordinal)), 2, 19);
    }

    [Fact]
    public void ASlowProgramThatGoesOnTelling_IsHeardOut()
    {
        // Between three and four seconds for all of it, and never quiet for long.
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 18).Select(i => new SlowBox(180) { Content = $"Trög {i}", Height = 8 })]));
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var tree = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig());
        Assert.True(clock.ElapsedMilliseconds > 2800, $"{clock.ElapsedMilliseconds} ms says nothing about a slow program");
        Assert.False(tree.RanOutOfTime);
        Assert.Equal(18, tree.Elements.Count(e => e.Name.StartsWith("Trög", StringComparison.Ordinal)));
    }

    [Fact]
    public async Task ANameThatIsNotAmongWhatASlowProgramHasTold_IsNotSaidToBeMissing()
    {
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 30).Select(i => new SlowBox(300) { Content = $"Trög {i}", Height = 8 })]));
        var (executor, _, audit) = Hands();
        try
        {
            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.ClickSemantic, TargetName: "Trög 29", WindowHandle: window.Handle)]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.Equal("element_not_found", result.Outcomes[0].Status);
            Assert.Contains("so far", result.Outcomes[0].Detail, StringComparison.Ordinal);
        }
        finally { File.Delete(audit); }
    }

    [Fact]
    public async Task WhoeverNeedsAllOfIt_GetsItsTime_AlsoWhenSomethingWasReadingInTheBackground()
    {
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 6).Select(i => new SlowBox(100) { Content = $"Trög {i}", Height = 8 })]));
        // A program that has been slow twice gets less than half a second in the background, and this one needs about two.
        var config = new WindfallConfig();
        for (var i = 0; i < 3; i++) new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, config, inBackground: true);
        var registry = new ElementRegistry();
        var inspector = new UiTreeInspector(registry);
        var behind = Task.Run(() => inspector.InspectWindow(window.Handle, config, inBackground: true));
        await Task.Delay(100);
        var asked = inspector.InspectWindow(window.Handle, config);
        Assert.False(asked.RanOutOfTime);
        Assert.Equal(6, asked.Elements.Count(e => e.Name.StartsWith("Trög", StringComparison.Ordinal)));
        // What was given up gets no numbers, and does not take the place of the whole answer.
        await behind;
        Assert.Equal(asked.SnapshotId, registry.LatestSnapshot!.SnapshotId);
    }

    [Fact]
    public async Task AReadingThatWasGivenUpInTheMiddleOfAnAnswer_IsNotKept()
    {
        using var slower = new TestWindow(() => Stack([.. Enumerable.Range(0, 4).Select(i => new SlowBox(300) { Content = $"Trögast {i}", Height = 8 })]));
        using var asking = new ManualResetEventSlim();
        // Whoever comes while the first one answers gets to know what the window is called after it, and then the second one is being asked.
        using var window = new TestWindow(() => Stack(new GroupBox { Content = new SlowBox(100, asking) { Content = "Trög", Height = 8 } }, new GroupBox { Content = new SlowBox(900) { Content = "Trögare", Height = 8 } }, new Button { Content = "Sist", Height = 8 }));
        var config = new WindfallConfig();
        // It took more than a second the last time, so it gets that also when nobody waits for it.
        new UiTreeInspector(new ElementRegistry()).InspectWindow(slower.Handle, config);
        var registry = new ElementRegistry();
        var inspector = new UiTreeInspector(registry);
        // Others ask a new window for its name as well.
        asking.Reset();
        var behind = Task.Run(() => inspector.InspectWindow(window.Handle, config, inBackground: true));
        Assert.True(asking.Wait(10_000));
        var asked = inspector.InspectWindow(window.Handle, config);
        var given = await behind;
        Assert.Equal(asked.SnapshotId, registry.LatestSnapshot!.SnapshotId);
        Assert.Equal(0, given.SnapshotId);
        Assert.Contains(asked.Elements, e => e.Name == "Sist");
    }

    [Theory]
    [InlineData(0, false, null, 1500)]
    [InlineData(2, false, null, 400)]
    [InlineData(2, false, 1400, 2100)]   // It needs so long, and then has told everything.
    [InlineData(0, false, 9000, 2500)]
    [InlineData(2, true, null, 2500)]
    public void HowLongAProgramGets_FollowsHowLongItTookTheLastTime(int timesTooSlow, bool isLookedFor, int? lastWhole, int expected) =>
        Assert.Equal(expected, UiTreeInspector.PatienceMs(timesTooSlow, isLookedFor, lastWhole));

    [Fact]
    public void SomeQuickPartsBeforeSlowOnes_DoNotCostTheRest()
    {
        // A frame around each of them, since a panel by itself is not told about at all.
        static UIElement Frame(params UIElement[] what) => new GroupBox { Content = Stack(what), Padding = new Thickness(0), FontSize = 3 };
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 8).Select(i => Frame(new Button { Content = $"Snabb {i}", Height = 8 })), Frame([.. Enumerable.Range(0, 20).Select(i => new SlowBox(300) { Content = $"Trög {i}", Height = 8 })])]));
        var tree = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig());
        Assert.Equal(8, tree.Elements.Count(e => e.Name.StartsWith("Snabb", StringComparison.Ordinal)));
        Assert.InRange(tree.Elements.Count(e => e.Name.StartsWith("Trög", StringComparison.Ordinal)), 2, 19);
    }

    [Fact]
    public void ALineInATreeOfWindows_IsClicked_AndNotOnlyMarked()
    {
        using var tree = new OldTree("Visa dolda filer");
        var registry = new ElementRegistry();
        var line = new UiTreeInspector(registry).InspectWindow(tree.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "TreeItem");
        Assert.Equal("Visa dolda filer", line.Name);
        Assert.Equal(InvokeOutcome.NotSupported, registry.InvokeDirect(line.Id).Outcome);
    }

    [Fact]
    public void APlaceInAPicture_IsFoundOnTheScreen()
    {
        // Half the size, of a window that is 200 in from the left and 100 down.
        var picture = new PictureTaken(new ScreenRect(200, 100, 800, 600), 400, 300, 7);
        (IReadOnlyList<ActionStep> Steps, string? Problem) Place(ActionStep step, ScreenRect? now) => InputExecutor.FromPicture([step], picture, new WindfallConfig(), _ => now);

        var click = Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true), picture.Of);
        Assert.Null(click.Problem);
        Assert.Equal((300, 140, false), (click.Steps[0].X, click.Steps[0].Y, click.Steps[0].InPicture));
        var drag = Place(new ActionStep(ActionKind.Drag, X: 0, Y: 0, ToX: 399, ToY: 299, InPicture: true), picture.Of).Steps[0];
        Assert.Equal((200, 100, 998, 698), (drag.X, drag.Y, drag.ToX, drag.ToY));
        Assert.Equal(new ScreenPoint(220, 120), Place(new ActionStep(ActionKind.DrawPath, Points: [new(10, 10), new(20, 20)], InPicture: true), picture.Of).Steps[0].Points![0]);
        // What is given as a place on the screen stays what it is.
        Assert.Equal(50, Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20), picture.Of).Steps[0].X);

        Assert.Contains("outside the latest picture", Place(new ActionStep(ActionKind.ClickXy, X: 500, Y: 20, InPicture: true), picture.Of).Problem, StringComparison.Ordinal);
        Assert.Contains("moved", Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true), picture.Of with { X = 210 }).Problem, StringComparison.Ordinal);
        Assert.Contains("moved", Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true), null).Problem, StringComparison.Ordinal);
        // Another window over the place was either in the picture or is not known to whoever looked at it.
        string? Under(long top) => InputExecutor.FromPicture([new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true)], picture with { Over = [(8, picture.Of), (6, new ScreenRect(0, 0, 5, 5))] }, new WindfallConfig(), _ => picture.Of, _ => top).Problem;
        Assert.Null(Under(7));
        Assert.Null(Under(8));
        Assert.Contains("come up over", Under(9), StringComparison.Ordinal);
        // One that was at the edge then, and has been moved over the place since.
        Assert.Contains("come up over", Under(6), StringComparison.Ordinal);
        Assert.Contains("no picture yet", InputExecutor.FromPicture([new ActionStep(ActionKind.ClickXy, X: 1, Y: 1, InPicture: true)], null, new WindfallConfig()).Problem, StringComparison.Ordinal);
    }

    [Fact]
    public void AKindOfStepThatThereIsNot_IsAnsweredWithTheOnesThereAre()
    {
        var said = ActionBatchRequest.Problem(JsonNode.Parse("""{"steps":[{"kind":"ClickId","elementId":4},{"kind":"ScrollToEnd"}]}"""));
        Assert.Contains("step 2 is a 'ScrollToEnd'", said, StringComparison.Ordinal);
        Assert.Contains("Scroll, ", said, StringComparison.Ordinal);
        Assert.Contains("no kind", ActionBatchRequest.Problem(JsonNode.Parse("""{"steps":[{"x":1}]}""")), StringComparison.Ordinal);
        Assert.NotNull(ActionBatchRequest.Problem(JsonNode.Parse("""{"steps":[{"kind":"3"}]}""")));
        Assert.Null(ActionBatchRequest.Problem(JsonNode.Parse("""{"steps":[{"kind":"keycombo","keys":"Enter"}]}""")));
    }

    [Theory]
    [InlineData("""{"kind":"OpenOrFocusApp","targetName":"Calculator"}""", """{"kind":"OpenOrFocusApp","targetName":"Calculator","appOrTitle":"Calculator"}""")]
    [InlineData("""{"kind":"OpenOrFocusApp","targetName":"Calculator","appOrTitle":"calc"}""", null)]
    [InlineData("""{"waitMs":2000}""", """{"waitMs":2000,"kind":"WaitMs","timeoutMs":2000}""")]
    [InlineData("""{"kind":"WaitMs","waitMs":2000}""", """{"kind":"WaitMs","waitMs":2000,"timeoutMs":2000}""")]
    [InlineData("""{"kind":"WaitMs","timeoutMs":500}""", null)]
    [InlineData("""{"waitMs":2000,"targetName":"Save"}""", null)]
    [InlineData("""{"kind":"ClickSemantic","targetName":"Save","waitMs":2000}""", null)]
    // What is there already is found in large letters too, and nothing is put in place of it.
    [InlineData("""{"kind":"OpenOrFocusApp","AppOrTitle":"calc","targetName":"Calculator"}""", null)]
    [InlineData("""{"kind":"WaitMs","TimeoutMs":500,"waitMs":2000}""", null)]
    [InlineData("""{"kind":"OpenOrFocusApp"}""", null)]
    [InlineData("""{"kind":"OpenOrFocusApp","targetName":{"a":1}}""", null)]
    [InlineData("""{"kind":"WaitMs"}""", null)]
    [InlineData("""{"kind":"WaitMs","waitMs":0}""", null)]
    [InlineData("""{"waitMs":"soon"}""", null)]
    public void WhatCanOnlyBeMeantInOneWay_IsTakenInThatWay(string given, string? taken)
    {
        var request = new JsonObject { ["steps"] = new JsonArray(JsonNode.Parse(given), null) };
        ActionBatchRequest.TakeAsMeant(request);
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(taken ?? given), request["steps"]![0]), request.ToJsonString());
        ActionBatchRequest.TakeAsMeant(new JsonArray());
    }

    [Fact]
    public void WhatIsTold_IsWhatIsNeededToChoose()
    {
        UiElementNode Node(int id, string kind, string name, string? own = null, string? state = null, bool isOn = true) => new(id, kind, name, own, null, new ScreenRect(id, 10, 20, 10), isOn, false, false, false, 0, null) { State = state };
        UiElementNode[] shown = [Node(1, "Button", "Lägg till", "btnAdd"), Node(2, "Edit", "Namn", "a1"), Node(3, "Edit", "Namn", "b2"), Node(4, "TabItem", "Detaljer", state: "selected"), Node(5, "Text", "Bara text"), Node(6, "Button", "", "17"), Node(7, "Button", "Spara", isOn: false)];

        Assert.Equal("1 Button \"Lägg till\"; 2 Edit \"Namn\"; 3 Edit \"Namn\"; 4 TabItem \"Detaljer\" [selected]; 7 Button \"Spara\" [disabled]", UiTreeFormatter.NumbersInPicture(shown));
        Assert.EndsWith("; and 4 more, which desktop_inspect names", UiTreeFormatter.NumbersInPicture(shown, 25), StringComparison.Ordinal);
        Assert.Null(UiTreeFormatter.NumbersInPicture([shown[4]]));

        // The name a program has for its control inside says something only where there are two called the same, or it has no other.
        var window = new WindowInfo(5, "Prov", "prov", 1, default, true, false, false, false);
        var told = UiTreeFormatter.ToCompactText(new UiTreeSnapshot(1, DateTimeOffset.UtcNow, window, shown, 7, false));
        Assert.DoesNotContain("btnAdd", told, StringComparison.Ordinal);
        Assert.Contains("aid=a1", told, StringComparison.Ordinal);
        Assert.Contains("aid=b2", told, StringComparison.Ordinal);
        Assert.Contains("aid=17", told, StringComparison.Ordinal);
    }

    [Fact]
    public void AWindowThatOpensBehind_IsToldOnce()
    {
        var (executor, _, audit) = Hands();
        File.Delete(audit);
        WindowInfo Window(long handle, string title, bool isInFront = false, bool isPrivate = false) => new(handle, title, "prov", 1, new ScreenRect(0, 0, 100, 100), isInFront, false, false, isPrivate);
        executor.WindowsWereTold([Window(1, "Mapp", true)]);
        WindowInfo[] now = [Window(1, "Mapp", true), Window(2, "Egenskaper"), Window(3, "Valv", isPrivate: true), Window(4, "")];

        var told = executor.AlsoOpened(now);
        Assert.Contains("\"Egenskaper\" (windowHandle 2)", told, StringComparison.Ordinal);
        Assert.DoesNotContain("Valv", told, StringComparison.Ordinal);
        Assert.Null(executor.AlsoOpened(now));
        // One that came in front is told about as the window in front.
        Assert.Null(executor.AlsoOpened([Window(1, "Mapp"), Window(5, "Fråga", true)]));
    }

    /// <summary>A program is not told when Windows' own field in a list is written in from outside, and its button stays switched off.</summary>
    [Theory]
    [InlineData("ComboBox", 0x50000002, "Edit", true)]      // One to write in as well.
    [InlineData("ComboBox", 0x50000003, null, false)]       // One to choose from only.
    [InlineData("Edit", 0x50000000, null, false)]
    [InlineData("Edit", 0x50000004, null, true)]            // With several lines.
    public void AFieldThatDoesNotTellItsProgram_IsWrittenInWithKeys(string kind, int style, string? part, bool expected)
    {
        using var old = new OldTree("Rad", (kind, (uint)style));
        Assert.Equal(expected, LiveElementReader.IsSetInSilence(AutomationElement.FromHandle(old.Field)));
        if (part is not null) Assert.True(LiveElementReader.IsSetInSilence(AutomationElement.FromHandle(Windfall.Native.Win32.NativeMethods.FindWindowEx(old.Field, 0, part, null))));
    }

    /// <summary>Those of the .NET library stand in for old-style controls as soon as it starts, and are up to nine times as slow. They call the parts of a slider just this.</summary>
    [Fact]
    public void AnOldStyleControl_IsToldAboutByWindowsOwnStandIns()
    {
        using var old = new OldTree("Rad", ("msctls_trackbar32", 0x50000000));
        // On newer Windows those can not tell what lies at a place, and once that has been asked the library's are back.
        StandIns.UseWindowsOwn();
        if (!StandIns.AreWindowsOwn) return;
        var told = new UiTreeInspector(new ElementRegistry()).InspectWindow(old.Handle, new WindfallConfig()).Elements;
        Assert.Contains(told, e => e.ControlType == "Slider");
        Assert.Contains(told, e => e is { ControlType: "TreeItem", Name: "Rad" });
        var parts = AutomationElement.FromHandle(old.Field).FindAll(TreeScope.Children, System.Windows.Automation.Condition.TrueCondition).Cast<AutomationElement>().Select(p => p.Current.Name).ToList();
        Assert.NotEmpty(parts);
        // What a program does with a box in a tree, and what may never be read, hang on these.
        var line = Assert.Single(told, e => e.ControlType == "TreeItem");
        Assert.True(line.Capabilities.HasFlag(UiaCapabilities.Toggle), $"{line.Capabilities}, {line.State}");
        using var secret = new OldTree("Rad", ("Edit", 0x50000020));
        Assert.True(AutomationElement.FromHandle(secret.Field).Current.IsPassword);
        Assert.DoesNotContain(parts, p => p.Contains("by small amount", StringComparison.Ordinal) || p.Contains("by large amount", StringComparison.Ordinal));
    }

    /// <summary>Windows' own stand-in tells of an old-style slider in whole hundredths of the way. Whoever looks at it, and the program it is in, go by the numbers it has.</summary>
    [Theory]
    [InlineData(0, 0, 255, "200", 200, "0114:200 0114:8")]
    [InlineData(0, 0, 10, "5", 5, "0114:5 0114:8")]
    [InlineData(0, -10, 10, "-4", -4, "0114:-4 0114:8")]
    [InlineData(0, 0, 10, "50", 3, "")]
    [InlineData(2, 0, 10, "7", 7, "0115:7 0115:8")]         // One that stands up.
    [InlineData(0x202, 0, 100, "80", 20, "0115:20 0115:8")] // And one that is loudest at the top, where the program has its zero.
    public async Task AnOldStyleSlider_GoesByItsOwnNumbers(int style, int from, int to, string asked, int stands, string heard)
    {
        // In Swedish a minus is another sign than the one an assistant writes.
        System.Globalization.CultureInfo.CurrentCulture = System.Globalization.CultureInfo.GetCultureInfo("sv-SE");
        using var old = new OldTree("Rad", ("msctls_trackbar32", 0x50000000 | (uint)style));
        long Tell(uint what, nint first = 0, nint second = 0) => Windfall.Native.Win32.NativeMethods.SendMessageTimeout(old.Field, what, first, second, 0, 2000, out var said) == 0 ? throw new TimeoutException() : unchecked((int)said);
        Tell(0x0407, 0, from); Tell(0x0408, 1, to); Tell(0x0405, 1, 3);
        var (executor, inspector, audit) = Hands();
        try
        {
            var slider = inspector.InspectWindow(old.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "Slider");
            Assert.Equal(string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{(style == 0x202 ? to - 3 : 3)} ({from} to {to})"), slider.Value);
            var done = (await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.SetValueOrType, slider.Id, Text: asked)]), SafetyMode.TieredLive, new WindfallConfig())).Outcomes[0];
            Assert.Equal(stands, Tell(0x0400));
            Assert.Contains(heard.Length == 0 ? $"from {from} to {to}" : $"stands at {asked}.", done.Detail, StringComparison.Ordinal);
            Assert.Equal(heard, string.Join(' ', old.Heard));
        }
        finally { File.Delete(audit); }
    }

    /// <summary>The Run box takes 259 characters. A longer command could be put in it from outside, and then it started nothing and said nothing.</summary>
    [Theory]
    [InlineData("Edit", 5)]
    [InlineData("Button", null)]
    public void AFieldSaysHowMuchItTakes_AndIsGivenNoMore(string kind, int? room)
    {
        using var old = new OldTree("Rad", (kind, 0x50000000));
        Windfall.Native.Win32.NativeMethods.SendMessageTimeout(old.Field, 0x00C5, 5, 0, 0, 2000, out _);
        Assert.Equal(room, OldControls.RoomIn(old.Field));
        if (room is null) return;
        var registry = new ElementRegistry();
        var field = new UiTreeInspector(registry).InspectWindow(old.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "Edit");
        Assert.False(registry.TrySetValueDirect(field.Id, "123456"));
        Assert.True(registry.TrySetValueDirect(field.Id, "12345"));
        Assert.Equal("12345", LiveElementReader.ReadText(registry.GetHandle(field.Id)!, 64, out _));
    }

    /// <summary>Windows says of the field in its Run box that it can not have the keyboard, also while it has it. What had been written there was then said not to show.</summary>
    [Fact]
    public void AFieldThatRefusesTheKeyboard_StopsNothing()
    {
        using var window = new TestWindow(() => new TextBox { Focusable = false });
        var field = AutomationElement.FromHandle(new nint(window.Handle)).FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
        Assert.Throws<InvalidOperationException>(field.SetFocus);
        Assert.False(LiveElementReader.GiveKeyboard(field));
    }

    /// <summary>VS Code tells about the page behind its own dialog. The question has to be about the button that whoever looks at the screen sees there.</summary>
    [Fact]
    public async Task APlaceWhereTheProgramTellsAboutAnotherControl_IsTheOneThatIsSeenThere()
    {
        using var window = new TestWindow(() => new Grid { Children = { new Button { Content = "Skicka" }, new TextBlock { Text = "Om det här tillägget", Background = System.Windows.Media.Brushes.White } } });
        var (executor, _, audit) = Hands();
        try
        {
            var asked = new List<string>();
            executor.ConfirmationHandler = (_, _, question, _) => { asked.Add(question.Text); return Task.FromResult(false); };
            var at = Windfall.Native.Win32.WindowEnumerator.GetWindowInfo(new nint(window.Handle), new WindfallConfig())!.Bounds;
            async Task<string> Click(string seen) => (await executor.ExecuteBatchAsync(new ActionBatchRequest([new ActionStep(ActionKind.ClickXy, TargetName: seen, X: at.CenterX, Y: at.CenterY)]), SafetyMode.TieredLive, new WindfallConfig())).Outcomes[0].Status;
            Assert.Equal("Om det här tillägget", LiveElementReader.FromPoint(at.CenterX, at.CenterY)?.Node.Name);
            Assert.Equal("Skicka", LiveElementReader.CalledAt(new nint(window.Handle), "skicka", at.CenterX, at.CenterY)?.Node.Name);
            Assert.Null(LiveElementReader.CalledAt(new nint(window.Handle), "Skicka", at.X + 2, at.Y + 2));
            Assert.Equal("confirmation_denied", await Click("Skicka"));
            Assert.Contains("Skicka", Assert.Single(asked), StringComparison.Ordinal);

            // The other way round: what is called that is harmless and lies behind, and the user is asked about what would be pressed.
            using var pay = new TestWindow(() => new Grid { Children = { new Button { Content = "Inställningar" }, new Button { Content = "Betala nu" } } });
            at = Windfall.Native.Win32.WindowEnumerator.GetWindowInfo(new nint(pay.Handle), new WindfallConfig())!.Bounds;
            Assert.Equal("Betala nu", LiveElementReader.FromPoint(at.CenterX, at.CenterY)?.Node.Name);
            asked.Clear();
            Assert.Equal("confirmation_denied", await Click("Inställningar"));
            Assert.Contains("Betala nu", Assert.Single(asked), StringComparison.Ordinal);
        }
        finally { File.Delete(audit); }
    }

    /// <summary>
    /// With its own stand-ins back, newer Windows answers "the desktop" to every question about a place. Then nobody knows what a click would press.
    /// </summary>
    [Fact]
    public void WhatLiesAtAPlace_IsTheControlThatIsSeenThere_InOldProgramsAndNew()
    {
        void IsThere(System.Windows.Automation.AutomationElement control, string name)
        {
            var at = control.Current.BoundingRectangle;
            var (x, y) = ((int)(at.X + Math.Min(at.Width / 2, 20)), (int)(at.Y + Math.Min(at.Height / 2, 10)));
            var seen = LiveElementReader.FromPoint(x, y);
            Assert.Equal(name, seen?.Node.Name);
            Assert.True(LiveElementReader.IsAt(control, x, y), $"'{seen?.Node.Name}' is not taken for the one that was asked about.");
            Assert.Null(LiveElementReader.InTheWayOf(control, x, y));
            Assert.Null(LiveElementReader.SeenInsteadOf(control, x, y));
        }

        using (var tree = new OldTree("Visa dolda filer", ("Button", 0x50000000)))
        {
            var registry = new ElementRegistry();
            var line = new UiTreeInspector(registry).InspectWindow(tree.Handle, new WindfallConfig()).Elements.Single(e => e.ControlType == "TreeItem");
            IsThere(registry.GetHandle(line.Id)!, "Visa dolda filer");
            IsThere(System.Windows.Automation.AutomationElement.FromHandle(tree.Field), "");
        }

        using var window = new TestWindow(() => new Button { Content = "Skicka" });
        var all = System.Windows.Automation.AutomationElement.FromHandle(new nint(window.Handle)).FindAll(System.Windows.Automation.TreeScope.Descendants,
            new System.Windows.Automation.PropertyCondition(System.Windows.Automation.AutomationElement.ControlTypeProperty, System.Windows.Automation.ControlType.Button)).Cast<System.Windows.Automation.AutomationElement>().ToList();
        Assert.True(all.Count >= 2, "The buttons in the title row are told as well.");
        IsThere(all.Single(button => button.Current.Name == "Skicka"), "Skicka");
        // The library's places for the title row are only right in a program that knows how the screen is scaled, as Windfall does and what runs the tests does not.
        if (StandIns.AreWindowsOwn) foreach (var button in all) IsThere(button, button.Current.Name);
    }

    [Fact]
    public void WhatIsLaidOverAField_IsNamedByWhatItIsAPartOf()
    {
        static FrameworkElement Named(FrameworkElement one, string name) { System.Windows.Automation.AutomationProperties.SetName(one, name); return one; }
        using var window = new TestWindow(() => new Grid
        {
            Children =
            {
                Named(new TextBox { Height = 60, VerticalAlignment = VerticalAlignment.Top }, "Namn"),
                Named(new TextBox { Height = 60, VerticalAlignment = VerticalAlignment.Bottom }, "Sök"),
                Named(new UserControl { Height = 200, VerticalAlignment = VerticalAlignment.Bottom, Content = new TextBlock { Text = "Vi använder kakor", FontSize = 40, TextWrapping = TextWrapping.Wrap, Background = System.Windows.Media.Brushes.White } }, "Innan du fortsätter")
            }
        });
        var root = System.Windows.Automation.AutomationElement.FromHandle(new nint(window.Handle));
        (System.Windows.Automation.AutomationElement Field, int X, int Y) Find(string name)
        {
            var field = root.FindFirst(System.Windows.Automation.TreeScope.Descendants, new System.Windows.Automation.PropertyCondition(System.Windows.Automation.AutomationElement.NameProperty, name));
            var at = field.Current.BoundingRectangle;
            return (field, (int)(at.X + (at.Width / 2)), (int)(at.Y + (at.Height / 2)));
        }

        var (covered, x, y) = Find("Sök");
        Assert.Equal("Innan du fortsätter", LiveElementReader.SeenInsteadOf(covered, x, y));
        var (free, freeX, freeY) = Find("Namn");
        Assert.Null(LiveElementReader.SeenInsteadOf(free, freeX, freeY));
        // What a control lies in is not over it.
        Assert.Null(LiveElementReader.SeenInsteadOf(free, freeX, freeY + 100));
    }

    private static string Row(string told, string name) => told.Split('\n').Single(r => r.Contains($"\"{name}\"", StringComparison.Ordinal)).TrimEnd();

    private static StackPanel Stack(params UIElement[] what)
    {
        var panel = new StackPanel();
        foreach (var one in what) panel.Children.Add(one);
        return panel;
    }

    private static ListBox Rows(int count, Func<int, string>? called = null)
    {
        var list = new ListBox();
        // One that makes its lines only as they come into view has nothing to tell about the others.
        VirtualizingPanel.SetIsVirtualizing(list, false);
        for (var i = 0; i < count; i++) list.Items.Add(new ListBoxItem { Content = called?.Invoke(i) ?? $"Rad {i}" });
        return list;
    }

    private static (InputExecutor Executor, UiTreeInspector Inspector, string Audit) Hands()
    {
        var registry = new ElementRegistry();
        var inspector = new UiTreeInspector(registry);
        var audit = Path.Combine(Path.GetTempPath(), $"windfall-set-{Guid.NewGuid():N}.jsonl");
        File.WriteAllText(audit, "");
        return (new InputExecutor(registry, inspector, new RiskPolicyEngine(), new GlobalInputGuard(), new AuditLogger(audit), new MacroStore()) { ConfirmationHandler = (_, _, _, _) => Task.FromResult(true) }, inspector, audit);
    }

    [Theory]
    [InlineData("Group", 0, -600, 1000, 600, true)]    // As high as the window, and scrolled past.
    [InlineData("Group", 0, 300, 0, 0, true)]          // Without a size of its own.
    [InlineData("Group", 0, -100, 1000, 40, false)]    // A line of text.
    [InlineData("Group", 0, 900, 1000, 600, false)]    // Further down.
    [InlineData("Group", 0, -600, 200, 600, false)]    // A narrow column.
    [InlineData("Document", 0, -600, 1000, 600, false)]
    public void WhichBoxesAreLookedInto_ThoughTheySayTheyAreOutOfSight(string kind, int x, int y, int width, int height, bool expected) =>
        Assert.Equal(expected, UiTreeInspector.CanHoldMoreThanItsSize(kind, new ScreenRect(x, y, width, height), new ScreenRect(0, 100, 1000, 600)));

    /// <summary>Many web pages lie whole in a box as high as the window. Scrolled a little, the box is gone and all that is in it is still there.</summary>
    [Fact]
    public void APageInABoxThatWasScrolledPast_IsStillRead()
    {
        using var window = new TestWindow(() => new Page());
        var read = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig(), looksFurther: true);
        var told = UiTreeFormatter.ToCompactText(read);

        // A heading is a text, and often the link is in it.
        Assert.Equal(["Officiell webbplats", "Länk i en etikett", "Länk i en rubrik"], read.Elements.Where(e => e.ControlType == "Hyperlink").Select(e => e.Name));
        // What comes further on is told first. That there is a field for a password further down is not told.
        Assert.Equal(["Längre ned", "Inne i ett gammalt kapitel"], read.OutOfSight!.Select(o => o.Name));
        Assert.DoesNotContain("[17]", told, StringComparison.Ordinal);
        // Where a link leads is not told, only what it is called.
        Assert.DoesNotContain("example.test", told, StringComparison.Ordinal);
    }

    /// <summary>A web page as a browser tells about it: a box that has been scrolled past, with a chapter that ended long ago and a link that is in view.</summary>
    private sealed class Page : Border
    {
        public Page() { Width = 300; Height = 400; Background = System.Windows.Media.Brushes.White; }

        protected override AutomationPeer OnCreateAutomationPeer() => new Part(this, AutomationControlType.Document, "Sidan", new Rect(0, 0, 300, 400), "RootWebArea",
            new Part(this, AutomationControlType.Group, "", new Rect(0, -2000, 300, 400), "",
                new Part(this, AutomationControlType.Group, "Gammalt kapitel", new Rect(0, -2000, 300, 900), "", new Part(this, AutomationControlType.Hyperlink, "Inne i ett gammalt kapitel", new Rect(0, -1900, 200, 20), "")),
                new Part(this, AutomationControlType.Group, "", new Rect(0, 20, 300, 700), "", [
                    new Part(this, AutomationControlType.Hyperlink, "Officiell webbplats", new Rect(10, 40, 200, 20), ""),
                    .. Enumerable.Range(0, 6).Select(i => new Part(this, AutomationControlType.Text, $"Ord {i}", new Rect(10, 60, 200, 10), "")),
                    // What it is called, or that it has nothing to say itself, shows that it is more than words.
                    new Part(this, AutomationControlType.Text, "", new Rect(10, 100, 200, 20), "", new Part(this, AutomationControlType.Hyperlink, "Länk i en etikett", new Rect(10, 100, 200, 20), "")),
                    new Part(this, AutomationControlType.Text, "Rubrik", new Rect(10, 80, 200, 20), "rubrik-1", new Part(this, AutomationControlType.Hyperlink, "Länk i en rubrik", new Rect(10, 80, 200, 20), "")),
                    new Part(this, AutomationControlType.Hyperlink, "[17]", new Rect(10, 640, 30, 20), ""),
                    new Part(this, AutomationControlType.Edit, "API key", new Rect(10, 660, 200, 20), ""),
                    new Part(this, AutomationControlType.Hyperlink, "Längre ned", new Rect(10, 680, 200, 20), "")])));

        private sealed class Part(Page page, AutomationControlType kind, string name, Rect at, string id, params AutomationPeer[] parts) : FrameworkElementAutomationPeer(page), IValueProvider, IScrollItemProvider
        {
            protected override AutomationControlType GetAutomationControlTypeCore() => kind;
            protected override string GetNameCore() => name;
            protected override string GetAutomationIdCore() => id;
            protected override List<AutomationPeer> GetChildrenCore() => [.. parts];
            protected override bool IsOffscreenCore() => at.Bottom <= 0 || at.Top >= 400;
            protected override bool IsControlElementCore() => true;
            protected override Rect GetBoundingRectangleCore() => new(page.PointToScreen(at.TopLeft), at.Size);
            public override object? GetPattern(PatternInterface pattern) => kind == AutomationControlType.Hyperlink && pattern is PatternInterface.Value or PatternInterface.ScrollItem ? this : null;
            public bool IsReadOnly => true;
            public string Value => "https://example.test/";
            public void SetValue(string value) { }
            public void ScrollIntoView() { }
        }
    }

    private sealed class SlowBox(int answerMs, ManualResetEventSlim? asked = null) : Button
    {
        protected override AutomationPeer OnCreateAutomationPeer() => new Slowly(this, answerMs, asked);

        private sealed class Slowly(Button of, int answerMs, ManualResetEventSlim? asked) : ButtonAutomationPeer(of)
        {
            protected override string GetNameCore()
            {
                asked?.Set();
                Thread.Sleep(answerMs);
                return base.GetNameCore();
            }
        }
    }

    private sealed class TestWindow : IDisposable
    {
        private Window _window = null!;
        private readonly Thread _thread;
        public long Handle { get; private set; }

        public TestWindow(Func<UIElement> content)
        {
            using var ready = new ManualResetEventSlim();
            _thread = new Thread(() =>
            {
                _window = new Window { Title = "Prov", Content = content(), Width = 320, Height = 560, Left = 30, Top = 30, ShowActivated = false, ShowInTaskbar = false };
                _window.Show();
                Handle = new WindowInteropHelper(_window).Handle.ToInt64();
                _window.Closed += (_, _) => Dispatcher.CurrentDispatcher.InvokeShutdown();
                Dispatcher.CurrentDispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle, ready.Set);
                Dispatcher.Run();
            }) { IsBackground = true };
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.Start();
            if (!ready.Wait(TimeSpan.FromSeconds(60))) throw new TimeoutException("The test window did not open.");
        }

        public T Read<T>(Func<UIElement, T> what) => _window.Dispatcher.Invoke(() => what((UIElement)_window.Content));

        public void Dispose()
        {
            _window.Dispatcher.Invoke(_window.Close);
            _thread.Join(TimeSpan.FromSeconds(5));
        }
    }

    /// <summary>A tree as Windows' own settings have it, with a box in front of every line.</summary>
    private sealed class OldTree : IDisposable
    {
        private readonly Thread _thread;
        private Dispatcher _loop = null!;
        public long Handle { get; private set; }
        public nint Field { get; private set; }

        /// <summary>What a slider has told the window it is in: where it was let go, and that it was.</summary>
        public System.Collections.Concurrent.ConcurrentQueue<string> Heard { get; } = [];
        private readonly Hear _hear;

        public OldTree(string line, (string Kind, uint Style)? field = null)
        {
            _hear = (window, message, w, l, _, _) =>
            {
                if (message is 0x0114 or 0x0115) Heard.Enqueue(string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{message:X4}:{((w & 0xFFFF) == 4 && w >> 32 == 0 ? (short)(w >> 16) : (int)(w & 0xFFFF))}"));
                // Another choice in the list that sent it.
                if (message == 0x0111 && w >> 16 == 1) Heard.Enqueue("0111:1");
                return DefSubclassProc(window, message, w, l);
            };
            using var ready = new ManualResetEventSlim();
            _thread = new Thread(() =>
            {
                _loop = Dispatcher.CurrentDispatcher;
                // The tree is only known to Windows once the library it is in has been loaded.
                LoadLibrary("comctl32.dll");
                var frame = CreateWindowEx(0, "Static", "Mappalternativ", 0x10CF0000, 40, 40, 300, 240, 0, 0, 0, 0);
                var tree = CreateWindowEx(0, "SysTreeView32", "", 0x50000100, 5, 5, 260, 160, frame, 0, 0, 0);
                var item = new Item { After = -0xFFFE, What = new ItemText { Mask = 1, Text = line, Max = line.Length } };
                SendMessage(tree, 0x1132, 0, ref item);
                if (field is { } also) Field = CreateWindowEx(0, also.Kind, "", also.Style, 5, 170, 200, also.Kind.StartsWith("ComboBox", StringComparison.Ordinal) ? 200 : 60, frame, 0, 0, 0);
                SetWindowSubclass(frame, _hear, 1, 0);
                Handle = frame;
                ready.Set();
                Dispatcher.Run();
                DestroyWindow(frame);
            }) { IsBackground = true };
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.Start();
            if (!ready.Wait(TimeSpan.FromSeconds(30)) || Handle == 0) throw new TimeoutException("The tree did not come.");
        }

        public void Dispose()
        {
            _loop.InvokeShutdown();
            _thread.Join(TimeSpan.FromSeconds(5));
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct ItemText { public uint Mask; public nint Id; public uint State, StateMask; [MarshalAs(UnmanagedType.LPWStr)] public string Text; public int Max, Image, SelectedImage, Children; public nint Data; }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct Item { public nint Parent, After; public ItemText What; }

        private delegate nint Hear(nint window, uint message, nint w, nint l, nuint id, nuint own);
        [DllImport("comctl32.dll")] private static extern bool SetWindowSubclass(nint window, Hear hear, nuint id, nuint own);
        [DllImport("comctl32.dll")] private static extern nint DefSubclassProc(nint window, uint message, nint w, nint l);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern nint LoadLibrary(string name);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint CreateWindowEx(int ex, string kind, string title, uint style, int x, int y, int w, int h, nint parent, nint menu, nint instance, nint param);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint SendMessage(nint window, uint message, nint w, ref Item item);
        [DllImport("user32.dll")] private static extern bool DestroyWindow(nint window);
    }
}
