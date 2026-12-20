using System.Text.Json;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.Macros;

public sealed class MacroStore
{
    /// <summary>How long a routine waits for what its next step needs.</summary>
    public const int PatienceMs = 6000;

    private const int MostRequests = 10, MostSteps = 60;
    private static readonly string[] RunIt = ["run", "do", "kör", "gör"];

    private readonly string _folder;
    private readonly List<List<ActionStep>> _done = [];
    private readonly object _gate = new();
    private bool _isNewRequest = true;
    private long _lastAt;

    public MacroStore() : this(WindfallPaths.GlobalMacrosDir) { }

    internal MacroStore(string folder) => _folder = folder;

    /// <summary>The user has asked for something new. What is done from now on belongs to that, once there is something.</summary>
    public void NewRequest() { lock (_gate) _isNewRequest = true; }

    public void RecordSuccessfulSteps(IEnumerable<ActionStep> steps)
    {
        lock (_gate)
        {
            // An assistant in a window of its own does not tell when the user asks for something else. A long pause is the next best thing.
            if (_isNewRequest || Environment.TickCount64 - _lastAt > 120_000) _done.Add([]);
            if (_done.Count > MostRequests) _done.RemoveAt(0);
            (_isNewRequest, _lastAt) = (false, Environment.TickCount64);
            _done[^1].AddRange(steps);
            if (_done[^1].Count > MostSteps) _done[^1].RemoveRange(0, _done[^1].Count - MostSteps);
        }
    }

    /// <summary>What was done for the last thing the user asked for, or for the last few.</summary>
    public IReadOnlyList<ActionStep> LastSteps(int requests = 1)
    {
        lock (_gate) return [.. _done.TakeLast(Math.Clamp(requests, 1, MostRequests)).SelectMany(d => d)];
    }

    public IReadOnlyList<MacroDefinition> ListAll(string? workspacePath = null)
    {
        var results = new List<MacroDefinition>();
        var config = ConfigLoader.LoadEffective(workspacePath);

        LoadFromDir(_folder, "global", results);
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

    /// <summary>The routine whose name was said, alone or after "run" or "start" in the user's language.</summary>
    public MacroDefinition? MatchVoiceTrigger(string transcript, string? workspacePath = null)
    {
        var said = Letters.Plain(transcript);
        if (said.Length == 0) return null;
        var all = ListAll(workspacePath);
        if (all.Count == 0) return null;

        var ways = new List<string> { said };
        if (RunIt.FirstOrDefault(r => said.StartsWith(r + " ", StringComparison.Ordinal)) is { } run) ways.Add(said[(run.Length + 1)..]);
        if (SpokenCommands.ToEnglish(transcript) is { } english && english.StartsWith("open ", StringComparison.OrdinalIgnoreCase)) ways.Add(Letters.Plain(english[5..]));
        // "Report May" is never taken for "Report June" when there is one of each.
        return Find((way, phrase) => way == phrase) ?? Find(SoundsLike);

        MacroDefinition? Find(Func<string, string, bool> fits) =>
            ways.Select(way => all.FirstOrDefault(m => Phrases(m).Any(p => fits(Bare(way), Bare(p))))).FirstOrDefault(m => m is not null);
    }

    /// <summary>What can be said to have it done.</summary>
    public static IReadOnlyList<string> Phrases(MacroDefinition routine) => routine.VoiceTriggers is { Count: > 0 } triggers ? triggers : [routine.Name.Replace('-', ' ')];

    // The speech engine writes "morgon rapport" one day and "morgonrapport" the next.
    private static string Bare(string phrase) => Letters.Fold(Letters.Plain(phrase)).Replace(" ", "");

    // A letter more or less, or an ending such as "rapporten", is the same in a long name and another word in a short one.
    private static bool SoundsLike(string said, string phrase) =>
        phrase.Length >= 9 && (Letters.Distance(said, phrase, 1) <= 1 || (said.StartsWith(phrase, StringComparison.Ordinal) && said.Length - phrase.Length <= 2));

    /// <returns>Why it cannot be called that, or null.</returns>
    public static string? Problem(string phrase) =>
        Letters.Plain(phrase).Length < 4 ? "The name is too short to be heard for certain. Take at least four letters."
        : SpokenCommands.Meaning(phrase) is not null ? $"“{phrase.Trim()}” already means something else. Take another name."
        : null;

    public void Delete(string name)
    {
        // Only one of those it lists, so that a name never leads anywhere else.
        if (ListAll().FirstOrDefault(m => m.Scope == "global" && m.Name.Equals(name, StringComparison.OrdinalIgnoreCase)) is { } there) File.Delete(Path.Combine(_folder, $"{there.Name}.json"));
    }

    /// <summary>Puts back one that was taken away.</summary>
    public void Restore(MacroDefinition routine) => Write(_folder, routine);

    public MacroDefinition SaveMacro(
        string name,
        string description,
        IReadOnlyList<string> voiceTriggers,
        IReadOnlyList<ActionStep> steps,
        string? workspacePath = null,
        bool saveToProject = false)
    {
        var sanitized = SanitizeFileName(name);
        var targetDir = _folder;
        var scope = "global";

        if (saveToProject && !string.IsNullOrWhiteSpace(workspacePath))
        {
            var cfg = ConfigLoader.LoadEffective(workspacePath);
            targetDir = cfg.ProjectMacrosDir ?? Path.Combine(workspacePath, ".agents", "windfall-macros");
            scope = "project";
        }

        steps = steps.Select(Portable).ToArray();

        var macro = new MacroDefinition(
            Name: sanitized,
            Description: description,
            Scope: scope,
            VoiceTriggers: voiceTriggers,
            Parameters: [],
            Steps: steps,
            CreatedAtUtc: DateTimeOffset.UtcNow);

        Write(targetDir, macro);
        return macro;
    }

    private static void Write(string folder, MacroDefinition macro)
    {
        Directory.CreateDirectory(folder);
        File.WriteAllText(Path.Combine(folder, $"{macro.Name}.json"), JsonSerializer.Serialize(macro, ConfigLoader.JsonOptions));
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

    private static string SanitizeFileName(string name)
    {
        var invalid = Path.GetInvalidFileNameChars();
        var clean = new string(name.Trim().ToLowerInvariant()
            .Select(c => invalid.Contains(c) || char.IsWhiteSpace(c) ? '-' : c)
            .ToArray());
        return string.IsNullOrWhiteSpace(clean) ? "unnamed-macro" : clean;
    }
}
