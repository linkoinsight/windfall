using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// A program that is too busy to answer is no reason to ask the user anything. Under load Windfall asked about "OK" in a file's own Properties, and whether the new name of a folder went into
/// a password box. Here the dialog's program does not answer at all, and Windows is asked instead.
/// </summary>
[Collection("RealWindow")]
public sealed class SlowDialogTests
{
    private const uint Shown = 0x10000000, Child = 0x40000000, Password = 0x0020, Painted = 0x000D;

    [Fact]
    public void WhatADialogSays_IsReadWithoutAskingItsProgram()
    {
        using var properties = new Busy("secret.txt Properties", ("Static", 0, "Type of file:"), ("Static", 0, "Text Document (.txt)"), ("Static", 0, ""), ("Button", 3, "&Hidden"), ("Button", 0, "OK"));
        var said = OldControls.WordsIn(properties.Dialog);
        Assert.Equal("secret.txt Properties. Type of file:. Text Document (.txt)", said);
        Assert.False(Ok(said).RequiresConfirmation);

        using var question = new Busy("Delete File", ("Static", 0, "Are you sure you want to permanently delete this file?"), ("Button", 0, "OK"));
        Assert.True(Ok(OldControls.WordsIn(question.Dialog)).RequiresConfirmation);
    }

    [Fact]
    public void ADialogThatWaitsForOneOfItsOwn_DoesNotSayWhatThatOneAsks()
    {
        (string, uint, string)[] parts = [("Static", 0, "Choose a colour"), ("Button", 0, "OK")];
        using var alone = new Busy("Options", parts);
        Assert.NotNull(OldControls.WordsIn(alone.Dialog));
        // Windows turns the one behind off for as long as the other is open.
        using var behind = new Busy("Options", isOff: true, parts);
        Assert.Null(OldControls.WordsIn(behind.Dialog));
    }

    [Fact]
    public void TheFieldsOfADialog_AreKnownBeforeTheRestOfItIsRead()
    {
        var registry = new ElementRegistry();
        var inspector = new UiTreeInspector(registry);
        using var save = new Busy("Save As", isOff: false, isAnswering: true, ("Static", 0, "File name:"), ("Edit", 0, "Untitled"), ("Button", 0, "&Save"), ("Button", 0, "Cancel"));
        var fields = inspector.InspectFields(save.Dialog, new WindfallConfig());
        Assert.NotNull(fields);
        Assert.Contains(fields.Elements, e => e is { ControlType: "Button", Name: "Save" });
        Assert.Contains(fields.Elements, e => e.ControlType == "Edit");
        // It is not what the window looks like, so nobody is told that this is all there is in it.
        Assert.True(fields.Truncated);
        Assert.Null(registry.LatestSnapshot);
        // Read as a whole, each of them is there once.
        var whole = inspector.InspectWindow(save.Dialog, new WindfallConfig());
        Assert.Single(whole.Elements, e => e.Name == "Save");
        Assert.Single(whole.Elements, e => e.ControlType == "Edit");
    }

    [Fact]
    public void ADialogThatDoesNotAnswer_IsNotWaitedForWhenOnlyItsFieldsAreWanted()
    {
        var inspector = new UiTreeInspector(new ElementRegistry());
        using var busy = new Busy("Save As", ("Edit", 0, "Untitled"), ("Button", 0, "&Save"));
        var clock = System.Diagnostics.Stopwatch.StartNew();
        inspector.InspectFields(busy.Dialog, new WindfallConfig());
        Assert.InRange(clock.ElapsedMilliseconds, 0, 3000);
    }

    [Fact]
    public void AFolder_IsNotTakenForAProgramOfTheSameName()
    {
        var root = Directory.CreateTempSubdirectory("windfall-folder").FullName;
        try
        {
            var folder = Directory.CreateDirectory(Path.Combine(root, "Tools")).FullName;
            File.WriteAllText(folder + ".exe", "");
            Assert.Equal(folder + "\\", InputExecutor.AsFolder(folder));
            Assert.Equal(folder + "\\", InputExecutor.AsFolder(folder + "\\"));
            Assert.Equal(folder + ".exe", InputExecutor.AsFolder(folder + ".exe"));
            Assert.Equal("https://example.com/a", InputExecutor.AsFolder("https://example.com/a"));
        }
        finally { Directory.Delete(root, true); }
    }

    [Theory]
    [InlineData("Static", Painted, "")]
    [InlineData("Static", Painted, "label1")]
    [InlineData("SysPager", 0u, "")]
    public void WhereSomethingDrawsItsOwnWords_NobodyKnowsWhatIsAsked(string kind, uint style, string text)
    {
        using var dialog = new Busy("Setup", ("Static", 0, "Welcome to the program"), (kind, style, text), ("Button", 0, "OK"));
        Assert.Null(OldControls.WordsIn(dialog.Dialog));
    }

    [Theory]
    [InlineData("Edit", 0u, false)]
    [InlineData("Edit", Password, true)]
    [InlineData("Button", 0u, null)]
    public void TheFieldWithTheCursor_IsKnownFromWindows_AndSoIsWhetherItHidesWhatIsWritten(string kind, uint style, bool? isPassword)
    {
        using var dialog = new Busy("New name", ("Static", 0, "Name:"), (kind, style, ""));
        Assert.Equal(isPassword, OldControls.FieldInUse(dialog.Dialog, dialog.Thread)?.IsPassword);
        Assert.Null(OldControls.FieldInUse(dialog.Dialog + 1, dialog.Thread));
    }

    [Theory]
    [InlineData("Name:", 0u, false)]
    [InlineData("API key:", 0u, true)]
    [InlineData("", 0u, null)]
    [InlineData("label1", Painted, null)]
    public void AFieldWithTheCursor_IsKnownByTheWordsBeforeIt(string label, uint style, bool? isSecret)
    {
        using var dialog = new Busy("Options", ("Static", style, label), ("Edit", 0, ""));
        Assert.Equal(isSecret, OldControls.FieldInUse(dialog.Dialog, dialog.Thread) is { } field ? RiskPolicyEngine.IsPasswordTarget(field) : null);
    }

    private static RiskDecision Ok(string? said) => new RiskPolicyEngine().Evaluate(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 1),
        new UiElementNode(1, "Button", "OK", null, null, new ScreenRect(10, 10, 80, 30), true, true, false, false, 1, null, UiaCapabilities.Invoke),
        new WindowInfo(1, "Properties", "explorer", 1, new ScreenRect(0, 0, 400, 300), true, false, false, false), SafetyMode.TieredLive, new WindfallConfig(), new ActionContext(NearbyText: said, NearbyUnknown: said is null));

    /// <summary>A dialog of the older kind whose program does something else and never looks at its messages.</summary>
    private sealed class Busy : IDisposable
    {
        private readonly ManualResetEventSlim _done = new();
        private readonly Thread _thread;
        public nint Dialog { get; private set; }
        public uint Thread { get; private set; }

        private Dispatcher? _answers;

        public Busy(string title, params (string Kind, uint Style, string Text)[] parts) : this(title, false, false, parts) { }

        public Busy(string title, bool isOff, (string Kind, uint Style, string Text)[] parts) : this(title, isOff, false, parts) { }

        public Busy(string title, bool isOff, bool isAnswering, params (string Kind, uint Style, string Text)[] parts)
        {
            using var ready = new ManualResetEventSlim();
            _thread = new Thread(() =>
            {
                LoadLibrary("comctl32.dll");
                Thread = GetCurrentThreadId();
                Dialog = CreateWindowEx(0, "#32770", title, 0x00C80000 | Shown | (isOff ? 0x08000000u : 0), 40, 40, 300, 240, 0, 0, 0, 0);
                nint first = 0;
                foreach (var (kind, style, text) in parts)
                {
                    var part = CreateWindowEx(0, kind, text, Child | Shown | style, 5, 5, 200, 30, Dialog, 0, 0, 0);
                    if (part == 0) return;
                    if (first == 0 && kind != "Static") first = part;
                }
                SetFocus(first);
                if (isAnswering) _answers = Dispatcher.CurrentDispatcher;
                ready.Set();
                if (isAnswering) Dispatcher.Run();
                else _done.Wait();
                DestroyWindow(Dialog);
            }) { IsBackground = true };
            _thread.Start();
            if (!ready.Wait(TimeSpan.FromSeconds(30)) || Dialog == 0) throw new TimeoutException("The dialog did not come.");
        }

        public void Dispose()
        {
            _done.Set();
            _answers?.InvokeShutdown();
            _thread.Join(TimeSpan.FromSeconds(5));
        }

        [DllImport("kernel32.dll")] private static extern uint GetCurrentThreadId();
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern nint LoadLibrary(string name);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint CreateWindowEx(int ex, string kind, string title, uint style, int x, int y, int w, int h, nint parent, nint menu, nint instance, nint param);
        [DllImport("user32.dll")] private static extern nint SetFocus(nint window);
        [DllImport("user32.dll")] private static extern bool DestroyWindow(nint window);
    }
}
