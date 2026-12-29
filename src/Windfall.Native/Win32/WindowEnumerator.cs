using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Native.Win32;

public static class WindowEnumerator
{
    public static ScreenRect GetVirtualScreenBounds()
    {
        var x = NativeMethods.GetSystemMetrics(NativeMethods.SM_XVIRTUALSCREEN);
        var y = NativeMethods.GetSystemMetrics(NativeMethods.SM_YVIRTUALSCREEN);
        var w = NativeMethods.GetSystemMetrics(NativeMethods.SM_CXVIRTUALSCREEN);
        var h = NativeMethods.GetSystemMetrics(NativeMethods.SM_CYVIRTUALSCREEN);
        return new ScreenRect(x, y, w, h);
    }

    public static IReadOnlyList<WindowInfo> ListVisibleWindows(WindfallConfig config, bool includeOwnProcess = false)
    {
        var list = new List<WindowInfo>();
        var fg = NativeMethods.GetForegroundWindow();
        var currentPid = Environment.ProcessId;

        NativeMethods.EnumWindows((hWnd, _) =>
        {
            if (!NativeMethods.IsWindowVisible(hWnd))
                return true;

            // Skip cloaked UWP/virtual-desktop background windows.
            if (NativeMethods.DwmGetWindowAttribute(hWnd, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0)
                return true;

            // A program that is stuck is told about once, as itself.
            if (Behind(hWnd) != hWnd)
                return true;

            // The newer menus of Windows have a title that nobody sees. They are a part of the window they are open over.
            var title = GetWindowTitle(hWnd);
            if (string.IsNullOrWhiteSpace(title) || IsDesktop(hWnd) || Uia.Islands.IsMenuWindow(hWnd))
                return true;

            var bounds = GetAccurateWindowBounds(hWnd);
            if (bounds.Width < 40 || bounds.Height < 20)
                return true;

            NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
            if (!includeOwnProcess && pid == currentPid)
                return true; // Skip Windfall's own windows.

            var procName = GetProcessName((int)pid);
            var elevated = IsProcessElevated(pid);
            var excluded = IsPrivate(hWnd, procName, title, config);

            list.Add(new WindowInfo(
                Handle: hWnd.ToInt64(),
                Title: title,
                ProcessName: procName,
                ProcessId: (int)pid,
                Bounds: bounds,
                IsForeground: hWnd == fg,
                IsMinimized: NativeMethods.IsIconic(hWnd),
                IsElevated: elevated,
                IsPrivacyExcluded: excluded) { IsNotAnswering = IsStuck(hWnd), IsDialog = Uia.Islands.IsDialog(hWnd) }.ToDiscreet());

            return true;
        }, nint.Zero);

        return list;
    }

    /// <summary>The window that is meant when a program is named. A bubble in it ("Translate this page?") is a window of its own to Windows, in front of the one it belongs to.</summary>
    public static WindowInfo? OfProgram(IReadOnlyList<WindowInfo> windows, Func<WindowInfo, bool> isIt) =>
        OfProgram(windows, isIt, window => NativeMethods.GetWindow(new nint(window), NativeMethods.GW_OWNER).ToInt64(), window => NativeMethods.IsWindowEnabled(new nint(window)));

    internal static WindowInfo? OfProgram(IReadOnlyList<WindowInfo> windows, Func<WindowInfo, bool> isIt, Func<long, long> ownerOf, Func<long, bool> isEnabled)
    {
        var found = windows.FirstOrDefault(isIt);
        // With a question open the window behind it is switched off, and then the question is what can be used.
        for (var step = 0; step < 8 && found is not null && windows.FirstOrDefault(w => w.Handle == ownerOf(found.Handle)) is { } owner && isIt(owner) && isEnabled(owner.Handle); step++) found = owner;
        return found;
    }

    public static WindowInfo? GetWindowInfo(nint hWnd, WindfallConfig config)
    {
        if (hWnd == nint.Zero || !NativeMethods.IsWindowVisible(hWnd))
            return null;

        hWnd = Behind(hWnd);
        var title = GetWindowTitle(hWnd);
        var bounds = GetAccurateWindowBounds(hWnd);
        NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
        var procName = GetProcessName((int)pid);
        var elevated = IsProcessElevated(pid);
        var excluded = IsPrivate(hWnd, procName, title, config);

        return new WindowInfo(
            Handle: hWnd.ToInt64(),
            Title: title,
            ProcessName: procName,
            ProcessId: (int)pid,
            Bounds: bounds,
            IsForeground: hWnd == NativeMethods.GetForegroundWindow(),
            IsMinimized: NativeMethods.IsIconic(hWnd),
            IsElevated: elevated,
            IsPrivacyExcluded: excluded) { IsNotAnswering = IsStuck(hWnd), IsDialog = Uia.Islands.IsDialog(hWnd) }.ToDiscreet();
    }

    /// <summary>
    /// When a program has been stuck for five seconds, Windows shows a picture of it in a window of its own, in front of the real one. That one belongs to Windows itself, which
    /// makes it look like an administrator's, and what is pressed or typed there is lost.
    /// </summary>
    /// <returns>The window of the program itself. The same window when it is no such picture, or when Windows does not say whose it is.</returns>
    public static nint Behind(nint hWnd) => IsPictureOfAnother(hWnd) && Ask(NativeMethods.HungWindowFromGhostWindow, hWnd) is var real && real != nint.Zero ? real : hWnd;

    /// <summary>The program does not answer, or Windows still shows its picture.</summary>
    public static bool IsStuck(nint hWnd) => hWnd != nint.Zero && (NativeMethods.IsHungAppWindow(hWnd) || Ask(NativeMethods.GhostWindowFromHungWindow, hWnd) != nint.Zero);

    /// <summary>Also in the first seconds, before Windows has seen it.</summary>
    public static bool IsStuckOrSilent(nint hWnd) => IsStuck(hWnd) || !Answers(hWnd, 200);

    /// <summary>Asks the program for a sign of life. Windows itself takes five seconds to see that one is stuck, and what is read from it in that time is wrong.</summary>
    /// <returns>False only when it was asked and did not answer in time: a window that may not be asked is no reason to wait.</returns>
    private static bool Answers(nint hWnd, uint withinMs)
    {
        if (hWnd == nint.Zero || NativeMethods.SendMessageTimeout(hWnd, NativeMethods.WM_NULL, nint.Zero, nint.Zero, NativeMethods.SMTO_ABORTIFHUNG, withinMs, out _) != nint.Zero) return true;
        return Marshal.GetLastWin32Error() != NativeMethods.ERROR_TIMEOUT;
    }

    private static bool IsPictureOfAnother(nint hWnd)
    {
        var name = new StringBuilder(16);
        return hWnd != nint.Zero && NativeMethods.GetClassName(hWnd, name, name.Capacity) > 0 && name.ToString() == "Ghost";
    }

    private static nint Ask(Func<nint, nint> windows, nint hWnd)
    {
        try { return windows(hWnd); }
        catch (EntryPointNotFoundException) { return nint.Zero; }
    }

    /// <summary>The windows that lie over a window, menus and messages among them.</summary>
    public static IReadOnlyList<(long Window, ScreenRect At)> ListOver(nint window)
    {
        var over = new List<(long, ScreenRect)>();
        var place = GetAccurateWindowBounds(window);
        // Windows names them from the top down.
        NativeMethods.EnumWindows((hWnd, _) =>
        {
            if (hWnd == window || Behind(hWnd) == window) return false;
            if (NativeMethods.IsWindowVisible(hWnd) && !NativeMethods.IsIconic(hWnd) &&
                !(NativeMethods.DwmGetWindowAttribute(hWnd, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0) &&
                GetAccurateWindowBounds(hWnd) is { IsEmpty: false } at && at.Intersects(place)) over.Add((hWnd.ToInt64(), at));
            return true;
        }, nint.Zero);
        return over;
    }

    /// <summary>Where a window is covered by something that can be seen and pressed. Windfall's own is in no picture, and clicks go through shadows.</summary>
    public static IReadOnlyList<ScreenRect> ListCovered(nint window) =>
        [.. ListOver(window).Where(o => !IsSeenThrough(new nint(o.Window))).Select(o => o.At)];

    private static bool IsSeenThrough(nint hWnd)
    {
        NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
        return pid == Environment.ProcessId || (NativeMethods.GetWindowLong(hWnd, NativeMethods.GWL_EXSTYLE) & NativeMethods.WS_EX_TRANSPARENT) != 0;
    }

    /// <summary>Where on the screen there is something private, also in windows without a title and in the menus and messages that belong to a private window.</summary>
    public static IReadOnlyList<ScreenRect> ListPrivatePlaces(WindfallConfig config)
    {
        var places = new List<ScreenRect>();
        NativeMethods.EnumWindows((hWnd, _) =>
        {
            if (!NativeMethods.IsWindowVisible(hWnd) || NativeMethods.IsIconic(hWnd)) return true;
            if (NativeMethods.DwmGetWindowAttribute(hWnd, NativeMethods.DWMWA_CLOAKED, out int cloaked, sizeof(int)) == 0 && cloaked != 0) return true;
            // A picture of a private window that is stuck shows as much as the window did.
            var its = Behind(hWnd);
            NativeMethods.GetWindowThreadProcessId(its, out var pid);
            if (pid == Environment.ProcessId || !IsPrivate(its, GetProcessName((int)pid), GetWindowTitle(its), config)) return true;
            if (GetAccurateWindowBounds(hWnd) is { IsEmpty: false } place) places.Add(place);
            return true;
        }, nint.Zero);
        return places;
    }

    /// <summary>A dialog is as private as the window it belongs to, whatever it is called itself.</summary>
    private static bool IsPrivate(nint hWnd, string program, string title, WindfallConfig config)
    {
        if (ConfigLoader.IsWindowPrivacyExcluded(program, title, config)) return true;
        // A picture of a program that nobody can say which it is.
        if (program.Equals("dwm", StringComparison.OrdinalIgnoreCase) && IsPictureOfAnother(hWnd)) return true;
        // The window a menu was opened in can be a dialog of the private one.
        return IsOwnedByPrivate(hWnd) || (MenuOpenedIn(hWnd) is var opened && opened != nint.Zero && (Belongs(opened) || IsOwnedByPrivate(opened)));

        bool IsOwnedByPrivate(nint window)
        {
            // GetAncestor knows whom a menu belongs to, but passes over the owner of a window with an ordinary frame, so those are walked step by step.
            if (Belongs(NativeMethods.GetAncestor(window, NativeMethods.GA_ROOTOWNER))) return true;
            for (var step = 0; step < 8 && (window = NativeMethods.GetWindow(window, NativeMethods.GW_OWNER)) != nint.Zero; step++)
                if (Belongs(window)) return true;
            return false;
        }

        bool Belongs(nint to)
        {
            if (to == nint.Zero || to == hWnd) return false;
            NativeMethods.GetWindowThreadProcessId(to, out var pid);
            return ConfigLoader.IsWindowPrivacyExcluded(GetProcessName((int)pid), GetWindowTitle(to), config);
        }
    }

    /// <summary>
    /// The window that a menu of the older kind was opened in. Such a menu says that it belongs to nobody, and only the thread it runs on knows. Zero for everything else.
    /// </summary>
    internal static nint MenuOpenedIn(nint menu)
    {
        var name = new StringBuilder(16);
        if (NativeMethods.GetClassName(menu, name, name.Capacity) <= 0 || name.ToString() != "#32768" || NativeMethods.GetWindow(menu, NativeMethods.GW_OWNER) != nint.Zero) return nint.Zero;
        var info = new NativeMethods.GUITHREADINFO { cbSize = System.Runtime.InteropServices.Marshal.SizeOf<NativeMethods.GUITHREADINFO>() };
        if (!NativeMethods.GetGUIThreadInfo(NativeMethods.GetWindowThreadProcessId(menu, out _), ref info)) return nint.Zero;
        // Many programs have a window that nobody sees take what is chosen. Then it is the one that was in use when the menu came.
        return Seen(info.hwndMenuOwner) is var opened && opened != nint.Zero ? opened : Seen(info.hwndActive);

        static nint Seen(nint window) =>
            window != nint.Zero && NativeMethods.GetAncestor(window, NativeMethods.GA_ROOT) is var root && root != nint.Zero && NativeMethods.IsWindowVisible(root) ? root : nint.Zero;
    }

    public static WindowInfo? GetForegroundWindowInfo(WindfallConfig config)
    {
        var fg = NativeMethods.GetForegroundWindow();
        return fg == nint.Zero ? null : GetWindowInfo(fg, config);
    }

    /// <summary>
    /// Windows lets the program that sent the last input bring a window to the front, and the programs it starts as well. Before Windfall has pressed anything it has no such
    /// right, and a page it opens ends up behind what is in front. This is an input that moves nothing and presses nothing.
    /// </summary>
    public static void EarnTheFront() =>
        NativeMethods.SendInput(1, [new NativeMethods.INPUT { Type = NativeMethods.INPUT_MOUSE }], System.Runtime.InteropServices.Marshal.SizeOf<NativeMethods.INPUT>());

    /// <summary>
    /// The Start menu, the search and what else Windows itself lays over everything until something else is chosen. As long as one is open, no program gets a window to the front.
    /// It is asked to go away, which is what a press beside it does.
    /// </summary>
    /// <returns>True when one was in front, so that what was known about the window in front no longer holds.</returns>
    public static bool PutAwayPanel(Func<bool>? isStopped = null)
    {
        var panel = NativeMethods.GetForegroundWindow();
        if (!IsPanel(panel) || !NativeMethods.PostMessage(panel, NativeMethods.WM_CLOSE, nint.Zero, nint.Zero)) return false;
        // For a moment nothing is in front. On an empty desktop it can stay that way.
        long? gone = null;
        for (var clock = Stopwatch.StartNew(); clock.ElapsedMilliseconds < 800 && isStopped?.Invoke() is not true; Thread.Sleep(10))
        {
            var now = NativeMethods.GetForegroundWindow();
            if (now != panel) gone ??= clock.ElapsedMilliseconds;
            if (now != panel && (now != nint.Zero || clock.ElapsedMilliseconds - gone > 150)) break;
        }
        return true;
    }

    internal static bool IsPanel(nint hWnd)
    {
        var name = new StringBuilder(64);
        if (hWnd == nint.Zero || NativeMethods.GetClassName(hWnd, name, name.Capacity) <= 0) return false;
        NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
        return IsPanel(name.ToString(), GetProcessName((int)pid));
    }

    /// <summary>Only what is known to come and go. Windows shows questions, sign-ins and the lock screen in windows of the same kind, and those are not Windfall's to close.</summary>
    internal static bool IsPanel(string windowClass, string process) =>
        windowClass == "Windows.UI.Core.CoreWindow" && process.ToLowerInvariant() is "startmenuexperiencehost" or "searchhost" or "searchapp" or "searchui" or "shellexperiencehost" or "shellhost";

    /// <summary>The question a program has open, which keeps the window behind it switched off until it has been answered. Zero when there is none.</summary>
    public static nint QuestionOver(nint hWnd)
    {
        if (hWnd == nint.Zero || NativeMethods.IsWindowEnabled(hWnd)) return nint.Zero;
        var question = NativeMethods.GetWindow(hWnd, NativeMethods.GW_ENABLEDPOPUP);
        return question != hWnd && question != nint.Zero && NativeMethods.IsWindowVisible(question) ? question : nint.Zero;
    }

    /// <summary>The desktop itself. It is a window of Explorer's, but nobody who asks for Explorer means that.</summary>
    public static bool IsDesktop(nint hWnd)
    {
        var name = new StringBuilder(32);
        return NativeMethods.GetClassName(hWnd, name, name.Capacity) > 0 && name.ToString() is "Progman" or "WorkerW";
    }

    /// <summary>The window in front that somebody works in, or none when that is Windfall's own or the taskbar.</summary>
    public static nint InFront()
    {
        var there = NativeMethods.GetForegroundWindow();
        NativeMethods.GetWindowThreadProcessId(there, out var its);
        var name = new StringBuilder(48);
        return its == Environment.ProcessId || (NativeMethods.GetClassName(there, name, name.Capacity) > 0 &&
            name.ToString() is "Shell_TrayWnd" or "Shell_SecondaryTrayWnd" or "NotifyIconOverflowWindow" or "TopLevelWindowForOverflowXamlIsland") ? nint.Zero : there;
    }

    /// <summary>The uppermost of the windows that are open, whichever has the keyboard. Windfall's own are not counted.</summary>
    public static nint Topmost() => new(ListVisibleWindows(new WindfallConfig()).FirstOrDefault(w => !w.IsMinimized)?.Handle ?? 0);

    /// <summary>
    /// Asks the taskbar to put all windows away, as Win+M does. It is the one program that everything gives way to, also what runs with more rights than Windfall.
    /// Win+D's message (407) goes both ways and now and then brings the windows back, and Shell.Application's does nothing once somebody has clicked in the window
    /// that is in the way. The number is not in Microsoft's documentation, but in every Windows since 95: whoever asks looks at whether it helped.
    /// </summary>
    /// <returns>Whether it was asked: another program than Explorer that stands in for the taskbar is not, as the number can mean something else there.</returns>
    public static bool PutAllAway()
    {
        const uint command = 0x0111;
        const nint putAllAway = 419;
        var taskbar = NativeMethods.FindWindow("Shell_TrayWnd", null);
        NativeMethods.GetWindowThreadProcessId(taskbar, out var its);
        return its != 0 && GetProcessName((int)its).Equals("explorer", StringComparison.OrdinalIgnoreCase)
            && NativeMethods.PostMessage(taskbar, command, putAllAway, nint.Zero);
    }

    /// <summary>Whether a window can be put away on the taskbar. Questions and small tools cannot.</summary>
    public static bool CanBePutAway(nint hWnd) => (NativeMethods.GetWindowLong(hWnd, NativeMethods.GWL_STYLE) & 0x00020000) != 0;

    /// <summary>Goes to a window as Alt+Tab does, for when Windows would not put it in front. It is neither made smaller nor put away: some programs do not come back from that.</summary>
    public static void SwitchTo(nint hWnd)
    {
        EarnTheFront();
        NativeMethods.SwitchToThisWindow(hWnd, true);
    }

    public static bool FocusWindow(nint hWnd)
    {
        if (hWnd == nint.Zero)
            return false;
        // A menu of the Start menu's own is a part of it.
        NativeMethods.GetWindowThreadProcessId(hWnd, out var its);
        NativeMethods.GetWindowThreadProcessId(NativeMethods.GetForegroundWindow(), out var inFront);
        if (its != inFront && !IsPanel(hWnd)) PutAwayPanel();
        EarnTheFront();

        // Whoever waits for a program that is stuck, or ties itself to it, gets stuck with it.
        var isStuck = IsStuckOrSilent(hWnd);
        if (NativeMethods.IsIconic(hWnd))
            _ = isStuck ? NativeMethods.ShowWindowAsync(hWnd, NativeMethods.SW_RESTORE) : NativeMethods.ShowWindow(hWnd, NativeMethods.SW_RESTORE);

        var fg = NativeMethods.GetForegroundWindow();
        var fgThread = fg != nint.Zero ? NativeMethods.GetWindowThreadProcessId(fg, out _) : 0;
        var targetThread = NativeMethods.GetWindowThreadProcessId(hWnd, out _);
        var currentThread = NativeMethods.GetCurrentThreadId();

        var attachedFg = false;
        var attachedTarget = false;
        try
        {
            if (fgThread != 0 && fgThread != currentThread && !IsStuckOrSilent(fg))
                attachedFg = NativeMethods.AttachThreadInput(currentThread, fgThread, true);
            if (targetThread != 0 && targetThread != currentThread && !isStuck)
                attachedTarget = NativeMethods.AttachThreadInput(currentThread, targetThread, true);

            if (!isStuck) NativeMethods.BringWindowToTop(hWnd);
            return NativeMethods.SetForegroundWindow(hWnd);
        }
        finally
        {
            if (attachedTarget)
                NativeMethods.AttachThreadInput(currentThread, targetThread, false);
            if (attachedFg)
                NativeMethods.AttachThreadInput(currentThread, fgThread, false);
        }
    }

    public static bool SnapWindowToMonitor(nint hWnd, WindowSnapPosition snap)
    {
        if (hWnd == nint.Zero)
            hWnd = NativeMethods.GetForegroundWindow();
        if (hWnd == nint.Zero)
            return false;

        switch (snap)
        {
            case WindowSnapPosition.Maximize:
                return NativeMethods.ShowWindow(hWnd, NativeMethods.SW_MAXIMIZE);
            case WindowSnapPosition.Minimize:
                return NativeMethods.ShowWindow(hWnd, NativeMethods.SW_MINIMIZE);
            case WindowSnapPosition.Restore:
                return NativeMethods.ShowWindow(hWnd, NativeMethods.SW_RESTORE);
        }

        // Restore from maximized/minimized before positioning.
        NativeMethods.ShowWindow(hWnd, NativeMethods.SW_RESTORE);

        var hMon = NativeMethods.MonitorFromWindow(hWnd, NativeMethods.MONITOR_DEFAULTTONEAREST);
        var mi = new NativeMethods.MONITORINFO { cbSize = Marshal.SizeOf<NativeMethods.MONITORINFO>() };
        ScreenRect work;
        if (hMon != nint.Zero && NativeMethods.GetMonitorInfo(hMon, ref mi))
        {
            work = new ScreenRect(
                mi.rcWork.Left,
                mi.rcWork.Top,
                Math.Max(200, mi.rcWork.Right - mi.rcWork.Left),
                Math.Max(200, mi.rcWork.Bottom - mi.rcWork.Top));
        }
        else
        {
            work = GetVirtualScreenBounds();
        }

        var target = ComputeSnapBounds(work, snap);

        return NativeMethods.SetWindowPos(
            hWnd,
            nint.Zero,
            target.X,
            target.Y,
            target.Width,
            target.Height,
            NativeMethods.SWP_NOZORDER | NativeMethods.SWP_SHOWWINDOW);
    }

    internal static ScreenRect ComputeSnapBounds(ScreenRect work, WindowSnapPosition snap)
    {
        var halfW = work.Width / 2;
        var halfH = work.Height / 2;

        return snap switch
        {
            WindowSnapPosition.Left => new ScreenRect(work.X, work.Y, halfW, work.Height),
            WindowSnapPosition.Right => new ScreenRect(work.X + halfW, work.Y, work.Width - halfW, work.Height),
            WindowSnapPosition.TopLeft => new ScreenRect(work.X, work.Y, halfW, halfH),
            WindowSnapPosition.TopRight => new ScreenRect(work.X + halfW, work.Y, work.Width - halfW, halfH),
            WindowSnapPosition.BottomLeft => new ScreenRect(work.X, work.Y + halfH, halfW, work.Height - halfH),
            WindowSnapPosition.BottomRight => new ScreenRect(work.X + halfW, work.Y + halfH, work.Width - halfW, work.Height - halfH),
            WindowSnapPosition.Center => new ScreenRect(
                work.X + (int)(work.Width * 0.12),
                work.Y + (int)(work.Height * 0.10),
                (int)(work.Width * 0.76),
                (int)(work.Height * 0.80)),
            _ => work
        };
    }

    public static ScreenRect GetAccurateWindowBounds(nint hWnd)
    {
        if (NativeMethods.DwmGetWindowAttribute(
                hWnd,
                NativeMethods.DWMWA_EXTENDED_FRAME_BOUNDS,
                out NativeMethods.RECT dwmRect,
                Marshal.SizeOf<NativeMethods.RECT>()) == 0)
        {
            return new ScreenRect(
                dwmRect.Left,
                dwmRect.Top,
                Math.Max(0, dwmRect.Right - dwmRect.Left),
                Math.Max(0, dwmRect.Bottom - dwmRect.Top));
        }

        if (NativeMethods.GetWindowRect(hWnd, out var rect))
        {
            return new ScreenRect(
                rect.Left,
                rect.Top,
                Math.Max(0, rect.Right - rect.Left),
                Math.Max(0, rect.Bottom - rect.Top));
        }

        return new ScreenRect(0, 0, 0, 0);
    }

    /// <summary>The title as it can be told to the assistant.</summary>
    public static string GetTitleToTell(nint hWnd, WindfallConfig config) => GetWindowInfo(hWnd, config) is { Title: { Length: > 0 } title } ? title : "the window";

    /// <summary>The title as it is, also that of a private window: to compare with, not to pass on.</summary>
    public static string GetWindowTitle(nint hWnd)
    {
        var len = NativeMethods.GetWindowTextLength(hWnd);
        if (len <= 0) return string.Empty;
        var sb = new StringBuilder(len + 1);
        NativeMethods.GetWindowText(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    /// <summary>A window of its own, and not an open list or a menu of another one.</summary>
    internal static bool HasTitleBar(nint hWnd) => (NativeMethods.GetWindowLong(hWnd, NativeMethods.GWL_STYLE) & NativeMethods.WS_CAPTION) == NativeMethods.WS_CAPTION;

    /// <summary>The program that is seen in a window. A Store program is shown in a frame that belongs to Windows.</summary>
    internal static string GetProgramShownIn(nint hWnd) => GetProcessName(GetProcessShownIn(hWnd));

    internal static int GetProcessShownIn(nint hWnd)
    {
        NativeMethods.GetWindowThreadProcessId(hWnd, out var owner);
        var shown = owner;
        if (GetProcessName((int)owner).Equals("ApplicationFrameHost", StringComparison.OrdinalIgnoreCase))
            NativeMethods.EnumChildWindows(hWnd, (child, _) =>
            {
                NativeMethods.GetWindowThreadProcessId(child, out var pid);
                if (pid == owner || pid == 0) return true;
                shown = pid;
                return false;
            }, nint.Zero);
        return (int)shown;
    }

    public static string GetProcessName(int pid)
    {
        try
        {
            using var proc = Process.GetProcessById(pid);
            return proc.ProcessName;
        }
        catch
        {
            return "unknown";
        }
    }

    /// <summary>Whether a window's program has more rights than Windfall: what runs as administrator, and Windows' own aids such as the Magnifier, which do not say that they do.</summary>
    public static bool HasMoreRights(nint hWnd)
    {
        NativeMethods.GetWindowThreadProcessId(hWnd, out var pid);
        return pid != 0 && LevelOf(pid) is { } its && its > Own.Value;
    }

    private static readonly Lazy<int> Own = new(() => LevelOf((uint)Environment.ProcessId) ?? 0x2000);

    /// <returns>The highest there is for one that does not let itself be asked, and none for one that is gone.</returns>
    private static int? LevelOf(uint pid)
    {
        const int integrity = 25, denied = 5;
        static int? Refused() => Marshal.GetLastWin32Error() == denied ? int.MaxValue : null;
        var process = NativeMethods.OpenProcess(NativeMethods.PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (process == nint.Zero) return Refused();
        try
        {
            if (!NativeMethods.OpenProcessToken(process, NativeMethods.TOKEN_QUERY, out var token)) return Refused();
            // The level is the last number of the name that Windows gives it.
            var told = new byte[96];
            try { return NativeMethods.GetTokenInformation(token, integrity, told, told.Length, out var length) && length >= 4 ? BitConverter.ToInt32(told, length - 4) : null; }
            finally { NativeMethods.CloseHandle(token); }
        }
        finally { NativeMethods.CloseHandle(process); }
    }

    public static bool IsProcessElevated(uint pid)
    {
        var hProcess = NativeMethods.OpenProcess(NativeMethods.PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (hProcess == nint.Zero)
        {
            // Access denied from a non-elevated process strongly indicates an elevated/system process.
            return Marshal.GetLastWin32Error() == 5;
        }

        try
        {
            if (!NativeMethods.OpenProcessToken(hProcess, NativeMethods.TOKEN_QUERY, out var hToken))
                return false;

            try
            {
                if (NativeMethods.GetTokenInformation(
                        hToken,
                        NativeMethods.TokenElevation,
                        out var elevation,
                        Marshal.SizeOf<NativeMethods.TOKEN_ELEVATION>(),
                        out _))
                {
                    return elevation.TokenIsElevated != 0;
                }
                return false;
            }
            finally
            {
                NativeMethods.CloseHandle(hToken);
            }
        }
        finally
        {
            NativeMethods.CloseHandle(hProcess);
        }
    }
}
