using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Windows.Automation;

namespace Windfall.Native.Uia;

/// <summary>
/// A program of an older kind does not tell about its controls itself: somebody stands in for it. Windows has stand-ins of its own, and they are quick. The .NET library
/// puts others in their place as it starts, which ask one small question at a time: 2.5 seconds for the window of VLC instead of 0.3. This gives Windows its own back.
/// </summary>
internal static class StandIns
{
    /// <summary>True when Windows' own are the ones that are asked.</summary>
    internal static bool AreWindowsOwn { get; private set; }

    // Before the first window is read, whoever reads it. The library puts its own in place once, when it starts, so it has to have started.
#pragma warning disable CA2255 // Every way in to this library reads windows, and one that was forgotten would be slow without anybody noticing.
    [ModuleInitializer]
#pragma warning restore CA2255
    internal static void UseWindowsOwn()
    {
        try
        {
            _ = AutomationElement.RootElement;
            UiaRegisterProviderCallback(0);
            AreWindowsOwn = true;
        }
        catch
        {
            // Then the ones of the library stand in: slower, but they tell the same.
        }
    }

    [DllImport("UIAutomationCore.dll")]
    private static extern void UiaRegisterProviderCallback(nint callback);
}
