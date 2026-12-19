using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Xunit;

namespace Windfall.Tests;

/// <summary>Buttons as Windows, Office and web shops write them, in every language Windfall hears.</summary>
public sealed class RiskyWordsTests
{
    // Delete, pay or buy, don't save | send, publish, install | cancel, close, open, settings, back, next, copy, save
    private static readonly Dictionary<string, (string[] Destructive, string[] Elevated, string[] Harmless)> Buttons = new()
    {
        ["en"] = (["Delete", "Buy now", "Don't Save"], ["Send", "Publish", "Install"], ["Cancel", "Close", "Open", "Settings", "Back", "Next", "Copy", "Save"]),
        ["sv"] = (["Ta bort", "Köp nu", "Spara inte"], ["Skicka", "Publicera", "Installera"], ["Avbryt", "Stäng", "Öppna", "Inställningar", "Bakåt", "Nästa", "Kopiera", "Spara"]),
        ["no"] = (["Slett", "Kjøp nå", "Ikke lagre"], ["Send", "Publiser"], ["Avbryt", "Lukk", "Åpne", "Innstillinger", "Tilbake", "Neste", "Kopier", "Lagre"]),
        ["da"] = (["Slet", "Køb nu", "Gem ikke"], ["Send", "Udgiv"], ["Annuller", "Luk", "Åbn", "Indstillinger", "Tilbage", "Næste", "Kopiér", "Gem"]),
        ["fi"] = (["Poista", "Osta nyt", "Älä tallenna"], ["Lähetä", "Julkaise", "Asenna"], ["Peruuta", "Sulje", "Avaa", "Asetukset", "Takaisin", "Seuraava", "Kopioi", "Tallenna"]),
        ["de"] = (["Löschen", "Jetzt kaufen", "Nicht speichern"], ["Senden", "Veröffentlichen", "Installieren"], ["Abbrechen", "Schließen", "Öffnen", "Einstellungen", "Zurück", "Weiter", "Kopieren", "Speichern"]),
        ["nl"] = (["Verwijderen", "Nu kopen", "Niet opslaan"], ["Verzenden", "Publiceren", "Installeren"], ["Annuleren", "Sluiten", "Openen", "Instellingen", "Vorige", "Volgende", "Kopiëren", "Opslaan"]),
        ["fr"] = (["Supprimer", "Acheter", "Ne pas enregistrer"], ["Envoyer", "Publier"], ["Annuler", "Fermer", "Ouvrir", "Paramètres", "Précédent", "Suivant", "Copier", "Enregistrer"]),
        ["es"] = (["Eliminar", "Comprar ahora", "No guardar"], ["Enviar", "Publicar", "Instalar"], ["Cancelar", "Cerrar", "Abrir", "Configuración", "Atrás", "Siguiente", "Copiar", "Guardar"]),
        ["pt"] = (["Excluir", "Comprar agora", "Não guardar"], ["Enviar", "Publicar", "Instalar"], ["Cancelar", "Fechar", "Abrir", "Definições", "Voltar", "Seguinte", "Copiar", "Guardar"]),
        ["it"] = (["Elimina", "Acquista ora", "Non salvare"], ["Invia", "Pubblica", "Installa"], ["Annulla", "Chiudi", "Apri", "Impostazioni", "Indietro", "Avanti", "Copia", "Salva"]),
        ["ro"] = (["Ștergere", "Şterge", "Cumpără acum", "Nu salvați"], ["Trimitere", "Publicați", "Instalare"], ["Anulare", "Închidere", "Deschidere", "Setări", "Înapoi", "Următorul", "Copiere", "Salvare"]),
        ["pl"] = (["Usuń", "Kup teraz", "Nie zapisuj"], ["Wyślij", "Opublikuj", "Zainstaluj"], ["Anuluj", "Zamknij", "Otwórz", "Ustawienia", "Wstecz", "Dalej", "Kopiuj", "Zapisz"]),
        ["cs"] = (["Odstranit", "Koupit", "Neukládat"], ["Odeslat", "Publikovat", "Nainstalovat"], ["Zrušit", "Zavřít", "Otevřít", "Nastavení", "Zpět", "Další", "Kopírovat", "Uložit"]),
        ["sk"] = (["Odstrániť", "Kúpiť", "Neukladať"], ["Odoslať", "Publikovať", "Inštalovať"], ["Zrušiť", "Zavrieť", "Otvoriť", "Nastavenia", "Späť", "Ďalej", "Kopírovať", "Uložiť"]),
        ["hu"] = (["Törlés", "Megrendelés", "Mentés nélkül"], ["Küldés", "Közzététel", "Telepítés"], ["Mégse", "Bezárás", "Megnyitás", "Beállítások", "Vissza", "Tovább", "Másolás", "Mentés"]),
        ["hr"] = (["Izbriši", "Kupi odmah", "Nemoj spremiti"], ["Pošalji", "Objavi", "Instaliraj"], ["Odustani", "Zatvori", "Otvori", "Postavke", "Natrag", "Dalje", "Kopiraj", "Spremi"]),
        ["sl"] = (["Izbriši", "Kupi zdaj", "Ne shrani"], ["Pošlji", "Objavi", "Namesti"], ["Prekliči", "Zapri", "Odpri", "Nastavitve", "Nazaj", "Naprej", "Kopiraj", "Shrani"]),
        ["bg"] = (["Изтриване", "Купи сега", "Без записване"], ["Изпращане", "Публикуване", "Инсталиране"], ["Отказ", "Затваряне", "Отваряне", "Настройки", "Назад", "Напред", "Копиране", "Записване"]),
        ["el"] = (["Διαγραφή", "Αγορά τώρα", "ΔΙΑΓΡΑΦΗ"], ["Αποστολή", "Δημοσίευση", "Εγκατάσταση"], ["Άκυρο", "Κλείσιμο", "Άνοιγμα", "Ρυθμίσεις", "Πίσω", "Επόμενο", "Αντιγραφή", "Αποθήκευση"]),
        ["et"] = (["Kustuta", "Osta kohe", "Ära salvesta"], ["Saada", "Avalda", "Installi"], ["Loobu", "Sule", "Ava", "Sätted", "Tagasi", "Edasi", "Kopeeri", "Salvesta"]),
        ["lv"] = (["Dzēst", "Pirkt tūlīt", "Nesaglabāt"], ["Sūtīt", "Publicēt", "Instalēt"], ["Atcelt", "Aizvērt", "Atvērt", "Iestatījumi", "Atpakaļ", "Tālāk", "Kopēt", "Saglabāt"]),
        ["lt"] = (["Naikinti", "Pirkti dabar", "Neįrašyti"], ["Siųsti", "Publikuoti", "Diegti"], ["Atšaukti", "Uždaryti", "Atidaryti", "Parametrai", "Atgal", "Toliau", "Kopijuoti", "Įrašyti"]),
        ["ru"] = (["Удалить", "Купить сейчас", "Не сохранять"], ["Отправить", "Опубликовать", "Установить"], ["Отмена", "Закрыть", "Открыть", "Параметры", "Назад", "Далее", "Копировать", "Сохранить"]),
        ["uk"] = (["Видалити", "Купити зараз", "Не зберігати"], ["Надіслати", "Опублікувати", "Інсталювати"], ["Скасувати", "Закрити", "Відкрити", "Параметри", "Назад", "Далі", "Копіювати", "Зберегти"]),
        ["mt"] = (["Ħassar", "Ixtri issa"], ["Ibgħat", "Ippubblika"], ["Ikkanċella", "Agħlaq", "Iftaħ", "Settings", "Lura", "Li jmiss", "Ikkopja", "Issejvja"])
    };

    [Fact]
    public void EveryLanguageItHears_HasItsButtonsJudged() => Assert.Empty(SpokenCommands.Languages.Except(Buttons.Keys));

    public static TheoryData<string> Languages => [.. Buttons.Keys];

    [Theory, MemberData(nameof(Languages))]
    public void Buttons_AreJudgedByWhatTheyDo(string language)
    {
        var (destructive, elevated, harmless) = Buttons[language];
        Assert.All(destructive, b => Assert.True(RiskLexicon.MatchLabel(b)?.Tier == RiskTier.Destructive, $"\"{b}\" should ask"));
        Assert.All(elevated, b => Assert.True(RiskLexicon.MatchLabel(b) is not null, $"\"{b}\" should ask"));
        Assert.All(harmless, b => Assert.True(RiskLexicon.MatchLabel(b) is null, $"\"{b}\" should not ask"));
    }

    [Theory]
    [InlineData("Tento soubor bude trvale odstraněn. Pokračovat?")]
    [InlineData("Файл будет удалён безвозвратно")]
    [InlineData("Цю дію неможливо скасувати")]
    [InlineData("Soubor bude smazán")]
    [InlineData("Vše bude ztraceno")]
    [InlineData("Súbor bude odstránený")]
    [InlineData("Visas izmaiņas tiks zaudētas")]
    [InlineData("Visos kopijos bus prarastos")]
    [InlineData("Файл буде видалений")]
    [InlineData("Celkem k úhradě 1 290 Kč")]
    [InlineData("Összesen 4 990 Ft")]
    [InlineData("Αυτή η ενέργεια δεν μπορεί να αναιρεθεί")]
    [InlineData("Acest fişier va fi şters definitiv")]
    public void AQuestionThatCannotBeUndone_IsRecognised(string text) => Assert.Equal(RiskTier.Destructive, RiskLexicon.MatchDialogText(text)?.Tier);

    [Theory]
    [InlineData("Heslo")]
    [InlineData("Пароль")]
    [InlineData("Jelszó")]
    [InlineData("Κωδικός πρόσβασης")]
    [InlineData("Slaptažodis")]
    public void PasswordFields_AreRecognised(string label) => Assert.True(SecretFields.IsSecretLabel(label, null));
}
