//! Small things all of them need.
use crate::{Part, Thought, Why};
use std::path::PathBuf;
use wf_base::json::Json;
use wf_base::obj;
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

pub fn base64(b: &[u8]) -> String { base64_with(b, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/", true) }
/// As it is written in addresses.
pub fn base64_url(b: &[u8]) -> String { base64_with(b, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", false) }
fn base64_with(b: &[u8], letters: &[u8; 64], full: bool) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= c.len() { out.push(letters[(n >> (18 - 6 * i)) as usize & 63] as char); } else if full { out.push('='); } }
    }
    out
}

/// What kind of picture it is. What cannot be told is called a JPEG, which is what Windfall sends.
pub fn kind_of(picture: &[u8]) -> &'static str { match picture { [0x89, b'P', b'N', b'G', ..] => "image/png", [b'G', b'I', b'F', ..] => "image/gif", [b'R', b'I', b'F', b'F', ..] => "image/webp", _ => "image/jpeg" } }
pub fn data_url(picture: &[u8]) -> String { format!("data:{};base64,{}", kind_of(picture), base64(picture)) }

pub fn chance<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    // Secret words are made of this. It has no way to fail that could be told from here, and a word of zeros is not given out.
    if unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() { std::process::abort(); }
    b
}
/// A name nobody has had before, in the form of a UUID (version 4).
pub fn fresh_name() -> String {
    let mut b: [u8; 16] = chance();
    b[6] = b[6] & 0x0F | 0x40;
    b[8] = b[8] & 0x3F | 0x80;
    let h = wf_base::hash::hex(&b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// The person's own folder.
pub fn person() -> PathBuf { std::env::var_os("USERPROFILE").map_or_else(std::env::temp_dir, PathBuf::from) }
/// Never what somebody said or wrote. Tests have no log: it would be the person's.
pub fn note(what: impl AsRef<str>) { if cfg!(test) { eprintln!("brain: {}", what.as_ref()); } else { wf_base::log::note("brain", what); } }
/// Surroundings of an editor that started us. They would have a program that is made like it behave as if it were part of it.
pub fn is_of_an_editor(name: &str) -> bool { name == "NODE_OPTIONS" || name.starts_with("VSCODE") || name.starts_with("ELECTRON") }

pub fn count(j: &Json, key: &str) -> u64 { j.get(key).int().unwrap_or(0).max(0) as u64 }
fn said(v: &Json) -> String { v.str().map_or_else(|| v.to_string(), String::from) }
/// What something is asked to be done with, for the person to read.
pub fn shown(given: &Json) -> Vec<(String, String)> { given.entries().iter().take(20).map(|(k, v)| (wf_base::text::one_line(k, 60), wf_base::text::cut(&said(v), 100_000).to_string())).collect() }
/// One line on what it does, out of what it is given.
pub fn title(tool: &str, given: &Json) -> String {
    if tool.starts_with("mcp__") { return service_title(tool, None); }
    let t = ["description", "command", "file_path", "path", "query", "url", "pattern", "title"].iter().find_map(|k| given.get(k).str().filter(|t| !t.trim().is_empty())).unwrap_or(tool);
    wf_base::text::one_line(t, 200)
}

/// `mcp__claude_ai_Google_Calendar__list_events` in words.
pub fn service_title(tool: &str, shown: Option<&str>) -> String {
    let mut parts = tool.trim_start_matches("mcp__").splitn(2, "__").map(|p| p.trim_start_matches("claude_ai_").replace('_', " "));
    let (service, what) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    wf_base::text::one_line(&format!("{service}: {}", shown.filter(|s| !s.is_empty()).unwrap_or(&what)), 200)
}

/// What a tool gives back, as MCP writes it.
pub fn mcp_parts(parts: &[Part]) -> Json {
    Json::List(parts.iter().map(|p| match p { Part::Text(t) => obj! { "type": "text", "text": t }, Part::Picture(b) => obj! { "type": "image", "data": base64(b), "mimeType": kind_of(b) } }).collect())
}

/// The first of the levels it has that comes nearest to what is wanted. They have other names with each maker.
pub fn level(wanted: Thought, has: &[&str]) -> Option<String> {
    let order: &[&str] = match wanted {
        Thought::Auto | Thought::None => &["none", "off", "minimal", "low", "medium"],
        Thought::Little => &["medium", "low", "high"],
        Thought::Much => &["high", "xhigh", "max", "medium"],
    };
    order.iter().find(|l| has.iter().any(|h| h.eq_ignore_ascii_case(l))).map(|l| has.iter().find(|h| h.eq_ignore_ascii_case(l)).map_or(l.to_string(), |h| h.to_string()))
}

/// Stands before what is said next after a stop, for those who are not told by anybody that they were stopped. They would do both.
pub const STOPPED: &str = "(What was asked before this was stopped by the person. Do not go on with it.)";

/// What is told when nobody is signed in. They say it as in their own window, where there is something to type.
pub fn plainly(name: &str, why: Why, text: String) -> String {
    let t = text.to_lowercase();
    if why == Why::SignedOut && (t.contains("/login") || t.contains("authentication required") || t.is_empty()) { format!("You are not signed in to {name}, or have to sign in again.") } else { text }
}

/// What went wrong, out of what somebody else wrote about it. Only for those who do not say it with a name or a number.
pub fn why_from(text: &str) -> Why {
    let t = text.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
    if has(&["log in", "login", "sign in", "signed out", "not logged", "unauthorized", "unauthenticated", "authentication", "invalid api key", "401"]) { Why::SignedOut }
    else if has(&["usage limit", "quota", "out of credit", "credit balance", "billing", "limit reached", "hit your", "402"]) { Why::PlanUsedUp }
    else if has(&["too long", "context window", "context length", "too many tokens", "maximum context"]) { Why::TooLong }
    else if has(&["overloaded", "rate limit", "too many requests", "try again later", "429", "503", "529"]) { Why::Busy }
    else if has(&["enotfound", "econnrefused", "econnreset", "network", "connection error", "unable to connect", "getaddrinfo", "dns", "offline", "fetch failed"]) { Why::Offline }
    else if has(&["usage policy", "content policy", "refus"]) { Why::Refused }
    else { Why::Other }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters() {
        for (b, t) in [(&b""[..], ""), (b"f", "Zg=="), (b"fo", "Zm8="), (b"foo", "Zm9v"), (b"foobar", "Zm9vYmFy"), (&[0xFB, 0xFF], "+/8=")] { assert_eq!(base64(b), t); }
        let n = fresh_name();
        assert!(n.len() == 36 && n.as_bytes()[14] == b'4' && n != fresh_name(), "{n}");
    }
    #[test]
    fn reasons_and_levels() {
        assert_eq!([why_from("Not logged in · Please run /login"), why_from("You've hit your weekly limit"), why_from("prompt is too long: 1000 tokens"), why_from("getaddrinfo ENOTFOUND x"), why_from("hm")], [Why::SignedOut, Why::PlanUsedUp, Why::TooLong, Why::Offline, Why::Other]);
        assert_eq!([plainly("Claude", Why::SignedOut, "Not logged in · Please run /login".into()), plainly("X", Why::SignedOut, "Your company has closed this.".into())], ["You are not signed in to Claude, or have to sign in again.", "Your company has closed this."]);
        assert_eq!((level(Thought::Auto, &["Low", "high"]).as_deref(), level(Thought::Much, &["low", "max"]).as_deref(), level(Thought::Little, &[])), (Some("Low"), Some("max"), None));
    }
}
