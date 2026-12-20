using System.Diagnostics;
using System.Runtime.InteropServices;
using Windfall.Core.Models;
using Windfall.Native.Capture;
using Windfall.Native.Win32;

namespace Windfall.Native.Input;

/// <summary>
/// Waits for the screen and not for the clock. An assistant asks for a round number of milliseconds because it cannot see
/// when the window is ready. Windfall can: once something has changed and then stood still for a while, the rest of the wait
/// is time lost. Where nothing has changed yet, the wait is as long as was asked for.
/// </summary>
internal static class ScreenWait
{
    private const int LookEveryMs = 60;
    private const int StillAtLeastMs = 350;
    private const double StillShare = 0.4;

    /// <summary>What is in front: which window, what it is called, and how it looks.</summary>
    internal sealed record Look(nint Front, string Title, ScreenFrame? Frame)
    {
        /// <param name="reuse">An earlier look that is done with. A picture of a large screen is tens of megabytes, and one is taken many times a second.</param>
        public static Look Now(Look? reuse = null)
        {
            var front = NativeMethods.GetForegroundWindow();
            if (front == nint.Zero) return new Look(front, string.Empty, null);
            var area = NativeMethods.GetWindowRect(front, out var r)
                ? new ScreenRect(r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top).Intersect(WindowEnumerator.GetVirtualScreenBounds())
                : default;
            return new Look(front, WindowEnumerator.GetWindowTitle(front), ClickWatch.TryCapture(area, reuse?.Frame?.Pixels));
        }

        public bool DiffersFrom(Look other) =>
            Front != other.Front || Title != other.Title ||
            (Frame, other.Frame) switch
            {
                (null, null) => false,
                ({ } now, { } then) => now.DiffersFrom(then),
                _ => true
            };
    }

    /// <param name="hasChanged">True when the step before was already seen to change something.</param>
    /// <returns>True when the window had settled before the time was up.</returns>
    public static Task<bool> UntilSettledAsync(int askedMs, bool hasChanged, Func<bool> isInterrupted, CancellationToken ct)
    {
        var last = Look.Now();
        Look? spare = null;
        return UntilSettledAsync(askedMs, hasChanged, () =>
        {
            var now = Look.Now(spare);
            // No window in front is the moment in between two, and not a place to stop.
            var changed = now.Front == nint.Zero || now.DiffersFrom(last);
            (spare, last) = (last, now);
            return changed;
        }, IsStarting, isInterrupted, ct);
    }

    internal static async Task<bool> UntilSettledAsync(int askedMs, bool hasChanged, Func<bool> changedSinceLast, Func<bool> isStarting, Func<bool> isInterrupted, CancellationToken ct)
    {
        var clock = Stopwatch.StartNew();
        var still = Math.Max(StillAtLeastMs, (int)(askedMs * StillShare));
        var stillSince = 0L;
        while (true)
        {
            var left = askedMs - clock.ElapsedMilliseconds;
            if (left <= 0) return false;
            await Task.Delay((int)Math.Min(left, LookEveryMs), ct);
            if (clock.ElapsedMilliseconds >= askedMs || isInterrupted()) return false;

            if (changedSinceLast())
            {
                hasChanged = true;
                stillSince = clock.ElapsedMilliseconds;
            }
            else if (isStarting())
            {
                stillSince = clock.ElapsedMilliseconds;
            }
            else if (hasChanged && clock.ElapsedMilliseconds - stillSince >= still)
            {
                return true;
            }
        }
    }

    /// <summary>Waits for the first change.</summary>
    /// <returns>True when something changed before the time was up.</returns>
    public static Task<bool> UntilChangedAsync(int timeoutMs, Func<bool> isInterrupted, CancellationToken ct) => DiffersWithinAsync(Look.Now(), timeoutMs, ct, isInterrupted);

    /// <returns>True as soon as what is in front is not as it was, false when it still is when the time is up.</returns>
    public static async Task<bool> DiffersWithinAsync(Look first, int timeoutMs, CancellationToken ct, Func<bool>? isInterrupted = null)
    {
        var clock = Stopwatch.StartNew();
        Look? now = null;
        while (clock.ElapsedMilliseconds < timeoutMs && isInterrupted?.Invoke() != true)
        {
            await Task.Delay(LookEveryMs, ct);
            now = Look.Now(now);
            if (now.Front != nint.Zero && now.DiffersFrom(first)) return true;
        }
        return false;
    }

    /// <summary>Windows shows its own "a program is on its way" pointer while a program starts.</summary>
    private static bool IsStarting()
    {
        var info = new NativeMethods.CURSORINFO { cbSize = Marshal.SizeOf<NativeMethods.CURSORINFO>() };
        return NativeMethods.GetCursorInfo(ref info) && info.hCursor != nint.Zero &&
               (info.hCursor == NativeMethods.LoadCursor(nint.Zero, NativeMethods.IDC_APPSTARTING) ||
                info.hCursor == NativeMethods.LoadCursor(nint.Zero, NativeMethods.IDC_WAIT));
    }
}
