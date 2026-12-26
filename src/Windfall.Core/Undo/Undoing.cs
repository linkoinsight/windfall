namespace Windfall.Core.Undo;

/// <param name="Done">How many things were put back.</param>
/// <param name="Theirs">How many were left alone, for the user has changed or moved them since, or something else is in their place.</param>
/// <param name="Busy">What could not be reached just now, such as a file that is open in another program. It can be tried again.</param>
public sealed record UndoOutcome(int Done, int Theirs, IReadOnlyList<UndoChange> Busy);

/// <summary>
/// Puts files back, one thing at a time. Each is looked at first, and is only touched if it is as it was left. What has been put back already counts as done. So it can be stopped between any
/// two of them, or by a power cut, and gone on with later from the same record.
/// </summary>
public sealed class Undoing
{
    private enum Went { Done, Theirs, Waits }

    private readonly List<UndoChange> _todo, _busy = [];
    private readonly Func<string, bool> _toBin;
    private int _done, _theirs;

    internal Undoing(UndoRecord record, Func<string, bool> toBin) => (_todo, _toBin) = ([.. record.Changes.OrderBy(c => c.Kind).ThenBy(c => c.Path.Length)], toBin);

    /// <param name="toBin">Puts something in the recycle bin, or says that it could not.</param>
    /// <exception cref="OperationCanceledException">It was stopped. The rest is as it was left.</exception>
    public static UndoOutcome Run(UndoRecord record, CancellationToken ct, Func<string, bool>? toBin = null)
    {
        var undoing = new Undoing(record, toBin ?? RecycleBin.Take);
        ct.ThrowIfCancellationRequested();
        foreach (var _ in undoing.Steps()) ct.ThrowIfCancellationRequested();
        return new UndoOutcome(undoing._done, undoing._theirs, undoing._busy);
    }

    /// <summary>Does the work, and comes back after each thing.</summary>
    internal IEnumerable<int> Steps()
    {
        while (_todo.Count > 0)
        {
            var before = _todo.Count;
            for (var i = 0; i < _todo.Count;) if (IsOver(i)) yield return _todo.Count; else i++;
            if (_todo.Count < before || StepAside()) { yield return _todo.Count; continue; }
            // Something else is in its place for good.
            _theirs++;
            _todo.RemoveAt(0);
        }
    }

    private bool IsOver(int at)
    {
        try
        {
            var went = Put(_todo[at]);
            if (went == Went.Waits) return false;
            if (went == Went.Done) _done++; else _theirs++;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { _busy.Add(_todo[at]); }
        _todo.RemoveAt(at);
        return true;
    }

    private Went Put(UndoChange it)
    {
        var (there, aside) = (FileIndex.At(it.Path), Aside(it));
        switch (it.Kind)
        {
            case UndoKind.Folder:
                if (there is not null && (!there.IsFolder || Holds(it.Path))) return Went.Waits;
                Directory.CreateDirectory(it.Path);
                return Went.Done;

            case UndoKind.New or UndoKind.NewFolder:
                if (_todo.Any(c => c.Kind == UndoKind.Back && IsIn(c.Now, it.Now))) return Went.Waits;
                if (FileIndex.At(it.Now) is null) return Went.Done;
                if (FileIndex.Print(it.Now) != it.Print) return Went.Theirs;
                return _toBin(it.Now) ? Went.Done : throw new IOException();

            case UndoKind.Back:
                if (there?.Key == it.Key && (it.Now == it.Path || !it.Now.Equals(it.Path, StringComparison.OrdinalIgnoreCase))) return Follow(it.Now, it.Path);
                if (FileIndex.At(aside)?.Key == it.Key) { Follow(it.Now, aside); it = it with { Now = aside }; }
                if (FileIndex.At(it.Now)?.Key != it.Key) return Went.Theirs;
                if (there is not null && there.Key != it.Key) return Went.Waits;
                if (!Parent(it.Path)) return Went.Waits;
                Move(it.Now, it.Path, it.IsFolder);
                // What the recycle bin has written down about it, or it would go on showing it.
                if (it.Now.Contains($@"\{RecycleBin.Name}\", StringComparison.OrdinalIgnoreCase) && Path.GetFileName(it.Now) is ['$', 'R', .. var name]) File.Delete(Path.Combine(Path.GetDirectoryName(it.Now)!, "$I" + name));
                return Follow(it.Now, it.Path);

            default:
                if (_todo.Any(c => c.Kind == UndoKind.Back)) return Went.Waits;
                var (now, old) = (FileIndex.At(it.Now), it.Kept is null ? null : FileIndex.At(it.Kept));
                // It was stopped when the old contents were beside it already.
                var isHalf = FileIndex.At(aside) is not null;
                if (it.Kind == UndoKind.Contents && now is null && !isHalf) return Went.Theirs;
                if (now is not null && it.Kind == UndoKind.Contents && (now.Size, now.Written) != (it.Size, it.Written)) return old is null || (now.Size, now.Written) == (old.Size, old.Written) ? Went.Done : Went.Theirs;
                if (now is not null && it.Kind == UndoKind.Gone) return Holds(it.Now) ? Went.Waits : (now.Size, now.Written) == (it.Size, it.Written) ? Went.Done : Went.Theirs;
                if (!Parent(it.Now)) return Went.Waits;
                if (!isHalf || old is not null)
                {
                    if (old is null) return Went.Theirs;
                    if (it.IsLink) File.Move(it.Kept!, aside);
                    else
                    {
                        // Half a copy, or one that may not be written over.
                        UndoStore.Discard(aside);
                        File.Copy(it.Kept!, aside);
                    }
                }
                if (now is not null && !_toBin(it.Now)) { if (it.IsLink) File.Move(aside, it.Kept!); else UndoStore.Discard(aside); throw new IOException(); }
                File.Move(aside, it.Now);
                if (new FileInfo(it.Now) is { IsReadOnly: false } back) back.CreationTimeUtc = DateTime.FromFileTimeUtc(it.Created);
                return Went.Done;
        }
    }

    private static string Aside(UndoChange it) => it.Path + ".windfall";

    private static bool IsIn(string path, string folder) => path.Equals(folder, StringComparison.OrdinalIgnoreCase) || path.StartsWith(folder + '\\', StringComparison.OrdinalIgnoreCase);

    /// <summary>Whether something that is still to be taken away or put back is at that place.</summary>
    private bool Holds(string path) => _todo.Any(c => c.Kind is UndoKind.New or UndoKind.Back or UndoKind.NewFolder && c.Now.Equals(path, StringComparison.OrdinalIgnoreCase));

    /// <summary>False while the folder it belongs in is still to be put back itself.</summary>
    private bool Parent(string path)
    {
        var parent = Path.GetDirectoryName(path)!;
        if (Directory.Exists(parent)) return true;
        if (_todo.Any(c => c.IsFolder && c.Kind == UndoKind.Back && IsIn(parent, c.Path))) return false;
        Directory.CreateDirectory(parent);
        return true;
    }

    private static void Move(string from, string to, bool isFolder) { if (isFolder) Directory.Move(from, to); else File.Move(from, to); }

    /// <summary>Everything in a folder has moved with it.</summary>
    private Went Follow(string from, string to)
    {
        for (var i = 0; i < _todo.Count; i++) if (IsIn(_todo[i].Now, from)) _todo[i] = _todo[i] with { Now = to + _todo[i].Now[from.Length..] };
        return Went.Done;
    }

    /// <summary>Two that have changed places wait for each other. One of them gets another name meanwhile.</summary>
    private bool StepAside()
    {
        foreach (var it in _todo.Where(c => c.Kind == UndoKind.Back).ToArray())
            if (FileIndex.At(it.Path) is { } there && there.Key != it.Key && _todo.FirstOrDefault(c => c.Kind == UndoKind.Back && c.Key == there.Key) is { } other && !other.Now.Equals(Aside(other), StringComparison.OrdinalIgnoreCase))
            {
                try { Move(other.Now, Aside(other), other.IsFolder); }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { continue; }
                Follow(other.Now, Aside(other));
                return true;
            }
        return false;
    }
}
