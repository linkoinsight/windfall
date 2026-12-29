using NAudio.Wave;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Core.Languages;

namespace Windfall.Audio;

/// <param name="IsWritten">True when it was typed instead of said.</param>
public sealed record VoiceUtteranceEvent(string Transcript, bool TriggeredByWakeWord, TimeSpan AudioDuration, bool IsWritten = false);

/// <summary>
/// The voice side of Windfall. Asleep, it listens for the wake phrase and nothing else. Awake, it passes on what is said until it is
/// told to stop listening or nobody has spoken for a while. Sound never leaves the computer, and is never stored.
/// </summary>
public sealed class VoiceSessionController : IDisposable
{
    // Said together with the name: "Windfall, sleep", "stäng Windfall".
    private static readonly HashSet<string> NamedSleep = new(StringComparer.Ordinal) { "sleep", "rest", "sov", "vila", "sova", "schlaf", "dors", "duerme", "dorme", "dormi", "spij", "spi", "slaap", "nuku", "aludj" };
    private static readonly HashSet<string> NamedHide = new(StringComparer.Ordinal)
    {
        "close", "hide", "exit", "dismiss", "turn off", "stang", "stang av", "dolj", "gom", "avsluta", "lukk", "skjul", "luk", "sulje", "piilota", "schliesse", "schliese", "verstecke", "beende",
        "sluit", "verberg", "ferme", "cache", "cierra", "oculta", "fecha", "esconde", "chiudi", "nascondi", "inchide", "ascunde", "zamknij", "ukryj", "zavri", "skryj", "zatvor", "bezard", "zatvori", "sakrij",
        "zapri", "skrij", "затвори", "скрий", "закрой", "скрой", "закрий", "сховай", "κλεισε", "sulge", "peida", "aizver", "paslep", "uzdaryk"
    };

    private static readonly string[] DanglingTailPhrases =
    [
        "what if i", "what if", "can you", "could you", "would you", "i want to", "open a new", "go to", "navigate to", "search for", "and write", "and type",
        "giving a", "without a", "write a", "type a", "kan du", "jag vill", "gå till", "sök efter", "öppna en ny"
    ];

    private readonly LocalTtsEngine _tts;
    private readonly Func<IProgress<double>?, CancellationToken, Task<ISpeechRecognizer>> _loadRecognizer;
    private readonly Func<bool> _isModelOnDisk;
    private readonly Func<IProgress<double>?, CancellationToken, Task> _fetchModel;
    private readonly Func<IWaveIn> _openMic;
    private readonly object _holdGate = new(), _micGate = new(), _audioGate = new();
    private readonly SemaphoreSlim _loading = new(1, 1);
    private readonly CancellationTokenSource _closing = new();
    private readonly Timer _idle;

    // What is being fetched or started just now, to be given up when another model is chosen or nobody wants the voice any more.
    private volatile CancellationTokenSource? _taking;
    private volatile SpeechModel? _loaded;
    private int _changes;
    private bool _hasTidied;

    // The last word is still on its way through the microphone when the keys come up, and many let go a little early.
    private const int LastWordMs = 250;

    // 32 ms per 512-sample chunk at 16 kHz -> 937 chunks ≈ 30 s (~1.9 MB cap) while the model reloads in the background.
    private const int MaxBufferedChunks = 937;
    private List<float[]>? _pendingAudio;

    private string? _heldText;
    private TimeSpan _heldDuration;
    private bool _heldWake;
    private CancellationTokenSource? _holdFlush;

    private volatile WakePhrase _wakePhrase;
    private volatile TaskCompletionSource<string?>? _hearOnce;
    private volatile ISpeechRecognizer? _recognizer;
    private volatile SpeechListener? _listener;
    private IWaveIn? _mic;
    private float[] _chunk = new float[512];
    private int _chunkFill;
    private long _lastActivity = Environment.TickCount64, _spokenAt;
    // It went quiet while the assistant worked, and goes on when that has answered.
    private volatile bool _dozes;
    private volatile bool _sessionActive, _starting, _wakeWordEnabled, _wokenNow, _disposed;
    // The talk keys are held; and they have come up, so that nothing more is part of what was said.
    private volatile bool _isHeld, _isHeldOver;

    public bool IsSessionActive => _sessionActive;

    /// <summary>For how long nobody has said anything to Windfall, or asked it to listen. It listens on while it works, also when they have gone.</summary>
    public TimeSpan Unspoken => TimeSpan.FromMilliseconds(Environment.TickCount64 - Volatile.Read(ref _spokenAt));

    public bool IsWakeWordEnabled => _wakeWordEnabled;
    /// <summary>The microphone is open. It is not while the voice is still being fetched, or could not be.</summary>
    public bool IsHearing => _mic is not null;
    public bool IsModelLoaded => _recognizer is not null;
    public string WakePhraseText => _wakePhrase.Text;

    /// <summary>How long nobody has to speak before the session ends by itself. Zero or less means never.</summary>
    public TimeSpan EndAfterSilence { get; set; } = TimeSpan.FromSeconds(30);

    /// <summary>
    /// How long the speech model (~700 MB RAM) stays loaded after voice goes idle with the wake word turned off.
    /// Zero or less keeps it loaded until the app exits.
    /// </summary>
    public TimeSpan UnloadAfterIdle { get; set; } = TimeSpan.FromMinutes(3);

    /// <summary>Tells whether Windfall is in the middle of something, so that the session is not ended under it.</summary>
    public Func<bool>? IsBusy { get; set; }

    /// <summary>
    /// Tells whether the assistant is at work and nothing waits for the user. Whoever is silent then may be talking to others, so they are not listened to for longer than otherwise.
    /// </summary>
    public Func<bool>? MayDoze { get; set; }

    /// <summary>For how long something waits to be answered, or a conversation can be taken up again. After that they have gone on with something else.</summary>
    internal TimeSpan StaysFor { get; set; } = TimeSpan.FromMinutes(3);

    /// <summary>The keys were let go and the last word is in: what is heard now is not listened to until the words are found.</summary>
    internal bool IsHeldOver => _isHeldOver;

    /// <summary>Tells whether the last thing Windfall said was a question, so that "no thanks" and "that's all" can be the answer to it.</summary>
    public Func<bool>? HasAsked { get; set; }

    /// <summary>Whether what was said, and when (UTC) somebody began to say it, answers a question that is on the screen. Then there is nothing more to do with it.</summary>
    public Func<string, DateTime, bool>? Answers { get; set; }

    /// <summary>True while continuous offline voice typing is active: everything spoken is passed through verbatim until a stop phrase is heard.</summary>
    public Func<bool>? IsDictating { get; set; }

    public event Action<string>? PartialTranscriptChanged;
    public event Action<VoiceUtteranceEvent>? UtteranceRecognized;
    public event Action<string>? LocalStopWordTriggered;
    public event Action? DictationStopRequested;
    public event Action<string>? WakeWordTriggered;
    public event Action<string>? NewWakePhraseRequested;
    public event Action? HideUiRequested;

    /// <summary>The user was polite in the middle of the work. Nothing is to be done about it.</summary>
    public event Action? Thanked;

    /// <summary>The speech model is being fetched (0 to 1) or started (null). Happens once, before the first word.</summary>
    public event Action<double?>? Preparing;
    public event Action? Ready;

    /// <summary>Something the user has to know or do, in their words.</summary>
    public event Action<string>? Trouble;

    /// <summary>There is no microphone, or Windows does not let Windfall use it.</summary>
    public event Action? NoMicrophone;
    public event Action<bool>? SessionStateChanged;

    /// <summary>How loud the microphone is, from 0 to 1, about 30 times a second while awake.</summary>
    public event Action<float>? LevelChanged;

    public VoiceSessionController(
        LocalTtsEngine tts,
        WakePhrase? wakePhrase = null,
        bool enableWakeWord = false,
        Func<IProgress<double>?, CancellationToken, Task<ISpeechRecognizer>>? loadRecognizer = null,
        Func<IWaveIn>? openMic = null,
        Func<bool>? isModelOnDisk = null,
        Func<IProgress<double>?, CancellationToken, Task>? fetchModel = null)
    {
        _openMic = openMic ?? (() => new WaveInEvent { WaveFormat = new WaveFormat(16000, 16, 1), BufferMilliseconds = 32 });
        _tts = tts;
        _wakePhrase = wakePhrase ?? new WakePhrase(WakePhrase.Default);
        _wakeWordEnabled = enableWakeWord;
        _loadRecognizer = loadRecognizer ?? LoadParakeetAsync;
        _isModelOnDisk = isModelOnDisk ?? (loadRecognizer is null ? () => Model().IsHere : () => false);
        _fetchModel = fetchModel ?? (loadRecognizer is null ? (progress, ct) => Model().FetchAsync(progress, ct) : (_, _) => Task.CompletedTask);
        _idle = new Timer(_ => EndIfQuiet(), null, 1000, 1000);
    }

    /// <summary>Whether there is a microphone, or null for not looking before the speech model is fetched.</summary>
    public Func<bool>? HasMicrophone { get; init; }

    public static bool IsMicrophoneThere => WaveInEvent.DeviceCount > 0;

    /// <summary>The speech model to use, asked for each time the voice is made ready.</summary>
    public Func<SpeechModel> Model { get; init; } = () => SpeechModel.Many;

    /// <summary>One that is being fetched to take its place.</summary>
    public Func<SpeechModel?> ComingModel { get; init; } = () => null;

    /// <summary>Whether that is what the user calls something they have saved, such as a routine.</summary>
    public Func<string, bool> IsName { get; init; } = _ => false;

    public void SetWakePhrase(WakePhrase phrase) => _wakePhrase = phrase;

    /// <summary>Another speech model has been chosen. The one in use goes on hearing until the new one has been fetched, and also when it could not be.</summary>
    public async Task ChangeModelAsync()
    {
        var change = Interlocked.Increment(ref _changes);
        // The one that was chosen away stays on the disk until Windfall starts the next time. Whoever tries another one may want it back.
        _hasTidied = true;
        GiveUpTaking();
        try { await _loading.WaitAsync(_closing.Token); }
        catch (OperationCanceledException) { return; }
        try
        {
            // Whoever changes their mind has a later choice waiting behind this one.
            if (change != Volatile.Read(ref _changes) || (_recognizer is not null && _loaded == Model())) return;
            if (_recognizer is not null && IsVoiceNeeded() && !_isModelOnDisk() && !await TakeAsync(change, async ct => { await _fetchModel(ShowProgress(), ct); return true; }) && IsVoiceNeeded()) return;
            UnloadModelLocked();
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            TellTrouble(ex);
            return;
        }
        finally { _loading.Release(); }

        if (!IsVoiceNeeded()) return;
        if (await ReadyAsync()) StartMicIfNeeded();
        // Nobody is to think that they are heard.
        else if (_recognizer is null && change == Volatile.Read(ref _changes))
        {
            StopSession();
            StopMic();
        }
    }

    /// <summary>The one that was chosen could not be had, and the one before it goes on hearing.</summary>
    public bool IsWithEarlierModel => _recognizer is not null && _taking is null && _loaded != Model();

    private void GiveUpTaking()
    {
        try { _taking?.Cancel(); }
        catch (ObjectDisposedException) { /* It has just been finished. */ }
    }

    /// <param name="change">The latest choice when it was decided what to take.</param>
    /// <returns>Nothing when it was given up.</returns>
    private async Task<T?> TakeAsync<T>(int change, Func<CancellationToken, Task<T>> take)
    {
        using var taking = CancellationTokenSource.CreateLinkedTokenSource(_closing.Token);
        Interlocked.Exchange(ref _taking, taking);
        try
        {
            // Whoever changed their mind just before this saw nothing to give up.
            if (change == Volatile.Read(ref _changes) && IsVoiceNeeded()) return await take(taking.Token);
        }
        catch (OperationCanceledException) when (taking.IsCancellationRequested) { /* Given up. */ }
        finally { _taking = null; }
        Preparing?.Invoke(null);
        return default;
    }

    private bool IsVoiceNeeded() { lock (_micGate) return IsVoiceNeededLocked(); }

    private Telling ShowProgress()
    {
        var shown = -1;
        return new Telling(p =>
        {
            var percent = (int)(p * 100);
            if (percent == shown) return;
            shown = percent;
            Preparing?.Invoke(percent >= 100 ? null : p);
        });
    }

    private void TellTrouble(Exception ex) =>
        Trouble?.Invoke(ex is HttpRequestException or TimeoutException ? "Voice could not be fetched. Check the internet connection and try again." : $"Voice could not start: {ex.Message}");

    /// <summary>The next thing said, as the recogniser spelled it and without acting on it. Null when the time is up.</summary>
    public async Task<string?> HearOnceAsync(CancellationToken ct)
    {
        var next = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
        // Before the voice is made ready, which it is only for somebody who needs it.
        _hearOnce = next;
        var isReady = false;
        try { isReady = await ReadyAsync().WaitAsync(ct) && StartMic(); }
        catch (OperationCanceledException) { /* The time is up. */ }
        if (!isReady) { _hearOnce = null; return null; }
        ForgetSound();
        if (_listener is { } listener) (listener.HearsWakePhrase, listener.OnlyWakePhrase) = (true, false);
        await using var _ = ct.Register(() => next.TrySetResult(null));
        try { return await next.Task; }
        finally
        {
            _hearOnce = null;
            if (_listener is { } heard) heard.HearsWakePhrase = false;
            if (!_sessionActive && _listener is { } l) l.OnlyWakePhrase = true;
            StopMicUnlessNeeded();
        }
    }

    public async Task ToggleSessionAsync()
    {
        if (_sessionActive || _starting) StopSession();
        else await StartSessionAsync();
    }

    public async Task StartSessionAsync()
    {
        if (_sessionActive) return;
        // What was said before they asked to be listened to was for somebody else.
        ForgetSound();
        _starting = true;

        // When the model is already on disk but was unloaded to free ~700 MB RAM, open the microphone at once and buffer speech
        // while Parakeet reloads (~2.2 s) so pressing Ctrl+Space never makes the user wait before speaking.
        var bufferedEarly = false;
        if (_listener is null && _isModelOnDisk())
        {
            lock (_micGate)
            {
                if (_starting && !_sessionActive)
                {
                    // There is none, and that has been told. Nothing large is read from the disk for it.
                    if (!StartMic()) { _starting = false; return; }
                    lock (_audioGate)
                    {
                        if (_listener is null)
                            _pendingAudio = new List<float[]>(128);
                    }
                    _sessionActive = true;
                    _starting = false;
                    bufferedEarly = true;
                }
            }
            if (bufferedEarly) Wake();
        }

        var asked = Environment.TickCount64;
        var change = Volatile.Read(ref _changes);
        var ready = await ReadyAsync(quietly: bufferedEarly);
        if (bufferedEarly)
        {
            // Another speech model has been chosen in the same moment: that one goes on with the session.
            if (!ready && _sessionActive && change == Volatile.Read(ref _changes)) StopSession();
            return;
        }

        bool awake;
        lock (_micGate)
        {
            // Told to stop while the voice was being made ready; or it took minutes the first time, and nobody is waiting with a sentence any more.
            awake = _starting && ready && Environment.TickCount64 - asked <= 20_000 && StartMic();
            _sessionActive |= awake;
            _starting = false;
        }
        if (awake) Wake();
    }

    /// <summary>What was said before the talk keys were pressed was for somebody else.</summary>
    public void ForgetSound()
    {
        lock (_audioGate) _listener?.ForgetAll();
    }

    /// <summary>What is said from now until <paramref name="letGo"/>, as one text and without acting on any of it. The session has to have been started.</summary>
    /// <param name="letGo">False when nothing is to come of it after all.</param>
    /// <param name="thenStop">Whether the session is over with that.</param>
    /// <returns>Null when the voice could not be made ready, or nothing is to come of it.</returns>
    public async Task<string?> HearUntilAsync(Task<bool> letGo, bool thenStop)
    {
        lock (_audioGate)
        {
            _isHeld = true;
            _listener?.Hold();
        }
        try
        {
            var isMeant = await letGo;
            if (isMeant) await Task.Delay(LastWordMs);
            lock (_audioGate) _isHeldOver = true;
            if (!isMeant)
            {
                lock (_audioGate)
                {
                    _isHeld = false;
                    _pendingAudio?.Clear();
                }
                _ = _listener?.LetGoAsync();
                return null;
            }
            // The session goes on until the words are found, for the model can go with it. Nothing that is heard meanwhile is listened to.
            return await ReadyAsync(quietly: true) && _listener is { } listener ? await listener.LetGoAsync() : null;
        }
        finally
        {
            if (thenStop) StopSession();
            lock (_audioGate) _isHeld = _isHeldOver = false;
            Spoken();
        }
    }

    private void Wake()
    {
        _dozes = false;
        Spoken();
        // Told as it is now: the user may have ended it again in the same moment.
        var active = _sessionActive;
        if (active) _recognizer?.GetReady();
        if (_listener is { } listener) listener.OnlyWakePhrase = !active;
        SessionStateChanged?.Invoke(active);
    }

    public void StopSession() => StopSession(dozes: false);

    private void StopSession(bool dozes)
    {
        lock (_micGate)
        {
            // Somebody has spoken, or been answered, in the same moment.
            if (dozes && Quiet <= EndAfterSilence) return;
            _starting = false;
            _dozes = dozes && _sessionActive;
            if (!_sessionActive) return;
            _sessionActive = false;
            // All of it before the next session can begin, which an answer does in the same moment.
            lock (_audioGate) _pendingAudio = null;
            if (_listener is { } listener) listener.OnlyWakePhrase = true;
        }
        Touch();
        LetHeldGo();
        StopMicUnlessNeeded();
        // The next time it is the one that was chosen, now that nobody is speaking.
        if (IsWithEarlierModel) TryUnloadIfIdle();
        if (!_sessionActive) SessionStateChanged?.Invoke(false);
    }

    public async Task SetWakeWordEnabledAsync(bool enabled)
    {
        _wakeWordEnabled = enabled;
        if (!enabled)
        {
            _dozes = false;
            StopMicUnlessNeeded();
            // Free the ~700 MB speech model right away when the wake word is switched off and no session is active.
            TryUnloadIfIdle();
            if (!IsVoiceNeeded()) GiveUpTaking();
            return;
        }
        if (await ReadyAsync()) StartMicIfNeeded();
    }

    /// <summary>The voice may have been turned off again while it was being made ready.</summary>
    private void StartMicIfNeeded()
    {
        bool keep;
        lock (_micGate)
        {
            if (_wakeWordEnabled || _sessionActive) StartMic();
            keep = IsVoiceNeededLocked();
        }
        if (!keep) TryUnloadIfIdle();
    }

    private bool IsVoiceNeededLocked() => _sessionActive || _starting || _wakeWordEnabled || _hearOnce is not null;

    /// <summary>Unloads the speech model when nothing is using voice, without ever blocking if a load is already under way.</summary>
    private void TryUnloadIfIdle()
    {
        if (_disposed || _recognizer is null) return;
        if (!_loading.Wait(0)) return;
        try
        {
            lock (_micGate)
            {
                if (IsVoiceNeededLocked()) return;
            }
            UnloadModelLocked();
        }
        finally { _loading.Release(); }
    }

    private void UnloadModelLocked()
    {
        SpeechListener? listener;
        ISpeechRecognizer? recognizer;
        lock (_audioGate)
        {
            listener = _listener;
            recognizer = _recognizer;
            _listener = null;
            _recognizer = null;
            _pendingAudio = null;
        }
        if (listener is not null)
        {
            listener.Hearing -= OnHearing;
            listener.Heard -= OnHeard;
            listener.Dispose();
        }
        recognizer?.Dispose();
    }

    private async Task<bool> ReadyAsync(bool quietly = false)
    {
        if (_listener is not null) return true;
        // Hundreds of megabytes are neither fetched nor kept in memory for a computer that cannot hear.
        if (HasMicrophone?.Invoke() == false)
        {
            NoMicrophone?.Invoke();
            return false;
        }
        try
        {
            await _loading.WaitAsync(_closing.Token);
            try
            {
                if (_listener is not null) return true;
                if (!quietly) Preparing?.Invoke(null);
                var change = Volatile.Read(ref _changes);
                _loaded = Model();
                if (await TakeAsync(change, ct => _loadRecognizer(ShowProgress(), ct)) is not { } recognizer)
                {
                    lock (_audioGate) _pendingAudio = null;
                    return false;
                }

                // Voice may have been turned off completely while the model was loading; release it immediately instead of holding ~700 MB.
                lock (_micGate)
                {
                    if (_disposed || !IsVoiceNeededLocked())
                    {
                        recognizer.Dispose();
                        return false;
                    }
                }

                var listener = new SpeechListener(recognizer) { OnlyWakePhrase = !_sessionActive && _hearOnce is null, MayWake = text => _wakePhrase.MayStillCome(text), Wakes = text => _wakePhrase.TryStrip(text, out _) };
                if (_sessionActive) recognizer.GetReady();
                listener.Hearing += OnHearing;
                listener.Heard += OnHeard;

                // Attach the listener and replay any speech buffered while the model was reloading, preserving exact chunk order.
                lock (_audioGate)
                {
                    _recognizer = recognizer;
                    _listener = listener;
                    if (_isHeld) listener.Hold();
                    if (_pendingAudio is { Count: > 0 } buffered)
                    {
                        foreach (var chunk in buffered)
                            listener.Add(chunk, ignore: false);
                    }
                    _pendingAudio = null;
                }
                Touch();
                Ready?.Invoke();
                return true;
            }
            finally { _loading.Release(); }
        }
        catch (OperationCanceledException)
        {
            lock (_audioGate) _pendingAudio = null;
            return false;
        }
        catch (Exception ex)
        {
            lock (_audioGate) _pendingAudio = null;
            TellTrouble(ex);
            return false;
        }
    }

    private async Task<ISpeechRecognizer> LoadParakeetAsync(IProgress<double>? progress, CancellationToken ct)
    {
        var model = _loaded ??= Model();
        if (!model.IsHere) await model.FetchAsync(progress, ct);
        var recognizer = await Task.Run(() => model.Open(() => _wakePhrase, IsName), ct);
        // Only the first time after a start: whoever has just chosen another one may still change their mind.
        if (!_hasTidied && model == Model())
        {
            _hasTidied = true;
            SpeechModel.RemoveEarlierModels();
            SpeechModel.RemoveOthers(model, ComingModel());
        }
        return recognizer;
    }

    private bool StartMic(bool quietly = false)
    {
        lock (_micGate)
        {
            if (_disposed) return false;
            if (_mic is not null) return true;
            IWaveIn? mic = null;
            try
            {
                mic = _openMic();
                mic.DataAvailable += OnSound;
                mic.RecordingStopped += OnMicLost;
                mic.StartRecording();
                _mic = mic;
                return true;
            }
            catch (Exception ex) when (ex is NAudio.MmException or InvalidOperationException)
            {
                if (mic is not null) Close(mic);
            }
        }
        if (!quietly) NoMicrophone?.Invoke();
        return false;
    }

    private void StopMicUnlessNeeded()
    {
        lock (_micGate) if (!_sessionActive && !_wakeWordEnabled && _hearOnce is null) StopMic();
    }

    private void StopMic()
    {
        lock (_micGate)
        {
            if (_mic is not { } mic) return;
            _mic = null;
            Close(mic);
        }
    }

    private void Close(IWaveIn mic)
    {
        mic.DataAvailable -= OnSound;
        mic.RecordingStopped -= OnMicLost;
        try { mic.StopRecording(); mic.Dispose(); }
        catch (Exception ex) when (ex is NAudio.MmException or InvalidOperationException) { /* It was unplugged. */ }
    }

    /// <summary>A headset that is unplugged or goes to sleep takes the microphone with it. Another one is picked up as soon as there is one.</summary>
    private void OnMicLost(object? sender, StoppedEventArgs e)
    {
        StopMic();
        _ = Task.Run(async () =>
        {
            while (true)
            {
                try { await Task.Delay(2000, _closing.Token); }
                catch (OperationCanceledException) { return; }
                // It may have been turned off meanwhile.
                lock (_micGate)
                    if (_mic is not null || !(_sessionActive || _wakeWordEnabled) || StartMic(quietly: true)) return;
            }
        });
    }

    private void OnSound(object? sender, WaveInEventArgs e)
    {
        var loudest = 0;
        for (var i = 0; i + 1 < e.BytesRecorded; i += 2)
        {
            var sample = BitConverter.ToInt16(e.Buffer, i);
            loudest = Math.Max(loudest, Math.Abs((int)sample));
            _chunk[_chunkFill++] = sample / 32768f;
            if (_chunkFill < _chunk.Length) continue;
            var piece = _chunk;
            (_chunk, _chunkFill) = (new float[512], 0);

            lock (_audioGate)
            {
                if (_isHeldOver) continue;
                if (_listener is { } listener)
                {
                    listener.Add(piece, _tts.IsSpeaking);
                }
                else if (_pendingAudio is { } buffered && !_tts.IsSpeaking)
                {
                    if (buffered.Count < MaxBufferedChunks)
                        buffered.Add(piece);
                }
            }
        }
        if (_sessionActive) LevelChanged?.Invoke(Math.Min(1f, MathF.Sqrt(loudest / 32768f) * 1.4f));
    }

    internal void OnHearing(string text)
    {
        if (_hearOnce is not null) return;
        if (_sessionActive)
        {
            Spoken();
            if (_wokenNow && _wakePhrase.TryStrip(text, out var rest)) text = rest;
            if (text.Length > 0) PartialTranscriptChanged?.Invoke(text);
            return;
        }

        // Awake before the sentence is over: "Hey Windfall, open…" shows its words from here on.
        if (!_wakeWordEnabled || !_wakePhrase.TryStrip(text, out var after)) return;
        _wokenNow = true;
        WakeWordTriggered?.Invoke(text);
        _sessionActive = true;
        Wake();
        if (after.Length > 0) PartialTranscriptChanged?.Invoke(after);
    }

    internal void OnHeard(string text, TimeSpan duration) => OnHeard(text, duration, DateTime.UtcNow - duration);

    internal void OnHeard(string text, TimeSpan duration, DateTime begun)
    {
        Touch();
        if (_hearOnce is { } once) { Spoken(); once.TrySetResult(text); return; }
        var woken = _wokenNow;
        _wokenNow = false;

        if (!_sessionActive)
        {
            if (!_wakeWordEnabled) return;
            // Stopping has to work from across the room, also when nobody has said "hey" first.
            if (IsNamedStop(text, _wakePhrase)) { Stop(text); return; }
            if (!_wakePhrase.TryStrip(text, out _)) return;
            woken = true;
            WakeWordTriggered?.Invoke(text);
            _sessionActive = true;
            Wake();
        }
        Spoken();

        var addressed = _wakePhrase.TryAddressed(text, out var said);
        if (!addressed) said = text;
        if (said.Length == 0) return;

        if (IsDictating?.Invoke() == true)
        {
            // During dictation, only an explicit stop phrase ends it; ordinary goodbyes ("thanks", "goodbye") belong in the text.
            if (SpokenCommands.IsStopDictation(said) || IsLocalStopWord(said))
            {
                DropHeld();
                DictationStopRequested?.Invoke();
                return;
            }
            Emit(new VoiceUtteranceEvent(said, woken || addressed, duration));
            return;
        }
        Understand(said, text, woken, addressed, duration, begun);
    }

    /// <summary>What somebody has typed to Windfall. It means what it means when it is said: stop, yes, no, and everything else.</summary>
    public void Write(string text)
    {
        // Whoever types does not wait to be listened to.
        _dozes = false;
        if (!_wakePhrase.TryAddressed(text, out var said)) said = text.Trim();
        if (said.Length > 0) Understand(said, text, woken: false, addressed: false, TimeSpan.Zero, DateTime.UtcNow, isWritten: true);
    }

    private void Understand(string said, string text, bool woken, bool addressed, TimeSpan duration, DateTime begun, bool isWritten = false)
    {
        if (IsLocalStopWord(said)) { Stop(text); return; }
        // A no from before a question came up is no answer to it, and what is typed stands by itself.
        var no = TakeNo();
        if (Answers?.Invoke(said, begun) == true)
        {
            // Woken only to say yes or no: nobody has begun a conversation.
            if (woken) StopSession();
            return;
        }
        if (IsHideCommand(said) || (addressed && NamedHide.Contains(Letters.Fold(Letters.Plain(said))))) { PassOnWhenBusy(no); HideUiRequested?.Invoke(); return; }
        var isSleep = IsSleepCommand(said) || (addressed && NamedSleep.Contains(Letters.Fold(Letters.Plain(said))));
        if (IsGoodbye(isSleep ? Goodbye.Farewell : Read(said), said, woken || addressed, duration, isWritten)) { PassOnWhenBusy(no); return; }
        if (SpokenCommands.NewWakePhrase(said) is { } name) { NewWakePhraseRequested?.Invoke(name); return; }

        // Whoever presses Enter has come to the end of the sentence.
        if (isWritten) Emit(new VoiceUtteranceEvent(said, false, duration, IsWritten: true));
        // "Nope… Back to gold." is one request, and so is "No… borres ese archivo", which means the opposite without its no. "Undo" is understood by itself.
        else if (no is not null && SpokenCommands.Meaning(said) is null) EmitOrHold($"{no.Transcript.TrimEnd('.', ',', '!', '…')}… {said}", woken || addressed || no.TriggeredByWakeWord, duration + no.AudioDuration);
        else EmitOrHold(said, woken || addressed, duration);
    }

    /// <summary>The no that waits for what they want instead, when it is a no that waits.</summary>
    private VoiceUtteranceEvent? TakeNo()
    {
        lock (_holdGate)
        {
            if (_heldText is not { } held || !IsOnlyNo(held) || GetContinuationHoldMs(held) > 0) return null;
            var no = new VoiceUtteranceEvent(held, _heldWake, _heldDuration);
            DropHeld();
            return no;
        }
    }

    // In the middle of the work, a no is about the work, also when they leave right after it.
    private void PassOnWhenBusy(VoiceUtteranceEvent? no)
    {
        if (no is not null && IsBusy?.Invoke() == true) Emit(no);
    }

    private static Goodbye Read(string said) =>
        Goodbyes.Read(said) is var bye and not Goodbye.None ? bye : SpokenCommands.Meaning(said) == SpokenCommands.Done ? Goodbye.Done : Goodbye.None;

    /// <returns>True when there is nothing more to do with what was said.</returns>
    private bool IsGoodbye(Goodbye bye, string said, bool woken, TimeSpan duration, bool isWritten)
    {
        if (bye == Goodbye.None) return false;
        var (asked, busy) = (HasAsked?.Invoke() == true, IsBusy?.Invoke() == true);
        switch (bye)
        {
            // The answer to a question, or the end of a sentence that had only paused.
            case Goodbye.Thanks or Goodbye.Declined when asked || IsHolding:
            case Goodbye.Done when IsHolding:
            // In the middle of the work, a no is about the work.
            case Goodbye.Declined when busy:
                return false;
            case Goodbye.Thanks when busy:
                Thanked?.Invoke();
                return true;
            // "Anything else for the list?" "That's all." Whoever asked needs the answer, and nobody needs to listen for more.
            case Goodbye.Done when asked:
                StopSession();
                Emit(new VoiceUtteranceEvent(said, woken, duration, isWritten));
                return true;
            default:
                StopSession();
                return true;
        }
    }

    private bool IsHolding { get { lock (_holdGate) return _heldText is not null; } }

    private void Stop(string said)
    {
        _dozes = false;
        _tts.Stop();
        DropHeld();
        LocalStopWordTriggered?.Invoke(said);
    }

    private void Touch() => _lastActivity = Environment.TickCount64;

    private void Spoken() => Volatile.Write(ref _spokenAt, _lastActivity = Environment.TickCount64);

    private TimeSpan Quiet => TimeSpan.FromMilliseconds(Environment.TickCount64 - _lastActivity);

    private void EndIfQuiet()
    {
        var quietFor = Quiet;
        if (!_sessionActive)
        {
            // When the wake word is off and nobody has spoken for a while, unload Parakeet to return ~700 MB to Windows.
            if (UnloadAfterIdle > TimeSpan.Zero && !_wakeWordEnabled && !_starting && _hearOnce is null &&
                _recognizer is not null && quietFor >= UnloadAfterIdle)
            {
                TryUnloadIfIdle();
            }
            return;
        }
        if (EndAfterSilence <= TimeSpan.Zero || _isHeld) return;
        // Something that never answers, or a user pausing between dictated sentences, must not drop the microphone immediately or keep it open for ever.
        var dozes = MayDoze?.Invoke() == true;
        if (_listener?.IsSpeaking == true || (!dozes && (IsBusy?.Invoke() == true || IsDictating?.Invoke() == true) && quietFor < StaysFor)) return;
        if (quietFor > EndAfterSilence) StopSession(dozes);
    }

    /// <summary>Starts the silence over, for when Windfall has just answered.</summary>
    public void KeepAwake() => Touch();

    /// <summary>The assistant has answered, and a conversation that went quiet while it worked goes on. "Draw a cat", and a minute later "give it a hat".</summary>
    public void GoOn()
    {
        lock (_micGate)
        {
            Touch();
            if (!_dozes) return;
            _dozes = false;
        }
        // Not after minutes, nor when there is something to fetch first.
        if (Unspoken >= StaysFor || (_listener is null && !_isModelOnDisk())) return;
        var spokenAt = Volatile.Read(ref _spokenAt);
        _ = StartSessionAsync();
        // Nobody has said anything, and they may have gone. What is kept until they are back is not to be shown to an empty room.
        Volatile.Write(ref _spokenAt, spokenAt);
    }

    private void EmitOrHold(string transcript, bool woken, TimeSpan duration)
    {
        var asked = HasAsked?.Invoke() == true;
        VoiceUtteranceEvent ready;
        lock (_holdGate)
        {
            _holdFlush?.Cancel();
            _holdFlush = null;

            if (_heldText is { } held)
            {
                transcript = $"{(GetContinuationHoldMs(held) > 0 ? held.TrimEnd('.', ',', '…') : held)} {transcript.Trim()}";
                duration += _heldDuration;
                woken |= _heldWake;
                _heldText = null;
            }

            var holdMs = Math.Max(GetContinuationHoldMs(transcript), PauseAfter(transcript, duration, asked));
            if (holdMs > 0)
            {
                (_heldText, _heldDuration, _heldWake) = (transcript, duration, woken);
                PartialTranscriptChanged?.Invoke(transcript + " …");
                _holdFlush = new CancellationTokenSource();
                _ = FlushHeldAsync(holdMs, _holdFlush.Token);
                return;
            }
            ready = new VoiceUtteranceEvent(transcript, woken, duration);
        }
        Emit(ready);
    }

    private async Task FlushHeldAsync(int holdMs, CancellationToken ct)
    {
        try
        {
            await Task.Delay(holdMs, ct);
            // If the next part is already being said, it belongs to the same sentence.
            while (_listener?.IsSpeaking == true) await Task.Delay(100, ct);
            await Task.Delay(120, ct);

            VoiceUtteranceEvent ready;
            lock (_holdGate)
            {
                if (ct.IsCancellationRequested || _heldText is not { } held) return;
                ready = new VoiceUtteranceEvent(held, _heldWake, _heldDuration);
                _heldText = null;
            }
            Emit(ready);
        }
        catch (OperationCanceledException) { /* More was said, or the session ended. */ }
    }

    /// <summary>The conversation is over. What is whole, and only waited for more, is still wanted. A no by itself says something only while there is work to say it about.</summary>
    private void LetHeldGo()
    {
        var busy = IsBusy?.Invoke() == true;
        VoiceUtteranceEvent? ready;
        lock (_holdGate)
        {
            ready = _heldText is { } held && GetContinuationHoldMs(held) == 0 && (busy || !IsOnlyNo(held)) ? new VoiceUtteranceEvent(held, _heldWake, _heldDuration) : null;
            DropHeld();
        }
        if (ready is not null) Emit(ready);
    }

    private void DropHeld()
    {
        lock (_holdGate)
        {
            _holdFlush?.Cancel();
            _holdFlush = null;
            _heldText = null;
        }
    }

    // Carrying out a command takes time, and the next sentence must be heard meanwhile.
    private void Emit(VoiceUtteranceEvent ready) => Task.Run(() => UtteranceRecognized?.Invoke(ready));

    public static bool ShouldHoldForContinuation(string transcript) => GetContinuationHoldMs(transcript) > 0;

    /// <summary>
    /// How long to wait for the rest of a sentence: not at all when it is whole, three quarters of a second after "and" or a comma,
    /// and somewhat longer after "without me giving a".
    /// </summary>
    public static int GetContinuationHoldMs(string transcript)
    {
        var said = Letters.Plain(transcript);
        if (said.Length == 0 || SpokenCommands.Meaning(transcript) is not null) return 0;

        if (DanglingTailPhrases.Any(p => said == p || said.EndsWith(" " + p, StringComparison.Ordinal))) return 1350;

        var trimmed = transcript.TrimEnd();
        var last = said[(said.LastIndexOf(' ') + 1)..];
        if (last is "and" or "or" or "but" or "because" or "so" or "och" or "eller" or "men" or "und" or "oder" or "et" or "ou" or "y" || trimmed.EndsWith("...", StringComparison.Ordinal) || trimmed.EndsWith('…') || trimmed.EndsWith(','))
            return 750;
        // A full stop or a question mark is the recogniser's own judgement that the sentence is complete.
        return !trimmed.EndsWith('.') && !trimmed.EndsWith('?') && !trimmed.EndsWith('!') && SpokenCommands.LooksUnfinished(transcript) ? 1350 : 0;
    }

    /// <summary>
    /// Whoever has been talking for a while tells about something larger, and thinks between the sentences. A short request is begun on at once; one of half a minute
    /// can wait two seconds to be whole. After a no that answers nothing comes what they want instead: "Nope. Back to gold."
    /// </summary>
    /// <param name="asked">Windfall has just asked them something, and what they say is the answer.</param>
    internal static int PauseAfter(string transcript, TimeSpan duration, bool asked = false) =>
        IsOnlyNo(transcript) ? asked ? 0 : 700 :
        duration.TotalSeconds < 8 || SpokenCommands.Meaning(transcript) is not null ? 0 : (int)Math.Min(2000, 800 + (duration.TotalSeconds - 8) * 55);

    // "No thanks" and "no, no, no" are whole.
    private static bool IsOnlyNo(string transcript) => !Letters.Plain(transcript).Contains(' ') && YesOrNo.Read(transcript) == false;

    public static bool IsLocalStopWord(string transcript) =>
        SpokenCommands.Meaning(transcript, strict: true) == SpokenCommands.Stop || IsNamedStop(transcript, new WakePhrase(WakePhrase.Default));

    public static bool IsNamedStop(string transcript, WakePhrase phrase) =>
        phrase.TryAddressed(transcript, out var rest) && SpokenCommands.Meaning(rest, strict: true) == SpokenCommands.Stop;

    public static bool IsSleepCommand(string transcript) => SpokenCommands.Meaning(transcript) == SpokenCommands.Sleep;

    public static bool IsHideCommand(string transcript) => SpokenCommands.Meaning(transcript) == SpokenCommands.Hide;

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _closing.Cancel();
        _idle.Dispose();
        DropHeld();
        StopMic();
        _listener?.Dispose();
        _recognizer?.Dispose();
    }
}
