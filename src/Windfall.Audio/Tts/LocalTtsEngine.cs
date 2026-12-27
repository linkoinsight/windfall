using System.Speech.Synthesis;

namespace Windfall.Audio.Tts;

/// <summary>
/// Reads aloud on this computer, in the natural voice when that is here and has learned the language, and otherwise in the one that comes with Windows.
/// Can be cut short, and tells when it is heard, so that Windfall does not listen to itself.
/// </summary>
public sealed class LocalTtsEngine : IDisposable
{
    private readonly SpeechSynthesizer _synth;
    private readonly NaturalVoice _natural = new();
    private readonly object _gate = new();
    private volatile bool _isSpeaking;
    private bool _disposed;

    public bool IsSpeaking => _isSpeaking || _natural.IsHeard;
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

    /// <summary>Something is about to be answered.</summary>
    public void GetReady()
    {
        if (Enabled && !_disposed && NaturalVoice.CanSay("")) _natural.GetReady();
    }

    public void SpeakAsync(string text)
    {
        if (!Enabled || _disposed || string.IsNullOrWhiteSpace(text))
            return;

        lock (_gate)
        {
            _synth.SpeakAsyncCancelAll();
            if (NaturalVoice.CanSay(text))
            {
                _natural.Say(text);
                return;
            }
            _natural.Stop();
            _isSpeaking = true;
            _synth.SpeakAsync(text.Trim());
        }
    }

    public void Stop()
    {
        if (_disposed) return;
        lock (_gate)
        {
            _natural.Stop();
            _synth.SpeakAsyncCancelAll();
            _isSpeaking = false;
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _natural.Dispose();
        _synth.Dispose();
    }
}
