using System.Globalization;
using System.IO;
using System.Text;
using Microsoft.Win32;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>
/// The documents that were opened lately, from the links Windows keeps in the folder Recent. The links are read as files and never followed: one that leads to a computer
/// that is off would take Windows many seconds.
/// </summary>
internal static class WorkedOn
{
    internal sealed record Document(string Name, string? Folder, DateTime At);

    // Those who have switched the list off in Windows have opened documents all the same.
    private const string NoList = "Windows keeps no list here of what has been opened";

    private static bool IsKept => Directory.Exists(Recent) && Directory.EnumerateFiles(Recent, "*.lnk").Any();

    private static string Recent => Environment.GetFolderPath(Environment.SpecialFolder.Recent);

    public static string? HowMany(Func<string, bool> isPrivate) => IsKept ? $"Documents opened today or the two days before: {Lately(isPrivate).Count()}" : null;

    public static string? Latest(Func<string, bool> isPrivate) => !IsKept ? NoList :
        string.Join('\n', Lately(isPrivate).Take(15).Select(d => $"\"{Named(d.Name, 120)}\"{(d.Folder is null ? "" : $" in {Named(d.Folder, 200)}")}, {d.At.ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture)}"));

    private static IEnumerable<Document> Lately(Func<string, bool> isPrivate) => In(Recent, DateTime.Today.AddDays(-2)).Where(d => !isPrivate(d.Name) && !(d.Folder is { } folder && isPrivate(folder)));

    internal static IEnumerable<Document> In(string folder, DateTime since) =>
        !Directory.Exists(folder) ? [] : new DirectoryInfo(folder).EnumerateFiles("*.lnk").Where(f => f.LastWriteTime >= since).OrderByDescending(f => f.LastWriteTime).Select(Read).OfType<Document>();

    private static Document? Read(FileInfo link)
    {
        try
        {
            using var file = new BinaryReader(new FileStream(link.FullName, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete));
            var path = PathIn(file.ReadBytes(16 * 1024));
            // Without a path it is a page of the settings or the like, and a folder is no document.
            return path is null ? null : new Document(Path.GetFileNameWithoutExtension(link.Name), Path.GetDirectoryName(path), link.LastWriteTime);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException) { return null; }
    }

    /// <summary>Where a link leads, by the way Microsoft has written down for such files ([MS-SHLLINK]). Null for a folder, and for what lies in no folder.</summary>
    internal static string? PathIn(ReadOnlySpan<byte> link)
    {
        const int Header = 76, IsFolder = 0x10;
        if (link.Length < Header || Number(link, 0) != Header || (Number(link, 24) & IsFolder) != 0 || (Number(link, 20) & 2) == 0) return null;
        // First, when there is one, the way through the folders as Explorer keeps it.
        var at = Header + ((Number(link, 20) & 1) != 0 ? 2 + BitConverter.ToUInt16(link[Header..]) : 0);
        var about = link[at..];
        var (isLong, flags) = (Number(about, 4) >= 0x24, Number(about, 8));
        var end = Text(about, isLong ? Number(about, 32) : Number(about, 24), isLong);
        if ((flags & 1) != 0) return Text(about, isLong ? Number(about, 28) : Number(about, 16), isLong) + end;
        if ((flags & 2) == 0) return null;
        var share = about[Number(about, 20)..];
        var isWide = Number(share, 8) > 0x14;
        return $@"{Text(share, isWide ? Number(share, 20) : Number(share, 8), isWide)}\{end}";
    }

    // Explorer writes in the language of the computer. Windfall itself counts as one that writes UTF-8 (app.manifest), and Windows would answer with that here.
    private static readonly Encoding Plain = ComputerFacts.Try(() => Registry.GetValue(@"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Nls\CodePage", "ACP", null) as string) is { } its && int.TryParse(its, out var page) &&
        CodePagesEncodingProvider.Instance.GetEncoding(page) is { } known ? known : Encoding.UTF8;

    private static int Number(ReadOnlySpan<byte> from, int at) => BitConverter.ToInt32(from[at..]);

    private static string Text(ReadOnlySpan<byte> from, int at, bool isWide)
    {
        if (at <= 0) return "";
        var rest = from[at..];
        if (!isWide) return Plain.GetString(rest[..rest.IndexOf((byte)0)]);
        var text = new StringBuilder();
        for (var i = 0; BitConverter.ToChar(rest[i..]) is not '\0' and var letter; i += 2) text.Append(letter);
        return text.ToString();
    }
}
