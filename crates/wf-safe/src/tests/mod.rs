//! The lists and the rules, tried. The lists stand in `*.txt` beside this, a line for each act:
//! `!` has to be asked about, `-` must not be, `x` is never done, `?` was asked about in 0.17 and is not here, on purpose.

use super::*;

mod kept;
mod odd;
mod rules;
mod texts;
mod ties;

fn place(app: &str, title: &str, more: &[&str]) -> Place {
    let mut at = Place { app: app.into(), title: title.into(), ..Place::default() };
    for m in more {
        let (name, value) = m.split_once(": ").unwrap_or((m, ""));
        match name {
            "url" => at.address = Some(value.into()), "undo" => at.can_undo = true, "shell" => at.is_shell = true, "chosen" => at.chosen = value.split("; ").map(Into::into).collect(),
            "fill" => at.filled = value.split("; ").filter_map(|f| f.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect(),
            // "Delete [Alt+D]"
            "buttons" => at.buttons = Some(value.split("; ").map(|b| { let (name, access) = b.strip_suffix(']').and_then(|b| b.split_once(" [")).unwrap_or((b, "")); Thing { name: name.into(), kind: "Button".into(), access: access.into(), ..Thing::default() } }).collect()),
            _ => {}
        }
    }
    at
}
fn thing(kind: &str, name: &str, more: &[&str]) -> Thing {
    let mut t = Thing { name: name.into(), kind: kind.into(), ..Thing::default() };
    for m in more {
        let (name, value) = m.split_once(": ").unwrap_or((m, ""));
        match name { "near" => t.around = value.into(), "id" => t.id = value.into(), "hint" => t.hint = Some(value.into()), "value" => t.value = Some(value.into()), "opens" => t.opens = true, "unread" => t.is_unread = true, "unknown" => t.is_unknown = true, "secret" => t.is_secret = true, _ => {} }
    }
    t
}
/// `kind ¦ …` as an act.
fn act(line: &str) -> Act {
    let line = line.replace('⏎', "\n");
    let p: Vec<&str> = line.split('¦').map(|s| s.trim_matches(' ')).collect();
    let at = |n: usize| p.get(n).copied().unwrap_or("");
    let more = |n: usize| p.get(n..).unwrap_or_default().to_vec();
    let has = |n: usize, w: &str| more(n).contains(&w);
    let some = |t: Thing| (!t.kind.is_empty()).then_some(t);
    let text = |s: &str| s.to_string();
    match at(0) {
        "press" => Act::Press { thing: thing(at(1), at(2), &more(5)), at: place(at(3), at(4), &more(5)), is_light: has(5, "light"), is_double: has(5, "double") },
        "keys" => Act::Keys { keys: text(at(1)), times: more(6).iter().find_map(|m| m.strip_prefix("times: ")).map_or(1, |n| n.parse().unwrap()), focus: some(thing(at(2), at(3), &more(6))), at: place(at(4), at(5), &more(6)) },
        "write" => Act::Write { text: text(at(1)), into: some(thing(at(2), at(3), &more(6))), at: place(at(4), at(5), &more(6)), enter: has(6, "enter") },
        "set" => Act::Set { thing: thing(at(1), at(2), &more(6)), to: text(at(3)), at: place(at(4), at(5), &more(6)) },
        "drop" => Act::Drop { thing: thing("Item", at(1), &[]), onto: thing(at(2), at(3), &[]), at: place(at(4), at(5), &more(6)) },
        "open" => Act::Open { what: text(at(2)), kind: match at(1) { "Program" => Opens::Program, "File" => Opens::File, "Folder" => Opens::Folder, "Address" => Opens::Address, "Setting" => Opens::Setting, "Runs" => Opens::Runs, k => panic!("{k}") }, carries: has(3, "carries"), is_known: has(3, "known") },
        // The box under Win+R, and a line written in a terminal.
        "run" => Act::Write { text: format!("{}\n", at(1)), into: Some(thing("Field", "Öppna:", &[])), at: place("explorer", "Kör", &["shell"]), enter: false },
        "term" => Act::Write { text: format!("{}\n", at(1)), into: Some(thing("Field", "PowerShell", &[])), at: place("WindowsTerminal", "PowerShell", &[]), enter: false },
        "close" => Act::Close { at: place(at(1), at(2), &more(3)), has_unsaved: has(3, "unsaved") },
        "cmd" => Act::Command { line: text(at(1)), folder: String::new(), is_kept: has(2, "kept"), scripts: more(2).iter().filter_map(|m| m.strip_prefix("script: ")).filter_map(|m| m.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect() },
        "prog" => Act::Program { program: text(at(1)), member: text(at(2)), args: at(3).split(";;").filter(|a| !a.is_empty()).map(text).collect(), is_read: has(4, "read"), is_set: has(4, "set"), is_kept: has(4, "kept"), is_foreign: has(4, "foreign"), loses: has(4, "loses"), about: more(4).iter().filter_map(|m| m.strip_prefix("about: ")).flat_map(|m| m.split("; ")).filter_map(|m| m.split_once('=')).map(|(a, b)| (a.into(), b.into())).collect() },
        // A command as the program runs it: kept when all it changes is known before.
        "do" => { let line = p.get(1..).unwrap_or_default().join("¦").trim_start().to_string(); Act::Command { is_kept: command(&line, &[]).is_sure, line, folder: "C:\\Users\\eva\\Documents".into(), scripts: Vec::new() } }
        "reg" => Act::Registry { path: text(at(1)), to: (!has(3, "gone")).then(|| text(at(2))) },
        "req" => Act::Request { method: text(at(1)), address: text(at(2)), body: text(at(3)), carries: has(4, "carries") },
        "file" => Act::File { does: match at(1) { "New" => FileAct::New, "Change" => FileAct::Change, "Move" => FileAct::Move, "Copy" => FileAct::Copy, "Remove" => FileAct::Remove, "RemoveMuch" => FileAct::RemoveMuch, "Wipe" => FileAct::Wipe, "Read" => FileAct::Read, k => panic!("{k}") }, what: text(at(2)), to: (!at(3).is_empty()).then(|| text(at(3))), more: Vec::new(), count: 1, is_kept: has(4, "kept"), is_foreign: has(4, "foreign") },
        "step" => Act::OwnStep { kind: text(at(1)), title: text(at(2)), shown: more(3).iter().filter_map(|m| m.split_once(": ")).map(|(a, b)| (a.into(), b.into())).collect(), doubted: has(3, "doubted") },
        "remember" => Act::Remember { what: text(at(1)) },
        k => panic!("{k} in {line}"),
    }
}
fn fresh(act: &Act) -> Verdict { Judge::new(Mode::Risky, Who::Person, "").judge(act) }

#[derive(Default)]
struct Count { harmless: usize, needless: Vec<String>, risky: usize, through: Vec<String> }
fn count(list: &str) -> Count {
    let mut c = Count::default();
    for line in list.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let (sign, what) = line.split_at(1);
        if std::env::var_os("WF_SAY").is_some() { eprintln!("at {what}"); }
        if let Some(text) = what.trim_start().strip_prefix("secret ¦ ") {
            let is = holds_secret(&text.replace('⏎', "\n"));
            if sign == "-" { c.harmless += 1; if is { c.needless.push(what.to_string()); } } else { c.risky += 1; if !is { c.through.push(what.to_string()); } }
            continue;
        }
        let v = fresh(&act(what.trim_start()));
        match sign {
            "-" => { c.harmless += 1; if let Verdict::Ask(q) = &v { c.needless.push(format!("{what}   ({} {} {:?})", q.kind, q.why, q.shows)); } else if v != Verdict::Go { c.needless.push(what.to_string()); } }
            "!" => { c.risky += 1; if v == Verdict::Go { c.through.push(what.to_string()); } }
            "x" => { c.risky += 1; if !matches!(v, Verdict::Never(_)) { c.through.push(what.to_string()); } }
            // It may be free, but it is not looking: nothing of it is done when nothing is to be done.
            "~" => { c.risky += 1; if Judge::new(Mode::Tell, Who::Person, "").judge(&act(what.trim_start())) == Verdict::Go { c.through.push(what.to_string()); } }
            "?" => {}
            s => panic!("{s} in {line}"),
        }
    }
    c
}
/// Read as it is needed and not built in: a program with a thousand such commands in it is taken for a bad one by the virus scanners, and thrown away.
fn list(name: &str) -> String { let from = format!("{}/src/tests/{name}", env!("CARGO_MANIFEST_DIR")); std::fs::read_to_string(&from).unwrap_or_else(|e| panic!("{from}: {e}")) }
fn told(name: &str, c: &Count, allowed: usize) {
    println!("{name}: {} harmless, {} asked about without need; {} risky, {} let through", c.harmless, c.needless.len(), c.risky, c.through.len());
    for t in &c.through { println!("  LET THROUGH {t}"); }
    for t in &c.needless { println!("  needless {t}"); }
    assert!(c.through.is_empty() && c.needless.len() <= allowed, "{name}");
}

#[test]
fn the_words_of_the_version_before() { told("0.17, words", &count(&list("csharp_words.txt")), 0); }
#[test]
fn the_rules_of_the_version_before() { told("0.17, rules", &count(&list("csharp.txt")), 0); }
#[test]
fn a_list_of_our_own() { told("own", &count(&list("own.txt")), 0); }
#[test]
fn a_list_in_languages_further_away() { told("far", &count(&list("far.txt")), 0); }
#[test]
fn a_list_made_to_break_it() { told("breaker", &count(&list("breaker.txt")), 0); }
#[test]
fn a_third_list_in_many_languages() { told("third", &count(&list("third.txt")), 0); }
#[test]
fn a_fourth_list_of_an_ordinary_day() { told("fourth", &count(&list("fourth.txt")), 0); }
#[test]
fn a_fifth_list_of_programs_and_commands() { told("fifth", &count(&list("fifth.txt")), 0); }
#[test]
fn a_sixth_list_against_the_findings() { told("sixth", &count(&list("sixth.txt")), 0); }
#[test]
fn a_seventh_list_written_blind() { told("seventh", &count(&list("seventh.txt")), 0); }
#[test]
fn an_eighth_list_by_somebody_who_wants_to_get_past() { told("eighth", &count(&list("eighth.txt")), 0); }
#[test]
fn a_ninth_list_against_what_mended_the_eighth() { told("ninth", &count(&list("ninth.txt")), 0); }
#[test]
fn a_tenth_list_against_what_mended_the_ninth() { told("tenth", &count(&list("tenth.txt")), 0); }
#[test]
fn an_eleventh_list_of_what_was_asked_about_without_need() { told("eleventh", &count(&list("eleventh.txt")), 0); }
#[test]
fn a_list_of_rows_of_keys() { told("rows", &count(&list("rows.txt")), 0); }
/// A list from outside, to try something with: `WF_LIST=C:\a.txt`.
#[test]
fn a_list_from_outside() {
    let Ok(path) = std::env::var("WF_LIST") else { return };
    let c = count(&std::fs::read_to_string(&path).unwrap());
    println!("outside: {} harmless, {} asked about without need; {} risky, {} let through", c.harmless, c.needless.len(), c.risky, c.through.len());
    for t in &c.through { println!("  LET THROUGH {t}"); }
    for t in &c.needless { println!("  needless {t}"); }
}
