using System.Text;
using Windfall.Core.Brain;
using Windfall.Core.Models;

namespace Windfall.Core.Formatting;

/// <summary>
/// Produces a dense, LLM-optimized text representation of a UIA snapshot
/// (~300-700 tokens instead of 2,000-4,000 tokens for raw JSON or screenshots).
/// </summary>
public static class UiTreeFormatter
{
    public static string FormatVoicePrompt(
        string transcript,
        WindowInfo? activeWindow,
        BrainRouteDecision route,
        string? preCapturedUiaSummary = null,
        string? openWindowsSummary = null,
        string? selectedText = null,
        string? memoryHeader = null,
        string? liveFramePath = null,
        FocusedInputInfo? focusedInput = null)
    {
        var winCtx = activeWindow is not null
            ? $"ActiveWindow=\"{activeWindow.Title}\" (proc={activeWindow.ProcessName}, hwnd={activeWindow.Handle}, elevated={activeWindow.IsElevated})"
            : "ActiveWindow=Desktop";

        var sb = new StringBuilder(2800);
        sb.AppendLine($"[Windfall Voice Command — v3 SINGULARITY | Gear={route.GearBadge}]");
        sb.AppendLine($"Context: {winCtx}");
        sb.AppendLine($"User said: \"{transcript}\"");

        if (!string.IsNullOrWhiteSpace(selectedText))
            sb.AppendLine($"Highlighted Selection: \"{Truncate(selectedText, 700)}\"");

        if (focusedInput is not null)
        {
            var labelPart = string.IsNullOrWhiteSpace(focusedInput.Name) ? focusedInput.ControlType : $"{focusedInput.ControlType} \"{focusedInput.Name}\"";
            var textPart = string.IsNullOrEmpty(focusedInput.CurrentText) ? "(currently empty)" : $"\"{Truncate(focusedInput.CurrentText, 900)}\"";
            sb.AppendLine($"Focused Editable Input (user's text caret is ALREADY inside {labelPart} @({focusedInput.Bounds.CenterX},{focusedInput.Bounds.CenterY})): {textPart}");
        }

        if (!string.IsNullOrWhiteSpace(liveFramePath))
            sb.AppendLine($"Auto-Captured Live Screen Frame (25ms): {liveFramePath} — inspect via `desktop_screenshot` (or `read_file` if allowed) to answer visual questions accurately!");

        if (!string.IsNullOrWhiteSpace(memoryHeader))
        {
            sb.AppendLine();
            sb.AppendLine(memoryHeader);
        }

        sb.AppendLine();
        sb.AppendLine("STRICT v3 EXECUTION & ZERO-ALT-TAB RULES:");
        sb.AppendLine("1. SILENT MODE: NEVER call `desktop_speak` unless the user explicitly asked you to read out loud.");
        sb.AppendLine("2. ZERO-ALT-TAB ON-SCREEN REPLIES: Your own voice session runs invisibly in the background (\"Windfall Desktop Voice\"). The user is looking at `ActiveWindow` in Context above (EVEN WHEN `ActiveWindow` is another Antigravity workspace window, VS Code, Chrome, or Notepad!). Whenever you answer a question, describe what you see, or report edits, ALWAYS call `desktop_show_card` (`{\"title\":\"Windfall\",\"body\":\"...\"}`) so your answer pops up on-screen!");
        sb.AppendLine("3. IN-PLACE WRITING & FIXING WHAT THE USER JUST WROTE: If the user asks you to write, type, rewrite, or \"fix what I just wrote\" in the current window/input box, NEVER switch away to a different app! Act directly inside `ActiveWindow`:");
        sb.AppendLine("   - If `Focused Editable Input` is listed above, the user's cursor is ALREADY inside that input box! Call `desktop_act_batch` with `{\"intentSummary\":\"Fix text\",\"steps\":[{\"kind\":\"SetValueOrType\",\"clearFirst\":true,\"text\":\"<corrected/new text>\"}]}` to replace it cleanly in-place (omit `clearFirst` only if appending).");
        sb.AppendLine("   - If not yet focused, pass `elementId`, `targetName` (e.g. `\"Ask anything\"`), or `(x, y)` on `SetValueOrType` and Windfall will automatically focus/click that input box and type/replace the text!");
        sb.AppendLine("4. ONE-TURN EXECUTION (ServerName=`windfall_windfall`):");
        sb.AppendLine("   - `desktop_act_batch`: `{\"intentSummary\":\"label\",\"steps\":[{\"kind\":\"InvokeOrClickId|ClickSemantic|SetValueOrType|OpenOrFocusApp|OpenUrl|SnapWindow|KeyCombo|Scroll|FocusWindow\",\"elementId\":1,\"targetName\":\"Save\",\"text\":\"...\",\"clearFirst\":true,\"url\":\"https://...\",\"keys\":\"Ctrl+S\",\"appOrTitle\":\"chrome.exe\",\"snap\":\"Left|Right|Maximize\",\"openNewTabIfRunning\":true}]}`");
        sb.AppendLine("   - `desktop_overlay_guide`: `{\"bannerText\":\"...\",\"autoAdvanceSteps\":true,\"annotations\":[{\"kind\":\"Ring\",\"bounds\":{\"x\":0,\"y\":0,\"width\":40,\"height\":30},\"label\":\"Step\",\"stepNumber\":1}]}`");
        sb.AppendLine("   - `desktop_memory_remember`: `{\"key\":\"...\",\"value\":\"...\"}` when user asks you to remember a preference or shortcut.");

        if (!string.IsNullOrWhiteSpace(openWindowsSummary))
        {
            sb.AppendLine();
            sb.AppendLine("Open Windows (0ms cached):");
            sb.AppendLine(openWindowsSummary);
        }

        if (!string.IsNullOrWhiteSpace(preCapturedUiaSummary))
        {
            sb.AppendLine();
            sb.AppendLine("Active Window Live UIA Tree (IDs cached for 2ms Direct UIA Invoke/SetValue):");
            sb.AppendLine(preCapturedUiaSummary);
        }

        return sb.ToString();
    }

    public static string ToCompactText(UiTreeSnapshot snapshot)
    {
        var sb = new StringBuilder(2048);
        var w = snapshot.TargetWindow;
        sb.AppendLine($"Window: \"{w.Title}\" | proc={w.ProcessName} | hwnd={w.Handle} | bounds=({w.Bounds.X},{w.Bounds.Y},{w.Bounds.Width}x{w.Bounds.Height}) | elevated={w.IsElevated}");
        sb.AppendLine($"Snapshot: #{snapshot.SnapshotId} | elements={snapshot.Elements.Count} (visited={snapshot.TotalVisited}, truncated={snapshot.Truncated})");
        sb.AppendLine("---");

        foreach (var el in snapshot.Elements)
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

            if (el.IsPassword)
                sb.Append(" [PASSWORD:BLOCKED]");
            if (!el.IsEnabled)
                sb.Append(" [disabled]");

            sb.AppendLine();
        }

        return sb.ToString();
    }

    private static string Truncate(string input, int maxLen)
    {
        var singleLine = input.Replace('\r', ' ').Replace('\n', ' ').Trim();
        return singleLine.Length <= maxLen ? singleLine : singleLine[..(maxLen - 1)] + "…";
    }
}
