using System.Collections.Concurrent;
using System.Text.RegularExpressions;

namespace Windfall.Core.Languages;

/// <summary>
/// What was said, the way somebody would have written it: without "um", without the word that was begun twice, and without what they took back with "scratch that". It is done
/// here, at once and without any AI, so it only touches what cannot be meant. Whoever wants it written better can ask for that.
/// </summary>
public static partial class DictatedText
{
    /// <param name="Fillers">Sounds that are no words in that language. "Um" is one in English, and "one" in Portuguese.</param>
    /// <param name="Twice">Words that are never right twice in a row. "That that" and "nous nous" are, and so is what belongs to the word before it: "slå på på måndag".</param>
    /// <param name="AlsoWithComma">Those of them that are not right with a comma between them either. "Det är jag, jag kommer" is.</param>
    /// <param name="TakeBack">It takes back the sentence before, or as much of it as is said anew: "on Saturday, scratch that, on Sunday".</param>
    private sealed record Habits(string Fillers, string Twice, string AlsoWithComma, string? TakeBack = null);

    // Sounds that are no word anywhere.
    private const string Everywhere = "uhm umm uhh ehm erm ähm öhm øhm euh hmm";

    private static readonly Dictionary<string, Habits> All = new(StringComparer.Ordinal)
    {
        ["en"] = new("um uh er", "the an i and but i'm it's to of we if they", "the an i and but i'm it's", "scratch that|strike that"),
        ["sv"] = new("öh äh eh hm", "och att men jag vi en", "och att men", "stryk det där|stryk det"),
        ["no"] = new("øh æh eh hm", "og å men jeg vi en", "og å men", "stryk det"),
        ["da"] = new("øh æh eh hm", "og at men jeg vi en", "og at men", "slet det|stryg det"),
        ["de"] = new("äh öh hm", "und ich ein eine wir", "und", "streich das|streiche das"),
        ["nl"] = new("eh uh hm", "en ik een we wij", "en", "schrap dat"),
        ["fr"] = new("heu hum", "je et mais le les un une avec", "je et mais", "efface ça|raye ça"),
        ["es"] = new("ehh mmm", "y el pero yo un una con", "y el pero", "borra eso|tacha eso"),
        ["it"] = new("ehh mmm", "e il ma io un una con", "e il", "cancella questo|cancella quello"),
        ["pt"] = new("hum hã", "e mas eu um uma com", "e mas", "apaga isso|risca isso"),
        ["fi"] = new("öö ööh öh", "ja että mutta minä me", "ja että mutta", "pyyhi se"),
        ["pl"] = new("yyy eee hm", "i że ja my", "i że", "skreśl to")
    };

    private static readonly ConcurrentDictionary<(string Language, string Sounds), (Regex Filler, Regex Twice, Regex? TakeBack)> Made = new();

    /// <param name="language">The one it was said in, as a two-letter code.</param>
    /// <param name="theirs">Those they have in Windows, as Windows writes them: "de-DE".</param>
    /// <returns>Empty when nothing is left of it.</returns>
    public static string Tidy(string? spoken, string language, IReadOnlyCollection<string> theirs)
    {
        var text = spoken?.Trim() ?? "";
        if (text.Length == 0) return text;
        var sounds = All.GetValueOrDefault(language)?.Fillers ?? "";
        var (tidy, isTakenBack) = Tidied(text, language, sounds);
        // English is also what it is taken for when nobody can tell. Whoever has one of those languages as well has to have said something that is English and nothing else.
        if (language != "en") return tidy;
        var known = theirs.Select(SpokenLanguage.Normalize).ToHashSet(StringComparer.Ordinal);
        // Somebody who says "scratch that" speaks English, also when nothing is left of it.
        if (!WordsElsewhere.Any(IsOneOfTheirs) || isTakenBack || tidy.Length > 0 && known.All(l => SpokenLanguage.Detect(tidy, l) == "en")) return tidy;
        return Tidied(text, language, string.Join(' ', sounds.Split(' ').Except(WordsElsewhere.Where(IsOneOfTheirs).Select(w => w.Sound)))).Text;

        bool IsOneOfTheirs((string Sound, string In) word) => word.In.Split(' ').Any(known.Contains);
    }

    // "Um acht", "Er hat Zeit", "Det er bra", "Er is koffie", "Jag ser er".
    private static readonly (string Sound, string In)[] WordsElsewhere = [("um", "de pt"), ("er", "de nl sv no da")];

    private static (string Text, bool IsTakenBack) Tidied(string text, string language, string sounds)
    {
        var (filler, twice, takeBack) = Made.GetOrAdd((language, sounds), Make);
        var said = text;
        var tidy = filler.Replace(text, gone =>
        {
            var before = said.AsSpan(0, gone.Index).TrimEnd();
            if (before.IsEmpty || before[^1] is '.' or '!' or '?' or '…' or Begins) return $" {(char.IsUpper(gone.Groups["sound"].Value[0]) ? Begins : ' ')}";
            // Of the commas around it one stays, for it may be a list: "apples, um, pears".
            return $"{(gone.Value.Contains(',') ? ", " : " ")}{gone.Groups["end"].Value}";
        });
        tidy = twice.Replace(tidy, "${word}");
        var all = tidy;
        if (takeBack is not null) tidy = WithoutWhatWasTakenBack(tidy, takeBack);
        var isTakenBack = tidy != all;
        if (tidy == text) return (text, false);
        // What the sentence begins with now has the capital letter of what is gone.
        tidy = Regex.Replace(tidy, $@"{Begins}[\s,;]*(\p{{L}}?)", m => m.Groups[1].Value.ToUpperInvariant());
        tidy = Regex.Replace(Regex.Replace(tidy, @"[\s,]+([.!?…])|\s+([,;:])", "$1$2"), @"\s{2,}", " ").Trim().TrimStart(',', ';').TrimStart();
        // Nothing but a full stop is nothing.
        return (tidy.Any(char.IsLetterOrDigit) ? tidy : "", isTakenBack);
    }

    // What a day, a time, a place or somebody is said anew with, and how a time is said.
    private static readonly HashSet<string> SaidAnew = new("on at in to for from by with until before after".Split(' '), StringComparer.Ordinal);
    private static readonly HashSet<string> Times = new(("one two three four five six seven eight nine ten eleven twelve fifteen twenty thirty forty fifty half quarter past o'clock o’clock am pm noon midnight " +
        "today tomorrow").Split(' '), StringComparer.Ordinal);

    /// <summary>
    /// Whether "scratch that" takes something back though nothing parts it from what comes before. Somebody may as well be talking of a cat, and what is taken out of their text by mistake is worse than
    /// what is left in, so it is only this: a name, a day or a time that is said anew, "on Saturday scratch that on Sunday".
    /// </summary>
    /// <param name="gone">What was said after the word that is said again.</param>
    /// <param name="rest">What comes after "scratch that", from that word on.</param>
    private static bool IsSaidAnew(string word, string gone, string rest)
    {
        var said = gone.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        return SaidAnew.Contains(word) && said.Length is >= 1 and <= 4 && said.All(IsNameOrTime) && IsNameOrTime(FirstWord().Match(rest[word.Length..].TrimStart()).Value);
    }

    // "I" and "I'll" are nobody's name, and what comes after a comma is no part of it.
    private static bool IsNameOrTime(string said) => said.Length > 0 && !said.EndsWith(',') &&
        (char.IsDigit(said[0]) || said.Length > 1 && char.IsUpper(said[0]) && !(said[0] == 'I' && said[1] is '\'' or '’') || Times.Contains(said));

    /// <summary>
    /// Where the words begin that are said anew from the beginning: "I'll bring the cake on Saturday. Scratch that I'll bring the cake on Sunday". Nobody says the same words twice in a row for nothing,
    /// so three of them are enough, and two before a name, a day or a time: "Meet at five". Where nothing parts "scratch that" from what comes before, it always takes the name, the day or the time.
    /// </summary>
    /// <returns>Less than zero when it does not say the same again, or nothing else after it.</returns>
    private static int SaidAgainFrom(string sentence, string rest, bool isInOneBreath)
    {
        var said = Word().Matches(sentence);
        var anew = Word().Matches(rest);
        if (anew.Count == 0 || anew[0].Index > 0) return -1;
        var (from, most) = (-1, 1);
        for (var i = said.Count - 2; i >= 0; i--)
        {
            var same = 0;
            while (i + same < said.Count && same < anew.Count && string.Equals(said[i + same].Value.Replace('’', '\''), anew[same].Value.Replace('’', '\''), StringComparison.OrdinalIgnoreCase)) same++;
            if (same <= most || i + same == said.Count || (same < 3 || isInOneBreath) && !said.Skip(i + same).All(w => IsNameOrTime(w.Value))) continue;
            (from, most) = (said[i].Index, same);
        }
        return from;
    }

    // Stands where a sentence has lost its first word, until the next one has got its capital letter.
    private const char Begins = '\u0001';

    private static string WithoutWhatWasTakenBack(string text, Regex takeBack)
    {
        // One at a time, the first one first: what is taken back can itself have come instead of something.
        for (var from = 0; takeBack.Match(text, from) is { Success: true } back;)
        {
            var end = text[..back.Index].TrimEnd(' ', '\n', '\r', '\t', '\u00A0', '.', '!', '?', '…', ',', ';', ':', Begins);
            var (sentence, rest) = (end.LastIndexOfAny(['.', '!', '?', '…']) + 1, text[(back.Index + back.Length)..].TrimStart());
            // What goes on with a word of the sentence before comes instead of that word and what followed it. What begins anew comes instead of all of it.
            var word = FirstWord().Match(rest).Value;
            var isInOneBreath = back.Groups["breath"].Success;
            if (SaidAgainFrom(end[sentence..], rest, isInOneBreath) is >= 0 and var begins)
            {
                // Its first letter stays as it was: "Hi Emma, can you come on Monday. Scratch that. Can you come on Tuesday."
                var before = end[..(sentence + begins)];
                text = $"{before}{(before.AsSpan(sentence).Trim().IsEmpty ? $" {Begins}" : "")}{end[sentence + begins]}{rest[1..]}";
                from = 0;
                continue;
            }
            // Where nothing parts the two, a longer word is more likely what is to be scratched: "strike that clause".
            var again = word.Length > 0 && char.IsLower(word[0]) && (back.Groups["end"].Success || isInOneBreath || word.Length <= 3)
                ? Regex.Match(end[sentence..], $@"(?<![\p{{L}}\p{{N}}'’\-]){Regex.Escape(word)}(?![\p{{L}}\p{{N}}'’\-])", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.RightToLeft)
                : Match.Empty;
            // Nothing after it says that it was meant: "scratch that itch".
            if (isInOneBreath ? !again.Success || !IsSaidAnew(word, end[(sentence + again.Index + again.Length)..], rest) : !again.Success && !back.Groups["end"].Success) { from = back.Index + back.Length; continue; }
            var kept = again.Success ? end[sentence..(sentence + again.Index)] : "";
            text = $"{end[..sentence]}{(kept.Trim().Length > 0 ? kept : $" {Begins}")}{rest}";
            from = 0;
        }
        return text;
    }

    [GeneratedRegex(@"^[\p{L}\p{N}'’\-]+")]
    private static partial Regex FirstWord();

    [GeneratedRegex(@"[\p{L}\p{N}'’\-]+")]
    private static partial Regex Word();

    private static (Regex Filler, Regex Twice, Regex? TakeBack) Make((string Language, string Sounds) of)
    {
        var habits = All.GetValueOrDefault(of.Language);
        var fillers = string.Join('|', $"{Everywhere} {of.Sounds}".Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(Regex.Escape));
        static string Any(string? words) => string.Join('|', (words ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(w => Regex.Escape(w).Replace("'", "['’]")));
        const RegexOptions how = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
        return (
            // One in capitals is a name, such as ER.
            new Regex($@",?\s*(?<![\p{{L}}\p{{N}}'’\-])(?-i:(?!\p{{Lu}}{{2}}))(?<sound>{fillers})(?:[,\s]+(?:{fillers}))*(?![\p{{L}}\p{{N}}'’\-])(?:,|(?<end>[.!?…]+))?", how),
            new Regex(habits is null ? "(?!)" : $@"(?<![\p{{L}}\p{{N}}'’\-])(?:(?<word>{Any(habits.AlsoWithComma)})(?:,?\s+\k<word>)+|(?<word>{Any(habits.Twice)})(?:\s+\k<word>)+)(?![\p{{L}}\p{{N}}'’\-])", how),
            // A sentence of its own is also one that has the capital letter and not the full stop before it.
            habits?.TakeBack is { } back ? new Regex($@"(?:(?<=^|[.,!?;…{Begins}]\s*)(?:{back})|(?<=\s)(?-i:{string.Join('|', back.Split('|').Select(b => $"{char.ToUpperInvariant(b[0])}{b[1..]}"))}))(?:(?<end>(?:\s*[.,!?;…])+|\s*$)|(?=\s)){(of.Language == "en" ? @"|(?<breath>(?<=[\p{L}\p{N}]\s+)scratch that(?:,(?=\s)|(?=\s)))" : "")}", how) : null);
    }
}
