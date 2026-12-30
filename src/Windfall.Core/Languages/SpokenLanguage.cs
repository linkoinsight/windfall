using System.Globalization;
using System.Text.Json;

namespace Windfall.Core.Languages;

/// <summary>
/// Guesses which of Windfall's spoken languages an utterance is in, using only what the user said.
/// Keeps the previous language when the words are too short or could be any language (such as an app name).
/// </summary>
public static class SpokenLanguage
{
    private static readonly string[] OrderedLanguages =
    [
        "en", "sv", "no", "da", "fi", "de", "nl", "fr", "es", "pt", "it", "ro", "pl", "cs", "sk", "hu", "hr", "sl", "bg", "el", "et", "lv", "lt", "ru", "uk", "mt"
    ];

    private static readonly HashSet<string> Supported = new(OrderedLanguages, StringComparer.OrdinalIgnoreCase);

    // High-frequency function words and everyday request words per language, so free-form sentences (not only commands) are recognised too.
    private static readonly Dictionary<string, string[]> CoreWords = new(StringComparer.Ordinal)
    {
        ["en"] = ["the", "is", "it", "how", "to", "of", "a", "an", "in", "on", "for", "can", "do", "i", "are", "not", "make", "go", "going", "and", "that", "this", "with", "from", "have", "what", "when", "where", "which", "would", "could", "should", "please", "send", "delete", "remove", "close", "save", "file", "email", "message", "window", "my", "your", "me", "you", "open", "show", "find", "write", "click", "press", "buy", "pay", "check", "there", "here", "into", "about"],
        ["sv"] = ["och", "att", "jag", "det", "är", "inte", "för", "på", "med", "till", "från", "kan", "ska", "vill", "skicka", "öppna", "stäng", "spara", "ta", "bort", "radera", "mejl", "mejlet", "fil", "filen", "fönster", "fönstret", "den", "här", "där", "vad", "var", "hur", "min", "mitt", "mina", "snälla", "köp", "betala", "skriv", "klicka", "tryck", "sök", "visa", "hitta", "ett", "som"],
        ["no"] = ["og", "jeg", "det", "er", "ikke", "for", "på", "med", "til", "fra", "kan", "skal", "vil", "åpne", "lukk", "lagre", "slett", "fjern", "send", "melding", "meldingen", "fil", "filen", "vindu", "vinduet", "dette", "hva", "hvor", "hvordan", "min", "mitt", "vær", "vennligst", "kjøp", "betal", "skriv", "klikk", "trykk", "søk", "vis", "finn", "meg", "deg", "gjøre", "bytt", "velg", "fane"],
        ["da"] = ["og", "jeg", "det", "er", "ikke", "for", "på", "med", "til", "fra", "af", "kan", "skal", "vil", "åbn", "luk", "gem", "slet", "fjern", "send", "besked", "beskeden", "fil", "filen", "vindue", "vinduet", "dette", "hvad", "hvor", "hvordan", "min", "mit", "venligst", "køb", "betal", "skriv", "klik", "tryk", "søg", "vis", "find", "mig", "dig", "gøre", "skift", "vælg", "efter", "også"],
        ["fi"] = ["ja", "on", "ei", "että", "tai", "mutta", "kun", "jos", "niin", "olen", "voitko", "voisitko", "avaa", "sulje", "tallenna", "poista", "lähetä", "viesti", "tiedosto", "ikkuna", "tämä", "tuo", "mikä", "mitä", "missä", "miten", "kuinka", "minun", "kiitos", "osta", "maksa", "kirjoita", "paina", "napsauta", "etsi", "näytä", "vaihda", "sähköposti", "ruudulla"],
        ["de"] = ["und", "der", "die", "das", "ist", "nicht", "ein", "eine", "einen", "ich", "du", "sie", "wir", "mit", "für", "auf", "von", "zu", "bei", "aus", "bitte", "öffne", "öffnen", "schließe", "speichere", "lösche", "löschen", "sende", "schicke", "nachricht", "datei", "fenster", "dieses", "diese", "was", "wo", "wie", "mein", "meine", "kaufen", "bezahlen", "schreib", "schreibe", "klick", "drücke", "suche", "zeige", "kannst", "könntest"],
        ["nl"] = ["en", "de", "het", "een", "van", "is", "niet", "ik", "je", "jij", "wij", "met", "voor", "op", "naar", "uit", "bij", "alsjeblieft", "alstublieft", "open", "sluit", "bewaar", "verwijder", "verstuur", "stuur", "bericht", "bestand", "venster", "dit", "deze", "wat", "waar", "hoe", "mijn", "koop", "betaal", "schrijf", "typ", "klik", "druk", "zoek", "toon", "kun", "kunt", "opnieuw", "tabblad"],
        ["fr"] = ["et", "le", "la", "les", "un", "une", "des", "est", "pas", "je", "tu", "vous", "nous", "avec", "pour", "sur", "dans", "par", "du", "au", "aux", "ouvre", "ouvrez", "ferme", "enregistre", "supprime", "envoie", "envoyez", "message", "fichier", "fenêtre", "ce", "cette", "cet", "quoi", "où", "comment", "mon", "ma", "mes", "achète", "paie", "écris", "clique", "appuie", "cherche", "montre", "peux", "pouvez", "bonjour", "merci"],
        ["es"] = ["y", "el", "la", "los", "las", "un", "una", "es", "no", "yo", "tú", "con", "para", "por", "en", "del", "al", "favor", "abre", "abrir", "cierra", "guarda", "elimina", "borra", "envía", "enviar", "mensaje", "archivo", "ventana", "este", "esta", "esto", "qué", "dónde", "cómo", "mi", "mis", "compra", "paga", "escribe", "pulsa", "busca", "muestra", "puedes", "podrías", "gracias", "correo"],
        ["pt"] = ["e", "o", "os", "as", "um", "uma", "é", "não", "eu", "você", "tu", "com", "para", "por", "em", "no", "na", "dos", "das", "abre", "abrir", "fecha", "guarda", "salva", "elimina", "exclui", "apaga", "envia", "enviar", "mensagem", "ficheiro", "arquivo", "janela", "este", "esta", "isto", "isso", "qual", "onde", "como", "meu", "minha", "compra", "paga", "escreve", "clica", "pesquisa", "mostra", "podes", "pode", "obrigado", "obrigada"],
        ["it"] = ["e", "il", "lo", "la", "i", "gli", "le", "un", "una", "è", "non", "io", "tu", "con", "per", "su", "in", "da", "di", "del", "della", "apri", "chiudi", "salva", "elimina", "cancella", "invia", "manda", "messaggio", "file", "finestra", "questo", "questa", "cosa", "dove", "come", "mio", "mia", "acquista", "compra", "paga", "scrivi", "clicca", "premi", "cerca", "mostra", "puoi", "grazie", "favore"],
        ["ro"] = ["și", "este", "nu", "eu", "tu", "cu", "pentru", "pe", "în", "din", "la", "de", "un", "o", "deschide", "închide", "salvează", "șterge", "trimite", "mesaj", "mesajul", "fișier", "fișierul", "fereastră", "fereastra", "acest", "această", "asta", "ce", "unde", "cum", "meu", "mea", "cumpără", "plătește", "scrie", "apasă", "caută", "arată", "poți", "mulțumesc", "rog"],
        ["pl"] = ["i", "w", "na", "do", "z", "nie", "jest", "to", "się", "ja", "ty", "dla", "od", "po", "przez", "otwórz", "zamknij", "zapisz", "usuń", "wyślij", "wiadomość", "plik", "okno", "ten", "ta", "co", "gdzie", "jak", "mój", "moja", "moje", "kup", "zapłać", "napisz", "kliknij", "naciśnij", "szukaj", "pokaż", "możesz", "proszę", "dziękuję"],
        ["cs"] = ["a", "je", "ne", "já", "se", "na", "v", "do", "z", "pro", "s", "že", "to", "otevři", "zavři", "ulož", "smaž", "odešli", "pošli", "zpráva", "zprávu", "soubor", "okno", "tento", "tato", "toto", "co", "kde", "jak", "můj", "moje", "kup", "zaplať", "napiš", "klikni", "stiskni", "hledej", "najdi", "ukaž", "můžeš", "prosím", "děkuji", "nebo"],
        ["sk"] = ["a", "je", "nie", "ja", "sa", "na", "v", "do", "z", "pre", "s", "že", "to", "otvor", "zatvor", "ulož", "vymaž", "odošli", "pošli", "správa", "správu", "súbor", "okno", "tento", "táto", "toto", "čo", "kde", "ako", "môj", "moja", "moje", "kúp", "zaplať", "napíš", "klikni", "stlač", "hľadaj", "nájdi", "ukáž", "môžeš", "prosím", "ďakujem", "alebo"],
        ["hu"] = ["és", "a", "az", "egy", "nem", "van", "én", "te", "hogy", "meg", "be", "ki", "fel", "le", "nyisd", "zárd", "mentsd", "töröld", "küldd", "üzenet", "üzenetet", "fájl", "fájlt", "ablak", "ablakot", "ez", "ezt", "mi", "mit", "hol", "hogyan", "saját", "vedd", "fizesd", "írd", "kattints", "nyomd", "keress", "mutasd", "kérlek", "köszönöm", "vagy"],
        ["hr"] = ["i", "je", "ne", "ja", "ti", "se", "na", "u", "za", "od", "do", "sa", "da", "otvori", "zatvori", "spremi", "obriši", "pošalji", "poruku", "poruka", "datoteku", "datoteka", "prozor", "ovaj", "ova", "ovo", "što", "gdje", "kako", "moj", "moja", "kupi", "plati", "napiši", "klikni", "pritisni", "traži", "pronađi", "pokaži", "možeš", "molim", "hvala", "ili"],
        ["sl"] = ["in", "je", "ne", "jaz", "ti", "se", "na", "v", "za", "od", "do", "z", "s", "da", "odpri", "zapri", "shrani", "izbriši", "pošlji", "sporočilo", "datoteko", "datoteka", "okno", "ta", "to", "kaj", "kje", "kako", "moj", "moja", "kupi", "plačaj", "napiši", "klikni", "pritisni", "išči", "poišči", "pokaži", "lahko", "prosim", "hvala", "ali"],
        ["bg"] = ["и", "в", "на", "за", "с", "от", "до", "не", "е", "да", "ще", "съм", "това", "отвори", "затвори", "запази", "изтрий", "изпрати", "съобщение", "файл", "прозорец", "какво", "къде", "как", "мой", "моя", "купи", "плати", "напиши", "кликни", "натисни", "потърси", "покажи", "можеш", "моля", "благодаря", "или"],
        ["el"] = ["και", "το", "τα", "τη", "την", "το", "ένα", "μια", "δεν", "είναι", "για", "με", "σε", "από", "άνοιξε", "κλείσε", "αποθήκευσε", "διέγραψε", "στείλε", "μήνυμα", "αρχείο", "παράθυρο", "αυτό", "τι", "πού", "πώς", "μου", "αγόρασε", "πλήρωσε", "γράψε", "πάτα", "ψάξε", "δείξε", "μπορείς", "παρακαλώ", "ευχαριστώ"],
        ["et"] = ["ja", "on", "ei", "et", "või", "aga", "kui", "ma", "sa", "kas", "see", "seda", "ava", "sulge", "salvesta", "kustuta", "saada", "kiri", "sõnum", "fail", "aken", "mis", "mida", "kus", "kuidas", "minu", "osta", "maksa", "kirjuta", "klõpsa", "vajuta", "otsi", "näita", "palun", "aitäh", "tänan"],
        ["lv"] = ["un", "ir", "nav", "ka", "vai", "bet", "ja", "es", "tu", "ar", "uz", "no", "par", "šis", "šo", "atver", "aizver", "saglabā", "dzēs", "nosūti", "ziņu", "ziņojumu", "fails", "failu", "logs", "logu", "kas", "ko", "kur", "kā", "mans", "mana", "nopērc", "samaksā", "uzraksti", "noklikšķini", "nospied", "meklē", "parādi", "lūdzu", "paldies"],
        ["lt"] = ["ir", "yra", "ne", "kad", "ar", "bet", "jei", "aš", "tu", "su", "į", "iš", "apie", "šis", "šį", "tai", "atidaryk", "uždaryk", "išsaugok", "ištrink", "išsiųsk", "žinutę", "laišką", "failą", "langą", "kas", "ką", "kur", "kaip", "mano", "nupirk", "sumokėk", "parašyk", "spustelėk", "paspausk", "ieškok", "parodyk", "prašau", "ačiū"],
        ["ru"] = ["и", "в", "на", "с", "по", "для", "от", "до", "не", "это", "что", "как", "где", "я", "ты", "вы", "мне", "меня", "мой", "моя", "открой", "закрой", "сохрани", "удали", "отправь", "сообщение", "письмо", "файл", "окно", "купи", "оплати", "напиши", "нажми", "найди", "покажи", "можешь", "пожалуйста", "спасибо", "или"],
        ["uk"] = ["і", "та", "в", "у", "на", "з", "для", "від", "до", "не", "це", "що", "як", "де", "я", "ти", "ви", "мені", "мене", "мій", "моя", "відкрий", "закрий", "збережи", "видали", "надішли", "повідомлення", "лист", "файл", "вікно", "купи", "оплати", "напиши", "натисни", "знайди", "покажи", "можеш", "будь", "ласка", "дякую", "чи", "або"],
        ["mt"] = ["u", "ta", "li", "fil", "fuq", "ma", "għal", "minn", "mhux", "huwa", "jien", "int", "dan", "din", "dak", "iftaħ", "agħlaq", "issejvja", "ħassar", "ibgħat", "messaġġ", "fajl", "tieqa", "x", "fejn", "kif", "tiegħi", "ixtri", "ħallas", "ikteb", "ikklikkja", "agħfas", "fittex", "uri", "tista", "jekk", "jogħġbok", "grazzi", "jew"]
    };

    // Words and multi-word phrases indexed across spoken.json, questions.json, goodbyes.json and CoreWords.
    private static readonly Dictionary<string, (string Lang, int Weight)[]> WordWeights = BuildWordWeights();
    private static readonly (string Phrase, string Lang, int Weight)[] PhraseWeights = BuildPhraseWeights();

    public static IEnumerable<string> Languages => OrderedLanguages;

    /// <summary>Normalizes a language or culture tag ("nb-NO", "sv-SE", "de") to one of Windfall's codes, defaulting to "en".</summary>
    public static string Normalize(string? code)
    {
        if (string.IsNullOrWhiteSpace(code)) return "en";
        var primary = code.Trim().Split(['-', '_'])[0].ToLowerInvariant();
        if (primary is "nb" or "nn") return "no";
        return Supported.Contains(primary) ? primary : "en";
    }

    public static string FromCulture(CultureInfo? culture) => Normalize(culture?.TwoLetterISOLanguageName);

    /// <summary>Detects the spoken language from what the user said, falling back to <paramref name="fallback"/> when unclear.</summary>
    /// <param name="likely">Those the user has in Windows. Another one takes more than a word or two that it has in common with them.</param>
    public static string Detect(string? transcript, string? fallback = null, IEnumerable<string>? likely = null)
    {
        var keep = Normalize(fallback);
        if (string.IsNullOrWhiteSpace(transcript)) return keep;

        // Non-Latin scripts identify the language family straight away.
        var hasGreek = false;
        var hasCyrillic = false;
        var hasUkrainian = false;
        var hasRussianOnly = false;
        foreach (var ch in transcript)
        {
            var lower = char.ToLowerInvariant(ch);
            if (lower is (>= '\u0370' and <= '\u03FF') or (>= '\u1F00' and <= '\u1FFF')) hasGreek = true;
            else if (lower is >= '\u0400' and <= '\u04FF')
            {
                hasCyrillic = true;
                if (lower is 'є' or 'і' or 'ї' or 'ґ') hasUkrainian = true;
                else if (lower is 'ы' or 'э' or 'ё') hasRussianOnly = true;
            }
        }
        if (hasGreek) return "el";

        var words = Letters.Words(transcript);
        if (words.Count == 0) return keep;

        var scores = new Dictionary<string, int>(StringComparer.Ordinal);

        if (hasCyrillic)
        {
            if (hasUkrainian) Add(scores, "uk", 12);
            if (hasRussianOnly) Add(scores, "ru", 12);
            ScoreTokens(scores, transcript, words, onlyCyrillic: true);
            return PickBest(scores, keep is "ru" or "uk" or "bg" ? keep : "ru", onlyCyrillic: true);
        }

        // Distinctive Latin letters that only occur in one or two languages.
        ScoreLetters(scores, transcript);
        ScoreTokens(scores, transcript, words, onlyCyrillic: false);
        var best = PickBest(scores, keep, onlyCyrillic: false);
        if (likely is null) return best;
        var theirs = likely.Select(Normalize).Append(keep).Append("en").ToHashSet(StringComparer.Ordinal);
        if (theirs.Contains(best)) return best;
        var known = scores.Where(s => theirs.Contains(s.Key)).ToDictionary(StringComparer.Ordinal);
        return scores[best] >= known.Values.DefaultIfEmpty(0).Max() + Clearly ? best : PickBest(known, keep, onlyCyrillic: false);
    }

    /// <summary>The language the words themselves tell of, or null when they do not: a name, a word that several have, or a language that is not one of these, which somebody can write in.</summary>
    /// <param name="likely">Those the user has in Windows: what one of them has in common with another language is taken for theirs, and what two of them have in common tells nothing.</param>
    public static string? Told(string? transcript, IReadOnlyCollection<string>? likely = null)
    {
        // Whichever language was spoken before, the words come out the same. The letters alone do not count: others that are not among these have them too.
        string[] theirs = likely is null ? OrderedLanguages : [.. likely.Select(Normalize), "en"];
        if (!theirs.Any(l => l is "ru" or "uk" or "bg")) theirs = [.. theirs, "ru", "uk", "bg"];
        if (theirs.Select(b => Detect(transcript, b, likely)).Distinct().Take(2).ToArray() is not [var language]) return null;
        var words = Letters.Words(transcript!);
        if (language == "en") return IsClearlyEnglish(words, theirs) ? language : null;
        return words.Any(w => IsOf(language, w.Text)) ? language : null;
    }

    private static bool IsOf(string language, string word) => WordWeights.TryGetValue(word, out var of) && of.Any(o => o.Lang == language);

    // Everybody says "email" and "file", "in", "me" and "do" are words of many languages, and "d" and "s" are what is left before or after an apostrophe in several: with these alone it can be any language, also one that Windfall does not know.
    private static readonly HashSet<string> Borrowed = new(StringComparer.Ordinal)
    {
        "email", "mail", "file", "files", "message", "window", "windows", "show", "check", "click", "send", "save", "delete", "close", "press", "chat", "link", "online", "offline", "download", "update",
        "open", "in", "an", "on", "me", "do", "to", "a", "i", "of", "for", "is", "it", "not", "make", "stop", "ok", "okay", "start", "play", "mute", "pause", "so", "no", "as", "at", "or", "all", "am", "has", "was", "will", "man", "s", "t", "m", "d", "re", "ll", "ve"
    };

    // Those that nearly every English sentence has some of, beside the ones above that are used to tell the languages apart.
    private static readonly HashSet<string> Common = new(StringComparer.Ordinal)
    {
        "was", "were", "will", "has", "had", "be", "been", "am", "by", "at", "as", "or", "if", "so", "no", "all", "any", "some", "one", "out", "up", "down", "off", "over", "then", "than", "but", "just", "now", "too", "get", "give", "tell", "did", "does",
        "he", "she", "we", "they", "its", "his", "her", "our", "their", "them", "us", "who", "why", "much", "many", "more", "most", "need", "want", "know", "take", "put", "turn", "look", "s", "t", "m", "re", "ll", "ve", "d", "whats", "dont", "im", "cant", "isnt", "lets"
    };

    /// <summary>At least one word that only English has, none that belongs to another language, and about half of it words that English sentences are made of: a title or a loan word is none.</summary>
    private static bool IsClearlyEnglish(IReadOnlyList<SpokenWord> words, IReadOnlyCollection<string> theirs)
    {
        var (counted, english, only) = (0, 0, false);
        foreach (var word in words.Select(w => w.Text).Where(w => !w.All(char.IsDigit)))
        {
            counted++;
            if (Common.Contains(word) || IsOf("en", word)) { english++; only |= !Borrowed.Contains(word) && !theirs.Any(l => l != "en" && IsOf(l, word)); }
            // Many who speak something else have nothing but English in Windows.
            else if (WordWeights.ContainsKey(word)) return false;
        }
        return only && english * 2 >= counted;
    }

    // More than one word that no other language has.
    private const int Clearly = 6;

    private static void ScoreLetters(Dictionary<string, int> scores, string transcript)
    {
        var seen = new HashSet<char>();
        foreach (var raw in transcript)
        {
            var ch = char.ToLowerInvariant(raw);
            if (!seen.Add(ch)) continue;
            switch (ch)
            {
                case 'ß': Add(scores, "de", 8); break;
                case 'ñ' or '¿' or '¡': Add(scores, "es", 8); break;
                case 'ã': Add(scores, "pt", 8); break;
                case 'õ': Add(scores, "pt", 4); Add(scores, "et", 4); break;
                case 'ł' or 'ą' or 'ę' or 'ś' or 'ć' or 'ń' or 'ź': Add(scores, "pl", 5); break;
                case 'ř' or 'ě' or 'ů': Add(scores, "cs", 8); break;
                case 'ľ' or 'ĺ' or 'ô' or 'ŕ': Add(scores, "sk", 8); break;
                case 'ő' or 'ű': Add(scores, "hu", 8); break;
                case 'ș' or 'ț' or 'ş' or 'ţ' or 'ă': Add(scores, "ro", 7); break;
                case 'ķ' or 'ļ' or 'ņ' or 'ģ': Add(scores, "lv", 8); break;
                case 'ā' or 'ē' or 'ī' or 'ū': Add(scores, "lv", 4); Add(scores, "lt", 3); break;
                case 'ė' or 'į' or 'ų': Add(scores, "lt", 8); break;
                case 'ħ' or 'ġ' or 'ċ': Add(scores, "mt", 8); break;
                case 'æ' or 'ø': Add(scores, "no", 4); Add(scores, "da", 4); break;
                case 'å': Add(scores, "sv", 3); Add(scores, "no", 3); Add(scores, "da", 3); break;
                case 'ä' or 'ö':
                    Add(scores, "sv", 2); Add(scores, "de", 2); Add(scores, "fi", 2); Add(scores, "et", 2); Add(scores, "hu", 1);
                    break;
                case 'ü':
                    Add(scores, "de", 3); Add(scores, "hu", 2); Add(scores, "et", 2);
                    break;
                case 'ç':
                    Add(scores, "fr", 3); Add(scores, "pt", 3);
                    break;
                case 'é' or 'è' or 'ê' or 'à':
                    Add(scores, "fr", 2); Add(scores, "it", 1); Add(scores, "pt", 1);
                    break;
            }
        }
    }

    private static void ScoreTokens(Dictionary<string, int> scores, string transcript, IReadOnlyList<SpokenWord> words, bool onlyCyrillic)
    {
        var plain = $" {string.Join(' ', words.Select(w => w.Text))} ";
        foreach (var (phrase, lang, weight) in PhraseWeights)
        {
            if (onlyCyrillic != (lang is "ru" or "uk" or "bg")) continue;
            if (plain.Contains(phrase, StringComparison.Ordinal)) Add(scores, lang, weight);
        }

        foreach (var word in words)
        {
            if (!WordWeights.TryGetValue(word.Text, out var matches)) continue;
            foreach (var (lang, weight) in matches)
            {
                if (onlyCyrillic != (lang is "ru" or "uk" or "bg")) continue;
                Add(scores, lang, weight);
            }
        }
    }

    private static string PickBest(Dictionary<string, int> scores, string keep, bool onlyCyrillic)
    {
        var best = 0;
        foreach (var score in scores.Values)
            if (score > best) best = score;
        if (best <= 0) return keep;

        // If the current language is tied for best, stay with it rather than flickering on an ambiguous word.
        if (scores.TryGetValue(keep, out var keepScore) && keepScore == best) return keep;
        if (!onlyCyrillic && scores.TryGetValue("en", out var enScore) && enScore == best) return "en";

        foreach (var lang in OrderedLanguages)
        {
            if (onlyCyrillic != (lang is "ru" or "uk" or "bg")) continue;
            if (scores.TryGetValue(lang, out var score) && score == best) return lang;
        }
        return keep;
    }

    private static void Add(Dictionary<string, int> scores, string lang, int weight) =>
        scores[lang] = scores.GetValueOrDefault(lang) + weight;

    private static Dictionary<string, (string Lang, int Weight)[]> BuildWordWeights()
    {
        var byWord = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
        void Put(string word, string lang)
        {
            if (word.Length == 0) return;
            if (!byWord.TryGetValue(word, out var langs)) byWord[word] = langs = new(StringComparer.Ordinal);
            langs.Add(lang);
        }

        foreach (var (lang, words) in CoreWords)
            foreach (var word in words)
                Put(Letters.Plain(word), lang);

        foreach (var (lang, phrase) in ResourcePhrases())
        {
            var tokens = Letters.Words(phrase);
            if (tokens.Count == 1) Put(tokens[0].Text, lang);
        }

        var weights = new Dictionary<string, (string Lang, int Weight)[]>(byWord.Count, StringComparer.Ordinal);
        foreach (var (word, langs) in byWord)
        {
            // Unique words carry strong weight; words shared by many languages carry little.
            var weight = langs.Count switch { 1 => 5, 2 => 3, 3 => 2, _ => 1 };
            weights[word] = [.. langs.Select(l => (l, weight))];
        }
        return weights;
    }

    private static (string Phrase, string Lang, int Weight)[] BuildPhraseWeights()
    {
        var byPhrase = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
        foreach (var (lang, phrase) in ResourcePhrases())
        {
            var tokens = Letters.Words(phrase);
            if (tokens.Count < 2) continue;
            var padded = $" {string.Join(' ', tokens.Select(t => t.Text))} ";
            if (!byPhrase.TryGetValue(padded, out var langs)) byPhrase[padded] = langs = new(StringComparer.Ordinal);
            langs.Add(lang);
        }

        var list = new List<(string Phrase, string Lang, int Weight)>();
        foreach (var (phrase, langs) in byPhrase)
        {
            var weight = langs.Count == 1 ? 6 : langs.Count == 2 ? 3 : 1;
            foreach (var lang in langs) list.Add((phrase, lang, weight));
        }
        return [.. list];
    }

    private static IEnumerable<(string Lang, string Phrase)> ResourcePhrases()
    {
        var asm = typeof(SpokenLanguage).Assembly;

        using (var s = asm.GetManifestResourceStream("spoken.json")!)
        using (var doc = JsonDocument.Parse(s))
        {
            foreach (var lang in doc.RootElement.EnumerateObject())
            {
                foreach (var prop in lang.Value.EnumerateObject())
                {
                    if (prop.NameEquals("notVerb")) continue;
                    if (prop.Value.ValueKind == JsonValueKind.Array)
                    {
                        foreach (var item in prop.Value.EnumerateArray())
                            if (item.GetString() is { Length: > 0 } p) yield return (lang.Name, p);
                    }
                    else if (prop.Value.ValueKind == JsonValueKind.Object)
                    {
                        foreach (var sub in prop.Value.EnumerateObject())
                            foreach (var item in sub.Value.EnumerateArray())
                                if (item.GetString() is { Length: > 0 } p) yield return (lang.Name, p);
                    }
                }
            }
        }

        foreach (var name in new[] { "questions.json", "goodbyes.json" })
        {
            using var s = asm.GetManifestResourceStream(name)!;
            using var doc = JsonDocument.Parse(s);
            foreach (var outer in doc.RootElement.EnumerateObject())
            {
                var isLangOuter = Supported.Contains(outer.Name);
                foreach (var inner in outer.Value.EnumerateObject())
                {
                    var lang = isLangOuter ? outer.Name : inner.Name;
                    if (!Supported.Contains(lang)) continue;
                    foreach (var item in inner.Value.EnumerateArray())
                        if (item.GetString() is { Length: > 0 } p) yield return (lang, p);
                }
            }
        }
    }
}
