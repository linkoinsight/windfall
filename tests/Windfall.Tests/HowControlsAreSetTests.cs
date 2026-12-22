using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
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
using Xunit;

namespace Windfall.Tests;

/// <summary>What an assistant can know and do without a picture: how a control is set, what is further down in a list, and where a slider stands.</summary>
[Collection("RealWindow")]
public sealed class HowControlsAreSetTests
{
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

    [Theory]
    [InlineData("150", 150, true)]
    [InlineData(" 12,5 % ", 12.5, true)]
    [InlineData("300", 40, null)]
    [InlineData("högre", 40, null)]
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

    [Fact]
    public async Task WhatIsFurtherDown_IsNamed_AndScrolledToByItsName()
    {
        using var window = new TestWindow(() => Rows(80));
        var (executor, inspector, audit) = Hands();
        try
        {
            var tree = inspector.InspectWindow(window.Handle, new WindfallConfig());
            Assert.DoesNotContain(tree.Elements, e => e.Name == "Rad 60");
            Assert.Contains("out of sight", UiTreeFormatter.ToCompactText(tree), StringComparison.Ordinal);
            Assert.InRange(tree.OutOfSightCount, 40, 80);
            Assert.All(tree.OutOfSight!, o => Assert.Equal("ListItem", o.ControlType));

            var step = new ActionStep(ActionKind.ClickSemantic, TargetName: "Rad 60", WindowHandle: window.Handle);
            // To look at what would be done moves nothing.
            var dry = await executor.ExecuteBatchAsync(new ActionBatchRequest([step]), SafetyMode.DryRun, new WindfallConfig());
            Assert.Equal("element_not_found", dry.Outcomes[0].Status);
            Assert.Equal(0, window.Read(c => ((ListBox)c).SelectedIndex + 1));

            var result = await executor.ExecuteBatchAsync(new ActionBatchRequest([step]), SafetyMode.TieredLive, new WindfallConfig());
            Assert.True(result.Succeeded, result.Summary);
            Assert.Equal(60, window.Read(c => ((ListBox)c).SelectedIndex));
            Assert.Contains(inspector.InspectWindow(window.Handle, new WindfallConfig()).Elements, e => e.Name == "Rad 60");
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
    public async Task WhoeverNeedsAllOfIt_GetsItsTime_AlsoWhenSomethingWasReadingInTheBackground()
    {
        using var window = new TestWindow(() => Stack([.. Enumerable.Range(0, 6).Select(i => new SlowBox(100) { Content = $"Trög {i}", Height = 8 })]));
        // A program that has been slow twice gets less than half a second in the background, and this one needs about two.
        var config = new WindfallConfig();
        for (var i = 0; i < 3; i++) new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, config, inBackground: true);
        var behind = Task.Run(() => new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, config, inBackground: true));
        await Task.Delay(100);
        var asked = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, config);
        Assert.False(asked.RanOutOfTime);
        Assert.Equal(6, asked.Elements.Count(e => e.Name.StartsWith("Trög", StringComparison.Ordinal)));
        await behind;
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
        var drag = Place(new ActionStep(ActionKind.Drag, X: 0, Y: 0, ToX: 400, ToY: 300, InPicture: true), picture.Of).Steps[0];
        Assert.Equal((200, 100, 1000, 700), (drag.X, drag.Y, drag.ToX, drag.ToY));
        Assert.Equal(new ScreenPoint(220, 120), Place(new ActionStep(ActionKind.DrawPath, Points: [new(10, 10), new(20, 20)], InPicture: true), picture.Of).Steps[0].Points![0]);
        // What is given as a place on the screen stays what it is.
        Assert.Equal(50, Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20), picture.Of).Steps[0].X);

        Assert.Contains("outside the latest picture", Place(new ActionStep(ActionKind.ClickXy, X: 500, Y: 20, InPicture: true), picture.Of).Problem, StringComparison.Ordinal);
        Assert.Contains("moved", Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true), picture.Of with { X = 210 }).Problem, StringComparison.Ordinal);
        Assert.Contains("moved", Place(new ActionStep(ActionKind.ClickXy, X: 50, Y: 20, InPicture: true), null).Problem, StringComparison.Ordinal);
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
        var read = new UiTreeInspector(new ElementRegistry()).InspectWindow(window.Handle, new WindfallConfig());
        var told = UiTreeFormatter.ToCompactText(read);

        Assert.Equal("Officiell webbplats", Assert.Single(read.Elements, e => e.ControlType == "Hyperlink").Name);
        // What comes further on is told first.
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
                new Part(this, AutomationControlType.Group, "", new Rect(0, 20, 300, 700), "",
                    new Part(this, AutomationControlType.Hyperlink, "Officiell webbplats", new Rect(10, 40, 200, 20), ""),
                    new Part(this, AutomationControlType.Hyperlink, "[17]", new Rect(10, 640, 30, 20), ""),
                    new Part(this, AutomationControlType.Hyperlink, "Längre ned", new Rect(10, 680, 200, 20), ""))));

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

    private sealed class SlowBox(int answerMs) : Button
    {
        protected override AutomationPeer OnCreateAutomationPeer() => new Slowly(this, answerMs);

        private sealed class Slowly(Button of, int answerMs) : ButtonAutomationPeer(of)
        {
            protected override string GetNameCore()
            {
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

        public OldTree(string line)
        {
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

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern nint LoadLibrary(string name);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint CreateWindowEx(int ex, string kind, string title, uint style, int x, int y, int w, int h, nint parent, nint menu, nint instance, nint param);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint SendMessage(nint window, uint message, nint w, ref Item item);
        [DllImport("user32.dll")] private static extern bool DestroyWindow(nint window);
    }
}
