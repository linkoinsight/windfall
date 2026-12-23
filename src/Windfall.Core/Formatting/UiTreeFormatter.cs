using System.Globalization;
using System.Text;
using Windfall.Core.Models;

namespace Windfall.Core.Formatting;

/// <summary>
/// Produces a dense, LLM-optimized text representation of a UIA snapshot
/// (~300-700 tokens instead of 2,000-4,000 tokens for raw JSON or screenshots).
/// </summary>
public static class UiTreeFormatter
{
    public static string ToCompactText(UiTreeSnapshot snapshot)
    {
        var sb = new StringBuilder(2048);
        var w = snapshot.TargetWindow;
        sb.AppendLine($"Window: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}{(w.IsNotAnswering ? $" | {NotAnswering}" : "")}");
        sb.AppendLine($"Snapshot: #{snapshot.SnapshotId} | elements={snapshot.Elements.Count} (visited={snapshot.TotalVisited}, truncated={snapshot.Truncated})");
        sb.AppendLine("---");

        var twins = Twins(snapshot.Elements);
        for (var i = 0; i < snapshot.Elements.Count; i++)
        {
            AppendLayer(sb, snapshot.Elements, i);
            AppendElement(sb, snapshot.Elements[i], twins);
        }
        if (snapshot.IsMenuOpen) sb.AppendLine(MenuIsOpen);
        AppendOutOfSight(sb, snapshot, 30);
        if (snapshot.RanOutOfTime) sb.AppendLine(TooSlow);

        return sb.ToString();
    }

    /// <summary>Compact description of a window or dialog that just came up after a click or key.</summary>
    public static string FormatAppearedWindow(UiTreeSnapshot snapshot, int maxElements = 45)
    {
        var sb = new StringBuilder(1024);
        var w = snapshot.TargetWindow;
        sb.AppendLine($"New window: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}{(w.IsNotAnswering ? $" | {NotAnswering}" : "")}");
        AppendElements(sb, snapshot.Elements, maxElements, snapshot.Truncated, snapshot.RanOutOfTime);
        if (snapshot.IsMenuOpen) sb.AppendLine(MenuIsOpen);
        AppendOutOfSight(sb, snapshot, 15);
        return sb.ToString().TrimEnd();
    }

    /// <summary>Compact list of controls (such as a menu, popup or inline panel) that just appeared in the same window.</summary>
    public static string FormatAppearedControls(WindowInfo window, IReadOnlyList<UiElementNode> added, int maxElements = 45)
    {
        var sb = new StringBuilder(1024);
        sb.AppendLine($"Appeared in \"{Truncate(window.Title, 200)}\" (hwnd={window.Handle}):");
        AppendElements(sb, added, maxElements, truncated: false);
        return sb.ToString().TrimEnd();
    }

    /// <summary>Compact description of the current window after an action batch (for thenLook, OpenUrl or early stop).</summary>
    public static string FormatWindowControls(UiTreeSnapshot snapshot, int maxElements = 80, string header = "Window")
    {
        var sb = new StringBuilder(1536);
        var w = snapshot.TargetWindow;
        sb.AppendLine($"{header}: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}{(w.IsNotAnswering ? $" | {NotAnswering}" : "")}");
        AppendElements(sb, snapshot.Elements, maxElements, snapshot.Truncated, snapshot.RanOutOfTime);
        if (snapshot.IsMenuOpen) sb.AppendLine(MenuIsOpen);
        AppendOutOfSight(sb, snapshot, 15);
        return sb.ToString().TrimEnd();
    }

    /// <summary>A list longer than its window says what else it holds. Whoever knows that need not scroll and look for it.</summary>
    private static void AppendOutOfSight(StringBuilder sb, UiTreeSnapshot snapshot, int max)
    {
        if (snapshot.OutOfSight is not { Count: > 0 } hidden) return;
        var more = Math.Max(snapshot.OutOfSightCount, hidden.Count) - Math.Min(hidden.Count, max);
        sb.AppendLine($"out of sight (ClickSemantic with the name scrolls to it): {string.Join(", ", hidden.Take(max).Select(h => $"{h.ControlType} \"{Truncate(h.Name, 60)}\""))}{(more > 0 ? $", and at least {more} more" : "")}");
    }

    internal const string NotAnswering = "NOT ANSWERING just now: wait a few seconds (WaitMs) and look again";
    internal const string OnTop = "-- open on top of the window (a menu, a list or a small window) --";
    internal const string MenuIsOpen = "-- the menu is open: choose in it, or press Escape to go back to the window under it --";
    internal const string Under = "-- the window under it --";

    internal const string TooSlow = "... (this program is slow to tell about its controls, so only some of them are here. Look at a picture for the rest, and click by x and y with targetName.)";

    private static void AppendLayer(StringBuilder sb, IReadOnlyList<UiElementNode> elements, int i)
    {
        if (i == 0 && elements[i].IsOnTop) sb.AppendLine(OnTop);
        else if (i > 0 && elements[i - 1].IsOnTop && !elements[i].IsOnTop) sb.AppendLine(Under);
    }

    private static void AppendElements(StringBuilder sb, IReadOnlyList<UiElementNode> elements, int maxElements, bool truncated, bool ranOutOfTime = false)
    {
        var shown = Math.Min(elements.Count, maxElements);
        var twins = Twins(elements);
        for (var i = 0; i < shown; i++)
        {
            AppendLayer(sb, elements, i);
            AppendElement(sb, elements[i], twins);
        }

        var omitted = elements.Count - shown;
        if (ranOutOfTime)
            sb.AppendLine(TooSlow);
        else if (omitted > 0)
            sb.AppendLine($"... (+{omitted} more controls; call desktop_inspect to read all)");
        else if (truncated)
            sb.AppendLine("... (more controls exist; call desktop_inspect to read all)");
    }

    /// <summary>What the numbers drawn in a picture stand for. Without it whoever looks at the picture has to guess which of the small boxes is which.</summary>
    public static string? NumbersInPicture(IEnumerable<UiElementNode> shown, int most = 1400)
    {
        var sb = new StringBuilder(most + 60);
        var left = 0;
        foreach (var el in shown)
        {
            var name = Truncate(el.Name, 40);
            if (name.Length == 0 || el.ControlType is "Document" or "Window" or "Pane" or "Group" or "Text" or "Image") continue;
            var one = $"{el.Id} {el.ControlType} \"{name}\"{(el.State is null ? "" : $" [{el.State}]")}{(el.IsEnabled ? "" : " [disabled]")}";
            if (sb.Length + one.Length > most) { left++; continue; }
            if (sb.Length > 0) sb.Append("; ");
            sb.Append(one);
        }
        if (left > 0) sb.Append($"; and {left} more, which desktop_inspect names");
        return sb.Length == 0 ? null : sb.ToString();
    }

    /// <summary>Controls of the same kind and name. Only those need the name the program itself has for them to be told apart.</summary>
    private static HashSet<(string, string)> Twins(IReadOnlyList<UiElementNode> elements) =>
        [.. elements.Where(e => !string.IsNullOrWhiteSpace(e.Name)).GroupBy(e => (e.ControlType, e.Name)).Where(g => g.Skip(1).Any()).Select(g => g.Key)];

    private static void AppendElement(StringBuilder sb, UiElementNode el, HashSet<(string, string)> twins)
    {
        var indent = new string(' ', Math.Min(el.Depth, 6));
        sb.Append(indent);
        sb.Append($"[{el.Id}] {el.ControlType}");

        if (!string.IsNullOrWhiteSpace(el.Name))
            sb.Append($" \"{Truncate(el.Name, 80)}\"");

        if (!string.IsNullOrWhiteSpace(el.Value))
        {
            var safeVal = el.IsPassword ? "[REDACTED_PASSWORD]" : Truncate(el.Value, 60);
            sb.Append($" val=\"{safeVal}\"");
        }

        if (!string.IsNullOrWhiteSpace(el.AutomationId) && (string.IsNullOrWhiteSpace(el.Name) || twins.Contains((el.ControlType, el.Name))))
            sb.Append($" aid={Truncate(el.AutomationId, 32)}");

        sb.Append($" @({el.Bounds.CenterX},{el.Bounds.CenterY} {el.Bounds.Width}x{el.Bounds.Height})");

        if (el.Capabilities != UiaCapabilities.None)
        {
            var caps = new List<string>(3);
            if (el.Capabilities.HasFlag(UiaCapabilities.Invoke)) caps.Add("inv");
            if (el.Capabilities.HasFlag(UiaCapabilities.Value)) caps.Add("val");
            if (el.Capabilities.HasFlag(UiaCapabilities.SelectionItem)) caps.Add("sel");
            if (el.Capabilities.HasFlag(UiaCapabilities.Toggle)) caps.Add("tog");
            if (el.Capabilities.HasFlag(UiaCapabilities.ExpandCollapse)) caps.Add("exp");
            sb.Append($" {{{string.Join(',', caps)}}}");
        }

        if (el.State is not null)
            sb.Append($" [{el.State}]");
        if (el.IsPassword)
            sb.Append(" [PASSWORD:BLOCKED]");
        if (!el.IsEnabled)
            sb.Append(" [disabled]");

        sb.AppendLine();
    }

    private static string Truncate(string input, int maxLen)
    {
        var sb = new StringBuilder(input.Length);
        foreach (var ch in input)
        {
            if (ch is '\r' or '\n') { sb.Append(' '); continue; }
            // Strip invisible format/BiDi/control marks so hostile screen labels cannot hide or reverse text.
            if (CharUnicodeInfo.GetUnicodeCategory(ch) is UnicodeCategory.Format or UnicodeCategory.Control)
                continue;
            sb.Append(ch);
        }
        var singleLine = sb.ToString().Trim();
        return singleLine.Length <= maxLen ? singleLine : singleLine[..(maxLen - 1)] + "…";
    }
}
