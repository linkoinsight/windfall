using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>
/// What kind of request a sentence is, in the languages the speech engine understands (questions.json). Only used to send a picture along
/// and to ask for more thought, so a word that happens to mean something else in another language costs a little time and nothing more.
/// </summary>
public static class Questions
{
    private static readonly Dictionary<string, Dictionary<string, string[]>> All = Load();
    private static readonly string[] Looks = Phrases("looks"), Hard = Phrases("hard");

    public static IEnumerable<string> Languages => All.Values.SelectMany(kind => kind.Keys).Distinct();

    /// <summary>About how something looks, which a description of the controls does not tell.</summary>
    public static bool IsAboutLooks(string said) => Holds(said, Looks);

    /// <summary>Worth waiting a little longer for.</summary>
    public static bool NeedsThought(string said) => Holds(said, Hard);

    /// <summary>True when an answer ends by asking something, with at most a short sentence after it: "Shall I send it? Just say so."</summary>
    public static bool IsAsked(string answer)
    {
        var text = answer.TrimEnd();
        var end = text[^Math.Min(text.Length, 60)..];
        // In Greek the sign for a question looks like a semicolon.
        var isGreek = end.Any(c => c is >= '\u0370' and <= '\u03FF' and not '\u037E' or >= '\u1F00' and <= '\u1FFF');
        // In the middle of a word it belongs to an address: "example.com/?page=2".
        return Enumerable.Range(0, end.Length).Any(i => (end[i] == '?' || (isGreek && end[i] is ';' or '\u037E')) && (i + 1 == end.Length || !char.IsLetterOrDigit(end[i + 1])));
    }

    private static bool Holds(string said, string[] phrases)
    {
        var text = $" {Letters.Fold(Letters.Plain(said))} ";
        return phrases.Any(p => text.Contains(p, StringComparison.Ordinal));
    }

    private static string[] Phrases(string kind) => [.. All[kind].Values.SelectMany(p => p).Select(p => $" {Letters.Fold(Letters.Plain(p))} ").Distinct()];

    private static Dictionary<string, Dictionary<string, string[]>> Load()
    {
        using var file = typeof(Questions).Assembly.GetManifestResourceStream("questions.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Dictionary<string, string[]>>>(file)!;
    }
}
