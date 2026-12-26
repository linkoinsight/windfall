using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Windfall.Core.Undo;

/// <summary>What has to be done to a file or a folder. In the order it is done, as far as that is possible.</summary>
public enum UndoKind { Folder, New, Back, NewFolder, Contents, Gone }

/// <param name="Path">Where it belongs. For something new, where it is.</param>
/// <param name="Now">Where it was left.</param>
/// <param name="Print">What a new one looked like then (<see cref="FileIndex.Print"/>).</param>
/// <param name="Kept">The copy with its old contents.</param>
/// <param name="IsLink">The copy is the old file itself under a second name, and no copy at all.</param>
public sealed record UndoChange(UndoKind Kind, string Path, string Now, FileKey Key, bool IsFolder, long Size = 0, long Written = 0, long Print = 0, string? Kept = null, bool IsLink = false, long Created = 0);

/// <summary>What one request or one piece of work did, and what it takes to undo it.</summary>
/// <param name="Lost">How many files were changed or deleted that there is no copy of.</param>
/// <param name="Unsure">How many changed meanwhile, and it cannot be told whether it was the user.</param>
public sealed record UndoRecord(string Title, DateTimeOffset At, bool IsJob, string Folder, IReadOnlyList<UndoChange> Changes, int Lost, int Unsure)
{
    /// <summary>What was done on the screen and in connected services. Never written down, for it can hold what the user has written.</summary>
    [JsonIgnore]
    public IReadOnlyList<string> Elsewhere { get; init; } = [];
}

/// <summary>What was done lately and can still be undone. The copies are the user's own files, so they are kept for a few days and not longer.</summary>
public sealed class UndoStore
{
    private const int Most = 5;
    private const long MostBytes = 2L << 30;
    private readonly string _root;
    private readonly Lock _gate = new();
    private readonly List<UndoRecord> _records = [];

    public UndoStore(string root)
    {
        _root = root;
        foreach (var folder in Folders())
        {
            try { if (JsonSerializer.Deserialize<UndoRecord>(File.ReadAllText(Path.Combine(folder, "undo.json"))) is { } record && record.Folder == folder) _records.Add(record); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { /* Windfall was closed in the middle of it. */ }
            if (_records.All(r => r.Folder != folder)) Delete(folder);
        }
        _records.Sort((a, b) => a.At.CompareTo(b.At));
        Tidy();
    }

    /// <summary>A place for the copies of one request. It is made when there is something to put in it.</summary>
    public string NewFolder() { Tidy(); return Path.Combine(_root, Guid.NewGuid().ToString("N")); }

    public UndoRecord? Latest(bool onlyJob = false) { lock (_gate) return _records.LastOrDefault(r => !onlyJob || r.IsJob); }

    public void Keep(UndoRecord record)
    {
        lock (_gate)
        {
            var at = _records.FindIndex(r => r.Folder == record.Folder);
            if (at < 0) _records.Add(record); else _records[at] = record;
            _records.Sort((a, b) => a.At.CompareTo(b.At));
            try
            {
                Directory.CreateDirectory(record.Folder);
                File.WriteAllText(Path.Combine(record.Folder, "undo.json"), JsonSerializer.Serialize(record));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Then it can be undone until Windfall is closed. */ }
        }
        Tidy();
    }

    public void Drop(UndoRecord record)
    {
        lock (_gate) _records.RemoveAll(r => r.Folder == record.Folder);
        Delete(record.Folder);
    }

    private void Tidy()
    {
        lock (_gate)
        {
            var bytes = 0L;
            foreach (var (record, newer) in _records.AsEnumerable().Reverse().Select((r, i) => (r, i)).ToArray())
            {
                bytes += record.Changes.Sum(c => c.Kept is null || c.IsLink ? 0 : c.Size);
                if (newer < Most && (newer == 0 || bytes < MostBytes) && DateTimeOffset.Now - record.At < TimeSpan.FromDays(3)) continue;
                _records.Remove(record);
                Delete(record.Folder);
            }
        }
    }

    private string[] Folders()
    {
        try { return Directory.Exists(_root) ? Directory.GetDirectories(_root) : []; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return []; }
    }

    /// <summary>For when Windfall is removed.</summary>
    public static void Clear(string root)
    {
        foreach (var folder in new UndoStore(root).Folders()) Delete(folder);
        Delete(root);
    }

    // Only what Windfall itself has put there, and that lies side by side.
    private static void Delete(string folder)
    {
        try
        {
            if (!Directory.Exists(folder)) return;
            foreach (var file in Directory.GetFiles(folder)) Discard(file);
            Directory.Delete(folder);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* It is tried again the next time Windfall starts. */ }
    }

    internal static void Discard(string copy)
    {
        try
        {
            if (!copy.EndsWith(UndoTrail.Link, StringComparison.Ordinal)) File.SetAttributes(copy, FileAttributes.Normal);
            File.Delete(copy);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* As above. */ }
    }
}

/// <summary>Windows' own recycle bin.</summary>
public static class RecycleBin
{
    internal const string Name = "$Recycle.Bin";

    /// <summary>Puts a file or a folder there. False when it could not be, and then it is where it was: a memory stick has none, and to delete something for good is no way to undo it.</summary>
    public static bool Take(string path)
    {
        try { if (path.StartsWith(@"\\", StringComparison.Ordinal) || new DriveInfo(path).DriveType != DriveType.Fixed) return false; }
        catch (Exception ex) when (ex is ArgumentException or IOException) { return false; }
        // Quietly, with a way back, and with a question from Windows itself should something be too big for it.
        var what = new Operation { Func = 3, From = path + "\0\0", Flags = 0x4 | 0x10 | 0x40 | 0x400 | 0x4000 };
        return SHFileOperationW(ref what) == 0 && !what.IsAborted && FileIndex.At(path) is null;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Operation
    {
        public nint Window;
        public uint Func;
        [MarshalAs(UnmanagedType.LPWStr)] public string From;
        [MarshalAs(UnmanagedType.LPWStr)] public string? To;
        public ushort Flags;
        [MarshalAs(UnmanagedType.Bool)] public bool IsAborted;
        public nint Names;
        [MarshalAs(UnmanagedType.LPWStr)] public string? Title;
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SHFileOperationW(ref Operation what);
}
