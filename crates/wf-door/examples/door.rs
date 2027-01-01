//! An app that does nothing: it opens the door, writes down who asked what in `asked.txt` in its data folder, and tells the one who asked the same. For trying
//! real clients. It wants a pipe and a folder of its own, WINDFALL_TRIAL and WINDFALL_HOME: without them it does nothing at all, for it would meet the real Windfall. On a
//! computer that is only for trying, `door-real.exe` (the same file by that name) stands in for the real one.
//!
//! `door`                the app; `--quietly` is what `--mcp` starts it with. It ends by itself after ten minutes, with `--stay` never
//!                       `--key` writes a key down, `--own` starts an assistant's `--mcp` of its own with one
//! `door --mcp [name]`   what stands between it and a client
//! `door --ask <script>`  goes to the pipe itself, as any program could
//! `door --time [n]`     how long it takes from starting `--mcp` to its first answer, and what a program that does nothing takes
//! `door --apps`, `door --link <id>`, `door --unlink <id>`, `door --by-hand`
//!
//! A few scripts are something else than words to it: `rest 5` waits so many seconds, or until it is stopped, `picture` gives one, `long 3` gives so many MB, `nothing`
//! drops the question, `last` says that it was all, `wrong` is an error, `quit` ends it.
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::obj;
use wf_door::*;

const ABOUT: &str = "Works this Windows PC: runs a script in a small JavaScript. This is a trial that runs nothing and tells what it was asked.";
/// One red dot, as a PNG.
const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

fn dot() -> Part { Part::Picture(wf_base::text::from_base64(DOT).unwrap_or_default()) }

/// As the app does with an assistant of its own: `--mcp` with the key, inside of the family, asked for one thing.
fn own(door: &Door) {
    use std::io::{BufRead, BufReader};
    use wf_base::child::{Child, How};
    let (Ok(me), key) = (std::env::current_exe(), door.key_for("a talk")) else { return };
    let (args, env) = (["--mcp".to_string()], [(KEY.to_string(), Some(key.clone()))]);
    let Ok(mut c) = Child::start(&How { env: &env, family: true, ..How::new(&me, &args, wf_base::files::home()) }) else { return };
    if let (Some(to), Some(from)) = (&mut c.input, c.output.take()) {
        let _ = to.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"windfall\",\"arguments\":{\"script\":\"from us\"}}}\n");
        let mut l = String::new();
        let _ = BufReader::new(from).read_line(&mut l);
        note(obj! { "answer": Json::parse(l.trim()).unwrap_or_default() });
    }
    door.take_away(&key);
}

fn note(j: Json) {
    println!("{j}");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(wf_base::files::home().join("asked.txt")) { let _ = writeln!(f, "{j}"); }
}

fn asked(c: Call, quit: &mpsc::Sender<()>) {
    let from = obj! { "pid": c.from.pid, "program": c.from.program.as_str(), "signer": c.from.signer.clone(), "name": c.from.name.as_str(), "mark": c.from.mark.clone(), "ours": c.from.ours.clone() };
    let script = match &c.what { Asked::Script(s) => s.clone(), other => format!("{other:?}") };
    let (word, n) = script.trim().split_once(' ').map_or((script.trim(), 0.0), |(w, n)| (w, n.parse::<f64>().unwrap_or(0.0)));
    let began = Instant::now();
    let mut about = obj! { "from": from, "asked": script.chars().take(2000).collect::<String>() };
    let text = |t: String| Ok(vec![Part::Text(t)]);
    let answer = match word {
        "rest" => { note(obj! { "began": script.as_str() }); let whole = c.stop.rest(Duration::from_secs_f64(n.clamp(0.0, 3600.0))); about.set("stopped", !whole); about.set("ms", began.elapsed().as_millis() as u64); if whole { text(format!("rested {n} s")) } else { Err("stopped".into()) } }
        "picture" => Ok(vec![Part::Text("a red dot".into()), dot()]),
        _ if script.contains("picture") => Ok(vec![Part::Text(about.pretty()), dot()]),
        "long" => text("0123456789abcde\n".repeat((n.clamp(0.0, 30.0) * 65536.0) as usize)),
        "nothing" => { note(about); return; }
        "wrong" => Err("line 1: \"wrong\" is not known".into()),
        "quit" => { let _ = quit.send(()); text("gone".into()) }
        _ => text(about.pretty()),
    };
    note(about);
    c.answer.give(answer, word == "last");
}

/// As a client sees it: from before the program is started to the whole answer.
fn time(n: usize) {
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let Ok(me) = std::env::current_exe() else { return };
    let start = |arg: &str| Command::new(&me).arg(arg).creation_flags(0x0800_0000).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let (mut answer, mut tools, mut nothing) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..n {
        let t = Instant::now();
        if let Ok(mut c) = start("--nothing") { let _ = c.wait(); nothing.push(t.elapsed()); }
        let t = Instant::now();
        let Ok(mut c) = start("--mcp") else { return };
        let (Some(mut to), Some(from)) = (c.stdin.take(), c.stdout.take()) else { return };
        let (mut from, mut l) = (BufReader::new(from), String::new());
        let _ = to.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{}}}\n");
        let _ = from.read_line(&mut l);
        answer.push(t.elapsed());
        let _ = to.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n");
        let _ = from.read_line(&mut l);
        tools.push(t.elapsed());
        drop(to);
        let _ = c.wait();
    }
    for (what, mut all) in [("a program that does nothing, until it has ended", nothing), ("--mcp, until initialize is answered", answer), ("--mcp, until tools/list is answered too", tools)] {
        all.sort();
        if let (Some(a), Some(m), Some(z)) = (all.first(), all.get(all.len() / 2), all.last()) { println!("{what}: at best {a:.1?}, in the middle {m:.1?}, at worst {z:.1?}"); }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| args.get(i).map_or("", String::as_str);
    let say = |r: Result<(), String>| match r { Ok(()) => println!("done"), Err(e) => { println!("{e}"); std::process::exit(1); } };
    let is_real = std::env::current_exe().is_ok_and(|p| p.file_stem().is_some_and(|s| s == "door-real"));
    if !is_real && (wf_base::files::trial().is_empty() || std::env::var_os("WINDFALL_HOME").is_none()) { println!("set WINDFALL_TRIAL and WINDFALL_HOME first"); std::process::exit(2); }
    // As the one that `link` writes into other apps' settings, which is told nothing more.
    let is_tool = std::env::current_exe().is_ok_and(|p| p.file_stem().is_some_and(|s| s == "Windfall.Mcp"));
    match word(0) {
        "" if is_tool => { let Ok(me) = std::env::current_exe() else { return }; std::process::exit(mcp_main(&me, "windfall", ABOUT)); }
        "--mcp" => { let Ok(me) = std::env::current_exe() else { return }; std::process::exit(mcp_main(&me, if word(1).is_empty() { "windfall" } else { word(1) }, ABOUT)); }
        "--nothing" => {}
        "--time" => time(word(1).parse().unwrap_or(30)),
        "--apps" => for a in apps() { println!("{:16} {:24} here: {:5} linked: {:5} runs: {}", a.id, a.name, a.is_here, a.is_linked, a.runs); },
        "--link" => say(link(word(1), true)),
        "--unlink" => say(link(word(1), false)),
        "--by-hand" => println!("{}", by_hand()),
        "--ask" => {
            use std::io::{BufRead, BufReader};
            let Ok(mut p) = std::fs::OpenOptions::new().read(true).write(true).open(format!("\\\\.\\pipe\\windfall-desktop-v1{}", wf_base::files::trial())) else { println!("nobody is there"); std::process::exit(1) };
            let _ = p.write_all(format!("{}\n", obj! { "id": 1, "method": "script", "params": obj! { "script": word(1) } }).as_bytes());
            let mut l = String::new();
            let _ = BufReader::new(p).read_line(&mut l);
            println!("{}", l.trim());
        }
        _ => {
            let (quit, over) = mpsc::channel();
            let door = match Door::open(Box::new(move |c| asked(c, &quit))) { Ok(d) => d, Err(e) => { println!("{e}"); std::process::exit(1); } };
            note(obj! { "open": true, "pid": std::process::id(), "key": args.iter().any(|a| a == "--key").then(|| door.key_for("a talk")) });
            if args.iter().any(|a| a == "--own") { own(&door); }
            let most = if args.iter().any(|a| a == "--stay") { Duration::from_secs(1 << 30) } else { Duration::from_secs(600) };
            let _ = over.recv_timeout(most);
            // The one who said it is still to hear of it.
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
