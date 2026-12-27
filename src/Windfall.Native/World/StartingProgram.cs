using System.ComponentModel;
using System.Diagnostics;
using Windfall.Core.Models;

namespace Windfall.Native.World;

/// <summary>A program that was started with a press and has not shown itself yet. On a slow computer that can take half a minute, and until then it looks as if nothing had happened.</summary>
public static class StartingProgram
{
    private static readonly int Session = Process.GetCurrentProcess().SessionId;

    /// <summary>Whether a program called what was pressed has been started since then, and is still running without a window.</summary>
    public static bool IsOnItsWay(string? pressed, DateTime since)
    {
        if (Letters(pressed).Length < 4) return false;
        foreach (var program in Process.GetProcesses())
            using (program)
                if (Ask(program, p => p.SessionId == Session && p.StartTime >= since && p.MainWindowHandle == nint.Zero &&
                                      (IsCalled(pressed, p.ProcessName) || IsCalled(pressed, p.MainModule?.FileVersionInfo.FileDescription)))) return true;
        return false;
    }

    /// <summary>The window of a program that has been started since then, whatever it is called.</summary>
    public static WindowInfo? Shown(IEnumerable<WindowInfo> windows, DateTime since) => windows.FirstOrDefault(w =>
    {
        try
        {
            using var program = Process.GetProcessById(w.ProcessId);
            return Ask(program, p => p.StartTime >= since);
        }
        catch (ArgumentException) { return false; }
    });

    /// <summary>"Thunderbird" and thunderbird.exe, "Blender 5.3" and blender.exe, "Word" and WINWORD.EXE.</summary>
    internal static bool IsCalled(string? pressed, string? program) =>
        (Letters(pressed), Letters(program)) is ({ Length: >= 4 } said, { Length: >= 4 } own) && (said.Contains(own, StringComparison.Ordinal) || own.Contains(said, StringComparison.Ordinal));

    private static string Letters(string? text) => string.Concat((text ?? "").Where(char.IsLetter)).ToLowerInvariant();

    // One may end while it is looked at, or belong to somebody else.
    private static bool Ask(Process program, Func<Process, bool> question)
    {
        try { return question(program); }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or NotSupportedException) { return false; }
    }
}
