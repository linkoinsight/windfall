using System.Security.Cryptography;

namespace Windfall.Core.Languages;

/// <summary>
/// What is serious can be said yes to with a number that stands beside the question and is new each time. Anybody can say "yes", in a film or in a call. Only whoever sees the
/// question can say "yes, 47".
/// </summary>
public sealed class SaidNumber
{
    private const int From = 21, To = 99;

    private readonly Dictionary<string, int> _numbers = new(StringComparer.Ordinal);

    public int Number { get; }

    /// <param name="spell">How a number is said, for each of the languages they may answer in.</param>
    /// <param name="shown">What stands in the question. A number in it could be said for another reason.</param>
    public SaidNumber(IEnumerable<Func<int, string?>> spell, string? shown = null, int? last = null, Func<int, int>? pick = null)
    {
        foreach (var said in spell.ToArray())
            for (var n = 1; n <= To; n++)
                if (said(n) is { } word) _numbers.TryAdd(Joined(Goodbyes.Split(word)), n);
        for (var n = 1; n <= To; n++) _numbers.TryAdd(n.ToString(System.Globalization.CultureInfo.InvariantCulture), n);

        // Forty is easily heard for fourteen, and 44 for 40 and 4.
        var usable = Enumerable.Range(From, To - From + 1).Where(n => n % 10 != 0 && n % 11 != 0 && n != last && shown?.Contains(n.ToString(System.Globalization.CultureInfo.InvariantCulture), StringComparison.Ordinal) != true).ToArray();
        Number = usable.Length == 0 ? 47 : usable[(pick ?? RandomNumberGenerator.GetInt32)(usable.Length)];
    }

    /// <summary>The number in what was said, when all the rest of it is a yes or nothing: "47", "yes, forty-seven", "delete it, 47 please".</summary>
    /// <param name="button">What the button that goes ahead says.</param>
    public int? In(string? said, string? button = null, IEnumerable<string>? languages = null)
    {
        var words = Goodbyes.Split(said);
        if (words.Length is 0 or > 12) return null;
        // The longest that is a number: "forty-seven" is not 40 and something else.
        for (var length = Math.Min(words.Length, 6); length > 0; length--)
            for (var at = 0; at + length <= words.Length; at++)
                if (_numbers.TryGetValue(Joined(words.AsSpan(at, length)), out var number))
                    return IsYesOrNothing([.. words[..at], .. words[(at + length)..]], button, languages) ? number : null;
        return null;
    }

    private static bool IsYesOrNothing(string[] rest, string? button, IEnumerable<string>? languages)
    {
        var label = Goodbyes.Split(button);
        for (var at = 0; label.Length > 0 && at + label.Length <= rest.Length; at++)
            if (rest.AsSpan(at, label.Length).SequenceEqual(label)) { rest = [.. rest[..at], .. rest[(at + label.Length)..]]; break; }
        return rest.Length == 0 || YesOrNo.Read(string.Join(' ', rest), null, languages) == true || YesOrNo.IsOnlyPolite(rest, languages);
    }

    // "Forty-seven" and "forty seven", "fyrtiosju" and "fyrtio sju". Windows marks where a long word may be broken, and that divides it too.
    private static string Joined(ReadOnlySpan<string> words) => string.Concat(words.ToArray());
}
