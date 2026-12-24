namespace Windfall.Core.Assistants;

/// <summary>
/// The screen for work in the background. The user may be in the middle of something, so they are asked the first time, unless they have left the computer alone for a
/// while. It lasts until the work is over or they take the screen back, and then they are left in peace for some time.
/// </summary>
/// <param name="ask">Asks the user.</param>
/// <param name="untouched">How long nobody has used the mouse or the keyboard.</param>
/// <param name="usedAtMs">When somebody last typed or clicked, in <see cref="Environment.TickCount64"/>.</param>
/// <param name="isTaken">Whether something the user asked for just now is being done there. That goes first.</param>
public sealed class ScreenLease(Func<CancellationToken, Task<bool>> ask, Func<TimeSpan> untouched, Func<long> usedAtMs, Func<bool> isTaken, Func<DateTimeOffset>? now = null)
{
    private static readonly TimeSpan Away = TimeSpan.FromMinutes(2), InPeace = TimeSpan.FromMinutes(5), AfterOthers = TimeSpan.FromMinutes(3);

    private readonly Func<DateTimeOffset> _now = now ?? (() => DateTimeOffset.Now);
    private readonly SemaphoreSlim _asking = new(1, 1);
    private volatile bool _has;
    private DateTimeOffset _until;
    private long _seenMs;

    public bool Has => _has;

    /// <param name="mustAsk">False when the user has chosen to be asked only about what is serious.</param>
    /// <returns>Why the screen cannot be used now, or null.</returns>
    public async Task<string?> TakeAsync(bool mustAsk, CancellationToken ct)
    {
        for (var waited = TimeSpan.Zero; isTaken(); waited += TimeSpan.FromMilliseconds(250))
        {
            if (waited >= AfterOthers) return "The screen is being used for something the person asked for just now. Do what can be done without it, and try again in a few minutes.";
            await Task.Delay(250, ct);
        }
        // Whoever types or clicks somewhere between two steps has gone on with their own work.
        if (_has && usedAtMs() > Volatile.Read(ref _seenMs)) TakenBack();
        if (_has) return null;
        await _asking.WaitAsync(ct);
        try
        {
            if (_has) return null;
            if (_until - _now() is { Ticks: > 0 } left) return $"The person needs the screen themselves now. Do what can be done without it, and try again in {Math.Ceiling(left.TotalMinutes):F0} minutes.";
            if (!mustAsk || untouched() >= Away || await ask(ct))
            {
                Volatile.Write(ref _seenMs, Environment.TickCount64);
                _has = true;
                return null;
            }
            _until = _now() + InPeace;
            return "The person did not say yes to that now. Do what can be done without the screen, and try again in a few minutes.";
        }
        finally { _asking.Release(); }
    }

    /// <summary>The user has taken it back.</summary>
    public void TakenBack() => (_has, _until) = (false, _now() + InPeace);

    /// <summary>The work is over.</summary>
    public void Release() => (_has, _until) = (false, default);
}
