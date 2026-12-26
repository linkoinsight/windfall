using Windfall.Core.Languages;
using Xunit;

namespace Windfall.Tests;

/// <summary>What is dictated is written without what nobody would have written, and nothing that can be meant is touched.</summary>
public sealed class DictatedTextTests
{
    [Theory]
    [InlineData("en", "Um, hello Anna.", "Hello Anna.")]
    [InlineData("en", "I think, um, we should go.", "I think, we should go.")]
    [InlineData("en", "We need apples, uh, pears and uh milk.", "We need apples, pears and milk.")]
    [InlineData("en", "We need apples um, pears.", "We need apples, pears.")]
    [InlineData("en", "That is it. Um, see you.", "That is it. See you.")]
    [InlineData("en", "That is it, um.", "That is it.")]
    [InlineData("en", "Um, uh, yes.", "Yes.")]
    [InlineData("en", "um", "")]
    [InlineData("en", "Um. Uh.", "")]
    [InlineData("en", "I I think the the train is late.", "I think the train is late.")]
    [InlineData("en", "I, I think it's it's fine.", "I think it's fine.")]
    [InlineData("en", "The the train.", "The train.")]
    [InlineData("en", "Meet at five. Scratch that. Meet at six.", "Meet at six.")]
    [InlineData("en", "Dear Anna. Meet at five, scratch that, meet at six.", "Dear Anna. Meet at six.")]
    [InlineData("en", "Meet at five. Scratch that.", "")]
    [InlineData("sv", "Öh, jag jag kommer, eh, klockan fem.", "Jag kommer, klockan fem.")]
    [InlineData("sv", "Vi ses klockan fem. Stryk det. Vi ses klockan sex.", "Vi ses klockan sex.")]
    [InlineData("de", "Ich ich komme, ähm, um acht Uhr.", "Ich komme, um acht Uhr.")]
    [InlineData("fr", "Euh, je je viens demain.", "Je viens demain.")]
    public void WhatNobodyWouldHaveWritten_IsLeftOut(string language, string said, string written) => Assert.Equal(written, DictatedText.Tidy(said, language));

    [Theory]
    [InlineData("en", "I know that that is right, and he had had enough.")]
    [InlineData("en", "No, no, no. Very, very good.")]
    [InlineData("en", "Ah, I see. Take vitamin A a day after.")]
    [InlineData("en", "She works in the ER on Uhland Street.")]
    [InlineData("en", "Tell him to scratch that idea.")]
    [InlineData("en", "Come at 5 p.m. or later, e.g. after dinner.")]
    [InlineData("en", "Log in in the morning.")]
    [InlineData("pt", "Quero um café e um bolo.")]
    [InlineData("de", "Er kommt um acht, um uns zu sehen.")]
    [InlineData("fr", "Nous nous voyons demain.")]
    [InlineData("sv", "Det är det det handlar om, om och om igen.")]
    [InlineData("ru", "Мы увидимся завтра.")]
    [InlineData("xx", "The the.")]
    [InlineData("en", "")]
    public void WhatCanBeMeant_IsLeftAsItWas(string language, string said) => Assert.Equal(said, DictatedText.Tidy(said, language));

    [Fact]
    public void AfterAnAbbreviation_NothingGetsACapitalLetter() =>
        Assert.Equal("Come at 5 p.m. or later.", DictatedText.Tidy("Come um at 5 p.m. or later.", "en"));
}
