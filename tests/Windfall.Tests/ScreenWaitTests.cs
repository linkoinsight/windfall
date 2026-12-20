using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

/// <summary>A wait ends when the window has changed and then stands still. Until something has changed it is as long as was asked for.</summary>
public class ScreenWaitTests
{
    private static Task<bool> Wait(int ms, bool hasChanged, Func<bool> changed, bool starting = false, bool handOnTheMouse = false) =>
        ScreenWait.UntilSettledAsync(ms, hasChanged, changed, () => starting, () => handOnTheMouse, CancellationToken.None);

    [Fact]
    public async Task WhenTheClickAlreadyShowed_ItGoesOnOnceTheWindowStandsStill() =>
        Assert.True(await Wait(3000, hasChanged: true, () => false));

    [Fact]
    public async Task AChangeDuringTheWait_CountsToo()
    {
        var looks = 0;
        Assert.True(await Wait(4000, hasChanged: false, () => ++looks == 2));
    }

    [Fact]
    public async Task NothingHasHappenedYet_SoItWaitsTheWholeTime() =>
        Assert.False(await Wait(600, hasChanged: false, () => false));

    [Fact]
    public async Task AWindowThatKeepsMoving_IsNotReady() =>
        Assert.False(await Wait(900, hasChanged: true, () => true));

    [Fact]
    public async Task AProgramOnItsWay_IsWaitedFor() =>
        Assert.False(await Wait(900, hasChanged: true, () => false, starting: true));

    [Fact]
    public async Task AHandOnTheMouse_EndsTheWait()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        Assert.False(await Wait(10000, hasChanged: false, () => false, handOnTheMouse: true));
        Assert.True(clock.ElapsedMilliseconds < 5000);
    }

    [Fact]
    public async Task AShortWait_IsNotCutShorter() =>
        Assert.False(await Wait(300, hasChanged: true, () => false));
}
