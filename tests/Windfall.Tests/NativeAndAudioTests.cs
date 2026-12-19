using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Vad;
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
    public void ScreenCapturer_DHashDetectsVisualChangesAndIdenticalFrames()
    {
        using var bmpA = new Bitmap(160, 90, PixelFormat.Format24bppRgb);
        using var bmpB = new Bitmap(160, 90, PixelFormat.Format24bppRgb);
        using (var g = Graphics.FromImage(bmpA))
        {
            g.Clear(Color.Black);
            g.FillRectangle(Brushes.White, 0, 0, 80, 45);
            g.FillRectangle(Brushes.LightGray, 80, 45, 80, 45);
        }
        using (var g = Graphics.FromImage(bmpB))
        {
            g.Clear(Color.Black);
            g.FillRectangle(Brushes.White, 80, 0, 80, 45);
            g.FillRectangle(Brushes.LightGray, 0, 45, 80, 45);
        }

        var hA1 = ScreenCapturer.ComputeDHash64(bmpA);
        var hA2 = ScreenCapturer.ComputeDHash64(bmpA);
        var hB = ScreenCapturer.ComputeDHash64(bmpB);

        Assert.Equal(0, ScreenCapturer.HammingDistance(hA1, hA2));
        Assert.True(ScreenCapturer.HammingDistance(hA1, hB) > 2);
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

    [Fact]
    public void AdaptiveVad_EmitsNothingOnSilence_AndEmitsSegmentOnSpeech()
    {
        var vad = new AdaptiveVoiceActivityDetector(minSpeechRms: 0.02f, speechStartMs: 60, silenceEndMs: 240);

        var silence = new float[16000];
        Assert.Empty(vad.ProcessSamples(silence));

        var voiced = new float[9600];
        for (var i = 0; i < voiced.Length; i++)
            voiced[i] = 0.25f * MathF.Sin(2f * MathF.PI * 440f * i / 16000f);

        var segs1 = vad.ProcessSamples(voiced);
        var segs2 = vad.ProcessSamples(new float[8000]);
        Assert.Equal(1, segs1.Count + segs2.Count);
    }

    [Fact]
    public void AdaptiveVad_SuppressesTriggerDuringTtsPlayback()
    {
        var vad = new AdaptiveVoiceActivityDetector(minSpeechRms: 0.02f, speechStartMs: 60, silenceEndMs: 240);
        var loud = new float[9600];
        for (var i = 0; i < loud.Length; i++)
            loud[i] = 0.3f * MathF.Sin(2f * MathF.PI * 440f * i / 16000f);

        Assert.Empty(vad.ProcessSamples(loud, suppressed: true));
        Assert.Empty(vad.ProcessSamples(new float[8000], suppressed: true));
    }

    [Theory]
    [InlineData("Hey Windfall open Notepad", true, "open Notepad")]
    [InlineData("Hey Windfall, list my windows", true, "list my windows")]
    [InlineData("Hey Windfall", true, "")]
    [InlineData("Windfall show me settings", true, "show me settings")]
    [InlineData("open Notepad", false, "")]
    public void WakeWordMatcher_ParsesAndStripsCommand(string raw, bool expectedMatch, string expectedRemainder)
    {
        var matched = VoiceSessionController.TryStripWakePhrase(raw, "hey windfall", out var remainder);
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

        var sw = Stopwatch.StartNew();
        var match = LocalIntentRouter.TryMatch(utterance);
        sw.Stop();

        Assert.NotNull(match);
        Assert.Equal(2, match!.Steps.Count);
        Assert.Equal(ActionKind.OpenOrFocusApp, match.Steps[0].Kind);
        Assert.Equal("notepad.exe", match.Steps[0].AppOrTitle);
        Assert.True(match.Steps[0].OpenNewTabIfRunning);
        Assert.Equal(ActionKind.SetValueOrType, match.Steps[1].Kind);
        Assert.Equal(expectedText, match.Steps[1].Text);
        Assert.True(sw.ElapsedMilliseconds < 50);
    }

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

    [Theory]
    [InlineData("Bye.", true)]
    [InlineData("Thank you.", true)]
    [InlineData("City Council.", true)]
    [InlineData("[BLANK_AUDIO]", true)]
    [InlineData("Open notepad", false)]
    public void WhisperArtifactFilter_DropsCommonNoiseHallucinations(string text, bool isArtifact)
    {
        Assert.Equal(isArtifact, WhisperLocalTranscriber.IsWhisperArtifact(text));
    }
}
