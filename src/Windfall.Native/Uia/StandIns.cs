using System.Diagnostics;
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
        try { UiaRegisterProviderCallback(0); } catch { /* Then the ones of the library stand in: slower, but they tell the same. */ }
        return true;
    });

    /// <summary>
    /// For every class that reads windows, before it reads the first one. Not as the program starts: that would be before it has told Windows how it draws on screens
    /// of different sizes.
    /// </summary>
    internal static void UseWindowsOwn() => _ = Done.Value;

    /// <summary>
    /// What lies at a place on the screen. With its own stand-ins back, newer Windows (seen in 10.0.26300) answers that question with the desktop, whatever lies there. A
    /// program that tells about its controls itself is then asked while the ones of the library are in place, for just that question. What Windows stands in for, such as
    /// older programs and the row with the title, is looked up in its window instead: the library's have other identities for the same controls.
    /// </summary>
    internal static AutomationElement? At(int x, int y)
    {
        UseWindowsOwn();
        var place = new System.Windows.Point(x, y);
        var window = NativeMethods.WindowFromPoint(new NativeMethods.POINT { X = x, Y = y });
        lock (Asking)
        {
            var told = AutomationElement.FromPoint(place);
            if (window == nint.Zero || (told is not null && !IsDesktop(told))) return told;
            if (Library.Value is var library && library != nint.Zero && UiaHasServerSideProvider(window))
            {
                UiaRegisterProviderCallback(library);
                try { told = AutomationElement.FromPoint(place); }
                finally { UiaRegisterProviderCallback(0); }
                if (told is not null && !IsDesktop(told) && !IsStoodInFor(told)) return told;
            }
        }
        return Islands.Read(window) is { } root ? Islands.Innermost(root, x, y, Stopwatch.StartNew()) ?? root : null;
    }

    internal static bool IsDesktop(AutomationElement told) => told.Current.NativeWindowHandle is not 0 and var window && window == NativeMethods.GetDesktopWindow().ToInt64();

    /// <summary>
    /// Told by one of the library's stand-ins: a part of the frame of a window, or of an old menu or tree. Their identity is a kind and a window, where Windows' own has 42 first.
    /// </summary>
    private static bool IsStoodInFor(AutomationElement told) => told.GetRuntimeId() switch
    {
        [42, _, 3, ..] => true,
        [not 42, var window, ..] => NativeMethods.IsWindow(new nint(window)),
        _ => false
    };

    private static readonly Lock Asking = new();

    // What the library put in place as it started. Without it the window is looked through instead.
    private static readonly Lazy<nint> Library = new(() =>
    {
        try
        {
            var held = typeof(AutomationElement).Assembly.GetType("MS.Internal.Automation.UiaCoreApi")?.GetField("_gchandle", BindingFlags.Static | BindingFlags.NonPublic)?.GetValue(null);
            return held is GCHandle { IsAllocated: true, Target: Delegate callback } ? Marshal.GetFunctionPointerForDelegate(callback) : nint.Zero;
        }
        catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or TypeInitializationException) { return nint.Zero; }
    });

    [DllImport("UIAutomationCore.dll")]
    private static extern void UiaRegisterProviderCallback(nint callback);

    [DllImport("UIAutomationCore.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool UiaHasServerSideProvider(nint window);
}
