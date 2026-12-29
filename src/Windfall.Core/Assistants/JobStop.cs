namespace Windfall.Core.Assistants;

/// <summary>
/// Whether a stop holds the work in the background too. It does until it is known to be about something else, for nothing may begin in the moment between. While it holds, no job begins and
/// nothing is told of one, so that "Stopped", with its button, stays on the screen. The two always go together, or a job would wait and nobody would know why.
/// </summary>
/// <param name="isStopped">Whether everything is stopped until the user says otherwise.</param>
public sealed class JobStop(Func<bool> isStopped)
{
    private volatile bool _isForTalk;

    public bool Holds => isStopped() && !_isForTalk;

    /// <summary>"Stop" was said to the one that talks with them. The job goes on, and so does what comes after it.</summary>
    /// <param name="isWorking">Whether a job goes on. When none does there is nothing that could go on, and none begins right after a stop.</param>
    public void IsForTalk(Func<bool> isWorking)
    {
        // In this order: one that ends in this very moment has either begun the next one, or is seen here to have ended.
        _isForTalk = true;
        if (!isWorking()) _isForTalk = false;
    }

    /// <summary>There is a new one, or the last one is over.</summary>
    public void Reset() => _isForTalk = false;
}
