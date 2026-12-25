using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Models;

namespace Windfall.Core.Safety;

/// <summary>
/// Words on buttons and menu items that send, publish, delete, pay or sign, in the languages Windfall is used in.
/// More words only ever lead to more questions, never to an action running unasked.
/// </summary>
public static class RiskLexicon
{
    // Cannot be undone, loses work, or costs money. Counted anywhere in a short label.
    private static readonly string[] Destructive =
    [
        // English
        "delete", "remove", "erase", "wipe", "uninstall", "buy", "buy now", "purchase", "pay", "pay now", "place order", "order now",
        "complete purchase", "complete order", "confirm order", "confirm payment", "place bid", "donate", "send money", "transfer money", "transfer funds",
        "clear all", "clear data", "clear history", "clear browsing data", "empty trash", "empty bin", "empty recycle bin", "empty folder",
        "move to trash", "move to bin", "move to recycle bin", "discard", "don't save", "dont save", "reset this pc", "factory reset",
        "cancel subscription", "cancel membership", "close account", "deactivate account", "end subscription",
        // Swedish
        "ta bort", "radera", "avinstallera", "formatera", "betala", "köp", "köp nu", "slutför köp", "slutför köpet", "genomför köp", "bekräfta köp",
        "beställ", "slutför beställning", "slutför beställningen", "skicka beställning", "slutför betalning", "lägg order", "lägg bud", "överför", "för över", "swisha",
        "töm papperskorgen", "töm mappen", "töm", "rensa allt", "rensa historik", "rensa data", "rensa webbdata", "rensa nu", "släng", "kasta",
        "flytta till papperskorgen", "spara inte", "kassera", "makulera", "återkalla", "säg upp", "avsluta konto", "avsluta kontot", "avsluta abonnemang",
        "avsluta prenumeration", "avsluta prenumerationen", "återställ datorn", "fabriksåterställ", "fabriksåterställning", "starta om", "donera",
        "bekräfta betalning", "godkänn betalning", "signera betalning",
        // Norwegian, Danish
        "slett", "slet", "fjern", "kjøp", "køb", "betal", "bestill", "bestil", "overfør", "avinstaller", "afinstaller", "tøm papirkurven", "tøm papirkurv",
        "ikke lagre", "gem ikke", "kasser", "forkast",
        // Finnish
        "poista", "osta", "maksa", "tilaa", "tyhjennä roskakori", "älä tallenna", "hylkää",
        // German
        "löschen", "entfernen", "kaufen", "jetzt kaufen", "bezahlen", "jetzt bezahlen", "jetzt zahlen", "bestellen", "jetzt bestellen", "zahlungspflichtig bestellen",
        "überweisen", "deinstallieren", "formatieren", "papierkorb leeren", "nicht speichern", "verwerfen", "kündigen", "zurücksetzen", "herunterfahren", "neu starten",
        // French
        "supprimer", "effacer", "acheter", "payer", "commander", "valider la commande", "passer la commande", "effectuer le virement", "virer", "désinstaller", "formater",
        "vider la corbeille", "ne pas enregistrer", "résilier", "retirer", "redémarrer",
        // Spanish
        "eliminar", "borrar", "comprar", "pagar", "realizar pedido", "hacer pedido", "transferir", "desinstalar", "formatear", "vaciar papelera", "vaciar la papelera",
        "no guardar", "descartar", "quitar", "reiniciar",
        // Italian
        "elimina", "cancella", "rimuovi", "acquista", "compra", "paga", "ordina ora", "effettua ordine", "trasferisci", "effettua bonifico", "disinstalla", "formatta",
        "svuota cestino", "non salvare", "scarta", "riavvia",
        // Dutch
        "verwijderen", "verwijder", "alles wissen", "gegevens wissen", "kopen", "koop nu", "betalen", "betaal", "bestellen", "bestelling plaatsen", "overmaken", "prullenbak legen",
        "niet opslaan", "weggooien", "opnieuw opstarten",
        // Portuguese
        "excluir", "apagar", "remover", "finalizar compra", "finalizar pedido", "esvaziar lixeira", "esvaziar reciclagem", "não salvar", "não guardar",
        // Polish
        "usuń", "kup", "kup teraz", "kupuję", "zapłać", "zamów", "zamawiam", "przelej", "odinstaluj", "formatuj", "opróżnij kosz", "nie zapisuj", "odrzuć",
        .. RiskyWords.Of("destructive")
    ];

    // Reaches other people or commits the user, but is not destructive in itself. Counted anywhere in a short label.
    private static readonly string[] Elevated =
    [
        "install", "installera", "installieren", "instalar", "installa", "installeren", "asenna", "zainstaluj", "instaluj",
        "send", "send now", "submit", "publish", "reply and send", "subscribe", "unsubscribe", "approve", "confirm booking", "book now", "sign and send", "sign document",
        "skicka", "skicka in", "skicka nu", "lämna in", "publicera", "lägg upp", "prenumerera", "avprenumerera", "godkänn", "attestera", "signera", "underteckna", "skriv under",
        "boka", "boka nu", "bekräfta", "bekräfta bokning", "ansök",
        "send inn", "indsend", "publiser", "udgiv", "offentliggør", "abonner", "godkjenn", "godkend", "signer", "underskriv", "bekreft", "bekræft", "bestill time",
        "lähetä", "julkaise", "hyväksy", "allekirjoita", "varaa", "vahvista",
        "senden", "absenden", "abschicken", "einreichen", "veröffentlichen", "abonnieren", "genehmigen", "unterschreiben", "buchen", "bestätigen",
        "envoyer", "soumettre", "publier", "s'abonner", "se désabonner", "approuver", "signer", "réserver", "confirmer",
        "enviar", "publicar", "suscribirse", "aprobar", "firmar", "reservar", "confirmar",
        "invia", "pubblica", "abbonati", "approva", "firma documento", "firma ora", "firma e invia", "prenota", "conferma",
        "verzenden", "versturen", "verstuur", "indienen", "publiceren", "abonneren", "goedkeuren", "ondertekenen", "boeken", "bevestigen",
        "submeter", "assinar", "aprovar",
        "wyślij", "opublikuj", "zatwierdź", "podpisz", "zarezerwuj", "potwierdź",
        .. RiskyWords.Of("elevated")
    ];

    // Verbs that are just as often nouns ("Latest post", "Book review", "Order history"): counted only when the label starts with them.
    private static readonly string[] DestructiveAtStart = ["transfer", "order", "reset", "stäng av", "shut down"];
    private static readonly string[] ElevatedAtStart = ["post", "book", "sign", "reserve", "confirm", "svara och skicka", "dela offentligt"];

    // "Run" starts a program on a warning, and is just a word in "Run and Debug" or "Run in background". Counted only as the whole label.
    private static readonly Regex Starts = new(
        @"^\W*(?:run|execute|installer|kör|kjør|suorita|ausführen|trotzdem ausführen|exécuter|ejecutar|esegui|uitvoeren|executar|uruchom|" + string.Join('|', RiskyWords.Of("run").Select(Regex.Escape)) + ")" +
        @"(?: (?:anyway|now|this|the|file|script|command|program|as administrator|ändå|nu|nå|filen|skriptet|kommandot|programmet|som administratör|maintenant|quand même|de todos modos|comunque|toch|mimo to))*\W*$" +
        @"|^\W*starta ändå\W*$",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    // Everyday labels that contain a risk word and are harmless. Removed before the words above are looked for.
    private static readonly Regex Harmless = Words(
        @"(?:clear|remove|reset|ta bort|rensa|återställ|entfernen|supprimer|quitar) (?:the )?(?:all )?(?:filters?|formatting|highlight(?:ing)?|sort(?:ing)?|search|zoom|layout|view|bookmark|filter|filtret|formatering|markering|sökning|zoom|vy|bokmärke)",
        @"(?:godkänn|approve|bekräfta|confirm|genehmigen|approuver|aprobar|approva|goedkeuren) (?:alla|all|alle|alles|tout|todo|tutto)?\s?(?:cookies|kakor|nödvändiga|necessary)",
        @"send(?: to)? back(?:ward|wards)?", @"send backward", @"bring forward", @"placera längst bak",
        @"sign (?:in|up|out|on|off)", @"don't (?:run|install|send)", @"kör inte", @"installera inte", @"skicka inte", @"order (?:by|history|details|status|number|summary|confirmation)", @"post(?:al)? ?(?:code|number)", @"postnummer",
        @"book ?marks?", @"book (?:view|layout|fold|mode|style|title|cover|page)s?", @"stäng av (?:ljud(?:et)?|mikrofon(?:en)?|kamera(?:n)?|video(?:n)?|undertexter|aviseringar|notiser|bildtext)", @"reset zoom",
        @"transfer(?:s|red)? (?:history|status|speed)", @"starta om (?:video(?:n)?|från början)", @"töm sökfältet", @"check ?out (?:branch|tag|a branch)");

    private static readonly Regex DestructiveAnywhere = Words(Destructive.Select(Regex.Escape).ToArray());
    private static readonly Regex ElevatedAnywhere = Words(Elevated.Select(Regex.Escape).ToArray());
    private static readonly Regex DestructiveStart = Words(atStart: true, [.. Destructive.Concat(DestructiveAtStart).Select(Regex.Escape)]);
    private static readonly Regex ElevatedStart = Words(atStart: true, [.. Elevated.Concat(ElevatedAtStart).Select(Regex.Escape)]);

    // How a question in a dialog describes what is about to happen.
    private static readonly Regex DialogConsequence = Words([
        @"deletes", @"erases", @"wipes", @"raderar", @"tar bort", @"sletter", @"poistaa", @"löscht", @"supprime", @"efface", @"elimina", @"borra", @"cancella", @"verwijdert", @"apaga", @"usuwa",
        @"cannot be undone", @"can't be undone", @"can not be undone", @"permanently", @"will be (?:deleted|removed|erased|lost|charged|sent)",
        @"kan inte ångras", @"går inte att ångra", @"permanent", @"för alltid", @"raderas", @"tas bort", @"försvinner", @"förlorade?", @"debiteras", @"dras från",
        @"kan ikke (?:angres|fortrydes)", @"slettes", @"rückgängig gemacht werden", @"gelöscht", @"endgültig", @"irréversible", @"définitivement",
        @"no se puede deshacer", @"permanentemente", @"irreversibile", @"definitivamente", @"ongedaan worden gemaakt", @"permanentemente", @"nie można cofnąć", @"trwale", @"ei voi kumota", .. RiskyWords.Of("consequence")]);

    private static readonly HashSet<string> PlainYes = new(
    [
        "ok", "okay", "yes", "yes to all", "continue", "proceed", "confirm", "start", "apply", "accept", "i agree", "agree",
        "ja", "ja till alla", "fortsätt", "bekräfta", "starta", "acceptera", "jag godkänner", "fortsett", "fortsæt", "bekreft", "bekræft",
        "kyllä", "jatka", "vahvista", "fortfahren", "weiter", "bestätigen", "starten", "oui", "continuer", "confirmer", "accepter", "démarrer",
        "sí", "si", "continuar", "confirmar", "aceptar", "iniciar", "sì", "continua", "conferma", "accetta", "avvia",
        "doorgaan", "bevestigen", "accepteren", "sim", "aceitar", "tak", "kontynuuj", "potwierdź",
        .. RiskyWords.Of("yes")
    ], StringComparer.OrdinalIgnoreCase);

    /// <summary>The risk of pressing something with this label, or null when nothing in it looks risky.</summary>
    /// <param name="anywhereWhenLong">True for action controls (buttons, menu items) where padding a label with extra words must never hide a risky verb.</param>
    public static (RiskTier Tier, string Word)? MatchLabel(string? label, bool firstWordOnly = false, bool anywhereWhenLong = false)
    {
        var text = WithoutHarmless(Normalize(label));
        if (text.Length == 0)
            return null;

        // A long label on a link or list item is often a headline or a file name ("How to delete a page - Wiki"); there the verb counts only when it comes first.
        var isShort = !firstWordOnly && (anywhereWhenLong || !IsLong(text));

        var match = DestructiveStart.Match(text);
        if (!match.Success && isShort) match = DestructiveAnywhere.Match(text);
        if (match.Success) return (RiskTier.Destructive, match.Value);

        match = ElevatedStart.Match(text);
        if (!match.Success && isShort) match = ElevatedAnywhere.Match(text);
        if (!match.Success && !firstWordOnly) match = Starts.Match(text);
        return match.Success ? (RiskTier.Elevated, match.Value) : null;
    }

    /// <summary>Whether it is a button that starts a program somebody has been warned of: "Run anyway".</summary>
    public static bool IsToStart(string? label) => Starts.IsMatch(WithoutHarmless(Normalize(label)));

    /// <summary>The label without phrases that only sound risky, such as "remove filter" or "sign in".</summary>
    public static string WithoutHarmless(string label) => Harmless.Replace(label, " ").Trim();

    // In a program one writes in, "Format" is about how the text looks. There is no disk in it.
    private static readonly Regex Looks = new(
        @"(?<!\p{L})(?:na|if)?form[aá]t(?:s|ed|ting|era|eras|ering|ieren|er|ear|ta|ta|uj|ează|are|ovat|ovať|iraj|ēt|uoti|tja)?(?!\p{L})|(?<!\p{L})(?:форматирай|форматиране|форматировать|форматувати|vorminda)(?!\p{L})",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>The words without those for how something looks, which are also the ones for wiping a disk. "Remove formatting" is harmless as a whole, and what is left of it is not.</summary>
    public static string WithoutLooks(string text) => Looks.IsMatch(text) ? Looks.Replace(WithoutHarmless(text), " ").Trim() : text;

    // What can be wiped by being formatted, as a part of a word too: "hårddisken", "Festplatte", "USB-minne".
    private static readonly Regex Disk = new(
        @"dis[kcq]|dysk|drive|enhet|volym|volum|usb|partition|partiz|partic|minne|sd-|flash|laufwerk|datenträger|platte|speicher|lecteur|clé|unidad|unidade|unità|memori|schijf|station|levy|asema|jednotk|meghajtó|lemez|unitat|pogon|диск|накопител|флеш|флаш|устройств|пристр|носи|δίσκ|μονάδ|ketas|kettast|diska|atmiņ|card|karte|carte|kort|tarjeta|cartão|kart|pami|pamě|pamä|mémoire|memory|ssd|hdd|device|gerät|\b[a-z]:",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    public static bool IsAboutDisk(string? text) => text is not null && Disk.IsMatch(text);

    /// <summary>
    /// Some buttons have a whole help text in their name: "Upload file. A caption file can say something about position and format as well". There a format is how something looks,
    /// when it comes after the first sentence and nothing is said of a disk or a card.
    /// </summary>
    public static string WithoutLooksInHelp(string text) =>
        IsLong(text) && text.IndexOf(". ", StringComparison.Ordinal) is >= 0 and var end && Looks.Match(text) is { Success: true } found && found.Index > end && !IsAboutDisk(text)
            // Something is left in its place, or the words on both sides of it could make a harmless phrase together.
            ? Looks.Replace(text, "…") : text;

    private static readonly Regex Sending = Words("send", "skicka", "sende?", "senden", "lähetä", "envoyer", "enviar", "invia", "verzenden", "versturen", "verstuur", "wyślij");

    /// <summary>True for the plain words for sending, which say nothing about money or about being able to undo it.</summary>
    public static bool IsSending(string word) => Sending.Match(word) is { Success: true } match && match.Length == word.Trim().Length;

    public static bool IsLong(string text) => text.Count(char.IsWhiteSpace) >= 6;

    /// <summary>The risk described by the text around a plain "OK" or "Yes" button.</summary>
    public static (RiskTier Tier, string Word)? MatchDialogText(string? text)
    {
        var norm = Normalize(text);
        if (norm.Length == 0)
            return null;
        // "Continue" next to a price is a purchase until somebody says otherwise.
        var match = Amount.Match(norm);
        if (!match.Success) match = DialogConsequence.Match(norm);
        if (!match.Success) match = DestructiveAnywhere.Match(norm);
        if (match.Success) return (RiskTier.Destructive, match.Value);
        match = ElevatedAnywhere.Match(norm);
        return match.Success ? (RiskTier.Elevated, match.Value) : null;
    }

    private static readonly HashSet<string> Approval = new(
    [
        "approve", "approve all", "godkänn", "godkänn alla", "jag godkänner", "godkend", "godkjenn", "hyväksy", "genehmigen", "approuver", "aprobar", "approva", "goedkeuren", "aprovar", "zatwierdź",
        .. RiskyWords.Of("approval")
    ], StringComparer.OrdinalIgnoreCase);
    private static readonly Regex ApprovalWords = Words([.. Approval.Select(Regex.Escape)]);
    private static readonly Regex Cookies = Words(["cookies?", "kakor", "cookie-?filer", "evästeet", "evästeitä", "informasjonskapsler", .. RiskyWords.Of("cookies")]);

    private static readonly Regex Amount = new(
        @"(?:\p{Sc}|\b(?:sek|eur|usd|gbp|nok|dkk|chf|pln|czk|huf|ron|rub|uah))\s?\d|\d\s?(?:\p{Sc}|(?:kr|:-|sek|nok|dkk|eur|euros?|usd|gbp|chf|zł|pln|kč|czk|ft|huf|lei|ron|лв|руб|грн|rub|uah|ευρώ|евро|eiro|eurot|eurų)(?![\p{L}\p{N}]))",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static readonly Regex InTheUsersName = new(
        @"^\W*(?:yes|i |click here|ja|jag |klicka här|klikk her|klik her|kyllä|ich |hier klicken|oui|je |cliquez|sí|sì|clic|haga clic|klik hier|sim|tak|da|ano|áno|igen|да|так|я |ναι|jah|jā|taip|iva|es |aš |kliknite|klikněte|кликнете|нажмите|натисніть)(?![\p{L}\p{N}])|^\W*(?:i|jag|ich|je) ",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>"Approve" and nothing more; "Approve payment" says by itself what it is.</summary>
    public static bool IsApproval(string? label) => Approval.Contains(AndClose.Replace(Normalize(label), "").Trim(' ', '.', '!'));

    // "Godkänn och stäng: Godkänn vår databehandling och stäng", as many notices about cookies have it. What it is about is judged by the text around it.
    private static readonly Regex AndClose = new(@" (?:och stäng|and close|close|og lu[kn]k?|ja sulje|und schlie(?:ß|ss)en|et fermer|y cerrar|e chiudi|en sluiten|e fechar|i zamknij)(?::.*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    // What Google, Microsoft and others write when another site wants to know who the user is, or get at what they have there.
    private static readonly Regex Access = new(
        @"(?:wants?|would like|requests?|requesting|asking) (?:to |for )?access|allow \S.{0,60} to access|access (?:to )?your .{0,20}account|will share your|(?:delar|dela) ditt namn|(?:vill|begär|önskar) (?:ha |få |komma )?åt(?:komst)?(?![\p{L}])|åtkomst till ditt .{0,20}konto|" +
        @"(?:vil|ønsker) (?:ha|have|(?:at|å) få) (?:tilgang|adgang)|deler navnet|haluaa käyttää|möchte (?:auf .{0,60} zugreifen|zugriff)|zugriff auf (?:ihr|dein)|souhaite accéder|accéder à votre compte|partagera votre|quiere acceder|acceder a tu cuenta|compartirá tu|" +
        @"vuole accedere|accedere al tuo account|condividerà il tuo|wil toegang|toegang tot (?:uw|je) account|chce uzyskać dostęp|dostęp do (?:twojego )?konta|(?:quer|pretende|deseja) (?:acessar|aceder)|(?:compartilhará|partilhará) (?:seu|o seu)|" +
        // Central, Eastern, Baltic, Balkan, Greek, Cyrillic & Maltese OAuth/account-access notices
        @"(?:dorește|solicită|vrea) (?:să acceseze|acces la)|acces(?:ul)? la contul|" +
        @"(?:chce|žádá|požaduje) (?:získat )?přístup|přístup k (?:vašemu|tvému) účtu|" +
        @"(?:chce|žiada|požaduje) (?:získať )?prístup|prístup k (?:vášmu|tvojmu) účtu|" +
        @"hozzáférést kér|hozzáférés(?:t)? a fiókjához|" +
        @"(?:želi|traži) pristup(?:iti)?|pristup (?:vašem |tvom )?računu|" +
        @"(?:želi|zahteva) dostop(?:ati)?|dostop do (?:vašega |tvojega )?računa|" +
        @"(?:иска|заявява) достъп|достъп до (?:вашия |твоя )?(?:акаунт|профил)|" +
        @"(?:ζητά|ζητα|θέλει|θελει) πρόσβαση|πρόσβαση στ(?:ον|ο) λογαριασμό|προσβαση στ(?:ον|ο) λογαριασμο|" +
        @"(?:soovib|taotleb) juurdepääsu|juurdepääs(?:u)? (?:teie |sinu )?kontole|" +
        @"(?:vēlas|pieprasa) piekļ(?:ūt|uvi)|piekļ(?:ūt|uve|uvi) (?:jūsu |tavam )?kontam|" +
        @"(?:nori|prašo) prieigos|prieig(?:a|ą) prie (?:jūsų |tavo )?paskyros|" +
        @"(?:запрашивает|хочет получить) доступ|доступ к (?:вашему|твоему) (?:аккаунту|профилю|учётной записи|учетной записи)|" +
        @"(?:запитує|хоче отримати) доступ|доступ до (?:вашого|твого) (?:облікового запису|акаунту|профілю)|" +
        @"(?:jrid|jitlob) aċċess|aċċess għall-kont tiegħek",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>True when the text is about letting somebody in to an account of the user's.</summary>
    public static bool AsksForAccess(string? text) => Access.IsMatch(Normalize(text));

    // "You can withdraw your consent at any time": that is said in almost every one of them, and takes nothing away.
    private static readonly Regex TakingBack = new(
        @"\b(?:återkalla|dra(?:r)? tillbaka|ta tillbaka|withdraw|revoke|trække? (?:\p{L}+ ){0,3}tilbage|tilbagekalde?|trekke (?:\p{L}+ ){0,3}tilbake|peruuttaa|peruutt?aa|widerrufen|zurückziehen|retirer|révoquer|revocar|retirar|revocare|ritirare|intrekken|wycofać|cofnąć|odvolat|odvolať|" +
        @"visszavonni|retrage|opozvati|povući|preklicati|umakniti|оттеглите|оттегляне|ανακαλέσετε|ανακαλέσει|tagasi võtta|atsaukt|atšaukti|отозвать|відкликати)\b(?=.{0,50}\b(?:samtycke|consent|samtykke|suostumu|einwilligung|zustimmung|consentement|consentimiento|consentimento|consenso|toestemming|zgod|souhlas|súhlas|hozzájárul|consimțăm|privol|suglasnost|soglasj|съгласи|συγκατάθεσ|nõusolek|piekrišan|sutikim|согласи|згод))",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>True for a text about cookies that talks of nothing risky, not for a whole page that has a cookie line in it. A long one has to speak of them more than once, and to be whole: what was left out could be about anything.</summary>
    public static bool IsCookieNotice(string? text) =>
        // What its own buttons say is there too, and is what is being judged.
        Normalize(text) is { Length: > 0 and < 2600 } notice && Cookies.Count(notice) >= (notice.Length < 600 ? 1 : 2) && !(text!.Length > 500 && text.Contains('…')) &&
        !AsksForAccess(notice) && MatchDialogText(TakingBack.Replace(ApprovalWords.Replace(notice, " "), " ")) is null;

    /// <summary>"Yes, delete my account…" or "Click here to pay…": a long link that is an answer and not a headline.</summary>
    public static bool SpeaksForTheUser(string label) => InTheUsersName.IsMatch(label);

    // How the words above that are about money begin. The rest are about losing something.
    private static readonly Regex Money = new(@"^(?!tühista).*?(?<!\p{L})(?:" +
        "buy|purchase|pay|place order|place bid|order|complete order|confirm order|confirm payment|donat|send money|transfer|betal|köp|slutför köp|genomför köp|" +
        "bekräfta köp|beställ|lägg order|lägg bud|överför|för över|swish|doner|kjøp|køb|bestil|overfør|osta|maksa|tilaa|jetzt kauf|kauf|bezahl|jetzt bezahl|jetzt zahl|" +
        "bestell|zahlungspflichtig|überweis|achet|command|valider la commande|passer la commande|virement|virer|compr|pag|pedido|acquist|ordin|trasferisc|bonifico|" +
        "kopen|koop|betaal|overmaken|kup|zapłać|zamów|zamawiam|przelej|cumpăr|plăt|comand|doneaz|koupit|zaplatit|objedn|peníze|platb|přispět|darovat|kúpiť|zaplatiť|" +
        "peniaze|prispieť|darovať|vásárl|megv|fizet|kifizet|rendel|megrendel|utal|átutal|adomány|plati|plaća|naruč|narudžb|novac|doniraj|plačaj|plačil|naroči|naročil|" +
        "nakup|nakaž|куп|плат|плащан|поръч|пари|превод|дари|αγορ|πληρ|παραγγελ|χρημ|χρήμ|δωρε|makse|telli|kanna üle|anneta|pirkt|iegādāt|maksāt|samaksāt|apmaksāt|" +
        "pasūt|pārskait|ziedot|mokėti|apmokėti|sumokėti|užsak|pervesti|aukoti|paaukoti|оплат|заплат|заказ|деньги|перевод|пожертв|придбат|сплат|замов|переказ|кошти|" +
        "ixtri|ħallas|ordn|ittrasf)",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>What can happen when something with one of the risky words on it is pressed, so that the user is told that and not everything that could be.</summary>
    /// <param name="word">The word that was found, or null when it was found in another way than by its words.</param>
    public static string Consequence(string? word) =>
        word is null ? "This may cost money, or lose something for good." : Money.IsMatch(word) ? "This may cost you money." : "Something may be lost for good.";

    /// <summary>Whether that is about money, and not about losing something. Also when nobody can tell.</summary>
    public static bool MayCostMoney(string? word) => word is null || Money.IsMatch(word) || Amount.IsMatch(word) || Charges.IsMatch(word);

    // Said where something is taken away, and about something else than that.
    private static readonly Regex Charges = Words("will be (?:charged|sent|billed)", "charged?", "charges", "fees?", "costs?", "penalty", "refund(?:ed|s)?", "debiteras", "dras från", "avgift(?:en|er)?", "kostar", "gebyr", "maksu", "gebühr(?:en)?",
        "kosten", "frais", "coûte", "cargo", "tarifa", "costo", "addebit\\p{L}*", "taxa", "opłat\\p{L}*", "poplat\\p{L}*", "díj", "naknada", "такса", "χρέωση", "комисси\\p{L}*", "комісі\\p{L}*");

    /// <summary>The question in the text about taking something away, or null when there is none, or when money or access to an account is spoken of as well.</summary>
    public static string? QuestionAboutLosing(string? text)
    {
        var norm = Normalize(text);
        // A whole page is no question.
        if (norm.Length is 0 or > 2000 || Amount.IsMatch(norm) || AsksForAccess(norm) || Charges.IsMatch(norm) || ElevatedAnywhere.IsMatch(WithoutHarmless(norm)) || DestructiveAnywhere.Matches(norm).Any(m => Money.IsMatch(m.Value))) return null;
        return Question.Matches(norm).Select(m => m.Value.Trim()).FirstOrDefault(q => DestructiveAnywhere.IsMatch(q) || DialogConsequence.IsMatch(q) || RiskPolicyEngine.RecycleBin.IsMatch(q));
    }

    // One sentence. A full stop in the name of a file does not end it, and in Greek the question mark looks like a semicolon.
    private static readonly Regex Question = new(@"(?:[^.!?;]|[.!;](?!\s))+(?:\?|(?<=[\u0370-\u03FF][^.!?;]*);)", RegexOptions.CultureInvariant | RegexOptions.Compiled);

    /// <summary>Whether it says that something can not be had back.</summary>
    public static bool SaysForGood(string? text) => DialogConsequence.IsMatch(Normalize(text));

    /// <summary>True for "OK", "Ja", "Continue" and the like, whose meaning is in the question next to them.</summary>
    public static bool IsPlainYes(string? label) => PlainYes.Contains(Normalize(label).Trim(' ', '.', '!', '…'));

    /// <summary>The text as a person reads it: compatibility forms folded, invisible characters and access-key marks dropped, spaces collapsed.</summary>
    public static string Normalize(string? text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return string.Empty;

        var sb = new StringBuilder(text.Length);
        var pendingSpace = false;
        foreach (var ch in text.Normalize(NormalizationForm.FormKC))
        {
            if (char.IsWhiteSpace(ch) || ch is '_')
            {
                pendingSpace = sb.Length > 0;
                continue;
            }
            if (ch == '&' || CharUnicodeInfo.GetUnicodeCategory(ch) is UnicodeCategory.Format or UnicodeCategory.Control)
                continue;
            if (pendingSpace)
            {
                sb.Append(' ');
                pendingSpace = false;
            }
            sb.Append(ch switch
            {
                '’' or '‘' or '´' => '\'',
                // Romanian is written with either of two look-alike letters.
                'ş' => 'ș', 'Ş' => 'Ș', 'ţ' => 'ț', 'Ţ' => 'Ț',
                _ => ch
            });
        }
        return sb.ToString();
    }

    /// <summary>"btnDeleteAll" and "delete-all_button" read as separate words, for controls that only carry a technical id.</summary>
    public static string SplitIdentifier(string? id)
    {
        if (string.IsNullOrWhiteSpace(id))
            return string.Empty;
        var sb = new StringBuilder(id.Length + 8);
        for (var i = 0; i < id.Length; i++)
        {
            var ch = id[i];
            if (!char.IsLetterOrDigit(ch))
            {
                sb.Append(' ');
                continue;
            }
            var startsWord = i > 0 && char.IsUpper(ch) &&
                             (char.IsLower(id[i - 1]) || (i + 1 < id.Length && char.IsUpper(id[i - 1]) && char.IsLower(id[i + 1])));
            if (startsWord) sb.Append(' ');
            sb.Append(ch);
        }
        return Normalize(sb.ToString());
    }

    internal static Regex Words(params string[] alternatives) => Words(false, alternatives);

    private static Regex Words(bool atStart, string[] alternatives) => new(
        (atStart ? @"^\W*" : @"(?<![\p{L}\p{N}])") +
        "(?:" + string.Join('|', alternatives.OrderByDescending(a => a.Length)) + @")(?![\p{L}\p{N}])",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
}
