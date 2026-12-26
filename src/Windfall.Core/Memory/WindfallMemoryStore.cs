using System.Text;
using System.Text.Json;
using Windfall.Core.Safety;

namespace Windfall.Core.Memory;

public sealed record MemoryFact(
    string Key,
    string Value,
    DateTimeOffset UpdatedAtUtc);

public sealed record WindfallMemoryDocument
{
    public Dictionary<string, string> SiteShortcuts { get; init; } = new(StringComparer.OrdinalIgnoreCase);
    public List<MemoryFact> Facts { get; init; } = [];
}

/// <summary>
/// Persistent cross-session memory store (memory.json among Windfall's own files).
/// Survives Antigravity thread rotations and reboots so Windfall remembers user preferences,
/// custom site shortcuts, and workflow facts at ~60 tokens per AI prompt.
/// </summary>
public sealed class WindfallMemoryStore
{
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
        var cleanKey = key.Trim();
        var cleanVal = value.Trim();
        var now = DateTimeOffset.UtcNow;
        var fact = new MemoryFact(cleanKey, cleanVal, now);

        lock (_gate)
        {
            // If value looks like a URL/domain, also index as a fast site shortcut!
            if (TryNormalizeUrlOrDomain(cleanVal, out var normalizedUrl))
            {
                _doc.SiteShortcuts[cleanKey] = normalizedUrl;
            }

            _doc.Facts.RemoveAll(f => f.Key.Equals(cleanKey, StringComparison.OrdinalIgnoreCase));
            _doc.Facts.Add(fact);
            if (_doc.Facts.Count > 50)
                _doc.Facts.RemoveAt(0);

            SaveLocked();
        }

        return fact;
    }

    public bool ForgetFact(string key)
    {
        lock (_gate)
        {
            var removed = _doc.Facts.RemoveAll(f => f.Key.Equals(key.Trim(), StringComparison.OrdinalIgnoreCase)) > 0;
            if (_doc.SiteShortcuts.Remove(key.Trim()))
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

        // Match domain.tld (e.g. example.com, youtube.com, localhost:3000)
        if ((s.Contains('.') && s.Length >= 4 && !s.StartsWith('.') && !s.EndsWith('.')) ||
            s.StartsWith("localhost:", StringComparison.OrdinalIgnoreCase))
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

    public string FormatCompactPromptHeader(int maxFacts = 12)
    {
        lock (_gate)
        {
            if (_doc.Facts.Count == 0 && _doc.SiteShortcuts.Count == 0)
                return string.Empty;

            var sb = new StringBuilder();
            sb.AppendLine("Persistent User Memory:");
            foreach (var fact in _doc.Facts.TakeLast(maxFacts))
                sb.AppendLine($"- {fact.Key}: {fact.Value}");
            return sb.ToString().TrimEnd();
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
                        Facts = loaded.Facts ?? []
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
