using System.IO;
using Microsoft.Win32;
using Windfall.Native.Win32;

namespace Windfall.Native.World;

/// <summary>What Windows starts by the name of its file alone: what lies in its own folders or on the path, and what has put itself on its list of programs.</summary>
internal static class ProgramFiles
{
    private static readonly string[] Endings = [".exe", ".com", ".bat", ".cmd"];

    public static bool IsKnown(string name)
    {
        if (name.Length == 0 || name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) return false;
        return IsListed(Registry.CurrentUser, name) || IsListed(Registry.LocalMachine, name) || Endings.Any(ending => NativeMethods.SearchPath(null, name, ending, 0, null, 0) != 0);
    }

    private static bool IsListed(RegistryKey root, string name)
    {
        try
        {
            using var key = root.OpenSubKey($@"Software\Microsoft\Windows\CurrentVersion\App Paths\{(name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? name : name + ".exe")}");
            return key is not null;
        }
        catch (Exception ex) when (ex is System.Security.SecurityException or IOException or UnauthorizedAccessException) { return false; }
    }
}
