using System.Windows.Automation;
using Windfall.Core.Models;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

public enum ElementState
{
    /// <summary>The control the number was given to is still there and still called the same.</summary>
    Present,
    /// <summary>The number was never handed out, or so long ago that it has been forgotten.</summary>
    Unknown,
    /// <summary>The control is no longer on the screen.</summary>
    Gone,
    /// <summary>Something else is there now, or the control has changed its name.</summary>
    Changed
}

/// <param name="Shown">The control as it was when the number was handed out.</param>
/// <param name="Now">The control as it is at this moment, with its current position.</param>
public sealed record ElementLookup(ElementState State, UiElementNode? Shown, UiElementNode? Now, WindowInfo? Window);

public enum InvokeOutcome
{
    /// <summary>The control offers no direct way to press it; nothing has been done.</summary>
    NotSupported,
    Done,
    /// <summary>The control said no before anything happened (disabled, or not available).</summary>
    Refused,
    /// <summary>The call went out and then failed. It may have worked, so it must not be repeated another way.</summary>
    Uncertain
}

/// <param name="Confirmed">True or false when the control's own state could be read back, null when it has none.</param>
public sealed record InvokeReport(InvokeOutcome Outcome, string Pattern = "", bool? Confirmed = null, string? Detail = null);

/// <summary>
/// Hands out the numbers a model uses to point at controls. A number belongs to one control for as long as Windfall runs:
/// reading the window again never moves it to another control, and it is never used twice.
/// </summary>
public sealed class ElementRegistry
{
    private const int MaxRemembered = 6000;

    private sealed class Entry
    {
        public required string Key;
        public required UiElementNode Node;
        public required WindowInfo Window;
        public AutomationElement? Handle;
        public long LastSeen;
    }

    private readonly object _gate = new();
    private readonly Dictionary<string, int> _idByKey = new(StringComparer.Ordinal);
    private readonly Dictionary<int, Entry> _entries = [];
    private int _nextId;
    private long _snapshotCounter;
    private volatile UiTreeSnapshot? _latestSnapshot;

    public UiTreeSnapshot? LatestSnapshot => _latestSnapshot;

    private (long Window, IReadOnlyList<OutOfSight> Names) _outOfSight = (0, []);

    /// <summary>What was last told about as out of sight in a window. It has mostly been read since by somebody who did not ask for that.</summary>
    public IReadOnlyList<OutOfSight> ToldOutOfSight(long window)
    {
        lock (_gate) return _outOfSight.Window == window ? _outOfSight.Names : [];
    }

    /// <param name="firstId">
    /// Where to start counting. By default somewhere new each time, so a number a model still remembers from before a restart is unknown rather than wrong.
    /// </param>
    public ElementRegistry(int? firstId = null)
    {
        _nextId = Math.Max(1, firstId ?? Random.Shared.Next(1, 90) * 100 + 1);
    }

    public UiTreeSnapshot RegisterSnapshot(
        WindowInfo window,
        IReadOnlyList<UiElementNode> elements,
        IReadOnlyDictionary<int, AutomationElement>? liveHandles,
        int totalVisited,
        bool truncated) =>
        RegisterSnapshot(window, elements, liveHandles, totalVisited, truncated, RuntimeKeys(elements, liveHandles));

    /// <param name="runtimeKeys">What the system calls each control, by its number in <paramref name="elements"/>.</param>
    public UiTreeSnapshot RegisterSnapshot(
        WindowInfo window,
        IReadOnlyList<UiElementNode> elements,
        IReadOnlyDictionary<int, AutomationElement>? liveHandles,
        int totalVisited,
        bool truncated,
        IReadOnlyDictionary<int, string> runtimeKeys,
        bool ranOutOfTime = false,
        IReadOnlyList<OutOfSight>? outOfSight = null,
        int outOfSightCount = 0,
        bool isMenuOpen = false,
        bool isPart = false)
    {
        lock (_gate)
        {
            var seen = ++_snapshotCounter;
            var stable = new Dictionary<int, int>(elements.Count);
            var used = new HashSet<string>(StringComparer.Ordinal);
            var result = new List<UiElementNode>(elements.Count);

            foreach (var el in elements)
            {
                var key = KeyOf(window.Handle, el, runtimeKeys.GetValueOrDefault(el.Id));
                for (var n = 2; !used.Add(key); n++)
                    key = $"{KeyOf(window.Handle, el, runtimeKeys.GetValueOrDefault(el.Id))}#{n}";

                if (!_idByKey.TryGetValue(key, out var id))
                {
                    id = _nextId++;
                    _idByKey[key] = id;
                }
                stable[el.Id] = id;

                int? parent = el.ParentId is int pid && stable.TryGetValue(pid, out var mapped) ? mapped : null;
                var node = el with { Id = id, ParentId = parent };
                result.Add(node);
                _entries[id] = new Entry
                {
                    Key = key,
                    Node = node,
                    Window = window,
                    Handle = liveHandles?.GetValueOrDefault(el.Id),
                    LastSeen = seen
                };
            }

            ForgetOldest();

            var snap = new UiTreeSnapshot(
                SnapshotId: seen,
                CapturedAtUtc: DateTimeOffset.UtcNow,
                TargetWindow: window,
                Elements: result,
                TotalVisited: totalVisited,
                Truncated: truncated,
                RanOutOfTime: ranOutOfTime,
                OutOfSight: outOfSight,
                OutOfSightCount: outOfSightCount,
                IsMenuOpen: isMenuOpen);
            // A few controls that were asked for by name are not what the window looks like.
            if (!isPart) _latestSnapshot = snap;
            // Of a window that has become private nothing is kept.
            if (outOfSight is not null || (window.IsPrivacyExcluded && _outOfSight.Window == window.Handle)) _outOfSight = (window.Handle, outOfSight ?? []);
            return snap;
        }
    }

    public bool TryGetElement(int id, out UiElementNode? node)
    {
        lock (_gate)
        {
            node = _entries.GetValueOrDefault(id)?.Node;
            return node is not null;
        }
    }

    public AutomationElement? GetHandle(int id)
    {
        lock (_gate) return _entries.GetValueOrDefault(id)?.Handle;
    }

    /// <summary>The window a control was seen in, without asking anybody.</summary>
    public long? SeenIn(int id)
    {
        lock (_gate) return _entries.GetValueOrDefault(id)?.Window.Handle;
    }

    /// <summary>Asks the control itself whether it is still what the number was given to.</summary>
    public ElementLookup Check(int id)
    {
        Entry? entry;
        lock (_gate) entry = _entries.GetValueOrDefault(id);
        if (entry is null)
            return new ElementLookup(ElementState.Unknown, null, null, null);

        var shown = entry.Node;
        if (entry.Handle is null)
        {
            // Without a live handle the last reading of the window is all there is to go by.
            var current = _latestSnapshot?.Elements.FirstOrDefault(e => e.Id == id);
            return new ElementLookup(current is null ? ElementState.Gone : ElementState.Present, shown, current, entry.Window);
        }

        if (entry.Window.Handle != 0 && !NativeMethods.IsWindowVisible(new nint(entry.Window.Handle)))
            return new ElementLookup(ElementState.Gone, shown, null, entry.Window);

        UiElementNode now;
        try
        {
            now = LiveElementReader.ReadNode(entry.Handle, id) with { Depth = shown.Depth, ParentId = shown.ParentId, Capabilities = shown.Capabilities };
        }
        catch
        {
            return new ElementLookup(ElementState.Gone, shown, null, entry.Window);
        }

        // Controls that are hidden or closed often keep answering, with no size and no name.
        if (now.Bounds.IsEmpty)
            return new ElementLookup(ElementState.Gone, shown, now, entry.Window);

        return new ElementLookup(IsSameControl(shown, now) ? ElementState.Present : ElementState.Changed, shown, now, entry.Window);
    }

    /// <summary>
    /// Presses the control through UI Automation, without moving the user's mouse, and reads its state back when it has one.
    /// </summary>
    public InvokeReport InvokeDirect(int id)
    {
        var live = GetHandle(id);
        if (live is null || !TryGetElement(id, out var node) || node!.IsPassword)
            return new InvokeReport(InvokeOutcome.NotSupported);

        // A click on a file selects it. Asked to be pressed, it opens instead, and then a click would start a program.
        if (node.ControlType is "ListItem" or "DataItem" && IsFileList(live) && TryPattern(live, SelectionItemPattern.Pattern) is SelectionItemPattern file)
            return Carefully(Selected, () => { file.Select(); TryFocusDirect(id); }, () => WaitFor(() => file.Current.IsSelected));

        // In a tree of Windows itself a line that is selected is only marked. What a click does there, such as setting the tick in front of it, needs a click.
        if (node.ControlType == "TreeItem" && IsOfWindows(live))
            return new InvokeReport(InvokeOutcome.NotSupported);

        if (NeedsAClick(node, live))
            return new InvokeReport(InvokeOutcome.NotSupported);

        if (TryPattern(live, InvokePattern.Pattern) is InvokePattern inv)
            return Carefully("InvokePattern", inv.Invoke, () => null);

        if (TryPattern(live, SelectionItemPattern.Pattern) is SelectionItemPattern sel)
            return Carefully("SelectionItemPattern", sel.Select, () => WaitFor(() => sel.Current.IsSelected, SeenWithinMs));

        if (TryPattern(live, TogglePattern.Pattern) is TogglePattern tog)
        {
            ToggleState before;
            try { before = tog.Current.ToggleState; }
            catch { return new InvokeReport(InvokeOutcome.Refused, "TogglePattern", null, "The control could not be read."); }
            return Carefully("TogglePattern", tog.Toggle, () => WaitFor(() => tog.Current.ToggleState != before, SeenWithinMs));
        }

        if (TryPattern(live, ExpandCollapsePattern.Pattern) is ExpandCollapsePattern exp)
        {
            ExpandCollapseState before;
            try { before = exp.Current.ExpandCollapseState; }
            catch { return new InvokeReport(InvokeOutcome.Refused, "ExpandCollapsePattern", null, "The control could not be read."); }
            return Carefully(
                "ExpandCollapsePattern",
                () => { if (before == ExpandCollapseState.Collapsed) exp.Expand(); else exp.Collapse(); },
                () => WaitFor(() => exp.Current.ExpandCollapseState != before, SeenWithinMs));
        }

        return new InvokeReport(InvokeOutcome.NotSupported);
    }

    public const string Selected = "Selected";

    // The lists of Windows itself, in Explorer, on the desktop and where a file is chosen. Those of other programs are pressed to be used.
    private static bool IsFileList(AutomationElement item)
    {
        try { return item.Current.FrameworkId is "DirectUI" or "Win32" && item.TryGetCurrentPattern(InvokePattern.Pattern, out _); }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return false; }
    }

    /// <summary>
    /// The menus of the newer programs, File Explorer among them. A line with a further menu in it, asked to open, says that it has, and the whole menu goes away.
    /// Any other line in there does what it is for and leaves the keyboard with the menu that is gone, so that the next key is lost. And a button that opens such a menu
    /// brings its window forward as well: when that comes last, it closes the menu again. A click does all three right.
    /// </summary>
    private static bool NeedsAClick(UiElementNode node, AutomationElement item)
    {
        // What is out of sight can only be asked.
        if (node.ControlType != "MenuItem" && !(node is { ControlType: "Button", IsOffscreen: false } && node.Capabilities.HasFlag(UiaCapabilities.ExpandCollapse))) return false;
        try { return item.Current.FrameworkId == "XAML"; }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return false; }
    }

    /// <summary>Made by Windows itself, and not by the program with controls of its own.</summary>
    internal static bool IsOfWindows(AutomationElement item)
    {
        try { return item.Current.FrameworkId is "Win32" or "WinForm"; }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return false; }
    }

    /// <summary>Moves a slider to a number. Null when it cannot be moved this way.</summary>
    /// <returns>Whether it stands there now, and what to say about it.</returns>
    public (bool? Stands, string Say)? SetSlider(int id, string text)
    {
        var live = GetHandle(id);
        if (live is null || TryPattern(live, RangeValuePattern.Pattern) is not RangeValuePattern range) return null;
        try
        {
            var scale = range.Current;
            var window = new nint(live.Current.NativeWindowHandle);
            var old = OldControls.SliderOf(window);
            var (least, most) = old is { } its ? (its.From, its.To) : (scale.Minimum, scale.Maximum);
            if (most <= least) return null;
            if (scale.IsReadOnly || !live.Current.IsEnabled) return (null, "is switched off, and cannot be moved.");
            static string Number(double d) => d.ToString("0.##", System.Globalization.CultureInfo.InvariantCulture);
            if (NumberIn(text, most) is not { } wanted || wanted < least || wanted > most)
                return (null, $"goes from {Number(least)} to {Number(most)}. Give a number between them.");
            // Some programs do not say how far one step goes.
            var near = old is not null ? 0.5 : Math.Max(double.IsFinite(scale.SmallChange) ? Math.Abs(scale.SmallChange) : 0, (most - least) / 100);
            double At() => old is null ? range.Current.Value : OldControls.SliderOf(window)?.At ?? double.NaN;
            var said = Carefully("RangeValuePattern", () => { if (old is { } from) OldControls.MoveSlider(window, from, (int)Math.Round(wanted, MidpointRounding.AwayFromZero)); else range.SetValue(wanted); }, () => null);
            if (said.Outcome == InvokeOutcome.Refused) return (null, $"could not be moved. {said.Detail}");
            // A slow program can have moved it without having answered, so where it stands is read in any case.
            var at = LiveElementReader.Bounded(() => { WaitFor(() => Math.Abs(At() - wanted) <= near); return At() is var stands && double.IsNaN(stands) ? null : Number(stands); });
            return at is null ? (false, "was moved, but the program does not say where it stands.") : (Math.Abs(double.Parse(at, System.Globalization.CultureInfo.InvariantCulture) - wanted) <= near + 0.01, $"stands at {at}.");
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return null; }
    }

    /// <summary>"12,5", "12.5 %" and, where there are thousands to choose from, "1,000".</summary>
    internal static double? NumberIn(string text, double most)
    {
        var number = text.Trim().TrimEnd('%').Trim();
        number = most >= 1000 && System.Text.RegularExpressions.Regex.IsMatch(number, @"^-?\d{1,3}([ ,]\d{3})+$") ? number.Replace(",", "").Replace(" ", "") : number.Replace(',', '.');
        return double.TryParse(number, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var wanted) && double.IsFinite(wanted) ? wanted : null;
    }

    public bool TrySetValueDirect(int id, string text)
    {
        var live = GetHandle(id);
        if (live is null || !TryGetElement(id, out var node) || node!.IsPassword)
            return false;

        try
        {
            if (TryPattern(live, ValuePattern.Pattern) is ValuePattern vp && !vp.Current.IsReadOnly)
            {
                // Typed instead, the field takes what it has room for, and what is left out can be told.
                if (OldControls.RoomIn(new nint(live.Current.NativeWindowHandle)) is { } room && text.Length > room) return false;
                vp.SetValue(text);
                return true;
            }
        }
        catch
        {
            // The caller reads the field back and falls back to typing.
        }

        return false;
    }

    public bool TryFocusDirect(int id)
    {
        var live = GetHandle(id);
        if (live is null || !TryGetElement(id, out var node) || node!.IsPassword)
            return false;

        try
        {
            return LiveElementReader.GiveKeyboard(live);
        }
        catch
        {
            return false;
        }
    }

    internal static InvokeReport Carefully(string pattern, Action act, Func<bool?> readBack)
    {
        try
        {
            // A button that opens a dialog can hold the call until the dialog is closed. The press has gone through; waiting longer helps nobody.
            var call = Task.Run(act);
            if (!call.Wait(2000))
                return new InvokeReport(InvokeOutcome.Uncertain, pattern, null, "The program has not answered yet; it may be showing a dialog.");
        }
        catch (AggregateException agg) when (agg.InnerException is ElementNotEnabledException or ElementNotAvailableException)
        {
            return new InvokeReport(InvokeOutcome.Refused, pattern, null, agg.InnerException is ElementNotEnabledException ? "The control is disabled." : "The control is no longer there.");
        }
        catch (Exception ex)
        {
            return new InvokeReport(InvokeOutcome.Uncertain, pattern, null, (ex.InnerException ?? ex).Message);
        }

        try { return new InvokeReport(InvokeOutcome.Done, pattern, readBack()); }
        catch { return new InvokeReport(InvokeOutcome.Done, pattern); }
    }

    // A page that draws a lot says that a button is pressed when it has drawn, half a second later and more. Whoever has changed at once is not waited for.
    internal const int SeenWithinMs = 1200;

    internal static bool? WaitFor(Func<bool> condition, int timeoutMs = 350)
    {
        var until = Environment.TickCount64 + timeoutMs;
        while (true)
        {
            if (condition()) return true;
            if (Environment.TickCount64 >= until) return false;
            Thread.Sleep(15);
        }
    }

    private static object? TryPattern(AutomationElement element, AutomationPattern pattern)
    {
        try { return element.TryGetCurrentPattern(pattern, out var obj) ? obj : null; }
        catch { return null; }
    }

    private static bool IsSameControl(UiElementNode shown, UiElementNode now)
    {
        if (!shown.ControlType.Equals(now.ControlType, StringComparison.OrdinalIgnoreCase) || shown.IsPassword != now.IsPassword)
            return false;
        if (string.Equals(shown.Name, now.Name, StringComparison.Ordinal))
            return true;
        // A field may show its contents as its name; it is the same field as long as it has not moved.
        return HoldsText(shown.ControlType) &&
               Math.Abs(shown.Bounds.X - now.Bounds.X) <= 8 && Math.Abs(shown.Bounds.Y - now.Bounds.Y) <= 8;
    }

    // Lists reuse the same control for another row when they scroll, so the name is part of who a control is.
    private static string KeyOf(long window, UiElementNode el, string? runtimeKey) =>
        $"{window}|{runtimeKey}|{el.ControlType}|{el.AutomationId}|{(HoldsText(el.ControlType) && runtimeKey is not null ? "" : el.Name)}";

    private static bool HoldsText(string controlType) =>
        controlType is "Edit" or "Document" or "ComboBox" or "Spinner" or "Slider";

    private static IReadOnlyDictionary<int, string> RuntimeKeys(IReadOnlyList<UiElementNode> elements, IReadOnlyDictionary<int, AutomationElement>? handles)
    {
        var keys = new Dictionary<int, string>(elements.Count);
        if (handles is null) return keys;
        foreach (var el in elements)
        {
            if (!handles.TryGetValue(el.Id, out var handle)) continue;
            var key = LiveElementReader.RuntimeKey(handle);
            if (key is not null) keys[el.Id] = key;
        }
        return keys;
    }

    private void ForgetOldest()
    {
        if (_entries.Count <= MaxRemembered)
            return;
        foreach (var (id, entry) in _entries.OrderBy(e => e.Value.LastSeen).Take(_entries.Count - MaxRemembered * 3 / 4).ToArray())
        {
            _entries.Remove(id);
            _idByKey.Remove(entry.Key);
        }
    }
}
