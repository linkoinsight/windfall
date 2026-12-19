using System.Globalization;
using System.Text;

namespace Windfall.Core.Languages;

/// <summary>One word as it was heard, and where it stands in the text it came from.</summary>
public readonly record struct SpokenWord(string Text, int Start, int End);

/// <summary>Compares words the way they sound rather than the way they happen to be spelled.</summary>
public static class Letters
{
    /// <summary>The words of a text in lower case, without punctuation. "don't" is one word.</summary>
    public static IReadOnlyList<SpokenWord> Words(string? text)
    {
        var words = new List<SpokenWord>();
        if (string.IsNullOrEmpty(text)) return words;

        var word = new StringBuilder();
        var start = 0;
        for (var i = 0; i <= text.Length; i++)
        {
            var c = i < text.Length ? text[i] : ' ';
            if (char.IsLetterOrDigit(c) || CharUnicodeInfo.GetUnicodeCategory(c) == UnicodeCategory.NonSpacingMark)
            {
                if (word.Length == 0) start = i;
                word.Append(char.ToLowerInvariant(c));
            }
            else if (c is '\'' or '’' && word.Length > 0 && i + 1 < text.Length && char.IsLetterOrDigit(text[i + 1]))
            {
                // An apostrophe inside a word.
            }
            else if (word.Length > 0)
            {
                words.Add(new SpokenWord(word.ToString().Normalize(NormalizationForm.FormC), start, i));
                word.Clear();
            }
        }
        return words;
    }

    public static string Plain(string? text) => string.Join(' ', Words(text).Select(w => w.Text));

    /// <summary>The text without accents: "Sänk" and "senk" still differ, "sänk" and "sank" do not.</summary>
    public static string Fold(string text)
    {
        var sb = new StringBuilder(text.Length);
        foreach (var c in text.ToLowerInvariant().Normalize(NormalizationForm.FormD))
        {
            if (CharUnicodeInfo.GetUnicodeCategory(c) == UnicodeCategory.NonSpacingMark) continue;
            sb.Append(c switch { 'ø' => 'o', 'đ' => 'd', 'ł' => 'l', 'ß' => 's', 'ħ' => 'h', 'ı' => 'i', 'ς' => 'σ', _ => c });
        }
        return sb.ToString().Replace("æ", "a");
    }

    /// <summary>The least number of letters to add, drop or change to turn one text into the other, or more than <paramref name="most"/>.</summary>
    public static int Distance(string a, string b, int most = int.MaxValue - 1)
    {
        if (Math.Abs(a.Length - b.Length) > most) return most + 1;
        var previous = new int[b.Length + 1];
        var current = new int[b.Length + 1];
        for (var j = 0; j <= b.Length; j++) previous[j] = j;
        for (var i = 1; i <= a.Length; i++)
        {
            current[0] = i;
            var best = i;
            for (var j = 1; j <= b.Length; j++)
            {
                current[j] = Math.Min(Math.Min(previous[j] + 1, current[j - 1] + 1), previous[j - 1] + (a[i - 1] == b[j - 1] ? 0 : 1));
                best = Math.Min(best, current[j]);
            }
            if (best > most) return most + 1;
            (previous, current) = (current, previous);
        }
        return previous[b.Length];
    }
}
