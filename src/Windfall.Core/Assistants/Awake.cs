using System.Runtime.InteropServices;

namespace Windfall.Core.Assistants;

/// <summary>Time that only goes on while the computer is awake. A laptop that slept over lunch has not been silent for an hour.</summary>
internal static class Awake
{
    public static long Ms => OperatingSystem.IsWindows() && QueryUnbiasedInterruptTime(out var time) ? (long)(time / 10_000) : Environment.TickCount64;

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool QueryUnbiasedInterruptTime(out ulong time);
}
