using System.Globalization;
using System.Text.RegularExpressions;
using Windfall.Core.Assistants;
using Windfall.Core.Models;

namespace Windfall.Core.Formatting;

/// <summary>What is asked before something risky.</summary>
/// <param name="Yes">What the button that goes ahead says, which is what it does.</param>
/// <param name="Code">A command, a file or an address, to be shown exactly as it is.</param>
/// <param name="Page">The page in the background that it is about, with a mark around what will be pressed.</param>
public sealed record Question(string Text, string Why, string Yes, bool IsSerious, string? Code = null, WebView? Page = null);

/// <summary>Says what a step is the way a person would, for the question on the screen.</summary>
public static partial class PlainWords
{
    public static Question Ask(ActionStep step, UiElementNode? element, WindowInfo? window, RiskDecision decision) =>
        decision.Command is { Length: > 0 } command ? new("Run this command?", decision.Reason, "Run it", IsSerious: true, AsWritten(command)) :
        new(Question(step, element, window), decision.Reason, Yes(step, element), decision.Tier == RiskTier.Destructive);

    private static string Yes(ActionStep step, UiElementNode? element)
    {
        switch (step.Kind)
        {
            case ActionKind.TypeText or ActionKind.SetValueOrType: return "Type it";
            case ActionKind.KeyCombo: return "Press it";
            case ActionKind.OpenUrl or ActionKind.LaunchApp or ActionKind.OpenOrFocusApp: return "Open it";
            case ActionKind.Drag: return "Drop it";
            case ActionKind.Scroll or ActionKind.FocusWindow or ActionKind.SnapWindow: return "Go ahead";
        }
        var name = (element is { Name.Length: > 0 } ? element.Name : step.TargetName ?? string.Empty).Trim();
        // Two buttons that both say "Cancel" would be a riddle.
        return name.Length is > 1 and <= 20 && !name.Contains('\n') && !name.Equals("Cancel", StringComparison.OrdinalIgnoreCase) ? name : "Press it";
    }

    /// <summary>
    /// For what an assistant wants to do by itself. The command or the address is shown in full. What it does is not explained in the assistant's words: they would
    /// be those of the one who asks.
    /// </summary>
    public static Question Ask(string assistant, OutsideStep step)
    {
        var (text, why, yes) = step.Kind switch
        {
            "execute" => ("Run this command?", "wants to run this on your computer. Cancel if you are not sure what it does.", "Run it"),
            "fetch" => ("Open this address?", "wants to read what is there.", "Open it"),
            "search" => ("Search for this?", "wants to look it up.", "Search"),
            "read" => ("Read this?", "wants to read it.", "Let it read"),
            "edit" => ("Change this file?", "wants to change it.", "Change it"),
            "delete" => ("Delete this?", "wants to delete it.", "Delete it"),
            "move" => ("Move this?", "wants to move it.", "Move it"),
            _ => ("Let it do this?", "wants to do this by itself.", "Let it")
        };
        return new Question(text, $"Your assistant {assistant} {why}", yes, step.Kind is "execute" or "delete", AsWritten(step.What));
    }

    /// <summary>With the characters that cannot be seen, some of which make a text look like another one.</summary>
    private static string AsWritten(string text) =>
        string.Concat(text.Replace("\r\n", "\n").Select(c => c is not ('\n' or '\t') && CharUnicodeInfo.GetUnicodeCategory(c) is UnicodeCategory.Format or UnicodeCategory.Control ? $"\\u{(int)c:X4}" : c.ToString()));

    /// <summary>An everyday command as something that has been done: "Open Spotify" becomes "Opened Spotify".</summary>
    public static string Done(string command)
    {
        foreach (var (now, then) in Past)
            if (command.StartsWith(now, StringComparison.Ordinal) && (command.Length == now.Length || !char.IsLetter(command[now.Length])))
                return then + command[now.Length..];
        return command;
    }

    // The longer ones first.
    private static readonly (string Now, string Then)[] Past =
    [
        ("Select all", "Selected all"), ("New tab", "Opened a new tab"), ("New document", "Opened a new document"), ("Zoom", "Zoomed"), ("Scroll", "Scrolled"), ("Page", "Went a page"),
        ("Open", "Opened"), ("Reopen", "Reopened"), ("Close", "Closed"), ("Copy", "Copied"), ("Paste", "Pasted"), ("Undo", "Undone"), ("Redo", "Redone"), ("Save", "Saved"),
        ("Enter", "Pressed Enter"), ("Back", "Went back"), ("Forward", "Went forward"), ("Refresh", "Refreshed"), ("Search", "Searched"), ("Type", "Typed"), ("Click", "Pressed"),
        ("Press", "Pressed"), ("Switch", "Switched"), ("Focus", "Switched to"), ("Snap", "Moved"), ("Move", "Moved"), ("Point", "Pointed"), ("Wait", "Waited"), ("Mute", "Muted"), ("Take", "Took"), ("Minimize", "Minimized"), ("Maximize", "Maximized"),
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

    internal static string Question(ActionStep step, UiElementNode? element, WindowInfo? window)
    {
        var name = element is { Name.Length: > 0 } ? element.Name : step.TargetName;
        var place = Program(window) is { } program ? $" in {program}" : string.Empty;
        return step.Kind switch
        {
            ActionKind.TypeText or ActionKind.SetValueOrType => $"Type “{Short(step.EffectiveText, 60)}”{place}?",
            ActionKind.KeyCombo => $"Press {step.Keys?.Replace("+", " + ")}{place}?",
            ActionKind.OpenUrl => $"Open {Short(step.EffectiveText.Replace("https://", "", StringComparison.OrdinalIgnoreCase), 60)}?",
            ActionKind.LaunchApp or ActionKind.OpenOrFocusApp => $"Open {Short(AppName(step), 80)}?",
            ActionKind.DoubleClickId or ActionKind.DoubleClickXy => name is null ? $"Double-click here{place}?" : $"Double-click “{Short(name, 50)}”{place}?",
            ActionKind.RightClickId or ActionKind.RightClickXy => name is null ? $"Right-click here{place}?" : $"Right-click “{Short(name, 50)}”{place}?",
            ActionKind.Drag => $"Drag and drop{place}?",
            ActionKind.HoverId or ActionKind.HoverXy => name is null ? $"Point here{place}?" : $"Point at “{Short(name, 50)}”{place}?",
            ActionKind.Scroll => $"Scroll{place}?",
            ActionKind.FocusWindow => "Switch to another window?",
            ActionKind.SnapWindow => $"{(step.Snap is WindowSnapPosition.Minimize or WindowSnapPosition.Maximize or WindowSnapPosition.Restore ? step.Snap.ToString() : "Move")} a window?",
            ActionKind.WaitMs or ActionKind.WaitUiChange => "Wait?",
            _ => name is null ? $"Click here{place}?" : $"Press “{Short(name, 50)}”{place}?"
        };
    }

    // The name is only what the one who asks calls it. What is started is the address, so that is what has to be seen unless the two agree.
    private static string AppName(ActionStep step)
    {
        const string appsFolder = @"shell:AppsFolder\";
        if (string.IsNullOrWhiteSpace(step.AppOrTitle)) return step.TargetName ?? "this program";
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
