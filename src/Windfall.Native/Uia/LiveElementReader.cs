using System.Diagnostics;
using System.Windows.Automation;
using System.Windows.Automation.Text;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <param name="TopWindow">The top-level window the control sits in, or zero when it could not be told.</param>
public sealed record LiveElement(UiElementNode Node, AutomationElement Handle, nint TopWindow);

/// <summary>Reads single controls as they are right now: the one with the keyboard, the one under a point, the text in a field.</summary>
public static class LiveElementReader
{
    static LiveElementReader() => StandIns.UseWindowsOwn();

    private static readonly HashSet<string> Pressable = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "SplitButton", "MenuItem", "Hyperlink", "TabItem", "ListItem", "TreeItem", "DataItem", "CheckBox", "RadioButton", "Edit", "ComboBox", "Slider", "Spinner"
    };

    /// <summary>The control that has the keyboard, or null when the system will not say.</summary>
    public static LiveElement? Focused(int timeoutMs = 1500) => Bounded(() =>
    {
        var el = AutomationElement.FocusedElement;
        return el is null ? null : new LiveElement(ReadNode(el), el, TopWindowOf(el));
    }, timeoutMs);

    // Letters are commands here, or go nowhere: in a mail program they file away the mail that is chosen.
    private static readonly HashSet<string> NotForText = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "SplitButton", "CheckBox", "RadioButton", "Hyperlink", "Menu", "MenuBar", "MenuItem", "List", "ListItem", "Tree", "TreeItem", "Tab", "TabItem", "Image", "ToolBar", "ScrollBar", "Slider", "ProgressBar", "TitleBar"
    };

    /// <summary>False where a text is surely out of place. Many programs draw their fields themselves and call them something of their own, so those are given the benefit of the doubt.</summary>
    public static bool MayTakeText(UiElementNode node) => !NotForText.Contains(node.ControlType) && !RiskPolicyEngine.IsWebPage(node);

    /// <summary>The character right before the cursor, or before what is marked. Null when there is none, or the program does not say.</summary>
    public static char? BeforeCursor(AutomationElement field) => Bounded(() =>
    {
        if (!field.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) || ((TextPattern)pattern).GetSelection() is not [var marked, ..]) return null;
        var before = marked.Clone();
        before.MoveEndpointByRange(TextPatternRangeEndpoint.End, marked, TextPatternRangeEndpoint.Start);
        return before.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, -1) == 0 ? null : before.GetText(1);
    }, 250) is [var last, ..] ? last : null;

    /// <summary>Whether some of the text in it is marked, and would be gone with the next letter.</summary>
    public static bool HasMarked(AutomationElement field) => Bounded(() =>
        field.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) && ((TextPattern)pattern).GetSelection() is [var marked, ..] && marked.GetText(1).Length > 0 ? "" : null, 250) is not null;

    private sealed record SelectionRead(IReadOnlyList<string> Names, int TotalCount);

    /// <summary>Reads up to the first 3 selected item names and total selection count from the nearest SelectionPattern ancestor.</summary>
    public static (IReadOnlyList<string> Names, int TotalCount) SelectedItems(AutomationElement? focused, int timeoutMs = 400)
    {
        if (focused is null) return (Array.Empty<string>(), 0);
        var read = Bounded(() =>
        {
            var current = focused;
            for (var i = 0; i < 5 && current is not null; i++)
            {
                if (current.TryGetCurrentPattern(SelectionPattern.Pattern, out var pat) && pat is SelectionPattern sp)
                {
                    var selected = sp.Current.GetSelection();
                    if (selected is null || selected.Length == 0)
                        return new SelectionRead(Array.Empty<string>(), 0);

                    var names = new List<string>(Math.Min(3, selected.Length));
                    foreach (var item in selected.Take(3))
                    {
                        try
                        {
                            var info = item.Current;
                            if (info.IsPassword) continue;
                            var name = (info.Name ?? string.Empty).Trim();
                            if (name.Length > 0) names.Add(name);
                        }
                        catch
                        {
                            // Skip items that disappeared or denied reading.
                        }
                    }
                    return new SelectionRead(names, selected.Length);
                }
                current = TreeWalker.ControlViewWalker.GetParent(current);
            }
            return new SelectionRead(Array.Empty<string>(), 0);
        }, timeoutMs);
        return read is null ? (Array.Empty<string>(), 0) : (read.Names, read.TotalCount);
    }

    /// <summary>The control a click at this point would press: the button itself rather than the text or picture on it.</summary>
    public static LiveElement? FromPoint(int x, int y)
    {
        var top = RootWindowAt(x, y);
        if (top == nint.Zero || StandAsideAt?.Invoke(x, y) != true) return FromPoint(top, x, y);
        // The mouse gets by it anyway, so it takes the mouse again as soon as the question is answered: somebody may be on their way to its Stop button.
        try { return FromPoint(top, x, y); }
        finally { StandBack?.Invoke(); }
    }

    // Which window it is comes first: an answer that comes too late must not have Windfall's own window stand aside for nobody.
    private static LiveElement? FromPoint(nint top, int x, int y) => Bounded(() =>
    {
        var el = StandIns.At(x, y);
        // Where the library's are not to be had, the window that lies there is looked through.
        if (StandIns.IsTheDesktop(el)) el = null;
        // Parts of Windows itself do not always answer. Then there is only a frame without a name, or the answer is about the window behind. What would be pressed is still
        // what lies in front.
        if (el is not null && top != nint.Zero && IsBehind(TopWindowOf(el), top, KindAround(el))) el = null;
        if (top != nint.Zero && (el is null || el.Current.ControlType == ControlType.Pane || el.Current.ControlType == ControlType.Window)) el = Islands.At(top, x, y, askWindow: el is null) ?? el;
        if (el is null) return null;
        // The library's stand-in for the frame of a window tells of the row with the title, and not which of the buttons in it.
        if (el.Current.ControlType == ControlType.TitleBar) el = Islands.Innermost(el, x, y, Stopwatch.StartNew()) ?? el;

        var innermost = ReadNode(el);
        var current = el;
        var node = innermost;
        // Around a window there is nothing more that a press in it would press.
        for (var i = 0; i < 5 && !Pressable.Contains(node.ControlType) && !node.IsPassword && node.ControlType != "Window"; i++)
        {
            var parent = TreeWalker.ControlViewWalker.GetParent(current, UiTreeInspector.InOneCall);
            if (parent is null) break;
            current = parent;
            node = ToldNode(current);
        }

        if (!Pressable.Contains(node.ControlType) && !node.IsPassword)
            return new LiveElement(innermost, el, top);
        return new LiveElement(node.Name.Length > 0 ? node : node with { Name = innermost.Name }, current, top);
    });

    /// <summary>The control in a window that is called just this and lies at this place, or null. The smallest, where there are several.</summary>
    public static LiveElement? CalledAt(nint top, string name, int x, int y) => top == nint.Zero ? null : Bounded(() =>
        AutomationElement.FromHandle(top).FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, name.Trim(), PropertyConditionFlags.IgnoreCase)).Cast<AutomationElement>().Take(20)
            .Where(e => !e.Current.IsOffscreen && e.Current.BoundingRectangle is { IsEmpty: false } at && at.Contains(x, y))
            .Select(e => new LiveElement(ReadNode(e), e, top)).Where(e => IsPressable(e.Node.ControlType))
            .MinBy(e => (long)e.Node.Bounds.Width * e.Node.Bounds.Height), 800);

    /// <summary>
    /// Asks a window of Windfall's own to let the mouse through to what lies under it, and says whether it did. The capsule lies over other programs and is in no picture, so
    /// whoever aims at what it covers can not know that it is there.
    /// </summary>
    public static Func<nint, bool>? StandAside { get; set; }

    /// <summary>The same for the shadow around the capsule. It lets the mouse by, but when Windows is asked what lies there it tells of the capsule.</summary>
    public static Func<int, int, bool>? StandAsideAt { get; set; }

    public static Action? StandBack { get; set; }

    /// <summary>
    /// Gives a control the keyboard. Of the field in a list box Windows' own stand-in says that it can not have it, also while it does, and refuses. The Run box is one of those.
    /// </summary>
    /// <returns>False when the control refused and does not have it either.</returns>
    internal static bool GiveKeyboard(AutomationElement control)
    {
        try { control.SetFocus(); return true; }
        catch (InvalidOperationException) { return HasKeyboard(control); }
    }

    internal static bool HasKeyboard(AutomationElement control)
    {
        if (control.Current.HasKeyboardFocus) return true;
        // Only a field in a window of its own. Many programs have one window for all that is in them, and then this says nothing about which part of it has the keyboard.
        if (control.Current.ControlType != ControlType.Edit || !control.Current.IsEnabled) return false;
        var window = new nint(control.Current.NativeWindowHandle);
        var typing = new NativeMethods.GUITHREADINFO { cbSize = System.Runtime.InteropServices.Marshal.SizeOf<NativeMethods.GUITHREADINFO>() };
        // 0 is whoever is in front.
        return window != nint.Zero && NativeMethods.GetGUIThreadInfo(0, ref typing) && typing.hwndFocus == window;
    }

    /// <summary>True when the program in this window has a menu open that reaches into this place. Windfall's own windows are nobody's menu.</summary>
    public static bool HasMenuOver(nint window, ScreenRect place) => window != nint.Zero &&
        NativeMethods.GetWindowThreadProcessId(window, out var owner) != 0 && owner != Environment.ProcessId && Islands.MenusOf(window).Any(menu => menu != window && !Islands.IsOfTheDesktop(menu) && WindowEnumerator.GetAccurateWindowBounds(menu).Intersects(place));

    public static nint RootWindowAt(int x, int y)
    {
        var top = At();
        return top != nint.Zero && StandAside?.Invoke(top) == true ? At() : top;

        nint At()
        {
            var hWnd = NativeMethods.WindowFromPoint(new NativeMethods.POINT { X = x, Y = y });
            return hWnd == nint.Zero ? nint.Zero : WindowEnumerator.Behind(NativeMethods.GetAncestor(hWnd, NativeMethods.GA_ROOT));
        }
    }

    /// <summary>The address bar of Edge, Chrome and the browsers built like them, and not a field on the page or in a question.</summary>
    internal static bool IsAddressBar(LiveElement? element, nint browser) => element is { Node: { ControlType: "Edit", IsPassword: false } } && element.TopWindow == browser && Bounded(() =>
    {
        // A page names its own parts as it likes, so the name alone is not enough.
        if (!element.Handle.Current.ClassName.StartsWith("Omnibox", StringComparison.Ordinal)) return null;
        for (var around = element.Handle; around is not null; around = TreeWalker.ControlViewWalker.GetParent(around))
            if (around.Current.ControlType == ControlType.Document) return null;
        return "address bar";
    }) is not null;

    internal static bool IsPressable(string controlType) => Pressable.Contains(controlType);

    /// <summary>The kind of control, where the words and the picture on an item in a menu or a list count as the item.</summary>
    private static string KindAround(AutomationElement told)
    {
        var kind = UiTreeInspector.NormalizeControlType(told.Current.ControlType);
        if (kind is not ("Text" or "Image")) return kind;
        var around = told;
        for (var i = 0; i < 3 && (around = TreeWalker.ControlViewWalker.GetParent(around)) is not null; i++)
            if (UiTreeInspector.NormalizeControlType(around.Current.ControlType) is "MenuItem" or "ListItem" or "TreeItem" or "DataItem") return "ListItem";
        return kind;
    }

    /// <summary>
    /// True when what was told about is not in the window in front. A list or a menu that has come down has a window of its own, and what is in it can still be told about by the
    /// window it came from. A button can not: then it lies behind a dialog.
    /// </summary>
    internal static bool IsBehind(nint told, nint front, string controlType)
    {
        if (told == nint.Zero || told == front) return false;
        if (controlType is not ("ListItem" or "MenuItem" or "TreeItem" or "DataItem" or "List" or "Menu" or "Tree" or "ComboBox")) return true;
        // Nothing that comes down from a window has a title row. A dialog has.
        if ((NativeMethods.GetWindowLong(front, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) == NativeMethods.WS_CAPTION) return true;
        if (NativeMethods.GetAncestor(front, NativeMethods.GA_ROOTOWNER) == told) return false;
        // Not every such list says whose it is, but it always belongs to the same thread.
        return NativeMethods.GetWindowThreadProcessId(told, out _) != NativeMethods.GetWindowThreadProcessId(front, out _);
    }

    public static UiElementNode ReadNode(AutomationElement element, int id = 0) => ToldNode(element.GetUpdatedCache(UiTreeInspector.InOneCall), id);

    /// <summary>The same, for a control that came with <see cref="UiTreeInspector.InOneCall"/>, without asking again.</summary>
    private static UiElementNode ToldNode(AutomationElement told, int id = 0)
    {
        var c = told.Cached;
        return new UiElementNode(
            Id: id,
            ControlType: UiTreeInspector.KindOf(told),
            Name: (c.Name ?? string.Empty).Trim(),
            AutomationId: string.IsNullOrWhiteSpace(c.AutomationId) ? null : c.AutomationId.Trim(),
            Value: null,
            Bounds: UiTreeInspector.ToScreenRect(c.BoundingRectangle),
            IsEnabled: c.IsEnabled,
            IsKeyboardFocusable: c.IsKeyboardFocusable,
            IsPassword: c.IsPassword,
            IsOffscreen: c.IsOffscreen,
            Depth: 0,
            ParentId: null,
            // An item that only opens the menu next to it does nothing more, whatever it is called ("Send to").
            Capabilities: c.ControlType == ControlType.MenuItem && OpensMenu(told) ? UiaCapabilities.ExpandCollapse
                : (c.ControlType == ControlType.Button || c.ControlType == ControlType.CheckBox) && told.GetCachedPropertyValue(AutomationElement.IsTogglePatternAvailableProperty) is true ? UiaCapabilities.Toggle
                : UiaCapabilities.None,
            State: UiTreeInspector.StateOf(told));
    }

    internal static bool IsPicked(AutomationElement element) => Bounded(() =>
        element.TryGetCurrentPattern(SelectionItemPattern.Pattern, out var pattern) && ((SelectionItemPattern)pattern).Current.IsSelected ? "selected" : null, 400) is not null;

    /// <summary>Whether it is ticked, or null when it does not say.</summary>
    internal static string? TickOf(AutomationElement element) => Bounded(() =>
        element.TryGetCurrentPattern(TogglePattern.Pattern, out var pattern) ? UiTreeInspector.TickWord(((TogglePattern)pattern).Current.ToggleState) : null, 400);

    private static bool OpensMenu(AutomationElement item) =>
        item.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out var pattern) && ((ExpandCollapsePattern)pattern).Current.ExpandCollapseState != ExpandCollapseState.LeafNode;

    public static string? RuntimeKey(AutomationElement element)
    {
        try
        {
            var id = element.GetRuntimeId();
            return id is { Length: > 0 } ? string.Join('.', id) : null;
        }
        catch
        {
            return null;
        }
    }

    /// <summary>The same, for a control that came with <see cref="UiTreeInspector.InOneCall"/>, without asking again.</summary>
    internal static string? ToldKey(AutomationElement told) =>
        told.GetCachedPropertyValue(AutomationElement.RuntimeIdProperty) is int[] { Length: > 0 } id ? string.Join('.', id) : RuntimeKey(told);

    /// <summary>The text in a field, or null when the control does not show its text to other programs. Never read from a password field.</summary>
    /// <param name="max">At most this many characters; a longer text comes back cut, with <paramref name="cut"/> set.</param>
    public static string? ReadText(AutomationElement element, int max, out bool cut)
    {
        cut = false;
        try
        {
            if (element.Current.IsPassword) return null;

            string? text = null;
            if (element.TryGetCurrentPattern(ValuePattern.Pattern, out var v) && v is ValuePattern vp)
                text = vp.Current.Value;
            if (string.IsNullOrEmpty(text) && element.TryGetCurrentPattern(TextPattern.Pattern, out var t) && t is TextPattern tp)
                text = tp.DocumentRange.GetText(max + 1);
            if (text is null) return null;
            cut = text.Length > max;
            return cut ? text[..max] : text;
        }
        catch
        {
            return null;
        }
    }

    /// <summary>
    /// Fields of Windows that hold a text set from outside without telling their program: the ones that go with a list to choose from, and the ones with several lines.
    /// The program then goes on as if nothing had been written, and a button that waits for a text stays switched off.
    /// </summary>
    public static bool IsSetInSilence(AutomationElement element)
    {
        try
        {
            var field = new nint(element.Current.NativeWindowHandle);
            if (field == nint.Zero) return false;
            static bool Is(nint window, string kind)
            {
                var name = new System.Text.StringBuilder(128);
                return window != nint.Zero && NativeMethods.GetClassName(window, name, name.Capacity) > 0 && name.ToString().Contains(kind, StringComparison.OrdinalIgnoreCase);
            }
            if (Is(field, "ComboBoxEx")) field = NativeMethods.FindWindowEx(field, nint.Zero, "ComboBox", null);
            if (Is(field, "ComboBox")) return NativeMethods.FindWindowEx(field, nint.Zero, "Edit", null) != nint.Zero;
            return Is(field, "Edit") && !Is(field, "RichEdit") &&
                ((NativeMethods.GetWindowLong(field, NativeMethods.GWL_STYLE) & NativeMethods.ES_MULTILINE) != 0 || Is(NativeMethods.GetAncestor(field, NativeMethods.GA_PARENT), "ComboBox"));
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return false; }
    }

    /// <summary>
    /// A web page's own editor (a div one can write in) rather than a plain input box. Setting the value of such an editor shows the text
    /// without telling the page, so the page would send or save the old contents.
    /// </summary>
    public static bool IsWebRichEditor(AutomationElement element)
    {
        try
        {
            if (!string.Equals(element.Current.FrameworkId, "Chrome", StringComparison.OrdinalIgnoreCase))
                return false;
            var cls = element.Current.ClassName ?? string.Empty;
            string[] known = ["ProseMirror", "ql-editor", "DraftEditor", "ck-content", "ck-editor", "lexical", "cm-content", "tiptap", "mce-content"];
            return known.Any(k => cls.Contains(k, StringComparison.OrdinalIgnoreCase)) ||
                   TreeWalker.RawViewWalker.GetFirstChild(element) is not null;
        }
        catch
        {
            return false;
        }
    }

    /// <summary>The words around a button, so that "OK" can be read together with the question it answers.</summary>
    /// <param name="inTime">False when the program was too slow to answer, so that nothing is known about the question.</param>
    /// <param name="otherwise">Another way to know it, for a program that is slow. When there is none either, it gets a few seconds more: they cost less than asking the user, whose silence is a no.</param>
    public static string? NearbyText(AutomationElement element, out bool inTime, Func<string?>? otherwise = null)
    {
        var read = Task.Run(() =>
        {
            try { return ReadNearby(element); }
            catch { return null; }
        });
        inTime = read.Wait(1500);
        if (!inTime && otherwise is not null)
        {
            if (otherwise() is { } known) { inTime = true; return known; }
            inTime = read.Wait(4000);
        }
        return inTime ? read.Result : null;
    }

    private static string? ReadNearby(AutomationElement element)
    {
        var current = element;
        string? found = null;
        var width = 0.0;
        // Sizes are in the pixels of the screen the dialog is actually on (e.g. 150% on one monitor, 100% on another).
        var topWindow = TopWindowOf(element);
        var dpi = topWindow != nint.Zero ? NativeMethods.GetDpiForWindow(topWindow) : 0;
        if (dpi == 0) dpi = NativeMethods.GetDpiForSystem();
        var maxDialogWidth = DialogWidthLimit(dpi);
        for (var i = 0; i < 8; i++)
        {
            var parent = TreeWalker.ControlViewWalker.GetParent(current);
            if (parent is null || parent == AutomationElement.RootElement) return found;
            current = parent;

            var type = current.Current.ControlType;
            var isDialog = type == ControlType.Window;
            var bounds = current.Current.BoundingRectangle;
            // "Don't ask again" stands in the same row as the button, and the question itself above them. What is much wider than that
            // row, and wider than dialogs are, is the page behind it.
            if (found is not null && !isDialog && (type == ControlType.Document || bounds.IsEmpty || bounds.Width > Math.Max(width * 1.35 + 40, maxDialogWidth))) return found;

            var (text, length) = WordsIn(current);
            if (length >= 12 || isDialog)
            {
                found = isDialog ? $"{current.Current.Name}. {text}" : text;
                if (isDialog || length > 900 || bounds.IsEmpty) return found;
                if (width == 0) width = bounds.Width;
            }
        }
        return found;
    }

    /// <summary>All that is written in the window, also further down. Null when it takes too long to say, or is more than anybody reads.</summary>
    public static string? AllWordsIn(nint window) => Bounded(() =>
    {
        // Asked for before only the names are: with nothing but those it could not be searched.
        var top = AutomationElement.FromHandle(window);
        var names = new CacheRequest { AutomationElementMode = AutomationElementMode.None };
        names.Add(AutomationElement.NameProperty);
        using var _ = names.Activate();
        var all = new System.Text.StringBuilder();
        foreach (AutomationElement text in top.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text)))
        {
            all.Append(text.Cached.Name).Append(". ");
            if (all.Length > 200_000) return null;
        }
        return all.ToString();
    }, 1500, out var _);

    internal static double DialogWidthLimit(uint dpi) => WidestDialog * Math.Max(1.0, (dpi == 0 ? 96u : dpi) / 96.0);

    private const double WidestDialog = 760;

    /// <summary>What is written there, without the words on the buttons themselves.</summary>
    private static (string Text, int Length) WordsIn(AutomationElement place)
    {
        var words = new List<string>();
        var length = 0;
        var button = string.Empty;
        foreach (AutomationElement el in place.FindAll(TreeScope.Descendants, TextsAndButtons))
        {
            var name = el.Current.Name?.Trim() ?? string.Empty;
            if (el.Current.ControlType != ControlType.Text) { button = name; continue; }
            if (name.Length == 0 || (button.Length > 0 && button.Contains(name, StringComparison.Ordinal))) continue;
            button = string.Empty;
            words.Add(name);
            length += name.Length;
            if (length > 900) break;
        }
        return (string.Join(". ", words), length);
    }

    private static readonly OrCondition TextsAndButtons = new(
        new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text),
        new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button));

    /// <summary>
    /// The button or field a click at the middle of this control would press instead of it, such as one on a banner lying on top. Null when the way is free.
    /// </summary>
    public static LiveElement? InTheWayOf(AutomationElement wanted, int x, int y)
    {
        if (FromPoint(x, y) is not { } hit || !Pressable.Contains(hit.Node.ControlType)) return null;
        // Without an identity on both sides there is nothing to compare.
        if (RuntimeKey(wanted) is null || RuntimeKey(hit.Handle) is null) return null;
        return IsSameOrInside(hit.Handle, wanted) || IsSameOrInside(wanted, hit.Handle) ? null : hit;
    }

    /// <summary>
    /// What is seen at this place instead of the control, such as the question a site laid over its page: the outermost part with a name that the control is not in itself.
    /// Null when it is the control that is seen there, or when what lies over it has no name.
    /// </summary>
    public static string? SeenInsteadOf(AutomationElement wanted, int x, int y) => Bounded(() =>
    {
        // Of another window that lies over it nothing is told here: it can be one that is kept private.
        if (FromPoint(x, y) is not { } hit || RuntimeKey(wanted) is not { } own || hit.TopWindow == nint.Zero || hit.TopWindow != TopWindowOf(wanted) || TopWindowOf(hit.Handle) != hit.TopWindow) return null;
        var around = new HashSet<string>(StringComparer.Ordinal) { own };
        AutomationElement? current = wanted;
        for (var i = 0; i < 60 && (current = TreeWalker.RawViewWalker.GetParent(current)) is not null; i++)
            if (RuntimeKey(current) is { } key) around.Add(key);

        string? name = null;
        current = hit.Handle;
        for (var i = 0; i < 60 && current is not null; i++)
        {
            // Without an identity there is nothing to compare, and a way up that never meets the control's own says nothing about which of them lies over the other.
            if (RuntimeKey(current) is not { } key) return null;
            if (key == own) return null;
            if (around.Contains(key)) return name;
            if (current.Current.Name?.Trim() is { Length: > 0 } called) name = called;
            current = TreeWalker.RawViewWalker.GetParent(current);
        }
        return null;
    });

    /// <summary>True when it is this control, or something in it, that is to be seen at that place.</summary>
    public static bool IsAt(AutomationElement wanted, int x, int y) => FromPoint(x, y) is { } hit && IsSameOrInside(hit.Handle, wanted);

    /// <summary>True when <paramref name="inner"/> is the control itself or something inside it.</summary>
    public static bool IsSameOrInside(AutomationElement inner, AutomationElement outer)
    {
        try
        {
            var wanted = RuntimeKey(outer);
            if (wanted is null) return false;
            var current = inner;
            for (var i = 0; i < 12 && current is not null; i++)
            {
                if (RuntimeKey(current) == wanted) return true;
                current = TreeWalker.RawViewWalker.GetParent(current);
            }
        }
        catch
        {
            // The control went away while it was being compared.
        }
        return false;
    }

    private static readonly CacheRequest WhichWindow = OnlyTheWindow();

    private static CacheRequest OnlyTheWindow()
    {
        var one = new CacheRequest();
        one.Add(AutomationElement.NativeWindowHandleProperty);
        return one;
    }

    public static nint TopWindowOf(AutomationElement element)
    {
        try
        {
            var current = element.GetUpdatedCache(WhichWindow);
            for (var i = 0; i < 40 && current is not null; i++)
            {
                var hWnd = current.Cached.NativeWindowHandle;
                if (hWnd != 0) return NativeMethods.GetAncestor(new nint(hWnd), NativeMethods.GA_ROOT);
                current = TreeWalker.RawViewWalker.GetParent(current, WhichWindow);
            }
        }
        catch
        {
            // Reported as unknown.
        }
        return nint.Zero;
    }

    // A program that has hung answers no questions. Waiting for it must not freeze Windfall as well.
    internal static T? Bounded<T>(Func<T?> read, int timeoutMs = 1500) where T : class => Bounded(read, timeoutMs, out _);

    private static T? Bounded<T>(Func<T?> read, int timeoutMs, out bool inTime) where T : class
    {
        var task = Task.Run(() =>
        {
            try { return read(); }
            catch { return null; }
        });
        inTime = task.Wait(timeoutMs);
        return inTime ? task.Result : null;
    }
}
