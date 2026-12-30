using System.IO;
using System.Runtime.InteropServices;

namespace Windfall.Native.Win32;

/// <summary>
/// A folder that is open already is brought forward in the window it has, and no other window comes. Its name stands in the title of that window.
/// </summary>
internal static class OpenFolders
{
    private const uint DisplayName = 0x200;

    public static bool IsWindowOfOne(nint window)
    {
        var name = new System.Text.StringBuilder(32);
        return NativeMethods.GetClassName(window, name, name.Capacity) != 0 && name.ToString() == "CabinetWClass";
    }

    /// <summary>What File Explorer calls a folder. The user's own are called something else there than on the disk where Windows is in another language than English.</summary>
    public static string NameOf(string folder)
    {
        var path = Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder));
        var info = new ShellFile();
        return SHGetFileInfo(path, 0, ref info, Marshal.SizeOf<ShellFile>(), DisplayName) != nint.Zero && info.Name is { Length: > 0 } name ? name : Path.GetFileName(path) is { Length: > 0 } last ? last : path;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct ShellFile
    {
        public nint Icon;
        public int IconIndex;
        public uint Attributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string Kind;
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern nint SHGetFileInfo(string path, uint attributes, ref ShellFile info, int size, uint what);
}
