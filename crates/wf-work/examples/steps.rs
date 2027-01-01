//! Runs steps against the real screen, without an assistant: `steps.exe <file>`, where the file holds scripts with a line `----` between them.
//! Says what the assistant would have been told and how long each took. Only for a test computer: it does what the scripts say, and answers yes.
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Instant;
use wf_base::json::Json;
use wf_work::{FromWorker, Given, Links, Piece, ToWorker, work};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let home = std::env::temp_dir().join("wf-steps");
    if args.first().is_some_and(|a| a == "--work") { std::process::exit(work(Links { undo_folder: home.join("undo"), web_folder: home.join("web"), guard: args.get(1).cloned().unwrap_or_default() })) }
    if std::env::var("WINDFALL_SCREEN_TESTS").is_err() { eprintln!("only on a test computer: set WINDFALL_SCREEN_TESTS"); std::process::exit(2) }
    let text = std::fs::read_to_string(args.first().expect("which file?")).expect("it can be read").replace('\r', "");
    let folder = home.join("work");
    std::fs::create_dir_all(&folder).expect("a folder");
    let mut child = Command::new(std::env::current_exe().expect("this program")).args(["--work", "steps-guard"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("it starts");
    let (mut to, mut from) = (child.stdin.take().expect("in"), BufReader::new(child.stdout.take().expect("out")).lines());
    let mut say = |m: ToWorker| { let _ = to.write_all((m.line() + "\n").as_bytes()).and_then(|()| to.flush()); };
    for (i, script) in text.split("\n----\n").enumerate() {
        let id = i as u64 + 1;
        println!("\n>>> {}", script.trim());
        say(ToWorker::Begin { id, given: Given { talk: "steps".into(), request: format!("r{id}"), said: script.into(), title: "steps".into(), who: "person".into(), mode: "fullLive".into(), folder: folder.display().to_string(), ..Given::default() } });
        let began = Instant::now();
        say(ToWorker::Piece { id, text: script.into() });
        say(ToWorker::End { id });
        for line in from.by_ref().map_while(Result::ok) {
            match FromWorker::read(&line) {
                Some(FromWorker::Ask { n, asked, .. }) => { println!("  asks: {}", asked.what); say(ToWorker::Answer { n, with: Json::Str("yes".into()) }); }
                Some(FromWorker::Over { id: k, parts, .. }) if k == id => {
                    for p in parts { if let Piece::Text(t) = p { println!("{t}"); } }
                    println!("  {} ms", began.elapsed().as_millis());
                    break;
                }
                None if std::env::var_os("WF_HANDS_TIMES").is_some() => println!("{line}"),
                _ => {}
            }
        }
        say(ToWorker::Close { request: format!("r{id}") });
    }
    say(ToWorker::Quit);
    let _ = child.wait();
}
