using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using SherpaOnnx;
using Windfall.Core.Languages;

namespace Windfall.Audio.Stt;

public interface ISpeechRecognizer : IDisposable
{
    /// <summary>The words in a piece of 16 kHz sound, with capital letters and punctuation. Empty when there are none.</summary>
    string Recognize(float[] samples);

    /// <summary>The same, for those that take more trouble with what is going to be used.</summary>
    string Recognize(float[] samples, HeardFor what) => Recognize(samples);

    /// <summary>Somebody is about to speak.</summary>
    void GetReady() { }
}

/// <summary>What the words are needed for.</summary>
public enum HeardFor
{
    /// <summary>To find out whether it is the wake phrase. Everything said in the room is heard for this.</summary>
    WakePhrase,
    /// <summary>To be shown while the sentence goes on.</summary>
    Show,
    /// <summary>To do what is said.</summary>
    Use
}

/// <summary>
/// How the speech models use the processor. Threads that are out of work run on at full speed for a while, in case more comes, and Windfall listens all day in pieces of a
/// second or two. Told to rest instead they are as quick, for a third to a sixth of the processor time (December 2026).
/// </summary>
internal static class SpeechThreads
{
    private static readonly string RestFile = Path.Combine(AppContext.BaseDirectory, "Models", "threads-rest.txt");

    /// <summary>The library ends the whole program when it cannot open the file, so it is only told of one that is there.</summary>
    public static (string Provider, int Threads) For(int wanted) => File.Exists(RestFile) && CanBeRead(RestFile)
        ? ($"cpu:{RestFile}", Math.Clamp(Environment.ProcessorCount / 2, 1, wanted))
        : ("cpu", Math.Clamp(wanted / 2, 1, 2));

    // See app.manifest. Whatever else runs this code may not have it.
    private static bool CanBeRead(string path) => GetACP() == 65001 || path.All(char.IsAscii);

    [DllImport("kernel32.dll")]
    private static extern uint GetACP();
}

/// <summary>Turns speech into text on this computer. The language is found out from the speech itself.</summary>
public sealed partial class ParakeetRecognizer : ISpeechRecognizer
{
    private readonly OfflineRecognizer _recognizer;
    private readonly object _gate = new();
    private bool _disposed;

    /// <param name="threads">How many threads it works with at most.</param>
    public ParakeetRecognizer(string folder, int threads)
    {
        var config = new OfflineRecognizerConfig();
        config.ModelConfig.Transducer.Encoder = Path.Combine(folder, "encoder.int8.onnx");
        config.ModelConfig.Transducer.Decoder = Path.Combine(folder, "decoder.int8.onnx");
        config.ModelConfig.Transducer.Joiner = Path.Combine(folder, "joiner.int8.onnx");
        config.ModelConfig.Tokens = Path.Combine(folder, "tokens.txt");
        config.ModelConfig.ModelType = "nemo_transducer";
        (config.ModelConfig.Provider, config.ModelConfig.NumThreads) = SpeechThreads.For(threads);
        _recognizer = new OfflineRecognizer(config);
        // The first time takes longer than all later ones; better now than when somebody is waiting.
        Recognize(new float[16000]);
    }

    public string Recognize(float[] samples)
    {
        lock (_gate)
        {
            if (_disposed || samples.Length == 0) return string.Empty;
            using var stream = _recognizer.CreateStream();
            stream.AcceptWaveform(16000, samples);
            _recognizer.Decode(stream);
            return stream.Result.Text?.Trim() ?? string.Empty;
        }
    }

    /// <summary>The words, and how sure it is of each piece of them.</summary>
    public HeardWords Hear(float[] samples)
    {
        lock (_gate)
        {
            if (_disposed || samples.Length == 0) return HeardWords.None;
            using var stream = _recognizer.CreateStream();
            stream.AcceptWaveform(16000, samples);
            _recognizer.Decode(stream);
            // The library has it, and its own class for the result does not pass it on.
            var result = ResultAsJson(stream.Handle);
            try
            {
                var all = JsonNode.Parse(Marshal.PtrToStringUTF8(result) ?? "{}");
                return new HeardWords(all?["text"]?.ToString().Trim() ?? string.Empty,
                    [.. (all?["tokens"] as JsonArray ?? []).Zip(all?["ys_log_probs"] as JsonArray ?? [], (t, p) => (t!.ToString(), p!.GetValue<double>()))]);
            }
            finally { DestroyJson(result); }
        }
    }

    [LibraryImport("sherpa-onnx-c-api", EntryPoint = "SherpaOnnxGetOfflineStreamResultAsJson")]
    private static partial nint ResultAsJson(nint stream);

    [LibraryImport("sherpa-onnx-c-api", EntryPoint = "SherpaOnnxDestroyOfflineStreamResultJson")]
    private static partial void DestroyJson(nint json);

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
            _recognizer.Dispose();
        }
    }
}

/// <param name="Pieces">The pieces of words it is made of, and how sure the recogniser is of each: 0 at most, and the lower the less.</param>
public sealed record HeardWords(string Text, IReadOnlyList<(string Text, double Sureness)> Pieces)
{
    public static readonly HeardWords None = new(string.Empty, []);

    /// <summary>How sure it is of the end of what was said. One that knows a single language is not sure of what is said in another.</summary>
    public double SurenessOf(string end)
    {
        var (left, sum, count) = (end.Count(char.IsLetterOrDigit), 0.0, 0);
        for (var i = Pieces.Count - 1; i >= 0 && left > 0; i--)
        {
            sum += Pieces[i].Sureness;
            count++;
            left -= Pieces[i].Text.Count(char.IsLetterOrDigit);
        }
        return count == 0 ? double.NegativeInfinity : sum / count;
    }
}

/// <summary>One of OpenAI's Whisper models, trained further for a single language. It hears that one better than those that know many, and takes about a second.</summary>
public sealed class WhisperRecognizer : ISpeechRecognizer
{
    private readonly OfflineRecognizer _recognizer;
    private readonly Lock _gate = new();
    private bool _disposed;

    /// <param name="name">What its files are called before "-encoder.int8.onnx".</param>
    public WhisperRecognizer(string folder, string name, string language)
    {
        var config = new OfflineRecognizerConfig();
        config.ModelConfig.Whisper.Encoder = Path.Combine(folder, $"{name}-encoder.int8.onnx");
        config.ModelConfig.Whisper.Decoder = Path.Combine(folder, $"{name}-decoder.int8.onnx");
        config.ModelConfig.Whisper.Language = language;
        config.ModelConfig.Whisper.Task = "transcribe";
        // With more silence after it, a single word is heard several times.
        config.ModelConfig.Whisper.TailPaddings = -1;
        config.ModelConfig.Tokens = Path.Combine(folder, $"{name}-tokens.txt");
        (config.ModelConfig.Provider, config.ModelConfig.NumThreads) = SpeechThreads.For(4);
        _recognizer = new OfflineRecognizer(config);
        Recognize(new float[16000]);
    }

    public string Recognize(float[] samples)
    {
        // It hears half a minute at a time.
        var parts = new List<string>();
        for (var rest = samples.AsSpan(); rest.Length > 0;)
        {
            var end = rest.Length <= 28 * 16000 ? rest.Length : Quietest(rest, 18 * 16000, 28 * 16000);
            if (RecognizePart(rest[..end].ToArray()) is { Length: > 0 } text) parts.Add(text);
            rest = rest[end..];
        }
        return string.Join(' ', parts);
    }

    /// <summary>Where the quietest fifth of a second is, so that no word is cut in two.</summary>
    private static int Quietest(ReadOnlySpan<float> samples, int from, int to)
    {
        const int Window = 3200;
        var (best, least) = (to, float.MaxValue);
        for (var at = from; at + Window <= to; at += Window / 4)
        {
            var sum = 0f;
            foreach (var s in samples.Slice(at, Window)) sum += s * s;
            if (sum < least) (best, least) = (at + Window / 2, sum);
        }
        return best;
    }

    private string RecognizePart(float[] samples)
    {
        lock (_gate)
        {
            if (_disposed) return string.Empty;
            using var stream = _recognizer.CreateStream();
            // Left to itself it stops at six a second, which cuts off the end of what somebody says quickly.
            stream.SetOption("max_tokens_per_second", "25");
            stream.AcceptWaveform(16000, samples);
            _recognizer.Decode(stream);
            return stream.Result.Text?.Trim() ?? string.Empty;
        }
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
            _recognizer.Dispose();
        }
    }
}

/// <summary>
/// English and one more language. The small English one hears everything first, and knows by how sure it is whether it was English at all (FLEURS, December 2026: right for
/// 98 of 100 English sentences and 100 of 100 Swedish ones). Only when it was not does the other one listen, and it is only in the memory while somebody talks with Windfall.
/// </summary>
public sealed class TwoLanguagesRecognizer : ISpeechRecognizer
{
    private static readonly TimeSpan KeptFor = TimeSpan.FromMinutes(10);
    // How much more is said before the words on the screen are brought up to date. The other one takes too long to do it all the time.
    private const int ShowEvery = 2 * 16000;
    // Five names that were said came out between -0.14 and -0.20. Of 291 short pieces of Swedish, 6 in 100 were made into English words with more than this.
    private const double NameAtLeast = -0.25;

    private readonly Func<float[], HeardWords> _english;
    private readonly IDisposable? _owned;
    private readonly Func<ISpeechRecognizer> _open;
    private readonly Func<WakePhrase> _wakePhrase;
    private readonly Func<string, bool> _isName;
    private readonly Timer _rest;
    private readonly Lock _gate = new();
    private Task<ISpeechRecognizer>? _other;
    private long _wantedAtMs;
    private int _inUse;
    private bool _wasEnglish, _disposed;
    private (string Text, int At) _shown = (string.Empty, 0);

    public TwoLanguagesRecognizer(ParakeetRecognizer english, Func<ISpeechRecognizer> open, Func<WakePhrase> wakePhrase, Func<string, bool>? isName = null) : this(english.Hear, open, wakePhrase, isName) => _owned = english;

    /// <param name="open">Opens the one for the other language, when it is needed.</param>
    /// <param name="isName">Whether that is what the user calls something they have saved.</param>
    internal TwoLanguagesRecognizer(Func<float[], HeardWords> english, Func<ISpeechRecognizer> open, Func<WakePhrase> wakePhrase, Func<string, bool>? isName = null)
    {
        (_english, _open, _wakePhrase, _isName) = (english, open, wakePhrase, isName ?? (_ => false));
        _rest = new Timer(_ => LetGo());
    }

    public string Recognize(float[] samples) => Recognize(samples, HeardFor.Use);

    public string Recognize(float[] samples, HeardFor what)
    {
        var heard = _english(samples);
        var text = heard.Text;
        // It makes words of anything that is said in any language. Where it hears none there are none.
        if (what == HeardFor.WakePhrase || text.Length == 0) return text;
        // The name belongs to no language. What comes after it tells.
        if (!_wakePhrase().TryStrip(text, out var said)) said = text;
        // Stopping is not to wait for a second opinion.
        var sureness = heard.SurenessOf(said);
        var isEnglish = said.Length == 0 || VoiceSessionController.IsLocalStopWord(text) || IsEnglish(said, sureness, _wasEnglish);
        // A name of two words can be either, also when it is said clearly. Heard letter for letter it is hardly chance, and it tells nothing about the language of what comes next.
        var isName = !isEnglish && sureness > NameAtLeast && _isName(said);
        if (what == HeardFor.Use && !isName) _wasEnglish = isEnglish;
        isEnglish |= isName;
        // What it makes of another language is nothing to show.
        if (what == HeardFor.Show && !isEnglish && IsNothingNewToShow(samples.Length)) return _shown.Text;
        if (!isEnglish && ByOther(samples) is { } other) text = WithWakePhrase(text, other);
        _shown = (text, samples.Length);
        return text;
    }

    private bool IsNothingNewToShow(int length)
    {
        // Somebody has begun on another sentence.
        if (length < _shown.At) _shown = (string.Empty, 0);
        lock (_gate) return length - _shown.At < ShowEvery || _other is not { IsCompleted: true };
    }

    /// <summary>
    /// A few words can be either. English that is taken for the other language comes out translated, and can still be done. The other way round it comes out as nonsense.
    /// So a few words have to be heard very clearly, unless English was spoken the last time.
    /// </summary>
    internal static bool IsEnglish(string text, double sureness, bool wasEnglish) =>
        sureness > (text.Count(char.IsWhiteSpace) >= 6 ? -0.25 : wasEnglish ? -0.20 : -0.12);

    /// <summary>The name is found in what the English one hears. The other one may have made something else of it.</summary>
    private string WithWakePhrase(string english, string other)
    {
        var phrase = _wakePhrase();
        if (other.Length == 0 || !phrase.TryStrip(english, out _) || phrase.TryStrip(other, out _)) return other;
        var words = other.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var name = 0;
        if (WakePhrase.IsGreeting(words[0]))
        {
            var end = Array.FindIndex(words, 0, Math.Min(3, words.Length), w => w[^1] is ',' or '.' or '!' or '?');
            name = end >= 0 ? end + 1 : phrase.Text.Split(' ').Length;
        }
        return $"{phrase.Text}, {string.Join(' ', words.Skip(name))}".TrimEnd(' ', ',');
    }

    public void GetReady() { lock (_gate) Open(); }

    /// <returns>What the other one hears, or null when it cannot be opened.</returns>
    private string? ByOther(float[] samples)
    {
        Task<ISpeechRecognizer>? opening;
        lock (_gate)
        {
            if ((opening = Open()) is null) return null;
            _inUse++;
        }
        try { return opening.GetAwaiter().GetResult().Recognize(samples); }
        catch (Exception ex) when (ex is not OutOfMemoryException)
        {
            System.Diagnostics.Trace.TraceError($"Speech: {ex}");
            lock (_gate) if (_other == opening) _other = null;
            return null;
        }
        finally { lock (_gate) _inUse--; }
    }

    // Called with the gate held.
    private Task<ISpeechRecognizer>? Open()
    {
        if (_disposed) return null;
        _wantedAtMs = Environment.TickCount64;
        _rest.Change(KeptFor, Timeout.InfiniteTimeSpan);
        return _other ??= Task.Run(_open);
    }

    private void LetGo()
    {
        Task<ISpeechRecognizer>? other;
        lock (_gate)
        {
            // Somebody has begun to speak in the moment it was to be let go of. The next time will do.
            if (!_disposed && (_inUse > 0 || Environment.TickCount64 - _wantedAtMs < KeptFor.TotalMilliseconds - 1000))
            {
                _rest.Change(KeptFor, Timeout.InfiniteTimeSpan);
                return;
            }
            (other, _other) = (_other, null);
        }
        // One that is in the middle of a sentence finishes it first. One that could not be opened has said so by now.
        other?.ContinueWith(o => { if (o.IsCompletedSuccessfully) o.Result.Dispose(); else _ = o.Exception; }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.Default);
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
        }
        _rest.Dispose();
        LetGo();
        _owned?.Dispose();
    }
}
