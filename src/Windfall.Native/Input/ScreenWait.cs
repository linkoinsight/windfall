using System.Diagnostics;
using System.Runtime.InteropServices;
using Windfall.Core.Models;
using Windfall.Native.Capture;
using Windfall.Native.Win32;

namespace Windfall.Native.Input;

/// <summary>
/// Waits for the screen and not for the clock. An assistant asks for a round number of milliseconds because it cannot see
/// when the window is ready. Windfall can: once something has changed and then stood still for a while, the rest of the wait
/// is time lost. Where nothing has changed yet, the wait is as long as was asked for. Before a look both are shorter, because
/// nothing is done blindly after it: what comes later is seen by looking again.
/// The shares were chosen on 500 recorded waits, by how much time each saved and how often something came afterwards.
/// </summary>
internal static class ScreenWait
{
    private const int LookEveryMs = 60;
    private const int StillAtLeastMs = 350;
    private const double StillShare = 0.4;
    private const double StillShareBeforeALook = 0.3;
    private const int UntouchedAtLeastMs = 800;
    private const double UntouchedShare = 0.4;
    private const int ComesWithinMs = 500;
    private const int CameStillMs = 200;
    private const int MovesOnMs = 1000;
    /// <summary>Where nothing has changed yet, it may still be on its way, and what is there now is then not worth reading.</summary>
    private const int ReadWorthMs = 250;

    internal enum Ending { TimeIsUp, StoodStill, NothingSeen }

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
    /// <param name="isLookNext">True when the assistant looks as soon as the wait is over, and no step follows blindly.</param>
    /// <param name="saw">Told whether something changed, each time the screen was looked at, so that what is there can be read meanwhile.</param>
    public static Task<Ending> UntilSettledAsync(int askedMs, bool hasChanged, bool isLookNext, Func<bool> isInterrupted, CancellationToken ct, Action<bool>? saw = null) =>
        UntilSettledAsync(askedMs, hasChanged, isLookNext, ChangedSinceLast(), IsStarting, isInterrupted, ct, saw);

    /// <summary>Before a look that nobody asked to wait for: a moment for something to begin, and longer only while it goes on.</summary>
    public static Task<Ending> UntilRestsAsync(int beginsWithinMs, int atMostMs, bool hasChanged, Func<bool> isInterrupted, CancellationToken ct, Action<bool>? saw = null) =>
        UntilRestsAsync(beginsWithinMs, atMostMs, hasChanged, ChangedSinceLast(), IsStarting, isInterrupted, ct, saw);

    internal static Task<Ending> UntilRestsAsync(int beginsWithinMs, int atMostMs, bool hasChanged, Func<bool> changedSinceLast, Func<bool> isStarting, Func<bool> isInterrupted, CancellationToken ct, Action<bool>? saw = null) =>
        UntilStillAsync(atMostMs, StillAtLeastMs, beginsWithinMs, hasChanged, changedSinceLast, isStarting, isInterrupted, ct, saw);

    private static Func<bool> ChangedSinceLast(Look? first = null)
    {
        var last = first ?? Look.Now();
        Look? spare = null;
        return () =>
        {
            var now = Look.Now(spare);
            // No window in front is the moment in between two, and not a place to stop.
            var changed = now.Front == nint.Zero || now.DiffersFrom(last);
            (spare, last) = (last, now);
            return changed;
        };
    }

    internal static Task<Ending> UntilSettledAsync(int askedMs, bool hasChanged, bool isLookNext, Func<bool> changedSinceLast, Func<bool> isStarting, Func<bool> isInterrupted, CancellationToken ct, Action<bool>? saw = null) =>
        UntilStillAsync(askedMs, Math.Max(StillAtLeastMs, (int)(askedMs * (isLookNext ? StillShareBeforeALook : StillShare))),
            isLookNext ? Math.Max(UntouchedAtLeastMs, (int)(askedMs * UntouchedShare)) : int.MaxValue, hasChanged, changedSinceLast, isStarting, isInterrupted, ct, saw);

    private static async Task<Ending> UntilStillAsync(int atMostMs, int still, int untouched, bool hasChanged, Func<bool> changedSinceLast, Func<bool> isStarting, Func<bool> isInterrupted, CancellationToken ct, Action<bool>? saw)
    {
        var clock = Stopwatch.StartNew();
        var stillSince = 0L;
        while (true)
        {
            var left = atMostMs - clock.ElapsedMilliseconds;
            if (left <= 0) return TimeIsUp();
            await Task.Delay((int)Math.Min(left, LookEveryMs), ct);
            if (clock.ElapsedMilliseconds >= atMostMs || isInterrupted()) return TimeIsUp();

            if (changedSinceLast())
            {
                hasChanged = true;
                stillSince = clock.ElapsedMilliseconds;
                saw?.Invoke(true);
            }
            else if (isStarting())
            {
                stillSince = clock.ElapsedMilliseconds;
                saw?.Invoke(true);
            }
            else if (clock.ElapsedMilliseconds - stillSince >= (hasChanged ? still : untouched))
            {
                return hasChanged ? Ending.StoodStill : Ending.NothingSeen;
            }
            else if (hasChanged || clock.ElapsedMilliseconds >= ReadWorthMs)
            {
                saw?.Invoke(false);
            }
        }

        // What was read meanwhile holds only when nothing has changed since the last look either.
        Ending TimeIsUp()
        {
            if (saw is not null && changedSinceLast()) saw(true);
            return Ending.TimeIsUp;
        }
    }

    /// <summary>
    /// After a key that may bring up a window: waits until it is there. Until then the old window is busy with it, and asking what is in it takes seconds. Where nothing comes, and the program
    /// has time to answer, half a second is all that is lost.
    /// </summary>
    /// <param name="before">How it looked before the key was pressed.</param>
    public static Task UntilItCameAsync(Look before, int atMostMs, Func<bool> isInterrupted, CancellationToken ct) =>
        UntilItCameAsync(() => (NativeMethods.GetForegroundWindow() is var front && front != nint.Zero && front != before.Front) || WindowEnumerator.QuestionOver(before.Front) != nint.Zero,
            ChangedSinceLast(before), () => !WindowEnumerator.IsStuckOrSilent(before.Front), atMostMs, isInterrupted, ct);

    internal static async Task UntilItCameAsync(Func<bool> isAnotherInFront, Func<bool> changedSinceLast, Func<bool> isAnswering, int atMostMs, Func<bool> isInterrupted, CancellationToken ct)
    {
        var clock = Stopwatch.StartNew();
        long since = 0;
        var still = ComesWithinMs;
        while (clock.ElapsedMilliseconds < atMostMs && !isInterrupted() && !isAnotherInFront())
        {
            if (changedSinceLast()) (since, still) = (clock.ElapsedMilliseconds, CameStillMs);
            // Where something moves all the time, such as a film, it never stands still.
            if ((clock.ElapsedMilliseconds - since >= still || (still == CameStillMs && clock.ElapsedMilliseconds >= MovesOnMs)) && isAnswering()) return;
            await Task.Delay(LookEveryMs, ct);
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
