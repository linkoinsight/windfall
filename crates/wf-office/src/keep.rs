//! Documents that are open in other programs: how each was before the first change, every change as one step of its program's own undo where it has
//! one, and the way back. What is said to be kept lies on the disk; what somebody has done to a document since is never taken away.
use crate::busy::{self, STOPPED, within};
use crate::com::{Is, No};
use crate::files;
use crate::flat::{Flat, flat, told};
use crate::thing::{Thing, is_address, is_gone, is_path};
use crate::types::{self, Kind, Lib, Ty};
use crate::zip::{Source, Zip};
use crate::{Any, start};
use std::ffi::{OsStr, OsString};
use std::os::windows::{ffi::{OsStrExt, OsStringExt}, fs::OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wf_base::hash::{hex, sha256};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::{log, obj};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, REPLACE_FILE_FLAGS, ReplaceFileW};
use windows::Win32::System::Com::IPersistFile;
use windows::Win32::System::StationsAndDesktops::GetThreadDesktop;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, IsWindowVisible};
use windows::core::{HSTRING, Interface};

/// A document that was changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Document { /** "Budget.xlsx" */ pub name: String, /** Its file, when it had one on a disk. None for one in the cloud (`https://…`) and one that was never saved. */ pub file: Option<PathBuf>, /** Where in the cloud it lies. */ pub address: Option<String> }
/// What stood in the way of an undo. Reads as its words.
#[derive(Debug, Clone, PartialEq)]
pub struct Hindrance { words: String, pub again: Again }
/// Whether trying it again can help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again { /** Its program has it open and takes no orders just now: when the box or the cell there is closed. */ WhenFree, /** It was stopped, or a disk did not answer or did not take it: nothing has to be closed for it. */ Later, /** Never: the copy of how it was is gone or broken. */ Never }
impl Hindrance { fn new(words: impl Into<String>, again: Again) -> Hindrance { Hindrance { words: words.into(), again } } fn stopped() -> Hindrance { Hindrance::new(STOPPED, Again::Later) } }
impl std::fmt::Display for Hindrance { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.words) } }
impl std::ops::Deref for Hindrance { type Target = str; fn deref(&self) -> &str { &self.words } }
impl From<Hindrance> for String { fn from(h: Hindrance) -> String { h.words } }
#[derive(Debug, Clone, PartialEq)]
pub enum Undone {
    /** It is as it was before. */ Whole,
    /** It was so already: taken back before, or by the person, or closed without being saved. */ There,
    /** The document is left as it is, and how it was before lies here as a file of its own. */ Beside(PathBuf, Why),
    /** Nothing was done, and why. [`Hindrance::again`] says whether trying again can help. */ Not(Hindrance),
}
impl Undone { /** Nothing was done now, and it can still come back when it is tried again. */ pub fn may_pass(&self) -> bool { matches!(self, Undone::Not(h) if h.again != Again::Never) } }
/// Why it was not put back in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why { /** Somebody has changed it since, or while it was done. */ Newer, /** Its program has no undo for what it is told from outside: Excel and PowerPoint. */ NoWay, /** Its file cannot be written to: some program has it open, or it may not be changed. */ Held, /** It is closed by now, and was never saved, was not saved with the change, or lies in the cloud. */ Closed, /** Its file, its folder or the whole drive is not there. */ Gone }
const WHYS: [(Why, &str); 5] = [(Why::Newer, "newer"), (Why::NoWay, "no way"), (Why::Held, "held"), (Why::Closed, "closed"), (Why::Gone, "gone")];

/// The name of the notes, beside the copies.
const NOTES: &str = "office.json";
/// So many documents of one program are kept when something is asked of the program itself, and only as long as it takes no longer than this.
const MOST: usize = 8;
const PATIENCE: Duration = Duration::from_secs(3);
/// In so long somebody can have done something between two of our steps that nobody has seen.
const PAUSE: Duration = Duration::from_secs(2);
/// So long what has to be done and known may take once they have said stop, all of it together: the app gives a script a second and a half until it is over, and then ends this process.
const AFTER_STOP: Duration = Duration::from_millis(500);
/// And so long when the request is over, if its program answers by then. The next one waits for that.
const ONCE_MORE: Duration = Duration::from_secs(1);
/// So long PowerPoint may still be handing something to the printer.
const PRINTS: Duration = Duration::from_secs(20);
/// A document that is larger than this on the disk is not compared letter for letter.
const PRINTED: u64 = 8 << 20;
/// Nor is a larger file read through to know it again.
const SUMMED: u64 = 256 << 20;
/// So many seconds a disk has to say how a file lies there, before and after each step.
const GLANCE: u64 = 3;

// ---- what stands in a document, to know it again

/// `text` is quick to have.
#[derive(Debug, Clone, PartialEq, Default)]
struct Print { text: String, all: Flat }
impl Print {
    /// Every style and part of the other one is in this one too. Word brings in more by itself, as when somebody looks at the header.
    fn has_all_of(&self, o: &Print) -> bool { o.all.rest.iter().all(|r| self.all.rest.binary_search(r).is_ok()) }
    /// Nobody has written in it or given it other looks since it was `o`: enough to know it again under another name. Before anything is taken back all
    /// of it has to be the same (`==`): a style, a setting or a title of theirs would go with it, or "undone" be said of it when it is not.
    fn is_written_as(&self, o: &Print) -> bool { (&self.text, &self.all.body) == (&o.text, &o.all.body) && self.has_all_of(o) }
    /// Which settings differ.
    fn others<'a>(&'a self, o: &'a Print) -> Vec<&'a str> { let (a, b) = (&self.all.set, &o.all.set); let mut n: Vec<&str> = a.iter().filter(|s| !b.contains(s)).chain(b.iter().filter(|s| !a.contains(s))).map(|s| s.0.as_str()).collect(); n.sort_unstable(); n.dedup(); n }
    /// As far as anybody can see it is `before` again, coming from `after`: what is written and how it looks, every style that was there, and each
    /// setting that our steps had changed. Styles that a step has brought in stay behind when it is taken back.
    fn is_back(&self, before: &Print, after: &Print) -> bool {
        let of = |p: &Print, n: &str| p.all.set.iter().filter(|s| s.0 == n).cloned().collect::<Vec<_>>();
        self.text == before.text && self.all.body == before.all.body && self.has_all_of(before) && before.others(after).into_iter().all(|n| of(self, n) == of(before, n)) && {
            // Word says of new text by itself which language it is in. What our steps have said is another matter.
            if after.is_but_for_tongue(before) { self.speaks_as(before, after) } else { !after.all.tongue.iter().any(|t| !before.all.tongue.iter().any(|b| b.0 == t.0) && self.all.tongue.iter().any(|n| n.0 == t.0)) }
        }
    }
    /// They differ in nothing but the language, if in anything.
    fn is_but_for_tongue(&self, o: &Print) -> bool { Print { all: Flat { tongue: o.all.tongue.clone(), ..self.all.clone() }, ..self.clone() } == *o }
    /// As much is in each language as in `o`, of those of which there is more or less in `than`.
    fn speaks_as(&self, o: &Print, than: &Print) -> bool {
        let much = |p: &Print, l: &str| p.all.tongue.iter().find(|t| t.0 == l).map_or(0, |t| t.1);
        o.all.tongue.iter().chain(&than.all.tongue).all(|(l, _)| much(o, l) == much(than, l) || much(self, l) == much(o, l))
    }
    fn json(&self) -> Json {
        let a = &self.all;
        let texts = |l: &[String]| Json::List(l.iter().map(|t| t.as_str().into()).collect());
        obj! { "Text": self.text.as_str(), "Body": a.body.as_str(), "Rest": texts(&a.rest), "Set": texts(&a.set.iter().map(|s| format!("{} {}", s.1, s.0)).collect::<Vec<_>>()), "Tongue": texts(&a.tongue.iter().map(|t| format!("{} {}", t.1, t.0)).collect::<Vec<_>>()), "Tracked": a.is_tracked }
    }
    fn read(j: &Json) -> Option<Print> {
        let list = |n: &str| if let Json::List(l) = j.get(n) { Some(l) } else { None };
        let two = |n: &str| Some(list(n)?.iter().filter_map(|t| t.str()?.split_once(' ')).map(|(a, b)| (b.to_string(), a.to_string())).collect::<Vec<_>>());
        Some(Print { text: j.get("Text").str()?.into(), all: Flat { body: j.get("Body").str()?.into(), rest: list("Rest")?.iter().filter_map(|t| t.str().map(str::to_string)).collect(), set: two("Set")?, tongue: two("Tongue")?.into_iter().filter_map(|(l, n)| Some((l, n.parse().ok()?))).collect(), is_tracked: j.get("Tracked").bool()? } })
    }
}
pub(crate) fn sum(b: &[u8]) -> String { hex(&sha256(b)[..16]) }
fn text(t: &Thing, name: &str) -> Is<String> { match t.ask_for(name)? { Any::Text(t) => Ok(t), Any::Nothing => Ok(String::new()), _ => Err(No::new(E_UNEXPECTED, format!("its {name} is no text"))) } }
fn flag(t: &Thing, name: &str) -> Option<bool> { match t.ask_for(name).ok()? { Any::Bool(b) => Some(b), Any::Num(n) => Some(n != 0.0), _ => None } }
fn content(doc: &Thing) -> Is<String> { match doc.ask_for("Content")? { Any::Thing(t) => Ok(sum(text(&t, "Text")?.as_bytes())), _ => Err(No::new(E_UNEXPECTED, "it has no text")) } }
fn print(doc: &Thing) -> Is<Print> { let text_now = content(doc)?; Ok(Print { text: text_now, all: flat(&text(doc, "WordOpenXML")?) }) }
/// A file as it lies there: how large, when it was written, and what is in it.
#[derive(Debug, Clone, Default)]
struct OnDisk { size: u64, written: u64, sum: Option<String> }
impl OnDisk {
    fn seen(p: &Path) -> Option<OnDisk> { let m = std::fs::metadata(p).ok().filter(|m| m.is_file())?; Some(OnDisk { size: m.len(), written: m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_micros() as u64), sum: None }) }
    /// `known` spares the reading when neither size nor time is another.
    fn of(path: &Path, known: Option<&OnDisk>, stop: &Stop) -> Option<OnDisk> {
        let (p, known) = (path.to_path_buf(), known.cloned());
        disk(stop, 8, move || {
            let n = OnDisk::seen(&p)?;
            if let Some(k) = known && k.sum.is_some() && (k.size, k.written) == (n.size, n.written) { return Some(k); }
            Some(OnDisk { sum: if n.size > SUMMED { None } else { std::fs::read(&p).ok().map(|b| sum(&b)) }, ..n })
        }).flatten()
    }
    fn is(&self, o: &OnDisk) -> bool { self.size == o.size && match (&self.sum, &o.sum) { (Some(a), Some(b)) => a == b, _ => self.written == o.written } }
    fn json(&self) -> Json { obj! { "Size": self.size as i64, "Written": self.written as i64 }.with_some("Sum", self.sum.as_deref()) }
    fn read(j: &Json) -> Option<OnDisk> { Some(OnDisk { size: j.get("Size").int()? as u64, written: j.get("Written").int()? as u64, sum: j.get("Sum").str().map(str::to_string) }) }
}
fn is_same(a: &Option<OnDisk>, b: &Option<OnDisk>) -> bool { match (a, b) { (Some(a), Some(b)) => a.is(b), (None, None) => true, _ => false } }
/// A disk that does not answer (a computer that is off, a stick that was pulled out) is left behind after so many seconds.
fn disk<T: Send + 'static>(stop: &Stop, most: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> { files::apart_for(stop, Duration::from_secs(most), move |_| Ok(f())).ok() }
fn is_open(e: &std::io::Error) -> bool { matches!(e.raw_os_error(), Some(32 | 33)) }
/// How it lies there, by size and time alone. What was in it is only known when neither is another.
fn glance(path: &Path, known: Option<&OnDisk>) -> Option<OnDisk> {
    let (p, known) = (path.to_path_buf(), known.cloned());
    disk(&Stop::new(), GLANCE, move || { let n = OnDisk::seen(&p)?; Some(match known { Some(k) if (k.size, k.written) == (n.size, n.written) => k, _ => n }) }).flatten()
}
/// Whether it lies there still as it was known: by size and time, and by what is in it only where the time alone is another. One whose disk does not
/// answer is not known to.
fn is_still(path: &Path, known: Option<&OnDisk>) -> bool { is_still_in(path, known, &Stop::new()) }
fn is_still_in(path: &Path, known: Option<&OnDisk>, stop: &Stop) -> bool {
    let (p, known) = (path.to_path_buf(), known.cloned());
    disk(stop, GLANCE, move || match (OnDisk::seen(&p), known) { (Some(n), Some(k)) => n.size == k.size && (n.written == k.written || k.sum.is_some() && std::fs::read(&p).ok().map(|b| sum(&b)) == k.sum), (n, k) => n.is_none() && k.is_none() }).unwrap_or(false)
}
/// Whether some program has it open. For this moment nobody else is let in.
fn is_held(path: &Path, stop: &Stop) -> bool { let p = path.to_path_buf(); disk(stop, 4, move || std::fs::OpenOptions::new().read(true).share_mode(0).open(p).is_err_and(|e| is_open(&e))).unwrap_or(false) }

// ---- which documents something is in

/// By what it can do: it can be written as a copy, or knows where it lies and whether it was saved.
fn is_document(t: &Thing) -> bool { t.has("SaveCopyAs") || ["FullName", "Path", "Saved"].iter().all(|n| t.has(n)) }
fn is_document_kind(k: &Kind) -> bool { k.member("SaveCopyAs").is_some() || ["FullName", "Path", "Saved"].iter().all(|n| k.member(n).is_some()) }
fn is_program(t: &Thing) -> bool { t.has("Quit") }
fn thing(a: Is<Any>) -> Option<Thing> { if let Ok(Any::Thing(t)) = a { Some(t) } else { None } }
fn gives(m: &types::Member) -> Option<Arc<Kind>> { if let Some(Ty::Kind(lib, id, _)) = &m.gives && m.gets && m.params.is_empty() { Lib::get(*lib).kind(id) } else { None } }
fn made_of(list: &Kind) -> Option<Arc<Kind>> { if let Some(Ty::Kind(lib, id, _)) = &list.item()?.gives { Lib::get(*lib).kind(id) } else { None } }
/// The names of its own properties that give the document in front (ActiveWorkbook), all of them (Workbooks), or the one it is about (Document).
fn fronts(k: &Kind) -> Vec<(String, Arc<Kind>)> { k.members.iter().filter(|m| m.name.starts_with("Active")).filter_map(|m| Some((m.name.clone(), gives(m)?))).filter(|m| is_document_kind(&m.1)).collect() }
fn lists(k: &Kind) -> Vec<String> { let docs = fronts(k); k.members.iter().filter(|m| m.name.ends_with('s') && gives(m).and_then(|l| made_of(&l)).is_some_and(|d| docs.iter().any(|k| k.1.id == d.id))).map(|m| m.name.clone()).collect() }
fn about(k: &Kind) -> Vec<String> { k.members.iter().filter(|m| m.name != "Parent" && !m.name.starts_with("Active") && gives(m).is_some_and(|k| is_document_kind(&k))).map(|m| m.name.clone()).collect() }
/// Where it has no library, what most programs call it.
fn named(t: &Thing, usual: &str, by: impl Fn(&Kind) -> Vec<String>) -> Vec<String> { match t.kind() { Some(k) => by(&k), None => if t.has(usual) { vec![usual.into()] } else { Vec::new() } } }
fn front(app: &Thing) -> Option<Thing> { named(app, "ActiveDocument", |k| fronts(k).into_iter().map(|f| f.0).collect()).iter().find_map(|n| thing(app.ask_for(n))).filter(is_document) }
/// An error when the program does not answer.
pub(crate) fn all_of(app: &Thing) -> Is<Vec<Thing>> { listed(app).map(|l| l.0) }
/// And whether that is all it has: not when it has no list that we know of, nor when one of them cannot be had.
pub(crate) fn listed(app: &Thing) -> Is<(Vec<Thing>, bool)> {
    let (mut all, names) = (Vec::new(), named(app, "Documents", lists));
    let mut is_all = !names.is_empty();
    for n in names {
        let Any::Thing(list) = app.ask_for(&n)? else { is_all = false; continue };
        let Any::Num(count) = list.ask_for("Count")? else { is_all = false; continue };
        is_all &= count <= 200.0;
        for i in 1..=(count.clamp(0.0, 200.0) as i32) { match list.call("Item", vec![Any::Num(i as f64)], vec![]) { Ok(Any::Thing(d)) => all.push(d), Err(e) if busy::is_stopped() => return Err(No::new(E_ABORT, e)), _ => is_all = false } }
    }
    Ok((all, is_all))
}
fn is_list_of_documents(t: &Thing) -> bool { match t.kind() { Some(k) => k.is_list() && made_of(&k).is_some_and(|k| is_document_kind(&k)), None => t.has("Count") && t.has("Add") && thing(t.ask_for("Parent")).is_some_and(|p| is_program(&p)) } }

/// The document that something is a part of.
fn document_of(t: &Thing) -> Option<Thing> {
    let mut way = vec![t.clone()];
    while way.len() < 10 && let Some(at) = way.last() {
        if is_document(at) { return way.pop(); }
        if is_program(at) { break; }
        match thing(at.ask_for("Parent")) { Some(p) => way.push(p), None => break }
    }
    // What is chosen in a window knows its document, and not as its parent.
    way.iter().filter(|a| !is_program(a)).find_map(|at| named(at, "Document", about).iter().find_map(|n| thing(at.ask_for(n))).filter(is_document))
}
/// The documents that something asked of a thing can change.
#[derive(Default)]
struct Touched { docs: Vec<Thing>, /** Those that are too many to be kept, where all of them are closed. */ more: Vec<Thing>, /** It can change nothing else. */ is_all: bool, /** The program, when it is told to make or open one. */ makes: Option<Thing> }
/// What a program is told that is about its documents and nothing else of it.
fn is_of_documents(member: &str) -> bool { is_quit(member) || matches!(&*member.to_ascii_lowercase(), "undo" | "redo" | "repeat") || types::words_in(member).first().is_some_and(|w| matches!(w.as_str(), "close" | "save")) }
fn touched(t: &Thing, member: &str, is_set: bool) -> Touched {
    if let Some(d) = document_of(t) { return Touched { docs: vec![d], is_all: true, ..Touched::default() }; }
    // PowerPoint itself has no such name: what is asked of it is asked about as before, and what it has open is kept all the same. Quit throws that away.
    let own = t.program();
    let is_known = own.is_some();
    let Some(app) = own.or_else(|| is_program(t).then(|| t.clone())) else { return Touched::default() };
    let is_list = !is_program(t) && is_list_of_documents(t);
    if !is_program(t) && !is_list { return Touched { docs: front(&app).into_iter().collect(), ..Touched::default() }; }
    // How the program itself behaves is in no document.
    if is_set { return Touched::default(); }
    // One that is opened or made is none of those that are there.
    if is_list && types::words_in(member).first().is_some_and(|w| matches!(w.as_str(), "open" | "add" | "new" | "create")) { return Touched { is_all: true, makes: Some(app), ..Touched::default() }; }
    let mut docs = all_of(&app).unwrap_or_default();
    // The one before the person first.
    if let Some(f) = front(&app) { docs.sort_by_key(|d| !d.is(&f)); }
    let more = if docs.len() > MOST { docs.split_off(MOST) } else { Vec::new() };
    let is_closing = is_quit(member) || types::words_in(member).first().is_some_and(|w| w == "close");
    let is_all = is_known && !docs.is_empty() && (more.is_empty() || is_closing) && (is_list || is_of_documents(member));
    Touched { docs, more: if is_closing { more } else { Vec::new() }, is_all, makes: None }
}

// ---- a copy of what is open

/// "Budget" and "xlsx".
fn split(name: &str) -> (&str, &str) { match name.rsplit_once('.') { Some((s, e)) if !s.is_empty() && (2..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) => (s, e), _ => (name, "") } }
/// Something is in it, and a zip has its end.
fn is_whole(p: &Path) -> bool {
    let Ok(f) = std::fs::File::open(p) else { return false };
    let Ok(n) = f.metadata().map(|m| m.len()) else { return false };
    let s = Source::File(f, n);
    n > 0 && (files::kind(&s.get(0, 4096)) != files::Kind::Zip || Zip::open(s).is_some_and(|z| !z.parts.is_empty()))
}
/// The one that was written under this name, whatever ending it was given.
fn made(place: &Path, base: &str) -> Option<PathBuf> {
    let made = std::fs::read_dir(place).ok()?.flatten().map(|f| f.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(base)) && is_whole(p))?;
    // One that was never saved has no ending yet: what is in it says which. Under the ending of the old kind of file a new one may come out: then it is
    // called what it is, and never lies in the place of the old one.
    let to = match made.extension().map(|e| e.to_string_lossy().to_lowercase()) {
        None => PathBuf::from(format!("{}.{}", made.display(), files::ending_of(&made)?)),
        Some(e) if ["doc", "dot", "xls", "xlt", "ppt", "pps", "pot"].contains(&&*e) && std::fs::File::open(&made).is_ok_and(|f| files::kind(&Source::File(f, 8).get(0, 8)) == files::Kind::Zip) => made.with_extension(files::ending_of(&made)?),
        Some(_) => return Some(made),
    };
    std::fs::rename(&made, &to).ok()?;
    Some(to)
}
/// Plain text holds no looks, and of a workbook only the sheet in front: it is all there is when it was saved so, or when there is but one sheet.
fn is_all_of(doc: &Thing, copy: &Path) -> bool {
    let head = std::fs::File::open(copy).ok().map(|f| { let n = f.metadata().map_or(0, |m| m.len()); Source::File(f, n).get(0, 4096).into_owned() }).unwrap_or_default();
    !matches!(files::kind(&head), files::Kind::Text | files::Kind::Unknown) || head.trim_ascii_start().starts_with(b"<") || flag(doc, "Saved") == Some(true) || is_one_sheet(doc)
}
/// Documents that a request of ours has left changed and saying that they are saved, with their file as it was then. What they say is not believed until
/// that one is another.
static LIARS: Mutex<Vec<(u32, String, Option<OnDisk>)>> = Mutex::new(Vec::new());
fn liars() -> MutexGuard<'static, Vec<(u32, String, Option<OnDisk>)>> { LIARS.lock().unwrap_or_else(|e| e.into_inner()) }
fn is_liar(doc: &Thing, full: &str) -> bool { let lied = liars().iter().find(|l| (l.0, l.1.as_str()) == (doc.pid(), full)).map(|l| l.2.clone()); lied.is_some_and(|then| is_still(Path::new(full), then.as_ref())) }
/// It is as its file is, by its own word. One that may only be read holds nobody else from its file, so that one can be newer.
fn is_as_its_file(doc: &Thing, full: &str) -> bool { is_path(full) && flag(doc, "Saved") == Some(true) && flag(doc, "ReadOnly") != Some(true) && !is_liar(doc, full) }
/// Whether [`copy_of`] can be expected to give one, by what the document says of itself and by its file. Nothing is written for that, and nothing asked
/// of its program that could cost the person their Ctrl+Z there.
fn can_be_copied(doc: &Thing, full: &str) -> bool {
    let f = PathBuf::from(full);
    if is_as_its_file(doc, full) && disk(&Stop::new(), GLANCE, move || std::fs::File::open(f).is_ok()) == Some(true) { return true; }
    // Plain text holds only the sheet in front.
    let is_plain = ["csv", "txt", "prn", "tsv", "tab", "dif", "slk", "asc"].contains(&&*split(full).1.to_lowercase());
    if doc.has("SaveCopyAs") && (!is_plain || flag(doc, "Saved") == Some(true) || is_one_sheet(doc)) { return true; }
    doc.has("WordOpenXML") && (!is_plain && doc.raw().is_some_and(|d| busy::patient(|| d.cast::<IPersistFile>()).is_ok()) || is_open_text(doc))
}
/// Macros are not in the one text of it, and what is locked with a password would lie there for all to read.
fn is_open_text(doc: &Thing) -> bool { flag(doc, "HasVBProject") == Some(false) && flag(doc, "HasPassword") != Some(true) }
fn is_one_sheet(doc: &Thing) -> bool { thing(doc.ask_for("Sheets")).is_some_and(|s| matches!(s.ask_for("Count"), Ok(Any::Num(n)) if n == 1.0)) }
/// The Word that has said no to SaveCopyAs and then gave its copy the other way: it is not asked for the first again.
static REFUSES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// A copy with all that stands in the open document, also what was never saved. The document itself knows nothing of it. `is_untouched`: nothing of
/// ours was done to it yet, so what it says of being saved counts.
fn copy_of(doc: &Thing, place: &Path, no: usize, name: &str, full: &str, is_untouched: bool) -> Option<PathBuf> {
    std::fs::create_dir_all(place).ok()?;
    let (stem, ending) = split(name);
    let base = format!("{no} {}", wf_base::files::name_for(stem, 60));
    let to = place.join(if ending.is_empty() { base.clone() } else { format!("{base}.{ending}") });
    let written = to.to_string_lossy().into_owned();
    // The name it has now would be that of the copy, and what the person saves next would go there.
    let still = || full_name(doc).is_ok_and(|n| n == full);
    let of_file = || { let (from, to) = (PathBuf::from(full), to.clone()); if disk(&busy::stop().unwrap_or_default(), 30, move || std::fs::copy(from, to).is_ok()) == Some(true) { made(place, &base) } else { None } };
    // A program without a way back for us (Excel) is not told to do anything as long as its file says it all: another version than the one this was
    // tried with may forget what the person could take back with Ctrl+Z. Word gives a copy of what is in it without that.
    if is_untouched && !doc.has("WordOpenXML") && is_as_its_file(doc, full) && let Some(m) = of_file() { return Some(m); }
    let refuses = || REFUSES.lock().unwrap_or_else(|e| e.into_inner());
    let is_asked = doc.has("SaveCopyAs") && !refuses().contains(&doc.pid());
    if is_asked {
        let quiet = doc.takes("SaveCopyAs", "AddToRecentFiles").then(|| ("AddToRecentFiles".to_string(), Any::Bool(false)));
        if doc.call("SaveCopyAs", vec![Any::Text(written.clone())], quiet.into_iter().collect()).is_ok() && let Some(m) = made(place, &base) { if !still() { return None; } if is_all_of(doc, &m) { return Some(m); } }
    }
    // Word 16 has SaveCopyAs in its library and says no to it (0x800A1704), whatever it is given and whether it is seen or not.
    // One that is as its file is has it from there, which is many times as quick.
    if !busy::is_stopped() && doc.has("WordOpenXML") && is_untouched && is_as_its_file(doc, full) && let Some(m) = of_file() { return Some(m); }
    if !busy::is_stopped() && doc.has("WordOpenXML") && let Some(p) = doc.raw().and_then(|d| busy::patient(|| d.cast::<IPersistFile>()).ok()) {
        // "Save A Copy As": false says that the open one keeps its name. Word heeds that and Excel does not, so nobody else is asked in this way.
        // It says S_FALSE when it did not, which is no error: only a file that is there counts.
        let w = HSTRING::from(&written);
        if busy::patient(|| unsafe { p.Save(&w, false) }).is_ok() && let Some(m) = made(place, &base) && still() && is_all_of(doc, &m) { if is_asked && doc.pid() != 0 { let mut r = refuses(); if r.len() > 20 { r.clear(); } r.push(doc.pid()); } return Some(m); }
        if !still() { return None; }
    }
    if busy::is_stopped() { return None; }
    if let Some(m) = made(place, &base) { let _ = std::fs::remove_file(m); }
    // Its own file is the same when nothing was changed since it was saved: by the same measure as above, for a step of ours can have told it to say so.
    if is_untouched && is_as_its_file(doc, full) && let Some(m) = of_file() { return Some(m); }
    // All of it as one text.
    if is_open_text(doc) && let Ok(x) = text(doc, "WordOpenXML") && x.len() > 100 {
        let to = place.join(format!("{base}.xml"));
        if wf_base::files::write(&to, x.as_bytes()).is_ok() { return Some(to); }
    }
    None
}
/// What came from the internet stays marked so, wherever its copy goes.
fn mark_as(of: &Path, copy: &Path) {
    let at = |p: &Path| { let mut n = p.as_os_str().to_owned(); n.push(":Zone.Identifier"); PathBuf::from(n) };
    let (from, to) = (at(of), at(copy));
    let _ = disk(&Stop::new(), 3, move || if let Ok(b) = std::fs::read(from) && b.len() < 65_536 { let _ = std::fs::write(to, b); });
}
/// All that is a document's own in this file, as one sum: what a program writes about itself and the day is not.
fn inside(p: &Path) -> Option<String> {
    let f = std::fs::File::open(p).ok()?;
    let n = f.metadata().ok()?.len();
    let s = Source::File(f, n);
    // By how it begins: a .doc, .xls and .ppt has a zip somewhere in it that holds its colours and nothing else, and that one is always the same.
    let is_zip = files::kind(&s.get(0, 8)) == files::Kind::Zip;
    let Some(z) = is_zip.then(|| Zip::open(s)).flatten() else { return std::fs::read(p).ok().map(|b| sum(&b)) };
    let mut all: Vec<(String, u32, u64)> = z.parts.iter().filter(|p| !p.name.starts_with("docProps/")).map(|p| (p.name.clone(), p.crc, p.size)).collect();
    all.sort();
    Some(sum(format!("{all:?}{:?}", ["core.xml", "app.xml", "custom.xml"].map(|n| z.text(&format!("docProps/{n}"), &Stop::new()).map(|x| told(n, &x)).unwrap_or_default())).as_bytes()))
}
fn is_same_inside(a: &Path, b: &Path) -> bool { inside(a).is_some_and(|a| inside(b) == Some(a)) }

// ---- one document

#[derive(Debug, Clone, Default)]
struct State { is_saved: bool, disk: Option<OnDisk>, print: Option<Print>, /** Of a copy that was taken then, for one that cannot be printed. */ inside: Option<String> }
impl State {
    fn json(&self) -> Json { obj! { "Saved": self.is_saved }.with_some("Disk", self.disk.as_ref().map(OnDisk::json)).with_some("Print", self.print.as_ref().map(Print::json)) }
    fn read(j: &Json) -> Option<State> { Some(State { is_saved: j.get("Saved").bool()?, disk: OnDisk::read(j.get("Disk")), print: Print::read(j.get("Print")), inside: None }) }
}
#[derive(Debug, Clone, PartialEq)]
enum End { Back, Beside(PathBuf, Why) }
#[derive(Default)]
struct Doc {
    name: String, /** What it was called with its folder or address when it was first met, and now. */ was: String, full: String, pid: u32,
    /** The name of its copy, here. */ copy: Option<String>, /** What the copy was like when it was taken: a broken one is none. */ copied: Option<OnDisk>, before: State, /** As the last step left it. None while a step is under way, or was when the program ended. */ after: Option<State>,
    steps: u32, /** So many we have put on the list of its program's own undo at most: never more than these are taken back. */ edits: u32,
    /** Somebody else wrote in it or saved it between two of our steps, or had the time to; or it was closed and opened again. It is theirs from then on: neither its program's undo nor a copy over its file leads back any more. */ is_torn: bool, is_changed: bool, /** A step of ours has saved it. */ has_saved: bool, end: Option<End>,
    // While the request goes on.
    live: Option<Thing>, record: Option<Thing>, text: Option<String>, took: Duration, taken: Option<Instant>, left: Option<Instant>, /** Its file as our last step left it. */ last_disk: Option<OnDisk>, /** How its file was when it last said that it is not saved. */ unsaved: Option<Option<OnDisk>>, /** A step has left it unsaved, whatever it says later on. */ was_dirty: bool, /** Something was done of which that would not tell. */ is_doubtful: bool, /** Its program was told to quit. */ is_quit: bool, /** Made by this script, and nothing of the person's is in it. */ is_new: bool,
}
impl Document { fn of(name: String, full: &str) -> Document { Document { name, file: is_path(full).then(|| full.into()), address: is_address(full).then(|| full.into()) } } }
/// It is not there any more, and not only busy.
fn is_closed(e: &No) -> bool { !busy::is_busy(e.code) && !e.is(E_ABORT) && !e.is(RPC_E_CALL_CANCELED) }
/// Where it lies, and its name alone where a program says no to that, as some do for what was never saved. One that was cut off or is busy has not said anything.
fn full_name(doc: &Thing) -> Is<String> { text(doc, "FullName").or_else(|e| if is_closed(&e) { text(doc, "Name") } else { Err(e) }) }
impl Doc {
    /// Whether it goes by this name: also when that is only the last of it. In the middle of something Word says no to the whole one, and it is no other document for that.
    fn is_called(&self, name: &str) -> bool { self.full == name || !is_path(name) && !is_address(name) && self.full.rsplit(['\\', '/']).next() == Some(name) }
    fn file(&self) -> Option<PathBuf> { is_path(&self.was).then(|| PathBuf::from(&self.was)) }
    /// Where it lies now: a step of ours can have saved it somewhere else.
    fn here(&self) -> Option<PathBuf> { is_path(&self.full).then(|| PathBuf::from(&self.full)) }
    fn document(&self) -> Document { Document::of(self.name.clone(), &self.was) }
    fn json(&self) -> Json {
        let end = match &self.end { None => None, Some(End::Back) => Some(obj! { "Back": true }), Some(End::Beside(p, w)) => Some(obj! { "Beside": p.to_string_lossy().into_owned(), "Why": WHYS.iter().find(|x| x.0 == *w).map_or("", |x| x.1) }) };
        obj! { "Name": self.name.as_str(), "Was": self.was.as_str(), "Full": self.full.as_str(), "Pid": self.pid as i64, "Before": self.before.json(), "Steps": self.steps as i64, "Edits": self.edits as i64, "Torn": self.is_torn, "Changed": self.is_changed, "HasSaved": self.has_saved }
            .with_some("Copy", self.copy.as_deref()).with_some("Copied", self.copied.as_ref().map(OnDisk::json)).with_some("After", self.after.as_ref().map(State::json)).with_some("End", end)
    }
    fn read(j: &Json) -> Option<Doc> {
        let t = |n: &str| j.get(n).str().map(str::to_string);
        let n = |n: &str| u32::try_from(j.get(n).int()?).ok();
        let e = j.get("End");
        let end = if e.get("Back").is_true() { Some(End::Back) } else { e.get("Beside").str().map(|p| End::Beside(p.into(), WHYS.iter().find(|x| e.get("Why").text() == x.1).map_or(Why::Newer, |x| x.0))) };
        // A copy lies here and nowhere else, whatever stands in the notes.
        let copy = t("Copy").filter(|c| !c.contains(['\\', '/', ':']) && !c.starts_with('.'));
        Some(Doc { name: t("Name")?, was: t("Was")?, full: t("Full")?, pid: u32::try_from(j.get("Pid").int()?).ok()?, copy, copied: OnDisk::read(j.get("Copied")), before: State::read(j.get("Before"))?, after: State::read(j.get("After")), steps: n("Steps")?, edits: n("Edits")?, has_saved: j.get("HasSaved").is_true(), is_torn: j.get("Torn").is_true() || /* as it was said in notes from before */ j.get("Unsure").is_true(), is_changed: j.get("Changed").is_true(), end, ..Doc::default() })
    }

    /// Its own undo is of use only where it can be seen that nobody else has changed anything.
    fn print_first(&mut self, doc: &Thing, size: u64) {
        self.record = doc.program().and_then(|a| thing(a.ask_for("UndoRecord")));
        if self.record.is_some() && size <= PRINTED && doc.has("Undo") && doc.has("WordOpenXML") { self.before.print = print(doc).ok(); self.text = self.before.print.as_ref().map(|p| p.text.clone()); }
    }
    /// What one more copy has inside, where that is quick.
    fn inside_now(&self, doc: &Thing, place: &Path) -> Option<String> {
        // One that is known to be changed gains little by it: only that Undo can put its file back in its place once it is saved and closed.
        if self.took > Duration::from_millis(if self.was_dirty { 150 } else { 500 }) { return None; }
        let one = copy_of(doc, place, 999, &self.name, &self.full, false)?;
        let r = inside(&one);
        let _ = std::fs::remove_file(one);
        r
    }
    /// How it is before anything is done to it, and a copy of that.
    fn new(doc: &Thing, full: String, place: &Path, no: usize) -> Doc {
        let name = text(doc, "Name").ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| full.rsplit(['\\', '/']).next().unwrap_or("").to_string());
        // All of it: its ending says what it is, and stands last.
        let mut d = Doc { name: wf_base::text::one_line(&name, 300), was: full.clone(), full, pid: doc.pid(), live: Some(doc.clone()), ..Doc::default() };
        let stop = busy::stop().unwrap_or_default();
        d.before = State { is_saved: flag(doc, "Saved") == Some(true), disk: d.file().and_then(|f| OnDisk::of(&f, None, &stop)), ..State::default() };
        d.last_disk = d.before.disk.clone();
        d.unsaved = (!d.before.is_saved).then(|| d.last_disk.clone());
        d.before.is_saved &= !is_liar(doc, &d.full);
        let from = Instant::now();
        let copy = copy_of(doc, place, no, &d.name, &d.full, true);
        d.took = from.elapsed();
        if let (Some(c), Some(f)) = (&copy, d.file()) { mark_as(&f, c); }
        let size = copy.as_ref().and_then(|c| std::fs::metadata(c).ok()).map_or(0, |m| m.len()).max(d.before.disk.as_ref().map_or(0, |d| d.size));
        d.copied = copy.as_ref().and_then(|c| OnDisk::of(c, None, &stop));
        d.copy = copy.filter(|_| d.copied.is_some()).and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()));
        d.print_first(doc, size);
        d.taken = Some(Instant::now());
        d
    }
    /// Kept before the first step, and so long ago that somebody may have changed it since: a question stood open.
    fn is_old(&self) -> bool { self.steps == 0 && !self.is_new && self.taken.is_none_or(|t| t.elapsed() > PAUSE) }
    /// The same, or it can be seen that somebody has.
    fn is_stale(&self) -> bool { self.is_old() || self.steps == 0 && !self.is_new && self.live.as_ref().is_some_and(|d| self.before.print.is_some() && content(d).ok() != self.text || self.before.is_saved && flag(d, "Saved") == Some(false) || self.is_saved_since(d, &Stop::new())) }
    /// Its file is not as our last step left it, or it lies somewhere else: somebody has saved it since. What the program says of being saved does not tell
    /// who has done that.
    fn is_saved_since(&self, doc: &Thing, stop: &Stop) -> bool { full_name(doc).is_ok_and(|n| !self.is_called(&n)) || self.here().is_some_and(|f| !is_still_in(&f, self.last_disk.as_ref(), stop)) }
    /// Before a step: whether it still is as the last one left it. After a pause all of it is looked at; between two lines of a script only the text
    /// and its file, for that costs next to nothing.
    fn begin(&mut self, place: &Path) {
        let last = self.after.take();
        if last.is_none() { self.had_time(); }
        let Some(doc) = &self.live else { return };
        // What they have saved is theirs, also when it says that it is saved as it did when we left it.
        self.is_torn |= self.steps > 0 && !self.is_torn && self.is_saved_since(doc, &Stop::new());
        if self.is_torn { return; }
        if self.before.print.is_none() {
            // Where nothing can be printed, one that was saved and still says so is as we left it. For any other a copy shows it, or it is not known.
            if let Some(was) = last { self.is_torn = !(was.is_saved && !self.is_doubtful && flag(doc, "Saved") == Some(true)) && (was.inside.is_none() || self.inside_now(doc, place) != was.inside); }
            return;
        }
        self.is_torn = match last {
            // Word itself changes nothing of this in a document that nobody touches: tried with the real one, also while it looks through the spelling.
            Some(State { print: Some(was), .. }) => print(doc).ok() != Some(was),
            Some(_) => true,
            None => self.text.is_none() || content(doc).ok() != self.text,
        };
    }
    /// So long after our last step, and nothing but its text known of how that one left it, somebody can have given it other looks unseen.
    fn had_time(&mut self) { self.is_torn |= self.steps > 0 && self.left.is_some_and(|l| l.elapsed() > PAUSE); }
    /// `by` is what was asked of it: closing or saving it is no step for its undo. Nor is what its program did not take down as one (`is_recorded`).
    fn finish(&mut self, by: By, is_recorded: bool) {
        let Some(doc) = self.live.clone() else { return };
        let full = text(&doc, "FullName");
        let is_gone = full.as_ref().is_err_and(is_closed);
        let is_moved = full.as_ref().is_ok_and(|f| *f != self.full);
        if let Ok(f) = full { self.full = f; }
        let is_saved = flag(&doc, "Saved");
        // Saved by this step, or closed by it: so its file was left by us, and not by them.
        if !self.is_torn && (is_saved == Some(true) || is_gone || is_moved) { self.last_disk = self.here().and_then(|f| glance(&f, self.last_disk.as_ref())); }
        self.was_dirty |= self.before.is_saved && is_saved == Some(false);
        if is_saved == Some(false) { self.unsaved = Some(if self.is_torn { self.here().and_then(|f| glance(&f, None)) } else { self.last_disk.clone() }); }
        self.is_doubtful |= by == By::Anything;
        self.edits += (is_recorded && by != By::Saves) as u32;
        if self.before.print.is_some() && !self.is_torn { self.text = content(&doc).ok(); }
        self.left = Some(Instant::now());
    }
    /// It was closed and opened again, in the middle of it all.
    fn is_again(&mut self, doc: &Thing) {
        self.live = Some(doc.clone());
        self.record = None;
        // It is as its file is: whatever was not saved by then is gone.
        self.was_dirty = false;
        self.unsaved = None;
        self.is_torn = true;
        // It lets itself be changed now, or was opened anew, and its file is as it was when it was first met: so is the document.
        let disk = self.file().and_then(|f| OnDisk::of(&f, self.before.disk.as_ref(), &busy::stop().unwrap_or_default()));
        if self.before.is_saved && disk.is_some() && is_same(&disk, &self.before.disk) && flag(doc, "Saved") == Some(true) {
            (self.is_torn, self.edits, self.after, self.last_disk) = (false, 0, None, disk.clone());
            self.print_first(doc, disk.map_or(0, |d| d.size));
        }
        if self.steps == 0 { self.taken = None; }
    }
    /// It says that it is saved, and what stood in it unsaved has come into no file since: a script or a macro has told it to say so.
    fn is_only_said(&self, now: &State) -> bool {
        // It is as it was, and was saved then.
        if !now.is_saved || self.before.is_saved && now.print.is_some() && now.print == self.before.print { return false; }
        let then = match &self.unsaved { Some(d) => d, None if now.print.is_some() && self.before.print.is_some() => &self.before.disk, None => return false };
        // Where there is no file to look at (in the cloud, or never saved), it counts whether anything was done that could have told it so.
        match self.here() { Some(f) => is_same(&glance(&f, then.as_ref()), then), None => self.is_doubtful }
    }
    /// After the steps of a script: how they have left it. One that does not answer, or not in time, stays as it stands in the middle of a step: it counts as changed, and it
    /// is looked at again the next time.
    fn settle(&mut self, place: &Path) {
        if self.steps == 0 || self.after.is_some() { return; }
        self.had_time();
        let Some(doc) = self.live.clone() else { return };
        let full = full_name(&doc);
        let is_closed = full.as_ref().is_err_and(is_closed);
        if busy::is_stopped() || full.is_err() && !is_closed { return; }
        let stop = busy::stop().unwrap_or_default();
        // Saved by them since our last step: what lies there now is theirs, and not what we have left.
        let is_theirs = self.is_torn || self.is_saved_since(&doc, &stop);
        let mut now = State { is_saved: flag(&doc, "Saved") == Some(true), disk: self.file().and_then(|f| OnDisk::of(&f, self.before.disk.as_ref(), &stop)), ..State::default() };
        if self.before.print.is_some() && !is_closed { now.print = print(&doc).ok(); }
        if busy::is_stopped() { return; }
        self.is_torn = is_theirs || now.print.as_ref().is_some_and(|p| Some(&p.text) != self.text.as_ref());
        if let Ok(f) = full && !self.is_called(&f) { self.full = f; }
        if !self.is_torn && self.full == self.was { self.last_disk = now.disk.clone(); }
        let is_disk_same = is_same(&now.disk, &self.before.disk);
        self.has_saved = !is_disk_same || self.file().is_none() && now.is_saved && !self.is_doubtful && (self.was_dirty || !self.before.is_saved);
        let copy = self.copy.as_ref().map(|c| place.join(c));
        // In doubt it was changed. When it was only saved, it was not: what was in it before is in it still.
        if self.before.print.is_none() && !is_closed { now.inside = self.inside_now(&doc, place); if busy::is_stopped() { return; } }
        self.is_changed = match (&self.before.print, &now.print) {
            (Some(b), Some(a)) => b != a,
            _ if is_closed => match self.file() { Some(f) => !(self.before.is_saved && is_disk_same) && !copy.is_some_and(|c| is_same_inside(&f, &c)), None => !self.before.is_saved || self.was_dirty },
            // What it says of being saved proves nothing: it can be told to say so. One more copy shows it, where that is quick.
            _ if now.inside.is_some() && copy.is_some() => copy.and_then(|c| inside(&c)) != now.inside,
            _ => self.was_dirty || !is_disk_same || !self.before.is_saved || self.is_doubtful,
        };
        // PowerPoint says yes to that and goes when the last of it is let go of, and what was not saved goes along.
        self.is_changed |= self.is_quit && (self.was_dirty || !self.before.is_saved);
        // They would not be asked when they close it, and what they had not saved would be in no file: it says again that it is not. Where it does not let itself
        // be told so, the copy stays.
        if !is_closed && self.is_only_said(&now) { let _ = doc.set("Saved", Any::Bool(false)); now.is_saved = flag(&doc, "Saved") != Some(false); self.is_changed |= now.is_saved; }
        // It is not in its file, whatever it says.
        if self.is_changed && now.is_saved && !is_closed && self.last_disk.is_some() && is_disk_same && self.full == self.was { let mut l = liars(); l.retain(|l| (l.0, &l.1) != (self.pid, &self.full)); if l.len() > 50 { l.remove(0); } l.push((self.pid, self.full.clone(), now.disk.clone())); }
        self.after = Some(now);
    }
}
/// How much a step can have done to a document.
#[derive(Clone, Copy, PartialEq)]
enum By { /** It is saved, closed or shown, and nothing in it is another. */ Saves, Edits, /** Its program was told to do something, or the document to say that it is saved. */ Anything }
fn by(t: &Thing, member: &str, is_set: bool) -> By {
    let first = types::words_in(member).into_iter().next().unwrap_or_default();
    match &*first { "saved" if is_set => By::Anything, _ if is_program(t) || first == "run" => By::Anything, "save" | "close" | "activate" | "select" | "print" | "export" if !is_set => By::Saves, _ => By::Edits }
}
/// What has to be done at the end, also when the person has said stop.
fn at_last<T>(f: impl FnOnce() -> T) -> T { if busy::is_stopped() { within(Duration::from_secs(2), f) } else { f() } }

/// Its own undo takes all until this is let go of as one step.
struct Record(Thing);
impl Record { fn begin(r: &Thing) -> Option<Record> { r.call("StartCustomRecord", vec![Any::Text("Windfall".into())], vec![]).ok().map(|_| Record(r.clone())) } }
impl Drop for Record { fn drop(&mut self) { let _ = self.0.call("EndCustomRecord", vec![], vec![]); } }

// ---- one request

/// What one request changes in documents that are open in other programs. Belongs to the thread that talks to them, inside of [`under`](crate::under).
pub struct Changes { place: PathBuf, docs: Vec<Doc>, copies: usize, /** Documents that lie inside of one of another program (the figures of a chart), and those of that program. */ inner: Vec<(Thing, Vec<Thing>)>, /** A step had to do with a document that could not be looked at. */ is_more: bool, printed: Option<Instant>,
    /** What was made for this and written in, by its name when nobody else could have had it yet. */ made: Vec<String>, /** Since when we know that they have said stop, or that somebody does not answer: nobody is waited for any longer then. */ late: Option<Instant>, /** How long that may still take when the request is over. */ once_more: Duration }
/// What there is of what something can change.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept { /** A copy on the disk of each document that it can change, as it was before. */ All, /** It changes something that is in no document: a mail, how the program itself behaves. */ Nowhere, /** It can change these, and no copy of them could be taken. */ Not(Vec<Document>) }
impl Kept { pub fn is_all(&self) -> bool { *self == Kept::All } fn by(not: Vec<Document>, is_all: bool) -> Kept { if !not.is_empty() { Kept::Not(not) } else if is_all { Kept::All } else { Kept::Nowhere } } }
fn told_of(d: &Thing) -> Document { let full = text(d, "FullName").unwrap_or_default(); Document::of(text(d, "Name").unwrap_or_else(|_| full.clone()), &full) }
/// It is told to go, and all that it has open goes along.
fn is_quit(member: &str) -> bool { matches!(&*member.trim().to_ascii_lowercase(), "quit" | "exit") }
/// By its own word, or because it cannot be told: something is in it that is in no file.
fn is_unsaved(doc: &Thing) -> bool { flag(doc, "Saved") != Some(true) || full_name(doc).is_ok_and(|n| is_liar(doc, &n)) }
/// What would be lost if this program were told to go now. Nothing in one that was begun for the request and that nobody sees: what is in that was made for it, and is kept.
/// Once it stands before the person they may have something of their own in it.
pub fn at_stake(app: &Thing) -> Vec<Document> {
    if start::is_begun(app) && !start::is_before_them(app.pid()) || start::is_folder(app) { return Vec::new(); }
    // One that does not answer, or of whose documents nobody knows where it has them, may have anything in it: a mail that is being written stands on no list.
    match listed(app) { Ok((all, true)) => all.iter().filter(|d| is_unsaved(d)).map(told_of).collect(), _ => vec![Document::of(text(app, "Name").unwrap_or_else(|_| app.name()), "")] }
}
/// What a request has done in the programs that it began, for whoever lets go of them.
#[derive(Debug, Clone, Default)]
pub struct Left { /** The documents that it has changed. */ names: Vec<String>, /** And some that nobody could look at. */ is_more: bool, /** When something was told to print last. */ printed: Option<Instant>, /** They have said stop, and it may be in the middle of something. */ pub(crate) is_late: bool }
impl Left {
    /// It is in no file, and somebody would miss it: it never was in one, or it was changed. One that was only worked out anew when it was opened says as well that it
    /// is not saved.
    pub(crate) fn would_be_missed(&self, doc: &Thing) -> bool { is_unsaved(doc) && (self.is_more || full_name(doc).map_or(true, |n| !is_path(&n) && !is_address(&n) || self.names.contains(&n))) }
    /// Something goes on in it still that would end with it: what Word prints or saves beside its work, a film that PowerPoint makes. Of what that one prints it says
    /// nothing, so it is given a while.
    pub(crate) fn is_at_it(&self, app: &Thing, docs: &[Thing]) -> bool {
        ["BackgroundPrintingStatus", "BackgroundSavingStatus"].iter().any(|n| matches!(app.ask_for(n), Ok(Any::Num(n)) if n > 0.0))
            || docs.iter().any(|d| matches!(d.ask_for("CreateVideoStatus"), Ok(Any::Num(1.0 | 2.0))) || self.printed.is_some_and(|p| p.elapsed() < PRINTS) && thing(d.ask_for("PrintOptions")).is_some_and(|o| flag(&o, "PrintInBackground") == Some(true)))
    }
}
impl Changes {
    /// `place` is the folder of this request (`Keep::place` of wf-files). The copies come to lie there, and a note of them that is enough for
    /// [`undo`], also when this program ends in the middle.
    pub fn new(place: &Path) -> Changes { Changes { place: place.into(), docs: Vec::new(), copies: 0, inner: Vec::new(), is_more: false, printed: None, made: Vec::new(), late: None, once_more: ONCE_MORE } }

    /// The same object, or one that goes by the same name in the same program.
    fn known(&self, doc: &Thing) -> Option<usize> { self.docs.iter().position(|d| d.live.as_ref().is_some_and(|l| l.is(doc))).or_else(|| { let full = full_name(doc).ok()?; self.docs.iter().position(|d| d.is_called(&full) && d.pid == doc.pid()) }) }
    fn index(&mut self, doc: &Thing) -> Option<usize> {
        if let Some(i) = self.known(doc) {
            if let Some(d) = self.docs.get_mut(i) && d.live.as_ref().is_none_or(|l| !l.is(doc) && full_name(l).as_ref().is_err_and(is_closed)) { d.is_again(doc); }
            return Some(i);
        }
        let full = full_name(doc).ok()?;
        if busy::is_stopped() { return None; }
        self.copies += 1;
        self.docs.push(Doc::new(doc, full, &self.place, self.copies));
        self.write();
        Some(self.docs.len() - 1)
    }
    /// What it is given can be changed as well: where something is copied to, or a file that is open and is opened anew.
    fn given(&self, t: &Thing, given: &[Any], out: &mut Vec<Thing>) {
        for a in given {
            match a {
                Any::Thing(g) if !is_program(g) => out.extend(document_of(g)),
                Any::Table(rows) => for r in rows.iter().take(50) { self.given(t, r, out); },
                Any::Text(p) if is_path(p) || is_address(p) => if let Some(app) = if is_program(t) { Some(t.clone()) } else { t.program() } {
                    let one = |n: &str| n.replace('/', "\\").to_lowercase();
                    let is_it = |n: &str| one(n) == one(p);
                    out.extend(all_of(&app).unwrap_or_default().into_iter().find(|d| text(d, "FullName").is_ok_and(|n| is_it(&n))));
                },
                _ => {}
            }
        }
    }
    /// Those that lie inside of a document of another program are changed in that one, and are in no file of their own.
    fn outer(&mut self, docs: Vec<Thing>, is_all: &mut bool) -> Vec<Thing> {
        let mut out = Vec::new();
        for d in docs {
            if self.docs.iter().any(|k| k.live.as_ref().is_some_and(|l| l.is(&d))) { out.push(d); continue; }
            if let Some(i) = self.inner.iter().find(|i| i.0.is(&d)) { *is_all &= !i.1.is_empty(); out.extend(i.1.iter().cloned()); continue; }
            if !is_inside(&d) { out.push(d); continue; }
            let mut all = Vec::new();
            for app in programs(d.pid()).unwrap_or_default() { let front = front(&app); all.extend(all_of(&app).unwrap_or_default()); if let Some(f) = front { all.sort_by_key(|d| !d.is(&f)); } }
            // Which of them it is in cannot be told.
            if all.len() > MOST { all.clear(); }
            *is_all &= !all.is_empty();
            out.extend(all.iter().cloned());
            self.inner.push((d, all));
        }
        out
    }
    /// What it can change, and the names of that of which nobody can say what it is a part of.
    fn about(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any]) -> (Touched, Vec<Document>) {
        let mut on = touched(t, member, is_set);
        self.given(t, given, &mut on.docs);
        let (had, mut is_all) = (on.docs.len(), on.is_all);
        on.docs = self.outer(on.docs, &mut is_all);
        let mut names = if on.is_all && !is_all && had > 0 { vec![Document::of(t.name(), "")] } else { Vec::new() };
        names.extend(on.more.iter().filter(|d| is_unsaved(d)).map(told_of));
        (on, names)
    }
    fn has_copy(&self, i: usize) -> bool { self.docs.get(i).is_some_and(|d| d.is_new || d.copy.as_ref().is_some_and(|c| self.place.join(c).is_file())) }
    /// `is_before`: the step has not begun, and what was kept long before it is kept anew.
    fn find(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any], is_before: bool) -> (Vec<usize>, Kept, Option<Thing>) {
        let from = Instant::now();
        let (on, mut names) = self.about(t, member, is_set, given);
        let mut at = Vec::new();
        for d in &on.docs {
            let i = if from.elapsed() > PATIENCE { None } else { self.index(d) };
            self.is_more |= i.is_none() && !is_before;
            let is_fresh = !is_before || i.is_none_or(|i| !self.docs.get(i).is_some_and(Doc::is_old) || self.keep_anew(i));
            if !(is_fresh && i.is_some_and(|i| self.has_copy(i))) { let one = i.and_then(|i| self.docs.get(i)).map_or_else(|| told_of(d), Doc::document); if !names.contains(&one) { names.push(one); } }
            if let Some(i) = i && !at.contains(&i) { at.push(i); }
        }
        (at, Kept::by(names, on.is_all), on.makes)
    }
    /// Kept anew, as somebody may have changed it since. Where that cannot be done the old copy stays: it lacks what they have done since, so it can be laid
    /// beside, and never comes in the place of anything.
    fn keep_anew(&mut self, i: usize) -> bool {
        let Some((live, full)) = self.docs.get(i).and_then(|d| Some((d.live.clone()?, d.full.clone()))) else { return false };
        self.copies += 1;
        let new = Doc::new(&live, full_name(&live).unwrap_or(full), &self.place, self.copies);
        let Some(at) = self.docs.get_mut(i) else { return false };
        if new.copy.is_none() && at.copy.is_some() { at.is_torn = true; return false; }
        let old = std::mem::replace(at, new).copy;
        let is_kept = at.copy.is_some();
        // First the note of the new one, and then the old one goes.
        self.write();
        if let Some(c) = old { let _ = std::fs::remove_file(self.place.join(c)); }
        is_kept
    }
    fn write(&self) -> bool { write(&self.place, &self.docs) }

    /// Before the person is asked about something: whether a copy of all that it can change is there, or can be had ([`Kept::All`]). Nothing is written and
    /// nothing is told to the program that could empty its Ctrl+Z: it takes no more than some properties that are read. After their yes, and before the
    /// step, [`keep`](Changes::keep) takes the copy, and says so when it could not be had after all.
    pub fn can_keep(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any]) -> Kept {
        let (on, mut names) = self.about(t, member, is_set, given);
        for d in &on.docs {
            if self.known(d).is_some_and(|i| self.has_copy(i) && !self.docs.get(i).is_some_and(Doc::is_old)) || full_name(d).is_ok_and(|f| can_be_copied(d, &f)) { continue; }
            let one = told_of(d);
            if !names.contains(&one) { names.push(one); }
        }
        Kept::by(names, on.is_all)
    }
    /// Before something is asked of `t` that may change a document, and after the person has said yes to it where they were asked: whether there is a copy on
    /// the disk of all that it can change, as it was before the first change of this request. It is taken now when there is none yet, or when that one was
    /// taken before a question stood open. `given` is what goes along with it: a range of another workbook that it is copied to is changed too.
    pub fn keep(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any]) -> Kept { self.find(t, member, is_set, given, true).1 }

    /// Does it, as one step for Ctrl+Z where the program has that, and remembers how it left the document.
    pub fn step<T>(&mut self, t: &Thing, member: &str, is_set: bool, given: &[Any], f: impl FnOnce() -> T) -> T {
        let (at, _, makes) = self.find(t, member, is_set, given, false);
        let by = by(t, member, is_set);
        if types::words_in(member).first().is_some_and(|w| w == "print") { self.printed = Some(Instant::now()); }
        let is_quit = is_quit(member) && is_program(t);
        let mut is_first = false;
        for i in &at {
            let Some(d) = self.docs.get(*i) else { continue };
            if d.is_stale() { self.keep_anew(*i); }
            if let Some(d) = self.docs.get_mut(*i) { is_first |= d.steps == 0 || d.after.is_some(); d.begin(&self.place); d.steps = d.steps.saturating_add(1); d.is_changed = true; d.is_quit |= is_quit; }
        }
        // Should this program end now, there is still a way back.
        if is_first { self.write(); }
        let had = makes.as_ref().map(|a| all_of(a).unwrap_or_default());
        let record = at.iter().find_map(|i| self.docs.get(*i)?.record.as_ref()).and_then(Record::begin);
        let is_recorded = record.is_some();
        let r = f();
        let ends = |c: &mut Changes| {
            drop(record);
            for i in &at { if let Some(d) = c.docs.get_mut(*i) { d.finish(by, is_recorded); } }
            if let (Some(app), Some(had)) = (makes, had) {
                let had: Vec<String> = had.iter().filter_map(|d| text(d, "FullName").ok()).collect();
                for d in all_of(&app).unwrap_or_default() {
                    // Never saved, and not there before.
                    if let Ok(full) = text(&d, "FullName") && !had.contains(&full) && text(&d, "Path").is_ok_and(|p| p.is_empty()) { c.docs.push(Doc { pid: d.pid(), live: Some(d), name: full.clone(), was: full.clone(), full, is_new: true, ..Doc::default() }); }
                }
            }
            // Cut off before the end: by which name it goes now is not known for certain.
            c.is_more |= busy::is_stopped();
        };
        if busy::is_stopped() { within(self.time_left(), || ends(self)) } else { (self.late, self.once_more) = (None, ONCE_MORE); ends(self) }
        r
    }
    /// They have said stop.
    fn time_left(&mut self) -> Duration { AFTER_STOP.saturating_sub(self.late.get_or_insert_with(Instant::now).elapsed()) }
    /// After each script: how it has left the documents is looked at while nobody else has had time to change them.
    pub fn settle(&mut self) {
        // From here on the person may have written in it. What we have written in it ourselves need not be in a file, also when it has one by now.
        self.made.extend(self.docs.iter().filter(|d| d.is_new && d.steps > 0).map(|d| d.full.clone()));
        self.docs.retain(|d| !d.is_new);
        let is_settled = |c: &Changes| c.docs.iter().all(|d| d.steps == 0 || d.after.is_some());
        if is_settled(self) { return; }
        let (from, is_cut) = (Instant::now(), busy::is_stopped());
        let most = if is_cut { self.time_left() } else if self.late.is_some() { self.once_more } else { Duration::from_secs(20) };
        if most.is_zero() { return; }
        within(most, || for d in &mut self.docs { d.settle(&self.place); });
        if !is_cut && self.late.is_some() { self.once_more = self.once_more.saturating_sub(from.elapsed()); }
        if !is_settled(self) { self.late.get_or_insert(from); }
        self.write();
    }
    /// For whoever lets go of the programs that were begun for this. After [`settle`](Changes::settle).
    pub fn left(&self) -> Left { Left { names: self.docs.iter().filter(|d| d.is_left()).flat_map(|d| [d.was.clone(), d.full.clone()]).chain(self.made.iter().cloned()).collect(), is_more: self.is_more, printed: self.printed, is_late: self.late.is_some() } }
    /// A copy of what stands unsaved in the programs that were begun for this, where they end and nobody will ever have seen them: it counts as changed, and is laid
    /// before the person when they want it back.
    pub fn keep_left(&mut self) {
        let left = self.left();
        // After a stop the app waits for ten seconds until all of us is gone.
        within(Duration::from_secs(if left.is_late { 3 } else { 20 }), || for doc in start::begun().iter().flat_map(|a| all_of(a).unwrap_or_default()) {
            if !left.would_be_missed(&doc) { continue; }
            let Ok(full) = full_name(&doc) else { continue };
            self.copies += 1;
            let new = Doc::new(&doc, full, &self.place, self.copies);
            if new.copy.is_none() { log::note("office", "a document that is not saved could not be copied"); continue; }
            // One that was in no file before either is not wanted back as it was half-way.
            if let Some(i) = self.known(&doc).filter(|i| self.docs.get(*i).is_some_and(|d| !is_path(&d.was) && !is_address(&d.was))) && let Some(c) = self.docs.remove(i).copy { let _ = std::fs::remove_file(self.place.join(c)); }
            // By its name alone: the file of it, if there is one, is another.
            self.docs.push(Doc { was: new.name.clone(), full: new.name.clone(), before: State::default(), after: Some(State::default()), steps: 1, is_changed: true, live: None, record: None, ..new });
        });
        if !self.docs.is_empty() { self.write(); }
    }
    /// Whether there is something to take back so far.
    pub fn has_changed(&self) -> bool { self.docs.iter().any(Doc::is_ours) }
    /// The request is over: the documents that it has changed and that [`undo`] can do something about. None, and there is nothing to offer.
    pub fn end(mut self) -> Vec<Document> {
        self.settle();
        if self.docs.is_empty() { return Vec::new(); }
        // One without a way back is noted as well: whoever wants all of it undone has to hear that it was not.
        self.docs.retain(|d| { let is = d.is_left(); if !is && let Some(c) = &d.copy { let _ = std::fs::remove_file(self.place.join(c)); } is });
        if self.docs.is_empty() { let _ = std::fs::remove_file(self.place.join(NOTES)); } else if !self.write() && !self.place.join(NOTES).is_file() { return Vec::new(); }
        self.docs.iter().filter(|d| d.is_ours()).map(Doc::document).collect()
    }
}
impl Doc {
    /// Changed by us.
    fn is_left(&self) -> bool { self.steps > 0 && self.is_changed }
    /// Changed, and there is a way back.
    fn is_ours(&self) -> bool { self.is_left() && (self.copy.is_some() || self.can_step_back()) }
    fn can_step_back(&self) -> bool { !self.is_torn && self.before.print.is_some() && self.after.as_ref().is_some_and(|a| a.print.is_some()) }
}
/// False when nothing can be written there: then [`undo`] will know nothing of it either.
fn write(place: &Path, docs: &[Doc]) -> bool {
    let _ = std::fs::create_dir_all(place);
    let r = wf_base::files::write_json(&place.join(NOTES), &obj! { "Documents": Json::List(docs.iter().map(Doc::json).collect()) });
    if let Err(e) = &r { log::note("office", format!("what was kept of documents could not be noted: {:?}", e.kind())); }
    r.is_ok()
}

// ---- the way back

/// Takes back what a request has changed in documents, the last one first: `place` is what [`Changes::new`] was given. `home` is a folder of the
/// person's (Documents) for what has no place of its own. As often as they like: what is done is not done twice. Empty when there is nothing.
pub fn undo(place: &Path, home: &Path, stop: &Stop) -> Vec<(Document, Undone)> {
    let not = |name: &str, again: Again| (Document::of(name.into(), ""), Undone::Not(Hindrance::new("what is known of it cannot be read", again)));
    // None: nothing was changed in documents. What is there and cannot be read is another matter: something was, and nobody may say that it is undone.
    let j = match wf_base::files::read_json(&place.join(NOTES)) { Ok(Some(j)) => j, Ok(None) => return Vec::new(), Err(_) => return vec![not("", if std::fs::read(place.join(NOTES)).is_ok() { Again::Never } else { Again::Later })] };
    let mut out = Vec::new();
    let mut docs: Vec<Doc> = j.get("Documents").list().iter().filter_map(|d| { let r = Doc::read(d); if r.is_none() { out.push(not(d.get("Name").text(), Again::Never)); } r }).collect();
    busy::under(stop, || for i in (0..docs.len()).rev() {
        let Some(d) = docs.get_mut(i).filter(|d| d.is_left()) else { continue };
        if !d.is_ours() { out.push((d.document(), Undone::Not(d.no_copy(Again::Never)))); continue; }
        let r = if stop.is_set() { Undone::Not(Hindrance::stopped()) } else { d.take_back(place, home, stop) };
        match &r { Undone::Whole | Undone::There => if d.end.is_none() { d.end = Some(End::Back); }, Undone::Beside(p, w) => d.end = Some(End::Beside(p.clone(), *w)), Undone::Not(_) => {} }
        out.push((d.document(), r));
        write(place, &docs);
    });
    out
}
fn refused(stop: &Stop) -> Hindrance { if stop.is_set() { Hindrance::stopped() } else { Hindrance::new(busy::REFUSES, Again::WhenFree) } }
impl Doc {
    fn take_back(&self, place: &Path, home: &Path, stop: &Stop) -> Undone {
        match &self.end {
            // Unless they have put it on again themselves since, with Ctrl+Y.
            Some(End::Back) => return match self.open_now() { Ok(Some(doc)) if self.is_on_again(&doc) => match self.step_back(&doc) { Ok(done) => done, Err(Some(why)) => self.lay(place, home, why, stop), Err(None) => Undone::Not(refused(stop)) }, _ => Undone::There },
            Some(End::Beside(p, w)) => return if p.is_file() { Undone::Beside(p.clone(), *w) } else { self.lay(place, home, *w, stop) }, None => {} }
        let doc = match self.open_now() { Ok(d) => d, Err(e) => return Undone::Not(if stop.is_set() { Hindrance::stopped() } else { Hindrance::new(e.words, Again::WhenFree) }) };
        let file = self.file();
        let now = file.as_ref().and_then(|f| OnDisk::of(f, None, stop));
        if stop.is_set() { return Undone::Not(Hindrance::stopped()); }
        let is_as_before = self.before.is_saved && self.before.disk.is_some() && is_same(&now, &self.before.disk);
        if let Some(doc) = doc {
            let why = match self.step_back(&doc) { Ok(done) => return done, Err(Some(why)) => why, Err(None) => return Undone::Not(refused(stop)) };
            // Closed without being saved, and opened again: it says that it is saved, and did not when we left it.
            if is_as_before && self.full == self.was && self.after.as_ref().is_some_and(|a| !a.is_saved) && flag(&doc, "Saved") == Some(true) { return Undone::There; }
            return self.lay(place, home, why, stop);
        }
        let Some(file) = file else { return self.lay(place, home, Why::Closed, stop) };
        if now.is_none() { return self.lay(place, home, Why::Gone, stop); }
        // In a program that cannot be reached, with who knows what in it.
        if is_held(&file, stop) { return self.lay(place, home, Why::Held, stop); }
        if is_as_before || self.copy.as_ref().is_some_and(|c| { let (f, c) = (file.clone(), place.join(c)); disk(stop, 30, move || is_same_inside(&f, &c)) == Some(true) }) { return Undone::There; }
        // Only what is still letter for letter as we left it is written over, and only when nobody else has written in it between our steps.
        let left = self.after.as_ref().and_then(|a| a.disk.as_ref()).filter(|a| !self.is_torn && a.sum.is_some() && !self.before.disk.as_ref().is_some_and(|b| a.is(b)));
        if let (Some(now), Some(left)) = (&now, left) && now.sum.is_some() && now.is(left) {
            return match self.write_over(&file, left, place, stop) { Ok(()) => Undone::Whole, Err(why) => self.lay(place, home, why, stop) };
        }
        self.lay(place, home, if is_same(&now, &self.before.disk) { Why::Closed } else { Why::Newer }, stop)
    }

    fn is_on_again(&self, doc: &Thing) -> bool { let (Some(b), Some(a)) = (&self.before.print, self.after.as_ref().and_then(|a| a.print.as_ref())) else { return false }; print(doc).is_ok_and(|p| p.is_written_as(a) && !p.is_back(b, a) && (!a.is_but_for_tongue(b) || p.speaks_as(a, b))) }
    /// The document itself, when its program still has it open. An error when the program is there and takes no orders.
    fn open_now(&self) -> Is<Option<Thing>> {
        let mut others = Vec::new();
        for app in programs(self.pid)? {
            let all = match all_of(&app) { Ok(a) => a, Err(e) if is_gone(e.code) => continue, Err(e) => return Err(e) };
            for d in all.into_iter().chain(front(&app)) { match text(&d, "FullName").or_else(|_| text(&d, "Name")) { Ok(n) if n == self.full => return Ok(Some(d)), _ => others.push(d) } }
        }
        // They have saved it under another name since. It is known by what is in it, as long as nothing was added.
        let Some(after) = self.after.as_ref().and_then(|a| a.print.as_ref()).filter(|_| self.can_step_back()) else { return Ok(None) };
        Ok(others.into_iter().find(|d| d.has("Undo") && content(d).is_ok_and(|t| t == after.text) && print(d).is_ok_and(|p| p.is_written_as(after))))
    }

    /// With the program's own undo, and only as far as it is certain that every step of it is ours. What it came to; or why it cannot be done so, and
    /// then the document is as it was found; or nothing, when it does not answer.
    fn step_back(&self, doc: &Thing) -> Result<Undone, Option<Why>> {
        let Some(before) = &self.before.print else { return Err(Some(Why::NoWay)) };
        let now = match print(doc) { Ok(p) => p, Err(e) if busy::is_busy(e.code) || e.is(E_ABORT) || e.is(RPC_E_CALL_CANCELED) => return Err(None), Err(_) => return Err(Some(Why::NoWay)) };
        let after = self.after.as_ref().and_then(|a| a.print.as_ref());
        let Some(after) = after else { return if now == *before { Ok(Undone::There) } else { Err(Some(Why::Newer)) } };
        // Whether changes are tracked its undo knows nothing of, but that can be set. Not when they have done so themselves.
        let is_tracking = before.all.is_tracked != after.all.is_tracked && now.all.is_tracked == after.all.is_tracked;
        let track = || !is_tracking || doc.set("TrackRevisions", Any::Bool(before.all.is_tracked)).is_ok() && flag(doc, "TrackRevisions") == Some(before.all.is_tracked);
        // They have pressed Ctrl+Z themselves, or there was nothing for it to take back.
        // Unless all is there still that our last step left, and some of it was not there before: a style of ours and nothing else is no "it was so already".
        let has_ours = now == *after && now.all.rest != before.all.rest;
        if !has_ours && now.is_back(before, after) { let r = if is_tracking { Undone::Whole } else { Undone::There }; return if !track() { Err(Some(Why::NoWay)) } else if self.save_again(doc) { Ok(r) } else { Err(Some(Why::Held)) }; }
        // What it says of itself, and its settings: there is no way back for those, and nothing is tried.
        let is_written = !after.is_written_as(before) || (&after.all.rest, &after.all.tongue) != (&before.all.rest, &before.all.tongue);
        // Only from what is in all of it as our last step left it: what they have done since stands on the same list, or in what the list knows nothing of.
        if !self.can_step_back() || now != *after { return Err(Some(Why::Newer)); }
        if !is_written { return Err(Some(Why::NoWay)); }
        let was_saved = flag(doc, "Saved") == Some(true);
        let by = |name: &str| matches!(doc.call(name, vec![Any::Num(1.0)], vec![]), Ok(Any::Bool(true)));
        // How many it took until it looked the same. More than we have put on the list ourselves are never taken back.
        let (mut n, mut like, mut is_back) = (0, None, false);
        while n < self.edits && !busy::is_stopped() && by("Undo") {
            n += 1;
            let p = if content(doc).is_ok_and(|t| t == before.text) { print(doc).ok().filter(|p| p.is_back(before, after)) } else { None };
            is_back = p.as_ref().is_some_and(|p| p.all.tongue == before.all.tongue && p.all.rest == before.all.rest);
            if is_back { break; }
            if p.is_some() { like = like.or(Some(n)); } else if like.is_some() { break; }
        }
        // Too far, or not where it began since some step was not ours: that much is done again.
        let is_stopped = busy::is_stopped();
        let to = if is_back { n } else if is_stopped || has_ours && now.is_back(before, after) { 0 } else { like.unwrap_or(0) };
        let again = |to: u32, n: u32| within(Duration::from_secs(15), || (to..n).all(|_| by("Redo")) && (to == n || print(doc).is_ok_and(|p| if to == 0 { p.is_written_as(&now) } else { p.is_back(before, after) })));
        let is_found = again(to, n);
        // Nothing in it is another, so nobody has to be asked whether to save it.
        if to == 0 && n > 0 && is_found && was_saved { at_last(|| { let _ = doc.set("Saved", Any::Bool(true)); }); }
        if to > 0 && is_found {
            let is_set = track();
            if is_set && self.save_again(doc) { return Ok(Undone::Whole); }
            // Ours stands in its file, and that cannot be written to: then it stays in the document as well, and is not said to be undone.
            if is_set && is_tracking { let _ = doc.set("TrackRevisions", Any::Bool(after.all.is_tracked)); }
            if !again(0, to) { log::note("office", "a document could not be put back as it was found"); } else if was_saved { at_last(|| { let _ = doc.set("Saved", Any::Bool(true)); }); }
            return Err(Some(if is_set { Why::Held } else { Why::NoWay }));
        }
        if !is_found { log::note("office", "a document could not be put back as it was found"); }
        Err(if is_stopped { None } else { Some(Why::NoWay) })
    }
    /// What our step had saved is on the disk as well. False when it cannot be saved.
    fn save_again(&self, doc: &Thing) -> bool { !(self.has_saved && self.after.as_ref().is_some_and(|a| a.is_saved) && flag(doc, "Saved") == Some(false) && text(doc, "Path").is_ok_and(|p| !p.is_empty())) || doc.call("Save", vec![], vec![]).is_ok() }

    fn no_copy(&self, again: Again) -> Hindrance { Hindrance::new(format!("no copy of {} as it was before is there", self.name), again) }
    /// Its copy, letter for letter as it was taken.
    fn whole_copy(&self, place: &Path, stop: &Stop) -> Option<PathBuf> { let c = place.join(self.copy.as_ref()?); let was = self.copied.as_ref()?; OnDisk::of(&c, None, stop).filter(|n| n.is(was)).map(|_| c) }
    /// The copy in the place of the file, which is closed and still as we left it.
    fn write_over(&self, file: &Path, left: &OnDisk, place: &Path, stop: &Stop) -> Result<(), Why> {
        let copy = self.whole_copy(place, stop).ok_or(Why::Closed)?;
        if copy.extension().map(|e| e.to_ascii_lowercase()) != file.extension().map(|e| e.to_ascii_lowercase()) { return Err(Why::NoWay); }
        let (file, left) = (file.to_path_buf(), left.clone());
        // What stood in it goes to our copies, and not away: Excel gives no word of what somebody writes between two lines of a script, and it would be in here.
        let away = place.join(format!("left {}", self.copy.as_deref().unwrap_or("")));
        disk(stop, 60, move || {
            let own = sum(format!("{}{}", file.display(), wf_base::time::now()).as_bytes());
            let near = |ending: &str| file.with_file_name(format!("~wf{}.{ending}", own.get(..12).unwrap_or("")));
            let (new, old) = (near("tmp"), near("old"));
            let done = std::fs::copy(&copy, &new).map_err(|_| Why::Held).and_then(|_| {
                if !OnDisk::of(&file, None, &Stop::new()).is_some_and(|n| n.sum.is_some() && n.is(&left)) { return Err(Why::Newer); }
                // Its rights and the day it was made stay. Without a name for the old one there could be none at all when it fails half-way.
                let [a, b, c] = [&file, &new, &old].map(|p| HSTRING::from_wide(&std::path::absolute(p).map_or_else(|_| p.clone(), long).as_os_str().encode_wide().collect::<Vec<u16>>()));
                unsafe { ReplaceFileW(&a, &b, &c, REPLACE_FILE_FLAGS(REPLACEFILE_IGNORE_MERGE_ERRORS.0 | REPLACEFILE_IGNORE_ACL_ERRORS.0), None, None) }.map_err(|_| Why::Held)
            });
            if !file.exists() && std::fs::rename(&old, &file).is_err() { return Err(Why::Gone); }
            if done.is_ok() && std::fs::rename(&old, &away).is_err() { let _ = std::fs::copy(&old, &away); }
            for p in [&new, &old] { let _ = std::fs::remove_file(p); }
            done
        }).unwrap_or(Err(Why::Held))
    }

    /// The copy as a file of the person's: "Budget (earlier).xlsx", where the document lies, or in `home`. Never over anything, and never twice.
    fn lay(&self, place: &Path, home: &Path, why: Why, stop: &Stop) -> Undone {
        let Some(copy) = self.whole_copy(place, stop) else {
            if stop.is_set() { return Undone::Not(Hindrance::stopped()); }
            // Only a disk that does not answer may do so later. What is gone or broken stays so.
            let c = self.copy.as_ref().map(|c| place.join(c));
            let is_there = c.is_none_or(|c| disk(&Stop::new(), GLANCE, move || c.is_file()).is_some());
            return Undone::Not(self.no_copy(if is_there { Again::Never } else { Again::Later }));
        };
        let name = wf_base::files::name_for(split(&self.name).0, 120);
        let ending = copy.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let mut last = String::new();
        // Beside it, unless the way there is so long that its program, which could open the document itself, could not open what lies beside it.
        let own = self.file().and_then(|f| Some((f.parent()?.to_path_buf(), units(f.as_os_str()))));
        let most = Some(if ending.starts_with(".xl") { 218 } else { 259 }).filter(|m| own.as_ref().is_none_or(|o| o.1 <= *m));
        let own = own.map(|o| o.0);
        for (dir, most) in own.clone().map(|d| (d, most)).into_iter().chain([(home.to_path_buf(), None)]).chain(own.filter(|_| most.is_some()).map(|d| (d, None))).filter(|d| d.0.is_absolute()) {
            let Some(stem) = stem_for(&name, &dir, &ending, most) else { continue };
            let (from, ending) = (copy.clone(), ending.clone());
            match disk(stop, 60, move || beside(&from, &dir, &stem, &ending)) { Some(Ok(p)) => return Undone::Beside(plain(p), why), Some(Err(e)) => last = e.to_string(), None => last = if stop.is_set() { STOPPED.into() } else { "the disk does not answer".into() } }
            if stop.is_set() { break; }
        }
        Undone::Not(Hindrance::new(format!("{} as it was before could not be written beside it: {last}. It lies here: {}", self.name, copy.display()), Again::Later))
    }
}
/// As a person and their programs write it, without the mark that tells Windows to let a long one through.
fn plain(p: PathBuf) -> PathBuf {
    let Some(t) = p.to_str() else { return p };
    if let Some(net) = t.strip_prefix(r"\\?\UNC\") { return format!(r"\\{net}").into(); }
    t.strip_prefix(r"\\?\").filter(|t| is_path(t)).map(PathBuf::from).unwrap_or(p)
}
/// As Windows counts how long a path is.
fn units(p: &OsStr) -> usize { p.encode_wide().count() }
/// Without the old limit for how long a path may be.
fn long(p: PathBuf) -> PathBuf {
    const B: u16 = b'\\' as u16;
    let w: Vec<u16> = p.as_os_str().encode_wide().collect();
    let (head, rest) = match w.as_slice() { [_, c, B, ..] if *c == b':' as u16 => ("\\\\?\\", &w[..]), [B, B, x, ..] if !matches!(*x, 0x3F | 0x2E) => ("\\\\?\\UNC\\", &w[2..]), _ => return p };
    if w.len() < 240 { return p; }
    let mut to = OsString::from(head);
    to.push(OsString::from_wide(rest));
    to.into()
}
/// The first part of the name for what is laid there, cut where the whole would be longer than `most` or than Windows lets a name be. None where too
/// little of it would be left to know it by.
fn stem_for(name: &str, dir: &Path, ending: &str, most: Option<usize>) -> Option<String> {
    let rest = units(OsStr::new(" (earlier 999)")) + units(OsStr::new(ending));
    let room = most.map_or(Some(usize::MAX), |m| m.checked_sub(units(dir.as_os_str()) + 1 + rest))?.min(255 - rest);
    let (mut n, mut stem) = (0, String::new());
    for c in name.chars() { n += c.len_utf16(); if n > room { if room < 8 { return None; } break; } stem.push(c); }
    stem.truncate(stem.trim_end_matches(['.', ' ']).len());
    Some(stem)
}
fn beside(copy: &Path, dir: &Path, stem: &str, ending: &str) -> std::io::Result<PathBuf> {
    let size = std::fs::metadata(copy)?.len();
    for n in 1..1000 {
        let to = dir.join(if n == 1 { format!("{stem} (earlier){ending}") } else { format!("{stem} (earlier {n}){ending}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(f) => { drop(f); return std::fs::copy(copy, &to).map(|_| to.clone()).inspect_err(|_| { let _ = std::fs::remove_file(&to); }); }
            // The very same, laid there before.
            Err(_) if std::fs::metadata(&to).is_ok_and(|m| m.is_file() && m.len() == size) && std::fs::read(&to).is_ok_and(|a| std::fs::read(copy).is_ok_and(|b| a == b)) => return Ok(to),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists || to.exists() => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("a thousand earlier ones lie there"))
}
/// It is in another program than the one it was reached through.
fn is_inside(d: &Thing) -> bool {
    #[cfg(test)]
    if crate::pretend::running(0).is_some() { return text(d, "FullName").ok().and_then(|n| crate::pretend::lives_in(&n, d.pid())).is_some_and(|p| p != d.pid()); }
    d.pid() != 0 && d.raw().map(start::pid_of).is_some_and(|p| p != 0 && p != d.pid())
}
/// Those that a process is, by its windows, also when nobody sees them. An error when it is there with a box open, and cannot be asked. Nothing of them is held on to:
/// Excel would not go when the person closes it.
fn programs(pid: u32) -> Is<Vec<Thing>> {
    #[cfg(test)]
    if let Some(all) = crate::pretend::running(pid) { return Ok(all); }
    if pid == 0 { return Ok(Vec::new()); }
    let desk = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.map_or(0, |d| d.0 as isize);
    let (seen, unseen): (Vec<_>, Vec<_>) = busy::windows_of(desk).into_iter().filter(|h| busy::pid_of(*h) == pid).partition(|h| unsafe { IsWindowVisible(*h) }.as_bool());
    if let Some(t) = seen.iter().find_map(|h| start::of_window(h.0 as isize)) { return Ok(vec![t]); }
    if seen.iter().any(|h| !unsafe { IsWindowEnabled(*h) }.as_bool()) { return Err(No::new(RPC_E_CALL_REJECTED, busy::REFUSES)); }
    // One that has hung is not asked in any other way: it would not answer there either.
    if seen.iter().chain(&unseen).any(|h| unsafe { IsHungAppWindow(*h) }.as_bool()) { return Ok(Vec::new()); }
    // One that nobody sees has its file open all the same, and what we have changed in it: its windows answer, or it stands on Windows' own list.
    let from = Instant::now();
    Ok(unseen.iter().take_while(|_| from.elapsed() < Duration::from_secs(1)).find_map(|h| start::of_unseen(h.0 as isize)).or_else(|| start::listed(pid)).into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::GUID;
    /// What the libraries of Office say of their documents. They are only read: nothing is started. Where there is no Office there is nothing to see.
    #[test]
    fn in_the_libraries_of_office() {
        crate::com::ready();
        for (lib, major, one, all, doc) in [(0x00020813_0000_0000_c000_000000000046u128, 1, "ActiveWorkbook", "Workbooks", "Range"), (0x00020905_0000_0000_c000_000000000046, 8, "ActiveDocument", "Documents", "Selection"), (0x91493440_5a91_11cf_8700_00aa0060263b, 2, "ActivePresentation", "Presentations", "Shape")] {
            let lib = Lib::get((GUID::from_u128(lib), major, 0));
            let kind = |n: &str| lib.all().kinds.iter().find(|k| *k.name == *n || *k.name == *format!("_{n}")).cloned();
            let Some(app) = kind("Application") else { eprintln!("{one}: not here"); continue };
            let at = Instant::now();
            let (f, l) = (fronts(&app), lists(&app));
            eprintln!("{f:?} {l:?} in {:?}", at.elapsed(), f = f.iter().map(|f| &f.0).collect::<Vec<_>>());
            assert_eq!((f.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), l), (vec![one], vec![all.to_string()]));
            let d = &f[0].1;
            assert!(d.member("SaveCopyAs").is_some() && is_document_kind(d) && !is_document_kind(&app));
            assert!(!is_document_kind(&kind(doc).unwrap()));
            eprintln!("  documents by their looks: {:?}; {doc} is about {:?}; SaveCopyAs takes {:?}", lib.all().kinds.iter().filter(|k| is_document_kind(k)).map(|k| k.name.to_string()).collect::<Vec<_>>(), about(&kind(doc).unwrap()), d.member("SaveCopyAs").map(|m| m.params.iter().map(|p| p.name.clone()).collect::<Vec<_>>()));
            let list = app.member(all).and_then(|m| gives(m)).unwrap();
            assert!(list.is_list() && made_of(&list).is_some_and(|k| is_document_kind(&k)));
            assert_eq!(app.member("UndoRecord").is_some(), d.member("WordOpenXML").is_some());
            // What came from the internet stands in a window of its own, which knows its document by the name of its kind.
            assert_eq!(kind("ProtectedViewWindow").map(|k| about(&k)), Some(vec![one.trim_start_matches("Active").to_string()]), "{one}");
            assert!(d.member("TrackRevisions").is_some() == (one == "ActiveDocument") && d.member("Sheets").is_some() == (one == "ActiveWorkbook"));
        }
    }
    #[test]
    fn names_and_paths() {
        for (n, is) in [("Budget.xlsx", ("Budget", "xlsx")), ("Book1", ("Book1", "")), (".docx", (".docx", "")), ("v1.2 final", ("v1.2 final", "")), ("a.b.docm", ("a.b", "docm")), ("å.", ("å.", "")), ("", ("", ""))] { assert_eq!(split(n), is); }
        let far = "x".repeat(250);
        assert_eq!(long(PathBuf::from(format!("C:\\{far}"))), PathBuf::from(format!("\\\\?\\C:\\{far}")));
        assert_eq!(long(PathBuf::from(format!("\\\\pc\\{far}"))), PathBuf::from(format!("\\\\?\\UNC\\pc\\{far}")));
        assert_eq!(long(PathBuf::from("C:\\a")), PathBuf::from("C:\\a"));
    }
}
