using System.Text;
using System.Text.Json;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.Macros;

/// <summary>What the user has had done once and saved under a name, one file for each, and what was done lately and could be saved.</summary>
public sealed class MacroStore
{
    /// <summary>How long a routine waits for what its next step needs.</summary>
    public const int PatienceMs = 6000;

    private const int MostRequests = 10, MostSteps = 60, LongestName = 80, ForgottenAfterMs = 30 * 60_000;
    private static readonly string[] RunIt = ["run", "kör"];

    /// <param name="asked">The user asked Windfall itself, so it is known where the request ends.</param>
    private sealed class Work(bool asked)
    {
        public bool Asked => asked;
        public List<ActionStep> Steps { get; } = [];
        public long At { get; set; } = Environment.TickCount64;
    }

    private readonly string _folder;
    private readonly List<Work> _done = [];
    private readonly object _gate = new();
    private readonly Lock _files = new();

    public MacroStore() : this(WindfallPaths.GlobalMacrosDir) { }

    internal MacroStore(string folder) => _folder = folder;

    /// <summary>The user has asked for something new. What is done from now on belongs to that.</summary>
    public void NewRequest() { lock (_gate) Begin(asked: true); }

    private void Begin(bool asked)
    {
        _done.Add(new Work(asked));
        if (_done.Count > MostRequests) _done.RemoveAt(0);
    }

    public void RecordSuccessfulSteps(IEnumerable<ActionStep> steps)
    {
        lock (_gate)
        {
            // An assistant in a window of its own does not tell when the user asks for something else. A long pause is the next best thing.
            if (_done.Count == 0 || Environment.TickCount64 - _done[^1].At > (_done[^1].Asked ? 600_000 : 120_000)) Begin(asked: false);
            var now = _done[^1];
            now.At = Environment.TickCount64;
            now.Steps.AddRange(steps);
            if (now.Steps.Count > MostSteps) now.Steps.RemoveRange(0, now.Steps.Count - MostSteps);
        }
    }

    /// <summary>What was done for the last thing the user asked for, or for the last few. Nothing when the last thing was only a question.</summary>
    /// <param name="isAskedFor">True when the request to save has been counted as a request itself.</param>
    public IReadOnlyList<ActionStep> LastSteps(int requests = 1, bool isAskedFor = true)
    {
        lock (_gate)
        {
            // "Save that" is a request too, and nothing has been done for it.
            var before = isAskedFor && _done.Count > 0 && _done[^1].Steps.Count == 0 ? _done.SkipLast(1) : _done;
            return [.. before.TakeLast(Math.Clamp(requests, 1, MostRequests)).Where(w => Environment.TickCount64 - w.At < ForgottenAfterMs).SelectMany(w => w.Steps)];
        }
    }

    public IReadOnlyList<MacroDefinition> ListAll()
    {
        if (!Directory.Exists(_folder)) return [];
        lock (_files) return [.. Directory.EnumerateFiles(_folder, "*.json").Select(Read).OfType<MacroDefinition>().OrderBy(m => m.Name, StringComparer.OrdinalIgnoreCase)];
    }

    // Anybody can have written or damaged the file. It is called what the file is called, so that its name never leads anywhere else.
    private static MacroDefinition? Read(string file)
    {
        try
        {
            return JsonSerializer.Deserialize<MacroDefinition>(File.ReadAllText(file), ConfigLoader.JsonOptions) is { Steps: { Count: > 0 } steps } routine && steps.All(s => s is not null)
                ? routine with
                {
                    Name = Path.GetFileNameWithoutExtension(file), Scope = "global", Description = routine.Description ?? "",
                    VoiceTriggers = [.. (routine.VoiceTriggers ?? []).Where(t => !string.IsNullOrWhiteSpace(t))], Parameters = routine.Parameters ?? []
                }
                : null;
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException or NotSupportedException) { return null; }
    }

    /// <summary>By what its file is called, or by what is said to start it.</summary>
    public MacroDefinition? FindByName(string name) =>
        ListAll().FirstOrDefault(m => m.Name.Equals(name, StringComparison.OrdinalIgnoreCase)) ?? MatchVoiceTrigger(name);

    /// <summary>The routine whose name was said, and nothing more. One that is nearly the same is for the assistant to judge: "send to Anna" is not "send to Anne".</summary>
    public MacroDefinition? MatchVoiceTrigger(string transcript) =>
        Bare(transcript) is { Length: > 0 } said ? ListAll().FirstOrDefault(m => Phrases(m).Any(p => Bare(p) == said)) : null;

    /// <summary>The routine in "run morning report" and "starta morgonrapport". Looked for after the programs on the computer, which are opened the same way.</summary>
    public MacroDefinition? MatchStarted(string transcript)
    {
        var said = Letters.Plain(transcript);
        if (RunIt.FirstOrDefault(r => said.StartsWith(r + " ", StringComparison.Ordinal)) is { } run && MatchVoiceTrigger(said[(run.Length + 1)..]) is { } routine) return routine;
        return SpokenCommands.ToEnglish(transcript) is { } english && english.StartsWith("open ", StringComparison.OrdinalIgnoreCase) ? MatchVoiceTrigger(english[5..]) : null;
    }

    /// <summary>What can be said to have it done.</summary>
    public static IReadOnlyList<string> Phrases(MacroDefinition routine) => routine.VoiceTriggers is { Count: > 0 } triggers ? triggers : [routine.Name.Replace('-', ' ')];

    // The speech engine writes "morgon rapport" one day and "morgonrapport" the next.
    private static string Bare(string phrase) => Letters.Fold(Letters.Plain(phrase)).Replace(" ", "");

    /// <returns>Why it cannot be called that, or null.</returns>
    public static string? Problem(string phrase, string? wakePhrase = null) =>
        Bare(phrase).Length < 4 ? "The name is too short to be heard for certain. Take at least four letters."
        : SpokenCommands.Meaning(phrase) is not null || Bare(phrase) == Bare(wakePhrase ?? "") ? $"“{phrase.Trim()}” already means something else. Take another name."
        : null;

    public void Delete(string name)
    {
        // Only one of those it lists, so that a name never leads anywhere else.
        lock (_files) if (ListAll().FirstOrDefault(m => m.Name.Equals(name, StringComparison.OrdinalIgnoreCase)) is { } there) File.Delete(PathOf(there.Name));
    }

    /// <summary>Puts back one that was taken away.</summary>
    public void Restore(MacroDefinition routine) { lock (_files) Write(routine with { Name = FileName(routine.Name) }); }

    /// <summary>Takes back what has just been saved, and puts back the one it took the place of.</summary>
    /// <returns>False when it has been saved again or removed since, and is left as it is.</returns>
    public bool TakeBack(MacroDefinition saved, MacroDefinition? before)
    {
        lock (_files)
        {
            // To Windows, two names that differ only in capitals are one file.
            if (ListAll().FirstOrDefault(m => m.Name.Equals(saved.Name, StringComparison.OrdinalIgnoreCase)) is not { } now || now.CreatedAtUtc != saved.CreatedAtUtc) return false;
            if (before is not null) Write(before);
            if (!saved.Name.Equals(before?.Name, StringComparison.OrdinalIgnoreCase)) File.Delete(PathOf(saved.Name));
            return true;
        }
    }

    /// <summary>Saves it, in place of one that is started by saying the same.</summary>
    public MacroDefinition SaveMacro(string name, string description, IReadOnlyList<string> voiceTriggers, IReadOnlyList<ActionStep> steps)
    {
        var routine = new MacroDefinition(
            Name: FileName(name),
            Description: description,
            Scope: "global",
            VoiceTriggers: [.. voiceTriggers.Where(t => !string.IsNullOrWhiteSpace(t)).Select(t => t.Trim())],
            Parameters: [],
            Steps: [.. steps.Select(Portable)],
            CreatedAtUtc: DateTimeOffset.UtcNow);

        var said = Phrases(routine).Select(Bare).ToHashSet();
        lock (_files)
        {
            var replaced = ListAll().Where(m => Phrases(m).Any(p => said.Contains(Bare(p)))).Select(m => m.Name).ToHashSet(StringComparer.OrdinalIgnoreCase);
            // Two that are started by different words can still come to the same file name.
            var plain = routine.Name;
            for (var i = 2; File.Exists(PathOf(routine.Name)) && !replaced.Contains(routine.Name); i++) routine = routine with { Name = $"{plain}-{i}" };
            Write(routine);
            foreach (var old in replaced.Where(o => !o.Equals(routine.Name, StringComparison.OrdinalIgnoreCase))) File.Delete(PathOf(old));
        }
        return routine;
    }

    /// <summary>
    /// Builds an updated step list when an assistant had to finish a stuck routine another way, or null when there is nothing safe and new to offer.
    /// Never writes to disk: the user decides whether to save the new way.
    /// </summary>
    public static IReadOnlyList<ActionStep>? TryBuildUpdatedSteps(
        MacroDefinition original,
        IReadOnlyList<ActionStep> recordedForRequest,
        int recordedBeforeRescue)
    {
        // A parameterized routine holds {{placeholders}} that concrete rescue steps would erase.
        if (original.Parameters.Count > 0) return null;
        if (recordedBeforeRescue < 0 || recordedForRequest.Count <= recordedBeforeRescue) return null;

        var candidate = recordedForRequest.Select(Portable).ToArray();
        // A routine refuses nameless screen coordinates on replay, so do not offer steps that would fail next time.
        if (candidate.Any(s => (s.X is not null || s.Kind == ActionKind.DrawPath) && s.Kind is not (ActionKind.Scroll or ActionKind.HoverXy))) return null;

        var previous = original.Steps.Select(Portable).ToArray();
        if (candidate.Length == previous.Length && candidate.SequenceEqual(previous)) return null;
        return candidate;
    }

    /// <summary>
    /// Replaces a routine's steps only if it has not been changed or removed since it ran, and only when the user explicitly chose to save the new way.
    /// </summary>
    public MacroDefinition? UpdateIfUnchanged(MacroDefinition original, IReadOnlyList<ActionStep> newSteps, string newDescription)
    {
        if (newSteps.Count == 0) return null;
        lock (_files)
        {
            if (ListAll().FirstOrDefault(m => m.Name.Equals(original.Name, StringComparison.OrdinalIgnoreCase)) is not { } now || now.CreatedAtUtc != original.CreatedAtUtc)
                return null;
            var updated = now with
            {
                Description = newDescription,
                Steps = [.. newSteps.Select(Portable)],
                CreatedAtUtc = DateTimeOffset.UtcNow
            };
            Write(updated);
            return updated;
        }
    }

    private string PathOf(string name) => Path.Combine(_folder, $"{name}.json");

    private void Write(MacroDefinition routine)
    {
        Directory.CreateDirectory(_folder);
        // Put in its place in one go, so that nobody ever reads half of it.
        var next = Path.Combine(_folder, $"{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(next, JsonSerializer.Serialize(routine, ConfigLoader.JsonOptions));
            File.Move(next, PathOf(routine.Name), overwrite: true);
        }
        catch { File.Delete(next); throw; }
    }

    /// <summary>
    /// The step without numbers that only meant something the moment it was recorded. A control is found again by its name;
    /// element numbers and window handles belong to one session and would point at something else the next time.
    /// </summary>
    public static ActionStep Portable(ActionStep step) => step with { ElementId = null, WindowHandle = null, WaitMs = null };

    /// <summary>
    /// Whether a step of a routine is meant for a text of theirs that stands there already. They have saved it themselves, so what it adds is. To take the place of all of it is not,
    /// unless the step says so: there may have been nothing there when it was saved.
    /// </summary>
    public static bool IsForTheirText(IReadOnlyList<ActionStep> steps, int index) => !steps[index].ClearFirst &&
        RiskPolicyEngine.NormalizeKeyCombo(steps.Take(index).LastOrDefault(s => s.Kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange))?.Keys ?? "") != "ctrl+a";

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

    private static string FileName(string name)
    {
        var invalid = Path.GetInvalidFileNameChars();
        var clean = new string([.. name.Normalize(NormalizationForm.FormC).Trim().ToLowerInvariant().Select(c => invalid.Contains(c) || char.IsWhiteSpace(c) ? '-' : c)]);
        if (clean.Length > LongestName) clean = clean[..LongestName];
        clean = clean.Trim('-', '.');
        // Windows keeps some names for itself, whatever comes after the dot.
        var first = clean.Split('.')[0];
        var isTaken = first is "con" or "prn" or "aux" or "nul" || (first.Length == 4 && first[..3] is "com" or "lpt" && char.IsDigit(first[3]));
        return clean.Length == 0 ? "routine" : isTaken ? $"routine-{clean}" : clean;
    }
}
