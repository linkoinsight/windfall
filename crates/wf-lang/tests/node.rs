//! The same programs in Node and here, and here whole and in pieces. Without Node on the computer there is nothing to compare with.
//! More random ones: WF_LANG_RANDOM=20000 WF_LANG_SEED=7 cargo test -p wf-lang --test node
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wf_base::json::Json;
use wf_lang::*;

#[derive(Default)]
struct World { out: RefCell<Vec<String>>, beats: Cell<u64> }
impl Host for World {
    fn global(&self, name: &str) -> Option<Val> { (name == "out").then(|| Val::Native("out".into())) }
    fn names(&self) -> Vec<&str> { vec!["out"] }
    fn call(&self, _: &str, a: Args, _: &Machine) -> Result<Val, Fault> { self.out.borrow_mut().push(a.all.iter().map(|v| told(v, 0)).collect::<Vec<_>>().join(" ")); Ok(Val::Undefined) }
    fn print(&self, _: String) {}
    fn rest(&self, _: f64) -> Result<(), Fault> { Ok(()) }
    fn pulse(&self) -> Result<(), Fault> { self.beats.set(self.beats.get() + 1); Ok(()) }
}

const KNOWN: [&str; 5] = ["TypeError", "RangeError", "SyntaxError", "ReferenceError", "URIError"];

fn quoted(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c { '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", '\r' => o += "\\r", '\t' => o += "\\t", '\u{8}' => o += "\\b", '\u{c}' => o += "\\f", c if c < ' ' => o += &format!("\\u{:04x}", c as u32), c => o.push(c) } }
    o + "\""
}
/// One text for every value, the same as the one in run.mjs.
fn told(v: &Val, depth: u32) -> String {
    if depth > 20 { return "…".into(); }
    let all = |l: &mut dyn Iterator<Item = &Val>| l.map(|v| told(v, depth + 1)).collect::<Vec<_>>().join(",");
    match v {
        Val::Num(n) if *n == 0.0 && n.is_sign_negative() => "-0".into(), Val::Undefined | Val::Null | Val::Bool(_) | Val::Num(_) => v.to_string(), Val::Str(s) => quoted(s), Val::Func(_) | Val::Native(_) => "function".into(),
        Val::List(l) => format!("[{}]", all(&mut l.borrow().iter())), Val::Set(s) => format!("Set({})", all(&mut s.borrow().iter().map(|(k, _)| k))), Val::Dict(m) => format!("Map({})", m.borrow().iter().map(|(k, v)| format!("[{},{}]", told(k, depth + 2), told(v, depth + 2))).collect::<Vec<_>>().join(",")),
        Val::Date(d) => format!("Date({})", d.get()), Val::Regex(_) => format!("Regex({v})"), v if v.is_error() => { let n = v.key("name").to_string(); if KNOWN.contains(&&*n) { n } else { format!("{n}({})", v.key("message")) } }
        Val::Map(m) => format!("{{{}}}", m.borrow().iter().map(|(k, v)| format!("{}:{}", quoted(k), told(v, depth + 1))).collect::<Vec<_>>().join(",")), Val::Object(o) => o.name(),
    }
}

/// Always the same numbers for the same seed.
fn dice(seed: u64) -> impl FnMut(usize) -> usize { let mut s = seed | 1; move |n| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 11) as usize % n } }

/// What a program does: what it says, how it ends, and everything else that can be seen of it. In pieces when it is told how long they may be.
fn did(src: &str, pieces: Option<(u64, usize)>) -> (Vec<String>, String, String) {
    let w = Rc::new(World::default());
    let m = Machine::new(w.clone(), Limits::default());
    let e = match pieces {
        None => m.run(src),
        Some((seed, most)) => { let (mut left, mut r) = (src, dice(seed)); m.run_while(&mut || { if left.is_empty() { return Ok(None); } let n = left.char_indices().nth(1 + r(most)).map_or(left.len(), |(i, _)| i); let (a, b) = left.split_at(n); left = b; Ok(Some(a.into())) }) }
    };
    let end = match &e.failure { None => "ended".into(), Some(f) => { let n = f.why.split(':').next().unwrap_or(""); if KNOWN.contains(&n) { n.into() } else { f.why.clone() } } };
    let out = w.out.borrow().clone();
    (out, end, format!("{} {:?} ran {} {:?}", told(&e.value, 0), e.named, e.ran, e.failure.map(|f| Failure { left: if pieces.is_some() { String::new() } else { f.left }, ..f }.why)))
}
fn on_a_large_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T { std::thread::Builder::new().stack_size(STACK).spawn(f).unwrap().join().unwrap() }

/// The things of a list that stands in a text, to say which of them differs.
fn parts(s: &str) -> Vec<&str> {
    let Some(s) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else { return vec![s] };
    let (mut all, mut from, mut deep, mut text, mut skip) = (Vec::new(), 0, 0, false, false);
    for (i, c) in s.char_indices() {
        if std::mem::take(&mut skip) { continue; }
        match c { '\\' if text => skip = true, '"' => text = !text, _ if text => {} '[' | '{' | '(' => deep += 1, ']' | '}' | ')' => deep -= 1, ',' if deep == 0 => { all.push(&s[from..i]); from = i + 1; } _ => {} }
    }
    all.push(&s[from..]);
    all
}

/// What is left as it is, by a piece of the program, with the reason.
const LEFT: &[(&str, &str)] = &[
    ("(3e18).toString(36)", "the last digits of a number beyond 2^53 in a radix that is no power of two"),
    ("new Date(\"  2026-12-30\")", "with a space before it JavaScript means the day on the wall: here it is Greenwich's as without it"),
    ("Object.assign(\"b\")", "there are no texts and numbers that are objects"),
    ("get value()", "no get and set in objects: it is told so"),
];

#[test]
fn the_same_as_in_node_whole_and_in_pieces() {
    let ask = |k: &str, or: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (seed, many) = (ask("WF_LANG_SEED", 1), ask("WF_LANG_RANDOM", 600));
    let run = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/node/run.mjs");
    let Ok(o) = std::process::Command::new("node").args(["--stack-size=900", run, &seed.to_string(), &many.to_string()]).output() else { println!("no Node here: nothing compared"); return };
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let said = String::from_utf8(o.stdout).unwrap();
    let bad = on_a_large_stack(move || {
        let (mut bad, mut left, mut all) = (Vec::new(), 0, 0);
        for l in said.lines() {
            let j = Json::parse(l).unwrap();
            let (name, src) = (j.get("name").text(), j.get("src").text());
            all += 1;
            let want: Vec<String> = j.get("out").list().iter().map(|v| v.text().into()).collect();
            let end = j.get("end").text().replace("Error(", "Error: ").trim_end_matches(')').trim_matches('"').to_string();
            let (got, how, facts) = did(src, None);
            if (&got, &how) != (&want, &end) {
                if LEFT.iter().any(|(s, _)| src.contains(s)) { left += 1; continue; }
                // Where the clock stands at Greenwich's time the difference to it is -0 here and 0 in Node.
                let plain = |all: &[String]| all.iter().map(|s| s.replace("-0", "0")).collect::<Vec<_>>();
                if src.contains("getTimezoneOffset()") && how == end && plain(&got) == plain(&want) { left += 1; continue; }
                let i = got.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
                let (a, b) = (got.get(i).map_or("(nothing)", |s| s), want.get(i).map_or("(nothing)", |s| s));
                let (pa, pb) = (parts(a), parts(b));
                let mut t = format!("---- {name}\n");
                if pa.len() == pb.len() && pa.len() > 1 { let ps = parts(src.trim().trim_start_matches("out(").trim_end_matches(");")); for (k, (x, y)) in pa.iter().zip(&pb).enumerate() { if x != y { t += &format!("  {}\n     here {x}\n     Node {y}\n", if ps.len() == pa.len() { ps[k].trim() } else { "" }); } } }
                else { t += &format!("{}\n  at {i}\n  here {a}\n  Node {b}\n", if src.len() < 3000 { src } else { "" }); }
                if how != end { t += &format!("  ends here {facts}\n  in Node {end}\n"); }
                bad.push(t);
            }
            let whole = did(src, None);
            for (n, most) in [1, 6, 40].into_iter().enumerate() {
                let cut = did(src, Some((seed * 977 + all * 31 + n as u64, most)));
                if cut != whole { bad.push(format!("---- {name}, in pieces of {most}\n{src}\n  whole     {whole:?}\n  in pieces {cut:?}\n")); break; }
            }
        }
        println!("{all} programs, {} differ, {left} are left as they are", bad.len());
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
