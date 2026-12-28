using System.IO;
using Microsoft.Win32;

namespace Windfall.Native.World;

/// <summary>What Windows starts by the name of its file alone: what lies in the folders where it looks for programs, and what has put itself on its list of them.</summary>
internal static class ProgramFiles
{
    private static readonly string[] Endings = [".exe", ".com", ".bat", ".cmd"];

    public static bool IsKnown(string name) => IsKnown(name, Environment.GetEnvironmentVariable("PATH"));

    internal static bool IsKnown(string name, string? path)
    {
        if (name.Length == 0 || name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) return false;
        string[] files = Endings.Any(e => name.EndsWith(e, StringComparison.OrdinalIgnoreCase)) ? [name] : [.. Endings.Select(e => name + e)];
        return IsListed(Registry.CurrentUser, files[0]) || IsListed(Registry.LocalMachine, files[0]) ||
               (path ?? "").Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Select(f => f.Trim('"')).Where(IsHere)
               .Any(folder => files.Any(file => File.Exists(Path.Combine(folder, file))));
    }

    // A folder on the network can take its time to say that it is gone.
    private static bool IsHere(string folder)
    {
        try { return Path.IsPathFullyQualified(folder) && !folder.StartsWith(@"\\", StringComparison.Ordinal) && new DriveInfo(folder).DriveType is DriveType.Fixed; }
        catch (Exception ex) when (ex is ArgumentException or IOException) { return false; }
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
