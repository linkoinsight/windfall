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
    private volatile bool _isHeard;

    public NaturalVoice() => _rests = new Timer(_ => { lock (_using) Close(); });

    /// <summary>True while there is something to hear: not while it is still being made, and not once it has been stopped, for whoever stops it may speak at once.</summary>
    public bool IsHeard => _isHeard && Volatile.Read(ref _saying) is not null;

    /// <summary>It is here, and has learned the letters of this text. Those of Chinese it only reads as Japanese.</summary>
    public static bool CanSay(string text) => SpeechModel.Voice.IsHere && HasLearned(text);

    internal static bool HasLearned(string text) => !OtherLetters().IsMatch(text) || Kana().IsMatch(text);

    /// <summary>So that the first answer does not have to wait for it.</summary>
    public void GetReady() => Task.Run(() => { lock (_using) Open(); });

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
        if (ct.IsCancellationRequested) return;
        try
        {
            var tts = Open();
            var how = new OfflineTtsGenerationConfig { Sid = 0, NumSteps = 5, Speed = 1.05f };
            how.Extra["lang"] = "na";
            var sound = new BufferedWaveProvider(WaveFormat.CreateIeeeFloatWaveFormat(tts.SampleRate, 1)) { BufferDuration = TimeSpan.FromSeconds(60) };
            using var player = new WaveOutEvent();
            player.Init(sound);
            using var stops = ct.Register(player.Stop);
            // The first words are heard while the rest is being made, which takes a fifth of the time it takes to say it.
            foreach (var piece in Pieces(text))
            {
                var made = tts.GenerateWithConfig(piece, how, null!);
                var bytes = MemoryMarshal.AsBytes(made.Samples.AsSpan()).ToArray();
                made.Dispose();
                while (sound.BufferedBytes > 0 && sound.BufferedBytes + bytes.Length > sound.BufferLength) if (ct.WaitHandle.WaitOne(50)) return;
                if (ct.IsCancellationRequested) return;
                sound.AddSamples(bytes, 0, Math.Min(bytes.Length, sound.BufferLength));
                _isHeard = true;
                player.Play();
            }
            while (sound.BufferedBytes > 0) if (ct.WaitHandle.WaitOne(50)) return;
            // What the sound card has been given already.
            ct.WaitHandle.WaitOne(player.DesiredLatency);
        }
        catch (Exception ex) when (ex is NAudio.MmException or InvalidOperationException) { /* Nothing to hear it with. It is always shown too. */ }
        finally { _isHeard = false; }
    }

    /// <summary>A sentence at a time, and very short ones together with the next, which sounds better.</summary>
    internal static IEnumerable<string> Pieces(string text)
    {
        var piece = "";
        foreach (var part in Sentences().Split(text))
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
        Stop();
        _rests.Dispose();
        lock (_using) Close();
    }

    // Not at "3 p.m. and".
    [GeneratedRegex(@"(?<=[.!?…。！？])\s+(?!\p{Ll})|\n+")]
    private static partial Regex Sentences();

    [GeneratedRegex(@"[\p{L}-[A-Za-z\u00AA-\u052F\u0600-\u06FF\u0900-\u097F\u1E00-\u1FFF\u3040-\u30FF\uAC00-\uD7A3]]")]
    private static partial Regex OtherLetters();

    [GeneratedRegex(@"[\u3040-\u30FF]")]
    private static partial Regex Kana();
}
