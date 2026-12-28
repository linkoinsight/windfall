using System.Diagnostics;
using System.IO;
using NAudio.Wave;
using Windfall.Audio;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.FastPath;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Native.Hooks;
using Windfall.Native.Uia;
using Xunit;

namespace Windfall.Tests;

/// <summary>Holding the talk keys: what is said until they come up is one text for the field, and nothing in it is a command.</summary>
public sealed class HoldToWriteTests : IDisposable
{
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(20);
    private readonly LocalTtsEngine? _tts;

    public HoldToWriteTests()
    {
        // A computer without a voice of its own can not start one.
        try { _tts = new LocalTtsEngine { Enabled = false }; }
        catch (Exception ex) when (ex is PlatformNotSupportedException or InvalidOperationException or System.Runtime.InteropServices.COMException) { }
    }

    public void Dispose() => _tts?.Dispose();

    /// <summary>Tells how long the sound was that it was given, in tenths of a second.</summary>
    private sealed class Measuring(Func<int, string> says) : ISpeechRecognizer
    {
        public string Recognize(float[] samples) => says(samples.Length / 1600);
        public void Dispose() { }
    }

    private sealed class Mic : IWaveIn
    {
        private int _at;
        public WaveFormat WaveFormat { get; set; } = new(16000, 16, 1);
        public event EventHandler<WaveInEventArgs>? DataAvailable;
        public event EventHandler<StoppedEventArgs>? RecordingStopped { add { } remove { } }
        public bool IsOpen { get; private set; }
        public void StartRecording() => IsOpen = true;
        public void StopRecording() => IsOpen = false;
        public void Dispose() => IsOpen = false;

        public void Quiet(double seconds) => Push(new short[(int)(seconds * 16000)]);

        /// <summary>Somebody says something. The detector of speech knows a voice from a tone, so it has to be a real one.</summary>
        public void Speech(double seconds, double loudness = 1)
        {
            var voice = Voice.Value;
            var said = new short[(int)(seconds * 16000)];
            for (var i = 0; i < said.Length; i++) said[i] = (short)(voice[_at++ % voice.Length] * loudness);
            Push(said);
        }

        private void Push(short[] sound)
        {
            for (var at = 0; at + 512 <= sound.Length; at += 512)
            {
                var bytes = new byte[1024];
                Buffer.BlockCopy(sound, at * 2, bytes, 0, 1024);
                DataAvailable?.Invoke(this, new WaveInEventArgs(bytes, 1024));
            }
        }
    }

    private static readonly Lazy<short[]> Voice = new(() =>
    {
        using var reader = new System.Speech.Synthesis.SpeechSynthesizer();
        using var sound = new MemoryStream();
        reader.SetOutputToAudioStream(sound, new System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, System.Speech.AudioFormat.AudioBitsPerSample.Sixteen, System.Speech.AudioFormat.AudioChannel.Mono));
        reader.Speak("nine hundred and ninety nine more men may run along the river every morning in November");
        var samples = System.Runtime.InteropServices.MemoryMarshal.Cast<byte, short>(sound.ToArray());
        // Without the silence it begins and ends with.
        var (first, last) = (0, samples.Length - 1);
        while (first < last && Math.Abs((int)samples[first]) < 1500) first++;
        while (last > first && Math.Abs((int)samples[last]) < 1500) last--;
        return samples[first..last].ToArray();
    });

    private (VoiceSessionController Voice, Func<Mic> Mic, List<string> Asked) Listening(Task<ISpeechRecognizer> loaded)
    {
        Mic? mic = null;
        var asked = new List<string>();
        var voice = new VoiceSessionController(_tts!, new WakePhrase("Hey Windfall"), enableWakeWord: false, (_, _) => loaded, () => mic = new Mic(), () => true);
        voice.UtteranceRecognized += said => { lock (asked) asked.Add(said.Transcript); };
        return (voice, () => mic!, asked);
    }

    [Fact]
    public async Task WhatIsSaidWhileTheKeysAreHeld_IsOneText_HoweverLongThePauses()
    {
        if (_tts is null) return;
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => $"{tenths}")));
        using var _ = voice;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: true);
        mic().Speech(1.5);
        mic().Quiet(2);
        mic().Speech(1.5);
        letGo.SetResult(true);

        // Both of them and the pause between, in one go. Cut at the pause there would be two, with a full stop between them.
        Assert.InRange(int.Parse((await hearing.WaitAsync(Patience))!), 45, 56);
        Assert.Empty(asked);
        Assert.False(voice.IsSessionActive || mic().IsOpen);
    }

    [Fact]
    public async Task AStopWord_IsOnlyAWord_WhileTheKeysAreHeld()
    {
        if (_tts is null) return;
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(_ => "Stop.")));
        using var _ = voice;
        var stops = 0;
        voice.LocalStopWordTriggered += _ => stops++;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: false);
        mic().Speech(1);
        mic().Quiet(1);
        letGo.SetResult(true);

        Assert.Equal("Stop.", await hearing.WaitAsync(Patience));
        Assert.Equal((0, 0), (stops, asked.Count));
        // The conversation they were in goes on, and there it is a command again.
        Assert.True(voice.IsSessionActive);
        mic().Speech(1);
        mic().Quiet(1);
        Assert.True(SpinWait.SpinUntil(() => Volatile.Read(ref stops) == 1, Patience));
    }

    /// <summary>It may still come for a moment after the keys are let go. How long that takes is up to the computer.</summary>
    private static async Task TheLastWordIsIn(VoiceSessionController voice)
    {
        for (var end = DateTime.UtcNow + Patience; !voice.IsHeldOver && DateTime.UtcNow < end;) await Task.Delay(20);
        Assert.True(voice.IsHeldOver);
    }

    [Fact]
    public async Task WhatIsSaidBeforeTheSpeechModelIsAwake_IsWrittenToo_AndNothingFromAfterwards()
    {
        if (_tts is null) return;
        var loaded = new TaskCompletionSource<ISpeechRecognizer>(TaskCreationOptions.RunContinuationsAsynchronously);
        var (voice, mic, _) = Listening(loaded.Task);
        using var owned = voice;
        var starting = voice.StartSessionAsync();
        Assert.True(SpinWait.SpinUntil(() => voice.IsSessionActive, Patience));
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: true);
        mic().Speech(1.5);
        letGo.SetResult(true);
        await TheLastWordIsIn(voice);
        mic().Speech(4);
        loaded.SetResult(new Measuring(tenths => $"{tenths}"));

        Assert.InRange(int.Parse((await hearing.WaitAsync(Patience))!), 10, 20);
        await starting.WaitAsync(Patience);
        Assert.False(voice.IsSessionActive);
    }

    [Fact]
    public async Task NothingSaid_IsNoText_AndComesAtOnce()
    {
        if (_tts is null) return;
        var (voice, mic, _) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(_ => "Thank you.")));
        using var owned = voice;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: true);
        mic().Quiet(3);
        letGo.SetResult(true);
        var clock = Stopwatch.StartNew();
        Assert.Equal("", await hearing.WaitAsync(Patience));
        Assert.True(clock.Elapsed < TimeSpan.FromSeconds(5));
    }

    [Fact]
    public async Task TheVoiceThatCouldNotBeMadeReady_IsNoText()
    {
        if (_tts is null) return;
        var (voice, _, _) = Listening(Task.FromException<ISpeechRecognizer>(new InvalidOperationException("broken")));
        using var owned = voice;
        await voice.StartSessionAsync();
        Assert.Null(await voice.HearUntilAsync(Task.FromResult(true), thenStop: true).WaitAsync(Patience));
        Assert.False(voice.IsSessionActive);
    }

    [Fact]
    public async Task WhatIsDropped_ComesToNothing_AndWhatIsSaidMeanwhileIsNoCommand()
    {
        if (_tts is null) return;
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => $"{tenths}")));
        using var owned = voice;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: false);
        mic().Speech(1.5);
        letGo.SetResult(false);
        Assert.Null(await hearing.WaitAsync(Patience));

        // The conversation goes on with what is said from here, and nothing from before is in it.
        Assert.True(voice.IsSessionActive);
        mic().Speech(1);
        mic().Quiet(1);
        Assert.True(SpinWait.SpinUntil(() => { lock (asked) return asked.Count == 1; }, Patience));
        Assert.InRange(int.Parse(asked[0]), 8, 22);
    }

    [Fact]
    public async Task WhatIsSaidWhileTheWordsAreFound_IsNotListenedTo()
    {
        if (_tts is null) return;
        using var finds = new ManualResetEventSlim();
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => { finds.Wait(Patience); return $"{tenths}"; })));
        using var owned = voice;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: false);
        mic().Speech(1.5);
        letGo.SetResult(true);
        await TheLastWordIsIn(voice);
        mic().Speech(1);
        mic().Quiet(1);
        finds.Set();
        Assert.InRange(int.Parse((await hearing.WaitAsync(Patience))!), 10, 20);
        await Task.Delay(300);
        Assert.Empty(asked);
    }

    [Fact]
    public async Task WhatWasSaidBeforeTheKeysWerePressed_IsNeitherWrittenNorDone()
    {
        if (_tts is null) return;
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => $"{tenths}")));
        using var owned = voice;
        await voice.StartSessionAsync();
        mic().Speech(3);
        voice.ForgetSound();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: false);
        mic().Quiet(0.5);
        mic().Speech(1);
        letGo.SetResult(true);
        Assert.InRange(int.Parse((await hearing.WaitAsync(Patience))!), 5, 18);
        await Task.Delay(300);
        Assert.Empty(asked);
    }

    [Fact]
    public async Task WhatIsBeingRecognised_WhenTheKeysArePressed_IsNotDoneEither()
    {
        if (_tts is null) return;
        using var finds = new ManualResetEventSlim();
        using var began = new ManualResetEventSlim();
        var (voice, mic, asked) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => { began.Set(); finds.Wait(Patience); return $"{tenths}"; })));
        using var owned = voice;
        await voice.StartSessionAsync();
        mic().Speech(2);
        mic().Quiet(2);
        Assert.True(began.Wait(Patience));
        voice.ForgetSound();
        finds.Set();
        await Task.Delay(400);
        Assert.Empty(asked);
    }

    [Fact]
    public async Task WordsSaidSoftly_AfterSomethingLoud_AreNotLost()
    {
        if (_tts is null) return;
        var (voice, mic, _) = Listening(Task.FromResult<ISpeechRecognizer>(new Measuring(tenths => $"{tenths}")));
        using var owned = voice;
        await voice.StartSessionAsync();
        var letGo = new TaskCompletionSource<bool>();
        var hearing = voice.HearUntilAsync(letGo.Task, thenStop: true);
        mic().Speech(1.5);
        mic().Quiet(1);
        // Long enough for what was heard until the pause to have been recognised.
        await Task.Delay(300);
        mic().Speech(1.5, 0.1);
        letGo.SetResult(true);
        Assert.InRange(int.Parse((await hearing.WaitAsync(Patience))!), 35, 45);
    }

    [Fact]
    public void TheKeysThatGoWithIt_AreTheOnlyOnesThatCount()
    {
        var talk = Shortcut.Parse("Ctrl+Shift+Space")!;
        Assert.True(talk.Has(talk.Key) && talk.Has(0xA2) && talk.Has(0xA1));
        Assert.False(talk.Has(0xA4) || talk.Has(0x5B) || talk.Has('A'));
        Assert.True(talk.IsHeldDown(k => k is 0x11 or 0x10));
        Assert.False(talk.IsHeldDown(k => k is 0x11));
        // Nothing tells about an F-key alone but Windows repeating it.
        Assert.Null(Shortcut.Parse("F9")!.IsHeldDown(_ => false));
        Assert.False(Shortcut.Parse("F9")!.Has(0x11));
    }

    private static readonly DictationTarget Letter = new(100, "42.1", "Edit", "body", "Letter");

    [Fact]
    public void ItIsWritten_OnlyWhereTheCursorWasAndStillIs()
    {
        Assert.Equal("Stop dictating.", Letter.TextFor("Stop dictating.", Letter));
        Assert.Null(Letter.TextFor("Hello.", null));
        Assert.Null(Letter.TextFor("Hello.", Letter with { WindowHandle = 200 }));
        Assert.Null(Letter.TextFor("Hello.", Letter with { RuntimeKey = "42.2" }));
        Assert.Null((Letter with { IsPassword = true }).TextFor("Hello.", Letter));
        Assert.Null((Letter with { TakesText = false }).TextFor("Hello.", Letter with { TakesText = false }));
        Assert.False(new DictationSession().Start(Letter with { TakesText = false }));
        Assert.Null(Letter.TextFor("  ", Letter));
    }

    [Theory]
    [InlineData('a', true)]
    [InlineData('ö', true)]
    [InlineData('.', true)]
    [InlineData(')', true)]
    [InlineData(' ', false)]
    [InlineData('\n', false)]
    [InlineData('(', false)]
    [InlineData('"', false)]
    [InlineData('/', false)]
    [InlineData('\uFFFC', false)]
    public void ASentenceAfterAnother_GetsASpaceBetween(char before, bool needsSpace)
    {
        Assert.Equal(needsSpace, DictationTarget.NeedsSpaceAfter(before));
        Assert.Equal(needsSpace ? " Hello." : "Hello.", Letter.TextFor("Hello.", Letter with { IsAfterWord = DictationTarget.NeedsSpaceAfter(before) }));
    }

    [Theory]
    [InlineData("Edit", "", true)]
    [InlineData("Document", "", true)]
    [InlineData("Document", "RootWebArea", false)]
    [InlineData("ListItem", "", false)]
    [InlineData("Button", "", false)]
    [InlineData("DataItem", "", true)]   // A cell in Excel.
    [InlineData("Group", "", true)]      // Some pages and programs draw their fields themselves.
    [InlineData("Pane", "", true)]
    public void LettersAreNotSent_WhereTheyAreCommands(string kind, string id, bool mayTakeText) =>
        Assert.Equal(mayTakeText, LiveElementReader.MayTakeText(new UiElementNode(1, kind, "", id, null, default, true, true, false, false, 0, null)));
}
