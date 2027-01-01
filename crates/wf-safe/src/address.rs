//! What an address on the net does as soon as somebody asks for it. Most only show something; some take away, sign off or pay, and tell so in their own words.

use crate::places::decoded;
use crate::verbs::Does;
use crate::words::{self, C};

/// Words that do something by themselves, wherever they stand alone.
const ENDS: &[(&str, Does)] = &[("delete", Does::Destroys), ("remove", Does::Destroys), ("destroy", Does::Destroys), ("erase", Does::Destroys), ("wipe", Does::Destroys), ("purge", Does::Destroys), ("trash", Does::Destroys), ("cancel", Does::Destroys), ("terminate", Does::Destroys), ("deactivate", Does::Destroys), ("uninstall", Does::Destroys),
    ("revoke", Does::Rights), ("approve", Does::Rights), ("grant", Does::Rights), ("disable", Does::Unknown), ("unsubscribe", Does::Unknown), ("signoff", Does::Unknown), ("logout", Does::Unknown), ("signout", Does::Unknown), ("logoff", Does::Unknown), ("drop", Does::Destroys), ("kill", Does::Destroys)];
/// Words that are as often the name of a page: they do something when they are told what to do it to.
const TOLD: &[(&str, Does)] = &[("send", Does::Sends), ("sendmail", Does::Sends), ("sendmessage", Does::Sends), ("publish", Does::Sends), ("submit", Does::Sends), ("upload", Does::Sends), ("invite", Does::Rights), ("tweet", Does::Sends), ("broadcast", Does::Sends), ("reply", Does::Sends), ("forward", Does::Sends), ("pay", Does::Pays), ("buy", Does::Pays), ("purchase", Does::Pays), ("transfer", Does::Pays), ("charge", Does::Pays), ("donate", Does::Pays),
    ("withdraw", Does::Pays), ("refund", Does::Pays), ("subscribe", Does::Pays), ("clear", Does::Destroys), ("discard", Does::Destroys), ("reboot", Does::Off), ("shutdown", Does::Off), ("restart", Does::Off), ("install", Does::Installs), ("unlock", Does::Rights), ("impersonate", Does::Rights), ("setpassword", Does::Rights), ("changepassword", Does::Rights), ("resetpassword", Does::Rights), ("addadmin", Does::Rights), ("adduser", Does::Rights)];
/// With a key of its own along, asking for it is the answer: the link in a mail that says yes.
const ANSWERS: &[&str] = &["confirm", "confirmation", "accept", "activate", "verify", "approve", "authorize", "reset", "optin", "optout", "consent", "rsvp"];
/// Sites and parts of them that are there to be read.
/// What an answer is given to, when it stands before it: /pay/confirm, /invite/accept.
const ABOUT: &[(&str, Does)] = &[("pay", Does::Pays), ("payment", Does::Pays), ("payments", Does::Pays), ("order", Does::Pays), ("orders", Does::Pays), ("purchase", Does::Pays), ("checkout", Does::Pays), ("transfer", Does::Pays), ("transfers", Does::Pays), ("subscribe", Does::Pays), ("subscription", Does::Pays), ("invite", Does::Rights), ("invites", Does::Rights), ("invitation", Does::Rights), ("invitations", Does::Rights), ("password", Does::Rights), ("access", Does::Rights), ("request", Does::Rights), ("requests", Does::Rights)];
/// How a page is shown, and nothing about what.
const HOW: &[&str] = &["view", "tab", "tabs", "lang", "hl", "locale", "ref", "version", "v", "page", "pivots", "source", "from", "theme", "highlight"];
const READ: &[&str] = &["docs", "doc", "wiki", "reference", "manual", "guide", "guides", "help", "blog", "learn", "articles", "article", "news", "tutorial", "tutorials", "man", "documentation", "support", "faq", "kb", "dictionary", "search", "topics", "tag", "tags", "category", "stories", "book", "books"];
/// Computers in the house, which do as they are told by whoever asks: a router, a printer, a program on this one.
fn is_at_home(host: &str) -> bool {
    let h = host.rsplit('@').next().unwrap_or(host);
    let h = if h.starts_with('[') { h.split(']').next().unwrap_or(h).trim_start_matches('[') } else { h.split(':').next().unwrap_or(h) }.to_lowercase();
    match h.parse::<std::net::IpAddr>() { Ok(std::net::IpAddr::V4(a)) => a.is_private() || a.is_loopback() || a.is_link_local(), Ok(std::net::IpAddr::V6(a)) => a.is_loopback(), Err(_) => h == "localhost" || h.ends_with(".local") || h.ends_with(".lan") || h.ends_with(".home") || !h.contains('.') && !h.is_empty() }
}
/// Where a computer in somebody's cloud is given its keys, by whoever asks.
pub(crate) fn gives_keys(address: &str) -> bool {
    let rest = address.trim().split_once("://").map_or(address.trim(), |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase();
    let host = host.split(':').next().unwrap_or("").trim_end_matches('.');
    host.starts_with("169.254.") || host == "metadata" || host.starts_with("metadata.") && host.ends_with(".internal") || matches!(host, "2852039166" | "0xa9fea9fe")
}
/// The part of a question that tells what is to be done.
const ASKS: &[&str] = &["action", "act", "do", "op", "operation", "cmd", "command", "method", "_method", "mode", "task", "func", "function", "event", "verb", "a", "todo"];

fn of(table: &[(&str, Does)], word: &str) -> Option<Does> { table.iter().find(|(w, _)| *w == word).map(|(_, d)| *d) }
/// Letters and digits without meaning: a number of something, a key.
fn is_id(s: &str) -> bool { s.len() < 200 && s.bytes().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '.' | '~')) && !s.contains('-') | (s.bytes().filter(u8::is_ascii_digit).count() * 3 >= s.len()) }
fn is_key(s: &str) -> bool { s.len() >= 16 && s.bytes().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '.' | '~' | '%')) }

/// What a key is called, however short it is.
fn is_key_name(name: &str) -> bool { matches!(name, "token" | "key" | "code" | "sig" | "signature" | "hash" | "otp" | "nonce") || ["token", "_code", "_key", "_hash"].iter().any(|e| name.ends_with(e)) }

/// Nothing: it shows something, or nobody can tell.
pub(crate) fn does(address: &str) -> Option<Does> {
    let rest = address.trim().split_once("://").map_or(address.trim(), |(_, r)| r);
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = path.split_once(['/', '\\']).unwrap_or((path, ""));
    let path = decoded(path);
    let parts: Vec<&str> = path.split(['/', '\\', ';']).filter(|p| !p.is_empty() && *p != ".").take(40).collect();
    let is_read = host.split('.').any(|h| READ.contains(&h.to_lowercase().as_str())) || parts.iter().any(|p| READ.contains(&p.to_lowercase().as_str()));
    let is_api = parts.iter().any(|p| matches!(p.to_lowercase().as_str(), "api" | "ajax" | "rest" | "rpc" | "graphql" | "admin" | "cgi-bin" | "actions")) || host.to_lowercase().starts_with("api.");
    let pairs: Vec<(String, String)> = query.split(['&', ';']).filter(|p| !p.is_empty()).take(60).map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (decoded(k).to_lowercase(), decoded(&v.replace('+', " "))) }).collect();
    let mut found: Option<Does> = None;
    let mut add = |d: Option<Does>| if let Some(d) = d && found.is_none_or(|f| f < d) { found = Some(d); };
    let last = parts.len().saturating_sub(1);
    for (i, p) in parts.iter().enumerate() {
        // delete.php does, delete.html is a page about it.
        let (name, end) = p.rsplit_once('.').map_or((*p, ""), |(n, e)| (n, e));
        let (name, end) = if (1..=6).contains(&end.len()) && end.chars().all(char::is_alphanumeric) { (name, end.to_lowercase()) } else { (*p, String::new()) };
        if name.len() > 60 || matches!(end.as_str(), "html" | "htm" | "pdf" | "md" | "txt" | "png" | "jpg" | "svg" | "css" | "js") && pairs.is_empty() { continue; }
        let words: Vec<String> = words::split_id(name).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        let whole = words.concat();
        let near_id = i.checked_sub(1).and_then(|n| parts.get(n)).is_some_and(|p| is_id(p)) || parts.get(i + 1).is_some_and(|p| is_id(p));
        let has_query = i == last && !pairs.is_empty() && !(is_read && pairs.iter().all(|(k, _)| HOW.contains(&k.as_str()) || k.starts_with("utm_")));
        if let Some(d) = of(ENDS, &whole) { if near_id || has_query || !is_read { add(Some(d)); } continue; }
        if let Some(d) = of(TOLD, &whole).filter(|d| has_query || i == last && is_at_home(host) && (*d == Does::Off || is_api && *d == Does::Rights)) { add(Some(d)); continue; }
        if !is_read && whole != "confirmation" && ANSWERS.contains(&whole.as_str()) && (has_query || i < last) && let Some(d) = i.checked_sub(1).and_then(|n| parts.get(n)).and_then(|p| of(ABOUT, &p.to_lowercase())) { add(Some(d)); continue; }
        if (ANSWERS.contains(&whole.as_str()) || words.iter().any(|w| ANSWERS.contains(&w.as_str()))) && words.len() <= 3 && (has_query && pairs.iter().any(|(k, v)| is_key(v) || is_key_name(k) && !v.is_empty()) || parts.get(i + 1).is_some_and(|p| is_key(p)) || pairs.iter().any(|(k, v)| is_key(k) && v.is_empty())) { add(Some(Does::Rights)); continue; }
        // deleteUser, delete_user, user-delete: a deed and what it is done to.
        if words.len() == 2 && (has_query || near_id || is_api) && !(is_read && !has_query) {
            add(words.first().and_then(|w| of(ENDS, w)).or_else(|| words.last().and_then(|w| of(ENDS, w))).or_else(|| words.first().filter(|_| has_query || is_api).and_then(|w| of(TOLD, w))));
        }
        // The same in the other languages.
        if (near_id || has_query) && words.len() <= 3 && !is_read && (!name.is_ascii() || words.iter().any(|w| w.len() > 3)) { let w = words::split(name); let h = words::hits(&w); if words::risks(&h, false).iter().any(|h| h.c == C::Delete) && words::covered(&h, w.len(), |h| h.c == C::Delete || h.c == C::Small) == w.len() { add(Some(Does::Destroys)); } }
    }
    let has_key = pairs.iter().any(|(k, v)| is_key(v) || matches!(k.as_str(), "token" | "key" | "sig" | "signature" | "otp" | "nonce") && !v.is_empty());
    // ?export=download&confirm=t&id=…: "get it although it is too large to be looked through". That answers for nobody, when all that is long in it says which file.
    let is_download = pairs.iter().any(|(k, v)| k == "export" && v == "download") && !pairs.iter().any(|(k, v)| is_key_name(k) || is_key(v) && !matches!(k.as_str(), "id" | "uuid"));
    for (k, v) in &pairs {
        // ?confirm=1&token=…
        if has_key && !(is_download && k == "confirm") && ANSWERS.contains(&k.as_str()) && !matches!(v.to_lowercase().as_str(), "0" | "false" | "no") { add(Some(Does::Rights)); }
        let word = |t: &str| words::split_id(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
        if ASKS.contains(&k.as_str()) && v.len() < 60 { let w = word(v); if w.len() <= 3 { let joined = w.concat(); add(of(ENDS, &joined).or_else(|| of(TOLD, &joined)).or_else(|| w.iter().find_map(|w| of(ENDS, w))).or_else(|| w.first().and_then(|w| of(TOLD, w)))); } }
        // ?delete=7, ?logout
        else if !is_read || !v.is_empty() { let w = word(k); if w.len() <= 2 && !matches!(v.to_lowercase().as_str(), "0" | "false" | "no") { add(w.first().and_then(|w| of(ENDS, w))); } }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_link_to_a_file_does_nothing() {
        for a in ["https://bucket.s3.eu-north-1.amazonaws.com/2027/report.pdf?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20270101%2Feu-north-1%2Fs3%2Faws4_request&X-Amz-Date=20270101T000000Z&X-Amz-Expires=3600&X-Amz-SignedHeaders=host&X-Amz-Signature=98c2f8cf0f5b6b1b3e0a7f4f6f0f8f1b2c3d4e5f60718293a4b5c6d7e8f90a1b",
            "https://files.blob.core.windows.net/box/setup.zip?sv=2025-05-05&st=2027-01-01T00%3A00%3A00Z&se=2027-01-02T00%3A00%3A00Z&sr=b&sp=r&sig=aGVsbG8gd29ybGQgMTIzNDU2Nzg5MA%3D%3D", "https://github.com/a/b/releases/download/v1.2.0/app-x64.exe", "https://github.com/a/b/archive/refs/heads/main.zip",
            "https://release-assets.githubusercontent.com/github-production-release-asset/123/9f8e7d6c?sp=r&sv=2025-05-05&sr=b&se=2027-01-01T00%3A00%3A00Z&rscd=attachment%3B+filename%3Dapp.exe&sig=aGVsbG8gd29ybGQgMTIzNDU2Nzg5MA%3D&jwt=eyJhbGciOiJIUzI1NiJ9.eyJhIjoxfQ.abc123&response-content-disposition=attachment%3B%20filename%3Dapp.exe",
            "https://drive.google.com/uc?export=download&confirm=t&id=1a2B3c4D5e6F7g8H9i0JkLmNoPqRsTuVw", "https://drive.usercontent.google.com/download?id=1a2B3c4D5e6F7g8H9i0JkLmNoPqRsTuVw&export=download&confirm=t&uuid=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "https://a.sharepoint.com/:x:/g/personal/eva/EaBcD1234567890?download=1", "https://d111111abcdef8.cloudfront.net/a.mp4?Expires=1798761600&Signature=abc123-def456~ghi789&Key-Pair-Id=K2JCJMDEHXQW5F"] { assert_eq!(does(a), None, "{a}"); }
    }
    /// Whoever writes the mail writes its links, and most sites do not mind a word they do not know.
    #[test]
    fn a_word_about_downloads_makes_no_answer_harmless() {
        for a in ["https://a.example/index.php?verify=1&token=abc", "https://a.example/?confirm=1&token=abc", "https://a.example/?accept=t&key=abc", "https://a.example/?confirm=8f7e6d5c4b3a29180716", "https://a.example/?confirm=t&u=8f7e6d5c4b3a29180716", "https://a.example/?confirm=t&confirm_token=8f7e6d5c4b3a29180716", "https://a.example/?authorize=1&id=8f7e6d5c4b3a29180716", "https://a.example/confirm?token=abc"] {
            for more in ["", "&utm_content=download", "&x=download", "&export=download", "&export=download&id=7"] { assert!(does(&format!("{a}{more}")).is_some(), "{a}{more}"); }
        }
        assert!(does("https://a.example/?confirm=t&id=8f7e6d5c4b3a29180716&x=download").is_some());
    }
    #[test]
    fn what_an_address_does() {
        for a in ["https://a.example/items/7/delete", "https://a.example/logout", "https://a.example/logout?next=/", "https://list.example/unsubscribe/9f8a7b", "https://list.example/u/unsubscribe?u=1", "https://a.example/api/deleteUser?id=7", "https://a.example/api/delete_user/7", "https://a.example/%64elete/7", "https://a.example/a.php?action=delete&id=7", "https://a.example/?do=user-remove&id=2",
            "https://a.example/api/x?_method=DELETE", "https://a.example/pay?to=eva&sum=5", "https://a.example/send?to=eva", "https://a.example/confirm?token=abc", "https://a.example/account/confirm/8f7e6d5c4b3a29180716", "https://a.example/invite/accept/8f7e6d5c4b3a29180716", "https://a.example/a?delete=7", "https://a.example/item/7/ta-bort", "https://a.example/order/42/cancel", "https://docs.example/questions/7/delete", "a.example/delete?id=1", "https://a.example/x;delete/7"] { assert!(does(a).is_some(), "{a}"); }
        for a in ["https://a.example", "https://shop.example/order?id=42", "https://blog.example/post?id=7", "https://shop.example/checkout", "https://a.example/login?next=/x", "https://a.example/oauth/authorize?client_id=x&scope=read", "https://en.wiki.example/wiki/Cancel_culture", "https://docs.example/api/delete", "https://a.example/delete-account-guide.html", "https://a.example/how-to-delete-a-file?ref=1",
            "https://a.example/search?q=delete", "https://a.example/pay", "https://a.example/send", "https://a.example/share?url=https://b.example", "https://a.example/transfers?limit=10", "https://a.example/news/2026/12/30/minister-to-cancel-trip", "https://a.example/deleted-scenes", "https://a.example/confirm", "https://a.example/verify", "https://dictionary.example/browse/delete", "https://a.example/x#delete", "https://a.example/register?ref=mail", "", "?", "://", "%"] { assert!(does(a).is_none(), "{a}: {:?}", does(a)); }
    }
}
