using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Memory;

namespace Windfall.Core.Safety;

/// <summary>Recognises fields for passwords, codes and keys by their label, as whole words so "Shipping" is not read as "PIN".</summary>
public static partial class SecretFields
{
    private static readonly Regex Labels = RiskLexicon.Words([
        "passwords?", "passcodes?", "passphrases?", "pin", "pin ?(?:code|kod)", "secret", "secret key", "client secret", "api ?keys?", "private key", "access key",
        "tokens?", "cvv2?", "cvc2?", "security code", "verification code", "one[- ]time code", "otp", "recovery (?:code|key)", "seed phrase",
        "lösenord", "lösenordet", "lösenfras", "pinkod", "säkerhetskod", "säkerhetskoden", "engångskod", "engångslösenord", "verifieringskod", "bekräftelsekod", "api-nyckel", "hemlig nyckel",
        "passord", "adgangskode", "adgangskoden", "sikkerhetskode", "kodeord", "engangskode", "salasana", "tunnusluku", "turvakoodi",
        "passwort", "kennwort", "sicherheitscode", "einmalcode", "mot de passe", "code de sécurité", "code secret", "contraseña", "clave", "código de seguridad",
        "codice di sicurezza", "wachtwoord", "beveiligingscode", "senha", "palavra-passe", "código de segurança", "hasło", "kod zabezpieczający", .. RiskyWords.Of("secret")]);

    // The whole label of a password box in Greek, and half of "postal code" and "discount code".
    private static readonly HashSet<string> Alone = new(StringComparer.OrdinalIgnoreCase) { "κωδικός", "κωδικος" };

    // Long enough never to sit inside an ordinary word, so ids written together ("userpassword") are caught too.
    private static readonly string[] InsideIds = ["password", "passwd", "passcode", "passphrase", "lösenord", "losenord", "passwort", "kennwort", "apikey", "api_key", "clientsecret"];

    private static readonly Regex Cards = RiskLexicon.Words([
        "card ?(?:number|no|nr)", "(?:credit|debit) ?card", "kort(?:ets)? ?(?:nummer|nr)", "(?:kredit|betal|konto)kort(?:snummer|nummer)?", "karten ?nummer", "kreditkarte", "kortin numero", "korttinumero",
        "num[ée]ro de (?:la )?carte", "n[úu]mero de (?:la )?tarjeta", "numero (?:della |di )?carta", "kaartnummer", "n[úu]mero do cart[ãa]o", "numer karty", "[čc][íi]slo karty", "k[áa]rtyasz[áa]m",
        "num[ăa]r(?:ul)? (?:de )?card(?:ului)?", "broj kartice", "[šs]tevilka kartice", "kaardi ?number", "kortel[ėe]s numeris", "kartes numurs", "numru tal-kard", "номер (?:на )?карт(?:ата|ы|и|ки)", "αριθμός κάρτας",
        "mm ?/ ?(?:yy|[åa][åa]|jj|aa|rr)(?:yy)?"]);

    /// <summary>The number on a bank card, for a page that does not say it in the way browsers know.</summary>
    public static bool IsCardLabel(string? name, string? id) => Cards.IsMatch(RiskLexicon.Normalize(name)) || Cards.IsMatch(RiskLexicon.SplitIdentifier(id));

    /// <summary>Whether what somebody says or writes can hold a password, a code or the number on a card. It is kept nowhere then.</summary>
    public static bool MayHold(string words) =>
        // To pin something to the taskbar is no secret, and to pin 4711 is.
        IsSecretLabel(words.Any(char.IsDigit) ? words : Pin().Replace(words, ""), null) || MemoryFact.Of("", words).HoldsCard;

    /// <summary>The same for what was said one after the other. "Enter my PIN" and then "4711" say nothing each on its own.</summary>
    public static bool MayHold(IReadOnlyList<string> said) => said.Any(MayHold) || MayHold(string.Join(" ", said));

    [GeneratedRegex(@"\bpin\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Pin();

    public static bool IsSecretLabel(string? name, string? automationId)
    {
        if (Labels.IsMatch(RiskLexicon.Normalize(name)) || Alone.Contains(RiskLexicon.Normalize(name).Trim(' ', ':', '*')) || Labels.IsMatch(RiskLexicon.SplitIdentifier(automationId)))
            return true;
        return !string.IsNullOrEmpty(automationId) &&
               InsideIds.Any(h => automationId.Contains(h, StringComparison.OrdinalIgnoreCase));
    }
}
