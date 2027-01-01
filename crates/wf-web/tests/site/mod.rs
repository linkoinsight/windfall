//! A tiny site on this computer for the tests and the measuring: the pages beside, and answers that are slow, endless, or files.
//! `a.localhost`, `b.localhost` and so on are different sites to a browser, and all of them are this one.
#![allow(dead_code)]
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

/// Carried along, so that the tests can be run on another computer.
macro_rules! pages { ($($name:literal)*) => { [$(($name, include_bytes!(concat!("../pages/", $name, ".html")))),*] } }
static PAGES: [(&str, &[u8]); 24] = pages!["article" "bank" "basic" "boxes" "cards" "old" "old-top" "dnd" "endless" "fields" "files" "frames" "huge" "inner" "late" "layers" "nest" "odd" "results" "secret" "shadow" "spa" "tabs" "virtual"];
/// An ordinary page of so many things to buy, with menus above and beside and links below.
fn shop(n: usize) -> String {
    let links = |n: usize, of: &str| (0..n).map(|i| format!("<li><a href=/{of}{i}>{of} {i}</a></li>")).collect::<String>();
    let cards = (0..n).map(|i| format!("<article class=c><a href=/thing{i}><img alt='Thing {i}' width=80 height=80><h3>Thing number {i} of good wool</h3></a><p><span>{i}</span><span>,90 kr</span> <s>{} kr</s></p><div><button aria-label='Put thing {i} in the basket'><svg width=9 height=9></svg><span>Buy</span></button><label><input type=checkbox> Compare</label></div></article>", i + 9)).collect::<String>();
    format!("<!doctype html><title>Shop of {n}</title><style>.c{{display:inline-block;width:200px}}li{{display:inline;margin:4px}}</style><header><nav><ul>{}</ul></nav><form><input type=search placeholder='Search'><button>Search</button></form></header><aside><ul>{}</ul></aside><main><h1>All things</h1>{cards}</main><footer><ul>{}</ul></footer>", links(20, "part"), links(40, "kind"), links(60, "about"))
}

/// Whether somebody sits in front of the door who can sign in.
pub static SOMEBODY: AtomicBool = AtomicBool::new(false);

pub struct Site { pub port: u16 }
impl Site {
    pub fn start() -> Site {
        let l = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = l.local_addr().expect("an address").port();
        std::thread::spawn(move || for c in l.incoming().flatten() { std::thread::spawn(move || { let _ = answer(c); }); });
        Site { port }
    }
    /// Windows itself knows only this name of it.
    pub fn plain(&self, page: &str) -> String { format!("http://localhost:{}/{page}", self.port) }
    /// Another site each time: a browser has only so many connections to one, and some of these pages never let go of theirs.
    pub fn at(&self, page: &str) -> String { static N: AtomicU32 = AtomicU32::new(0); format!("http://s{}.localhost:{}/{page}", N.fetch_add(1, Ordering::Relaxed), self.port) }
}
/// Where profiles and files of the tests go: never the person's own.
pub fn scratch(name: &str) -> PathBuf {
    let p = std::env::var_os("WINDFALL_WEB_SCRATCH").map_or_else(std::env::temp_dir, PathBuf::from).join("wf-web-tests").join(name);
    std::fs::create_dir_all(&p).expect("a folder");
    p
}

fn answer(mut c: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(c.try_clone()?);
    loop {
        let mut first = String::new();
        if lines.read_line(&mut first)? == 0 { return Ok(()); }
        let (mut long, mut is_in) = (0, false);
        loop { let mut l = String::new(); if lines.read_line(&mut l)? == 0 || l.trim().is_empty() { break; } is_in |= l.to_lowercase().starts_with("cookie:") && l.contains("in=1"); if let Some(n) = l.to_lowercase().strip_prefix("content-length:") { long = n.trim().parse().unwrap_or(0); } }
        if long > 0 { std::io::copy(&mut std::io::Read::take(&mut lines, long), &mut std::io::sink())?; }
        let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
        let (path, query) = path.split_once('?').unwrap_or((&path, ""));
        let of = |k: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(n, _)| *n == k)).map(|(_, v)| v.replace("%22", "\"").replace("%20", " "));
        let ms = of("ms").and_then(|m| m.parse().ok()).unwrap_or(0);
        let mut say = |status: &str, kind: &str, more: &str, body: &[u8]| -> std::io::Result<()> { write!(c, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{more}\r\n", body.len())?; c.write_all(body) };
        match path {
            "/slow" => { std::thread::sleep(Duration::from_millis(ms)); say("200 OK", "text/plain", "", of("say").unwrap_or("an answer".into()).as_bytes())?; }
            "/hang" => { std::thread::sleep(Duration::from_secs(60)); return Ok(()); }
            "/events" => { write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n")?; for n in 0..3000 { write!(c, "data: {n}\n\n")?; std::thread::sleep(Duration::from_millis(100)); } return Ok(()); }
            "/download" => { std::thread::sleep(Duration::from_millis(ms)); say("200 OK", "application/octet-stream", &format!("Content-Disposition: attachment; filename=\"{}\"\r\n", of("name").unwrap_or_default()), &b"a;b\n1;2\n".repeat(1000))?; }
            "/status" => say(&format!("{} So", of("n").unwrap_or("404".into())), "text/html", "", b"<title>Not here</title><h1>There is no such page</h1>")?,
            "/redirect" => say("302 Found", "text/plain", &format!("Location: {}\r\n", of("to").unwrap_or_default()), b"")?,
            "/latin" => say("200 OK", "text/html; charset=iso-8859-1", "", b"<title>K\xf6p</title><p>Sm\xf6rg\xe5sbord f\xf6r alla i hela v\xe4rlden</p>")?,
            "/pdf" => { std::thread::sleep(Duration::from_millis(ms)); say("200 OK", "application/pdf", "", b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF")? }
            "/secret-door" => say("401 No", "text/html", "WWW-Authenticate: Basic realm=\"x\"\r\n", b"<title>No</title><p>Not without a name</p>")?,
            // One that has to be signed in to. It does so by itself when somebody is there.
            "/somebody" => say("200 OK", "text/plain", "", SOMEBODY.load(Ordering::Relaxed).to_string().as_bytes())?,
            "/door" => say("200 OK", "text/html", "", if is_in { b"<title>Inside</title><h1>Welcome back</h1><button>Order</button>".as_slice() } else { b"<title>A door of wf-web</title><form><label>Name <input autocomplete=username></label><label>Password <input type=password></label><button>Sign in</button></form><script>setInterval(async () => { if (await (await fetch('/somebody')).text() == 'true') { document.cookie = 'in=1;max-age=9999;path=/'; location.reload(); } }, 500)</script>".as_slice() })?,
            "/shell" => say("200 OK", "text/html", "", b"<title>App</title><div id=root></div><noscript>You need to enable JavaScript to run this app.</noscript><script src=/app.js></script>")?,
            "/shop" => say("200 OK", "text/html; charset=utf-8", "", shop(of("n").and_then(|n| n.parse().ok()).unwrap_or(50)).as_bytes())?,
            p => match PAGES.iter().find(|(n, _)| Some(*n) == p.trim_start_matches('/').strip_suffix(".html")) {
                Some((_, b)) => { std::thread::sleep(Duration::from_millis(ms)); say("200 OK", "text/html; charset=utf-8", "", b)?; }
                None => say("404 Not Found", "text/html", "", b"<title>404</title><p>nothing here</p>")?,
            },
        }
    }
}
