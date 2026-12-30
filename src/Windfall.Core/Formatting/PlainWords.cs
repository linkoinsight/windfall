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
    /// <param name="said">What the assistant calls it, for "Send" alone does not tell to whom.</param>
    public static Question Ask(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision, string? language = null, bool onSite = false, string? said = null)
    {
        var pack = QuestionWords.For(language);
        var why = QuestionWords.TranslateReason(decision.Reason, pack);
        if (decision.Command is { Length: > 0 } command)
            return new(pack.Ask.RunCommand, why, pack.Yes.Run, IsSerious: true, AsWritten(command), Cancel: pack.Cancel, CancelIn: pack.CancelIn);
        // On a page in the background it is only known what has the keyboard, and that need not be what goes.
        if (onSite && QuestionWords.Deleted(decision.Reason) is not null) why = pack.Why["deleteSelected"];
        // Anywhere else, what goes is what matters, and not the key it goes with.
        else if (step.Kind == ActionKind.KeyCombo && QuestionWords.Deleted(decision.Reason) is { Length: > 0 } deleted)
        {
            // Whoever gave it its name may have wanted it to be read as something else.
            var name = AsWritten(Short(deleted, int.MaxValue));
            // One too long for the headline stands whole below it, with how many there are.
            var (text, reason) = name.Length <= 60 ? (QuestionWords.Format(pack.Ask.DeleteNamed, name, Place(window, pack, onSite)), null) : (pack.Ask.Delete, QuestionWords.Format(pack.Why["deleteNamed"], name));
            return new(text, string.Join('\n', new[] { reason, said }.OfType<string>()), pack.Yes.Delete, IsSerious: true, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
        }
        if (said is not null) why = $"{why}\n{said}";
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

    /// <summary>Asks whether to undo something, and says how much of it goes where, and how much is left.</summary>
    public static Question AskUndo(UndoRecord record, string? language = null)
    {
        var (pack, fresh) = (QuestionWords.For(language), record.Changes.Count(c => c.Kind == UndoKind.New));
        string Says(string[] says, int many) => many == 0 ? "" : QuestionWords.Format(says[many == 1 ? 0 : 1], many);
        return new Question(QuestionWords.Format(pack.Undo.Ask, Short(record.Title, 60)), $"{$"{Says(pack.Undo.Back, record.Changes.Count - fresh)} {Says(pack.Undo.New, fresh)}".Trim()}\n{Says(pack.Undo.Left, record.Left)}".Trim(),
            pack.Undo.Yes, IsSerious: false, Cancel: pack.Cancel, CancelIn: pack.CancelIn);
    }

    /// <summary>What the user has just stopped of the work in the background.</summary>
    public static string Stopped(StoppedWork work)
    {
        var (stopped, gone) = work;
        var rest = gone.Count switch { 0 => "", 1 => $"“{Short(gone[0].Title, 30)}” will not begin", var many => stopped is null ? $"{many} that waited will not begin" : $"{many} others will not begin" };
        var what = stopped is null ? "Stopped" : $"Stopped “{Short(stopped.Title, 30)}”. What was done is kept";
        return rest.Length == 0 ? what : $"{what}. {rest}";
    }

    /// <summary>What a press in the menu does about the work in the background. A stop is for all of it.</summary>
    /// <param name="last">The latest one, unless it ended so long ago that nobody looks for it.</param>
    public static string InMenu(Job? last, IReadOnlyList<Job> waiting) =>
        last is { IsWorking: true } ? $"Stop “{last.Title}”{Waits(waiting.Count)}" : waiting.Count > 1 ? $"Do not begin the {waiting.Count} that wait" : waiting.Count == 1 ? $"Do not begin “{waiting[0].Title}”" : last is null ? "" : $"Open “{last.Title}”";

    public static string Waits(int many) => many == 0 ? "" : $" · {many} waiting";

    /// <summary>What the press beside that one does, when nothing goes on and something waits.</summary>
    public static string ToBegin(Job? next) => next is null ? "" : $"Begin “{next.Title}” now";

    /// <summary>The last of what is told about one that has ended: that it changed files outside its folder, and what comes next.</summary>
    /// <param name="changed">What it did to their own files, or null.</param>
    /// <param name="undoable">What would be undone now.</param>
    /// <param name="isTrying">Windfall is set to do nothing.</param>
    public static string EndOf(Job ended, JobDesk desk, UndoRecord? changed, UndoRecord? undoable, bool isTrying, DateTimeOffset now)
    {
        // Looked at once, so that it is not promised in the same breath as it is told that another one is worked on.
        var on = desk.IsWorking ? desk.Latest : null;
        var next = AfterJob(ended, on, desk, now);
        if (changed is null) return next;
        // Not promised when it would be refused, or be about another one.
        var isPromised = undoable?.Folder == changed.Folder && WhyNoUndo(changed, on is not null, isTrying) is null;
        return $"Files of your own were changed too.{(isPromised ? " Say “undo the last job” to have them back as they were." : "")}{(next.Length > 0 ? $"\n\n{next}" : "")}";
    }

    /// <summary>What becomes of those in line, for the end of what is told about one that has ended.</summary>
    /// <param name="ended">The one that is told about.</param>
    public static string AfterJob(Job ended, JobDesk desk, DateTimeOffset now) => AfterJob(ended, desk.IsWorking ? desk.Latest : null, desk, now);

    private static string AfterJob(Job ended, Job? on, JobDesk desk, DateTimeOffset now)
    {
        if (on is not null) return on.Begun == ended.Begun ? "" : $"Now working on “{on.Title}”.";
        if (desk.Waiting is not [var next, ..]) return "";
        if (!desk.IsHeld) return next.IsOld(now) ? $"“{next.Title}” has waited for more than a day. Say so if you still want it." : "";
        return desk.HeldUntil?.ToLocalTime() is { } at ? $"“{next.Title}” begins {at.ToString(at.Date == now.ToLocalTime().Date ? "'at' HH:mm" : "dddd 'at' HH:mm", CultureInfo.InvariantCulture)}, when your plan gives more again." : $"“{next.Title}” waits until that is mended.";
    }

    /// <summary>Why something is not undone now, or null when it can be.</summary>
    public static string? WhyNoUndo(UndoRecord? record, bool isWorking, bool isTrying) => isTrying ? "Windfall is set to do nothing now" : isWorking ? "Windfall is still working. Say “undo the last job” when it is done"
        : record is null ? "There is nothing left to undo" : record.Changes.Count > 0 ? null : record.Left == 0 ? "Windows could not tell what was changed there, so nothing is undone" : "Files were changed, but it may have been you, or there is no copy of them. They are left as they are";

    /// <summary>What came of that, when it was not all of it.</summary>
    public static string Undone(UndoOutcome came, bool isBlind = false) => $"Put back: {came.Done}." + (isBlind ? " One of the folders could not be followed, so look there yourself." : "") + (came.Theirs == 0 ? "" : $" Left as they are, for they have been changed since: {came.Theirs}.") +
        (came.Rest.Count == 0 ? "" : $" Not reached: {came.Rest.Count}. A program may have them open: close it and say “undo the last job”.");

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

    /// <summary>On one line, and without the signs that cannot be seen but can turn the order of the others.</summary>
    public static string WithoutHidden(string text) =>
        string.Join(' ', string.Concat(text.Select(c => char.IsWhiteSpace(c) ? ' ' : c).Where(c => CharUnicodeInfo.GetUnicodeCategory(c) is not (UnicodeCategory.Format or UnicodeCategory.Control))).Split(' ', StringSplitOptions.RemoveEmptyEntries));

    /// <summary>With the characters that cannot be seen, some of which make a text look like another one.</summary>
    public static string AsWritten(string text) =>
        string.Concat(text.Replace("\r\n", "\n").Select(c => c is not ('\n' or '\t') && CharUnicodeInfo.GetUnicodeCategory(c) is UnicodeCategory.Format or UnicodeCategory.Control or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator ? $"\\u{(int)c:X4}" : c.ToString()));

    /// <summary>Why something could not be done, without what is only meant for an assistant: how many milliseconds it took, and what to try next.</summary>
    public static string Trouble(string why)
    {
        var plain = Milliseconds().Replace(why, "").Trim();
        var end = plain.IndexOf(". ", StringComparison.Ordinal);
        return Short(end > 0 ? plain[..end] : plain.TrimEnd('.'), 160);
    }

    /// <summary>The same for what came of something they asked for themselves. What is said of a text of theirs is written to an assistant.</summary>
    public static string Trouble(ActionBatchResult came) => came.Outcomes is [.., { Status: "holds_their_text" }]
        ? "There is a text there already: say “new document”, or “clear all” if it may go, and then ask again" : Trouble(came.Summary);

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
        var place = Place(window, pack, onSite);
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

    private static string Place(WindowInfo? window, QuestionWords.Pack pack, bool onSite) =>
        Program(window) is { } program ? QuestionWords.Format(onSite ? pack.OnSite : pack.InPlace, program) : string.Empty;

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
        // The desktop has no name, or is called "Program Manager" where nobody sees it.
        if (window is null || (window.Title is "" or "Program Manager" && window.ProcessName.Equals("explorer", StringComparison.OrdinalIgnoreCase))) return null;
        var last = window.Title.Split([" - ", " – ", " — ", " | "], StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).LastOrDefault();
        return Short(string.IsNullOrWhiteSpace(last) ? window.ProcessName : last, 32);
    }

    /// <summary>An answer as a person would read it: the signs a model writes for headings, bold text and code are taken out, and of a link there is its name.</summary>
    /// <param name="links">Whether the links are kept for the card, where they can be pressed (<see cref="AnswerLinks"/>).</param>
    public static string Reading(string answer, bool links = false) => AnswerLinks.Around(answer.ReplaceLineEndings("\n"), links, text =>
    {
        text = CodeFence().Replace(text, string.Empty);
        text = Heading().Replace(text, string.Empty);
        text = Bullet().Replace(text, "$1• ");
        text = Bold().Replace(text, "$2");
        text = Code().Replace(text, "$1");
        return EmptyLines().Replace(text, "\n\n").Trim();
    });

    [GeneratedRegex(@"^[ \t]*```.*\n?", RegexOptions.Multiline)]
    private static partial Regex CodeFence();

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

    /// <summary>The first sentence of a text, as it stands there.</summary>
    public static string First(string text) => FirstSentence().Match(text) is { Success: true } first ? first.Value : text;

    // "13.00", "no. 4" and "Dr. Lind" do not end one.
    [GeneratedRegex(@"\A\s*\S(?:[^\n]*?(?<!\b(?:\p{Lu}\p{Ll}?|Mrs|e\.g|i\.e))[.!?…]+[""”»')]*(?=\s+[\p{Lu}¿¡""“«(]|\s*(?:\n|\z))|[^\n]*)")]
    private static partial Regex FirstSentence();

    public static string Short(string text, int max)
    {
        var line = string.Join(' ', text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        if (line.Length <= max) return line;
        // An emoji is two characters, and half of one is no text.
        return line[..(char.IsHighSurrogate(line[max - 2]) ? max - 2 : max - 1)].TrimEnd() + "…";
    }
}
