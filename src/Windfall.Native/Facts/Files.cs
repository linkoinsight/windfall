using System.Collections.Concurrent;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Windfall.Core.Assistants;
using Windfall.Core.Undo;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>What takes the place on the disks, and what the user's own files are. Counted when it is asked for, and for a few seconds at the most.</summary>
internal static class Files
{
    /// <summary>The longest a count goes on. Whoever waits for the answer waits a little longer than this.</summary>
    public static readonly TimeSpan AtMost = TimeSpan.FromSeconds(6);

    private const double GB = 1 << 30, MB = 1 << 20;

    // How many are told of the largest, the latest and those there twice, and how many are kept for it, since some of them may not be named.
    private const int Told = 10, Kept = 60;

    // Smaller ones are there twice by the thousand without anybody having put them there, and give no place back.
    private const int SmallestTwice = 4096;

    // Each hand keeps no more than so many files to compare. Nobody has as many of their own, and a program's do not have to fill the memory.
    private const int MostCompared = 40_000;

    private static readonly Dictionary<string, string> Kinds = new(
        from kind in new (string Name, string Ends)[]
        {
            ("photos", "jpg jpeg heic heif dng cr2 cr3 nef arw raw rw2 orf"), ("other pictures", "png gif webp bmp tif tiff svg avif psd"), ("films", "mp4 mov avi mkv wmv webm m4v mts 3gp"),
            ("music and sound", "mp3 wav flac m4a aac ogg wma"), ("documents", "doc docx odt rtf pdf txt md xls xlsx ods csv ppt pptx odp pages numbers epub"), ("packed files", "zip 7z rar iso gz tar")
        }
        from end in kind.Ends.Split(' ')
        select KeyValuePair.Create("." + end, kind.Name), StringComparer.OrdinalIgnoreCase);

    // ---- What takes the place

    public static string? Space(Func<string, bool> isPrivate)
    {
        var disks = DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady).ToArray();
        return disks.Length == 0 ? null : string.Join('\n', disks.AsParallel().AsOrdered().WithDegreeOfParallelism(disks.Length).Select(d => string.Join('\n', Space(d.RootDirectory.FullName, d.TotalSize - d.AvailableFreeSpace, AtMost, isPrivate)
            .Prepend(FormattableString.Invariant($"{d.Name[..2]} {d.AvailableFreeSpace / GB:0.#} GB free of {d.TotalSize / GB:0} GB. What takes the most of it, a folder with all that is in it:")))));
    }

    internal static IEnumerable<string> Space(string root, long used, TimeSpan atMost, Func<string, bool> isPrivate)
    {
        var large = new ConcurrentBag<Walk.Seen>();
        var least = Math.Max(used / 100, 100 << 20);
        var walk = Walk.Through([root], atMost, found: f => { if (f.IsHere && f.Size >= least) large.Add(f); });
        var rows = Heaviest(walk.Folders, least, isPrivate).Select(f => (f.Path, f.Size)).Concat(large.Where(f => MayBeNamed(f.Path, isPrivate)).Select(f => (f.Path, f.Size)))
            .OrderByDescending(r => r.Size).Take(20).Select(r => $"{Named(r.Path, 200)}, {Much(r.Size)}").ToArray();
        return [.. rows.Length > 0 ? rows : [$"nothing in it takes more than {Much(least)}"],
            .. walk.IsWhole ? [] : new[] { "Not all of it could be looked through: these are the least they can be" },
            .. root.Equals(Path.GetPathRoot(Environment.SystemDirectory), StringComparison.OrdinalIgnoreCase) ? new[] { "Some files stand in two places in the Windows folder and are counted twice there" } : [],
            "Folders that only an administrator may open are not counted"];
    }

    /// <summary>The folders worth naming: each that holds much, but not one that is nearly all the same as a folder in it that is named too, for then that one says more.</summary>
    internal static IEnumerable<Walk.Folder> Heaviest(IReadOnlyCollection<Walk.Folder> folders, long least, Func<string, bool> isPrivate)
    {
        var heavy = folders.Where(f => f.Depth > 0 && f.Size >= least && MayBeNamed(f.Path, isPrivate)).ToArray();
        var heaviestIn = heavy.GroupBy(f => f.Parent!).ToDictionary(g => g.Key, g => g.Max(f => f.Size));
        return heavy.Where(f => !(heaviestIn.TryGetValue(f, out var most) && most > f.Size * 0.8));
    }

    // ---- The user's own files

    public static string Own(Func<string, bool> isPrivate) => Own(OwnPlaces(isPrivate), AtMost, isPrivate, DateTime.Now);

    internal static string Own(IReadOnlyList<string> places, TimeSpan atMost, Func<string, bool> isPrivate, DateTime now)
    {
        var time = Stopwatch.StartNew();
        using var hands = new ThreadLocal<Tally>(() => new(now), trackAllValues: true);
        // What programs keep for themselves is nobody's "my files": it is hidden, begins with a dot, or is what a project was built from.
        var walk = Walk.Through(places, atMost * 0.7, (path, says) => (says & (FileAttributes.Hidden | FileAttributes.System)) != 0 ||
            Path.GetFileName(path) is var name && (name is ['.', ..] or "node_modules" or "AppData" or "__pycache__" or "venv" or "bin" or "obj" || isPrivate(name)), f => hands.Value!.Add(f));
        foreach (var hand in hands.Values) hand.LeaveFolder();
        var all = hands.Values.SelectMany(t => t.Sums).ToArray();

        var rows = new List<string>
        {
            $"Counted: {string.Join(", ", places.Select(p => Named(p, 200)))}, with all folders in them but hidden ones and what programs keep for themselves",
            $"{Total(all)}{(walk.IsWhole ? "" : ". Not all of it could be looked through, so there are more")}{(walk.HasUnfetched ? ". Folders that are only on the web were not looked into" : "")}"
        };
        rows.AddRange(from s in all group s by s.Key.Kind into them orderby them.Key == Other, them.Sum(s => s.Value.Files) descending
                      let most = hands.Values.Where(t => t.Most.ContainsKey(them.Key)).Select(t => t.Most[them.Key]).MaxBy(m => m.Files)
                      select $"{them.Key}: {Total(them)}{(them.Key is "photos" or "films" ? $". By the year of the file: {Years(them)}" : "")}. The folder with the most of them: {Named(most.In.Path, 200)}, {Count(most.Files)}");
        rows.AddRange(Rows("The largest", hands.Values.SelectMany(t => t.Largest.UnorderedItems).OrderByDescending(f => f.Priority).Select(f => f.Element)));
        rows.AddRange(Rows("Changed last", hands.Values.SelectMany(t => t.Latest.UnorderedItems).OrderByDescending(f => f.Priority).Select(f => f.Element)));

        var twice = Twice(hands.Values.SelectMany(t => t.MayBeTwice).Where(f => MayBeNamed(f.Name, isPrivate)), atMost - time.Elapsed, out var isWhole);
        var among = all.Any(s => s.Value.OnWeb > 0) ? " Those only on the web were not compared." : "";
        rows.Add((twice.Count, walk.IsWhole && isWhole && hands.Values.All(t => t.MayBeTwice.Count < MostCompared)) switch
        {
            (0, true) => $"No document, picture, film, sound or packed file of 4 kB or more is there twice.{among}",
            (0, false) => $"Nothing was found twice, but not all could be compared.{among}",
            (_, var isAll) => $"The very same in more than one place{(isAll ? "" : ", as far as could be compared")} (of large ones the beginning, the middle and the end were compared).{among}"
        });
        rows.AddRange(twice);
        return string.Join('\n', rows);

        IEnumerable<string> Rows(string what, IEnumerable<Walk.Seen> files) => files.Where(f => MayBeNamed(f.Name, isPrivate)).Take(Told).Select(Row).ToArray() is { Length: > 0 } some ? some.Prepend(what + ":") : [];
    }

    private const string Other = "other files";

    private readonly record struct Sum(int Files, int OnWeb, long Here, long Web);

    /// <summary>What one hand has seen. Each has its own, so that none waits for another, and only what is told is kept: there may be a million files.</summary>
    private sealed class Tally(DateTime now)
    {
        // A folder is gone through by one hand from its beginning to its end, so its files come one after the other.
        private readonly Dictionary<string, int> _inThis = [];
        private Walk.Folder? _this;

        public Dictionary<(string Kind, int Year), Sum> Sums { get; } = [];
        public Dictionary<string, (Walk.Folder In, int Files)> Most { get; } = [];
        public PriorityQueue<Walk.Seen, long> Largest { get; } = new();
        public PriorityQueue<Walk.Seen, DateTime> Latest { get; } = new();
        public List<Walk.Seen> MayBeTwice { get; } = [];

        public void Add(Walk.Seen f)
        {
            if (f.Name is ['.', ..] or ['~', '$', ..] or "desktop.ini" or "Thumbs.db") return;
            var kind = Kinds.GetValueOrDefault(Path.GetExtension(f.Name));
            ref var sum = ref CollectionsMarshal.GetValueRefOrAddDefault(Sums, (kind ?? Other, kind is "photos" or "films" ? f.Changed.Year : 0), out _);
            sum = f.IsHere ? sum with { Files = sum.Files + 1, Here = sum.Here + f.Size } : sum with { Files = sum.Files + 1, OnWeb = sum.OnWeb + 1, Web = sum.Web + f.Size };
            if (f.In != _this) LeaveFolder();
            _this = f.In;
            _inThis[kind ?? Other] = _inThis.GetValueOrDefault(kind ?? Other) + 1;
            Keep(Largest, f, f.Size);
            // A day that has not come yet says nothing about when it was changed.
            if (f.Changed <= now.AddDays(1)) Keep(Latest, f, f.Changed);
            if (kind is not null && f is { IsHere: true, Size: >= SmallestTwice } && MayBeTwice.Count < MostCompared) MayBeTwice.Add(f);
        }

        /// <summary>Called once more when all is over, for the last one.</summary>
        public void LeaveFolder()
        {
            foreach (var (kind, files) in _inThis) if (!Most.TryGetValue(kind, out var most) || files > most.Files) Most[kind] = (_this!, files);
            _inThis.Clear();
        }

        private static void Keep<T>(PriorityQueue<Walk.Seen, T> those, Walk.Seen f, T by)
        {
            if (those.Count < Kept) those.Enqueue(f, by);
            else those.EnqueueDequeue(f, by);
        }
    }

    private static string Total(IEnumerable<KeyValuePair<(string Kind, int Year), Sum>> of)
    {
        var all = of.Aggregate(new Sum(), (s, one) => new(s.Files + one.Value.Files, s.OnWeb + one.Value.OnWeb, s.Here + one.Value.Here, s.Web + one.Value.Web));
        return $"{Count(all.Files)} files, {Much(all.Here)}{(all.OnWeb == 0 ? "" : $", and {Count(all.OnWeb)} of them only on the web, another {Much(all.Web)}")}";
    }

    private static string Years(IEnumerable<KeyValuePair<(string Kind, int Year), Sum>> of)
    {
        var years = of.GroupBy(s => s.Key.Year).OrderByDescending(y => y.Key).Select(y => (y.Key, Files: y.Sum(s => s.Value.Files))).ToArray();
        return string.Join(", ", years.Take(15).Select(y => $"{y.Key}: {Count(y.Files)}").Concat(years.Length > 15 ? [$"earlier: {Count(years.Skip(15).Sum(y => y.Files))}"] : []));
    }

    private static string Row(Walk.Seen f) => $"{Named(f.Path, 260)}, {Much(f.Size)}, {f.Changed.ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture)}{(f.IsHere ? "" : ", only on the web")}";

    /// <summary>Files of the same size are read, and are the same when what is in them is. None that is only on the web may be among them: reading it would fetch it.</summary>
    internal static IReadOnlyList<string> Twice(IEnumerable<Walk.Seen> files, TimeSpan atMost, out bool isWhole)
    {
        var time = Stopwatch.StartNew();
        var found = new List<(long Size, Walk.Seen[] Them)>();
        foreach (var alike in files.GroupBy(f => (f.Size, End: Path.GetExtension(f.Name).ToLowerInvariant())).Where(g => g.Skip(1).Any())
            .OrderByDescending(g => g.Key.End is ".doc" or ".docx" or ".pdf" or ".odt" or ".xlsx").ThenByDescending(g => g.Key.Size))
        {
            if (time.Elapsed > atMost) break;
            found.AddRange(alike.GroupBy(f => time.Elapsed > atMost ? null : Mark(f.Path, f.Size)).Where(g => g.Key is not null && g.Skip(1).Any()).Select(g => (alike.Key.Size, g.OrderBy(f => f.Changed).ToArray())));
        }
        isWhole = time.Elapsed <= atMost;
        return [.. found.Take(Told).Select(g => $"{string.Join(" = ", g.Them.Take(4).Select(f => Named(f.Path, 200)))}{(g.Them.Length > 4 ? $" and {g.Them.Length - 4} more" : "")}, {Much(g.Size)} each"),
            .. found.Count > Told ? new[] { $"and {Count(found.Count - Told)} more like that" } : []];
    }

    // The beginning, the middle and the end of a large one say enough, and all of a small one is read.
    private static string? Mark(string path, long size)
    {
        const int Piece = 256 * 1024;
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, 1);
            using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            // It was cut or grew since it was counted.
            if (file.Length != size) return null;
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

    private static readonly string Home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);

    private static string[] OwnPlaces(Func<string, bool> isPrivate) => Apart([Home, .. UserFolders.All(Home).Select(f => f.Path).Where(f => Directory.Exists(f) && MayBeNamed(f, isPrivate))]);

    /// <summary>Without those that lie in another one of them, or what is in them would be counted twice.</summary>
    internal static string[] Apart(IEnumerable<string> places)
    {
        var all = places.Select(p => p.TrimEnd('\\')).Where(p => p.Length > 0).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        return [.. all.Where(p => !all.Any(q => p.StartsWith(q + "\\", StringComparison.OrdinalIgnoreCase))).Select(p => p.EndsWith(':') ? p + "\\" : p)];
    }

    /// <summary>Not what the user keeps from the assistant, in whatever folder of theirs it lies, and not what holds keys.</summary>
    private static bool MayBeNamed(string path, Func<string, bool> isPrivate) => !UndoTrail.HoldsKeys(path) &&
        !(path.StartsWith(Home + "\\", StringComparison.OrdinalIgnoreCase) ? path[Home.Length..] : path).Split('\\').Any(p => p.Length > 0 && isPrivate(p));

    private static string Count(int n) => n.ToString("#,0", CultureInfo.InvariantCulture);

    private static string Much(long size) => size >= GB ? FormattableString.Invariant($"{size / GB:0.#} GB") : size >= MB ? FormattableString.Invariant($"{size / MB:0.#} MB") : FormattableString.Invariant($"{size / 1024.0:0} kB");
}
