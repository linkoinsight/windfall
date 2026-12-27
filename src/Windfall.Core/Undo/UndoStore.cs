using System.Runtime.InteropServices;
using System.Text.Json;

namespace Windfall.Core.Undo;

/// <summary>What is to be done, and in this order as far as possible: a folder that is gone is made again, something goes back to where it was, a new one goes to the recycle bin, a file gets its old contents, one that is gone is there again.</summary>
public enum UndoKind { Folder, Back, New, Contents, Gone }

/// <summary>Where it belongs, where it was left, how big it was then and when it was written, for something new what it looked like (<see cref="FileIndex.Print"/>), and the copy with its old contents.</summary>
public sealed record UndoChange(UndoKind Kind, string Path, string Now, FileKey Key, long Size = 0, long Written = 0, string? Print = null, string? Kept = null);

/// <summary>What one request or one piece of work did to the user's files, and what it takes to undo it. Left is how many things changed that stay as they are, for it may have been the user, or there is no copy.
/// It is blind when some of it was where Windows keeps no notes of what is changed, so nothing is known.</summary>
public sealed record UndoRecord(string Title, DateTimeOffset At, string Folder, IReadOnlyList<UndoChange> Changes, int Left, bool IsBlind = false);

/// <summary>What was done lately and can still be undone. The copies are the user's own files, so they are kept for a few days and not longer.</summary>
public sealed class UndoStore
{
    private readonly string _root;
    private readonly Lock _gate = new();
    private readonly List<UndoRecord> _records = [];
    private readonly Timer _hourly;

    public UndoStore(string root)
    {
        _root = root;
        foreach (var folder in Directory.Exists(root) ? Directory.GetDirectories(root) : [])
            try { _records.Add(JsonSerializer.Deserialize<UndoRecord>(File.ReadAllText(Path.Combine(folder, "undo.json")))! with { Folder = folder }); }
            // Windfall was closed in the middle of it.
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { Drop(folder); }
        _hourly = new Timer(_ => Tidy(), null, TimeSpan.Zero, TimeSpan.FromHours(1));
    }

    /// <summary>A place for the copies of one request. It is made when there is something to put in it.</summary>
    public string NewFolder() => Path.Combine(_root, Guid.NewGuid().ToString("N"));
    public UndoRecord? Latest() { lock (_gate) return _records.MaxBy(r => r.At); }
    public void Clear() { lock (_gate) foreach (var record in _records.ToArray()) Drop(record.Folder); }

    public void Keep(UndoRecord record)
    {
        lock (_gate) { _records.RemoveAll(r => r.Folder == record.Folder); _records.Add(record); }
        // If not, it can be undone until Windfall is closed.
        Try(() => File.WriteAllText(Path.Combine(Directory.CreateDirectory(record.Folder).FullName, "undo.json"), JsonSerializer.Serialize(record)));
        Tidy();
    }

    /// <summary>Takes away the copies too.</summary>
    public void Drop(string folder)
    {
        lock (_gate) _records.RemoveAll(r => r.Folder == folder);
        Try(() => { if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true); });
    }

    internal void Tidy()
    {
        var (bytes, newer) = (0L, 0);
        lock (_gate)
            foreach (var record in _records.OrderByDescending(r => r.At).ToArray())
            {
                Try(() => bytes += new DirectoryInfo(record.Folder).EnumerateFiles().Sum(f => f.Length));
                if (newer++ >= 5 || bytes > 2L << 30 || DateTimeOffset.Now - record.At > TimeSpan.FromDays(3)) Drop(record.Folder);
            }
    }

    internal static void Try(Action what)
    {
        try { what(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* What is left behind is taken the next time Windfall starts. */ }
    }

    /// <summary>Puts a file or a folder in the recycle bin. False where there is none, as on a memory stick: to delete something for good is no way to undo it. Fails when a program has it open.</summary>
    /// <param name="owner">The window that a question from Windows is asked in front of.</param>
    public static bool ToRecycleBin(string path, nint owner = 0)
    {
        if (new DriveInfo(path).DriveType != DriveType.Fixed) return false;
        // Quietly, with a way back, and with a question from Windows itself should something be too big for it: without that it would be deleted for good.
        var what = new Operation { Window = owner, Func = 3, From = path + "\0\0", Flags = 0x4 | 0x10 | 0x40 | 0x400 | 0x4000 };
        return SHFileOperationW(ref what) == 0 && what.IsAborted == 0 && FileIndex.At(path) is null ? true : throw new IOException();
    }

    /// <summary>Explorer does not always see for itself what has come back: with 45 files at once the desktop stayed empty, as if they were lost. So it is told to look again.</summary>
    public static void LookAgain(UndoRecord record)
    {
        const int hasNewContents = 0x1000;
        const uint asPath = 0x5, asIdsAndSentNow = 0x3000;
        foreach (var folder in record.Changes.SelectMany(c => new[] { c.Path, c.Now }).Select(Path.GetDirectoryName).OfType<string>().Distinct(StringComparer.OrdinalIgnoreCase)) SHChangeNotify(hasNewContents, asPath, folder, 0);
        // The desktop only listens to its own name, which is the empty one: everything else in Explorer is below it.
        SHChangeNotify(hasNewContents, asIdsAndSentNow, new byte[2], 0);
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern void SHChangeNotify(int what, uint kind, string folder, nint none);
    [DllImport("shell32.dll")]
    private static extern void SHChangeNotify(int what, uint kind, byte[] folder, nint none);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Operation { public nint Window; public uint Func; public string From; public string? To; public ushort Flags; public int IsAborted; public nint Names; public string? Title; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SHFileOperationW(ref Operation what);
}
