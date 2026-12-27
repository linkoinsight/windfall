using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using NAudio.Wave;
using SherpaOnnx;
using Windfall.Audio.Stt;

namespace Windfall.Audio.Tts;

/// <summary>Speaks in a voice made on this computer. It finds out by itself which of its 31 languages a text is in.</summary>
internal sealed partial class NaturalVoice : IDisposable
{
    // It takes about 400 MB of memory, and two seconds to begin with.
    private static readonly TimeSpan Rests = TimeSpan.FromMinutes(5);

    private readonly object _using = new();
    private readonly Timer _rests;
    private OfflineTts? _tts;
    private CancellationTokenSource? _saying;
    private volatile bool _isHeard, _disposed;

    public NaturalVoice() => _rests = new Timer(_ => { lock (_using) Close(); });

    /// <summary>True while there is something to hear: not while it is still being made, and not once it has been stopped, for whoever stops it may speak at once.</summary>
    public bool IsHeard => _isHeard && Volatile.Read(ref _saying) is not null;

    /// <summary>It is here, and has learned the letters of this text. Those of Chinese it only reads as Japanese.</summary>
    public static bool CanSay(string text) => SpeechModel.Voice.IsHere && HasLearned(text);

    internal static bool HasLearned(string text) => !OtherLetters().IsMatch(text) || Kana().IsMatch(text);

    /// <summary>So that the first answer does not have to wait for it.</summary>
    public void GetReady() => Task.Run(() => { lock (_using) if (!_disposed) Open(); });

    /// <summary>Says this in place of what it was saying.</summary>
    public void Say(string text)
    {
        var saying = new CancellationTokenSource();
        Interlocked.Exchange(ref _saying, saying)?.Cancel();
        Task.Run(() => { lock (_using) Say(text, saying.Token); });
    }

    public void Stop() => Interlocked.Exchange(ref _saying, null)?.Cancel();

    private void Say(string text, CancellationToken ct)
    {
        if (_disposed || ct.IsCancellationRequested) return;
        try
        {
            var tts = Open();
            var how = new OfflineTtsGenerationConfig { Sid = 0, NumSteps = 5, Speed = 1.05f };
            how.Extra["lang"] = "na";
            var sound = new BufferedWaveProvider(WaveFormat.CreateIeeeFloatWaveFormat(tts.SampleRate, 1)) { BufferDuration = TimeSpan.FromSeconds(60) };
            using var player = new WaveOutEvent();
            player.Init(sound);
            using var stops = ct.Register(() => Quiet(player));
            // It also ends when the headphones are pulled out, and then what is left of the sound stays where it is.
            bool GoesOn() => !ct.IsCancellationRequested && player.PlaybackState == PlaybackState.Playing;
            var isBegun = false;
            // The first words are heard while the rest is being made, which takes a fifth of the time it takes to say it.
            foreach (var piece in Pieces(text))
            {
                if (ct.IsCancellationRequested) return;
                var made = tts.GenerateWithConfig(piece, how, null!);
                var bytes = MemoryMarshal.AsBytes(made.Samples.AsSpan()).ToArray();
                made.Dispose();
                for (; sound.BufferedBytes > 0 && sound.BufferedBytes + bytes.Length > sound.BufferLength; Thread.Sleep(50)) if (!GoesOn()) return;
                sound.AddSamples(bytes, 0, Math.Min(bytes.Length, sound.BufferLength));
                if (isBegun && !GoesOn()) return;
                if (isBegun) continue;
                // Whoever has stopped it meanwhile is not to hear it begin.
                lock (player)
                {
                    if (ct.IsCancellationRequested) return;
                    isBegun = _isHeard = true;
                    player.Play();
                }
            }
            for (; sound.BufferedBytes > 0; Thread.Sleep(50)) if (!GoesOn()) return;
            // What the sound card has been given already.
            if (isBegun) Thread.Sleep(player.DesiredLatency);
        }
        catch (Exception ex) when (ex is NAudio.MmException or InvalidOperationException) { /* Nothing to hear it with. It is always shown too. */ }
        finally { _isHeard = false; }
    }

    private static void Quiet(WaveOutEvent player)
    {
        try { lock (player) player.Stop(); }
        catch (Exception ex) when (ex is NAudio.MmException or InvalidOperationException) { /* What it was played on is gone. */ }
    }

    /// <summary>A sentence at a time, and very short ones together with the next, which sounds better.</summary>
    internal static IEnumerable<string> Pieces(string text)
    {
        var piece = "";
        foreach (var part in Sentences().Split(text.ReplaceLineEndings("\n")))
        {
            var sentence = part.Trim('•', ' ', '\t');
            if (!sentence.Any(char.IsLetterOrDigit)) continue;
            // The lines of a list have no full stop, and would run into each other.
            if (char.IsLetterOrDigit(sentence[^1]) || sentence[^1] == ')') sentence += ".";
            piece = piece.Length == 0 ? sentence : $"{piece} {sentence}";
            if (piece.Length < 40) continue;
            yield return piece;
            piece = "";
        }
        if (piece.Length > 0) yield return piece;
    }

    private OfflineTts Open()
    {
        _rests.Change(Rests, Timeout.InfiniteTimeSpan);
        if (_tts is not null) return _tts;
        string At(string name) => Path.Combine(SpeechModel.Voice.Folder, name);
        var config = new OfflineTtsConfig();
        config.Model.Supertonic.DurationPredictor = At("duration_predictor.int8.onnx");
        config.Model.Supertonic.TextEncoder = At("text_encoder.int8.onnx");
        config.Model.Supertonic.VectorEstimator = At("vector_estimator.int8.onnx");
        config.Model.Supertonic.Vocoder = At("vocoder.int8.onnx");
        config.Model.Supertonic.TtsJson = At("tts.json");
        config.Model.Supertonic.UnicodeIndexer = At("unicode_indexer.bin");
        config.Model.Supertonic.VoiceStyle = At("voice.bin");
        config.Model.NumThreads = 2;
        return _tts = new OfflineTts(config);
    }

    private void Close()
    {
        _tts?.Dispose();
        _tts = null;
    }

    public void Dispose()
    {
        _disposed = true;
        Stop();
        _rests.Dispose();
        // In the middle of a sentence it cannot be closed, and nobody is to wait for that when Windfall ends.
        if (!Monitor.TryEnter(_using, TimeSpan.FromSeconds(1))) return;
        try { Close(); }
        finally { Monitor.Exit(_using); }
    }

    // Not at "3 p.m. and".
    [GeneratedRegex(@"(?<=[.!?…؟।])(?>\s+)(?!\p{Ll})|(?<=[。！？])|\n+")]
    private static partial Regex Sentences();

    [GeneratedRegex(@"[\p{L}-[A-Za-z\u00AA-\u052F\u0600-\u06FF\u0900-\u097F\u1E00-\u1FFF\u3040-\u30FF\uAC00-\uD7A3]]")]
    private static partial Regex OtherLetters();

    [GeneratedRegex(@"[\u3040-\u30FF]")]
    private static partial Regex Kana();
}
