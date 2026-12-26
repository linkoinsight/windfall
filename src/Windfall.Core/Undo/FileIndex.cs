using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Microsoft.Win32.SafeHandles;

namespace Windfall.Core.Undo;

/// <summary>What Windows itself knows a file or a folder by. It stays the same when it is moved or gets another name.</summary>
public readonly record struct FileKey(uint Drive, long Id);

/// <param name="Parent">The folder it is in. Nothing for one that was looked at by itself.</param>
/// <param name="Changed">When anything about it was changed last, its name too. Programs can set the other times as they like.</param>
/// <param name="IsAway">It is in the cloud and not on this computer, and to read it would fetch it.</param>
public sealed record FileEntry(FileKey Key, FileKey Parent, string Path, bool IsFolder, long Size, long Written, long Created, long Changed, bool IsAway, bool IsReadOnly = false)
{
    public string Name => System.IO.Path.GetFileName(Path);
}

/// <summary>How a number of folders look at one moment: what is in them, how big it is and when it was written. Nothing is opened, so it takes a millisecond for a hundred files.</summary>
public sealed class FileIndex(int most = 200_000)
{
    private const int Hidden = 0x40000, Away = 0x441000;
    private static readonly ConcurrentDictionary<string, bool> Lasting = new(StringComparer.OrdinalIgnoreCase);
    [ThreadStatic] private static byte[]? _page;
    private readonly ConcurrentDictionary<FileKey, FileEntry> _all = new();
    private readonly ConcurrentDictionary<FileKey, bool> _listed = new();

    public IEnumerable<FileEntry> All => _all.Values;

    public FileEntry? this[FileKey key] => _all.GetValueOrDefault(key);

    /// <summary>Whether everything that is in that folder is known.</summary>
    public bool IsListed(FileKey folder) => _listed.ContainsKey(folder);

    public void Remove(FileKey key) => _all.TryRemove(key, out _);

    public void Put(FileEntry entry) => _all[entry.Key] = entry;

    /// <summary>Looks through a folder and those in it. A folder that only points to another place is not followed.</summary>
    /// <param name="enters">Which of the folders in it to go into, or null for all.</param>
    public void Add(string folder, Func<FileEntry, bool>? enters = null)
    {
        if (At(folder) is not { IsFolder: true } root) return;
        _all.TryAdd(root.Key, root);
        FileEntry[] next = [root];
        while (next.Length > 0 && _all.Count < most)
        {
            var found = new ConcurrentBag<FileEntry>();
            Parallel.ForEach(next, new ParallelOptions { MaxDegreeOfParallelism = 4 }, f => List(f, e => { if (enters?.Invoke(e) != false) found.Add(e); }));
            next = [.. found];
        }
    }

    private void List(FileEntry folder, Action<FileEntry> enter)
    {
        using var open = Open(folder.Path, 1, 0);
        if (open.IsInvalid) return;
        var (lasts, isKnown, buffer) = (IdsLast(folder.Path), IsListed(folder.Key), _page ??= new byte[65536]);
        while (GetFileInformationByHandleEx(open, 10, buffer, buffer.Length))
            for (int at = 0, step = 1; step > 0; at += step)
            {
                var it = buffer.AsSpan(at);
                step = MemoryMarshal.Read<int>(it);
                var name = new string(MemoryMarshal.Cast<byte, char>(it.Slice(104, MemoryMarshal.Read<int>(it[60..]))));
                if (name is "." or "..") continue;
                var (what, tag, path) = (MemoryMarshal.Read<int>(it[56..]), MemoryMarshal.Read<uint>(it[64..]), System.IO.Path.Combine(folder.Path, name));
                var entry = new FileEntry(new FileKey(folder.Key.Drive, lasts ? MemoryMarshal.Read<long>(it[96..]) : ByPath(path)), folder.Key, path, (what & 16) != 0,
                    MemoryMarshal.Read<long>(it[40..]), MemoryMarshal.Read<long>(it[24..]), MemoryMarshal.Read<long>(it[8..]), MemoryMarshal.Read<long>(it[32..]), (what & Away) != 0, (what & 1) != 0);
                // What has come since it was first looked through was not there before.
                if (isKnown && !_all.ContainsKey(entry.Key)) continue;
                _all.TryAdd(entry.Key, entry);
                if (entry.IsFolder && (what & Hidden) == 0 && ((what & 0x400) == 0 || (tag & 0x20000000) == 0)) enter(entry);
            }
        // Otherwise it could not be read to the end, and what was not seen may be there all the same.
        if (Marshal.GetLastPInvokeError() == 18) _listed[folder.Key] = true;
    }

    /// <summary>What is at that place just now, or null.</summary>
    public static FileEntry? At(string path)
    {
        using var open = Open(path, 0x80, 0x200000);
        var it = new byte[52];
        if (open.IsInvalid || !GetFileInformationByHandle(open, it)) return null;
        var (what, drive) = (BitConverter.ToInt32(it), BitConverter.ToUInt32(it, 28));
        return new FileEntry(new FileKey(drive, IdsLast(path) ? Long(44) : ByPath(path)), default, path, (what & 16) != 0, Long(32), BitConverter.ToInt64(it, 20), BitConverter.ToInt64(it, 4), 0, (what & Away) != 0, (what & 1) != 0);

        // The upper half comes first.
        long Long(int at) => (long)BitConverter.ToUInt32(it, at) << 32 | BitConverter.ToUInt32(it, at + 4);
    }

    /// <summary>One number for a file, or for a folder and all that is in it. It is another one as soon as something in there is.</summary>
    /// <param name="of">What is known of it, or null to look now.</param>
    public static long Print(string path, IEnumerable<FileEntry>? of = null)
    {
        if (of is null)
        {
            var now = new FileIndex(int.MaxValue);
            if (At(path) is { IsFolder: false } file) now.Put(file); else now.Add(path);
            of = now.All;
        }
        return of.Aggregate(0L, (sum, e) => unchecked(sum + (e.IsFolder ? ByPath(e.Path[path.Length..]) : ((ByPath(e.Path[path.Length..]) * 31 + e.Size) * 31 + e.Written) * 0x5DEECE66D)));
    }

    /// <summary>Only the usual file system of Windows gives a file a number that lasts. On a memory stick it is known by where it is.</summary>
    internal static bool IdsLast(string path) => Lasting.GetOrAdd(System.IO.Path.GetPathRoot(path) ?? "", root =>
    {
        try { return new DriveInfo(root).DriveFormat == "NTFS"; }
        catch (Exception ex) when (ex is ArgumentException or IOException or UnauthorizedAccessException) { return false; }
    });

    private static long ByPath(string path) => BitConverter.ToInt64(SHA256.HashData(MemoryMarshal.AsBytes(path.ToUpperInvariant().AsSpan())));

    internal static string Long(string path) => path.StartsWith(@"\\", StringComparison.Ordinal) ? @"\\?\UNC\" + path[2..] : @"\\?\" + path;

    private static SafeFileHandle Open(string path, uint access, uint flags) => CreateFileW(Long(path), access, 7, 0, 3, 0x02000000 | flags, 0);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    internal static extern SafeFileHandle CreateFileW(string name, uint access, uint share, nint security, uint how, uint flags, nint template);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetFileInformationByHandleEx(SafeFileHandle file, int kind, byte[] into, int size);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetFileInformationByHandle(SafeFileHandle file, byte[] into);
}

/// <summary>Windows' own notes of when each file on a drive was changed. Any user may read them, for they come without the names.</summary>
internal static class ChangeJournal
{
    // Written, made longer or shorter, made, deleted, the old and the new name, and one of several names gone.
    private const uint ThatMatter = 0x13307;
    internal const uint Made = 0x100, Moved = 0x2000;

    /// <summary>Which notes those are and where they end now, or null when the drive has none.</summary>
    public static (long Id, long End)? Now(string drive)
    {
        using var open = Open(drive);
        var about = new byte[80];
        return !open.IsInvalid && DeviceIoControl(open, 0x900f4, null, 0, about, about.Length, out _, 0) ? (BitConverter.ToInt64(about), BitConverter.ToInt64(about, 16)) : null;
    }

    /// <summary>Tells of every change since then: which file, when, and what. False when the notes do not go back that far.</summary>
    public static bool Read(string drive, (long Id, long End) since, Action<long, long, uint> tell)
    {
        if (Now(drive) is not { } now || now.Id != since.Id) return false;
        using var open = Open(drive);
        var (ask, page) = (new byte[48], new byte[1 << 20]);
        BitConverter.TryWriteBytes(ask.AsSpan(8), ThatMatter);
        BitConverter.TryWriteBytes(ask.AsSpan(32), since.Id);
        (ask[40], ask[42]) = (2, 2);
        for (var from = since.End; from < now.End; from = BitConverter.ToInt64(page))
        {
            BitConverter.TryWriteBytes(ask, from);
            if (!DeviceIoControl(open, 0x903ab, ask, ask.Length, page, page.Length, out var size, 0)) return false;
            for (var at = 8; at < size; at += BitConverter.ToInt32(page, at))
                tell(BitConverter.ToInt64(page, at + 8), BitConverter.ToInt64(page, at + 32), BitConverter.ToUInt32(page, at + 40));
            if (size <= 8 && BitConverter.ToInt64(page) <= from) break;
        }
        return true;
    }

    private static SafeFileHandle Open(string drive) => FileIndex.CreateFileW(@"\\.\" + drive.TrimEnd('\\'), 0x20, 7, 0, 3, 0x02000000, 0);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(SafeFileHandle drive, uint what, byte[]? ask, int askSize, byte[] into, int intoSize, out int size, nint overlapped);
}
