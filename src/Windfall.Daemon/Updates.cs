using System.IO;
using Velopack;
using Velopack.Sources;

namespace Windfall.Daemon;

/// <summary>
/// Looks for a newer Windfall and fetches it. It takes over when Windfall starts, when the user says so, or when it is left alone: a computer that is seldom
/// switched off would otherwise go on with the old one for weeks.
/// </summary>
internal sealed class Updates : IDisposable
{
    private static readonly TimeSpan Often = TimeSpan.FromHours(6);

    private readonly UpdateManager _manager = new(new GithubSource("https://github.com/linkoinsight/windfall", null, false));
    private readonly System.Threading.Timer _timer;
    private readonly Func<bool> _wanted;
    private DateTime _looked;
    private int _isLooking;

    /// <summary>There is a newer one here than the one that runs. Told every few minutes for as long as that is so.</summary>
    public event Action? Waits;

    /// <param name="wanted">Asked each time, since it can be changed while Windfall is running.</param>
    public Updates(Func<bool> wanted)
    {
        _wanted = wanted;
        // A timer stands still while the computer sleeps, and a day on a laptop became several. So the clock is what counts.
        _timer = new System.Threading.Timer(_ => LookAsync(Often).Wait());
        // One that was built and not installed has nothing to replace.
        if (IsInstalled) _timer.Change(TimeSpan.FromMinutes(2), TimeSpan.FromMinutes(5));
    }

    /// <summary>False when it was built here and is run from where it was built.</summary>
    public bool IsInstalled => _manager.IsInstalled;

    /// <summary>The newer version that is here, or null.</summary>
    public string? Waiting => IsInstalled ? _manager.UpdatePendingRestart?.Version.ToString() : null;

    /// <param name="since">How long ago the last time has to be.</param>
    public async Task LookAsync(TimeSpan since)
    {
        // A slow network can take more than the time until the next.
        if (!IsInstalled || !_wanted() || Interlocked.Exchange(ref _isLooking, 1) == 1) return;
        try
        {
            // Either way: a clock that has been set back must not stop it.
            if ((DateTime.UtcNow - _looked).Duration() >= since)
            {
                if (await _manager.CheckForUpdatesAsync() is { } newer) await _manager.DownloadUpdatesAsync(newer);
                _looked = DateTime.UtcNow;
            }
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { /* No network, or somebody else's fault. It is tried again in a few minutes. */ }
        finally { Volatile.Write(ref _isLooking, 0); }
        try { if (Waiting is not null) Waits?.Invoke(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>The newer one takes the place of this one as soon as this one has ended, and is started.</summary>
    /// <param name="arguments">What it is started with.</param>
    /// <returns>Whether Windfall has to end now.</returns>
    public bool TakeOver(params string[] arguments)
    {
        try
        {
            if (!IsInstalled || _manager.UpdatePendingRestart is not { } newer) return false;
            _manager.WaitExitThenApplyUpdates(newer, silent: true, restart: true, arguments);
            return true;
        }
        catch (Exception ex) when (ex is not OutOfMemoryException) { return false; }
    }

    public void Dispose() => _timer.Dispose();
}
