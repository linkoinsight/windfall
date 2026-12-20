using System.Collections.Concurrent;
using System.ComponentModel;
using System.Diagnostics;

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
}
