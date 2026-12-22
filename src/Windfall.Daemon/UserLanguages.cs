using System.Globalization;
using System.Runtime.InteropServices;
using Microsoft.Win32;
using Windfall.Audio.Stt;

namespace Windfall.Daemon;

/// <summary>What Windows knows about the languages of whoever uses it. Read each time, for it can be changed while Windfall runs.</summary>
internal static class UserLanguages
{
    public static LanguagesInUse InWindows
    {
        get
        {
            using var here = Registry.CurrentUser.OpenSubKey(@"Control Panel\International");
            using var profile = here?.OpenSubKey("User Profile");
            var languages = (profile?.GetValue("Languages") as string[] ?? []).ToList();
            languages.AddRange([CultureInfo.CurrentUICulture.Name, here?.GetValue("LocaleName") as string ?? ""]);
            // Each language has its keyboards, written as language and keyboard: "0409:0000041D" is a Swedish keyboard under English.
            foreach (var name in profile?.GetSubKeyNames() ?? [])
            {
                using var language = profile!.OpenSubKey(name);
                languages.AddRange((language?.GetValueNames() ?? []).Select(LanguageOfKeyboard));
            }
            return new([.. languages.Where(l => l.Length > 0).Distinct(StringComparer.OrdinalIgnoreCase)], Country() is { Length: > 0 } code ? [code] : []);
        }
    }

    private static string Country()
    {
        var name = new char[16];
        return new string(name, 0, Math.Max(0, GetUserDefaultGeoName(name, name.Length) - 1));
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int GetUserDefaultGeoName([Out] char[] name, int size);

    internal static string LanguageOfKeyboard(string value)
    {
        // The two that write French in Canada are numbered as English ones.
        if (value.EndsWith(":00001009", StringComparison.Ordinal) || value.EndsWith(":00011009", StringComparison.Ordinal)) return "fr-CA";
        if (value.Length != 13 || value[4] != ':' || !int.TryParse(value.AsSpan(9), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var id)) return "";
        try { return CultureInfo.GetCultureInfo(id).Name; }
        catch (CultureNotFoundException) { return ""; }
    }
}
