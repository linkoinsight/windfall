using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Windfall.Core.Undo;

/// <summary>What Windows itself knows a file or a folder by. It stays the same when it is moved or gets another name.</summary>
public readonly record struct FileKey(uint Drive, long Id);

public sealed record FileEntry(FileKey Key, string Path, bool IsFolder, long Size, long Written);

/// <summary>What files there are, and what Windows has noted of when they were changed. None of them is opened to be read, so nothing is fetched from the cloud.</summary>
internal static class FileIndex
{
    /// <summary>All that is in a folder. One that only points to another place is not followed. Null when there is too much of it, or it takes too long: half of it would tell something else.
    /// Windows tells of many files at a time that way, and none of them has to be opened.</summary>
    public static IReadOnlyList<FileEntry>? Look(string folder, int most = 200_000, int ms = 1500)
    {
        var (clock, all, folders, page) = (Stopwatch.StartNew(), new List<FileEntry>(), new Stack<string>([folder]), new byte[1 << 16]);
        if (At(folder) is not { IsFolder: true } root) return [];
        while (folders.TryPop(out var at))
        {
            using var open = Open(@"\\?\" + at, 1, 0);
            // FILE_ID_BOTH_DIR_INFO, one after the other. Where nobody is let in there is nothing to tell of.
            while (!open.IsInvalid && GetFileInformationByHandleEx(open, 10, page, page.Length))
                for (int i = 0, next = -1; next != 0; i += next)
                {
                    (next, var what, var name) = (BitConverter.ToInt32(page, i), (FileAttributes)BitConverter.ToInt32(page, i + 56), Encoding.Unicode.GetString(page, i + 104, BitConverter.ToInt32(page, i + 60)));
                    if (name is "." or "..") continue;
                    if (all.Count + 1 >= most || clock.ElapsedMilliseconds >= ms) return null;
                    var (path, isFolder) = (Path.Join(at, name), (what & FileAttributes.Directory) != 0);
                    all.Add(new FileEntry(root.Key with { Id = BitConverter.ToInt64(page, i + 96) }, path, isFolder, BitConverter.ToInt64(page, i + 40), BitConverter.ToInt64(page, i + 24)));
                    if (isFolder && ((what & FileAttributes.ReparsePoint) == 0 || !IsLink(new DirectoryInfo(path)))) folders.Push(path);
                }
        }
        return clock.ElapsedMilliseconds < ms ? all : null;
    }

    /// <summary>Whether it only points to another place. What Windows does not let anybody look into is taken for that.</summary>
    public static bool IsLink(FileSystemInfo it)
    {
        try { return it.LinkTarget is not null; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return true; }
    }

    /// <summary>What is at that place just now, or null.</summary>
    public static FileEntry? At(string path)
    {
        using var open = Open(@"\\?\" + path, 0x80, 0x200000);
        var it = new byte[52];
        if (open.IsInvalid || !GetFileInformationByHandle(open, it)) return null;
        // The upper half comes first.
        long Long(int at) => (long)BitConverter.ToUInt32(it, at) << 32 | BitConverter.ToUInt32(it, at + 4);
        return new FileEntry(new FileKey(BitConverter.ToUInt32(it, 28), Long(44)), path, (it[0] & 16) != 0, Long(32), BitConverter.ToInt64(it, 20));
    }

    /// <summary>One text for a file, or for a folder and all that is in it. It is another one as soon as any of that is.</summary>
    public static string Print(string path, IEnumerable<FileEntry> of) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(string.Join('\n',
        of.Select(e => $"{e.Path[path.Length..]}|{(e.IsFolder ? "" : $"{e.Size}|{e.Written}")}").Order(StringComparer.Ordinal)))));

    public static bool IsIn(string path, string folder) => path.StartsWith(folder, StringComparison.OrdinalIgnoreCase) && (path.Length == folder.Length || path[folder.Length] == '\\' || folder.EndsWith('\\'));

    /// <summary>Where the notes of a drive end now, or null when it has none. Any user may read them, for they come without the names.</summary>
    public static (long Id, long End)? NotesEnd(string drive)
    {
        if (drive.Length != 3 || new DriveInfo(drive) is not { IsReady: true, DriveFormat: "NTFS" }) return null;
        using var open = Open(@"\\.\" + drive[..2], 0x20, 0);
        var about = new byte[80];
        return DeviceIoControl(open, 0x900f4, null, 0, about, about.Length, out _, 0) ? (BitConverter.ToInt64(about), BitConverter.ToInt64(about, 16)) : null;
    }

    /// <summary>Every change since then: which file, when, and what. Null when they do not go back that far, or could not be read to the end: half of them would tell something else.</summary>
    public static List<(long Id, long At, uint What)>? Notes(string drive, (long Id, long End) since)
    {
        if (NotesEnd(drive) is not { } now || now.Id != since.Id) return null;
        using var open = Open(@"\\.\" + drive[..2], 0x20, 0);
        var (notes, ask, page) = (new List<(long, long, uint)>(), new byte[48], new byte[1 << 20]);
        // Written, made longer or shorter, made, deleted, the old and the new name.
        BitConverter.TryWriteBytes(ask.AsSpan(8), 0x3307);
        BitConverter.TryWriteBytes(ask.AsSpan(32), since.Id);
        (ask[40], ask[42]) = (2, 2);
        for (var from = since.End; from < now.End; from = BitConverter.ToInt64(page))
        {
            BitConverter.TryWriteBytes(ask, from);
            if (!DeviceIoControl(open, 0x903ab, ask, ask.Length, page, page.Length, out var size, 0) || BitConverter.ToInt64(page) <= from) return null;
            for (var at = 8; at < size; at += BitConverter.ToInt32(page, at)) notes.Add((BitConverter.ToInt64(page, at + 8), BitConverter.ToInt64(page, at + 32), BitConverter.ToUInt32(page, at + 40)));
        }
        return notes;
    }

    private static SafeFileHandle Open(string path, uint access, uint flags) => CreateFileW(path, access, 7, 0, 3, 0x02000000 | flags, 0);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern SafeFileHandle CreateFileW(string name, uint access, uint share, nint security, uint how, uint flags, nint template);
    [DllImport("kernel32.dll")]
    private static extern bool GetFileInformationByHandle(SafeFileHandle file, byte[] into);
    [DllImport("kernel32.dll")]
    private static extern bool GetFileInformationByHandleEx(SafeFileHandle folder, int kind, byte[] into, int size);
    [DllImport("kernel32.dll")]
    private static extern bool DeviceIoControl(SafeFileHandle drive, uint what, byte[]? ask, int askSize, byte[] into, int intoSize, out int size, nint overlapped);
}
