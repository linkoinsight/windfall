using System.Diagnostics.CodeAnalysis;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Automation;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

/// <summary>
/// A program of an older kind does not tell about its controls itself: somebody stands in for it. Windows has stand-ins of its own, and they are quick. The .NET library
/// puts others in their place as it starts, which ask one small question at a time: 2.5 seconds for the window of VLC instead of 0.3. This gives Windows its own back.
/// </summary>
internal static class StandIns
{
    private static readonly Lazy<bool> Done = new(() =>
    {
        // The library puts its own in place once, when it starts, so it has to have started. It has done so even when it has no answer to give yet.
        try { _ = AutomationElement.RootElement; } catch { /* The next one who asks gets the answer. */ }
        try { UiaRegisterProviderCallback(0); } catch { AreWindowsOwn = false; /* Then the ones of the library stand in: slower, but they tell the same. */ }
        // Which of them it is to be is settled before anything is read: they give some controls other identities. A program that does not answer holds nobody up.
        var front = NativeMethods.GetForegroundWindow();
        if (AreWindowsOwn && front != nint.Zero && !NativeMethods.IsHungAppWindow(front) && NativeMethods.GetWindowRect(front, out var at))
            Task.Run(() => { try { _ = Ask((at.Left + at.Right) / 2, (at.Top + at.Bottom) / 2); } catch { /* It is seen the next time something is asked for by its place. */ } }).Wait(600);
        return true;
    });

    /// <summary>
    /// For every class that reads windows, before it reads the first one. Not as the program starts: that would be before it has told Windows how it draws on screens
    /// of different sizes.
    /// </summary>
    internal static void UseWindowsOwn() => _ = Done.Value;

    /// <summary>
    /// What lies at a place on the screen. With its own stand-ins back, newer Windows (seen in 10.0.26300) answers that question with the desktop, whatever lies there, and
    /// nobody knows what a click would press. Where that is seen the ones of the library are put in place again, for good: slower for older programs, but they tell it right.
    /// </summary>
    internal static AutomationElement? At(int x, int y)
    {
        UseWindowsOwn();
        return Ask(x, y);
    }

    private static AutomationElement? Ask(int x, int y)
    {
        var place = new System.Windows.Point(x, y);
        var told = AutomationElement.FromPoint(place);
        if (!IsTheDesktop(told) || !HasWindow()) return told;
        lock (Choosing)
        {
            told = AutomationElement.FromPoint(place);
            if (!AreWindowsOwn || !IsTheDesktop(told) || !HasWindow() || Librarys() is not { } callback) return told;
            UiaRegisterProviderCallback(callback);
            AreWindowsOwn = false;
            told = AutomationElement.FromPoint(place);
            if (!IsTheDesktop(told)) return told;
            // Then that was not why.
            UiaRegisterProviderCallback(0);
            AreWindowsOwn = true;
            return told;
        }

        bool HasWindow() => NativeMethods.WindowFromPoint(new NativeMethods.POINT { X = x, Y = y }) is not 0 and var window && window != NativeMethods.GetDesktopWindow();
    }

    internal static bool IsTheDesktop([NotNullWhen(true)] AutomationElement? told) => told is not null && told.Current.NativeWindowHandle is not 0 and var window && window == NativeMethods.GetDesktopWindow().ToInt64();

    /// <summary>False when the library's are in place, because Windows' own can not tell what lies at a place.</summary>
    internal static bool AreWindowsOwn { get; private set; } = true;

    private static readonly Lock Choosing = new();

    /// <summary>What the library put in place as it started. It holds on to it for as long as the program runs.</summary>
    private static nint? Librarys()
    {
        try
        {
            var held = typeof(AutomationElement).Assembly.GetType("MS.Internal.Automation.UiaCoreApi")?.GetField("_gchandle", BindingFlags.Static | BindingFlags.NonPublic)?.GetValue(null);
            return held is GCHandle { IsAllocated: true, Target: Delegate callback } ? Marshal.GetFunctionPointerForDelegate(callback) : null;
        }
        catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or TypeInitializationException) { return null; }
    }

    [DllImport("UIAutomationCore.dll")]
    private static extern void UiaRegisterProviderCallback(nint callback);
}
