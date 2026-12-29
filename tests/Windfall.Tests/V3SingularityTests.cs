using System.IO;
using Windfall.Audio;
using Windfall.Core.Languages;
using Windfall.Core.FastPath;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

public sealed class V3SingularityTests
{
    [Fact]
    public void WindfallConfig_EnablesWakeWordOutOfTheBox()
    {
        var cfg = new WindfallConfig();
        Assert.True(cfg.EnableWakeWord);
        Assert.Equal("hey windfall", cfg.WakePhrase);
        Assert.False(cfg.EnableLocalTts);
    }

    [Theory]
    [InlineData("Hey Windfall", true, "")]
    [InlineData("Hey, Windfall! Open YouTube", true, "Open YouTube")]
    [InlineData("Hey-Windfall, go to example.com", true, "go to example.com")]
    [InlineData("Hey Winfall open Chrome", true, "open Chrome")]
    [InlineData("Hey wind fall, what do you see?", true, "what do you see?")]
    [InlineData("Hey win fall click Edit", true, "click Edit")]
    [InlineData("Hey windfull snap left", true, "snap left")]
    [InlineData("Um, hey Windfall, open Notepad", true, "open Notepad")]
    [InlineData("Wake up Windfall, new tab", true, "new tab")]
    [InlineData("Windfall, scroll down", true, "scroll down")]
    [InlineData("The company had a huge windfall yesterday", false, "")]
    public void WakePhraseMatcher_HandlesPhoneticVariantsFillersAndRejectsMidSentence(
        string transcript,
        bool expectedMatch,
        string expectedRemainder)
    {
        var matched = new WakePhrase("hey windfall").TryStrip(transcript, out var remainder);
        Assert.Equal(expectedMatch, matched);
        Assert.Equal(expectedRemainder, remainder);
    }

    [Fact]
    public void SpatialWriteInstruction_RoutesToAiInsteadOfLiteralTyping()
    {
        Assert.Null(LocalIntentRouter.TryMatch("Can you write in this window that it feels decent?"));

        var directType = LocalIntentRouter.TryMatch("Type hello world");
        Assert.NotNull(directType);
        Assert.Equal(ActionKind.SetValueOrType, directType!.Steps[0].Kind);
        Assert.Equal("hello world", directType.Steps[0].EffectiveText);
    }

    [Theory]
    [InlineData("Can you open my Chrome and go to example.com?", "chrome.exe", "https://example.com")]
    [InlineData("Can you open a new tab and open YouTube?", null, "https://www.youtube.com")]
    [InlineData("Go to youtube dot com", null, "https://youtube.com")]
    [InlineData("Search YouTube for skydive", null, "https://www.youtube.com/results?search_query=skydive")]
    public void LocalIntentRouter_ResolvesBrowserUrlsAndSearches_InZeroTokens(
        string utterance,
        string? expectedBrowser,
        string expectedUrl)
    {
        var match = LocalIntentRouter.TryMatch(utterance);
        Assert.NotNull(match);
        Assert.Single(match!.Steps);
        Assert.Equal(ActionKind.OpenUrl, match.Steps[0].Kind);
        Assert.Equal(expectedBrowser, match.Steps[0].AppOrTitle);
        Assert.Equal(expectedUrl, match.Steps[0].EffectiveText);
    }

    [Fact]
    public void SyntacticThoughtHold_ScalesDurationByCliffhangerSeverity()
    {
        Assert.Equal(1350, VoiceSessionController.GetContinuationHoldMs("Can you work continuously without me giving a"));
        Assert.Equal(750, VoiceSessionController.GetContinuationHoldMs("Open Chrome and"));
        Assert.Equal(0, VoiceSessionController.GetContinuationHoldMs("Open YouTube"));
        Assert.Equal(0, VoiceSessionController.PauseAfter("Open the calendar and add lunch with Anna tomorrow.", TimeSpan.FromSeconds(5)));
        Assert.InRange(VoiceSessionController.PauseAfter("Can you make a film about us, with a voice.", TimeSpan.FromSeconds(12)), 800, 1200);
        Assert.Equal(2000, VoiceSessionController.PauseAfter("Can you make a film about us, with a voice.", TimeSpan.FromMinutes(1)));
    }

    [Theory]
    [InlineData("Nope.", 700)]
    [InlineData("No.", 700)]
    [InlineData("Nej.", 700)]
    [InlineData("Yes.", 0)]
    [InlineData("Back to gold.", 0)]
    [InlineData("No, the other one.", 0)]
    [InlineData("No. Yes, do it.", 0)]
    [InlineData("No thanks.", 0)]
    [InlineData("No, no, no!", 0)]
    [InlineData("Nej tack, det är bra.", 0)]
    public void A_no_by_itself_waits_a_moment_for_what_they_want_instead(string said, int ms)
    {
        Assert.Equal(ms, VoiceSessionController.PauseAfter(said, TimeSpan.FromSeconds(0.4)));
        Assert.Equal(0, VoiceSessionController.PauseAfter(said, TimeSpan.FromSeconds(0.4), asked: true));
    }

    [Fact]
    public void PruneOccludedBackgroundWebAreas_RemovesHiddenOAuthWebviewAndRenumbersCleanly()
    {
        var fullBounds = new ScreenRect(0, 0, 1920, 1128);
        var win = new WindowInfo(132670, "Building Windows YouTube ...", "Antigravity", 42, fullBounds, true, false, false, false);
        var raw = new List<UiElementNode>
        {
            new(1, "Document", "Logga in på ditt konto", "RootWebArea", "https://login.microsoftonline.com", fullBounds, true, true, false, false, 2, null),
            new(2, "Button", "Använd ett annat konto", "otherTile", null, new ScreenRect(600, 500, 660, 109), true, true, false, false, 3, 1, UiaCapabilities.Invoke),
            new(3, "Document", "Building Windows YouTube Concept Alternative - freefall - Antigravity", "RootWebArea", "http://127.0.0.1:54787", fullBounds, true, true, false, false, 2, null),
            new(4, "ComboBox", "Message input", null, "", new ScreenRect(580, 975, 1138, 61), true, true, false, false, 16, 3, UiaCapabilities.Value),
            new(5, "Button", "Minimize", null, null, new ScreenRect(1797, 37, 42, 43), true, true, false, false, 2, null, UiaCapabilities.Invoke)
        };

        var (cleaned, _) = Windfall.Native.Uia.UiTreeInspector.PruneOccludedBackgroundWebAreas(win, raw);
        Assert.Equal(3, cleaned.Count);
        Assert.Equal(1, cleaned[0].Id);
        Assert.Contains("Building Windows YouTube", cleaned[0].Name);
        Assert.Equal(2, cleaned[1].Id);
        Assert.Equal(1, cleaned[1].ParentId);
        Assert.Equal("Message input", cleaned[1].Name);
        Assert.Equal(3, cleaned[2].Id);
        Assert.Equal("Minimize", cleaned[2].Name);
    }

    [Fact]
    public void AQuestionAboutCookies_LaidOverAWholePage_IsToldTogetherWithThePage()
    {
        // On BBC News and many other sites it is a page of its own inside the page. None of its buttons were told, only what lay under it (26 December 2026).
        var page = new ScreenRect(0, 100, 1540, 1000);
        var win = new WindowInfo(1, "BBC News - Breaking news - Microsoft Edge", "msedge", 42, new ScreenRect(0, 0, 1557, 1100), true, false, false, false);
        var raw = new List<UiElementNode>
        {
            new(1, "Document", "BBC News - Breaking news", "RootWebArea", "https://www.bbc.com/news", page, true, true, false, false, 2, null),
            new(2, "Hyperlink", "Sport", null, null, new ScreenRect(300, 270, 80, 50), true, true, false, false, 4, 1, UiaCapabilities.Invoke),
            new(3, "Pane", "", null, null, page, true, true, false, false, 4, 1),
            new(4, "Document", "SP Consent Message", "RootWebArea", null, page, true, true, false, false, 5, 3),
            new(5, "Button", "I agree", null, null, new ScreenRect(780, 900, 340, 65), true, true, false, false, 8, 4, UiaCapabilities.Invoke)
        };

        Assert.Equal(["BBC News - Breaking news", "Sport", "", "SP Consent Message", "I agree"], Windfall.Native.Uia.UiTreeInspector.PruneOccludedBackgroundWebAreas(win, raw).Elements.Select(e => e.Name));

        // One that lies behind goes with all that is in it.
        raw.Add(new(6, "Document", "Sign in", "RootWebArea", null, page, true, true, false, false, 2, null));
        raw.Add(new(7, "Document", "A frame in it", "RootWebArea", null, page, true, true, false, false, 3, 6));
        Assert.Equal(["BBC News - Breaking news", "Sport", "", "SP Consent Message", "I agree"], Windfall.Native.Uia.UiTreeInspector.PruneOccludedBackgroundWebAreas(win, raw).Elements.Select(e => e.Name));
    }

    [Fact]
    public void CompoundDictationAndClipboardReflexes_ResolveInZeroTokens()
    {
        var typeAndEnter = LocalIntentRouter.TryMatch("Can you write testing and press Enter?");
        Assert.NotNull(typeAndEnter);
        Assert.Equal(2, typeAndEnter!.Steps.Count);
        Assert.Equal(ActionKind.SetValueOrType, typeAndEnter.Steps[0].Kind);
        Assert.Equal("testing", typeAndEnter.Steps[0].EffectiveText);
        Assert.Equal(ActionKind.KeyCombo, typeAndEnter.Steps[1].Kind);
        Assert.Equal("Enter", typeAndEnter.Steps[1].Keys);

        var clearAll = LocalIntentRouter.TryMatch("Select all and delete");
        Assert.NotNull(clearAll);
        Assert.Equal(2, clearAll!.Steps.Count);
        Assert.Equal("Ctrl+A", clearAll.Steps[0].Keys);
        Assert.Equal("Backspace", clearAll.Steps[1].Keys);
    }

    [Theory]
    [InlineData("Yeah, but what I was asking was if", true)]
    [InlineData("Okay, can you open a new", true)]
    [InlineData("What if I...", true)]
    [InlineData("Open YouTube", false)]
    [InlineData("Can you tell me what model you are?", false)]
    public void SemanticThoughtHold_HoldsIncompleteClauses_FiresCompleteOnes(string phrase, bool expectedHold)
    {
        Assert.Equal(expectedHold, VoiceSessionController.ShouldHoldForContinuation(phrase));
    }

    [Fact]
    public void ActionStep_EffectiveTextHandlesValueAndUrlAliases_AndOemDotKey()
    {
        var stepFromValue = new ActionStep(ActionKind.TypeText, Value: "https://youtube.com");
        Assert.Equal("https://youtube.com", stepFromValue.EffectiveText);

        var stepFromUrl = new ActionStep(ActionKind.OpenUrl, Url: "https://example.com");
        Assert.Equal("https://example.com", stepFromUrl.EffectiveText);

        Assert.Equal((ushort)0xBE, InputExecutor.ParseVirtualKey("."));
        Assert.Equal((ushort)0xBF, InputExecutor.ParseVirtualKey("/"));
    }

    [Fact]
    public void WindfallMemoryStore_PersistsCustomSitesAndFactsAcrossReloads()
    {
        var tempFile = Path.Combine(Path.GetTempPath(), $"windfall-mem-{Guid.NewGuid():N}.json");
        try
        {
            var store1 = new WindfallMemoryStore(tempFile);
            Assert.True(LocalIntentRouter.TryMatchMemoryTeach("Remember my blog is example.com", out var key, out var val));
            store1.RememberFact(key, val);

            var store2 = new WindfallMemoryStore(tempFile);
            var match = LocalIntentRouter.TryMatch("Go to blog", memory: store2);
            Assert.NotNull(match);
            Assert.Equal(ActionKind.OpenUrl, match!.Steps[0].Kind);
            Assert.Equal("https://example.com", match.Steps[0].EffectiveText);
            Assert.Contains("blog: example.com", store2.FormatCompactPromptHeader());
        }
        finally
        {
            if (File.Exists(tempFile)) File.Delete(tempFile);
        }
    }
}
