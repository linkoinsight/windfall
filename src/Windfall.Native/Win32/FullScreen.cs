using System.Runtime.InteropServices;

namespace Windfall.Native.Win32;

/// <summary>Something that fills the whole screen: a film, a game or a presentation. Windows itself shows no notifications then.</summary>
public static class FullScreen
{
    // QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN and QUNS_PRESENTATION_MODE.
    public static bool IsShown => SHQueryUserNotificationState(out var state) == 0 && state is 2 or 3 or 4;

    [DllImport("shell32.dll")]
    private static extern int SHQueryUserNotificationState(out int state);
}
