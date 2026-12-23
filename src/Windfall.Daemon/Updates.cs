using Velopack;
using Velopack.Sources;

namespace Windfall.Daemon;

/// <summary>
/// Looks once a day for a newer Windfall where it is published, and fetches it. It takes the old one's place the next time Windfall starts, so that nobody is
/// interrupted and nobody is asked.
/// </summary>
internal sealed class Updates : IDisposable
{
    private readonly UpdateManager _manager = new(new GithubSource("https://github.com/linkoinsight/windfall", null, false));
    private readonly System.Threading.Timer _timer;
    private DateTime _looked;
    private int _isLooking;

    /// <param name="wanted">Asked each time, since it can be changed while Windfall is running.</param>
    public Updates(Func<bool> wanted)
    {
        // A timer stands still while the computer sleeps, and a day on a laptop became several. So the clock is what counts.
        _timer = new System.Threading.Timer(async _ =>
        {
            // A slow network can take more than the hour until next time.
            if (!wanted() || Interlocked.Exchange(ref _isLooking, 1) == 1) return;
            try
            {
                // Either way: a clock that has been set back must not stop it.
                if ((DateTime.UtcNow - _looked).Duration() >= TimeSpan.FromHours(23) && await LookAsync()) _looked = DateTime.UtcNow;
            }
            finally { Volatile.Write(ref _isLooking, 0); }
        });
        // One that was built and not installed has nothing to replace.
        if (_manager.IsInstalled) _timer.Change(TimeSpan.FromMinutes(2), TimeSpan.FromHours(1));
    }

    /// <summary>False when it was built here and is run from where it was built.</summary>
    public bool IsInstalled => _manager.IsInstalled;

    private async Task<bool> LookAsync()
    {
        try
        {
            if (await _manager.CheckForUpdatesAsync() is { } newer) await _manager.DownloadUpdatesAsync(newer);
            return true;
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { return false; /* No network, or somebody else's fault. It is tried again in an hour. */ }
    }

    public void Dispose() => _timer.Dispose();
}
