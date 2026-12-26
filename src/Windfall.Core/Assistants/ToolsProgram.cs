using System.Collections.Concurrent;
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using System.Text.Json.Nodes;
using Windfall.Core.Safety;

namespace Windfall.Core.Assistants;

/// <summary>
/// Windfall.Mcp.exe, before anybody needs it. Windows looks a program over the first time it is started, which can take eleven seconds after an update, and an assistant gives up on its tools after ten:
/// it then says for the rest of the conversation that it cannot reach the computer.
/// </summary>
public static class ToolsProgram
{
    private static readonly ConcurrentDictionary<string, Lazy<Task>> Known = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>Starts it once and lets it end, the first time this is asked. Done when Windows has nothing more to look at.</summary>
    public static Task ReadyAsync(string file) => Known.GetOrAdd(file, f => new Lazy<Task>(() => Task.Run(() => StartOnceAsync(f)))).Value;

    private static async Task StartOnceAsync(string file)
    {
        if (!File.Exists(file)) return;
        try
        {
            using var program = Process.Start(new ProcessStartInfo(file) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true });
            if (program is null) return;
            // It ends when there is nobody to talk to.
            program.StandardInput.Close();
            try { await program.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(30)); }
            catch (TimeoutException) { program.Kill(); }
        }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or IOException) { /* Whoever needs it will say what is wrong. */ }
    }

    /// <summary>Beside the copy: where Windfall itself is, for when it has to be started.</summary>
    public const string WhereWindfallIs = "windfall.txt";

    private static readonly Lock OneAtATime = new();

    /// <summary>
    /// A copy in a folder of its own, for other apps. They keep it running for as long as they are open, and an update ends whatever runs in Windfall's own folder: they would be left without it, all day
    /// with an editor that is never closed. The copy goes on, and finds the new Windfall by itself. One that is running is left as it is until another time, so an older one has to be understood too.
    /// </summary>
    /// <param name="file">The one that came with Windfall.</param>
    /// <returns>Whether the copy is of this one now.</returns>
    public static bool CopyTo(string folder, string file)
    {
        lock (OneAtATime)
            try
            {
                string next = folder + ".new", before = folder + ".old", from = Path.GetDirectoryName(file)!, windfall = StoreApp.Family is null ? Path.Combine(from, "Windfall.exe") : StoreApp.Itself, where = Path.Combine(folder, WhereWindfallIs);
                // The computer was switched off in the middle of it.
                if (!Directory.Exists(folder) && Directory.Exists(before)) Directory.Move(before, folder);
                var copy = new FileInfo(Path.Combine(folder, Path.GetFileName(file)));
                if (copy.Exists && copy.LastWriteTimeUtc == File.GetLastWriteTimeUtc(file) && File.Exists(where) && File.ReadAllText(where) == windfall) return true;
                if (!File.Exists(file) || Copies(folder).Count > 0) return false;
                foreach (var left in new[] { next, before }) if (Directory.Exists(left)) Directory.Delete(left, recursive: true);
                Directory.CreateDirectory(next);
                foreach (var name in FilesOf(file)) if (Path.Combine(from, name) is var part && File.Exists(part)) File.Copy(part, Path.Combine(next, name));
                File.WriteAllText(Path.Combine(next, WhereWindfallIs), windfall);
                // All of it or nothing: an app can start it at any moment.
                if (Directory.Exists(folder)) Directory.Move(folder, before);
                try { Directory.Move(next, folder); }
                catch when (Directory.Exists(before)) { Directory.Move(before, folder); throw; }
                Known.TryRemove(copy.FullName, out _);
                if (Directory.Exists(before)) Directory.Delete(before, recursive: true);
                return true;
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException) { return false; /* The one there is still works. */ }
    }

    /// <summary>Those of the copy that are running, for whoever is to take it away.</summary>
    public static IReadOnlyList<Process> Copies(string folder) => [.. Process.GetProcessesByName("Windfall.Mcp").Where(p =>
    {
        try { return p.MainModule?.FileName.StartsWith(Path.TrimEndingDirectorySeparator(folder) + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase) == true; }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException) { return false; }
    })];

    // It lies among the hundreds of files Windfall itself needs, and tells which of them are its own.
    private static HashSet<string> FilesOf(string file)
    {
        var name = Path.GetFileNameWithoutExtension(file);
        var needs = Path.ChangeExtension(file, ".deps.json");
        var all = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { Path.GetFileName(file), name + ".dll", name + ".deps.json", name + ".runtimeconfig.json" };
        foreach (var target in JsonNode.Parse(File.ReadAllText(needs))!["targets"]!.AsObject())
            foreach (var library in target.Value!.AsObject())
                foreach (var kind in new[] { "runtime", "native" })
                    if (library.Value![kind] is JsonObject files) all.UnionWith(files.Select(f => Path.GetFileName(f.Key)));
        return all;
    }
}
