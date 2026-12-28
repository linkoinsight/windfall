using System.IO;
using Microsoft.Win32;

namespace Windfall.Native.World;

/// <summary>What Windows starts by the name of its file alone: what lies in the folders where it looks for programs, and what has put itself on its list of them.</summary>
internal static class ProgramFiles
{
    private static readonly string[] Endings = [".exe", ".com", ".bat", ".cmd"];

    public static bool IsKnown(string name)
    {
        if (name.Length == 0 || name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) return false;
        string[] files = Endings.Any(e => name.EndsWith(e, StringComparison.OrdinalIgnoreCase)) ? [name] : [.. Endings.Select(e => name + e)];
        return IsListed(Registry.CurrentUser, files[0]) || IsListed(Registry.LocalMachine, files[0]) ||
               (Environment.GetEnvironmentVariable("PATH") ?? "").Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Select(f => f.Trim('"')).Where(Path.IsPathFullyQualified)
               .Any(folder => files.Any(file => File.Exists(Path.Combine(folder, file))));
    }

    private static bool IsListed(RegistryKey root, string file)
    {
        try
        {
            using var key = root.OpenSubKey($@"Software\Microsoft\Windows\CurrentVersion\App Paths\{file}");
            // What was removed can leave its name behind.
            return key?.GetValue(null) is string { Length: > 0 };
        }
        catch (Exception ex) when (ex is System.Security.SecurityException or IOException or UnauthorizedAccessException) { return false; }
    }
}
