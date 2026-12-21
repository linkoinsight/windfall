using System.Text.Json;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.FastPath;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Xunit;

namespace Windfall.Tests;

/// <summary>Offline voice typing across all 26 spoken languages ("skriv: …", "diktera …", "dictate until I say stop"), while keeping Ctrl+Space single-purpose.</summary>
public sealed class MultilingualDictationTests
{
    [Fact]
    public void EverySpokenLanguage_SupportsColonDictation_DictateVerb_AndContinuousStartStop()
    {
        using var file = typeof(SpokenCommands).Assembly.GetManifestResourceStream("spoken.json")!;
        using var doc = JsonDocument.Parse(file);

        var languages = 0;
        foreach (var lang in doc.RootElement.EnumerateObject())
        {
            languages++;
            var typeVerbs = lang.Value.GetProperty("type").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var dictateVerbs = lang.Value.GetProperty("dictate").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var starts = lang.Value.GetProperty("dictateStart").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var stops = lang.Value.GetProperty("dictateStop").EnumerateArray().Select(e => e.GetString()!).ToArray();

            Assert.NotEmpty(typeVerbs);
            Assert.NotEmpty(dictateVerbs);
            Assert.NotEmpty(starts);
            Assert.NotEmpty(stops);

            // "<type-verb>: <literal>" works in every language, even when the payload mentions an email.
            var colonMatch = LocalIntentRouter.TryMatch($"{typeVerbs[0]}: Hej Anna, vi ses kl 15.");
            Assert.NotNull(colonMatch);
            Assert.Equal(ActionKind.SetValueOrType, Assert.Single(colonMatch!.Steps).Kind);
            Assert.Equal("Hej Anna, vi ses kl 15.", colonMatch.Steps[0].Text);

            // "<dictate-verb> <literal>" works in every language verbatim.
            foreach (var verb in dictateVerbs)
            {
                var dMatch = LocalIntentRouter.TryMatch($"{verb} Turn left and right, note book!");
                Assert.NotNull(dMatch);
                Assert.Equal("Turn left and right, note book!", Assert.Single(dMatch!.Steps).Text);
            }

            // Every continuous dictation start phrase is recognised and never misrouted as one-shot typing.
            foreach (var start in starts)
            {
                Assert.True(SpokenCommands.TryMatchStartDictation(start, out var initial), $"{lang.Name}: '{start}' did not start dictation");
                Assert.Null(initial);
                Assert.Null(LocalIntentRouter.TryMatch(start));
            }

            // Start phrase with initial text after a colon starts dictation and keeps the initial text.
            Assert.True(SpokenCommands.TryMatchStartDictation($"{starts[0]}: Första meningen.", out var first), $"{lang.Name}: '{starts[0]}: ...'");
            Assert.Equal("Första meningen.", first);

            // Every stop dictation phrase is recognised.
            foreach (var stop in stops)
                Assert.True(SpokenCommands.IsStopDictation(stop), $"{lang.Name}: '{stop}' did not stop dictation");
        }

        Assert.Equal(26, languages);
    }

    [Fact]
    public void ColonAndDictateVerb_TypeLiterally_WhileOrdinaryCompositionStillGoesToAssistant()
    {
        // Without a colon, composition requests go to the assistant.
        Assert.Null(LocalIntentRouter.TryMatch("skriv ett mejl till Anna om mötet"));
        Assert.Null(LocalIntentRouter.TryMatch("write an email to Anna"));
        Assert.Null(LocalIntentRouter.TryMatch("schreibe eine Nachricht an Peter"));

        // With an explicit colon or dictate verb, the exact text is typed offline with zero AI tokens.
        Assert.Equal("ett mejl till Anna om mötet", LocalIntentRouter.TryMatch("skriv: ett mejl till Anna om mötet")!.Steps[0].Text);
        Assert.Equal("an email to Anna", LocalIntentRouter.TryMatch("type: an email to Anna")!.Steps[0].Text);
        Assert.Equal("eine Nachricht an Peter", LocalIntentRouter.TryMatch("schreibe: eine Nachricht an Peter")!.Steps[0].Text);
        Assert.Equal("ett mejl till Anna", LocalIntentRouter.TryMatch("Snälla diktera ett mejl till Anna")!.Steps[0].Text);
        Assert.Equal("something polite", LocalIntentRouter.TryMatch("Please dictate: something polite")!.Steps[0].Text);

        // Existing compound "skriv ... och tryck på enter" without colon keeps working.
        var enterMatch = LocalIntentRouter.TryMatch("skriv Hej på dig och tryck på enter");
        Assert.NotNull(enterMatch);
        Assert.Equal(2, enterMatch!.Steps.Count);
        Assert.Equal("Hej på dig", enterMatch.Steps[0].Text);
        Assert.Equal("Enter", enterMatch.Steps[1].Keys);
    }

    [Fact]
    public void DictationChunkFormatting_SpacesSentencesCleanly()
    {
        Assert.Equal("Hej Anna.", SpokenCommands.FormatDictationChunk("  Hej Anna.  ", isFirstChunk: true));
        Assert.Equal(" Vi ses imorgon.", SpokenCommands.FormatDictationChunk("Vi ses imorgon.", isFirstChunk: false));
        Assert.Equal("!", SpokenCommands.FormatDictationChunk("!", isFirstChunk: false));
        Assert.Equal("", SpokenCommands.FormatDictationChunk("   ", isFirstChunk: false));
    }

    private sealed class Deaf : ISpeechRecognizer
    {
        public string Recognize(float[] samples) => string.Empty;
        public void Dispose() { }
    }

    [Fact]
    public async Task ContinuousDictation_PassesGoodbyesThrough_AndStopsCleanlyWithoutEmergencyStop()
    {
        LocalTtsEngine? tts;
        try { tts = new LocalTtsEngine { Enabled = false }; }
        catch (Exception) { return; }

        using (tts)
        {
            var dictating = false;
            var emergencyStops = 0;
            var dictationStops = 0;
            var emitted = new List<string>();
            var arrived = new SemaphoreSlim(0);

            using var voice = new VoiceSessionController(tts, new WakePhrase("Hey Windfall"), true, (_, _) => Task.FromResult<ISpeechRecognizer>(new Deaf()))
            {
                EndAfterSilence = TimeSpan.Zero,
                IsDictating = () => dictating
            };
            voice.LocalStopWordTriggered += _ => emergencyStops++;
            voice.DictationStopRequested += () => { dictationStops++; dictating = false; };
            voice.UtteranceRecognized += e => { lock (emitted) emitted.Add(e.Transcript); arrived.Release(); };

            voice.OnHeard("Hey Windfall.", TimeSpan.FromSeconds(1));
            Assert.True(voice.IsSessionActive);

            dictating = true;
            // Goodbyes and sentences containing "stop" must be typed verbatim while dictating.
            voice.OnHeard("Thanks, that's all.", TimeSpan.FromSeconds(1));
            Assert.True(await arrived.WaitAsync(2000));
            voice.OnHeard("I told her stop running.", TimeSpan.FromSeconds(1));
            Assert.True(await arrived.WaitAsync(2000));
            Assert.True(voice.IsSessionActive);

            // Saying "stop" or "sluta diktera" ends dictation without latching Emergency Stop or typing the word.
            voice.OnHeard("Stopp.", TimeSpan.FromSeconds(1));
            Assert.Equal(1, dictationStops);
            Assert.Equal(0, emergencyStops);
            Assert.False(dictating);

            dictating = true;
            voice.OnHeard("Sluta diktera.", TimeSpan.FromSeconds(1));
            Assert.Equal(2, dictationStops);
            Assert.Equal(0, emergencyStops);
            Assert.False(dictating);

            Assert.Equal(["Thanks, that's all.", "I told her stop running."], emitted);
        }
    }
}
