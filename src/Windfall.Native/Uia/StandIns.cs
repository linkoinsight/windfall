using System.Runtime.InteropServices;
using System.Windows.Automation;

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

    [DllImport("UIAutomationCore.dll")]
    private static extern void UiaRegisterProviderCallback(nint callback);
}
