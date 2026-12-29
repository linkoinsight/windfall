using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>
/// Gemini's program runs a command before a step that can change something, and waits for it (antigravity.google/docs/hooks). Which one is read in the folders it works in, and Windfall gives it one
/// more for that, so that nothing of it lies among the user's own files. The command is Windfall.Mcp.exe, and by it Windfall keeps what the step is about before it is changed.
/// A command that fails or takes too long stops nothing, and the program brings itself up to date. So <see cref="AssistantClient.WasToldOf"/> counts, and one that no longer tells is not left to judge.
/// </summary>
public static class BeforeAStep
{
    /// <summary>What Windfall.Mcp.exe is started with for this, followed by whom the assistant is for.</summary>
    public const string Word = "before";

    /// <summary>The step waits for ten seconds and no longer, and it has to be answered also when it takes long to keep everything.</summary>
    public static readonly TimeSpan Keeps = TimeSpan.FromSeconds(6);

    /// <summary>Puts down what is to be run, and gives the words that have the program read it. Null when it could not be put down.</summary>
    internal static IReadOnlyList<string>? Told(string beside, string toolsFile, AssistantRole role)
    {
        var folder = Path.Combine(beside, role.ToString());
        // A path with spaces is only read as one by the command line when something stands before it.
        var hook = new JsonObject { ["type"] = "command", ["command"] = $"call \"{toolsFile}\" {Word} {role}", ["timeout"] = 10 };
        var hooks = new JsonObject { ["windfall"] = new JsonObject { ["PreToolUse"] = new JsonArray(new JsonObject { ["matcher"] = "run_command|write_file|edit_file|generate_image|manage_task", ["hooks"] = new JsonArray(hook) }) } };
        try
        {
            Directory.CreateDirectory(Path.Combine(folder, ".agents"));
            File.WriteAllText(Path.Combine(folder, ".agents", "hooks.json"), hooks.ToJsonString());
            return ["--add-dir", folder];
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return null; }
    }

    private const string Ask = """{"decision":"force_ask","reason":"The file was there before."}""";

    /// <summary>The step as it is told of: its number, and what it was given.</summary>
    public static (string Id, string Given)? Step(JsonNode? told) =>
        told.At("toolCall") is { } step && step.At("id").Text() is { Length: > 0 } id ? (id, step.At("args")?.ToJsonString() ?? "") : null;

    /// <summary>
    /// What it is answered. A file that was there before, and not in the folder it works in, is the user's own, and is not written in without a question. By itself it would only look at whether the file lies
    /// in a project that keeps its history, or whether the user has allowed it for other work. Everything else is left to its own judgement. What cannot be made out is asked about.
    /// </summary>
    public static string Answer(JsonNode? told)
    {
        try
        {
            if (told.At("toolCall").At("name").Text() is not { } tool) return Ask;
            if (told.At("toolCall").At("args").At("Path").Text() is not { Length: > 0 } path) return tool is "write_file" or "edit_file" ? Ask : "{}";
            var own = told.At("cwd").Text() is { Length: > 0 } its ? Path.GetFullPath(its) : null;
            var file = own is null ? path : Path.GetFullPath(path, own);
            return File.Exists(file) && (own is null || !file.StartsWith(Path.TrimEndingDirectorySeparator(own) + '\\', StringComparison.OrdinalIgnoreCase)) ? Ask : "{}";
        }
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or IOException) { return Ask; }
    }
}
