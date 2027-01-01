//! "Sign in with ChatGPT" for open-source programs that run on the person's own computer: their plan pays for what the model does, and it is
//! asked straight away, without Codex in between (https://developers.openai.com/siwc/token-sharing-open-source, read on 30 December 2026).
//!
//! The person signs in in their own browser, and we never see how. What comes of it is a pass for an hour and a second one, good for thirty
//! days, that is changed for new ones each time it is used. They lie in one file that only this person on this computer can open.
use crate::Why;
use crate::pieces::{base64_url, chance, fresh_name};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::hash::{hex, sha256};
use wf_base::json::Json;
use wf_base::net::{self, Request};
use wf_base::stop::Stop;
use wf_base::text::{one_line, wide};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

pub(crate) const API: &str = "https://api.openai.com/v1";
/// Who one is until one has a name there.
const NEWCOMER: &str = "dynamic_agent_client";
const WANTED: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// Without this one we know who they are and may do nothing.
const PLAN: &str = "chatgpt.tokens.use.direct";
/// The person may have to look for a password.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
/// A pass that has so long to go is still good for a request.
pub(crate) const NEEDED: f64 = 90_000.0;

/// One at a time: a pass that has been changed for a new one is worth nothing, and whoever comes second would lose the sign-in.
static TURN: Mutex<()> = Mutex::new(());

/// A pass, and what is changed for one, goes nowhere but over a sealed line; that nobody sends us on from one to an open one `wf_base::net` sees to. The
/// tests have a server of their own on this computer. (Where the browser comes back to is `http` as well: that is this computer too, as RFC 8252 has it.)
fn is_sealed(url: &str) -> bool { url.starts_with("https://") || cfg!(test) && url.starts_with("http://127.0.0.1:") }
const OPEN_LINE: &str = "Nobody was signed in: the address is not one that begins with https.";

pub(crate) struct Plan { pub auth: String, pub file: PathBuf, pub open: fn(&str) -> bool }
impl Plan {
    pub fn of_the_person() -> Plan { Plan { auth: "https://auth.openai.com".into(), file: file(), open: in_the_browser } }
    #[cfg(test)]
    pub fn pretend(&self, access: &str, refresh: &str) { use wf_base::obj; let mut k = obj! { "client_id": "oaiapp_1" }; take(&mut k, &obj! { "access_token": access, "refresh_token": refresh, "expires_in": 3600 }); self.keep(&k).unwrap(); }
    fn read(&self) -> Json { std::fs::read(&self.file).ok().and_then(|b| sealed(&b, false)).and_then(|b| Json::parse(&String::from_utf8_lossy(&b)).ok()).unwrap_or_default() }
    fn keep(&self, j: &Json) -> Result<(), String> {
        let b = sealed(j.to_string().as_bytes(), true).ok_or("Windows did not lock it up, so it was not kept.")?;
        wf_base::files::write(&self.file, &b).map_err(|e| format!("The sign-in could not be kept: {e}"))
    }
    pub fn is_signed_in(&self) -> bool { self.read().get("refresh_token").str().is_some() }

    fn ask(&self, given: &[(&str, &str)], stop: &Stop) -> Result<Json, (Why, String)> {
        if !is_sealed(&self.auth) { return Err((Why::Other, OPEN_LINE.into())); }
        let (url, body) = (format!("{}/api/accounts/oauth/token", self.auth), form(given));
        let mut b = Vec::new();
        let r = Request { method: "POST", url: &url, headers: Vec::new(), body: body.as_bytes(), patience: 20_000 }.header("Content-Type", "application/x-www-form-urlencoded").header("Accept", "application/json");
        let a = net::send(&r, stop, &mut |_, p, _| { b.extend_from_slice(p); b.len() < 1 << 20 }).map_err(|e| (Why::Offline, format!("ChatGPT is not reached: {}.", e.why)))?;
        let j = Json::parse(&String::from_utf8_lossy(&b)).unwrap_or_default();
        if a.status == 200 && j.get("access_token").str().is_some() { return Ok(j); }
        let code = j.get("error").str().or(j.at("error.code").str()).unwrap_or("");
        Err(match (a.status, code) {
            (_, "invalid_grant" | "invalid_refresh_token" | "token_expired" | "refresh_token_expired" | "refresh_token_invalidated" | "refresh_token_reused") => (Why::SignedOut, AGAIN.into()),
            (500.. | 429, _) => (Why::Busy, "ChatGPT has too much to do just now.".into()),
            (s, c) => (Why::Other, format!("ChatGPT did not let us in ({s} {}).", one_line(c, 60))),
        })
    }

    /// The pass for the next request, changed for a new one when it has less than `to_go` milliseconds left. Kept before it is used.
    pub fn pass(&self, to_go: f64, stop: &Stop) -> Result<String, (Why, String)> {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = self.read();
        if let Some(t) = kept.get("access_token").str() && kept.get("until").num().is_some_and(|u| u - wf_base::time::now() > to_go) { return Ok(t.into()); }
        let (Some(client), Some(old)) = (kept.get("client_id").str(), kept.get("refresh_token").str()) else { return Err((Why::SignedOut, AGAIN.into())) };
        match self.ask(&[("grant_type", "refresh_token"), ("client_id", client), ("refresh_token", old), ("resource", API)], stop) {
            Ok(new) => { take(&mut kept, &new); self.keep(&kept).map_err(|e| (Why::Other, e))?; Ok(kept.get("access_token").text().into()) }
            Err((Why::SignedOut, t)) => { forget(&mut kept); let _ = self.keep(&kept); Err((Why::SignedOut, t)) }
            Err(e) => Err(e),
        }
    }
    /// It was refused although its time is not over.
    pub fn is_no_good(&self) { let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner()); let mut kept = self.read(); if kept.remove("access_token").is_some() { let _ = self.keep(&kept); } }

    pub fn sign_in(&self, stop: &Stop) -> Result<(), String> {
        if !is_sealed(&self.auth) { return Err(OPEN_LINE.into()); }
        let mut kept = self.read();
        let host = kept.get("host").str().map_or_else(|| format!("urn:uuid:{}", fresh_name()), String::from);
        // Whoever was here before is known there under a name of their own.
        let (before, who) = (kept.get("client_id").str().map(String::from), kept.get("subject").str().map(String::from));
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("The browser would have no way back to Windfall: {e}"))?;
        let port = l.local_addr().map_err(|e| e.to_string())?.port();
        l.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (back, state, nonce, secret) = (format!("http://127.0.0.1:{port}/auth/callback"), hex(&chance::<16>()), hex(&chance::<16>()), base64_url(&chance::<48>()));
        let proof = base64_url(&sha256(secret.as_bytes()));
        let mut given = vec![("response_type", "code"), ("client_id", before.as_deref().unwrap_or(NEWCOMER)), ("ext_agent_host_id", &host), ("redirect_uri", &back), ("scope", WANTED), ("resource", API), ("state", &state), ("nonce", &nonce), ("code_challenge", &proof), ("code_challenge_method", "S256")];
        match &before { None => given.push(("agent_name_hint", "Windfall")), Some(_) => given.extend([("id_token", "id_token_hint"), ("email", "login_hint")].iter().filter_map(|(k, n)| kept.get(k).str().map(|v| (*n, v)))) }
        if !(self.open)(&format!("{}/api/accounts/authorize?{}", self.auth, form(&given))) { return Err("The browser did not open.".into()); }

        let came = came_back(&l, &state, stop)?;
        let of = |k: &str| came.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        match of("error") { None => {} Some("access_denied") => return Err("Nobody was signed in: it was not allowed in the browser.".into()), Some(e) => return Err(format!("Nobody was signed in ({}).", one_line(e, 80))) }
        let client = match (&before, of("client_id")) {
            (None, Some(c)) if c != NEWCOMER && !c.is_empty() => c.to_string(),
            (Some(b), None) => b.clone(),
            (Some(b), Some(c)) if b == c => b.clone(),
            _ => return Err("Nobody was signed in: the answer was for somebody else.".into()),
        };
        let code = of("code").ok_or("Nobody was signed in: the answer had nothing in it.")?;
        let new = self.ask(&[("grant_type", "authorization_code"), ("client_id", &client), ("code", code), ("code_verifier", &secret), ("redirect_uri", &back), ("resource", API)], stop).map_err(|(_, t)| t)?;
        let id = who_is(new.get("id_token").text(), &self.auth, &client, &nonce).ok_or("Nobody was signed in: the answer was not one that can be believed.")?;
        if who.is_some_and(|w| w != id.0) {
            // Two people in one record would have one pay for the other. The next time it is a new one.
            forget(&mut kept);
            for k in ["client_id", "subject", "email"] { kept.remove(k); }
            let _ = self.keep(&kept);
            return Err("That is another account than before. Sign in once more to use it from now on.".into());
        }
        if !new.get("scope").text().split(' ').any(|s| s == PLAN) { return Err("You are signed in, and Windfall was not allowed to use your ChatGPT plan. Sign in once more and allow it.".into()); }
        kept.set("host", host).set("client_id", client).set("subject", id.0).set("email", id.1);
        take(&mut kept, &new);
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        self.keep(&kept)
    }

    /// There, too: a pass that is only thrown away here would go on being good.
    pub fn sign_out(&self, stop: &Stop) -> Result<(), String> {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = self.read();
        let (Some(client), Some(pass)) = (kept.get("client_id").str().map(String::from), kept.get("refresh_token").str().map(String::from)) else { return Ok(()) };
        forget(&mut kept);
        self.keep(&kept)?;
        let find = || -> Result<(), String> {
            if !is_sealed(&self.auth) { return Err("the address does not begin with https".into()); }
            let a = net::fetch(&Request::get(&format!("{}/.well-known/openid-configuration", self.auth)), 1 << 20, stop).map_err(|e| e.why)?;
            let about = Json::parse(&a.text()).unwrap_or_default();
            let at = about.get("revocation_endpoint").str().filter(|u| is_sealed(u) && u.starts_with(&format!("{}/", self.auth))).ok_or("it does not say where")?;
            let body = form(&[("token", &pass), ("token_type_hint", "refresh_token"), ("client_id", &client)]);
            net::fetch(&Request { method: "POST", url: at, headers: Vec::new(), body: body.as_bytes(), patience: 20_000 }.header("Content-Type", "application/x-www-form-urlencoded"), 1 << 20, stop).map(|_| ()).map_err(|e| e.why)
        };
        find().map_err(|e| format!("Signed out here. ChatGPT did not hear of it ({e}), so take Windfall out in its settings too."))
    }
}
const AGAIN: &str = "Sign in with ChatGPT again.";

fn file() -> PathBuf { if cfg!(test) { std::env::temp_dir().join("wf-chatgpt-nobody") } else { wf_base::files::home().join("chatgpt.key") } }
fn take(kept: &mut Json, new: &Json) {
    for k in ["access_token", "refresh_token", "id_token", "scope"] { if let Some(v) = new.get(k).str() { kept.set(k, v); } }
    kept.set("until", wf_base::time::now() + new.get("expires_in").num().unwrap_or(3600.0).clamp(0.0, 86_400.0) * 1000.0);
}
/// The passes. The name one has there stays, for the next time.
fn forget(kept: &mut Json) { for k in ["access_token", "refresh_token", "id_token", "until", "scope"] { kept.remove(k); } }

// SAFETY: both texts end with a zero and live until the call is over.
fn in_the_browser(url: &str) -> bool { let (open, url) = (wide("open"), wide(url)); unsafe { ShellExecuteW(None, PCWSTR(open.as_ptr()), PCWSTR(url.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) }.0 as usize > 32 }

/// Locks it up so that only this person on this computer can open it, or opens it.
fn sealed(b: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: b.len().try_into().ok()?, pbData: b.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `from` is only read, though its type does not say so. `to` is a piece of memory that Windows gives away: it is copied at the length that goes with it, and let go of once.
    unsafe {
        if lock { CryptProtectData(&from, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) } else { CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) }.ok()?;
        if to.pbData.is_null() { return None; }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData.cast())));
        Some(out)
    }
}

/// Waits for the browser to come back with the right word. Whoever else knocks is told no, and is not taken for it.
fn came_back(l: &TcpListener, state: &str, stop: &Stop) -> Result<Vec<(String, String)>, String> {
    let from = Instant::now();
    while from.elapsed() < PATIENCE {
        match l.accept() {
            Ok((mut s, _)) => {
                let given = asked_for(&mut s).and_then(|q| q.strip_prefix("/auth/callback?").map(fields));
                let is_it = given.as_ref().is_some_and(|g| g.iter().any(|(k, v)| k == "state" && v == state));
                let (number, words) = if is_it { ("200 OK", "<b>That is all.</b> You can close this page and go back to Windfall.") } else { ("404 Not Found", "There is nothing here.") };
                let page = format!("<!doctype html><meta charset=utf-8><title>Windfall</title><body style=\"font:18px 'Segoe UI',sans-serif;margin:20vh auto;max-width:30em;text-align:center\">{words}");
                let _ = s.write_all(format!("HTTP/1.1 {number}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes());
                if let Some(g) = given.filter(|_| is_it) { return Ok(g); }
            }
            Err(_) => if !stop.rest(Duration::from_millis(50)) { return Err("It was stopped.".into()); },
        }
    }
    Err("Nobody signed in for a quarter of an hour.".into())
}
/// What the first line of a request asks for.
fn asked_for(s: &mut TcpStream) -> Option<String> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let (mut all, mut b) = (Vec::new(), [0u8; 4096]);
    while !all.windows(4).any(|w| w == b"\r\n\r\n") && all.len() < 64 << 10 { let n = s.read(&mut b).ok()?; if n == 0 { break; } all.extend_from_slice(b.get(..n)?); }
    let text = String::from_utf8_lossy(&all);
    Some(text.lines().next()?.strip_prefix("GET ")?.split(' ').next()?.to_string())
}

fn form(of: &[(&str, &str)]) -> String {
    let safe = |t: &str| t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    of.iter().map(|(k, v)| format!("{k}={}", safe(v))).collect::<Vec<_>>().join("&")
}
fn fields(t: &str) -> Vec<(String, String)> {
    let plain = |t: &str| {
        let (mut out, mut rest) = (Vec::new(), t.as_bytes());
        while let [c, more @ ..] = rest {
            let two = more.get(..2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            let (letter, after) = match (c, two) { (b'%', Some(b)) => (b, more.get(2..).unwrap_or_default()), (b'+', _) => (b' ', more), _ => (*c, more) };
            out.push(letter);
            rest = after;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    t.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (plain(k), plain(v))).collect()
}

/// Whom an ID token speaks of, and their address. It came to us straight from the one who gives them out, over a line whose other end Windows
/// has made sure of, and that stands in for its signature (OpenID Connect Core 1.0, 3.1.3.7, number 6). All else in it is looked at.
fn who_is(token: &str, auth: &str, client: &str, nonce: &str) -> Option<(String, String)> {
    let j = Json::parse(&String::from_utf8_lossy(&letters_back(token.split('.').nth(1)?)?)).ok()?;
    let is_for_us = j.get("aud").str() == Some(client) || j.get("aud").list().iter().any(|a| a.str() == Some(client));
    let is_good = j.get("exp").num()? * 1000.0 > wf_base::time::now() - 300_000.0;
    (j.get("iss").str()?.trim_end_matches('/') == auth && is_for_us && is_good && j.get("nonce").str() == Some(nonce)).then(|| (j.get("sub").text().to_string(), j.get("email").text().to_string())).filter(|(s, _)| !s.is_empty())
}
fn letters_back(t: &str) -> Option<Vec<u8>> {
    let (mut out, mut n, mut bits) = (Vec::with_capacity(t.len() * 3 / 4), 0u32, 0);
    for c in t.trim_end_matches('=').bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'-' | b'+' => 62, b'_' | b'/' => 63, _ => return None };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((n >> bits) as u8); n &= (1 << bits) - 1; }
    }
    Some(out)
}

pub(crate) fn is_signed_in() -> bool { let p = Plan::of_the_person(); Path::exists(&p.file) && p.is_signed_in() }

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::obj;
    use std::sync::mpsc::{Receiver, Sender, channel};

    #[test]
    fn letters_and_forms() {
        for b in [&b""[..], b"f", b"fo", b"foo", &[0xFB, 0xFF, 0]] { assert_eq!(letters_back(&base64_url(b)).as_deref(), Some(b)); }
        assert_eq!(letters_back("a b"), None);
        assert_eq!(form(&[("a", "x y&å"), ("b", "")]), "a=x%20y%26%C3%A5&b=");
        assert_eq!(fields("a=x+y%26%C3%A5&b=&c=%zz%2&d"), [("a".into(), "x y&å".into()), ("b".into(), String::new()), ("c".into(), "%zz%2".into())]);
        let b = sealed(b"secret", true).unwrap();
        assert!(!b.windows(6).any(|w| w == b"secret") && sealed(&b, false).as_deref() == Some(b"secret") && sealed(b"rubbish", false).is_none());
    }

    #[test]
    fn nothing_goes_over_an_open_line() {
        for (url, yes) in [("https://auth.openai.com", true), ("http://auth.openai.com", false), ("http://127.0.0.1.example.com", false), ("HTTP://auth.openai.com", false), ("ftp://auth.openai.com", false), ("", false)] { assert_eq!(is_sealed(url), yes, "{url}"); }
        let p = Plan { auth: "http://auth.example.com".into(), file: std::env::temp_dir().join(format!("wf-chatgpt-open-{}", std::process::id())), open: |_| panic!("the browser was opened") };
        p.keep(&obj! { "client_id": "oaiapp_1", "refresh_token": "refresh-1" }).unwrap();
        assert!(p.sign_in(&Stop::new()).unwrap_err().contains("https"));
        assert!(matches!(p.pass(NEEDED, &Stop::new()), Err((Why::Other, t)) if t.contains("https")));
        assert!(p.sign_out(&Stop::new()).unwrap_err().contains("https") && !p.is_signed_in(), "here it is thrown away all the same");
        let _ = std::fs::remove_file(&p.file);
    }

    /// OpenAI's side of it, and the browser of a person.
    struct There { at: String, asked: Receiver<(String, Vec<(String, String)>)>, answers: Sender<(u32, String)> }
    fn there() -> There {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ((tell, asked), (answers, next)) = (channel(), channel::<(u32, String)>());
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || for s in l.incoming() {
            let mut s = s.unwrap();
            let (mut b, mut all) = ([0u8; 8192], Vec::new());
            loop {
                let n = s.read(&mut b).unwrap();
                all.extend_from_slice(&b[..n]);
                let t = String::from_utf8_lossy(&all).into_owned();
                let Some((head, body)) = t.split_once("\r\n\r\n") else { continue };
                let most: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.parse().unwrap())).unwrap_or(0);
                if body.len() < most { continue; }
                tell.send((head.lines().next().unwrap().to_string(), fields(body))).unwrap();
                break;
            }
            let Ok((status, body)) = next.recv() else { return };
            let _ = s.write_all(format!("HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        });
        There { at, asked, answers }
    }
    fn token(auth: &str, client: &str, nonce: &str, who: &str) -> String { let j = obj! { "iss": auth, "aud": client, "exp": wf_base::time::now() / 1000.0 + 60.0, "nonce": nonce, "sub": who, "email": "someone@example.com" }; format!("x.{}.y", base64_url(j.to_string().as_bytes())) }
    fn passes(n: u32, id: &str, scope: &str) -> String { obj! { "access_token": format!("access-{n}"), "refresh_token": format!("refresh-{n}"), "id_token": id, "expires_in": 3600, "scope": scope, "token_type": "Bearer" }.to_string() }
    fn get(url: &str) -> String { String::from_utf8_lossy(&net::fetch(&Request::get(url), 9999, &Stop::new()).map(|a| a.body).unwrap_or_default()).into_owned() }

    static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Signs in in a browser that does what `then` says with where it is to go.
    fn sign_in(p: &Plan, t: &There, scope: &str, who: &str, answer: impl Fn(&str, &str) -> String + Send) -> Result<(), String> {
        while t.asked.try_recv().is_ok() {}
        std::thread::scope(|s| {
            let done = s.spawn(|| p.sign_in(&Stop::new()));
            let url = loop {
                if let Some(u) = OPENED.lock().unwrap().pop() { break u; }
                if done.is_finished() { return done.join().unwrap(); }
                std::thread::sleep(Duration::from_millis(5));
            };
            assert!(url.starts_with(&format!("{}/api/accounts/authorize?", t.at)), "{url}");
            let given = fields(url.split_once('?').unwrap().1);
            let of = |k: &str| given.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
            assert_eq!((of("scope").as_str(), of("code_challenge_method").as_str(), of("ext_agent_host_id").starts_with("urn:uuid:")), (WANTED, "S256", true));
            // Somebody else on this computer tries first.
            assert_eq!(get(&format!("{}?code=evil&state=guess&client_id=evil", of("redirect_uri"))), "");
            let page = get(&format!("{}?{}", of("redirect_uri"), answer(&of("state"), &of("client_id"))));
            assert!(page.contains("That is all"), "{page}");
            while !done.is_finished() {
                if let Ok((line, body)) = t.asked.recv_timeout(Duration::from_millis(20)) {
                    let of_body = |k: &str| body.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
                    assert!(line.starts_with("POST /api/accounts/oauth/token") && of_body("grant_type") == "authorization_code" && of_body("redirect_uri") == of("redirect_uri"));
                    assert_eq!(base64_url(&sha256(of_body("code_verifier").as_bytes())), of("code_challenge"));
                    t.answers.send((200, passes(1, &token(&t.at, &of_body("client_id"), &of("nonce"), who), scope))).unwrap();
                }
            }
            done.join().unwrap()
        })
    }
    #[test]
    fn signed_in_used_changed_and_signed_out() {
        let t = there();
        let p = Plan { auth: t.at.clone(), file: std::env::temp_dir().join(format!("wf-chatgpt-{}", std::process::id())), open: |u| { OPENED.lock().unwrap().push(u.into()); true } };
        let _ = std::fs::remove_file(&p.file);
        let stop = Stop::new();
        assert!(!p.is_signed_in() && matches!(p.pass(NEEDED, &stop), Err((Why::SignedOut, _))));
        let new = |state: &str, client: &str| { assert_eq!(client, NEWCOMER); format!("code=c%2F1&state={state}&client_id=oaiapp_1") };
        assert!(sign_in(&p, &t, WANTED, "me", |s, _| format!("error=access_denied&state={s}")).unwrap_err().contains("not allowed"));
        assert!(sign_in(&p, &t, "openid email", "me", new).unwrap_err().contains("not allowed to use your ChatGPT plan"));
        sign_in(&p, &t, WANTED, "me", new).unwrap();
        assert!(p.is_signed_in());
        assert!(!String::from_utf8_lossy(&std::fs::read(&p.file).unwrap()).contains("refresh-1"));
        assert_eq!(p.pass(NEEDED, &stop).unwrap(), "access-1");
        // It is refused, and changed for a new one: the newer second pass is what counts from then on.
        p.is_no_good();
        t.answers.send((200, passes(2, "", WANTED))).unwrap();
        assert_eq!(p.pass(NEEDED, &stop).unwrap(), "access-2");
        assert!(t.asked.recv().unwrap().1.contains(&("refresh_token".into(), "refresh-1".into())));
        // Long before it is over, when there is time for it.
        t.answers.send((503, "{}".into())).unwrap();
        assert_eq!(p.pass(2.0 * 3_600_000.0, &stop), Err((Why::Busy, "ChatGPT has too much to do just now.".into())));
        assert_eq!(p.pass(NEEDED, &stop).unwrap(), "access-2");
        // Another person, who must not get into the record of the first.
        assert!(sign_in(&p, &t, WANTED, "somebody else", |s, client| { assert_eq!(client, "oaiapp_1"); format!("code=c&state={s}") }).unwrap_err().contains("another account"));
        assert!(!p.is_signed_in());
        sign_in(&p, &t, WANTED, "somebody else", new).unwrap();
        while t.asked.try_recv().is_ok() {}
        t.answers.send((200, obj! { "revocation_endpoint": format!("{}/revoke", t.at) }.to_string())).unwrap();
        t.answers.send((200, String::new())).unwrap();
        p.sign_out(&stop).unwrap();
        assert!(t.asked.recv().unwrap().0.contains(".well-known"));
        assert!(t.asked.recv().unwrap().1.contains(&("token".into(), "refresh-1".into())));
        assert!(!p.is_signed_in());
        // Thrown out on their side.
        sign_in(&p, &t, WANTED, "somebody else", |s, client| { assert_eq!(client, "oaiapp_1"); format!("code=c&state={s}") }).unwrap();
        t.answers.send((400, r#"{"error":"invalid_grant"}"#.into())).unwrap();
        assert!(matches!(p.pass(f64::MAX, &stop), Err((Why::SignedOut, _))) && !p.is_signed_in());
        // Nobody comes back.
        let s = stop.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(100)); s.set(); });
        let from = Instant::now();
        assert!(p.sign_in(&stop).is_err() && from.elapsed() < Duration::from_millis(400));
        let _ = std::fs::remove_file(&p.file);
    }
}
