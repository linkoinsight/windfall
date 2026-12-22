using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using Windfall.Core.Safety;

namespace Windfall.Audio.Stt;

/// <summary>
/// The speech model: NVIDIA Parakeet TDT 0.6B v3 (CC-BY-4.0), which understands 25 European languages and runs on this computer.
/// Fetched once, from an address that cannot change, continued where it stopped, and checked before it is used.
/// </summary>
public static class SpeechModel
{
    private sealed record Part(string Name, long Bytes, string Sha256);

    private const string Source = "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/";

    private static readonly Part[] Parts =
    [
        new("tokens.txt", 93939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
        new("joiner.int8.onnx", 6355277, "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"),
        new("decoder.int8.onnx", 11845274, "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"),
        new("encoder.int8.onnx", 653312901, "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8")
    ];

    public static string Folder => Path.Combine(WindfallPaths.ModelsDir, "parakeet-tdt-0.6b-v3");

    public static bool IsHere => Parts.All(p => new FileInfo(Path.Combine(Folder, p.Name)) is { Exists: true } f && f.Length == p.Bytes);

    /// <summary>All of it is here, or somebody has wanted it and it is on its way.</summary>
    public static bool IsBegun => Parts.Any(p => SizeOf(p.Name) > 0 || SizeOf(p.Name + ".part") > 0);

    /// <param name="progress">How much has been fetched, from 0 to 1.</param>
    public static async Task FetchAsync(IProgress<double>? progress, CancellationToken ct)
    {
        if (IsHere) return;
        Directory.CreateDirectory(Folder);

        var missing = Parts.Sum(p => p.Bytes - Math.Min(p.Bytes, SizeOf(p.Name) + SizeOf(p.Name + ".part")));
        if (new DriveInfo(Path.GetPathRoot(Path.GetFullPath(Folder))!).AvailableFreeSpace < missing + 200_000_000)
            throw new IOException($"Voice needs {missing / 1_000_000 + 200} MB of free disk space.");

        using var http = new HttpClient { Timeout = Timeout.InfiniteTimeSpan };
        http.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("Windfall", "1.0"));
        var total = (double)Parts.Sum(p => p.Bytes);
        var before = 0L;
        foreach (var part in Parts)
        {
            var done = before;
            if (SizeOf(part.Name) != part.Bytes)
                await FetchPartAsync(http, part, got => progress?.Report((done + got) / total), ct);
            before += part.Bytes;
            progress?.Report(before / total);
        }
    }

    private static readonly TimeSpan Quiet = TimeSpan.FromSeconds(30);

    private static long SizeOf(string name) => new FileInfo(Path.Combine(Folder, name)) is { Exists: true } f ? f.Length : 0;

    private static async Task FetchPartAsync(HttpClient http, Part part, Action<long> progress, CancellationToken ct)
    {
        var target = Path.Combine(Folder, part.Name);
        var partial = target + ".part";
        for (var attempt = 1; ; attempt++)
        {
            try
            {
                await DownloadAsync(http, part, partial, progress, ct);
                break;
            }
            // The network going away for a moment is no reason to begin 650 MB again.
            catch (Exception ex) when (attempt < 8 && !ct.IsCancellationRequested && ex is HttpRequestException or IOException or TimeoutException or OperationCanceledException)
            {
                await Task.Delay(TimeSpan.FromSeconds(Math.Min(30, 1 << attempt)), ct);
            }
        }

        await using (var file = File.OpenRead(partial))
        {
            var found = Convert.ToHexStringLower(await SHA256.HashDataAsync(file, ct));
            if (found != part.Sha256)
            {
                file.Close();
                File.Delete(partial);
                throw new InvalidDataException("The speech model did not arrive intact. It will be fetched again the next time.");
            }
        }
        File.Move(partial, target, overwrite: true);
    }

    private static async Task DownloadAsync(HttpClient http, Part part, string partial, Action<long> progress, CancellationToken ct)
    {
        var have = new FileInfo(partial) is { Exists: true } f ? f.Length : 0;
        if (have > part.Bytes) { File.Delete(partial); have = 0; }
        if (have == part.Bytes) return;

        using var request = new HttpRequestMessage(HttpMethod.Get, Source + part.Name);
        if (have > 0) request.Headers.Range = new RangeHeaderValue(have, null);
        // A connection that has gone quiet counts as lost, also before the first byte.
        using var quiet = CancellationTokenSource.CreateLinkedTokenSource(ct);
        quiet.CancelAfter(Quiet);
        using var response = await http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, quiet.Token);
        response.EnsureSuccessStatusCode();
        if (response.StatusCode != HttpStatusCode.PartialContent) have = 0;

        await using var from = await response.Content.ReadAsStreamAsync(quiet.Token);
        await using var to = new FileStream(partial, have > 0 ? FileMode.Append : FileMode.Create, FileAccess.Write, FileShare.Read, 1 << 20);
        var buffer = new byte[1 << 18];
        while (true)
        {
            quiet.CancelAfter(Quiet);
            var n = await from.ReadAsync(buffer, quiet.Token);
            if (n == 0) break;
            await to.WriteAsync(buffer.AsMemory(0, n), ct);
            have += n;
            progress(have);
        }
        if (have < part.Bytes) throw new IOException("The connection closed before everything had arrived.");
    }

    /// <summary>Removes what earlier versions of Windfall fetched and this one no longer uses.</summary>
    public static void RemoveEarlierModels()
    {
        try
        {
            foreach (var old in new[] { "ggml-base.en.bin", "ggml-tiny.en.bin", "ggml-small.en.bin", "silero_vad.onnx" })
                File.Delete(Path.Combine(WindfallPaths.ModelsDir, old));
            var zipformer = Path.Combine(WindfallPaths.ModelsDir, "sherpa-onnx-streaming-zipformer-en-20M-2023-02-17");
            if (Directory.Exists(zipformer)) Directory.Delete(zipformer, recursive: true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Still in use by an older Windfall; gone the next time. */ }
    }
}
