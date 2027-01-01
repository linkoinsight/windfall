//! Asks an assistant something with a make-believe tool and says when each thing came.
//!
//!     cargo run -p wf-brain --example ask -- known | get <assistant> | sign-in <assistant> | sign-out <assistant>     (the last three change this computer: only where that is meant)
//!     cargo run -p wf-brain --example ask -- <assistant> <program, or - for the one that is found> [--model m] [--much] [--slow ms] [--more] [--own] [--services] [--picture] "words" "words of the next turn" …
//!     cargo run -p wf-brain --example ask -- net - --address localhost:11434 [--key k] "words" …
//!
//! Words that begin with a slash are something to do: /afresh, /stop=ms (stops the turn that comes next after so long), /wait=ms (until it is awake, or so long), /say=ms=words (says it
//! in the middle of the next turn). `--more` lets it go on after the first script instead of ending there.
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_brain::*;

fn main() {
    if std::env::var_os("WINDFALL_HOME").is_none() { unsafe { std::env::set_var("WINDFALL_HOME", std::env::temp_dir().join("wf-ask")); } }
    let mut args = std::env::args().skip(1);
    let id = args.next().unwrap_or("claude".into());
    // An assistant has started us as its way to the tool.
    if id == "--door" { std::process::exit(through_the_door()); }
    if id == "known" {
        for _ in 0..3 { let t = Instant::now(); let all = known(None); println!("{:.1} ms, best {:?}", t.elapsed().as_secs_f64() * 1000.0, best(&all).map(|k| &k.id)); }
        for k in known(None) { println!("{:12} {:?} {} signed_in={:?} has_us={} can_get={}", k.id, k.version, k.program.map_or("-".into(), |p| format!("{} {:?}", p.display(), k.args)), k.signed_in, k.has_us, k.can_get); }
        return;
    }
    if let what @ ("get" | "sign-in" | "sign-out") = id.as_str() {
        let who = args.next().unwrap_or_default();
        let stop = wf_base::stop::Stop::new();
        if let Some(s) = args.next().and_then(|s| s.parse().ok()) { let stop = stop.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(s)); stop.set(); }); }
        let (t, k) = (Instant::now(), known(None).into_iter().find(|k| k.id == who).unwrap_or_default());
        let r = match what { "get" => get(&who, &mut |f| println!("{:8} ms {:.0} %", t.elapsed().as_millis(), f * 100.0), &stop).map_err(|(why, t)| format!("{why:?}: {t}")), "sign-in" => sign_in(&k, &stop), _ => sign_out(&k, &stop) };
        println!("{:8} ms {r:?}", t.elapsed().as_millis());
        return;
    }
    let mut kin = if id == NET { over_net("The model") } else { known(None).into_iter().find(|k| k.id == id).unwrap_or(Kin { id: id.clone(), name: id.clone(), ..Kin::default() }) };
    if let Some(p) = args.next().filter(|p| p != "-" && !p.is_empty()) { kin.program = Some(p.into()); }
    let mut s = Start { kin, ..Start::default() };
    s.door = vec![std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), "--door".into()];
    s.folder = std::env::temp_dir().join("wf-ask").join("work");
    s.rules = RULES.into();
    s.tool = Tool { name: "windfall".into(), about: "Works on the screen. Takes a script, one step a line: click(\"name\"), type(\"text\"), key(\"ctrl+s\"), read(), done(\"what to say\"). Gives back what came of it.".into(), schema: Json::Null, script: "script".into() };
    let (mut say, mut slow, mut last, mut picture, mut yes) = (Vec::new(), 0, true, false, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => s.model = args.next(), "--much" => s.thought = Thought::Much, "--little" => s.thought = Thought::Little, "--more" => last = false, "--own" => s.own_tools = true, "--services" => s.services = true, "--has-us" => s.kin.has_us = true, "--picture" => picture = true, "--yes" => yes = true, "--folder" => s.folder = args.next().unwrap_or_default().into(),
            "--slow" => slow = args.next().and_then(|n| n.parse().ok()).unwrap_or(0), "--address" => s.address = args.next(), "--key" => s.key = args.next(), "--resume" => s.session = args.next(), "--rules" => s.rules = args.next().unwrap_or_default(),
            _ => say.push(a),
        }
    }
    let from = Instant::now();
    let at = move || from.elapsed().as_secs_f64() * 1000.0;
    let (tell, heard) = channel();
    let brain = match start(s, Box::new(move |e| { let _ = tell.send((Instant::now(), e)); })) { Ok(b) => b, Err(e) => { println!("{:8.0} did not start: {e:?}", at()); return; } };
    println!("{:8.0} started", at());
    let (mut stop_after, mut say_after): (Option<u64>, Option<(u64, String)>) = (None, None);
    let mut good = 0;
    for w in say {
        if w == "/afresh" { println!("{:8.0} afresh", at()); brain.afresh(); continue; }
        if let Some(n) = w.strip_prefix("/wait=") {
            // Until it is awake, or so long.
            let most = Instant::now() + Duration::from_millis(n.parse().unwrap_or(1000));
            while let Ok((when, e)) = heard.recv_timeout(most.saturating_duration_since(Instant::now())) { println!("{:8.0} {e:?}", when.duration_since(from).as_secs_f64() * 1000.0); if matches!(e, Event::Ready { .. } | Event::Gone) { break; } }
            continue;
        }
        if let Some(n) = w.strip_prefix("/stop=") { stop_after = n.parse().ok(); continue; }
        if let Some((n, t)) = w.strip_prefix("/say=").and_then(|r| r.split_once('=')) { say_after = Some((n.parse().unwrap_or(500), t.into())); continue; }
        let sent = Instant::now();
        println!("{:8.0} > {w}", at());
        let pictures = if picture { vec![PICTURE.to_vec()] } else { vec![] };
        if let Err(e) = brain.send(Message { text: w, pictures, thought: None }) { println!("could not send: {e:?}"); break; }
        let (mut script, mut lines, mut first) = (String::new(), 0, true);
        loop {
            let wait = [stop_after, say_after.as_ref().map(|s| s.0)].into_iter().flatten().min().map_or(Duration::from_secs(120), |ms| (sent + Duration::from_millis(ms)).saturating_duration_since(Instant::now()));
            let (when, e) = match heard.recv_timeout(wait) {
                Ok(x) => x,
                Err(_) if stop_after.is_some_and(|ms| sent.elapsed().as_millis() as u64 >= ms) => { println!("{:8.0} stop", at()); stop_after = None; brain.stop(); continue; }
                Err(_) if say_after.is_some() => { if let Some((_, t)) = say_after.take() { println!("{:8.0} >> {t}", at()); let _ = brain.send(Message { text: t, ..Message::default() }); } continue; }
                Err(_) => { println!("nothing came"); break; }
            };
            let ms = when.duration_since(sent).as_millis();
            match e {
                Event::Script { piece, .. } => {
                    if first { println!("{ms:8} first piece"); first = false; }
                    script.push_str(&piece);
                    while let Some(n) = script[lines..].find('\n') { println!("{ms:8} line: {}", &script[lines..lines + n]); lines += n + 1; }
                }
                Event::ScriptEnd { id, whole } => {
                    println!("{ms:8} whole: {whole:?}{}", if whole == script { "" } else { "  (NOT the same as the pieces)" });
                    script.clear(); lines = 0;
                    if slow > 0 { std::thread::sleep(Duration::from_millis(slow)); }
                    println!("         answer: {:?}", brain.answer(&id, vec![Part::Text("All steps done.".into())], last));
                }
                Event::Says(t) => { if first { println!("{ms:8} first word"); first = false; } print!("{t}"); }
                Event::May { id, title, shown, .. } => { println!("{ms:8} may it: {title} {shown:?}"); let _ = brain.allow(&id, yes, "Not now."); }
                Event::Over { cost, by_us } => { println!("\n{ms:8} over by_us={by_us} {cost:?}"); good += 1; break; }
                Event::Failed(w, t) => { println!("\n{ms:8} FAILED {w:?} {t}"); break; }
                Event::Gone => { println!("{ms:8} gone"); return; }
                Event::Plan(l) => println!("{ms:8} plan {l:?}"),
                e => println!("{ms:8} {e:?}"),
            }
        }
    }
    let t = Instant::now();
    brain.end();
    while let Ok((_, e)) = heard.recv_timeout(Duration::from_secs(5)) { if matches!(e, Event::Gone) { break; } }
    println!("{:8.0} ended in {} ms, {good} turns over", at(), t.elapsed().as_millis());
}
const RULES: &str = "You work on a Windows screen for a person who speaks to you. You see it only through text you are given. When something is to be done, call the tool windfall at once with the whole script; write nothing before it and do not think it over first. One step a line. When you are asked something, answer in one short sentence.";
/// All red.
const PICTURE: &[u8] = include_bytes!("../tests/data/red.png");
