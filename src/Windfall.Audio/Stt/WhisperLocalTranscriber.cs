using System.Text;
using Whisper.net;
using Whisper.net.Ggml;
using Windfall.Core.Safety;

namespace Windfall.Audio.Stt;

public interface ISpeechTranscriber : IDisposable
{
    bool IsReady { get; }
    void SetDynamicHotwords(IReadOnlyList<string> hotwords);
    Task EnsureModelReadyAsync(IProgress<string>? status = null, CancellationToken ct = default);
    Task<string> TranscribeAsync(float[] samples16kHz, CancellationToken ct = default);
}

/// <summary>
/// High-accuracy local CPU speech-to-text powered by whisper.cpp (ggml-base.en.bin)
/// running across up to 12 AVX2 threads with dynamic screen-context hotword prompting.
/// </summary>
public sealed class WhisperLocalTranscriber : ISpeechTranscriber
{
    private readonly GgmlType _modelType;
    private readonly string _modelPath;
    private readonly SemaphoreSlim _initLock = new(1, 1);
    private readonly SemaphoreSlim _inferLock = new(1, 1);

    private WhisperFactory? _factory;
    private WhisperProcessor? _processor;
    private string _currentPrompt = "Vocabulary: Windfall, Hey Windfall, Notepad, Antigravity, Chrome, Edge, VS Code, Explorer, Settings.";
    private string _builtWithPrompt = string.Empty;

    public bool IsReady => _factory is not null;
    public string ModelPath => _modelPath;

    public WhisperLocalTranscriber(GgmlType modelType = GgmlType.BaseEn, string? customModelPath = null)
    {
        _modelType = modelType;
        WindfallPaths.EnsureDirectories();
        var fileName = modelType switch
        {
            GgmlType.TinyEn => "ggml-tiny.en.bin",
            GgmlType.BaseEn => "ggml-base.en.bin",
            GgmlType.SmallEn => "ggml-small.en.bin",
            _ => $"ggml-{modelType.ToString().ToLowerInvariant()}.bin"
        };
        _modelPath = customModelPath ?? Path.Combine(WindfallPaths.ModelsDir, fileName);
    }

    public void SetDynamicHotwords(IReadOnlyList<string> hotwords)
    {
        if (hotwords.Count == 0) return;
        var prompt = "Vocabulary: Windfall, Hey Windfall, " + string.Join(", ", hotwords.Take(26)) + ".";
        _currentPrompt = prompt;
    }

    public async Task EnsureModelReadyAsync(IProgress<string>? status = null, CancellationToken ct = default)
    {
        if (_factory is not null)
            return;

        await _initLock.WaitAsync(ct);
        try
        {
            if (_factory is not null)
                return;

            if (!File.Exists(_modelPath))
            {
                status?.Report($"Downloading Whisper ({Path.GetFileName(_modelPath)})...");
                Directory.CreateDirectory(Path.GetDirectoryName(_modelPath)!);

                var tmpPath = _modelPath + ".downloading";
                using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(10) };
                var downloader = new WhisperGgmlDownloader(http);
                await using (var modelStream = await downloader.GetGgmlModelAsync(_modelType, cancellationToken: ct))
                await using (var fileStream = File.Create(tmpPath))
                {
                    await modelStream.CopyToAsync(fileStream, ct);
                }
                File.Move(tmpPath, _modelPath, overwrite: true);
            }

            _factory = WhisperFactory.FromPath(_modelPath);
            RebuildProcessorIfNeeded();
        }
        finally
        {
            _initLock.Release();
        }
    }

    private void RebuildProcessorIfNeeded()
    {
        if (_factory is null) return;
        if (_processor is not null && _builtWithPrompt == _currentPrompt)
            return;

        _processor?.Dispose();
        var threads = Math.Clamp(Environment.ProcessorCount - 4, 6, 12);
        _builtWithPrompt = _currentPrompt;
        _processor = _factory.CreateBuilder()
            .WithLanguage("en")
            .WithThreads(threads)
            .WithNoContext()
            .WithSingleSegment()
            .WithPrompt(_builtWithPrompt)
            .Build();
    }

    public async Task<string> TranscribeAsync(float[] samples16kHz, CancellationToken ct = default)
    {
        if (samples16kHz.Length == 0)
            return string.Empty;

        await EnsureModelReadyAsync(ct: ct);
        if (_factory is null)
            return string.Empty;

        await _inferLock.WaitAsync(ct);
        try
        {
            RebuildProcessorIfNeeded();
            if (_processor is null)
                return string.Empty;

            var sb = new StringBuilder();
            await foreach (var segment in _processor.ProcessAsync(samples16kHz, ct))
            {
                var txt = segment.Text?.Trim();
                if (!string.IsNullOrEmpty(txt) && !IsWhisperArtifact(txt))
                {
                    if (sb.Length > 0) sb.Append(' ');
                    sb.Append(txt);
                }
            }
            return sb.ToString().Trim();
        }
        finally
        {
            _inferLock.Release();
        }
    }

    public static bool IsWhisperArtifact(string text)
    {
        var t = text.Trim();
        var lower = t.ToLowerInvariant().TrimEnd('.', '!', '?', ',');
        return lower is "" or "bye" or "goodbye" or "thank you" or "thanks" or "thanks for watching"
                   or "thank you for watching" or "you" or "mbc" or "hmm" or "uh" or "um"
                   or "city council" or "commands for windfall desktop agent" ||
               lower.StartsWith("vocabulary:", StringComparison.Ordinal) ||
               lower.StartsWith("hey windfall, windfall,", StringComparison.Ordinal) ||
               t.Equals("[BLANK_AUDIO]", StringComparison.OrdinalIgnoreCase) ||
               t.Equals("(silence)", StringComparison.OrdinalIgnoreCase) ||
               t.Equals("[inaudible]", StringComparison.OrdinalIgnoreCase) ||
               (t.StartsWith('[') && t.EndsWith(']')) ||
               (t.StartsWith('(') && t.EndsWith(')'));
    }

    public void Dispose()
    {
        _processor?.Dispose();
        _factory?.Dispose();
        _initLock.Dispose();
        _inferLock.Dispose();
    }
}
