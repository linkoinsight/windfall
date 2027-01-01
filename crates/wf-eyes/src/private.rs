//! What nobody may see: which windows, and which fields. The lists are those of 0.17, as data. What the person has set is added to them, never
//! put in their place.
use crate::Private;
use wf_base::text::{clean, is_unseen};

const PROGRAMS: &[&str] = &["1password", "bitwarden", "keepass", "keepassxc", "dashlane", "lastpass", "nordpass", "enpass", "credentialuibroker", "consent", "bankid", "protonpass", "proton pass", "roboform"];
const TITLES: &[&str] = &[
    "password manager", "1password", "bitwarden", "keepass", "inprivate", "incognito", "windows security", "credential manager", "sign in - bank", "online banking", "inkognito", "windows-säkerhet", "lösenordshanterare", "autentiseringsuppgifter",
    "internetbank", "bankid", "windows-sicherheit", "passwort-manager", "online-banking", "navigation privée", "incógnito", "navegación privada", "navigazione in incognito", "privévenster", "nettbank", "netbank", "verkkopankki",
];

/// What Firefox writes behind its name on a private window, in our languages (mozilla-l10n/firefox-l10n, browser-main-private-window-title, read 31 Dec 2026).
const FIREFOX: &[&str] = &[
    "private browsing", "privat surfning", "privat browsing", "privat nettlesing", "yksityinen selaus", "huliðsvafur", "privater modus", "privénavigatie", "navigation privée", "navegación privada", "navegació privada", "navegação privada", "navegação privativa", "navigazione anonima",
    "navigare privată", "tryb prywatny", "anonymní prohlížení", "súkromné prehliadanie", "zasebno brskanje", "privatno pregledavanje", "privát böngészés", "поверително сърфиране", "ιδιωτική περιήγηση", "privaatne veebilehitsemine", "privātā pārlūkošana", "privatus naršymas", "brabhsáil phríobháideach",
    "приватний перегляд", "gizli gezinti",
];
/// How Chrome names one to those who are read to: it does not stand in the title (chromium, IDS_ACCESSIBLE_INCOGNITO_WINDOW_TITLE_FORMAT, read 31 Dec 2026).
const CHROME: &[&str] = &[
    "(incognito)", "(inkognito)", "(anonym)", "(navigation privée)", "(incógnito)", "(incògnit)", "(navegação anónima)", "(modo anônimo)", "(in incognito)", "(anonymní režim)", "(anonimni način)", "(anonimno)", "(inkognitó mód)", "(инкогнито)", "(ανώνυμη περιήγηση)", "(inkognito režīms)",
    "(анонімний перегляд)", "(gizli mod)", "(huliðsgluggi)", "(tryb incognito)",
];
/// Whether a browser says of a window, by its title or its name, that it is a private one. A page about private browsing is none, and no more is a letter
/// that is called "Survey (anonym)": the name of the browser stands before it.
pub(crate) fn is_private_window(name: &str) -> bool {
    let name = plain(name); let name = name.trim();
    let last = name.rsplit(" — ").next().unwrap_or(name);
    CHROME.iter().filter_map(|c| name.strip_suffix(c)).any(|n| split_title(n.trim_end()).last().is_some_and(|b| BROWSERS.contains(&b.trim()))) || FIREFOX.iter().any(|f| last == *f || last.contains(f) && last.contains("firefox"))
}

/// The built-in lists and the person's own.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shield { programs: Vec<String>, titles: Vec<String>, fields: Vec<String> }
impl Shield {
    pub fn new(p: &Private) -> Shield {
        let small = |v: &[String]| v.iter().map(|s| plain(s)).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        Shield { programs: small(&p.programs).iter().map(|s| without_exe(s).to_string()).collect(), titles: small(&p.titles), fields: small(&p.fields) }
    }
    /// `app` is the file name of its program, `title` as it stands on the window.
    pub fn hides_window(&self, app: &str, title: &str) -> bool {
        let (app, title) = (app.to_lowercase(), plain(title));
        let app = without_exe(&app);
        PROGRAMS.contains(&app) || self.programs.iter().any(|p| p == app) || TITLES.iter().any(|t| title.contains(t)) || self.titles.iter().any(|t| title.contains(t.as_str())) || is_bank_page(&title) || is_private_window(&title)
    }
    /// A program or a file that is only named. "LastPass Universal Windows Installer" is LastPass, and so is lastpass_export.csv.
    pub fn hides_name(&self, name: &str) -> bool {
        let small = plain(name);
        // Windows' own dialog for giving somebody rights has an everyday word for a name.
        self.hides_window(&small, &small) || PROGRAMS.iter().filter(|p| **p != "consent").any(|p| small.contains(p)) || self.programs.iter().any(|p| small.contains(p.as_str()))
    }
    pub fn hides_field(&self, name: &str, id: &str) -> bool { is_secret_label(name, id) || !self.fields.is_empty() && { let n = plain(name); let i = plain(id); self.fields.iter().any(|f| n.contains(f.as_str()) || i.contains(f.as_str())) } }
}
fn without_exe(s: &str) -> &str { s.strip_suffix(".exe").unwrap_or(s) }
fn plain(s: &str) -> String { clean(s, false).chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect::<String>().to_lowercase() }

/// Words in small letters. What is neither a letter nor a number divides them.
fn tokens(s: &str) -> Vec<String> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect() }
/// Whether these words stand in it one after the other, whole.
fn has_phrase(words: &[String], phrase: &str) -> bool {
    let n = phrase.split(' ').count();
    words.len() >= n && words.windows(n).any(|w| w.iter().map(String::as_str).eq(phrase.split(' ')))
}
fn has_any(words: &[String], phrases: &[&str]) -> bool { phrases.iter().any(|p| has_phrase(words, p)) }

// ---- fields

const LABELS: &[&str] = &[
    "password", "passwords", "passcode", "passcodes", "passphrase", "passphrases", "pin", "pin code", "pincode", "pin kod", "pinkod", "secret", "secret key", "client secret", "api key", "api keys", "apikey", "apikeys", "private key", "access key", "token", "tokens",
    "cvv", "cvv2", "cvc", "cvc2", "security code", "verification code", "one time code", "otp", "recovery code", "recovery key", "seed phrase",
    "lösenord", "lösenordet", "lösenfras", "säkerhetskod", "säkerhetskoden", "engångskod", "engångslösenord", "verifieringskod", "bekräftelsekod", "api nyckel", "hemlig nyckel",
    "passord", "adgangskode", "adgangskoden", "sikkerhetskode", "kodeord", "engangskode", "salasana", "tunnusluku", "turvakoodi", "passwort", "kennwort", "sicherheitscode", "einmalcode", "mot de passe", "code de sécurité", "code secret", "contraseña", "clave", "código de seguridad",
    "codice di sicurezza", "wachtwoord", "beveiligingscode", "senha", "palavra passe", "código de segurança", "hasło", "kod zabezpieczający",
    "parola", "parolă", "cod de securitate", "cod de verificare", "heslo", "bezpečnostní kód", "ověřovací kód", "kód pin", "bezpečnostný kód", "overovací kód", "jelszó", "biztonsági kód", "ellenőrző kód", "pin kód", "lozinka", "zaporka", "sigurnosni kod", "kontrolni kod", "geslo", "varnostna koda", "potrditvena koda", "koda pin",
    "парола", "паролата", "код за сигурност", "код за потвърждение", "пин", "пин код", "συνθηματικό", "κωδικός πρόσβασης", "κωδικός ασφαλείας", "κωδικός επαλήθευσης", "parool", "salasõna", "turvakood", "kinnituskood", "parole", "drošības kods", "verifikācijas kods", "pin kods", "slaptažodis", "saugos kodas", "patvirtinimo kodas", "pin kodas",
    "пароль", "код безопасности", "код подтверждения", "секретный ключ", "код безпеки", "код підтвердження", "пін", "пін код", "kodiċi tas sigurtà",
];
/// The whole label of a password box in Greek, and half of "postal code" and "discount code".
const ALONE: &[&str] = &["κωδικός", "κωδικος"];
/// Long enough never to sit inside of an ordinary word, so that ids written together ("userpassword") are found too.
const INSIDE_IDS: &[&str] = &["password", "passwd", "passcode", "passphrase", "lösenord", "losenord", "passwort", "kennwort", "apikey", "api_key", "clientsecret"];

/// By its label or its id, as whole words: "Shipping" is not "PIN".
pub fn is_secret_label(name: &str, id: &str) -> bool {
    let words = tokens(&clean(name, false).replace('&', ""));
    if has_any(&words, LABELS) || matches!(words.as_slice(), [one] if ALONE.contains(&one.as_str())) { return true; }
    !id.is_empty() && { let small = id.to_lowercase(); INSIDE_IDS.iter().any(|p| small.contains(p)) || has_any(&split_id(id), LABELS) }
}
/// "txtApiKey" and "user_pin2" as words.
fn split_id(id: &str) -> Vec<String> {
    let c: Vec<char> = id.chars().collect();
    let mut out = String::with_capacity(id.len() + 8);
    for (i, &ch) in c.iter().enumerate() {
        let (before, after) = (i.checked_sub(1).and_then(|p| c.get(p)), c.get(i + 1));
        if ch.is_uppercase() && before.is_some_and(|b| b.is_lowercase() || b.is_uppercase() && after.is_some_and(|a| a.is_lowercase())) { out.push(' '); }
        out.push(ch);
    }
    tokens(&out)
}

// ---- signed in at a bank, known by the title of the page

const BROWSERS: &[&str] = &["google chrome", "chrome", "microsoft edge", "edge", "mozilla firefox", "firefox", "brave", "opera", "vivaldi", "arc", "safari", "chromium", "waterfox"];
const PROFILES: &[&str] = &["work", "personal", "arbete", "privat", "personligt"];
/// Those that write about banks. They come last in the title, where a page cannot put them itself.
const WRITERS: &[&str] = &[
    "google search", "google sök", "google", "bing", "duckduckgo", "startpage", "yahoo search", "ecosia", "wikipedia", "wiktionary", "youtube", "reddit", "linkedin", "x", "twitter", "trustpilot", "app store", "google play", "bloomberg", "reuters", "yahoo finance",
    "dagens industri", "di.se", "svt", "svt nyheter", "bbc", "bbc news", "cnn", "dn", "dagens nyheter", "svd", "svenska dagbladet", "aftonbladet", "expressen", "financial times", "wsj", "cnbc", "marketwatch",
];
const WRITER_HOSTS: &[&str] = &[
    "bing.com", "duckduckgo.com", "startpage.com", "search.yahoo.com", "ecosia.org", "wikipedia.org", "wiktionary.org", "youtube.com", "reddit.com", "linkedin.com", "twitter.com", "x.com", "trustpilot.com", "apps.apple.com", "play.google.com", "bloomberg.com", "reuters.com", "finance.yahoo.com",
    "di.se", "svt.se", "bbc.com", "bbc.co.uk", "cnn.com", "dn.se", "svd.se", "aftonbladet.se", "expressen.se", "ft.com", "wsj.com", "cnbc.com", "marketwatch.com",
];
const PORTAL_WORDS: &[&str] = &["ebank", "e-bank", "ebanking", "e-banking", "netbank", "nettbank", "verkkopankki", "mobilbank"];
const PORTAL_FRONTS: &[&str] = &["online", "privat", "foretag", "ib", "my", "login", "auth", "secure", "banking", "app", "konto", "kund"];
const BANK_HOSTS: &[&str] = &[
    "swedbank", "sparbanken", "seb", "handelsbanken", "nordea", "danskebank", "dnb", "avanza", "nordnet", "lansforsakringar", "skandia", "icabanken", "sbab", "revolut", "wise", "monzo", "starlingbank", "barclays", "hsbc", "lloydsbank", "natwest", "santander", "ing", "rabobank", "abnamro",
    "deutsche-bank", "commerzbank", "sparkasse", "dkb", "n26", "bnpparibas", "societegenerale", "credit-agricole", "boursorama", "bbva", "caixabank", "unicredit", "intesasanpaolo", "kbc", "op", "s-pankki", "aktia", "alandsbanken", "chase", "bankofamerica", "wellsfargo", "citibank", "capitalone",
];
const BANKS: &[&str] = &[
    "swedbank", "sparbanken", "seb", "handelsbanken", "nordea", "danske bank", "dnb", "avanza", "nordnet", "länsförsäkringar", "lansforsakringar", "skandia", "ica banken", "sbab", "revolut", "n26", "monzo", "starling bank", "barclays", "hsbc", "lloyds", "natwest", "santander", "ing", "rabobank", "abn amro",
    "deutsche bank", "commerzbank", "sparkasse", "dkb", "bnp", "société générale", "societe generale", "crédit agricole", "credit agricole", "boursorama", "bbva", "caixabank", "unicredit", "intesa sanpaolo", "kbc", "s pankki", "aktia", "ålandsbanken", "bank of america", "wells fargo", "citibank", "capital one", "american express", "amex",
    "collector bank", "resurs bank", "forex bank", "marginalen bank", "lunar bank",
];
/// Everyday words that are a bank only when they stand alone.
const BANKS_ALONE: &[&str] = &["wise", "wise business", "chase", "chase bank", "jpmorgan chase"];
const FINNISH: &[&str] = &["omat tilit", "tilit", "maksut", "kirjaudu"];
const SIGNED_IN: &[&str] = &[
    "mina konton", "mitt konto", "konton", "kontoöversikt", "mina sidor", "min sida", "min ekonomi", "översikt", "betalningar", "betala och överföra", "överföring", "överföringar", "mina kort", "sparkonto", "innehav", "depå", "portfölj", "logga in", "mitt seb", "min swedbank",
    "min økonomi", "mine konti", "konti", "betalinger", "overføring", "overføringer", "overførsel", "innlogging", "logg inn", "log ind", "omat tilit", "tilit", "maksut", "kirjaudu",
    "my account", "my accounts", "account", "accounts", "account overview", "account summary", "balance", "balances", "transfer", "transfers", "payment", "payments", "statement", "statements", "transaction", "transactions", "my cards", "portfolio", "holdings", "sign in", "log in", "login", "dashboard", "overview", "my barclays", "my hsbc", "my natwest",
    "meine konten", "kontostand", "finanzstatus", "konten", "überweisung", "überweisungen", "umsätze", "anmelden", "mijn rekeningen", "mijn ing", "rekeningen", "overzicht", "inloggen", "mes comptes", "comptes", "virement", "virements", "mon espace", "mon bnp", "connexion",
    "posición global", "mis cuentas", "cuentas", "transferencia", "transferencias", "iniciar sesión", "i miei conti", "conti", "bonifici", "accedi", "as minhas contas", "minhas contas", "contas", "transferência", "transferências", "moje rachunki", "rachunki", "przelewy", "logowanie", "moje účty", "účty", "saját számlák", "conturile mele",
];

/// "Swedbank - Mina konton - Google Chrome" is, "Swedbank aktiekurs - Google Search - Google Chrome" is not. It sees the title only.
pub(crate) fn is_bank_page(title: &str) -> bool {
    let title: String = title.chars().filter(|c| !is_unseen(*c)).map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let mut parts = split_title(&title);
    while parts.last().is_some_and(|p| BROWSERS.contains(&p.to_lowercase().as_str())) {
        parts.pop();
        if parts.len() >= 3 && parts.last().is_some_and(|p| { let p = p.to_lowercase(); PROFILES.contains(&p.as_str()) || p.strip_prefix("profile ").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) }) { parts.pop(); }
    }
    let Some(last) = parts.last() else { return false };
    if parts.iter().any(|p| is_portal(p)) { return true; }
    if WRITERS.contains(&last.to_lowercase().as_str()) || is_writer_host(last) { return false; }
    let words: Vec<Vec<String>> = parts.iter().map(|p| tokens(p)).collect();
    let signed_in = words.iter().any(|w| has_any(w, SIGNED_IN));
    let short = || parts.iter().zip(&words).filter(|(_, w)| w.len() <= 4);
    if signed_in && short().any(|(_, w)| has_any(w, BANKS) || BANKS_ALONE.contains(&w.join(" ").as_str())) { return true; }
    // OP is a Finnish bank, and on the net also the one who began a thread.
    short().any(|(_, w)| has_phrase(w, "op")) && words.iter().any(|w| has_any(w, FINNISH)) || signed_in && short().any(|(_, w)| has_any(w, &["op pohjola", "op ryhmä", "op fi"]))
}
fn split_title(title: &str) -> Vec<String> {
    let c: Vec<char> = title.chars().collect();
    let (mut parts, mut now, mut i) = (Vec::new(), String::new(), 0);
    while let Some(&ch) = c.get(i) {
        let is = |k: usize, want: char| c.get(i + k) == Some(&want);
        let cut = match ch { '|' | '·' | '•' | '»' | '›' => 1, ':' if !(is(1, '/') && is(2, '/')) => 1, ' ' if is(2, ' ') && c.get(i + 1).is_some_and(|d| matches!(d, '-' | '–' | '—' | '/')) => 3, _ => 0 };
        // The space after a dash begins the next divider too: "a - - b".
        if cut > 0 { parts.push(std::mem::take(&mut now)); i += cut; } else { now.push(ch); i += 1; }
    }
    parts.push(now);
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}
/// The names in an address, "https://online.swedbank.se?next=1" as online, swedbank, se. None when it is not one.
fn host(part: &str) -> Option<Vec<String>> {
    if part.contains(' ') { return None; }
    let small = part.to_lowercase();
    let rest = small.strip_prefix("https://").or_else(|| small.strip_prefix("http://")).unwrap_or(&small);
    let names: Vec<String> = rest.split(['/', '?', '#']).next()?.split('.').map(str::to_string).collect();
    (names.len() >= 2 && names.iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))).then_some(names)
}
fn is_portal(part: &str) -> bool {
    let Some(names) = host(part) else { return false };
    (1..=2).any(|ending| {
        let Some(at) = names.len().checked_sub(ending + 1) else { return false };
        let Some(name) = names.get(at) else { return false };
        PORTAL_WORDS.contains(&name.as_str()) || name.starts_with("internetbank") || name.starts_with("onlinebank") || at > 0 && BANK_HOSTS.contains(&name.as_str()) && names.get(at - 1).is_some_and(|f| PORTAL_FRONTS.contains(&f.as_str()))
    })
}
fn is_writer_host(part: &str) -> bool {
    let Some(names) = host(part) else { return false };
    let all = names.join(".");
    WRITER_HOSTS.iter().any(|w| all == *w || all.ends_with(&format!(".{w}"))) || (2..=3).any(|n| names.len().checked_sub(n).and_then(|i| names.get(i)).is_some_and(|x| x == "google"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_in_at_a_bank() {
        for t in [
            "Swedbank - Mina konton - Google Chrome", "Swedbank - Mina konton - Work - Microsoft Edge", "Mina konton | Swedbank - Mozilla Firefox", "SEB - Mina sidor - Google Chrome", "Handelsbanken - Konton - Microsoft Edge", "Nordea - Översikt - Google Chrome", "Avanza - Min ekonomi - Brave",
            "Danske Bank - Account Overview - Microsoft Edge", "DNB - Min økonomi - Chrome", "ING - Mijn ING - Chrome", "Deutsche Bank - Kontostand - Firefox", "BNP Paribas - Mes comptes - Chrome", "Chase - Account Overview - Edge", "OP - Omat tilit - Chrome", "Mina konton - online.swedbank.se",
            "Start - online.swedbank.se", "Mina konton - online.swedbank.se - X - Google Chrome", "Mina konton - https://online.swedbank.se?next=1", "Swed\u{200B}bank - Mina\u{AD} konton - Microsoft\u{200B} Edge",
        ] { assert!(is_bank_page(t), "{t}"); assert!(Shield::default().hides_window("chrome", t), "{t}"); }
        for t in [
            "Swedbank aktiekurs - Google Search - Google Chrome", "Swedbank mina konton - Google Sök - Google Chrome", "Swedbank reports record profit - Reuters - Chrome", "Nordea - Wikipedia - Microsoft Edge", "SEB nyheter - Dagens Industri - Chrome", "GitHub - Account Overview - Google Chrome",
            "Shopping - Overview - Google Chrome", "OP - Overview - Google Chrome", "Step-wise - Overview - Chrome", "TrustRulesTests.cs - Visual Studio Code", "Complete your payment - PayPal", "Slutför betalning - Klarna", "Swedbank mina konton - Google Sök - Personal - Microsoft\u{200B} Edge",
            "Swedbank mina konton - Google Search - www.google.com", "Nordea - Wikipedia - sv.wikipedia.org", "SEB reports profit - www.reuters.com", "OTel Collector - Dashboard - Google Chrome", "Log Collector - Overview - Visual Studio Code", "Lunar Client - Login - Google Chrome", "Lunar Calendar - Overview - Google Chrome", "Car Chase - Overview - Google Chrome", "", " - ",
        ] { assert!(!is_bank_page(t), "{t}"); assert!(!Shield::default().hides_window("chrome", t), "{t}"); }
    }
    #[test]
    fn private_windows() {
        let s = Shield::new(&Private { programs: vec!["Diary.exe".into()], titles: vec!["Läkar\u{200b}intyg".into()], fields: vec!["personnummer".into()] });
        for (app, title) in [("KeePassXC", "x"), ("keepass.exe", ""), ("msedge", "New InPrivate tab - Microsoft\u{200b} Edge"), ("chrome", "Ny inkognitoflik - Google Chrome"), ("chrome", "Swedbank - Internetbanken"), ("explorer", "Windows-säkerhet"), ("diary", "a"), ("winword", "LÄKARINTYG mars.docx")] { assert!(s.hides_window(app, title), "{app} {title}"); }
        for (app, title) in [("notepad", "Untitled - Notepad"), ("chrome", "Sweden - Wikipedia"), ("", "")] { assert!(!s.hides_window(app, title), "{app} {title}"); }
        assert!(s.hides_name("LastPass Universal Windows Installer") && s.hides_name("lastpass_export.csv") && !s.hides_name("Consent form.docx"));
        assert!(s.hides_field("Personnummer *", "") && s.hides_field("", "txtPersonnummer") && !s.hides_field("Namn", "name"));
    }
    #[test]
    fn a_private_window_by_what_its_browser_calls_it() {
        for t in ["Harbour Bakery — Mozilla Firefox Private Browsing", "Mozilla Firefox Private Browsing", "Recept — Mozilla Firefox Privat surfning", "Reseptit — Mozilla Firefox — Yksityinen selaus", "Recettes — Navigation privée de Mozilla Firefox", "Recepty — Anonymní prohlížení Mozilla Firefoxu", "Retseptid — Mozilla Firefox (privaatne veebilehitsemine)"] { assert!(is_private_window(t) && Shield::default().hides_window("firefox", t), "{t}"); }
        for t in ["Harbour Bakery - Google Chrome (Incognito)", "Recept - Google Chrome (Inkognito)", "Rezepte - Google Chrome (anonym)", "Przepisy - Google Chrome (tryb incognito)", "Συνταγές - Google Chrome (Ανώνυμη περιήγηση)"] { assert!(is_private_window(t), "{t}"); }
        for t in ["Private browsing - Wikipedia — Mozilla Firefox", "Private Browsing - Firefox Help — Mozilla Firefox", "Harbour Bakery - Google Chrome", "Privater Modus: so geht es - Google Chrome", "Anonym - Google Chrome", "Interviews (anonym)", "Survey (anonym) - Word", "Brev (anonym)", ""] { assert!(!is_private_window(t), "{t}"); }
    }
    #[test]
    fn secret_fields_by_whole_words() {
        for (n, i) in [("PIN", ""), ("PIN-kod", ""), ("Lösenord", ""), ("Ange din säkerhetskod", ""), ("", "userpassword"), ("", "txtApiKey"), ("Kennwort", ""), ("Κωδικός", ""), ("Κωδικός πρόσβασης", ""), ("Heslo", ""), ("Пароль", ""), ("Jelszó", ""), ("Slaptažodis", ""), ("&Password:", ""), ("", "userPIN"), ("API\u{a0}key", "")] { assert!(is_secret_label(n, i), "{n} {i}"); }
        for (n, i) in [("Shipping list", ""), ("Shopping list", ""), ("Spinning class", ""), ("Typing test", ""), ("Secretary", ""), ("Ταχυδρομικός κωδικός", ""), ("Κωδικός έκπτωσης", ""), ("", "shippingAddress"), ("", ""), ("Postal code", "zip")] { assert!(!is_secret_label(n, i), "{n} {i}"); }
    }
}
