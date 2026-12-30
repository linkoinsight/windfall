using Windfall.Core.Languages;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>What is serious is said yes to with a number that only whoever sees the question knows.</summary>
public sealed class SaidNumberTests
{
    private static SaidNumber In(params string[] languages) => new(languages.Select(SpelledNumbers.In));

    [Theory]
    [InlineData("47", 47, null)]
    [InlineData("Forty-seven.", 47, null)]
    [InlineData("47, please.", 47, null)]
    [InlineData("No, 47.", 47, false)]
    [InlineData("No thanks, forty-seven.", 47, false)]
    [InlineData("Yes, forty seven.", 47)]
    [InlineData("Yes, 83!", 83)]
    [InlineData("Yes, delete it, sixty-two.", 62)]
    [InlineData("Delete it, 62, please.", 62)]
    [InlineData("Yes, forty.", 40)]
    [InlineData("yes", null)]
    [InlineData("", null)]
    [InlineData("Yes, one hundred forty-seven.", null)]
    [InlineData("Set the volume to 47.", null)]
    [InlineData("Remind me in forty-seven minutes.", null)]
    [InlineData("I said yes to all forty-seven of them.", null)]
    public void ItIsAnAnswerWithANumberInIt(string said, int? number, bool? yes = true) => Assert.Equal(number is { } n ? (yes, n) : null, In("en").In(said, "Delete it", ["en"]));

    [Fact]
    public void AYesThatIsOnlyPoliteInAnotherOfTheirLanguages_IsAYes() => Assert.Equal((true, 47), In("pl", "da").In("Tak, 47", null, ["pl", "da"]));

    [Theory]
    [InlineData("Delete 2 files, 63.", "Delete 2 files", "en")]
    [InlineData("Radera en fil, 63.", "Radera en fil", "sv")]
    [InlineData("Ja, radera en fil, sextiotre.", "Radera en fil", "sv")]
    public void TheButtonCanHaveANumberToo(string said, string button, string language) => Assert.Equal((true, 63), In(language, "en").In(said, button, [language, "en"]));

    [Theory]
    [InlineData("sv", "Ja, fyrtiosju.")]
    [InlineData("sv", "Ja, fyrtio sju.")]
    [InlineData("de", "Ja, siebenundvierzig.")]
    [InlineData("fr", "Oui, quarante-sept.")]
    [InlineData("es", "Sí, cuarenta y siete.")]
    [InlineData("it", "Sì, quarantasette.")]
    [InlineData("pl", "Tak, czterdzieści siedem.")]
    [InlineData("da", "Ja, syvogfyrre.")]
    [InlineData("fi", "Kyllä, neljäkymmentäseitsemän.")]
    [InlineData("uk", "Так, сорок сім.")]
    [InlineData("nl", "Ja, zevenenveertig.")]
    [InlineData("el", "Ναι, σαράντα επτά.")]
    public void WindowsKnowsHowItIsSaid(string language, string said) => Assert.Equal((true, 47), In(language, "en").In(said, null, [language, "en"]));

    [Fact]
    public void EveryNumberThatIsShown_IsKnownAgain_InEveryLanguage()
    {
        foreach (var language in Goodbyes.Lists.Keys)
        {
            var numbers = In(language);
            for (var n = 21; n < 100; n++)
            {
                var word = SpelledNumbers.In(language)(n);
                Assert.True(word is not null && word.All(c => !char.IsDigit(c)), $"{language}: {word}");
                Assert.Equal((null, n), numbers.In(word, null, [language]));
            }
        }
    }

    [Fact]
    public void ItIsNotOneThatIsEasilyMisheard_NorOneThatStandsInTheQuestion_NorTheLastOne()
    {
        var shown = Enumerable.Range(0, 72).Select(n => new SaidNumber([], "Pay 47 kr?", last: 52, pick: _ => Math.Min(n, _ - 1)).Number).Distinct().ToArray();
        Assert.DoesNotContain(47, shown);
        Assert.DoesNotContain(52, shown);
        Assert.All(shown, n => Assert.True(n is > 20 and < 100 && n % 10 != 0 && n % 11 != 0, $"{n}"));
        Assert.True(shown.Length > 60);
    }
}
