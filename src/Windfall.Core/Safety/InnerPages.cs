using System.Text.RegularExpressions;

namespace Windfall.Core.Safety;

/// <summary>
/// Addresses that only show a page of settings: Windows' own ("ms-settings:dateandtime") and a browser's own ("edge://settings/searchEngines"). Nothing is changed by
/// showing one, so nobody has to be asked. What is pressed on the page is judged like anything else.
/// </summary>
public static partial class InnerPages
{
    /// <summary>A page in Settings by its name. With something after a question mark, or a name that says it does something, it is more than a page.</summary>
    public static bool IsWindowsSettings(string address) => WindowsSettings().IsMatch(address.Trim());

    /// <summary>One of the browser's own pages that a person goes to. The others can close the browser, or make it crash on purpose.</summary>
    public static bool IsBrowserPage(string address) => Known().IsMatch(address.Trim());

    /// <summary>The browser that an inner address belongs to, or null when it is not one. Windows cannot open these: they are typed in the browser's address bar.</summary>
    public static string? BrowserOf(string address) =>
        Inner().Match(address.Trim()) is { Success: true } inner ? inner.Groups[1].Value.ToLowerInvariant() switch { "edge" => "msedge", var name => name } : null;

    [GeneratedRegex(@"^ms-settings:(?![a-z0-9-]*-(action|direct)$)[a-z0-9-]*$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex WindowsSettings();

    [GeneratedRegex(@"^(?:edge|chrome|brave|vivaldi|opera)://(?:settings|downloads|history|extensions|favorites|bookmarks|flags|version|newtab|apps|help)(?:[/?#][\w/.?&=%#+-]*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Known();

    [GeneratedRegex(@"^(edge|chrome|brave|vivaldi|opera)://[^\s]+$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Inner();
}
