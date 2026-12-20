using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>What is meant by a sentence with nothing in it but thanks and being done.</summary>
public enum Goodbye
{
    /// <summary>There is something else in it, so it is a request.</summary>
    None,
    /// <summary>"Thanks", "no, that's fine". Over, unless something was just asked: then it is the answer.</summary>
    Thanks,
    /// <summary>"That's all, goodbye". Over, whatever came before.</summary>
    Farewell
}

/// <summary>
/// "Thanks, that's fine", "okej, tack" and "nein danke, das reicht": what people say when they are done, in the languages the speech engine understands
/// (goodbyes.json). Nobody should have to remember the right words for it.
/// </summary>
public static class Goodbyes
{
    /// <summary>What a part of the sentence is. Praise alone says nothing about being done, and neither does "that's fine": both can also be an answer.</summary>
    private enum Part { Thanks, Fine, Enough, Bye }

    private static readonly Dictionary<string, Dictionary<string, string[]>> All = Load();
    private static readonly (string[] Words, Part Part)[] Phrases =
        [.. new[] { Those("thanks", Part.Thanks), Those("fine", Part.Fine), Those("enough", Part.Enough), SpokenCommands.Saying(SpokenCommands.Sleep).Select(p => (Words: Split(p), Part: Part.Bye)) }
            .SelectMany(p => p).DistinctBy(p => (string.Join(' ', p.Words), p.Part))];

    public static IEnumerable<string> Languages => All.Keys;

    public static Goodbye Read(string? transcript)
    {
        var words = Split(transcript);
        if (words.Length is 0 or > 12) return Goodbye.None;
        var parts = new List<Part>();
        var most = Goodbye.None;
        From(0);
        return most;

        // The same words can be divided in more than one way, and the one that says the most counts.
        void From(int at)
        {
            if (at == words.Length)
            {
                var says = parts.Contains(Part.Bye) ? Goodbye.Farewell : parts.Contains(Part.Thanks) || (parts.Contains(Part.Enough) && parts.Count > 1) ? Goodbye.Thanks : Goodbye.None;
                if (says > most) most = says;
                return;
            }
            foreach (var (phrase, part) in Phrases)
            {
                if (most == Goodbye.Farewell) return;
                if (at + phrase.Length > words.Length || !words.AsSpan(at, phrase.Length).SequenceEqual(phrase)) continue;
                parts.Add(part);
                From(at + phrase.Length);
                parts.RemoveAt(parts.Count - 1);
            }
        }
    }

    private static IEnumerable<(string[] Words, Part Part)> Those(string kind, Part part) => All.Values.SelectMany(l => l[kind]).Select(p => (Split(p), part));

    private static string[] Split(string? text) => [.. Letters.Words(text).Select(w => Letters.Fold(w.Text))];

    private static Dictionary<string, Dictionary<string, string[]>> Load()
    {
        using var file = typeof(Goodbyes).Assembly.GetManifestResourceStream("goodbyes.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Dictionary<string, string[]>>>(file)!;
    }
}
