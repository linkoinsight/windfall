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
        sb.AppendLine($"Window: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}");
        sb.AppendLine($"Snapshot: #{snapshot.SnapshotId} | elements={snapshot.Elements.Count} (visited={snapshot.TotalVisited}, truncated={snapshot.Truncated})");
        sb.AppendLine("---");

        foreach (var el in snapshot.Elements)
            AppendElement(sb, el);
        AppendOutOfSight(sb, snapshot, 30);
        if (snapshot.RanOutOfTime) sb.AppendLine(TooSlow);

        return sb.ToString();
    }

    /// <summary>Compact description of a window or dialog that just came up after a click or key.</summary>
    public static string FormatAppearedWindow(UiTreeSnapshot snapshot, int maxElements = 45)
    {
        var sb = new StringBuilder(1024);
        var w = snapshot.TargetWindow;
        sb.AppendLine($"New window: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}");
        AppendElements(sb, snapshot.Elements, maxElements, snapshot.Truncated, snapshot.RanOutOfTime);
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
        sb.AppendLine($"{header}: \"{Truncate(w.Title, 200)}\" | proc={Truncate(w.ProcessName, 80)} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}");
        AppendElements(sb, snapshot.Elements, maxElements, snapshot.Truncated, snapshot.RanOutOfTime);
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

    internal const string TooSlow = "... (this program is slow to tell about its controls, so only some of them are here. Look at a picture for the rest, and click by x and y with targetName.)";

    private static void AppendElements(StringBuilder sb, IReadOnlyList<UiElementNode> elements, int maxElements, bool truncated, bool ranOutOfTime = false)
    {
        var shown = Math.Min(elements.Count, maxElements);
        for (var i = 0; i < shown; i++)
            AppendElement(sb, elements[i]);

        var omitted = elements.Count - shown;
        if (ranOutOfTime)
            sb.AppendLine(TooSlow);
        else if (omitted > 0)
            sb.AppendLine($"... (+{omitted} more controls; call desktop_inspect to read all)");
        else if (truncated)
            sb.AppendLine("... (more controls exist; call desktop_inspect to read all)");
    }

    private static void AppendElement(StringBuilder sb, UiElementNode el)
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

        if (!string.IsNullOrWhiteSpace(el.AutomationId))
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
