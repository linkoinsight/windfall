using System.IO;
using System.Text.Json;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.FastPath;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using NAudio.Wave;
using Xunit;

namespace Windfall.Tests;

/// <summary>What is said, in whatever language, has to end up as the right command, and everyday talk as none.</summary>
public sealed class SpokenLanguageTests
{
    private static readonly KnownApp[] Apps =
    [
        new("Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), new("Excel", "Microsoft.Office.EXCEL.EXE.15"), new("Word", "Microsoft.Office.WINWORD.EXE.15"), new("Microsoft Teams", "MSTeams_8wekyb3d8bbwe!MSTeams"),
        new("Kalkylatorn", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), new("Visual Studio Code", "Microsoft.VisualStudioCode"), new("Visual Studio 2022", "VisualStudio.abc"), new("Signal", "org.whispersystems.signal-desktop")
    ];

    [Theory]
    [InlineData("Öppna Spotify.", "open Spotify")]
    [InlineData("Kan du öppna Spotify, snälla?", "open Spotify")]
    [InlineData("Byt till Excel", "go to Excel")]
    [InlineData("BIT till Excel.", "go to Excel")]
    [InlineData("Stäng den här fliken!", "close tab")]
    [InlineData("Höjdvolymen.", "volume up")]
    [InlineData("Skriv Hej på dig och tryck på enter", "type Hej på dig and press enter")]
    [InlineData("Öppna Anteckningar och skriv köp mjölk", "open Anteckningar and type köp mjölk")]
    [InlineData("Sök efter roliga katter på YouTube", "search youtube for roliga katter")]
    [InlineData("Öffne bitte Spotify", "open bitte Spotify")]
    [InlineData("Kannst du Spotify öffnen?", "open Spotify")]
    [InlineData("Nouvel onglet", "new tab")]
    [InlineData("Cierra la pestaña", "close tab")]
    [InlineData("Zamknij kartę", "close tab")]
    [InlineData("Открой Spotify", "open Spotify")]
    [InlineData("Κλείσε την καρτέλα", "close tab")]
    [InlineData("Sulje välilehti", "close tab")]
    [InlineData("press enter", "press enter")]
    [InlineData("Hur blir vädret imorgon?", null)]
    [InlineData("Svara tack, vi ses imorgon", null)]
    public void ACommand_MeansTheSameInEveryLanguage(string said, string? english) => Assert.Equal(english, SpokenCommands.ToEnglish(said));

    [Theory]
    [InlineData("öppna Spotify", "Open Spotify")]
    [InlineData("open spatify", "Open Spotify")]
    [InlineData("öppna kalkylatorn", "Open Kalkylatorn")]
    [InlineData("öppna Teams", "Open Microsoft Teams")]
    [InlineData("gå till Word", "Open Word")]
    [InlineData("öppna mappen hämtade filer", "Open Downloads")]
    [InlineData("open my downloads folder", "Open Downloads")]
    [InlineData("öppna papperskorgen", "Open Recycle Bin")]
    [InlineData("open the recycle bin", "Open Recycle Bin")]
    [InlineData("öppna Spotify-appen", "Open Spotify")]
    [InlineData("sänk volymen", "Volume down")]
    [InlineData("nächstes Lied", "Next song")]
    [InlineData("skrolla ner", "Scroll down")]
    public void EverydayRequests_AreCarriedOutOnThisComputer(string said, string what) =>
        Assert.Equal(what, LocalIntentRouter.TryMatch(said, [], null, null, Apps)?.Description);

    [Theory]
    [InlineData("press send.", true)]
    [InlineData("Can you click the Save button, please", true)]
    [InlineData("tryck på Skicka", true)]
    [InlineData("what does the send button do", false)]
    [InlineData("press send and then close the window where I wrote it", false)]
    [InlineData("open Paint", false)]
    public void WhatIsToBePressed_IsLookedForOnceMore(string said, bool isPress) => Assert.Equal(isPress, LocalIntentRouter.IsPress(said));

    [Theory]
    [InlineData("Open my browser and go to example.com", null)]      // the one the person uses, whichever that is
    [InlineData("Open Firefox and go to example.com", "firefox.exe")]
    [InlineData("Open a new tab and go to example.com", null)]
    public void AnAddress_OpensInTheBrowserThatWasNamed_AndElseInTheOneInUse(string said, string? browser)
    {
        var step = Assert.Single(LocalIntentRouter.TryMatch(said, [], null, null, Apps)!.Steps);
        Assert.Equal((ActionKind.OpenUrl, browser), (step.Kind, step.AppOrTitle));
    }

    [Theory]
    [InlineData("öppna Visual Studio")]                        // two of them
    [InlineData("öppna fakturan från november")]
    [InlineData("skriv ett mejl till Anna om mötet")]
    [InlineData("write an email to Anna")]
    [InlineData("skriv om det här stycket så det blir kortare")]
    [InlineData("schreibe eine Nachricht an Peter")]
    [InlineData("write something polite to Anna")]
    [InlineData("Write something nice")]
    [InlineData("Google doesn't work")]
    [InlineData("Cerca hay una farmacia")]
    [InlineData("skriv en kort hälsning till Per")]
    [InlineData("schreib etwas Nettes an Anna")]
    [InlineData("Google Chrome has crashed")]
    [InlineData("cerca de aquí")]
    [InlineData("type of file is wrong")]
    [InlineData("écris une lettre à ma banque")]
    public void WhatNeedsThinking_IsLeftToTheAssistant(string said) => Assert.Null(LocalIntentRouter.TryMatch(said, [], null, null, Apps));

    [Theory]
    [InlineData("Open Notepad and write three lines about winter, one line at a time", true)]
    [InlineData("öppna Word och skriv tre rader om vintern", true)]
    [InlineData("write see you at eight", true)]
    [InlineData("skriv hej på dig och tryck på enter", true)]
    [InlineData("Can you write testing and press Enter?", true)]
    [InlineData("Open Notepad and write a poem and then type my signature", true)]
    [InlineData("insert today's date", true)]
    [InlineData("Please type see you at eight", false)]
    [InlineData("type hello and press enter", false)]
    [InlineData("Open Notepad and type hello", false)]
    [InlineData("skriv: tre rader om vintern", false)]
    [InlineData("diktera tre rader om vintern", false)]
    [InlineData("Dictate three lines about winter", false)]
    [InlineData("öppna Word", false)]
    [InlineData("search Google for how to write a letter", false)]
    public void WhatFollowsWrite_IsOnlyAGuess_WhenItMayAsWellSayWhatToWrite(string said, bool isGuess) =>
        Assert.Equal(isGuess, LocalIntentRouter.TryMatch(said, [], null, null, Apps)!.IsGuess);

    [Theory]
    [InlineData("stopp", true)]
    [InlineData("Avbryt!", true)]
    [InlineData("arrête", true)]
    [InlineData("стоп", true)]
    [InlineData("Windfall, stanna", false)]
    [InlineData("stopp vid macken", false)]
    [InlineData("step", false)]
    [InlineData("Windfall, stopp", true)]
    [InlineData("stop windfall", true)]
    public void Stop_WorksInEveryLanguage_AndIsNeverGuessed(string said, bool stops) => Assert.Equal(stops, VoiceSessionController.IsLocalStopWord(said));

    [Theory]
    [InlineData("go to sleep")]
    [InlineData("Stop listening!")]
    [InlineData("Sluta lyssna")]
    [InlineData("Hej då")]
    [InlineData("Auf Wiedersehen, danke.")]
    [InlineData("Au revoir, merci")]
    [InlineData("Do widzenia")]
    public void ASession_CanBeEndedByVoice(string said) => Assert.True(VoiceSessionController.IsSleepCommand(said));

    [Theory]
    [InlineData("open sleep settings")]
    [InlineData("det var allt jag ville säga om saken")]
    [InlineData("close chrome")]
    public void OrdinarySentences_DoNotEndIt(string said)
    {
        Assert.False(VoiceSessionController.IsSleepCommand(said));
        Assert.False(VoiceSessionController.IsHideCommand(said));
    }

    [Fact]
    public void EveryPhrase_MeansOneThingOnly()
    {
        using var file = typeof(SpokenCommands).Assembly.GetManifestResourceStream("spoken.json")!;
        using var doc = JsonDocument.Parse(file);
        var languages = 0;
        foreach (var language in doc.RootElement.EnumerateObject())
        {
            languages++;
            foreach (var meaning in language.Value.GetProperty("say").EnumerateObject().Where(m => m.Name != "rename"))
                foreach (var phrase in meaning.Value.EnumerateArray())
                    Assert.True(SpokenCommands.Meaning(phrase.GetString()) == meaning.Name, $"{language.Name}: \"{phrase}\" should mean {meaning.Name}, not {SpokenCommands.Meaning(phrase.GetString()) ?? "nothing"}");
        }
        Assert.True(languages >= 25);
    }

    [Theory]
    [InlineData("Hey Jarvis", "Hey Jarvis, scroll down", true, "scroll down")]
    [InlineData("Hey Jarvis", "Hej Jarvis!", true, "")]
    [InlineData("Hey Jarvis", "Jarvis is a fictional butler", false, "")]
    [InlineData("Computer", "Komputer, open Excel", true, "open Excel")]
    [InlineData("Hej Kompis", "Hej kompis, stäng fliken!", true, "stäng fliken!")]
    [InlineData("Hej Kompis", "Hej på dig", false, "")]
    [InlineData("Здравей Кристина", "Здравей, Кристина, отвори браузъра", true, "отвори браузъра")]
    [InlineData("Hey Windfall", "Hej vindfall! Öppna Spotify!", true, "Öppna Spotify!")]
    [InlineData("Hey Windfall", "Hey Windows is updating", false, "")]
    [InlineData("Hey Windfall", "Landfall is expected tonight", false, "")]
    [InlineData("Hey Windfall", "He will fall off that ladder", false, "")]
    [InlineData("Hey Windfall", "So he finds all the files", false, "")]
    [InlineData("Hey Windfall", "He, Windfall, open Excel", true, "open Excel")]
    [InlineData("Hey Windfall", "He winds all the clocks", false, "")]
    [InlineData("Hey Peter", "He better come home", false, "")]
    [InlineData("Hey Nova", "Hey Nora, can you come here", false, "")]
    public void AnyPhrase_CanWakeIt(string phrase, string said, bool wakes, string rest)
    {
        Assert.Equal(wakes, new WakePhrase(phrase).TryStrip(said, out var remainder));
        Assert.Equal(rest, remainder);
    }

    [Theory]
    // Half of it, or heard wrong so far: the next look decides.
    [InlineData("Hey Windfall", "Hey", true)]
    [InlineData("Hey Windfall", "Nej vi", true)]
    [InlineData("Hey Windfall", "Hey wind", true)]
    [InlineData("Hey Windfall", "Hej vind fa", true)]
    [InlineData("Hey Windfall", "Ja hej", true)]
    [InlineData("Hey Windfall", "Yeah so when", true)]
    [InlineData("Hey Windfall", "Vi", true)]
    [InlineData("Hey Windfall", "", true)]
    [InlineData("Hey Jarvis", "Hey Jar", true)]
    [InlineData("Wake up Windfall", "Wake up", true)]
    [InlineData("Hej Kompis", "Hej kom pi", true)]
    // The name, heard nearly right, and already what is wanted.
    [InlineData("Hey Nova", "Hey Noa open Spot", true)]
    [InlineData("Привет Иван", "Привет Ибан открой браузер", true)]
    [InlineData("Hey Windfall", "Hey when fall can you open", true)]
    [InlineData("Hey Windfall", "Heywind fall", true)]
    // A phrase may begin with a word that otherwise only comes before it.
    [InlineData("Du Windfall", "Du vind fa", true)]
    [InlineData("Please Jarvis", "Please jar vi", true)]
    // Somebody talking to somebody else.
    [InlineData("Hey Windfall", "Hej jag tänkte", false)]
    [InlineData("Hey Windfall", "He was a", false)]
    [InlineData("Hey Windfall", "Den amerikanska ingen", false)]
    [InlineData("Hey Windfall", "Alla deltar i", false)]
    [InlineData("Hey Jarvis", "So I think that", false)]
    [InlineData("Hey Nova", "Vi borde kanske åka", false)]
    [InlineData("Du Windfall", "Du ska vi gå", false)]
    public void ASentence_IsSettledAfterAWordOrTwo(string phrase, string soFar, bool mayCome) => Assert.Equal(mayCome, new WakePhrase(phrase).MayStillCome(soFar));

    [Fact]
    public void ANameTheEngineGetsWrong_WorksTheWayItWasHeardWhenItWasChosen()
    {
        Assert.False(new WakePhrase("Hey Siobhan").TryStrip("Hey Chevon, open Excel", out _));
        Assert.True(new WakePhrase("Hey Siobhan", ["Hey Chevon."]).TryStrip("Hey Chevon, open Excel", out var rest));
        Assert.Equal("open Excel", rest);
    }

    [Theory]
    [InlineData("hey", false)]
    [InlineData("Hey Bo", false)]
    [InlineData("stop", false)]
    [InlineData("scroll down", false)]
    [InlineData("Hey Nova", true)]
    [InlineData("Datorn", true)]
    public void AWakePhrase_IsCheckedBeforeItIsUsed(string phrase, bool fine) => Assert.Equal(fine, WakePhrase.Problem(phrase) is null);

    [Theory]
    [InlineData("Byt väckningsord till Hej Kompis.", "Hej Kompis")]
    [InlineData("Change the wake word to Jarvis", "Jarvis")]
    [InlineData("change the colour to red", null)]
    [InlineData("Byt namn till Budget 2026", null)]
    [InlineData("Byt ditt namn till Hej Kompis", "Hej Kompis")]
    public void TheWakePhrase_CanBeChangedByVoice(string said, string? phrase) => Assert.Equal(phrase, SpokenCommands.NewWakePhrase(said));

    [Fact]
    public void ChangingOneSetting_LeavesTheOthersAlone()
    {
        var path = Path.Combine(Path.GetTempPath(), $"windfall-test-{Guid.NewGuid():N}.json");
        try
        {
            File.WriteAllText(path, "{\n  // mine\n  \"hotkey\": \"Ctrl+J\", \"WakePhrase\": \"hey windfall\"\n}");
            ConfigLoader.Change(path, [("WakePhrase", "Hej Kompis")]);
            var saved = JsonDocument.Parse(File.ReadAllText(path)).RootElement;
            Assert.Equal("Ctrl+J", saved.GetProperty("hotkey").GetString());
            Assert.Equal("Hej Kompis", saved.GetProperty("WakePhrase").GetString());
            Assert.Equal(2, saved.EnumerateObject().Count());
        }
        finally { File.Delete(path); }
    }

    [Theory]
    [InlineData("shell:AppsFolder\\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", false)]
    [InlineData("shell:Downloads", false)]
    [InlineData("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", true)]
    [InlineData("shell:AppsFolder\\{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\cmd.exe", true)]
    [InlineData("shell:AppsFolder\\{6D809377-6AF0-444B-8957-A3773F02200E}\\Foo\\uninstall.exe", true)]
    [InlineData("shell:startup", true)]
    public void StartingAProgram_AsksOnlyForTheOnesThatCanDoAnything(string app, bool asks)
    {
        var decision = new RiskPolicyEngine().Evaluate(new ActionStep(ActionKind.LaunchApp, AppOrTitle: app), null, null, SafetyMode.TieredLive, new WindfallConfig());
        Assert.Equal(asks, decision.RequiresConfirmation);
    }
}

/// <summary>The session itself, with sentences handed to it instead of a microphone.</summary>
public sealed partial class VoiceSessionTests : IDisposable
{
    private sealed class Deaf : ISpeechRecognizer
    {
        public string Recognize(float[] samples) => string.Empty;
        public void Dispose() { }
    }

    private readonly LocalTtsEngine? _tts;
    private readonly VoiceSessionController? _voice;
    private readonly List<string> _said = [];
    private readonly SemaphoreSlim _arrived = new(0);

    public VoiceSessionTests()
    {
        // The build server has no loudspeaker, and then there is nothing to speak with.
        try { _tts = new LocalTtsEngine { Enabled = false }; }
        catch (Exception) { return; }
        _voice = new VoiceSessionController(_tts, new WakePhrase("Hey Windfall"), true, (_, _) => Task.FromResult<ISpeechRecognizer>(new Deaf())) { EndAfterSilence = TimeSpan.Zero };
        _voice.UtteranceRecognized += e => { lock (_said) _said.Add(e.Transcript); _arrived.Release(); };
        _voice.PartialTranscriptChanged += shown => _shown = shown;
    }

    private string? _shown;

    /// <summary>Said, and passed on without waiting for more. A busy computer may take its time to deliver it: what tells is that it was not kept.</summary>
    private async Task<bool> ArrivesAtOnce(Action say)
    {
        _shown = null;
        say();
        return _shown?.EndsWith(" …", StringComparison.Ordinal) != true && await _arrived.WaitAsync(10_000);
    }

    public void Dispose() { _voice?.Dispose(); _tts?.Dispose(); }

    private static readonly TimeSpan Moment = TimeSpan.FromSeconds(1);

    private sealed class FakeMic(Action<int> running) : IWaveIn
    {
        public WaveFormat WaveFormat { get; set; } = new(16000, 16, 1);
        public event EventHandler<WaveInEventArgs>? DataAvailable { add { } remove { } }
        public event EventHandler<StoppedEventArgs>? RecordingStopped { add { } remove { } }
        public void StartRecording() { Thread.Sleep(20); running(1); }
        public void StopRecording() => running(-1);
        public void Dispose() { }
    }

    /// <summary>A voice whose model takes as long to load as the test wants, and a microphone that only counts.</summary>
    private (VoiceSessionController Voice, TaskCompletionSource<ISpeechRecognizer> Loaded, Func<int> Open) Slow()
    {
        var loaded = new TaskCompletionSource<ISpeechRecognizer>(TaskCreationOptions.RunContinuationsAsynchronously);
        var open = 0;
        var voice = new VoiceSessionController(_tts!, new WakePhrase("Hey Windfall"), false, (_, _) => loaded.Task, () => new FakeMic(n => Interlocked.Add(ref open, n)));
        return (voice, loaded, () => Volatile.Read(ref open));
    }

    [Fact]
    public async Task TheMicrophone_StaysOff_WhenItWasTurnedOffWhileTheVoiceWasLoading()
    {
        if (_voice is null) return;
        var (voice, loaded, open) = Slow();
        using (voice)
        {
            var on = voice.SetWakeWordEnabledAsync(true);
            await voice.SetWakeWordEnabledAsync(false);
            var session = voice.StartSessionAsync();
            voice.StopSession();
            loaded.SetResult(new Deaf());
            await Task.WhenAll(on, session);
            Assert.Equal(0, open());
            Assert.False(voice.IsSessionActive);
        }
    }

    [Fact]
    public async Task OnlyOneMicrophone_IsEverOpen_AndItIsClosedAgain()
    {
        if (_voice is null) return;
        var (voice, loaded, open) = Slow();
        using (voice)
        {
            loaded.SetResult(new Deaf());
            await Task.WhenAll(Enumerable.Range(0, 6).Select(i => Task.Run(() => i % 2 == 0 ? voice.SetWakeWordEnabledAsync(true) : voice.StartSessionAsync())));
            Assert.Equal(1, open());
            voice.StopSession();
            await voice.SetWakeWordEnabledAsync(false);
            Assert.Equal(0, open());
        }
    }

    [Fact]
    public async Task TheMicrophone_IsNeverLeftOpen_HoweverFastItIsTurnedOnAndOff()
    {
        if (_voice is null) return;
        var (voice, loaded, open) = Slow();
        using (voice)
        {
            loaded.SetResult(new Deaf());
            for (var round = 0; round < 25; round++)
            {
                var start = Task.Run(voice.StartSessionAsync);
                var wake = Task.Run(() => voice.SetWakeWordEnabledAsync(true));
                await Task.Delay(round);
                voice.StopSession();
                await voice.SetWakeWordEnabledAsync(false);
                await Task.WhenAll(start, wake);
                // Whichever came last has its way, and the microphone agrees with it.
                Assert.Equal(voice.IsSessionActive || voice.IsWakeWordEnabled ? 1 : 0, open());
                voice.StopSession();
                await voice.SetWakeWordEnabledAsync(false);
                Assert.Equal(0, open());
            }
        }
    }

    [Fact]
    public async Task TryingAPhrase_CanBeCancelledWhileTheVoiceIsStillBeingFetched()
    {
        if (_voice is null) return;
        var (voice, _, open) = Slow();
        using (voice)
        using (var cancel = new CancellationTokenSource(50))
        {
            Assert.Null(await voice.HearOnceAsync(cancel.Token));
            Assert.Equal(0, open());
        }
    }

    [Fact]
    public async Task ListeningOn_IsNotThatSomebodySpeaks()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall, sum up these pages.", Moment);
        Assert.True(_voice.IsSessionActive && _voice.Unspoken < TimeSpan.FromSeconds(5));
        await Task.Delay(300);
        // Windfall has answered, and listens for what they may say to that. Whether they are still there is another thing.
        _voice.KeepAwake();
        Assert.True(_voice.IsSessionActive && _voice.Unspoken >= TimeSpan.FromMilliseconds(250));
        var before = _voice.Unspoken;
        _voice.OnHearing("and send");
        Assert.True(_voice.Unspoken < before);
    }

    [Fact]
    public async Task Asleep_NothingIsPassedOn_UntilThePhraseIsHeard()
    {
        if (_voice is null) return;
        _voice.OnHeard("Open Spotify.", Moment);
        _voice.OnHearing("we should open the window");
        Assert.False(_voice.IsSessionActive);

        _voice.OnHearing("Hey Windfall, open");
        Assert.True(_voice.IsSessionActive);
        _voice.OnHeard("Hey Windfall, open Spotify.", Moment);
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.Equal(["open Spotify."], _said);
    }

    [Fact]
    public async Task TheSession_EndsWhenToldTo_AndNothingMoreIsPassedOn()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        Assert.True(_voice.IsSessionActive);
        _voice.OnHeard("Tack, det var allt.", Moment);
        Assert.False(_voice.IsSessionActive);
        _voice.OnHeard("Open Spotify.", Moment);
        Assert.False(await _arrived.WaitAsync(200));
    }

    [Fact]
    public async Task Thanks_EndTheSession_ButNotTheWork_AndCanBeAnAnswer()
    {
        if (_voice is null) return;
        bool busy = true, asked = false;
        var polite = 0;
        _voice.IsBusy = () => busy;
        _voice.HasAsked = () => asked;
        _voice.Thanked += () => polite++;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Tack.", Moment);
        Assert.True(_voice.IsSessionActive);
        Assert.Equal(1, polite);
        Assert.False(await _arrived.WaitAsync(200));

        // A no in the middle of the work is about the work.
        _voice.OnHeard("Nej tack.", Moment);
        Assert.True(await _arrived.WaitAsync(2000));
        _said.Clear();

        (busy, asked) = (false, true);
        _voice.OnHeard("Nej tack, det är bra.", Moment);
        Assert.True(_voice.IsSessionActive);
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.Equal(["Nej tack, det är bra."], _said);

        asked = false;
        _voice.OnHeard("Okej, tack det allt.", Moment);
        Assert.False(_voice.IsSessionActive);
    }

    [Fact]
    public async Task ThatsAll_IsTheRestOfASentenceThatHadOnlyPaused()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Skriv i listan att", Moment);
        _voice.OnHeard("det var allt.", Moment);
        Assert.True(_voice.IsSessionActive);
        Assert.True(await _arrived.WaitAsync(3000));
        Assert.Contains("Skriv i listan att", Assert.Single(_said));
        Assert.EndsWith("det var allt.", _said[0]);
    }

    [Fact]
    public async Task ANoByItself_BelongsToWhatIsSaidRightAfterIt()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Nope.", Moment);
        _voice.OnHeard("Back to gold.", Moment);
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.False(await _arrived.WaitAsync(900));
        Assert.Equal(["Nope… Back to gold."], _said);
        _said.Clear();

        // With nothing after it, it is passed on by itself.
        _voice.OnHeard("Nej.", Moment);
        Assert.True(await _arrived.WaitAsync(3000));
        Assert.Equal(["Nej."], _said);
        _said.Clear();

        // In Spanish the no is what makes it "do not delete".
        foreach (var (then, arrives) in new[] { ("Undo.", "Undo."), ("Yes, do it.", "No… Yes, do it."), ("borres ese archivo.", "No… borres ese archivo."), ("No!", "No… No!") })
        {
            _voice.OnHeard("No.", Moment);
            Assert.True(await ArrivesAtOnce(() => _voice.OnHeard(then, Moment)));
            Assert.Equal([arrives], _said);
            _said.Clear();
        }

        _voice.OnHeard("No.", Moment);
        Assert.True(await ArrivesAtOnce(() => _voice.Write("Back to gold")));
        Assert.False(await _arrived.WaitAsync(900));
        Assert.Equal(["Back to gold"], _said);
        _said.Clear();

        _voice.OnHeard("No.", Moment);
        _voice.OnHeard("That's all.", Moment);
        Assert.False(_voice.IsSessionActive);
        Assert.False(await _arrived.WaitAsync(900));
        Assert.Empty(_said);
    }

    [Fact]
    public async Task ANoThatAnswersAQuestion_ArrivesAtOnce()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.HasAsked = () => true;
        Assert.True(await ArrivesAtOnce(() => _voice.OnHeard("No.", Moment)));
        Assert.Equal(["No."], _said);
        _said.Clear();
        _voice.HasAsked = () => false;

        // A question came up on the screen while a no was waiting: only the answer to it counts.
        _voice.OnHeard("No.", Moment);
        _voice.Answers = (_, _) => true;
        _voice.OnHeard("Yes.", Moment);
        Assert.False(await _arrived.WaitAsync(1200));
        _voice.Answers = null;

        // Closed before anything more was said: it is passed on only while there is work it can be about.
        _voice.OnHeard("No.", Moment);
        _voice.StopSession();
        Assert.False(await _arrived.WaitAsync(300));
        Assert.Empty(_said);
        _voice.IsBusy = () => true;
        foreach (var leave in new Action[] { _voice.StopSession, () => _voice.OnHeard("Goodbye.", Moment), () => _voice.OnHeard("Thanks.", Moment) })
        {
            _voice.OnHeard("Hey Windfall.", Moment);
            _voice.OnHeard("No.", Moment);
            Assert.True(await ArrivesAtOnce(leave));
            Assert.Equal(["No."], _said);
            _said.Clear();
        }
    }

    [Fact]
    public async Task ThatsAll_AnswersTheQuestion_AndEndsTheSession()
    {
        if (_voice is null) return;
        _voice.HasAsked = () => true;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Tack, det var allt.", Moment);
        Assert.False(_voice.IsSessionActive);
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.Equal(["Tack, det var allt."], _said);

        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Hej då.", Moment);
        Assert.False(_voice.IsSessionActive);
        Assert.False(await _arrived.WaitAsync(200));
    }

    [Fact]
    public async Task AYesToAQuestion_IsHeardWithTheName_AndBeginsNoConversation()
    {
        if (_voice is null) return;
        var answers = new List<string>();
        _voice.Answers = (said, _) => { if (YesOrNo.Read(said) is null) return false; answers.Add(said); return true; };
        foreach (var said in new[] { "Hey Windfall, yes.", "Yes, Windfall.", "Ja, Windfall!" })
        {
            _voice.OnHeard(said, Moment);
            Assert.False(_voice.IsSessionActive);
        }
        Assert.Equal(["yes.", "Yes", "Ja"], answers);

        // In the middle of a conversation it goes on.
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Yes.", Moment);
        Assert.True(_voice.IsSessionActive);
        Assert.False(await _arrived.WaitAsync(200));
    }

    [Fact]
    public async Task OnlyTheNameWithAGreeting_IsNoAnswer_AndNothingToThinkAbout()
    {
        if (_voice is null) return;
        _voice.OnHeard("OK Windfall.", Moment);
        Assert.True(_voice.IsSessionActive);
        Assert.False(await _arrived.WaitAsync(300));
    }

    [Fact]
    public async Task ALongRequest_IsWholeAlsoWithPauses_AndIsNotLostWhenTheListeningEnds()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Can you make a film about yourself, with a voice that is good to listen to.", TimeSpan.FromSeconds(12));
        _voice.OnHeard("It can be three to ten minutes.", TimeSpan.FromSeconds(3));
        _voice.StopSession();
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.Equal(["Can you make a film about yourself, with a voice that is good to listen to. It can be three to ten minutes."], _said);

        // One that was broken off half-way is not begun on.
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Skriv i listan att", Moment);
        _voice.StopSession();
        Assert.False(await _arrived.WaitAsync(300));
    }

    [Fact]
    public async Task TheSession_EndsByItself_WhenNobodySpeaks_ButNotInTheMiddleOfSomething()
    {
        if (_voice is null) return;
        var busy = true;
        _voice.IsBusy = () => busy;
        _voice.EndAfterSilence = TimeSpan.FromMilliseconds(300);
        _voice.OnHeard("Hey Windfall.", Moment);
        await Task.Delay(2300);
        Assert.True(_voice.IsSessionActive);
        busy = false;
        await Task.Delay(1500);
        Assert.False(_voice.IsSessionActive);
    }

    [Fact]
    public async Task AConversationThatWentQuietWhileTheAssistantWorked_GoesOnWhenItHasAnswered()
    {
        if (_voice is null) return;
        var (voice, loaded, open) = Slow();
        using (voice)
        {
            loaded.SetResult(new Deaf());
            var works = true;
            (voice.IsBusy, voice.MayDoze) = (() => works, () => works);
            voice.EndAfterSilence = TimeSpan.FromMilliseconds(300);

            async Task DozeAsync()
            {
                await voice.StartSessionAsync();
                // The microphone is closed a moment after the conversation is over.
                for (var i = 0; i < 60 && (voice.IsSessionActive || open() != 0); i++) await Task.Delay(100);
                // They may be talking to others, and are not listened to.
                Assert.False(voice.IsSessionActive);
                Assert.Equal(0, open());
            }
            void HasAnswered(bool andGoesOn)
            {
                var unspoken = voice.Unspoken;
                voice.GoOn();
                Assert.Equal(andGoesOn, voice.IsSessionActive);
                Assert.Equal(andGoesOn ? 1 : 0, open());
                // That Windfall listens does not mean that anybody is there.
                Assert.True(voice.Unspoken >= unspoken);
            }

            await DozeAsync();
            // Something is shown in the middle of the work.
            voice.KeepAwake();
            Assert.False(voice.IsSessionActive);
            HasAnswered(andGoesOn: true);

            // They ended it themselves, while they were listened to and after.
            voice.StopSession();
            HasAnswered(andGoesOn: false);
            await DozeAsync();
            voice.StopSession();
            HasAnswered(andGoesOn: false);
            // They typed the next thing, or do not want to be listened to at all.
            await DozeAsync();
            voice.Write("And a hat");
            HasAnswered(andGoesOn: false);
            await DozeAsync();
            await voice.SetWakeWordEnabledAsync(false);
            HasAnswered(andGoesOn: false);

            // It took so long that they have gone on with something else.
            await DozeAsync();
            var usual = voice.StaysFor;
            voice.StaysFor = TimeSpan.FromMilliseconds(100);
            HasAnswered(andGoesOn: false);
            voice.StaysFor = usual;

            // It went quiet when nothing was being done, and then it is over.
            works = false;
            await DozeAsync();
            HasAnswered(andGoesOn: false);

            // They stopped the work, by its name and from across the room.
            works = true;
            await voice.SetWakeWordEnabledAsync(true);
            foreach (var stops in new[] { false, true })
            {
                voice.OnHeard("Hey Windfall.", Moment);
                Assert.True(voice.IsSessionActive);
                for (var i = 0; i < 60 && voice.IsSessionActive; i++) await Task.Delay(100);
                Assert.False(voice.IsSessionActive);
                if (stops) voice.OnHeard("Stop, Windfall!", Moment);
                voice.GoOn();
                Assert.Equal(!stops, voice.IsSessionActive);
                voice.StopSession();
            }
        }
    }

    [Fact]
    public void Stop_IsHeardAlsoWhileAsleep_WhenTheNameIsSaid()
    {
        if (_voice is null) return;
        var stops = 0;
        _voice.LocalStopWordTriggered += _ => stops++;
        _voice.OnHeard("Stop.", Moment);
        Assert.Equal(0, stops);
        _voice.OnHeard("Stop, Windfall!", Moment);
        Assert.Equal(1, stops);
    }

    [Fact]
    public async Task AnUnfinishedSentence_WaitsForItsOtherHalf()
    {
        if (_voice is null) return;
        _voice.OnHeard("Hey Windfall.", Moment);
        _voice.OnHeard("Öppna Excel och", Moment);
        _voice.OnHeard("sök efter fakturan.", Moment);
        Assert.True(await _arrived.WaitAsync(2000));
        Assert.Equal(["Öppna Excel och sök efter fakturan."], _said);
    }
}
