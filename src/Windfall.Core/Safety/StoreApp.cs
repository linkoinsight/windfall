using System.Runtime.InteropServices;

namespace Windfall.Core.Safety;

/// <summary>
/// Windfall from the Microsoft Store. Windows signs it, renews it, keeps it in a folder that has a new name with every version, and takes it away with all it has put in the
/// one folder it was given. See learn.microsoft.com/windows/msix/desktop/desktop-to-uwp-behind-the-scenes.
/// </summary>
public static class StoreApp
{
    private static string Local => Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);

    /// <summary>What Windows calls it. Null when Windfall was installed in another way.</summary>
    public static string? Family { get; } = OperatingSystem.IsWindows() ? Read() : null;

    /// <summary>The folder it was given.</summary>
    public static string FolderOf(string family) => Path.Combine(Local, "Packages", family, "LocalCache", "Windfall");

    /// <summary>What starts it, whichever version there is. The name is in store/AppxManifest.xml.</summary>
    public static string Itself => Path.Combine(Local, "Microsoft", "WindowsApps", "windfall.exe");

    private static string? Read()
    {
        var name = new char[256];
        var length = (uint)name.Length;
        // Not zero for a program that is no such app.
        return GetCurrentPackageFamilyName(ref length, name) == 0 ? new string(name, 0, (int)length - 1) : null;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int GetCurrentPackageFamilyName(ref uint length, [Out] char[] name);
}
