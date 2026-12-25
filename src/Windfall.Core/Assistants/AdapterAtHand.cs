using System.Text.Json;
using System.Text.Json.Nodes;

namespace Windfall.Core.Assistants;

/// <summary>
/// The adapters some assistants are spoken to through, kept in Windfall's own folder and run by Node itself. Npx looks through what it has fetched every time, and starts Node
/// three times on the way: 2.2 seconds until the adapter answers, against 0.8 like this (measured on 25 December 2026). Until one is here, or when it is not whole, npx sees to it.
/// </summary>
internal static class AdapterAtHand
{
    public static string Above => Path.Combine(Safety.WindfallPaths.DataDir, "adapters");

    /// <summary>What Node is to run, or null when it is not here as it should be.</summary>
    /// <param name="adapter">As npm knows it, with its version: "@agentclientprotocol/claude-agent-acp@0.119.2".</param>
    public static string? Script(string above, string adapter) => ScriptIn(Folder(above, adapter), adapter);

    /// <summary>Fetches it, unless it is here already.</summary>
    /// <param name="npm">Runs npm with what it is told, and says how that ended.</param>
    /// <param name="leaveOut">Whether the copy of the assistant that comes along is left out: a quarter of a gigabyte, of no use when the user's own is used.</param>
    /// <returns>Whether it is here now, or null when it did come and still cannot be used from here.</returns>
    public static async Task<bool?> FetchAsync(string above, string adapter, bool leaveOut, Func<IReadOnlyList<string>, Task<int>> npm)
    {
        if (Script(above, adapter) is not null) return true;
        string folder = Folder(above, adapter), coming = folder + ".new";
        try
        {
            Clear(coming);
            Directory.CreateDirectory(coming);
            // The copy is left out here and not where the adapter is started: whatever the assistant itself runs would be told the same, such as an installation in one of
            // the user's own projects.
            if (await npm(["install", "--prefix", coming, "--no-save", "--no-audit", "--no-fund", "--loglevel=error", .. leaveOut ? ["--omit=optional"] : Array.Empty<string>(), adapter]) != 0) return false;
            if (ScriptIn(coming, adapter) is null) return null;
            // All of it or nothing: half of it would be taken for the whole.
            Clear(folder);
            Directory.Move(coming, folder);
            foreach (var older in Directory.EnumerateDirectories(above, Name(adapter)[..(Name(adapter).LastIndexOf('@') + 1)] + "*").Where(f => !f.Equals(folder, StringComparison.OrdinalIgnoreCase))) Clear(older);
            return true;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return Script(above, adapter) is not null ? true : null; }
        finally
        {
            try { Clear(coming); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* Written over the next time. */ }
        }
    }

    private static string Name(string adapter) => adapter[(adapter.LastIndexOf('/') + 1)..];

    private static string Folder(string above, string adapter) => Path.Combine(above, Name(adapter));

    private static void Clear(string folder)
    {
        if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
    }

    private static string? ScriptIn(string folder, string adapter)
    {
        var at = adapter.LastIndexOf('@');
        var package = Path.Combine(folder, "node_modules", adapter[..at]);
        try
        {
            var its = JsonNode.Parse(File.ReadAllText(Path.Combine(package, "package.json")));
            if (its.At("version").Text() != adapter[(at + 1)..]) return null;
            var script = its.At("bin") is JsonObject { Count: 1 } bins ? bins.First().Value.Text() : its.At("bin").Text();
            return script is not null && Path.GetFullPath(Path.Combine(package, script)) is var file && file.EndsWith(".js", StringComparison.OrdinalIgnoreCase) && File.Exists(file) ? file : null;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { return null; }
    }
}
