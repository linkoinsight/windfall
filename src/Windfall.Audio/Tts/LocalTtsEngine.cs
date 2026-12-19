using System.Speech.Synthesis;

namespace Windfall.Audio.Tts;

/// <summary>
/// Lightweight, zero-token local Windows TTS engine with barge-in cancellation
/// and IsSpeaking flag for microphone auto-ducking (AEC guard).
/// </summary>
public sealed class LocalTtsEngine : IDisposable
{
    private readonly SpeechSynthesizer _synth;
    private readonly object _gate = new();
    private volatile bool _isSpeaking;
    private bool _disposed;

    public bool IsSpeaking => _isSpeaking;
    public bool Enabled { get; set; } = true;

    public LocalTtsEngine()
    {
        _synth = new SpeechSynthesizer
        {
            Rate = 1,
            Volume = 85
        };
        _synth.SetOutputToDefaultAudioDevice();
        _synth.SpeakStarted += (_, _) => _isSpeaking = true;
        _synth.SpeakCompleted += (_, _) => _isSpeaking = false;

        // Prefer a modern English voice if available.
        try
        {
            var preferred = _synth.GetInstalledVoices()
                .Where(v => v.Enabled)
                .Select(v => v.VoiceInfo)
                .FirstOrDefault(v => v.Name.Contains("Zira", StringComparison.OrdinalIgnoreCase) ||
                                     v.Name.Contains("Aria", StringComparison.OrdinalIgnoreCase) ||
                                     v.Culture.TwoLetterISOLanguageName.Equals("en", StringComparison.OrdinalIgnoreCase));
            if (preferred is not null)
                _synth.SelectVoice(preferred.Name);
        }
        catch
        {
            // Keep Windows default voice.
        }
    }

    public void SpeakAsync(string text, bool interruptCurrent = true)
    {
        if (!Enabled || _disposed || string.IsNullOrWhiteSpace(text))
            return;

        lock (_gate)
        {
            if (interruptCurrent)
                _synth.SpeakAsyncCancelAll();
            _isSpeaking = true;
            _synth.SpeakAsync(text.Trim());
        }
    }

    public void Stop()
    {
        if (_disposed) return;
        lock (_gate)
        {
            _synth.SpeakAsyncCancelAll();
            _isSpeaking = false;
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        Stop();
        _synth.Dispose();
    }
}
