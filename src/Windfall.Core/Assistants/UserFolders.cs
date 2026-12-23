using System.Runtime.InteropServices;

namespace Windfall.Core.Assistants;

/// <summary>
/// Where the user's own folders are. An assistant that runs somewhere else can not know, and one that guesses is often wrong: Windows likes to move the desktop into OneDrive,
/// and a file that is saved to where it used to be is one the user never finds.
/// </summary>
public static class UserFolders
{
    /// <summary>One line, or null when Windows does not say.</summary>
    public static string? InWords()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        return home.Length == 0 ? null : InWords(home, [
            ("Desktop", Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory)),
            ("Documents", Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments)),
            ("Downloads", Downloads() ?? Path.Combine(home, "Downloads"))]);
    }

    internal static string InWords(string home, IReadOnlyList<(string Name, string Path)> folders)
    {
        var (usual, moved) = (folders.Where(IsUsual).Select(f => f.Name).ToArray(), folders.Where(f => f.Path.Length > 0 && !IsUsual(f)).ToArray());
        return $"The user's own folders: {home}{(usual.Length > 0 ? $" with {string.Join(", ", usual)}" : "")}{string.Concat(moved.Select(f => $"; {f.Name} is {f.Path}"))}";

        bool IsUsual((string Name, string Path) f) => f.Path.TrimEnd('\\').Equals(home.TrimEnd('\\') + '\\' + f.Name, StringComparison.OrdinalIgnoreCase);
    }

    private static string? Downloads()
    {
        try { return SHGetKnownFolderPath(new Guid("374DE290-123F-4565-9164-39C4925E467B"), 0, 0, out var path) == 0 ? path : null; }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException or MarshalDirectiveException) { return null; }
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid which, uint flags, nint user, [MarshalAs(UnmanagedType.LPWStr)] out string path);
}
