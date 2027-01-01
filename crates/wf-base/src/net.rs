//! HTTP by Windows' own hands: its proxy settings, its certificates, HTTP/2. Used for packs, new versions and what a script fetches.
use crate::stop::Stop;
use crate::text::wide;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, PWSTR};

#[derive(Debug, Clone)]
pub struct Trouble { /** The number the other side answered with, or 0 when it was never reached. */ pub status: u32, pub why: String }
impl std::fmt::Display for Trouble { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.why) } }

#[derive(Clone)]
pub struct Request<'a> { pub method: &'a str, pub url: &'a str, pub headers: Vec<(String, String)>, pub body: &'a [u8], /** Milliseconds without a sign of life. */ pub patience: i32 }
impl<'a> Request<'a> {
    pub fn get(url: &'a str) -> Self { Request { method: "GET", url, headers: Vec::new(), body: &[], patience: 20_000 } }
    pub fn header(mut self, k: &str, v: &str) -> Self { self.headers.push((k.into(), v.into())); self }
}
pub struct Answer { pub status: u32, pub url: String, pub headers: String, pub body: Vec<u8> }
impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> { self.headers.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())) }
    pub fn text(&self) -> String { crate::files::text_of(&self.body) }
}

struct Handle(*mut c_void);
// SAFETY: WinHTTP lets several threads work at the same time, each with handles of its own, and lets them make those from one session
// (learn.microsoft.com/windows/win32/winhttp/concurrency-in-winhttp, read 31 December 2026). The session is the only one that is shared.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle { fn drop(&mut self) { let _ = unsafe { WinHttpCloseHandle(self.0) }; } }

/// How Windfall names itself to a page: a browser's kind of name, for many a place answers nothing else, and where to find out who it is.
pub const NAME: &str = concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Windfall/", env!("CARGO_PKG_VERSION"), " (+https://github.com/linkoinsight/windfall)");

/// One for the whole program, so that a second request to the same place does not shake hands again.
fn session() -> Result<&'static Handle, Trouble> {
    static S: OnceLock<Option<Handle>> = OnceLock::new();
    S.get_or_init(|| {
        // SAFETY, of this and of the two settings: the name ends with a zero, and each number goes with its length.
        let h = unsafe { WinHttpOpen(windows::core::w!("Windfall/0.18"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
        if h.is_null() { return None; }
        let set = |o: u32, v: u32| { let _ = unsafe { WinHttpSetOption(Some(h), o, Some(&v.to_le_bytes())) }; };
        set(WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2);
        set(WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE);
        Some(Handle(h))
    }).as_ref().ok_or_else(|| Trouble { status: 0, why: "Windows gave no way to the internet".into() })
}

fn trouble(what: &str) -> Trouble {
    let e = windows::core::Error::from_thread();
    let why = match e.code().0 as u32 & 0xFFFF { 12002 => "it took too long to answer".into(), 12007 => "the address was not found: is the internet there?".into(), 12029 => "no connection could be made".into(), 12030 => "the connection was broken".into(), 12175 => "its certificate is not to be trusted".into(), _ => format!("{what} failed ({})", e.message()) };
    Trouble { status: 0, why }
}

fn send_here(r: &Request, each: &mut dyn FnMut(u32, &[u8], Option<u64>) -> bool) -> Result<Answer, Trouble> {
    let bad = || Trouble { status: 0, why: format!("{} is no address", crate::text::cut(r.url, 80)) };
    let url = wide(r.url);
    let mut parts = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, dwExtraInfoLength: u32::MAX, dwSchemeLength: u32::MAX, ..Default::default() };
    // SAFETY, of this and of `piece`: it writes no text and only says where in `url` the parts begin and how long they are. `url` lives to the end of this function.
    unsafe { WinHttpCrackUrl(&url[..url.len() - 1], 0, &mut parts) }.map_err(|_| bad())?;
    let piece = |p: PWSTR, n: u32| if p.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p.0, n as usize) }) };
    let host = wide(&piece(parts.lpszHostName, parts.dwHostNameLength));
    // Letters outside of ASCII and spaces are written as the net wants them.
    let path: String = (piece(parts.lpszUrlPath, parts.dwUrlPathLength) + piece(parts.lpszExtraInfo, parts.dwExtraInfoLength).split('#').next().unwrap_or("")).chars().map(|c| if c.is_ascii() && c != ' ' { c.to_string() } else { let mut b = [0; 4]; c.encode_utf8(&mut b).bytes().map(|b| format!("%{b:02X}")).collect() }).collect();
    let secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
    // SAFETY: the session is not asynchronous, so Windows neither reads nor writes anything of ours after a call has come back. The texts end with a zero or go with their lengths, the
    // rooms are told with their sizes, and each handle is closed once, by its `Handle`.
    unsafe {
        let c = WinHttpConnect(session()?.0, PCWSTR(host.as_ptr()), parts.nPort, 0);
        if c.is_null() { return Err(trouble("connecting")); }
        let c = Handle(c);
        let (method, path) = (wide(r.method), wide(if path.is_empty() { "/" } else { &path }));
        let q = WinHttpOpenRequest(c.0, PCWSTR(method.as_ptr()), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        if q.is_null() { return Err(trouble("asking")); }
        let q = Handle(q);
        let _ = WinHttpSetTimeouts(q.0, 10_000, 10_000, r.patience, r.patience);
        WinHttpSetOption(Some(q.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes())).map_err(|_| trouble("asking"))?;
        let heads: String = r.headers.iter().map(|(k, v)| format!("{}: {}\r\n", k.replace(['\r', '\n'], ""), v.replace(['\r', '\n'], " "))).collect();
        let heads: Vec<u16> = heads.encode_utf16().collect();
        if !heads.is_empty() { WinHttpAddRequestHeaders(q.0, &heads, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE).map_err(|_| trouble("asking"))?; }
        let body = if r.body.is_empty() { None } else { Some(r.body.as_ptr() as *const c_void) };
        WinHttpSendRequest(q.0, None, body, r.body.len() as u32, r.body.len() as u32, 0).map_err(|_| trouble("sending"))?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(|_| trouble("the answer"))?;
        let (mut status, mut n) = (0u32, 4u32);
        let _ = WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut c_void), &mut n, std::ptr::null_mut());
        let mut n = 0u32;
        let _ = WinHttpQueryHeaders(q.0, WINHTTP_QUERY_RAW_HEADERS_CRLF, PCWSTR::null(), None, &mut n, std::ptr::null_mut());
        let mut b = vec![0u16; n as usize / 2 + 1];
        let _ = WinHttpQueryHeaders(q.0, WINHTTP_QUERY_RAW_HEADERS_CRLF, PCWSTR::null(), Some(b.as_mut_ptr() as *mut c_void), &mut n, std::ptr::null_mut());
        let mut at = vec![0u8; 8192];
        let mut n = at.len() as u32;
        let landed = if WinHttpQueryOption(q.0, WINHTTP_OPTION_URL, Some(at.as_mut_ptr() as *mut c_void), &mut n).is_ok() { crate::text::from_wide(&at[..n as usize].as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()) } else { r.url.into() };
        let answer = Answer { status, url: landed, headers: crate::text::from_wide(&b), body: Vec::new() };
        let whole = answer.header("content-length").and_then(|v| v.parse().ok()).filter(|_| answer.header("content-encoding").is_none());
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            // Asked for more than has come, it would wait until there is that much: pieces that come one at a time would be told together.
            let (mut there, mut got) = (0u32, 0u32);
            WinHttpQueryDataAvailable(q.0, &mut there).map_err(|_| trouble("reading"))?;
            if there == 0 { return Ok(answer); }
            WinHttpReadData(q.0, buffer.as_mut_ptr() as *mut c_void, there.min(buffer.len() as u32), &mut got).map_err(|_| trouble("reading"))?;
            if got == 0 { return Ok(answer); }
            if !each(status, &buffer[..got as usize], whole) { return Err(Trouble { status, why: "it was stopped".into() }); }
        }
    }
}

enum Came { Piece(u32, Vec<u8>, Option<u64>), End(Result<Answer, Trouble>) }

/// Sends, and gives every piece of the answer as it comes, with the number it answered with and how much there is in all, when that is
/// known. False from `each` ends it. WinHTTP must not be broken off from outside while it works, so it works on a thread of its own that
/// is left behind when we are stopped, and ends by itself when its patience is over.
pub fn send(r: &Request, stop: &Stop, each: &mut dyn FnMut(u32, &[u8], Option<u64>) -> bool) -> Result<Answer, Trouble> {
    let (mut url, mut method, mut headers, mut body) = (r.url.to_string(), r.method.to_string(), r.headers.clone(), r.body.to_vec());
    for _ in 0..8 {
        let mut late: Vec<u8> = Vec::new();
        let now = Request { method: &method, url: &url, headers: headers.clone(), body: &body, patience: r.patience };
        // What an answer says that only sends on is nobody's business.
        let a = send_once(&now, stop, &mut |status, b, all| if (300..400).contains(&status) { late.extend_from_slice(&b[..b.len().min(4096)]); late.len() < 1 << 20 } else { each(status, b, all) })?;
        let Some(next) = onwards(&a, &url)? else { return Ok(a) };
        if a.status != 307 && a.status != 308 && method != "HEAD" { method = "GET".into(); body.clear(); }
        if host_of(&next) != host_of(&url) { headers.retain(|(k, _)| !["authorization", "cookie", "proxy-authorization"].contains(&k.to_lowercase().as_str())); }
        url = next;
    }
    Err(Trouble { status: 0, why: "it sends on and on".into() })
}
fn host_of(url: &str) -> String { url.split_once("://").map_or(url, |u| u.1).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase() }
/// This computer, or something in the house or the office.
pub fn is_near(url: &str) -> bool {
    let h = host_of(url);
    let name = if h.starts_with('[') { h.split(']').next().unwrap_or("").trim_start_matches('[').to_string() } else { h.split(':').next().unwrap_or("").to_string() };
    if name.contains(':') { return name == "::1" || name == "::" || ["fc", "fd", "fe8", "fe9", "fea", "feb", "::ffff:"].iter().any(|p| name.starts_with(p)); }
    if let Ok(a) = name.parse::<std::net::Ipv4Addr>() { return a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified(); }
    // A bare number or 0x7f.1 is an address in disguise.
    !name.contains('.') || name.split('.').all(|p| !p.is_empty() && (p.chars().all(|c| c.is_ascii_digit()) || p.starts_with("0x"))) || [".local", ".localhost", ".internal", ".lan", ".home", ".corp", ".intranet", ".home.arpa"].iter().any(|e| name.trim_end_matches('.').ends_with(e))
}
/// Where an answer sends on to. Nothing out on the net sends anybody into this computer or its own network, or from a sealed line to an open one.
pub fn onwards(a: &Answer, from: &str) -> Result<Option<String>, Trouble> {
    if !(300..400).contains(&a.status) || a.status == 304 { return Ok(None); }
    let Some(next) = a.header("location").and_then(|l| joined(from, l)) else { return Ok(None) };
    let low = next.to_lowercase();
    let is_open = low.starts_with("http://");
    if !low.starts_with("https://") && !(is_open && from.to_lowercase().starts_with("http://")) || is_near(&next) && !is_near(from) { return Err(Trouble { status: a.status, why: format!("it sends on to {}, which is not followed", crate::text::cut(&next, 100)) }); }
    Ok(Some(next))
}
/// The same, but an answer that sends on to somewhere else is given as it is: whoever asks judges where that leads.
pub fn send_once(r: &Request, stop: &Stop, each: &mut dyn FnMut(u32, &[u8], Option<u64>) -> bool) -> Result<Answer, Trouble> {
    let stopped = |status| Err(Trouble { status, why: "it was stopped".into() });
    let (method, url, headers, body, patience) = (r.method.to_string(), r.url.to_string(), r.headers.clone(), r.body.to_vec(), r.patience);
    // Four pieces ahead at most, so that a slow reader does not fill the memory.
    let (tell, came) = std::sync::mpsc::sync_channel(4);
    let made = std::thread::Builder::new().name("net".into()).stack_size(256 << 10).spawn(move || {
        let r = Request { method: &method, url: &url, headers, body: &body, patience };
        let end = send_here(&r, &mut |status, b, all| tell.send(Came::Piece(status, b.to_vec(), all)).is_ok());
        let _ = tell.send(Came::End(end));
    });
    if made.is_err() { return Err(Trouble { status: 0, why: "Windows gave no thread for it".into() }); }
    loop {
        match came.recv_timeout(std::time::Duration::from_millis(10)) {
            Ok(Came::Piece(status, b, all)) => if stop.is_set() || !each(status, &b, all) { return stopped(status); },
            Ok(Came::End(end)) => return end,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => if stop.is_set() { return stopped(0); },
            Err(_) => return Err(Trouble { status: 0, why: "it broke off".into() }),
        }
    }
}

/// Where "../a?b" leads from an address.
pub fn joined(from: &str, to: &str) -> Option<String> {
    let to = to.trim();
    if to.is_empty() { return None; }
    if to.split(['/', '?', '#']).next().is_some_and(|s| s.contains(':')) { return Some(to.into()); }
    let (scheme, rest) = from.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if let Some(r) = to.strip_prefix("//") { return Some(format!("{scheme}://{r}")); }
    let path = rest[host.len()..].split(['?', '#']).next().unwrap_or("");
    let whole = if to.starts_with('/') { to.to_string() } else if to.starts_with('?') { format!("{path}{to}") } else { format!("{}/{to}", path.rsplit_once('/').map_or("", |x| x.0)) };
    let (p, q) = match whole.find(['?', '#']) { Some(i) => whole.split_at(i), None => (&*whole, "") };
    let mut out: Vec<&str> = Vec::new();
    for s in p.split('/').skip(1) { match s { "." => {} ".." => { out.pop(); } s => out.push(s) } }
    if p.ends_with("/..") || p.ends_with("/.") { out.push(""); }
    Some(format!("{scheme}://{host}/{}{q}", out.join("/")))
}

/// The whole answer, at most so many bytes. An answer of 400 and up is trouble.
pub fn fetch(r: &Request, most: usize, stop: &Stop) -> Result<Answer, Trouble> {
    let mut body = Vec::new();
    let mut a = send(r, stop, &mut |_, b, _| { body.extend_from_slice(b); body.len() <= most })?;
    if a.status >= 400 { return Err(Trouble { status: a.status, why: format!("it answered {}", a.status) }); }
    a.body = body;
    Ok(a)
}

/// Whether every megabyte counts on the connection that is in use: Windows calls it metered, it is abroad, or what was paid for is used up. What is not
/// known costs nothing. Asked right before something large is fetched that nobody has asked for yet.
pub fn costs() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    may_ask();
    let ask = || -> windows::core::Result<bool> {
        let c = NetworkInformation::GetInternetConnectionProfile()?.GetConnectionCost()?;
        Ok(matches!(c.NetworkCostType()?, NetworkCostType::Fixed | NetworkCostType::Variable) || c.Roaming()? || c.OverDataLimit()?)
    };
    ask().unwrap_or(false)
}
/// Whether Windows itself knows of no way out to the internet. It may be wrong, so it is only asked for the reason when something has not come already.
pub fn is_cut_off() -> bool {
    use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
    may_ask();
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(p) => p.GetNetworkConnectivityLevel().is_ok_and(|l| l == NetworkConnectivityLevel::None || l == NetworkConnectivityLevel::LocalAccess),
        // No connection at all is told as nothing, and not as a fault.
        Err(e) => e.code().is_ok(),
    }
}
/// Windows answers no thread that has not said what kind it is, and the first page asks before anybody else has.
fn may_ask() {
    static MTA: std::sync::Once = std::sync::Once::new();
    // SAFETY: takes nothing and points nowhere; it is never given back, so it holds as long as the program.
    MTA.call_once(|| { let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }; });
}

/// Fetches a file to its place, going on where an earlier try ended, and believes it only when its sum is right.
/// `each` is told how much there is of how much, and ends it with false.
pub fn download(url: &str, to: &std::path::Path, sum: Option<&str>, stop: &Stop, each: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), Trouble> {
    use std::io::{Read, Write};
    let io = |e: std::io::Error| Trouble { status: 0, why: format!("the file could not be written: {e}") };
    if let Some(p) = to.parent() { std::fs::create_dir_all(p).map_err(io)?; }
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let mut have = std::fs::metadata(&part).map_or(0, |m| m.len());
    for again in [true, false] {
        let mut r = Request::get(url);
        if have > 0 { r = r.header("Range", &format!("bytes={have}-")); }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&part).map_err(io)?;
        let (from, mut body, mut whole, mut failed, mut anew) = (have, 0u64, None, None, false);
        let a = send(&r, stop, &mut |status, b, all| {
            // It sends all of it from the beginning, or a page that says why not: neither belongs after what is there.
            if status != 200 && status != 206 || (from > 0 && status != 206) { anew = true; return false; }
            if let Err(e) = f.write_all(b) { failed = Some(e); return false; }
            body += b.len() as u64;
            whole = all;
            each(from + body, all.map(|n| n + from))
        });
        if let Some(e) = failed { return Err(io(e)); }
        drop(f);
        let status = match a { Ok(a) => a.status, Err(t) if anew => t.status, Err(t) => return Err(t) };
        if status >= 400 || (from > 0 && status != 206) {
            // It would not go on from there, so what is there is of no use.
            std::fs::remove_file(&part).map_err(io)?;
            have = 0;
            if from > 0 && again { continue; }
            return Err(Trouble { status, why: format!("it answered {status}") });
        }
        // A line that is closed half way looks like the end to WinHTTP. What there is stays, for the next try.
        if whole.is_some_and(|n| body < n) { return Err(Trouble { status, why: "it broke off".into() }); }
        if let Some(sum) = sum {
            let mut h = crate::hash::Sha256::default();
            let mut f = std::fs::File::open(&part).map_err(io)?;
            let mut b = vec![0u8; 1 << 20];
            loop { let n = f.read(&mut b).map_err(io)?; if n == 0 { break; } h.add(&b[..n]); }
            drop(f);
            if !crate::hash::hex(&h.end()).eq_ignore_ascii_case(sum) { std::fs::remove_file(&part).map_err(io)?; have = 0; if from > 0 && again { continue; } return Err(Trouble { status: 0, why: "what came is not what it should be".into() }); }
        }
        return std::fs::rename(&part, to).map_err(io);
    }
    Err(Trouble { status: 0, why: "it could not be fetched".into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    /// A small server that answers each request with the next of what it was given.
    fn server(answers: Vec<Box<dyn Fn(&str) -> Vec<u8> + Send>>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || for a in answers { let (mut s, _) = l.accept().unwrap(); let mut b = [0u8; 8192]; let mut q = String::new(); while !q.contains("\r\n\r\n") { let n = s.read(&mut b).unwrap(); if n == 0 { break; } q += &String::from_utf8_lossy(&b[..n]); } let _ = s.write_all(&a(&q)); });
        at
    }
    fn ok(body: &str) -> Vec<u8> { format!("HTTP/1.1 200 OK\r\nX-Kind: small\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes() }

    #[test]
    fn asks_and_is_answered() {
        let at = server(vec![Box::new(|q| { assert!(q.starts_with("GET /a%20b/%C3%A5?x=1 HTTP") && q.contains("X-Mine: 5"), "{q}"); ok("hej") }), Box::new(|_| b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec())]);
        let a = fetch(&Request::get(&format!("{at}/a b/å?x=1#y")).header("X-Mine", "5"), 100, &Stop::new()).unwrap();
        assert_eq!((a.status, a.text().as_str(), a.header("x-kind")), (200, "hej", Some("small")));
        assert_eq!(fetch(&Request::get(&at), 100, &Stop::new()).err().unwrap().status, 404);
        assert!(fetch(&Request::get("not an address"), 100, &Stop::new()).is_err());
        // One that never answers does not hold us once we are stopped.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (stop, at) = (Stop::new(), format!("http://{}", l.local_addr().unwrap()));
        let s = stop.clone();
        std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(80)); s.set(); });
        let t = std::time::Instant::now();
        assert!(fetch(&Request::get(&at), 100, &stop).is_err() && t.elapsed().as_millis() < 400, "{:?}", t.elapsed());
    }
    #[test]
    fn every_piece_is_told_as_it_comes() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, (next, wanted)) = (format!("http://{}", l.local_addr().unwrap()), std::sync::mpsc::channel::<()>());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _ = s.read(&mut [0u8; 8192]);
            s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
            for t in ["one", "two"] { s.write_all(format!("3\r\n{t}\r\n").as_bytes()).unwrap(); wanted.recv_timeout(std::time::Duration::from_secs(5)).expect("the next was not asked for before there was more"); }
            s.write_all(b"0\r\n\r\n").unwrap();
        });
        let mut all = Vec::new();
        send(&Request::get(&at), &Stop::new(), &mut |_, b, _| { all.push(String::from_utf8_lossy(b).into_owned()); next.send(()).is_ok() }).unwrap();
        assert_eq!(all, ["one", "two"]);
    }
    #[test]
    fn a_file_is_fetched_on_from_where_it_was_and_believed_only_with_the_right_sum() {
        let d = std::env::temp_dir().join(format!("wf-net-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let sum = crate::hash::hex(&crate::hash::sha256(b"0123456789"));
        std::fs::write(d.join("a.part"), b"0123").unwrap();
        let at = server(vec![Box::new(|q| { assert!(q.contains("Range: bytes=4-"), "{q}"); b"HTTP/1.1 206 Partial Content\r\nContent-Length: 6\r\nConnection: close\r\n\r\n456789".to_vec() })]);
        download(&at, &d.join("a"), Some(&sum), &Stop::new(), &mut |_, _| true).unwrap();
        assert_eq!(std::fs::read(d.join("a")).unwrap(), b"0123456789");
        // One that begins anew, and one that sends something else.
        std::fs::write(d.join("b.part"), b"0123").unwrap();
        let at = server(vec![Box::new(|_| ok("0123456789")), Box::new(|_| ok("0123456789"))]);
        download(&at, &d.join("b"), Some(&sum), &Stop::new(), &mut |_, _| true).unwrap();
        let at = server(vec![Box::new(|_| ok("something else"))]);
        assert!(download(&at, &d.join("c"), Some(&sum), &Stop::new(), &mut |_, _| true).is_err() && !d.join("c").exists() && !d.join("c.part").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
