namespace Windfall.Core.Assistants;

/// <summary>
/// The screen for work in the background. The user may be in the middle of something, so they are asked the first time, unless they have left the computer alone for a
/// while. It lasts until the work is over or they take the screen back, and then they are left in peace for some time. The work does not stand still while it is asked:
/// it goes on with what needs no screen, and has the answer when it comes back.
/// </summary>
/// <param name="ask">Asks the user.</param>
/// <param name="untouched">How long nobody has used the mouse or the keyboard.</param>
/// <param name="usedAtMs">When somebody last typed or clicked, in <see cref="Environment.TickCount64"/>.</param>
/// <param name="isTaken">Whether something the user asked for just now is being done there, or they are watching something. That goes first.</param>
/// <param name="moment">How long the work waits the first time before it goes on with the rest.</param>
public sealed class ScreenLease(Func<CancellationToken, Task<bool>> ask, Func<TimeSpan> untouched, Func<long> usedAtMs, Func<bool> isTaken, Func<DateTimeOffset>? now = null, TimeSpan? moment = null)
{
    private static readonly TimeSpan Away = TimeSpan.FromMinutes(2), InPeace = TimeSpan.FromMinutes(5), AfterOthers = TimeSpan.FromMinutes(3);

    private readonly Func<DateTimeOffset> _now = now ?? (() => DateTimeOffset.Now);
    private readonly TimeSpan _moment = moment ?? TimeSpan.FromSeconds(4);
    private readonly Lock _gate = new();
    // The question that stands on the screen, and what takes it away.
    private Task _asked = Task.CompletedTask;
    private CancellationTokenSource? _over;
    private bool _has, _wasTaken;
    // A yes that has not been used yet: until when it holds whatever they do in the meantime.
    private DateTimeOffset _freshUntil;
    private DateTimeOffset _until;
    private long _seenMs;
    // How many times it has been given back. A yes to a question from before that comes too late.
    private int _givenBack;

    /// <summary>Whether the work uses it now. A yes that has not been used yet does not count.</summary>
    public bool Has { get { lock (_gate) return _has && _freshUntil == default; } }

    /// <param name="mustAsk">False when the user has chosen to be asked only about what is serious.</param>
    /// <returns>Why the screen cannot be used now, or null.</returns>
    public async Task<string?> TakeAsync(bool mustAsk, CancellationToken ct)
    {
        // What comes back after having been told may have nothing else left to do, and waits.
        var patience = Volatile.Read(ref _wasTaken) ? AfterOthers : _moment;
        for (var waited = TimeSpan.Zero; isTaken(); waited += TimeSpan.FromMilliseconds(250))
        {
            if (waited >= patience)
            {
                Volatile.Write(ref _wasTaken, true);
                return "The person is using the screen for something else just now. Go on with what can be done without it, and try again when you have come further.";
            }
            await Task.Delay(250, ct);
        }
        Volatile.Write(ref _wasTaken, false);
        Task asked;
        bool isNew;
        lock (_gate)
        {
            // Whoever types or clicks somewhere between two steps has gone on with their own work. What they did before a yes was used for the first time is no reason: it was a yes all the same.
            if (_has && usedAtMs() > _seenMs && _now() >= _freshUntil) GiveBack(_now() + InPeace);
            if (_has)
            {
                if (_freshUntil != default) (_seenMs, _freshUntil) = (Environment.TickCount64, default);
                return null;
            }
            if (_until - _now() is { Ticks: > 0 } left) return $"The person needs the screen themselves now. Do what can be done without it, and try again in {Math.Ceiling(left.TotalMinutes):F0} minutes.";
            isNew = _asked.IsCompleted;
            if (isNew)
            {
                if (!mustAsk || untouched() >= Away)
                {
                    (_has, _seenMs) = (true, Environment.TickCount64);
                    return null;
                }
                _over = new CancellationTokenSource();
                var (before, over) = (_givenBack, _over.Token);
                _asked = Task.Run(() => AskAndTakeAsync(before, over), CancellationToken.None);
            }
            asked = _asked;
        }
        // A quick yes goes straight through.
        if (await Task.WhenAny(asked, Task.Delay(isNew ? _moment : Timeout.InfiniteTimeSpan, ct)) != asked && !ct.IsCancellationRequested)
            return "The person is being asked whether you may use their screen. Go on with everything that can be done without it. When you need the screen, try again: then you get their answer.";
        lock (_gate)
        {
            if (!_has) return "The person did not say yes to that now. Do what can be done without the screen, and try again in a few minutes.";
            (_seenMs, _freshUntil) = (Environment.TickCount64, default);
            return null;
        }
    }

    private async Task AskAndTakeAsync(int before, CancellationToken over)
    {
        var may = await AskAsync(over);
        lock (_gate)
        {
            if (before != _givenBack) return;
            if (may) (_has, _seenMs, _freshUntil) = (true, Environment.TickCount64, _now() + InPeace);
            else _until = _now() + InPeace;
        }
    }

    /// <summary>They may leave without having answered. Then it is as if they had been gone from the beginning, and the work does not stand still until they come back.</summary>
    private async Task<bool> AskAsync(CancellationToken ct)
    {
        using var over = CancellationTokenSource.CreateLinkedTokenSource(ct);
        var asking = ask(over.Token);
        while (await Task.WhenAny(asking, Task.Delay(300, CancellationToken.None)) != asking)
        {
            if (untouched() < Away || isTaken()) continue;
            await over.CancelAsync();
            await asking;
            return !ct.IsCancellationRequested;
        }
        return await asking;
    }

    // Called with the gate held.
    private void GiveBack(DateTimeOffset until)
    {
        (_has, _until, _givenBack, _freshUntil) = (false, until, _givenBack + 1, default);
        // A question that still stands is about something that is no longer so.
        _ = _over?.CancelAsync();
    }

    /// <summary>The user has taken it back.</summary>
    public void TakenBack() { lock (_gate) GiveBack(_now() + InPeace); }

    /// <summary>The work is over.</summary>
    public void Release() { lock (_gate) GiveBack(default); }
}
