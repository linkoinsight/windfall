using Windfall.Native.Input;
using Xunit;

namespace Windfall.Tests;

/// <summary>A wait ends when the window has changed and then stands still. Until something has changed it is as long as was asked for, or shorter where the assistant looks next.</summary>
public class ScreenWaitTests
{
    private static async Task<bool> Wait(int ms, bool hasChanged, Func<bool> changed, bool starting = false, bool handOnTheMouse = false) =>
        await End(ms, hasChanged, isLookNext: false, changed, starting, handOnTheMouse) == ScreenWait.Ending.StoodStill;

    private static Task<ScreenWait.Ending> End(int ms, bool hasChanged, bool isLookNext, Func<bool> changed, bool starting = false, bool handOnTheMouse = false) =>
        ScreenWait.UntilSettledAsync(ms, hasChanged, isLookNext, changed, () => starting, () => handOnTheMouse, CancellationToken.None);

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
    public async Task NothingHasHappened_AndTheAssistantLooksNext_SoItDoesNotWaitItAllOut()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        Assert.Equal(ScreenWait.Ending.NothingSeen, await End(6000, hasChanged: false, isLookNext: true, () => false));
        Assert.InRange(clock.ElapsedMilliseconds, 2300, 5000);
    }

    [Fact]
    public async Task AStepThatFollowsBlindly_GetsTheWholeTime() =>
        Assert.Equal(ScreenWait.Ending.TimeIsUp, await End(1500, hasChanged: false, isLookNext: false, () => false));

    [Fact]
    public async Task AProgramOnItsWay_IsWaitedForBeforeALookToo() =>
        Assert.Equal(ScreenWait.Ending.TimeIsUp, await End(1500, hasChanged: false, isLookNext: true, () => false, starting: true));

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

    private static async Task<(ScreenWait.Ending How, long Ms)> Rests(Func<int, bool> changed, bool hasChanged = false)
    {
        var (looks, clock) = (0, System.Diagnostics.Stopwatch.StartNew());
        var how = await ScreenWait.UntilRestsAsync(800, 1800, hasChanged, () => changed(++looks), () => false, () => false, CancellationToken.None);
        return (how, clock.ElapsedMilliseconds);
    }

    [Fact]
    public async Task BeforeALook_WhereNothingBegins_ItLooksSoon()
    {
        var (how, ms) = await Rests(_ => false);
        Assert.Equal(ScreenWait.Ending.NothingSeen, how);
        Assert.InRange(ms, 780, 1790);
    }

    [Fact]
    public async Task BeforeALook_WhatGoesOnIsWaitedFor_ButNotWithoutEnd()
    {
        var (how, ms) = await Rests(_ => true);
        Assert.Equal(ScreenWait.Ending.TimeIsUp, how);
        Assert.InRange(ms, 1780, 10000);
        Assert.Equal(ScreenWait.Ending.StoodStill, (await Rests(look => look <= 2)).How);
    }

    [Fact]
    public async Task WhatChangesAtTheVeryEnd_IsTold()
    {
        // Every look says no, and the one after the time is up says yes.
        var (clock, told) = (System.Diagnostics.Stopwatch.StartNew(), new List<bool>());
        var how = await ScreenWait.UntilSettledAsync(300, hasChanged: true, isLookNext: true, () => clock.ElapsedMilliseconds >= 300, () => false, () => false, CancellationToken.None, told.Add);
        Assert.Equal(ScreenWait.Ending.TimeIsUp, how);
        Assert.True(told[^1]);
    }

    /// <returns>How often the screen was looked at before it went on.</returns>
    private static async Task<int> LooksUntilItCame(Func<int, bool> isAnotherInFront, Func<int, bool> changed, Func<int, bool> isAnswering, int atMostMs = 5000)
    {
        var looks = 0;
        await ScreenWait.UntilItCameAsync(() => isAnotherInFront(looks), () => changed(++looks), () => isAnswering(looks), atMostMs, () => false, CancellationToken.None);
        return looks;
    }

    [Fact]
    public async Task AfterAKey_ItGoesOnAsSoonAsAnotherWindowIsInFront_AlsoWhileTheScreenIsStillMoving() =>
        Assert.Equal(3, await LooksUntilItCame(looks => looks == 3, _ => true, _ => true));

    [Fact]
    public async Task AfterAKey_WhatChangedHasToStandStillFirst()
    {
        var looks = await LooksUntilItCame(_ => false, n => n <= 6, _ => true);
        Assert.InRange(looks, 7, 14);
    }

    [Fact]
    public async Task AfterAKey_AFilmThatPlaysIsNotWaitedFor()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        await LooksUntilItCame(_ => false, _ => true, _ => true, atMostMs: 20000);
        Assert.InRange(clock.ElapsedMilliseconds, 900, 10000);
    }

    [Fact]
    public async Task AfterAKeyThatDoesNothing_ItGoesOnSoon()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        await LooksUntilItCame(_ => false, _ => false, _ => true);
        Assert.InRange(clock.ElapsedMilliseconds, 450, 3000);
    }

    [Fact]
    public async Task AfterAKey_AProgramThatDoesNotAnswerIsStillAtIt_ButIsNotWaitedForWithoutEnd()
    {
        // It answers at the twelfth look.
        Assert.True(await LooksUntilItCame(_ => false, _ => false, looks => looks >= 12) >= 12);
        var clock = System.Diagnostics.Stopwatch.StartNew();
        await LooksUntilItCame(_ => false, _ => false, _ => false, atMostMs: 700);
        Assert.InRange(clock.ElapsedMilliseconds, 650, 3000);
    }

    /// <returns>What was told each time the screen was looked at.</returns>
    private static async Task<List<bool>> Told(int askedMs, bool hasChanged, Func<int, bool> changed, Func<int, bool> starting)
    {
        var (looks, told) = (0, new List<bool>());
        await ScreenWait.UntilSettledAsync(askedMs, hasChanged, isLookNext: true, () => changed(++looks), () => starting(looks), () => false, CancellationToken.None, told.Add);
        return told;
    }

    [Fact]
    public async Task WhoeverReadsMeanwhile_IsToldOfEachChange_AndWhenItStandsStill() =>
        Assert.Equal([true, true, false], (await Told(3000, hasChanged: true, look => look <= 2, _ => false)).Take(3));

    [Fact]
    public async Task WhileAProgramIsStarting_ThereIsNothingToRead() =>
        Assert.All(await Told(700, hasChanged: true, _ => false, _ => true), Assert.True);

    [Fact]
    public async Task WhereNothingHasChangedYet_ItIsNotReadAtOnce()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        long? first = null;
        await ScreenWait.UntilSettledAsync(3000, hasChanged: false, isLookNext: true, () => false, () => false, () => false, CancellationToken.None, _ => first ??= clock.ElapsedMilliseconds);
        Assert.True(first is null or >= 240, $"{first}");
    }
}
