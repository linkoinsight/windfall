using System.Globalization;
using Microsoft.Win32;

namespace Windfall.Daemon;

/// <summary>The languages the user has chosen in Windows: the one it is shown in, the ones they write in, and the one of the country they have chosen.</summary>
internal static class UserLanguages
{
    public static IReadOnlyCollection<string> InWindows
    {
        get
        {
            using var profile = Registry.CurrentUser.OpenSubKey(@"Control Panel\International\User Profile");
            return [.. (profile?.GetValue("Languages") as string[] ?? []).Append(CultureInfo.CurrentUICulture.Name).Append(CultureInfo.CurrentCulture.Name).Where(l => l.Length > 0).Distinct(StringComparer.OrdinalIgnoreCase)];
        }
    }
}
