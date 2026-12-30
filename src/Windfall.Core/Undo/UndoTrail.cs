using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Windfall.Core.Assistants;

namespace Windfall.Core.Undo;

/// <summary>Follows one request, or one piece of work, so that what it does in the user's own folders can be undone. The user goes on using the computer meanwhile. So only what changed while
/// a step went on that itself names the file, or its folder, counts as done by it. In doubt it is left alone. What it is about to change is copied to the folder of <see cref="UndoStore.NewFolder"/>.</summary>
/// <param name="usual">The user's own folders. No other is looked at, but for the one that a piece of work makes its things in.</param>
public sealed class UndoTrail(string title, string folder, IEnumerable<string> usual, string? own = null)
{
    // The recycle bin takes nothing with a longer path than about this. A second is what a step may be held up for.
    private const long Large = 32L << 20, MostBytes = 512L << 20, LongestPath = 250, Second = TimeSpan.TicksPerSecond;

    private sealed record Step(long From, long To, string Given);
    private readonly Lock _gate = new(), _line = new();
    private Task _seen = Task.CompletedTask;
    private readonly Dictionary<string, Step> _steps = [];
    private readonly List<(string Path, uint Drive, (long, long) Since)> _roots = [];
    private readonly Dictionary<FileKey, FileEntry> _before = [];
    private readonly Dictionary<FileKey, (string File, long At, long Size)> _kept = [];
    private readonly List<string> _unfollowed = [];
    private bool _hasLooked;
    /// <summary>A folder with as many files as that, or that takes that long to look through, is not followed. With the second for the copies it is less than Claude Code waits.</summary>
    internal (int Files, int Ms) Limit { get; init; } = (200_000, 2500);
    /// <summary>A step that takes longer than this, and only names a folder, says nothing of who made or wrote in a file there: the user may be at work in it. What was moved or deleted there does not come from that, and nobody loses anything when it goes back.</summary>
    internal long Brief { get; init; } = 120 * Second;
    /// <summary>As long as copies are made of what a step names. What there was no time for is not undone, and that is said.</summary>
    internal long Keeps { get; init; } = Second;
    private static long Clock => DateTime.UtcNow.ToFileTimeUtc();

    /// <summary>A step of the assistant's has begun, is known better, is over, or was not to be. That is told on the only loop that reads from the assistant, so it is taken in its turn and nobody waits for it.
    /// But with a yes the step goes on, and then what it names has to have been kept.</summary>
    public void Saw(StepSeen step)
    {
        var came = Clock;
        if (step is { Acts: true, IsAllowed: true }) Before(step.Id, step.Given);
        else lock (_line) _seen = _seen.ContinueWith(_ => TakeIn(step, came), CancellationToken.None, TaskContinuationOptions.OnlyOnRanToCompletion, TaskScheduler.Default);
    }

    private void TakeIn(StepSeen step, long came)
    {
        lock (_gate)
        {
            var known = _steps.GetValueOrDefault(step.Id);
            // Most requests change no file, and nothing is looked at for them.
            if (known is null ? !step.Acts : known.To < long.MaxValue) return;
            Look();
            // What the user did themselves while they were asked about it, and said no, is theirs.
            _steps[step.Id] = step.IsAllowed == false ? new Step(0, 0, "") : new Step(known?.From ?? came, step.IsOver ? came : long.MaxValue, Given(step.Id, step.Given));
        }
    }

    /// <summary>A step is about to change something. When this returns, what it names has been kept as it is: that first, and then what lies in a folder it names, for a command seldom says more than that.</summary>
    public void Before(string id, string given)
    {
        var began = Clock;
        lock (_gate)
        {
            Look();
            (given, var (looked, folders)) = (Given(id, given), (Clock, new Dictionary<string, bool>()));
            // Thousands of files are in the same folder.
            bool IsInNamed(string path) => Path.GetDirectoryName(path) is { } its && (folders.TryGetValue(its, out var known) ? known : folders[its] = NamesFolderOf(given, path));
            foreach (var file in _before.Values.Where(e => !e.IsFolder && !_kept.ContainsKey(e.Key) && (Names(given, e.Path) || IsInNamed(e.Path)) && !HoldsKeys(e.Path))
                .OrderBy(e => Names(given, e.Path) ? 0 : e.Path.Count(c => c == '\\')).ToArray().TakeWhile(_ => Clock - looked < Keeps))
            {
                // As the user has made it by now, and not as it was an hour ago. A link, what is encrypted, and what is in the cloud and not here are not copied.
                if (FileIndex.At(file.Path) is not { IsFolder: false, Size: <= Large } now || _kept.Values.Sum(k => k.Size) + now.Size > MostBytes ||
                    new FileInfo(now.Path) is var its && (FileIndex.IsLink(its) || ((int)its.Attributes & 0x445000) != 0)) continue;
                UndoStore.Try(() =>
                {
                    var copy = Path.Combine(Directory.CreateDirectory(folder).FullName, $"{_kept.Count}");
                    File.Copy(now.Path, copy, overwrite: true);
                    File.SetAttributes(copy, FileAttributes.Normal);
                    _before.Remove(file.Key);
                    (_before[now.Key], _kept[now.Key]) = (now, (copy, Clock, now.Size));
                });
            }
            // It begins with this call, however long the user had thought about it, and not when all is kept: Claude Code waits for five seconds and no longer.
            _steps[id] = new Step(began, _steps.GetValueOrDefault(id)?.To ?? long.MaxValue, given);
        }
    }

    private void Look()
    {
        if (_hasLooked) return;
        // All at once, so that a large one takes no time from the others. Each on a thread of its own: a small computer has not many to share, and they would wait for each other.
        foreach (var look in usual.Prepend(own ?? "").Select(at => Task.Factory.StartNew(() =>
        {
            // Without the notes nobody knows who changed what. A folder that only points to another drive has them there.
            var (root, drive) = (FileIndex.At(at), Path.GetPathRoot(at)!);
            var since = root is { IsFolder: true } && !FileIndex.IsLink(new DirectoryInfo(at)) && FileIndex.At(drive)?.Key.Drive == root.Key.Drive ? FileIndex.NotesEnd(drive) : null;
            return (at, root, since, since is null ? null : FileIndex.Look(at, Limit.Files, Limit.Ms));
        }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default)).ToArray())
        {
            var (at, root, since, all) = look.GetAwaiter().GetResult();
            if (root is not { IsFolder: true }) continue;
            if (since is null || all is null) { _unfollowed.Add(at); continue; }
            _roots.Add((at, root.Key.Drive, since.Value));
            foreach (var entry in all) _before.TryAdd(entry.Key, entry);
        }
        _hasLooked = true;
    }

    private static bool Speaks(string given, string folder) => Path.GetFileName(Path.TrimEndingDirectorySeparator(folder)) is { Length: > 0 } name && given.Contains(name, StringComparison.OrdinalIgnoreCase);

    /// <summary>What was before against what is now, and the notes of Windows. What was still going on when it was over, or stopped, ended there.</summary>
    public UndoRecord End(DateTime? at = null)
    {
        var over = (at ?? DateTime.UtcNow).ToFileTimeUtc();
        Task seen;
        lock (_line) seen = _seen;
        // With a step that is not known about yet, or a folder that cannot be looked through any more, nothing is certain. Then nothing is undone at all.
        var unknown = new UndoRecord(title, DateTimeOffset.Now, folder, [], 0, IsBlind: true);
        if (Task.WaitAny([seen], 10_000) < 0 || !seen.IsCompletedSuccessfully) return unknown;
        lock (_gate)
        {
            var (after, all, changes, left) = (new Dictionary<FileKey, FileEntry>(), new List<(FileKey Key, long At, uint What)>(), new List<UndoChange>(), 0);
            foreach (var (path, _, _) in _roots)
                if (FileIndex.Look(path, Limit.Files, 7 * Limit.Ms) is { } there) foreach (var entry in there) after.TryAdd(entry.Key, entry); else return unknown;
            foreach (var (path, drive, since) in _roots.DistinctBy(r => r.Drive))
                if (FileIndex.Notes(Path.GetPathRoot(path)!, since) is { } its) all.AddRange(its.Select(n => (new FileKey(drive, n.Id), n.At, n.What))); else return unknown;
            var notes = all.ToLookup(n => n.Key);
            // Where Windows has no note of it, nothing has happened to it.
            var fresh = after.Values.Where(e => !_before.ContainsKey(e.Key) && notes.Contains(e.Key)).DistinctBy(e => e.Path, StringComparer.OrdinalIgnoreCase).ToDictionary(e => e.Path, StringComparer.OrdinalIgnoreCase);
            foreach (var was in _before.Values.Where(e => notes.Contains(e.Key)).ToArray())
            {
                var kept = _kept.TryGetValue(was.Key, out var copy) ? copy.File : null;
                // Many programs save by writing another file and giving it the name of the first.
                if (!after.TryGetValue(was.Key, out var now) && !fresh.Remove(was.Path, out now))
                {
                    if (FileIndex.At(was.Path)?.Key != was.Key) Take(Its(long.MaxValue, was), was.IsFolder || kept is not null ? new UndoChange(was.IsFolder ? UndoKind.Folder : UndoKind.Gone, was.Path, was.Path, was.Key, Kept: kept) : null);
                    continue;
                }
                if (now.Path != was.Path && notes[was.Key].Any(n => (n.What & 0x2000) != 0)) Take(Its(long.MaxValue, was, now), new UndoChange(UndoKind.Back, was.Path, now.Path, now.Key, now.Size, now.Written));
                if (!now.IsFolder && (now.Size, now.Written) != (was.Size, was.Written)) Take(Its(Brief, was, now), kept is null ? null : new UndoChange(UndoKind.Contents, was.Path, now.Path, now.Key, now.Size, now.Written, Kept: kept));
            }
            // What was made, with everything in it as one thing. All of it has to be the assistant's, and nothing moved in from where nobody looked.
            foreach (var made in fresh.Values.Where(e => !fresh.ContainsKey(Path.GetDirectoryName(e.Path)!)))
            {
                FileEntry[] inside = [made, .. fresh.Values.Where(e => made.IsFolder && e != made && FileIndex.IsIn(e.Path, made.Path))];
                // "New\list.txt" does not name the folder, but who made the one has made the other for it. In a folder that files were only moved to there is nothing to lose.
                var within = inside.All(e => e.IsFolder) ? long.MaxValue : Brief;
                var areIts = inside.All(e => e.Path.Length <= LongestPath && Its(within, e.IsFolder ? [e, .. inside.Where(i => i != e && FileIndex.IsIn(i.Path, e.Path))] : [e]) == true && notes[e.Key].Any(n => (n.What & 0x100) != 0));
                Take(areIts ? true : Its(within, made) is null ? null : false, new UndoChange(UndoKind.New, made.Path, made.Path, made.Key, Print: FileIndex.Print(made.Path, inside)));
            }
            foreach (var (file, _, _) in _kept.Values) if (!changes.Any(c => c.Kept == file)) UndoStore.Try(() => File.Delete(file));
            return new UndoRecord(title, DateTimeOffset.Now, folder, changes, left, _unfollowed.Any(f => f == own || _steps.Values.Any(s => Speaks(s.Given, f))));

            // Null is the user's own doing, and nothing to talk about.
            void Take(bool? isIts, UndoChange? change)
            {
                if (isIts == true && change is not null && Math.Max(change.Path.Length, change.Now.Length) <= LongestPath) changes.Add(change);
                else if (isIts is not null) left++;
            }

            // True when a step that names it went on each time something happened to it, and null when no step at all did. What came before it was kept was the user, and stays as they made it.
            // Windows dates its notes by a clock that moves up to 16 thousandths at a time, so one can seem to be older than the copy that was made before it.
            // Where a step only names its folder, it may not have taken longer than that.
            bool? Its(long within, params FileEntry[] entries)
            {
                var since = _kept.TryGetValue(entries[0].Key, out var copy) ? copy.At - Second / 50 : 0;
                var during = entries.SelectMany(e => notes[e.Key]).Where(n => n.At >= since).Select(n => _steps.Values.Where(s => n.At >= s.From - Second / 4 && n.At - Second / 4 <= Math.Min(s.To, over)).ToArray()).ToArray();
                if (during.Length > 0 && during.All(steps => steps.Length == 0)) return null;
                return during.Length > 0 && during.All(steps => steps.Any(s => entries.Any(e =>
                    (own is not null && FileIndex.IsIn(e.Path, own)) || Names(s.Given, e.Path, e.IsFolder) || (Math.Min(s.To, over) - s.From < within && NamesFolderOf(s.Given, e.Path)))));
            }
        }
    }

    /// <summary>Whether a text names it. "notes" can stand in any text, and "notes.txt" is a file: one with no ending has to be there with the whole of where it is.
    /// A folder is only named where a path ends with it, or with "*.pdf" in it: "Documents\list.txt" is about the list, and says nothing of the other documents.</summary>
    private static bool Names(string given, string path, bool isFolder = false)
    {
        var name = Path.GetFileName(path) is { Length: > 1 } its && (isFolder || Path.HasExtension(its)) ? its : path[Path.GetPathRoot(path)!.Length..];
        var end = isFolder ? """(?=$|[\s"';,)|]|\\(?:$|[\s"';,)|]|[^\\\s"']*[*?]))""" : @"(?![\p{L}\p{N}])";
        return given.Contains(name, StringComparison.OrdinalIgnoreCase) && Regex.IsMatch(given, $@"(?<![\p{{L}}\p{{N}}]){Regex.Escape(name)}{end}", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
    }

    private bool NamesFolderOf(string given, string path) => _roots.Any(r => path.Length > r.Path.Length && FileIndex.IsIn(path, r.Path)) && Path.GetDirectoryName(path)! is var its && (Names(given, its, isFolder: true) || NamesFolderOf(given, its));

    /// <summary>What a step was given, without what it is wrapped in, and without what is to be written in a file: that names nothing. Enough of a long text to know what it is about. Now and then less is said of it later on.</summary>
    private string Given(string id, string now)
    {
        try { if (now.StartsWith('{')) now = string.Join('\n', JsonNode.Parse(now)!.AsObject().Where(p => p.Key.ToLowerInvariant() is not ("content" or "new_string" or "old_string" or "new_source" or "edits")).Select(p => p.Value?.ToString())); }
        catch (Exception ex) when (ex is JsonException or ArgumentException) { /* Then as it stands. */ }
        now = now[..Math.Min(now.Length, 10_000)].Replace("\\ ", " ").Replace('/', '\\').Replace("\\\\", "\\");
        return _steps.GetValueOrDefault(id)?.Given is { } known && known.Length > now.Length ? known : now;
    }

    /// <summary>Passwords and keys: nobody wants a second copy of them, or hears of them in a list.</summary>
    public static bool HoldsKeys(string path) => Secret.IsMatch(path);

    private static readonly Regex Secret = new(@"\\\.(?:ssh|gnupg|aws|azure|kube)(?:\\|$)|\\\.env[^\\]*$|\.(?:kdbx|pfx|p12|pem|key)$", RegexOptions.IgnoreCase);
}
