using Microsoft.Win32;
using Windfall.Core.Safety;

namespace Windfall.Daemon;

/// <summary>Whether Windfall is started when the user signs in, the way Windows itself keeps track of it, so that its own list of such programs tells the same.</summary>
internal static class StartWithWindows
{
    private const string Name = "Windfall", Run = @"Software\Microsoft\Windows\CurrentVersion\Run", Approved = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    // An app from the Store has said in its manifest that it is started, and Windows keeps whether the user wants that here.
    private static string? InStore => StoreApp.Family is { } family ? $@"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\{family}\{Name}" : null;

    private const int OffByUser = 1, On = 2;

    public static bool IsOn
    {
        get
        {
            if (InStore is { } place)
            {
                using var app = Registry.CurrentUser.OpenSubKey(place);
                return app?.GetValue("State") is On;
            }
            using var run = Registry.CurrentUser.OpenSubKey(Run);
            using var approved = Registry.CurrentUser.OpenSubKey(Approved);
            // An odd first number is one that has been switched off in Windows' own settings.
            return run?.GetValue(Name) is string && (approved?.GetValue(Name) is not byte[] { Length: > 0 } state || (state[0] & 1) == 0);
        }
    }

    public static void Set(bool on, string program)
    {
        if (InStore is { } place)
        {
            using var app = Registry.CurrentUser.CreateSubKey(place);
            app.SetValue("State", on ? On : OffByUser, RegistryValueKind.DWord);
            return;
        }
        using var run = Registry.CurrentUser.CreateSubKey(Run);
        if (on) run.SetValue(Name, $"\"{program}\" {Program.Quietly}");
        else run.DeleteValue(Name, throwOnMissingValue: false);
        using var approved = Registry.CurrentUser.OpenSubKey(Approved, writable: true);
        approved?.DeleteValue(Name, throwOnMissingValue: false);
    }
}
