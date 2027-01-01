//! What is never told: what stands in fields for passwords, codes and cards, and pages of a bank one is signed in to.
//! The same rules as in 0.17, with the site's own address to go by, which no page can make up.

/// What the person has asked to have kept private, on top of what is always.
#[derive(Debug, Clone, Default)]
pub struct Private { /** Pages whose title or address holds one of these. */ pub titles: Vec<String>, /** Fields whose name holds one of these. */ pub fields: Vec<String> }

const SECRETS: &str = "password|passwords|passcode|passcodes|passphrase|passphrases|pin|pin code|pin kod|pincode|secret|secret key|client secret|api key|api keys|apikey|private key|access key|token|tokens|cvv|cvv2|cvc|cvc2|csc|security code|verification code|one time code|otp|recovery code|recovery key|seed phrase|\
lösenord|lösenordet|lösenfras|pinkod|säkerhetskod|säkerhetskoden|engångskod|engångslösenord|verifieringskod|bekräftelsekod|api nyckel|hemlig nyckel|passord|adgangskode|adgangskoden|sikkerhetskode|kodeord|engangskode|salasana|tunnusluku|turvakoodi|\
passwort|kennwort|sicherheitscode|einmalcode|mot de passe|code de sécurité|code secret|contraseña|clave|código de seguridad|codice di sicurezza|wachtwoord|beveiligingscode|senha|palavra passe|código de segurança|hasło|kod zabezpieczający|parola|parolă|cod de securitate|cod de verificare|\
heslo|bezpečnostní kód|ověřovací kód|kód pin|bezpečnostný kód|overovací kód|jelszó|biztonsági kód|ellenőrző kód|lozinka|zaporka|sigurnosni kod|kontrolni kod|geslo|varnostna koda|potrditvena koda|koda pin|парола|паролата|код за сигурност|код за потвърждение|пин|пин код|\
συνθηματικό|κωδικός πρόσβασης|κωδικός ασφαλείας|κωδικός επαλήθευσης|parool|salasõna|turvakood|kinnituskood|parole|drošības kods|verifikācijas kods|pin kods|slaptažodis|saugos kodas|patvirtinimo kodas|pin kodas|пароль|код безопасности|код подтверждения|секретный ключ|код безпеки|код підтвердження|пін|пін код|kodiċi tas sigurtà";
/// Written together in a field's id, where they never sit inside an ordinary word.
const INSIDE: [&str; 11] = ["password", "passwd", "passcode", "passphrase", "lösenord", "losenord", "passwort", "kennwort", "apikey", "api_key", "clientsecret"];
const CARDS: &str = "card number|cardnumber|card no|card nr|credit card|creditcard|debit card|kortnummer|kort nummer|kortets nummer|kortnr|kreditkort|kreditkortsnummer|betalkort|betalkortsnummer|kontokort|kartennummer|karten nummer|kreditkarte|kreditkartennummer|kortin numero|korttinumero|numéro de carte|numéro de la carte|numero de carte|\
número de tarjeta|número de la tarjeta|numero de tarjeta|numero carta|numero della carta|numero di carta|kaartnummer|número do cartão|numero do cartao|numer karty|číslo karty|kártyaszám|kártyaszáma|număr card|numărul cardului|broj kartice|številka kartice|kaardi number|kortelės numeris|kartes numurs|номер карты|номер карти|номер картки|номер на картата|αριθμός κάρτας|\
mm yy|mm yyyy|mm åå|mm jj|mm aa|mm rr|expiry date|cc number|cc exp|cc csc";

/// Small letters, one space between words, everything that is no letter or number is such a space; "cardNumber" is two words.
fn words(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push(' ');
    let mut before = ' ';
    for c in text.chars() {
        if wf_base::text::is_unseen(c) { continue; }
        if c.is_alphanumeric() || c == '\u{301}' {
            if c.is_uppercase() && before.is_lowercase() { out.push(' '); }
            out.extend(c.to_lowercase());
        } else if !out.ends_with(' ') { out.push(' '); }
        before = c;
    }
    if !out.ends_with(' ') { out.push(' '); }
    out
}
fn has(words: &str, list: &str) -> bool { list.split('|').any(|p| words.match_indices(p).any(|(i, _)| words[..i].ends_with(' ') && words[i + p.len()..].starts_with(' '))) }

/// Whether a field called that, or whose maker calls it `id`, is for a password, a code, a key or a card.
pub fn is_secret_field(name: &str, id: &str, own: &Private) -> bool {
    let (n, i) = (words(name), words(id));
    // The whole label of a password box in Greek, and half of "postal code" and "discount code".
    if matches!(n.trim(), "κωδικός" | "κωδικος") { return true; }
    has(&n, SECRETS) || has(&n, CARDS) || has(&i, SECRETS) || has(&i, CARDS) || { let i = id.to_lowercase(); INSIDE.iter().any(|h| i.contains(h)) } || { let l = name.to_lowercase(); own.fields.iter().any(|f| !f.trim().is_empty() && l.contains(&f.to_lowercase())) }
}

const TITLES: [&str; 16] = ["password manager", "1password", "bitwarden", "keepass", "credential manager", "sign in - bank", "online banking", "lösenordshanterare", "autentiseringsuppgifter", "internetbank", "bankid", "passwort-manager", "online-banking", "nettbank", "netbank", "verkkopankki"];
const PORTALS: &str = "online|privat|foretag|ib|my|login|auth|secure|banking|app|konto|kund";
const BANK_HOSTS: &str = "swedbank|sparbanken|seb|handelsbanken|nordea|danskebank|dnb|avanza|nordnet|lansforsakringar|skandia|icabanken|sbab|revolut|wise|monzo|starlingbank|barclays|hsbc|lloydsbank|natwest|santander|ing|rabobank|abnamro|deutsche-bank|commerzbank|sparkasse|dkb|n26|bnpparibas|societegenerale|credit-agricole|boursorama|bbva|caixabank|unicredit|intesasanpaolo|kbc|op|s-pankki|aktia|alandsbanken|chase|bankofamerica|wellsfargo|citibank|capitalone";
const BANKS: &str = "swedbank|sparbanken|seb|handelsbanken|nordea|danske bank|dnb|avanza|nordnet|länsförsäkringar|lansforsakringar|skandia|ica banken|sbab|revolut|n26|monzo|starling bank|barclays|hsbc|lloyds bank|lloyds|natwest|santander|ing|rabobank|abn amro|deutsche bank|commerzbank|sparkasse|dkb|bnp paribas|bnp|société générale|societe generale|crédit agricole|credit agricole|boursorama|bbva|caixabank|unicredit|intesa sanpaolo|kbc|s pankki|aktia|ålandsbanken|bank of america|wells fargo|citibank|capital one|american express|amex|collector bank|resurs bank|forex bank|marginalen bank|lunar bank|op pohjola|op ryhmä|op fi|jpmorgan chase|chase bank";
const NO_BANKS: &str = "google|bing|duckduckgo|startpage|yahoo|ecosia|wikipedia|wiktionary|youtube|reddit|linkedin|twitter|x|trustpilot|apple|bloomberg|reuters|di|svt|bbc|cnn|dn|svd|aftonbladet|expressen|ft|wsj|cnbc|marketwatch";
const ACCOUNTS: &str = "mina konton|mitt konto|konton|kontoöversikt|mina sidor|min sida|min ekonomi|översikt|betalningar|betala och överföra|överföring|överföringar|mina kort|sparkonto|innehav|depå|portfölj|logga in|mitt seb|min swedbank|min økonomi|mine konti|konti|betalinger|overføring|overføringer|overførsel|innlogging|logg inn|log ind|omat tilit|tilit|maksut|kirjaudu|my account|my accounts|account|accounts|account overview|account summary|balance|balances|transfer|transfers|payment|payments|statement|statements|transaction|transactions|my cards|portfolio|holdings|sign in|log in|login|dashboard|overview|my barclays|my hsbc|my natwest|\
meine konten|kontostand|finanzstatus|konten|überweisung|überweisungen|umsätze|anmelden|mijn rekeningen|mijn ing|rekeningen|overzicht|inloggen|mes comptes|comptes|virement|virements|mon espace|mon bnp|connexion|posición global|mis cuentas|cuentas|transferencia|transferencias|iniciar sesión|i miei conti|conti|bonifici|accedi|as minhas contas|minhas contas|contas|transferência|transferências|moje rachunki|rachunki|przelewy|logowanie|moje účty|účty|saját számlák|conturile mele";

/// Whether a page must be neither read nor shown nor used.
pub fn is_private_page(title: &str, address: &str, own: &Private) -> bool {
    let host = host_of(address);
    let title: String = title.chars().filter(|c| !wf_base::text::is_unseen(*c)).collect();
    let all = format!("{} - {host}", title.to_lowercase());
    TITLES.iter().any(|p| all.contains(p)) || own.titles.iter().any(|p| !p.trim().is_empty() && all.contains(&p.to_lowercase())) || is_bank(&title, &host)
}
fn is_bank(title: &str, host: &str) -> bool {
    let any = |list: &str, w: &str| list.split('|').any(|l| l == w);
    let labels: Vec<&str> = host.split('.').collect();
    // The part a bank owns: "swedbank" of online.swedbank.se, "hsbc" of www.hsbc.co.uk.
    let owner = match labels.as_slice() { [.., a, b, _] if matches!(*b, "co" | "com" | "org" | "net") && a.len() > 1 => *a, [.., a, _] => *a, _ => "" };
    let is_portal = |l: &str| ["internetbank", "onlinebank"].iter().any(|p| l.starts_with(p)) || matches!(l, "ebank" | "ebanking" | "e-bank" | "e-banking" | "netbank" | "nettbank" | "verkkopankki" | "mobilbank");
    if labels.iter().rev().skip(1).any(|l| is_portal(l)) { return true; }
    let is_bank = any(BANK_HOSTS, owner);
    if is_bank && labels.iter().any(|l| any(PORTALS, l)) { return true; }
    if any(NO_BANKS, owner) { return false; }
    let parts: Vec<String> = title.split(['|', '·', '•', '»', '›', ':']).flat_map(|p| p.split(" - ").flat_map(|p| p.split(" – ")).flat_map(|p| p.split(" — ")).flat_map(|p| p.split(" / "))).map(words).collect();
    if !parts.iter().any(|p| has(p, ACCOUNTS)) { return false; }
    is_bank || parts.iter().any(|p| p.split_whitespace().count() <= 4 && (has(p, BANKS) || matches!(p.trim(), "wise" | "wise business" | "chase")))
}

/// "shop.se" of https://www.shop.se:8080/x. Small letters.
pub fn host_of(address: &str) -> String {
    let rest = address.split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = if host.starts_with('[') { host.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    host.strip_prefix("www.").unwrap_or(host).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_for_secrets() {
        let own = Private { fields: vec!["Klubbnummer".into()], ..Default::default() };
        for (n, i) in [("Password", ""), ("Nytt lösenord", ""), ("PIN", ""), ("Kortnummer", ""), ("Card number", ""), ("MM/YY", ""), ("", "cardNumber"), ("x", "userpassword"), ("One-time code", ""), ("API-nyckel", ""), ("CVC", ""), ("Mot de passe :", ""), ("Κωδικός", ""), ("Ditt klubbnummer", "")] { assert!(is_secret_field(n, i, &own), "{n} {i}"); }
        for (n, i) in [("Shipping", "shipping"), ("Postal code", "postalCode"), ("Discount code", ""), ("Search", "q"), ("Pinnacle", ""), ("Name", "name"), ("Spinning", "spin"), ("Card holder", "holder")] { assert!(!is_secret_field(n, i, &own), "{n} {i}"); }
    }
    #[test]
    fn pages_of_banks() {
        let own = Private { titles: vec!["my diary".into()], ..Default::default() };
        for (t, a) in [("Mina konton", "https://online.swedbank.se/x"), ("Start", "https://online.swedbank.se"), ("Mina konton", "https://www.swedbank.se/privat"), ("Swedbank - Mina konton", "https://a.example"), ("ING - Mijn ING", "https://www.ing.nl"), ("x", "https://internetbanken.minbank.se/a"), ("My Diary", "https://a.example"), ("Swed\u{200b}bank | Mina konton", "https://b.example"), ("Account Overview", "https://www.hsbc.co.uk/")] { assert!(is_private_page(t, a, &own), "{t} {a}"); }
        for (t, a) in [("Swedbank mina konton - Google Search", "https://www.google.com/search?q=swedbank"), ("Nordea - Wikipedia", "https://sv.wikipedia.org/wiki/Nordea"), ("SEB reports profit", "https://www.reuters.com/x"), ("GitHub - Account Overview", "https://github.com"), ("Bolån", "https://www.swedbank.se/bolan"), ("Complete your payment - PayPal", "https://paypal.com"), ("Step-wise - Overview", "https://a.example"), ("Lunar Client - Login", "https://lunar.example")] { assert!(!is_private_page(t, a, &own), "{t} {a}"); }
        assert_eq!((host_of("https://www.Shop.se:80/x?y"), host_of("file:///C:/a"), host_of("http://a@b.c/"), host_of("x")), ("shop.se".into(), "".into(), "b.c".into(), "".into()));
    }
}
