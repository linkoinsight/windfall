using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>The computer itself, its disks and its battery.</summary>
internal static class Hardware
{
    private const double GB = 1024.0 * 1024 * 1024;

    public static string Computer()
    {
        using var bios = Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\BIOS");
        using var windows = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        using var processor = Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
        var parts = new List<string>();
        var maker = Text(bios, "SystemManufacturer");
        // Lenovo has a number for a name, and the name people know as the version.
        var model = Text(bios, maker?.StartsWith("Lenovo", StringComparison.OrdinalIgnoreCase) == true ? "SystemVersion" : "SystemProductName");
        // Somebody who has built it themselves has only what stands on the mainboard.
        if (IsReal(maker) && IsReal(model)) parts.Add($"{maker} {model}");
        else if (IsReal(Text(bios, "BaseBoardProduct"))) parts.Add($"mainboard {Text(bios, "BaseBoardManufacturer")} {Text(bios, "BaseBoardProduct")}");

        var build = int.TryParse(Text(windows, "CurrentBuild"), out var number) ? number : 0;
        // The registry says 10 also in Windows 11.
        var name = Text(windows, "ProductName") ?? "Windows";
        if (build >= 22000) name = name.Replace("Windows 10", "Windows 11");
        parts.Add($"{name} {Text(windows, "DisplayVersion")} (build {build}.{windows?.GetValue("UBR")})");
        if (Text(processor, "ProcessorNameString") is { } chip) parts.Add($"processor {chip}, {Environment.ProcessorCount} threads");
        if (GetPhysicallyInstalledSystemMemory(out var kilobytes)) parts.Add(FormattableString.Invariant($"{kilobytes / 1024.0 / 1024:0.#} GB memory"));
        return $"Computer: {string.Join("; ", parts)}";

        static bool IsReal(string? text) => text is not null && !text.Contains("O.E.M", StringComparison.OrdinalIgnoreCase) && text is not ("System Product Name" or "System manufacturer" or "Default string" or "INVALID");
    }

    public static string? Disks()
    {
        var disks = DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady)
            .Select(d => FormattableString.Invariant($"{d.Name[..2]} {d.AvailableFreeSpace / GB:0.#} GB free of {d.TotalSize / GB:0} GB")).ToArray();
        return disks.Length == 0 ? null : $"Disks: {string.Join("; ", disks)}";
    }

    public static string? Battery()
    {
        // 128 says that there is none, and 255 that nobody knows.
        if (!GetSystemPowerStatus(out var power) || (power.Flag & 128) != 0 || power.Percent > 100) return null;
        var left = power.SecondsLeft > 0 ? $", about {power.SecondsLeft / 3600}:{power.SecondsLeft / 60 % 60:00} hours left" : "";
        return $"Battery: {power.Percent} %{(power.Line switch { 1 => (power.Flag & 8) != 0 ? ", charging" : ", plugged in and not charging", 0 => $", on battery{left}", _ => "" })}{(power.Saver == 1 ? ", battery saver is on" : "")}";
    }

    /// <summary>True when they have asked Windows to save the battery, or it does so by itself because there is little left.</summary>
    public static bool SavesPower() => GetSystemPowerStatus(out var power) && power.Saver == 1;

    /// <summary>What stands there, cleaned like everything that comes from outside.</summary>
    public static string? Text(RegistryKey? key, string name) => key?.GetValue(name) is string { Length: > 0 } text && Named(text) is { Length: > 0 } clean ? clean : null;

    [StructLayout(LayoutKind.Sequential)]
    private struct Power { public byte Line, Flag, Percent, Saver; public int SecondsLeft, SecondsWhenFull; }

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetSystemPowerStatus(out Power power);

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetPhysicallyInstalledSystemMemory(out long kilobytes);
}
