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
    private volatile bool _disposed;
    private bool _waits;
    private string? _unsaid;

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

    /// <summary>True while the natural voice is on its way to somebody who has just asked to hear one. The last thing there was to read is read when it has come, or cannot.</summary>
    public bool Waits
    {
        set
        {
            string? unsaid;
            lock (_gate) (unsaid, _unsaid, _waits) = (_unsaid, null, value);
            if (unsaid is not null) SpeakAsync(unsaid, evenIfOff: true);
        }
    }

    /// <param name="evenIfOff">They have asked to hear this.</param>
    public void SpeakAsync(string text, bool evenIfOff = false)
    {
        if (!(Enabled || evenIfOff) || string.IsNullOrWhiteSpace(text))
            return;

        lock (_gate)
        {
            if (_disposed) return;
            if (_waits)
            {
                _unsaid = text;
                return;
            }
            _synth.SpeakAsyncCancelAll();
            _isSpeaking = false;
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
        lock (_gate)
        {
            if (_disposed) return;
            _unsaid = null;
            _natural.Stop();
            _synth.SpeakAsyncCancelAll();
            _isSpeaking = false;
        }
    }

    public void Dispose()
    {
        if (_disposed) return;
        Stop();
        lock (_gate) _disposed = true;
        _natural.Dispose();
        _synth.Dispose();
    }
}
