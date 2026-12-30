using System.IO;
using Windfall.Native.Input;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

public sealed class ReadAheadTests
{
    [Fact]
    public async Task WhatWasReadWhileItStoodStill_IsUsed_AndNotReadAgain()
    {
        var times = 0;
        using var ahead = new ReadAhead<int>(_ => Task.FromResult(++times), CancellationToken.None);
        ahead.Saw(false);
        ahead.Saw(false);
        Assert.Equal(1, await ahead.ResultAsync());
        Assert.Equal(1, await ahead.ResultAsync());
        Assert.Equal(1, times);
    }

    [Fact]
    public async Task WhatWasReadBeforeAChange_IsReadAgain()
    {
        var times = 0;
        using var ahead = new ReadAhead<int>(_ => Task.FromResult(++times), CancellationToken.None);
        ahead.Saw(false);
        await ahead.ResultAsync();
        ahead.Saw(true);
        Assert.Equal(2, await ahead.ResultAsync());
    }

    [Fact]
    public async Task WhereNobodySawItStandStill_ItIsReadWhenItIsAskedFor()
    {
        using var ahead = new ReadAhead<string>(_ => Task.FromResult("read"), CancellationToken.None);
        ahead.Saw(true);
        Assert.Equal("read", await ahead.ResultAsync());
    }

    [Fact]
    public async Task OneThatIsOutdated_IsStopped_AndLetFinishBeforeTheNext()
    {
        var first = new TaskCompletionSource<int>();
        var times = 0;
        CancellationToken until = default;
        using var ahead = new ReadAhead<int>(ct => { if (Interlocked.Increment(ref times) > 1) return Task.FromResult(2); until = ct; return first.Task; }, CancellationToken.None);
        ahead.Saw(false);
        Assert.True(SpinWait.SpinUntil(() => Volatile.Read(ref times) == 1 && until.CanBeCanceled, 5000));
        ahead.Saw(true);
        Assert.True(until.IsCancellationRequested);
        ahead.Saw(false);
        var result = ahead.ResultAsync();
        Assert.False(result.IsCompleted);
        Assert.Equal(1, times);
        first.SetException(new TimeoutException());
        Assert.Equal(2, await result);
    }

    [Fact]
    public async Task WhenAllOfItIsStopped_NobodyWaitsForTheReading_AndNoneIsBegun()
    {
        var never = new TaskCompletionSource<int>();
        var times = 0;
        using var all = new CancellationTokenSource();
        using var ahead = new ReadAhead<int>(_ => { Interlocked.Increment(ref times); return never.Task; }, all.Token);
        ahead.Saw(false);
        ahead.Saw(true);
        var result = ahead.ResultAsync();
        all.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => result.WaitAsync(TimeSpan.FromSeconds(10)));
        Assert.True(times <= 1);
    }

    [Fact]
    public void AReadingNobodyComesFor_IsStoppedWithTheRest()
    {
        CancellationToken until = default;
        var ahead = new ReadAhead<int>(ct => { until = ct; return new TaskCompletionSource<int>().Task; }, CancellationToken.None);
        ahead.Saw(false);
        Assert.True(SpinWait.SpinUntil(() => until.CanBeCanceled, 5000));
        ahead.Dispose();
        Assert.True(until.IsCancellationRequested);
    }

    [Fact]
    public void AFolderIsCalledWhatItsWindowSays()
    {
        var folder = Directory.CreateTempSubdirectory("Windfall holiday ").FullName;
        try
        {
            Assert.Equal(Path.GetFileName(folder), OpenFolders.NameOf(folder));
            Assert.Equal(Path.GetFileName(folder), OpenFolders.NameOf(folder.Replace('\\', '/') + "/"));
        }
        finally { Directory.Delete(folder); }
        Assert.NotEmpty(OpenFolders.NameOf(@"C:\"));
    }
}
