using System.ComponentModel;
using System.Diagnostics;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace Windfall.Core.Assistants;

/// <summary>It could not be done, in words for the user.</summary>
public sealed class AppLinkProblem(string message, Exception? inner = null) : Exception(message, inner);

/// <summary>An app with an assistant of its own, which can be given Windfall's tools and then use the computer through Windfall, with the same questions first.</summary>
/// <param name="name">What the app is called.</param>
/// <param name="then">What the user has to do in the app before it notices.</param>
public abstract class AppLink(string id, string name, string then)
{
    internal const string Entry = "windfall";

    // Windfall looks them over when it starts, and the user can be at a switch by then.
    private static readonly SemaphoreSlim OneAtATime = new(1, 1);

    public string Id => id;
    public string Name => name;
    public virtual string Then => then;

    public abstract bool IsHere { get; }

    /// <summary>The program it has been told to start to reach Windfall, or null when it has not been told.</summary>
    public abstract string? Target { get; }

    /// <summary>Tells it, or takes it back. What else is in its settings stays as it is.</summary>
    /// <exception cref="AppLinkProblem">Nothing was changed, and this is why.</exception>
    public async Task SetAsync(bool on, CancellationToken ct = default)
    {
        // One change at a time. Most are over at once, and the slowest is given twenty seconds.
        await OneAtATime.WaitAsync(ct);
        try { await ChangeAsync(on, ct); }
        finally { OneAtATime.Release(); }
    }

    protected abstract Task ChangeAsync(bool on, CancellationToken ct);

    internal static bool Same(string one, string other) => one.Replace('/', '\\').Equals(other.Replace('/', '\\'), StringComparison.OrdinalIgnoreCase);

    /// <summary>Has the app's own program do something, with nothing on the screen.</summary>
    protected async Task RunAsync(string? program, string[] arguments, CancellationToken ct)
    {
        try
        {
            var start = new ProcessStartInfo(program ?? throw new AppLinkProblem($"{Name} was not found on this computer."))
            {
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
                WorkingDirectory = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)
            };
            foreach (var argument in arguments) start.ArgumentList.Add(argument);
            using var process = Process.Start(start) ?? throw new IOException();
            process.StandardInput.Close();
            process.OutputDataReceived += (_, _) => { };
            process.ErrorDataReceived += (_, _) => { };
            process.BeginOutputReadLine();
            process.BeginErrorReadLine();
            using var patience = CancellationTokenSource.CreateLinkedTokenSource(ct);
            patience.CancelAfter(TimeSpan.FromSeconds(20));
            try { await process.WaitForExitAsync(patience.Token); }
            catch (OperationCanceledException)
            {
                process.Kill(entireProcessTree: true);
                ct.ThrowIfCancellationRequested();
                throw new AppLinkProblem($"{Name} did not answer. Try again.");
            }
        }
        catch (Exception ex) when (ex is IOException or Win32Exception or InvalidOperationException) { throw new AppLinkProblem($"{Name} could not be started.", ex); }
    }
}

/// <summary>The apps Windfall can be added to with a switch. Where each keeps its tools is in its own documentation, read on 20 December 2026.</summary>
public sealed class AppLinks
{
    private readonly IReadOnlyList<AppLink> _all;

    /// <param name="toolsFile">Windfall.Mcp.exe.</param>
    /// <param name="pluginFolder">Windfall's plugin for Antigravity, as it comes with the program.</param>
    /// <param name="keep">Where an app's settings are kept as they were before they were changed.</param>
    public AppLinks(string toolsFile, string pluginFolder, string keep) : this(toolsFile, pluginFolder, keep,
        Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), command => AssistantCatalog.Find(command)) { }

    internal AppLinks(string toolsFile, string pluginFolder, string keep, string home, string roaming, string local, Func<string, string?> find)
    {
        ToolsFile = toolsFile;
        const string again = "If it is open, close it and open it again.";
        _all =
        [
            new PluginLink("antigravity", "Antigravity", again, () => find("agy"), Path.Combine(home, ".gemini", "config"), pluginFolder, toolsFile),
            new FileLink("claude", "Claude", again, ClaudeFolder(roaming, local), "claude_desktop_config.json", toolsFile, keep),
            new CommandLink("claude-code", "Claude Code", again, () => find("claude"), ["mcp", "add", "--scope", "user", AppLink.Entry, "--", toolsFile], ["mcp", "remove", "--scope", "user", AppLink.Entry],
                () => FileLink.TargetIn(Path.Combine(home, ".claude.json"))),
            new CommandLink("codex", "Codex", again, () => find("codex"), ["mcp", "add", AppLink.Entry, "--", toolsFile], ["mcp", "remove", AppLink.Entry],
                () => CommandLink.TargetInToml(Path.Combine(home, ".codex", "config.toml"))),
            new FileLink("cursor", "Cursor", again, Path.Combine(home, ".cursor"), "mcp.json", toolsFile, keep),
            new CommandLink("gemini", "Gemini CLI", again, () => find("gemini"), ["mcp", "add", "--scope", "user", AppLink.Entry, toolsFile], ["mcp", "remove", "--scope", "user", AppLink.Entry],
                () => FileLink.TargetIn(Path.Combine(home, ".gemini", "settings.json"))),
            // One file for both: VS Code reads what Copilot's own program has been given.
            new FileLink("copilot", "GitHub Copilot and VS Code", again,
                Directory.Exists(Path.Combine(home, ".copilot")) || Directory.Exists(Path.Combine(roaming, "Code")) ? Path.Combine(home, ".copilot") : null, "mcp-config.json", toolsFile, keep)
        ];
    }

    public string ToolsFile { get; }

    /// <summary>Those that are on this computer.</summary>
    public IReadOnlyList<AppLink> Here => [.. _all.Where(a => a.IsHere)];

    /// <summary>What to put in the settings of any other app that speaks the Model Context Protocol.</summary>
    public string ForOthers => new JsonObject { ["mcpServers"] = new JsonObject { [AppLink.Entry] = new JsonObject { ["command"] = ToolsFile } } }.ToJsonString(FileLink.Written);

    /// <summary>Whether any of them has been given Windfall.</summary>
    public bool AreUsed => Here.Any(a => IsWindfall(a.Target));

    private static bool IsWindfall(string? target) => Path.GetFileName(target)?.Equals("Windfall.Mcp.exe", StringComparison.OrdinalIgnoreCase) == true;

    /// <summary>Shows those that have Windfall to where it is now, such as after it was installed in another way than before.</summary>
    public async Task FollowAsync()
    {
        // Something else can have the same name, and is none of Windfall's business.
        foreach (var app in Here)
            try { if (app.Target is { } target && !AppLink.Same(target, ToolsFile) && IsWindfall(target)) await app.SetAsync(true); }
            catch (AppLinkProblem) { /* Its switch in the settings tells the same, when somebody asks for it. */ }
    }

    /// <summary>Takes Windfall out of all the apps it has been added to.</summary>
    public async Task LeaveAsync(CancellationToken ct = default)
    {
        // Those that take a moment last: a file is changed at once, and a program has to be started.
        foreach (var app in Here.OrderBy(a => a is CommandLink))
            try { if (app.Target is { } target && AppLink.Same(target, ToolsFile)) await app.SetAsync(false, ct); }
            catch (Exception ex) when (ex is AppLinkProblem or OperationCanceledException) { /* It will say itself that Windfall is gone. */ }
    }

    // The one from Microsoft's store has folders of its own, and does not see a change in the ordinary one once it has written there.
    private static string ClaudeFolder(string roaming, string local)
    {
        var packages = Path.Combine(local, "Packages");
        var own = Directory.Exists(packages) ? Directory.EnumerateDirectories(packages, "Claude_*").Select(p => Path.Combine(p, "LocalCache", "Roaming", "Claude")).FirstOrDefault(Directory.Exists) : null;
        return own ?? Path.Combine(roaming, "Claude");
    }
}

/// <summary>An app that keeps its tools in a file of its own, under "mcpServers".</summary>
internal sealed class FileLink(string id, string name, string then, string? folder, string file, string toolsFile, string keep) : AppLink(id, name, then)
{
    internal static readonly JsonSerializerOptions Written = new() { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    // Copilot's own program makes its folder the first time it is used, and VS Code does not wait for that.
    public override bool IsHere => folder is not null && (Id == "copilot" || Directory.Exists(folder));

    private string File => Path.Combine(folder!, file);

    public override string? Target => TargetIn(File);

    internal static string? TargetIn(string file)
    {
        try
        {
            return System.IO.File.Exists(file) && JsonNode.Parse(System.IO.File.ReadAllText(file)) is JsonObject all && all["mcpServers"] is JsonObject servers && servers[Entry] is JsonObject entry &&
                // Somebody has switched it off in the app itself.
                !(entry["disabled"] is JsonValue off && off.TryGetValue<bool>(out var isOff) && isOff) ? entry["command"]?.ToString() ?? "" : null;
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException or ArgumentException) { return null; }
    }

    protected override Task ChangeAsync(bool on, CancellationToken ct) => Task.Run(() =>
    {
        try
        {
            // The file may only point to where the user really keeps it.
            var exists = System.IO.File.Exists(File);
            var path = exists ? new FileInfo(File).ResolveLinkTarget(returnFinalTarget: true)?.FullName ?? File : File;
            var before = exists ? System.IO.File.ReadAllText(path) : "";
            if (string.IsNullOrWhiteSpace(before) && !on) return;
            var all = string.IsNullOrWhiteSpace(before) ? [] : JsonNode.Parse(before) as JsonObject ?? throw new JsonException();
            if (all["mcpServers"] is { } there and not JsonObject) throw new JsonException();
            var servers = all["mcpServers"] as JsonObject;
            if (on)
            {
                if (servers is null) all["mcpServers"] = servers = [];
                // What else the user has said about it stays.
                if (servers[Entry] is not JsonObject entry) servers[Entry] = entry = [];
                entry.Remove("disabled");
                entry["command"] = toolsFile;
                entry["args"] = new JsonArray();
                // These two want to know what kind it is, and Copilot which of the tools it may use.
                if (Id is "copilot" or "cursor") entry["type"] = "stdio";
                if (Id is "copilot") entry["tools"] ??= new JsonArray("*");
            }
            else if (servers?.Remove(Entry) != true) return;

            if (before.Length > 0)
            {
                Directory.CreateDirectory(keep);
                System.IO.File.WriteAllText(Path.Combine(keep, $"{Id}-{file}"), before);
            }
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            // Written beside it and put in its place in one go, so that nobody ever reads half of it.
            var next = $"{path}.{Guid.NewGuid():N}.tmp";
            System.IO.File.WriteAllText(next, all.ToJsonString(As(before)) + "\n");
            System.IO.File.Move(next, path, overwrite: true);
        }
        catch (Exception ex) when (ex is JsonException or ArgumentException) { throw new AppLinkProblem($"{Name}'s settings could not be read, so nothing was changed.", ex); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { throw new AppLinkProblem($"{Name}'s settings could not be changed. Close it and try again.", ex); }
    }, ct);

    // With the same indentation as it had.
    private static JsonSerializerOptions As(string before)
    {
        var first = Regex.Match(before, @"\{\r?\n([ \t]+)""").Groups[1].Value;
        return first.Length is 0 or > 8 ? Written : new(Written) { IndentCharacter = first[0], IndentSize = first.Length, NewLine = before.Contains("\r\n") ? "\r\n" : "\n" };
    }
}

/// <summary>An app with a command of its own for adding tools. Its settings are written by itself all the time, so it has to be the one to change them.</summary>
internal sealed partial class CommandLink(string id, string name, string then, Func<string?> find, string[] add, string[] remove, Func<string?> target) : AppLink(id, name, then)
{
    public override bool IsHere => find() is not null;

    public override string? Target => target();

    internal static string? TargetInToml(string file)
    {
        try { return File.Exists(file) && Section().Match(File.ReadAllText(file)) is { Success: true } found ? (found.Groups[2].Success ? Regex.Unescape(found.Groups[2].Value) : found.Groups[1].Value) : null; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException) { return null; }
    }

    protected override async Task ChangeAsync(bool on, CancellationToken ct)
    {
        // It does not replace one that is there already.
        if (on && Target is not null) await RunAsync(find(), remove, ct);
        await RunAsync(find(), on ? add : remove, ct);
        if (on ? Target is not { } now || !Same(now, add[^1]) : Target is not null) throw new AppLinkProblem($"{Name} did not accept the change.");
    }

    // Up to the next line that begins with a bracket, which is where the next part begins.
    [GeneratedRegex("""^\[mcp_servers\.(?:"windfall"|windfall)\](?:(?!^\[)[\s\S])*?^command\s*=\s*(?:'([^']*)'|"((?:[^"\\]|\\.)*)")""", RegexOptions.Multiline)]
    private static partial Regex Section();
}

/// <summary>Antigravity, which takes a whole folder: the tools, the rules for using them, and what they are good for.</summary>
internal sealed class PluginLink(string id, string name, string then, Func<string?> find, string settings, string source, string toolsFile) : AppLink(id, name, then)
{
    private string Folder => Path.Combine(settings, "plugins", Entry);

    public override bool IsHere => Directory.Exists(settings) && Directory.Exists(source);

    public override string? Target => IsSwitchedOff ? null : FileLink.TargetIn(Path.Combine(Folder, "mcp_config.json"));

    public override string Then => IsSwitchedOff ? "Then choose Enable there, under Plugins, Installed." : base.Then;

    // A plugin is on from the start, until somebody switches it off in Antigravity.
    private bool IsSwitchedOff
    {
        get
        {
            var file = Path.Combine(settings, "config.json");
            try { return File.Exists(file) && JsonNode.Parse(File.ReadAllText(file)) is JsonObject all && all["plugins"] is JsonObject plugins && plugins[Entry] is JsonObject entry && entry["enabled"] is JsonValue on && on.TryGetValue<bool>(out var isOn) && !isOn; }
            catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException or ArgumentException) { return false; }
        }
    }

    protected override async Task ChangeAsync(bool on, CancellationToken ct)
    {
        await PutAsync(on, ct);
        // Antigravity's own program is asked to switch it on again. Without one, the user is told where to do it.
        if (on && IsSwitchedOff && find() is { } agy) await RunAsync(agy, ["plugin", "enable", Entry], ct);
    }

    private Task PutAsync(bool on, CancellationToken ct) => Task.Run(() =>
    {
        try
        {
            if (Directory.Exists(Folder)) Clear(Folder);
            if (!on) return;
            foreach (var file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories))
            {
                var to = Path.Combine(Folder, Path.GetRelativePath(source, file));
                Directory.CreateDirectory(Path.GetDirectoryName(to)!);
                // Antigravity reads JSON with slashes of either kind, and those that lean forward need no care.
                if (Path.GetFileName(file) == "mcp_config.json") File.WriteAllText(to, File.ReadAllText(file).Replace("__WINDFALL_MCP__", toolsFile.Replace('\\', '/')));
                else File.Copy(file, to, overwrite: true);
            }
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { throw new AppLinkProblem($"{Name}'s plugin folder could not be changed. Close {Name} and try again.", ex); }
    }, ct);

    // An earlier Windfall had its whole program in "bin", and some of it can be in use. That is left, for without the files that name it nobody starts it again.
    private static void Clear(string folder, bool canBeInUse = false)
    {
        // Somebody who works on the plugin can have it somewhere else, with only a link to it here. The link goes, and what it leads to stays.
        if ((File.GetAttributes(folder) & FileAttributes.ReparsePoint) != 0) { Directory.Delete(folder); return; }
        foreach (var file in Directory.GetFiles(folder))
            try { File.Delete(file); }
            catch (Exception ex) when (canBeInUse && ex is (IOException or UnauthorizedAccessException)) { }
        foreach (var inner in Directory.GetDirectories(folder)) Clear(inner, canBeInUse || Path.GetFileName(inner) is "bin");
        if (Directory.GetFileSystemEntries(folder).Length == 0) Directory.Delete(folder);
    }
}
