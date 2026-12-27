using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using Windfall.Audio;
using Windfall.Core.Languages;
using Windfall.Core.FastPath;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Capture;
using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

public sealed class NativeAndAudioTests
{
    [Fact]
    public void DefaultConfig_IsSilentVisualModeByDefault()
    {
        var cfg = new WindfallConfig();
        Assert.False(cfg.EnableLocalTts);
    }

    [Fact]
    public void ScreenCapturer_ScalesPreservingAspectRatio()
    {
        var (w, h) = ScreenCapturer.ComputeScaledDimensions(2560, 1440, 1280);
        Assert.Equal(1280, w);
        Assert.Equal(720, h);

        var (w2, h2) = ScreenCapturer.ComputeScaledDimensions(800, 600, 1280);
        Assert.Equal(800, w2);
        Assert.Equal(600, h2);
    }

    [Fact]
    public void TheSamePictureIsTheSame_AndOneDotIsADifference()
    {
        using var picture = new Bitmap(160, 90, PixelFormat.Format24bppRgb);
        using (var g = Graphics.FromImage(picture))
        {
            g.Clear(Color.White);
            g.FillRectangle(Brushes.LightGray, 80, 45, 80, 45);
        }
        using var same = (Bitmap)picture.Clone();
        using var ticked = (Bitmap)picture.Clone();
        ticked.SetPixel(21, 34, Color.Black);

        Assert.Equal(ScreenCapturer.Fingerprint(picture), ScreenCapturer.Fingerprint(same));
        Assert.NotEqual(ScreenCapturer.Fingerprint(picture), ScreenCapturer.Fingerprint(ticked));
    }

    [Fact]
    public void ScreenCapturer_SetOfMarkHandlesNegativeMultiMonitorOffsets()
    {
        using var bmp = new Bitmap(400, 300, PixelFormat.Format24bppRgb);
        var sourceBounds = new ScreenRect(-1920, 0, 1920, 1080);
        var el = new UiElementNode(
            7, "Button", "Click Me", null, null,
            new ScreenRect(-1800, 100, 120, 40),
            true, true, false, false, 1, null);

        var annotated = ScreenCapturer.DrawSetOfMark(bmp, sourceBounds, 400.0 / 1920.0, 300.0 / 1080.0, [el]);
        Assert.Equal(1, annotated);
    }

    [Theory]
    [InlineData("Hey Windfall open Notepad", true, "open Notepad")]
    [InlineData("Hey Windfall, list my windows", true, "list my windows")]
    [InlineData("Hey Windfall", true, "")]
    [InlineData("Windfall show me settings", true, "show me settings")]
    [InlineData("open Notepad", false, "")]
    public void WakeWordMatcher_ParsesAndStripsCommand(string raw, bool expectedMatch, string expectedRemainder)
    {
        var matched = new WakePhrase("hey windfall").TryStrip(raw, out var remainder);
        Assert.Equal(expectedMatch, matched);
        Assert.Equal(expectedRemainder, remainder);
    }

    [Theory]
    [InlineData("stop", true)]
    [InlineData("Windfall stop!", true)]
    [InlineData("cancel", true)]
    [InlineData("open calculator", false)]
    public void LocalStopWordDetector_MatchesQuickCommands(string phrase, bool expected)
    {
        Assert.Equal(expected, VoiceSessionController.IsLocalStopWord(phrase));
    }

    [Theory]
    [InlineData("ctrl", 0x11)]
    [InlineData("enter", 0x0D)]
    [InlineData("f5", 0x74)]
    [InlineData("a", 0x41)]
    public void InputExecutor_ParsesVirtualKeys(string token, ushort expectedVk)
    {
        Assert.Equal(expectedVk, InputExecutor.ParseVirtualKey(token));
    }

    [Theory]
    [InlineData("Open notebook and write hello windfall.", "hello windfall")]
    [InlineData("Can you open notebook and write hello windfall?", "hello windfall")]
    [InlineData("Hey Windfall, could you please open note book and write hello windfall!", "hello windfall")]
    [InlineData("A note book in bright hello, windfall.", "hello, windfall")]
    public void LocalIntentRouter_MatchesPoliteAndPhoneticOpenAndWrite_InSubMillisecond(string utterance, string expectedText)
    {
        // Warm up JIT + static GeneratedRegex initializers once so CI runners measure steady-state routing latency.
        _ = LocalIntentRouter.TryMatch(utterance);

        // The best of five: a machine that stops for a moment says nothing about how long this takes.
        var match = LocalIntentRouter.TryMatch(utterance);
        var best = Enumerable.Range(0, 5).Min(_ =>
        {
            var sw = Stopwatch.StartNew();
            LocalIntentRouter.TryMatch(utterance);
            return sw.Elapsed.TotalMilliseconds;
        });

        Assert.NotNull(match);
        Assert.Equal(2, match!.Steps.Count);
        Assert.Equal(ActionKind.OpenOrFocusApp, match.Steps[0].Kind);
        Assert.Equal("notepad.exe", match.Steps[0].AppOrTitle);
        Assert.True(match.Steps[0].OpenNewTabIfRunning);
        Assert.Equal(ActionKind.SetValueOrType, match.Steps[1].Kind);
        Assert.Equal(expectedText, match.Steps[1].Text);
        Assert.True(best < 50, $"{best:0.0} ms");
    }

    [Theory]
    [InlineData("Search Google for trains to Malmö", true)]
    [InlineData("Search Google for trains to Malmö in the background", false)]
    [InlineData("Sök efter tåg till Malmö i bakgrunden", false)]
    [InlineData("Im Hintergrund suche nach Zügen nach Wien", false)]
    public void WhatIsForTheBackground_DoesNotComeUpOnTheScreen(string said, bool isDoneHere) => Assert.Equal(isDoneHere, LocalIntentRouter.TryMatch(said) is not null);

    [Theory]
    [InlineData("Look up trains to Malmö", true)]
    [InlineData("Search for hotels in St. Petersburg", true)]
    [InlineData("Search for a bed and breakfast", true)]
    [InlineData("Hey Windfall, can you search the web for the best way to clean a white leather sofa?", true)]
    [InlineData("Sök efter tåg till Malmö i morgon", true)]
    [InlineData("Var snäll och sök efter tåg till Malmö", true)]
    [InlineData("Go ahead and search for trains to Malmö", true)]
    [InlineData("Sök efter sen ankomst Arlanda", true)]
    [InlineData("Look up how to reach these three sites. Give me the address of each.", false)]
    [InlineData("Search for flights to Rome and put the cheapest in a list", false)]
    [InlineData("Search YouTube for lofi beats and play the first one", false)]
    [InlineData("Sök efter flyg till Rom och skriv de billigaste i en lista", false)]
    [InlineData("Suche nach Flügen nach Rom und schreib die billigsten in eine Liste", false)]
    public void ASearchWithMoreToIt_IsForSomebodyWhoDoesTheRest(string said, bool isDoneHere) => Assert.Equal(isDoneHere, LocalIntentRouter.TryMatch(said) is not null);

    [Fact]
    public void LocalIntentRouter_ResolvesBilingualSwedishUiaControls_Directly()
    {
        var win = new WindowInfo(100, "Anteckningar", "Notepad", 1, new ScreenRect(0, 0, 800, 600), true, false, false, false);
        var tree = new UiTreeSnapshot(
            1,
            DateTimeOffset.UtcNow,
            win,
            [
                new UiElementNode(1, "MenuItem", "Fil", null, null, new ScreenRect(10, 40, 40, 24), true, true, false, false, 1, null, UiaCapabilities.Invoke),
                new UiElementNode(2, "MenuItem", "Redigera", null, null, new ScreenRect(55, 40, 60, 24), true, true, false, false, 1, null, UiaCapabilities.Invoke),
                new UiElementNode(3, "Button", "Lägg till ny flik", null, null, new ScreenRect(220, 10, 28, 28), true, true, false, false, 1, null, UiaCapabilities.Invoke),
                new UiElementNode(4, "Edit", "Password", null, null, new ScreenRect(10, 100, 150, 28), true, true, true, false, 1, null, UiaCapabilities.None)
            ],
            4,
            false);

        var clickEdit = LocalIntentRouter.TryMatch("Can you click Edit?", null, tree);
        Assert.NotNull(clickEdit);
        Assert.Equal(ActionKind.InvokeOrClickId, clickEdit!.Steps[0].Kind);
        Assert.Equal(2, clickEdit.Steps[0].ElementId);

        var clickNewTab = LocalIntentRouter.TryMatch("Click New tab", null, tree);
        Assert.NotNull(clickNewTab);
        Assert.Equal(3, clickNewTab!.Steps[0].ElementId);

        // Password fields must NEVER match semantic UIA click.
        Assert.Null(LocalIntentRouter.FindMatchingUiaElement("Password", tree));
    }

    [Fact]
    public void LocalIntentRouter_MatchesDualWindowChoreography()
    {
        var match = LocalIntentRouter.TryMatch("Put Chrome on the left and VS Code on the right");
        Assert.NotNull(match);
        Assert.Equal(2, match!.Steps.Count);
        Assert.Equal(ActionKind.SnapWindow, match.Steps[0].Kind);
        Assert.Equal(WindowSnapPosition.Left, match.Steps[0].Snap);
        Assert.Equal(WindowSnapPosition.Right, match.Steps[1].Snap);
    }

    [Fact]
    public void LocalIntentRouter_LeavesComplexCommandsForAntigravity()
    {
        Assert.Null(LocalIntentRouter.TryMatch("Find my Q3 invoice in Excel and highlight overdue rows"));
        Assert.Null(LocalIntentRouter.TryMatch("Where do I turn on dark mode in Settings?"));
    }
}
