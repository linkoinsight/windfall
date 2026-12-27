using System.Text.Json;
using System.Text.RegularExpressions;

namespace Windfall.Core.Languages;

/// <summary>
/// Everyday commands in the languages the speech engine understands (spoken.json), turned into the English ones the rest of
/// Windfall knows: "öppna Spotify" becomes "open Spotify" and "stäng fliken" becomes "close tab". Nothing leaves the computer.
/// </summary>
public static class SpokenCommands
{
    public const string Stop = "stop", Sleep = "sleep", Done = "done", Hide = "hide", Rename = "rename";

    /// <summary>What was done just now, whoever did it, and what Windfall did last to the user's files.</summary>
    public const string UndoThat = "undo that", UndoLast = "undo the last job";

    private sealed record Language(
        string[] Polite, string[] And, string[] Unfinished, string[] Open, string[]? OpenEnd, string[] Switch, string[] Click, string[] Type, string[] Search,
        Dictionary<string, string[]> Say, string[]? NotVerb = null, string[]? SaveAs = null, string[]? Background = null,
        string[]? Dictate = null, string[]? DictateStart = null, string[]? DictateStop = null);

    private static readonly IReadOnlyDictionary<string, Language> All = Load();

    // What may follow a verb is anything, so these are not looked for among the whole sentences.
    private static readonly (string Phrase, string Folded, string Meaning)[] Sentences = All.Values
        .SelectMany(l => l.Say.Where(s => s.Key != Rename).SelectMany(s => s.Value.Select(p => (Letters.Plain(p), s.Key))))
        .Concat(All.Values.SelectMany(l => l.Say.Keys).Where(k => k is not (Rename or Sleep or Done or Hide)).Select(k => (k, k)))
        .Distinct().Select(p => (p.Item1, Letters.Fold(p.Item1), p.Item2)).ToArray();
    private static readonly ILookup<string, string> Exact = Sentences.ToLookup(s => s.Phrase, s => s.Meaning);
    private static readonly ILookup<string, string> Folded = Sentences.ToLookup(s => s.Folded, s => s.Meaning);

    private static readonly string[][] Polite = Phrases(l => l.Polite);
    private static readonly string[][] Thanks = [.. Polite, .. new[] { "tack", "takk", "tak", "thanks", "thank you", "danke", "merci", "gracias", "obrigado", "grazie", "kiitos", "dziękuję", "bedankt" }.Select(Split)];
    private static readonly string[][] And = Phrases(l => l.And);
    private static readonly (string[] Verb, string English)[] Verbs = ((Func<Language, string[]>, string)[])
        [(l => l.Open, "open"), (l => l.Switch, "go to"), (l => l.Click, "click"), (l => l.Type, "type"), (l => l.Search, "search google for")] is var kinds
        ? kinds.SelectMany(k => Phrases(k.Item1).Select(v => (v, k.Item2))).OrderByDescending(v => v.v.Length).ToArray()
        : [];
    private static readonly string[][] OpenEnd = Phrases(l => l.OpenEnd ?? []);
    private static readonly string[][] NotVerbs = Phrases(l => l.NotVerb ?? []);
    private static readonly string[][] TypeVerbs = Phrases(l => l.Type);
    private static readonly string[][] DictateVerbs = Phrases(l => l.Dictate ?? []);
    private static readonly string[][] DictateStartPhrases = Phrases(l => l.DictateStart ?? []);
    private static readonly HashSet<string> DictateStops = All.Values.SelectMany(l => l.DictateStop ?? []).Select(p => Letters.Fold(Letters.Plain(p))).ToHashSet(StringComparer.Ordinal);
    private static readonly string[][] PressEnter = Phrases(l => l.Say.GetValueOrDefault("press enter", []));
    private static readonly string[][] Renames = Phrases(l => l.Say.GetValueOrDefault(Rename, []));
    private static readonly string[][] SaveAs = Phrases(l => l.SaveAs ?? []);
    private static readonly string[][] Background = Phrases(l => l.Background ?? []);
    private static readonly HashSet<string> Unfinished = All.Values.SelectMany(l => l.Unfinished).ToHashSet(StringComparer.OrdinalIgnoreCase);

    internal static IEnumerable<string> Saying(string meaning, string language) => All.TryGetValue(language, out var l) ? l.Say.GetValueOrDefault(meaning, []) : [];

    /// <summary>The languages with everyday commands of their own, as two-letter codes.</summary>
    public static IEnumerable<string> Languages => All.Keys;

    // What the small English speech model makes of "undo that" about one time in ten (ten voices, 27 December 2026).
    private const string UndoThatHeardAs = "under that";
    // What people say first when they change their minds. The speech model often writes no comma after it. Not "no" or "non": in Spanish and Italian that is "do not".
    private static readonly HashSet<string> SecondThoughts = new(StringComparer.Ordinal) { "actually", "hm", "hmm", "um", "uh", "oh", "ah", "wait", "ok", "okay", "oops", "sorry", "well", "nej", "nä", "oj", "hoppsan", "vänta", "nein", "nee", "nei" };
    // One or two letters from "undo" in their language, and something else: "ändra det" is change it, and "no deshacer eso" is do not.
    private static readonly HashSet<string> NotUndo = new(StringComparer.Ordinal) { "redo", "ändra", "no", "non" };

    /// <summary>Whether they want something undone, and what. "Hm, undo that" and "Nej, ångra det" are taken for it too.</summary>
    /// <returns>Not sure where the words may have been heard wrong: then it is only meant when there is something to undo.</returns>
    public static (string? What, bool IsSure) WhatToUndo(string? transcript)
    {
        if (string.IsNullOrWhiteSpace(transcript)) return (null, false);
        if (Whole(transcript) is { What: not null } all) return all;
        // What comes first is three words at the most: with a pause after them, or all of them some of those above.
        var (words, isSecondThought) = (Letters.Words(transcript), true);
        for (var first = 1; first <= 3 && first < words.Count; first++)
        {
            var end = words[first - 1].End;
            isSecondThought &= SecondThoughts.Contains(words[first - 1].Text);
            if ((isSecondThought || transcript.IndexOfAny([',', '.', '!', ';'], end, words[first].Start - end) >= 0) && Whole(transcript[end..]) is { What: not null } its) return its;
        }
        return (null, false);

        static (string? What, bool IsSure) Whole(string said) => Meaning(said) is { } what and (UndoThat or UndoLast) ? (what, true) :
            string.Join(' ', WithoutCourtesy(Letters.Words(said)).Select(w => w.Text)) == UndoThatHeardAs ? (UndoThat, false) : (null, false);
    }

    /// <summary>What a whole sentence means, such as "stop" for "avbryt", or null when it is none of the everyday ones.</summary>
    /// <param name="strict">True where a word that merely sounds alike must not count.</param>
    public static string? Meaning(string? transcript, bool strict = false)
    {
        var words = WithoutCourtesy(Letters.Words(transcript));
        return SentenceMeaning(string.Join(' ', words.Select(w => w.Text)), strict) ??
               // "Goodbye" and "thanks that's all" are sentences of their own, courtesy and all.
               SentenceMeaning(Letters.Plain(transcript), strict);
    }

    private static string? SentenceMeaning(string said, bool strict)
    {
        if (said.Length == 0) return null;
        if (Only(Exact[said]) is { } exact) return exact;
        var folded = Letters.Fold(said);
        if (Only(Folded[folded]) is { } sameLetters) return sameLetters;
        if (strict || folded.Length < 8) return null;

        // A letter or two heard wrong in a longer phrase, as long as no other phrase is nearly as close.
        var most = folded.Length / 8;
        if (most > 2) most = 2;
        var isNoUndo = NotUndo.Contains(said.Split(' ')[0]);
        var near = Sentences.Where(s => !isNoUndo || s.Meaning is not (UndoThat or UndoLast)).Select(s => (s.Meaning, Distance: Letters.Distance(folded, s.Folded, most + 1))).Where(s => s.Distance <= most + 1).ToArray();
        if (near.Length == 0) return null;
        var best = near.Min(s => s.Distance);
        return best <= most ? Only(near.Where(s => s.Distance <= best + 1).Select(s => s.Meaning)) : null;

        static string? Only(IEnumerable<string> meanings) => meanings.Distinct().ToArray() is [var one] ? one : null;
    }

    /// <summary>The English command a sentence stands for, or null when it is not an everyday command in any of the languages.</summary>
    public static string? ToEnglish(string? transcript)
    {
        if (string.IsNullOrWhiteSpace(transcript)) return null;
        if (Meaning(transcript) is { } whole)
            return whole is Stop or Sleep or Done or Hide ? null : whole;

        var words = WithoutCourtesy(Letters.Words(transcript));
        if (FindVerb(words) is var (length, english))
        {
            var rest = words.Skip(length).ToArray();
            return english switch
            {
                "open" when Compound(rest, TypeVerbs) is { } c => $"open {Text(rest[..c.Before])} and type {Text(rest[c.After..])}",
                "type" when Compound(rest, PressEnter) is { } c && c.After == rest.Length => $"type {Text(rest[..c.Before])} and press enter",
                "search google for" when rest.Length > 2 && rest[^1].Text == "youtube" && rest[^2].Text.Length <= 4 => $"search youtube for {Text(rest[..^2])}",
                "search google for" when rest.Length > 2 && rest[^1].Text == "google" && rest[^2].Text.Length <= 4 => $"{english} {Text(rest[..^2])}",
                _ => $"{english} {Text(rest)}"
            };
        }

        foreach (var verb in OpenEnd)
            if (words.Count > verb.Length && StartsWith(words, words.Count - verb.Length, verb))
                return $"open {Text([.. words.Take(words.Count - verb.Length)])}";
        return null;

        // As it was said, capital letters and punctuation in between included.
        string Text(SpokenWord[] part) => transcript[part[0].Start..part[^1].End];

        static (int Before, int After)? Compound(SpokenWord[] rest, string[][] second)
        {
            for (var i = 1; i < rest.Length; i++)
                foreach (var and in And)
                    if (StartsWith(rest, i, and))
                        foreach (var verb in second)
                            if (StartsWith(rest, i + and.Length, verb) && (second != TypeVerbs || i + and.Length + verb.Length < rest.Length))
                                return (i, i + and.Length + verb.Length);
            return null;
        }
    }

    private static (int Length, string English)? FindVerb(IReadOnlyList<SpokenWord> words)
    {
        // "Google Chrome has crashed", "cerca de aquí": a name or another language's word, not something to do.
        if (NotVerbs.Any(n => StartsWith(words, 0, n))) return null;
        foreach (var (verb, english) in Verbs)
            if (words.Count > verb.Length && StartsWith(words, 0, verb)) return (verb.Length, english);
        // "Bit till Excel" for "byt till Excel". One letter, and only in phrases long enough to be sure of.
        foreach (var (verb, english) in Verbs)
        {
            if (verb.Length < 2 || words.Count <= verb.Length) continue;
            var wanted = Letters.Fold(string.Join(' ', verb));
            if (wanted.Length >= 7 && Letters.Distance(Letters.Fold(string.Join(' ', words.Take(verb.Length).Select(w => w.Text))), wanted, 1) == 1) return (verb.Length, english);
        }
        return null;
    }

    /// <summary>The new name in "byt väckningsord till Jarvis", or null when the sentence asks for something else.</summary>
    public static string? NewWakePhrase(string? transcript) => After(Renames, transcript);

    /// <summary>The name in "save the routine as morning report", or null. "Save that as draft" can just as well be about the document in front, and is for the assistant to judge.</summary>
    public static string? RoutineName(string? transcript) => After(SaveAs, transcript);

    /// <summary>True when there is more to it than one thing to look for: another sentence, "and put the cheapest in a list", or more words than anybody types into a search box.</summary>
    /// <param name="language">The one the whole of it was said in.</param>
    public static bool GoesOn(string said, string language)
    {
        // "St. Petersburg" and "5 p.m. today" are not two sentences.
        if (Regex.IsMatch(said, @"[\p{L}\p{N}]{4,}[.!?:;]\s+\S")) return true;
        var words = Letters.Words(said);
        // Only the language it was said in: "a" and "in" are "and" in others.
        var and = All.GetValueOrDefault(language)?.And.Select(Split) ?? [];
        return words.Count > 20 || and.Any(a => Enumerable.Range(1, Math.Max(0, words.Count - a.Length - 2)).Any(at => StartsWith(words, at, a)));
    }

    /// <summary>True for "search for trains in the background", which is not to come up on the screen.</summary>
    public static bool AsksForBackground(string? transcript)
    {
        var words = Letters.Words(transcript);
        return Enumerable.Range(0, words.Count).Any(at => Background.Any(phrase => StartsWith(words, at, phrase)));
    }

    /// <summary>True for "dictate until I say stop" / "diktera tills jag säger stopp" in any spoken language, with optional initial text after a colon or comma.</summary>
    public static bool TryMatchStartDictation(string? transcript, out string? initialText)
    {
        initialText = null;
        if (string.IsNullOrWhiteSpace(transcript)) return false;
        var words = WithoutCourtesy(Letters.Words(transcript));
        if (words.Count == 0) return false;
        foreach (var phrase in DictateStartPhrases)
        {
            if (words.Count < phrase.Length || !StartsWithFolded(words, 0, phrase)) continue;
            if (words.Count == phrase.Length) return true;
            var gap = transcript[words[phrase.Length - 1].End..words[phrase.Length].Start];
            if (gap.IndexOfAny([':', ',']) >= 0)
            {
                var rest = TrimLiteral(transcript[words[phrase.Length].Start..]);
                initialText = rest.Length > 0 ? rest : null;
                return true;
            }
        }
        return false;
    }

    /// <summary>True for "stop dictating" / "sluta diktera" and equivalents in any spoken language.</summary>
    public static bool IsStopDictation(string? transcript)
    {
        var words = WithoutCourtesy(Letters.Words(transcript));
        if (words.Count == 0) return false;
        return DictateStops.Contains(Letters.Fold(string.Join(' ', words.Select(w => w.Text))));
    }

    /// <summary>
    /// Literal verbatim text to type offline without involving an assistant:
    /// either an explicit dictate verb in any language ("diktera Hej Anna") or a colon after any type verb ("skriv: ett mejl till Anna").
    /// Leaves ordinary requests without a colon ("skriv ett mejl till Anna") to the normal router and assistant.
    /// </summary>
    public static string? LiteralDictation(string? transcript)
    {
        if (string.IsNullOrWhiteSpace(transcript) || TryMatchStartDictation(transcript, out _)) return null;
        var words = WithoutCourtesy(Letters.Words(transcript));
        if (words.Count == 0) return null;

        foreach (var verb in DictateVerbs)
        {
            if (words.Count <= verb.Length || !StartsWithFolded(words, 0, verb)) continue;
            var text = TrimLiteral(transcript[words[verb.Length].Start..]);
            return text.Length > 0 ? text : null;
        }

        foreach (var verb in TypeVerbs)
        {
            if (words.Count <= verb.Length || !StartsWithFolded(words, 0, verb)) continue;
            var gap = transcript[words[verb.Length - 1].End..words[verb.Length].Start];
            if (!gap.Contains(':')) continue;
            var text = TrimLiteral(transcript[words[verb.Length].Start..]);
            return text.Length > 0 ? text : null;
        }

        return null;
    }

    /// <summary>Joins consecutive utterances in continuous dictation with natural spacing.</summary>
    public static string FormatDictationChunk(string spoken, bool isFirstChunk)
    {
        var text = spoken.Trim();
        if (text.Length == 0) return string.Empty;
        if (isFirstChunk) return text;
        return text[0] is '.' or ',' or '!' or '?' or ';' or ':' or ')' or ']' ? text : " " + text;
    }

    private static string TrimLiteral(string text)
    {
        var s = text.Trim();
        if (s.Length >= 2 && ((s[0] == '"' && s[^1] == '"') || (s[0] == '\'' && s[^1] == '\'')))
            s = s[1..^1].Trim();
        return s;
    }

    private static bool StartsWithFolded(IReadOnlyList<SpokenWord> words, int at, string[] phrase)
    {
        if (at < 0 || at + phrase.Length > words.Count) return false;
        for (var i = 0; i < phrase.Length; i++)
            if (Letters.Fold(words[at + i].Text) != Letters.Fold(phrase[i])) return false;
        return true;
    }

    private static string? After(string[][] beginnings, string? transcript)
    {
        var words = WithoutCourtesy(Letters.Words(transcript));
        foreach (var beginning in beginnings)
            if (words.Count > beginning.Length && StartsWith(words, 0, beginning))
                return transcript![words[beginning.Length].Start..words[^1].End];
        return null;
    }

    /// <summary>True when the last word shows that more is coming: "och", "und", "without a".</summary>
    public static bool LooksUnfinished(string? transcript) => Letters.Words(transcript) is [.., var last] && Unfinished.Contains(last.Text);

    private static IReadOnlyList<SpokenWord> WithoutCourtesy(IReadOnlyList<SpokenWord> words)
    {
        for (var again = true; again;)
        {
            again = false;
            foreach (var phrase in Polite)
                if (words.Count > phrase.Length && StartsWith(words, 0, phrase)) { words = [.. words.Skip(phrase.Length)]; again = true; break; }
            foreach (var phrase in Thanks)
                if (words.Count > phrase.Length && StartsWith(words, words.Count - phrase.Length, phrase)) { words = [.. words.Take(words.Count - phrase.Length)]; again = true; break; }
        }
        return words;
    }

    private static bool StartsWith(IReadOnlyList<SpokenWord> words, int at, string[] phrase)
    {
        if (at < 0 || at + phrase.Length > words.Count) return false;
        for (var i = 0; i < phrase.Length; i++)
            if (words[at + i].Text != phrase[i]) return false;
        return true;
    }

    private static string[] Split(string phrase) => [.. Letters.Words(phrase).Select(w => w.Text)];

    private static string[][] Phrases(Func<Language, string[]> which) =>
        [.. All.Values.SelectMany(which).Distinct().Select(Split).OrderByDescending(p => p.Length)];

    private static Dictionary<string, Language> Load()
    {
        using var file = typeof(SpokenCommands).Assembly.GetManifestResourceStream("spoken.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Language>>(file, new JsonSerializerOptions { PropertyNameCaseInsensitive = true })!;
    }
}
