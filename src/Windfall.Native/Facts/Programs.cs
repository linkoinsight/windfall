using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>The programs that are installed, and those that start by themselves. Apps from the Microsoft Store keep that somewhere else, and are not looked for.</summary>
internal static class Programs
{
    private const string Windows = @"Software\Microsoft\Windows\CurrentVersion\";
    private const string NotStore = "apps from the Microsoft Store not counted";

    // The two halves of Windows, for programs of 64 and 32 bits, and what is the user's own.
    private static readonly (RegistryHive Hive, RegistryView View)[] Places =
        [(RegistryHive.CurrentUser, RegistryView.Registry64), (RegistryHive.LocalMachine, RegistryView.Registry64), (RegistryHive.LocalMachine, RegistryView.Registry32)];

    private sealed record Installation(string Name, string? Version, DateOnly? Day);

    public static string StartingByThemselves(Func<string, bool> isPrivate)
    {
        var names = new List<string>();
        foreach (var (hive, view) in Places)
        {
            using var root = RegistryKey.OpenBaseKey(hive, view);
            using var run = root.OpenSubKey(Windows + "Run");
            foreach (var name in run?.GetValueNames() ?? [])
                if (name.Length > 0 && !IsSwitchedOff(hive, view == RegistryView.Registry32 ? "Run32" : "Run", name)) names.Add(name);
        }
        foreach (var (hive, folder) in new[] { (RegistryHive.CurrentUser, Environment.SpecialFolder.Startup), (RegistryHive.LocalMachine, Environment.SpecialFolder.CommonStartup) })
        {
            var path = Environment.GetFolderPath(folder);
            if (Directory.Exists(path))
                names.AddRange(Directory.EnumerateFiles(path).Select(f => Path.GetFileName(f)).Where(f => f != "desktop.ini" && !IsSwitchedOff(hive, "StartupFolder", f)).Select(f => Path.GetFileNameWithoutExtension(f)));
        }
        var told = names.Distinct(StringComparer.OrdinalIgnoreCase).Order(StringComparer.OrdinalIgnoreCase).ToArray();
        return $"Programs that start with Windows ({NotStore}): {Listed(told, isPrivate, 25)}";
    }

    // What somebody has switched off in Task Manager stays in its place, and is marked here with an odd first number.
    private static bool IsSwitchedOff(RegistryHive hive, string kind, string name)
    {
        using var root = RegistryKey.OpenBaseKey(hive, RegistryView.Registry64);
        using var marks = root.OpenSubKey($@"{Windows}Explorer\StartupApproved\{kind}");
        return marks?.GetValue(name) is byte[] { Length: > 0 } mark && mark[0] % 2 == 1;
    }

    public static string InstalledLately(Func<string, bool> isPrivate)
    {
        var all = AllInstalled();
        var late = all.Where(p => p.Day >= DateOnly.FromDateTime(DateTime.Now).AddDays(-14)).ToArray();
        var told = late.Where(p => !isPrivate(p.Name)).ToArray();
        var days = told.Take(12).GroupBy(p => p.Day).Select(d => $"{In(d.Key)} {string.Join(", ", d.Select(p => Named(p.Name, 50)))}");
        return $"Installed programs: {all.Count} ({NotStore}). Installed or updated in the last 14 days: " +
            $"{(told.Length == 0 ? "none" : string.Join("; ", days))}{(told.Length > 12 ? $"; and {told.Length - 12} more" : "")}{Kept(late.Length - told.Length)}";
    }

    public static string Installed(Func<string, bool> isPrivate)
    {
        var all = AllInstalled();
        var told = all.Where(p => !isPrivate(p.Name)).ToArray();
        return $"{all.Count} programs, the latest first ({NotStore}){Kept(all.Count - told.Length)}\n" +
            string.Join('\n', told.Take(250).Select(p => $"{p.Name}{(p.Version is null ? "" : $", {p.Version}")}{(p.Day is null ? "" : $", {In(p.Day)}")}"));
    }

    private static string? In(DateOnly? day) => day?.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    private static List<Installation> AllInstalled()
    {
        var all = new List<Installation>();
        foreach (var (hive, view) in Places)
        {
            using var root = RegistryKey.OpenBaseKey(hive, view);
            using var list = root.OpenSubKey(Windows + "Uninstall");
            foreach (var id in list?.GetSubKeyNames() ?? [])
            {
                using var one = list!.OpenSubKey(id);
                // Parts of Windows and of other programs are not in Windows' own list either.
                if (one is null || one.GetValue("SystemComponent") is 1 || one.GetValue("ParentKeyName") is not null || Hardware.Text(one, "DisplayName") is not { } name) continue;
                all.Add(new Installation(name, Hardware.Text(one, "DisplayVersion"), DateOnly.TryParseExact(Hardware.Text(one, "InstallDate"), "yyyyMMdd", CultureInfo.InvariantCulture, DateTimeStyles.None, out var day) ? day : Written(one)));
            }
        }
        return [.. all.DistinctBy(p => (p.Name, p.Version)).OrderByDescending(p => p.Day).ThenBy(p => p.Name, StringComparer.OrdinalIgnoreCase)];
    }

    // Many installers write no day. Windows' own list then goes by when they last wrote anything there.
    private static DateOnly? Written(RegistryKey key) =>
        RegQueryInfoKeyW(key.Handle, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, out var at) == 0 && at > 0 ? DateOnly.FromDateTime(DateTime.FromFileTime(at)) : null;

    [DllImport("advapi32.dll")]
    private static extern int RegQueryInfoKeyW(SafeRegistryHandle key, nint name, nint nameLength, nint reserved, nint keys, nint longestKey, nint longestClass, nint values, nint longestValue, nint longestData, nint security, out long writtenAt);

    /// <summary>Names one after the other, without those the user keeps from the assistant. That there are such is told, or it would say that they are not there.</summary>
    public static string Listed(IReadOnlyCollection<string> names, Func<string, bool> isPrivate, int most)
    {
        var told = names.Where(n => !isPrivate(n)).Select(n => Named(n, 50)).ToArray();
        return (told.Length == 0 ? "none" : string.Join(", ", told.Take(most)) + (told.Length > most ? $" and {told.Length - most} more" : "")) + Kept(names.Count - told.Length);
    }

    public static string Kept(int count) => count == 0 ? "" : $" ({count} private, not named)";
}
