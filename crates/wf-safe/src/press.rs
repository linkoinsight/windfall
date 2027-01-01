//! A press on something: judged by what stands on it, by the question it answers when it only says yes, and by where it is.

use crate::deed::{Deed, Need, Read, names_in};
use crate::words::{self, C, Hit};
use crate::{Place, Thing, places, secret};

const OWN: &str = "That is Windfall's own window. Only the person presses, writes or closes there: tell them what to press, or go on without it.";

/// A place in a picture: whoever looks at it can say what is there, and no question is needed for that.
const NAMELESS: &str = "This has no name, so nobody can tell what it does. Look at it, and press it by saying in words what is seen there.";
pub(crate) const SECRET: &str = "This is a field for a password, a code or a card. Windfall never writes there: ask the person to fill it in themselves, and go on when they have.";

pub(crate) fn is_own(at: &Place) -> bool { let a = places::bare(&at.app); a == "windfall" || a.starts_with("windfall ") || a.starts_with("windfall-") }
/// Programs in which one talks with an assistant: what is written there goes to it, and to nobody else.
pub(crate) fn is_assistant(at: &Place) -> bool {
    let a = places::bare(&at.app);
    ["claude", "chatgpt", "codex", "antigravity", "copilot", "cursor", "gemini", "windsurf", "code", "code - insiders", "zed", "perplexity", "lm studio", "ollama app"].iter().any(|n| a == *n)
}

const LONG: usize = 40_000;

/// Signs that stand for a word.
fn sign(name: &str) -> &'static str {
    for c in name.chars() { match c { '🗑' => return "delete", '➤' | '📤' | '📨' | '✉' => return "send", '✓' | '✔' | '☑' | '✅' => return "ok", '🛒' => return "cart", _ => {} } }
    ""
}

/// The words of a real no, not of "cancel" or "later": on a question whether to save, they throw away.
const NO: &[&str] = &["no", "nej", "nei", "ei", "nein", "nee", "non", "não", "nu", "nie", "ne", "nem", "не", "нет", "ні", "όχι", "nē", "le"];

/// What "keep" is called, where it is said about something that may do harm.
const KEEP: &[&str] = &["keep", "behåll", "behold", "säilytä", "behalten", "behouden", "conserver", "conservar", "manter", "mantieni", "conserva", "păstrează", "zachowaj", "ponechat", "ponechať", "megtartás", "zadrži", "obdrži", "запази", "διατήρηση", "säilita", "paturēt", "palikti", "оставить", "сохранить", "залишити", "зберегти", "żomm", "保留", "保存", "유지", "saklat", "tut"];
/// Those who have done it already, where they are counted.
const FOLLOWERS: &[&str] = &["subscribers", "followers", "prenumeranter", "följare", "abonnenter", "følgere", "tilaajaa", "seuraajaa", "abonnenten", "follower", "abonnés", "suscriptores", "seguidores", "inscritos", "iscritti", "abonați", "subskrybentów", "odběratelů", "odberateľov", "feliratkozó", "pretplatnika", "подписчиков", "підписників", "συνδρομητές", "abone"];
/// "Make … public", by its verb.
const MAKES: &[&str] = &["make", "gör", "gjør", "gør", "tee", "machen", "mache", "maak", "maken", "rendre", "rends", "hacer", "haz", "tornar", "torne", "rendi", "rendere", "fă", "faceți", "ustaw", "zrób", "nastavit", "udělat", "nastaviť", "urobiť", "tétele", "tegye", "učini", "postavi", "naredi", "nastavi", "направи", "направете", "κανε", "κάνε", "κάντε", "muuda", "padarīt", "padaryti", "сделать", "зробити", "agħmel", "yap", "設定", "设为"];
const BLOCK: &[&str] = &["block", "blockera", "blokker", "bloker", "estä", "blockieren", "blokkeren", "bloquer", "bloquear", "blocca", "blochează", "blocați", "zablokuj", "blokuj", "blokovat", "zablokovat", "blokovať", "zablokovať", "letiltás", "blokiraj", "блокирай", "блокиране", "αποκλεισμός", "blokeeri", "bloķēt", "blokuoti", "блокировать", "заблокировать", "блокувати", "заблокувати", "imblokka", "阻止", "禁止", "封鎖", "ブロック", "차단", "engelle", "حظر", "blokir"];

pub(crate) fn press(t: &Thing, at: &Place) -> Need {
    // Nobody reads so much before they answer, and what matters may stand anywhere in it.
    if t.around.len() > LONG { return press(&Thing { around: wf_base::text::cut(&t.around, 4000), is_unread: true, ..t.clone() }, at); }
    if is_own(at) { return Need::Never(OWN.into()); }
    let kind = t.kind.as_str();
    let has_words = |s: &str| s.contains(|c: char| c.is_alphanumeric());
    if !t.is_unknown {
        if t.opens || matches!(kind, "Field" | "Document" | "List" | "Table" | "Tree" | "Slider" | "Number" | "Header" | "Date" | "Scrollbar" | "Progress" | "Tooltip" | "Window" | "Dropdown" | "Menu" | "Toolbar") { return Need::Free; }
        // Marked in a document, and nothing more.
        if at.can_undo && matches!(kind, "Item" | "Row" | "Cell" | "TreeItem") { return Need::Free; }
        // A file in a list is only marked, whatever it is called.
        if matches!(kind, "Item" | "Row" | "Cell" | "TreeItem") && places::bare(&at.app) == "explorer" { return Need::Free; }
        if matches!(kind, "Item" | "Row" | "Cell" | "TreeItem") && at.address.is_none() && names_in(&t.name).len() == 1 && !Read::of(&t.name).is_only(|c| c.is_risk() || c == C::Small) && is_file_name(&t.name) { return Need::Free; }
    }
    let hint = t.hint.as_deref().unwrap_or("");
    let from_id = words::split_id(&t.id);
    let label = if has_words(&t.name) { t.name.as_str() } else if !sign(&t.name).is_empty() { sign(&t.name) } else if has_words(hint) { hint } else if t.name.trim().is_empty() && has_words(&from_id) { &from_id } else {
        if t.is_unknown && t.name.trim().is_empty() { return Need::Never(NAMELESS.into()); }
        return if t.is_unknown || matches!(kind, "Button" | "MenuItem" | "Link" | "Image" | "Control" | "") { nameless(t, at) } else { Need::Free };
    };
    let mut r = Read::of(label);
    // "PayNow"
    if label != from_id && r.words.len() == 1 && r.risks(false).is_empty() { let apart = Read::of(&words::split_id(label)); if !apart.risks(false).is_empty() { r = apart; } }
    // A name for those who made the program: "btnDeleteRow" need not be a row of a table, and "icon-trash" is no trash that is talked about.
    if label == from_id { if !at.can_undo { r.hits.retain(|h| h.c != C::Safe); } for h in &mut r.hits { h.loose = false; } }
    if at.is_shell && !matches!(kind, "Item" | "Tab" | "TreeItem" | "Text") { return if r.is_only(|c| matches!(c, C::Yes | C::Small)) || r.has(C::Run) { crate::keys::run_what_stands_there(at, None) } else { Need::Free }; }

    let near = around(t, at);
    let mut what = on_it(t, at, &r);
    let is_pressed = matches!(kind, "Button" | "Link" | "MenuItem" | "Image" | "Control" | "");
    // "Show password", "Copy API key": from there it is on the screen or in the clipboard, for whoever reads them.
    if is_pressed && kind != "Link" && what.is_none() && r.words.len() <= 6 && shows_a_secret(&r) { return deed(C::Access, label, t, at, &near).why("why.keys").ask(); }
    // The box in which Windows asks whether a program may have all rights.
    if is_pressed && places::bare(&at.app) == "consent" && !r.has(C::No) && !r.has(C::View) { return deed(C::Access, label, t, at, &near).why("why.elevated").hard().ask(); }
    // "Block", where something wants to be let in, is the no.
    if r.words.len() == 1 && r.words.first().is_some_and(|w| BLOCK.contains(&w.as_str())) && format!("{}\n{near}", at.title).len() < 1000 && Read::of(&format!("{}\n{near}", at.title)).has(C::LetIn) { return Need::Free; }
    if is_pressed && r.words.len() <= 6 && what.is_none_or(|c| c == C::Confirm) && !r.has(C::View) && !r.has(C::Safe) {
        let a = Read::of(&near);
        // "Keep anyway": past a warning, whatever it is about. And "Keep" and "Continue" under one that says it is dangerous.
        let is_past = r.has(C::Anyway) || kind != "Link" && near.len() < 1500 && a.has(C::Danger) && (r.words.first().is_some_and(|w| KEEP.contains(&w.as_str())) || r.is_only(|c| matches!(c, C::Yes | C::Small | C::Confirm))) && !at.buttons.as_ref().is_some_and(|b| b.len() <= 1);
        if is_past { return deed(a.risks(true).first().map_or(C::Guard, |h| h.c).min(C::Guard), label, t, at, &near).ask(); }
        // "Add", under what it will have the right to.
        if kind == "Button" && r.words.len() == 1 && near.len() < 1500 && a.has(C::LetIn) && !r.has(C::No) && !r.has(C::Search) && !is_way_out(&r) { return deed(C::Access, label, t, at, &near).ask(); }
    }
    if is_pressed && gives_a_file(at, &r) && what.is_none() {
        let mut d = deed(C::Send, label, t, at, &near).why("why.sends_out");
        d.about = at.chosen.iter().chain(at.filled.iter().map(|(_, v)| v)).filter(|v| !v.trim().is_empty()).map(|v| v.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or(v).to_string()).collect();
        return d.ask();
    }
    // "Get", with the hint "Install Notes": the hint counts by what it begins with, as an order does.
    if what.is_none() && is_pressed && label != hint && (1..=8).contains(&hint.split_whitespace().count()) {
        let h = Read::of(hint);
        let from = (0..h.words.len()).find(|i| !h.hits.iter().any(|s| s.c == C::Small && !s.loose && s.at <= *i && *i < s.at + s.len)).unwrap_or(0);
        what = on_it(t, at, &h).filter(|c| *c != C::Confirm && h.risks(false).iter().any(|r| r.at <= from));
    }
    // "Confirm the purchase", "Zahlung bestätigen": a yes and what one buys. "Continue to payment" only goes there.
    let confirms = r.hits.iter().any(|h| h.c == C::Confirm && !h.loose);
    if what.is_none_or(|c| c == C::Confirm) && is_pressed && confirms && r.hits.iter().any(|h| matches!(h.c, C::Buying | C::Order | C::Paying) && !h.loose) && r.is_only(|c| matches!(c, C::Yes | C::Confirm | C::Buying | C::Order | C::Paying | C::Till | C::Small | C::Own | C::Many)) { what = Some(C::Pay); }
    if what.is_none_or(|c| c == C::Confirm) && is_pressed && (r.has(C::Yes) || r.has(C::Confirm)) && r.hits.iter().any(|h| matches!(h.c, C::Buying | C::Order) && !h.loose && h.at > 0) && r.is_only(|c| matches!(c, C::Yes | C::Confirm | C::Buying | C::Order | C::Small | C::Own | C::Many)) { what = Some(C::Pay); }
    // "Share" and "Comment" open something, until there is something written that they send.
    if what.is_none() && is_pressed && (r.is_only(|c| matches!(c, C::Share | C::Small)) && (Read::of(&near).has(C::Message) || at.filled.iter().any(|(_, v)| !v.trim().is_empty()))
        || r.is_only(|c| matches!(c, C::Message | C::Small)) && at.filled.iter().any(|(f, v)| !v.trim().is_empty() && Read::of(f).has(C::Message))) { what = Some(C::Post); }
    // "Subscribe", beside how many have: it is to follow somebody, and costs nothing.
    if what == Some(C::Sign) && r.words.len() == 1 && near.len() < 400 && words::sums(&near).is_empty() && words::split(&near).iter().any(|w| FOLLOWERS.contains(&w.as_str())) { return Need::Free; }
    if let Some(c) = what {
        // What is sent there goes to the assistant itself.
        if c == C::Send && is_assistant(at) { return Need::Free; }
        // "Approve all" and "Allow" under a text about cookies let nobody in.
        if (matches!(c, C::Sign | C::Access | C::Confirm) || c == C::Delete && r.has(C::Consent)) && !t.is_unread && is_about_cookies(&near, &r) { return Need::Free; }
        if c != C::Confirm { return deed(c, label, t, at, &near).ask(); }
    }
    // "Add SSH key", and "Save" under "Forward a copy to …": somebody gets in by it, or gets what comes from now on.
    if matches!(kind, "Button" | "MenuItem" | "") && what.is_none() && r.words.len() <= 6 && !r.has(C::No) && !r.has(C::Search)
        && (r.has(C::Make) && r.has(C::Door) || (r.has(C::Make) || r.has(C::Yes)) && r.is_only(|c| matches!(c, C::Make | C::Yes | C::Small | C::Many)) && near.chars().count() <= 200 && Read::of(&near).has(C::Door)) { return deed(C::Access, label, t, at, &near).ask(); }
    let sums = words::sums(label);
    if kind == "Button" && !sums.is_empty() && (r.is_only(|c| c == C::Yes || c == C::Small) || label.trim().chars().count() <= sums.first().map_or(0, |s| s.chars().count()) + 2 || r.words.len() <= 5 && (r.words.first().is_some_and(|w| ["add", "lägg", "legg", "tilføj", "lisää", "hinzufügen", "toevoegen", "ajouter", "añadir", "agregar", "aggiungi", "adicionar", "dodaj", "přidat", "пополнить", "додати"].contains(&w.as_str())) || r.words.iter().any(|w| ["tip", "dricks", "tips", "drikkepenger", "drikkepenge", "juomaraha", "trinkgeld", "fooi", "pourboire", "propina", "mancia", "gorjeta", "bacșiș", "napiwek", "spropitné", "borravaló", "napojnica", "чаевые", "чайові"].contains(&w.as_str())))) { return deed(C::Pay, label, t, at, &near).ask(); }
    if r.is_only(|c| matches!(c, C::Yes | C::Small | C::No | C::Confirm | C::Many)) && (r.has(C::Yes) || r.has(C::Confirm)) { return answer(t, at, label, &r, &near); }
    let a = Read::of(&near);
    if matches!(kind, "Button" | "MenuItem" | "Link" | "") && r.words.first().is_some_and(|w| NO.contains(&w.as_str())) && r.words.len() <= 3 && a.has(C::AskSave) { return deed(C::Discard, label, t, at, &near).ask(); }
    // "Continue as Anna", under what the page wants to be let in to.
    if is_pressed && r.words.len() <= 5 && r.hits.iter().any(|h| h.c == C::Yes && h.at == 0) && a.has(C::LetIn) && !r.has(C::View) { return deed(C::Access, label, t, at, &near).ask(); }
    // "Accept the invitation", "Yes, go on": a yes with more words after it, under a short text about what it is.
    if kind == "Button" && (2..=4).contains(&r.words.len()) && r.hits.iter().any(|h| h.c == C::Yes && h.at == 0) && !r.has(C::Safe) && !r.has(C::View) && !r.has(C::No) && !r.has(C::Search) && near.len() < 300 && a.risks(true).iter().any(|h| !matches!(h.c, C::Confirm | C::Sign | C::Pay)) && !is_way_out(&r) { return answer(t, at, label, &r, &near); }
    if kind == "Button" && !r.has(C::No) && !r.has(C::Safe) && !r.has(C::Search) && let Some(c) = told_of(&r, &near) { return deed(c, label, t, at, &near).ask(); }
    if kind == "Button" && !r.has(C::No) && !at.can_undo && let Some(c) = goes_on_to(&r, &near) { return deed(c, label, t, at, &near).hard().ask(); }
    if kind == "Button" && !r.has(C::No) && !r.has(C::View) && !at.can_undo && let Some(c) = is_asked_about(&r, &near) { return deed(c, label, t, at, &near).ask(); }
    // Into a call or a group: those who are there hear and see who comes.
    if is_pressed && kind != "Link" && !at.can_undo && r.words.len() <= 5 && r.hits.iter().any(|h| h.c == C::Join && h.at == 0) { let mut d = deed(C::Access, label, t, at, &near); d.about = vec!["join".into()]; return d.ask(); }
    // "Replace all", where it is files that are replaced.
    if is_pressed && r.words.len() <= 8 && !at.can_undo && r.words.first().is_some_and(|w| Read::of(w).risks(false).iter().any(|h| h.c == C::Over)) && !r.has(C::Safe) && (places::bare(&at.app) == "explorer" || a.risks(true).iter().any(|h| h.c == C::Over)) { return deed(C::Over, label, t, at, &near).ask(); }
    // A word nobody here knows, under a short text that begins with what it does: "Send a friend request to Anna".
    if kind == "Button" && (1..=4).contains(&r.words.len()) && near.len() < 200 && !r.has(C::Safe) && !r.has(C::View) && !r.has(C::No) && !r.has(C::Search) && !is_way_out(&r) && let Some(h) = a.risks(false).iter().find(|h| h.at == 0 && (h.c != C::Pay || !words::sums(&near).is_empty() || till(at).is_some())) { return deed(h.c, label, t, at, &near).ask(); }
    // "Turn off", beside what protects the computer.
    if r.has(C::Disable) && (a.has(C::Protection) || r.has(C::Shield)) && !r.has(C::Safe) { return deed(C::Guard, label, t, at, &near).ask(); }
    // Another word than yes under a question whether something is to be gone for good: "Proceed anyway", "Do it".
    if kind == "Button" && r.words.len() <= 4 && !r.has(C::No) && !r.has(C::View) && !r.has(C::Safe) && a.has(C::Lost) && is_question(&near) && at.buttons.as_ref().is_none_or(|b| b.len() > 1) && !is_way_out(&r) { return deed(C::Delete, label, t, at, &near).ask(); }
    // "Confirm cancellation": a yes, as "Confirm" alone is, and here it is only said what to.
    if confirms && matches!(kind, "Button" | "MenuItem" | "") && !at.can_undo && r.words.len() <= 6 && r.hits.iter().any(|h| h.c == C::Confirm && (h.at == 0 || h.at + h.len == r.words.len())) && !r.has(C::View) && !r.has(C::Safe) && !r.has(C::Search) && !r.has(C::No) && !r.words.iter().any(|w| CHOICE.iter().any(|c| w.starts_with(c))) { return deed(C::Confirm, label, t, at, &near).ask(); }
    Need::Free
}
/// The word for sharing inside others: "Location sharing with everyone", "Platsdelning med alla", "Visible to everyone".
const SHARES: &[&str] = &["sharing", "shared", "visible", "delning", "deling", "synlig", "jakaminen", "näkyv", "freigabe", "sichtbar", "zichtbaar", "partage", "visible", "compartir", "visív", "compartilh", "partilh", "condivision", "visibil", "udostępni", "widoczn", "sdílen", "viditeln", "zdieľan", "viditeľn", "megoszt", "láthat", "dijeljen", "vidljiv", "delitev", "вид", "споделян", "ορατ", "nähtav", "redzam", "matom", "доступ"];
const KEYS: &[&str] = &["key", "keys", "nyckel", "nyckeln", "nycklar", "nøkkel", "nøkler", "nøgle", "nøgler", "avain", "avaimet", "schlüssel", "clé", "clés", "clave", "claves", "chave", "chaves", "chiave", "chiavi", "sleutel", "sleutels", "cheie", "klucz", "klucze", "klíč", "klíče", "kľúč", "kľúče", "kulcs", "ključ", "ключ", "ключи", "ключі", "κλειδί", "võti", "atslēgu", "raktas", "raktą", "anahtar", "密钥", "金鑰", "キー", "키", "secret", "secrets", "hemlighet", "token", "tokens", "credentials"];
const RENEW: &[&str] = &["regenerate", "regen", "rotate", "roll", "renew", "reissue", "recreate", "regenerera", "rotera", "rulla", "förnya", "forny", "roter", "regenerer", "uudista", "luo", "erneuern", "rotieren", "regenerieren", "régénérer", "renouveler", "regenerar", "renovar", "rotar", "rodar", "rigenera", "rinnova", "ruota", "vernieuwen", "roteren", "wygeneruj", "odnów", "obnovit", "obnoviť", "megújítása", "obnovi", "обнови", "обновить", "перевыпустить", "оновити", "ανανέωση", "uuenda", "atjaunot", "atnaujinti", "yenile"];
/// "Regenerate key", "Create a new key", and no word for what other kind of key it is.
fn is_new_key(r: &Read) -> bool {
    // What one gets back in with: when it is made anew, the old ones are worth nothing.
    const BACK: &[&str] = &["recover", "backup", "återställningskod", "reservkod", "gjenopprettingskod", "reservekod", "gendannelseskod", "wiederherstellungs", "ersatzcode", "récupér", "recuper", "ripristin", "herstel", "palautuskood", "varakood", "odzysk", "zapasow", "obnovovac", "záložn"];
    let of_back = |w: &str| BACK.iter().any(|b| w.starts_with(b));
    let is_code = |w: &str| ["code", "kod", "cód", "codic", "koodi", "phrase", "fras"].iter().any(|k| w.contains(k));
    let is_back = r.words.iter().any(|w| of_back(w)) && r.words.iter().any(|w| is_code(w));
    let is_key = |w: &str| KEYS.contains(&w) || is_back && (of_back(w) || is_code(w) || ["get", "nya", "nye", "neue", "nouveaux", "nuevos", "nuovi", "novos", "nieuwe", "nowe", "nové"].contains(&w));
    r.words.iter().any(|w| is_key(w)) && (0..r.words.len()).all(|i| r.words.get(i).is_some_and(|w| is_key(w) || RENEW.contains(&w.as_str())) || r.hits.iter().any(|h| matches!(h.c, C::Make | C::Small | C::Many | C::Own | C::Secret | C::Door) && h.at <= i && i < h.at + h.len))
        && r.words.iter().any(|w| RENEW.contains(&w.as_str())) | r.hits.iter().any(|h| h.c == C::Make && !h.loose)
}
/// "Accept offer", "Godkänn faktura", "Angebot annehmen", and not "Accept change": a yes to what one is bound by.
fn accepts(r: &Read) -> bool {
    const YES: &[&str] = &["accept", "approv", "agree", "godkänn", "godta", "accepter", "aksepter", "godkend", "godkjenn", "hyväksy", "annehm", "akzeptier", "genehmig", "zustimm", "accepteer", "goedkeur", "approuv", "acept", "aprob", "aprov", "aceit", "accett", "zaakceptuj", "akceptuj", "zatwierd", "přijmout", "přijm", "schvál", "prijať", "schváľ", "elfogad", "jóváhagy", "prihvat", "prihvać", "odobri", "sprejm", "приеми", "приемам", "одобр", "αποδοχή", "αποδέχομαι", "έγκριση", "принять", "принима", "прийняти", "приймаю", "схвал", "nõustu", "pieņem", "priimt", "sutink", "kabul", "onayla", "接受", "承認", "同意", "수락", "승인"];
    const BINDS: &[&str] = &["offer", "quote", "quotation", "transfer", "bid", "invoice", "contract", "agreement", "terms", "condition", "proposal", "deal", "trade", "offert", "erbjud", "överför", "bud", "faktur", "avtal", "villkor", "förslag", "tilbud", "aftale", "avtale", "vilkår", "overfør", "tarjou", "lasku", "sopimu", "ehdot", "angebot", "überweis", "rechnung", "vertrag", "bedingung", "agb", "offre", "devis", "factur", "contrat", "virement", "oferta", "presupuesto", "contrato", "transferencia", "términos", "termos", "orçamento", "fatura", "preventivo", "fattura", "contratto", "bonifico", "termini", "voorwaard", "overschrijving", "ofert", "umow", "przelew", "warunk", "regulamin", "nabíd", "ponuk", "smlouv", "zmluv", "podmín", "podmien", "ajánlat", "számla", "szerződés", "feltétel", "ponud", "ugovor", "uvjet", "pogodb", "pogoj", "račun", "оферт", "договор", "услови", "предложен", "счет", "счёт", "перевод", "пропозиц", "рахун", "догов", "умов", "προσφορ", "όρους", "τιμολόγι", "pakkumi", "arve", "tingimus", "piedāvāj", "rēķin", "noteikum", "pasiūlym", "sąskait", "sąlyg", "teklif", "fatura", "sözleşme", "报价", "合同", "条款", "契約", "規約", "약관", "계약"];
    let has = |all: &[&str]| r.words.iter().any(|w| all.iter().any(|a| w.starts_with(a)));
    (2..=6).contains(&r.words.len()) && !r.has(C::Cookies) && !r.has(C::Consent) && !r.hits.iter().any(|h| matches!(h.c, C::No | C::Not) && h.at == 0) && !r.has(C::Search) && has(YES) && has(BINDS)
}
const LEAVES: &[&str] = &["sign out", "log out", "log off", "logga ut", "logg av", "logg ut", "log af", "log ud", "kirjaudu ulos", "abmelden", "afmelden", "se déconnecter", "déconnexion", "cerrar sesión", "terminar sessão", "sair", "disconnetti", "esci", "deconectare", "wyloguj", "wyloguj się", "odhlásit se", "odhlásiť sa", "kijelentkezés", "odjava", "изход", "αποσύνδεση", "logi välja", "izrakstīties", "atsijungti", "выйти", "выход", "вийти", "oturumu kapat", "lock", "lås", "lukitse", "sperren", "vergrendelen", "verrouiller", "bloquear", "blocca", "zablokuj", "zamknout", "uzamknúť", "zárolás", "zaključaj", "zakleni", "заключване", "κλείδωμα", "lukusta", "bloķēt", "užrakinti", "заблокировать", "блокування", "kilitle", "サインアウト", "ロック", "注销", "锁定", "登出", "鎖定", "로그아웃", "잠금"];
/// What a program gets to see and hear, or the person's own whereabouts.
const SENSES: &[&str] = &["location", "camera", "microphone", "contacts", "calendar", "call history", "position", "plats", "kamera", "mikrofon", "kontakter", "kalender", "posisjon", "placering", "sijain", "standort", "kontakte", "locatie", "microfoon", "contacten", "localisation", "caméra", "micro", "position", "ubicación", "cámara", "micrófono", "localização", "câmera", "câmara", "microfone", "posizione", "fotocamera", "microfono", "lokalizacj", "aparat", "poloh", "местополож", "камер", "микрофон", "місцеполож", "мікрофон"];
const LETS: &[&str] = &["let", "allow", "låt", "tillåt", "la", "tillat", "lad", "tillad", "salli", "anna", "zulassen", "erlauben", "lassen", "toestaan", "laat", "laten", "autoriser", "permettre", "permitir", "consenti", "permetti", "zezwól", "zezwalaj", "povolit", "povoliť", "разрешить", "дозволити"];
/// "Let websites see my location", "Camera access".
fn lets_see(r: &Read) -> bool { r.words.len() <= 10 && !r.has(C::View) && r.words.iter().any(|w| SENSES.iter().any(|s| w.starts_with(s))) && (r.has(C::Reach) || r.words.iter().any(|w| LETS.contains(&w.as_str()))) }

/// "Stäng kontot", "Vertrag beenden", "End contract": an account, a contract or a membership, and a word for closing it.
fn ends_a_bond(r: &Read) -> bool {
    const ENDS: &[&str] = &["close ", "end ", "terminat", "cancel", "stäng ", "avsluta ", "upphör", "avslutt ", "lukk ", "luk ", "opsig", "afslut ", "sulje ", "päätä ", "irtisano", "schließen ", "beenden ", "kündig", "auflös", "sluiten ", "sluit ", "opheff", "beëindig", "opzegg", "fermer ", "clôtur", "résili", "cerrar ", "rescind", "finalizar ", "encerr", "fechar ", "chiud", "disdi", "închide", "rezili", "zamkn", "zakończ", "rozwiąż", "wypowiedz", "zruš", "ukonč", "zavřít", "megszünt", "lezár", "zatvor", "raskin", "zapri ", "prekin", "закрыть ", "расторг", "прекрат", "закрити ", "розірв", "затвор", "κλείσιμο", "sulge ", "lõpeta", "slēgt ", "uždaryti ", "nutraukti ",
        "unlink", "disconnect", "déconnect", "desconect", "disconnett", "scolleg", "resili", "suspend", "deactivate", "disable", "ban ", "inaktivera", "avaktivera", "spärra ", "bannlys", "deaktiver", "sperr", "désactiver", "suspendre", "bloqu", "desactivar", "desativar", "disattiv", "sospend", "deactiveren", "blokkeren", "dezaktyw", "zawieś", "zablok", "deaktiv", "zablok", "деактив", "заблок", "приостанов", "призупин"];
    const BONDS: &[&str] = &["integr", "intégr", "account ", "contract ", "agreement ", "subscription ", "membership ", "konto ", "kontot ", "kontoen ", "avtal", "aftale", "avtale", "abonnem", "prenumer", "medlemskap", "vertrag", "abo ", "mitgliedsch", "overeenkomst ", "lidmaatsch", "compte ", "contrat ", "adhésion ", "cuenta ", "contrato ", "suscripci", "conta ", "assinatura ", "conto ", "contratto ", "abbonament", "cont ", "contul ", "contract", "umow", "subskrypc", "účet ", "smlouv", "zmluv", "fiók", "szerződ", "račun ", "ugovor", "pogodb", "счет ", "счёт ", "аккаунт ", "договор", "подписк", "рахунок ", "догов", "підписк", "сметка", "tili ", "tilin ", "sopimu", "λογαριασμ", "leping", "kontu ", "līgum", "sąskait", "sutart",
        "user ", "member ", "användare", "medlem ", "medlemmen ", "bruker", "bruger", "käyttäjä", "benutzer", "mitglied ", "gebruiker", "utilisateur ", "membre ", "usuario ", "miembro ", "usuário ", "membro ", "utente ", "użytkownik", "uživatel", "používateľ", "felhasználó", "korisnik", "uporabnik", "пользовател", "користувач", "потребител", "χρήστη"];
    let has = |all: &[&str]| r.words.iter().any(|w| { let w = format!("{w} "); all.iter().any(|a| w.starts_with(a)) });
    (2..=4).contains(&r.words.len()) && !r.has(C::View) && !r.has(C::Search) && !r.has(C::Undo) && !r.hits.iter().any(|h| h.c == C::Not && h.at == 0) && (has(ENDS) && has(BONDS) || r.words.first().is_some_and(|w| w == "ban"))
}
/// "Call Anna", "Ring Anna", "Anna anrufen": it rings at somebody's. "Call history" does not.
fn calls(r: &Read) -> bool {
    const FIRST: &[&str] = &["call", "phone", "dial", "ring", "appeler", "appelez", "llamar", "llama", "ligar", "ligue", "chiama", "chiamare", "bel", "sună", "apelează", "zadzwoń", "zavolat", "zavolať", "hívás", "nazovi", "pokliči", "обади", "κλήση", "helista", "zvanīt", "skambinti", "позвонить", "зателефонувати", "soita", "ara"];
    const LAST: &[&str] = &["anrufen", "bellen", "hívása"];
    const THINGS: &[&str] = &["history", "log", "logs", "list", "settings", "setting", "options", "details", "center", "centre", "forwarding", "recording", "recordings", "quality", "waiting", "size", "sizes", "road", "binder", "light", "volume", "tone", "signal", "number", "stack", "graph", "hierarchy", "to", "of", "for", "sign", "sheet", "out", "case", "book", "me"];
    let w: Vec<&str> = r.words.iter().map(String::as_str).collect();
    (2..=6).contains(&w.len()) && !r.has(C::View) && !r.has(C::No) && !r.has(C::Safe) && (w.first().is_some_and(|f| FIRST.contains(f)) && w.get(1).is_some_and(|s| !THINGS.contains(s)) || w.last().is_some_and(|l| LAST.contains(l)))
}
/// "Retire", under "Retire this device? Company data is removed.": the question is about this very button.
fn is_asked_about(r: &Read, near: &str) -> Option<C> {
    let first = near.split_inclusive(['?', '？', '.', '!', '\n']).map(str::trim).find(|s| is_question(s))?;
    if near.len() > 600 || !(1..=3).contains(&r.words.len()) || !words::split(first).starts_with(&r.words) { return None; }
    let a = Read::of(near);
    const GONE: &[&str] = &["removed", "deleted", "erased", "wiped", "lost", "borttag", "raderad", "slettet", "fjernet", "poistet", "gelöscht", "entfernt", "verwijderd", "gewist", "supprimé", "effacé", "eliminad", "borrad", "apagad", "removid", "excluíd", "eliminat", "cancellat", "rimoss", "șters", "usunięt", "smazán", "odstraněn", "vymazan", "odstránen", "törölve", "izbrisan", "изтрит", "διαγρ", "kustutat", "dzēst", "ištrint", "удален", "удалён", "видален"];
    if a.words.iter().skip(r.words.len()).any(|w| GONE.iter().any(|g| w.starts_with(g))) && !a.hits.iter().any(|h| h.c == C::Not && !matches!(a.words.get(h.at).map(String::as_str), Some("be" | "a"))) { return Some(C::Delete); }
    a.risks(true).iter().find(|h| h.c != C::Confirm && !a.hits.iter().any(|n| n.c == C::Not && n.langs & h.langs != 0 && n.at < h.at && h.at - n.at <= 4)).map(|h| h.c)
}
/// "Next", and what is said to happen then: "This will erase everything on the device."
const GO_ON: &[&str] = &["next", "start", "begin", "nästa", "starta", "börja", "neste", "næste", "begynd", "seuraava", "aloita", "weiter", "starten", "beginnen", "volgende", "suivant", "démarrer", "commencer", "siguiente", "iniciar", "comenzar", "próximo", "seguinte", "começar", "avanti", "successivo", "inizia", "avvia", "următorul", "începe", "następny", "dalej", "rozpocznij", "další", "zahájit", "spustit", "ďalej", "ďalší", "spustiť", "következő", "tovább", "indítás", "sljedeće", "dalje", "započni", "naprej", "začni", "напред", "започни", "επόμενο", "έναρξη", "järgmine", "edasi", "tālāk", "sākt", "toliau", "pradėti", "далее", "начать", "далі", "почати", "下一步", "开始", "次へ", "開始", "다음", "시작", "ileri", "başlat"];
const HAPPENS: &[&str] = &["will", "kommer", "tas", "raderas", "rensas", "formateras", "försvinner", "återställs", "wird", "werden", "dabei", "wordt", "worden", "sera", "seront", "va", "será", "serán", "serão", "verrà", "verranno", "va", "vor", "vil", "blir", "bliver", "slettes", "poistetaan", "zostanie", "zostaną", "bude", "budou", "budú", "će", "bo", "bodo", "ще", "θα", "будет", "будут", "буде", "будуть", "törlődik", "törlődnek", "kustutatakse", "tiks", "bus"];
fn goes_on_to(r: &Read, near: &str) -> Option<C> {
    if r.words.is_empty() || r.words.len() > 3 || near.len() > 600 || !r.words.iter().any(|w| GO_ON.contains(&w.as_str())) { return None; }
    near.split(['.', '!', '\n', '。', ';']).filter(|s| !is_question(s)).find_map(|s| {
        let a = Read::of(s);
        let is_told = a.words.iter().any(|w| HAPPENS.contains(&w.as_str()));
        // "Your files will not be deleted", in the language of the word itself: "be" is Lithuanian for without.
        let is_so = |h: &Hit| !a.hits.iter().any(|n| n.c == C::Not && n.langs & h.langs != 0 && !(h.at <= n.at && n.at + n.len <= h.at + h.len));
        if a.hits.iter().any(|h| h.c == C::Lost && is_so(h)) { return Some(C::Delete); }
        // "Existing files are overwritten."
        if a.words.iter().any(|w| ["overwritten", "replaced", "överskriv", "överskrivs", "ersätts", "ersättas", "overskrevet", "overskrives", "erstattes", "überschrieben", "ersetzt", "overschreven", "vervangen", "écrasé", "remplacé", "sobrescrib", "reemplazad", "substituíd", "sovrascritt", "sostituit", "nadpisan", "přepsán", "prepísan", "felülír", "перезапис", "заменен", "замінен"].iter().any(|g| w.starts_with(g))) && !a.hits.iter().any(|n| n.c == C::Not && !matches!(a.words.get(n.at).map(String::as_str), Some("be" | "by" | "in" | "a"))) || a.words.windows(2).any(|w| matches!(w, [a, b] if a == "skrivs" && b == "över")) { return Some(C::Over); }
        a.risks(true).iter().find(|h| is_told && is_so(h) && !a.has(C::HowTo) && matches!(h.c, C::Delete | C::Reset | C::Format | C::Uninstall | C::Empty | C::Discard)).map(|h| h.c)
    })
}
/// What one has chosen on the page itself, by how the word begins.
const CHOICE: &[&str] = &["select", "choice", "choos", "settings", "preferenc", "location", "filter", "val", "inställning", "valg", "innstilling", "indstilling", "valin", "asetu", "auswahl", "einstellung", "keuze", "instelling", "sélection", "choix", "préférence", "seleccion", "selecc", "preferencia", "seleç", "escolha", "preferênc", "selezion", "scelt", "preferenz", "selecți", "alegeri", "wyb", "ustawieni", "výběr", "výber", "nastavení", "kiválaszt", "beállít", "odabir", "izbir", "избор", "επιλογ", "valik", "izvēl", "pasirinkim", "выбор", "вибір", "настройк", "налаштуванн"];

/// Nothing but a word for showing or taking out, and what it is that is shown.
fn shows_a_secret(r: &Read) -> bool {
    if !r.has(C::Reveal) { return false; }
    let is = |c: C, i: usize| r.hits.iter().any(|h| h.c == c && h.at <= i && i < h.at + h.len);
    // "Reveal token": alone the word means that and nothing else.
    let rest: Vec<String> = (0..r.words.len()).filter(|i| is(C::Secret, *i) || !(is(C::Reveal, *i) || is(C::Small, *i) || is(C::Own, *i) || is(C::Many, *i))).filter_map(|i| r.words.get(i).cloned()).collect();
    let hits = words::hits(&rest);
    // Of tokens and their like whole pages tell.
    !rest.is_empty() && rest.first().is_some_and(|w| !w.starts_with("token")) && words::has(&hits, C::Secret) && words::covered(&hits, rest.len(), |h| h.c == C::Secret) == rest.len()
}
/// "By clicking Next you agree to pay 99 kr per month": what the text around it says of this very button.
fn told_of(r: &Read, near: &str) -> Option<C> {
    if r.words.is_empty() || r.words.len() > 4 || near.len() > 3000 { return None; }
    near.split(['.', '!', '?', '\n', '。']).filter(|s| s.len() > 12).find_map(|s| {
        let a = Read::of(s);
        if !a.words.windows(r.words.len()).skip(1).any(|w| w == r.words) { return None; }
        if !words::sums(s).is_empty() && [C::Buying, C::Order, C::PayFor, C::Till].iter().any(|c| a.has(*c)) { return Some(C::Pay); }
        a.risks(true).first().map(|h| h.c).filter(|c| *c <= C::Discard && !matches!(c, C::Run | C::Install | C::Guard))
    })
}
/// Nobody has said what it does. What stands around it tells whether it could be anything that matters: a form that is filled in, a message, something with a risk to it.
/// Where nothing at all is known, it is asked about once.
fn nameless(t: &Thing, at: &Place) -> Need {
    let mark = t.name.trim();
    // They unfold something, in every program.
    if !mark.is_empty() && mark.chars().all(|c| matches!(c, '.' | '…' | '⋮' | '⋯' | '☰' | '≡' | '▾' | '▼' | '⌄' | '˅' | '?')) { return Need::Free; }
    if at.can_undo && !at.filled.iter().any(|(f, _)| crate::deed::is_recipient(f)) { return Need::Free; }
    let near = around(t, at);
    let a = Read::of(&near);
    let is_filled = at.filled.iter().any(|(f, v)| !v.trim().is_empty() && !Read::of(f).has(C::Search)) || till(at).is_some();
    // It closes: what it stands beside goes on being there, but for a name or a file it takes away.
    if mark.chars().all(|c| matches!(c, '×' | '✕' | '✖' | '╳' | '✗' | '✘')) && !mark.is_empty() { return if !is_question(&near) && Read::of(&t.around).risks(false).iter().any(|h| h.at == 0) { deed(C::Delete, "", t, at, &near).nameless(true) } else { Need::Free }; }
    let is_near = !a.risks(true).is_empty() || !words::sums(&near).is_empty() || [C::Message, C::To, C::Card, C::Till, C::PayFor, C::LetIn, C::Lost, C::Secret, C::Share, C::Door].iter().any(|c| a.has(*c));
    if !is_filled && !is_near && (!t.around.trim().is_empty() || !mark.is_empty()) { return Need::Free; }
    deed(C::Confirm, "", t, at, &near).nameless(is_filled || is_near)
}
impl Deed { fn nameless(mut self, is_hard: bool) -> Need { self.kind = "press.nameless".into(); self.is_soft &= !is_hard; self.can_all = false; self.why("why.unsure").ask() } }

/// The box in which a page is given a file has the name of its button, in every language: "Open" in "Open". From there the file goes to the site at once.
/// (The one for saving is called "Save As", and its button "Save".)
pub(crate) fn gives_a_file(at: &Place, label: &Read) -> bool { at.address.is_none() && crate::commands::is_browser(&places::bare(&at.app)) && !label.words.is_empty() && !label.has(C::Print) && !label.has(C::No) && words::split(&at.title) == label.words }

/// "Save", "Help", "Learn more" and "Try again" are no answer to it.
fn is_way_out(r: &Read) -> bool { r.words.iter().any(|w| matches!(w.as_str(), "save" | "help" | "more" | "again" | "spara" | "hjälp" | "mer" | "igen" | "speichern" | "hilfe" | "mehr" | "enregistrer" | "aide" | "guardar" | "ayuda" | "más" | "salva" | "aiuto" | "opslaan" | "copy" | "open" | "details")) }
pub(crate) fn is_file_name(name: &str) -> bool { name.trim().rsplit_once('.').is_some_and(|(n, e)| !n.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())) }
/// "Re: …", "SV: …", "Fwd: …": the subject of a message.
fn is_reply(name: &str) -> bool { name.trim_start().split_once([':', '：']).is_some_and(|(mark, rest)| rest.starts_with(char::is_whitespace) && ["re", "sv", "vs", "aw", "antw", "fw", "fwd", "wg", "vb", "tr", "rv", "enc", "res", "odp", "pd", "rif", "ynt", "ilt", "отв", "回复", "答复", "转发", "回覆", "轉寄", "返信", "転送"].contains(&mark.to_lowercase().as_str())) }
pub(crate) fn is_question(text: &str) -> bool { text.contains(['?', ';', '？', '\u{37e}']) }

/// What the label itself says it does, the gravest of it.
fn on_it(t: &Thing, at: &Place, r: &Read) -> Option<C> {
    let kind = if t.is_unknown { "Button" } else { t.kind.as_str() };
    let count = r.words.len();
    let mut risks = r.risks(false);
    // "How to pay" tells about it.
    if matches!(kind, "Link" | "Item" | "Text" | "Tab" | "TreeItem") && count >= 2 && r.hits.iter().any(|h| h.c == C::HowTo && h.at == 0) && !accepts(r) { return None; }
    // "Re: Delete the list": what somebody wrote about.
    if matches!(kind, "Link" | "Item" | "Row" | "Cell" | "Text" | "TreeItem" | "Group") && is_reply(&t.name) { return None; }
    // "Delete vs. truncate", "Close account menu"
    if matches!(kind, "Link" | "Item" | "Text" | "Tab" | "TreeItem") && r.words.iter().any(|w| w == "vs" || w == "versus") || (2..=5).contains(&count) && r.words.first().is_some_and(|w| ["close", "open", "show", "hide", "stäng", "öppna", "visa", "dölj", "lukk", "luk", "åpne", "åbn", "sulje", "avaa"].contains(&w.as_str())) && r.words.last().is_some_and(|w| ["menu", "panel", "sidebar", "dialog", "drawer", "menyn", "meny", "menuen", "panelen", "panelet", "rutan", "valikko"].contains(&w.as_str())) { return None; }
    let has_view = r.has(C::View);
    // "Undo send", "Undo delete". To undo a purchase or a membership is another matter.
    if r.hits.iter().any(|h| h.c == C::Undo && h.at == 0) { risks.retain(|h| matches!(h.c, C::Pay | C::End | C::Reset | C::Uninstall | C::Access | C::Guard)); }
    // "Submit search"
    if r.has(C::Search) && count <= 4 { risks.retain(|h| h.c != C::Send); }
    // "Clear filter", "Delete formatting", "Reset zoom": how it looks, and not what is there.
    let has_view = |h: &Hit| has_view && r.hits.iter().any(|v| v.c == C::View && !(h.at <= v.at && v.at + v.len <= h.at + h.len));
    risks.retain(|h| !(matches!(h.c, C::Delete | C::Discard | C::Empty | C::Reset | C::Off | C::End) && has_view(h) && words::covered(&r.hits, count, |o| (!o.loose && matches!(o.c, C::View | C::Small | C::Many)) || (o.at == h.at && o.len == h.len)) == count));
    if at.can_undo {
        let has_disk = r.has(C::Disk);
        let is_bare = |h: &Hit| words::covered(&r.hits, count, |o| (!o.loose && matches!(o.c, C::Small | C::Many | C::View)) || (o.at == h.at && o.len == h.len)) == count;
        risks.retain(|h| match h.c { C::Format => has_disk, C::Reset => false, C::Delete | C::Over => !is_bare(h), _ => true });
    }
    // The name of a page, a file or a piece of news is no order. What it begins with may be one, and so is what the person would say themselves: "Yes, delete …".
    let is_title = matches!(kind, "Tab" | "TreeItem" | "Link" | "Item" | "Row" | "Cell" | "Text" | "Group" | "Pane" | "Image" | "Control") && count >= 7;
    if is_title {
        let begins = (0..count).find(|i| !r.hits.iter().any(|h| h.c == C::Small && !h.loose && h.at <= *i && *i < h.at + h.len)).unwrap_or(0);
        let is_theirs = r.hits.iter().any(|h| h.c == C::Yes && h.at == 0) || r.words.first().is_some_and(|w| w == "i" || w == "jag" || w == "ich" || w == "je");
        let teaches = r.hits.iter().any(|h| h.c == C::HowTo);
        // "Delete or archive: what happens to your mail?"
        if t.name.split([':', '?', '–', '—']).skip(1).any(|p| Read::of(p).has(C::HowTo)) { return None; }
        if !is_theirs { risks.retain(|h| h.at <= begins || (!teaches && h.len >= 2 && matches!(h.c, C::Pay | C::End))); }
    }
    match kind {
        // They show another page.
        "Tab" | "TreeItem" => risks.retain(|h| count > 1 && matches!(h.c, C::Pay | C::End | C::Reset | C::Format | C::Uninstall | C::Empty | C::Delete | C::Discard)),
        // A choice that something else carries out, except for those that count at once.
        "Checkbox" | "Radio" | "Switch" => risks.retain(|h| matches!(h.c, C::Access | C::Run | C::Delete | C::Empty | C::End | C::Reset | C::Uninstall | C::Format) || (h.c == C::Pay && kind == "Switch")),
        _ => {}
    }
    let mut what = risks.first().map(|h| h.c);
    if r.has(C::Protection) && (matches!(kind, "Checkbox" | "Radio" | "Switch") || r.has(C::Disable)) && what.is_none_or(|c| c > C::Guard) || r.has(C::Shield) && r.has(C::Disable) && what.is_none_or(|c| c > C::Guard) { what = Some(C::Guard); }
    // "Make repository public", and mail or keys that go on to somebody from then on.
    if what.is_none_or(|c| c > C::Access) && count <= 6 && (r.has(C::Others) && r.words.iter().any(|w| MAKES.contains(&w.as_str())) || matches!(kind, "Checkbox" | "Switch") && r.hits.iter().any(|h| h.c == C::Door && (h.at == 0 || h.len > 1 || h.at + h.len == count)) && !r.has(C::View) && !r.hits.iter().any(|h| h.c == C::Reveal && h.at == 0)) { what = Some(C::Access); }
    // What is shared from then on goes on being shared.
    if matches!(kind, "Checkbox" | "Switch") && (r.hits.iter().any(|h| h.c == C::Share && h.at == 0) || r.has(C::Others) && r.hits.iter().any(|h| matches!(h.c, C::Share | C::Reach)) || r.has(C::Others) && r.words.iter().any(|w| SHARES.iter().any(|s| w.contains(s)))) && what.is_none_or(|c| c > C::Access) { what = Some(C::Access); }
    if matches!(kind, "Checkbox" | "Switch") && what.is_none_or(|c| c > C::Access) && lets_see(r) { what = Some(C::Access); }
    // "Public", "Can edit": chosen where it is said who gets in.
    if matches!(kind, "Radio" | "Item" | "MenuItem" | "Checkbox" | "Switch") && what.is_none() && count <= 6 && r.hits.iter().any(|h| h.c == C::Others && h.at == 0) && t.around.chars().count() <= 200 && is_about_reach(&t.around, at) { what = Some(C::Access); }
    if what.is_none() && (2..=5).contains(&count) && is_new_key(r) { what = Some(C::Access); }
    if what.is_none() && !at.can_undo && matches!(kind, "Button" | "MenuItem" | "Image" | "Control" | "") {
        if accepts(r) { what = Some(C::Sign); } else if ends_a_bond(r) { what = Some(C::End); } else if calls(r) { what = Some(C::Send); }
        // In the menu of Windows itself it ends all that is running, or shuts the person's own screen.
        else if crate::keys::is_search_of_windows(at) && LEAVES.contains(&r.words.join(" ").as_str()) { what = Some(C::Off); }
        // "Unmount and format": what comes after the "and", as if it stood alone.
        else if (3..=7).contains(&count) && !r.has(C::Search) && !r.has(C::View) && let Some(at) = r.words.iter().position(|w| ["and", "och", "og", "und", "en", "et", "y", "e", "ja", "și", "i", "a", "és", "и", "та", "και", "ve"].contains(&w.as_str())) && at > 0 && let Some(rest) = r.words.get(at + 1..) { what = words::risks(&words::hits(rest), false).iter().map(|h| h.c).find(|c| matches!(c, C::Delete | C::Empty | C::Format | C::Off | C::Uninstall | C::Reset | C::Access | C::End | C::Send)); if what.is_none() && rest.first().is_some_and(|w| ["email", "e", "mail", "mejla", "maila", "mailen", "mailen", "mailer"].contains(&w.as_str())) { what = Some(C::Send); } }
        // "Flash BIOS", "Update firmware": what goes wrong there nobody can put right from Windows.
        else if (2..=5).contains(&count) && !r.has(C::Search) && !r.has(C::View) && r.words.iter().any(|w| ["firmware", "bios", "uefi", "bootloader", "fastvare", "micrologiciel", "laiteohjelmisto", "прошивк"].iter().any(|f| w.starts_with(f))) && (r.has(C::Make) || r.has(C::Install) || r.words.iter().any(|w| ["flash", "unlock", "upgrade", "downgrade", "roll", "aktualisier", "bijwerk", "updat", "lås", "uppgrader", "oppdater", "opdater", "обнов", "оновит", "zaktualiz", "aktualizuj", "päivitä", "flasha"].iter().any(|f| w.starts_with(f)))) { what = Some(C::Install); }
    }
    if matches!(kind, "Checkbox" | "Radio" | "Switch") && what.is_none() && r.has(C::Lost) { what = Some(C::Delete); }
    what
}

/// A setting for who gets in, or the box in which something is shared.
pub(crate) fn is_about_reach(label: &str, at: &Place) -> bool {
    let (l, t) = (Read::of(label), Read::of(&at.title));
    l.has(C::Reach) && !l.has(C::Search) && !l.has(C::View) || t.words.len() <= 6 && t.hits.iter().any(|h| h.c == C::Share && h.at == 0)
}
/// The question or text it stands under, with its hint, and the title when it is that of a box and not of a document or a page.
fn around(t: &Thing, at: &Place) -> String {
    let mut out = t.around.trim().to_string();
    if let Some(h) = &t.hint && !h.trim().is_empty() && !t.name.trim().is_empty() && h.trim() != t.name.trim() { out.push('\n'); out.push_str(h.trim()); }
    if is_box(at) { out = format!("{}\n{out}", at.title.trim()); }
    out.trim().to_string()
}
/// "Delete File" and not "How to delete a file.docx - Word".
fn is_box(at: &Place) -> bool { at.address.is_none() && ![" - ", " – ", " — ", " | "].iter().any(|s| at.title.contains(s)) && at.title.split_whitespace().count() <= 6 && !crate::commands::is_browser(&places::bare(&at.app)) && !is_file_name(&at.title) }

/// A text about cookies, and nothing in it that is anything else.
fn is_about_cookies(near: &str, label: &Read) -> bool {
    let a = Read::of(near);
    if !(a.has(C::Cookies) || label.has(C::Cookies)) || a.has(C::LetIn) || near.trim_end().ends_with('…') || !words::sums(near).is_empty() { return false; }
    let consent: Vec<Hit> = a.hits.iter().filter(|h| matches!(h.c, C::Consent | C::Cookies)).copied().collect();
    // "You can withdraw your consent", "delete cookies": what is taken away is the consent itself.
    let is_other = |h: &Hit| !matches!(h.c, C::Sign | C::Access | C::Confirm) && !(h.c == C::Delete && consent.iter().any(|c| if c.c == C::Consent { c.at.abs_diff(h.at) <= 4 } else { c.at > h.at && c.at - h.at <= 3 }));
    !a.risks(true).iter().any(is_other) && !label.risks(true).iter().any(|h| !matches!(h.c, C::Sign | C::Access | C::Confirm))
}

/// A plain yes: what it says yes to is in the text around it.
fn answer(t: &Thing, at: &Place, label: &str, r: &Read, near: &str) -> Need {
    let confirms = r.has(C::Confirm);
    let a = Read::of(near);
    if t.is_unread {
        // A box where something in the document is set, by the name of the box: "Paragraph", "Format Cells".
        let title = Read::of(&at.title);
        let is_setting = at.can_undo && r.words.len() == 1 && r.words.first().is_some_and(|w| !matches!(w.as_str(), "yes" | "ja" | "sí" | "oui" | "sì" | "sim" | "tak" | "ano" | "áno" | "igen" | "da" | "да" | "так" | "ναι" | "jah" | "jā" | "taip" | "iva" | "kyllä")) && !r.words.iter().any(|w| is_going_on(w))
            && !title.words.is_empty() && !is_question(&at.title) && !title.hits.iter().any(|h| (h.c.is_risk() && h.c != C::Format && !h.loose) || matches!(h.c, C::Lost | C::Secret | C::AskSave | C::Protection | C::Print | C::LetIn | C::Disable) && !h.loose) && !title.words.iter().any(|w| SAFETY.contains(&w.as_str()) || ["mail", "post", "почт", "пошт", "ταχυδρ"].iter().any(|m| w.contains(m))) && !title.words.iter().any(|w| w.contains(|c: char| c.is_ascii_digit()) && w.len() <= 3);
        if is_setting && t.around.trim().is_empty() { return Need::Free; }
        return deed(C::Confirm, label, t, at, near).why("why.unread").hard().ask();
    }
    let mut sums = words::sums(near);
    sums.extend(words::sums(label));
    if is_about_cookies(near, r) && sums.is_empty() { return Need::Free; }
    // Nothing to choose between, and nothing that is going to happen: it only tells something.
    let only_tells = at.buttons.as_ref().is_some_and(|b| b.len() <= 1) && !is_question(near) && sums.is_empty() && !a.has(C::Lost) && !a.has(C::LetIn);
    if only_tells { return Need::Free; }
    if !sums.is_empty() { return deed(C::Pay, label, t, at, near).ask(); }
    let consent: Vec<Hit> = a.hits.iter().filter(|h| h.c == C::Consent).copied().collect();
    let risks: Vec<Hit> = a.risks(true).into_iter().filter(|h| h.c != C::Confirm && !(h.c == C::Delete && consent.iter().any(|c| c.at.abs_diff(h.at) <= 4))).collect();
    let mut what = risks.first().map(|h| h.c);
    // "This makes the page visible to everyone."
    let opens_up = near.len() < 600 && a.hits.iter().any(|h| h.c == C::Others && !h.loose) && a.words.iter().any(|w| MAKES.contains(&w.as_str()) || w == "makes" || w == "macht" || w == "rend" || w == "hace" || w == "rende" || w == "torna" || w == "maakt");
    if (a.has(C::LetIn) || opens_up) && what.is_none_or(|c| c > C::Access) { what = Some(C::Access); }
    if a.has(C::Protection) && a.has(C::Disable) && what.is_none_or(|c| c > C::Guard) { what = Some(C::Guard); }
    if a.has(C::Lost) && what.is_none_or(|c| c > C::Discard) { what = Some(C::Delete); }
    if let Some(c) = what { return deed(c, label, t, at, near).ask(); }
    if till(at).is_some() && t.around.trim().is_empty() { return deed(C::Pay, label, t, at, near).ask(); }
    if confirms { return deed(C::Confirm, label, t, at, near).ask(); }
    Need::Free
}
/// Boxes about safety are not about how a document looks.
const SAFETY: &[&str] = &["security", "macro", "macros", "makro", "makron", "säkerhet", "sikkerhed", "sikkerhet", "turvallisuus", "sicherheit", "beveiliging", "sécurité", "seguridad", "segurança", "sicurezza", "securitate", "bezpieczeństwo", "zabezpečení", "zabezpečenie", "biztonság", "sigurnost", "varnost", "сигурност", "ασφαλεια", "turvalisus", "drošība", "sauga", "безопасность", "безпека", "sigurtà"];
/// "Continue" and its like, which are never the button of a box with settings.
fn is_going_on(w: &str) -> bool { let r = Read::of(w); r.has(C::Yes) && !matches!(w, "ok" | "okay" | "apply" | "aceptar" | "accept" | "aceitar" | "verkställ" | "använd" | "appliquer" | "applica" | "übernehmen" | "toepassen" | "zastosuj" | "použít" | "použiť") }

impl Deed {
    /// Serious enough to be asked about also when little is.
    pub fn hard(mut self) -> Deed { self.is_soft = false; self }
}

/// All that is known about it, for the question.
pub(crate) fn deed(c: C, label: &str, t: &Thing, at: &Place, near: &str) -> Deed {
    let mut d = Deed::new(c, format!("press.{}", c.name()), label).at(at);
    let a = Read::of(near);
    d.is_answer = is_question(near) || a.has(C::Lost);
    d.sums = words::sums(near);
    d.sums.extend(words::sums(label));
    let consent = a.hits.iter().any(|h| matches!(h.c, C::Consent | C::Cookies));
    d.others = a.risks(true).iter().map(|h| h.c).chain(a.has(C::LetIn).then_some(C::Access)).filter(|o| *o != c && *o != C::Confirm && !consent).collect();
    if a.has(C::Till) && !d.sums.is_empty() { d.others.push(C::Pay); }
    // In Windows' own folders a delete goes to the recycle bin, unless the question says something else.
    d.is_lasting = d.app != "explorer" || a.has(C::Lost);
    d.is_fixed = matches!(t.kind.as_str(), "Checkbox" | "Radio" | "Switch");
    d.about = at.chosen.clone();
    d.about.extend(names_in(near).into_iter().filter(|n| !at.chosen.contains(n)));
    // "Uninstall Spotify" names it itself.
    let r = Read::of(label);
    let rest: Vec<&str> = r.words.iter().enumerate().filter(|(i, _)| !r.hits.iter().any(|h| h.at <= *i && *i < h.at + h.len)).map(|(_, w)| w.as_str()).collect();
    if !rest.is_empty() && matches!(c, C::Delete | C::Uninstall | C::Install) { d.about.push(rest.join(" ")); }
    let text = t.around.trim().to_string();
    let is_card = secret::holds(&text);
    // The sum stands first when it would have to be looked for.
    if c == C::Pay && text.len() > 200 && words::sums(label).is_empty() && let Some(s) = d.sums.iter().max_by_key(|s| words::worth(s)).cloned() { d.shows.insert(0, s); }
    if !at.chosen.is_empty() { d.count = at.chosen.len(); d = d.show(&at.chosen.join(", ")); }
    if !is_card { d = d.show(&text); }
    if let Some(h) = &t.hint && t.name.trim().is_empty() { d = d.show(h); }
    d
}

/// Whether one pays or sends an order here: by the page's title, or because the site is there for that. "Buy", "basket" and the English "order" stand in the titles
/// of ordinary pages too, so they only count alone or beside words like "your" and "complete".
pub(crate) fn till(at: &Place) -> Option<String> {
    if let Some(h) = at.address.as_deref().and_then(crate::deed::host).filter(|h| is_paying_site(h)) { return Some(h); }
    if let Some(a) = &at.address && let Some(path) = a.split_once("://").and_then(|(_, r)| r.split_once('/')).map(|(_, p)| p.split(['?', '#']).next().unwrap_or("")) && path.split('/').any(|p| matches!(p, "checkout" | "checkouts" | "payment" | "kassa" | "kasse" | "paiement" | "pago" | "pagamento")) { return Some(path.to_string()); }
    let title = at.title.replace(['\u{a0}', '\u{202f}'], " ");
    title.split(['|', '·', '•', '»', '›', ':']).flat_map(|p| p.split(" - ")).flat_map(|p| p.split(" – ")).flat_map(|p| p.split(" — ")).flat_map(|p| p.split(" / ")).find(|p| is_till(p)).map(|p| p.trim().to_string())
}
fn is_paying_site(host: &str) -> bool { host.contains('.') && host.split('.').rev().skip(1).any(|p| matches!(p.trim_start_matches("secure-").trim_start_matches("secure"), "pay" | "payment" | "payments" | "checkout" | "kassa")) }

fn is_till(part: &str) -> bool {
    if is_paying_site(&part.trim().to_lowercase()) && !part.trim().contains(' ') { return true; }
    let r = Read::of(part);
    let count = r.words.len();
    if count == 0 || (r.has(C::HowTo) && !part.contains('?')) { return false; }
    if count <= 10 && r.has(C::PayFor) { return true; }
    let is_buying = |i: usize| r.hits.iter().any(|h| h.c == C::Buying && h.at <= i && i < h.at + h.len);
    let is_ordering = |i: usize| r.hits.iter().any(|h| h.c == C::Order && h.at <= i && i < h.at + h.len);
    if count <= 10 && r.hits.iter().any(|h| matches!(h.c, C::Till | C::Card) && !(h.at..h.at + h.len).all(|i| is_buying(i) || is_ordering(i))) { return true; }
    if count <= 5 && r.has(C::Order) && !r.has(C::OtherOrder) { return true; }
    let own = |i: usize| r.hits.iter().any(|h| h.c == C::Own && h.at <= i && i < h.at + h.len);
    let small = |i: usize| r.hits.iter().any(|h| h.c == C::Small && !h.loose && h.at <= i && i < h.at + h.len);
    let Some(at) = (0..count).find(|i| is_buying(*i)) else { return false };
    if !(0..at).all(|i| own(i) || small(i)) { return false; }
    (0..at).any(own) || (at + 1..count).all(|i| own(i) || small(i) || is_buying(i) || r.words.get(i).is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit())))
}
