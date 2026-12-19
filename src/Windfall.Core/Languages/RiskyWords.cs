using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>
/// Words on buttons and fields in the European languages that are not written out in RiskLexicon (risky.json).
/// The "consequence" entries are patterns; everything else is plain words.
/// </summary>
internal static class RiskyWords
{
    private static readonly Dictionary<string, Dictionary<string, string[]>> All = Load();

    public static IEnumerable<string> Languages => All.Keys;

    public static string[] Of(string kind) => [.. All.Values.SelectMany(l => l.GetValueOrDefault(kind, []))
        // Greek drops its accents in capitals: "ΔΙΑΓΡΑΦΗ" is "διαγραφή".
        .SelectMany(w => w.Any(c => c is >= 'Ͱ' and <= 'Ͽ') ? new[] { w, Letters.Fold(w) } : [w]).Distinct()];

    private static Dictionary<string, Dictionary<string, string[]>> Load()
    {
        using var file = typeof(RiskyWords).Assembly.GetManifestResourceStream("risky.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Dictionary<string, string[]>>>(file)!;
    }
}
