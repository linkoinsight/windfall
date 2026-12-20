using System.Windows;
using System.Windows.Automation;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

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

    /// <summary>What one walk through a window has come across.</summary>
    private sealed class Reading(WindowInfo window)
    {
        public readonly WindowInfo Window = window;
        public readonly List<UiElementNode> Elements = new(256);
        public readonly Dictionary<int, AutomationElement> Live = new(256);
        /// <summary>The windows within the window that have been come across.</summary>
        public readonly HashSet<nint> Parts = [];
        public int Visited, NextId = 1;
        /// <summary>There was room for no more.</summary>
        public bool IsFull;
        /// <summary>Something in view lies deeper than was asked for.</summary>
        public bool GoesDeeper;
        /// <summary>There is a web page with something in it, told about or not.</summary>
        public bool HasPage;
    }

    private (long Window, long AtMs) _waitedFor = (0, long.MinValue / 2);

    public UiTreeSnapshot InspectWindow(long? windowHandle, WindfallConfig config, int maxDepth = 20, int maxElements = 220, bool includeNonInteractiveText = false) =>
        Keep(Read(WindowOf(windowHandle), config, maxDepth, maxElements, includeNonInteractiveText));

    /// <summary>
    /// For an assistant, who looks once and believes what it sees. A browser nobody has read for a while tells what is on the page only about a second after it was
    /// first asked. Until then there are its own buttons, and nothing to say that a page is missing. A window that has no page is waited for once, and not each time.
    /// </summary>
    public async Task<UiTreeSnapshot> InspectWithPageAsync(long? windowHandle, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, CancellationToken ct = default)
    {
        var window = WindowOf(windowHandle);
        var started = Environment.TickCount64;
        var reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText);
        if (!IsPageMissing(reading, window) || (_waitedFor.Window == window && started - _waitedFor.AtMs < 30_000)) return Keep(reading);
        while (IsPageMissing(reading, window) && Environment.TickCount64 - started < 1500)
        {
            await Task.Delay(120, ct).ConfigureAwait(false);
            // It may have been closed meanwhile, and then what was seen last is what there is to tell.
            if (!NativeMethods.IsWindowVisible(window)) break;
            reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText);
        }
        if (IsPageMissing(reading, window)) _waitedFor = (window, Environment.TickCount64);
        return Keep(reading);
    }

    private static bool IsPageMissing(Reading reading, nint window) =>
        reading is { HasPage: false, IsFull: false, GoesDeeper: false, Window: { IsPrivacyExcluded: false, IsMinimized: false } } && IsChromiumOrElectronWindow(window, reading.Window.ProcessName);

    private static nint WindowOf(long? handle) => handle is > 0 ? new nint(handle.Value) : NativeMethods.GetForegroundWindow();

    /// <summary>Gives the controls their lasting numbers. Only a reading that is told about is kept.</summary>
    private UiTreeSnapshot Keep(Reading reading)
    {
        if (reading.Window.IsPrivacyExcluded) return _registry.RegisterSnapshot(reading.Window, [], null, 0, false);
        var (elements, live) = PruneOccludedBackgroundWebAreas(reading.Window, reading.Elements, reading.Live);
        return _registry.RegisterSnapshot(reading.Window, elements, live, reading.Visited, reading.IsFull || reading.GoesDeeper);
    }

    private static Reading Read(nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText)
    {
        var winInfo = WindowEnumerator.GetWindowInfo(hWnd, config)
            ?? new WindowInfo(hWnd.ToInt64(), "Desktop", "explorer", 0, WindowEnumerator.GetVirtualScreenBounds(), true, false, false, false);
        var reading = new Reading(winInfo);
        if (winInfo.IsPrivacyExcluded) return reading;

        // Chromium & Electron Deep-DOM Awakening: poke ALL Chrome_RenderWidgetHostHWND views with WM_GETOBJECT
        // so Electron apps (Antigravity, VS Code, Cursor, Slack, Notion) and browsers expose full DOM controls & input boxes!
        if (IsChromiumOrElectronWindow(hWnd, winInfo.ProcessName))
            TryWakeChromiumAccessibility(hWnd);

        try
        {
            var root = hWnd != nint.Zero
                ? AutomationElement.FromHandle(hWnd)
                : AutomationElement.RootElement;

            if (root is not null)
                Walk(root, 0, null, maxDepth, maxElements, includeNonInteractiveText, reading);
            ReadWhatWasLeftOut(hWnd, config, maxDepth, maxElements, includeNonInteractiveText, reading);
        }
        catch
        {
            // Partial snapshot on racing window teardown.
        }
        return reading;
    }

    /// <summary>
    /// Reads parts that the main window tree leaves out: XAML InputSite islands (taskbar, Quick Settings, WinUI 3)
    /// and open top-level popup menus or dropdowns belonging to this window.
    /// </summary>
    private static void ReadWhatWasLeftOut(nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, Reading reading)
    {
        var extras = new List<nint>(Islands.In(hWnd));
        foreach (var popup in Islands.PopupsOf(hWnd, reading.Window.ProcessId))
        {
            // Never read a popup that belongs to a private window.
            if (WindowEnumerator.GetWindowInfo(popup, config) is { IsPrivacyExcluded: true })
                continue;
            extras.Add(popup);
            extras.AddRange(Islands.In(popup));
        }

        foreach (var part in extras)
        {
            if (reading.IsFull) return;
            if (reading.Parts.Contains(part) || reading.Parts.Contains(NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT))) continue;
            if (Islands.Read(part) is not { } root) continue;

            // Most windows do tell about these parts, without saying which part it was. The first few things in it are enough to know that.
            if (reading.Elements.Count > 0)
            {
                var first = new Reading(reading.Window);
                Walk(root, 0, null, maxDepth, 5, includeNonInteractiveText, first);
                if (first.Elements.Count == 0 || first.Elements.All(e => Same(reading, e) is not null)) continue;
            }
            var more = new Reading(reading.Window) { NextId = reading.NextId };
            Walk(root, 0, null, maxDepth, maxElements - reading.Elements.Count, includeNonInteractiveText, more);
            Add(more, reading);
        }
    }

    private static void Add(Reading more, Reading reading)
    {
        var known = new Dictionary<int, int>();
        foreach (var element in more.Elements)
        {
            var parent = element.ParentId is int p && known.TryGetValue(p, out var already) ? already : element.ParentId;
            if (Same(reading, element) is { } same) { known[element.Id] = same.Id; continue; }
            reading.Elements.Add(element with { ParentId = parent });
            reading.Live[element.Id] = more.Live[element.Id];
        }
        reading.NextId = more.NextId;
        reading.Visited += more.Visited;
        reading.IsFull |= more.IsFull;
        reading.GoesDeeper |= more.GoesDeeper;
        reading.HasPage |= more.HasPage;
    }

    private static UiElementNode? Same(Reading reading, UiElementNode element) =>
        reading.Elements.Find(e => e.Bounds == element.Bounds && e.ControlType == element.ControlType && e.Name == element.Name && e.AutomationId == element.AutomationId);

    /// <summary>
    /// Removes occluded background Electron/Chromium RootWebArea documents (such as hidden OAuth or preload webviews
    /// occupying the same full-window viewport behind the active document) and renumbers IDs contiguously [1..N].
    /// These are positions in one reading; <see cref="ElementRegistry"/> turns them into the lasting numbers a model is shown.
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

            return AutomationElement.FocusedElement is { } focused ? SelectedText(focused) : null;
        }
        catch
        {
            // Many controls do not expose TextPattern; ignore quietly.
            return null;
        }
    }

    /// <summary>What is marked in the control, unless it is one for secrets.</summary>
    internal static string? SelectedText(AutomationElement control)
    {
        var what = control.Current;
        if (RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, NormalizeControlType(what.ControlType), what.Name ?? "", what.AutomationId, null, default, true, true, what.IsPassword, false, 0, null))) return null;
        if (!control.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) || pattern is not TextPattern text || text.GetSelection() is not { Length: > 0 } marked) return null;
        return marked[0].GetText(2000)?.Trim() is { Length: > 0 } found ? found : null;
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
        Reading reading)
    {
        if (reading.Elements.Count >= maxElements)
        {
            reading.IsFull = true;
            return;
        }
        if (depth > maxDepth)
        {
            // What is beside it can still be read.
            if (!reading.GoesDeeper)
            {
                try { reading.GoesDeeper = element.GetCurrentPropertyValue(AutomationElement.IsOffscreenProperty) is not true; }
                catch (ElementNotAvailableException) { }
            }
            return;
        }

        reading.Visited++;
        if (reading.Visited > maxElements * 8)
        {
            reading.IsFull = true;
            return;
        }

        int? currentNodeId = parentId;
        var isPage = false;

        try
        {
            if (depth > 0)
            {
                var nativeHwndObj = element.GetCurrentPropertyValue(AutomationElement.NativeWindowHandleProperty);
                if (nativeHwndObj is int nativeHwnd && nativeHwnd != 0)
                {
                    if (!NativeMethods.IsWindowVisible(new nint(nativeHwnd))) return;
                    reading.Parts.Add(new nint(nativeHwnd));
                }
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
            isPage = typeName == "Document" && automationId == "RootWebArea";

            if (ShouldInclude(typeName, name, automationId, bounds, isFocusable, isPassword, depth, includeNonInteractiveText))
            {
                var caps = DetectCapabilities(element, isPassword);
                string? value = null;
                // A key or a code can be in a field Windows does not know to be secret.
                if (isPassword || RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, typeName, name, automationId, null, bounds, isEnabled, isFocusable, false, isOffscreen, depth, parentId)))
                {
                    value = "[REDACTED_PASSWORD]";
                }
                else if (caps.HasFlag(UiaCapabilities.Value) || typeName is "Edit" or "ComboBox" or "Document" or "Slider" or "Spinner")
                {
                    value = TryReadValueSafe(element, typeName);
                }

                var id = reading.NextId++;
                reading.Elements.Add(new UiElementNode(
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

                reading.Live[id] = element;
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

        if (reading.Elements.Count >= maxElements)
        {
            reading.IsFull = true;
            return;
        }

        try
        {
            var walker = TreeWalker.ControlViewWalker;
            var child = walker.GetFirstChild(element);
            if (isPage && child is not null) reading.HasPage = true;
            while (child is not null)
            {
                Walk(child, depth + 1, currentNodeId, maxDepth, maxElements, includeNonInteractiveText, reading);
                if (reading.IsFull) break;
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

    internal static ScreenRect ToScreenRect(object? rectObj)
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

    internal static string NormalizeControlType(ControlType? ct)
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
