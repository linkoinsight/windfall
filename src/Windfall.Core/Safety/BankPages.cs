using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace Windfall.Core.Safety;

/// <summary>
/// Recognises logged-in bank and broker browser tabs whose window titles omit generic keywords
/// like "internetbank" or "online banking" (for example "Swedbank - Mina konton - Google Chrome"),
/// while avoiding false positives on search results, news articles, and encyclopedias.
/// </summary>
public static partial class BankPages
{
    private static readonly HashSet<string> BrowserNames = new(StringComparer.OrdinalIgnoreCase)
    {
        "Google Chrome",
        "Chrome",
        "Microsoft Edge",
        "Edge",
        "Mozilla Firefox",
        "Firefox",
        "Brave",
        "Opera",
        "Vivaldi",
        "Arc",
        "Safari",
        "Chromium",
        "Waterfox"
    };

    private static readonly HashSet<string> NonBankSites = new(StringComparer.OrdinalIgnoreCase)
    {
        "Google Search",
        "Google Sök",
        "Google",
        "Bing",
        "DuckDuckGo",
        "Startpage",
        "Yahoo Search",
        "Ecosia",
        "Wikipedia",
        "Wiktionary",
        "YouTube",
        "Reddit",
        "LinkedIn",
        "X",
        "Twitter",
        "Trustpilot",
        "App Store",
        "Google Play",
        "Bloomberg",
        "Reuters",
        "Yahoo Finance",
        "Dagens Industri",
        "Di.se",
        "SVT",
        "SVT Nyheter",
        "BBC",
        "BBC News",
        "CNN",
        "DN",
        "Dagens Nyheter",
        "SvD",
        "Svenska Dagbladet",
        "Aftonbladet",
        "Expressen",
        "Financial Times",
        "WSJ",
        "CNBC",
        "MarketWatch"
    };

    public static bool Is(string? title)
    {
        if (string.IsNullOrWhiteSpace(title))
            return false;

        var cleaned = StripFormatAndControl(title);
        var segments = SplitAndStripBrowser(cleaned);
        if (segments.Count == 0)
            return false;

        // Rule 1: Banking portal hostnames run BEFORE NonBankSites so a trailing label/site
        // (e.g. "Mina konton - online.swedbank.se - X - Google Chrome") cannot bypass an explicit portal host.
        if (segments.Any(IsPortalHost))
            return true;

        // Guard against search results, encyclopedias, social sites, and news headlines that mention a bank.
        // Check only the trailing segment (in WebHands format "{title} - {host}", the host comes last and cannot be spoofed by the page title).
        var tail = segments[^1];
        if (NonBankSites.Contains(tail) || NonBankHost().IsMatch(tail))
            return false;

        // Rule 2: Short bank brand segment paired with a post-login account / portal phrase.
        var hasAccountSignal = segments.Any(s => AccountSignal().IsMatch(s));
        if (hasAccountSignal && segments.Any(IsGeneralBankBrandSegment))
            return true;

        // Special guard for "OP" (Finnish bank, also common internet slang "Original Poster"):
        // match only with Finnish account terms or explicit OP bank brand forms.
        if (segments.Any(IsOpBrandSegment) && segments.Any(s => FinnishAccountSignal().IsMatch(s)))
            return true;

        if (hasAccountSignal && segments.Any(IsExplicitOpBrandSegment))
            return true;

        return false;
    }

    private static string StripFormatAndControl(string text)
    {
        var sb = new StringBuilder(text.Length);
        foreach (var ch in text.Normalize(NormalizationForm.FormKC))
        {
            if (CharUnicodeInfo.GetUnicodeCategory(ch) is UnicodeCategory.Format or UnicodeCategory.Control)
                continue;
            sb.Append(ch);
        }
        return sb.ToString();
    }

    private static List<string> SplitAndStripBrowser(string title)
    {
        var segments = Part().Split(title.Trim())
            .Select(s => s.Trim())
            .Where(s => s.Length > 0)
            .ToList();

        while (segments.Count > 0 && BrowserNames.Contains(segments[^1]))
        {
            segments.RemoveAt(segments.Count - 1);

            // Strip optional browser profile label (e.g. "Work", "Personal", "Profile 1") right before the browser name.
            if (segments.Count >= 3 && ProfileLabel().IsMatch(segments[^1]))
                segments.RemoveAt(segments.Count - 1);
        }

        return segments;
    }

    private static bool IsPortalHost(string segment) =>
        GenericBankHost().IsMatch(segment) || BankPortalHost().IsMatch(segment);

    private static bool IsGeneralBankBrandSegment(string segment)
    {
        if (Word().Matches(segment).Count > 4)
            return false;

        return WiseSegment().IsMatch(segment) || ChaseSegment().IsMatch(segment) || GeneralBankBrand().IsMatch(segment);
    }

    private static bool IsOpBrandSegment(string segment) =>
        Word().Matches(segment).Count <= 4 && OpShortBrand().IsMatch(segment);

    private static bool IsExplicitOpBrandSegment(string segment) =>
        Word().Matches(segment).Count <= 4 && OpExplicitBrand().IsMatch(segment);

    [GeneratedRegex(@"[|·•»›]|:(?!//)| [-–—/] ")]
    private static partial Regex Part();

    [GeneratedRegex(@"[\p{L}\p{M}\p{N}]+")]
    private static partial Regex Word();

    [GeneratedRegex(@"^(?:Work|Personal|Arbete|Privat|Personligt|Profile\s+\d+)$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex ProfileLabel();

    [GeneratedRegex(@"^(?:[\w-]+\.)*(?:google\.[a-z]{2,}(?:\.[a-z]{2,})?|bing\.com|duckduckgo\.com|startpage\.com|search\.yahoo\.com|ecosia\.org|wikipedia\.org|wiktionary\.org|youtube\.com|reddit\.com|linkedin\.com|twitter\.com|x\.com|trustpilot\.com|apps\.apple\.com|play\.google\.com|bloomberg\.com|reuters\.com|finance\.yahoo\.com|di\.se|svt\.se|bbc\.com|bbc\.co\.uk|cnn\.com|dn\.se|svd\.se|aftonbladet\.se|expressen\.se|ft\.com|wsj\.com|cnbc\.com|marketwatch\.com)$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex NonBankHost();

    [GeneratedRegex(@"^(?:https?://)?(?:[\w-]+\.)*(?:internetbank\w*|onlinebank\w*|e-?bank(?:ing)?|netbank|nettbank|verkkopankki|mobilbank)\.[a-z]{2,}(?:\.[a-z]{2,})?(?:[/?#]\S*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex GenericBankHost();

    [GeneratedRegex(@"^(?:https?://)?(?:[\w-]+\.)*(?:online|privat|foretag|ib|my|login|auth|secure|banking|app|konto|kund)\.(?:swedbank|sparbanken|seb|handelsbanken|nordea|danskebank|dnb|avanza|nordnet|lansforsakringar|skandia|icabanken|sbab|revolut|wise|monzo|starlingbank|barclays|hsbc|lloydsbank|natwest|santander|ing|rabobank|abnamro|deutsche-bank|commerzbank|sparkasse|dkb|n26|bnpparibas|societegenerale|credit-agricole|boursorama|bbva|caixabank|unicredit|intesasanpaolo|kbc|op|s-pankki|aktia|alandsbanken|chase|bankofamerica|wellsfargo|citibank|capitalone)\.[a-z]{2,}(?:\.[a-z]{2,})?(?:[/?#]\S*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex BankPortalHost();

    [GeneratedRegex(@"^\s*Wise(?:\s+Business)?\s*$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex WiseSegment();

    [GeneratedRegex(@"^\s*(?:Chase(?:\s+Bank)?|JPMorgan\s+Chase)\s*$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex ChaseSegment();

    [GeneratedRegex(@"(?<!\p{L})(?:Swedbank|Sparbanken|SEB|Handelsbanken|Nordea|Danske\s+Bank|DNB|Avanza|Nordnet|Länsförsäkringar|Lansforsakringar|Skandia|ICA\s+Banken|SBAB|Revolut|N26|Monzo|Starling\s+Bank|Barclays|HSBC|Lloyds\s+Bank|Lloyds|NatWest|Santander|ING|Rabobank|ABN\s+AMRO|Deutsche\s+Bank|Commerzbank|Sparkasse|DKB|BNP\s+Paribas|BNP|Société\s+Générale|Societe\s+Generale|Crédit\s+Agricole|Credit\s+Agricole|Boursorama|BBVA|CaixaBank|UniCredit|Intesa\s+Sanpaolo|KBC|S-Pankki|Aktia|Ålandsbanken|Bank\s+of\s+America|Wells\s+Fargo|Citibank|Capital\s+One|American\s+Express|Amex|Collector\s+Bank|Resurs\s+Bank|Forex\s+Bank|Marginalen\s+Bank|Lunar\s+Bank)(?!\p{L})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex GeneralBankBrand();

    [GeneratedRegex(@"(?<!\p{L})OP(?!\p{L})", RegexOptions.CultureInvariant)]
    private static partial Regex OpShortBrand();

    [GeneratedRegex(@"(?<!\p{L})(?:OP-Pohjola|OP\s+Ryhmä|op\.fi)(?!\p{L})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex OpExplicitBrand();

    [GeneratedRegex(@"(?<!\p{L})(?:omat\s+tilit|tilit|maksut|kirjaudu)(?!\p{L})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex FinnishAccountSignal();

    [GeneratedRegex(@"(?<!\p{L})(?:mina\s+konton|mitt\s+konto|konton|kontoöversikt|mina\s+sidor|min\s+sida|min\s+ekonomi|översikt|betalningar|betala\s+och\s+överföra|överföring(?:ar)?|mina\s+kort|sparkonto|innehav|depå|portfölj|logga\s+in|mitt\s+seb|min\s+swedbank|min\s+økonomi|mine\s+konti|konti|betalinger|overføring(?:er)?|overførsel|innlogging|logg\s+inn|log\s+ind|omat\s+tilit|tilit|maksut|kirjaudu|my\s+accounts?|accounts?|account\s+overview|account\s+summary|balances?|transfers?|payments?|statements?|transactions?|my\s+cards|portfolio|holdings|sign\s+in|log\s+in|login|dashboard|overview|my\s+barclays|my\s+hsbc|my\s+natwest|meine\s+konten|kontostand|finanzstatus|konten|überweisung(?:en)?|umsätze|anmelden|mijn\s+rekeningen|mijn\s+ing|rekeningen|overzicht|inloggen|mes\s+comptes|comptes|virements?|mon\s+espace|mon\s+bnp|connexion|posición\s+global|mis\s+cuentas|cuentas|transferencias?|iniciar\s+sesión|i\s+miei\s+conti|conti|bonifici|accedi|as\s+minhas\s+contas|minhas\s+contas|contas|transferências?|moje\s+rachunki|rachunki|przelewy|logowanie|moje\s+účty|účty|saját\s+számlák|conturile\s+mele)(?!\p{L})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex AccountSignal();
}
