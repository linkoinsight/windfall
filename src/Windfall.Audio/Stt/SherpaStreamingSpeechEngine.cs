using System.Diagnostics;
using SherpaOnnx;
using Windfall.Audio.Vad;
using Windfall.Core.Safety;

namespace Windfall.Audio.Stt;

/// <summary>
/// Real-time neural speech front-end powered by Sherpa-ONNX 2.0.4:
/// 1) Neural Silero VAD v5 (1.8 MB) — rejects desk bumps, typing, and room noise while keeping a 400ms pre-roll.
/// 2) Streaming Zipformer (20M INT8) — decodes live 40ms chunks WHILE you are speaking so words stream
///    onto the Windfall Glass Pill with ~40ms latency.
/// Falls back seamlessly to AdaptiveVoiceActivityDetector if offline during first model download.
/// </summary>
public sealed class SherpaStreamingSpeechEngine : IDisposable
{
    private const string SileroUrl = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx";
    private const string ZipformerArchiveUrl = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17.tar.bz2";
    private const string ZipformerDirName = "sherpa-onnx-streaming-zipformer-en-20M-2023-02-17";

    private const int SampleRate = 16000;
    private const int PreRollChunks = 10; // 10 x 40ms = 400ms pre-roll so initial soft vowels ("Open") are never clipped!

    private readonly SemaphoreSlim _initLock = new(1, 1);
    private readonly object _processGate = new();
    private readonly Queue<float[]> _preRoll = new(PreRollChunks + 2);
    private readonly AdaptiveVoiceActivityDetector _fallbackVad = new(minSpeechRms: 0.016f, speechStartMs: 60, silenceEndMs: 300);

    private VoiceActivityDetector? _sileroVad;
    private OnlineRecognizer? _onlineRecognizer;
    private OnlineStream? _activeStream;
    private bool _wasInSpeech;
    private string _lastPartial = string.Empty;
    private bool _initialized;
    private bool _disposed;

    public bool HasNeuralVad => _sileroVad is not null;
    public bool HasStreamingPartials => _onlineRecognizer is not null;
    public bool IsInSpeech => _wasInSpeech;

    public event Action<string>? PartialTranscriptChanged;

    public async Task EnsureReadyAsync(IProgress<string>? status = null, CancellationToken ct = default)
    {
        if (_initialized) return;

        await _initLock.WaitAsync(ct);
        try
        {
            if (_initialized) return;
            WindfallPaths.EnsureDirectories();

            var sileroPath = Path.Combine(WindfallPaths.ModelsDir, "silero_vad.onnx");
            if (!File.Exists(sileroPath))
            {
                status?.Report("Downloading Silero VAD v5 (1.8 MB)...");
                await DownloadFileAsync(SileroUrl, sileroPath, ct);
            }

            if (File.Exists(sileroPath))
            {
                var vadCfg = new VadModelConfig();
                vadCfg.SileroVad.Model = sileroPath;
                vadCfg.SileroVad.Threshold = 0.42f;
                vadCfg.SileroVad.MinSilenceDuration = 0.26f;
                vadCfg.SileroVad.MinSpeechDuration = 0.16f;
                vadCfg.SileroVad.WindowSize = 512;
                vadCfg.SampleRate = SampleRate;
                _sileroVad = new VoiceActivityDetector(vadCfg, 60.0f);
            }

            // Initialize Streaming Zipformer for live 40ms partial transcripts on the Glass Pill.
            var zipDir = Path.Combine(WindfallPaths.ModelsDir, ZipformerDirName);
            if (!Directory.Exists(zipDir))
            {
                _ = Task.Run(async () =>
                {
                    try
                    {
                        await DownloadAndExtractZipformerAsync(zipDir, CancellationToken.None);
                        TryInitOnlineRecognizer(zipDir);
                    }
                    catch { }
                });
            }
            else
            {
                TryInitOnlineRecognizer(zipDir);
            }

            _initialized = true;
        }
        catch
        {
            // Graceful fallback to AdaptiveVoiceActivityDetector if network unavailable.
            _initialized = true;
        }
        finally
        {
            _initLock.Release();
        }
    }

    private void TryInitOnlineRecognizer(string zipDir)
    {
        try
        {
            if (!Directory.Exists(zipDir)) return;

            var files = Directory.GetFiles(zipDir, "*", SearchOption.TopDirectoryOnly);
            var encoder = files.FirstOrDefault(f => Path.GetFileName(f).StartsWith("encoder", StringComparison.OrdinalIgnoreCase) && f.EndsWith(".int8.onnx", StringComparison.OrdinalIgnoreCase))
                          ?? files.FirstOrDefault(f => Path.GetFileName(f).StartsWith("encoder", StringComparison.OrdinalIgnoreCase) && f.EndsWith(".onnx", StringComparison.OrdinalIgnoreCase));
            var decoder = files.FirstOrDefault(f =>
                              Path.GetFileName(f).StartsWith("decoder", StringComparison.OrdinalIgnoreCase) &&
                              f.EndsWith(".onnx", StringComparison.OrdinalIgnoreCase) &&
                              !f.EndsWith(".int8.onnx", StringComparison.OrdinalIgnoreCase))
                          ?? files.FirstOrDefault(f => Path.GetFileName(f).StartsWith("decoder", StringComparison.OrdinalIgnoreCase) && f.EndsWith(".onnx", StringComparison.OrdinalIgnoreCase));
            var joiner = files.FirstOrDefault(f => Path.GetFileName(f).StartsWith("joiner", StringComparison.OrdinalIgnoreCase) && f.EndsWith(".int8.onnx", StringComparison.OrdinalIgnoreCase))
                         ?? files.FirstOrDefault(f => Path.GetFileName(f).StartsWith("joiner", StringComparison.OrdinalIgnoreCase) && f.EndsWith(".onnx", StringComparison.OrdinalIgnoreCase));
            var tokens = Path.Combine(zipDir, "tokens.txt");

            if (encoder is null || decoder is null || joiner is null || !File.Exists(tokens))
                return;

            var cfg = new OnlineRecognizerConfig();
            cfg.FeatConfig.SampleRate = SampleRate;
            cfg.FeatConfig.FeatureDim = 80;
            cfg.ModelConfig.Transducer.Encoder = encoder;
            cfg.ModelConfig.Transducer.Decoder = decoder;
            cfg.ModelConfig.Transducer.Joiner = joiner;
            cfg.ModelConfig.Tokens = tokens;
            cfg.ModelConfig.NumThreads = 4;
            cfg.ModelConfig.Provider = "cpu";
            cfg.ModelConfig.Debug = 0;

            lock (_processGate)
            {
                _onlineRecognizer = new OnlineRecognizer(cfg);
            }
        }
        catch
        {
            // Keep running with neural VAD + Whisper base.en if streaming model fails to load.
        }
    }

    public IReadOnlyList<(VadSegment Segment, string? StreamingTranscript)> ProcessChunk(float[] chunk16kHz, bool suppressed)
    {
        var completed = new List<(VadSegment, string?)>();
        if (_disposed || chunk16kHz.Length == 0)
            return completed;

        lock (_processGate)
        {
            if (_sileroVad is null)
            {
                var fallbackSegs = _fallbackVad.ProcessSamples(chunk16kHz, suppressed);
                foreach (var s in fallbackSegs)
                    completed.Add((s, null));
                return completed;
            }

            if (suppressed)
            {
                _sileroVad.Clear();
                ResetStreamingState();
                return completed;
            }

            // Maintain 400ms pre-roll ring buffer for online streaming recognizer.
            if (!_wasInSpeech)
            {
                if (_preRoll.Count >= PreRollChunks)
                    _preRoll.Dequeue();
                _preRoll.Enqueue(chunk16kHz);
            }

            _sileroVad.AcceptWaveform(chunk16kHz);
            var inSpeech = _sileroVad.IsSpeechDetected();

            if (inSpeech && _onlineRecognizer is not null)
            {
                if (!_wasInSpeech || _activeStream is null)
                {
                    _activeStream?.Dispose();
                    _activeStream = _onlineRecognizer.CreateStream();
                    _lastPartial = string.Empty;
                    foreach (var pre in _preRoll)
                        _activeStream.AcceptWaveform(SampleRate, pre);
                    _preRoll.Clear();
                }

                _activeStream.AcceptWaveform(SampleRate, chunk16kHz);
                while (_onlineRecognizer.IsReady(_activeStream))
                    _onlineRecognizer.Decode(_activeStream);

                var partial = _onlineRecognizer.GetResult(_activeStream).Text?.Trim() ?? string.Empty;
                if (!string.IsNullOrEmpty(partial) && !partial.Equals(_lastPartial, StringComparison.OrdinalIgnoreCase))
                {
                    _lastPartial = partial;
                    PartialTranscriptChanged?.Invoke(partial);
                }
            }

            _wasInSpeech = inSpeech;

            while (!_sileroVad.IsEmpty())
            {
                var front = _sileroVad.Front();
                _sileroVad.Pop();

                var finalStreamText = string.Empty;
                if (_onlineRecognizer is not null && _activeStream is not null)
                {
                    // Flush tail padding to finalize last word in streaming transducer.
                    _activeStream.AcceptWaveform(SampleRate, new float[SampleRate / 5]);
                    while (_onlineRecognizer.IsReady(_activeStream))
                        _onlineRecognizer.Decode(_activeStream);
                    finalStreamText = _onlineRecognizer.GetResult(_activeStream).Text?.Trim() ?? string.Empty;
                }

                ResetStreamingState();

                if (front.Samples is { Length: >= SampleRate / 4 })
                {
                    var seg = new VadSegment(
                        front.Samples,
                        TimeSpan.FromSeconds((double)front.Samples.Length / SampleRate));
                    completed.Add((seg, string.IsNullOrWhiteSpace(finalStreamText) ? null : finalStreamText));
                }
            }
        }

        return completed;
    }

    private void ResetStreamingState()
    {
        _activeStream?.Dispose();
        _activeStream = null;
        _wasInSpeech = false;
        _lastPartial = string.Empty;
        _preRoll.Clear();
    }

    private static async Task DownloadFileAsync(string url, string destinationPath, CancellationToken ct)
    {
        var tmp = destinationPath + ".downloading";
        using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(3) };
        using var resp = await http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, ct);
        resp.EnsureSuccessStatusCode();
        await using (var src = await resp.Content.ReadAsStreamAsync(ct))
        await using (var dst = File.Create(tmp))
        {
            await src.CopyToAsync(dst, ct);
        }
        File.Move(tmp, destinationPath, overwrite: true);
    }

    private static async Task DownloadAndExtractZipformerAsync(string targetDir, CancellationToken ct)
    {
        var parentDir = Path.GetDirectoryName(targetDir)!;
        var archivePath = Path.Combine(parentDir, ZipformerDirName + ".tar.bz2");
        await DownloadFileAsync(ZipformerArchiveUrl, archivePath, ct);

        var psi = new ProcessStartInfo
        {
            FileName = "tar.exe",
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
            CreateNoWindow = true
        };
        psi.ArgumentList.Add("-xf");
        psi.ArgumentList.Add(archivePath);
        psi.ArgumentList.Add("-C");
        psi.ArgumentList.Add(parentDir);

        using var proc = Process.Start(psi);
        if (proc is not null)
            await proc.WaitForExitAsync(ct);

        try { File.Delete(archivePath); } catch { }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        lock (_processGate)
        {
            _activeStream?.Dispose();
            _onlineRecognizer?.Dispose();
            _sileroVad?.Dispose();
        }
        _initLock.Dispose();
    }
}
