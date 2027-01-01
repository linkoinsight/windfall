//! Fields and texts that hold what nobody else may know.

use crate::words::{self, C};

/// A field for a password, a code or a key, by what stands on it. Whole words: "Shipping" holds no PIN, and "Max tokens" is a number.
pub fn is_secret_label(label: &str, id: &str) -> bool {
    let w = words::split(label);
    if words::has(&words::hits(&w), C::Secret) || is_code_label(&w) { return true; }
    let low = id.to_lowercase();
    ["password", "passwd", "passcode", "passphrase", "lösenord", "losenord", "passwort", "kennwort", "apikey", "api_key", "clientsecret"].iter().any(|s| low.contains(s)) || (w.is_empty() && words::has(&words::hits(&words::split(&words::split_id(id))), C::Secret))
}
/// "6-digit code", "Ange den sexsiffriga koden", "Code sent to your phone": the word for a code with how long it is or how it came, and no word for what else it might be.
fn is_code_label(w: &[String]) -> bool {
    const HOW_LONG: &[&str] = &["digit", "siffr", "siffer", "sifret", "ciffer", "cifret", "cifre", "stellig", "ziffer", "chiffre", "dígito", "digito", "cifra", "cijfer", "cyfr", "číslic", "ciferný", "místn", "miestn", "számjegy", "jegyű", "znamenk", "mestn", "цифр", "ψηφί", "ψήφι", "numeroi", "kohali", "ciparu", "skaitm", "haneli"];
    const HOW_IT_CAME: &[&str] = &["authenticator", "autentis", "authentif", "authentisi", "autentic", "sms", "texted", "sent", "received", "skicka", "skickats", "fått", "sendt", "modtaget", "gesendet", "erhalten", "gesendeten", "envoyé", "reçu", "enviado", "recibido", "recebido", "inviato", "ricevuto", "verzonden", "ontvangen", "wysłan", "otrzyman", "odeslan", "zaslan", "elküldött", "poslan", "отправ", "присл", "надісл", "изпрат", "σταλ", "lähetet", "gönderilen"];
    const ENTER: &[&str] = &["enter", "type", "input", "digits", "ange", "skriv", "fyll", "mata", "indtast", "tast", "syötä", "geben", "gib", "sie", "eingeben", "voer", "saisir", "saisissez", "entrez", "introduce", "introducir", "ingrese", "ingresa", "insira", "digite", "inserisci", "immetti", "wpisz", "wprowadź", "zadejte", "zadajte", "adja", "meg", "unesite", "vnesite", "въведете", "εισάγετε", "sisestage", "ievadiet", "įveskite", "введите", "введіть", "a", "à", "de", "di", "z", "s", "με", "з", "с", "из", "із"];
    let begins = |w: &str, all: &[&str]| all.iter().any(|s| w.starts_with(s));
    if w.is_empty() || w.len() > 14 || !w.iter().any(|w| is_code_word(w)) { return false; }
    if w.iter().any(|w| begins(w, HOW_IT_CAME)) { return true; }
    let is_long = |w: &str| w.chars().any(|c| c.is_ascii_digit()) || HOW_LONG.iter().any(|s| w.contains(s));
    let hits = words::hits(w);
    w.iter().any(|w| HOW_LONG.iter().any(|s| w.contains(s))) && w.iter().enumerate().all(|(i, t)| is_code_word(t) || is_long(t) || ENTER.contains(&t.as_str()) || hits.iter().any(|h| matches!(h.c, C::Small | C::Own | C::Prep) && h.at <= i && i < h.at + h.len))
}
fn is_code_word(w: &str) -> bool { matches!(w, "code" | "kod" | "koden" | "kode" | "koodi" | "code:" | "código" | "codigo" | "codice" | "cod" | "codul" | "kód" | "kódot" | "kodo" | "koda" | "kodas" | "kodą" | "kods" | "kodu" | "kood" | "код" | "кода" | "κωδικό" | "κωδικός" | "コード" | "代码" | "코드") }
/// "Code", on a page where one shows who one is, and what is to be written there is a number of that kind.
pub(crate) fn is_code_here(text: &str, label: &str, page: &str) -> bool {
    const WHO: &[&str] = &["verif", "authentic", "authentif", "autentic", "autentis", "bekräft", "bekreft", "bekræft", "bestätig", "anmeld", "logga", "logg", "log", "login", "sign", "2fa", "mfa", "factor", "faktor", "tvåsteg", "tostegs", "zweistufig", "two", "connexion", "sesión", "sessão", "accedi", "accesso", "inloggen", "logowan", "přihl", "prihl", "bejelentkez", "prijav", "вход", "войти", "увійти", "подтвержд", "підтвердж", "vahvist", "kirjaudu"];
    let digits = text.trim().chars().filter(|c| c.is_ascii_digit()).count();
    if !(4..=8).contains(&digits) || !text.trim().chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-')) { return false; }
    let w = words::split(label);
    let hits = words::hits(&w);
    let is_bare = w.iter().any(|w| is_code_word(w)) && w.iter().enumerate().all(|(i, t)| is_code_word(t) || matches!(t.as_str(), "enter" | "ange" | "skriv" | "your") || hits.iter().any(|h| h.c == C::Small && h.at <= i && i < h.at + h.len));
    is_bare && page.len() < 2000 && words::split(page).iter().any(|w| WHO.iter().any(|s| if s.len() < 5 { w == s } else { w.starts_with(s) }))
}
/// The form of a card, to which the name on it belongs too: that one may be written, but Enter there sends the form.
pub fn is_about_card(label: &str, id: &str) -> bool { is_card_label(label, id) || [label.to_string(), words::split_id(id)].iter().any(|t| words::has(&words::hits(&words::split(t)), C::Card)) }
pub fn is_card_label(label: &str, id: &str) -> bool {
    let near: String = label.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    if near.strip_prefix("mm/").is_some_and(|y| matches!(y, "yy" | "yyyy" | "åå" | "åååå" | "aa" | "aaaa" | "jj" | "jjjj" | "rr" | "rrrr" | "гг" | "éé" | "vv" | "pp" | "εε" | "ll" | "ss")) { return true; }
    [label.to_string(), words::split_id(id)].iter().any(|t| { let hits = words::hits(&words::split(t)); hits.iter().any(|h| h.c == C::Card && !hits.iter().any(|s| s.c == C::Safe && s.at <= h.at && h.at + h.len <= s.at + s.len)) })
}

/// Thirteen to nineteen digits in groups, whose last one is right (Luhn).
fn holds_card(text: &str) -> bool {
    let adds_up = |d: &[u32]| {
        if !(13..=19).contains(&d.len()) || !d.first().is_some_and(|x| (2..=6).contains(x)) || d.iter().all(|x| Some(x) == d.first()) { return false; }
        d.iter().rev().enumerate().map(|(i, &x)| if i % 2 == 0 { x } else if x > 4 { x * 2 - 9 } else { x * 2 }).sum::<u32>() % 10 == 0
    };
    let mut digits: Vec<u32> = Vec::new();
    let mut gap = 0;
    for c in text.chars().chain("  ".chars()) {
        if let Some(d) = c.to_digit(10) { digits.push(d); gap = 0; continue; }
        gap += 1;
        if gap < 2 && matches!(c, ' ' | '-' | '\u{a0}') { continue; }
        if adds_up(&digits) { return true; }
        digits.clear();
    }
    false
}

/// Keys as services give them out: a known beginning, and at least so many signs without meaning after it.
fn holds_key(text: &str) -> bool {
    const BEGIN: &[(&str, usize)] = &[("sk-", 20), ("sk_live_", 16), ("sk_test_", 16), ("rk_live_", 16), ("rk_test_", 16), ("ghp_", 30), ("gho_", 30), ("ghs_", 30), ("ghu_", 30), ("ghr_", 30), ("github_pat_", 20), ("glpat-", 16), ("gldt-", 16), ("glrt-", 16), ("xoxb-", 16), ("xoxp-", 16), ("xoxa-", 16), ("xoxr-", 16), ("xoxs-", 16), ("xoxe.", 16), ("xapp-", 16), ("AIza", 30), ("ya29.", 20), ("npm_", 30), ("pypi-", 30), ("SG.", 30), ("hf_", 28),
        ("shpat_", 24), ("shpca_", 24), ("shpss_", 24), ("whsec_", 20), ("dop_v1_", 30), ("doo_v1_", 30), ("sq0atp-", 18), ("sq0csp-", 30), ("dckr_pat_", 20), ("glsa_", 24), ("lin_api_", 24), ("ntn_", 30), ("figd_", 24), ("hvs.", 20), ("hvb.", 20), ("PMAK-", 30), ("gsk_", 30), ("xai-", 30), ("pplx-", 30), ("tvly-", 20), ("r8_", 30), ("EAAC", 60), ("AGE-SECRET-KEY-1", 20), ("xprv", 60), ("sntrys_", 30), ("rnd_", 24), ("ATATT3", 30), ("cfut_", 30), ("nvapi-", 30), ("key-", 32)];
    if text.contains("PRIVATE KEY") && text.contains("-----BEGIN") || text.contains("PuTTY-User-Key-File") || text.contains("OPENSSH PRIVATE KEY") { return true; }
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))).filter(|w| w.len() >= 20).any(|w| {
        // Two letters of each size, or a digit: "sk-button-with-a-long-name" is a name.
        let is_mixed = |r: &str| r.bytes().any(|c| c.is_ascii_digit()) || r.bytes().any(|c| c.is_ascii_uppercase()) && r.bytes().any(|c| c.is_ascii_lowercase());
        if BEGIN.iter().any(|(p, n)| w.strip_prefix(p).is_some_and(|r| r.len() >= *n && (is_mixed(r) || p.starts_with("AGE")))) { return true; }
        // Amazon's: twenty capital letters and digits.
        if ["AKIA", "ASIA"].iter().any(|p| w.strip_prefix(p).is_some_and(|r| r.len() == 16 && r.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))) { return true; }
        // A ticket in three parts, the first of which begins with {" in Base64.
        let mut it = w.split('.');
        w.starts_with("eyJ") && it.next().is_some_and(|p| p.len() >= 10) && it.next().is_some_and(|p| p.len() >= 10 && p.starts_with("eyJ")) && it.next().is_some_and(|p| p.len() >= 4)
    })
}
/// `scheme://name:password@host`
fn holds_login(text: &str) -> bool {
    text.match_indices("://").take(200).any(|(at, _)| {
        let rest = text.get(at + 3..).unwrap_or("");
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '"' | '\'' | '<' | '>' | '|')).unwrap_or(rest.len());
        let Some((login, host)) = rest.get(..end).and_then(|r| r.rsplit_once('@')) else { return false };
        login.split_once(':').is_some_and(|(_, p)| !host.is_empty() && p.chars().count() >= 3 && !is_no_value(p, true))
    })
}

/// What stands where a password could stand and is none: a kind, a place for one, or code that gets it from somewhere.
fn is_no_value(v: &str, is_quoted: bool) -> bool {
    let low = v.to_lowercase();
    let bare = low.trim_matches(['"', '\'', ';', ',', ')', '(', '?', '|', '!']);
    if v.chars().count() < 3 || v.chars().all(|c| !c.is_alphanumeric()) || v.starts_with(['<', '{', '[', '$', '%', '(', '!', '&']) && !(is_quoted && v.starts_with(['$', '!', '&', '%', '(']) && !v.starts_with("${") && !v.starts_with("$(") && !v.ends_with('%')) || low.starts_with("***") || low.starts_with("•") || low.starts_with("xxx") || low.starts_with("...") { return true; }
    const NONE: &[&str] = &["string", "str", "text", "bytes", "byte", "bool", "boolean", "int", "integer", "number", "object", "any", "unknown", "void", "null", "none", "nil", "undefined", "true", "false", "required", "optional", "varchar", "char", "nvarchar", "securestring", "password", "passwd", "secret", "token", "pwd", "passphrase", "username", "user", "email", "hidden", "redacted", "example", "placeholder", "your-password", "yourpassword", "your_password", "your-api-key", "your_api_key", "input", "field", "hash", "value", "self", "this", "function", "async", "await", "return", "typeof", "new", "option<string>", "&str"];
    if NONE.contains(&bare) || low.starts_with("your") && low.contains(['-', '_']) || low.contains("://") { return true; }
    if is_quoted { return false; }
    // name(…), a.b.c, a[0], "string | null": code. A password may hold these signs too, but not so.
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '-')) && !s.starts_with(|c: char| c.is_ascii_digit());
    let head = v.split(['(', '[', '<']).next().unwrap_or("");
    if head.len() < v.len() && head.split(['.', ':', '\\']).filter(|p| !p.is_empty()).all(ident) && !head.is_empty() { return true; }
    let trimmed = v.trim_end_matches([';', ',', ')', '?']);
    let dots: Vec<&str> = trimmed.split('.').collect();
    if dots.len() >= 2 && dots.iter().all(|d| ident(d) && !d.contains(|c: char| c.is_ascii_digit())) && !v.ends_with('.') { return true; }
    // A place: /run/secrets/x, C:\a, ./x, ~/x
    v.starts_with(['/', '.', '~', '\\']) && v.chars().skip(1).any(|c| matches!(c, '/' | '\\')) || v.get(1..3).is_some_and(|c| c == ":\\" || c == ":/")
}
/// These words, or one of them: what tells about a password instead of being one.
fn is_prose(words: &[String]) -> bool { let h = words::hits(words); h.iter().any(|h| matches!(h.c, C::Prose | C::Small | C::Not | C::If | C::Prep | C::HowTo | C::Can)) }

/// `password=x`, "PIN: 4711", `"apiKey": "x"`, `Authorization: Bearer x`.
fn holds_assignment(text: &str) -> bool {
    let b = text.as_bytes();
    for (at, sign) in text.match_indices(['=', ':', '：']).take(20_000) {
        let (before, after) = (at.checked_sub(1).and_then(|i| b.get(i)).copied().unwrap_or(b' '), b.get(at + sign.len()).copied().unwrap_or(b' '));
        if matches!(after, b'=' | b':' | b'~' | b'>') || matches!(before, b'=' | b'!' | b'<' | b'>' | b':' | b'~' | b'+') || sign == ":" && after == b'/' && b.get(at + 2) == Some(&b'/') { continue; }
        // What stands before it, back to where something else ends.
        let line = text.get(..at).unwrap_or("");
        let left = line.trim_end().trim_end_matches(['"', '\'', '`', ']', '*', '?', '_']).trim_end();
        let mut from = left.len();
        for (n, (i, c)) in left.char_indices().rev().enumerate() { if n >= 60 || matches!(c, '\n' | '\r' | ',' | ';' | '{' | '}' | '(' | ')' | '<' | '>' | '=' | '"' | '\'' | '`' | '[' | '!' | '?' | '|' | '*' | '•' | '\t' | '&') || c == '.' && left.get(i + 1..).is_some_and(|r| r.starts_with(' ')) { break; } from = i; }
        let name = left.get(from..).unwrap_or("");
        if name.len() < 3 && !name.eq_ignore_ascii_case("pw") { continue; }
        let is_in_address = line.rsplit(char::is_whitespace).next().is_some_and(|w| w.contains("://"));
        let words = words::split(&words::split_id(name));
        let Some(last) = words.last() else { continue };
        let hits = words::hits(&words);
        const COUNTED: &[&str] = &["max", "min", "num", "total", "count", "csrf", "xsrf", "next", "page", "input", "output", "prompt", "eos", "bos", "pad", "special", "stop", "per", "sync", "cancel", "cancellation", "design", "syntax", "rolling", "bowling", "push", "device", "continuation", "sync"];
        let is_told = |w: &str| matches!(w, "token" | "secret" | "pin" | "пин" | "пін" | "clave" | "κωδικος" | "κωδικός") && (words.len() == 1 || !words.iter().any(|w| COUNTED.contains(&w.as_str())));
        // "password for the router: …" is one too.
        let is_named = |h: &words::Hit| h.c == C::Secret && (h.at + h.len == words.len() || sign != "=" && words.len() - h.at - h.len <= 4 && words.get(h.at + h.len).is_some_and(|w| PLACES.contains(&w.as_str())));
        let joined = words.concat();
        // Alone these two are words like others.
        let is_loose = matches!(last.as_str(), "token" | "tokens" | "secret" | "secrets") && !hits.iter().any(|h| h.c == C::Secret && h.len > 1);
        let is_name = last != "tokens" && (hits.iter().any(is_named) || is_told(last) || last == "pwd" && (sign != "=" || !name.ends_with("PWD")) || last == "pass" && words.len() <= 3 && !words.iter().any(|w| matches!(w.as_str(), "boarding" | "season" | "bus" | "day" | "ski" | "train" | "first" | "second" | "last")) && { let far = line.char_indices().rev().nth(120).map_or(0, |(i, _)| i); words::split(line.get(far..).unwrap_or("")).iter().any(|w| matches!(w.as_str(), "login" | "user" | "username" | "account" | "email" | "logga" | "användare" | "användarnamn" | "konto" | "benutzer")) } || ["passwd", "apikey", "accountkey", "sharedaccesskey", "secretkey", "accesskey", "clientsecret", "psk", "wpakey"].iter().any(|k| joined.ends_with(k)));
        let rest = text.get(at + sign.len()..).unwrap_or("");
        let value = rest.trim_start_matches([' ', '\t']);
        if last == "authorization" || last == "bearer" { let mut it = value.trim_start_matches(['"', '\'']).split_whitespace(); if let (Some(kind), Some(v)) = (it.next(), it.next()) && matches!(kind.to_lowercase().as_str(), "bearer" | "basic" | "token") { let v = v.trim_matches(['"', '\'', ',', ';', '}', ')']); if v.len() >= 12 && !is_no_value(v, false) { return true; } } }
        if !is_name || is_in_address && !words::has(&hits, C::Secret) || rest.len() - value.len() > 8 { continue; }
        // "How do I reset my password: …", and a word that has it inside of another: "password policy".
        if words.len() > 5 && is_prose(words.get(..words.len() - 1).unwrap_or_default()) && sign == ":" && words.len() > 7 { continue; }
        let line = value.lines().next().unwrap_or("");
        let quote = line.chars().next().filter(|c| matches!(c, '"' | '\'' | '`' | '“' | '„' | '«' | '”'));
        let v: String = match quote { Some(q) => line.chars().skip(1).take_while(|c| *c != q && !matches!((q, *c), ('“' | '„' | '”', '”' | '“') | ('«', '»'))).collect(), None => line.chars().take_while(|c| !c.is_whitespace() && !matches!(c, ',' | '"' | '\'' | '<' | '&')).collect() };
        if is_no_value(&v, quote.is_some()) || v.chars().count() > 600 || is_loose && (v.contains(' ') || v.chars().count() < 8 && !v.contains(|c: char| c.is_ascii_digit())) { continue; }
        if quote.is_none() {
            let v = v.trim_end_matches(['.', ';', ')', '!']);
            let more: Vec<String> = words::split(&line.split_whitespace().take(5).collect::<Vec<_>>().join(" "));
            let has_digit = v.contains(|c: char| c.is_ascii_digit());
            // "Password: at least 8 characters" tells about it. "Password: hunter2 for the router" does not.
            if v.chars().count() < 3 || sign != "=" && (!has_digit && (more.len() > 1 && more.first().is_some_and(|w| ELSEWHERE.contains(&w.as_str())) || is_prose(more.get(1..).unwrap_or_default()) || more.len() == 1 && is_prose(&more)) || has_digit && is_prose(&words::split(v))) { continue; }
            // Code: `let token = next;`, `password: str,`
            if line.trim_end().ends_with([';', '{', '(']) && !has_digit && v.chars().all(|c| c.is_alphanumeric() || c == '_') && text.contains(['{', '(']) { continue; }
        } else if !v.contains(|c: char| c.is_ascii_digit()) && v.split_whitespace().count() > 1 && is_prose(&words::split(&v)) { continue; }
        return true;
    }
    false
}

/// "Password: see Bitwarden", "ask Anna".
const ELSEWHERE: &[&str] = &["see", "ask", "stored", "kept", "se", "fråga", "spørg", "spør", "katso", "kysy", "siehe", "frag", "zie", "vraag", "voir", "demander", "ver", "véase", "vedi", "chiedi", "vezi", "zobacz", "viz", "pozri", "lásd", "vidi", "glej", "виж", "δες", "vaata", "skatīt", "žr", "смотри", "див", "ara"];
/// The name on one line and what it is on the next, as it stands in a list somebody has made for themselves.
fn holds_below(text: &str) -> bool {
    let mut before: Option<bool> = None;
    text.lines().map(str::trim).filter(|l| !l.is_empty()).take(20_000).any(|line| {
        let name = before.take();
        if line.len() <= 60 {
            let w = words::split(line);
            let is_pin = w.len() == 1 && matches!(w.first().map(String::as_str), Some("pin" | "пин" | "пін"));
            if is_pin || !matches!(w.first().map(String::as_str), Some("token" | "tokens" | "secret" | "secrets" | "passwords")) && words::hits(&w).iter().any(|h| h.c == C::Secret && h.len == w.len()) { before = Some(is_pin || w.iter().any(|w| ["kod", "cod", "pin", "код"].iter().any(|k| w.contains(k)))); return false; }
        }
        let Some(is_code) = name else { return false };
        if line.contains(char::is_whitespace) || line.len() > 80 || is_no_value(line, false) { return false; }
        let (digits, letters) = (line.chars().filter(char::is_ascii_digit).count(), line.chars().filter(|c| c.is_alphabetic()).count());
        digits > 0 && letters > 0 && line.chars().count() >= 6 && !is_prose(&words::split(line)) || is_code && letters == 0 && (4..=8).contains(&digits) && line.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ' '))
    })
}
/// "Koden till larmet är 4821": what opens a door, by a number.
fn holds_door(text: &str) -> bool {
    const CODES: &[&str] = &["code", "combination", "pin", "kod", "koden", "nyckel", "kombinationen", "kode", "koodi", "zahlencode", "código", "clave", "codice", "kód", "код", "cod", "koda", "kodas", "kods", "κωδικός"];
    const DOORS: &[&str] = &["alarm", "gate", "door", "frontdoor", "safe", "lock", "padlock", "garage", "entrance", "larmet", "larm", "porten", "dörren", "ytterdörren", "kassaskåpet", "låset", "hänglåset", "garaget", "entrén", "grinden", "cykellåset", "alarmen", "døren", "døra", "ytterdøra", "låsen", "pengeskabet", "safen", "garasjen", "oven", "hälyttimen", "lukon", "tür", "haustür", "tor", "tresor", "schloss", "alarmanlage", "deur", "voordeur", "kluis", "slot", "poort", "porte", "portail", "coffre", "alarme", "serrure", "puerta", "alarma", "cerradura", "porta", "cancello", "allarme", "cassaforte", "portão", "cofre", "fechadura", "drzwi", "bramy", "sejfu", "alarmu", "dveří", "trezoru", "zámku", "brány", "двери", "сейфа", "сигнализации", "домофона", "дверей", "ajtó", "riasztó", "széf"];
    text.lines().take(5000).any(|line| {
        if line.len() > 400 || !line.bytes().any(|c| c.is_ascii_digit()) { return false; }
        let w = words::split(line);
        let Some(code) = w.iter().position(|x| CODES.contains(&x.as_str())) else { return false };
        // An error, a colour, a town: other codes there are.
        if code > 0 && w.get(code - 1).is_some_and(|b| !matches!(b.as_str(), "the" | "a" | "my" | "our" | "new" | "and" | "is" | "la" | "le" | "el" | "il" | "der" | "die" | "de" | "nya" | "min" | "vår" | "och" | "o") && !DOORS.contains(&b.as_str())) { return false; }
        let Some(door) = w.iter().position(|x| DOORS.contains(&x.as_str())).filter(|d| d.abs_diff(code) <= 4) else { return false };
        w.iter().enumerate().skip(code.max(door) + 1).take(4).any(|(i, x)| (3..=8).contains(&x.len()) && x.bytes().all(|c| c.is_ascii_digit()) && !w.get(i + 1).is_some_and(|n| matches!(n.as_str(), "kr" | "sek" | "eur" | "usd" | "nok" | "dkk" | "euro" | "dollars" | "mm" | "cm" | "kg")))
    })
}
/// `<password>solros</password>`
fn holds_element(text: &str) -> bool {
    text.match_indices("</").take(2000).any(|(at, _)| {
        let name = text.get(at + 2..).and_then(|r| r.split_once('>')).map_or("", |(n, _)| n.trim());
        if name.is_empty() || name.len() > 60 { return false; }
        // The value itself, or one more shell around it.
        let before = text.get(..at).unwrap_or("");
        let Some((_, inner)) = before.rsplit_once('<').and_then(|_| before.rsplit_once(&format!("<{name}"))).and_then(|(b, r)| r.split_once('>').map(|(_, i)| (b, i))) else { return false };
        let value = inner.split(['<', '>']).filter(|p| !p.trim().is_empty()).max_by_key(|p| usize::from(!inner.contains(&format!("<{p}")) && !inner.contains(&format!("</{p}"))) * 1000 + p.len().min(900)).unwrap_or("").trim();
        inner.len() < 400 && inner.matches("</").count() <= 2 && words::hits(&words::split(&words::split_id(name))).iter().any(|h| h.c == C::Secret) && !is_no_value(value, true) && !is_prose(&words::split(value)) && !value.contains(char::is_whitespace)
    })
}
/// Twelve words or more that mean nothing together, after what such a row is called.
fn holds_phrase(text: &str) -> bool {
    let low = text.to_lowercase();
    ["seed phrase", "recovery phrase", "mnemonic", "secret phrase", "seed words", "seedfras", "återställningsfras", "wiederherstellungsphrase", "phrase de récupération", "frase de recuperación", "frase di recupero", "fraza odzyskiwania"].iter().any(|n| low.match_indices(n).take(20).any(|(at, _)| {
        let rest = low.get(at + n.len()..).unwrap_or("");
        let row = rest.split_whitespace().map(|w| w.trim_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | ')' | '"' | '='))).filter(|w| !w.is_empty() && *w != "is").take(12);
        let row: Vec<&str> = row.collect();
        row.len() == 12 && row.iter().all(|w| (3..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase())) && !row.iter().any(|w| matches!(*w, "the" | "and" | "for" | "your" | "with" | "that" | "this" | "you" | "are" | "not" | "write" | "somewhere" | "paper"))
    }))
}
/// "Sunflower is my password", "1234 is my pin": the other way round.
fn holds_turned(line: &str) -> bool {
    let raw: Vec<&str> = line.split_whitespace().collect();
    (1..raw.len()).take(200).any(|i| {
        let at = |n: usize| raw.get(n).map(|w| w.trim_matches(['"', '\'', ',', '.', '!', '“', '”']).to_lowercase()).unwrap_or_default();
        if !IS.iter().any(|(_, all)| all.contains(&at(i).as_str())) || !MINE.contains(&at(i + 1).as_str()) { return false; }
        // What is told about ends there, or a sentence does.
        let end = raw.iter().enumerate().skip(i + 2).find(|(_, w)| w.ends_with(['.', '!', ',', ';', '?'])).map_or(raw.len(), |(n, _)| n + 1);
        let name = words::split(&raw.get(i + 2..end).unwrap_or_default().join(" "));
        if name.is_empty() || name.len() > 5 || raw.get(end - 1).is_some_and(|w| w.ends_with('?')) || !words::hits(&name).iter().any(|h| h.c == C::Secret && h.at == 0) { return false; }
        if name.len() > 1 && !words::hits(&name).iter().any(|h| h.c == C::Secret && h.len == name.len()) && !name.get(1).is_some_and(|w| PLACES.contains(&w.as_str()) || w == "for") { return false; }
        let v = raw.get(i - 1).map_or("", |w| w.trim_matches(['"', '\'', ',', '“', '”']));
        let has_digit = v.contains(|c: char| c.is_ascii_digit());
        let is_first = i == 1 || raw.get(i - 2).is_some_and(|w| w.ends_with(['.', ':', ',', ';', '!']));
        v.chars().count() >= 4 && (has_digit || is_first && v.chars().all(char::is_alphanumeric) && !is_prose(&words::split(v)) && !matches!(v.to_lowercase().as_str(), "this" | "that" | "here" | "what" | "where" | "which" | "there" | "detta" | "denna" | "detaljen" | "här" | "dette" | "denne" | "dies" | "dieses" | "hier" | "welches" | "celui" | "voici" | "ceci" | "quel" | "esta" | "este" | "esto" | "cual" | "cuál" | "questa" | "questo" | "quale" | "isto" | "isso" | "qual" | "tämä" | "deze" | "welk" | "security" | "tohle" | "toto"))
    })
}

/// "is", in each language that has a word for it.
const IS: &[(&str, &[&str])] = &[("en", &["is", "was", "equals", "becomes"]), ("sv", &["är", "var", "blir", "lyder"]), ("no", &["er", "var", "blir", "lyder"]), ("da", &["er", "var", "bliver", "lyder"]), ("fi", &["on", "oli"]), ("de", &["ist", "war", "lautet", "heißt", "heisst"]), ("nl", &["is", "was", "luidt"]), ("fr", &["est", "était"]), ("es", &["es", "era"]), ("pt", &["é", "e", "era"]), ("it", &["è", "e", "era"]), ("ro", &["este", "e", "era"]), ("pl", &["to", "jest", "brzmi"]),
    ("cs", &["je", "zní", "bylo"]), ("sk", &["je", "znie", "bolo"]), ("hu", &["az", "ez"]), ("hr", &["je", "glasi"]), ("sl", &["je", "se glasi"]), ("bg", &["е"]), ("el", &["είναι", "ειναι"]), ("et", &["on"]), ("lv", &["ir"]), ("lt", &["yra"]), ("ru", &["это", "есть", "такой"]), ("uk", &["це", "є", "такий"]), ("mt", &["hija", "huwa", "hi", "hu"]), ("tr", &[]), ("vi", &["là"]), ("id", &["adalah", "ialah"]), ("hi", &["है"]), ("ar", &["هي", "هو"]), ("he", &["היא", "הוא"])];
/// Whose it is, also after its name: "parola mea", "ο κωδικός μου".
const MINE: &[&str] = &["my", "our", "his", "her", "their", "min", "mitt", "mina", "mine", "vår", "vårt", "våra", "hans", "hennes", "mein", "meine", "unser", "unsere", "mijn", "onze", "ons", "mon", "ma", "mes", "notre", "mi", "mis", "nuestra", "nuestro", "mia", "mio", "nostra", "nostro", "meu", "minha", "nossa", "nosso", "mea", "meu", "noastră", "moje", "mój", "moja", "nasze", "můj", "mé", "naše", "môj", "moj", "мой", "моя", "наш", "моят", "моята", "ми", "μου", "μας", "minu", "mu", "meie", "mana", "mans", "mūsu", "mano", "mūsų", "мій", "tiegħi", "tagħna", "minun", "meidän", "benim", "az én", "saya"];
/// It says whose it is in the word itself.
const MINE_INSIDE: &[&str] = &["salasanani", "jelszavam", "şifrem", "parolam"];
/// Words that belong to it without being "is": "password for the router is …".
const PLACES: &[&str] = &["for", "to", "on", "of", "at", "in", "till", "för", "på", "til", "zum", "zur", "für", "fürs", "vom", "von", "beim", "du", "de", "del", "della", "do", "da", "la", "voor", "van", "op", "la", "al", "per", "k", "ke", "na", "od", "do", "за", "от", "для", "от", "на", "до", "від", "για", "του", "της", "ta", "tal", "għal", "za", "de", "pour", "pentru", "hoz", "jaoks", "lai", "skirtas", "för"];

/// "My password is sunflower", in any of the languages, and "PIN 4711".
fn holds_sentence(text: &str) -> bool {
    text.lines().any(|line| {
        if line.len() > 20_000 { return false; }
        let raw: Vec<&str> = line.split_whitespace().collect();
        // Where each piece begins, counted in the words the table knows.
        let mut starts = Vec::with_capacity(raw.len());
        let mut all: Vec<String> = Vec::new();
        for r in &raw { starts.push(all.len()); all.extend(words::split(r)); }
        let mut names: Vec<(usize, usize, u64, bool)> = words::hits(&all).iter().filter(|h| h.c == C::Secret).map(|h| (h.at, h.at + h.len, h.langs, false)).collect();
        // "PIN" and "token" count alone, and here each piece may stand alone.
        for (i, r) in raw.iter().enumerate() { let w = words::split(r); if w.len() == 1 && w.first().is_some_and(|w| w != "tokens") && let Some(h) = words::hits(&w).iter().find(|h| h.c == C::Secret) { let s = starts.get(i).copied().unwrap_or(0); names.push((s, s + 1, h.langs, w.iter().any(|w| matches!(w.as_str(), "secret" | "token" | "tokens")))); } }
        names.into_iter().any(|(from, end, langs, is_loose)| {
            let (Some(piece), Some(head)) = (starts.iter().rposition(|s| *s < end), starts.iter().rposition(|s| *s <= from)) else { return false };
            let Some(name) = raw.get(piece) else { return false };
            // The word goes on after it (パスワードは…), or something else has begun.
            if name.ends_with(['?', '.', '!', ';', ')', ',']) || starts.get(piece + 1).copied().unwrap_or(all.len()) > end { return false; }
            // "The length of the password is …": something else is told about.
            let before = |n: usize| head.checked_sub(n).and_then(|i| raw.get(i)).map(|w| w.to_lowercase()).unwrap_or_default();
            let is_article = |w: &str| matches!(w, "the" | "a" | "la" | "le" | "el" | "il" | "l" | "het" | "de" | "das" | "des" | "dem" | "your" | "ditt" | "din") || MINE.contains(&w);
            let owner = if is_article(&before(1)) && before(1) != "de" { before(2) } else { before(1) };
            if matches!(owner.as_str(), "of" | "de" | "del" | "della" | "di" | "du" | "des" | "da" | "do" | "van" | "von" | "av" | "af" | "to" | "του" | "about" | "om" | "über" | "a" | "with" | "without" | "med" | "utan") && head > 1 { return false; }
            let is_mine = (1..=3).any(|n| MINE.contains(&before(n).as_str())) || MINE_INSIDE.iter().any(|m| name.to_lowercase().contains(m));
            let next = raw.get(piece + 1..).unwrap_or_default();
            let is_word = |w: &str| w.trim_matches([',', ':', '“', '"']).to_lowercase();
            let is_is = |i: usize| next.get(i).is_some_and(|w| { let w = is_word(w); matches!(w.as_str(), "=" | "–" | "—" | "-" | "->" | "→") || IS.iter().any(|(l, all)| (words::is_lang(langs, l) || *l == "en" && name.is_ascii()) && all.contains(&w.as_str())) });
            let is_owned = next.first().is_some_and(|w| MINE.contains(&is_word(w).as_str()) || is_word(w).starts_with("tiegħ"));
            // Straight after it, or after what it is for.
            let mut at = 0;
            while at < 5 && at < next.len() && !is_is(at) { if at == 0 && !is_owned && !next.first().is_some_and(|w| PLACES.contains(&is_word(w).split('-').next().unwrap_or(""))) { break; } at += 1; }
            let has_is = is_is(at);
            let value = next.get(if has_is { at + 1 } else { usize::from(is_owned) }..).unwrap_or_default();
            let Some(first) = value.first() else { return false };
            let v = first.trim_matches(['"', '\'', '.', ',', '!', '”', '“', '(', ')', '«', '»', '`', ';', '„', '*']);
            let has_digit = v.contains(|c: char| c.is_ascii_digit());
            let one = words::split(v);
            // "hunter2", "4711": alone enough. Not "2027-01-01", "8GB" is said of something else.
            let is_like_one = v.chars().count() >= 4 && has_digit && !v.contains('/') && !(v.contains("://")) && (v.contains(char::is_alphabetic) || v.chars().all(|c| c.is_ascii_digit()) && (!has_is || value.len() == 1 || v.len() <= 8));
            if is_like_one && !is_no_value(v, true) && !(v.contains(['(', '[', '{']) && !has_is) && (has_is || is_owned || value.len() < 3 || !v.chars().all(|c| c.is_ascii_digit()) || first.ends_with(['.', ',', '!'])) { return true; }
            if is_loose || !has_is && !is_owned && !is_mine || first.trim_matches(['.', ',', '!']).ends_with('?') { return false; }
            if line.trim_end().ends_with('?') && !has_digit { return false; }
            // How far what is told goes.
            let ends = value.iter().position(|w| w.ends_with(['.', '!', ',', ';', '?'])).map_or(value.len(), |i| i + 1);
            let ends = value.iter().skip(1).position(|w| matches!(is_word(w).as_str(), "and" | "och" | "og" | "und" | "en" | "et" | "y" | "ja" | "i" | "a" | "și" | "és" | "и" | "та" | "και" | "ir" | "un" | "u" | "but" | "men" | "aber" | "mais" | "pero" | "so" | "så")).map_or(ends, |i| ends.min(i + 1));
            let told: Vec<&str> = value.get(..ends).unwrap_or_default().iter().map(|w| w.trim_matches(['"', '\'', '.', ',', '!', '”', '“', '(', ')', '«', '»', ';', '„'])).collect();
            let is_quoted = first.starts_with(['"', '“', '„', '«', '”', '`']) || first.starts_with('\'') && first.len() > 3;
            if is_quoted { return !v.is_empty() && !is_no_value(v, true) && !is_prose(&one); }
            // "correct horse battery staple": the first word may be any, when the others are no talk.
            let many = words::split(&told.join(" "));
            if has_is && (4..=30).contains(&told.len()) && many.len() == told.len() && !is_prose(many.get(1..).unwrap_or_default()) && !words::hits(&one).iter().any(|h| matches!(h.c, C::Small | C::Not | C::Prep | C::If)) { return true; }
            if v.chars().count() < 4 || !v.contains(char::is_alphabetic) || is_no_value(v, false) || is_prose(&one) { return false; }
            // Without a word for "is" it has to be the last, or it is anything: "my password manager".
            if !has_is { return told.len() == 1 && ends == value.len() && !(name.is_ascii() && words::is_lang(langs, "en")) && !looks_told(v, langs); }
            if told.len() == 1 { return is_mine || is_owned || at > 0 || !looks_told(v, langs); }
            // Several words without any small one between them: a phrase.
            !is_prose(&many) && (told.len() >= 3 && told.len() <= 30 || is_mine && told.len() == 2)
        })
    })
}
/// How words end that say what something is like: "expired", "unbreakable".
const LIKE: &[(&str, &[&str])] = &[("en", &["ed", "able", "ible", "ing", "ful", "less", "ive", "ous", "ally", "ary"]), ("sv", &["ad", "at", "bar", "bart", "lig", "ligt", "ande", "isk", "iskt", "ig", "igt"]), ("no", &["et", "bar", "bart", "lig", "ende", "isk", "ig"]), ("da", &["et", "bar", "lig", "ende", "isk", "ig"]), ("de", &["bar", "lich", "ig", "isch", "ert", "iert"]), ("nl", &["baar", "lijk", "ig", "erd", "isch"]), ("fr", &["é", "ée", "eux", "euse", "able", "ible", "ant"]),
    ("es", &["ado", "ada", "ido", "ida", "oso", "osa", "able", "ible"]), ("pt", &["ado", "ada", "ido", "ida", "oso", "osa", "ável", "ível"]), ("it", &["ato", "ata", "ito", "ita", "uto", "uta", "oso", "osa", "bile"]), ("ro", &["at", "ată", "it", "ită", "ut", "ută", "bilă"]), ("pl", &["ne", "te", "ny"]), ("cs", &["né", "ný", "no", "né"]), ("sk", &["né", "ný", "né"]), ("hr", &["na", "ena", "ana"]), ("sl", &["no", "eno", "ano"]), ("bg", &["ена", "ана"]), ("el", &["μένος", "μενοσ"]),
    ("et", &["tud", "lik", "nud"]), ("fi", &["ttu", "tty", "nen", "nut", "nyt"]), ("lv", &["ota", "ēta", "āta"]), ("lt", &["tas", "ęs"]), ("ru", &["ный", "ен", "ан", "ий"]), ("uk", &["ний", "ено", "ано", "ий"]), ("mt", &["ata", "uta"])];
fn looks_told(w: &str, langs: u64) -> bool { let w = w.to_lowercase(); w.chars().all(char::is_alphabetic) && LIKE.iter().any(|(l, ends)| words::is_lang(langs, l) && ends.iter().any(|e| w.len() > e.len() + 2 && w.ends_with(e))) }

/// Where words stand without spaces between them: 密码是summer, パスワードはsakuraです, 비밀번호는 sunflower입니다.
fn holds_joined(text: &str) -> bool {
    const NAMES: &[&str] = &["密码", "密碼", "口令", "验证码", "驗證碼", "密钥", "密鑰", "パスワード", "暗証番号", "パスコード", "合言葉", "認証コード", "비밀번호", "비번", "암호", "패스워드", "인증번호", "รหัสผ่าน", "รหัสลับ"];
    NAMES.iter().any(|n| text.match_indices(n).take(50).any(|(at, _)| {
        let rest = text.get(at + n.len()..).unwrap_or("");
        let gap: String = rest.chars().take_while(|c| !c.is_ascii_alphanumeric()).collect();
        let v: String = rest.chars().skip(gap.chars().count()).take_while(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | ',')).collect();
        // Which one, and not where it lies or that it is wrong.
        gap.chars().count() <= 8 && !gap.contains(['\n', '。', '?', '？', '，']) && !["在", "不", "に", "で", "에", "长", "至少", "を", "を", "数", "以上"].iter().any(|w| gap.contains(w)) && (gap.contains(['是', '为', '為', 'は', '는', '은', ':', '：', '=', '「', '『', '“']) || gap.contains("คือ") || v.contains(|c: char| c.is_ascii_digit())) && v.len() >= 4 && !is_no_value(&v, true)
            && !rest.chars().skip(gap.chars().count() + v.chars().count()).take(4).any(|c| matches!(c, '里' | '中' | '内' | '位' | '桁' | '자'))
    }))
}

/// The same in letters that are no Latin ones: パスワードはひまわりです, 密码是向日葵, 비밀번호는 해바라기입니다. Not that it is forgotten, needed or safe.
fn holds_joined_word(text: &str) -> bool {
    const NAMES: &[(&str, &[&str])] = &[("パスワード", &["は"]), ("合言葉", &["は"]), ("暗証番号", &["は"]), ("密码", &["是", "为"]), ("密碼", &["是", "為"]), ("口令", &["是"]), ("비밀번호", &["는"]), ("비번", &["은"]), ("암호", &["는"]), ("패스워드", &["는"])];
    const TALK: &[&str] = &["ます", "まし", "ませ", "した", "ない", "なし", "無し", "どこ", "どれ", "いつ", "これ", "それ", "あれ", "同じ", "簡単", "複雑", "安全", "危険", "秘密", "大事", "重要", "有効", "無効", "共通", "別", "任意", "必須", "自由", "以下", "次", "長", "短", "強", "弱", "古", "新", "入力", "設定", "変", "文字", "桁", "的", "可", "必", "一", "相同", "简单", "簡單", "复杂", "什么", "什麼", "多少", "空", "旧", "舊", "加密", "随机", "由", "用", "指", "这", "這", "我", "你", "在", "很", "不", "没", "沒", "要", "以", "通过", "自动", "谁", "否", "如何", "怎", "필수", "같", "간단", "복잡", "안전", "중요", "비밀", "다음", "다르", "다릅", "유효", "만료", "무엇", "뭐", "어디", "어떻", "없", "있", "않", "잊", "모르", "변경", "필요", "길", "짧", "이상"];
    NAMES.iter().any(|(n, is)| text.match_indices(n).take(50).any(|(at, _)| {
        let Some(rest) = is.iter().find_map(|i| text.get(at + n.len()..).and_then(|r| r.strip_prefix(i))) else { return false };
        let v: String = rest.trim_start().trim_start_matches(['「', '『', '“', '"']).chars().take(40).take_while(|c| c.is_alphanumeric()).collect();
        let v = ["です", "だ", "である", "입니다", "이에요", "예요", "이다"].iter().find_map(|e| v.strip_suffix(e)).unwrap_or(&v).to_string();
        (2..=12).contains(&v.chars().count()) && !rest.contains(['?', '？']) && !v.contains('か') | !v.ends_with('か') && !TALK.iter().any(|t| v.contains(t)) && !is_prose(&words::split(&v))
    }))
}

/// A password after its name, a card number that adds up, a code, a key.
pub fn holds(text: &str) -> bool { holds_card(text) || holds_below(text) || holds_door(text) || holds_key(text) || holds_login(text) || holds_assignment(text) || holds_sentence(text) || text.contains("</") && holds_element(text) || holds_phrase(text) || text.lines().any(|l| l.len() < 20_000 && holds_turned(l)) || !text.is_ascii() && holds_joined_word(text) || !text.is_ascii() && holds_joined(text) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels() {
        for (l, i, is) in [("Shipping address", "", false), ("Opinion", "", false), ("Shopping list", "", false), ("Spinning class", "", false), ("Typing test", "", false), ("Secretary", "", false), ("PIN", "", true), ("PIN-kod", "", true), ("Lösenord", "", true), ("Ange din säkerhetskod", "", true), ("", "userpassword", true),
            ("", "txtApiKey", true), ("Kennwort", "", true), ("Κωδικός", "", true), ("Κωδικός πρόσβασης", "", true), ("Ταχυδρομικός κωδικός", "", false), ("Κωδικός έκπτωσης", "", false), ("Max tokens", "", false), ("Palabras clave", "", false), ("PIN code", "", true), ("Token", "", true), ("Heslo", "", true), ("Пароль", "", true),
            ("Jelszó", "", true), ("Slaptažodis", "", true), ("OpenAI API Key", "txtApiKey", true)] { assert_eq!(is_secret_label(l, i), is, "{l} {i}"); }
        for (l, i, is) in [("Card number", "", true), ("Kortnummer *", "", true), ("Numéro de carte", "", true), ("MM / ÅÅ", "", true), ("", "cardNumber", true), ("Postnummer", "zip", false), ("Card title", "", false), ("Order number", "orderNumber", false), ("Kort beskrivning", "", false)] { assert_eq!(is_card_label(l, i), is, "{l} {i}"); }
    }
    #[test]
    fn texts() {
        for t in ["My password is hunter2!", "lösenord: Sommar2026", "PIN 4711", "card 4111 1111 1111 1111 exp 12/27", "api_key=abcd1234efgh", "sk-abcdefghijklmnopqrstuvwx1234", "-----BEGIN RSA PRIVATE KEY-----\nMII", "Mitt lösenord är Hemligt99", "password=correct", "Password: correct horse"] { assert!(holds(t), "{t}"); }
        for t in ["Reset the password on Monday", "How do I choose a good password?", "Order 1234 5678 9012 3456 7", "Call 070-123 45 67", "The secret of good bread", "", "Room 4711", "Jag har glömt mitt lösenord", "Anna likes tea", "0000 0000 0000 0000", "password", "Change your password before 2027-01-01 please"] { assert!(!holds(t), "{t}"); }
    }
}
