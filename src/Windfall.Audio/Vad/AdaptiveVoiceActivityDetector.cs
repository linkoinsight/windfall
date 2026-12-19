namespace Windfall.Audio.Vad;

public sealed record VadSegment(float[] Samples16kHz, TimeSpan Duration);

/// <summary>
/// Ultra-low-CPU (<0.5%) adaptive Voice Activity Detector for 16kHz mono float PCM.
/// Tracks dynamic room noise floor, maintains a 320ms pre-roll ring buffer so initial syllables
/// are never clipped, and emits clean utterance segments on speech endpointing.
/// </summary>
public sealed class AdaptiveVoiceActivityDetector
{
    private const int SampleRate = 16000;
    private const int FrameSamples = 320; // 20ms @ 16kHz
    private const int PreRollFrames = 16; // 320ms pre-roll

    private readonly Queue<float[]> _preRoll = new(PreRollFrames + 2);
    private readonly List<float> _activeBuffer = new(SampleRate * 10);
    private readonly List<float> _residual = new(FrameSamples * 2);

    private float _noiseFloorRms = 0.006f;
    private readonly float _minSpeechRms;
    private readonly int _speechStartFramesRequired;
    private readonly int _silenceEndFramesRequired;
    private readonly int _maxUtteranceSamples;

    private bool _inSpeech;
    private int _consecutiveSpeechFrames;
    private int _consecutiveSilenceFrames;

    public float CurrentRms { get; private set; }
    public bool IsSpeechActive => _inSpeech;

    public AdaptiveVoiceActivityDetector(
        float minSpeechRms = 0.015f,
        int speechStartMs = 80,
        int silenceEndMs = 360,
        int maxUtteranceSeconds = 20)
    {
        _minSpeechRms = minSpeechRms;
        _speechStartFramesRequired = Math.Max(2, speechStartMs / 20);
        _silenceEndFramesRequired = Math.Max(10, silenceEndMs / 20);
        _maxUtteranceSamples = SampleRate * Math.Clamp(maxUtteranceSeconds, 5, 60);
    }

    public void Reset()
    {
        _preRoll.Clear();
        _activeBuffer.Clear();
        _residual.Clear();
        _inSpeech = false;
        _consecutiveSpeechFrames = 0;
        _consecutiveSilenceFrames = 0;
    }

    /// <summary>
    /// Feeds raw 16kHz float samples [-1, 1]. Returns zero or more completed speech segments.
    /// When <paramref name="suppressed"/> is true (e.g. local TTS playback), noise-only frames
    /// are ignored so speaker bleed never self-triggers the mic.
    /// </summary>
    public IReadOnlyList<VadSegment> ProcessSamples(ReadOnlySpan<float> samples, bool suppressed = false)
    {
        var emitted = new List<VadSegment>();
        for (var i = 0; i < samples.Length; i++)
            _residual.Add(samples[i]);

        while (_residual.Count >= FrameSamples)
        {
            var frame = _residual.GetRange(0, FrameSamples).ToArray();
            _residual.RemoveRange(0, FrameSamples);

            var rms = ComputeRms(frame);
            CurrentRms = rms;

            if (suppressed)
            {
                if (_inSpeech)
                {
                    _inSpeech = false;
                    _activeBuffer.Clear();
                    _consecutiveSpeechFrames = 0;
                    _consecutiveSilenceFrames = 0;
                }
                continue;
            }

            var zcr = ComputeZeroCrossingRate(frame);
            var dynamicThreshold = Math.Max(_minSpeechRms, _noiseFloorRms * 2.6f);
            // Human voiced/fricative speech falls in a wide ZCR band; excludes pure DC hum.
            var isSpeechFrame = rms >= dynamicThreshold && zcr is >= 0.005f and <= 0.45f;

            if (!_inSpeech)
            {
                // Slowly adapt ambient noise floor during silence.
                if (!isSpeechFrame)
                {
                    _noiseFloorRms = _noiseFloorRms * 0.96f + rms * 0.04f;
                    _noiseFloorRms = Math.Clamp(_noiseFloorRms, 0.002f, 0.035f);
                }

                EnqueuePreRoll(frame);

                if (isSpeechFrame)
                {
                    _consecutiveSpeechFrames++;
                    if (_consecutiveSpeechFrames >= _speechStartFramesRequired)
                    {
                        _inSpeech = true;
                        _consecutiveSilenceFrames = 0;
                        _activeBuffer.Clear();
                        foreach (var pre in _preRoll)
                            _activeBuffer.AddRange(pre);
                        _preRoll.Clear();
                    }
                }
                else
                {
                    _consecutiveSpeechFrames = 0;
                }
            }
            else
            {
                _activeBuffer.AddRange(frame);

                if (isSpeechFrame)
                {
                    _consecutiveSilenceFrames = 0;
                }
                else
                {
                    _consecutiveSilenceFrames++;
                }

                if (_consecutiveSilenceFrames >= _silenceEndFramesRequired ||
                    _activeBuffer.Count >= _maxUtteranceSamples)
                {
                    var segmentSamples = _activeBuffer.ToArray();
                    _activeBuffer.Clear();
                    _inSpeech = false;
                    _consecutiveSpeechFrames = 0;
                    _consecutiveSilenceFrames = 0;

                    if (segmentSamples.Length >= SampleRate / 4) // Ignore ultra-short <250ms clicks/pops
                    {
                        emitted.Add(new VadSegment(
                            segmentSamples,
                            TimeSpan.FromSeconds((double)segmentSamples.Length / SampleRate)));
                    }
                }
            }
        }

        return emitted;
    }

    private void EnqueuePreRoll(float[] frame)
    {
        if (_preRoll.Count >= PreRollFrames)
            _preRoll.Dequeue();
        _preRoll.Enqueue(frame);
    }

    public static float ComputeRms(ReadOnlySpan<float> samples)
    {
        if (samples.Length == 0) return 0f;
        double sumSq = 0;
        for (var i = 0; i < samples.Length; i++)
            sumSq += samples[i] * samples[i];
        return (float)Math.Sqrt(sumSq / samples.Length);
    }

    public static float ComputeZeroCrossingRate(ReadOnlySpan<float> samples)
    {
        if (samples.Length < 2) return 0f;
        var crossings = 0;
        for (var i = 1; i < samples.Length; i++)
        {
            if ((samples[i - 1] >= 0 && samples[i] < 0) || (samples[i - 1] < 0 && samples[i] >= 0))
                crossings++;
        }
        return (float)crossings / (samples.Length - 1);
    }
}
