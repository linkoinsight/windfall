using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Text.RegularExpressions;
using Windfall.Core.Models;

namespace Windfall.Native.World;

/// <summary>A program that was opened and has not shown itself yet. On a slow computer that can take half a minute, and until then it looks as if nothing had happened.</summary>
public static partial class StartingProgram
{
    private static readonly int Session = Process.GetCurrentProcess().SessionId;
    private static readonly string Windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows) + Path.DirectorySeparatorChar;

    /// <summary>Where programs are opened: the desktop, the taskbar, a folder and the Start menu with its search.</summary>
    public static bool IsOpenedFrom(WindowInfo? window) =>
        window?.ProcessName.ToLowerInvariant() is "explorer" or "startmenuexperiencehost" or "searchhost" or "searchapp" or "shellexperiencehost";

    /// <summary>The program called what was opened, if it has been started since then and runs without a window. One that ran before has its window already, or hands over to the one that has.</summary>
    public static int? OnItsWay(string? opened, DateTime since)
    {
        if (Words(opened).Length == 0) return null;
        var all = Process.GetProcesses();
        try
        {
            var mine = all.Where(p => Ask(p, x => x.SessionId == Session)).ToList();
            return mine.FirstOrDefault(p => Ask(p, x => x.StartTime >= since && x.MainWindowHandle == nint.Zero && IsIt(opened, x)) &&
                                            !mine.Any(other => other.ProcessName == p.ProcessName && Ask(other, x => x.StartTime < since)))?.Id;
        }
        finally { foreach (var p in all) p.Dispose(); }
    }

    public static bool IsRunning(int id)
    {
        try
        {
            using var program = Process.GetProcessById(id);
            return Ask(program, p => !p.HasExited);
        }
        catch (ArgumentException) { return false; }
    }

    /// <summary>Its window, also when another of its programs has made it, as LibreOffice's and Blender's do.</summary>
    public static bool HasWindow(IEnumerable<WindowInfo> windows, string? opened, DateTime since) => windows.Any(w =>
    {
        if (w.IsMinimized || w.IsPrivacyExcluded) return false;
        try
        {
            using var program = Process.GetProcessById(w.ProcessId);
            return Ask(program, p => p.StartTime >= since && IsIt(opened, p));
        }
        catch (ArgumentException) { return false; }
    });

    /// <summary>"Thunderbird" and thunderbird.exe, "Blender 5.3" and blender.exe, "Word" and "Microsoft Word": the words of one are all in the other.</summary>
    internal static bool IsCalled(string? opened, string? program) =>
        (Words(opened), Words(program)) is ({ Length: > 0 } said, { Length: > 0 } own) && (said.All(own.Contains) || own.All(said.Contains));

    // What lies in Windows' own folder are its helpers, and they come and go all the time.
    private static bool IsIt(string? opened, Process program) =>
        program.MainModule is { } file && !file.FileName.StartsWith(Windows, StringComparison.OrdinalIgnoreCase) &&
        (IsCalled(opened, program.ProcessName) || IsCalled(opened, file.FileVersionInfo.FileDescription));

    private static string[] Words(string? text) => [.. Word().Matches(text ?? "").Select(m => m.Value.ToLowerInvariant())];

    [GeneratedRegex(@"\p{L}{3,}")]
    private static partial Regex Word();

    // One may end while it is looked at, or belong to somebody else.
    private static bool Ask(Process program, Func<Process, bool> question)
    {
        try { return question(program); }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or NotSupportedException) { return false; }
    }
}
