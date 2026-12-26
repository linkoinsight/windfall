using System.Globalization;
using System.Text.RegularExpressions;
using Windfall.Core.Assistants;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Core.Undo;

namespace Windfall.Core.Formatting;

/// <summary>What is asked before something risky.</summary>
/// <param name="Yes">What the button that goes ahead says, which is what it does.</param>
/// <param name="Code">A command, a file or an address, to be shown exactly as it is.</param>
/// <param name="Page">The page in the background that it is about, with a mark around what will be pressed.</param>
/// <param name="Cancel">What the safe button says, in the language the user spoke.</param>
/// <param name="CancelIn">Format string for the countdown when the question is about to close itself.</param>
public sealed record Question(string Text, string Why, string Yes, bool IsSerious, string? Code = null, WebView? Page = null, string Cancel = "Cancel", string? CancelIn = null)
{
    /// <summary>A second way to say yes, that goes for the rest of the same thing too: what the button says, and what it does before the yes is given.</summary>
    public (string Label, Action Do)? All { get; init; }
}

/// <summary>Says what a step is the way a person would, for the question on the screen.</summary>
public static partial class PlainWords
{
    public static Question Ask(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, string? language = null, bool onSite = false)
    {
        var pack = QuestionWords.For(language);
        var why = QuestionWords.TranslateReason(decision.Reason, pack);
        if (decision.Command is { Length: > 0 } command)
            return new(pack.Ask.RunCommand, why, pack.Yes.Run, IsSerious: true, AsWritten(command), Cancel: pack.Cancel, CancelIn: pack.CancelIn);
        var yes = Yes(step, element, pack);
        // On a background page the button itself is in the picture and its name in the question, so repeating its label on the button would be a riddle.
        if (onSite && element is not null && yes == element.Name.Trim()) yes = pack.Yes.Press;
        return new(Question(step, element, window, pack, onSite), why, yes, decision.TakesClick || decision.Tier == RiskTier.Destructive, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    private static string Yes(ActionStep step, UiElementNode? element, QuestionWords.Pack pack)
    {
        switch (step.Kind)
        {
            case ActionKind.TypeText or ActionKind.SetValueOrType: return pack.Yes.Type;
            case ActionKind.KeyCombo: return pack.Yes.Press;
            case ActionKind.OpenUrl or ActionKind.LaunchApp or ActionKind.OpenOrFocusApp: return pack.Yes.Open;
            case ActionKind.Drag: return pack.Yes.Drop;
            case ActionKind.DrawPath: return pack.Yes.GoAhead;
            case ActionKind.Scroll or ActionKind.FocusWindow or ActionKind.SnapWindow: return pack.Yes.GoAhead;
        }
        var name = (element is { Name.Length: > 0 } ? element.Name : step.TargetName ?? string.Empty).Trim();
        // Two buttons that both say "Cancel" (or its translation) would be a riddle.
        return name.Length is > 1 and <= 20 && !name.Contains('\n') &&
               !name.Equals("Cancel", StringComparison.OrdinalIgnoreCase) &&
               !name.Equals(pack.Cancel, StringComparison.OrdinalIgnoreCase)
            ? name
            : pack.Yes.Press;
    }

    /// <summary>
    /// For what an assistant wants to do by itself. The command or the address is shown in full. What it does is not explained in the assistant's words: they would
    /// be those of the one who asks.
    /// </summary>
    public static Question Ask(string assistant, OutsideStep step, string? language = null)
    {
        var pack = QuestionWords.For(language);
        var (text, kindKey, yes) = step.Kind switch
        {
            "execute" => (pack.Ask.RunCommand, "execute", pack.Yes.Run),
            "fetch" => (pack.Ask.OpenAddress, "fetch", pack.Yes.Open),
            "search" => (pack.Ask.Search, "search", pack.Yes.Search),
            "read" => (pack.Ask.Read, "read", pack.Yes.Read),
            "edit" => (pack.Ask.Edit, "edit", pack.Yes.Change),
            "delete" => (pack.Ask.Delete, "delete", pack.Yes.Delete),
            "move" => (pack.Ask.Move, "move", pack.Yes.Move),
            _ => (pack.Ask.Other, "other", pack.Yes.Let)
        };
        var why = QuestionWords.Format(pack.OutsideWhy[kindKey], assistant);
        // Not beside what it is about, where it could be taken for a part of that.
        if (step.Said is { } said) why = $"{why}\n{assistant}: “{AsWritten(Short(said, 300))}”";
        return new Question(text, why, yes, step.Kind is "execute" or "delete" || step.IsDoubted, AsWritten(step.What), Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>Whether work in the background may use the screen for a while.</summary>
    /// <param name="title">What the work is called.</param>
    public static Question AskScreen(string title, string? language = null)
    {
        var pack = QuestionWords.For(language);
        return new Question(QuestionWords.Format(pack.Ask.UseScreen, Short(title, 60)), pack.Why["useScreen"], pack.Yes.Let, IsSerious: false, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>Asks whether something is to be remembered from now on, shown as it will be told each time.</summary>
    public static Question AskRemember(string fact, string? language = null)
    {
        var pack = QuestionWords.For(language);
        return new Question(pack.Ask.Remember, pack.Why["remember"], pack.Yes.Ok, IsSerious: false, Code: fact, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>Asks whether to undo something, and says all that will happen, one kind of thing to a line.</summary>
    public static Question AskUndo(UndoRecord record, string? language = null)
    {
        var pack = QuestionWords.For(language);
        int Count(params UndoKind[] kinds) => record.Changes.Count(c => kinds.Contains(c.Kind) && (c.Kind != UndoKind.Back || !c.IsFolder));
        (string[] Says, int Many)[] lines =
        [
            (pack.Undo.Back, Count(UndoKind.Back, UndoKind.Gone)), (pack.Undo.Folders, record.Changes.Count(c => c.IsFolder && c.Kind is UndoKind.Back or UndoKind.Folder)), (pack.Undo.Contents, Count(UndoKind.Contents)),
            (pack.Undo.New, Count(UndoKind.New)), (pack.Undo.NewFolders, Count(UndoKind.NewFolder)), (pack.Undo.Lost, record.Lost), (pack.Undo.Unsure, record.Unsure)
        ];
        var says = lines.Where(l => l.Many > 0).Select(l => QuestionWords.Format(l.Says[l.Many == 1 ? 0 : 1], l.Many));
        if (record.Elsewhere.Count > 0) says = says.Append(pack.Undo.Elsewhere);
        return new Question(QuestionWords.Format(pack.Undo.Ask, Short(record.Title, 60)), string.Join('\n', says), pack.Undo.Yes, IsSerious: false, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    public const string AllUndone = "The files are as they were.";

    /// <summary>What came of that.</summary>
    public static string Undone(UndoOutcome came) => came is { Theirs: 0, Busy.Count: 0 } ? AllUndone : string.Join(' ', new[]
    {
        came.Done switch { 0 => "Nothing was put back.", 1 => "One thing is as it was.", _ => $"{came.Done} things are as they were." },
        came.Theirs switch { 0 => "", 1 => "One thing was left as it is: it has been changed since.", _ => $"{came.Theirs} things were left as they are: they have been changed since." },
        came.Busy.Count switch { 0 => "", 1 => "One could not be reached. A program may have it open: close it and say “undo that” again.", _ => $"{came.Busy.Count} could not be reached. A program may have them open: close it and say “undo that” again." }
    }.Where(s => s.Length > 0));

    /// <summary>Asks to open Windfall's own browser so the user can sign in to a site once.</summary>
    public static Question AskSignIn(string host, string? language = null)
    {
        var pack = QuestionWords.For(language);
        return new Question(QuestionWords.Format(pack.Ask.SignIn, host), pack.Why["signIn"], pack.Yes.OpenSignIn, IsSerious: false, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>For a confirmation box put up by a web page in the background.</summary>
    public static Question AskPage(string pageQuestion, string site, bool isSerious, string? language = null)
    {
        var pack = QuestionWords.For(language);
        return new Question(pageQuestion, QuestionWords.Format(pack.Why["pageAsks"], site), pack.Yes.Ok, isSerious, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>With the characters that cannot be seen, some of which make a text look like another one.</summary>
    private static string AsWritten(string text) =>
        string.Concat(text.Replace("\r\n", "\n").Select(c => c is not ('\n' or '\t') && CharUnicodeInfo.GetUnicodeCategory(c) is UnicodeCategory.Format or UnicodeCategory.Control or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator ? $"\\u{(int)c:X4}" : c.ToString()));

    /// <summary>Why something could not be done, without what is only meant for an assistant: how many milliseconds it took, and what to try next.</summary>
    public static string Trouble(string why)
    {
        var plain = Milliseconds().Replace(why, "").Trim();
        var end = plain.IndexOf(". ", StringComparison.Ordinal);
        return Short(end > 0 ? plain[..end] : plain.TrimEnd('.'), 160);
    }

    [GeneratedRegex(@" \(\d+ ms\)| (?:after|in) \d+ ms")]
    private static partial Regex Milliseconds();

    /// <summary>An everyday command as something that has been done: "Open Spotify" becomes "Opened Spotify".</summary>
    public static string Done(string command)
    {
        foreach (var (now, then) in Past)
            if (Begins(command, now))
                return then + command[now.Length..];
        return command;
    }

    /// <summary>An everyday command as something that is not done, only told: "New tab" becomes "Would open a new tab".</summary>
    public static string Would(string command)
    {
        if (command.Length == 0) return "Would do that";
        foreach (var (now, bare) in Bare)
            if (Begins(command, now)) return $"Would {bare}{command[now.Length..]}";
        return Past.Any(p => Begins(command, p.Now)) ? $"Would {char.ToLowerInvariant(command[0])}{command[1..]}" : $"Would do this: {command}";
    }

    private static bool Begins(string command, string word) =>
        command.StartsWith(word, StringComparison.Ordinal) && (command.Length == word.Length || !char.IsLetter(command[word.Length]));

    // Those that are not said with the word for doing it.
    private static readonly (string Now, string Bare)[] Bare =
    [
        ("New tab", "open a new tab"), ("New document", "open a new document"), ("Page", "go a page"), ("Enter", "press Enter"), ("Back", "go back"), ("Forward", "go forward"), ("Click", "press"),
        ("Focus", "switch to"), ("Snap", "move"), ("To the", "go to the"), ("Next", "go to the next"), ("Previous", "go to the previous"), ("Volume", "turn the volume"), ("Play", "play"), ("Screenshot", "take a screenshot")
    ];

    // The longer ones first.
    private static readonly (string Now, string Then)[] Past =
    [
        ("Select all", "Selected all"), ("New tab", "Opened a new tab"), ("New document", "Opened a new document"), ("Zoom", "Zoomed"), ("Scroll", "Scrolled"), ("Page", "Went a page"),
        ("Open", "Opened"), ("Reopen", "Reopened"), ("Close", "Closed"), ("Copy", "Copied"), ("Paste", "Pasted"), ("Undo", "Undone"), ("Redo", "Redone"), ("Save", "Saved"),
        ("Enter", "Pressed Enter"), ("Back", "Went back"), ("Forward", "Went forward"), ("Refresh", "Refreshed"), ("Search", "Searched"), ("Type", "Typed"), ("Click", "Pressed"),
        ("Press", "Pressed"), ("Double-click", "Double-clicked"), ("Right-click", "Right-clicked"), ("Drag", "Dragged"), ("Switch", "Switched"), ("Focus", "Switched to"), ("Snap", "Moved"), ("Move", "Moved"), ("Point", "Pointed"), ("Wait", "Waited"), ("Mute", "Muted"), ("Take", "Took"), ("Minimize", "Minimized"), ("Maximize", "Maximized"),
        ("Restore", "Restored"), ("Show", "Showed"), ("Lock", "Locked"), ("To the", "Went to the"), ("Next", "Went to the next"), ("Previous", "Went to the previous")
    ];

    /// <summary>A step for the list of what has been done. What was typed is left out of it.</summary>
    public static string Step(ActionStep step, UiElementNode? element, WindowInfo? window)
    {
        if (step.Kind is not (ActionKind.TypeText or ActionKind.SetValueOrType)) return Question(step, element, window).TrimEnd('?');
        var name = element is { Name.Length: > 0 } ? element.Name : step.TargetName;
        return $"Type{(string.IsNullOrWhiteSpace(name) ? "" : $" in “{Short(name, 60)}”")}{(Program(window) is { } program ? $" in {program}" : string.Empty)}";
    }

    /// <summary>What a routine does, for one that was saved without a word about it: "Open example.com, press “Sign in”, and 2 more".</summary>
    public static string Steps(IReadOnlyList<ActionStep> steps)
    {
        var told = steps.Where(s => s.Kind is not (ActionKind.WaitMs or ActionKind.WaitUiChange or ActionKind.Scroll or ActionKind.HoverId or ActionKind.HoverXy or ActionKind.FocusWindow or ActionKind.SnapWindow))
            .Select(s => Step(s, null, null)).ToArray();
        if (told.Length == 0) return steps.Count == 1 ? "One step" : $"{steps.Count} steps";
        var first = string.Join(", ", told.Take(3).Select((t, i) => i == 0 ? t : char.ToLowerInvariant(t[0]) + t[1..]));
        return told.Length > 3 ? $"{first}, and {told.Length - 3} more" : first;
    }

    internal static string Question(ActionStep step, UiElementNode? element, WindowInfo? window) =>
        Question(step, element, window, QuestionWords.English, onSite: false);

    private static string Question(ActionStep step, UiElementNode? element, WindowInfo? window, QuestionWords.Pack pack, bool onSite)
    {
        var name = element is { Name.Length: > 0 } ? element.Name : step.TargetName;
        var place = Program(window) is { } program ? QuestionWords.Format(onSite ? pack.OnSite : pack.InPlace, program) : string.Empty;
        return step.Kind switch
        {
            ActionKind.TypeText or ActionKind.SetValueOrType => QuestionWords.Format(pack.Ask.Type, Short(step.EffectiveText, 60), place),
            ActionKind.KeyCombo => QuestionWords.Format(pack.Ask.PressKeys, step.Keys?.Replace("+", " + ") ?? string.Empty, place),
            ActionKind.OpenUrl => QuestionWords.Format(pack.Ask.Open, Short(RiskPolicyEngine.LocalFile(step.EffectiveText) is { } file ? $"“{Path.GetFileName(file)}”" : step.EffectiveText.Replace("https://", "", StringComparison.OrdinalIgnoreCase), 60)),
            ActionKind.LaunchApp or ActionKind.OpenOrFocusApp => QuestionWords.Format(pack.Ask.Open, Short(AppName(step, pack.ThisProgram), 80)),
            ActionKind.DoubleClickId or ActionKind.DoubleClickXy => name is null ? QuestionWords.Format(pack.Ask.DoubleClickHere, place) : QuestionWords.Format(pack.Ask.DoubleClick, Short(name, 50), place),
            ActionKind.RightClickId or ActionKind.RightClickXy => name is null ? QuestionWords.Format(pack.Ask.RightClickHere, place) : QuestionWords.Format(pack.Ask.RightClick, Short(name, 50), place),
            ActionKind.Drag or ActionKind.DrawPath => QuestionWords.Format(pack.Ask.Drag, place),
            ActionKind.HoverId or ActionKind.HoverXy => name is null ? QuestionWords.Format(pack.Ask.PointHere, place) : QuestionWords.Format(pack.Ask.PointAt, Short(name, 50), place),
            ActionKind.Scroll => QuestionWords.Format(pack.Ask.Scroll, place),
            ActionKind.FocusWindow => pack.Ask.SwitchWindow,
            ActionKind.SnapWindow => step.Snap switch
            {
                WindowSnapPosition.Minimize => pack.Ask.MinimizeWindow,
                WindowSnapPosition.Maximize => pack.Ask.MaximizeWindow,
                WindowSnapPosition.Restore => pack.Ask.RestoreWindow,
                _ => pack.Ask.MoveWindow
            },
            ActionKind.WaitMs or ActionKind.WaitUiChange => pack.Ask.Wait,
            _ => name is null ? QuestionWords.Format(pack.Ask.ClickHere, place) : QuestionWords.Format(pack.Ask.Press, Short(name, 50), place)
        };
    }

    // The name is only what the one who asks calls it. What is started is the address, so that is what has to be seen unless the two agree.
    private static string AppName(ActionStep step, string fallback = "this program")
    {
        const string appsFolder = @"shell:AppsFolder\";
        if (string.IsNullOrWhiteSpace(step.AppOrTitle)) return step.TargetName ?? fallback;
        if (!string.IsNullOrWhiteSpace(step.InStartMenu)) return step.InStartMenu;
        if (!step.AppOrTitle.StartsWith(appsFolder, StringComparison.OrdinalIgnoreCase)) return step.AppOrTitle;
        var address = step.AppOrTitle.Split('\\')[^1];
        // "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App" is how Windows writes a program from its store.
        if (address.Contains('!')) address = address.Split('_', '!')[0];
        if (string.IsNullOrWhiteSpace(step.TargetName)) return address;
        var program = (address.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? address[..^4] : address.Split('.')[^1]).Replace(" ", "");
        var said = step.TargetName.Replace(" ", "");
        return said.Length >= 4 && program.EndsWith(said, StringComparison.OrdinalIgnoreCase) ? step.TargetName : $"{step.TargetName} ({address})";
    }

    /// <summary>The program's own name, which Windows programs put last in the title, after the document or the page.</summary>
    public static string? Program(WindowInfo? window)
    {
        if (window is null) return null;
        var last = window.Title.Split([" - ", " – ", " — ", " | "], StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).LastOrDefault();
        return Short(string.IsNullOrWhiteSpace(last) ? window.ProcessName : last, 32);
    }

    /// <summary>An answer as a person would read it: the signs a model writes for headings, bold text, code and links are taken out.</summary>
    public static string Reading(string answer)
    {
        var text = CodeFence().Replace(answer.ReplaceLineEndings("\n"), string.Empty);
        text = Link().Replace(text, "$1");
        text = Heading().Replace(text, string.Empty);
        text = Bullet().Replace(text, "$1• ");
        text = Bold().Replace(text, "$2");
        text = Code().Replace(text, "$1");
        return EmptyLines().Replace(text, "\n\n").Trim();
    }

    [GeneratedRegex(@"^[ \t]*```.*\n?", RegexOptions.Multiline)]
    private static partial Regex CodeFence();

    [GeneratedRegex(@"!?\[([^\]\n]+)\]\([^)\s]+\)")]
    private static partial Regex Link();

    [GeneratedRegex(@"^#{1,6}[ \t]+", RegexOptions.Multiline)]
    private static partial Regex Heading();

    [GeneratedRegex(@"^([ \t]*)[-*][ \t]+", RegexOptions.Multiline)]
    private static partial Regex Bullet();

    [GeneratedRegex(@"(\*\*|__)(?=\S)(.+?)(?<=\S)\1")]
    private static partial Regex Bold();

    [GeneratedRegex(@"`([^`\n]+)`")]
    private static partial Regex Code();

    [GeneratedRegex(@"\n[ \t]*\n(?:[ \t]*\n)+")]
    private static partial Regex EmptyLines();

    public static string Short(string text, int max)
    {
        var line = string.Join(' ', text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        return line.Length <= max ? line : line[..(max - 1)].TrimEnd() + "…";
    }
}
