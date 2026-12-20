using System.IO;
using System.Runtime.InteropServices;

namespace Windfall.Native.Uia;

/// <summary>
/// The box where a file in Explorer gets a new name. When Windows hides file endings, it shows "letter" for "letter.txt", and the ending is kept whatever is written:
/// "note.txt" in that box makes "note.txt.txt", which the screen then shows as "note.txt".
/// </summary>
internal static class NameBox
{
    /// <param name="shown">What the box held before anything was written in it.</param>
    /// <returns>Where the file is that is being given a name, or null when that cannot be told.</returns>
    public static string? FileOf(nint window, string shown) => shown.Length == 0 ? null : LiveElementReader.Bounded(() => Selected(window, shown) ?? OnTheDesktop(window, shown));

    /// <returns>The ending that the box leaves out, or null when it shows the whole name.</returns>
    public static string? HiddenEnding(string shown, string file) =>
        Path.GetFileName(file) is var name && Path.GetExtension(name) is { Length: > 1 } ending && name.Equals(shown + ending, StringComparison.OrdinalIgnoreCase) ? ending : null;

    /// <summary>Whether a file can be shown by that name, with its ending or without.</summary>
    public static bool IsShownAs(string shown, string file) =>
        Path.GetFileName(file).Equals(shown, StringComparison.OrdinalIgnoreCase) || Path.GetFileNameWithoutExtension(file).Equals(shown, StringComparison.OrdinalIgnoreCase);

    /// <returns>What to write for the file to be called what was meant.</returns>
    public static string Without(string meant, string ending) =>
        meant.Length > ending.Length && meant.EndsWith(ending, StringComparison.OrdinalIgnoreCase) ? meant[..^ending.Length] : meant;

    private static string? Selected(nint window, string shown)
    {
        if (Type.GetTypeFromProgID("Shell.Application") is not { } type || Activator.CreateInstance(type) is not { } shell) return null;
        try
        {
            // Every tab in a window has the same number, so it is known by the file that is marked in it. Two that could be meant are one too many.
            string? found = null;
            foreach (dynamic? open in ((dynamic)shell).Windows())
            {
                try
                {
                    if (open is null || (long)open.HWND != window.ToInt64()) continue;
                    var marked = open.Document.SelectedItems();
                    if ((int)marked.Count == 1 && (string)marked.Item(0).Name == shown && (bool)marked.Item(0).IsFileSystem)
                    {
                        var path = (string)marked.Item(0).Path;
                        if (found is not null && !found.Equals(path, StringComparison.OrdinalIgnoreCase)) return null;
                        found = path;
                    }
                }
                catch (Exception ex) when (ex is COMException or Microsoft.CSharp.RuntimeBinder.RuntimeBinderException or InvalidCastException) { /* A window that is closing, or no folder. */ }
            }
            return found;
        }
        finally { Marshal.FinalReleaseComObject(shell); }
    }

    // The desktop is no window among the others. There the file is the only one with that name.
    private static string? OnTheDesktop(nint window, string shown)
    {
        var name = new System.Text.StringBuilder(32);
        if (Win32.NativeMethods.GetClassName(window, name, name.Capacity) == 0 || name.ToString() is not ("Progman" or "WorkerW")) return null;
        var files = new[] { Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.CommonDesktopDirectory }
            .Select(Environment.GetFolderPath).Where(Directory.Exists).SelectMany(Directory.EnumerateFiles)
            .Where(file => IsShownAs(shown, file)).Take(2).ToArray();
        return files.Length == 1 ? files[0] : null;
    }
}
