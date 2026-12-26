using System.Collections.Concurrent;
using System.Text.RegularExpressions;

namespace Windfall.Core.Languages;

/// <summary>
/// What was said, the way somebody would have written it: without "um", without the word that was begun twice, and without what they took back with "scratch that". It is done
/// here, at once and without any AI, so it only touches what cannot be meant. Whoever wants it written better can ask for that.
/// </summary>
public static class DictatedText
{
    /// <param name="Fillers">Sounds that are no words in that language. "Um" is one in English, and "one" in Portuguese.</param>
    /// <param name="Twice">Words that are never right twice in a row. "That that" and "nous nous" are.</param>
    /// <param name="TakeBack">Said as a sentence of its own, it takes back the one before.</param>
    private sealed record Habits(string Fillers, string Twice, string? TakeBack = null);

    // Sounds that are no word anywhere.
    private const string Everywhere = "uhm umm uhh ehm erm ähm öhm øhm euh hmm";

    private static readonly Dictionary<string, Habits> All = new(StringComparer.Ordinal)
    {
        ["en"] = new("um uh er", "the an i to of and we but if they with from i'm it's", "scratch that|strike that"),
        ["sv"] = new("öh äh eh hm", "jag och att vi en men med till på", "stryk det|stryk det där"),
        ["no"] = new("øh æh eh hm", "jeg og å vi en men med til på", "stryk det"),
        ["da"] = new("øh æh eh hm", "jeg og at vi en men med til på", "slet det|stryg det"),
        ["de"] = new("äh öh hm", "ich und ein eine zu wir mit aber", "streich das|streiche das"),
        ["nl"] = new("eh uh hm", "ik en het een we wij maar met", "schrap dat"),
        ["fr"] = new("heu hum", "je et le la les un une de mais avec", "efface ça|raye ça"),
        ["es"] = new("ehh mmm", "yo y el un una de pero con", "borra eso|tacha eso"),
        ["it"] = new("ehh mmm", "io e il un una di ma con", "cancella questo|cancella quello"),
        ["pt"] = new("hum hã", "eu e um uma de mas com", "apaga isso|risca isso"),
        ["fi"] = new("öö ööh öh", "minä ja että mutta me", "pyyhi se"),
        ["pl"] = new("yyy eee hm", "ja i że ale my", "skreśl to")
    };

    private static readonly ConcurrentDictionary<string, (Regex Filler, Regex Twice, Regex? TakeBack)> Made = new(StringComparer.Ordinal);

    /// <param name="language">The one it was said in, as a two-letter code.</param>
    /// <returns>Empty when nothing is left of it.</returns>
    public static string Tidy(string? spoken, string language)
    {
        var text = spoken?.Trim() ?? "";
        if (text.Length == 0) return text;
        var (filler, twice, takeBack) = Made.GetOrAdd(All.ContainsKey(language) ? language : "", Make);
        var tidy = text;
        if (takeBack is not null)
            // One at a time, the first one first: what is taken back can itself have come instead of something.
            while (takeBack.Match(tidy) is { Success: true } back)
                tidy = $"{UpToTheSentenceBefore(tidy[..back.Index])} {Begins}{tidy[(back.Index + back.Length)..]}";
        var said = tidy;
        tidy = filler.Replace(tidy, gone =>
        {
            var before = said.AsSpan(0, gone.Index).TrimEnd();
            if (before.IsEmpty || before[^1] is '.' or '!' or '?' or '…' or Begins) return $" {(char.IsUpper(gone.Groups["sound"].Value[0]) ? Begins : ' ')}";
            // Of the commas around it one stays, for it may be a list: "apples, um, pears".
            return gone.Value.Contains(',') ? ", " : " ";
        });
        tidy = twice.Replace(tidy, "${word}");
        if (tidy == text) return text;
        // What the sentence begins with now has the capital letter of what is gone.
        tidy = Regex.Replace(tidy, $@"{Begins}[\s,;]*(\p{{L}}?)", m => m.Groups[1].Value.ToUpperInvariant());
        tidy = Regex.Replace(Regex.Replace(tidy, @"[\s,]+([.!?…])|\s+([,;:])", "$1$2"), @"\s{2,}", " ").Trim().TrimStart(',', ';').TrimStart();
        // Nothing but a full stop is nothing.
        return tidy.Any(char.IsLetterOrDigit) ? tidy : "";
    }

    // Stands where a sentence has lost its first word, until the next one has got its capital letter.
    private const char Begins = '\u0001';

    private static string UpToTheSentenceBefore(string text)
    {
        var end = text.TrimEnd().TrimEnd('.', '!', '?', '…', ',', ';', ':');
        return end.LastIndexOfAny(['.', '!', '?', '…']) is >= 0 and var last ? end[..(last + 1)] : "";
    }

    private static (Regex Filler, Regex Twice, Regex? TakeBack) Make(string language)
    {
        var habits = All.GetValueOrDefault(language);
        var fillers = string.Join('|', $"{Everywhere} {habits?.Fillers}".Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(Regex.Escape));
        var twice = string.Join('|', (habits?.Twice ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(w => Regex.Escape(w).Replace("'", "['’]")));
        const RegexOptions how = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
        return (
            // One in capitals is a name, such as ER.
            new Regex($@",?\s*(?<![\p{{L}}\p{{N}}'’\-])(?-i:(?!\p{{Lu}}{{2}}))(?<sound>{fillers})(?:[,\s]+(?:{fillers}))*(?![\p{{L}}\p{{N}}'’\-]),?", how),
            new Regex(twice.Length == 0 ? "(?!)" : $@"(?<![\p{{L}}\p{{N}}'’\-])(?<word>{twice})(?:,?\s+\k<word>)+(?![\p{{L}}\p{{N}}'’\-])", how),
            habits?.TakeBack is { } back ? new Regex($@"(?<=^|[.,!?;…]\s*)(?:{back})(?=\s*(?:[.,!?;…]|$))[.,!?;…]*", how) : null);
    }
}
