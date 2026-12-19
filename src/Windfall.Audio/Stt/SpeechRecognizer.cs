using SherpaOnnx;

namespace Windfall.Audio.Stt;

public interface ISpeechRecognizer : IDisposable
{
    /// <summary>The words in a piece of 16 kHz sound, with capital letters and punctuation. Empty when there are none.</summary>
    string Recognize(float[] samples);
}

/// <summary>Turns speech into text on this computer. The language is found out from the speech itself.</summary>
public sealed class ParakeetRecognizer : ISpeechRecognizer
{
    private readonly OfflineRecognizer _recognizer;
    private readonly object _gate = new();
    private bool _disposed;

    public ParakeetRecognizer(string folder)
    {
        var config = new OfflineRecognizerConfig();
        config.ModelConfig.Transducer.Encoder = Path.Combine(folder, "encoder.int8.onnx");
        config.ModelConfig.Transducer.Decoder = Path.Combine(folder, "decoder.int8.onnx");
        config.ModelConfig.Transducer.Joiner = Path.Combine(folder, "joiner.int8.onnx");
        config.ModelConfig.Tokens = Path.Combine(folder, "tokens.txt");
        config.ModelConfig.ModelType = "nemo_transducer";
        config.ModelConfig.NumThreads = Math.Clamp(Environment.ProcessorCount / 2, 2, 6);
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
