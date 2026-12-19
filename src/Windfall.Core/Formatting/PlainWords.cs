using System.Text.RegularExpressions;
using Windfall.Core.Models;

namespace Windfall.Core.Formatting;

/// <summary>Says what a step is the way a person would, for the question on the screen.</summary>
public static partial class PlainWords
{
    public static string Question(ActionStep step, UiElementNode? element, WindowInfo? window)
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
