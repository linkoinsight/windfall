namespace Windfall.Core.Languages;

/// <summary>
/// The words that wake Windfall. Any phrase in any language will do: it is found in the recognised text, allowing for the spellings
/// a recogniser comes up with for a name it has never seen.
/// </summary>
public sealed class WakePhrase
{
    public const string Default = "Hey Windfall";

    private static readonly HashSet<string> Greetings = new(new[]
    {
        "hey", "hay", "he", "hej", "hei", "hi", "hello", "hallo", "halla", "ok", "okay", "okej", "yo", "hola", "ola", "ciao", "salut", "ahoj", "czesc", "oi", "ei", "ej", "moi", "terve", "привет", "привіт", "здравей", "γεια"
    }.Select(Letters.Fold), StringComparer.Ordinal);
    // Also everyday words: "he will fall" is not "hey Windfall". After these the name has to be heard nearly right, and after "he" exactly right.
    private static readonly HashSet<string> AlsoWords = new(StringComparer.Ordinal) { "he", "ei", "ej", "ok", "okay", "okej", "oi", "moi" };
    private static readonly HashSet<string> Fillers = new(StringComparer.Ordinal) { "um", "uh", "er", "ah", "oh", "yeah", "yes", "so", "well", "please", "eh", "ehm", "ja", "jo", "alltsa", "du" };

    // What "Windfall" has been heard as, too far from the name to be found by its letters.
    private static readonly string[] WindfallHeardAs = ["windfor", "winfor", "whenfall", "rainfall", "windfault"];

    private readonly string _name;
    private readonly bool _greeted;
    private readonly string[] _heardAs;

    /// <param name="heardAs">How the recogniser spelled the phrase when its owner said it, for names it gets wrong every time.</param>
    public WakePhrase(string? phrase, IEnumerable<string>? heardAs = null)
    {
        Text = string.IsNullOrWhiteSpace(phrase) || Problem(phrase) is not null ? Default : phrase.Trim();
        var words = FoldedWords(Text);
        _greeted = words.Length > 1 && Greetings.Contains(words[0]);
        _name = Sound(string.Concat(_greeted ? words.Skip(1) : words));
        _heardAs = [.. (heardAs ?? []).Select(h => string.Concat(FoldedWords(h))).Where(h => h.Length >= 4).Select(Sound).Distinct()];
        if (_name == Sound("windfall")) _heardAsName = [.. WindfallHeardAs.Select(Sound)];
    }

    private readonly string[] _heardAsName = [];

    public string Text { get; }

    /// <summary>Why a phrase would not work well, in words for the person choosing it, or null when it is fine.</summary>
    public static string? Problem(string? phrase)
    {
        var words = FoldedWords(phrase);
        var name = string.Concat(words.Length > 1 && Greetings.Contains(words[0]) ? words.Skip(1) : words);
        if (name.Length == 0 || (words.Length == 1 && Greetings.Contains(words[0]))) return "Add a name, such as \"Hey Nova\".";
        if (name.Length < 4) return "That is too short to hear safely. Choose a name with at least four letters.";
        if (words.Length > 5) return "That is too long. Choose one to three words.";
        return SpokenCommands.Meaning(phrase) is not null ? "That is already a command. Choose something you would not say otherwise." : null;
    }

    /// <summary>"Hey", in any of the languages.</summary>
    public static bool IsGreeting(string word) => FoldedWords(word) is [var one] && Greetings.Contains(one);

    /// <summary>Looks for the phrase at the beginning of what was said and returns what came after it.</summary>
    public bool TryStrip(string? transcript, out string remainder)
    {
        remainder = string.Empty;
        var words = Letters.Words(transcript);
        if (words.Count == 0) return false;
        var sounds = words.Select(w => Letters.Fold(w.Text)).ToArray();

        var fillers = 0;
        while (fillers < Math.Min(2, words.Count) && Fillers.Contains(sounds[fillers])) fillers++;

        for (var at = 0; at <= fillers && at < words.Count; at++)
        {
            if (EndOf(sounds, at) is not { } end) continue;
            remainder = transcript![words[end - 1].End..].TrimStart(' ', '\t', ',', '.', '!', '?', ':', ';', '-', '–', '—', '…').Trim();
            return true;
        }
        return false;
    }

    /// <summary>
    /// Whether the phrase may still be on its way, when this is how a sentence begins that is not over yet. Most of what is said in a room is settled
    /// after a word or two. In doubt the answer is yes: what is heard of half a word is often wrong.
    /// </summary>
    public bool MayStillCome(string? soFar)
    {
        var sounds = FoldedWords(soFar);
        for (var at = 0; ; at++)
        {
            // The last word may be half of one.
            if (sounds.Length - at <= 1 || MayBegin(sounds[at..^1])) return true;
            if (at == 2 || !Fillers.Contains(sounds[at])) return false;
        }
    }

    private bool MayBegin(string[] whole)
    {
        // "Nej" may be a "hej" that was not heard well.
        var greeted = Greetings.Any(g => Letters.Distance(whole[0], g, 1) <= (g.Length < 3 ? 0 : 1)) ? 1 : whole[0] == "wake" ? Math.Min(2, whole.Length) : 0;
        if (greeted == whole.Length) return true;
        var (all, rest) = (Sound(string.Concat(whole)), Sound(string.Concat(whole.Skip(greeted))));
        return _heardAs.Concat(_heardAsName).Concat([_name, Sound("hey") + _name]).Any(name => BeginsLike(name, all) || BeginsLike(name, rest));
    }

    private static bool BeginsLike(string name, string heard)
    {
        // All of the name may be there, and what comes after it is what is wanted done.
        if (heard.Length >= name.Length) return Near(name, heard, name.Length <= 4 ? 1 : name.Length <= 6 ? 2 : 3);
        return Near(heard, name, heard.Length <= 3 ? 1 : 2);

        // Whether one is like the beginning of the other.
        static bool Near(string one, string other, int slack) => Enumerable.Range(Math.Max(1, one.Length - 1), 3).Any(n => Letters.Distance(one, other[..Math.Min(n, other.Length)], slack) <= slack);
    }

    /// <summary>Finds the name at either end: "Windfall, stop" and "stop, Windfall".</summary>
    public bool TryAddressed(string? transcript, out string rest)
    {
        var isCalled = TryStrip(transcript, out rest);
        if (rest.Length > 0) return true;
        var words = Letters.Words(transcript);
        for (var from = words.Count - 1; from >= Math.Max(1, words.Count - 3); from--)
        {
            var heard = Sound(string.Concat(words.Skip(from).Select(w => Letters.Fold(w.Text))));
            if (Letters.Distance(heard, _name, 1) > (_name.Length <= 5 ? 0 : 1)) continue;
            var before = transcript![..words[from - 1].End];
            // Nothing comes after the name. "Yes, Windfall" is an answer all the same, and "OK Windfall" only wakes it.
            if (isCalled && (IsGreeting(before) || YesOrNo.Read(before) is null)) break;
            rest = before;
            return true;
        }
        return isCalled;
    }

    /// <summary>The index after the last word of the phrase, when it begins at <paramref name="at"/>.</summary>
    private int? EndOf(string[] words, int at)
    {
        if (Match(words, at, _heardAs, w => w.Length >= 8 ? 1 : 0) is { } learned) return learned;

        var afterGreeting = Greetings.Contains(words[at]) ? at + 1 : at + 1 < words.Length && words[at] == "wake" && words[at + 1] == "up" ? at + 2 : 0;
        if (afterGreeting > 0 && afterGreeting < words.Length &&
            (Match(words, afterGreeting, [_name], _ => _name.Length <= 4 || words[at] == "he" ? 0 : _name.Length <= 6 || AlsoWords.Contains(words[at]) ? 1 : 2) ?? Match(words, afterGreeting, _heardAsName, _ => 0)) is { } greeted)
            return greeted;

        // Without the "hey" a name has to be long, or chosen to stand alone, and heard almost right.
        if (_greeted && _name.Length < 7) return null;
        return Match(words, at, [_name, Sound("hey") + _name], w => w.Length <= 5 ? 0 : 1);
    }

    private static int? Match(string[] words, int at, string[] wanted, Func<string, int> slack)
    {
        foreach (var name in wanted)
        {
            var heard = string.Empty;
            int? found = null;
            var best = slack(name) + 1;
            for (var i = at; i < words.Length && heard.Length < name.Length + 3; i++)
            {
                heard = Sound(heard + words[i]);
                var distance = Letters.Distance(heard, name, best);
                if (distance < best) (best, found) = (distance, i + 1);
            }
            if (found is not null) return found;
        }
        return null;
    }

    private static string[] FoldedWords(string? text) => [.. Letters.Words(text).Select(w => Letters.Fold(w.Text))];

    /// <summary>Letters that sound alike written alike: w and v, wh and v, c and k, and doubled letters once.</summary>
    private static string Sound(string text)
    {
        text = text.Replace("wh", "v").Replace('w', 'v').Replace("ph", "f").Replace("ck", "k").Replace('c', 'k').Replace('y', 'i');
        return string.Concat(text.Where((c, i) => i == 0 || c != text[i - 1]));
    }
}
