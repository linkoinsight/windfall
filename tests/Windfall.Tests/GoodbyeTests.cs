using System.Text.Json;
using Windfall.Core.Languages;
using Xunit;

namespace Windfall.Tests;

public sealed class GoodbyeTests
{
    [Theory]
    // As they were said to it, and passed on to the assistant.
    [InlineData("Tack det var bra så.", Goodbye.Done)]
    [InlineData("Okej, tack det allt.", Goodbye.Thanks)]
    [InlineData("Tack.", Goodbye.Thanks)]
    [InlineData("Tack så mycket för hjälpen!", Goodbye.Thanks)]
    [InlineData("Perfekt, tack", Goodbye.Thanks)]
    [InlineData("Det är allt.", Goodbye.Done)]
    [InlineData("Inget mer, tack.", Goodbye.Done)]
    [InlineData("Nej tack, det är bra.", Goodbye.Declined)]
    [InlineData("Nej, det är bra.", Goodbye.Declined)]
    [InlineData("Nej tack.", Goodbye.Declined)]
    [InlineData("Okej, tack, det var allt för idag, hej då!", Goodbye.Farewell)]
    [InlineData("Danke, auf Wiedersehen.", Goodbye.Farewell)]
    [InlineData("Nej, det räcker.", Goodbye.Declined)]
    [InlineData("No, nothing more.", Goodbye.Declined)]
    [InlineData("Okay, thank you, that's it.", Goodbye.Thanks)]
    [InlineData("No thanks, I'm good.", Goodbye.Declined)]
    [InlineData("Super, danke, das war's.", Goodbye.Done)]
    [InlineData("Non merci, c'est bon.", Goodbye.Declined)]
    [InlineData("Vale, gracias, nada más.", Goodbye.Done)]
    [InlineData("Спасибо, больше ничего.", Goodbye.Done)]
    [InlineData("Dziękuję, to wszystko.", Goodbye.Done)]
    [InlineData("Nej tak.", Goodbye.Declined)]
    [InlineData("Mange tak", Goodbye.Thanks)]
    [InlineData("Tak, det er fint.", Goodbye.Thanks)]
    // Praise, a yes, a hello or a request.
    [InlineData("Det är bra.", Goodbye.None)]
    [InlineData("Ja tack.", Goodbye.None)]
    [InlineData("Det var jättebra!", Goodbye.None)]
    [InlineData("Nej.", Goodbye.None)]
    [InlineData("Okej.", Goodbye.None)]
    [InlineData("Great, that's perfect.", Goodbye.None)]
    [InlineData("Okay, that's fine.", Goodbye.None)]
    [InlineData("OK, dat is goed.", Goodbye.None)]
    [InlineData("Passt, super.", Goodbye.None)]
    [InlineData("Okei, olen valmis.", Goodbye.None)]
    [InlineData("Нет, все.", Goodbye.None)]
    [InlineData("Hej!", Goodbye.None)]
    [InlineData("Moikka!", Goodbye.None)]
    [InlineData("Ċaw!", Goodbye.None)]
    [InlineData("Tack, öppna Spotify.", Goodbye.None)]
    [InlineData("Tack, kan du svara honom också?", Goodbye.None)]
    [InlineData("Skriv tack för hjälpen", Goodbye.None)]
    [InlineData("Yes please", Goodbye.None)]
    [InlineData("", Goodbye.None)]
    // Yes in one language, and something else in another.
    [InlineData("Tak.", Goodbye.None)]
    [InlineData("Tak, tak.", Goodbye.None)]
    [InlineData("OK, tak.", Goodbye.None)]
    [InlineData("Tak, super!", Goodbye.None)]
    [InlineData("Tak, dobrze.", Goodbye.None)]
    [InlineData("Da, e bine.", Goodbye.None)]
    [InlineData("Da, dobro je.", Goodbye.None)]
    public void BeingDone_IsUnderstoodTheWayItIsSaid(string said, Goodbye meant) => Assert.Equal(meant, Goodbyes.Read(said));

    [Theory]
    [InlineData("super super super super super super super super super super super hello")]
    [InlineData("dobre dobre dobre dobre dobre dobre dobre dobre dobre dobre dobre tak")]
    public void WordsHeardOverAndOver_DoNotHoldItUp(string said)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        for (var i = 0; i < 20; i++) Goodbyes.Read(said);
        Assert.True(clock.ElapsedMilliseconds < 2000, $"{clock.ElapsedMilliseconds} ms");
    }

    [Fact]
    public void EveryLanguageItHears_HasItsThanks()
    {
        Assert.Equal(SpokenCommands.Languages.Order(), Goodbyes.Languages.Order());
        using var doc = JsonDocument.Parse(typeof(Goodbyes).Assembly.GetManifestResourceStream("goodbyes.json")!);
        foreach (var language in doc.RootElement.EnumerateObject())
        {
            string[] Of(string kind) => [.. language.Value.GetProperty(kind).EnumerateArray().Select(p => p.GetString()!)];
            foreach (var phrase in Of("thanks").Where(p => p != "tak"))
                Assert.True(Goodbyes.Read(phrase) == Goodbye.Thanks, $"{language.Name}: {phrase}");
            foreach (var phrase in Of("enough"))
            {
                Assert.True(Goodbyes.Read($"{Of("thanks")[0]}, {phrase}") is Goodbye.Thanks or Goodbye.Declined or Goodbye.Done, $"{language.Name}: {Of("thanks")[0]}, {phrase}");
                Assert.True(Goodbyes.Read($"{Of("no")[0]}, {phrase}") == Goodbye.Declined, $"{language.Name}: {Of("no")[0]}, {phrase}");
            }
            // On their own these can be about anything. None of them is also an order.
            foreach (var phrase in new[] { "no", "fine", "enough" }.SelectMany(Of))
            {
                Assert.True(Goodbyes.Read(phrase) == Goodbye.None, $"{language.Name}: {phrase}");
                Assert.True(Goodbyes.Read($"ok, {phrase}") == Goodbye.None, $"{language.Name}: ok, {phrase}");
            }
            foreach (var phrase in new[] { "thanks", "no", "fine", "enough" }.SelectMany(Of))
                Assert.True(SpokenCommands.ToEnglish(phrase) is null && SpokenCommands.Meaning(phrase, strict: true) != SpokenCommands.Stop, $"{language.Name}: {phrase} is also a command");
        }
    }

    [Theory]
    [InlineData("Vill du att jag skickar det?", true)]
    [InlineData("Ska jag lägga den i varukorgen? Säg bara till.", true)]
    [InlineData("Θέλετε να συνεχίσω; Πείτε μου.", true)]
    [InlineData("Να ανοίξω το Word;", true)]
    [InlineData("Ska jag **skicka det?**", true)]
    [InlineData("Sidan är öppen: https://example.com/?sida=2", false)]
    [InlineData("Klart.", false)]
    [InlineData("int total = 0;", false)]
    [InlineData("Frågan «Var är den?» står i mejlet. Den kom i går från någon som inte har skrivit förut och väntar på svar.", false)]
    [InlineData("", false)]
    public void AQuestionAtTheEnd_IsSeen(string answer, bool asks) => Assert.Equal(asks, Questions.IsAsked(answer));
}
