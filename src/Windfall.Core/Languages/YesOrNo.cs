namespace Windfall.Core.Languages;

/// <summary>
/// What is said to a question on the screen: "yes", "ja, kör det", "nej tack", or what stands on its button. There must be nothing else in the sentence, or it is
/// about something else.
/// </summary>
public static class YesOrNo
{
    private enum Says { Nothing, Yes, No }

    // A sentence has to make sense in one language at a time: "no" is a no in English and stands for "in the" in Portuguese.
    private static readonly Dictionary<string, (string[] Words, Says Says)[]> Phrases = Goodbyes.Lists.ToDictionary(l => l.Key, l => new (IEnumerable<string> Phrases, Says Says)[]
        {
            // "Bitte?" and "prosím?" ask to have it said again. With a yes they are only polite.
            (l.Value["yes"].Concat(Goodbyes.Everywhere), Says.Yes), (l.Value["no"], Says.No), (l.Value["thanks"].Concat(l.Value["please"]), Says.Nothing)
        }
        .SelectMany(kind => kind.Phrases.Select(p => (Goodbyes.Split(p), kind.Says))).ToArray());

    /// <summary>The plainest way of saying yes in that language.</summary>
    public static string Yes(string? language) => (Goodbyes.Lists.TryGetValue(SpokenLanguage.Normalize(language), out var kinds) ? kinds : Goodbyes.Lists["en"])["yes"][0];

    /// <param name="button">What the button that goes ahead says.</param>
    /// <param name="languages">The languages the user can have answered in, or null for all of them. "Tak" is a yes in Polish, and thanks in Danish.</param>
    /// <returns>Null when it is no answer.</returns>
    public static bool? Read(string? said, string? button = null, IEnumerable<string>? languages = null)
    {
        var words = Goodbyes.Split(said);
        if (words.Length is 0 or > 6) return null;
        if (Goodbyes.Split(button) is { Length: > 0 } label && words.SequenceEqual(label)) return true;
        if (Goodbyes.Read(said) == Goodbye.Declined) return false;
        var spoken = languages?.Select(l => SpokenLanguage.Normalize(l)).ToHashSet();
        var answers = Phrases.Where(l => spoken is null || spoken.Contains(l.Key)).Select(l => Read(words, l.Value)).Where(a => a is not null).Distinct().ToArray();
        // "Ne" is no in most places and yes in none, but where two languages do not agree nobody can tell which was meant.
        if (answers is [var one]) return one;
        return answers.Length == 0 && SoundsLike(string.Join(' ', words), string.Join(' ', Goodbyes.Split(button))) ? true : null;
    }

    /// <summary>Whether the name of a button can be said instead of yes. Not when it is a word that anybody in the room may happen to say, as "OK" is.</summary>
    public static bool CanBeSaid(string? name) => Goodbyes.Split(name) is { Length: > 0 and <= 4 } words && words.Sum(w => w.Length) >= 4 && Read(name) is null;

    /// <summary>Whether that is the name of the button and nothing else.</summary>
    public static bool IsNamed(string? said, string? name) =>
        CanBeSaid(name) && (string.Join(' ', Goodbyes.Split(said)), string.Join(' ', Goodbyes.Split(name))) is var (words, label) && (words == label || SoundsLike(words, label));

    // "Send" was heard as "sand", and the letter was not sent. One vowel can be another, when there is enough else to know the word by.
    private static bool SoundsLike(string said, string button)
    {
        static bool IsVowel(char c) => "aeiou".Contains(c);
        return said.Length == button.Length && button.Count(c => char.IsLetter(c) && !IsVowel(c)) >= 3 && said.Zip(button).Where(c => c.First != c.Second).ToArray() is [var (a, b)] && IsVowel(a) && IsVowel(b);
    }

    private static bool? Read(string[] words, (string[] Words, Says Says)[] phrases)
    {
        bool yes = false, no = false;
        for (var at = 0; at < words.Length;)
        {
            var (length, says) = phrases.Where(p => p.Words.Length <= words.Length - at && words.AsSpan(at, p.Words.Length).SequenceEqual(p.Words))
                .Select(p => (p.Words.Length, p.Says)).OrderByDescending(p => p.Length).FirstOrDefault();
            if (length == 0) return null;
            (yes, no, at) = (yes || says == Says.Yes, no || says == Says.No, at + length);
        }
        return no ? false : yes ? true : null;
    }
}
