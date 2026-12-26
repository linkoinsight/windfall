using System.IO;
using System.Diagnostics;
using NAudio.Wave;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.Languages;
using Windfall.Core.Safety;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// Verifies that the speech model (~700 MB RAM) is unloaded when wake word is off / voice is idle,
/// and that pressing Ctrl+Space after unload opens the mic immediately and buffers speech while reloading.
/// </summary>
public sealed class VoiceMemoryTests : IDisposable
{
    private readonly LocalTtsEngine? _tts;

    public VoiceMemoryTests()
    {
        try { _tts = new LocalTtsEngine { Enabled = false }; }
        catch (Exception) { }
    }

    public void Dispose() => _tts?.Dispose();

    [Fact]
    public void TheSpeechModelsAreToldToRest_WithTheFileThatComesWithWindfall()
    {
        var (provider, threads) = SpeechThreads.For(4);
        Assert.StartsWith("cpu:", provider);
        Assert.Equal("SessionConfig.session.intra_op.allow_spinning=0", File.ReadAllText(provider["cpu:".Length..]).Trim());
        Assert.InRange(threads, 1, 4);
        Assert.Equal(1, SpeechThreads.For(1).Threads);
    }

    /// <summary>Without it the speech library finds none of its files for somebody whose folder is called C:\Users\Åsa.</summary>
    [Fact]
    public void WindfallSpeaksUtf8WithItsLibraries()
    {
        var program = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Windfall.exe"), System.Text.Encoding.Latin1);
        Assert.Contains("<activeCodePage xmlns=\"http://schemas.microsoft.com/SMI/2019/WindowsSettings\">UTF-8</activeCodePage>", program);
    }

    private sealed class CountingRecognizer(Action onDispose, Func<float[], string>? recognize = null) : ISpeechRecognizer
    {
        public int Calls { get; private set; }
        public int MaxSamplesSeen { get; private set; }
        public string Recognize(float[] samples)
        {
            Calls++;
            MaxSamplesSeen = Math.Max(MaxSamplesSeen, samples.Length);
            return recognize?.Invoke(samples) ?? string.Empty;
        }
        public void Dispose() => onDispose();
    }

    private sealed class FeedingMic : IWaveIn
    {
        public WaveFormat WaveFormat { get; set; } = new(16000, 16, 1);
        public event EventHandler<WaveInEventArgs>? DataAvailable;
        public event EventHandler<StoppedEventArgs>? RecordingStopped { add { } remove { } }
        public bool IsRecording { get; private set; }
        public void StartRecording() => IsRecording = true;
        public void StopRecording() => IsRecording = false;
        public void Dispose() => IsRecording = false;

        public void PushSamples(short[] pcm)
        {
            var bytes = new byte[pcm.Length * 2];
            Buffer.BlockCopy(pcm, 0, bytes, 0, bytes.Length);
            DataAvailable?.Invoke(this, new WaveInEventArgs(bytes, bytes.Length));
        }
    }

    [Fact]
    public async Task TurningWakeWordOff_UnloadsTheSpeechModelImmediatelyWhenIdle()
    {
        if (_tts is null) return;
        int loads = 0, disposes = 0;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: false,
            loadRecognizer: (_, _) =>
            {
                Interlocked.Increment(ref loads);
                return Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => Interlocked.Increment(ref disposes)));
            },
            openMic: () => new FeedingMic());

        await voice.SetWakeWordEnabledAsync(true);
        Assert.True(voice.IsModelLoaded);
        Assert.Equal(1, loads);
        Assert.Equal(0, disposes);

        await voice.SetWakeWordEnabledAsync(false);
        Assert.False(voice.IsModelLoaded);
        Assert.Equal(1, disposes);

        // Turning wake word back on reloads cleanly.
        await voice.SetWakeWordEnabledAsync(true);
        Assert.True(voice.IsModelLoaded);
        Assert.Equal(2, loads);
    }

    private static readonly TimeSpan LoadTimeout = TimeSpan.FromSeconds(20);

    private static async Task<bool> WaitUntilAsync(Func<bool> condition, TimeSpan timeout)
    {
        var sw = Stopwatch.StartNew();
        while (!condition() && sw.Elapsed < timeout)
            await Task.Delay(25);
        return condition();
    }

    [Fact]
    public async Task TurningWakeWordOffDuringSlowLoad_DoesNotDeadlockAndDisposesOnceLoadFinishes()
    {
        if (_tts is null) return;
        var loaded = new TaskCompletionSource<ISpeechRecognizer>(TaskCreationOptions.RunContinuationsAsynchronously);
        var disposes = 0;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: false,
            loadRecognizer: (_, _) => loaded.Task,
            openMic: () => new FeedingMic());

        var turningOn = voice.SetWakeWordEnabledAsync(true);
        // Must not deadlock while the slow load holds _loading.
        await voice.SetWakeWordEnabledAsync(false).WaitAsync(LoadTimeout);

        loaded.SetResult(new CountingRecognizer(() => Interlocked.Increment(ref disposes)));
        await turningOn.WaitAsync(LoadTimeout);

        Assert.False(voice.IsModelLoaded);
        Assert.Equal(1, disposes);
    }

    [Theory]
    [InlineData(SpokenLanguages.Automatic, "en-US", "US", "", SpokenLanguages.English)]
    [InlineData(SpokenLanguages.Automatic, "en-GB,en", "", "", SpokenLanguages.English)]
    [InlineData(SpokenLanguages.Automatic, "en-US", "US", "Many", SpokenLanguages.Many)]         // The larger one is here already, and hears English too.
    [InlineData(SpokenLanguages.Automatic, "en-US,sv-SE", "US", "", SpokenLanguages.Swedish)]    // A Swedish keyboard, or Swedish as another language.
    [InlineData(SpokenLanguages.Automatic, "en-US,en", "SE", "", SpokenLanguages.Swedish)]
    [InlineData(SpokenLanguages.Automatic, "en-US,en-SE", "", "", SpokenLanguages.Swedish)]      // English words, Swedish dates.
    [InlineData(SpokenLanguages.Automatic, "sv-SE", "SE", "Many", SpokenLanguages.Many)]         // It goes on hearing until the better one is here.
    [InlineData(SpokenLanguages.Automatic, "sv-SE", "SE", "Many,Swedish", SpokenLanguages.Swedish)]
    [InlineData(SpokenLanguages.Automatic, "sv-SE,de-DE", "SE", "", SpokenLanguages.Many)]
    [InlineData(SpokenLanguages.Automatic, "sv-FI", "FI", "", SpokenLanguages.Many)]             // Finnish may be spoken as well.
    [InlineData(SpokenLanguages.Automatic, "da-DK", "DK", "", SpokenLanguages.Many)]
    [InlineData(SpokenLanguages.Automatic, "en-US,en-150", "", "", SpokenLanguages.Many)]        // English (Europe).
    [InlineData(SpokenLanguages.Automatic, "en-US,ja-JP", "JP", "", SpokenLanguages.English)]    // None of them hears Japanese.
    [InlineData(SpokenLanguages.Automatic, "", "", "", SpokenLanguages.Many)]                    // Nothing is known, so nothing is left out.
    [InlineData(SpokenLanguages.English, "sv-SE", "SE", "Many", SpokenLanguages.English)]
    [InlineData(SpokenLanguages.Swedish, "en-US", "US", "Many", SpokenLanguages.Swedish)]
    [InlineData(SpokenLanguages.Many, "en-US", "US", "", SpokenLanguages.Many)]
    public void NobodyFetchesMore_ThanWhatHearsThemBest(SpokenLanguages chosen, string languages, string country, string here, SpokenLanguages expected) =>
        Assert.Same(expected switch { SpokenLanguages.English => SpeechModel.English, SpokenLanguages.Swedish => SpeechModel.Swedish, _ => SpeechModel.Many },
            SpeechModel.For(chosen, new LanguagesInUse(languages.Split(',', StringSplitOptions.RemoveEmptyEntries), country.Split(',', StringSplitOptions.RemoveEmptyEntries)), here.Contains("Many"), here.Contains("Swedish")));

    [Theory]
    [InlineData("0409:0000041D", "sv-SE")]
    [InlineData("0409:00020409", "en-US")]
    [InlineData("1009:00011009", "fr-CA")]
    [InlineData("0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}", "")]
    [InlineData("CachedLanguageName", "")]
    public void AKeyboard_TellsItsLanguage(string value, string expected) => Assert.Equal(expected, Windfall.Daemon.UserLanguages.LanguageOfKeyboard(value));

    [Fact]
    public void WhatWindowsKnows_IsFound()
    {
        var person = Windfall.Daemon.UserLanguages.InWindows;
        Assert.NotEmpty(person.Languages);
        if (Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Control Panel\International\Geo", "Name", null) is string { Length: 2 } country) Assert.Equal([country], person.Countries);
    }

    [Fact]
    public async Task AnotherSpeechModel_TakesTheOldOnesPlace_WhileTheVoiceIsOn()
    {
        if (_tts is null) return;
        var (loads, disposes) = (0, 0);
        var model = SpeechModel.Many;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: true,
            loadRecognizer: (_, _) => { Interlocked.Increment(ref loads); return Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => Interlocked.Increment(ref disposes))); },
            openMic: () => new FeedingMic()) { Model = () => model };

        await voice.SetWakeWordEnabledAsync(true);
        // The same one under another name is no change.
        await voice.ChangeModelAsync();
        Assert.Equal((1, 0), (loads, disposes));

        model = SpeechModel.English;
        await voice.ChangeModelAsync();
        Assert.True(voice.IsModelLoaded);
        Assert.Equal((2, 1), (loads, disposes));

        // With the voice off there is nothing to make ready.
        await voice.SetWakeWordEnabledAsync(false);
        model = SpeechModel.Many;
        await voice.ChangeModelAsync();
        Assert.False(voice.IsModelLoaded);
        Assert.Equal((2, 2), (loads, disposes));
    }

    [Fact]
    public async Task WhileAnotherSpeechModelIsFetched_TheOldOneGoesOnHearing_AndAChangeOfMindStopsIt()
    {
        if (_tts is null) return;
        var (loads, fetches, stopped) = (0, 0, 0);
        var model = SpeechModel.English;
        var trouble = new List<string>();
        Func<CancellationToken, Task> fetch = async ct =>
        {
            try { await Task.Delay(Timeout.Infinite, ct); }
            finally { Interlocked.Increment(ref stopped); }
        };
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: true,
            loadRecognizer: (_, _) => { Interlocked.Increment(ref loads); return Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => { })); },
            openMic: () => new FeedingMic(),
            isModelOnDisk: () => model == SpeechModel.English,
            fetchModel: (_, ct) => { Interlocked.Increment(ref fetches); return fetch(ct); }) { Model = () => model };
        voice.Trouble += trouble.Add;
        await voice.SetWakeWordEnabledAsync(true);

        model = SpeechModel.Many;
        var change = voice.ChangeModelAsync();
        Assert.True(SpinWait.SpinUntil(() => Volatile.Read(ref fetches) == 1, 4000));
        Assert.True(voice.IsModelLoaded && voice.IsHearing);

        // Back to the one that is here: nobody waits for the other.
        model = SpeechModel.English;
        await voice.ChangeModelAsync().WaitAsync(TimeSpan.FromSeconds(4));
        await change.WaitAsync(TimeSpan.FromSeconds(4));
        Assert.True(voice.IsModelLoaded && voice.IsHearing);
        Assert.Equal((1, 1), (loads, stopped));
        Assert.Empty(trouble);

        // Without a network the old one stays, and the user is told.
        model = SpeechModel.Many;
        fetch = _ => Task.FromException(new TimeoutException());
        await voice.ChangeModelAsync().WaitAsync(TimeSpan.FromSeconds(4));
        Assert.True(voice.IsModelLoaded && voice.IsHearing && voice.IsWithEarlierModel);
        Assert.Contains("internet", Assert.Single(trouble), StringComparison.Ordinal);

        // The voice is turned off while it is fetched: that ends too, and the old one is not what is met the next time.
        fetch = ct => Task.Delay(Timeout.Infinite, ct);
        var told = 0;
        voice.Preparing += _ => Interlocked.Increment(ref told);
        change = voice.ChangeModelAsync();
        Assert.True(SpinWait.SpinUntil(() => Volatile.Read(ref fetches) == 3, 4000));
        await voice.SetWakeWordEnabledAsync(false);
        await change.WaitAsync(TimeSpan.FromSeconds(4));
        Assert.False(voice.IsModelLoaded);
        Assert.Equal(1, told);
    }

    [Fact]
    public async Task WhenTheOtherSpeechModelDoesNotStart_TheMicrophoneIsNotLeftOpen()
    {
        if (_tts is null) return;
        var model = SpeechModel.English;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: true,
            loadRecognizer: (_, _) => model == SpeechModel.Many ? Task.FromException<ISpeechRecognizer>(new InvalidOperationException("damaged")) : Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => { })),
            openMic: () => new FeedingMic()) { Model = () => model };
        await voice.SetWakeWordEnabledAsync(true);
        Assert.True(voice.IsHearing);

        model = SpeechModel.Many;
        await voice.ChangeModelAsync();
        Assert.False(voice.IsHearing);
    }

    [Fact]
    public async Task AModelThatWorks_OpensTheMicrophone_AfterOneThatCouldNotBeFetched()
    {
        if (_tts is null) return;
        var model = SpeechModel.Many;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: true,
            loadRecognizer: (_, _) => model == SpeechModel.Many ? Task.FromException<ISpeechRecognizer>(new IOException("Voice needs 871 MB of free disk space.")) : Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => { })),
            openMic: () => new FeedingMic()) { Model = () => model };
        await voice.SetWakeWordEnabledAsync(true);
        Assert.False(voice.IsHearing);

        model = SpeechModel.English;
        await voice.ChangeModelAsync();
        Assert.True(voice.IsHearing);
    }

    [Fact]
    public async Task WithWakeWordOff_IdleTimerUnloadsSpeechModelAfterPause()
    {
        if (_tts is null) return;
        var disposes = 0;
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: false,
            loadRecognizer: (_, _) => Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => Interlocked.Increment(ref disposes))),
            openMic: () => new FeedingMic())
        {
            EndAfterSilence = TimeSpan.Zero,
            UnloadAfterIdle = TimeSpan.FromMilliseconds(250)
        };

        await voice.StartSessionAsync();
        Assert.True(voice.IsModelLoaded);
        voice.StopSession();

        // Wait up to 20 s for the 1 s idle timer tick past UnloadAfterIdle, leaving as soon as the model is gone.
        Assert.True(await WaitUntilAsync(() => !voice.IsModelLoaded, LoadTimeout), "Idle timer did not unload the speech model within 20 s.");
        // It is out of use a moment before it has been thrown away.
        Assert.True(await WaitUntilAsync(() => Volatile.Read(ref disposes) == 1, LoadTimeout), $"Thrown away {disposes} times.");
    }

    [Fact]
    public async Task StartSessionAfterUnload_OpensMicImmediatelyAndBuffersSpeechUntilReloadFinishes()
    {
        if (_tts is null) return;
        var loaded = new TaskCompletionSource<ISpeechRecognizer>(TaskCreationOptions.RunContinuationsAsynchronously);
        FeedingMic? mic = null;
        var levels = 0;

        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: false,
            loadRecognizer: (_, _) => loaded.Task,
            openMic: () => mic = new FeedingMic(),
            isModelOnDisk: () => true)
        {
            EndAfterSilence = TimeSpan.Zero
        };
        voice.LevelChanged += _ => Interlocked.Increment(ref levels);

        var starting = voice.StartSessionAsync();

        // Mic and session must become active before the blocked model reload finishes.
        Assert.True(await WaitUntilAsync(() => voice.IsSessionActive, LoadTimeout), "Session did not become active while model reload was still blocked.");
        Assert.False(starting.IsCompleted);
        Assert.NotNull(mic);
        Assert.True(mic!.IsRecording);

        // Feed audio while the speech model is still reloading; mic meter must respond and samples must buffer without throwing.
        var tone = new short[512];
        for (var i = 0; i < tone.Length; i++)
            tone[i] = (short)(Math.Sin(i * 0.15) * 12000);
        for (var c = 0; c < 15; c++)
            mic.PushSamples(tone);
        Assert.True(levels > 0);

        // Complete the reload and verify the session stays active and ready.
        loaded.SetResult(new CountingRecognizer(() => { }));
        await starting.WaitAsync(LoadTimeout);
        Assert.True(voice.IsModelLoaded);
        Assert.True(voice.IsSessionActive);

        voice.StopSession();
        Assert.False(mic.IsRecording);
    }

    [Fact]
    public async Task StoppingSessionDuringBufferedReload_ClosesMicAndDisposesLoadedModel()
    {
        if (_tts is null) return;
        var loaded = new TaskCompletionSource<ISpeechRecognizer>(TaskCreationOptions.RunContinuationsAsynchronously);
        FeedingMic? mic = null;
        var disposes = 0;

        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: false,
            loadRecognizer: (_, _) => loaded.Task,
            openMic: () => mic = new FeedingMic(),
            isModelOnDisk: () => true);

        var starting = voice.StartSessionAsync();
        Assert.True(await WaitUntilAsync(() => voice.IsSessionActive, LoadTimeout), "Session did not become active during buffered reload.");
        Assert.False(starting.IsCompleted);

        // User cancels Ctrl+Space before the 2.2s reload finishes.
        voice.StopSession();
        Assert.False(voice.IsSessionActive);
        Assert.False(mic!.IsRecording);

        loaded.SetResult(new CountingRecognizer(() => Interlocked.Increment(ref disposes)));
        await starting.WaitAsync(LoadTimeout);

        Assert.False(voice.IsModelLoaded);
        Assert.Equal(1, disposes);
    }
}
