namespace Windfall.Core.Assistants;

/// <summary>
/// One thing they have asked for begins at a time. Each is held here for a moment, until it is on its way to the assistant or has become a request that others can be told to.
/// </summary>
public sealed class RequestGate
{
    private readonly SemaphoreSlim _one = new(1, 1);
    private int _begun;

    /// <summary>What they say. A sentence that is on its way to what they stopped has not begun anything, and is what they want now all the same.</summary>
    public SaidTogether Said { get; } = new();

    /// <summary>How many have begun. What is offered about one of them is over when there are more.</summary>
    public int Begun => Volatile.Read(ref _begun);

    /// <summary>Something new begins, also what needs no assistant and passes by here.</summary>
    public void Begins() => Interlocked.Increment(ref _begun);

    public Task WaitAsync() => _one.WaitAsync();

    public void Release() => _one.Release();

    /// <summary>Goes on with what they stopped, unless they have moved on. Whatever they have begun since is what they want now, and is neither stopped nor taken the place of.</summary>
    /// <param name="since">How many had begun when it was offered.</param>
    /// <param name="hasMovedOn">Whether something else is going on, whether or not it passes by here.</param>
    /// <param name="look">Looks at the screen. That takes a moment, in which something can begin.</param>
    /// <param name="goOn">Goes on with it. It calls what it is given as soon as others can be told to it.</param>
    /// <returns>False when they had moved on.</returns>
    public async Task<bool> GoOnAsync(int since, Func<bool> hasMovedOn, Action look, Func<Action, Task> goOn)
    {
        var isHeld = true;
        void LetGo() { if (isHeld) { isHeld = false; Release(); } }
        Task goes;
        await WaitAsync();
        try
        {
            if (HasMovedOn()) return false;
            look();
            if (HasMovedOn()) return false;
            goes = goOn(LetGo);
        }
        finally { LetGo(); }
        await goes;
        return true;

        bool HasMovedOn() => Begun != since || Said.IsOnItsWay || hasMovedOn();
    }
}
