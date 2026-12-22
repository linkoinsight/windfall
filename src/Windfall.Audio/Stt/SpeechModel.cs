using System.Globalization;
using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using Windfall.Core.Safety;

namespace Windfall.Audio.Stt;

/// <summary>
/// A speech model by NVIDIA (CC-BY-4.0) that runs on this computer. Everybody has English. Whoever speaks another language too has the larger one, which hears 25.
/// Fetched once, from an address that cannot change, continued where it stopped, and checked before it is used.
/// </summary>
public sealed class SpeechModel
{
    private sealed record Part(string Name, long Bytes, string Sha256);

    /// <summary>Parakeet TDT 110M. A fifth of the size, a third of the memory and twice as quick, and next to as good at English. Of other languages it understands nothing.</summary>
    public static readonly SpeechModel English = new("parakeet-tdt-110m-en", "https://github.com/linkoinsight/windfall/releases/download/speech-en-1/",
    [
        new("tokens.txt", 9953, "450e56bd2f036fe5b6aa821865838cc5aa9d8b0106134ce9a9ba0664abe6cd10"),
        new("joiner.int8.onnx", 1411403, "bf7dff69e9f2cdbe9943d70da358f38b361c115ba0105bae7e908e0d6ec782f6"),
        new("decoder.int8.onnx", 3955863, "f7c331c5504c2e593c76ed22b728e3f554af6c4a383dde862e719ced08b1da19"),
        new("encoder.int8.onnx", 131113202, "0f35509ddeb9b39002fb077d979a9fe74f06eb0bc4dd5c34f512f82e5111d657")
    ]);

    /// <summary>Parakeet TDT 0.6B v3.</summary>
    public static readonly SpeechModel Many = new("parakeet-tdt-0.6b-v3", "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/47ae16ffe8296c615b38407145d645adf5f9e8c0/",
    [
        new("tokens.txt", 93939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
        new("joiner.int8.onnx", 6355277, "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"),
        new("decoder.int8.onnx", 11845274, "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"),
        new("encoder.int8.onnx", 653312901, "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8")
    ]);

    private readonly string _name, _source;
    private readonly Part[] _parts;

    private SpeechModel(string name, string source, Part[] parts) => (_name, _source, _parts) = (name, source, parts);

    // What the larger one hears besides English.
    private static readonly HashSet<string> More = new(StringComparer.OrdinalIgnoreCase)
        { "bg", "hr", "cs", "da", "nl", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt", "pl", "pt", "ro", "sk", "sl", "es", "sv", "ru", "uk" };

    // Where English is what most people speak, whatever else is spoken there too.
    private static readonly HashSet<string> EnglishCountries = new(StringComparer.OrdinalIgnoreCase) { "US", "GB", "IE", "CA", "AU", "NZ" };

    public static SpeechModel For(SpokenLanguages chosen, LanguagesInUse person) => For(chosen, person, Many.IsHere);

    internal static SpeechModel For(SpokenLanguages chosen, LanguagesInUse person, bool hasMany) => chosen switch
    {
        SpokenLanguages.English => English,
        SpokenLanguages.Many => Many,
        // What is here already hears English as well.
        _ => hasMany || person.Languages.Count == 0 || SpeaksMore(person) ? Many : English
    };

    /// <summary>Many who speak Swedish have Windows in English. The keyboard and the country tell.</summary>
    private static bool SpeaksMore(LanguagesInUse person)
    {
        var countries = person.Countries.Concat(person.Languages.Select(l => l[(l.LastIndexOf('-') + 1)..])).Where(c => c.Length == 2 && !EnglishCountries.Contains(c)).ToHashSet(StringComparer.OrdinalIgnoreCase);
        // "English (Europe)" is en-150.
        return person.Languages.Any(l => More.Contains(l.Split('-')[0]) || l.EndsWith("-150", StringComparison.Ordinal)) ||
            CultureInfo.GetCultures(CultureTypes.SpecificCultures).Any(c => More.Contains(c.TwoLetterISOLanguageName) && countries.Contains(c.Name[(c.Name.LastIndexOf('-') + 1)..]));
    }

    /// <summary>How much of it there is to fetch, in millions of bytes.</summary>
    public int Megabytes => (int)(_parts.Sum(p => p.Bytes) / 1_000_000);

    public string Folder => Path.Combine(WindfallPaths.ModelsDir, _name);

    public bool IsHere => _parts.All(p => SizeOf(p.Name) == p.Bytes);

    /// <summary>All of it is here, or somebody has wanted it and it is on its way.</summary>
    public bool IsBegun => _parts.Any(p => SizeOf(p.Name) > 0 || SizeOf(p.Name + ".part") > 0);

    /// <summary>Takes the one that is not used off the disk, or what had been fetched of it.</summary>
    public static void RemoveOthers(SpeechModel used)
    {
        var other = used == Many ? English : Many;
        try { if (Directory.Exists(other.Folder)) Directory.Delete(other.Folder, recursive: true); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Still in use, and gone the next time. */ }
    }

    /// <param name="progress">How much has been fetched, from 0 to 1.</param>
    public async Task FetchAsync(IProgress<double>? progress, CancellationToken ct)
    {
        if (IsHere) return;
        Directory.CreateDirectory(Folder);

        var missing = _parts.Sum(p => p.Bytes - Math.Min(p.Bytes, SizeOf(p.Name) + SizeOf(p.Name + ".part")));
        if (FreeSpace(Folder) < missing + 200_000_000)
            throw new IOException($"Voice needs {missing / 1_000_000 + 200} MB of free disk space.");

        using var http = new HttpClient { Timeout = Timeout.InfiniteTimeSpan };
        http.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("Windfall", "1.0"));
        var total = (double)_parts.Sum(p => p.Bytes);
        var before = 0L;
        foreach (var part in _parts)
        {
            var done = before;
            if (SizeOf(part.Name) != part.Bytes)
                await FetchPartAsync(http, part, got => progress?.Report((done + got) / total), ct);
            before += part.Bytes;
            progress?.Report(before / total);
        }
    }

    private static readonly TimeSpan Quiet = TimeSpan.FromSeconds(30);

    // ERROR_DISK_FULL and ERROR_HANDLE_DISK_FULL.
    private static bool IsDiskFull(Exception ex) => (ex.HResult & 0xFFFF) is 0x70 or 0x27;

    private static long FreeSpace(string folder)
    {
        try { return new DriveInfo(Path.GetPathRoot(Path.GetFullPath(folder))!).AvailableFreeSpace; }
        // A folder on another computer does not say.
        catch (Exception ex) when (ex is ArgumentException or IOException or UnauthorizedAccessException) { return long.MaxValue; }
    }

    private long SizeOf(string name) => new FileInfo(Path.Combine(Folder, name)) is { Exists: true } f ? f.Length : 0;

    private async Task FetchPartAsync(HttpClient http, Part part, Action<long> progress, CancellationToken ct)
    {
        var target = Path.Combine(Folder, part.Name);
        var partial = target + ".part";
        var had = SizeOf(part.Name + ".part");
        for (var attempt = 1; ; attempt++)
        {
            try
            {
                await DownloadAsync(http, part, partial, progress, ct);
                break;
            }
            // The network going away for a moment is no reason to begin all of it again. When there is none, whoever waits is told soon.
            catch (Exception ex) when (ex is HttpRequestException or IOException or TimeoutException && !IsDiskFull(ex) && !ct.IsCancellationRequested && attempt < (SizeOf(part.Name + ".part") > had ? 8 : 3))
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

    private async Task DownloadAsync(HttpClient http, Part part, string partial, Action<long> progress, CancellationToken ct)
    {
        try { await DownloadUntilQuietAsync(http, part, partial, progress, ct); }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested) { throw new TimeoutException("The connection has gone quiet."); }
    }

    private async Task DownloadUntilQuietAsync(HttpClient http, Part part, string partial, Action<long> progress, CancellationToken ct)
    {
        var have = new FileInfo(partial) is { Exists: true } f ? f.Length : 0;
        if (have > part.Bytes) { File.Delete(partial); have = 0; }
        if (have == part.Bytes) return;

        using var request = new HttpRequestMessage(HttpMethod.Get, _source + part.Name);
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
