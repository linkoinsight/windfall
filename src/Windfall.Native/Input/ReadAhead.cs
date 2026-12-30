namespace Windfall.Native.Input;

/// <summary>
/// Reads what is in the window while the screen is still coming to rest. The one takes about as long as the other, so they need not wait for each other.
/// What was read before something changed again is not used.
/// </summary>
internal sealed class ReadAhead<T>(Func<CancellationToken, Task<T>> read, CancellationToken ct) : IDisposable
{
    private CancellationTokenSource? _until;
    private Task<T>? _reading;
    private bool _isTrue;

    /// <summary>Told by whoever watches the screen, each time it was looked at.</summary>
    public void Saw(bool changed)
    {
        if (changed) Drop();
        else if (!_isTrue && _reading is not { IsCompleted: false }) Begin();
    }

    /// <summary>What is in the window now, read since the last change.</summary>
    public async Task<T> ResultAsync()
    {
        if (!_isTrue)
        {
            // Two readings at once only make the program slower.
            if (_reading is { } outdated) await outdated.ContinueWith(_ => { }, ct, TaskContinuationOptions.None, TaskScheduler.Default);
            ct.ThrowIfCancellationRequested();
            Begin();
        }
        return await _reading!.WaitAsync(ct);
    }

    public void Dispose() => Drop();

    private void Drop()
    {
        _isTrue = false;
        _until?.Cancel();
    }

    private void Begin()
    {
        _until = CancellationTokenSource.CreateLinkedTokenSource(ct);
        var until = _until.Token;
        (_reading, _isTrue) = (Task.Run(() => read(until), CancellationToken.None), true);
        // Nobody may come to ask for it.
        _ = _reading.ContinueWith(r => r.Exception, CancellationToken.None, TaskContinuationOptions.OnlyOnFaulted, TaskScheduler.Default);
    }
}
