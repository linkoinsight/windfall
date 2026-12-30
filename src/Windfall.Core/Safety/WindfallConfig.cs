using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Windfall.Core.Models;

namespace Windfall.Core.Safety;

public sealed record WindfallConfig
{
    public SafetyMode DefaultSafetyMode { get; init; } = SafetyMode.TieredLive;
    public bool EnableVoiceSession { get; init; } = true;
    public bool EnableWakeWord { get; init; } = true;
    public string WakePhrase { get; init; } = "hey windfall";

    // How the speech engine spelled the phrase when it was chosen, for names it has never seen.
    public IReadOnlyList<string> WakeHeardAs { get; init; } = [];

    // Which languages the voice hears. Automatic goes by the ones the user has in Windows.
    public SpokenLanguages SpeechLanguages { get; init; } = SpokenLanguages.Automatic;

    // The session ends by itself when nobody has spoken for this long. 0 keeps it open until told otherwise.
    public int EndSessionAfterSeconds { get; init; } = 30;

    // Pressed, it starts and ends listening. Held, what is said is written where the cursor is.
    public string Hotkey { get; init; } = "Ctrl+Space";

    // Where the capsule is, as a share of the screen across and down. Null is the top centre.
    public IReadOnlyList<double>? CapsuleAt { get; init; }

    // The page that is used in the background is a small picture in the capsule, until the user opens it.
    public bool FoldBackgroundPage { get; init; } = true;

    // False shows nothing at all when nothing is going on.
    public bool KeepLeafOnScreen { get; init; }

    // Looks once a day for a newer Windfall and fetches it. For the installed one only.
    public bool KeepUpToDate { get; init; } = true;

    // True once the user has been told how to begin.
    public bool Introduced { get; init; }

    // True once the user knows that what Windfall reads about the computer goes along with what they ask.
    public bool KnowsWhatGoesAlong { get; init; }

    // Answers are shown, and read aloud only for those who want it.
    public bool EnableLocalTts { get; init; } = false;

    public int GhostCursorPreviewMs { get; init; } = 25;
    public int HumanInterruptMouseDeltaPx { get; init; } = 16;
    public int DoubleEscWindowMs { get; init; } = 900;
    public int DefaultScreenshotMaxEdge { get; init; } = 1280;
    public int DefaultJpegQuality { get; init; } = 75;

    // Which assistant does the thinking, such as "antigravity" or "copilot". Null is the first one found on the computer.
    public string? Assistant { get; init; }

    // Those Windfall has fetched and nobody has signed in to yet. They are still to be connected.
    public IReadOnlyList<string> NotSignedIn { get; init; } = [];

    // A command line that starts an assistant Windfall does not know. It has to speak the Agent Client Protocol.
    public string? AssistantCommand { get; init; }

    // One of the assistant's models. Null lets Windfall choose a quick one for small things.
    public string? AssistantModel { get; init; }
    public BrainGear DefaultBrainGear { get; init; } = BrainGear.Auto;

    // What Windfall reads about the computer goes with each question, so that it can be answered at once.
    public bool TellAboutComputer { get; init; } = true;

    public IReadOnlyList<string> PrivacyExcludeProcesses { get; init; } =
    [
        "1password",
        "bitwarden",
        "keepass",
        "keepassxc",
        "dashlane",
        "lastpass",
        "nordpass",
        "enpass",
        "credentialuibroker",
        "consent",
        "bankid",
        "protonpass",
        "proton pass",
        "roboform"
    ];

    public IReadOnlyList<string> PrivacyExcludeTitlePatterns { get; init; } =
    [
        "password manager",
        "1password",
        "bitwarden",
        "keepass",
        "inprivate",
        "incognito",
        "windows security",
        "credential manager",
        "sign in - bank",
        "online banking",
        "inkognito",
        "windows-säkerhet",
        "lösenordshanterare",
        "autentiseringsuppgifter",
        "internetbank",
        "bankid",
        "windows-sicherheit",
        "passwort-manager",
        "online-banking",
        "navigation privée",
        "incógnito",
        "navegación privada",
        "navigazione in incognito",
        "privévenster",
        "nettbank",
        "netbank",
        "verkkopankki"
    ];

    public IReadOnlyList<string> ProtectedControlPatterns { get; init; } = [];
    public IReadOnlyList<string> DefaultTargetApps { get; init; } = [];
}

public enum SpokenLanguages { Automatic, English, Swedish, Many }

public sealed record ProjectWindfallConfig
{
    public IReadOnlyList<string>? DefaultTargetApps { get; init; }
    public IReadOnlyList<string>? PrivacyExcludeProcesses { get; init; }
    public IReadOnlyList<string>? PrivacyExcludeTitlePatterns { get; init; }
    public IReadOnlyList<string>? ProtectedControlPatterns { get; init; }
    public SafetyMode? DefaultSafetyMode { get; init; }
}

public static class WindfallPaths
{
    public static string Version { get; } = typeof(WindfallPaths).Assembly.GetName().Version?.ToString(3) ?? string.Empty;

    public static string DataDir => StoreApp.Family is { } family ? StoreApp.FolderOf(family)
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Windfall");

    public static string GlobalConfigPath => Path.Combine(DataDir, "config.json");
    public static string ModelsDir => Path.Combine(DataDir, "models");
    public static string GlobalMacrosDir => Path.Combine(DataDir, "macros");
    public static string AuditLogPath => Path.Combine(DataDir, "audit.jsonl");
    public static string TaskTimingsPath => Path.Combine(DataDir, "task-timings.jsonl");

    // Where the assistant is started, so that it does not take one of the user's own folders for its project.
    public static string WorkDir => Path.Combine(DataDir, "work");
    /// <summary>What some assistants are spoken to through, and Node for those who had none.</summary>
    public static string AdaptersDir => Path.Combine(DataDir, "adapters");
    public static string NodeDir => Path.Combine(DataDir, "node");
    /// <summary>What other apps start to reach Windfall. See <see cref="Assistants.ToolsProgram.CopyTo"/>.</summary>
    public static string ToolsDir => Path.Combine(DataDir, "tools");
    public static string MemoryPath => Path.Combine(DataDir, "memory.json");
    public static string JobPath => Path.Combine(DataDir, "job.json");
    public static string LaterPath => Path.Combine(DataDir, "later.json");
    public static string UndoDir => Path.Combine(DataDir, "undo");

    /// <summary>Where work in the background puts what it makes. Not among the documents: many keep those in step with the cloud, and there can be thousands of small files.</summary>
    public static string JobsDir => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Windfall");

    // What Windfall's own browser has saved, such as where the user has signed in there.
    public static string BrowserDir => Path.Combine(DataDir, "browser");

    public static void EnsureDirectories()
    {
        Directory.CreateDirectory(DataDir);
        Directory.CreateDirectory(ModelsDir);
        Directory.CreateDirectory(GlobalMacrosDir);
    }
}

public static class ConfigLoader
{
    // A settings file written by an earlier version holds the list of that day. The built-in names always count too.
    private static readonly WindfallConfig BuiltIn = new();

    public static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        WriteIndented = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.CamelCase) }
    };

    public static WindfallConfig LoadEffective(string? workspacePath = null)
    {
        var config = new WindfallConfig();

        if (File.Exists(WindfallPaths.GlobalConfigPath))
        {
            try
            {
                var loaded = JsonSerializer.Deserialize<WindfallConfig>(
                    File.ReadAllText(WindfallPaths.GlobalConfigPath), JsonOptions);
                if (loaded is not null)
                    config = loaded;
            }
            catch
            {
                // Fall back to safe defaults if user config has syntax error.
            }
        }

        if (!string.IsNullOrWhiteSpace(workspacePath))
        {
            var projectConfigPath = FindProjectConfig(workspacePath);
            if (projectConfigPath is not null)
            {
                try
                {
                    var proj = JsonSerializer.Deserialize<ProjectWindfallConfig>(
                        File.ReadAllText(projectConfigPath), JsonOptions);
                    if (proj is not null)
                        config = Merge(config, proj);
                }
                catch
                {
                    // Ignore malformed project override; never weaken baseline privacy rules.
                }
            }
        }

        return config;
    }

    private static readonly Lock Writing = new();

    /// <summary>Changes single settings and leaves the rest of the file as its owner wrote it.</summary>
    public static void Change(params (string Name, object? Value)[] settings)
    {
        WindfallPaths.EnsureDirectories();
        lock (Writing) Change(WindfallPaths.GlobalConfigPath, settings);
    }

    internal static void Change(string path, (string Name, object? Value)[] settings)
    {
        JsonObject all = [];
        if (File.Exists(path))
        {
            // A file with a mistake in it is somebody's work. It is put aside, not written over.
            try { all = JsonNode.Parse(File.ReadAllText(path), null, new JsonDocumentOptions { CommentHandling = JsonCommentHandling.Skip, AllowTrailingCommas = true }) as JsonObject ?? []; }
            catch (JsonException) { File.Copy(path, path + ".unreadable", overwrite: true); }
        }
        foreach (var (name, value) in settings)
        {
            var key = all.Select(p => p.Key).FirstOrDefault(k => k.Equals(name, StringComparison.OrdinalIgnoreCase)) ?? JsonNamingPolicy.CamelCase.ConvertName(name);
            all[key] = JsonSerializer.SerializeToNode(value, JsonOptions);
        }
        var tmp = path + ".tmp";
        File.WriteAllText(tmp, all.ToJsonString(JsonOptions));
        File.Move(tmp, path, overwrite: true);
    }

    public static void SaveGlobal(WindfallConfig config)
    {
        WindfallPaths.EnsureDirectories();
        var tmp = WindfallPaths.GlobalConfigPath + ".tmp";
        File.WriteAllText(tmp, JsonSerializer.Serialize(config, JsonOptions));
        File.Move(tmp, WindfallPaths.GlobalConfigPath, overwrite: true);
    }

    public static string? FindProjectConfig(string startDir)
    {
        var dir = new DirectoryInfo(startDir);
        while (dir is not null)
        {
            var candidate = Path.Combine(dir.FullName, ".agents", "windfall.json");
            if (File.Exists(candidate))
                return candidate;
            if (Directory.Exists(Path.Combine(dir.FullName, ".git")))
                break;
            dir = dir.Parent;
        }
        return null;
    }

    private static WindfallConfig Merge(WindfallConfig baseCfg, ProjectWindfallConfig proj)
    {
        var excludeProcs = baseCfg.PrivacyExcludeProcesses
            .Concat(proj.PrivacyExcludeProcesses ?? [])
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToArray();

        var excludeTitles = baseCfg.PrivacyExcludeTitlePatterns
            .Concat(proj.PrivacyExcludeTitlePatterns ?? [])
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToArray();

        var protectedControls = baseCfg.ProtectedControlPatterns
            .Concat(proj.ProtectedControlPatterns ?? [])
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToArray();

        return baseCfg with
        {
            DefaultSafetyMode = proj.DefaultSafetyMode ?? baseCfg.DefaultSafetyMode,
            DefaultTargetApps = proj.DefaultTargetApps ?? baseCfg.DefaultTargetApps,
            PrivacyExcludeProcesses = excludeProcs,
            PrivacyExcludeTitlePatterns = excludeTitles,
            ProtectedControlPatterns = protectedControls
        };
    }

    /// <summary>Whether a program or a file with that name is one the user keeps from the assistant. "LastPass Universal Windows Installer" is LastPass, and so is lastpass_export.csv.</summary>
    public static bool IsPrivateName(string name, WindfallConfig config) => IsWindowPrivacyExcluded(name, name, config) ||
        // Windows' own dialog for giving somebody rights has an everyday word for a name.
        config.PrivacyExcludeProcesses.Concat(BuiltIn.PrivacyExcludeProcesses).Any(p => p != "consent" && name.Contains(p, StringComparison.OrdinalIgnoreCase));

    public static bool IsWindowPrivacyExcluded(string processName, string title, WindfallConfig config)
    {
        var normProc = processName.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
            ? processName[..^4]
            : processName;

        if (config.PrivacyExcludeProcesses.Concat(BuiltIn.PrivacyExcludeProcesses).Any(p =>
            normProc.Equals(p.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? p[..^4] : p,
                StringComparison.OrdinalIgnoreCase)))
        {
            return true;
        }

        if (!string.IsNullOrEmpty(title) &&
            (config.PrivacyExcludeTitlePatterns.Concat(BuiltIn.PrivacyExcludeTitlePatterns).Any(pat =>
                title.Contains(pat, StringComparison.OrdinalIgnoreCase)) ||
             BankPages.Is(title)))
        {
            return true;
        }

        return false;
    }
}
