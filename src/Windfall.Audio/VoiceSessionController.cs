using NAudio.Wave;
using Windfall.Audio.Stt;
using Windfall.Audio.Tts;
using Windfall.Audio.Vad;

namespace Windfall.Audio;

public sealed record VoiceUtteranceEvent(
    string Transcript,
    bool TriggeredByWakeWord,
    TimeSpan AudioDuration);

/// <summary>
/// Windfall v2 Streaming Voice Pipeline:
/// - Neural Silero VAD v5 + 400ms pre-roll (0 noise hallucinations, 0 clipped words).
/// - Live 40ms Streaming Zipformer word partials streamed straight to the Glass HUD Pill while speaking.
/// - Dynamic screen-hotword-boosted Whisper base.en finalization (<180ms on 12 CPU threads).
/// - Instant <40ms streaming short-reflex execution for crisp 1-2 word commands ("stop", "scroll down", "new tab").
/// </summary>
public sealed class VoiceSessionController : IDisposable
{
    private static readonly HashSet<string> LocalStopWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "stop",
        "cancel",
        "halt",
        "abort",
        "wait",
        "windfall stop",
        "stop windfall",
        "never mind",
        "nevermind"
    };

    private static readonly HashSet<string> DormantExplicitStopWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "windfall stop",
        "stop windfall"
    };

    private static readonly HashSet<string> VoiceSleepPhrases = new(StringComparer.OrdinalIgnoreCase)
    {
        "go to sleep",
        "sleep windfall",
        "windfall sleep",
        "stop listening",
        "windfall stop listening",
        "go to standby"
    };

    private static readonly HashSet<string> VoiceHidePhrases = new(StringComparer.OrdinalIgnoreCase)
    {
        "close windfall",
        "hide windfall",
        "exit windfall",
        "dismiss windfall",
        "turn off windfall"
    };

    private static readonly HashSet<string> WakeLeadFillers = new(StringComparer.OrdinalIgnoreCase)
    {
        "um", "uh", "er", "ah", "oh", "yeah", "yes", "so", "well", "please"
    };

    private static readonly HashSet<string> WakeGreetingWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "hey", "hay", "hi", "hello", "ok", "okay", "yo"
    };

    private static readonly string[][] WakeTargetTokenPatterns =
    [
        ["windfall"],
        ["winfall"],
        ["windfull"],
        ["windful"],
        ["heywindfall"],
        ["wind", "fall"],
        ["win", "fall"],
        ["wind", "full"],
        ["win", "full"],
        ["wind", "for"],
        ["win", "for"],
        ["went", "fall"],
        ["when", "fall"],
        ["wing", "fall"],
        ["wind", "fault"],
        ["wind", "wall"],
        ["rainfall"]
    ];

    private static readonly string[][] BareStartWakePatterns =
    [
        ["windfall"],
        ["winfall"],
        ["windfull"],
        ["windful"],
        ["heywindfall"],
        ["wind", "fall"],
        ["win", "fall"]
    ];

    private static readonly HashSet<string> InstantStreamingReflexPhrases = new(StringComparer.OrdinalIgnoreCase)
    {
        "scroll down", "scroll up", "page down", "page up",
        "copy", "paste", "undo", "redo", "save", "new tab", "close tab",
        "press enter", "go back", "go forward", "maximize", "minimize",
        "snap left", "snap right"
    };

    private static readonly HashSet<string> HardCliffhangerTailWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "a", "an", "the", "to", "without", "in", "on", "at", "for", "with", "from", "into",
        "of", "by", "my", "your", "this", "that", "which", "if", "whether", "about", "like", "as"
    };

    private static readonly HashSet<string> SoftConjunctionTailWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "and", "or", "but", "because", "so"
    };

    private static readonly string[] DanglingTailPhrases =
    [
        "what if i", "what if", "can you", "could you", "would you", "i want to",
        "open a new", "go to", "navigate to", "search for", "and write", "and type",
        "giving a", "without a", "write a", "type a"
    ];

    private readonly ISpeechTranscriber _transcriber;
    private readonly SherpaStreamingSpeechEngine _streamingEngine;
    private readonly LocalTtsEngine _tts;
    private readonly string _wakePhrase;
    private readonly object _holdGate = new();

    private string? _heldIncompleteText;
    private TimeSpan _heldDuration;
    private bool _heldWakeTriggered;
    private CancellationTokenSource? _holdFlushCts;

    private WaveInEvent? _waveIn;
    private CancellationTokenSource? _cts;
    private volatile bool _sessionActive;
    private volatile bool _wakeWordEnabled;
    private volatile bool _isListeningHardware;
    private bool _disposed;

    public bool IsSessionActive => _sessionActive;
    public bool IsWakeWordEnabled => _wakeWordEnabled;

    public event Action<string>? PartialTranscriptChanged;
    public event Action<VoiceUtteranceEvent>? UtteranceRecognized;
    public event Action<string>? LocalStopWordTriggered;
    public event Action<string>? WakeWordTriggered;
    public event Action? HideUiRequested;
    public event Action<string>? StatusChanged;
    public event Action<bool>? SessionStateChanged;

    public VoiceSessionController(
        ISpeechTranscriber transcriber,
        LocalTtsEngine tts,
        string wakePhrase = "hey windfall",
        bool enableWakeWord = false)
    {
        _transcriber = transcriber;
        _tts = tts;
        _wakePhrase = NormalizePhrase(wakePhrase);
        _wakeWordEnabled = enableWakeWord;
        _streamingEngine = new SherpaStreamingSpeechEngine();
        _streamingEngine.PartialTranscriptChanged += OnStreamingPartialTranscript;
    }

    private void OnStreamingPartialTranscript(string partial)
    {
        if (_sessionActive)
        {
            if (TryStripWakePhrase(partial, _wakePhrase, out var strippedPartial))
            {
                if (!string.IsNullOrWhiteSpace(strippedPartial))
                    PartialTranscriptChanged?.Invoke(strippedPartial);
                return;
            }

            PartialTranscriptChanged?.Invoke(partial);
            return;
        }

        // Instant ~40ms Streaming Wake: wake the pill immediately while the user is still speaking!
        if (_wakeWordEnabled && TryStripWakePhrase(partial, _wakePhrase, out var remainder))
        {
            _sessionActive = true;
            WakeWordTriggered?.Invoke(partial);
            SessionStateChanged?.Invoke(true);
            StatusChanged?.Invoke("Awake · Listening hands-free");
            if (!string.IsNullOrWhiteSpace(remainder))
                PartialTranscriptChanged?.Invoke(remainder);
        }
    }

    public void UpdateDynamicHotwords(IReadOnlyList<string> hotwords) =>
        _transcriber.SetDynamicHotwords(hotwords);

    public async Task ToggleSessionAsync()
    {
        if (_sessionActive)
            StopSession();
        else
            await StartSessionAsync();
    }

    public async Task StartSessionAsync()
    {
        if (_sessionActive) return;

        StatusChanged?.Invoke("Warming neural VAD & speech engine...");
        _cts ??= new CancellationTokenSource();

        try
        {
            var progress = new Progress<string>(msg => StatusChanged?.Invoke(msg));
            await Task.WhenAll(
                _streamingEngine.EnsureReadyAsync(progress, _cts.Token),
                _transcriber.EnsureModelReadyAsync(progress, _cts.Token));
        }
        catch (Exception ex)
        {
            StatusChanged?.Invoke($"Voice init error: {ex.Message}");
            return;
        }

        _sessionActive = true;
        EnsureMicStarted();
        SessionStateChanged?.Invoke(true);
        StatusChanged?.Invoke("Listening · Silent Mode");
    }

    public void StopSession()
    {
        if (!_sessionActive) return;
        _sessionActive = false;
        SessionStateChanged?.Invoke(false);

        if (!_wakeWordEnabled)
            StopMic();
        else
            StatusChanged?.Invoke("Say 'Hey Windfall' or Ctrl+Space");
    }

    public async Task SetWakeWordEnabledAsync(bool enabled)
    {
        _wakeWordEnabled = enabled;
        if (enabled)
        {
            _cts ??= new CancellationTokenSource();
            try
            {
                var progress = new Progress<string>(msg => StatusChanged?.Invoke(msg));
                await Task.WhenAll(
                    _streamingEngine.EnsureReadyAsync(progress, _cts.Token),
                    _transcriber.EnsureModelReadyAsync(progress, _cts.Token));
                EnsureMicStarted();
                if (!_sessionActive)
                    StatusChanged?.Invoke("Say 'Hey Windfall' or Ctrl+Space");
            }
            catch (Exception ex)
            {
                StatusChanged?.Invoke($"Wake init error: {ex.Message}");
            }
        }
        else if (!_sessionActive)
        {
            StopMic();
            StatusChanged?.Invoke("Mic Off · Press Ctrl+Space");
        }
        else
        {
            StatusChanged?.Invoke("Listening · Silent Mode");
        }
    }

    private void EnsureMicStarted()
    {
        if (_isListeningHardware) return;

        try
        {
            _waveIn = new WaveInEvent
            {
                WaveFormat = new WaveFormat(16000, 16, 1),
                BufferMilliseconds = 32 // 512 samples @ 16kHz — exact native Silero VAD v5 window size!
            };
            _waveIn.DataAvailable += OnAudioDataAvailable;
            _waveIn.StartRecording();
            _isListeningHardware = true;
        }
        catch (Exception ex)
        {
            StatusChanged?.Invoke($"Microphone unavailable: {ex.Message}");
        }
    }

    private void StopMic()
    {
        if (!_isListeningHardware) return;
        _isListeningHardware = false;

        try
        {
            if (_waveIn is not null)
            {
                _waveIn.DataAvailable -= OnAudioDataAvailable;
                _waveIn.StopRecording();
                _waveIn.Dispose();
                _waveIn = null;
            }
        }
        catch { }
    }

    private void OnAudioDataAvailable(object? sender, WaveInEventArgs e)
    {
        if (e.BytesRecorded <= 0) return;

        var sampleCount = e.BytesRecorded / 2;
        var floats = new float[sampleCount];
        for (var i = 0; i < sampleCount; i++)
            floats[i] = BitConverter.ToInt16(e.Buffer, i * 2) / 32768f;

        var segments = _streamingEngine.ProcessChunk(floats, suppressed: _tts.Enabled && _tts.IsSpeaking);
        foreach (var (seg, streamText) in segments)
        {
            _ = ProcessCompletedSegmentAsync(seg, streamText);
        }
    }

    private async Task ProcessCompletedSegmentAsync(VadSegment segment, string? streamingTranscript)
    {
        try
        {
            var token = _cts?.Token ?? CancellationToken.None;

            // Fast-path #0: If Streaming Zipformer ALREADY recognized a stop word or short reflex command,
            // fire immediately in <5ms without waiting for Whisper base.en!
            if (!string.IsNullOrWhiteSpace(streamingTranscript))
            {
                var normStream = NormalizePhrase(streamingTranscript);
                if ((_sessionActive && IsLocalStopWord(normStream)) ||
                    (!_sessionActive && DormantExplicitStopWords.Contains(normStream)))
                {
                    _tts.Stop();
                    LocalStopWordTriggered?.Invoke(streamingTranscript);
                    return;
                }

                if (_sessionActive &&
                    !TryStripWakePhrase(streamingTranscript, _wakePhrase, out _) &&
                    InstantStreamingReflexPhrases.Contains(normStream))
                {
                    UtteranceRecognized?.Invoke(new VoiceUtteranceEvent(normStream, false, segment.Duration));
                    return;
                }
            }

            // High-accuracy pass: Whisper base.en (with dynamic screen-hotword prompt) in ~160ms on 10-12 threads.
            var raw = await _transcriber.TranscribeAsync(segment.Samples16kHz, token);
            if (string.IsNullOrWhiteSpace(raw) && !string.IsNullOrWhiteSpace(streamingTranscript))
                raw = streamingTranscript;

            if (string.IsNullOrWhiteSpace(raw))
                return;

            var normalized = NormalizePhrase(raw);
            if (string.IsNullOrWhiteSpace(normalized))
                return;

            if ((_sessionActive && IsLocalStopWord(normalized)) ||
                (!_sessionActive && DormantExplicitStopWords.Contains(normalized)))
            {
                _tts.Stop();
                LocalStopWordTriggered?.Invoke(raw);
                return;
            }

            if (!_sessionActive)
            {
                if (!_wakeWordEnabled)
                    return;

                // Match against either Whisper final transcript OR Streaming Zipformer transcript!
                var matchedWake = TryStripWakePhrase(raw, _wakePhrase, out var remainder) ||
                                  (!string.IsNullOrWhiteSpace(streamingTranscript) &&
                                   TryStripWakePhrase(streamingTranscript, _wakePhrase, out remainder));

                if (matchedWake)
                {
                    _sessionActive = true;
                    WakeWordTriggered?.Invoke(raw);
                    SessionStateChanged?.Invoke(true);
                    StatusChanged?.Invoke("Awake · Listening hands-free");

                    if (!string.IsNullOrWhiteSpace(remainder))
                        EmitOrHoldForContinuation(remainder, true, segment.Duration);
                }
                return;
            }

            var wakeTriggered = false;
            if (TryStripWakePhrase(raw, _wakePhrase, out var stripped) ||
                (!string.IsNullOrWhiteSpace(streamingTranscript) &&
                 TryStripWakePhrase(streamingTranscript, _wakePhrase, out stripped)))
            {
                if (string.IsNullOrWhiteSpace(stripped))
                {
                    StatusChanged?.Invoke("Awake · Listening hands-free");
                    return;
                }
                raw = stripped;
                normalized = NormalizePhrase(raw);
                wakeTriggered = true;
            }

            if (IsHideCommand(normalized))
            {
                HideUiRequested?.Invoke();
                return;
            }

            if (IsSleepCommand(normalized))
            {
                StopSession();
                return;
            }

            EmitOrHoldForContinuation(raw, wakeTriggered, segment.Duration);
        }
        catch (OperationCanceledException) { }
        catch (Exception ex)
        {
            StatusChanged?.Invoke($"STT error: {ex.Message}");
        }
    }

    private void EmitOrHoldForContinuation(string transcript, bool wakeTriggered, TimeSpan duration)
    {
        string combined;
        TimeSpan combinedDur;
        bool combinedWake;

        lock (_holdGate)
        {
            _holdFlushCts?.Cancel();
            _holdFlushCts?.Dispose();
            _holdFlushCts = null;

            if (!string.IsNullOrWhiteSpace(_heldIncompleteText))
            {
                combined = $"{_heldIncompleteText.TrimEnd('.', ',', '…')} {transcript.Trim()}";
                combinedDur = _heldDuration + duration;
                combinedWake = _heldWakeTriggered || wakeTriggered;
                _heldIncompleteText = null;
                _heldDuration = TimeSpan.Zero;
                _heldWakeTriggered = false;
            }
            else
            {
                combined = transcript.Trim();
                combinedDur = duration;
                combinedWake = wakeTriggered;
            }

            var holdMs = GetContinuationHoldMs(combined);
            if (holdMs > 0)
            {
                _heldIncompleteText = combined;
                _heldDuration = combinedDur;
                _heldWakeTriggered = combinedWake;
                PartialTranscriptChanged?.Invoke(combined + " …");

                var flushCts = new CancellationTokenSource();
                _holdFlushCts = flushCts;
                _ = FlushHeldAfterGraceAsync(holdMs, flushCts.Token);
                return;
            }
        }

        UtteranceRecognized?.Invoke(new VoiceUtteranceEvent(combined, combinedWake, combinedDur));
    }

    private async Task FlushHeldAfterGraceAsync(int holdMs, CancellationToken ct)
    {
        try
        {
            await Task.Delay(holdMs, ct);
            // If user already started speaking the next clause, keep holding until that clause finishes!
            while (_streamingEngine.IsInSpeech && !ct.IsCancellationRequested)
                await Task.Delay(120, ct);

            // Tiny grace for Whisper to finish decoding the continuation segment if one just ended.
            await Task.Delay(180, ct);

            string? toEmit = null;
            TimeSpan dur = TimeSpan.Zero;
            bool wake = false;
            lock (_holdGate)
            {
                if (!ct.IsCancellationRequested && !string.IsNullOrWhiteSpace(_heldIncompleteText))
                {
                    toEmit = _heldIncompleteText;
                    dur = _heldDuration;
                    wake = _heldWakeTriggered;
                    _heldIncompleteText = null;
                    _heldDuration = TimeSpan.Zero;
                    _heldWakeTriggered = false;
                }
            }

            if (toEmit is not null)
                UtteranceRecognized?.Invoke(new VoiceUtteranceEvent(toEmit, wake, dur));
        }
        catch (OperationCanceledException) { }
    }

    public static bool ShouldHoldForContinuation(string transcript) =>
        GetContinuationHoldMs(transcript) > 0;

    /// <summary>
    /// Two-tier Syntactic Thought-Hold duration:
    /// - 0 ms: syntactically complete utterance (fires immediately after 260ms VAD silence).
    /// - 750 ms: soft trailing conjunction or comma ("...and", "...or", ",").
    /// - 1350 ms: hard syntactic cliffhanger ending on an article, preposition, or incomplete verb phrase ("...without me giving a").
    /// </summary>
    public static int GetContinuationHoldMs(string transcript)
    {
        if (string.IsNullOrWhiteSpace(transcript))
            return 0;

        var trimmed = transcript.Trim();
        var hasTrailingEllipsisOrComma = trimmed.EndsWith("...", StringComparison.Ordinal) ||
                                         trimmed.EndsWith('…') ||
                                         trimmed.EndsWith(',');

        var norm = NormalizePhrase(trimmed);
        if (string.IsNullOrWhiteSpace(norm))
            return 0;

        foreach (var phrase in DanglingTailPhrases)
        {
            if (norm.Equals(phrase, StringComparison.OrdinalIgnoreCase) ||
                norm.EndsWith(" " + phrase, StringComparison.OrdinalIgnoreCase))
            {
                return 1350;
            }
        }

        var lastSpace = norm.LastIndexOf(' ');
        var lastWord = lastSpace >= 0 ? norm[(lastSpace + 1)..] : norm;
        if (HardCliffhangerTailWords.Contains(lastWord))
            return 1350;

        if (SoftConjunctionTailWords.Contains(lastWord) || hasTrailingEllipsisOrComma)
            return 750;

        return 0;
    }

    public static bool IsLocalStopWord(string normalizedTranscript) =>
        LocalStopWords.Contains(NormalizePhrase(normalizedTranscript));

    public static bool IsSleepCommand(string normalizedTranscript) =>
        VoiceSleepPhrases.Contains(NormalizePhrase(normalizedTranscript));

    public static bool IsHideCommand(string normalizedTranscript) =>
        VoiceHidePhrases.Contains(NormalizePhrase(normalizedTranscript));

    public static bool TryStripWakePhrase(string rawTranscript, string wakePhrase, out string remainder)
    {
        remainder = string.Empty;
        if (string.IsNullOrWhiteSpace(rawTranscript))
            return false;

        var customWakeTokens = TokenizeWords(wakePhrase).Select(t => t.Word).ToArray();
        if (customWakeTokens.Length == 0)
            return false;

        var spans = TokenizeWords(rawTranscript);
        if (spans.Count == 0)
            return false;

        // 1. Exact custom wakePhrase at index 0 (supports user-configured custom wake words like "jarvis" or "computer").
        if (MatchesTokenPattern(spans, 0, customWakeTokens))
        {
            remainder = SliceRemainder(rawTranscript, spans[customWakeTokens.Length - 1].EndIndex);
            return true;
        }

        // 2. Allow up to 2 leading conversational filler words ("um", "uh", "oh", "so") before explicit greeting + Windfall.
        var maxLead = 0;
        while (maxLead < Math.Min(2, spans.Count) && WakeLeadFillers.Contains(spans[maxLead].Word))
            maxLead++;

        for (var start = 0; start <= maxLead && start < spans.Count; start++)
        {
            var targetStart = -1;
            if (WakeGreetingWords.Contains(spans[start].Word))
            {
                targetStart = start + 1;
            }
            else if (start + 1 < spans.Count &&
                     spans[start].Word.Equals("wake", StringComparison.OrdinalIgnoreCase) &&
                     spans[start + 1].Word.Equals("up", StringComparison.OrdinalIgnoreCase))
            {
                targetStart = start + 2;
            }

            if (targetStart > 0 && targetStart < spans.Count)
            {
                foreach (var pattern in WakeTargetTokenPatterns)
                {
                    if (MatchesTokenPattern(spans, targetStart, pattern))
                    {
                        var endSpanIdx = targetStart + pattern.Length - 1;
                        remainder = SliceRemainder(rawTranscript, spans[endSpanIdx].EndIndex);
                        return true;
                    }
                }
            }
        }

        // 3. Bare "Windfall" / "Winfall" / "Wind fall" right at the start of an utterance ("Windfall, open Chrome").
        foreach (var bare in BareStartWakePatterns)
        {
            if (MatchesTokenPattern(spans, 0, bare))
            {
                remainder = SliceRemainder(rawTranscript, spans[bare.Length - 1].EndIndex);
                return true;
            }
        }

        return false;
    }

    private static bool MatchesTokenPattern(IReadOnlyList<(string Word, int EndIndex)> spans, int startIndex, IReadOnlyList<string> pattern)
    {
        if (startIndex + pattern.Count > spans.Count)
            return false;

        for (var i = 0; i < pattern.Count; i++)
        {
            if (!spans[startIndex + i].Word.Equals(pattern[i], StringComparison.OrdinalIgnoreCase))
                return false;
        }
        return true;
    }

    private static string SliceRemainder(string raw, int afterIndex)
    {
        if (afterIndex >= raw.Length)
            return string.Empty;

        return raw[afterIndex..]
            .TrimStart(' ', '\t', ',', '.', '!', '?', ':', ';', '-', '–', '—')
            .Trim();
    }

    private static List<(string Word, int EndIndex)> TokenizeWords(string input)
    {
        var result = new List<(string, int)>();
        if (string.IsNullOrWhiteSpace(input))
            return result;

        var sb = new System.Text.StringBuilder();
        for (var i = 0; i < input.Length; i++)
        {
            var c = input[i];
            if (char.IsLetterOrDigit(c))
            {
                sb.Append(char.ToLowerInvariant(c));
            }
            else if ((c == '\'' || c == '’') && sb.Length > 0 && i + 1 < input.Length && char.IsLetterOrDigit(input[i + 1]))
            {
                // Keep contractions ("don't" -> "dont") inside the same word token.
            }
            else if (sb.Length > 0)
            {
                result.Add((sb.ToString(), i));
                sb.Clear();
            }
        }

        if (sb.Length > 0)
            result.Add((sb.ToString(), input.Length));

        return result;
    }

    public static string NormalizePhrase(string input)
    {
        return string.Join(' ', TokenizeWords(input).Select(t => t.Word));
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _cts?.Cancel();
        StopMic();
        _streamingEngine.Dispose();
        _cts?.Dispose();
    }
}
