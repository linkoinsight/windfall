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
    [InlineData(SpokenLanguages.Automatic, "en-US", false, true)]
    [InlineData(SpokenLanguages.Automatic, "en-GB,en", false, true)]
    [InlineData(SpokenLanguages.Automatic, "en-US", true, false)]        // The larger one is here already, and hears English too.
    [InlineData(SpokenLanguages.Automatic, "en-US,sv-SE", false, false)]
    [InlineData(SpokenLanguages.Automatic, "", false, false)]            // Nothing is known, so nothing is left out.
    [InlineData(SpokenLanguages.English, "sv-SE", true, true)]
    [InlineData(SpokenLanguages.Many, "en-US", false, false)]
    public void WhoOnlySpeaksEnglish_GetsTheSmallModel(SpokenLanguages chosen, string languages, bool hasMany, bool isSmall) =>
        Assert.Equal(isSmall ? SpeechModel.English : SpeechModel.Many, SpeechModel.For(chosen, languages.Split(',', StringSplitOptions.RemoveEmptyEntries), hasMany));

    [Fact]
    public async Task AnotherSpeechModel_TakesTheOldOnesPlace_WhileTheVoiceIsOn()
    {
        if (_tts is null) return;
        var (loads, disposes) = (0, 0);
        using var voice = new VoiceSessionController(
            _tts,
            new WakePhrase("Hey Windfall"),
            enableWakeWord: true,
            loadRecognizer: (_, _) => { Interlocked.Increment(ref loads); return Task.FromResult<ISpeechRecognizer>(new CountingRecognizer(() => Interlocked.Increment(ref disposes))); },
            openMic: () => new FeedingMic());

        await voice.SetWakeWordEnabledAsync(true);
        await voice.ChangeModelAsync();
        Assert.True(voice.IsModelLoaded);
        Assert.Equal((2, 1), (loads, disposes));

        // With the voice off there is nothing to make ready.
        await voice.SetWakeWordEnabledAsync(false);
        await voice.ChangeModelAsync();
        Assert.False(voice.IsModelLoaded);
        Assert.Equal((2, 2), (loads, disposes));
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
