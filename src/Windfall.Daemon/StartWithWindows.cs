using System.Diagnostics;
using Microsoft.Win32;
using Windfall.Core.Safety;

namespace Windfall.Daemon;

/// <summary>Whether Windfall is started when the user signs in, the way Windows itself keeps track of it, so that its own list of such programs tells the same.</summary>
internal static class StartWithWindows
{
    private const string Name = "Windfall", Run = @"Software\Microsoft\Windows\CurrentVersion\Run", Approved = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    public static bool IsOn
    {
        get
        {
            if (StoreApp.Family is not null) return StoreStartup.Now is StoreStartup.State.On or StoreStartup.State.OnByRule;
            using var run = Registry.CurrentUser.OpenSubKey(Run);
            using var approved = Registry.CurrentUser.OpenSubKey(Approved);
            // An odd first number is one that has been switched off in Windows' own settings.
            return run?.GetValue(Name) is string && (approved?.GetValue(Name) is not byte[] { Length: > 0 } state || (state[0] & 1) == 0);
        }
    }

    public static void Set(bool on, string program)
    {
        if (StoreApp.Family is not null)
        {
            // What was switched off in Windows' settings is only switched on there.
            if (StoreStartup.Set(on) is StoreStartup.State.OffByUser && on) Process.Start(new ProcessStartInfo("ms-settings:startupapps") { UseShellExecute = true })?.Dispose();
            return;
        }
        using var run = Registry.CurrentUser.CreateSubKey(Run);
        if (on) run.SetValue(Name, $"\"{program}\" {Program.Quietly}");
        else run.DeleteValue(Name, throwOnMissingValue: false);
        using var approved = Registry.CurrentUser.OpenSubKey(Approved, writable: true);
        approved?.DeleteValue(Name, throwOnMissingValue: false);
    }
}
