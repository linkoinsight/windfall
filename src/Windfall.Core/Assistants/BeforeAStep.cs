using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>
/// Gemini's program runs a command before a step that can change something, and waits for it (antigravity.google/docs/hooks). Which one is read in the folders it works in, and Windfall gives it one
/// more for that, so that nothing of it lies among the user's own files. The command is Windfall.Mcp.exe, and by it Windfall keeps what the step is about before it is changed.
/// </summary>
public static class BeforeAStep
{
    /// <summary>What Windfall.Mcp.exe is started with for this, followed by whom the assistant is for.</summary>
    public const string Word = "before";

    /// <summary>Puts down what is to be run, and gives the words that have the program read it. Null when it could not be put down.</summary>
    internal static IReadOnlyList<string>? Told(string beside, string toolsFile, AssistantRole role)
    {
        var folder = Path.Combine(beside, role.ToString());
        // A path with spaces is only read as one by the command line when something stands before it.
        var hook = new JsonObject { ["type"] = "command", ["command"] = $"call \"{toolsFile}\" {Word} {role}", ["timeout"] = 10 };
        var hooks = new JsonObject { ["windfall"] = new JsonObject { ["PreToolUse"] = new JsonArray(new JsonObject { ["matcher"] = "run_command|write_file|edit_file", ["hooks"] = new JsonArray(hook) }) } };
        try
        {
            Directory.CreateDirectory(Path.Combine(folder, ".agents"));
            File.WriteAllText(Path.Combine(folder, ".agents", "hooks.json"), hooks.ToJsonString());
            return ["--add-dir", folder];
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return null; }
    }

    /// <summary>The step as it is told of: its number, and what it was given.</summary>
    public static (string Id, string Given)? Step(JsonNode? told) =>
        told.At("toolCall") is { } step && step.At("id").Text() is { Length: > 0 } id ? (id, step.At("args")?.ToJsonString() ?? "") : null;

    /// <summary>
    /// What it is answered. A file that was there before, and not in the folder it works in, is the user's own, and is not written in without a question. By itself it would only look at whether the file lies
    /// in a project that keeps its history, or whether the user has allowed it for other work. Everything else is left to its own judgement.
    /// </summary>
    public static string Answer(JsonNode? told)
    {
        try
        {
            return told.At("toolCall").At("args").At("Path").Text() is { Length: > 0 } path && told.At("cwd").Text() is { Length: > 0 } own && Path.GetFullPath(path, own) is var file && File.Exists(file) &&
                !file.StartsWith(Path.TrimEndingDirectorySeparator(Path.GetFullPath(own)) + '\\', StringComparison.OrdinalIgnoreCase)
                ? """{"decision":"force_ask","reason":"The file was there before."}""" : "{}";
        }
        // Then it cannot be written either.
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or IOException) { return "{}"; }
    }
}
