using Windfall.Native.Input;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>A text is typed with the keys of the keyboard, and what comes out garbled is not called fine.</summary>
public sealed class KeyWriterTests
{
    private static readonly nint Layout = NativeMethods.GetKeyboardLayout(0);

    [Fact]
    public void LettersDigitsAndSpace_HaveAKeyOfTheirOwn()
    {
        foreach (var ch in "Snow falls softly 2026")
        {
            var key = KeyWriter.KeyFor(ch, Layout, false);
            Assert.NotNull(key);
            Assert.Equal(char.IsUpper(ch), key.Value.Shift);
        }
    }

    [Fact]
    public void WithCapsLockOn_TheSameLettersComeOut()
    {
        var big = KeyWriter.KeyFor('S', Layout, true);
        var small = KeyWriter.KeyFor('s', Layout, true);
        Assert.False(big!.Value.Shift);
        Assert.True(small!.Value.Shift);
        Assert.Equal(big.Value.Vk, small.Value.Vk);
    }

    [Theory]
    [InlineData('\u4F60')]
    [InlineData('\u0416')]
    [InlineData('\uD83D')]
    [InlineData('\n')]
    public void WhatIsNotOnTheKeyboard_HasNoKey(char ch)
    {
        // The Russian letter has a key on a Russian keyboard.
        if (ch == '\u0416' && (Layout.ToInt64() & 0x3FF) == 0x19) return;
        Assert.Null(KeyWriter.KeyFor(ch, Layout, false));
    }

    [Fact]
    public void WithoutAKeyboard_NothingHasAKey() => Assert.Null(KeyWriter.KeyFor('a', nint.Zero, false));

    [Fact]
    public void GarbledText_IsSeenAsGarbled()
    {
        const string typed = "Snowfallssoftlyoverthequiettown";
        Assert.InRange(KeyWriter.CameThrough("", "Snowsssssoooooovvvveeetttttttow", typed)!.Value, 0, 0.7);
        Assert.InRange(KeyWriter.CameThrough("Before.After.", "Before.Snowsssssoooooovvvveeetttttttow" + "After.", typed)!.Value, 0, 0.7);
    }

    [Fact]
    public void ALetterThatTheProgramCorrected_IsNoGarble() =>
        Assert.InRange(KeyWriter.CameThrough("", "Theyreceivedthe\u201Cletter\u201D", "Theyrecievedthe\"letter\"")!.Value, 0.9, 1);

    [Theory]
    [InlineData("", "\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022", "Snowfallssof")]
    [InlineData("", "Something else altogether that is a good deal longer", "Snowfallssof")]
    [InlineData("", "abc", "Snowfallssof")]
    [InlineData("", "1,000", "1000")]
    public void WhateverElseHasHappened_IsNotJudged(string before, string now, string typed) =>
        Assert.Null(KeyWriter.CameThrough(before, now, typed));
}
