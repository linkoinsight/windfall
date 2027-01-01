//! A page by hand: `cargo run --example try -- <page or address> [command …]`. Without a window, with a profile of its own.
//! look | told | text | read | find <x> | click <x> | set <x> <value> | enter <x> <value> | key <k> | scroll <n> | back | go <a> | wait <x> | picture <file>
#[path = "../tests/site/mod.rs"]
mod site;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_web::{Click, Look, Web};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (s, stop) = (site::Site::start(), Stop::new());
    let at = |a: &str| if a.contains("://") || !a.contains(".html") && !a.starts_with('=') { a.to_string() } else { s.at(a.trim_start_matches('=')) };
    let t0 = Instant::now();
    let took = |what: &str, t: Instant| println!("== {what}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    let web = Web::new(&std::env::var_os("WINDFALL_WEB_PROFILE").map_or_else(|| site::scratch("try"), Into::into));
    web.set_downloads(&site::scratch("downloads"));
    let mut args = args.into_iter();
    let Some(address) = args.next() else { println!("say which page"); return };
    let page = match web.open(&at(&address), &stop) { Ok(p) => p, Err(e) => { println!("open: {e}"); return; } };
    took("open", t0);
    while let Some(c) = args.next() {
        let t = Instant::now();
        let mut next = || args.next().unwrap_or_default();
        let r: Result<String, String> = (|| Ok(match c.as_str() {
            "look" => { let l = page.look(&stop)?; took("look alone", t); l.told(20_000) }
            "told" => { let l = page.look(&stop)?; format!("{l:#?}") }
            "text" => page.text(20_000, &stop)?,
            "read" => format!("{:?}", wf_web::read(&page.address(), 20_000, &Default::default(), &stop)?),
            "find" => format!("{:#?}", page.find(&next(), &Look::default(), &stop)?),
            "click" => { let i = page.find(&next(), &Look::default(), &stop)?; took("find", t); let d = page.click(&i, &Click::default(), &stop)?; format!("{:?} {d}", d.seen) }
            "set" => { let i = page.find(&next(), &Look::default(), &stop)?; took("find", t); let d = page.set(&i, &next(), false, &stop)?; format!("{:?} {d}", d.seen) }
            "enter" => { let i = page.find(&next(), &Look::default(), &stop)?; let d = page.set(&i, &next(), true, &stop)?; format!("{:?} {d}", d.seen) }
            "key" => { let d = page.key(&next(), &stop)?; format!("{:?} {d}", d.seen) }
            "scroll" => { let d = page.scroll(None, next().parse().unwrap_or(1.0), &stop)?; format!("{:?} {d}", d.seen) }
            "back" => { page.back(&stop)?; page.address() }
            "go" => { page.go(&at(&next()), &stop)?; page.address() }
            "wait" => page.wait_for(&next(), false, Duration::from_secs(5), &stop)?.to_string(),
            "picture" => { let b = page.picture(true, &stop)?; std::fs::write(next(), &b).map_err(|e| e.to_string())?; format!("{} bytes", b.len()) }
            c => format!("what is {c}?"),
        }))();
        took(&c, t);
        println!("{}", r.unwrap_or_else(|e| format!("ERROR: {e}")));
    }
    let t = Instant::now();
    web.end();
    took("end", t);
}
