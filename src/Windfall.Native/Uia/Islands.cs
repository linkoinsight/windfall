using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Automation;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// The parts of a window that are drawn the newer Windows way, such as all of the taskbar and of Quick Settings. Asked from the outside, such a window can say
/// that it has nothing in it. Asked by itself, the part tells everything.
/// </summary>
internal static class Islands
{
    static Islands() => StandIns.UseWindowsOwn();

    // Whoever waits for this has said how long, and a program that answers slowly is not to be asked for longer than that.
    private const int LongestMs = 900;

    public static IReadOnlyList<nint> In(nint window)
    {
        var found = new List<nint>();
        if (window == nint.Zero) return found;
        NativeMethods.EnumChildWindows(window, (child, _) =>
        {
            if (IsSite(child) && IsShown(child)) found.Add(child);
            return true;
        }, nint.Zero);
        return found;
    }

    /// <summary>
    /// Whether a part of a window is to be seen. The window that such a part is drawn through can say that it is hidden and has no size, while the toolbar and the files
    /// in it are there for everybody to see. Then it is the window it lies in that knows.
    /// </summary>
    public static bool IsShown(nint part) =>
        NativeMethods.IsWindowVisible(part) || (IsSite(part) && NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT) is var around && around != nint.Zero && NativeMethods.IsWindowVisible(around));

    /// <summary>The window that the newer parts of Windows are drawn through.</summary>
    public static bool IsSite(nint window) => ClassOf(window).Contains("InputSite", StringComparison.Ordinal);

    /// <summary>
    /// Open menus, dropdown lists and flyouts that Windows draws as top-level popup windows without a title bar.
    /// They stay separate from the main window's UIA tree in Win32 (#32768), WinUI 3 (PopupHost) and Chromium context menus.
    /// </summary>
    public static IReadOnlyList<nint> PopupsOf(nint window, int processId)
    {
        var found = new List<nint>();
        if (window == nint.Zero) return found;
        var windowThread = NativeMethods.GetWindowThreadProcessId(window, out var windowPid);
        var ownPid = (uint)Environment.ProcessId;
        var cls = new System.Text.StringBuilder(128);

        NativeMethods.EnumWindows((popup, _) =>
        {
            if (popup == window || !NativeMethods.IsWindowVisible(popup) || NativeMethods.IsIconic(popup) || !NativeMethods.IsWindowEnabled(popup))
                return true;

            // A window with a title bar is a dialog or a separate window, not a dropdown or menu.
            if ((NativeMethods.GetWindowLong(popup, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) == NativeMethods.WS_CAPTION)
                return true;

            // Shadow frames and click-through overlays cannot be pressed.
            if ((NativeMethods.GetWindowLong(popup, NativeMethods.GWL_EXSTYLE) & NativeMethods.WS_EX_TRANSPARENT) != 0)
                return true;

            var popupThread = NativeMethods.GetWindowThreadProcessId(popup, out var popupPid);
            // Never read Windfall's own capsule or overlay when inspecting another program.
            if (popupPid == ownPid && windowPid != ownPid)
                return true;

            // A menu that says it belongs to nobody can have been opened in another window of the same program, and that one can be private.
            var openedIn = WindowEnumerator.MenuOpenedIn(popup);
            if (openedIn != nint.Zero && openedIn != window) return true;

            var owner = NativeMethods.GetWindow(popup, NativeMethods.GW_OWNER);
            var rootOwner = NativeMethods.GetAncestor(popup, NativeMethods.GA_ROOTOWNER);
            // A direct owner with a title bar is its own dialog, so a popup belonging to it must not be attributed to the window behind it.
            // A direct owner without a title bar is a parent popup menu, so nested submenus still belong to the same root window.
            var ownedByWindow = owner == window ||
                (rootOwner == window && (owner == nint.Zero || (NativeMethods.GetWindowLong(owner, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) == 0));
            // If it explicitly belongs to a different window (such as an InPrivate window on the same thread), skip it.
            var ownedByOther = !ownedByWindow && ((owner != nint.Zero && owner != popup) || (rootOwner != nint.Zero && rootOwner != popup));
            if (ownedByOther)
                return true;

            if (!ownedByWindow)
            {
                var sameThread = windowThread != 0 && popupThread == windowThread;
                if (!sameThread)
                {
                    if (processId <= 0 || (int)popupPid != processId)
                        return true;
                    cls.Clear();
                    if (NativeMethods.GetClassName(popup, cls, cls.Capacity) <= 0 || !IsPopupClass(cls.ToString()))
                        return true;
                }
            }

            if (NativeMethods.DwmGetWindowAttribute(popup, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0)
                return true;

            var bounds = WindowEnumerator.GetAccurateWindowBounds(popup);
            if (bounds.Width <= 4 || bounds.Height <= 4)
                return true;

            found.Add(popup);
            return true;
        }, nint.Zero);

        return found;
    }

    /// <summary>The kinds of window that Windows shows menus in. As long as one is open, a click beside it only closes it.</summary>
    public static bool IsMenuWindow(nint popup) => ClassOf(popup) is "#32768" or "Microsoft.UI.Content.PopupWindowSiteBridge" or "Xaml_WindowedPopupClass";

    /// <summary>The popups of a window that are large enough to be a menu or a list. A mark for a key or a short hint is lower.</summary>
    public static IReadOnlyList<nint> MenusOver(nint window, int processId) => [.. PopupsOf(window, processId).Where(IsMenuSized)];

    /// <summary>
    /// Everything that the program in a window has open and that can be a menu, whichever of its windows it says it belongs to. The menu of the desktop belongs to a window
    /// nobody sees.
    /// </summary>
    public static IReadOnlyList<nint> MenusOf(nint window)
    {
        var found = new List<nint>();
        NativeMethods.GetWindowThreadProcessId(window, out var frame);
        // A Store program is shown in a frame of Windows' own, and its menus are its own.
        var shown = (uint)WindowEnumerator.GetProcessShownIn(window);
        NativeMethods.EnumWindows((popup, _) =>
        {
            NativeMethods.GetWindowThreadProcessId(popup, out var pid);
            if ((pid != frame && pid != shown) || !NativeMethods.IsWindowVisible(popup) ||
                (NativeMethods.GetWindowLong(popup, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) == NativeMethods.WS_CAPTION ||
                (NativeMethods.GetWindowLong(popup, NativeMethods.GWL_EXSTYLE) & NativeMethods.WS_EX_TRANSPARENT) != 0 ||
                (NativeMethods.DwmGetWindowAttribute(popup, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0)) return true;
            if (IsMenuSized(popup)) found.Add(popup);
            return true;
        }, nint.Zero);
        return found;
    }

    // Windows' own menus are nothing else, also with one line in them.
    private static bool IsMenuSized(nint popup) =>
        !IsNarrow(popup) && WindowEnumerator.GetAccurateWindowBounds(popup).Height >= (ClassOf(popup) == "#32768" ? 10 : 50 * ScaleOf(popup));

    /// <summary>
    /// A letter that says which key chooses a line of a menu. A menu that was opened with the keyboard has a small window of this kind for every line, and to read all of
    /// them takes longer than the menu.
    /// </summary>
    public static bool IsKeyHint(nint popup) => IsNarrow(popup) && WindowEnumerator.GetAccurateWindowBounds(popup).Height < 50 * ScaleOf(popup) && IsMenuWindow(popup);

    private static bool IsNarrow(nint popup) => WindowEnumerator.GetAccurateWindowBounds(popup).Width < 60 * ScaleOf(popup);

    private static double ScaleOf(nint window) => NativeMethods.GetDpiForWindow(window) is > 0 and var dpi ? dpi / 96.0 : 1;

    /// <summary>The desktop itself and the taskbar belong to File Explorer, and are there all the time.</summary>
    public static bool IsOfTheDesktop(nint window) => ClassOf(window) is "Progman" or "WorkerW" or "Shell_TrayWnd" or "Shell_SecondaryTrayWnd";

    /// <summary>A dialog as Windows itself makes them, also the box with a message and a few buttons.</summary>
    public static bool IsDialog(nint window) => ClassOf(window) == "#32770";

    /// <summary>A window of File Explorer, or the desktop.</summary>
    public static bool ShowsFiles(nint window) => ClassOf(window) is "CabinetWClass" or "Progman" or "WorkerW";

    private static string ClassOf(nint window)
    {
        var name = new System.Text.StringBuilder(128);
        return NativeMethods.GetClassName(window, name, name.Capacity) > 0 ? name.ToString() : "";
    }

    private static bool IsPopupClass(string className) =>
        className == "#32768" ||
        className.Contains("Popup", StringComparison.OrdinalIgnoreCase) ||
        className.Contains("DropDown", StringComparison.OrdinalIgnoreCase) ||
        className.Equals("XamlExplorerHostIslandWindow", StringComparison.Ordinal);

    /// <summary>The innermost control at a point in this very window, or null when the window does not tell.</summary>
    /// <param name="askWindow">Whether to look in the window as a whole as well, which takes longer.</param>
    public static AutomationElement? At(nint window, int x, int y, bool askWindow)
    {
        var clock = Stopwatch.StartNew();
        // A toolbar is a part of its own in many programs. Whoever presses beside it need not wait for all of its buttons to be asked where they are.
        var parts = In(window).Where(part => ReachesTo(part, x, y));
        foreach (var part in askWindow ? parts.Append(window) : parts)
            if (Read(part) is { } root && Innermost(root, x, y, clock) is { } there) return there;
        return null;
    }

    /// <summary>Whether a part lies at a place. One that is hidden or has no size to speak of lies where the window around it does, and one that nobody can place may.</summary>
    internal static bool ReachesTo(nint part, int x, int y)
    {
        foreach (var it in new[] { part, NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT) })
            if (it != nint.Zero && NativeMethods.IsWindowVisible(it) && NativeMethods.GetWindowRect(it, out var its) && its.Right - its.Left > 1 && its.Bottom - its.Top > 1)
                return x >= its.Left && x < its.Right && y >= its.Top && y < its.Bottom;
        return true;
    }

    // Asked for together: each question on its own is a trip to the other program and back.
    private static readonly CacheRequest WhereAndWhat = Together();

    private static CacheRequest Together()
    {
        var all = new CacheRequest();
        foreach (var property in new[] { AutomationElement.IsOffscreenProperty, AutomationElement.BoundingRectangleProperty, AutomationElement.ControlTypeProperty, AutomationElement.NameProperty }) all.Add(property);
        return all;
    }

    public static AutomationElement? Read(nint part)
    {
        try { return AutomationElement.FromHandle(part); }
        // It closed meanwhile, or does not let itself be asked.
        catch (Exception ex) when (ex is ElementNotAvailableException or COMException or InvalidOperationException) { return null; }
    }

    /// <summary>The innermost one that can be pressed or has a name. Something empty that lies over the rest, as many layers do, is only taken when there is nothing else.</summary>
    internal static AutomationElement? Innermost(AutomationElement around, int x, int y, Stopwatch clock, int depth = 0)
    {
        AutomationElement? empty = null;
        if (depth > 40) return null;
        try
        {
            // What comes last mostly lies on top.
            for (var child = TreeWalker.ControlViewWalker.GetLastChild(around, WhereAndWhat); child is not null; child = TreeWalker.ControlViewWalker.GetPreviousSibling(child, WhereAndWhat))
            {
                if (clock.ElapsedMilliseconds > LongestMs) break;
                var what = child.Cached;
                if (what.IsOffscreen || what.BoundingRectangle is not { IsEmpty: false } at || !at.Contains(x, y)) continue;
                var found = Innermost(child, x, y, clock, depth + 1) ?? child;
                if (Tells(found)) return found;
                empty ??= found;
            }
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or COMException or InvalidOperationException) { /* What was found by then is what there is. */ }
        return empty;
    }

    private static bool Tells(AutomationElement control) =>
        LiveElementReader.IsPressable(UiTreeInspector.NormalizeControlType(control.Cached.ControlType)) || !string.IsNullOrWhiteSpace(control.Cached.Name);
}
