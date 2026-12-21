using System.Text.RegularExpressions;
using Windfall.Core.Languages;

namespace Windfall.Core.Safety;

/// <summary>
/// Tells by its title whether a page is where one pays or sends an order. "Buy", "basket" and the English "order" stand in the titles of ordinary pages too ("Order food online", "Köp på Blocket"),
/// so they only count alone or next to words like "your" and "complete". Being asked about every shop would teach people to say yes without reading.
/// </summary>
public static partial class TillPages
{
    // These are about paying wherever they stand.
    private static readonly Regex Paying = RiskLexicon.Words([
        "checkout", "payments?", "billing", "kassan?", "betalning", "betala", "betaling", "zahlung", "bezahlen", "bezahlung", "paiement", "payer", "pago", "pagar",
        "pagamento", "afrekenen", "betalen", "płatność", "płatności", "maksu", "maksuta\\w+", "maksaminen", "atsiskaitymas", "atsiskaityti", "platobn\\w+", "platebn\\w+", "card number", "name on card", "cardholder", "kortnummer", "korthållare", "namn på kortet", .. RiskyWords.Of("checkout")]);

    // "Pay gap" is something else.
    private static readonly Regex PayFor = RiskLexicon.Words(["pay (?:your|my|the|an?|bills?|invoices?|online|securely|here|with|by)", "(?:like|want|choose how) to pay"]);

    // An order is something that is sent, in most languages, whatever the title says about it.
    private static readonly Regex Ordering = RiskLexicon.Words([
        "beställning(?:en|ar|arna)?", "bestilling\\w*", "bestellung\\w*", "commande", "pedidos?", "encomendas?", "ordine", "bestelling", "zamówieni\\w+", "tilaus", "tilauks\\w+", "comand[aăe]", "comenzii", "comandă", "objednáv\\w+", "rendelés\\w*",
        "narudžb\\w+", "naročil\\w+", "поръчк\\w+", "παραγγελί\\w+", "tellimus\\w*", "pasūtījum\\w+", "užsakym\\w+", "заказ\\w{0,2}", "замовлен\\w+", "ordni"]);

    // The command line, the alphabet, the medical association and what is made to measure.
    private static readonly Regex OtherOrder = RiskLexicon.Words(["(?:ligne|lignes|invite) de commande", "in ordine", "ordine (?:degli|dei|dell|alfabetico|cronologico|di)", "на заказ", "на замовлення", "zamówienia publiczne"]);

    // "How to pay your taxes" is something to read. "How would you like to pay?" is not.
    private static readonly Regex HowTo = new(@"^\W*(?:how|hur|så|hvordan|slik|sådan|miten|näin|wie|so|comment|cómo|come|hoe|como|jak|ako|hogyan|cum|kako|как|як|πώς|πως|kuidas|kā|kaip|kif|navodila|guide)(?!\p{L})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    private static readonly HashSet<string> Buying = new(StringComparer.OrdinalIgnoreCase)
    {
        "order", "purchase", "buy", "pay", "booking", "reservation", "köp", "köpet", "bokning", "bokningen", "køb", "købet", "kjøp", "kjøpet", "ordre", "ordren", "kasse", "kassen", "kauf", "buchung", "caisse", "achat", "réservation", "compra", "reserva", "acquisto", "cassa", "prenotazione", "aankoop", "boeking", "kasa", "rezerwacja", "ostos", "varaus", "casă",
        "coș", "coșul", "košík", "kosár", "kosara", "košarica", "количка", "каса", "καλάθι", "ostukorv", "grozs", "kase", "krepšelis", "корзина", "кошик"
    };

    private static readonly HashSet<string> Own = new(StringComparer.OrdinalIgnoreCase)
    {
        "your", "my", "review", "complete", "confirm", "place", "submit", "finish", "finalize", "send", "now", "summary", "details", "overview", "confirmation", "secure", "total", "number",
        "din", "ditt", "dit", "dina", "min", "mitt", "slutför", "genomför", "bekräfta", "granska", "skicka", "lägg", "nu", "översikt", "sammanfattning", "bekräftelse", "till", "til", "gennemfør", "fuldfør", "afslut", "bekræft", "oversigt",
        "fullfør", "gjennomfør", "bekreft", "oversikt", "nå", "vahvista", "lähetä", "viimeistele", "yhteenveto", "oma", "omat",
        "ihre", "ihr", "deine", "dein", "meine", "mein", "zur", "abschließen", "abschliessen", "bestätigen", "prüfen", "überprüfen", "absenden", "jetzt", "übersicht",
        "votre", "ma", "mon", "ta", "ton", "valider", "passer", "confirmer", "finaliser", "terminer", "récapitulatif", "résumé", "tu", "su", "mi", "realizar", "finalizar", "tramitar", "confirmar", "completar", "resumen",
        "tuo", "suo", "mio", "completa", "conferma", "concludi", "invia", "riepilogo", "je", "jouw", "uw", "mijn", "plaatsen", "bevestigen", "afronden", "overzicht", "seu", "sua", "teu", "tua", "meu", "minha", "concluir", "fechar", "resumo",
        "twoje", "twój", "moje", "mój", "złóż", "potwierdź", "finalizacja", "podsumowanie", "vaše", "vaša", "váš", "tvoje", "můj", "môj", "dokončit", "dokončiť", "dokončení", "dokončenie", "potvrdit", "potvrdiť", "odeslat", "odoslať", "souhrn", "súhrn",
        "ön", "leadása", "véglegesítése", "megerősítése", "összesítő", "dvs", "mea", "tău", "dumneavoastră", "finalizare", "finalizarea", "finalizează", "finalizați", "trimite", "confirmă", "sumar",
        "vaš", "moja", "dovrši", "potvrdi", "pošalji", "pregled", "oddaj", "potrdi", "zaključi", "вашата", "вашето", "моята", "моето", "завършване", "потвърди", "изпрати", "преглед", "твоята",
        "σας", "σου", "μου", "ολοκλήρωση", "επιβεβαίωση", "υποβολή", "σύνοψη", "sinu", "teie", "minu", "kinnita", "esita", "vormista", "vormistamine", "kokkuvõte", "jūsu", "tavs", "mans", "apstiprināt", "noformēt", "pabeigt", "noformēšana",
        "jūsų", "mano", "tavo", "patvirtinti", "pateikti", "baigti", "ваш", "ваша", "мой", "моя", "оформление", "оформить", "подтверждение", "подтвердить", "завершить", "ваше", "моє", "мій", "оформлення", "оформити", "підтвердити", "підтвердження", "завершити", "tiegħek", "tiegħi", "ikkonferma"
    };

    // They say nothing either way.
    private static readonly HashSet<string> Small = new(StringComparer.OrdinalIgnoreCase)
    {
        "the", "a", "and", "to", "la", "le", "l", "de", "du", "della", "dell", "el", "del", "il", "o", "do", "da", "az", "η", "το", "της", "на", "den", "die", "der", "het", "gå", "go", "mata", "l-"
    };

    public static bool Is(string? title) => RiskLexicon.Normalize(title) is { Length: > 0 } name && Part().Split(name).Any(IsTill);

    /// <summary>Whether the site itself is there for paying, whatever the page is called.</summary>
    public static bool IsSite(string? title) => Part().Split(RiskLexicon.Normalize(title)).Any(part => PayingSite().IsMatch(part));

    private static bool IsTill(string part)
    {
        var words = Word().Matches(part).Select(m => m.Value).ToArray();
        if (words.Length == 0) return false;
        // "pay.example.com": the site is a part of the title in the browser that nobody sees.
        if (PayingSite().IsMatch(part)) return true;
        if (HowTo.IsMatch(part) && !part.Contains('?')) return false;
        if (words.Length <= 10 && PayFor.IsMatch(part)) return true;
        var rest = string.Join(' ', words.Where(w => !Buying.Contains(w) && !Ordering.IsMatch(w)));
        if (words.Length <= 10 && Paying.IsMatch(rest)) return true;
        if (words.Length <= 5 && Ordering.IsMatch(part) && !OtherOrder.IsMatch(part)) return true;

        var at = Array.FindIndex(words, Buying.Contains);
        if (at < 0 || !words.Take(at).All(w => Own.Contains(w) || Small.Contains(w))) return false;
        // "Your order from Anna's shop" goes on about it. "Order" needs to stand alone.
        return words.Take(at).Any(Own.Contains) || words.Skip(at + 1).All(w => Own.Contains(w) || Small.Contains(w) || Buying.Contains(w) || char.IsDigit(w[0]));
    }

    [GeneratedRegex(@"[|·•»›:]| [-–—/] ")]
    private static partial Regex Part();

    [GeneratedRegex(@"[\p{L}\p{M}\p{N}]+")]
    private static partial Regex Word();

    [GeneratedRegex(@"^\s*(?:[\w-]+\.)*(?:secure-?)?(?:pay|payments?|checkout|kassa)\.[\w.-]+\s*$", RegexOptions.IgnoreCase)]
    private static partial Regex PayingSite();
}
