using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>What is meant by a sentence with nothing in it but thanks and being done.</summary>
public enum Goodbye
{
    /// <summary>There is something else in it, so it is a request or an answer.</summary>
    None,
    /// <summary>"Thanks", "okay, thank you so much".</summary>
    Thanks,
    /// <summary>"No thanks", "no, that's fine".</summary>
    Declined,
    /// <summary>"That's all", "thanks, nothing else".</summary>
    Done,
    /// <summary>"Goodbye", "stop listening".</summary>
    Farewell
}

/// <summary>
/// "Thanks, that's fine", "okej, tack" and "nein danke, das reicht": what people say when they are done, in the languages the speech engine understands
/// (goodbyes.json). Nobody should have to remember the right words for it.
/// </summary>
public static class Goodbyes
{
    /// <summary>What the parts of a sentence say. Praise alone says nothing about being done, and neither does "that's fine": both can also be a yes.</summary>
    [Flags]
    private enum Says { Fine = 0, Thanks = 1, No = 2, Enough = 4, Done = 8, Bye = 16, Tak = 32 }

    private static readonly Dictionary<string, Dictionary<string, string[]>> All = Load();

    // "Da" is yes in one language and a filler in another, so a sentence has to make sense in one language at a time. These are said everywhere.
    internal static readonly string[] Everywhere = ["ok", "okay", "okej", "okey", "okei", "oké"];
    private static readonly (string[] Words, Says Says)[][] Phrases = [.. All.Select(l => InOneLanguage(l.Key, l.Value))];

    public static IEnumerable<string> Languages => All.Keys;

    internal static IReadOnlyDictionary<string, Dictionary<string, string[]>> Lists => All;

    public static Goodbye Read(string? transcript)
    {
        var words = Split(transcript);
        if (words.Length is 0 or > 12) return Goodbye.None;
        return Phrases.Max(phrases => Read(words, phrases));
    }

    private static Goodbye Read(string[] words, (string[] Words, Says Says)[] phrases)
    {
        // What can have been said up to each word. The same words can be divided in more than one way, but there are only so many things they can say.
        var upTo = new HashSet<Says>?[words.Length + 1];
        upTo[0] = [Says.Fine];
        for (var at = 0; at < words.Length; at++)
        {
            if (upTo[at] is not { } before) continue;
            foreach (var (phrase, says) in phrases)
            {
                if (at + phrase.Length > words.Length || !words.AsSpan(at, phrase.Length).SequenceEqual(phrase)) continue;
                var after = upTo[at + phrase.Length] ??= [];
                foreach (var said in before) after.Add(said | says);
            }
        }
        return upTo[words.Length]?.Max(Meant) ?? Goodbye.None;
    }

    private static Goodbye Meant(Says said) =>
        said.HasFlag(Says.Bye) ? Goodbye.Farewell
        : said.HasFlag(Says.No) ? (said & (Says.Thanks | Says.Tak | Says.Enough | Says.Done)) != 0 ? Goodbye.Declined : Goodbye.None
        : said.HasFlag(Says.Done) ? Goodbye.Done
        // "Okay, tak" is thanks in Danish and yes in Polish, so it takes something more.
        : said.HasFlag(Says.Thanks) || said.HasFlag(Says.Tak | Says.Enough) ? Goodbye.Thanks
        : Goodbye.None;

    private static (string[] Words, Says Says)[] InOneLanguage(string language, Dictionary<string, string[]> kinds) =>
        [.. new (IEnumerable<string> Phrases, Says Says)[]
            {
                (kinds["thanks"].Where(p => p != "tak"), Says.Thanks), (kinds["thanks"].Where(p => p == "tak"), Says.Tak), (kinds["no"], Says.No), (kinds["fine"].Concat(Everywhere), Says.Fine), (kinds["enough"], Says.Enough),
                (SpokenCommands.Saying(SpokenCommands.Done, language), Says.Done), (SpokenCommands.Saying(SpokenCommands.Sleep, language), Says.Bye)
            }
            .SelectMany(kind => kind.Phrases.Select(p => (Words: Split(p), kind.Says))).DistinctBy(p => (string.Join(' ', p.Words), p.Says))];

    internal static string[] Split(string? text) => [.. Letters.Words(text).Select(w => Letters.Fold(w.Text))];

    private static Dictionary<string, Dictionary<string, string[]>> Load()
    {
        using var file = typeof(Goodbyes).Assembly.GetManifestResourceStream("goodbyes.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Dictionary<string, string[]>>>(file)!;
    }
}
