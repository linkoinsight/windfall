//! Programs, sentences, files and times by chance. WF_KEEP_ROUNDS says how many times more than usual, WF_KEEP_SEED where it begins.
use super::*;
use crate::{Activity, Back, Jobs, Later, Memory, Reflexes, learn};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wf_base::obj;
use wf_lang::{Args, Fault, Host, Limits, Machine, Object, Val};

struct Chance(u64);
impl Chance {
    fn new(n: u64) -> Chance { Chance(std::env::var("WF_KEEP_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (n + 1).wrapping_mul(0xD1B5_4A32_D192_ED03)) }
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn of(&mut self, n: usize) -> usize { (self.next() >> 11) as usize % n.max(1) }
    fn one<'a, T: ?Sized>(&mut self, all: &[&'a T]) -> &'a T { all[self.of(all.len())] }
}
fn rounds(usual: u64) -> u64 { usual * std::env::var("WF_KEEP_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1) }

// ---- what is learned

/// A thing on the screen whose members are the worst they could be: places, numbers, and texts that are numbers of controls.
struct Thing(Rc<World>);
struct World { wrong: RefCell<Vec<String>>, did: RefCell<u32> }
const PRESSES: [&str; 14] = ["click", "doubleClick", "rightClick", "hover", "press", "tap", "check", "uncheck", "focus", "open", "launch", "start", "close", "scroll"];
/// Whether it is a name or a thing, and nothing that is something else tomorrow.
fn is_name(v: &Val) -> bool { match v { Val::Str(s) => !s.contains('['), Val::Object(_) => true, Val::List(l) => l.borrow().iter().all(is_name), Val::Undefined | Val::Null | Val::Bool(_) => true, _ => false } }
impl World {
    fn act(self: &Rc<Self>, name: &str, args: &Args, m: &Machine) -> Result<Val, Fault> {
        *self.did.borrow_mut() += 1;
        let wrong = |why: &str| self.wrong.borrow_mut().push(format!("{name}({}): {why}", args.all.iter().map(Val::shown).collect::<Vec<_>>().join(", ")));
        if !may(name) { wrong("not allowed"); }
        if PRESSES.contains(&name) { for (i, a) in args.all.iter().enumerate() { match a { Val::Map(o) => for k in ["x", "y", "left", "top", "width"] { if o.borrow().by(k).is_some() { wrong("a place"); } }, Val::Num(_) if i > 0 => {} a => if !is_name(a) { wrong("not a name") } } } }
        for a in &args.all { if matches!(a, Val::Func(_)) { m.call(a, vec![Val::Object(Rc::new(Thing(self.clone())))], args.line)?; } }
        Ok(match name { "findAll" | "windows" => Val::list(vec![Val::Object(Rc::new(Thing(self.clone()))), Val::Object(Rc::new(Thing(self.clone())))]), "find" | "look" | "open" | "waitFor" | "pointed" | "focus" => Val::Object(Rc::new(Thing(self.clone()))), "text" | "selection" => Val::str("[12]"), "has" | "exists" => Val::Bool(true), _ => Val::map(vec![("x", Val::Num(1.0)), ("y", Val::Num(2.0))]) })
    }
}
impl Object for Thing {
    fn name(&self) -> String { "thing".into() }
    fn get(&self, key: &str) -> Result<Val, Fault> { Ok(match key { "title" | "text" | "name" => Val::str("[7]"), "place" | "at" => Val::map(vec![("x", Val::Num(1.0)), ("y", Val::Num(2.0))]), k if k.starts_with(|c: char| c.is_ascii_digit()) => Val::Undefined, _ => Val::Num(120.0) }) }
    fn set(&self, key: &str, _: Val) -> Result<(), Fault> { self.0.wrong.borrow_mut().push(format!("{key} of a thing is changed")); Ok(()) }
    fn call(&self, method: &str, args: Args, m: &Machine) -> Result<Val, Fault> { if learn::ONLY_LOOKS.contains(&method) && !may(method) { return Err(Fault::new("no such thing")); } self.0.act(method, &args, m) }
    fn each(&self) -> Result<Vec<Val>, Fault> { Ok(vec![Val::Object(Rc::new(Thing(self.0.clone())))]) }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
struct Screen(Rc<World>);
const BAD: [&str; 5] = ["run", "drag", "draw", "remove", "write"];
impl Host for Screen {
    fn global(&self, n: &str) -> Option<Val> { (may(n) || BAD.contains(&n)).then(|| Val::Native(n.into())) }
    fn call(&self, n: &str, args: Args, m: &Machine) -> Result<Val, Fault> { self.0.act(n, &args, m) }
    fn print(&self, _: String) {}
    fn rest(&self, _: f64) -> Result<(), Fault> { Ok(()) }
}

/// Few names, so that they get in each other's way.
const NAMES: [&str; 12] = ["a", "b", "c", "x", "find", "text", "open", "windows", "click", "String", "Math", "run"];
struct Writer { c: Chance, left: i32, /** What has been made so far, wherever. */ made: Vec<&'static str> }
impl Writer {
    fn name(&mut self) -> &'static str { if !self.made.is_empty() && self.c.of(4) > 0 { let i = self.c.of(self.made.len()); self.made[i] } else { self.c.one(&NAMES) } }
    fn new_name(&mut self) -> &'static str { let n = self.c.one(&NAMES); self.made.push(n); n }
    fn text(&mut self) -> String { self.c.one(&["\"Save\"", "\"[12]\"", "\"\"", "\"x\"", "\"calc\"", "\"length\"", "\"abc\""]).into() }
    fn all(&mut self, n: usize) -> String { (0..self.c.of(n)).map(|_| self.expr()).collect::<Vec<_>>().join(", ") }
    fn expr(&mut self) -> String {
        self.left -= 1;
        if self.left < 0 { return if self.c.of(2) == 0 { self.name().into() } else { self.text() }; }
        match self.c.of(34) {
            0..=2 => self.text(), 3 => self.c.one(&["5", "120", "0", "-1", "NaN"]).into(), 4..=8 => self.name().into(),
            9 => format!("find({})", self.expr()), 10 => "findAll(\"A\")".into(), 11 => "windows()".into(), 12 => format!("text({})", self.text()),
            13 => { let f = self.name(); let a = self.all(3); format!("{f}({a})") }
            14..=17 => { let (o, a) = (self.expr(), self.all(3)); let m = self.c.one(&["find", "filter", "map", "forEach", "push", "at", "pop", "trim", "then", "click", "text", "windows", "set", "get", "sort", "concat", "slice", "join", "splice", "fill", "reduce", "some", "flat", "keys", "values", "entries", "focus", "call", "replace", "split", "toString", "add", "indexOf", "next", "exec", "with", "toSpliced"]); format!("({o}).{m}({a})") }
            18 => { let a = self.all(4); format!("[{a}]") }
            19 => { let (k, v, w) = (self.name(), self.expr(), self.expr()); format!("({{ {k}: {v}, x: {w} }})") }
            20 | 21 => { let n = self.new_name(); let v = self.expr(); format!("({n} => {v})") }
            22 => { let n = self.new_name(); let b = self.block(2); format!("({n} => {{ {b} }})") }
            23 => { let (a, b, c) = (self.expr(), self.expr(), self.expr()); format!("({a} ? {b} : {c})") }
            24 => { let (a, b) = (self.expr(), self.expr()); let o = self.c.one(&["||", "&&", "??", "+", "-", ",", "==="]); format!("({a} {o} {b})") }
            25 => { let a = self.expr(); format!("`${{{a}}}`") }
            26 => { let (a, b) = (self.expr(), self.c.one(&["0", "1", "\"length\"", "\"x\"", "a", "b"])); format!("({a})[{b}]") }
            27 => { let a = self.expr(); let k = self.c.one(&["length", "title", "place", "x", "a", "find", "click", "run", "size"]); format!("({a}).{k}") }
            28 => { let (n, v) = (self.name(), self.expr()); let o = self.c.one(&["=", "+=", "||=", "??=", "&&="]); format!("({n} {o} {v})") }
            29 => { let (n, v) = (self.name(), self.expr()); let k = self.c.one(&["[0]", ".length", ".x", ".find", "[\"a\"]"]); format!("({n}{k} = {v})") }
            30 => { let a = self.all(3); let o = self.c.one(&["Object.assign", "Object.values", "Object.entries", "Array.from", "Array.of", "JSON.parse", "JSON.stringify", "String", "Number", "Promise.resolve", "Object.fromEntries", "String.raw", "Array.isArray", "new Map", "new Set", "new Array", "Math.max", "structuredClone"]); format!("{o}({a})") }
            31 => { let a = self.expr(); let s = self.c.one(&["...", "await ", "!", "typeof ", "+"]); if s == "..." { format!("[...{a}]") } else { format!("({s}{a})") } }
            32 => { let n = self.new_name(); let (m, v) = (self.new_name(), self.expr()); let b = self.expr(); format!("(({n}, {m}) => {b})({v})") }
            _ => { let n = self.name(); format!("({n}++)") }
        }
    }
    fn block(&mut self, n: usize) -> String { let was = self.made.len(); let s = (0..=self.c.of(n)).map(|_| self.stmt()).collect::<Vec<_>>().join(" "); if self.c.of(3) > 0 { self.made.truncate(was); } s }
    fn stmt(&mut self) -> String {
        match self.c.of(24) {
            0..=3 => { let v = self.expr(); let k = self.c.one(&["const", "const", "const", "let", "let", "var"]); let n = self.new_name(); format!("{k} {n} = {v};") }
            4 => { let v = self.expr(); let (n, m) = (self.new_name(), self.new_name()); let p = match self.c.of(4) { 0 => format!("[{n}, {m}]"), 1 => format!("{{ {n}, x: {m} }}"), 2 => format!("[{n}, ...{m}]"), _ => format!("{{ {n}, ...{m} }}") }; format!("const {p} = {v};") }
            5 => { let (n, p) = (self.new_name(), self.new_name()); let b = self.block(2); let r = self.expr(); format!("function {n}({p}) {{ {b} return {r}; }}") }
            6 => { let v = self.expr(); let n = self.new_name(); let o = self.c.one(&["of", "of", "in"]); let b = self.block(2); format!("for (const {n} {o} {v}) {{ {b} }}") }
            7 => { let (c, a, b) = (self.expr(), self.block(2), self.block(2)); format!("if ({c}) {{ {a} }} else {{ {b} }}") }
            8 => { let a = self.block(3); let n = self.new_name(); let b = self.block(2); format!("try {{ {a} }} catch ({n}) {{ {b} }}") }
            9 => { let b = self.block(3); format!("{{ {b} }}") }
            10 => { let (e, a, b) = (self.expr(), self.block(2), self.block(2)); format!("switch ({e}) {{ case 1: {a} break; default: {b} }}") }
            11..=17 => { let a = self.expr(); let f = self.c.one(&["click", "open", "focus", "close", "hover"]); format!("{f}({a});") }
            18 | 19 => { let a = self.expr(); format!("({a}).click();") }
            20 => { let (a, b) = (self.text(), self.expr()); format!("click({a}, {{ in: {b} }});") }
            _ => { let e = self.expr(); format!("({e});") }
        }
    }
}

#[test]
fn programs_by_chance_never_get_past() {
    std::thread::Builder::new().stack_size(wf_lang::STACK).spawn(|| {
        let (mut kept, mut did, mut acts) = (0u32, 0u32, 0u32);
        let n = rounds(60_000);
        for i in 0..n {
            let mut w = Writer { c: Chance::new(i), left: 0, made: vec!["x"] };
            w.left = 2 + w.c.of(10) as i32;
            let body = w.block(3);
            let source = format!("x => {{ {body} }}");
            if learn::read(&source, &may).is_err() { continue; }
            kept += 1;
            let world = Rc::new(World { wrong: RefCell::default(), did: RefCell::default() });
            let m = Machine::new(Rc::new(Screen(world.clone())), Limits { steps: 3000, calls: 60, text: 100_000, list: 10_000, memory: 1 << 28 });
            m.run(&format!("({source})(\"gap\")"));
            let wrong = world.wrong.borrow();
            assert!(wrong.is_empty(), "round {i}: {wrong:?}\n{source}");
            did += u32::from(*world.did.borrow() > 0);
            acts += *world.did.borrow();
        }
        println!("{n} programs, {kept} kept, {did} of them did something, {acts} acts");
        assert!(kept > n as u32 / 100 && did > kept / 4, "{kept} {did}");
    }).unwrap().join().unwrap();
}

// ---- what is said

#[test]
fn sentences_by_chance_fit_whole() {
    const WORDS: [&str; 40] = ["open", "Open", "OPEN", "öppna", "ouvre", "play", "x", "Paint", "C++", "and", "och", "the", "to", "till", "Anna's", "l'agenda", "it's", "50%", ".NET", "15:30", "\"open", "Paint\"", "example.com/a?b=c", "C:\\temp\\", "日本語", "メモ帳を開いて", "프로그램", "Straße", "İstanbul", "ﬁle", "e\u{301}te", "👍", "\u{200d}", "a\u{301}\u{301}\u{301}", "-", "…", "{x}", "}", "\u{feff}", "tomorrow"];
    const SIGNS: [&str; 9] = [" ", " ", " ", " ", "  ", ", ", ". ", "\n", ""];
    const LANGUAGES: [&str; 6] = ["en", "sv", "fr", "ja", "tr", "th"];
    const GAPS: [&str; 4] = ["{x}", "{y}", "{file name}", "{ö}"];
    let (mut kept, mut fits, mut gapped) = (0, 0, 0);
    for i in 0..rounds(40) {
        let mut c = Chance::new(i);
        let f = Folder::new();
        let (mut r, _) = Reflexes::open(&f, &svs(&LANGUAGES));
        for _ in 0..60 {
            let mut words = Vec::new();
            for _ in 0..1 + c.of(4) { words.push(if c.of(3) == 0 { c.one(&GAPS) } else { c.one(&WORDS) }); }
            let words = words.join(" ");
            let l = c.one(&LANGUAGES);
            let mut gaps: Vec<&str> = GAPS.into_iter().filter(|g| words.contains(g)).collect();
            gaps.dedup();
            let params = ["(a, b, c) => say(a)", "() => say(\"1\")", "a => say(a)", "(a, b) => say(a, b)"][[1, 2, 3, 0][gaps.len().min(3)]];
            let _ = r.learn(&words, l, params, &may);
            let _ = r.save(&words, l, "say(x, y, file_name, ö)");
        }
        let there = r.all();
        kept += there.len();
        for _ in 0..400 {
            let said = if c.of(3) > 0 && !there.is_empty() {
                // Something in the gaps of one that is there.
                let mut s = there[c.of(there.len())].words[0].clone();
                for g in GAPS { let v = format!("{}{}{}", c.one(&WORDS), c.one(&["", " "]), c.one(&WORDS)); s = s.replace(g, &v); }
                s
            } else { let mut s = String::new(); for _ in 0..c.of(6) { s += c.one(&WORDS); s += c.one(&SIGNS); } s };
            let Some(fit) = r.fits(&said) else { continue };
            fits += 1;
            assert_eq!(fit.with.len(), fit.reflex.gaps.len());
            if fit.with.is_empty() { continue; }
            gapped += 1;
            // Put back in its place, it says the same sentence: nothing was left out and nothing was made up.
            let l = fit.reflex.language.clone().unwrap();
            let mut whole = fit.reflex.words[0].clone();
            for (g, (_, v)) in crate::words::gaps_in(&whole).unwrap().1.iter().zip(&fit.with) {
                assert!(!v.trim().is_empty() && v.trim() == v && (!said.is_ascii() || said.contains(v.as_str())), "{said:?} {v:?}");
                let at = whole.find('{').unwrap();
                let to = whole.find('}').unwrap();
                assert_eq!(whole[at + 1..to].trim(), g);
                whole.replace_range(at..=to, &v.replace('{', "\u{1}").replace('}', "\u{2}"));
            }
            let whole = whole.replace('\u{1}', "{").replace('\u{2}', "}");
            let letters = |t: &str| wf_words::plain(t, &l).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            assert_eq!(letters(&whole), letters(&said), "{:?} {:?}", fit.reflex.words, fit.with);
        }
    }
    println!("{kept} kept, {fits} sentences fitted, {gapped} with something in a gap");
    assert!(gapped > 100);
}

// ---- files

#[test]
fn files_broken_by_chance() {
    const FILES: [(&str, &str); 7] = [
        ("memory.json", r#"{"facts":[{"key":"bus","value":"The bus goes at 8","updatedAtUtc":"2026-01-01T00:00:00Z","color":"red"},{"key":"","value":"Likes tea"}],"siteShortcuts":{"mail":"https://example.com"},"color":"red"}"#),
        ("later.json", r#"{"Arranged":[{"Id":3,"IsWork":false,"Text":"tea","First":"2027-01-02T08:00:00","Next":"2027-01-02T08:00:00","Every":"day","Said":["x"],"color":"red"}],"LastId":3,"Untold":[],"color":"red"}"#),
        ("macros/a.json", r#"{"name":"a","voiceTriggers":["begin the day"],"script":"open(\"x\")","gaps":[],"language":"en","saved":true,"color":"red"}"#),
        ("macros/b.json", r#"{"name":"b","voiceTriggers":["{{x}} please"],"parameters":[{"name":"x","defaultValue":"a"}],"steps":[{"kind":"typeText","text":"{{x}}"}],"color":"red"}"#),
        ("job-a1.json", r#"{"id":"a1","title":"t","goal":"g","folder":"C:\\x","begun":"2026-12-01T10:00:00+00:00","state":0,"said":["mer"],"color":"red"}"#),
        ("job.line.json", r#"{"waiting":[{"id":"w1","title":"t","goal":"g","state":5}],"before":null,"color":"red"}"#),
        ("audit.jsonl", "{\"timestampUtc\":\"2026-12-01T10:00:00Z\",\"said\":\"a\",\"answer\":\"b\",\"acts\":[],\"went\":\"well\",\"request\":\"r\",\"allMs\":3}\n{\"timestampUtc\":\"2026-12-01T10:00:00Z\",\"request\":\"r\",\"mark\":\"undone\"}\n"),
    ];
    let (mut whole, mut aside) = (0, 0);
    for i in 0..rounds(60) {
        let mut c = Chance::new(i);
        let f = Folder::new();
        let mut were = Vec::new();
        for (n, t) in FILES {
            let mut b = t.as_bytes().to_vec();
            for _ in 0..c.of(4) {
                let at = c.of(b.len() + 1);
                match c.of(7) {
                    0 => b.truncate(at),
                    1 => { let to = (at + c.of(12)).min(b.len()); b.drain(at..to); }
                    2 if at < b.len() => b[at] = c.next() as u8,
                    3 => { let part = c.one(&["{", "}", "[", "]", "\"", ",", ":", "null", "1e999", "-1", "\\u0000", "\\ud800", "{}", "[[[[", "//", "\u{feff}", "\0\0"]); b.splice(at..at, part.bytes()); }
                    4 => { let part = b[..at].to_vec(); b.extend(part); }
                    5 => { let s = String::from_utf8_lossy(&b).replace(c.one(&["\"a", "\"text\"", "8", "[]", "true", "null", "\"Next\"", "2027"]), c.one(&["\"b", "[]", "{}", "1e300", "null", "-9999999999999", "\"\"", "9999-99-99"])); b = s.into_bytes(); }
                    _ => {}
                }
            }
            f.put(n, &b);
            were.push((n, b));
        }
        for _ in 0..2 {
            let (mut m, _) = Memory::open(&f);
            m.keep("", &format!("a new fact {}", c.of(1000)), "en").unwrap();
            let _ = m.told();
            let (mut l, _) = Later::open(&f);
            l.arrange(&obj! { "at": "+1 hour", "text": format!("x{}", c.of(1000)) }, "", wf_base::time::now()).unwrap();
            let _ = (l.all(), l.next(), l.left());
            for d in l.due(1.9e12).unwrap() { l.over(&d).unwrap(); }
            let (mut r, _) = Reflexes::open(&f, &svs(&["en"]));
            r.save("begin the day", "en", "open(\"y\")").map(|_| ()).unwrap_or_default();
            for x in r.all() { r.went(&x.id, false, false).unwrap(); let _ = r.fits(&x.words[0]); }
            let (mut j, _) = Jobs::open(&f, &f.join("work"));
            for x in j.all() { j.put(&x).unwrap(); }
            let (mut a, _) = Activity::open(&f);
            a.mark("r", crate::Went::Badly).unwrap();
            let _ = a.last(10);
        }
        // Whatever stood there: it can still be read, or it lies beside.
        let all: Vec<Vec<u8>> = [f.0.clone(), f.join("macros")].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten()).filter(|e| e.path().is_file()).map(|e| std::fs::read(e.path()).unwrap()).collect();
        for (n, b) in were {
            if n == "audit.jsonl" { assert!(all.iter().any(|a| a.starts_with(&b)), "{n}"); continue; }
            let is = std::str::from_utf8(&b).ok().and_then(|t| Json::parse_loose(t.trim_start_matches(char::from_u32(0xFEFF).unwrap())).ok());
            let right = is.as_ref().is_some_and(|j| matches!(j, Json::Map(_)));
            if all.contains(&b) { aside += 1; continue; }
            assert!(right, "{n} is gone: {}", String::from_utf8_lossy(&b));
            whole += 1;
            // What nobody here knows is still in it, wherever it stood.
            let now = f.text(n);
            let count = |t: &str| t.matches("\"color\"").count();
            assert!(count(&now) >= count(&is.map(|j| j.to_string()).unwrap_or_default()) || n == "later.json" || all.iter().any(|a| count(&String::from_utf8_lossy(a)) > 0 && n.starts_with("macros")), "{n}: {}\n{now}", String::from_utf8_lossy(&b));
        }
    }
    println!("{whole} written again with all that was in them, {aside} as they were or put aside");
}

#[test]
fn steps_by_chance_are_a_script_or_an_error() {
    const KINDS: [&str; 22] = ["clickId", "invokeOrClickId", "clickSemantic", "hoverId", "clickXy", "typeText", "setValueOrType", "keyCombo", "scroll", "drag", "drawPath", "focusWindow", "openOrFocusApp", "openUrl", "launchApp", "snapWindow", "waitMs", "waitUiChange", "rightClickXy", "pressKey", "", "KEYCOMBO"];
    const NAMES: [&str; 22] = ["name", "semantic", "text", "keys", "x", "y", "ms", "appOrTitle", "url", "direction", "amount", "to", "from", "points", "window", "zone", "browser", "into", "ifThere", "submit", "automationId", "value"];
    let (mut right, n) = (0, rounds(20_000));
    for i in 0..n {
        let mut c = Chance::new(i);
        let steps: Vec<Json> = (0..1 + c.of(3)).map(|_| {
            let mut j = obj! { "kind": c.one(&KINDS) };
            for _ in 0..c.of(7) { let v: Json = match c.of(9) { 0 => Json::Null, 1 => true.into(), 2 => (c.next() as i64 % 5000).into(), 3 => 1e300.into(), 4 => vec![Json::from("ctrl"), "c".into()].into(), 5 => obj! { "name": "OK", "role": "button" }, 6 => "`${run('x')}\\\"\n\u{2028}'".into(), 7 => "".into(), _ => "Save".into() }; j.set(c.one(&NAMES), v); }
            j
        }).collect();
        if let Ok(s) = crate::script_of(&steps) { right += 1; assert!(wf_lang::parse(&s).is_ok(), "{s}\n{steps:?}"); assert!(!s.replace("`${run('x')}", "").contains("run('x')")); }
    }
    println!("{right} of {n} became a script");
}

// ---- times

#[test]
fn a_life_by_chance_does_everything_once() {
    use wf_base::time::DAY;
    const MIN: f64 = 60_000.0;
    fn zone(ms: f64) -> f64 { let d = (ms / DAY) as i64 % 365; if (87..304).contains(&d) { 120.0 } else { 60.0 } }
    fn other(ms: f64) -> f64 { let d = (ms / DAY) as i64 % 365; if (70..308).contains(&d) { -240.0 } else { -300.0 } }
    let (mut given, mut left) = (0, 0);
    for i in 0..rounds(30) {
        let mut c = Chance::new(i);
        let f = Folder::new();
        let place = |c: &mut Chance| crate::later::at_place(Later::open(&f).0, if c.of(2) == 0 { zone } else { other });
        let mut l = place(&mut c);
        let mut now = 1.8e12 + c.of(700) as f64 * DAY;
        // When each was given and for when, the one-time ones that wait, and those that were begun and not said to be over.
        let (mut seen, mut once, mut open) = (HashMap::<String, Vec<f64>>::new(), HashMap::<String, f64>::new(), Vec::new());
        for _ in 0..120 {
            match c.of(10) {
                0 | 1 => {
                    let at = [format!("+{} minutes", 1 + c.of(3000)), format!("{}:{:02}", c.of(24), c.of(60)), format!("+{} days", 1 + c.of(60)), format!("tomorrow {}", c.of(24)), format!("{} {}:00", c.one(&["monday", "sunday"]), c.of(24))][c.of(5)].clone();
                    let every = c.one(&["", "", "", "day", "weekday", "2 weeks", "month", "monday", "30 minutes", "3 hours", "year"]);
                    if let Ok(a) = l.arrange(&obj! { "at": at, "every": every, "text": format!("n{}", c.next()) }, "", now) { assert!(a.next > now - MIN, "{now} {a:?}"); if a.every.is_none() { once.insert(a.id, a.next); } }
                }
                2 => { let all = l.all(); if !all.is_empty() { let a = all[c.of(all.len())].clone(); l.take_away(&a.id).unwrap(); if c.of(2) == 0 { l.put_back(a).unwrap(); } else { once.remove(&a.id); seen.remove(&a.id); } } }
                // The program ends, wherever it was, perhaps in another country.
                3 => { l = place(&mut c); let was: Vec<_> = l.left().iter().map(|d| (d.what.id.clone(), d.was_for)).collect(); left += was.len(); open.sort_by(|a: &(String, f64), b| a.1.total_cmp(&b.1)); assert_eq!(was, open); for d in l.left() { l.over(&d).unwrap(); } open.clear(); }
                4 => now += c.of(20) as f64 * DAY,
                // As the app does it: exactly when it said.
                5..=7 => if let Some(n) = l.next() { now = now.max(n); },
                _ => now += c.of(300) as f64 * MIN,
            }
            for d in l.due(now).unwrap() {
                given += 1;
                assert!(d.was_for <= now, "{d:?} {now}");
                let s = seen.entry(d.what.id.clone()).or_default();
                assert!(s.last().is_none_or(|w| *w < d.was_for), "given twice: {d:?} after {s:?}");
                s.push(d.was_for);
                if d.what.every.is_none() { assert!(once.remove(&d.what.id).is_some(), "{d:?}"); }
                if c.of(4) > 0 || open.len() > 120 { l.over(&d).unwrap(); } else { open.push((d.what.id.clone(), d.was_for)); }
            }
            assert!(l.next().is_none_or(|n| n > now), "{now} {:?}", l.all());
            assert!(l.all().iter().filter(|a| a.every.is_none()).all(|a| once.contains_key(&a.id)) && once.len() == l.all().iter().filter(|a| a.every.is_none()).count());
        }
    }
    println!("{given} given, {left} found again after the program ended");
}

#[test]
fn times_by_chance_are_a_time_or_an_error() {
    const PARTS: [&str; 40] = ["+", "in", "10", "8", "18:30", "minutes", "h", "days", "2027-01-02", "T", "Z", "monday", "tomorrow", "today", "at", "am", "p.m.", "noon", "every", "2", "weeks", "0", "-1", "99999999999999999999", "1e9", "nan", "inf", ":", ".", "-", "å", "日", "2028-02-29", "+05:30", "a", "and", "year", "months", " ", "31"];
    let f = Folder::new();
    let mut l = Later::open(&f).0;
    let (now, mut right, n) = (1.8e12, 0, rounds(20_000));
    for i in 0..n {
        let mut c = Chance::new(i);
        let mut some = |n: usize| { let mut s = String::new(); for _ in 0..c.of(n) { s += c.one(&PARTS); s += c.one(&["", " "]); } s };
        let j = obj! { "at": some(6), "every": some(4), "text": "x" };
        if let Ok(a) = l.arrange(&j, "", now) { right += 1; assert!(a.next.is_finite() && a.next >= now - 60_000.0 && a.next < now + 3700.0 * 86_400_000.0, "{j} {a:?}"); l.take_away(&a.id).unwrap(); }
    }
    println!("{right} of {n} were a time");
}

// ---- undo, in any order and as often as they like

/// Whatever is done and undone, nothing that stands is taken away by putting something back, and what was put back is there.
#[test]
fn undo_in_any_order() {
    const ABOUTS: [&str; 8] = ["", "coffee", "Coffee!", "city", "coffee (earlier)", "åäö", "日本", "( )"];
    const TEXTS: [&str; 5] = ["oat milk", "black", "Lund", "1", "日本語"];
    const WORDS: [&str; 9] = ["morning", "Morning!", "news {x}", "news {y}", "{a} to {b}", "morning (earlier)", "good night now", "CON", "öppna jobbet"];
    const LANGUAGES: [&str; 5] = ["en", "sv", "ja", "de", "xx"];
    let (mut backs, mut besides) = (0, 0);
    for n in 0..rounds(60) {
        let mut c = Chance::new(n);
        let f = Folder::new();
        let (mut m, _) = Memory::open(&f);
        let (mut r, _) = Reflexes::open(&f, &svs(&["sv", "en"]));
        let (mut facts, mut routines) = (Vec::new(), Vec::new());
        for _ in 0..25 {
            match c.of(9) {
                0 | 1 => { let (new, old) = m.keep(c.one(&ABOUTS), c.one(&TEXTS), c.one(&LANGUAGES)).unwrap(); facts.extend(old); if c.of(3) == 0 && m.take_away(&new).unwrap() { facts.push(new); } }
                2 => facts.extend(m.forget(c.one(&TEXTS), "en").unwrap()),
                3 | 4 if !facts.is_empty() => {
                    let a = facts[c.of(facts.len())].clone();
                    let before = m.all();
                    let back = m.put_back(a.clone()).unwrap();
                    let after = m.all();
                    assert!(before.iter().all(|b| after.contains(b)), "round {n}: {back:?} of {a:?} took away: {before:?} -> {after:?}");
                    assert!(after.iter().any(|x| x.text == a.text), "round {n}: {a:?} is not there: {after:?}");
                    assert_eq!((m.put_back(a).unwrap(), m.all()), (Back::There, after));
                    backs += 1;
                }
                5 | 6 => {
                    let w = c.one(&WORDS);
                    let s = match (w.contains("{x}"), w.contains("{y}"), w.contains("{a}")) { (true, ..) => "open(x)".to_string(), (_, true, _) => "open('News', y)".into(), (.., true) => "open(a, b)".into(), _ => format!("open({})", c.of(4)) };
                    if let Ok((new, old)) = r.save(w, c.one(&LANGUAGES), &s) { routines.extend(old); if c.of(3) == 0 { routines.extend(r.remove(&new.id).unwrap()); } }
                }
                7 if !routines.is_empty() => {
                    let a = routines[c.of(routines.len())].clone();
                    let before = r.all();
                    let worked: Vec<_> = SAID.iter().map(|s| does(&r, s)).collect();
                    let back = r.put_back(a.clone()).unwrap();
                    let after = r.all();
                    for b in &before { assert!(after.iter().any(|x| x.script == b.script && (x.words == b.words || x.made == b.made)), "round {n}: {back:?} of {a:?} took away {b:?}: {after:?}"); }
                    assert!(worked.iter().zip(&SAID).all(|(w, s)| w.is_none() || *w == does(&r, s)), "round {n}: {back:?} of {a:?}: something does another thing now, or nothing: {before:?} -> {after:?}");
                    assert!(after.iter().any(|x| x.script == a.script), "round {n}: {a:?} is not there: {after:?}");
                    if let Back::Beside(_) = back { besides += 1; }
                    assert_eq!((r.put_back(a).unwrap(), r.all()), (Back::There, after));
                    backs += 1;
                }
                _ => { let all = r.all(); if !all.is_empty() { let id = all[c.of(all.len())].id.clone(); routines.extend(r.remove(&id).unwrap()); } }
            }
        }
        // The disk says the same as what is here.
        assert_eq!((Memory::open(&f).0.all(), Reflexes::open(&f, &svs(&["sv", "en"])).0.all().len()), (m.all(), r.all().len()));
    }
    assert!(backs > 100 && besides > 5, "{backs} {besides}");
}
const SAID: [&str; 7] = ["morning", "news paper", "home to work", "good night now", "con", "öppna jobbet", "morning earlier"];
fn does(r: &Reflexes, said: &str) -> Option<String> { r.fits(said).map(|f| f.reflex.script) }

/// Putting back takes no longer than any other change, however much there is.
#[test]
fn undo_is_quick() {
    let f = Folder::new();
    let (mut m, _) = Memory::open(&f);
    for i in 0..50 { m.keep(&format!("thing {i}"), &format!("{i} {}", "å".repeat(190)), "sv").unwrap(); }
    let (mut r, _) = Reflexes::open(&f, &svs(&["sv", "en"]));
    for i in 0..200 { r.save(&format!("routine number{i}"), "en", &format!("open('{i}')")).unwrap(); }
    let mut times: [Vec<f64>; 2] = Default::default();
    for i in 0..20 {
        let a = m.all()[i * 2].clone();
        m.take_away(&a).unwrap();
        let t = std::time::Instant::now();
        m.put_back(a).unwrap();
        times[0].push(t.elapsed().as_secs_f64() * 1000.0);
        let a = r.remove(&format!("routine-number{i}")).unwrap().unwrap();
        r.save(&format!("routine number{i}"), "en", "open('new')").unwrap();
        let t = std::time::Instant::now();
        assert!(matches!(r.put_back(a).unwrap(), Back::Beside(_)));
        times[1].push(t.elapsed().as_secs_f64() * 1000.0);
    }
    for t in &mut times { t.sort_by(f64::total_cmp); }
    eprintln!("a fact put back among 50: {:.2} ms in the middle, {:.2} at most; a routine beside a newer one among 200: {:.2} ms, {:.2} at most", times[0][10], times[0][19], times[1][10], times[1][19]);
    assert!(times.iter().all(|t| t[10] < 100.0));
}
