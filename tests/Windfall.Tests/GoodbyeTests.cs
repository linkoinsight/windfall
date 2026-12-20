using System.Text.Json;
using Windfall.Core.Languages;
using Xunit;

namespace Windfall.Tests;

public sealed class GoodbyeTests
{
    [Theory]
    // As they were said to it, and passed on to the assistant.
    [InlineData("Tack det var bra så.", Goodbye.Farewell)]
    [InlineData("Okej, tack det allt.", Goodbye.Thanks)]
    [InlineData("Tack.", Goodbye.Thanks)]
    [InlineData("Tack så mycket för hjälpen!", Goodbye.Thanks)]
    [InlineData("Nej tack, det är bra.", Goodbye.Thanks)]
    [InlineData("Nej, det är bra.", Goodbye.Thanks)]
    [InlineData("Okej, tack, det var allt för idag, hej då!", Goodbye.Farewell)]
    [InlineData("Perfekt, tack", Goodbye.Thanks)]
    [InlineData("Okay, thank you, that's it.", Goodbye.Thanks)]
    [InlineData("No thanks, I'm good.", Goodbye.Thanks)]
    [InlineData("Super, danke, das war's.", Goodbye.Farewell)]
    [InlineData("Non merci, c'est bon.", Goodbye.Thanks)]
    [InlineData("Vale, gracias, nada más.", Goodbye.Thanks)]
    [InlineData("Спасибо, больше ничего.", Goodbye.Thanks)]
    [InlineData("Dziękuję, to wszystko.", Goodbye.Farewell)]
    // Praise, an answer or a request.
    [InlineData("Det är bra.", Goodbye.None)]
    [InlineData("Ja tack.", Goodbye.None)]
    [InlineData("Det var jättebra!", Goodbye.None)]
    [InlineData("Nej.", Goodbye.None)]
    [InlineData("Okej.", Goodbye.None)]
    [InlineData("Great, that's perfect.", Goodbye.None)]
    [InlineData("Tack, öppna Spotify.", Goodbye.None)]
    [InlineData("Tack, kan du svara honom också?", Goodbye.None)]
    [InlineData("Skriv tack för hjälpen", Goodbye.None)]
    [InlineData("Yes please", Goodbye.None)]
    [InlineData("", Goodbye.None)]
    public void BeingDone_IsUnderstoodTheWayItIsSaid(string said, Goodbye meant) => Assert.Equal(meant, Goodbyes.Read(said));

    [Fact]
    public void EveryLanguageItHears_HasItsThanks()
    {
        Assert.Equal(SpokenCommands.Languages.Order(), Goodbyes.Languages.Order());
        using var doc = JsonDocument.Parse(typeof(Goodbyes).Assembly.GetManifestResourceStream("goodbyes.json")!);
        foreach (var language in doc.RootElement.EnumerateObject())
        {
            foreach (var phrase in language.Value.GetProperty("thanks").EnumerateArray())
                Assert.True(Goodbyes.Read(phrase.GetString()) == Goodbye.Thanks, $"{language.Name}: {phrase}");
            var thanks = language.Value.GetProperty("thanks")[0].GetString();
            foreach (var phrase in language.Value.GetProperty("enough").EnumerateArray())
                Assert.True(Goodbyes.Read($"{thanks}, {phrase}") != Goodbye.None, $"{language.Name}: {thanks}, {phrase}");
            // On their own these can be about anything. None of them is also an order.
            foreach (var kind in new[] { "thanks", "fine", "enough" })
                foreach (var phrase in language.Value.GetProperty(kind).EnumerateArray())
                    Assert.True(SpokenCommands.ToEnglish(phrase.GetString()) is null && SpokenCommands.Meaning(phrase.GetString(), strict: true) != SpokenCommands.Stop, $"{language.Name}: {phrase} is also a command");
        }
    }

    [Theory]
    [InlineData("Vill du att jag skickar det?", true)]
    [InlineData("Ska jag lägga den i varukorgen? Säg bara till.", true)]
    [InlineData("Θέλετε να συνεχίσω;", true)]
    [InlineData("Klart.", false)]
    [InlineData("Frågan «Var är den?» står i mejlet. Den kom i går från någon som inte har skrivit förut och väntar på svar.", false)]
    [InlineData("", false)]
    public void AQuestionAtTheEnd_IsSeen(string answer, bool asks) => Assert.Equal(asks, Questions.IsAsked(answer));
}
