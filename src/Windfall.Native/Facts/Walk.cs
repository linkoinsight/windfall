using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.IO.Enumeration;

namespace Windfall.Native.Facts;

/// <summary>
/// Goes through folders with several hands at once and reads only what the lists of the folders say: names, sizes and days. No file is opened. What the time does not suffice for is left out, and it is
/// said that something is.
/// </summary>
internal sealed class Walk
{
    /// <param name="IsHere">False for a file that OneDrive shows and keeps on the web: it takes no place here.</param>
    internal sealed record Seen(Folder In, string Name, long Size, DateTime Changed, bool IsHere)
    {
        public string Path => System.IO.Path.Combine(In.Path, Name);
    }

    internal sealed class Folder(Folder? parent, string path)
    {
        private long _size;

        public Folder? Parent => parent;
        public string Path => path;
        public int Depth { get; } = parent is null ? 0 : parent.Depth + 1;
        /// <summary>What lies in it and in all that is in it.</summary>
        public long Size => _size;

        public void Add(long size)
        {
            for (var it = this; it is not null; it = it.Parent) Interlocked.Add(ref it._size, size);
        }
    }

    /// <summary>Folders that lie deeper are counted in those around them and not kept: there are hundreds of thousands on a disk.</summary>
    public const int Deepest = 5;

    // What Windows sets on what has to be fetched before it can be read (winnt.h).
    private const FileAttributes FetchedWhenOpened = (FileAttributes)0x00040000, OnlyOnTheWeb = (FileAttributes)0x00400000 | FetchedWhenOpened | FileAttributes.Offline;

    private static readonly EnumerationOptions All = new() { AttributesToSkip = 0, IgnoreInaccessible = true, ReturnSpecialDirectories = false, BufferSize = 64 * 1024 };

    private readonly ConcurrentBag<Folder> _folders = [];
    private readonly ConcurrentQueue<Folder> _waiting = [];
    private int _left;
    private volatile bool _hasMissed, _hasUnfetched;

    private Walk() { }

    /// <summary>Those no deeper than <see cref="Deepest"/>.</summary>
    public IReadOnlyCollection<Folder> Folders => _folders;

    /// <summary>False when the time was over before all had been seen, or a folder could not be read to its end.</summary>
    public bool IsWhole => _left == 0 && !_hasMissed;

    /// <summary>Whether there were folders that are only on the web. They are left alone, for looking into one fetches it.</summary>
    public bool HasUnfetched => _hasUnfetched;

    /// <param name="skips">Folders that are not gone into, by their path and what Windows says about them. Links to other folders never are.</param>
    /// <param name="found">Told about each file, by several at once.</param>
    public static Walk Through(IEnumerable<string> roots, TimeSpan atMost, Func<string, FileAttributes, bool>? skips = null, Action<Seen>? found = null)
    {
        var walk = new Walk();
        foreach (var root in roots.Where(Directory.Exists)) walk.Wait(new Folder(null, root));
        var time = Stopwatch.StartNew();
        // Below normal, so that whatever the user is doing goes first.
        var hands = Enumerable.Range(0, Math.Clamp(Environment.ProcessorCount, 2, 8)).Select(_ =>
        {
            var hand = new Thread(() => walk.Go(() => time.Elapsed > atMost, skips, found)) { IsBackground = true, Priority = ThreadPriority.BelowNormal, Name = "Windfall counts files" };
            hand.Start();
            return hand;
        }).ToArray();
        foreach (var hand in hands) hand.Join();
        return walk;
    }

    private void Wait(Folder folder)
    {
        if (folder.Depth <= Deepest) _folders.Add(folder);
        Interlocked.Increment(ref _left);
        _waiting.Enqueue(folder);
    }

    private void Go(Func<bool> isOver, Func<string, FileAttributes, bool>? skips, Action<Seen>? found)
    {
        while (Volatile.Read(ref _left) > 0 && !isOver())
        {
            if (!_waiting.TryDequeue(out var folder)) { Thread.Sleep(1); continue; }
            try { if (!Look(folder, isOver, skips, found)) return; }
            catch (DirectoryNotFoundException) { /* It went away meanwhile. */ }
            // Whatever it is, on a thread of its own it would take all of Windfall with it.
            catch (Exception) { _hasMissed = true; }
            Interlocked.Decrement(ref _left);
        }
    }

    /// <returns>False when the time was over before its end.</returns>
    private bool Look(Folder folder, Func<bool> isOver, Func<string, FileAttributes, bool>? skips, Action<Seen>? found)
    {
        var entries = new FileSystemEnumerable<(string Name, bool IsFolder, FileAttributes Attributes, long Size, DateTimeOffset Changed)>(folder.Path,
            (ref FileSystemEntry e) => (e.FileName.ToString(), e.IsDirectory, e.Attributes, e.IsDirectory ? 0 : e.Length, e.LastWriteTimeUtc), All);
        var (n, size) = (0, 0L);
        try
        {
            foreach (var it in entries)
            {
                if ((++n & 1023) == 0 && isOver()) return false;
                if (it.IsFolder)
                {
                    var path = Path.Combine(folder.Path, it.Name);
                    if (skips?.Invoke(path, it.Attributes) == true) continue;
                    if ((it.Attributes & FetchedWhenOpened) != 0) _hasUnfetched = true;
                    else if ((it.Attributes & FileAttributes.ReparsePoint) == 0 || !IsLink(path)) Wait(new Folder(folder, path));
                    continue;
                }
                var isHere = (it.Attributes & OnlyOnTheWeb) == 0;
                if (isHere) size += it.Size;
                found?.Invoke(new Seen(folder, it.Name, it.Size, it.Changed.LocalDateTime, isHere));
            }
            return true;
        }
        finally { folder.Add(size); }
    }

    // A link leads to what is counted where it lies, or in a circle. OneDrive's own folders are marked in the same way and are none.
    private static bool IsLink(string path)
    {
        try { return new DirectoryInfo(path).LinkTarget is not null; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return true; }
    }
}
