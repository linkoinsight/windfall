using System.Collections.Concurrent;
using System.Diagnostics;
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

    /// <summary>
    /// Everything that is asked about a control. One by one that is some twenty questions to the other program for every control in its window; together it is one.
    /// </summary>
    internal static readonly CacheRequest InOneCall = AllAtOnce(TreeScope.Element);
    /// <summary>The same, and of all that is directly in the control too. One question for each part of a window is three to four times as fast as one for each control.</summary>
    private static readonly CacheRequest WithWhatIsInIt = AllAtOnce(TreeScope.Element | TreeScope.Children);

    private static CacheRequest AllAtOnce(TreeScope scope)
    {
        var all = new CacheRequest { TreeScope = scope };
        foreach (var property in new[]
        {
            AutomationElement.RuntimeIdProperty, AutomationElement.NativeWindowHandleProperty, AutomationElement.IsOffscreenProperty, AutomationElement.BoundingRectangleProperty,
            AutomationElement.ControlTypeProperty, AutomationElement.NameProperty, AutomationElement.AutomationIdProperty, AutomationElement.IsEnabledProperty,
            AutomationElement.IsKeyboardFocusableProperty, AutomationElement.IsPasswordProperty, AutomationElement.IsInvokePatternAvailableProperty,
            AutomationElement.IsValuePatternAvailableProperty, AutomationElement.IsSelectionItemPatternAvailableProperty, AutomationElement.IsTogglePatternAvailableProperty,
            AutomationElement.IsExpandCollapsePatternAvailableProperty, AutomationElement.IsRangeValuePatternAvailableProperty, AutomationElement.IsScrollItemPatternAvailableProperty,
            TogglePattern.ToggleStateProperty, SelectionItemPattern.IsSelectedProperty, ExpandCollapsePattern.ExpandCollapseStateProperty,
            RangeValuePattern.ValueProperty, RangeValuePattern.MinimumProperty, RangeValuePattern.MaximumProperty
        }) all.Add(property);
        return all;
    }

    // A window is mostly read in a few hundredths of a second. Some programs need half a minute to tell about their controls, and a few never answer. Nobody waits for
    // that: what has been told by then is used, and the rest is seen in a picture. A program that was too slow gets less time the next time, until it is quick again.
    internal const int ReadingMs = 1500;
    // For somebody who asks. To an assistant, half of the controls cost a round of its own, which takes longer than this.
    private const int LookingMs = 2500;
    // However long the one before took, some time of its own.
    private const int AtLeastMs = 800;
    private const int LastAnswerMs = 250;
    // An ordinary answer takes less than one, and a few on a slow computer.
    private const int SlowAnswerMs = 40;
    private static readonly ConcurrentDictionary<string, int> TooSlow = new(StringComparer.OrdinalIgnoreCase);
    private static readonly ConcurrentDictionary<nint, (Task Asking, Reading Reading)> StillAsking = new();

    internal static int PatienceMs(int timesTooSlow, bool isLookedFor = false) => isLookedFor ? LookingMs : timesTooSlow switch { 0 => ReadingMs, 1 => 900, _ => 400 };

    /// <summary>What one walk through a window has come across.</summary>
    private sealed class Reading(WindowInfo window, long until)
    {
        public readonly WindowInfo Window = window;
        private long _until = until;
        public long Until => Volatile.Read(ref _until);
        /// <summary>Somebody who needs all of it has come to wait for a reading that was begun in the background.</summary>
        public void GiveUntil(long later) { if (!IsTimeUp && later > Until) Volatile.Write(ref _until, later); }
        public readonly List<UiElementNode> Elements = new(256);
        public readonly Dictionary<int, AutomationElement> Live = new(256);
        /// <summary>What the system calls each control.</summary>
        public readonly Dictionary<AutomationElement, string> Keys = new(256, ReferenceEqualityComparer.Instance);
        /// <summary>The program was too slow to tell about all of it.</summary>
        public volatile bool RanOut;
        public bool IsTimeUp => RanOut || Environment.TickCount64 >= Until;

        /// <summary>What there is by now, while the program may still be busy with the last question.</summary>
        public Reading AsFarAsItCame()
        {
            var copy = new Reading(Window, Until) { RanOut = true };
            lock (Elements)
            {
                copy.Elements.AddRange(Elements);
                foreach (var (id, live) in Live) copy.Live[id] = live;
                foreach (var (live, key) in Keys) copy.Keys[live] = key;
                copy.OutOfSight.AddRange(OutOfSight);
                (copy.Visited, copy.NextId, copy.IsFull, copy.GoesDeeper, copy.HasPage, copy.OutOfSightCount) = (Visited, NextId, IsFull, GoesDeeper, HasPage, OutOfSightCount);
            }
            return copy;
        }
        /// <summary>The windows within the window that have been come across.</summary>
        public readonly HashSet<nint> Parts = [];
        /// <summary>What is there and has to be scrolled to.</summary>
        public readonly List<OutOfSight> OutOfSight = [];
        public int OutOfSightCount;
        public int Visited, NextId = 1;
        /// <summary>There was room for no more.</summary>
        public bool IsFull;
        /// <summary>Something in view lies deeper than was asked for.</summary>
        public bool GoesDeeper;
        /// <summary>There is a web page with something in it, told about or not.</summary>
        public bool HasPage;
    }

    private (long Window, long AtMs) _waitedFor = (0, long.MinValue / 2);

    /// <param name="inBackground">Nobody waits for the answer, and a program that is slow is not to be kept busy with it.</param>
    public UiTreeSnapshot InspectWindow(long? windowHandle, WindfallConfig config, int maxDepth = 20, int maxElements = 220, bool includeNonInteractiveText = false, bool inBackground = false) =>
        Keep(Read(WindowOf(windowHandle), config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: !inBackground));

    /// <summary>
    /// For an assistant, who looks once and believes what it sees. A browser nobody has read for a while tells what is on the page only about a second after it was
    /// first asked. Until then there are its own buttons, and nothing to say that a page is missing. A window that has no page is waited for once, and not each time.
    /// </summary>
    public async Task<UiTreeSnapshot> InspectWithPageAsync(long? windowHandle, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, CancellationToken ct = default)
    {
        var window = WindowOf(windowHandle);
        var started = Environment.TickCount64;
        var reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: true);
        if (!IsPageMissing(reading, window) || (_waitedFor.Window == window && started - _waitedFor.AtMs < 30_000)) return Keep(reading);
        while (IsPageMissing(reading, window) && Environment.TickCount64 - started < ReadingMs)
        {
            await Task.Delay(120, ct).ConfigureAwait(false);
            // It may have been closed meanwhile, and then what was seen last is what there is to tell.
            if (!NativeMethods.IsWindowVisible(window)) break;
            reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: true);
        }
        if (IsPageMissing(reading, window)) _waitedFor = (window, Environment.TickCount64);
        return Keep(reading);
    }

    private static bool IsPageMissing(Reading reading, nint window) =>
        reading is { HasPage: false, IsFull: false, GoesDeeper: false, RanOut: false, Window: { IsPrivacyExcluded: false, IsMinimized: false } } && IsChromiumOrElectronWindow(window, reading.Window.ProcessName);

    private static nint WindowOf(long? handle) => handle is > 0 ? new nint(handle.Value) : NativeMethods.GetForegroundWindow();

    /// <summary>Gives the controls their lasting numbers. Only a reading that is told about is kept.</summary>
    private UiTreeSnapshot Keep(Reading reading)
    {
        if (reading.Window.IsPrivacyExcluded) return _registry.RegisterSnapshot(reading.Window, [], null, 0, false);
        var (elements, live) = PruneOccludedBackgroundWebAreas(reading.Window, reading.Elements, reading.Live);
        var keys = new Dictionary<int, string>(elements.Count);
        foreach (var (id, control) in live ?? new Dictionary<int, AutomationElement>())
            if (reading.Keys.TryGetValue(control, out var key)) keys[id] = key;
        return _registry.RegisterSnapshot(reading.Window, elements, live, reading.Visited, reading.IsFull || reading.GoesDeeper || reading.RanOut, keys, reading.RanOut) with { OutOfSight = reading.OutOfSight, OutOfSightCount = reading.OutOfSightCount };
    }

    private static Reading Read(nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, bool isLookedFor = false)
    {
        var winInfo = WindowEnumerator.GetWindowInfo(hWnd, config)
            ?? new WindowInfo(hWnd.ToInt64(), "Desktop", "explorer", 0, WindowEnumerator.GetVirtualScreenBounds(), true, false, false, false);
        var slow = TooSlow.GetValueOrDefault(winInfo.ProcessName);
        var patience = PatienceMs(slow, isLookedFor);
        var came = Environment.TickCount64;
        var reading = new Reading(winInfo, came + patience);
        if (winInfo.IsPrivacyExcluded) return reading;

        Reading fresh;
        Task asking;
        while (true)
        {
            var mine = fresh = new Reading(winInfo, Environment.TickCount64 + patience);
            asking = new Task(() => ReadInto(mine, hWnd, config, maxDepth, maxElements, includeNonInteractiveText));
            if (StillAsking.TryAdd(hWnd, (asking, mine))) break;
            // Somebody else is asking it. Two at once only make the line longer, so that one is let finish first, and when it does not answer, what it told by then is what there is.
            if (!StillAsking.TryGetValue(hWnd, out var other)) continue;
            if (isLookedFor) other.Reading.GiveUntil(came + patience);
            if (!other.Asking.Wait((int)Math.Clamp(other.Reading.Until + LastAnswerMs - Environment.TickCount64, 0, LookingMs + LastAnswerMs))) return other.Reading.AsFarAsItCame();
            StillAsking.TryRemove(KeyValuePair.Create(hWnd, other));
            // It can have begun before what was just done, so the window is asked again, in what is left of the time.
            patience = Math.Max(Math.Min(AtLeastMs, patience), patience - (int)(Environment.TickCount64 - came));
        }
        reading = fresh;
        var began = Environment.TickCount64;
        var entry = (asking, fresh);
        asking.Start(TaskScheduler.Default);
        // When it does answer in the end, or its window goes away, nothing of it is kept.
        asking.ContinueWith(_ => StillAsking.TryRemove(KeyValuePair.Create(hWnd, entry)), TaskScheduler.Default);
        if (!asking.Wait(patience + LastAnswerMs))
        {
            fresh.RanOut = true;
            reading = fresh.AsFarAsItCame();
        }
        if (reading.RanOut) TooSlow[winInfo.ProcessName] = slow + 1;
        else if (Environment.TickCount64 - began < ReadingMs) TooSlow.TryRemove(winInfo.ProcessName, out _);
        return reading;
    }

    private static void ReadInto(Reading reading, nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText)
    {
        var winInfo = reading.Window;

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
                Walk(root.GetUpdatedCache(InOneCall), 0, null, maxDepth, maxElements, includeNonInteractiveText, reading);
            ReadWhatWasLeftOut(hWnd, config, maxDepth, maxElements, includeNonInteractiveText, reading);
        }
        catch
        {
            // Partial snapshot on racing window teardown.
        }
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
            if (reading.IsFull || reading.IsTimeUp) return;
            if (reading.Parts.Contains(part) || reading.Parts.Contains(NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT))) continue;
            if (Islands.Read(part) is not { } found) continue;
            AutomationElement root;
            try { root = found.GetUpdatedCache(InOneCall); }
            catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { continue; }

            // Most windows do tell about these parts, without saying which part it was. The first few things in it are enough to know that.
            if (reading.Elements.Count > 0)
            {
                var first = new Reading(reading.Window, reading.Until);
                Walk(root, 0, null, maxDepth, 5, includeNonInteractiveText, first);
                if (first.Elements.Count == 0 || first.Elements.All(e => Same(reading, e) is not null)) continue;
            }
            var more = new Reading(reading.Window, reading.Until) { NextId = reading.NextId };
            Walk(root, 0, null, maxDepth, maxElements - reading.Elements.Count, includeNonInteractiveText, more);
            Add(more, reading);
        }
    }

    private static void Add(Reading more, Reading reading)
    {
        var known = new Dictionary<int, int>();
        lock (reading.Elements)
        {
            foreach (var element in more.Elements)
            {
                var parent = element.ParentId is int p && known.TryGetValue(p, out var already) ? already : element.ParentId;
                if (Same(reading, element) is { } same) { known[element.Id] = same.Id; continue; }
                var live = more.Live[element.Id];
                reading.Elements.Add(element with { ParentId = parent });
                reading.Live[element.Id] = live;
                if (more.Keys.TryGetValue(live, out var key)) reading.Keys[live] = key;
            }
            reading.NextId = more.NextId;
            reading.Visited += more.Visited;
            reading.IsFull |= more.IsFull;
            reading.GoesDeeper |= more.GoesDeeper;
            reading.HasPage |= more.HasPage;
            reading.RanOut |= more.RanOut;
        }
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

            return LiveElementReader.Bounded(() => AutomationElement.FocusedElement is { } focused ? SelectedText(focused) : null, 500);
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

    public static FocusedInputInfo? TryReadFocusedInputSafe(WindfallConfig config) => LiveElementReader.Bounded(() => ReadFocusedInput(config), 700);

    private static FocusedInputInfo? ReadFocusedInput(WindfallConfig config)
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

    /// <param name="element">As it came with <see cref="InOneCall"/>.</param>
    private static void Walk(
        AutomationElement element,
        int depth,
        int? parentId,
        int maxDepth,
        int maxElements,
        bool includeNonInteractiveText,
        Reading reading)
    {
        if (reading.IsTimeUp)
        {
            reading.RanOut = true;
            return;
        }
        if (reading.Elements.Count >= maxElements)
        {
            reading.IsFull = true;
            return;
        }
        var told = element.Cached;
        if (depth > maxDepth)
        {
            // What is beside it can still be read.
            reading.GoesDeeper |= !told.IsOffscreen;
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
            if (depth > 0 && told.NativeWindowHandle is not 0 and var nativeHwnd)
            {
                if (!NativeMethods.IsWindowVisible(new nint(nativeHwnd))) return;
                reading.Parts.Add(new nint(nativeHwnd));
            }

            var isOffscreen = told.IsOffscreen;
            if (isOffscreen && depth > 0)
            {
                if (!reading.Window.IsMinimized) NoteOutOfSight(told, element, reading);
                return;
            }

            var bounds = ToScreenRect(told.BoundingRectangle);
            var typeName = NormalizeControlType(told.ControlType);
            var name = (told.Name ?? string.Empty).Trim();
            var automationId = string.IsNullOrWhiteSpace(told.AutomationId) ? null : told.AutomationId.Trim();
            var isEnabled = told.IsEnabled;
            var isFocusable = told.IsKeyboardFocusable;
            var isPassword = told.IsPassword;
            isPage = typeName == "Document" && automationId == "RootWebArea";

            if (ShouldInclude(typeName, name, automationId, bounds, isFocusable, isPassword, depth, includeNonInteractiveText))
            {
                var caps = isPassword ? UiaCapabilities.None : CapabilitiesOf(element);
                string? value = null;
                // A key or a code can be in a field Windows does not know to be secret.
                if (isPassword || RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, typeName, name, automationId, null, bounds, isEnabled, isFocusable, false, isOffscreen, depth, parentId)))
                {
                    value = "[REDACTED_PASSWORD]";
                }
                else if (caps.HasFlag(UiaCapabilities.Value) || typeName is "Edit" or "ComboBox" or "Document" or "Slider" or "Spinner")
                {
                    value = TryReadValueSafe(element, typeName) ?? (typeName is "Slider" or "Spinner" ? RangeOf(element) : null);
                }

                var id = reading.NextId++;
                var node = new UiElementNode(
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
                    Capabilities: caps,
                    State: isPassword ? null : StateOf(element));
                // Asked before the lock is taken: whoever has waited long enough must be able to take what there is.
                var key = LiveElementReader.ToldKey(element);
                lock (reading.Elements)
                {
                    reading.Elements.Add(node);
                    reading.Live[id] = element;
                    if (key is not null) reading.Keys[element] = key;
                }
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
            foreach (var child in WhatIsIn(element, told.ControlType, reading))
            {
                if (isPage) reading.HasPage = true;
                Walk(child, depth + 1, currentNodeId, maxDepth, maxElements, includeNonInteractiveText, reading);
                if (reading.IsFull || reading.RanOut) break;
            }
        }
        catch { }
    }

    /// <summary>
    /// What is directly in a control. The first and the last are asked for by themselves, which shows how quick the program is. When it is quick all of it comes in one
    /// answer, before anything of it is looked into. From a slow one, and from a list, which can have a hundred thousand rows, they come one at a time, so that there is
    /// something to tell when the time is up.
    /// </summary>
    private static IEnumerable<AutomationElement> WhatIsIn(AutomationElement element, ControlType kind, Reading reading)
    {
        var walker = TreeWalker.ControlViewWalker;
        var asked = Stopwatch.GetTimestamp();
        var first = walker.GetFirstChild(element, InOneCall);
        if (first is null) yield break;
        var last = walker.GetLastChild(element, InOneCall);
        var isQuick = Stopwatch.GetElapsedTime(asked).TotalMilliseconds < SlowAnswerMs;
        if (last is null || Automation.Compare(first, last))
        {
            yield return first;
            yield break;
        }

        if (isQuick && !reading.IsTimeUp && kind != ControlType.List && kind != ControlType.DataGrid && kind != ControlType.Table && kind != ControlType.Tree)
        {
            AutomationElementCollection? all = null;
            try { all = element.GetUpdatedCache(WithWhatIsInIt).CachedChildren; }
            catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException)
            {
                // One of them went away in that moment. One at a time the others can still be told about.
            }
            if (all is { Count: > 0 })
            {
                foreach (AutomationElement one in all) yield return one;
                yield break;
            }
        }
        for (var child = first; child is not null; child = walker.GetNextSibling(child, InOneCall)) yield return child;
    }

    // More names than this are never told.
    private const int MaxOutOfSight = 40;

    private static void NoteOutOfSight(AutomationElement.AutomationElementInformation told, AutomationElement element, Reading reading)
    {
        var kind = NormalizeControlType(told.ControlType);
        if (told.IsPassword || string.IsNullOrWhiteSpace(told.Name) || !LiveElementReader.IsPressable(kind) || element.GetCachedPropertyValue(AutomationElement.IsScrollItemPatternAvailableProperty) is not true) return;
        lock (reading.Elements)
        {
            reading.OutOfSightCount++;
            if (reading.OutOfSight.Count < MaxOutOfSight) reading.OutOfSight.Add(new OutOfSight(kind, told.Name.Trim()));
        }
    }

    /// <summary>Scrolls to a control that is in the window and out of sight, the way the program does that itself. Nothing is pressed, and the mouse stays where it is.</summary>
    /// <param name="exactly">The control has to be called just that, and not something that begins or ends with it.</param>
    /// <returns>Where the control is now, and how many there are by that name. With more than one nothing is scrolled.</returns>
    public (ScreenRect? At, int Found) BringIntoView(nint hWnd, string name, string? controlType, WindfallConfig config, bool exactly = false)
    {
        if (hWnd == nint.Zero || string.IsNullOrWhiteSpace(name) || WindowEnumerator.GetWindowInfo(hWnd, config) is not { IsPrivacyExcluded: false, IsMinimized: false }) return (null, 0);
        var wanted = name.Trim();
        var found = Hidden(hWnd, wanted, controlType);
        if (found.Count == 0 && !exactly && _registry.LatestSnapshot is { OutOfSight: { } hidden } last && last.TargetWindow.Handle == hWnd.ToInt64() &&
            hidden.Where(h => h.Name.Contains(wanted, StringComparison.OrdinalIgnoreCase)).Select(h => h.Name).Distinct().ToArray() is [var whole])
            found = Hidden(hWnd, whole, controlType);
        return found.Count == 1 ? (ScrollTo(found[0]), 1) : (null, found.Count);
    }

    private static IReadOnlyList<AutomationElement> Hidden(nint hWnd, string name, string? controlType) => LiveElementReader.Bounded(() =>
    {
        var called = new AndCondition(new PropertyCondition(AutomationElement.IsOffscreenProperty, true), new PropertyCondition(AutomationElement.IsPasswordProperty, false), new PropertyCondition(AutomationElement.NameProperty, name, PropertyConditionFlags.IgnoreCase));
        var all = AutomationElement.FromHandle(hWnd).FindAll(TreeScope.Descendants, called).Cast<AutomationElement>()
            .Where(e => NormalizeControlType(e.Current.ControlType) is var kind && (controlType is null ? LiveElementReader.IsPressable(kind) : kind.Equals(controlType, StringComparison.OrdinalIgnoreCase))).Take(20).ToList();
        // A line in a list and the box or link in it are called the same, and are one thing.
        return all.Where(e => !all.Any(o => !ReferenceEquals(o, e) && LiveElementReader.IsSameOrInside(e, o) && !LiveElementReader.IsSameOrInside(o, e))).ToList();
    }, 1500) ?? [];

    /// <returns>Where it is now, or null when it did not come into view.</returns>
    internal static ScreenRect? ScrollTo(AutomationElement control)
    {
        try
        {
            var scrolling = Task.Run(() =>
            {
                if (control.TryGetCurrentPattern(ScrollItemPattern.Pattern, out var pattern)) ((ScrollItemPattern)pattern).ScrollIntoView();
                else control.SetFocus();
            });
            if (!scrolling.Wait(1000)) return null;
            // Many programs glide there. It is there when it stands still.
            ScreenRect? before = null;
            for (var until = Environment.TickCount64 + 900; Environment.TickCount64 < until; Thread.Sleep(50))
            {
                var now = control.Current.IsOffscreen ? default : ToScreenRect(control.Current.BoundingRectangle);
                if (!now.IsEmpty && now == before) return now;
                before = now;
            }
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException or AggregateException) { }
        return null;
    }

    /// <summary>How a control is set, where it says so, from an answer to <see cref="InOneCall"/>.</summary>
    internal static string? StateOf(AutomationElement told)
    {
        bool Has(AutomationProperty pattern) => told.GetCachedPropertyValue(pattern) is true;
        var isTree = told.Cached.ControlType == ControlType.TreeItem;
        var tick = Has(AutomationElement.IsTogglePatternAvailableProperty) && told.GetCachedPropertyValue(TogglePattern.ToggleStateProperty) is ToggleState state ? TickWord(state) : null;
        var picked = Has(AutomationElement.IsSelectionItemPatternAvailableProperty) && told.GetCachedPropertyValue(SelectionItemPattern.IsSelectedProperty) is true ? "selected" : null;
        var open = !Has(AutomationElement.IsExpandCollapsePatternAvailableProperty) ? null : told.GetCachedPropertyValue(ExpandCollapsePattern.ExpandCollapseStateProperty) switch
        {
            ExpandCollapseState.Expanded => "open",
            ExpandCollapseState.Collapsed when isTree => "closed",
            _ => null
        };
        return tick is null && picked is null && open is null ? null : string.Join(", ", new[] { tick, picked, open }.OfType<string>());
    }

    internal static string TickWord(ToggleState state) => state switch { ToggleState.On => "on", ToggleState.Off => "off", _ => "partly on" };

    /// <summary>Where a slider stands, and between what.</summary>
    private static string? RangeOf(AutomationElement told) =>
        told.GetCachedPropertyValue(AutomationElement.IsRangeValuePatternAvailableProperty) is true && told.GetCachedPropertyValue(RangeValuePattern.ValueProperty) is double now &&
        told.GetCachedPropertyValue(RangeValuePattern.MinimumProperty) is double from && told.GetCachedPropertyValue(RangeValuePattern.MaximumProperty) is double to && to > from
            ? string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{now:0.##} ({from:0.##} to {to:0.##})")
            : null;

    private static UiaCapabilities CapabilitiesOf(AutomationElement told)
    {
        bool Has(AutomationProperty pattern) => told.GetCachedPropertyValue(pattern) is true;
        return (Has(AutomationElement.IsInvokePatternAvailableProperty) ? UiaCapabilities.Invoke : UiaCapabilities.None) |
               (Has(AutomationElement.IsValuePatternAvailableProperty) ? UiaCapabilities.Value : UiaCapabilities.None) |
               (Has(AutomationElement.IsSelectionItemPatternAvailableProperty) ? UiaCapabilities.SelectionItem : UiaCapabilities.None) |
               (Has(AutomationElement.IsTogglePatternAvailableProperty) ? UiaCapabilities.Toggle : UiaCapabilities.None) |
               (Has(AutomationElement.IsExpandCollapsePatternAvailableProperty) ? UiaCapabilities.ExpandCollapse : UiaCapabilities.None);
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
