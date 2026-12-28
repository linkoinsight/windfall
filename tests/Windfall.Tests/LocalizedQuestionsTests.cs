using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Daemon.UI;
using Xunit;

namespace Windfall.Tests;

// Two windows cannot be built by two threads at the same time.
[Collection("RealWindow")]
public sealed class LocalizedQuestionsTests
{
    private static readonly WindowInfo Mail = new(1, "Hello Anna - Outlook", "outlook", 10, new ScreenRect(0, 0, 800, 600), true, false, false, false);
    private static readonly WindowInfo Shop = new(2, "Checkout - example.com", "msedge", 11, new ScreenRect(0, 0, 800, 600), true, false, false, false);

    private static UiElementNode Button(string name) =>
        new(7, "Button", name, null, null, new ScreenRect(0, 0, 80, 24), true, true, false, false, 1, null, UiaCapabilities.Invoke);

    [Fact]
    public void EverySpokenLanguage_HasACompleteQuestionPack()
    {
        var expected = SpokenCommands.Languages.OrderBy(l => l).ToArray();
        Assert.Equal(expected, QuestionWords.Languages.OrderBy(l => l).ToArray());
        Assert.Equal(expected, SpokenLanguage.Languages.OrderBy(l => l).ToArray());

        var english = QuestionWords.English;
        foreach (var lang in expected)
        {
            var pack = QuestionWords.For(lang);
            Assert.False(string.IsNullOrWhiteSpace(pack.Cancel), lang);
            Assert.Contains("{0}", pack.CancelIn);
            Assert.Contains("{0}", pack.InPlace);
            Assert.Contains("{0}", pack.OnSite);
            Assert.False(string.IsNullOrWhiteSpace(pack.ThisProgram), lang);

            Assert.Equal(english.OutsideWhy.Keys.OrderBy(k => k), pack.OutsideWhy.Keys.OrderBy(k => k));
            Assert.Equal(english.Why.Keys.OrderBy(k => k), pack.Why.Keys.OrderBy(k => k));

            foreach (var (key, template) in pack.OutsideWhy)
            {
                Assert.False(string.IsNullOrWhiteSpace(template), $"{lang}.outsideWhy.{key}");
                Assert.Contains("Claude", QuestionWords.Format(template, "Claude"));
            }

            foreach (var (key, template) in pack.Why)
            {
                Assert.False(string.IsNullOrWhiteSpace(template), $"{lang}.why.{key}");
                // Every template formats cleanly whether it takes 0, 1 or 2 arguments.
                _ = QuestionWords.Format(template, "A", "B");
            }

            // All step kinds and outside step kinds format without throwing.
            foreach (var kind in Enum.GetValues<ActionKind>())
            {
                var step = new ActionStep(kind, ElementId: 7, TargetName: "Delete", Text: "hello", Keys: "Ctrl+Enter", AppOrTitle: "cmd.exe", Snap: WindowSnapPosition.Minimize);
                var q = PlainWords.Ask(step, Button("Delete"), Mail, new RiskDecision(RiskTier.Destructive, false, false, true, "This may cost you money."), lang);
                Assert.False(string.IsNullOrWhiteSpace(q.Text), $"{lang}.{kind}");
                Assert.False(string.IsNullOrWhiteSpace(q.Why), $"{lang}.{kind}");
                Assert.False(string.IsNullOrWhiteSpace(q.Yes), $"{lang}.{kind}");
                Assert.Equal(pack.Cancel, q.Cancel);
                Assert.Equal(pack.CancelIn, q.CancelIn);
            }

            if (lang != "en")
            {
                Assert.NotEqual(english.Cancel, pack.Cancel);
                Assert.NotEqual(english.Ask.RunCommand, pack.Ask.RunCommand);
                Assert.NotEqual(english.Why["money"], pack.Why["money"]);
            }
        }
    }

    [Theory]
    [InlineData("Send this email to Anna please", "en")]
    [InlineData("Skicka mejlet till Anna och ta bort utkastet", "sv")]
    [InlineData("Kan du åpne filen og lagre meldingen for meg", "no")]
    [InlineData("Vil du åbne filen og gemme beskeden for mig", "da")]
    [InlineData("Voitko avata tiedoston ja lähettää viestin", "fi")]
    [InlineData("Bitte öffne die Datei und sende die Nachricht", "de")]
    [InlineData("Kun je het bestand openen en het bericht versturen alsjeblieft", "nl")]
    [InlineData("Peux-tu ouvrir le fichier et envoyer le message s'il te plaît", "fr")]
    [InlineData("Por favor abre el archivo y envía el mensaje", "es")]
    [InlineData("Pode abrir o ficheiro e enviar a mensagem por favor", "pt")]
    [InlineData("Per favore apri il file e invia il messaggio", "it")]
    [InlineData("Te rog deschide fișierul și trimite mesajul", "ro")]
    [InlineData("Proszę otwórz plik i wyślij wiadomość", "pl")]
    [InlineData("Prosím otevři soubor a pošli zprávu", "cs")]
    [InlineData("Prosím otvor súbor a pošli správu alebo ju ulož", "sk")]
    [InlineData("Kérlek nyisd meg a fájlt és küldd el az üzenetet", "hu")]
    [InlineData("Molim te otvori datoteku i pošalji poruku", "hr")]
    [InlineData("Prosim odpri datoteko in pošlji sporočilo", "sl")]
    [InlineData("Моля отвори файла и изпрати съобщението", "bg")]
    [InlineData("Παρακαλώ άνοιξε το αρχείο και στείλε το μήνυμα", "el")]
    [InlineData("Palun ava fail ja saada kiri", "et")]
    [InlineData("Lūdzu atver failu un nosūti ziņojumu", "lv")]
    [InlineData("Prašau atidaryk failą ir išsiųsk laišką", "lt")]
    [InlineData("Пожалуйста открой файл и отправь письмо", "ru")]
    [InlineData("Будь ласка відкрий файл і надішли лист", "uk")]
    [InlineData("Jekk jogħġbok iftaħ il-fajl u ibgħat il-messaġġ", "mt")]
    public void SpokenLanguage_DetectsAllTwentySixLanguages(string spoken, string expected)
    {
        var fallback = expected == "en" ? "sv" : "en";
        Assert.Equal(expected, SpokenLanguage.Detect(spoken, fallback));
    }

    [Fact]
    public void SpokenLanguage_KeepsPreviousLanguage_WhenWordsAreNeutralOrEmpty()
    {
        Assert.Equal("sv", SpokenLanguage.Detect("Spotify", "sv"));
        // Words that Dutch has as well.
        foreach (var said in new[] { "How is it going?", "Open Calculator", "Open Notepad and write three lines about winter", "What is on in Berlin", "Stop", "Print" })
            Assert.Equal("en", SpokenLanguage.Detect(said, "en", ["en-US", "sv-SE"]));
        Assert.Equal("sv", SpokenLanguage.Detect("Öppna Excel", "en", ["en-US", "sv-SE"]));
        Assert.Equal("sv", SpokenLanguage.Detect("Ja tack", "sv", ["en-US", "sv-SE"]));
        Assert.Equal("nl", SpokenLanguage.Detect("Kun je het bestand voor mij verwijderen alsjeblieft", "en", ["en-US", "sv-SE"]));
        Assert.Equal("de", SpokenLanguage.Detect("Excel 2026", "de"));
        Assert.Equal("fr", SpokenLanguage.Detect("   ", "fr"));
        Assert.Equal("pl", SpokenLanguage.Detect(null, "pl"));
    }

    [Fact]
    public void SpokenLanguage_NormalizesCulturesIncludingNorwegianVariants()
    {
        Assert.Equal("no", SpokenLanguage.FromCulture(CultureInfo.GetCultureInfo("nb-NO")));
        Assert.Equal("no", SpokenLanguage.FromCulture(CultureInfo.GetCultureInfo("nn-NO")));
        Assert.Equal("sv", SpokenLanguage.FromCulture(CultureInfo.GetCultureInfo("sv-SE")));
        Assert.Equal("de", SpokenLanguage.Normalize("de-AT"));
        Assert.Equal("en", SpokenLanguage.Normalize("ja-JP"));
    }

    [Fact]
    public void PlainWords_LocalizesQuestionTitleButtonsAndReasons()
    {
        var step = new ActionStep(ActionKind.InvokeOrClickId, ElementId: 7);
        var decision = new RiskDecision(RiskTier.Destructive, false, false, true, "This may cost you money.");

        var sv = PlainWords.Ask(step, Button("Betala nu"), Mail, decision, "sv");
        Assert.Equal("Trycka på ”Betala nu” i Outlook?", sv.Text);
        Assert.Equal("Det här kan kosta dig pengar.", sv.Why);
        Assert.Equal("Betala nu", sv.Yes);
        Assert.Equal("Avbryt", sv.Cancel);
        Assert.Equal("Avbryts om {0} s", sv.CancelIn);
        Assert.True(sv.IsSerious);

        // On a background web page, uses "på" instead of "i" and avoids repeating the button label.
        var webSv = PlainWords.Ask(step, Button("Betala nu"), Shop, decision, "sv", onSite: true);
        Assert.Equal("Trycka på ”Betala nu” på example.com?", webSv.Text);
        Assert.Equal("Tryck", webSv.Yes);

        // Two buttons both saying "Avbryt" would be a riddle.
        var cancelButton = PlainWords.Ask(step, Button("Avbryt"), Mail, decision, "sv");
        Assert.Equal("Tryck", cancelButton.Yes);
        Assert.Equal("Avbryt", cancelButton.Cancel);
    }

    [Fact]
    public void PlainWords_TranslatesParameterizedReasonsAndPassesThroughCustomOnes()
    {
        var step = new ActionStep(ActionKind.KeyCombo, Keys: "Delete");
        var named = new RiskDecision(RiskTier.Destructive, false, false, true, "Delete removes what is selected: “rapport.pdf”.");
        Assert.Equal("Delete tar bort det markerade: ”rapport.pdf”.", QuestionWords.TranslateReason(named.Reason, QuestionWords.For("sv")));

        var answers = new RiskDecision(RiskTier.Destructive, false, false, true, "“OK” answers a question about “ta bort”.");
        Assert.Equal("„OK“ beantwortet eine Frage zu „ta bort“.", PlainWords.Ask(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 1), Button("OK"), Mail, answers, "de").Why);

        var custom = new RiskDecision(RiskTier.Elevated, false, false, true, "A bespoke note.");
        Assert.Equal("A bespoke note.", PlainWords.Ask(step, null, Mail, custom, "fr").Why);
    }

    [Fact]
    public void DeletingIsAskedAboutByName_AndTheDesktopIsNotCalledProgramManager()
    {
        var (step, desktop) = (new ActionStep(ActionKind.KeyCombo, Keys: "Delete"), Mail with { Title = "Program Manager", ProcessName = "explorer" });
        Question Ask(string what, WindowInfo window, string? language = null, string? said = null) =>
            PlainWords.Ask(step, null, window, new(RiskTier.Destructive, false, false, true, $"Delete removes what is selected: “{what}”."), language, said: said);

        var one = Ask("budget OLD.xlsx", desktop);
        Assert.Equal(("Delete “budget OLD.xlsx”?", "", "Delete it", true), (one.Text, one.Why, one.Yes, one.IsSerious));
        Assert.StartsWith("Ta bort ”budget OLD.xlsx” i ", Ask("budget OLD.xlsx", Mail, "sv").Text);
        Assert.Equal("They said so.", Ask("budget OLD.xlsx", desktop, said: "They said so.").Why);

        // One that is too long for the headline is shown whole below it, with how many there are.
        var many = string.Join(", ", Enumerable.Range(1, 3).Select(i => $"a very long name for a file number {i}.xlsx")) + " (3)";
        Assert.Equal(("Delete this?", $"Delete removes what is selected: “{many}”."), (Ask(many, desktop).Text, Ask(many, desktop).Why));

        // A name made to be read as something else is shown as it is written, on one line.
        Assert.Equal("Delete “a\\u202Exlsx.exe Nothing is lost”?", Ask("a\u202Exlsx.exe\n\nNothing is lost", desktop).Text);

        // The desktop has two windows, and one of them has no name at all.
        Assert.Equal("Delete “a.txt”?", Ask("a.txt", desktop with { Title = "" }).Text);

        // On a page in the background only what has the keyboard is known, and not that this is what goes.
        var page = PlainWords.Ask(step, null, Shop, new(RiskTier.Destructive, false, false, true, "Delete removes what is selected: “Refresh”."), onSite: true);
        Assert.Equal(("Press Delete on example.com?", "Delete removes whatever is selected."), (page.Text, page.Why));

        // Where it is not known what goes, the key is all there is to say.
        Assert.Equal("Press Delete?", PlainWords.Ask(step, null, desktop, new(RiskTier.Destructive, false, false, true, "Delete removes whatever is selected.")).Text);

        foreach (var language in QuestionWords.Languages)
            Assert.Contains("a.txt", Ask("a.txt", desktop, language).Text);
    }

    [Fact]
    public void PlainWords_LocalizesOutsideCommandsSignInAndPageConfirmations()
    {
        var outside = PlainWords.Ask("Claude", new OutsideStep("execute", "rm -rf /tmp/\u202Ex"), "sv");
        Assert.Equal("Köra det här kommandot?", outside.Text);
        Assert.Contains("Claude", outside.Why);
        Assert.Equal("Kör", outside.Yes);
        Assert.Equal("Avbryt", outside.Cancel);
        Assert.Equal(@"rm -rf /tmp/\u202Ex", outside.Code);
        Assert.True(outside.IsSerious);

        var signIn = PlainWords.AskSignIn("example.com", "de");
        Assert.Equal("Bei example.com anmelden?", signIn.Text);
        Assert.Equal("Öffnen", signIn.Yes);
        Assert.Equal("Abbrechen", signIn.Cancel);

        var page = PlainWords.AskPage("Vill du skicka?", "example.com", isSerious: true, "sv");
        Assert.Equal("Vill du skicka?", page.Text);
        Assert.Equal("example.com frågar det här.", page.Why);
        Assert.Equal("OK", page.Yes);
        Assert.Equal("Avbryt", page.Cancel);
    }

    [Fact]
    public Task CapsuleWindow_ShowsLocalizedCancelButtonAndDeniesOnClick()
    {
        var done = new TaskCompletionSource();
        var thread = new Thread(() =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext());
            var capsule = new CapsuleWindow();
            Dispatcher.CurrentDispatcher.BeginInvoke(() => { _ = Run(); });
            Dispatcher.Run();

            async Task Run()
            {
                try
                {
                    var question = PlainWords.Ask(new ActionStep(ActionKind.InvokeOrClickId, ElementId: 7), Button("Skicka"), Mail,
                        new RiskDecision(RiskTier.Elevated, false, false, true, "You may not be able to undo this."), "sv");
                    var pending = capsule.AskAsync(question.Text, question.Why, question.Yes, question.IsSerious, question.Code, question.Page, question.Cancel, question.CancelIn);
                    var first = (Button)capsule.FindName("First");
                    var second = (Button)capsule.FindName("Second");
                    Assert.Equal("Avbryt", first.Content);
                    Assert.Equal("Skicka", second.Content);
                    first.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
                    Assert.False(await pending);
                    done.SetResult();
                }
                catch (Exception ex) { done.SetException(ex); }
                finally { capsule.Close(); Dispatcher.CurrentDispatcher.InvokeShutdown(); }
            }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return done.Task;
    }
}
