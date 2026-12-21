using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace Windfall.Core.Safety;

/// <summary>Recognises command lines that destroy data or run something straight from the network.</summary>
public static class CommandText
{
    // NonBacktracking: the time is linear in the text, so a long pasted text cannot stall the check.
    private const RegexOptions Options = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.NonBacktracking;

    private static readonly Regex Destroys = new(
        @"\brm\s+(-[a-z-]+\s+)*-[a-z]*[rf]|\bdel\s+/[fsq]|\berase\s+/[fsq]|\b(rd|rmdir)\s+/s|\bformat\s+[a-z]:|\bremove-item\s[^\r\n]*-(recurse|force)|\bclear-disk\b|\bformat-volume\b" +
        @"|\bdrop\s+(table|database|schema)\b|\btruncate\s+table\b|\bshutdown\s+[/-]|\b(stop|restart)-computer\b|\breg(\.exe)?\s+(delete|import)\b|\bvssadmin\b[^\r\n]*\bdelete\b" +
        @"|\bcipher\s+/w|\b(set|add)-mppreference\b|\bschtasks\b[^\r\n]*/create|\bnet\s+user\s[^\r\n]*/(add|delete)|\bgit\s+push\s[^\r\n]*(--force|\s-f\b)|\bgit\s+reset\s+--hard|\bgit\s+clean\s+-[a-z]*f",
        Options);

    private static readonly Regex DownloadsAndRuns = new(
        @"\b(irm|iwr|curl|wget|invoke-webrequest|invoke-restmethod|downloadstring|downloadfile|start-bitstransfer)\b[^\r\n]*\|\s*(sudo\s+)?(iex|invoke-expression|sh|bash|zsh|python[0-9.]*|node|perl|ruby|pwsh|powershell|cmd)\b" +
        @"|\b(iex|invoke-expression)\b[^\r\n]*(irm|iwr|curl|wget|invoke-webrequest|invoke-restmethod|downloadstring|https?:)" +
        @"|\b(powershell|pwsh)(\.exe)?\s[^\r\n]*-e(nc|ncodedcommand|c)?\s+[a-z0-9+/=]{16,}" +
        @"|\bmshta(\.exe)?\s+(https?|vbscript|javascript):|\bcertutil\b[^\r\n]*-urlcache|\bbitsadmin\b[^\r\n]*/transfer" +
        @"|\b(sh|bash|zsh|eval|source)\b[^\r\n]*(\$\(|<\(|`)[^\r\n]*\b(curl|wget)\b",
        Options);

    public static string? FindRisk(string? text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return null;
        // cmd.exe drops ^, PowerShell drops `, and invisible format/full-width characters can disguise commands in screen text.
        var plain = StripDisguise(text);
        if (DownloadsAndRuns.IsMatch(text) || DownloadsAndRuns.IsMatch(plain))
            return "The text is a command that downloads something and runs it.";
        if (Destroys.IsMatch(text) || Destroys.IsMatch(plain))
            return "The text is a command that can destroy data.";
        return null;
    }

    private static string StripDisguise(string text)
    {
        var sb = new StringBuilder(text.Length);
        foreach (var ch in text.Normalize(NormalizationForm.FormKC))
        {
            if (ch is '^' or '`' || CharUnicodeInfo.GetUnicodeCategory(ch) == UnicodeCategory.Format)
                continue;
            sb.Append(ch);
        }
        return sb.ToString();
    }
}
