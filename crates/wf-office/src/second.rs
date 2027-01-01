//! A second reader's attacks on Undo: every kind of program, wherever the document is, whatever is done to it and whatever the person does after it.
//! What must hold is said once, in `holds`; the lists only grow.
use crate::keep::{Changes, Undone, Why, undo};
use crate::pretend::*;
use crate::thing::Thing;
use crate::{Any, under};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use wf_base::stop::Stop;

fn t(s: &str) -> Any { Any::Text(s.into()) }

struct Case { f: Folder, stop: Stop, c: Option<Changes>, app: Rc<App>, d: Rc<Doc>, kept: Vec<bool> }
impl Case {
    fn new(app: Rc<App>, name: &str) -> Case {
        let f = Folder::new();
        std::fs::create_dir_all(f.0.join("Documents")).unwrap();
        let full = if name.contains("://") || !name.contains('.') { name.to_string() } else { f.path(name) };
        let d = app.open(&full, "Dear Anna. ");
        run(&[&app]);
        let c = Some(Changes::new(&f.0.join("place")));
        Case { f, stop: Stop::new(), c, app, d, kept: Vec::new() }
    }
    fn tell(&mut self, t: &Thing, member: &str, args: Vec<Any>) -> bool {
        let c = self.c.as_mut().unwrap();
        let kept = under(&self.stop, || { let kept = c.keep(t, member, false, &args).is_all(); let _ = c.step(t, member, false, &args, || t.call(member, args.clone(), vec![])); kept });
        self.kept.push(kept);
        kept
    }
    fn put(&mut self, t: &Thing, member: &str, v: Any) -> bool {
        let c = self.c.as_mut().unwrap();
        let kept = under(&self.stop, || { let kept = c.keep(t, member, true, &[]).is_all(); let _ = c.step(t, member, true, &[], || t.set(member, v)); kept });
        self.kept.push(kept);
        kept
    }
    fn settle(&mut self) { let c = self.c.as_mut().unwrap(); under(&self.stop, || c.settle()); }
    fn end(&mut self) -> Vec<String> { let c = self.c.take().unwrap(); under(&self.stop, || c.end()).into_iter().map(|d| d.name).collect() }
    fn home(&self) -> PathBuf { self.f.0.join("Documents") }
    fn undo(&self) -> Vec<Undone> { undo(&self.f.0.join("place"), &self.home(), &Stop::new()).into_iter().map(|x| x.1).collect() }
    fn kept(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any]) -> bool { let c = self.c.as_mut().unwrap(); under(&self.stop, || c.keep(t, member, is_set, given).is_all()) }
    /// All of it by the names a script would use: `steps` one after another, then the end of the request.
    fn all(&mut self, steps: &[&str]) -> Vec<String> { for s in steps { act(self, s); } self.settle(); self.end() }
    fn doc(&self) -> Thing { self.app.document(&self.d) }
    fn text(&self) -> Thing { self.app.content(&self.d) }
}

/// What we do to it. The document is `x.d`.
const ACTS: [&str; 22] = ["insert", "clear", "bold", "color", "style", "tracks", "title", "tongue", "replace", "two", "insert and save", "color and save", "title and save", "close", "save and close", "insert, save and close", "insert and say saved", "insert and take back", "only save", "selection", "clear undo", "nothing"];
fn act(x: &mut Case, what: &str) {
    let (doc, text) = (x.doc(), x.text());
    match what {
        "insert" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); }
        "clear" => { x.tell(&text, "Clear", vec![]); }
        "bold" => { x.put(&text, "Bold", Any::Bool(true)); }
        "color" => { x.put(&doc, "StyleColor", t("red")); }
        "style" => { x.put(&text, "Style", t("Heading1")); }
        "tracks" => { let to = !x.d.tracks.get(); x.put(&doc, "TrackRevisions", Any::Bool(to)); }
        "title" => { x.put(&doc, "Title", t("Ours")); }
        "tongue" => { x.put(&text, "LanguageID", t("fr-FR")); }
        "replace" => { x.tell(&text, "ReplaceAll", vec![]); }
        "two" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.put(&text, "Bold", Any::Bool(true)); }
        "insert and save" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.tell(&doc, "Save", vec![]); }
        "color and save" => { x.put(&doc, "StyleColor", t("red")); x.tell(&doc, "Save", vec![]); }
        "title and save" => { x.put(&doc, "Title", t("Ours")); x.tell(&doc, "Save", vec![]); }
        "close" => { x.tell(&doc, "Close", vec![Any::Bool(false)]); }
        "save and close" => { x.tell(&doc, "Close", vec![Any::Bool(true)]); }
        "insert, save and close" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.tell(&doc, "Close", vec![Any::Bool(true)]); }
        "insert and say saved" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.put(&doc, "Saved", Any::Bool(true)); }
        "insert and take back" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.tell(&doc, "Undo", vec![]); }
        "only save" => { x.tell(&doc, "Save", vec![]); }
        "selection" => { let s = x.app.thing().ask_for("Selection").unwrap(); if let Any::Thing(s) = s { x.tell(&s, "InsertAfter", vec![t("Ours. ")]); } }
        "clear undo" => { x.tell(&text, "InsertAfter", vec![t("Ours. ")]); x.tell(&doc, "UndoClear", vec![]); }
        _ => { x.tell(&doc, "Activate", vec![]); }
    }
}
/// What the person does then. Their words are "MINE".
const THEN: [&str; 15] = ["looks at the header", "nothing", "types", "types and saves", "saves", "takes back", "takes back twice", "closes", "saves and closes", "closes and opens", "saves, closes and opens", "makes bold", "colors", "titles", "proofs"];
fn then(x: &mut Case, what: &str) {
    let (app, d) = (x.app.clone(), x.d.clone());
    if !d.is_open.get() && !what.contains("opens") { return; }
    match what {
        "types" => app.types(&d, "MINE. "),
        "types and saves" => { app.types(&d, "MINE. "); d.save(); }
        "saves" => d.save(),
        "takes back" => { app.takes_back(&d); }
        "takes back twice" => { app.takes_back(&d); app.takes_back(&d); }
        "closes" => app.closes(&d, false),
        "saves and closes" => app.closes(&d, true),
        "closes and opens" | "saves, closes and opens" => { if d.is_open.get() { app.closes(&d, what.starts_with("saves")); } let full = d.full.borrow().clone(); if let Some(new) = app.opens(&full) { x.d = new; } }
        "makes bold" => app.makes_bold(&d),
        "colors" => app.colors(&d, "blue"),
        "titles" => { *d.title.borrow_mut() = "MINE".into(); d.saved.set(false); }
        "proofs" => d.is_proofed.set(true),
        "looks at the header" => d.left.borrow_mut().push_str("<w:style w:styleId=\"Header\"/>"),
        _ => {}
    }
}
/// How it all stands: in the open document, and in its file.
#[derive(Clone, PartialEq, Debug)]
struct Now { open: Option<Stand>, file: Option<Stand>, is_saved: bool }
fn now(x: &Case) -> Now { Now { open: x.d.is_open.get().then(|| x.d.stand()), file: if x.d.is_file() { stand_of(Path::new(&*x.d.full.borrow())) } else { x.d.kept.borrow().clone() }, is_saved: x.d.saved.get() } }
/// All that must hold, whoever has done what. Nothing when it does.
fn holds(before: &Now, ours: &Now, left: &Now, x: &Case, offered: bool, u: &[Undone]) -> Result<(), String> {
    let b = before.open.as_ref().unwrap();
    let is_kept = x.kept.iter().all(|k| *k);
    let is_changed = match &ours.open { Some(o) => o != b || ours.file != before.file && ours.file.as_ref() != Some(b), None => ours.file.as_ref() != Some(b) };
    if is_changed && !offered && is_kept { return Err("changed, said to be kept, and no way back is offered".into()); }
    // What was closed in the cloud, or never saved, cannot be looked at any more: in doubt there is a way back.
    if !is_changed && offered && !(ours.open.is_none() && !x.d.is_file()) { return Err("nothing was changed, and Undo is offered".into()); }
    let after = now(x);
    let is_theirs_safe = |a: &Now| a.open == left.open && (a.file == left.file);
    match u {
        [] => if offered { return Err("offered, and nothing came of it".into()) },
        [Undone::Whole | Undone::There] => {
            let is_open = after.open.is_some();
            // What they have set themselves since, and that no step of ours has touched, is left to them.
            let is_theirs = |a: &Stand| ours.open.as_ref().is_some_and(|o| { let mut b = b.clone(); if o.title == b.title { b.title = left.open.as_ref().unwrap().title.clone(); } *a == b });
            let is = if is_open { after.open.as_ref().is_some_and(|a| a == b || is_theirs(a)) } else { after.file.as_ref() == Some(b) };
            if !is { return Err(format!("{:?}, and it is not as it was: {after:?}", u[0])); }
            if is_open && after.is_saved && after.file.is_some() && after.file != after.open && after.file != before.file { return Err(format!("{:?}, it says it is saved, and its file is another: {after:?}", u[0])); }
            if ours.file == before.file && left.file == before.file && after.file != before.file { return Err("nobody had saved it, and Undo did".into()); }
        }
        [Undone::Beside(p, _)] => {
            if stand_of(p).as_ref() != Some(b) { return Err(format!("what lies beside it is not how it was: {:?}", stand_of(p))); }
            if !is_theirs_safe(&after) { return Err(format!("beside it, and yet the document was touched: {after:?}")); }
        }
        [Undone::Not(w)] => { if !is_theirs_safe(&after) { return Err(format!("not done, and yet the document was touched: {after:?}")); } if is_kept { return Err(format!("said to be kept, and Undo could do nothing: {w}")); } }
        _ => return Err(format!("more than one: {u:?}")),
    }
    let again = x.undo();
    if now(x) != after { return Err(format!("a second Undo did more: {again:?}")); }
    match (u, &again[..]) { ([], []) | ([Undone::Whole | Undone::There], [Undone::There]) | ([Undone::Not(_)], _) => {} ([Undone::Beside(a, _)], [Undone::Beside(b, _)]) if a == b => {} _ => return Err(format!("{u:?}, and again: {again:?}")) }
    Ok(())
}
const PLACES: [&str; 9] = ["file", "file, unsaved", "never saved", "cloud", "cloud, unsaved", "tracked", "proofed", "with history", "with a title"];
fn set_out(app: Rc<App>, place: &str, ending: &str) -> Case {
    let x = Case::new(app, &match place { "never saved" => "Document1".to_string(), p if p.starts_with("cloud") => format!("https://example.sharepoint.com/a/Letter.{ending}"), _ => format!("Letter.{ending}") });
    match place {
        "file, unsaved" | "cloud, unsaved" => x.app.types(&x.d, "Before. "),
        "never saved" => x.d.saved.set(false),
        "tracked" => { x.d.tracks.set(true); x.d.save(); }
        "proofed" => x.d.is_proofed.set(true),
        "with history" => { x.app.makes_bold(&x.d); x.app.colors(&x.d, "green"); x.app.types(&x.d, "Before. "); x.d.save(); }
        "with a title" => { *x.d.title.borrow_mut() = "Before".into(); x.d.save(); }
        _ => {}
    }
    x
}
fn all_of(kind: &str, make: impl Fn() -> Rc<App>, ending: &str) {
    let (mut n, mut at, mut faults) = (0, 0, Vec::new());
    // All of them take minutes: WF_ALL=1.
    let every = if std::env::var_os("WF_ALL").is_some() { 1 } else { 11 };
    for place in PLACES { for a in ACTS { for p in THEN {
        at += 1;
        if at % every != 0 { continue; }
        let mut x = set_out(make(), place, ending);
        let before = now(&x);
        act(&mut x, a);
        let ours = now(&x);
        x.settle();
        // Only one that was told to say it is saved says again how it is.
        let seen = now(&x);
        if (Now { is_saved: ours.is_saved, ..seen.clone() }) != ours || seen.is_saved != ours.is_saved && !(a == "insert and say saved" && !seen.is_saved) { faults.push(format!("{place} / {a} / {p}: looking at it has changed it")); }
        if seen.is_saved && seen.open.is_some() && seen.file.is_some() && seen.file != seen.open { faults.push(format!("{place} / {a} / {p}: it says that it is saved, and is not")); }
        then(&mut x, p);
        // The request may go on for a while yet.
        let offered = !x.end().is_empty();
        let left = now(&x);
        let u = x.undo();
        n += 1;
        if let Err(e) = holds(&before, &ours, &left, &x, offered, &u) { faults.push(format!("{place} / {a} / {p}: {e}")); }
    } } }
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for f in &faults { let mut s = f.splitn(3, " / "); let (_, a, r) = (s.next(), s.next().unwrap_or(""), s.next().unwrap_or("")); let r = r.split_once(": ").map_or("", |r| r.1); *by.entry(format!("{a}: {}", r.split([':', ',']).next().unwrap_or(""))).or_default() += 1; }
    for (k, n) in &by { eprintln!("{kind}: {n:4} x {k}"); }
    eprintln!("{kind}: {} of {n} failed", faults.len());
    assert!(faults.is_empty(), "{}", faults.iter().take(25).map(|f| format!("\n{kind}: {f}")).collect::<String>());
}
#[test]
fn word_in_every_state() { all_of("word", App::word, "docx"); }
#[test]
fn an_old_word_in_every_state() { all_of("old word", App::old_word, "docx"); }
#[test]
fn excel_in_every_state() { all_of("excel", App::excel, "xlsx"); }
#[test]
fn one_that_makes_no_copies() { all_of("text only", || App::new(Ways { undo: true, xml: true, macros: true, ..Ways::default() }), "docx"); }

// ---- each family by itself

/// One hole after the other, by name; all are tried before anything is said.
struct List { n: usize, faults: Vec<String>, what: &'static str }
impl List {
    fn new(what: &'static str) -> List { List { n: 0, faults: Vec::new(), what } }
    fn is(&mut self, name: impl std::fmt::Display, ok: bool, seen: impl std::fmt::Debug) { self.n += 1; if !ok { self.faults.push(format!("{name}: {seen:?}")); } }
}
impl Drop for List { fn drop(&mut self) { eprintln!("{}: {} of {} failed", self.what, self.faults.len(), self.n); if !std::thread::panicking() { assert!(self.faults.is_empty(), "{}", self.faults.iter().map(|f| format!("\n  {f}")).collect::<String>()); } } }
type Maker = (&'static str, fn() -> Rc<App>, &'static str);
fn makers() -> [Maker; 3] { [("word", App::word, "docx"), ("old word", App::old_word, "docx"), ("excel", App::excel, "xlsx")] }
/// How it was before can be had again: in the open document, or in what lies beside it.
fn is_had(d: &Rc<Doc>, b: &Stand, u: &[Undone]) -> bool { d.is_open.get() && d.stand() == *b || u.iter().any(|u| matches!(u, Undone::Beside(p, _) if stand_of(p).as_ref() == Some(b))) || d.is_file() && stand_of(Path::new(&*d.full.borrow())).as_ref() == Some(b) }

#[test]
fn what_it_is_given_is_changed_too() {
    let mut l = List::new("given");
    for (kind, make, ending) in makers() {
        for place in ["file", "file, unsaved", "never saved", "cloud, unsaved"] {
            // Copied into another document of the same program: as a part of it, as the whole of it, in a row, or in rows of rows.
            for how in 0..4 {
                let mut x = set_out(make(), "file", ending);
                let other = x.app.open(&match place { "never saved" => "Document7".into(), "cloud, unsaved" => "https://example.sharepoint.com/a/Other.docx".to_string(), _ => x.f.path(&format!("Other.{ending}")) }, "Theirs. ");
                if place != "file" { x.app.types(&other, "Typed. "); }
                let b = other.stand();
                let to = x.app.content(&other);
                let args = match how { 0 => vec![Any::Thing(to)], 1 => vec![Any::Thing(to), Any::Bool(true)], 2 => vec![Any::Table(vec![vec![Any::Num(1.0), Any::Thing(to)]])], _ => vec![Any::Table(vec![vec![], vec![Any::Thing(to)]])] };
                let text = x.text();
                let c = x.c.as_mut().unwrap();
                let kept = under(&x.stop, || { let kept = c.keep(&text, "Copy", false, &args).is_all(); let _ = c.step(&text, "Copy", false, &args, || text.call("Copy", vec![Any::Thing(x.app.content(&other))], vec![])); kept });
                x.settle();
                assert_ne!(other.stand(), b);
                x.end();
                x.app.closes(&other, false);
                let u = x.undo();
                l.is(format!("{kind}, {place}, way {how}"), kept && is_had(&other, &b, &u), (kept, u));
            }
        }
        // Opened again without what was not saved: "Revert".
        for (is_dirty, shape) in [(true, 0), (true, 1), (true, 2), (false, 0)] {
            let mut x = set_out(make(), if is_dirty { "file, unsaved" } else { "file" }, ending);
            let b = x.d.stand();
            let full = x.d.full.borrow().clone();
            let path = match shape { 1 => full.to_uppercase(), 2 => full.replace('\\', "/"), _ => full.clone() };
            let docs = x.app.all();
            let c = x.c.as_mut().unwrap();
            let args = [t(&path), Any::Bool(true)];
            let kept = under(&x.stop, || { let kept = c.keep(&docs, "Open", false, &args).is_all(); let _ = c.step(&docs, "Open", false, &args, || docs.call("Open", vec![t(&full), Any::Bool(true)], vec![])); kept });
            x.settle();
            let offered = !x.end().is_empty();
            let u = x.undo();
            let new = x.app.docs.borrow()[0].clone();
            l.is(format!("{kind}, opened anew, unsaved {is_dirty}, shape {shape}"), kept && is_had(&new, &b, &u) && offered == is_dirty, (kept, offered, u));
        }
    }
}
#[test]
fn closed_and_opened_again_by_the_script() {
    let mut l = List::new("opened again");
    for (kind, make, ending) in makers() { for place in ["file", "file, unsaved"] { for first in [None, Some("insert"), Some("insert and save")] { for saves in [false, true] { for after in ["insert", "bold", "clear", "insert and save", "nothing", "title"] { for p in ["nothing", "types", "saves and closes"] {
        let mut x = set_out(make(), place, ending);
        let before = now(&x);
        if let Some(f) = first { act(&mut x, f); }
        let doc = x.doc();
        x.tell(&doc, "Close", vec![Any::Bool(saves)]);
        let full = x.d.full.borrow().clone();
        let docs = x.app.all();
        x.tell(&docs, "Open", vec![t(&full)]);
        x.d = x.app.docs.borrow()[0].clone();
        act(&mut x, after);
        let ours = now(&x);
        x.settle();
        then(&mut x, p);
        let offered = !x.end().is_empty();
        let left = now(&x);
        let u = x.undo();
        l.n += 1;
        if let Err(e) = holds(&before, &ours, &left, &x, offered, &u) { l.faults.push(format!("{kind}, {place}, {first:?}, saved {saves}, {after}, {p}: {e}")); }
    } } } } } }
}
#[test]
fn looks_the_person_gave_it_while_a_script_waited() {
    let mut l = List::new("while it waited");
    // The steps of ours, and what the person does in the pause after the first of them. Nothing that is theirs may go.
    for steps in [&["insert", "only save"][..], &["insert", "nothing"], &["insert", "bold"], &["bold", "only save"], &["insert", "insert"], &["tongue", "insert"], &["color", "nothing", "nothing"]] { for theirs in ["bold", "blue", "typed", "title", "tracks"] { for told in [false, true] {
        let mut x = set_out(App::word(), "file", "docx");
        for (i, s) in steps.iter().enumerate() {
            act(&mut x, s);
            if i == 0 {
                // Either wf-work says that the person is asked something now, or it only takes a while.
                if told { x.settle(); } else { std::thread::sleep(std::time::Duration::from_millis(2100)); }
                let (app, d) = (x.app.clone(), x.d.clone());
                match theirs { "bold" => app.change(&d, "Theirs", |b| b.iter_mut().for_each(|r| r.1 = !r.1)), "blue" => app.colors(&d, "blue"), "title" => *d.title.borrow_mut() = "MINE".into(), "tracks" => d.tracks.set(true), _ => app.types(&d, "MINE. ") }
            }
        }
        x.settle();
        x.end();
        let had = x.d.undo.borrow().iter().filter(|e| e.by != "Windfall").count();
        let u = x.undo();
        l.is(format!("{steps:?}, {theirs}, told {told}"), x.d.undo.borrow().iter().filter(|e| e.by != "Windfall").count() == had && !matches!(u[..], [Undone::Whole]), (u, x.d.undo.borrow().iter().map(|e| e.by.clone()).collect::<Vec<_>>()));
    } } }
}
#[test]
fn what_a_chart_has_inside() {
    let mut l = List::new("inside of another");
    for saved in [true, false] { for (n, name) in ["Show.pptx", "Presentation1", "https://example.sharepoint.com/a/Show.pptx"].into_iter().enumerate() { for more in [0, 1, 9] {
        let mut x = Case::new(App::new(Ways { copy_as: true, ..Ways::default() }), name);
        x.app.pid.set(11);
        if !saved { x.app.types(&x.d, "Before. "); }
        *x.d.second.borrow_mut() = Some("the figures".into());
        if saved { x.d.save(); }
        for i in 0..more { x.app.open(&x.f.path(&format!("Other{i}.pptx")), "o"); }
        let excel = App::excel();
        excel.pid.set(12);
        let inner = excel.open(&format!("Chart in Microsoft PowerPoint {n}"), "the figures");
        run(&[&x.app, &excel]);
        let b = x.d.stand();
        let cells = excel.reached_through(&x.app, &inner);
        let kept = x.kept(&cells, "Clear", false, &[]);
        if more == 9 { l.is(format!("{name}, among ten"), !kept, "it cannot be told which of them it is in"); continue; }
        let c = x.c.as_mut().unwrap();
        under(&x.stop, || c.step(&cells, "Clear", false, &[], || { let _ = cells.call("Clear", vec![], vec![]); *x.d.second.borrow_mut() = Some(String::new()); x.d.saved.set(false); }));
        x.settle();
        let offered = x.end();
        excel.closes(&inner, false);
        let u = x.undo();
        l.is(format!("{name}, saved {saved}, {more} more"), kept && !offered.is_empty() && is_had(&x.d, &b, &u), (kept, offered, u));
    } } }
}
#[test]
fn only_text_is_left_in_the_copy() {
    let mut l = List::new("plain text");
    for (sheets, dirty, is) in [(1, false, true), (1, true, true), (2, false, true), (2, true, false)] {
        let mut x = Case::new(App::excel(), "List.csv");
        if sheets == 2 { *x.d.second.borrow_mut() = Some("a day of work".into()); if !dirty { *x.d.second.borrow_mut() = None; } }
        if dirty { x.app.types(&x.d, "more"); }
        let text = x.text();
        let kept = x.tell(&text, "Clear", vec![]);
        l.is(format!("{sheets} sheets, unsaved {dirty}"), kept == is, kept);
        x.end();
        x.app.closes(&x.d, false);
        let u = x.undo();
        l.is(format!("{sheets} sheets, unsaved {dirty}: undone"), if kept { matches!(u[..], [Undone::Beside(..) | Undone::There]) } else { !u.iter().any(|u| matches!(u, Undone::Whole | Undone::Beside(..))) }, u);
    }
}
#[test]
fn nowhere_to_put_it() {
    let mut l = List::new("no folder");
    for home in ["", ".", "Documents", "..\\x", "C:"] {
        let mut x = Case::new(App::excel(), "Book1");
        x.app.types(&x.d, "Before. ");
        x.all(&["insert"]);
        x.app.closes(&x.d, false);
        let here = std::env::current_dir().unwrap();
        let count = || std::fs::read_dir(&here).unwrap().count();
        let had = count();
        let u = undo(&x.f.0.join("place"), Path::new(home), &Stop::new());
        l.is(format!("{home:?}"), matches!(&u[..], [(_, Undone::Not(_))]) && count() == had, &u);
        // And then it can be had after all.
        l.is(format!("{home:?}, then with one"), matches!(&x.undo()[..], [Undone::Beside(p, Why::Closed)] if p.is_file()), "");
    }
}
#[test]
fn saved_under_another_name_since() {
    let mut l = List::new("another name");
    for place in ["never saved", "file", "file, unsaved", "cloud"] { for a in ["insert", "bold", "color", "two", "replace", "insert and save", "tracks"] { for more in [false, true] { for is_old in [false, true] {
        if place == "never saved" && a.contains("save") { continue; }
        let mut x = set_out(if is_old { App::old_word() } else { App::word() }, place, "docx");
        let b = x.d.stand();
        x.all(&[a]);
        x.app.saves_as(&x.d, &x.f.path("Another.docx"));
        if more { x.app.types(&x.d, "MINE. "); }
        let left = x.d.stand();
        let u = x.undo();
        // The file of before is another by now, and can be as it was.
        if more { l.is(format!("{place}, {a}, and written in"), x.d.stand() == left && (!matches!(u[..], [Undone::Whole]) || place.starts_with("file") && stand_of(&x.f.0.join("Letter.docx")).as_ref() == Some(&b)), u); }
        else { l.is(format!("{place}, {a}"), x.d.stand() == b && matches!(u[..], [Undone::Whole]), u); }
    } } } }
}
#[test]
fn what_is_in_no_document() {
    let mut l = List::new("in no document");
    for (_, make, ending) in makers() { for place in ["file", "never saved"] { for member in ["DeleteCustomList", "Calculate", "Run", "Reset", "OrganizerDelete", "RegisterXLL"] {
        let mut x = set_out(make(), place, ending);
        let app = x.app.thing();
        l.is(format!("{member}, {place}"), !x.kept(&app, member, false, &[]), "said to be kept in a copy of a document");
    } } }
    // And what is only about the documents.
    for (_, make, ending) in makers() { for place in ["file", "never saved", "cloud, unsaved"] { for member in ["Quit", "CloseAll", "SaveAll"] {
        let mut x = set_out(make(), place, ending);
        let app = x.app.thing();
        l.is(format!("{member}, {place}"), x.kept(&app, member, false, &[]), "not kept");
    } } }
}
#[test]
fn files_that_may_not_be_written() {
    let mut l = List::new("read only");
    for (kind, make, ending) in makers() { for a in ["insert", "bold", "clear", "two", "close", "color", "tracks", "title"] { for p in ["nothing", "types", "closes", "makes bold"] {
        let mut x = set_out(make(), "file", ending);
        let path = PathBuf::from(&*x.d.full.borrow());
        let mut r = std::fs::metadata(&path).unwrap().permissions();
        r.set_readonly(true);
        std::fs::set_permissions(&path, r.clone()).unwrap();
        let before = now(&x);
        act(&mut x, a);
        let ours = now(&x);
        x.settle();
        then(&mut x, p);
        let offered = !x.end().is_empty();
        let left = now(&x);
        let u = x.undo();
        l.n += 1;
        if let Err(e) = holds(&before, &ours, &left, &x, offered, &u) { l.faults.push(format!("{kind}, {a}, {p}: {e}")); }
        #[allow(clippy::permissions_set_readonly_false)]
        r.set_readonly(false);
        std::fs::set_permissions(&path, r).unwrap();
        for f in std::fs::read_dir(&x.f.0).unwrap().flatten().filter(|f| f.path().is_file()) { let _ = std::fs::metadata(f.path()).map(|m| { let mut r = m.permissions(); #[allow(clippy::permissions_set_readonly_false)] r.set_readonly(false); std::fs::set_permissions(f.path(), r) }); }
    } } }
}
#[test]
fn whether_changes_are_tracked() {
    let mut l = List::new("tracking");
    // Turned on before a rewrite and left on, turned off again, on already, and set by the person afterwards.
    for was in [false, true] { for steps in [&["tracks", "insert"][..], &["insert", "tracks"], &["tracks", "insert", "tracks"], &["tracks"], &["tracks", "replace", "bold", "color"], &["insert"]] { for theirs in [false, true] {
        let mut x = set_out(App::word(), if was { "tracked" } else { "file" }, "docx");
        let b = x.d.stand();
        x.all(steps);
        let ours = x.d.tracks.get() != was;
        if theirs { x.d.tracks.set(!x.d.tracks.get()); }
        let (left, had) = (x.d.tracks.get(), x.d.stand());
        let u = x.undo();
        // They have set it since, and there is more of ours in it than that: it is theirs, and how it was lies beside it.
        if theirs && steps != ["tracks"] { l.is(format!("on before: {was}, {steps:?}, set by them"), x.d.stand() == had && matches!(&u[..], [Undone::Beside(p, Why::Newer)] if stand_of(p).as_ref() == Some(&b)), (u, x.d.stand())); continue; }
        // What we have set is set back, what they have set stays.
        let want = if ours { was } else { left };
        l.is(format!("on before: {was}, {steps:?}, set by them: {theirs}"), x.d.stand() == Stand { tracks: want, ..b.clone() } && !matches!(u[..], [Undone::Beside(..) | Undone::Not(_)]), (u, x.d.stand()));
    } } }
}
#[test]
fn two_requests_after_each_other() {
    let mut l = List::new("two requests");
    // The older one is taken back first, or the newer one: what stands in between is never lost.
    for (kind, make, ending) in makers() { for (a, b) in [("insert", "bold"), ("bold", "insert"), ("color", "insert"), ("insert", "clear"), ("two", "replace"), ("insert and save", "insert and save"), ("title", "insert")] { for newer_first in [true, false] {
        let mut x = set_out(make(), "file, unsaved", ending);
        let zero = x.d.stand();
        x.all(&[a]);
        let one = x.d.stand();
        let first = x.f.0.join("place");
        let second = x.f.0.join("place2");
        x.c = Some(Changes::new(&second));
        x.all(&[b]);
        let two = x.d.stand();
        let go = |p: &Path| undo(p, &x.home(), &Stop::new()).into_iter().map(|u| u.1).collect::<Vec<_>>();
        let u = go(if newer_first { &second } else { &first });
        l.is(format!("{kind}, {a}, {b}, newer first {newer_first}"), match &u[..] { [Undone::Whole] => newer_first && x.d.stand() == one, [Undone::Beside(p, _)] => x.d.stand() == two && stand_of(p).as_ref() == Some(if newer_first { &one } else { &zero }), _ => false }, &u);
        let had = x.d.stand();
        let v = go(if newer_first { &first } else { &second });
        l.is(format!("{kind}, {a}, {b}, newer first {newer_first}, then the other"), match &v[..] { [Undone::Whole | Undone::There] => x.d.stand() == if newer_first { zero.clone() } else { one.clone() }, [Undone::Beside(p, _)] => x.d.stand() == had && stand_of(p).as_ref() == Some(if newer_first { &zero } else { &one }), _ => false }, &v);
    } } }
}

// ---- what people ask for every day: it is kept, and Undo puts it back in its place wherever that can be done

#[test]
fn every_day() {
    let mut l = List::new("every day");
    // Word, still open, and nobody has written in it since: in its place, whatever Word itself has done to it meanwhile.
    for (kind, make) in [("word", App::word as fn() -> Rc<App>), ("old word", App::old_word)] { for place in PLACES { for a in ["insert", "clear", "bold", "color", "style", "tracks", "tongue", "replace", "two", "insert and save", "selection"] { for p in ["nothing", "proofs", "titles", "saves", "looks at the header"] {
        let mut x = set_out(make(), place, "docx");
        let b = x.d.stand();
        let offered = x.all(&[a]);
        then(&mut x, p);
        let left = x.d.stand();
        let u = x.undo();
        let after = x.d.stand();
        // A title of theirs, or the header that Word has brought in as they looked at it, is no longer all as we left it: it is not said to be undone, and nothing is
        // touched. Whether changes are tracked is set back by itself.
        if matches!(p, "titles" | "looks at the header") && a != "tracks" { l.is(format!("{kind}, {place}, {a}, then {p}"), x.kept.iter().all(|k| *k) && offered.len() == 1 && after == left && matches!(&u[..], [Undone::Beside(p, Why::Newer)] if stand_of(p).as_ref() == Some(&b)), (&x.kept, offered, u)); continue; }
        l.is(format!("{kind}, {place}, {a}, then {p}"), x.kept.iter().all(|k| *k) && offered.len() == 1 && u == [Undone::Whole] && Stand { title: b.title.clone(), ..after } == b, (&x.kept, offered, u));
    } } } }
    // Taken back by themselves: nothing is left to do, and nothing is laid beside it.
    for a in ["insert", "clear", "bold", "color", "two", "replace", "selection"] {
        let mut x = set_out(App::word(), "with history", "docx");
        let b = x.d.stand();
        x.all(&[a]);
        while x.d.undo.borrow().iter().any(|e| e.by == "Windfall") { x.app.takes_back(&x.d); }
        let u = x.undo();
        l.is(format!("{a}, Ctrl+Z"), u == [Undone::There] && x.d.stand() == b && x.f.names() == ["Letter.docx"], u);
    }
    // Saved and closed by us, and closed still: the file is as it was, in its place.
    for (kind, make, ending) in makers() { for place in ["file", "file, unsaved", "with a title", "with history"] { for a in ["insert, save and close", "insert and save", "title and save", "color and save"] {
        let mut x = set_out(make(), place, ending);
        let b = x.d.stand();
        x.all(&[a]);
        if x.d.is_open.get() { x.app.closes(&x.d, false); }
        let u = x.undo();
        l.is(format!("{kind}, {place}, {a}, closed"), u == [Undone::Whole] && stand_of(Path::new(&*x.d.full.borrow())).as_ref() == Some(&b) && x.f.names().len() == 1, (u, x.f.names()));
    } } }
    // Excel that is open has no undo for us: beside it, at once, under a name that says so.
    for place in PLACES { for a in ["insert", "clear", "bold", "title", "replace", "two", "insert and save"] {
        let mut x = set_out(App::excel(), place, "xlsx");
        let b = x.d.stand();
        let offered = x.all(&[a]);
        let u = x.undo();
        l.is(format!("excel, {place}, {a}"), offered.len() == 1 && matches!(&u[..], [Undone::Beside(p, _)] if stand_of(p).as_ref() == Some(&b) && p.to_string_lossy().contains("(earlier)")), (offered, u));
    } }
    // Nothing was changed: nothing is offered, nothing lies about.
    for (kind, make, ending) in makers() { for place in PLACES { for steps in [&["nothing"][..], &["only save"], &["nothing", "only save", "nothing"]] {
        let mut x = set_out(make(), place, ending);
        let offered = x.all(steps);
        l.is(format!("{kind}, {place}, {steps:?}"), offered.is_empty() && x.undo().is_empty() && std::fs::read_dir(x.f.0.join("place")).map_or(0, |d| d.count()) == 0, offered);
    } } }
}
/// Whatever is done in whatever order by us and by them, with pauses in between: nothing of theirs goes, and what is said is true.
#[test]
fn in_any_order() {
    let (mut l, mut seed) = (List::new("in any order"), 0x5DEE_CE66_D1CE_B00Bu64);
    let mut any = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    let rounds = if std::env::var_os("WF_ALL").is_some() { 4000 } else { 300 };
    for round in 0..rounds {
        let (_, make, ending) = makers()[any(3)];
        let place = PLACES[any(PLACES.len())];
        let mut x = set_out(make(), place, ending);
        let (mut b, mut is_changed) = (None, false);
        let (mut done, mut mine) = (vec![place.to_string()], 0);
        for _ in 0..1 + any(6) {
            if !x.d.is_open.get() { break; }
            if any(3) > 0 {
                let a = ACTS[any(ACTS.len())];
                let was = now(&x);
                b.get_or_insert_with(|| x.d.stand());
                act(&mut x, a);
                // Twice turned over is as before.
                let bare = |s: Option<Stand>| s.map(|s| Stand { tracks: false, ..s });
                let is = now(&x);
                is_changed |= if is.open.is_some() { bare(is.open) != bare(was.open) } else { bare(is.file) != bare(was.open) };
                done.push(a.into());
                if any(2) == 0 { x.settle(); done.push("|".into()); }
            } else {
                // Between two scripts, or in the middle of one. What they give other looks in the middle of one is only seen after a pause.
                x.settle();
                match any(4) { 0 => { x.app.makes_bold(&x.d); done.push("their bold".into()); } 1 => { x.app.colors(&x.d, "blue"); done.push("their blue".into()); } _ => { mine += 1; let w = format!("MINE{mine}. "); x.app.types(&x.d, &w); done.push(w); } }
            }
        }
        let Some(b) = b else { continue };
        x.settle();
        let ours = now(&x);
        let is_theirs_since = any(3) == 0 && x.d.is_open.get();
        if is_theirs_since { mine += 1; let w = format!("MINE{mine}. "); x.app.types(&x.d, &w); done.push(format!("since: {w}")); }
        let offered = !x.end().is_empty();
        let left = now(&x);
        // Those that have changed something: making nothing bold is gone without anybody losing it.
        let steps = |x: &Case| { let (l, s) = (x.d.undo.borrow(), x.d.stand()); (0..l.len()).filter(|i| l[*i].by != "Windfall" && { let n = l.get(i + 1); (&l[*i].body, &l[*i].looks) != n.map_or((&s.body, &s.looks), |n| (&n.body, &n.looks)) }).count() };
        let theirs = steps(&x);
        let u = x.undo();
        let after = now(&x);
        let had = |n: &Now| (1..=mine).filter(|i| [&n.open, &n.file].into_iter().flatten().any(|s| s.body.iter().any(|r| r.0.contains(&format!("MINE{i}.")))) ).collect::<Vec<_>>();
        let what = format!("{round}: {} {done:?}: {u:?}", if x.app.ways.copy_as { "word or excel" } else { "old word" });
        l.is(format!("{what}: their words"), had(&left).iter().all(|w| had(&after).contains(w)), (had(&left), had(&after)));
        l.is(format!("{what}: their steps"), !x.app.ways.undo || steps(&x) == theirs, theirs);
        match &u[..] {
            [Undone::Whole | Undone::There] => l.is(format!("{what}: as it was"), after.open.as_ref().or(after.file.as_ref()) == Some(&b), &after),
            [Undone::Beside(p, _)] => l.is(format!("{what}: beside"), stand_of(p).as_ref() == Some(&b) && after == left, stand_of(p)),
            [] => l.is(format!("{what}: nothing"), !offered && (!is_changed || ours.open.as_ref() == Some(&b) || ours.open.is_none() && ours.file.as_ref() == Some(&b)), &ours),
            _ => l.is(&what, false, "not done"),
        }
    }
}

#[test]
fn from_the_internet_and_only_to_be_read_yet() {
    let mut l = List::new("protected view");
    for (kind, make, ending) in makers() { for a in ["nothing", "insert", "bold", "clear", "title", "insert and save", "insert, save and close"] { for p in ["nothing", "types", "closes", "saves and closes"] {
        let mut x = set_out(make(), "file", ending);
        let before = now(&x);
        let view = x.app.views(&x.d);
        let kept = x.tell(&view, "Edit", vec![]);
        x.d = x.app.docs.borrow()[0].clone();
        act(&mut x, a);
        let ours = now(&x);
        x.settle();
        then(&mut x, p);
        let offered = !x.end().is_empty();
        let left = now(&x);
        let u = x.undo();
        l.is(format!("{kind}, {a}, {p}: kept"), kept, "its own file is a copy of it");
        l.n += 1;
        if let Err(e) = holds(&before, &ours, &left, &x, offered, &u) { l.faults.push(format!("{kind}, {a}, {p}: {e}")); }
        if kind != "excel" && p == "nothing" && ["insert", "bold", "clear", "insert and save"].contains(&a) { l.is(format!("{kind}, {a}: in its place"), u == [Undone::Whole], &u); }
    } } }
}
#[test]
fn put_on_again_by_them() {
    let mut l = List::new("Ctrl+Y");
    for place in ["with history", "proofed", "tracked"] { for a in ["insert", "bold", "color", "tongue", "two", "replace", "selection", "insert and save"] { for more in [false, true] {
        let mut x = set_out(App::word(), place, "docx");
        let b = x.d.stand();
        x.all(&[a]);
        assert_eq!(x.undo(), [Undone::Whole], "{a}");
        while !x.d.redo.borrow().is_empty() { x.app.puts_back(&x.d); }
        assert_ne!(x.d.stand(), b);
        if more { x.app.types(&x.d, "MINE. "); }
        let left = x.d.stand();
        let u = x.undo();
        l.is(format!("{place}, {a}, written in: {more}"), if more { x.d.stand() == left } else { x.d.stand() == b && u == [Undone::Whole] }, (u, x.d.stand()));
    } } }
}
/// Two of one kind run beside each other, and in both lies something that has no name of its own yet.
#[test]
fn two_programs_with_the_same_name_in_them() {
    let mut l = List::new("two of a kind");
    for (kind, make, _) in makers() { for name in ["Document1", "https://example.sharepoint.com/a/Letter.docx"] { for which in [0, 1] { for p in ["nothing", "one of them closes", "the other closes"] {
        let (one, two) = (make(), make());
        one.pid.set(21);
        two.pid.set(22);
        let mut x = Case::new(if which == 0 { one.clone() } else { two.clone() }, name);
        let other_app = if which == 0 { two.clone() } else { one.clone() };
        let other = other_app.open(name, "Another one altogether. ");
        run(&[&one, &two]);
        let (b, o) = (x.d.stand(), other.stand());
        x.all(&["insert"]);
        match p { "one of them closes" => x.app.closes(&x.d, false), "the other closes" => other_app.closes(&other, false), _ => {} }
        let u = x.undo();
        l.is(format!("{kind}, {name}, {which}, {p}"), other.stand() == o && is_had(&x.d, &b, &u) && (p != "nothing" || kind == "excel" || u == [Undone::Whole]), u);
    } } } }
}

/// A copy of an old .doc that comes out as a new kind of file is called so, and is never put in the place of the old one.
#[test]
fn the_old_kind_of_file() {
    let mut l = List::new("old endings");
    for (kind, make, _) in makers() { for ending in ["doc", "xls", "dot"] { for closes in [false, true] {
        let mut x = set_out(make(), "file", ending);
        let b = x.d.stand();
        let kept = { act(&mut x, "insert and save"); x.kept.iter().all(|k| *k) };
        x.settle();
        x.end();
        let ours = std::fs::read(&*x.d.full.borrow()).unwrap();
        if closes { x.app.closes(&x.d, false); }
        let u = x.undo();
        let file = std::fs::read(&*x.d.full.borrow()).unwrap();
        l.is(format!("{kind}, {ending}, closed {closes}"), kept && match &u[..] { [Undone::Whole] => !closes && x.d.stand() == b, [Undone::Beside(p, _)] => p.extension().is_some_and(|e| e.to_string_lossy().ends_with('x')) && file == ours && stand_of(p).as_ref() == Some(&b), _ => false }, &u);
    } } }
}

// ---- a list written after all of the above was mended, without another look at the code

#[test]
fn a_fresh_list() {
    let mut l = List::new("fresh");
    for (kind, make, ending) in makers() {
        let word = kind != "excel";
        let names = ["Ärenden & möten.x", "100 % klart.x", "it's #1 (final).x", "a.b.c.x", "Letter (earlier).x", " two  blanks .x", "日本語の手紙.x", "🙂.x", "CON file.x"];
        // Names of every sort: the way back is found, and what is laid beside it opens under its own ending.
        for name in names { for closes in [false, true] {
            let mut x = Case::new(make(), &name.replace(".x", &format!(".{ending}")));
            let b = x.d.stand();
            x.all(&["insert"]);
            if closes { x.app.closes(&x.d, true); }
            let u = x.undo();
            l.is(format!("{kind}, {name}, closed {closes}"), is_had(&x.d, &b, &u) && u.iter().all(|u| if let Undone::Beside(p, _) = u { p.extension().is_some_and(|e| *e == *ending) && p.parent() == Some(&x.f.0) } else { *u == Undone::Whole }), u);
        } }
        // What becomes of the file meanwhile.
        for what in ["moved", "renamed", "folder gone", "another in its place", "held", "same size and time"] {
            let mut x = set_out(make(), "file", ending);
            let b = x.d.stand();
            x.all(&["insert, save and close"]);
            let path = PathBuf::from(&*x.d.full.borrow());
            let mut hold = None;
            let before_undo = |p: &Path| std::fs::read(p).ok();
            match what {
                "moved" => { std::fs::create_dir_all(x.f.0.join("Old")).unwrap(); std::fs::rename(&path, x.f.0.join("Old").join("Letter.docx")).unwrap(); }
                "renamed" => std::fs::rename(&path, x.f.0.join("Renamed.docx")).unwrap(),
                "folder gone" => std::fs::remove_file(&path).unwrap(),
                "another in its place" => std::fs::write(&path, b"something else altogether").unwrap(),
                "held" => { use std::os::windows::fs::OpenOptionsExt; hold = Some(std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap()); }
                _ => { let (m, len) = (std::fs::metadata(&path).unwrap().modified().unwrap(), std::fs::metadata(&path).unwrap().len()); std::fs::write(&path, vec![b'x'; len as usize]).unwrap(); std::fs::File::options().write(true).open(&path).unwrap().set_modified(m).unwrap(); }
            }
            let had = before_undo(&path);
            let u = x.undo();
            l.is(format!("{kind}, {what}"), matches!(&u[..], [Undone::Beside(p, _)] if stand_of(p).as_ref() == Some(&b)) && before_undo(&path) == had, &u);
            drop(hold);
        }
        // Its copy is gone or broken by the time it is wanted.
        for what in ["gone", "empty", "half"] { for closes in [true, false] {
            let mut x = set_out(make(), "file", ending);
            let b = x.d.stand();
            x.all(&["insert and save"]);
            if closes { x.app.closes(&x.d, false); }
            for f in std::fs::read_dir(x.f.0.join("place")).unwrap().flatten().filter(|f| f.file_name() != "office.json") { match what { "gone" => std::fs::remove_file(f.path()).unwrap(), "empty" => std::fs::write(f.path(), b"").unwrap(), _ => { let all = std::fs::read(f.path()).unwrap(); std::fs::write(f.path(), &all[..all.len() / 2]).unwrap(); } } }
            let had = now(&x);
            let u = x.undo();
            let is_back = matches!(u[..], [Undone::Whole]) && x.d.is_open.get() && x.d.stand() == b;
            l.is(format!("{kind}, copy {what}, closed {closes}"), is_back || matches!(u[..], [Undone::Not(_)]) && now(&x) == had, &u);
        } }
        // The program is busy, gone or stopped when it is to be undone.
        for busy in [1, 3, 40, 400] {
            let mut x = set_out(make(), "file", ending);
            let b = x.d.stand();
            x.all(&["insert"]);
            let had = x.d.stand();
            x.app.busy.set(busy);
            let u = x.undo();
            let first = x.d.stand();
            x.app.busy.set(0);
            let v = x.undo();
            l.is(format!("{kind}, busy {busy} times"), (first == b || first == had) && is_had(&x.d, &b, &v), (u, v));
        }
        {
            let mut x = set_out(make(), "file, unsaved", ending);
            let b = x.d.stand();
            x.all(&["insert"]);
            x.app.is_gone.set(true);
            x.d.is_open.set(false);
            let u = x.undo();
            l.is(format!("{kind}, it crashed"), is_had(&x.d, &b, &u), &u);
        }
        // Many steps, with looks at them in between or not, and a program that remembers fewer than that.
        for (steps, forgets) in [(2, 0), (30, 0), (120, 0), (30, 10), (5, 3)] { for looks in [false, true] {
            let mut x = set_out(make(), "with history", ending);
            let b = x.d.stand();
            for i in 0..steps { act(&mut x, ["insert", "bold", "color", "nothing"][i % 4]); if looks && i % 3 == 0 { x.settle(); } }
            if forgets > 0 { let mut u = x.d.undo.borrow_mut(); let n = u.len(); if n > forgets { u.drain(..n - forgets); } }
            x.settle();
            x.end();
            let had = x.d.stand();
            let u = x.undo();
            l.is(format!("{kind}, {steps} steps, forgets {forgets}, looks {looks}"), if word && forgets == 0 { u == [Undone::Whole] && x.d.stand() == b } else { matches!(&u[..], [Undone::Beside(p, _)] if stand_of(p).as_ref() == Some(&b)) && x.d.stand() == had }, &u);
        } }
        // Two documents in one request; what becomes of one says nothing of the other.
        for first in ["nothing", "closes", "types", "takes back"] {
            let mut x = set_out(make(), "file, unsaved", ending);
            let two = x.app.open(&x.f.path(&format!("Two.{ending}")), "Two. ");
            let (b1, b2) = (x.d.stand(), two.stand());
            let (a, c) = (x.app.content(&x.d), x.app.content(&two));
            for _ in 0..3 { x.tell(&a, "InsertAfter", vec![t("ours")]); x.tell(&c, "InsertAfter", vec![t("ours")]); }
            x.settle();
            then(&mut x, first);
            let left = x.d.stand();
            let offered = x.end();
            let u = x.undo();
            l.is(format!("{kind}, two, one {first}"), offered.len() == 2 && u.len() == 2 && is_had(&two, &b2, &u) && is_had(&x.d, &b1, &u) && (first != "types" || x.d.stand() == left), (offered, u));
        }
        // Told to do something that it does not do, or that leaves all as it was.
        for (what, member, args) in [("no such member", "Explode", vec![]), ("a wrong one", "SaveCopyAs", vec![]), ("nothing is added", "InsertAfter", vec![t("")])] {
            let mut x = set_out(make(), "file", ending);
            let text = x.text();
            x.tell(&text, member, args);
            x.settle();
            let offered = x.end();
            let same = x.d.body.borrow().iter().all(|r| r.0 != "ours");
            l.is(format!("{kind}, {what}"), same && (offered.is_empty() || what == "nothing is added"), offered);
        }
        // Undone while it is stopped, and then again.
        {
            let mut x = set_out(make(), "file", ending);
            let b = x.d.stand();
            x.all(&["two"]);
            let had = x.d.stand();
            let stop = Stop::new();
            stop.set();
            let u = undo(&x.f.0.join("place"), &x.home(), &stop);
            let is_left = x.d.stand() == had && matches!(&u[..], [(_, Undone::Not(_))]);
            let v = x.undo();
            l.is(format!("{kind}, stopped"), is_left && is_had(&x.d, &b, &v), (u, v));
        }
        // The person goes back further than our step, or only half of the way.
        for back in [1, 2, 3, 4] {
            let mut x = set_out(make(), "with history", ending);
            let b = x.d.stand();
            x.all(&["insert", "bold"]);
            for _ in 0..back { x.app.takes_back(&x.d); }
            let left = x.d.stand();
            let u = x.undo();
            l.is(format!("{kind}, {back} back"), match &u[..] { [Undone::Whole | Undone::There] => x.d.stand() == b, [Undone::Beside(p, _)] => stand_of(p).as_ref() == Some(&b) && x.d.stand() == left, _ => false }, &u);
        }
    }
}
