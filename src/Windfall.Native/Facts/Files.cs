using System.Collections.Concurrent;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>What takes the place on the disks, and what the user's own files are. Counted when it is asked for, and for a few seconds at the most.</summary>
internal static class Files
{
    /// <summary>The longest a count goes on. Whoever waits for the answer waits a little longer than this.</summary>
    public static readonly TimeSpan AtMost = TimeSpan.FromSeconds(6);

    private const double GB = 1 << 30, MB = 1 << 20;

    private static readonly Dictionary<string, string> Kinds = new(
        from kind in new (string Name, string Ends)[]
        {
            ("photos", "jpg jpeg heic heif dng cr2 cr3 nef arw raw rw2 orf"), ("other pictures", "png gif webp bmp tif tiff svg avif psd"), ("films", "mp4 mov avi mkv wmv webm m4v mts 3gp"),
            ("music and sound", "mp3 wav flac m4a aac ogg wma"), ("documents", "doc docx odt rtf pdf txt md xls xlsx ods csv ppt pptx odp pages numbers key epub"), ("packed files", "zip 7z rar iso gz tar")
        }
        from end in kind.Ends.Split(' ')
        select KeyValuePair.Create("." + end, kind.Name), StringComparer.OrdinalIgnoreCase);

    // ---- What takes the place

    public static string? Space(Func<string, bool> isPrivate)
    {
        var disks = DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady).ToArray();
        return disks.Length == 0 ? null : string.Join('\n', disks.SelectMany(d => Space(d.RootDirectory.FullName, d.TotalSize - d.AvailableFreeSpace, AtMost / disks.Length, isPrivate)
            .Prepend(FormattableString.Invariant($"{d.Name[..2]} {d.AvailableFreeSpace / GB:0.#} GB free of {d.TotalSize / GB:0} GB. What takes the most of it, a folder with all that is in it:"))));
    }

    internal static IEnumerable<string> Space(string root, long used, TimeSpan atMost, Func<string, bool> isPrivate)
    {
        var large = new ConcurrentBag<Walk.Seen>();
        var least = Math.Max(used / 100, 100 << 20);
        var walk = Walk.Through([root], atMost, found: f => { if (f.IsHere && f.Size >= least) large.Add(f); });
        var rows = Heaviest(walk.Folders, least).Select(f => (f.Path, f.Size)).Concat(large.Select(f => (f.Path, f.Size)))
            .Where(r => !IsPrivate(r.Path, isPrivate)).OrderByDescending(r => r.Size).Take(20).Select(r => $"{Named(r.Path, 200)}, {Much(r.Size)}").ToArray();
        return [.. rows, .. walk.IsWhole ? [] : new[] { FormattableString.Invariant($"The time did not suffice for all of it: these are the least they can be, after {atMost.TotalSeconds:0} seconds of counting") },
            "Some files stand in two places in the Windows folder and are counted twice there, and folders that only an administrator may open are not counted"];
    }

    /// <summary>The folders worth naming: each that holds much, but not one that is nearly all the same as a folder in it, for then that one says more.</summary>
    internal static IEnumerable<Walk.Folder> Heaviest(IReadOnlyCollection<Walk.Folder> folders, long least)
    {
        var heavy = folders.Where(f => f.Size >= least).ToArray();
        var heaviestIn = heavy.Where(f => f.Parent is not null).GroupBy(f => f.Parent!).ToDictionary(g => g.Key, g => g.Max(f => f.Size));
        return heavy.Where(f => f.Depth is > 0 and <= 5 && !(heaviestIn.TryGetValue(f, out var most) && most > f.Size * 0.8));
    }

    // ---- The user's own files

    public static string Own(Func<string, bool> isPrivate) => Own(OwnPlaces(), AtMost, isPrivate, DateTime.Now);

    internal static string Own(IReadOnlyList<string> places, TimeSpan atMost, Func<string, bool> isPrivate, DateTime now)
    {
        var time = Stopwatch.StartNew();
        var all = new ConcurrentBag<Walk.Seen>();
        // What programs keep for themselves is nobody's "my files": it is hidden, begins with a dot, or is what a project was built from.
        var walk = Walk.Through(places, atMost * 0.7, (path, says) => (says & (FileAttributes.Hidden | FileAttributes.System)) != 0 || Path.GetFileName(path) is ['.', ..] or "node_modules" or "AppData" or "__pycache__" or "venv", all.Add);
        var files = all.Where(f => f.Name is not (['.', ..] or ['~', '$', ..] or "desktop.ini" or "Thumbs.db") && !IsPrivate(f.Path, isPrivate)).ToArray();

        var rows = new List<string>
        {
            $"Counted: {string.Join(", ", places.Select(p => Named(p, 200)))}, with all folders in them but hidden ones and what programs keep for themselves",
            $"{Count(files.Length)} files, {Much(files.Sum(f => f.Size))}{(walk.IsWhole ? "" : ". The time did not suffice for all of them, so there are more")}"
        };
        rows.AddRange(from f in files let kind = Kinds.GetValueOrDefault(Path.GetExtension(f.Name)) where kind is not null group f by kind into them orderby them.Count() descending
                      select $"{them.Key}: {Count(them.Count())}, {Much(them.Sum(f => f.Size))}{(them.Key is "photos" or "films" ? $", by the year of the file: {Years(them)}" : "")}. Most of them in {Named(Most(them), 200)}");
        rows.Add("The largest:");
        rows.AddRange(files.OrderByDescending(f => f.Size).Take(12).Select(Row));
        rows.Add("Changed last:");
        rows.AddRange(files.Where(f => f.Changed <= now.AddDays(1)).OrderByDescending(f => f.Changed).Take(20).Select(Row));
        var twice = Twice(files, atMost - time.Elapsed, out var isWhole);
        rows.Add(twice.Count == 0 && isWhole ? "No document, picture, film or sound was found twice" : $"The very same in more than one place{(isWhole ? "" : ", as far as the time sufficed")}:");
        rows.AddRange(twice);
        return string.Join('\n', rows);
    }

    private static string Row(Walk.Seen f) => $"{Named(f.Path, 260)}, {Much(f.Size)}, {f.Changed.ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture)}{(f.IsHere ? "" : ", kept on the web")}";

    private static string Years(IEnumerable<Walk.Seen> files) => string.Join(", ", files.GroupBy(f => f.Changed.Year).OrderByDescending(y => y.Key).Take(15).Select(y => $"{y.Key}: {Count(y.Count())}"));

    private static string Most(IEnumerable<Walk.Seen> files) => files.GroupBy(f => f.In.Path).MaxBy(g => g.Count())!.Key;

    /// <summary>Files of the same size are read, and are the same when what is in them is. One that is only on the web is never fetched for it.</summary>
    internal static IReadOnlyList<string> Twice(IEnumerable<Walk.Seen> files, TimeSpan atMost, out bool isWhole)
    {
        var time = Stopwatch.StartNew();
        var found = new List<(long Size, Walk.Seen[] Them)>();
        isWhole = true;
        foreach (var alike in files.Where(f => f is { IsHere: true, Size: > 0 } && Kinds.ContainsKey(Path.GetExtension(f.Name))).GroupBy(f => (f.Size, Path.GetExtension(f.Name).ToLowerInvariant())).Where(g => g.Skip(1).Any())
            .OrderByDescending(g => g.Key.Item2 is ".doc" or ".docx" or ".pdf" or ".odt" or ".xlsx").ThenByDescending(g => g.Key.Size))
        {
            if (time.Elapsed > atMost) { isWhole = false; break; }
            found.AddRange(alike.GroupBy(f => Mark(f.Path, f.Size)).Where(g => g.Key is not null && g.Skip(1).Any()).Select(g => (alike.Key.Size, g.OrderBy(f => f.Changed).ToArray())));
        }
        return [.. found.Take(12).Select(g => $"{string.Join(" = ", g.Them.Take(4).Select(f => Named(f.Path, 200)))}{(g.Them.Length > 4 ? $" and {g.Them.Length - 4} more" : "")}, {Much(g.Size)} each"),
            .. found.Count > 12 ? new[] { $"and {found.Count - 12} more like that" } : []];
    }

    // The beginning, the middle and the end of a large one say enough, and all of a small one is read.
    private static string? Mark(string path, long size)
    {
        const int Piece = 256 * 1024;
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, 1);
            using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            var buffer = new byte[Piece];
            foreach (var at in size <= Piece * 3 ? Enumerable.Range(0, (int)(size / Piece) + 1).Select(i => (long)i * Piece) : [0, size / 2, size - Piece])
            {
                file.Position = at;
                hash.AppendData(buffer.AsSpan(0, file.ReadAtLeast(buffer, Piece, false)));
            }
            return Convert.ToHexString(hash.GetHashAndReset());
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return null; }
    }

    // ---- Common to both

    /// <summary>The user's folder, and those of their own that were moved out of it.</summary>
    private static string[] OwnPlaces()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        return [home, .. new[] { Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.MyDocuments, Environment.SpecialFolder.MyPictures, Environment.SpecialFolder.MyMusic, Environment.SpecialFolder.MyVideos }
            .Select(Environment.GetFolderPath).Where(f => f.Length > 0 && !f.StartsWith(home + "\\", StringComparison.OrdinalIgnoreCase)).Distinct(StringComparer.OrdinalIgnoreCase)];
    }

    private static bool IsPrivate(string path, Func<string, bool> isPrivate) => path.Split('\\').Any(p => p.Length > 0 && isPrivate(p));

    private static string Count(int n) => n.ToString("#,0", CultureInfo.InvariantCulture);

    private static string Much(long size) => size >= GB ? FormattableString.Invariant($"{size / GB:0.#} GB") : size >= MB ? FormattableString.Invariant($"{size / MB:0.#} MB") : FormattableString.Invariant($"{Math.Max(size, 0) / 1024.0:0} kB");
}
