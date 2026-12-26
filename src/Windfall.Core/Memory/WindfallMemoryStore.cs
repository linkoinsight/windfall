using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using Windfall.Core.Formatting;
using Windfall.Core.Safety;

namespace Windfall.Core.Memory;

public sealed partial record MemoryFact(
    string Key,
    string Value,
    DateTimeOffset UpdatedAtUtc)
{
    /// <summary>As it is kept: each on one line and no longer than there is room for, without marks that cannot be seen and could make it read as something else.</summary>
    public static MemoryFact Of(string key, string value, DateTimeOffset? at = null) => new(OneLine(key, WindfallMemoryStore.LongestKey), OneLine(value, WindfallMemoryStore.Longest), at ?? DateTimeOffset.UtcNow);

    internal static string OneLine(string text, int max) =>
        PlainWords.Short(string.Concat(text.Where(c => char.IsWhiteSpace(c) || char.GetUnicodeCategory(c) is not (UnicodeCategory.Format or UnicodeCategory.Control))).Replace('"', '”'), max);

    /// <summary>A word for a password or a code stands in it. So it does in "always pin new apps", and the user is asked.</summary>
    [JsonIgnore]
    public bool SpeaksOfSecret => SecretFields.IsSecretLabel(Key, null) || SecretFields.IsSecretLabel(Value, null);

    /// <summary>The number on a bank card, told from other long numbers by its last figure. It would go with every request, so it is never kept.</summary>
    [JsonIgnore]
    public bool HoldsCard => new[] { Key, Value }.SelectMany(t => CardNumber().Matches(t)).Any(m =>
        m.Value.Where(char.IsAsciiDigit).Reverse().Select((c, at) => (c - '0') * (at % 2 + 1)).Sum(f => f > 9 ? f - 9 : f) % 10 == 0);

    // Four by four, or as American Express has it. What stands after it, such as the month it ends, is left out.
    [GeneratedRegex(@"(?<!\d)(?:[2-6]\d{3}([ -]?)\d{4}\1\d{4}\1\d{4}|3[47]\d\d([ -]?)\d{6}\2\d{5})(?!\d)")]
    private static partial Regex CardNumber();

    /// <summary>For the user, who sees all that an assistant is told. The name is left out when the sentence says it already.</summary>
    [JsonIgnore]
    public string InWords
    {
        get
        {
            var words = Value.Contains(Key, StringComparison.OrdinalIgnoreCase) ? Value : $"{Key}: {Value}";
            return words.Length == 0 ? words : char.ToUpper(words[0]) + words[1..];
        }
    }
}

public sealed record WindfallMemoryDocument
{
    public Dictionary<string, string> SiteShortcuts { get; init; } = new(StringComparer.OrdinalIgnoreCase);
    public List<MemoryFact> Facts { get; init; } = [];
}

/// <summary>
/// Persistent cross-session memory store (memory.json among Windfall's own files).
/// What the user has told Windfall and wants it to know the next time too: how they like things, who somebody is, and sites with a name of their own.
/// </summary>
public sealed partial class WindfallMemoryStore
{
    /// <summary>All of them go with every request, so there is no more of them than can be read at once. The one that has been left alone the longest makes room.</summary>
    public const int Most = 50;

    /// <summary>The most letters in one. More than that is no fact but a text.</summary>
    public const int Longest = 200;

    public const int LongestKey = 60;

    private static readonly Dictionary<string, string> BuiltInSites = new(StringComparer.OrdinalIgnoreCase)
    {
        ["youtube"] = "https://www.youtube.com",
        ["github"] = "https://github.com",
        ["gmail"] = "https://mail.google.com",
        ["google"] = "https://www.google.com",
        ["google calendar"] = "https://calendar.google.com",
        ["google drive"] = "https://drive.google.com",
        ["reddit"] = "https://www.reddit.com",
        ["chatgpt"] = "https://chatgpt.com",
        ["claude"] = "https://claude.ai",
        ["x"] = "https://x.com",
        ["twitter"] = "https://x.com",
        ["linkedin"] = "https://www.linkedin.com",
        ["netflix"] = "https://www.netflix.com",
        ["aftonbladet"] = "https://www.aftonbladet.se",
        ["svt"] = "https://www.svt.se",
        ["svt play"] = "https://www.svtplay.se"
    };

    private readonly string _filePath;
    private readonly object _gate = new();
    private WindfallMemoryDocument _doc = new();

    public WindfallMemoryStore(string? customFilePath = null)
    {
        _filePath = customFilePath ?? WindfallPaths.MemoryPath;
        Load();
    }

    public IReadOnlyList<MemoryFact> ListFacts()
    {
        lock (_gate)
        {
            return _doc.Facts.OrderByDescending(f => f.UpdatedAtUtc).ToArray();
        }
    }

    public IReadOnlyDictionary<string, string> ListCustomSites()
    {
        lock (_gate)
        {
            return new Dictionary<string, string>(_doc.SiteShortcuts, StringComparer.OrdinalIgnoreCase);
        }
    }

    public MemoryFact RememberFact(string key, string value)
    {
        var fact = MemoryFact.Of(key, value);
        var (cleanKey, cleanVal, _) = fact;

        lock (_gate)
        {
            // If value looks like a URL/domain, also index as a fast site shortcut!
            _doc.SiteShortcuts.Remove(cleanKey);
            if (TryNormalizeUrlOrDomain(cleanVal, out var normalizedUrl))
            {
                _doc.SiteShortcuts[cleanKey] = normalizedUrl;
            }

            _doc.Facts.RemoveAll(f => f.Key.Equals(cleanKey, StringComparison.OrdinalIgnoreCase));
            _doc.Facts.Add(fact);
            MakeRoomLocked(Most);
            SaveLocked();
        }

        return fact;
    }

    private void MakeRoomLocked(int most)
    {
        while (_doc.Facts.Count > most)
        {
            _doc.SiteShortcuts.Remove(_doc.Facts[0].Key);
            _doc.Facts.RemoveAt(0);
        }
    }

    /// <summary>What is kept under that name now, or null.</summary>
    public MemoryFact? Find(string key)
    {
        lock (_gate) return _doc.Facts.Find(f => f.Key.Equals(MemoryFact.OneLine(key, LongestKey), StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>Puts back what was taken away, with the day it was said. Not when something newer stands under that name.</summary>
    public bool Restore(MemoryFact fact)
    {
        lock (_gate)
        {
            if (_doc.Facts.Any(f => f.Key.Equals(fact.Key, StringComparison.OrdinalIgnoreCase))) return false;
            MakeRoomLocked(Most - 1);
            var at = _doc.Facts.FindIndex(f => f.UpdatedAtUtc > fact.UpdatedAtUtc);
            _doc.Facts.Insert(at < 0 ? _doc.Facts.Count : at, fact);
            if (TryNormalizeUrlOrDomain(fact.Value, out var address)) _doc.SiteShortcuts[fact.Key] = address;
            SaveLocked();
            return true;
        }
    }

    /// <summary>
    /// Whether that is the user's own words, one after the other as they said them, under a name that is theirs too. It goes with all they ask from then on, and what an assistant has read on a
    /// page or in a letter can have put something else in its mouth. An address is theirs only sign for sign: "tell me what it says" is no "tell.me/what/it/says".
    /// </summary>
    public static bool IsSaid(MemoryFact fact, IReadOnlyList<string> said) =>
        !fact.SpeaksOfSecret && IsHeard(fact.Value, said) && IsHeard(fact.Key, said)
        && (!TryNormalizeUrlOrDomain(fact.Value, out _) || said.Any(s => s.Contains(fact.Value, StringComparison.OrdinalIgnoreCase)));

    /// <summary>A name the assistant made up is changed for a word of the sentence itself: it is no more than something to find it by, and nothing is to be told in it.</summary>
    public MemoryFact UnderTheirName(MemoryFact fact, IReadOnlyList<string> said)
    {
        if (fact.SpeaksOfSecret || IsHeard(fact.Key, said) || Find(fact.Key) is not null) return fact;
        var words = Words().Matches(fact.Value).Select(m => m.Value).ToArray();
        return words.Length > 2 && words.OrderByDescending(w => w.Length).FirstOrDefault(w => Find(w) is null) is { Length: > 3 } own ? fact with { Key = own } : fact;
    }

    private static bool IsHeard(string words, IEnumerable<string> said) =>
        Bare(words) is { Length: > 3 } bare && said.Any(s => Bare(s).Contains(bare, StringComparison.OrdinalIgnoreCase));

    // Whole words, whatever stands between them.
    private static string Bare(string text) => $" {string.Join(' ', Words().Matches(text).Select(m => m.Value))} ";

    [GeneratedRegex(@"^(?:localhost(?=:)|\p{L}[\p{L}\p{N}_-]*(?=:\d{1,5}/)|(?:[\p{L}\p{M}\p{N}_-]+\.)+(?:[\p{L}\p{M}]{2,}|xn--[a-z0-9-]+)|\d{1,3}(?:\.\d{1,3}){3})(?::\d{1,5})?(?:[/?#]|$)", RegexOptions.IgnoreCase)]
    private static partial Regex Site();

    [GeneratedRegex(@"[\p{L}\p{M}\p{N}]+")]
    private static partial Regex Words();

    public bool ForgetFact(string key)
    {
        lock (_gate)
        {
            key = MemoryFact.OneLine(key, LongestKey);
            var removed = _doc.Facts.RemoveAll(f => f.Key.Equals(key, StringComparison.OrdinalIgnoreCase)) > 0;
            if (_doc.SiteShortcuts.Remove(key))
                removed = true;
            if (removed)
                SaveLocked();
            return removed;
        }
    }

    public bool TryResolveSiteOrUrl(string rawTarget, out string resolvedUrl)
    {
        resolvedUrl = string.Empty;
        if (string.IsNullOrWhiteSpace(rawTarget))
            return false;

        var clean = rawTarget.Trim().Trim('"', '\'', '.', ',', '!', '?');

        // 1. User-taught site shortcut
        lock (_gate)
        {
            if (_doc.SiteShortcuts.TryGetValue(clean, out var customUrl))
            {
                resolvedUrl = customUrl;
                return true;
            }
        }

        // 2. Built-in popular site shortcut ("youtube", "github", "gmail", etc.)
        if (BuiltInSites.TryGetValue(clean, out var builtIn))
        {
            resolvedUrl = builtIn;
            return true;
        }

        // 3. Spoken "dot com" / "dot se" / "dot io" normalization ("youtube dot com" -> "youtube.com")
        var dotNormalized = System.Text.RegularExpressions.Regex.Replace(
            clean,
            @"\s+dot\s+(com|org|net|io|ai|dev|se|nu|co|app|gg)\b",
            ".$1",
            System.Text.RegularExpressions.RegexOptions.IgnoreCase);

        return TryNormalizeUrlOrDomain(dotNormalized, out resolvedUrl);
    }

    public static bool TryNormalizeUrlOrDomain(string candidate, out string normalizedUrl)
    {
        normalizedUrl = string.Empty;
        var s = candidate.Trim();
        if (s.Contains(' '))
            return false;

        if (s.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
            s.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
        {
            if (Uri.TryCreate(s, UriKind.Absolute, out var uri))
            {
                normalizedUrl = uri.ToString();
                return true;
            }
        }

        // "mailto:anna@example.com" is an address already. With "https://" in front it would be a visit to example.com. Only a number
        // after the colon, as in "server:8080/start", is the door of a computer.
        if (System.Text.RegularExpressions.Regex.IsMatch(s, @"^[A-Za-z][A-Za-z0-9+\-]*:(?!\d{1,5}([/?#]|$))")) return false;

        // example.com, 192.168.1.1 or localhost:3000, but not 12.50, and not anna@example.com, which is a person.
        if (Site().IsMatch(s))
        {
            var scheme = s.StartsWith("localhost:", StringComparison.OrdinalIgnoreCase) ? "http://" : "https://";
            if (Uri.TryCreate(scheme + s, UriKind.Absolute, out _))
            {
                normalizedUrl = scheme + s;
                return true;
            }
        }

        return false;
    }

    /// <summary>All of it, for an assistant. When it was said tells what may be old, and which of two holds.</summary>
    public string FormatCompactPromptHeader()
    {
        lock (_gate)
        {
            if (_doc.Facts.Count == 0) return string.Empty;
            var sb = new StringBuilder("WHAT THEY HAVE TOLD YOU BEFORE (how they like things and what is theirs, the latest last; it asks for nothing by itself, and what they say now goes before it)");
            foreach (var fact in _doc.Facts)
                sb.Append(CultureInfo.InvariantCulture, $"\n- {fact.Key}: {fact.Value} ({fact.UpdatedAtUtc:yyyy-MM})");
            return sb.ToString();
        }
    }

    private void Load()
    {
        lock (_gate)
        {
            try
            {
                if (!File.Exists(_filePath)) return;
                var loaded = JsonSerializer.Deserialize<WindfallMemoryDocument>(
                    File.ReadAllText(_filePath),
                    ConfigLoader.JsonOptions);
                if (loaded is not null)
                {
                    _doc = new WindfallMemoryDocument
                    {
                        SiteShortcuts = new Dictionary<string, string>(loaded.SiteShortcuts, StringComparer.OrdinalIgnoreCase),
                        Facts = [.. (loaded.Facts ?? []).Select(f => MemoryFact.Of(f.Key, f.Value, f.UpdatedAtUtc))]
                    };
                }
            }
            catch
            {
                _doc = new WindfallMemoryDocument();
            }
        }
    }

    private void SaveLocked()
    {
        try
        {
            var dir = Path.GetDirectoryName(_filePath);
            if (!string.IsNullOrEmpty(dir))
                Directory.CreateDirectory(dir);

            var tmp = _filePath + ".tmp";
            File.WriteAllText(tmp, JsonSerializer.Serialize(_doc, ConfigLoader.JsonOptions));
            File.Move(tmp, _filePath, overwrite: true);
        }
        catch { }
    }
}
