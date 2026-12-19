using System.Text.Json;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.Macros;

public sealed class MacroStore
{
    private readonly List<ActionStep> _recentRecordedSteps = [];
    private readonly object _gate = new();

    public void RecordSuccessfulSteps(IEnumerable<ActionStep> steps)
    {
        lock (_gate)
        {
            _recentRecordedSteps.AddRange(steps);
            if (_recentRecordedSteps.Count > 100)
                _recentRecordedSteps.RemoveRange(0, _recentRecordedSteps.Count - 100);
        }
    }

    public IReadOnlyList<ActionStep> GetRecentRecordedSteps(int maxCount = 25)
    {
        lock (_gate)
        {
            return _recentRecordedSteps.TakeLast(maxCount).ToArray();
        }
    }

    public IReadOnlyList<MacroDefinition> ListAll(string? workspacePath = null)
    {
        var results = new List<MacroDefinition>();
        var config = ConfigLoader.LoadEffective(workspacePath);

        LoadFromDir(WindfallPaths.GlobalMacrosDir, "global", results);
        if (!string.IsNullOrWhiteSpace(config.ProjectMacrosDir))
            LoadFromDir(config.ProjectMacrosDir, "project", results);

        return results
            .GroupBy(m => m.Name, StringComparer.OrdinalIgnoreCase)
            .Select(g => g.Last()) // project macro overrides global on same name
            .OrderBy(m => m.Name, StringComparer.OrdinalIgnoreCase)
            .ToArray();
    }

    public MacroDefinition? FindByName(string name, string? workspacePath = null) =>
        ListAll(workspacePath).FirstOrDefault(m => m.Name.Equals(name, StringComparison.OrdinalIgnoreCase));

    public MacroDefinition? MatchVoiceTrigger(string transcript, string? workspacePath = null)
    {
        var norm = NormalizePhrase(transcript);
        if (string.IsNullOrWhiteSpace(norm))
            return null;

        foreach (var macro in ListAll(workspacePath))
        {
            foreach (var trigger in macro.VoiceTriggers)
            {
                if (NormalizePhrase(trigger) == norm)
                    return macro;
            }
        }

        return null;
    }

    public MacroDefinition SaveMacro(
        string name,
        string description,
        IReadOnlyList<string> voiceTriggers,
        IReadOnlyList<ActionStep> steps,
        string? workspacePath = null,
        bool saveToProject = false)
    {
        var sanitized = SanitizeFileName(name);
        var targetDir = WindfallPaths.GlobalMacrosDir;
        var scope = "global";

        if (saveToProject && !string.IsNullOrWhiteSpace(workspacePath))
        {
            var cfg = ConfigLoader.LoadEffective(workspacePath);
            targetDir = cfg.ProjectMacrosDir ?? Path.Combine(workspacePath, ".agents", "windfall-macros");
            scope = "project";
        }

        Directory.CreateDirectory(targetDir);
        steps = steps.Select(Portable).ToArray();

        var macro = new MacroDefinition(
            Name: sanitized,
            Description: description,
            Scope: scope,
            VoiceTriggers: voiceTriggers,
            Parameters: [],
            Steps: steps,
            CreatedAtUtc: DateTimeOffset.UtcNow);

        var path = Path.Combine(targetDir, $"{sanitized}.json");
        File.WriteAllText(path, JsonSerializer.Serialize(macro, ConfigLoader.JsonOptions));
        return macro;
    }

    /// <summary>
    /// The step without numbers that only meant something the moment it was recorded. A control is found again by its name;
    /// element numbers and window handles belong to one session and would point at something else the next time.
    /// </summary>
    public static ActionStep Portable(ActionStep step) => step with { ElementId = null, WindowHandle = null };

    public static IReadOnlyList<ActionStep> BindParameters(
        MacroDefinition macro,
        IReadOnlyDictionary<string, string>? args)
    {
        var resolved = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var p in macro.Parameters)
        {
            if (p.DefaultValue is not null)
                resolved[p.Name] = p.DefaultValue;
        }
        if (args is not null)
        {
            foreach (var kvp in args)
                resolved[kvp.Key] = kvp.Value;
        }

        string Substitute(string? input)
        {
            if (string.IsNullOrEmpty(input))
                return input ?? string.Empty;
            var output = input;
            foreach (var (k, v) in resolved)
                output = output.Replace("{{" + k + "}}", v, StringComparison.OrdinalIgnoreCase);
            return output;
        }

        return macro.Steps.Select(Portable).Select(s => s with
        {
            Text = s.Text is null ? null : Substitute(s.Text),
            AppOrTitle = s.AppOrTitle is null ? null : Substitute(s.AppOrTitle),
            Keys = s.Keys is null ? null : Substitute(s.Keys)
        }).ToArray();
    }

    private static void LoadFromDir(string dir, string scope, List<MacroDefinition> dest)
    {
        if (!Directory.Exists(dir))
            return;

        foreach (var file in Directory.EnumerateFiles(dir, "*.json"))
        {
            try
            {
                var macro = JsonSerializer.Deserialize<MacroDefinition>(File.ReadAllText(file), ConfigLoader.JsonOptions);
                if (macro is not null)
                    dest.Add(macro with { Scope = scope });
            }
            catch
            {
                // Skip invalid macro files without breaking store.
            }
        }
    }

    private static string NormalizePhrase(string text)
    {
        var chars = text.Trim().ToLowerInvariant()
            .Where(c => char.IsLetterOrDigit(c) || char.IsWhiteSpace(c))
            .ToArray();
        return string.Join(' ', new string(chars).Split(' ', StringSplitOptions.RemoveEmptyEntries));
    }

    private static string SanitizeFileName(string name)
    {
        var invalid = Path.GetInvalidFileNameChars();
        var clean = new string(name.Trim().ToLowerInvariant()
            .Select(c => invalid.Contains(c) || char.IsWhiteSpace(c) ? '-' : c)
            .ToArray());
        return string.IsNullOrWhiteSpace(clean) ? "unnamed-macro" : clean;
    }
}
