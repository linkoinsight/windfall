namespace Windfall.Core.Languages;

/// <summary>
/// What is said to a question on the screen: "yes", "ja, kör det", "nej tack", or what stands on its button. There must be nothing else in the sentence, or it is
/// about something else.
/// </summary>
public static class YesOrNo
{
    private enum Says { Nothing, Yes, No }

    // A sentence has to make sense in one language at a time: "no" is a no in English and stands for "in the" in Portuguese.
    private static readonly (string[] Words, Says Says)[][] Phrases = [.. Goodbyes.Lists.Values.Select(kinds => new (IEnumerable<string> Phrases, Says Says)[]
        {
            (kinds["yes"].Concat(Goodbyes.Everywhere), Says.Yes), (kinds["no"], Says.No), (kinds["thanks"], Says.Nothing)
        }
        .SelectMany(kind => kind.Phrases.Select(p => (Goodbyes.Split(p), kind.Says))).ToArray())];

    /// <summary>The plainest way of saying yes in that language.</summary>
    public static string Yes(string? language) => (Goodbyes.Lists.TryGetValue(SpokenLanguage.Normalize(language), out var kinds) ? kinds : Goodbyes.Lists["en"])["yes"][0];

    /// <param name="button">What the button that goes ahead says.</param>
    /// <returns>Null when it is no answer.</returns>
    public static bool? Read(string? said, string? button = null)
    {
        var words = Goodbyes.Split(said);
        if (words.Length is 0 or > 6) return null;
        if (Goodbyes.Split(button) is { Length: > 0 } label && words.SequenceEqual(label)) return true;
        if (Goodbyes.Read(said) == Goodbye.Declined) return false;
        var answers = Phrases.Select(phrases => Read(words, phrases)).Where(a => a is not null).Distinct().ToArray();
        // "Ne" is no in most places and yes in none, but where two languages do not agree nobody can tell which was meant.
        return answers is [var one] ? one : null;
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
