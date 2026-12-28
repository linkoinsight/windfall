using System.Globalization;
using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>
/// Words for confirmation questions in the languages the speech engine understands (question_cards.json),
/// so a question appears in the language the user spoke rather than always in English.
/// </summary>
public static class QuestionWords
{
    public sealed record YesWords(
        string Run, string Type, string Press, string Open, string Drop, string GoAhead,
        string Search, string Read, string Change, string Delete, string Move, string Let, string OpenSignIn, string Ok, string All);

    public sealed record AskWords(
        string RunCommand, string Type, string PressKeys, string Open,
        string DoubleClickHere, string DoubleClick, string RightClickHere, string RightClick,
        string Drag, string PointHere, string PointAt, string Scroll,
        string SwitchWindow, string MinimizeWindow, string MaximizeWindow, string RestoreWindow, string MoveWindow,
        string Wait, string ClickHere, string Press,
        string OpenAddress, string Search, string Read, string Edit, string Delete, string DeleteNamed, string Move, string Other, string SignIn, string UseScreen, string Remember);

    /// <summary>What an undo does, each said for one and for more than one. Where a language has more than two ways to count, the number stands last, after a colon.</summary>
    public sealed record UndoWords(string Ask, string Yes, string[] Back, string[] New, string[] Left);

    public sealed record Pack(
        string Cancel, string CancelIn, string InPlace, string OnSite, string ThisProgram,
        YesWords Yes, AskWords Ask, Dictionary<string, string> OutsideWhy, Dictionary<string, string> Why, UndoWords Undo);

    private static readonly Dictionary<string, Pack> All = Load();
    public static readonly Pack English = All["en"];

    // Maps the exact English sentences emitted by RiskPolicyEngine, RiskLexicon and CommandText to their keys in question_cards.json.
    private static readonly Dictionary<string, string> StaticReasons = new(StringComparer.Ordinal)
    {
        ["This may cost you money."] = "money",
        ["Something may be lost for good."] = "lost",
        ["This may cost money, or lose something for good."] = "moneyOrLost",
        ["You may not be able to undo this."] = "cantUndo",
        ["Cancel if you are not sure what it does."] = "unsure",
        ["The command could not be read. Cancel if you are not sure what it does."] = "commandUnreadable",
        ["The text is a command that downloads something and runs it."] = "downloadsAndRuns",
        ["The text is a command that can destroy data."] = "destroysData",
        ["This deletes what is selected for good, without the Recycle Bin."] = "shiftDelete",
        ["This leaves what you are doing and opens the screen where you can lock the computer or sign out."] = "ctrlAltDelete",
        ["This locks the computer, and you have to sign in again."] = "winL",
        ["This opens a menu where a single key can turn the computer off."] = "winX",
        ["On the desktop, Alt+F4 turns the computer off."] = "altF4Desktop",
        ["This closes the window and stops what is running in it."] = "altF4Window",
        ["Delete removes whatever is selected."] = "deleteSelected",
        ["Alt+S sends the message in this mail program."] = "altSMail",
        ["This program does not say what has the keyboard, so the key could press anything."] = "focusUnknownKey",
        ["This program does not say where the cursor is, so it could be in a password box."] = "focusUnknownType",
        ["What is pasted in this window runs at once if it ends with a line break."] = "terminalPaste",
        ["Enter runs the command in this window."] = "terminalEnter",
        ["The text contains Enter, so this window runs it as a command at once."] = "terminalTypeEnter",
        ["Ctrl+Enter sends the message in most mail and chat programs."] = "ctrlEnterSend",
        ["Enter sends the message."] = "enterSend",
        ["Enter sends the form, and this looks like a payment page."] = "enterPayment",
        ["This lets somebody in to an account of yours, or tells them who you are."] = "asksAccess",
        ["This window runs as administrator."] = "elevatedWindow",
        ["This hands instructions to another program."] = "uriHandler",
        ["This starts a program Windfall does not know."] = "unknownProgram",
        ["This is a page for those who make the browser. It can do more than show something."] = "browserInternal",
        ["This is not a web address. It opens a file or a program on this computer."] = "notWebAddress",
        ["This looks like a program file, not a web address."] = "looksLikeProgram"
    };

    public static IEnumerable<string> Languages => All.Keys;

    public static Pack For(string? language) =>
        All.TryGetValue(SpokenLanguage.Normalize(language), out var pack) ? pack : English;

    public static string Format(string template, params object[] args) =>
        string.Format(CultureInfo.InvariantCulture, template, args);

    /// <summary>Turns one of Windfall's own English risk reasons into the user's language, leaving any unfamiliar text as it is.</summary>
    public static string TranslateReason(string reason, Pack pack)
    {
        if (ReferenceEquals(pack, English) || string.IsNullOrWhiteSpace(reason)) return reason;
        if (StaticReasons.TryGetValue(reason, out var key) && pack.Why.TryGetValue(key, out var translated)) return translated;

        if (Between(reason, "The settings protect everything called “", "”.") is { } protectedName)
            return Format(pack.Why["protectedControl"], protectedName);
        if (Between(reason, "Dropping it on “", "” deletes it.") is { } dropName)
            return Format(pack.Why["dropRecycleBin"], dropName);
        if (Between(reason, "The question that “", "” answers could not be read.") is { } unknownLabel)
            return Format(pack.Why["nearbyUnknown"], unknownLabel);
        if (TwoBetween(reason, "“", "” answers a question about “", "”.") is var (label, word))
            return Format(pack.Why["answersAbout"], label, word);
        if (Deleted(reason) is { } selectedName)
            return Format(pack.Why["deleteNamed"], selectedName);
        if (Between(reason, "It opens in ", ", which is not a browser Windfall knows.") is { } browser)
            return Format(pack.Why["unknownBrowser"], browser);
        if (Between(reason, "", " removes a program.") is { Length: > 0 } remover)
            return Format(pack.Why["removesProgram"], remover);
        if (Between(reason, "", " can run commands and change the system.") is { Length: > 0 } tool)
            return Format(pack.Why["canRunCommands"], tool);

        return reason;
    }

    /// <summary>What the Delete key takes away, when that is known.</summary>
    internal static string? Deleted(string reason) => Between(reason, "Delete removes what is selected: “", "”.");

    private static string? Between(string text, string start, string end) =>
        text.Length >= start.Length + end.Length &&
        text.StartsWith(start, StringComparison.Ordinal) &&
        text.EndsWith(end, StringComparison.Ordinal)
            ? text[start.Length..^end.Length]
            : null;

    private static (string First, string Second)? TwoBetween(string text, string start, string middle, string end)
    {
        if (!text.StartsWith(start, StringComparison.Ordinal) || !text.EndsWith(end, StringComparison.Ordinal)) return null;
        var inner = text[start.Length..^end.Length];
        var at = inner.IndexOf(middle, StringComparison.Ordinal);
        return at >= 0 ? (inner[..at], inner[(at + middle.Length)..]) : null;
    }

    private static Dictionary<string, Pack> Load()
    {
        using var file = typeof(QuestionWords).Assembly.GetManifestResourceStream("question_cards.json")!;
        return JsonSerializer.Deserialize<Dictionary<string, Pack>>(file, new JsonSerializerOptions { PropertyNameCaseInsensitive = true })!;
    }
}
