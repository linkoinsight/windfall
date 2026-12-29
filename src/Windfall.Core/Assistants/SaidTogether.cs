namespace Windfall.Core.Assistants;

/// <summary>
/// What the user has said for what is going on now, word for word. It goes with the work that is handed over: only that is what they have asked for. People go on talking while the first
/// sentence is on its way, and each sentence finds its own way to the assistant, so this knows which of them somebody has taken care of. None is to be lost, and none done twice.
/// </summary>
public sealed class SaidTogether
{
    private const int Most = 20;
    private readonly Lock _gate = new();
    private readonly List<Sentence> _all = [];

    /// <summary>One thing that was said.</summary>
    public sealed class Sentence
    {
        internal Sentence(string text) => Text = text;
        public string Text { get; }
        internal bool IsTaken { get; set; }
    }

    /// <summary>All of it, the latest last.</summary>
    public IReadOnlyList<string> Now { get { lock (_gate) return [.. _all.Select(s => s.Text)]; } }

    /// <summary>Something they have said has not reached anybody yet, and is on its way.</summary>
    public bool IsOnItsWay { get { lock (_gate) return _all.Exists(s => !s.IsTaken); } }

    /// <param name="goesOn">Whether it is about what was said before. Otherwise that is over, but for what is still on its way.</param>
    public Sentence Add(string text, bool goesOn)
    {
        var mine = new Sentence(text);
        lock (_gate)
        {
            if (!goesOn) _all.RemoveAll(s => s.IsTaken);
            _all.Add(mine);
            if (_all.Count > Most) _all.RemoveAt(0);
        }
        return mine;
    }

    /// <summary>What was arranged long ago is what they have said, and nothing else.</summary>
    public void Replace(IEnumerable<string> said)
    {
        lock (_gate)
        {
            _all.Clear();
            _all.AddRange(said.Select(s => new Sentence(s) { IsTaken = true }));
        }
    }

    /// <summary>Somebody has heard it, or it is over with it.</summary>
    public void Take(Sentence mine) { lock (_gate) mine.IsTaken = true; }

    public bool IsTaken(Sentence mine) { lock (_gate) return mine.IsTaken; }

    /// <summary>A request begins with this, and takes along what waits beside it.</summary>
    /// <param name="isCut">What was going on is stopped for it, and is not to be forgotten for it.</param>
    /// <param name="goesOn">Whether it is about what was said before.</param>
    /// <returns>All that belongs to the request, when that is more than this sentence. Otherwise null.</returns>
    public IReadOnlyList<string>? Begin(Sentence mine, bool isCut, bool goesOn)
    {
        lock (_gate)
        {
            var isAlone = !isCut && !_all.Any(s => !s.IsTaken && s != mine);
            if (!isCut && !goesOn) _all.RemoveAll(s => s.IsTaken && s != mine);
            foreach (var s in _all) s.IsTaken = true;
            mine.IsTaken = true;
            return isAlone || _all.Count < 2 ? null : [.. _all.Select(s => s.Text)];
        }
    }
}
