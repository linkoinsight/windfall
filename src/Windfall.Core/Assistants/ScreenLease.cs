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
    private readonly Lock _gate = new();
    private bool _has;
    private DateTimeOffset _until;
    private long _seenMs;
    // How many times it has been given back. A yes to a question from before that comes too late.
    private int _givenBack;

    public bool Has { get { lock (_gate) return _has; } }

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
        lock (_gate)
        {
            if (_has && usedAtMs() > _seenMs) GiveBack(_now() + InPeace);
            if (_has) return null;
        }
        await _asking.WaitAsync(ct);
        try
        {
            int before;
            lock (_gate)
            {
                if (_has) return null;
                if (_until - _now() is { Ticks: > 0 } left) return $"The person needs the screen themselves now. Do what can be done without it, and try again in {Math.Ceiling(left.TotalMinutes):F0} minutes.";
                before = _givenBack;
            }
            var may = !mustAsk || untouched() >= Away || await ask(ct);
            lock (_gate)
            {
                if (may && before == _givenBack)
                {
                    (_has, _seenMs) = (true, Environment.TickCount64);
                    return null;
                }
                if (before == _givenBack) _until = _now() + InPeace;
            }
            return "The person did not say yes to that now. Do what can be done without the screen, and try again in a few minutes.";
        }
        finally { _asking.Release(); }
    }

    // Called with the gate held.
    private void GiveBack(DateTimeOffset until) => (_has, _until, _givenBack) = (false, until, _givenBack + 1);

    /// <summary>The user has taken it back.</summary>
    public void TakenBack() { lock (_gate) GiveBack(_now() + InPeace); }

    /// <summary>The work is over.</summary>
    public void Release() { lock (_gate) GiveBack(default); }
}
