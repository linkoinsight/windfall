using System.Globalization;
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
            using var country = here?.OpenSubKey("Geo");
            var languages = (profile?.GetValue("Languages") as string[] ?? []).ToList();
            languages.AddRange([CultureInfo.CurrentUICulture.Name, here?.GetValue("LocaleName") as string ?? ""]);
            // Each language has its keyboards, written as language and keyboard: "0409:0000041D" is a Swedish keyboard under English.
            foreach (var name in profile?.GetSubKeyNames() ?? [])
            {
                using var language = profile!.OpenSubKey(name);
                languages.AddRange((language?.GetValueNames() ?? []).Select(LanguageOfKeyboard));
            }
            return new([.. languages.Where(l => l.Length > 0).Distinct(StringComparer.OrdinalIgnoreCase)], country?.GetValue("Name") is string { Length: 2 } code ? [code] : []);
        }
    }

    internal static string LanguageOfKeyboard(string value)
    {
        if (value.Length != 13 || value[4] != ':' || !int.TryParse(value.AsSpan(9), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var id)) return "";
        try { return CultureInfo.GetCultureInfo(id).Name; }
        catch (CultureNotFoundException) { return ""; }
    }
}
