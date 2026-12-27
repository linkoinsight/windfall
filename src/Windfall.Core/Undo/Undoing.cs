namespace Windfall.Core.Undo;

/// <summary>Theirs are left alone, for the user has changed or moved them since, or something else is in their place. The rest is still to be done: it was stopped before that, or a program has it open.</summary>
public sealed record UndoOutcome(int Done, int Theirs, IReadOnlyList<UndoChange> Rest);

/// <summary>Puts files back, one thing at a time. Each is looked at first, and is only touched if it is as it was left. So it can be stopped between any two of them, and gone on with from what is left.</summary>
public sealed class Undoing(UndoRecord record, Func<string, bool> toBin)
{
    private readonly List<UndoChange> _todo = [.. record.Changes.OrderBy(c => c.Kind).ThenBy(c => c.Path.Length)];

    public UndoOutcome Run(CancellationToken ct)
    {
        var (done, theirs, busy) = (0, 0, new List<UndoChange>());
        while (_todo.Count > 0 && !ct.IsCancellationRequested)
        {
            var before = _todo.Count;
            for (var i = 0; i < _todo.Count && !ct.IsCancellationRequested;)
            {
                // One can be in the way of another, and is gone the next time round.
                try { if (Put(_todo[i])) done++; else { i++; continue; } }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { busy.Add(_todo[i]); }
                _todo.RemoveAt(i);
            }
            // Nothing helps the first kind any more, but the others may have waited for it.
            if (_todo.Count == before && !ct.IsCancellationRequested && _todo[0].Kind is var first) theirs += _todo.RemoveAll(c => c.Kind == first);
        }
        return new UndoOutcome(done, theirs, [.. _todo, .. busy]);
    }

    private bool Put(UndoChange it)
    {
        var (now, there, beside) = (FileIndex.At(it.Now), FileIndex.At(it.Path), $"{it.Now}.{Guid.NewGuid().ToString("N")[..8]}");
        var isAsLeft = now is not null && (now.IsFolder || (now.Size, now.Written) == (it.Size, it.Written));
        if (it.Kind == UndoKind.New) return now is not null && FileIndex.Look(it.Now) is { } inside && FileIndex.Print(it.Now, [now, .. inside]) == it.Print && toBin(it.Now);
        if (!Directory.Exists(Path.GetDirectoryName(it.Path))) return false;
        if (it.Kind == UndoKind.Folder) return there is null && Directory.CreateDirectory(it.Path).Exists;
        if (it.Kind == UndoKind.Back)
        {
            if (!isAsLeft || now!.Key != it.Key || (there is not null && there.Key != it.Key)) return false;
            // Windows takes "photos" and "Photos" for the same place, and will not move a folder to where it is. So that goes by way of another name.
            var isSame = now.IsFolder && it.Now.Equals(it.Path, StringComparison.OrdinalIgnoreCase);
            if (isSame) Directory.Move(it.Now, beside);
            if (now.IsFolder) Directory.Move(isSame ? beside : it.Now, it.Path); else File.Move(it.Now, it.Path);
            // Everything in a folder has moved with it. What is gone was not there.
            for (var i = 0; i < _todo.Count; i++) if (_todo[i].Kind != UndoKind.Gone && FileIndex.IsIn(_todo[i].Now, it.Now)) _todo[i] = _todo[i] with { Now = it.Path + _todo[i].Now[it.Now.Length..] };
            return true;
        }
        if (_todo.Any(c => c.Kind == UndoKind.Back) || (it.Kind == UndoKind.Gone ? now is not null : !isAsLeft)) return false;
        try
        {
            File.Copy(it.Kept!, beside);
            if (now is not null && !toBin(it.Now)) return false;
            File.Move(beside, it.Now);
            return true;
        }
        finally { UndoStore.Try(() => File.Delete(beside)); }
    }
}
