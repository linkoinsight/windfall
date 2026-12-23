using System.Runtime.InteropServices;

namespace Windfall.Native.Win32;

/// <summary>
/// The screen that Windows shows by itself and lets no program see or touch: the question whether something may run as administrator, the sign-in and a locked computer.
/// Whoever tries anything meanwhile hears that a handle is invalid or that input is blocked, which tells nobody what to do.
/// </summary>
public static class SecureScreen
{
    private const int ERROR_ACCESS_DENIED = 5;

    /// <summary>Windows gives no program the desktop that is shown then. Another error means that there is no screen at all where Windfall runs.</summary>
    public static bool IsShown
    {
        get
        {
            var desktop = NativeMethods.OpenInputDesktop(0, false, NativeMethods.DESKTOP_READOBJECTS);
            if (desktop == nint.Zero) return Marshal.GetLastWin32Error() == ERROR_ACCESS_DENIED;
            NativeMethods.CloseDesktop(desktop);
            return false;
        }
    }
}
