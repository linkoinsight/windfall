using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Windfall.Core.Assistants;

namespace Windfall.Core.Undo;

/// <summary>
/// Follows one request, or one piece of work, so that what it does to the user's files can be undone: how everything was before, when each step went on and what it named, and what is
/// different afterwards. The user goes on using the computer meanwhile. So only what changed while a step went on, and was named in one, counts as done by it. The rest is left alone.
/// </summary>
public sealed partial class UndoTrail
{
    internal const string Link = ".link";
    private const long Large = 32L << 20, MostBytes = 1L << 30;
    // What a step may be held up for, and how long one may take for a folder it named to say anything about what changed in there meanwhile.
    private static readonly TimeSpan MostPerStep = TimeSpan.FromSeconds(1.5), Brief = TimeSpan.FromSeconds(20);

    private sealed record Going(long From, long To, string Given, bool Acts);
    private sealed record Copy(string File, bool IsLink, FileEntry Of, long At);

    private readonly string _title, _folder;
    private readonly string? _own;
    private readonly bool _ownIsNew;
    private readonly IReadOnlyList<(string Name, string Path)> _usual;
    private readonly Func<string, bool> _isOff;
    private readonly Lock _gate = new(), _keeping = new();
    private readonly FileIndex _before = new();
    private readonly List<(string Path, bool IsWhole)> _roots = [];
    private readonly Dictionary<uint, (string Drive, (long Id, long End)? Since)> _journals = [];
    private readonly Dictionary<string, Going> _steps = [];
    private readonly Dictionary<FileKey, Copy> _kept = [];
    private readonly List<string> _elsewhere = [];
    private readonly Task _looked;
    private readonly DateTimeOffset _begun = DateTimeOffset.Now;
    private long _bytes;
    private TimeSpan _spent;

    /// <param name="folder">Where the copies of what is about to be changed go (<see cref="UndoStore.NewFolder"/>).</param>
    /// <param name="usual">The user's own folders. Any other is looked at when a step names it.</param>
    /// <param name="own">The folder that a piece of work makes its things in.</param>
    /// <param name="isOff">What is no business of anybody's here, such as the folders of Windows and of programs.</param>
    public UndoTrail(string title, string folder, IReadOnlyList<(string Name, string Path)> usual, string? own = null, Func<string, bool>? isOff = null)
    {
        (_title, _folder, _usual, _own, _isOff) = (title, folder, usual, own, isOff ?? IsOff);
        if (own is not null && FileIndex.At(own) is { } its)
        {
            _ownIsNew = !Directory.EnumerateFileSystemEntries(own).Any();
            Look(_ownIsNew ? Path.GetDirectoryName(own)! : own, !_ownIsNew);
            if (_ownIsNew) _before.Remove(its.Key);
        }
        // Beside everything else that is done when something is asked. Nobody waits for it but a step that is about to change something.
        _looked = Task.Run(() => { foreach (var (_, path) in usual) Look(path, isWhole: true); });
    }

    /// <summary>A step of the assistant's has begun, is known better, or is over.</summary>
    public void Saw(StepSeen step)
    {
        lock (_gate)
        {
            var known = _steps.GetValueOrDefault(step.Id) ?? new Going(Clock, long.MaxValue, "", false);
            // It is over, or it was not to be.
            if (known.To < long.MaxValue) return;
            if (step.Given.Length > known.Given.Length) known = known with { Given = step.Given };
            var isOnScreen = step.Tool is "desktop_act_batch" or "desktop_macro_run" or "desktop_background_browser";
            var acts = isOnScreen || (step is { Tool: null, Service: null, Kind: not ("read" or "search" or "fetch" or "think") } && !OnlyLooks(known.Given));
            _steps[step.Id] = known with { To = step.IsOver ? Clock : known.To, Acts = acts };
            if (step.IsOver && (isOnScreen || step is { Service: not null, Kind: not "search" })) _elsewhere.Add($"{step.Tool ?? step.Service}: {(known.Given.Length > 500 ? known.Given[..500] + "…" : known.Given)}");
        }
    }

    /// <summary>A step is about to change something. When this returns, what it names has been kept as it is.</summary>
    /// <param name="given">All that it was given.</param>
    /// <param name="place">The folder it works in.</param>
    public void Before(string id, string given, string? place = null)
    {
        var acts = !OnlyLooks(given);
        if (acts) lock (_keeping)
        {
            _looked.Wait(MostPerStep);
            var text = Flat(given);
            if (place is { Length: > 0 } && !_isOff(place)) text = $"{place}\n{text}";
            else place = null;
            foreach (var named in Places(text)) LookAt(named);
            Keep(text);
            given = text;
        }
        // It has not begun until now, however long the user thought about it.
        lock (_gate) _steps[id] = new Going(Clock, long.MaxValue, _steps.GetValueOrDefault(id) is { } known && known.Given.Length > given.Length ? known.Given : given, acts);
    }

    /// <summary>The user said no to a step. What they did themselves while they were asked is theirs.</summary>
    public void Refuse(string id) { lock (_gate) _steps[id] = new Going(0, 0, "", Acts: false); }

    private static long Clock => DateTime.UtcNow.ToFileTimeUtc();

    private void Look(string path, bool isWhole)
    {
        try { path = Directory.ResolveLinkTarget(path, returnFinalTarget: true)?.FullName ?? path; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return; }
        if (FileIndex.At(path) is not { IsFolder: true } root) return;
        lock (_gate)
        {
            if (!_journals.ContainsKey(root.Key.Drive)) _journals[root.Key.Drive] = (Path.GetPathRoot(path)!, FileIndex.IdsLast(path) ? ChangeJournal.Now(Path.GetPathRoot(path)!) : null);
            _roots.Add((path, isWhole));
        }
        _before.Add(path, isWhole ? null : _ => false);
    }

    /// <summary>A place outside the usual folders: what lies beside it, and everything in it when it is a folder.</summary>
    private void LookAt(string path)
    {
        if (_isOff(path)) return;
        if (Path.GetDirectoryName(path) is { } beside && FileIndex.At(beside) is { } its && !_before.IsListed(its.Key)) Look(beside, isWhole: false);
        bool isKnown;
        lock (_gate) isKnown = _roots.Where(r => r.IsWhole).Select(r => r.Path).Append(_own).Any(r => r is not null && $"{path}\\".StartsWith(r + '\\', StringComparison.OrdinalIgnoreCase));
        if (!isKnown && !$"{Home}\\".StartsWith(path.TrimEnd('\\') + '\\', StringComparison.OrdinalIgnoreCase)) Look(path, isWhole: true);
    }

    /// <summary>
    /// What is named comes first, and then what lies in a folder that is named: a command seldom says more than that. A large one, or one that there is no time for, gets a second name instead
    /// of a copy. That costs nothing, and holds on to it when it is deleted or replaced, though not when it is written in.
    /// </summary>
    private void Keep(string text)
    {
        var clock = Stopwatch.StartNew();
        var folders = _before.All.Where(e => e.IsFolder && IsNamed(e, text)).Select(e => e.Key).ToHashSet();
        foreach (var (file, far) in _before.All.Where(e => e is { IsFolder: false, IsAway: false } && !_kept.ContainsKey(e.Key))
            .Select(e => (File: e, Far: Names(text, e.Name) ? 0 : Far(e))).Where(f => f.Far < 100).OrderBy(f => f.Far))
        {
            // To go through a folder with everything in it for every step of an hour's work would take longer than the work.
            if (clock.Elapsed > MostPerStep || (far > 0 && _spent + clock.Elapsed > MostPerStep * 4)) break;
            if (FileIndex.At(file.Path) is not { IsFolder: false, IsAway: false } now) continue;
            // As the user has made it by now, and not as it was an hour ago.
            if (now.Key != file.Key) _before.Remove(file.Key);
            _before.Put(now = now with { Parent = file.Parent });
            var isLink = now.Size > Large || _bytes + now.Size > MostBytes || (far > 0 && clock.Elapsed > MostPerStep / 2);
            var copy = Path.Combine(_folder, $"{_kept.Count}{(isLink ? Link : "")}");
            try
            {
                Directory.CreateDirectory(_folder);
                if (!isLink) File.Copy(now.Path, copy);
                // Its marks are those of the file itself, and one that may not be changed could not be thrown away.
                else if (now.IsReadOnly || !CreateHardLinkW(FileIndex.Long(copy), FileIndex.Long(now.Path), 0)) continue;
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { continue; }
            if (!isLink) _bytes += now.Size;
            _kept[now.Key] = new Copy(copy, isLink, now, Clock);
        }
        _spent += clock.Elapsed;

        int Far(FileEntry file)
        {
            var far = 1;
            for (var at = file.Parent; at != default && far < 100; at = _before[at]?.Parent ?? default, far++) if (folders.Contains(at)) return far;
            return 100;
        }
    }

    /// <summary>Looks at what is different now. Null when nothing is.</summary>
    public UndoRecord? End()
    {
        lock (_keeping)
        {
            _looked.Wait(TimeSpan.FromSeconds(20));
            Going[] steps;
            lock (_gate)
            {
                foreach (var (id, step) in _steps.ToArray()) if (step.To == long.MaxValue) _steps[id] = step with { To = Clock };
                steps = [.. _steps.Values];
            }
            var record = steps.Any(s => s.Acts) ? new Comparison(this, steps).Record() : null;
            var used = record?.Changes.Select(c => c.Kept).ToHashSet() ?? [];
            foreach (var copy in _kept.Values) if (!used.Contains(copy.File)) UndoStore.Discard(copy.File);
            return record is { Changes.Count: 0, Lost: 0, Unsure: 0, Elsewhere.Count: 0 } ? null : record;
        }
    }

    /// <summary>What was before against what is now.</summary>
    private sealed class Comparison(UndoTrail trail, Going[] all)
    {
        private enum Whose { Its, Theirs, Unsure }

        // The notes of Windows and the clock of a program differ by a few thousandths.
        private const long Slack = TimeSpan.TicksPerMillisecond * 250;
        private readonly FileIndex _before = trail._before, _after = new();
        private readonly Dictionary<FileKey, List<long>> _times = [];
        private readonly HashSet<FileKey> _made = [], _moved = [];
        private readonly HashSet<uint> _told = [];
        private readonly Dictionary<FileKey, bool> _named = [];
        private readonly string _text = string.Join('\n', all.Select(s => Flat(s.Given)));
        private readonly Going[] _steps = [.. all.Where(s => s.Acts)];
        private readonly List<UndoChange> _changes = [];
        private int _lost, _unsure;

        public UndoRecord Record()
        {
            foreach (var (path, isWhole) in trail._roots) _after.Add(path, isWhole ? null : e => (_before.IsListed(e.Key) || _before[e.Key] is null) && !_after.IsListed(e.Key));
            foreach (var (drive, (root, since)) in trail._journals)
            {
                // What was thrown in the recycle bin is still there, and still the same file.
                _after.Add(root + RecycleBin.Name, e => e.Name.StartsWith("S-1-", StringComparison.Ordinal) || _before.IsListed(e.Key));
                if (since is { } from && ChangeJournal.Read(root, from, (id, at, why) =>
                {
                    var key = new FileKey(drive, id);
                    if (_times.TryGetValue(key, out var times)) times.Add(at); else _times[key] = [at];
                    if ((why & ChangeJournal.Made) != 0) _made.Add(key);
                    if ((why & ChangeJournal.Moved) != 0) _moved.Add(key);
                })) _told.Add(drive);
            }

            var fresh = _after.All.Where(e => _before[e.Key] is null && e.Parent != default && !e.Path.Contains($@"\{RecycleBin.Name}\", StringComparison.OrdinalIgnoreCase)).ToDictionary(e => e.Key);
            var places = fresh.Values.Where(e => !e.IsFolder).ToLookup(e => (e.Parent, e.Name.ToUpperInvariant()));
            var alike = fresh.Values.Where(e => !e.IsFolder).ToLookup(e => (e.Name, e.Size));
            foreach (var was in _before.All.Where(e => e.Parent != default).ToArray())
            {
                var now = _after[was.Key];
                // Where Windows has kept notes and has none of this one, nothing has happened to it. A file with two names can seem to have moved.
                if (_told.Contains(was.Key.Drive) && !_times.ContainsKey(was.Key)) continue;
                if (now is not null)
                {
                    if (now.Parent != was.Parent || now.Name != was.Name)
                        Take(Of(was, now), new UndoChange(UndoKind.Back, was.Path, now.Path, now.Key, was.IsFolder));
                    if (!was.IsFolder && (now.Size, now.Written) != (was.Size, was.Written)) Contents(was, now);
                }
                // One that could not be looked for is not gone.
                else if (FileIndex.At(was.Path) is { } there && there.Key == was.Key || _after[was.Parent] is not null && !_after.IsListed(was.Parent)) continue;
                else if (was.IsFolder) { if (Of(was) == Whose.Its) _changes.Add(new UndoChange(UndoKind.Folder, was.Path, was.Path, was.Key, true)); }
                // Many programs save by writing another file and giving it the name of the first.
                else if (places[(was.Parent, was.Name.ToUpperInvariant())].FirstOrDefault(e => fresh.ContainsKey(e.Key)) is { } instead)
                {
                    fresh.Remove(instead.Key);
                    Contents(was, instead);
                }
                // To move something to another drive is to copy it and delete it.
                else if (alike[(was.Name, was.Size)].FirstOrDefault(e => fresh.ContainsKey(e.Key) && Math.Abs(e.Written - was.Written) < 2 * TimeSpan.TicksPerSecond) is { } moved)
                {
                    fresh.Remove(moved.Key);
                    Take(Of(was, moved), new UndoChange(UndoKind.Back, was.Path, moved.Path, moved.Key, false));
                }
                else Take(Of(was), Kept(was) is { } copy ? new UndoChange(UndoKind.Gone, was.Path, was.Path, was.Key, false, was.Size, was.Written, Kept: copy.File, IsLink: copy.IsLink, Created: was.Created) : null);
            }
            New(fresh);
            return new UndoRecord(trail._title, trail._begun, trail._own is not null, trail._folder, _changes, _lost, _unsure) { Elsewhere = [.. trail._elsewhere.TakeLast(40)] };
        }

        private void Contents(FileEntry was, FileEntry now)
        {
            if ((now.Size, now.Written) == (was.Size, was.Written)) return;
            Take(Of(was, now), Kept(was) is { } copy ? new UndoChange(UndoKind.Contents, was.Path, now.Path, now.Key, false, now.Size, now.Written, Kept: copy.File, IsLink: copy.IsLink, Created: was.Created) : null);
        }

        /// <summary>What was made, with everything in it as one thing.</summary>
        private void New(Dictionary<FileKey, FileEntry> fresh)
        {
            foreach (var made in fresh.Values.Where(e => !fresh.ContainsKey(e.Parent) && _before.IsListed(e.Parent)).ToArray())
            {
                var isOwn = trail._ownIsNew && made.Path.Equals(trail._own, StringComparison.OrdinalIgnoreCase);
                var whose = isOwn ? Whose.Its : IsMade(made) ? Of(made) : Whose.Theirs;
                if (whose != Whose.Its) { Take(whose, null); continue; }
                var all = !made.IsFolder ? [] : fresh.Values.Where(e => e.Path.StartsWith(made.Path + '\\', StringComparison.OrdinalIgnoreCase)).ToArray();
                // The user has put something of their own in there, or it was moved in from somewhere nobody looked. That is not taken from them.
                if (all.Any(e => During(e) is not null and < 1 || (_moved.Contains(e.Key) && !IsMade(e)))) { _unsure++; continue; }
                _changes.Add(new UndoChange(made.IsFolder ? UndoKind.NewFolder : UndoKind.New, made.Path, made.Path, made.Key, made.IsFolder, Print: FileIndex.Print(made.Path, [made, .. all])));
            }
        }

        private void Take(Whose whose, UndoChange? change)
        {
            if (whose == Whose.Unsure) _unsure++;
            else if (whose == Whose.Its && change is not null) _changes.Add(change);
            else if (whose == Whose.Its) _lost++;
        }

        private bool IsMade(FileEntry entry) => _told.Contains(entry.Key.Drive) ? _made.Contains(entry.Key) : entry.Created >= trail._begun.ToFileTime();

        /// <summary>The copy, if it is still what the file was. One that is only a second name has changed with it.</summary>
        private Copy? Kept(FileEntry was) => trail._kept.GetValueOrDefault(was.Key) is { } copy && FileIndex.At(copy.File) is { } now && (now.Size, now.Written) == (was.Size, was.Written) ? copy : null;

        /// <summary>How much of what happened to it did so while a step went on, from nothing to all of it. Null when it cannot be known.</summary>
        private double? During(params FileEntry[] entries)
        {
            var times = Times(entries);
            return times.Length == 0 ? null : (double)times.Count(t => _steps.Any(s => IsIn(s, t))) / times.Length;
        }

        /// <summary>When something happened to it. Not what came before it was kept as it was then: that was the user, and stays as they made it.</summary>
        private long[] Times(FileEntry[] entries)
        {
            // Windows dates its notes by a clock that moves up to 16 thousandths at a time, so one can seem to be older than the copy that was made before it.
            var since = (trail._kept.GetValueOrDefault(entries[0].Key)?.At ?? 0) - 20 * TimeSpan.TicksPerMillisecond;
            long[] times = [.. entries.SelectMany(e => _times.GetValueOrDefault(e.Key) ?? []).Where(t => t >= since)];
            return times.Length > 0 || _told.Contains(entries[^1].Key.Drive) ? times : [.. entries.Where(e => e == _after[e.Key]).Select(e => e.Changed)];
        }

        private static bool IsIn(Going step, long time) => time >= step.From - Slack && time <= step.To + Slack;

        private Whose Of(params FileEntry[] entries)
        {
            var during = During(entries);
            if (during == 0) return Whose.Theirs;
            if (during < 1) return Whose.Unsure;
            if (entries.Any(e => (trail._own is { } own && e.Path.StartsWith(own + '\\', StringComparison.OrdinalIgnoreCase)) || Names(_text, e.Name))) return Whose.Its;
            // In an hour's work the user can save something in the same folder. In a few seconds that is hardly so.
            return during == 1 && entries.Any(IsInNamed) && Times(entries).All(t => _steps.Any(s => IsIn(s, t) && s.To - s.From < Brief.Ticks)) ? Whose.Its : Whose.Unsure;
        }

        private bool IsInNamed(FileEntry entry)
        {
            if (entry.Parent == default || (_before[entry.Parent] ?? _after[entry.Parent]) is not { } folder) return false;
            if (!_named.TryGetValue(folder.Key, out var isNamed)) _named[folder.Key] = isNamed = trail.IsNamed(folder, _text) || IsInNamed(folder);
            return isNamed;
        }
    }

    /// <summary>A folder can also be called by what Windows calls it, whatever it is called on the disk.</summary>
    private bool IsNamed(FileEntry folder, string text) =>
        folder.Name.Length > 1 && Names(text, folder.Name) || _usual.FirstOrDefault(u => u.Path.Equals(folder.Path, StringComparison.OrdinalIgnoreCase)).Name is { } name && (Names(text, name) || Names(text, "My" + name));

    internal static bool Names(string text, string name)
    {
        for (var at = text.IndexOf(name, StringComparison.OrdinalIgnoreCase); at >= 0; at = text.IndexOf(name, at + 1, StringComparison.OrdinalIgnoreCase))
            if ((at == 0 || !char.IsLetterOrDigit(text[at - 1])) && (at + name.Length == text.Length || !char.IsLetterOrDigit(text[at + name.Length]))) return true;
        return false;
    }

    /// <summary>All the words there are in what a step was given, however it is wrapped. Enough of a long text to know what it is about.</summary>
    internal static string Flat(string given)
    {
        if (given.StartsWith('{'))
        {
            try { given = string.Join('\n', Texts(JsonNode.Parse(given))); }
            catch (JsonException) { /* Then as it stands. */ }
        }
        // A space in a name is often written "\ ".
        return (given.Length > 20_000 ? given[..20_000] : given).Replace("\\\\", "\\").Replace("\\ ", " ");

        static IEnumerable<string> Texts(JsonNode? node) => node switch
        {
            JsonObject parts => parts.SelectMany(p => Texts(p.Value)),
            JsonArray list => list.SelectMany(Texts),
            _ => node.Text() is { } text ? [text] : []
        };
    }

    // Commands that only look at things. Nothing has to be kept for them.
    private static readonly HashSet<string> Looking = new(StringComparer.OrdinalIgnoreCase)
    {
        "ls", "dir", "cat", "head", "tail", "wc", "grep", "rg", "find", "stat", "file", "du", "df", "pwd", "cd", "echo", "which", "date", "sort", "uniq", "cut", "sleep", "true", "Get-ChildItem", "gci", "Get-Item",
        "Get-Content", "gc", "Get-Location", "Get-Date", "Select-Object", "select", "Select-String", "Where-Object", "where", "Sort-Object", "Measure-Object", "Format-Table", "Format-List", "Test-Path", "Out-String", "Set-Location"
    };

    /// <summary>True for a command that is known to change nothing. In doubt it does.</summary>
    internal static bool OnlyLooks(string given)
    {
        var command = given;
        if (given.StartsWith('{'))
        {
            try { command = JsonNode.Parse(given).At("command").Text() ?? ""; }
            catch (JsonException) { return false; }
        }
        command = ToNowhere().Replace(command, " ");
        return command.Trim().Length > 0 && command.AsSpan().IndexOfAny(">`(") < 0 && !DoesMore().IsMatch(command) &&
            command.Split(['|', ';', '&', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).All(part => Looking.Contains(part.Split(' ')[0]));
    }

    [GeneratedRegex(@"[12&]?>\s*(?:/dev/null|\$null|&1)")]
    private static partial Regex ToNowhere();

    [GeneratedRegex(@"\s-(?:delete|exec|ok|fprint)|\s-o\b|--output")]
    private static partial Regex DoesMore();

    private static string Home => Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);

    // C:\…, C:/…, /c/… and whatever stands for the user's own folder. A name can have spaces in it, but not something that looks like the next path or an option.
    [GeneratedRegex("""(?<!\w)(?:(?<home>~|\$HOME|\$\{HOME\}|\$env:USERPROFILE|%USERPROFILE%)|(?<drive>[A-Za-z]):|/(?<drive>[a-z]))(?<rest>[\\/](?:[^"'<>|*?\r\n;\s]|\ (?![A-Za-z]:|[~$%/\-]))*)""")]
    private static partial Regex Paths();

    internal static IEnumerable<string> Places(string text)
    {
        foreach (Match match in Paths().Matches(text))
        {
            var path = (match.Groups["home"].Success ? Home : match.Groups["drive"].Value.ToUpperInvariant() + ":") + match.Groups["rest"].Value.Replace('/', '\\');
            // Where the name ends and the rest of the command begins can only be seen by looking.
            var words = path.Split(' ');
            var maybe = Enumerable.Range(0, Math.Min(words.Length, 8)).Select(less => Path.TrimEndingDirectorySeparator(string.Join(' ', words[..^less]))).ToArray();
            if ((maybe.FirstOrDefault(p => FileIndex.At(p) is not null) ?? maybe.FirstOrDefault(p => Path.GetDirectoryName(p) is { } beside && FileIndex.At(beside) is not null)) is { } found) yield return Path.GetFullPath(found);
        }
    }

    private static bool IsOff(string path) => new[]
    {
        Path.GetDirectoryName(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)), Environment.GetFolderPath(Environment.SpecialFolder.Windows), Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
        Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), Path.GetTempPath().TrimEnd('\\')
    }.Any(off => off is { Length: > 0 } && (path + '\\').StartsWith(off + '\\', StringComparison.OrdinalIgnoreCase));

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateHardLinkW(string name, string of, nint security);
}
