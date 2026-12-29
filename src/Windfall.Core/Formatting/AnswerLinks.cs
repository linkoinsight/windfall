using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace Windfall.Core.Formatting;

/// <summary>
/// The links in an answer. On its way to the card they are marked with signs that nobody writes, so that nothing else is taken for one; it is read aloud with their names, and copied with
/// their addresses. What they are called and where they go can come from any web page, so where a link goes is always to be seen.
/// </summary>
public static partial class AnswerLinks
{
    private const char Begins = '\u0002', Goes = '\u0003', Ends = '\u0004';

    /// <summary>Takes the links out of what a model wrote, so that nothing that is tidied in the rest changes an address, and puts each back marked or as its name alone.</summary>
    internal static string Around(string answer, bool isMarked, Func<string, string> tidy)
    {
        var links = new List<string>();
        var text = Written().Replace(WithoutMarks(answer), found =>
        {
            var name = found.Groups["name"].Value;
            // A command with an address in it is to be read as it is.
            if (found.Groups["code"].Success) return found.Value;
            var (given, isBare) = found.Groups["url"].Success ? (found.Groups["url"].Value, false) : (found.Groups["bare"].Value, true);
            var address = isBare ? WithoutWhatEndsTheSentence(given) : given;
            if (ToOpen(address) is not { } uri) return name.Length > 0 ? name : given;
            name = PlainWords.AsWritten(PlainWords.Short(tidy(name), 200));
            if (name.Length == 0 || Address().IsMatch(name)) name = Short(uri);
            // One that speaks of another site than the one it goes to says which that is.
            else if (Site().Matches(AsSeen(name)).Any(s => !$".{uri.IdnHost}".EndsWith($".{s.Value}", StringComparison.OrdinalIgnoreCase))) name = $"{name} ({WithoutWww(uri)})";
            links.Add(isMarked ? $"{Begins}{name}{Goes}{uri.AbsoluteUri}{Ends}" : name);
            return $"{Begins}{links.Count - 1}{Ends}{(isBare ? given[address.Length..] : "")}";
        });
        return Taken().Replace(tidy(text), place => links[int.Parse(place.Groups[1].Value)]);
    }

    /// <summary>The words and the links of an answer in turn, as they are to be shown.</summary>
    public static IEnumerable<(string Text, Uri? Link)> Parts(string marked)
    {
        var at = 0;
        foreach (Match link in Marked().Matches(marked))
        {
            if (link.Index > at) yield return (marked[at..link.Index], null);
            yield return (link.Groups["name"].Value, ToOpen(link.Groups["url"].Value));
            at = link.Index + link.Length;
        }
        if (at < marked.Length) yield return (marked[at..], null);
    }

    /// <summary>For what is shown as an answer and was not read as one.</summary>
    public static string WithoutMarks(string text) => string.Concat(text.Where(c => c is not (Begins or Goes or Ends)));

    public static bool Has(string marked) => marked.Contains(Goes);

    /// <summary>With the names of the links alone.</summary>
    public static string Read(string marked) => string.Concat(Parts(marked).Select(p => p.Text));

    /// <summary>For another program, which cannot follow a name.</summary>
    public static string ToCopy(string marked) =>
        string.Concat(Parts(marked).Select(p => p.Link is not { } link ? p.Text : p.Text == Short(link) ? link.AbsoluteUri : $"{p.Text} ({link.AbsoluteUri})"));

    /// <summary>Where it goes, with all of the site: a long one can begin like another.</summary>
    public static string Where(Uri link) => $"{(link.Scheme == "http" ? "http://" : "")}{link.IdnHost}{(link.IsDefaultPort ? "" : $":{link.Port}")}{PlainWords.Short(link.PathAndQuery, 100)}";

    private static Uri? ToOpen(string address) =>
        Uri.TryCreate(address, UriKind.Absolute, out var uri) && uri.Scheme is "http" or "https" && uri.Host.Length > 0 && uri.UserInfo.Length == 0 ? uri : null;

    private static string WithoutWhatEndsTheSentence(string address)
    {
        while (address.Length > 0 && (address[^1] is '.' or ',' or ';' or ':' or '!' or '?' or '\'' or '*' or '_' or '…' || (address[^1] == ')' && address.Count(c => c == ')') > address.Count(c => c == '('))))
            address = address[..^1];
        return address;
    }

    // Some signs lie on top of the one before them and are not seen, and some dots are only like one.
    private static string AsSeen(string name) => string.Concat(string.Concat(name.EnumerateRunes()).Normalize(NormalizationForm.FormKC)
        .EnumerateRunes().Where(r => Rune.GetUnicodeCategory(r) is not (UnicodeCategory.NonSpacingMark or UnicodeCategory.Format)));

    private static string WithoutWww(Uri uri) => uri.IdnHost.StartsWith("www.", StringComparison.OrdinalIgnoreCase) ? uri.IdnHost[4..] : uri.IdnHost;

    // "allrecipes.com" says where it goes, and the rest of a long address nothing.
    private static string Short(Uri uri)
    {
        var whole = PlainWords.AsWritten(WithoutWww(uri) + uri.GetComponents(UriComponents.Path | UriComponents.KeepDelimiter, UriFormat.SafeUnescaped).TrimEnd('/'));
        return uri.Query.Length == 0 && whole.Length <= 40 ? whole : WithoutWww(uri);
    }

    // Code first, unless it is an address and nothing else. An address with spaces in it is written within <>, and a place on the computer often without them:
    // that has no other colon in it, and is taken whole or not at all, so that a long answer cannot make this slow.
    [GeneratedRegex(@"(?<code>^[ \t]*```[\s\S]*?(?:^[ \t]*```|\z)|(?!`https?://[^\s`]+`)`[^`\n]+`)|`(?<bare>https?://[^\s`]+)`|!?\[(?<name>(?:[^\[\]\n]|\[[^\[\]\n]*\])+)\]\((?:(?<url>(?>(?:file:/+(?:[a-z]:)?|[a-z]:[\\/])[^():""\n]*(?:\([^():""\n]*\)[^():""\n]*)*))(?:(?<=\s)""[^""\n]*"")?|(?:<(?<url>[^<>\n]*)>|(?<url>[^()\s]*(?:\([^()\s]*\)[^()\s]*)*))(?:\s+""[^""\n]*"")?)\)|<(?<bare>https?://[^\s<>]+)>|(?<bare>https?://[^\s<>""“”‘’«»`|\[\]]+)", RegexOptions.IgnoreCase | RegexOptions.Multiline)]
    private static partial Regex Written();

    [GeneratedRegex("\u0002(?<name>[^\u0002\u0003\u0004]*)\u0003(?<url>[^\u0002\u0003\u0004]*)\u0004")]
    private static partial Regex Marked();

    [GeneratedRegex("\u0002([0-9]+)\u0004")]
    private static partial Regex Taken();

    [GeneratedRegex(@"^(?:https?://|(?:[\p{L}\p{N}-]+\.)+\p{L}{2,}/)\S*$", RegexOptions.IgnoreCase)]
    private static partial Regex Address();

    [GeneratedRegex(@"(?:[\p{L}\p{N}-]+\.)+\p{L}{2,}")]
    private static partial Regex Site();
}
