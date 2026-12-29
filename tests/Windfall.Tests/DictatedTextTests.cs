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
    // As it is written down when somebody says it without a pause, or with one.
    [InlineData("en", "Hi Emma. Um, thanks for the photos. I'll bring the cake on Saturday Scratch that. I'll bring the cake on Sunday.", "Hi Emma. Thanks for the photos. I'll bring the cake on Sunday.")]
    [InlineData("en", "Hi Emma, um, thanks for the photos. I'll bring the cake on Saturday, scratch that on Sunday.", "Hi Emma, thanks for the photos. I'll bring the cake on Sunday.")]
    [InlineData("en", "I'll bring the cake on Saturday, scratch that, uh, on Sunday, and the plates.", "I'll bring the cake on Sunday, and the plates.")]
    [InlineData("en", "I'm at home on Monday and on Tuesday, scratch that, on Wednesday.", "I'm at home on Monday and on Wednesday.")]
    // Without a single comma, as it was written down on 28 December.
    [InlineData("en", "Um, I'll bring the cake on Saturday scratch that on Sunday.", "I'll bring the cake on Sunday.")]
    [InlineData("en", "I'll bring the cake on Saturday scratch that, on Sunday.", "I'll bring the cake on Sunday.")]
    [InlineData("en", "Hi Emma. Let's meet at half past five scratch that at six.", "Hi Emma. Let's meet at six.")]
    [InlineData("en", "Send it to Anna scratch that to Emma and tell her.", "Send it to Emma and tell her.")]
    [InlineData("en", "I'm going with Emily scratch that with Emma.", "I'm going with Emma.")]
    [InlineData("en", "Let's meet in May scratch that in June.", "Let's meet in June.")]
    [InlineData("en", "Let's meet at five o'clock um scratch that at 6:30, and bring a cake.", "Let's meet at 6:30, and bring a cake.")]
    [InlineData("en", "On Monday scratch that on Tuesday I'm in town.", "On Tuesday I'm in town.")]
    [InlineData("en", "Um, at five scratch that at six.", "At six.")]
    [InlineData("en", "Meet at five, scratch that, at six, scratch that, at seven.", "Meet at seven.")]
    [InlineData("en", "Meet at five. Um, scratch that. Meet at six.", "Meet at six.")]
    [InlineData("en", "Meet at five. Scratch that, uh. Meet at six.", "Meet at six.")]
    [InlineData("en", "Meet at five. Scratch that uh.", "")]
    [InlineData("en", "One. Two. Scratch that. Scratch that. Three.", "Three.")]
    [InlineData("en", "I have to call a friend. Scratch that. Um, a client is waiting.", "A client is waiting.")]
    // Said anew from the beginning, and written down without anything after "scratch that", as it was on 29 December.
    [InlineData("en", "Hi Emma. Thanks for the photos. I'll bring the cake on Saturday Scratch that I'll bring the cake on Sunday.", "Hi Emma. Thanks for the photos. I'll bring the cake on Sunday.")]
    [InlineData("en", "Hi Emma, um, thanks for the photos. I'll bring the cake on Saturday. Scratch that I'll bring the cake on Sunday.", "Hi Emma, thanks for the photos. I'll bring the cake on Sunday.")]
    [InlineData("en", "I'll bring the cake on Saturday scratch that I’ll bring the cake on Sunday.", "I’ll bring the cake on Sunday.")]
    [InlineData("en", "I'll bring the cake on Saturday scratch that, I'll bring the cake on Sunday.", "I'll bring the cake on Sunday.")]
    [InlineData("en", "Meet at five scratch that meet at six.", "Meet at six.")]
    [InlineData("en", "I gave it to Tom, scratch that I gave it to Emma.", "I gave it to Emma.")]
    [InlineData("en", "I'll send you the report. Scratch that I'll send you the invoice.", "I'll send you the invoice.")]
    [InlineData("sv", "Vi ses klockan fem. Stryk det vi ses klockan sex.", "Vi ses klockan sex.")]
    // The whole sentence goes, also what stood before the words that are said again: it can have been a no.
    [InlineData("en", "Sorry, I can't meet at five. Scratch that. Meet at six.", "Meet at six.")]
    [InlineData("en", "Don't tell them we are leaving on Friday. Scratch that. We are leaving on Saturday.", "We are leaving on Saturday.")]
    [InlineData("fr", "On se voit à cinq heures. Efface ça ! On se voit à six heures.", "On se voit à six heures.")]
    [InlineData("sv", "Vi ses klockan fem. Stryk det där. Vi ses klockan sex.", "Vi ses klockan sex.")]
    [InlineData("sv", "Jag tar med tårtan på lördag, stryk det, på söndag.", "Jag tar med tårtan på söndag.")]
    [InlineData("de", "Ich bringe den Kuchen am Samstag, streich das, am Sonntag.", "Ich bringe den Kuchen am Sonntag.")]
    [InlineData("en", "Hello. Um. The world.", "Hello. The world.")]
    [InlineData("en", "I want to to be there, and, and you too.", "I want to be there, and you too.")]
    [InlineData("sv", "Öh, jag jag kommer, eh, klockan fem.", "Jag kommer, klockan fem.")]
    [InlineData("sv", "Vi ses klockan fem. Stryk det. Vi ses klockan sex.", "Vi ses klockan sex.")]
    [InlineData("de", "Ich ich komme, ähm, um acht Uhr.", "Ich komme, um acht Uhr.")]
    [InlineData("fr", "Euh, je je viens demain.", "Je viens demain.")]
    public void WhatNobodyWouldHaveWritten_IsLeftOut(string language, string said, string written) => Assert.Equal(written, DictatedText.Tidy(said, language, [language]));

    [Theory]
    [InlineData("en", "I know that that is right, and he had had enough.")]
    [InlineData("en", "No, no, no. Very, very good.")]
    [InlineData("en", "Ah, I see. Take vitamin A a day after.")]
    [InlineData("en", "She works in the ER on Uhland Street.")]
    [InlineData("en", "Tell him to scratch that idea.")]
    [InlineData("en", "If it itches, scratch that spot gently.")]
    [InlineData("en", "If the clause is wrong, strike that clause from the contract.")]
    [InlineData("en", "I love the song Scratch That. It is old.")]
    // Somebody does it, and nothing parts it from what comes before.
    [InlineData("en", "He wanted to scratch that to make it smooth.")]
    [InlineData("en", "Can the cat scratch that? Can the dog?")]
    [InlineData("en", "Put it on the list and scratch that on the wall.")]
    [InlineData("en", "It was on the wall when they let the cat scratch that on Sunday.")]
    [InlineData("en", "A key can easily scratch that a lot.")]
    [InlineData("en", "Keys in your pocket scratch that in seconds.")]
    [InlineData("en", "In general cats scratch that in spring.")]
    [InlineData("en", "I told him to always scratch that to be safe.")]
    [InlineData("en", "If you talk to Anna scratch that to avoid confusion.")]
    [InlineData("en", "On Monday let Anna scratch that on Tuesday.")]
    [InlineData("en", "If we hear from Anna, I'll scratch that from Friday's agenda.")]
    [InlineData("en", "When it comes from Anna I’ll scratch that from Friday's agenda.")]
    [InlineData("en", "Have someone from legal strike that from the contract.")]
    [InlineData("en", "It's hard for me so I scratch that so Emma can see it.")]
    [InlineData("en", "Because cats scratch that, cats aren't allowed inside.")]
    [InlineData("en", "The ring doesn't scratch that, the band is smooth.")]
    [InlineData("en", "I hate when cats scratch that, I hate having to repaint.")]
    [InlineData("en", "I'll let the cat scratch that, I'll let the cat do what it wants.")]
    [InlineData("en", "I'll let the black cat scratch that I'll let the white cat in.")]
    [InlineData("en", "I know that you scratch that I know that you itch.")]
    [InlineData("en", "I saw Tom scratch that, I saw him do it.")]
    [InlineData("en", "I saw Tom scratch that, I saw Emma laugh.")]
    [InlineData("en", "Don't let Max scratch that, don't let him near the sofa.")]
    [InlineData("en", "Before you send the draft, strike that before you send the final version.")]
    [InlineData("de", "Wir sprechen darüber nach dem Termin, streich das nach dem Gespräch.")]
    [InlineData("sv", "Innan vi skickar in underlaget, stryk det innan vi skickar iväg mejlet.")]
    [InlineData("fr", "Avant de fermer le dossier, efface ça avant de fermer l'ordinateur.")]
    [InlineData("en", "If the clause is wrong strike that clause from the contract.")]
    [InlineData("sv", "Vi har fått stryk det har hänt förut.")]
    [InlineData("de", "Am besten streich das am Ende.")]
    [InlineData("es", "Por favor borra eso por mí.")]
    [InlineData("fr", "Un chiffon sec raye ça un peu.")]
    [InlineData("en", "Come at 5 p.m. or later, e.g. after dinner.")]
    [InlineData("en", "Log in in the morning.")]
    [InlineData("en", "It comes to, to be honest, the people I work with with regard to that.")]
    // Taken for English because nobody could tell.
    [InlineData("en", "Um acht Uhr.")]
    [InlineData("en", "Er hat Zeit.")]
    [InlineData("en", "Det er bra.")]
    [InlineData("en", "Quero um, por favor.")]
    [InlineData("de", "Das bin ich, ich komme. Ich mache zu zu viel.")]
    [InlineData("sv", "Det är jag, jag kommer. Jag tar en, en räcker. Slå på på måndag.")]
    [InlineData("nl", "Ik weet dat het het beste is.")]
    [InlineData("fr", "Il est là, la la la. Le discours de de Gaulle.")]
    [InlineData("it", "Sono io, io vengo.")]
    [InlineData("pt", "Quero um café e um bolo.")]
    [InlineData("de", "Er kommt um acht, um uns zu sehen.")]
    [InlineData("fr", "Nous nous voyons demain.")]
    [InlineData("sv", "Det är det det handlar om, om och om igen.")]
    [InlineData("ru", "Мы увидимся завтра.")]
    [InlineData("xx", "The the.")]
    [InlineData("en", "")]
    public void WhatCanBeMeant_IsLeftAsItWas(string language, string said) => Assert.Equal(said, DictatedText.Tidy(said, language, ["en", "de", "pt", "da"]));

    [Fact]
    public void ASoundThatIsAWordInAnotherLanguageOfTheirs_IsLeftOutOnlyOfWhatIsSurelyEnglish()
    {
        Assert.Equal("I think that we should go.", DictatedText.Tidy("I think that, um we should er go.", "en", ["en", "de"]).Replace(", we", " we"));
        Assert.Equal("We need apples, pears.", DictatedText.Tidy("We need apples um, pears.", "en", ["sv", "en"]));
        Assert.Equal("Jag ser er.", DictatedText.Tidy("Jag ser er.", "en", ["sv", "en"]));
        Assert.Equal("Green.", DictatedText.Tidy("Blue. Scratch that. Green.", "en", ["pt", "en"]));
        Assert.Equal("Green.", DictatedText.Tidy("Blue. Um, scratch that. Green.", "en", ["pt", "en"]));
        Assert.Equal("Green.", DictatedText.Tidy("Blue. Um scratch that. Green.", "en", ["de", "en"]));
        Assert.Equal("Meet at six.", DictatedText.Tidy("Meet at five. Er, scratch that. Meet at six.", "en", ["sv", "en"]));
        Assert.Equal("", DictatedText.Tidy("Meet at five. Scratch that, um.", "en", ["de", "en"]));
        Assert.Equal("I'm ready.", DictatedText.Tidy("Uh, I'm I'm ready.", "en", ["de", "en"]));
        Assert.Equal("Er is koffie.", DictatedText.Tidy("Er is koffie.", "en", ["nl", "en"]));
        Assert.Equal("Er.", DictatedText.Tidy("Er.", "en", ["de", "en"]));
        // As they stand in Windows.
        Assert.Equal("Um acht.", DictatedText.Tidy("Um acht.", "en", ["de-DE", "en-US"]));
        Assert.Equal("Jeg ser er.", DictatedText.Tidy("Jeg ser er.", "en", ["nb-NO", "en-GB"]));
    }

    [Fact]
    public void AfterAnAbbreviation_NothingGetsACapitalLetter() =>
        Assert.Equal("Come at 5 p.m. or later.", DictatedText.Tidy("Come um at 5 p.m. or later.", "en", ["en"]));
}
