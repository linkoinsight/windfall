using System.Text.RegularExpressions;
using Windfall.Core.Languages;

namespace Windfall.Core.Safety;

/// <summary>Recognises fields for passwords, codes and keys by their label, as whole words so "Shipping" is not read as "PIN".</summary>
public static class SecretFields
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

    public static bool IsSecretLabel(string? name, string? automationId)
    {
        if (Labels.IsMatch(RiskLexicon.Normalize(name)) || Alone.Contains(RiskLexicon.Normalize(name).Trim(' ', ':', '*')) || Labels.IsMatch(RiskLexicon.SplitIdentifier(automationId)))
            return true;
        return !string.IsNullOrEmpty(automationId) &&
               InsideIds.Any(h => automationId.Contains(h, StringComparison.OrdinalIgnoreCase));
    }
}
