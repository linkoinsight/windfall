//! How long everything takes: `cargo run --release --example measure [-- rounds]`. Without a window, with a profile and pages of its own.
//! `-- start` measures only how it starts. `-- hold` opens one page and stays for a minute and a half, to see what the browser costs meanwhile.
#[path = "../tests/site/mod.rs"]
mod site;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_web::{Click, Look, Web};

type Any = Result<(), String>;
fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }
fn say(what: &str, mut all: Vec<f64>) { all.sort_by(f64::total_cmp); if let (Some(a), Some(m), Some(z)) = (all.first(), all.get(all.len() / 2), all.last()) { println!("{what:<52} {m:>8.1} ms   ({a:.1} to {z:.1}, {} times)", all.len()); } }

fn main() { if let Err(e) = run() { println!("ERROR: {e}"); } }
fn run() -> Any {
    let arg = std::env::args().nth(1).unwrap_or_default();
    let rounds: usize = arg.parse().unwrap_or(5);
    let (s, stop, look) = (site::Site::start(), Stop::new(), Look::default());
    let web = Web::new(&std::env::var_os("WINDFALL_WEB_PROFILE").map_or_else(|| site::scratch("measure"), Into::into));
    web.set_downloads(&site::scratch("downloads"));

    let (mut starts, mut ready) = (Vec::new(), Vec::new());
    for _ in 0..match arg.as_str() { "hold" => 1, "start" => 8, _ => rounds.min(3) } {
        web.end();
        let t = Instant::now();
        web.get_ready();
        while !web.is_running() && t.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(1)); }
        ready.push(ms(t));
        web.open(&s.at("basic.html"), &stop)?;
        starts.push(ms(t));
    }
    say("the browser started", ready);
    say("the browser started and a page open", starts);
    if arg == "start" { web.end(); return Ok(()); }
    if arg == "hold" { println!("holding"); std::thread::sleep(Duration::from_secs(90)); web.end(); return Ok(()); }

    let mut kept = None;
    for page in ["basic.html", "article.html", "results.html", "spa.html", "frames.html", "shop?n=100", "shop?n=1000", "huge.html"] {
        let (mut opens, mut first, mut again, mut letters) = (Vec::new(), Vec::new(), Vec::new(), 0);
        for _ in 0..rounds {
            let t = Instant::now();
            let p = web.open(&s.at(page), &stop)?;
            opens.push(ms(t));
            let t = Instant::now();
            letters = p.look(&stop)?.told(6000).len();
            first.push(ms(t));
            let t = Instant::now();
            p.look(&stop)?;
            again.push(ms(t));
            p.close();
        }
        say(&format!("{page}: open, the browser being there"), opens);
        say(&format!("{page}: look() ({letters} letters told)"), first);
        say(&format!("{page}: look() again, nothing changed"), again);
    }

    let p = web.open(&s.at("basic.html"), &stop)?;
    let (mut finds, mut presses, mut sets) = (Vec::new(), Vec::new(), Vec::new());
    for n in 0..rounds * 2 {
        let t = Instant::now();
        let i = p.find("More", &look, &stop)?;
        finds.push(ms(t));
        let t = Instant::now();
        p.click(&i, &Click::default(), &stop)?;
        presses.push(ms(t));
        let i = p.find("Your name", &look, &stop)?;
        let t = Instant::now();
        p.set(&i, &format!("Somebody {n}"), false, &stop)?;
        sets.push(ms(t));
    }
    say("find() by name", finds);
    say("click() that opens something, until it rests", presses);
    say("set() of a text, until it rests", sets);
    kept.replace(p);

    for page in ["article.html", "results.html", "shop?n=100"] {
        let (mut texts, mut opens, mut reads) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..rounds {
            let t = Instant::now();
            let p = web.open(&s.at(page), &stop)?;
            p.text(20_000, &stop)?;
            opens.push(ms(t));
            let t = Instant::now();
            p.text(20_000, &stop)?;
            texts.push(ms(t));
            p.close();
            let t = Instant::now();
            wf_web::read(&s.plain(page), 20_000, &Default::default(), &stop)?;
            reads.push(ms(t));
        }
        say(&format!("{page}: text() alone"), texts);
        say(&format!("{page}: open() and text(), the browser being there"), opens);
        say(&format!("{page}: read() without the browser"), reads);
    }

    let t = Instant::now();
    let four: Vec<_> = (0..4).map(|n| { let (web, at) = (web.clone(), s.at(&format!("late.html?n={n}"))); std::thread::spawn(move || web.open(&at, &Stop::new()).map(|p| p.close())) }).collect();
    for f in four { f.join().map_err(|_| "a page")??; }
    say("four pages at once, each with something late", vec![ms(t)]);
    let t = Instant::now();
    web.end();
    say("end()", vec![ms(t)]);
    Ok(())
}
