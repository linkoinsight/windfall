using SherpaOnnx;

namespace Windfall.Audio.Stt;

/// <summary>
/// Follows the microphone: finds where somebody speaks, shows the words while they are being said, and has the whole sentence
/// ready the moment it ends. It does so by recognising already at the first short pause, while it still waits to see if more is coming.
/// </summary>
public sealed class SpeechListener : IDisposable
{
    private const int Rate = 16000;
    private const int PreRollChunks = 12;          // 12 x 32 ms, so that a soft first sound is not cut off
    private const int LiveEvery = Rate * 35 / 100; // how often the words on the screen are brought up to date
    private const int PauseChunks = 3;             // about 100 ms of quiet
    private const int ShortestSpeech = Rate * 22 / 100;

    // What is said while the talk keys are held is recognised in one go, since a sentence that is cut at a pause gets a full stop there. After this long the next pause is taken,
    // and after that long it is cut wherever it is: the time and the memory it takes grow with it.
    private const int HeldUntilPause = Rate * 25, HeldAtMost = Rate * 50;
    private const int HeldPauseChunks = 8;

    // A computer that cannot keep up with a conversation in the room is not made to.
    private const int MostWaiting = 3;

    // While asleep only the beginning of what is said is looked at, for the wake phrase. A conversation in the room costs next to nothing.
    private static readonly int[] WakeLooks = [Rate * 12 / 10, Rate * 17 / 10, Rate * 23 / 10];

    private sealed record Piece(long Utterance, float[] Samples, bool Final, int SpokenUntil, DateTime Begun, bool IsAtPause = false, Held? Held = null, bool IsLast = false, bool IsLong = false);

    /// <summary>What has been said while the talk keys are held. The pieces are added by the worker only.</summary>
    private sealed class Held
    {
        private readonly TaskCompletionSource<string> _all = new(TaskCreationOptions.RunContinuationsAsynchronously);
        public List<string> Pieces { get; } = [];
        public Task<string> All => _all.Task;
        public void End() => _all.TrySetResult(string.Join(' ', Pieces));
    }

    private readonly ISpeechRecognizer _recognizer;
    private readonly VoiceActivityDetector _vad;
    private readonly object _gate = new();
    private readonly Queue<float[]> _preRoll = new();
    private readonly List<float> _speech = [];
    private readonly Queue<Piece> _finished = new();
    private readonly AutoResetEvent _work = new(false);
    private readonly Thread _worker;

    private Piece? _live;
    private Held? _held;
    private long _utterance, _settled;
    private bool _speaking, _pauseSeen, _wake;
    private int _askedAt, _spokenUntil, _quiet, _looks;
    private float _loudest;
    private DateTime _begun;
    private volatile bool _disposed, _onlyWakePhrase, _hearsWakePhrase;

    // Used by the worker only.
    private (long Utterance, int Until, string Text, HeardFor What) _known = (-1, 0, string.Empty, HeardFor.Use);

    /// <summary>The words so far, while somebody is still speaking.</summary>
    public event Action<string>? Hearing;

    /// <summary>Tells, from how a sentence begins, whether the wake phrase may still come. When it cannot, the rest is not looked at.</summary>
    public Func<string, bool>? MayWake { get; init; }

    /// <summary>Tells whether the wake phrase is there.</summary>
    public Func<string, bool>? Wakes { get; init; }

    /// <summary>True while the user chooses a wake phrase, which has to be spelled the way it is going to be heard.</summary>
    public bool HearsWakePhrase { get => _hearsWakePhrase; set => _hearsWakePhrase = value; }

    /// <summary>A finished sentence, how long it took to say, and when (UTC) somebody began to.</summary>
    public event Action<string, TimeSpan, DateTime>? Heard;

    public bool IsSpeaking { get { lock (_gate) return _speaking; } }

    /// <summary>True while asleep: only the first moments of what is said are recognised.</summary>
    public bool OnlyWakePhrase { get => _onlyWakePhrase; set => _onlyWakePhrase = value; }

    /// <summary>From now on, and until <see cref="LetGoAsync"/>, all that is said is one text for somebody to write down. No pause ends it, and <see cref="Heard"/> tells nothing of it.</summary>
    public void Hold() { lock (_gate) _held ??= new Held(); }

    /// <returns>All that was said since <see cref="Hold"/>, or nothing.</returns>
    public Task<string> LetGoAsync()
    {
        lock (_gate)
        {
            if (_disposed || _held is not { } held) return Task.FromResult(string.Empty);
            Finish(isLast: true);
            _held = null;
            return held.All;
        }
    }

    public SpeechListener(ISpeechRecognizer recognizer)
    {
        _recognizer = recognizer;
        var config = new VadModelConfig();
        config.SileroVad.Model = Path.Combine(AppContext.BaseDirectory, "Models", "silero_vad.onnx");
        config.SileroVad.Threshold = 0.42f;
        config.SileroVad.MinSilenceDuration = 0.26f;
        config.SileroVad.MinSpeechDuration = 0.16f;
        config.SileroVad.MaxSpeechDuration = 45f;
        config.SileroVad.WindowSize = 512;
        config.SampleRate = Rate;
        _vad = new VoiceActivityDetector(config, 60f);
        _worker = new Thread(Work) { IsBackground = true, Name = "Windfall speech" };
        _worker.Start();
    }

    /// <param name="chunk">The next 32 ms of sound.</param>
    /// <param name="ignore">True while Windfall itself is speaking.</param>
    public void Add(float[] chunk, bool ignore = false)
    {
        lock (_gate)
        {
            if (_disposed) return;
            if (ignore)
            {
                _vad.Reset();
                _vad.Clear();
                Forget();
                return;
            }

            _vad.AcceptWaveform(chunk);
            while (!_vad.IsEmpty()) _vad.Pop();
            var speaking = _vad.IsSpeechDetected();

            if (!speaking && !_speaking)
            {
                _preRoll.Enqueue(chunk);
                if (_preRoll.Count > PreRollChunks) _preRoll.Dequeue();
                return;
            }

            if (!_speaking)
            {
                _speaking = true;
                _utterance++;
                _speech.Clear();
                foreach (var early in _preRoll) _speech.AddRange(early);
                _preRoll.Clear();
                // What was kept from before is mostly silence. It is taken for speech once it has gone on for a sixth of a second.
                _begun = DateTime.UtcNow - TimeSpan.FromMilliseconds(160);
                (_askedAt, _spokenUntil, _quiet, _looks, _loudest, _pauseSeen, _wake) = (_speech.Count, _speech.Count, 0, 0, 0, false, OnlyWakePhrase);
            }

            _speech.AddRange(chunk);
            Follow(chunk, speaking);

            if (_held is null ? speaking : _speech.Count < HeldUntilPause || (_quiet < HeldPauseChunks && _speech.Count < HeldAtMost)) Ask();
            else Finish();
        }
    }

    private void Follow(float[] chunk, bool isSpeech)
    {
        var sum = 0f;
        foreach (var s in chunk) sum += s * s;
        var loudness = MathF.Sqrt(sum / chunk.Length);
        // Whoever holds the keys goes on for long, and what was loud at first, such as a cough or a chair, must not hide what is said softly after it.
        _loudest = Math.Max(_loudest * (_held is not null && isSpeech ? 0.98f : 0.998f), loudness);
        if (loudness > _loudest * 0.14f)
        {
            _spokenUntil = _speech.Count;
            _quiet = 0;
            _pauseSeen = false;
        }
        else
        {
            _quiet++;
        }
    }

    private void Ask()
    {
        // Whoever holds the keys can think for as long as they like. There is nothing new to recognise meanwhile.
        if (_held is not null && _quiet > PauseChunks) return;
        var paused = _quiet == PauseChunks && !_pauseSeen;
        if (_wake && OnlyWakePhrase)
        {
            if (_settled == _utterance || _looks >= WakeLooks.Length || (_speech.Count < WakeLooks[_looks] && !paused)) return;
            while (_looks < WakeLooks.Length && _speech.Count >= WakeLooks[_looks]) _looks++;
        }
        else if (!paused && _speech.Count - _askedAt < Math.Max(LiveEvery, _speech.Count / 12))
        {
            return;
        }

        _pauseSeen |= paused;
        _askedAt = _speech.Count;
        _live = new Piece(_utterance, [.. _speech], false, _spokenUntil, _begun, paused, _held);
        _work.Set();
    }

    private void Finish(bool isLast = false)
    {
        // Past the point where the wake phrase would have been it is somebody talking to somebody else. But on a busy computer its beginning may not have been looked at yet.
        var isLong = _held is null && _wake && OnlyWakePhrase && _speech.Count > WakeLooks[^1] + Rate / 2;
        var isSaid = _speaking && !(isLong && (_settled == _utterance || _finished.Count >= MostWaiting)) && _spokenUntil > ShortestSpeech;
        if (isSaid || isLast)
        {
            _finished.Enqueue(new Piece(_utterance, isSaid ? [.. _speech] : [], true, _spokenUntil, _begun, Held: _held, IsLast: isLast, IsLong: isLong));
            _work.Set();
        }
        _speaking = false;
        _speech.Clear();
    }

    /// <summary>Nothing comes of what has been heard until now, also when it has not been recognised yet.</summary>
    public void ForgetAll()
    {
        lock (_gate)
        {
            if (_disposed) return;
            Forget();
            Volatile.Write(ref _forgotten, _utterance);
        }
    }

    private long _forgotten = -1;

    private void Forget()
    {
        _speaking = false;
        _speech.Clear();
        _preRoll.Clear();
        _live = null;
    }

    private void Work()
    {
        while (!_disposed)
        {
            Piece? piece;
            lock (_gate)
            {
                if (_finished.TryDequeue(out piece)) { if (_live?.Utterance <= piece.Utterance) _live = null; }
                else (piece, _live) = (_live, null);
            }
            if (piece is null) { _work.WaitOne(); continue; }

            try { Handle(piece); }
            catch (Exception ex) when (!_disposed) { System.Diagnostics.Trace.TraceError($"Speech: {ex}"); }
            finally { if (piece.IsLast) piece.Held?.End(); }
        }
    }

    private void Handle(Piece piece)
    {
        if (piece.Samples.Length == 0 || IsForgotten(piece)) return;
        if (piece.IsLong && OnlyWakePhrase)
        {
            var isLookedAt = _settled == piece.Utterance || (_known.Utterance == piece.Utterance && _known.Until >= WakeLooks[^1]);
            if (isLookedAt || Wakes?.Invoke(_recognizer.Recognize(piece.Samples[..WakeLooks[^1]], HeardFor.WakePhrase)) != true) return;
        }
        var what = piece.Held is null && !piece.IsLong && (OnlyWakePhrase || HearsWakePhrase) ? HeardFor.WakePhrase : piece.Final || piece.IsAtPause ? HeardFor.Use : HeardFor.Show;
        // What was recognised at the pause is the whole sentence if nothing has been said since.
        var text = piece.Final && _known.Utterance == piece.Utterance && _known.Until >= piece.SpokenUntil + 1024 && _known.What == what
            ? _known.Text
            : _recognizer.Recognize(piece.Samples, what);
        // What is wanted can come in the same breath as the wake phrase.
        if (what == HeardFor.WakePhrase && !HearsWakePhrase && piece.Final && Wakes?.Invoke(text) == true) text = _recognizer.Recognize(piece.Samples, HeardFor.Use);
        _known = (piece.Utterance, piece.Samples.Length, text, what);
        if (!piece.Final && OnlyWakePhrase && text.Length > 0 && MayWake?.Invoke(text) == false) lock (_gate) _settled = piece.Utterance;
        if (_disposed || text.Length == 0 || IsForgotten(piece)) return;

        if (piece.Held is { } held)
        {
            if (piece.Final) held.Pieces.Add(text);
            else Hearing?.Invoke(string.Join(' ', [.. held.Pieces, text]));
            return;
        }
        if (piece.Final) Heard?.Invoke(text, TimeSpan.FromSeconds((double)piece.Samples.Length / Rate), piece.Begun);
        else Hearing?.Invoke(text);
    }

    private bool IsForgotten(Piece piece) => piece.Held is null && piece.Utterance <= Volatile.Read(ref _forgotten);

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
        }
        _work.Set();
        if (Thread.CurrentThread != _worker) _worker.Join(TimeSpan.FromSeconds(3));
        // Somebody may be waiting for the end of what they said.
        lock (_gate) while (_finished.TryDequeue(out var left)) if (left.IsLast) left.Held?.End();
        _vad.Dispose();
        _work.Dispose();
    }
}
