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
            ("Downloads", Downloads() ?? Path.Combine(home, "Downloads")),
            // An assistant that hears of three looks in those three, and says that there are no photos of receipts on the computer.
            ("Pictures", Environment.GetFolderPath(Environment.SpecialFolder.MyPictures)),
            ("Music", Environment.GetFolderPath(Environment.SpecialFolder.MyMusic)),
            ("Videos", Environment.GetFolderPath(Environment.SpecialFolder.MyVideos)),
            .. OneDrives([.. new[] { "OneDriveConsumer", "OneDriveCommercial", "OneDrive" }.Select(Environment.GetEnvironmentVariable)])]);
    }

    /// <summary>One for a private account, one for work, or both. Windows goes on naming a folder after they have signed out and it is gone.</summary>
    internal static IEnumerable<(string Name, string Path)> OneDrives(IEnumerable<string?> named) =>
        named.OfType<string>().Select(p => p.TrimEnd('\\')).Distinct(StringComparer.OrdinalIgnoreCase).Where(Directory.Exists).Select(p => (Path.GetFileName(p), p));

    internal static string InWords(string home, IReadOnlyList<(string Name, string Path)> folders)
    {
        var (usual, moved) = (folders.Where(IsUsual).Select(f => f.Name).ToArray(), folders.Where(f => f.Path.Length > 0 && !IsUsual(f)).ToArray());
        return $"The user's own folders: {home}{(usual.Length > 0 ? $" with {string.Join(", ", usual)}" : "")}{string.Concat(moved.Select(f => $"; {f.Name} is {f.Path}"))}";

        bool IsUsual((string Name, string Path) f) => f.Path.TrimEnd('\\').Equals(home.TrimEnd('\\') + '\\' + f.Name, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>What "shell:Downloads\Photos" is on this computer. Null for a folder it has no name for here, and for one without anything after it, which Windows opens by itself.</summary>
    public static string? InShell(string address)
    {
        const string shell = "shell:";
        if (!address.StartsWith(shell, StringComparison.OrdinalIgnoreCase) || address.IndexOfAny(['\\', '/']) is not (> 6 and var end) || address[(end + 1)..].Trim('\\', '/', ' ') is not { Length: > 0 } rest || rest.Contains(':')) return null;
        var folder = Named(address[shell.Length..end]);
        return string.IsNullOrEmpty(folder) ? null : Path.Combine(folder, rest);
    }

    /// <returns>Where one of the user's own folders is, by the name Windows has for it, with "shell:" before it or without. Null for any other.</returns>
    public static string? Named(string name)
    {
        const string shell = "shell:";
        var folder = (name.StartsWith(shell, StringComparison.OrdinalIgnoreCase) ? name[shell.Length..] : name).Trim().ToLowerInvariant() switch
        {
            "downloads" => Downloads(),
            "desktop" => Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory),
            "personal" or "documents" or "my documents" => Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
            "my pictures" or "pictures" => Environment.GetFolderPath(Environment.SpecialFolder.MyPictures),
            "my music" or "music" => Environment.GetFolderPath(Environment.SpecialFolder.MyMusic),
            "my video" or "videos" => Environment.GetFolderPath(Environment.SpecialFolder.MyVideos),
            "profile" => Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
            _ => null
        };
        return string.IsNullOrEmpty(folder) ? null : folder;
    }

    public static string? Downloads()
    {
        try { return SHGetKnownFolderPath(new Guid("374DE290-123F-4565-9164-39C4925E467B"), 0, 0, out var path) == 0 ? path : null; }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException or MarshalDirectiveException) { return null; }
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid which, uint flags, nint user, [MarshalAs(UnmanagedType.LPWStr)] out string path);
}
