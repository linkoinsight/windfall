using System.IO;
using Windfall.Audio.Stt;
using Windfall.Core.Languages;
using Xunit;

namespace Windfall.Tests;

/// <summary>English and one more language, each heard by the one that knows it.</summary>
public sealed class TwoLanguagesTests
{
    private const double Sure = -0.05, Unsure = -0.6;

    private sealed class Other(Func<float[], string> hears) : ISpeechRecognizer
    {
        public int Times;
        public bool IsGone;

        public string Recognize(float[] samples)
        {
            Interlocked.Increment(ref Times);
            return hears(samples);
        }

        public void Dispose() => IsGone = true;
    }

    private static HeardWords Heard(string text, double sureness, double surenessOfName = Unsure)
    {
        var words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        return new(text, [.. words.Select((w, i) => (" " + w, i < 2 && words[0] == "Hey" ? surenessOfName : sureness))]);
    }

    private static (TwoLanguagesRecognizer Both, Other Other) With(HeardWords english, string other = "Öppna anteckningar.")
    {
        var second = new Other(_ => other);
        return (new TwoLanguagesRecognizer(_ => english, () => second, () => new WakePhrase("Hey Windfall")), second);
    }

    private static float[] Seconds(double seconds) => new float[(int)(seconds * 16000)];

    [Theory]
    [InlineData("Open Notepad and write three lines about winter.", Sure, "Open Notepad and write three lines about winter.")]
    [InlineData("Up Nakaloton or Rech Naut.", Unsure, "Öppna anteckningar.")]
    [InlineData("Hey Windfall, open Notepad.", Sure, "Hey Windfall, open Notepad.")]           // The name is in no language, and it is never sure of it.
    [InlineData("Hey Windfall, up nakaloton.", Unsure, "Hey Windfall, Öppna anteckningar.")]
    [InlineData("Hey Windfall.", Unsure, "Hey Windfall.")]
    [InlineData("Stop.", -0.22, "Stop.")]                                                      // Stopping waits for nobody.
    public void WhatIsSaid_IsHeardByTheOneThatKnowsTheLanguage(string english, double sureness, string expected)
    {
        var (both, _) = With(Heard(english, sureness));
        using (both) Assert.Equal(expected, both.Recognize(Seconds(2), HeardFor.Use));
    }

    [Fact]
    public void TheName_IsNotSaidTwice()
    {
        var (both, _) = With(Heard("Hey Windfall, up nakaloton.", Unsure), "Hej vinna förr! Öppna anteckningar.");
        using (both) Assert.Equal("Hey Windfall, Öppna anteckningar.", both.Recognize(Seconds(2), HeardFor.Use));
    }

    [Fact]
    public void WhoSpokeEnglish_IsTakenToGoOnWithIt_WhenAWordCouldBeEither()
    {
        HeardWords english = Heard("Sure.", -0.18);
        using var both = new TwoLanguagesRecognizer(_ => english, () => new Other(_ => "Kör."), () => new WakePhrase("Hey Windfall"));
        Assert.Equal("Kör.", both.Recognize(Seconds(1), HeardFor.Use));
        english = Heard("Open Notepad.", Sure);
        both.Recognize(Seconds(1), HeardFor.Use);
        english = Heard("Sure.", -0.18);
        Assert.Equal("Sure.", both.Recognize(Seconds(1), HeardFor.Use));
    }

    /// <summary>"Family menu" was heard as "Family menyer", and then the routine of that name was not found.</summary>
    [Fact]
    public void WhatTheUserCallsSomething_IsHeardAsThat()
    {
        HeardWords english = Heard("Hey Windfall, family menu.", -0.22);
        var other = new Other(_ => "Family menyer.");
        using var both = new TwoLanguagesRecognizer(_ => english, () => other, () => new WakePhrase("Hey Windfall"), said => said.Trim('.').Equals("family menu", StringComparison.OrdinalIgnoreCase));
        Assert.Equal("Hey Windfall, family menu.", both.Recognize(Seconds(2), HeardFor.Show));
        Assert.Equal("Hey Windfall, family menu.", both.Recognize(Seconds(2), HeardFor.Use));
        Assert.Equal(0, other.Times);
        // It says nothing about the language of what comes next, whichever was spoken before.
        english = Heard("Sure.", -0.18);
        Assert.Equal("Family menyer.", both.Recognize(Seconds(1), HeardFor.Use));
        english = Heard("Open Notepad.", Sure);
        both.Recognize(Seconds(1), HeardFor.Use);
        english = Heard("Family menu.", -0.22);
        Assert.Equal("Family menu.", both.Recognize(Seconds(2), HeardFor.Use));
        english = Heard("Sure.", -0.18);
        Assert.Equal("Sure.", both.Recognize(Seconds(1), HeardFor.Use));
        // Another language can by chance be made into a name, but not with any sureness.
        english = Heard("Family menu.", Unsure);
        Assert.Equal("Family menyer.", both.Recognize(Seconds(2), HeardFor.Use));
    }

    [Fact]
    public void TalkInTheRoom_NeverWakesTheOtherOne()
    {
        var (both, other) = With(Heard("Up nakaloton.", Unsure));
        using (both) for (var i = 0; i < 20; i++) Assert.Equal("Up nakaloton.", both.Recognize(Seconds(2), HeardFor.WakePhrase));
        Assert.Equal(0, other.Times);
    }

    [Fact]
    public async Task WhileSomebodySpeaks_NonsenseIsNotShown_AndTheRightWordsComeNowAndThen()
    {
        var (both, other) = With(Heard("Up nakaloton or rech.", Unsure), "Öppna kalkylatorn");
        using var _ = both;
        // It is not waited for.
        Assert.Equal(string.Empty, both.Recognize(Seconds(2.5), HeardFor.Show));
        both.GetReady();
        // It takes the time it takes to open, and until then there is nothing to show.
        var shown = string.Empty;
        for (var i = 0; i < 500 && shown.Length == 0; i++)
        {
            await Task.Delay(10);
            shown = both.Recognize(Seconds(2.5), HeardFor.Show);
        }
        Assert.Equal("Öppna kalkylatorn", shown);
        for (var s = 2.6; s < 4.4; s += 0.3) Assert.Equal("Öppna kalkylatorn", both.Recognize(Seconds(s), HeardFor.Show));
        Assert.Equal(1, other.Times);
        both.Recognize(Seconds(4.6), HeardFor.Show);
        Assert.Equal(2, other.Times);
        // The next sentence begins with nothing.
        Assert.Equal(string.Empty, both.Recognize(Seconds(0.5), HeardFor.Show));
        Assert.Equal(string.Empty, both.Recognize(Seconds(1), HeardFor.Show));
        Assert.Equal(2, other.Times);
    }

    [Fact]
    public void WhenTheOtherOneCannotBeOpened_TheEnglishOneStillHears()
    {
        using var both = new TwoLanguagesRecognizer(_ => Heard("Up nakaloton.", Unsure), () => throw new IOException("gone"), () => new WakePhrase("Hey Windfall"));
        Assert.Equal("Up nakaloton.", both.Recognize(Seconds(1), HeardFor.Use));
        Assert.Equal("Up nakaloton.", both.Recognize(Seconds(1), HeardFor.Use));
    }

    [Fact]
    public async Task WhenItIsNoLongerNeeded_BothAreGone()
    {
        var (both, other) = With(Heard("Up nakaloton.", Unsure));
        both.Recognize(Seconds(1), HeardFor.Use);
        both.Dispose();
        for (var i = 0; i < 50 && !other.IsGone; i++) await Task.Delay(20);
        Assert.True(other.IsGone);
    }
}
