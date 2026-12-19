using System.Collections.Concurrent;
using System.Windows;
using System.Windows.Automation;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

public sealed class ElementRegistry
{
    private readonly ConcurrentDictionary<int, UiElementNode> _elements = new();
    private readonly ConcurrentDictionary<int, AutomationElement> _liveHandles = new();
    private long _snapshotCounter;
    private UiTreeSnapshot? _latestSnapshot;

    public UiTreeSnapshot? LatestSnapshot => _latestSnapshot;

    public UiTreeSnapshot RegisterSnapshot(
        WindowInfo window,
        IReadOnlyList<UiElementNode> elements,
        IReadOnlyDictionary<int, AutomationElement>? liveHandles,
        int totalVisited,
        bool truncated)
    {
        _elements.Clear();
        _liveHandles.Clear();

        foreach (var el in elements)
            _elements[el.Id] = el;

        if (liveHandles is not null)
        {
            foreach (var (id, handle) in liveHandles)
                _liveHandles[id] = handle;
        }

        var snap = new UiTreeSnapshot(
            SnapshotId: Interlocked.Increment(ref _snapshotCounter),
            CapturedAtUtc: DateTimeOffset.UtcNow,
            TargetWindow: window,
            Elements: elements,
            TotalVisited: totalVisited,
            Truncated: truncated);

        _latestSnapshot = snap;
        return snap;
    }

    public bool TryGetElement(int id, out UiElementNode? node) => _elements.TryGetValue(id, out node);

    /// <summary>
    /// 2ms Direct UIA invocation — activates buttons, tabs, menu items, and checkboxes
    /// without moving or hijacking the user's physical mouse cursor!
    /// </summary>
    public bool TryInvokeDirect(int id, out string patternUsed)
    {
        patternUsed = string.Empty;
        if (!_liveHandles.TryGetValue(id, out var live) ||
            !_elements.TryGetValue(id, out var node) ||
            node.IsPassword)
        {
            return false;
        }

        try
        {
            if (live.TryGetCurrentPattern(InvokePattern.Pattern, out var invObj) && invObj is InvokePattern inv)
            {
                inv.Invoke();
                patternUsed = "InvokePattern";
                return true;
            }

            if (live.TryGetCurrentPattern(SelectionItemPattern.Pattern, out var selObj) && selObj is SelectionItemPattern sel)
            {
                sel.Select();
                patternUsed = "SelectionItemPattern";
                return true;
            }

            if (live.TryGetCurrentPattern(TogglePattern.Pattern, out var togObj) && togObj is TogglePattern tog)
            {
                tog.Toggle();
                patternUsed = "TogglePattern";
                return true;
            }

            if (live.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out var expObj) && expObj is ExpandCollapsePattern exp)
            {
                if (exp.Current.ExpandCollapseState == ExpandCollapseState.Collapsed)
                    exp.Expand();
                else
                    exp.Collapse();
                patternUsed = "ExpandCollapsePattern";
                return true;
            }
        }
        catch
        {
            // Element went stale or refused COM pattern; caller falls back cleanly to SendInput.
        }

        return false;
    }

    /// <summary>
    /// 2ms Direct UIA text assignment without touching clipboard or keyboard.
    /// </summary>
    public bool TrySetValueDirect(int id, string text)
    {
        if (!_liveHandles.TryGetValue(id, out var live) ||
            !_elements.TryGetValue(id, out var node) ||
            node.IsPassword)
        {
            return false;
        }

        try
        {
            if (live.TryGetCurrentPattern(ValuePattern.Pattern, out var valObj) &&
                valObj is ValuePattern vp &&
                !vp.Current.IsReadOnly)
            {
                vp.SetValue(text);
                return true;
            }
        }
        catch
        {
            // Caller falls back to clipboard-preserving paste.
        }

        return false;
    }

    public bool TryFocusDirect(int id)
    {
        if (!_liveHandles.TryGetValue(id, out var live) ||
            !_elements.TryGetValue(id, out var node) ||
            node.IsPassword)
        {
            return false;
        }

        try
        {
            live.SetFocus();
            return true;
        }
        catch
        {
            return false;
        }
    }
}

public sealed class UiTreeInspector
{
    private static readonly HashSet<string> InteractiveControlTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "Edit", "ComboBox", "MenuItem", "TabItem", "CheckBox", "RadioButton",
        "Hyperlink", "ListItem", "TreeItem", "DataItem", "Slider", "Spinner", "SplitButton",
        "MenuBar", "ToolBar", "Document", "Window", "Pane"
    };

    private static readonly HashSet<string> AlwaysKeepTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "Edit", "ComboBox", "MenuItem", "TabItem", "CheckBox", "RadioButton",
        "Hyperlink", "Slider", "Spinner", "SplitButton", "ListItem", "TreeItem", "DataItem"
    };

    private readonly ElementRegistry _registry;

    public UiTreeInspector(ElementRegistry registry)
    {
        _registry = registry;
    }

    public UiTreeSnapshot InspectWindow(
        long? windowHandle,
        WindfallConfig config,
        int maxDepth = 20,
        int maxElements = 220,
        bool includeNonInteractiveText = false)
    {
        var hWnd = windowHandle is > 0
            ? new nint(windowHandle.Value)
            : NativeMethods.GetForegroundWindow();

        var winInfo = WindowEnumerator.GetWindowInfo(hWnd, config)
            ?? new WindowInfo(hWnd.ToInt64(), "Desktop", "explorer", 0, WindowEnumerator.GetVirtualScreenBounds(), true, false, false, false);

        if (winInfo.IsPrivacyExcluded)
            return _registry.RegisterSnapshot(winInfo, [], null, 0, false);

        // Chromium & Electron Deep-DOM Awakening: poke ALL Chrome_RenderWidgetHostHWND views with WM_GETOBJECT
        // so Electron apps (Antigravity, VS Code, Cursor, Slack, Notion) and browsers expose full DOM controls & input boxes!
        if (IsChromiumOrElectronWindow(hWnd, winInfo.ProcessName))
            TryWakeChromiumAccessibility(hWnd);

        var elements = new List<UiElementNode>(Math.Min(maxElements, 256));
        var liveHandles = new Dictionary<int, AutomationElement>(Math.Min(maxElements, 256));
        var visited = 0;
        var truncated = false;
        var nextId = 1;

        try
        {
            var root = hWnd != nint.Zero
                ? AutomationElement.FromHandle(hWnd)
                : AutomationElement.RootElement;

            if (root is not null)
            {
                Walk(root, 0, null, maxDepth, maxElements, includeNonInteractiveText, elements, liveHandles, ref visited, ref nextId, ref truncated);
            }
        }
        catch
        {
            // Partial snapshot on racing window teardown.
        }

        var (cleanElements, cleanHandles) = PruneOccludedBackgroundWebAreas(winInfo, elements, liveHandles);
        return _registry.RegisterSnapshot(winInfo, cleanElements, cleanHandles, visited, truncated);
    }

    /// <summary>
    /// Removes occluded background Electron/Chromium RootWebArea documents (such as hidden OAuth or preload webviews
    /// occupying the same full-window viewport behind the active document) and renumbers IDs contiguously [1..N].
    /// </summary>
    public static (IReadOnlyList<UiElementNode> Elements, IReadOnlyDictionary<int, AutomationElement>? Handles) PruneOccludedBackgroundWebAreas(
        WindowInfo winInfo,
        IReadOnlyList<UiElementNode> elements,
        IReadOnlyDictionary<int, AutomationElement>? liveHandles = null)
    {
        if (elements.Count < 2 || winInfo.Bounds.IsEmpty)
            return (elements, liveHandles);

        var minFullW = (int)(winInfo.Bounds.Width * 0.70);
        var minFullH = (int)(winInfo.Bounds.Height * 0.55);

        var fullWebRoots = elements
            .Where(e =>
                e.ControlType.Equals("Document", StringComparison.OrdinalIgnoreCase) &&
                string.Equals(e.AutomationId, "RootWebArea", StringComparison.OrdinalIgnoreCase) &&
                e.Bounds.Width >= minFullW &&
                e.Bounds.Height >= minFullH)
            .ToList();

        if (fullWebRoots.Count <= 1)
            return (elements, liveHandles);

        // Verify they actually overlap the same viewport (>= 80% of the smaller root's area).
        var first = fullWebRoots[0];
        var overlappingGroup = fullWebRoots.Where(r =>
        {
            var inter = r.Bounds.Intersect(first.Bounds);
            if (inter.IsEmpty) return false;
            var interArea = (long)inter.Width * inter.Height;
            var minArea = Math.Min((long)r.Bounds.Width * r.Bounds.Height, (long)first.Bounds.Width * first.Bounds.Height);
            return minArea > 0 && interArea * 100 / minArea >= 80;
        }).ToList();

        if (overlappingGroup.Count <= 1)
            return (elements, liveHandles);

        var cleanWinTitle = winInfo.Title.Trim().TrimEnd('.', '…').Trim();
        var byParent = elements.ToLookup(e => e.ParentId);

        int CountDescendants(int rootId)
        {
            var count = 0;
            var stack = new Stack<int>();
            stack.Push(rootId);
            while (stack.Count > 0)
            {
                var cur = stack.Pop();
                foreach (var child in byParent[cur])
                {
                    count++;
                    stack.Push(child.Id);
                }
            }
            return count;
        }

        var winner = overlappingGroup
            .Select((doc, idx) =>
            {
                var score = idx; // later webview wins ties
                if (!string.IsNullOrWhiteSpace(cleanWinTitle) && cleanWinTitle.Length >= 5 &&
                    !string.IsNullOrWhiteSpace(doc.Name) &&
                    (doc.Name.Contains(cleanWinTitle, StringComparison.OrdinalIgnoreCase) ||
                     cleanWinTitle.Contains(doc.Name, StringComparison.OrdinalIgnoreCase)))
                {
                    score += 1000;
                }
                score += Math.Min(CountDescendants(doc.Id), 500);
                return (doc, score);
            })
            .OrderByDescending(x => x.score)
            .First()
            .doc;

        var prunedRootIds = overlappingGroup
            .Where(r => r.Id != winner.Id)
            .Select(r => r.Id)
            .ToHashSet();

        var prunedAllIds = new HashSet<int>(prunedRootIds);
        var changed = true;
        while (changed)
        {
            changed = false;
            foreach (var el in elements)
            {
                if (el.ParentId is int pid && prunedAllIds.Contains(pid) && prunedAllIds.Add(el.Id))
                    changed = true;
            }
        }

        var idRemap = new Dictionary<int, int>(elements.Count);
        var rebuilt = new List<UiElementNode>(elements.Count - prunedAllIds.Count);
        var rebuiltHandles = liveHandles is not null ? new Dictionary<int, AutomationElement>(elements.Count - prunedAllIds.Count) : null;
        var newId = 1;

        foreach (var el in elements)
        {
            if (prunedAllIds.Contains(el.Id))
                continue;

            var assigned = newId++;
            idRemap[el.Id] = assigned;
            int? mappedParent = el.ParentId is int oldPid && idRemap.TryGetValue(oldPid, out var newPid) ? newPid : null;
            rebuilt.Add(el with { Id = assigned, ParentId = mappedParent });

            if (rebuiltHandles is not null && liveHandles!.TryGetValue(el.Id, out var h))
                rebuiltHandles[assigned] = h;
        }

        return (rebuilt, rebuiltHandles);
    }

    public static string? TryReadSelectedTextSafe(WindfallConfig config)
    {
        try
        {
            var fg = WindowEnumerator.GetForegroundWindowInfo(config);
            if (fg is { IsPrivacyExcluded: true })
                return null;

            var focused = AutomationElement.FocusedElement;
            if (focused is null || focused.Current.IsPassword)
                return null;

            if (focused.TryGetCurrentPattern(TextPattern.Pattern, out var patObj) && patObj is TextPattern tp)
            {
                var ranges = tp.GetSelection();
                if (ranges is { Length: > 0 })
                {
                    var text = ranges[0].GetText(2000)?.Trim();
                    return string.IsNullOrEmpty(text) ? null : text;
                }
            }
        }
        catch
        {
            // Many controls do not expose TextPattern; ignore quietly.
        }

        return null;
    }

    public static FocusedInputInfo? TryReadFocusedInputSafe(WindfallConfig config)
    {
        try
        {
            var fg = WindowEnumerator.GetForegroundWindowInfo(config);
            if (fg is null || fg.IsPrivacyExcluded)
                return null;

            var focused = AutomationElement.FocusedElement;
            if (focused is null || focused.Current.IsPassword)
                return null;

            var typeName = NormalizeControlType(focused.Current.ControlType);
            var name = (focused.Current.Name ?? string.Empty).Trim();
            var autoId = string.IsNullOrWhiteSpace(focused.Current.AutomationId) ? null : focused.Current.AutomationId.Trim();
            var bounds = ToScreenRect(focused.GetCurrentPropertyValue(AutomationElement.BoundingRectangleProperty));

            var testNode = new UiElementNode(0, typeName, name, autoId, null, bounds, true, true, false, false, 1, null);
            if (RiskPolicyEngine.IsPasswordTarget(testNode))
                return null;

            var isEditableType = typeName is "Edit" or "ComboBox";
            string? currentText = null;

            if (focused.TryGetCurrentPattern(ValuePattern.Pattern, out var valObj) && valObj is ValuePattern vp)
            {
                if (!vp.Current.IsReadOnly)
                    isEditableType = true;
                currentText = vp.Current.Value;
            }

            if (string.IsNullOrEmpty(currentText) &&
                focused.TryGetCurrentPattern(TextPattern.Pattern, out var txtObj) &&
                txtObj is TextPattern tp)
            {
                if (typeName is "Edit" or "Document" or "Custom" or "Group" or "Pane")
                {
                    var docText = tp.DocumentRange?.GetText(1500)?.TrimEnd('\r', '\n');
                    if (!string.IsNullOrEmpty(docText))
                        currentText = docText;
                }
            }

            if (!isEditableType && typeName != "Document")
                return null;

            if (currentText is { Length: > 1200 })
                currentText = currentText[..1200] + "…";

            return new FocusedInputInfo(typeName, name, currentText ?? string.Empty, bounds);
        }
        catch
        {
            return null;
        }
    }

    private static void Walk(
        AutomationElement element,
        int depth,
        int? parentId,
        int maxDepth,
        int maxElements,
        bool includeNonInteractiveText,
        List<UiElementNode> results,
        Dictionary<int, AutomationElement> liveHandles,
        ref int visited,
        ref int nextId,
        ref bool truncated)
    {
        if (depth > maxDepth || results.Count >= maxElements)
        {
            if (results.Count >= maxElements) truncated = true;
            return;
        }

        visited++;
        if (visited > maxElements * 8)
        {
            truncated = true;
            return;
        }

        int? currentNodeId = parentId;

        try
        {
            if (depth > 0)
            {
                var nativeHwndObj = element.GetCurrentPropertyValue(AutomationElement.NativeWindowHandleProperty);
                if (nativeHwndObj is int nativeHwnd && nativeHwnd != 0 && !NativeMethods.IsWindowVisible(new nint(nativeHwnd)))
                    return;
            }

            var isOffscreen = (bool)(element.GetCurrentPropertyValue(AutomationElement.IsOffscreenProperty) ?? false);
            if (isOffscreen && depth > 0)
                return;

            var rectObj = element.GetCurrentPropertyValue(AutomationElement.BoundingRectangleProperty);
            var bounds = ToScreenRect(rectObj);

            var controlType = element.Current.ControlType;
            var typeName = NormalizeControlType(controlType);
            var name = (element.Current.Name ?? string.Empty).Trim();
            var automationId = string.IsNullOrWhiteSpace(element.Current.AutomationId) ? null : element.Current.AutomationId.Trim();
            var isEnabled = element.Current.IsEnabled;
            var isFocusable = element.Current.IsKeyboardFocusable;
            var isPassword = element.Current.IsPassword;

            if (ShouldInclude(typeName, name, automationId, bounds, isFocusable, isPassword, depth, includeNonInteractiveText))
            {
                var caps = DetectCapabilities(element, isPassword);
                string? value = null;
                if (isPassword)
                {
                    value = "[REDACTED_PASSWORD]";
                }
                else if (caps.HasFlag(UiaCapabilities.Value) || typeName is "Edit" or "ComboBox" or "Document" or "Slider" or "Spinner")
                {
                    value = TryReadValueSafe(element, typeName);
                }

                var id = nextId++;
                results.Add(new UiElementNode(
                    Id: id,
                    ControlType: typeName,
                    Name: name,
                    AutomationId: automationId,
                    Value: value,
                    Bounds: bounds,
                    IsEnabled: isEnabled,
                    IsKeyboardFocusable: isFocusable,
                    IsPassword: isPassword,
                    IsOffscreen: isOffscreen,
                    Depth: depth,
                    ParentId: parentId,
                    Capabilities: caps));

                liveHandles[id] = element;
                currentNodeId = id;
            }
        }
        catch (ElementNotAvailableException)
        {
            return;
        }
        catch
        {
            // Keep walking siblings.
        }

        if (results.Count >= maxElements)
        {
            truncated = true;
            return;
        }

        try
        {
            var walker = TreeWalker.ControlViewWalker;
            var child = walker.GetFirstChild(element);
            while (child is not null)
            {
                Walk(child, depth + 1, currentNodeId, maxDepth, maxElements, includeNonInteractiveText, results, liveHandles, ref visited, ref nextId, ref truncated);
                if (truncated) break;
                child = walker.GetNextSibling(child);
            }
        }
        catch { }
    }

    private static UiaCapabilities DetectCapabilities(AutomationElement element, bool isPassword)
    {
        if (isPassword) return UiaCapabilities.None;
        var caps = UiaCapabilities.None;
        try
        {
            if ((bool)(element.GetCurrentPropertyValue(AutomationElement.IsInvokePatternAvailableProperty) ?? false))
                caps |= UiaCapabilities.Invoke;
            if ((bool)(element.GetCurrentPropertyValue(AutomationElement.IsValuePatternAvailableProperty) ?? false))
                caps |= UiaCapabilities.Value;
            if ((bool)(element.GetCurrentPropertyValue(AutomationElement.IsSelectionItemPatternAvailableProperty) ?? false))
                caps |= UiaCapabilities.SelectionItem;
            if ((bool)(element.GetCurrentPropertyValue(AutomationElement.IsTogglePatternAvailableProperty) ?? false))
                caps |= UiaCapabilities.Toggle;
            if ((bool)(element.GetCurrentPropertyValue(AutomationElement.IsExpandCollapsePatternAvailableProperty) ?? false))
                caps |= UiaCapabilities.ExpandCollapse;
        }
        catch { }
        return caps;
    }

    private static bool ShouldInclude(
        string typeName,
        string name,
        string? automationId,
        ScreenRect bounds,
        bool isFocusable,
        bool isPassword,
        int depth,
        bool includeNonInteractiveText)
    {
        if (depth == 0) return false;
        if (bounds.Width <= 1 || bounds.Height <= 1) return false;
        if (isPassword) return true;

        if (AlwaysKeepTypes.Contains(typeName))
            return !string.IsNullOrEmpty(name) || !string.IsNullOrEmpty(automationId) || isFocusable;

        if (typeName.Equals("Text", StringComparison.OrdinalIgnoreCase))
            return includeNonInteractiveText && !string.IsNullOrEmpty(name);

        if (InteractiveControlTypes.Contains(typeName) && isFocusable && !string.IsNullOrEmpty(name))
            return true;

        return false;
    }

    private static string? TryReadValueSafe(AutomationElement element, string typeName)
    {
        try
        {
            if (element.TryGetCurrentPattern(ValuePattern.Pattern, out var patObj) && patObj is ValuePattern vp)
            {
                var v = vp.Current.Value;
                if (!string.IsNullOrEmpty(v))
                    return v.Length > 160 ? v[..160] + "…" : v;
            }

            // React / Electron / ProseMirror contenteditable Edit controls often expose TextPattern instead of ValuePattern.
            if (typeName.Equals("Edit", StringComparison.OrdinalIgnoreCase) &&
                element.TryGetCurrentPattern(TextPattern.Pattern, out var txtObj) &&
                txtObj is TextPattern tp)
            {
                var t = tp.DocumentRange?.GetText(240)?.Trim();
                if (!string.IsNullOrEmpty(t))
                    return t.Length > 160 ? t[..160] + "…" : t;
            }
        }
        catch { }
        return null;
    }

    private static ScreenRect ToScreenRect(object? rectObj)
    {
        if (rectObj is Rect r && !r.IsEmpty && !double.IsInfinity(r.X) && !double.IsInfinity(r.Y) && !double.IsNaN(r.Width))
        {
            return new ScreenRect(
                (int)Math.Round(r.X),
                (int)Math.Round(r.Y),
                Math.Max(0, (int)Math.Round(r.Width)),
                Math.Max(0, (int)Math.Round(r.Height)));
        }
        return new ScreenRect(0, 0, 0, 0);
    }

    private static string NormalizeControlType(ControlType? ct)
    {
        if (ct is null) return "Unknown";
        var prog = ct.ProgrammaticName;
        var dot = prog.LastIndexOf('.');
        return dot >= 0 ? prog[(dot + 1)..] : prog;
    }

    private static bool IsChromiumOrElectronWindow(nint topHwnd, string proc)
    {
        if (topHwnd != nint.Zero)
        {
            var cls = new System.Text.StringBuilder(64);
            if (NativeMethods.GetClassName(topHwnd, cls, cls.Capacity) > 0 &&
                cls.ToString().StartsWith("Chrome_WidgetWin_", StringComparison.Ordinal))
            {
                return true;
            }
        }

        return proc.Equals("chrome", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("msedge", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("brave", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("vivaldi", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("antigravity", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("code", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("cursor", StringComparison.OrdinalIgnoreCase);
    }

    private static void TryWakeChromiumAccessibility(nint topHwnd)
    {
        if (topHwnd == nint.Zero) return;
        try
        {
            var sb = new System.Text.StringBuilder(128);
            NativeMethods.EnumChildWindows(topHwnd, (child, _) =>
            {
                if (!NativeMethods.IsWindowVisible(child))
                    return true;

                sb.Clear();
                if (NativeMethods.GetClassName(child, sb, sb.Capacity) > 0 &&
                    sb.ToString().StartsWith("Chrome_RenderWidgetHostHWND", StringComparison.Ordinal))
                {
                    NativeMethods.SendMessageTimeout(
                        child,
                        NativeMethods.WM_GETOBJECT,
                        nint.Zero,
                        NativeMethods.OBJID_CLIENT,
                        NativeMethods.SMTO_ABORTIFHUNG,
                        45,
                        out nuint _);
                }
                // Continue enumerating so multi-webview Electron apps (like Antigravity & VS Code) wake ALL renderers!
                return true;
            }, nint.Zero);
        }
        catch { }
    }
}
