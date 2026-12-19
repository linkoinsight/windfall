using System.IO;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Core.Brain;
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
        var matched = VoiceSessionController.TryStripWakePhrase(transcript, "hey windfall", out var remainder);
        Assert.Equal(expectedMatch, matched);
        Assert.Equal(expectedRemainder, remainder);
    }

    [Fact]
    public void SleepCommandsAndPromptEchoArtifacts_AreRecognizedAccurately()
    {
        Assert.True(VoiceSessionController.IsSleepCommand("go to sleep"));
        Assert.True(VoiceSessionController.IsSleepCommand("Stop listening!"));
        Assert.True(VoiceSessionController.IsSleepCommand("sleep windfall"));
        Assert.False(VoiceSessionController.IsSleepCommand("open sleep settings"));

        Assert.True(VoiceSessionController.IsHideCommand("close windfall"));
        Assert.True(VoiceSessionController.IsHideCommand("Hide Windfall!"));
        Assert.False(VoiceSessionController.IsHideCommand("close chrome"));

        Assert.True(WhisperLocalTranscriber.IsWhisperArtifact("Vocabulary: Windfall, Hey Windfall, Chrome."));
        Assert.False(WhisperLocalTranscriber.IsWhisperArtifact("Hey Windfall, open Chrome."));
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
    public void AdaptiveBrainClassifier_RoutesVisualDeepAndFastQueriesAccurately()
    {
        var visual = AdaptiveBrainClassifier.Classify("I meant, can you see what do you see on the YouTube homepage?", BrainGear.Auto);
        Assert.Equal("flash", visual.ModelTier);
        Assert.True(visual.AttachScreenshot);

        var deep = AdaptiveBrainClassifier.Classify("Analyze this architecture and debug the exception", BrainGear.Auto);
        Assert.Equal("pro", deep.ModelTier);

        var fast = AdaptiveBrainClassifier.Classify("Click the subscribe button", BrainGear.Auto);
        Assert.Equal("flash_lite", fast.ModelTier);
        Assert.False(fast.AttachScreenshot);

        Assert.True(AdaptiveBrainClassifier.TryMatchGearSwitchVoiceCommand("Switch to Pro mode", out var gear));
        Assert.Equal(BrainGear.Pro, gear);

        Assert.True(AdaptiveBrainClassifier.TryMatchGearSwitchVoiceCommand("Okay, can you switch to Pro?", out var gear2));
        Assert.Equal(BrainGear.Pro, gear2);
    }

    [Fact]
    public void FocusedEditableInput_IsEmbeddedIntoVoicePromptForInPlaceRewriting()
    {
        var route = AdaptiveBrainClassifier.Classify("Fix what I just wrote", BrainGear.Auto);
        var win = new WindowInfo(132670, "Building Windows YouTube ...", "Antigravity", 42, new ScreenRect(0, 0, 1920, 1128), true, false, false, false);
        var focused = new FocusedInputInfo("Edit", "Ask anything", "i waned to see if windfal can fix ths", new ScreenRect(400, 980, 900, 80));

        var prompt = Windfall.Core.Formatting.UiTreeFormatter.FormatVoicePrompt(
            "Fix what I just wrote",
            win,
            route,
            focusedInput: focused);

        Assert.Contains("Focused Editable Input", prompt);
        Assert.Contains("i waned to see if windfal can fix ths", prompt);
        Assert.Contains("\"clearFirst\":true", prompt);
        Assert.Contains("ZERO-SCHEMA-READ", prompt);
        Assert.Contains("desktop_show_card", prompt);
        Assert.Contains("desktop_inspect", prompt);
        Assert.Contains("desktop_screenshot", prompt);
    }

    [Fact]
    public void SyntacticThoughtHold_ScalesDurationByCliffhangerSeverity()
    {
        Assert.Equal(1350, VoiceSessionController.GetContinuationHoldMs("Can you work continuously without me giving a"));
        Assert.Equal(750, VoiceSessionController.GetContinuationHoldMs("Open Chrome and"));
        Assert.Equal(0, VoiceSessionController.GetContinuationHoldMs("Open YouTube"));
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
