using System.Text.RegularExpressions;

namespace Windfall.Core.Formatting;

/// <summary>
/// The links in an answer. While it is on its way to the card they stand in it as [name](address) and nothing else does; it is read aloud with their names, and copied with their addresses.
/// </summary>
public static partial class AnswerLinks
{
    /// <summary>Takes the links out of what a model wrote, so that nothing else that is tidied in it changes an address, and puts each back as its name or as [name](address).</summary>
    internal static string Around(string answer, bool isMarked, Func<string, string> tidy)
    {
        var links = new List<string>();
        var text = Written().Replace(answer.Replace(Place, ' '), found =>
        {
            var name = found.Groups["name"].Value;
            var given = found.Groups["url"].Success ? found.Groups["url"].Value : found.Groups["bare"].Value;
            // What ends the sentence is not a part of the address, nor is the bracket that was open before it.
            var address = found.Groups["url"].Success ? given : given.TrimEnd('.', ',', ';', ':', '!', '?', '\'', '*', '_', '…');
            if (address.EndsWith(')') && !address.Contains('(')) address = address.TrimEnd(')');
            if (!Uri.TryCreate(address, UriKind.Absolute, out var uri) || uri.Scheme is not ("http" or "https") || uri.Host.Length == 0 || uri.UserInfo.Length > 0) return name.Length > 0 ? name : given;
            name = tidy(name).Trim();
            // A name that is an address itself has to be the one it goes to.
            if (name.Length == 0 || Address().IsMatch(name)) name = Short(uri);
            links.Add(isMarked ? $"[{PlainWords.AsWritten(name).Replace('[', '(').Replace(']', ')')}]({uri.AbsoluteUri.Replace("(", "%28").Replace(")", "%29")})" : name);
            return $"{Place}{links.Count - 1}{Place}{given[address.Length..]}";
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
            yield return (link.Groups["name"].Value, new Uri(link.Groups["url"].Value));
            at = link.Index + link.Length;
        }
        if (at < marked.Length) yield return (marked[at..], null);
    }

    /// <summary>With the names of the links alone.</summary>
    public static string Read(string marked) => string.Concat(Parts(marked).Select(p => p.Text));

    /// <summary>For another program, which cannot follow a name.</summary>
    public static string ToCopy(string marked) =>
        string.Concat(Parts(marked).Select(p => p.Link is not { } link ? p.Text : p.Text == Short(link) ? link.AbsoluteUri : $"{p.Text} ({link.AbsoluteUri})"));

    // "allrecipes.com" says where it goes, and the rest of a long address nothing.
    private static string Short(Uri uri)
    {
        var site = uri.Host.StartsWith("www.", StringComparison.OrdinalIgnoreCase) ? uri.Host[4..] : uri.Host;
        var whole = site + uri.AbsolutePath.TrimEnd('/');
        return uri.Query.Length == 0 && whole.Length <= 40 ? whole : site;
    }

    // Stands around the number of a link while the rest is tidied.
    private const char Place = '\u0002';

    [GeneratedRegex(@"!?\[(?<name>[^\]\n]+)\]\((?<url>[^()\s]*(?:\([^()\s]*\)[^()\s]*)*)(?:\s+""[^""\n]*"")?\)|<(?<bare>https?://[^\s<>]+)>|(?<bare>https?://[^\s<>""“”`\[\]]+)", RegexOptions.IgnoreCase)]
    private static partial Regex Written();

    [GeneratedRegex(@"\[(?<name>[^\]\n]+)\]\((?<url>https?://[^()\s]+)\)")]
    private static partial Regex Marked();

    [GeneratedRegex("\u0002([0-9]+)\u0002")]
    private static partial Regex Taken();

    [GeneratedRegex(@"^(?:https?://)?[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+(?::\d+)?(?:/\S*)?$", RegexOptions.IgnoreCase)]
    private static partial Regex Address();
}
