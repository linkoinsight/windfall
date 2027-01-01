//! Everything a script can call, and the way each of them goes: found, judged, asked about, found again, done, kept, told.
use crate::line::{Asked, FromWorker, Given, Left, Shown};
use crate::paths::{aims_of, closed_to_apps, either, leads_elsewhere, other_names, own_folder, placed, real_file, real_place, runs, short, taken_by, theirs_in};
use crate::names;
use crate::out::{Out, Read, host, is_near, plain_address};
use crate::place::{before_the_star, in_folder, may_do_both, may_matter, only_moves, scripts_of, thing_of, without_keys};
use crate::screen::Screen;
use crate::things::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::obj;
use wf_base::stop::Stop;
use wf_base::text::{cut, one_line};
use wf_eyes::{Kind, Blind, Control, Of, Part, Picture, Rect, Scene, Shot, ShutOut, Window};
use wf_files::{Changed, Keep};
use wf_hands::{Before, Button, Click, Done, Found, Keys, Look, Openable, Place, Seen, Set, Snag, Target, Trouble, Way, Write};
use wf_lang::{Args, Fault, Host, Machine, Val, kind_of};
use wf_safe::{Act, FileAct, Judge, Mode, Opens, Reply, Thing, Verdict, Who};

pub type Is<T> = Result<T, Fault>;

/// How long the thing it names may take to come, when nobody has said.
const COMES: Duration = Duration::from_millis(6000);
/// The same when nothing has been done for a while, so that nothing is on its way.
const IS_THERE: Duration = Duration::from_millis(1500);
/// How often it is looked whether what a ring is round is still there.
const RING_LOOKS: Duration = Duration::from_millis(500);

/// The request whose sentence is known to be over, and whether the app has gone: what the thread that runs the scripts hears past what it is at.
#[derive(Clone, Default)]
pub struct Sure(Arc<Mutex<String>>, Arc<AtomicBool>);
impl Sure {
    pub fn set(&self, request: &str) { if let Ok(mut r) = self.0.lock() { *r = request.into(); } }
    fn is(&self, request: &str) -> bool { self.0.lock().is_ok_and(|r| *r == request) }
    /// Nobody is there any more who wants anything done.
    pub fn nobody(&self) { self.1.store(true, Ordering::SeqCst); }
    pub fn is_nobody(&self) -> bool { self.1.load(Ordering::SeqCst) }
}

/// Keys that may have opened something, and what was in front and had the keyboard until then. `is_seen`: that is known, and not only which window they were for.
struct Opening { keys: String, at: Instant, front: Option<wf_eyes::WinId>, focus: Option<Control>, is_seen: bool }

/// One thing that was done.
#[derive(Debug, Clone)]
pub struct Did { pub what: String, pub seen: Seen }

/// What belongs to the request and script that is running.
pub(crate) struct Now {
    pub id: u64, pub given: Given, judge: Judge, mode: Mode, stop: Stop, /** When the request came. */ since: std::time::SystemTime,
    pub acts: Vec<Did>, pub printed: Vec<String>, printed_size: usize, pub pictures: Vec<Vec<u8>>,
    /// The answer, when done() was called.
    pub finished: Option<String>,
    /// And the person has been told it.
    pub is_told: bool,
    /// The last reading of the screen that the assistant knows, or will when it hears what came of this script.
    pub scene: Option<Arc<Scene>>,
    /// Something was done on the screen, or looked for there: what is there now is told.
    pub on_screen: bool, pub looked: bool, last_act: Option<Instant>,
    /// What was read on this computer for this request, so that it is noticed when it is to leave it.
    read: Read, /** The script itself went and got something: see [`World::has_read`]. */ has_fetched: bool, /** A text they had marked came along with what they said. */ has_marked: bool, /** Out of the person's own things: see [`World::has_read_theirs`]. */ has_private: bool,
    keep: Option<Keep>, /** What stood in windows, each with what was done there. */ befores: Vec<(Before, Shown)>, /** The person was asked about what is done next. */ agreed: bool, /** What the next question is about and could not be put back. */ lost: Vec<String>,
    /// Done on the screen and nobody knows a way back: after they were asked, or written, drawn, dragged and pressed there. Told by name when they ask for it to be undone.
    lasting: Vec<Shown>, /** What is done next is of that kind, unless it turns out that there is a way back. */ lasts: bool, /** What was done last is in it. */ has_lasted: bool, copied: HashSet<String>, /** Documents without a copy that they have said yes to all the same. */ bare: HashSet<String>, /** Documents off the net that they have let in, in small letters. */ let_in: HashSet<String>, /** What is changed in documents that are open in other programs. */ docs: Option<wf_office::Changes>,
    /// Switches of other programs that its scripts have turned, as they stood before.
    switches: wf_office::Switches,
}

pub struct World {
    pub(crate) screen: Box<dyn Screen>,
    me: Weak<World>,
    tell: Box<dyn Fn(FromWorker)>,
    answers: Receiver<(u64, Json)>,
    /// The person may still be speaking when a script begins.
    sure: Sure,
    pub(crate) now: RefCell<Now>,
    asked: Cell<u64>,
    /// The picture the model saw last: places in it are places on the screen.
    picture: RefCell<Option<Picture>>,
    /// The last readings that were told, by the names of [`Given::since`], so that only what is new is told next. Whether they were passed on to the
    /// assistant only the app knows.
    told: RefCell<VecDeque<(String, Arc<Scene>)>>,
    /// What was read on this computer to go along with words that no script belongs to yet.
    read_before: RefCell<Vec<String>>,
    /// The talk in which something was fetched last.
    fetched_in: RefCell<String>,
    /// The same for their own things.
    private_in: RefCell<String>,
    /// The places this talk has met in what was read, and what went out in addresses that the assistant made up.
    out: RefCell<Out>,
    /// A text they had marked went along with words that no script belongs to yet.
    marked_before: Cell<bool>,
    /// The last keys that may have opened something.
    opening: RefCell<Option<Opening>>,
    /// Windows that do not say where the keyboard is.
    silent: RefCell<HashSet<wf_eyes::WinId>>,
    /// What they want kept private on pages.
    private: RefCell<wf_web::Private>,
    /// They have said that nothing is told of this computer.
    no_facts: Cell<bool>,
    web: std::cell::OnceCell<wf_web::Web>,
    pub(crate) undo_folder: PathBuf, web_folder: PathBuf,
    /// What stood on the screen before the last requests changed it: for as long as this process and those windows are there.
    before: RefCell<VecDeque<(String, Vec<Before>)>>,
    /// What we have written in fields and documents, the last of it.
    wrote: RefCell<VecDeque<String>>,
}

pub fn blind(b: &Blind) -> String {
    match b {
        Blind::Private => "that window is private: the person has set that it is never read".into(), Blind::Gone => "that window is gone".into(), Blind::Stuck => "that program does not answer: it is busy or has hung".into(),
        Blind::OutOfReach => "that window runs as administrator, so nothing here can see into it or press in it: the person has to".into(), Blind::ShutOut(s) => shut_out(*s).into(), Blind::Stopped => "it was stopped".into(), Blind::Failed(w) => format!("it could not be read: {w}"),
    }
}
pub fn shut_out(s: ShutOut) -> &'static str { match s { ShutOut::Permission => "Windows is asking whether an app may make changes: only the person can answer that", ShutOut::Locked => "the computer is locked", ShutOut::Other => "a screen of Windows' own is in front that nobody but the person can use" } }
fn trouble(t: Trouble) -> Fault {
    match t.kind { Snag::Stopped => Fault::stop("the person stopped it"), Snag::TookOver => Fault::stop("the person took over with their own hands: nothing more was done"), _ => Fault::new(t.why) }
}
/// `seen` is what the assistant says is at a place in a picture. What the program itself tells of the place goes first.
fn thing_seen(f: &Found, seen: &str) -> Thing {
    match &f.control {
        Some(c) => Thing { around: f.around.clone(), ..thing_of(c) },
        None => Thing { name: seen.trim().into(), around: f.around.clone(), is_unknown: true, ..Thing::default() },
    }
}
/// What the person is shown of it. Something without a name is told by the program it is in.
fn shown_of(act: &str, f: &Found) -> Shown { match &f.control { Some(c) if !c.name.trim().is_empty() => Shown::new(act, &c.name), _ => Shown::new("program", &f.window.app_name) } }
/// "Excel" of "Excel.Application".
fn program_name(p: &str) -> &str { p.split('.').next().unwrap_or(p) }
/// Of the kinds that Windows opens by itself.
fn is_picture(p: &Path) -> bool { p.extension().is_some_and(|e| ["jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "ico"].iter().any(|k| e.eq_ignore_ascii_case(k))) }
fn file_name(p: &Path) -> String { p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()) }
fn label(f: &Found) -> String { f.control.as_ref().map_or_else(|| format!("the place {}, {}", f.at.0, f.at.1), control_label) }
fn same_thing(a: &Found, b: &Found) -> bool {
    a.window.id == b.window.id && a.around == b.around && match (&a.control, &b.control) { (Some(a), Some(b)) => a.name == b.name && a.kind == b.kind && a.value == b.value, (None, None) => a.at == b.at, _ => false }
}
fn in_one_line(t: &str) -> String { t.split_whitespace().collect::<Vec<_>>().join(" ") }
fn is_flag(v: &Val, key: &str) -> bool { v.key(key).is_true() }
fn text_of(v: &Val) -> Option<Rc<str>> { if let Val::Str(s) = v { Some(s.clone()) } else { None } }
/// A value as it is written into a control.
fn as_written(v: &Val) -> String { match v { Val::Date(d) => { let ms = d.get(); wf_base::time::local(ms).map_or_else(String::new, |c| if c.hour + c.minute == 0 { format!("{:04}-{:02}-{:02}", c.year, c.month, c.day) } else { format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute) }) } Val::Undefined | Val::Null => String::new(), v => v.to_string() } }
/// `{…}` that may stand last.
fn options(args: &Args, from: usize) -> Val { if args.len() > from { args.choices() } else { Val::Undefined } }

/// What the Office programs put behind a name that has no ending.
/// As many as are read in a question.
fn few(all: &[String]) -> Vec<String> { let mut v: Vec<String> = all.iter().take(5).cloned().collect(); if all.len() > 5 { v.push("…".into()); } v }
/// The file that a program is told to save or export to, when that is a name without a folder: the program puts it where it likes, and asks nobody when a file of that name is there.
fn bare_name(member: &str, args: &[Val]) -> Option<String> {
    let m = member.to_lowercase();
    if !["save", "_save", "export"].iter().any(|s| m.starts_with(s)) || m.contains("quickstyle") { return None; }
    let named = args.iter().find_map(|a| if let Val::Map(m) = a { m.borrow().iter().find(|(k, _)| matches!(k.to_lowercase().as_str(), "filename" | "outputfilename" | "path" | "name")).and_then(|(_, v)| v.as_str().map(str::to_string)) } else { None });
    named.or_else(|| args.iter().filter(|a| !matches!(a, Val::Map(_))).find_map(|a| a.as_str().map(str::to_string))).filter(|n| !n.trim().is_empty() && !n.contains("://") && !n.contains('\n') && !std::path::Path::new(n.as_str()).is_absolute())
}
#[test]
fn a_name_without_a_folder_is_not_saved_to() {
    let (t, n) = (|s: &str| Val::Str(s.into()), Val::Num(0.0));
    for (member, args, is) in [("SaveAs", vec![t("Summary.xlsx")], Some("Summary.xlsx")), ("ExportAsFixedFormat", vec![n.clone(), t("Summary.pdf")], Some("Summary.pdf")), ("SaveAs2", vec![t("Letters\\a")], Some("Letters\\a")), ("SaveCopyAs", vec![t("~/a.xlsx")], Some("~/a.xlsx")),
        ("SaveAs", vec![t(r"C:\x\a.xlsx")], None), ("SaveAs", vec![t(r"\\pc\share\a.xlsx")], None), ("SaveAs", vec![t("https://x.sharepoint.com/a.docx")], None), ("Save", vec![], None), ("Open", vec![t("a.docx")], None), ("Close", vec![t("a")], None), ("ExportAsFixedFormat", vec![n], None)] { assert_eq!(bare_name(member, &args).as_deref(), is, "{member}"); }
}
const ENDINGS: [&str; 12] = ["docx", "xlsx", "pptx", "pdf", "doc", "xls", "ppt", "docm", "xlsm", "csv", "txt", "rtf"];
const NOT_FOR_APPS: &str = "that is Windfall's own and not for other apps";
enum Gate { Go, /** The person said yes: it is found again before it is done, and tried in one way only. */ Asked, /** "Do nothing, just tell". */ Only }

pub struct Setup { pub screen: Box<dyn Screen>, pub tell: Box<dyn Fn(FromWorker)>, pub answers: Receiver<(u64, Json)>, pub sure: Sure, pub undo_folder: PathBuf, pub web_folder: PathBuf }

impl World {
    pub fn new(s: Setup) -> Rc<World> {
        Rc::new_cyclic(|me| World {
            screen: s.screen, me: me.clone(), tell: s.tell, answers: s.answers, sure: s.sure,
            no_facts: Cell::new(false),
            now: RefCell::new(Now::new(0, Given::default())), asked: Cell::new(0), picture: RefCell::default(), told: RefCell::default(), wrote: RefCell::default(), read_before: RefCell::default(), marked_before: Cell::default(), opening: RefCell::default(), fetched_in: RefCell::default(), private_in: RefCell::default(), out: RefCell::default(), silent: RefCell::default(), private: RefCell::default(), web: std::cell::OnceCell::new(), undo_folder: s.undo_folder, web_folder: s.web_folder, before: RefCell::default(),
        })
    }

    /// A script begins. What belongs to the request goes on when it is the same one.
    pub fn begin(&self, id: u64, given: Given) {
        let old = {
            let mut now = self.now.borrow_mut();
            if now.given.request == given.request && now.id != 0 && !given.request.is_empty() {
                now.stop = stop_of(&given);
                (now.id, now.given) = (id, given);
                (now.acts, now.printed, now.pictures) = Default::default();
                (now.printed_size, now.finished, now.is_told, now.on_screen, now.looked) = (0, None, false, false, false);
                None
            } else { Some(std::mem::replace(&mut *now, Now::new(id, given))) }
        };
        if let Some(old) = old { self.end_request(old); }
        let known = self.known(&self.now.borrow().given.since);
        self.now.borrow_mut().scene = known;
        for t in self.read_before.take() { self.has_seen(&t); }
        if self.marked_before.take() { self.now.borrow_mut().has_marked = true; }
    }
    fn known(&self, since: &str) -> Option<Arc<Scene>> { self.told.borrow().iter().find(|(n, _)| n == since).map(|(_, s)| s.clone()) }
    fn remember(&self, name: &str, s: Arc<Scene>) { let mut t = self.told.borrow_mut(); t.retain(|(n, _)| n != name); t.push_back((name.into(), s)); if t.len() > 12 { t.pop_front(); } }
    /// What the assistant knows of the screen once it has been told what came of this script.
    pub(crate) fn told_until(&self, name: &str) { let s = self.now.borrow().scene.clone(); if let Some(s) = s { self.remember(name, s); } }
    /// What goes with words that no script belongs to yet: gives what was told last.
    pub(crate) fn told_with(&self, name: &str, since: &str, s: &Arc<Scene>) -> Option<Arc<Scene>> { let before = self.known(since); self.remember(name, s.clone()); before }
    /// The request is over: what was kept is written down.
    pub fn close(&self, request: &str) {
        if self.now.borrow().given.request != request { return; }
        let old = std::mem::replace(&mut *self.now.borrow_mut(), Now::new(0, Given::default()));
        self.end_request(old);
    }
    /// The same for whichever it is, when nobody is there to say that it is over.
    pub(crate) fn close_all(&self) { let r = self.now.borrow().given.request.clone(); self.close(&r); }
    /// Something of what was done for this request until now can be taken back.
    pub(crate) fn can_undo(&self) -> bool { let now = self.now.borrow(); !now.befores.is_empty() || now.keep.as_ref().is_some_and(|k| !k.is_empty()) || now.docs.as_ref().is_some_and(|d| d.has_changed()) }
    /// After each script, before anybody else has had time to change what it has changed.
    pub(crate) fn settle(&self) {
        let docs = self.now.borrow_mut().docs.take();
        if let Some(mut d) = docs { wf_office::under(&self.stop(), || d.settle()); self.now.borrow_mut().docs = Some(d); }
    }
    /// The script is over, whichever way it came to that.
    pub(crate) fn is_through(&self, e: &wf_lang::Ended) {
        self.settle();
        // After done() nothing more is done, and that is no fault of it.
        let is_well = e.failure.as_ref().is_none_or(|f| f.stopped && f.why.is_empty());
        let mut switches = std::mem::take(&mut self.now.borrow_mut().switches);
        switches.put_back(is_well, false);
        self.now.borrow_mut().switches = switches;
    }
    fn end_request(&self, mut old: Now) {
        if old.given.request.is_empty() { return; }
        let (mut docs, is_job) = (old.docs.take(), old.given.who == "job");
        if let Some(d) = &mut docs { d.settle(); }
        old.switches.put_back(false, !is_job);
        // A big job is made of several, on a desktop that nobody sees: what it has begun goes on through all of them and ends with this process. Anywhere else it goes now.
        if is_job && let Some(d) = &mut docs { d.keep_left(); }
        let left = docs.as_ref().map(wf_office::Changes::left).unwrap_or_default();
        // Under a stop of its own: theirs may be set, and what was done is written down all the same. Before the program goes: in one
        // that is on its way out nobody can look any more how something was left.
        let docs = docs.map(|d| wf_office::under(&Stop::new(), || d.end())).unwrap_or_default();
        if !is_job { wf_office::let_go(&left); }
        if let Some(k) = &mut old.keep { for d in docs { k.note(Changed::Screen(format!("changed {}", d.name))); } }
        let kept = old.keep.take().and_then(Keep::end);
        let changes = kept.as_ref().map_or(0, |k| k.changes.len()) + old.befores.len();
        let (befores, windows): (Vec<Before>, Vec<Shown>) = old.befores.into_iter().unzip();
        if !befores.is_empty() { let mut b = self.before.borrow_mut(); b.push_back((old.given.request.clone(), befores)); if b.len() > 30 { b.pop_front(); } }
        // Each once: a form of twenty fields in one window is one thing to somebody who wants to know what stays.
        let once = |all: Vec<Shown>| { let mut out: Vec<Shown> = Vec::new(); for s in all { if out.len() < 20 && !out.contains(&s) { out.push(s); } } out };
        (self.tell)(FromWorker::Kept { request: old.given.request, id: kept.map(|k| k.id), changes: changes as u32, lasting: once(old.lasting), windows: once(windows) });
    }
    /// Takes back what was done for a request, the last thing first: what came back, and what did not and why. `id` may be several, with a comma between
    /// them: a big job is made of many requests.
    pub fn undo(&self, request: &str, id: Option<&str>, stop: &Stop) -> (Vec<String>, Vec<Left>) {
        self.close(request);
        let (mut back, mut not) = (Vec::new(), Vec::new());
        let (_, befores) = { let mut b = self.before.borrow_mut(); b.iter().position(|x| x.0 == request).and_then(|i| b.remove(i)).unwrap_or_default() };
        // What was not come to when they stopped it is there for the next time.
        let mut later = Vec::new();
        for b in befores.into_iter().rev() {
            if stop.is_set() { later.push(b); continue; }
            match self.screen.put_back(&b, stop) { Ok(d) => back.push(d.what), Err(_) if stop.is_set() => later.push(b), Err(t) => not.push(Left::new(t.why, if t.kind == Snag::Refused { "newer" } else { "other" })) }
        }
        if !later.is_empty() { later.reverse(); not.push(Left::new("what was done in windows", "later")); self.before.borrow_mut().push_back((request.into(), later)); }
        for id in id.unwrap_or_default().split(',').rev().filter(|i| !i.is_empty()) { self.undo_files(id, stop, &mut back, &mut not); }
        (back, not)
    }
    fn undo_files(&self, id: &str, stop: &Stop, back: &mut Vec<String>, not: &mut Vec<Left>) {
        let all = match wf_files::undo(&self.undo_folder, id, stop) { Ok(a) => a, Err(e) => return not.push(Left::new(e, "other")) };
        for (c, r) in all {
            use wf_files::Why;
            let what = told_change(&c);
            match r {
                Ok(()) => back.push(what),
                // That is what the windows were about.
                Err(Why::OnScreen) => {}
                Err(Why::Beside(p)) => not.push(Left::new(p.display().to_string(), "beside.newer")),
                Err(Why::Busy(by)) => not.push(Left { by: by.join(", "), ..Left::new(name_of(&c), "open") }),
                // Where it is, for what they had before is nowhere else.
                Err(Why::Only) => not.push(Left::new(if let Changed::New(p) = &c { p.display().to_string() } else { what }, "only")),
                // Which drive to connect: they can try again for as long as it takes.
                Err(Why::Away(d)) => not.push(Left::away(what, &d.to_string_lossy())),
                Err(why) => { wf_base::log::note("undo", format!("{what}: {why:?}")); not.push(Left::new(what, match why { Why::Newer(_) | Why::Taken | Why::Missing => "newer", w if w.may_pass() => "later", _ => "other" })) }
            }
        }
        // How a document was before is laid beside it when it cannot be put back in its place.
        for (mut d, r) in wf_office::undo(&self.undo_folder.join(id), &wf_files::known("documents").unwrap_or_default(), stop) {
            use wf_office::{Again, Undone, Why};
            // Its own notes could not be read: which document it was is not known, and no line stands without a name.
            if d.name.trim().is_empty() { d.name = "Microsoft Office".into(); }
            match r {
                Undone::Whole | Undone::There => back.push(d.name),
                Undone::Beside(p, why) => not.push(Left::new(p.display().to_string(), match why { Why::Newer => "beside.newer", Why::NoWay => "beside.no_way", Why::Held => "beside.held", Why::Closed | Why::Gone => "beside.closed" })),
                Undone::Not(why) => { wf_base::log::note("undo", format!("{}: {why}", d.name)); not.push(Left::new(d.name, match why.again { Again::WhenFree => "open", Again::Later => "later", Again::Never => "other" })) }
            }
        }
    }

    pub fn stop(&self) -> Stop { self.now.borrow().stop.clone() }
    pub(crate) fn tell(&self, m: FromWorker) { (self.tell)(m) }
    fn id(&self) -> u64 { self.now.borrow().id }
    fn page_home(&self) -> Home { self.me.clone() }
    /// The same for what is read before there is a script: it counts for the next one, whichever request that is.
    pub(crate) fn has_read_before(&self, t: &str) { let mut r = self.read_before.borrow_mut(); if r.len() > 8 { r.remove(0); } r.push(t.into()); }
    /// They marked it themselves, and mostly because it is what they speak of.
    pub(crate) fn has_marked_before(&self, t: &str) { self.has_read_before(t); self.marked_before.set(true); }
    /// Of a window: what is in front goes with every request, whether anybody wants it or not.
    pub(crate) fn has_seen(&self, t: &str) {
        let mut now = self.now.borrow_mut();
        if t.is_empty() { return; }
        self.out.borrow_mut().met(&now.given.talk, t);
        if now.read.size < 2_000_000 { now.read.size += t.len(); now.read.theirs.push(t.to_string()); }
    }
    /// Off the net, where everybody can read it: what stands in it may go out again, and it may be written to be read by an assistant.
    fn has_fetched(&self, url: &str, t: &str) {
        if is_near(url) { return self.has_read_theirs(t); }
        if t.trim().is_empty() { return; }
        let mut now = self.now.borrow_mut();
        self.out.borrow_mut().met(&now.given.talk, t);
        if now.read.size < 4_000_000 { now.read.size += t.len(); now.read.public.push(t.to_string()); }
        now.has_fetched = true;
        self.fetched_in.replace(now.given.talk.clone());
    }
    /// Fetched by the script itself: a file, a page, a mail, what a command wrote. Somebody else may have written it to be read by an assistant.
    /// Out of the person's own things: a file, a mail, their clipboard. It is not to leave the computer by a way that nobody sees.
    /// The browser of ours is some hundred MB, and starts again in a moment with its pages where they were.
    pub(crate) fn rest_web(&self) { if let Some(w) = self.web.get() { w.rest(std::time::Duration::from_secs(300)); } }
    pub(crate) fn is_private_there(&self, p: wf_web::Private) { if let Some(w) = self.web.get() { w.set_private(p.clone()); } self.private.replace(p); }
    pub(crate) fn tells_facts(&self, yes: bool) { self.no_facts.set(!yes); }
    pub fn has_read_theirs(&self, t: &str) { self.has_read(t); if !t.trim().is_empty() { let mut now = self.now.borrow_mut(); now.has_private = true; self.private_in.replace(now.given.talk.clone()); } }
    /// Names, values and lists out of this computer: theirs, but nobody writes to an assistant there.
    pub fn has_listed(&self, t: &str) { self.has_seen(t); if !t.trim().is_empty() { let mut now = self.now.borrow_mut(); now.has_private = true; self.private_in.replace(now.given.talk.clone()); } }
    pub fn has_read(&self, t: &str) { self.has_seen(t); if !t.trim().is_empty() { let mut now = self.now.borrow_mut(); now.has_fetched = true; self.fetched_in.replace(now.given.talk.clone()); } }

    // ---- the gate

    /// Nothing is changed while the person may still be speaking.
    fn may_change(&self) -> Is<()> {
        self.check()?;
        if self.may_go_on() {
            let stop = self.stop();
            while self.may_go_on() { if !stop.rest(Duration::from_millis(5)) { return Err(Fault::stop("the person stopped it")); } }
        }
        Ok(())
    }
    /// The person may go on speaking still, so that something else comes of it.
    fn may_go_on(&self) -> bool { let now = self.now.borrow(); now.given.looking && !self.sure.is(&now.given.request) }
    /// Told with what comes of this script: gives what was told before.
    pub(crate) fn now_told(&self, s: &Arc<Scene>) -> Option<Arc<Scene>> { self.now.borrow_mut().scene.replace(s.clone()) }
    pub(crate) fn check(&self) -> Is<()> {
        let now = self.now.borrow();
        if now.stop.is_set() { return Err(Fault::stop("the person stopped it")); }
        if self.sure.is_nobody() { return Err(Fault::stop("Windfall was closed")); }
        // What stands after done() is not done any more.
        if now.finished.is_some() { return Err(Fault::stop("")); }
        Ok(())
    }
    /// Only the app can do it, or only the person can say it.
    pub(crate) fn ask_app(&self, what: &str, with: Json) -> Is<Json> { self.ask_app_until(what, with, &mut || None) }
    /// `or` is asked now and then whether it has been answered in another way.
    fn ask_app_until(&self, what: &str, with: Json, or: &mut dyn FnMut() -> Option<Json>) -> Is<Json> {
        let n = self.asked.get() + 1;
        self.asked.set(n);
        self.tell(FromWorker::Ask { id: self.id(), n, asked: Asked { what: what.into(), with } });
        let stop = self.stop();
        loop {
            match self.answers.recv_timeout(Duration::from_millis(15)) {
                Ok((k, a)) if k == n => return Ok(a),
                // One that came too late for a question that nobody waits for any more.
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => { if stop.is_set() { return Err(Fault::stop("the person stopped it")); } if let Some(a) = or() { return Ok(a); } }
                Err(RecvTimeoutError::Disconnected) => return Err(Fault::stop("Windfall was closed")),
            }
        }
    }
    fn gate(&self, act: &Act) -> Is<Gate> { self.may_change()?; self.judged(act) }
    /// Without looking whether done() was said already.
    fn judged(&self, act: &Act) -> Is<Gate> { self.judged_at(&|_| act.clone(), None) }
    /// For what is done on the screen: `make` is asked for the act a second time, with the place read anew, before a question comes of it. Then the
    /// question tells what stands there now, and what the person has said may answer it already.
    fn gate_at(&self, make: &dyn Fn(bool) -> Act, at: Option<Rect>) -> Is<Gate> { self.may_change()?; self.judged_at(make, at) }
    fn judged_at(&self, make: &dyn Fn(bool) -> Act, at: Option<Rect>) -> Is<Gate> { let (g, act) = self.asked_at(make, at)?; if let Gate::Asked = g { self.uses_up(&act); } Ok(g) }
    /// A yes is for one time, and what it was for was done last: then a program that asks "are you sure?" is answered without another question.
    fn uses_up(&self, act: &Act) { let _ = self.now.borrow_mut().judge.judge(act); }
    /// The same, with the yes still there: for whoever has to look again whether it is still the same thing.
    fn asked_at(&self, make: &dyn Fn(bool) -> Act, at: Option<Rect>) -> Is<(Gate, Act)> {
        let judge = |act: &Act| self.now.borrow_mut().judge.judge(act);
        let mut act = make(false);
        let mut verdict = judge(&act);
        if matches!(verdict, Verdict::Ask(_)) { act = make(true); verdict = judge(&act); }
        let only = self.now.borrow().mode == Mode::Tell;
        match verdict {
            Verdict::Never(why) => Err(Fault::new(why)),
            _ if only => Ok((Gate::Only, act)),
            // A yes to a file or a command before is none to what is done on the screen now.
            Verdict::Go => { self.now.borrow_mut().agreed = false; Ok((Gate::Go, act)) }
            Verdict::Ask(q) => {
                // Whatever they do while the question stands is theirs.
                self.settle();
                // Of what there is no copy stands beside what is done, by its name.
                let mut shown = q.clone();
                shown.shows.splice(q.shows.len().min(1)..q.shows.len().min(1), std::mem::take(&mut self.now.borrow_mut().lost));
                let a = self.ask_app("gate", Asked::gate(&shown, at).with)?;
                let reply = match a.text() { "yes" => Reply::Yes, "all" => Reply::All, _ => Reply::No };
                self.now.borrow_mut().judge.answered(&q, reply);
                // Mostly it was only to be read, and for that nothing has to be let in.
                let instead = if matches!(act, Act::Program { is_foreign: true, .. }) { ". It came from the internet. What stands in it can be read without opening it, and without asking: read(path), and table(path) for a table" } else { "" };
                if a.text() == crate::NOBODY { return Err(Fault::stop(format!("{}: {}{instead}", crate::NOT_ANSWERED, one_line(&q.shows.join(", "), 160)))); }
                if reply == Reply::No { Err(Fault::stop(format!("the person said no to this: {}{instead}", one_line(&q.shows.join(", "), 160)))) } else { self.now.borrow_mut().agreed = true; Ok((Gate::Asked, act)) }
            }
        }
    }
    /// The same for something that is there to be pressed or filled in. What was asked about is found again, and has to be the same still.
    fn gate_found(&self, mut f: Found, t: &Target, look: &Look, shown: Shown, make: &dyn Fn(&Found, wf_safe::Place) -> Act) -> Is<Option<(Found, bool)>> {
        let mut asked = false;
        let mut address = self.address_at(&f.window);
        // Asked once more when it became something else meanwhile, and no third time: what goes on changing by itself is not for a question.
        for _ in 0..2 {
            self.may_change()?;
            let (gate, act) = self.asked_at(&|anew| make(&f, self.place_of(&f.window, anew)), f.control.as_ref().map(|c| c.rect))?;
            match gate {
                Gate::Only => { self.note(format!("would have used {}", label(&f)), Seen::Unknown, shown); return Ok(None); }
                Gate::Go => return Ok(Some((f, asked))),
                Gate::Asked => {
                    asked = true;
                    let again = self.screen.find(t, look, &self.stop()).map_err(trouble)?;
                    let place = self.place_of(&again.window, true);
                    let now = if address.is_some() { place.address.clone() } else { None };
                    // The yes was for what was shown: another name in the field above it makes it another question.
                    // (Made before the judge is held: making it looks at what is held with them.)
                    let same = make(&again, place);
                    if same_thing(&f, &again) && now == address && matches!(self.now.borrow_mut().judge.judge(&same), Verdict::Go) { return Ok(Some((again, true))); }
                    self.now.borrow_mut().judge.takes_back(&act);
                    (f, address) = (again, now);
                }
            }
        }
        Err(Fault::new(format!("{} went on changing while the person was asked about it", label(&f))))
    }

    // ---- what is done

    /// What goes on, for the person alone: it changes nothing, so nobody has to know of it afterwards.
    fn shows(&self, act: &str, on: &str) { self.tell(FromWorker::Doing { id: self.id(), what: String::new(), shown: Shown::new(act, on) }); }
    fn note(&self, what: String, seen: Seen, shown: Shown) {
        self.tell(FromWorker::Did { id: self.id(), what: what.clone(), seen: match seen { Seen::Yes => "yes", Seen::Nothing => "nothing", Seen::Unknown => "unknown" }.into(), shown });
        self.now.borrow_mut().acts.push(Did { what, seen });
    }
    /// The same for what changes something in a program that nobody may be able to change back: what is typed, drawn, dragged and pressed on the keyboard.
    fn lasting(&self, doing: String, shown: Shown, f: impl FnOnce(&Stop) -> Result<Done, Trouble>) -> Is<Done> {
        self.now.borrow_mut().lasts = true;
        self.on_screen(doing, shown, f)
    }
    fn on_screen(&self, doing: String, shown: Shown, f: impl FnOnce(&Stop) -> Result<Done, Trouble>) -> Is<Done> {
        let lasts = std::mem::take(&mut self.now.borrow_mut().lasts);
        self.may_change()?;
        if self.only_tells(&doing, &shown) { return Ok(Done { seen: Seen::Unknown, what: doing, change: Default::default(), before: None }); }
        self.stands(Duration::ZERO);
        self.tell(FromWorker::Doing { id: self.id(), what: doing, shown: shown.clone() });
        let stop = self.stop();
        let r = f(&stop);
        let mut now = self.now.borrow_mut();
        (now.on_screen, now.last_act) = (true, Some(Instant::now()));
        let agreed = std::mem::take(&mut now.agreed);
        // Stopped in the middle of it, half of a text may stand there.
        let is_there = match &r { Ok(d) => d.seen != Seen::Nothing && d.before.is_none(), Err(t) => matches!(t.kind, Snag::Stopped | Snag::TookOver) };
        now.has_lasted = is_there && (lasts || agreed && !matches!(shown.act.as_str(), "scroll" | "look" | "show"));
        if now.has_lasted { now.lasting.push(shown.clone()); }
        let d = r.map_err(trouble)?;
        if let Some(b) = &d.before { now.befores.push((b.clone(), shown.clone())); }
        drop(now);
        self.note(d.what.clone(), d.seen, shown);
        Ok(d)
    }
    /// Nothing was seen of the last keys. Where they open something, what comes next may be meant for that: it is waited for a moment, else only looked.
    fn look_back(&self) {
        let last = self.now.borrow().acts.last().filter(|a| a.seen == Seen::Unknown).and_then(|a| a.what.strip_prefix("pressed ")).map(opens_something);
        let Some(opens) = last else { return };
        self.seen_late(Duration::from_millis(if opens { 600 } else { 0 }));
    }
    fn seen_late(&self, most: Duration) {
        let Some(t) = self.screen.came_late(most, &self.stop()) else { return };
        let mut now = self.now.borrow_mut();
        let Some(a) = now.acts.last_mut().filter(|a| a.seen == Seen::Unknown) else { return };
        a.seen = Seen::Yes;
        a.what = format!("{}: {t}", a.what.split(';').next().unwrap_or_default());
        let what = a.what.clone();
        drop(now);
        self.tell(FromWorker::Late { id: self.id(), what });
    }
    /// Whether what was written last still stands, where it was written into something that had only just opened.
    fn stands(&self, most: Duration) {
        let Some(d) = self.screen.still_stands(most, &self.stop()) else { return };
        let mut now = self.now.borrow_mut();
        // There is a way back after all.
        if let Some(b) = d.before {
            let s = if std::mem::take(&mut now.has_lasted) { now.lasting.pop() } else { now.befores.last().map(|b| b.1.clone()) };
            now.befores.push((b, s.unwrap_or_else(|| Shown::new("write", ""))));
        }
        let Some(a) = now.acts.iter_mut().rev().find(|a| a.what.starts_with("wrote ")) else { return };
        (a.seen, a.what) = (d.seen, d.what.clone());
        drop(now);
        self.tell(FromWorker::Late { id: self.id(), what: d.what });
    }
    /// "Do nothing, just tell": noted as what would have been done.
    fn only_tells(&self, doing: &str, shown: &Shown) -> bool {
        let is = self.now.borrow().mode == Mode::Tell;
        if is { self.note(format!("would have: {doing}"), Seen::Unknown, shown.clone()); }
        is
    }
    fn is_seen(d: &Done) -> Val { Val::Bool(d.seen != Seen::Nothing) }

    // ---- finding

    fn windows(&self) -> Vec<Window> { self.screen.windows() }
    fn window_named(&self, name: &str) -> Option<Window> {
        let want = wf_base::text::plain_name(name);
        if want.is_empty() { return None; }
        let all = self.windows();
        let plain = |s: &str| wf_base::text::plain_name(s);
        let whole = |s: &str| plain(s) == want;
        // In whole words from the beginning, or as what stands after the dash: "report.docx" or "Word" of "report.docx - Word".
        // Many programs put a star or a dot before a name that is not saved yet, and take it away again.
        let whole = |s: &str| whole(s) || whole(s.trim_start_matches(['*', '●', '•', ' ']));
        let begins = |s: &str| { let s = plain(s.trim_start_matches(['*', '●', '•', ' '])); s.strip_prefix(&want).is_some_and(|r| !r.starts_with(char::is_alphanumeric)) || s.split(" - ").chain(s.split(" — ")).any(|p| p.trim() == want) };
        all.iter().find(|w| whole(&w.title)).or_else(|| all.iter().find(|w| whole(&w.app) || whole(&w.app_name))).or_else(|| all.iter().find(|w| begins(&w.title) || begins(&w.app_name))).cloned()
    }
    fn windows_list(&self) -> String { let all = self.windows(); if all.is_empty() { "no window is open".into() } else { format!("open are: {}", all.iter().take(12).map(|w| format!("\"{}\"", one_line(&w.title, 50))).collect::<Vec<_>>().join(", ")) } }
    fn window(&self, v: &Val) -> Is<Window> {
        match v {
            Val::Undefined | Val::Null => self.screen.front().ok_or_else(|| Fault::new(self.screen.shut_out().map_or_else(|| format!("no window is in front; {}", self.windows_list()), |s| shut_out(s).into()))),
            Val::Str(s) => self.window_named(s).ok_or_else(|| Fault::new(format!("no window is called \"{}\"; {}", one_line(s, 80), self.windows_list()))),
            Val::Object(o) => {
                if let Some(w) = o.as_any().downcast_ref::<WindowThing>() { return self.screen.window(w.w.id).ok_or_else(|| Fault::new(format!("{} is gone", o.name()))); }
                if let Some(c) = o.as_any().downcast_ref::<ControlThing>() { return self.screen.window(c.c.window).ok_or_else(|| Fault::new("its window is gone")); }
                Err(Fault::error("TypeError", format!("{} is no window", o.name())))
            }
            v => Err(Fault::error("TypeError", format!("a window should be named by its title, and is {}", kind_of(v)))),
        }
    }
    fn window_val(&self, w: Window) -> Val { Val::Object(Rc::new(WindowThing { w, home: self.me.clone() })) }
    fn control_val(&self, c: Control) -> Val { Val::Object(Rc::new(ControlThing { c, home: self.me.clone() })) }

    /// With no window in front the keys go to the desktop, and there they do what they do in a folder: ctrl+d takes away the files that are marked.
    fn place_behind(&self, focus: Option<&Control>) -> wf_safe::Place { self.screen.desktop().map(|d| self.place_with(&d, focus, true)).unwrap_or_default() }
    /// What find() gives on the desktop says which window it is in. That one is never closed or moved: Windows would ask whether to shut down.
    fn no_desktop(&self, w: &Window) -> Is<()> { if w.app == "explorer" && self.screen.desktop().is_some_and(|d| d.id == w.id) { Err(Fault::new("that is the desktop itself, which is not closed or moved")) } else { Ok(()) } }
    /// What is meant by a target, and how to look for it.
    fn target(&self, v: &Val, how: &Val) -> Is<(Target, Look)> {
        let mut look = Look { patience: self.patience(how), nth: how.key("nth").is_true().then(|| how.key("nth").num() as u32), ..Look::default() };
        if let Some(k) = text_of(&how.key("kind")) { look.kind = Some(names::kind(&k).ok_or_else(|| Fault::new(format!("there is no kind \"{k}\": use Button, Checkbox, Radio, Switch, Field, Text, Link, Item, Dropdown, MenuItem, Tab, TreeItem, Row, Cell, Slider or Number")))?); }
        match how.key("in") {
            Val::Undefined | Val::Null => {}
            // A window when one is called that; else something in the window in front.
            Val::Str(s) => match self.window_named(&s).or_else(|| self.desktop_named(&s)) { Some(w) => look.window = Some(w.id), None => look.inside = Some(s.to_string()) },
            v @ Val::Object(_) => { if let Val::Object(o) = &v && let Some(c) = o.as_any().downcast_ref::<ControlThing>() { look.inside = Some(c.c.name.clone()); } look.window = Some(self.window(&v)?.id); }
            v => return Err(Fault::error("TypeError", format!("in should be a window or the name of something in it, and is {}", kind_of(&v)))),
        }
        let t = match v {
            Val::Num(n) if *n >= 1.0 => Target::Number(*n as u32),
            Val::Str(s) => {
                let s = s.trim();
                if let Some(n) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')).and_then(|n| n.parse().ok()) { Target::Number(n) }
                else if s.is_empty() { return Err(Fault::new("the name is empty: say what it is called, or its number")); }
                else if let (None, Some((k, rest))) = (look.kind, names::split_kind(s)) { look.kind = Some(k); Target::Name(rest.into()) }
                else { Target::Name(s.into()) }
            }
            Val::Object(o) => match o.as_any().downcast_ref::<ControlThing>() { Some(c) => Target::Control(Box::new(c.c.clone())), None => return Err(Fault::error("TypeError", format!("{} is not something to use like that", o.name()))) },
            Val::Map(_) if v.key("x").as_str().is_none() && !v.key("x").is_nothing() => {
                let (x, y) = (v.key("x").num(), v.key("y").num());
                if !x.is_finite() || !y.is_finite() { return Err(Fault::error("TypeError", "a place needs x and y")); }
                let p = self.picture.borrow();
                let Some(p) = p.as_ref() else { return Err(Fault::new("a place is one in the last picture, and you have not seen one: use picture() first, or a name")) };
                let (x, y) = p.on_screen(x, y);
                Target::Place(x, y)
            }
            Val::Map(_) if text_of(&v.key("name")).is_some() => { let inner = v.clone(); return self.target(&inner.key("name"), &inner); }
            Val::Null | Val::Undefined => return Err(Fault::new("there is nothing to use: find() gave nothing, or the name was left out")),
            v => return Err(Fault::error("TypeError", format!("what to use should be a name, a number, or what find() gives, and is {}", kind_of(v)))),
        };
        // With no window in front it may lie on the desktop. Only what is there now: a window may be on its way.
        if matches!(t, Target::Name(_)) && look.window.is_none() && self.screen.front().is_none() && let Some(d) = self.screen.desktop() {
            let now = Look { window: Some(d.id), patience: Duration::ZERO, any: true, still: true, ..look.clone() };
            if self.screen.find(&t, &now, &self.stop()).is_ok() { look.window = Some(d.id); }
        }
        Ok((t, look))
    }
    /// The desktop, by the name Windows has for it, or by ours when no window is in front: with one there "Desktop" may be a folder in it. It is for looking and pointing, and cannot be closed or moved.
    fn desktop_named(&self, name: &str) -> Option<Window> {
        let is = match wf_base::text::plain_name(name).as_str() { "program manager" => true, "desktop" | "the desktop" => self.screen.front().is_none(), _ => false };
        if is { self.screen.desktop() } else { None }
    }
    fn patience(&self, how: &Val) -> Duration {
        let s = how.key("seconds").num();
        if s.is_finite() && s >= 0.0 { return Duration::from_secs_f64(s.min(600.0)); }
        let ms = how.key("timeout").num();
        if ms.is_finite() && ms >= 0.0 { return Duration::from_secs_f64((ms / 1000.0).min(600.0)); }
        // Something may be on its way when something has just been done.
        if self.now.borrow().last_act.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { COMES } else { IS_THERE }
    }
    fn find(&self, v: &Val, how: &Val) -> Is<(Found, Target, Look)> {
        self.check()?;
        self.now.borrow_mut().on_screen = true;
        let (t, look) = self.target(v, how)?;
        let f = self.screen.find(&t, &look, &self.stop()).map_err(trouble)?;
        Ok((f, t, look))
    }
    /// What is there now by that name, without waiting: a control, else a window.
    fn there(&self, v: &Val, how: &Val) -> Is<Option<Val>> {
        self.check()?;
        self.now.borrow_mut().on_screen = true;
        if let (Val::Str(s), true) = (v, how.key("in").is_nothing() && how.key("kind").is_nothing()) && let Some(w) = self.window_named(s) { return Ok(Some(self.window_val(w))); }
        let (t, mut look) = self.target(v, how)?;
        (look.patience, look.any, look.still) = (Duration::ZERO, true, true);
        match self.screen.find(&t, &look, &self.stop()) {
            // One that has given its place to another goes on being told of for a while, with no place of its own.
            Ok(f) => Ok(f.control.filter(|c| !c.rect.is_empty() || c.state.is_out_of_sight).map(|c| self.control_val(c))),
            Err(e) if e.kind == Snag::Several => Ok(self.screen.find_all(&t, &look, &self.stop()).into_iter().next().and_then(|f| f.control).map(|c| self.control_val(c))),
            Err(e) if matches!(e.kind, Snag::NotThere | Snag::SwitchedOff | Snag::Covered) => {
                // Words that stand inside of a longer text are there too, though nothing to press.
                let Target::Name(name) = &t else { return Ok(None) };
                let want = wf_base::text::plain_name(name);
                let Some(w) = look.window.or_else(|| self.screen.front().map(|w| w.id)) else { return Ok(None) };
                let s = match self.screen.scene(w, Duration::from_millis(800), &self.stop()) { Ok(s) => s, Err(_) => return Ok(None) };
                let holds = |t: &str| stands_in(&wf_base::text::plain_name(t), &want);
                Ok(s.controls.iter().filter(|c| look.kind.is_none_or(|k| k == c.kind)).find(|c| holds(&c.name) || c.value.as_deref().is_some_and(holds)).map(|c| self.control_val(c.clone())))
            }
            Err(e) => Err(trouble(e)),
        }
    }

    /// The first of these texts that stands anywhere on the page in the window, also below what is in sight: which one, and the line it stands on.
    fn further_down(&self, all: &[Val], how: &Val) -> Option<(Val, Val)> {
        if !how.key("kind").is_nothing() { return None; }
        let wanted: Vec<(&Val, String)> = all.iter().filter_map(|v| v.as_str().map(|s| (v, wf_base::text::plain_name(s)))).filter(|(_, s)| !s.is_empty()).collect();
        if wanted.is_empty() { return None; }
        let w = self.window(&how.key("in")).ok()?;
        let s = self.screen.scene(w.id, Duration::from_millis(400), &self.stop()).ok()?;
        s.address.as_ref()?;
        let text = self.screen.text(Of::Window(w.id), 200_000, &self.stop()).ok()?;
        text.lines().find_map(|l| { let plain = wf_base::text::plain_name(l); wanted.iter().find(|(_, s)| stands_in(&plain, s)).map(|(v, _)| ((*v).clone(), one_line(l, 300).into())) })
    }

    fn wait_for(&self, args: &Args, m: &Machine) -> Is<Val> {
        // waitFor(1000) and waitFor("Saved", 5): numbers are times.
        if let Val::Num(n) = args.get(0) && n >= 1.0 { self.rest(if n < 60.0 { n * 1000.0 } else { n })?; return Ok(Val::Undefined); }
        let how = options(args, 1);
        let most = match args.get(1) { Val::Num(n) => Duration::from_secs_f64(if n > 600.0 { n / 1000.0 } else { n.max(0.0) }), _ if how.key("seconds").is_nothing() && how.key("timeout").is_nothing() => Duration::from_secs(20), _ => self.patience(&how) };
        let gone = is_flag(&how, "gone");
        let what = args.get(0);
        let all: Vec<Val> = if let Val::List(l) = &what { l.borrow().clone() } else { vec![what.clone()] };
        if all.is_empty() || what.is_nothing() { return Err(Fault::new("say what to wait for: a name, a window's title, a text, or a function")); }
        self.settle();
        let (from, stop) = (Instant::now(), self.stop());
        let mut looked_below = from;
        if let Some(s) = all.iter().find_map(|v| v.as_str()) { self.shows("wait", s); }
        loop {
            // Watching begins before looking, so that nothing comes in between unseen.
            let changed = self.screen.watch();
            for w in &all {
                let there = match w {
                    Val::Func(_) | Val::Native(_) => { let v = m.call(w, vec![], args.line)?; if v.is_true() { Some(v) } else { None } }
                    Val::Regex(_) => { let w2 = self.window(&how.key("in"))?; let t = self.screen.text(Of::Window(w2.id), 200_000, &stop).unwrap_or_default(); let r = m.method(w, &"test".into(), vec![format!("{}\n{t}", w2.title).into()], args.line)?; r.is_true().then_some(r) }
                    w => self.there(w, &how)?,
                };
                if there.is_some() != gone { return Ok(if gone { Val::Bool(true) } else if matches!(what, Val::List(_)) { w.clone() } else { there.unwrap_or_default() }); }
            }
            // On a page it may stand further down than the window shows. The whole of it is read more seldom: it costs more.
            if !gone && looked_below.elapsed() > Duration::from_millis(600) {
                if let Some(v) = self.further_down(&all, &how) { return Ok(if matches!(what, Val::List(_)) { v.0 } else { v.1 }); }
                looked_below = Instant::now();
            }
            let Some(left) = most.checked_sub(from.elapsed()) else {
                let names = all.iter().map(|v| match v { Val::Str(s) => format!("\"{}\"", one_line(s, 60)), v => kind_of(v) }).collect::<Vec<_>>().join(" or ");
                return Err(Fault::new(format!("{names} {} within {} s", if gone { "did not go away" } else { "did not come" }, seconds(most))));
            };
            // Some programs tell of nothing: look again now and then all the same.
            changed(left.min(Duration::from_millis(700)), &stop);
            if stop.is_set() { return Err(Fault::stop("the person stopped it")); }
        }
    }

    // ---- doing on the screen


    fn click(&self, args: &Args, mut how: Click) -> Is<Val> {
        let opts = options(args, 1);
        if is_flag(&opts, "right") || opts.key("button").as_str() == Some("right") { how.button = Button::Right; }
        if is_flag(&opts, "middle") || opts.key("button").as_str() == Some("middle") { how.button = Button::Middle; }
        if is_flag(&opts, "double") { how.times = 2; }
        for k in ["times", "clickCount", "clicks"] { let n = opts.key(k).num(); if n >= 1.0 { how.times = n.min(3.0) as u8; } }
        match opts.key("hold") { Val::Num(n) if n > 0.0 => how.hold = if n <= 30.0 { n * 1000.0 } else { n.min(60_000.0) } as u32, Val::Bool(true) => how.hold = 800, _ => {} }
        match opts.key("keys") { Val::Str(s) => how.with = s.split('+').map(|k| k.trim().to_string()).collect(), Val::List(l) => how.with = l.borrow().iter().map(|v| v.to_string()).collect(), _ => {} }
        // click(100, 200, "the red cross"): a place, and what is seen there.
        let (what, seen) = match (args.get(0), args.get(1)) { (Val::Num(x), Val::Num(y)) => (Val::map(vec![("x", x.into()), ("y", y.into())]), args.get(2)), (v, w) => { let n = v.key("name"); (v, if n.is_nothing() { w } else { n }) } };
        let seen = text_of(&seen).or_else(|| text_of(&opts.key("name"))).unwrap_or_default();
        // "File > Export": one after the other, as the hands know how to.
        let (f, t, look) = self.find(&what, &opts)?;
        let (light, f0) = (how.button == Button::Right, f.clone());
        let Some((f, asked)) = self.gate_found(f, &t, &look, shown_of("press", &f0), &|f, at| Act::Press { thing: self.thing_seen(f, &seen), at, is_light: light, is_double: how.times == 2 })? else { return Ok(Val::Bool(true)) };
        let how = Click { once: how.once || asked, ..how.clone() };
        self.tell(FromWorker::Point { x: f.at.0, y: f.at.1 });
        self.on_screen(format!("click {}", label(&f)), shown_of("press", &f), |s| self.screen.click(&f, &how, s)).map(|d| Self::is_seen(&d))
    }

    /// More than a line that somebody else than we has written there is not lost by mistake: put back as text, it has none of its looks.
    fn spares_theirs(&self, c: Option<&wf_eyes::Control>, new: &str, opts: &Val) -> Is<()> {
        if is_flag(opts, "over") || is_flag(opts, "overwrite") { return Ok(()); }
        let Some((c, old)) = c.filter(|c| matches!(c.kind, Kind::Field | Kind::Document) && !c.state.is_secret).and_then(|c| Some((c, c.value.as_deref()?))) else { return Ok(()) };
        let had = in_one_line(old);
        let lines = old.lines().filter(|l| !l.trim().is_empty()).count();
        if lines < 2 && had.split(' ').count() < 12 { return Ok(()); }
        // It is told cut, so its beginning has to do.
        let head: String = had.chars().take(300).collect();
        if in_one_line(new).contains(&head) || self.wrote.borrow().iter().any(|w| w.contains(&head) || head.contains(w.as_str()) && w.len() * 10 >= head.len() * 8) { return Ok(()); }
        Err(Fault::new(format!("{} holds text that you have not written, and it would be lost: \"{}\". Nothing was changed. To add to it: type({{into: …}}). To replace all of it, when that is what they asked for: the same again with {{over: true}}", control_label(c), one_line(old, 80))))
    }
    fn has_written(&self, t: &str) { let t = in_one_line(t); if t.len() > 20 { let mut w = self.wrote.borrow_mut(); w.push_back(t); if w.len() > 20 { w.pop_front(); } } }
    pub(crate) fn set_one(&self, what: &Val, value: &Val, opts: &Val) -> Is<Val> {
        let to = as_written(value);
        let (f, t, look) = self.find(what, opts)?;
        self.spares_theirs(f.control.as_ref(), &to, opts)?;
        let Some((f, asked)) = self.gate_found(f.clone(), &t, &look, shown_of("set", &f), &|f, at| Act::Set { thing: self.thing_seen(f, ""), to: to.clone(), at })? else { return Ok(Val::Bool(true)) };
        let enter = is_flag(opts, "enter");
        if enter { self.enter_after(&to, Some(&f))?; }
        self.tell(FromWorker::Point { x: f.at.0, y: f.at.1 });
        self.lasting(format!("set {}", label(&f)), shown_of("set", &f), |s| self.screen.set(&f, &to, &Set { enter, once: asked }, s)).map(|d| { self.has_written(&to); Self::is_seen(&d) })
    }
    /// Enter in a field can send what is in it, so it is judged for itself.
    fn enter_after(&self, text: &str, into: Option<&Found>) -> Is<Gate> {
        let (focus, w) = match into { Some(f) => (f.control.clone(), Some(f.window.clone())), None => (self.screen.focus(), self.screen.front()) };
        // What Enter sends is what stands there now.
        self.gate_at(&|_| Act::Write { text: text.into(), into: focus.as_ref().map(|c| self.thing_in(w.as_ref(), c)), at: w.as_ref().map_or_else(|| self.place_behind(focus.as_ref()), |w| self.place_with(w, focus.as_ref(), true)), enter: true }, focus.as_ref().map(|c| c.rect))
    }
    fn set(&self, args: &Args) -> Is<Val> {
        // set({Name: "Anna", "E-post": "a@b.se"}): one after the other.
        if let (Val::Map(m), true) = (args.get(0), args.get(1).is_nothing() || matches!(args.get(1), Val::Map(_))) && (args.get(0).key("x").is_nothing() || args.get(0).key("y").is_nothing()) {
            let all: Vec<(Rc<str>, Val)> = m.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            if all.is_empty() { return Err(Fault::new("there is nothing in it to set")); }
            let opts = if args.len() > 1 { args.get(1) } else { Val::Undefined };
            for (k, v) in all { self.set_one(&Val::Str(k), &v, &opts)?; }
            return Ok(Val::Bool(true));
        }
        if args.len() < 2 { return Err(Fault::new("set needs what and to which value: set(\"Name\", \"Anna\")")); }
        self.set_one(&args.get(0), &args.get(1), &options(args, 2))
    }
    fn type_text(&self, args: &Args) -> Is<Val> {
        let opts = options(args, 1);
        // type("Search", "cats"): the way others have it, with the field first.
        let (text, into) = match (args.get(0), args.get(1)) { (a, Val::Str(b)) => (b, a), (a, _) => (args.text(0, "what to type").or_else(|e| if a.is_nothing() { Err(e) } else { Ok(a.to_string().into()) })?, if opts.key("into").is_nothing() { Val::Undefined } else { opts.key("into") }) };
        let how = Write { clear: is_flag(&opts, "clear") || is_flag(&opts, "replace"), enter: is_flag(&opts, "enter") || is_flag(&opts, "submit") };
        if into.is_nothing() {
            self.waits_for_what_opens("a");
            let w = self.window(&Val::Undefined)?;
            let focus = self.where_it_is_written(&w);
            if how.clear { self.spares_theirs(focus.as_ref(), &text, &opts)?; }
            let shown = Shown::new("write", &w.app_name);
            // Their own words as they said them, written where they have put the keyboard: nobody has to ask them whether they meant it.
            let is_only_written = !how.enter && !text.ends_with(['\n', '\r']);
            let is_dictated = is_only_written && { let now = self.now.borrow(); now.mode != Mode::Tell && now.given.said.trim() == text.trim() } && !focus.as_ref().is_some_and(|c| c.state.is_secret);
            let place = |anew: bool| if is_only_written { self.place_to_write(&w, focus.as_ref(), anew) } else { self.place_with(&w, focus.as_ref(), true) };
            let before = self.address_at(&w);
            if !is_dictated { match self.gate_at(&|anew| Act::Write { text: text.to_string(), into: focus.as_ref().map(|c| self.thing_in(Some(&w), c)), at: place(anew), enter: how.enter }, focus.as_ref().map(|c| c.rect))? { Gate::Only => { self.note("would have typed".into(), Seen::Unknown, shown); return Ok(Val::Bool(true)); } Gate::Asked => self.still_there(Some(&w), focus.as_ref(), &before, how.enter)?, Gate::Go => {} } }
            return self.lasting(focus.as_ref().map_or_else(|| "type".into(), |c| format!("type into {}", control_label(c))), shown, |s| self.screen.write(&text, None, &how, s)).map(|d| { self.has_written(&text); Self::is_seen(&d) });
        }
        let (f, t, look) = self.find(&into, &opts)?;
        if how.clear { self.spares_theirs(f.control.as_ref(), &text, &opts)?; }
        let Some((f, _)) = self.gate_found(f.clone(), &t, &look, shown_of("set", &f), &|f, at| Act::Write { text: text.to_string(), into: f.control.as_ref().map(thing_of), at: if how.enter { self.place_with(&f.window, f.control.as_ref(), true) } else { wf_safe::Place { can_undo: at.can_undo || !at.is_shell && f.control.as_ref().is_some_and(|c| c.kind == Kind::Field && !c.state.is_secret), ..at } }, enter: how.enter })? else { return Ok(Val::Bool(true)) };
        self.tell(FromWorker::Point { x: f.at.0, y: f.at.1 });
        self.lasting(format!("type into {}", label(&f)), shown_of("set", &f), |s| self.screen.write(&text, Some(&f), &how, s)).map(|d| { self.has_written(&text); Self::is_seen(&d) })
    }
    /// What has the keyboard. A page or a tab that has just opened does not say so at once, so there is another look for a moment before anybody is
    /// asked. A window that never says it is waited for once only.
    fn where_it_is_written(&self, w: &Window) -> Option<Control> {
        let look = || self.screen.focus().filter(|c| matches!(c.kind, Kind::Field | Kind::Document | Kind::Cell | Kind::Combo));
        if let Some(c) = look() { return Some(c); }
        if self.silent.borrow().contains(&w.id) || crate::place::is_terminal(w) { return self.screen.focus(); }
        let found = self.stop().until(Duration::from_millis(700), look);
        if found.is_none() { let mut s = self.silent.borrow_mut(); if s.len() > 200 { s.clear(); } s.insert(w.id); }
        found.or_else(|| self.screen.focus())
    }
    /// Which page stands in it, for a window with pages.
    fn address_at(&self, w: &Window) -> Option<String> { self.place_of(w, false).address }
    /// The person has answered a question, and perhaps pressed something else on the way: what is typed must not land there.
    /// `sends`: what stands in the field goes somewhere with it, so that has to be the same as well.
    fn still_there(&self, w: Option<&Window>, focus: Option<&Control>, address: &Option<String>, sends: bool) -> Is<()> {
        let from = Instant::now();
        loop {
            let (now, has) = (self.screen.front(), self.screen.focus());
            let is_same = now.as_ref().map(|n| n.id) == w.map(|w| w.id) && match (focus, &has) { (Some(a), Some(b)) => is_it_still(a, b) && (!sends || a.value == b.value), (None, _) => true, _ => false };
            // A page can have become another one in the same window meanwhile.
            if is_same && (address.is_none() || now.as_ref().is_some_and(|n| self.place_of(n, true).address == *address)) { return Ok(()); }
            // Our own question has just gone, and what lay under it gets the keyboard back.
            if from.elapsed() > Duration::from_millis(700) { return Err(Fault::new(format!("the keyboard is somewhere else since the person was asked: {}", now.map_or_else(|| "no window is in front".into(), |n| format!("\"{}\" is in front", one_line(&n.title, 60)))))); }
            if !self.stop().rest(Duration::from_millis(30)) { return Err(Fault::stop("the person stopped it")); }
        }
    }
    /// The last keys may have opened a box, a menu or another program, and what comes now is meant for that: then it is there first, for as long as such a thing takes, counted
    /// from those keys. What goes together with them, like the second half of Ctrl+K Ctrl+S, waits for nothing.
    fn waits_for_what_opens(&self, next: &str) {
        let Some(o) = self.opening.borrow_mut().take_if(|o| !wf_safe::can_come_at_once(&o.keys, next)) else { return };
        let left = Duration::from_millis(700).saturating_sub(o.at.elapsed());
        if left.is_zero() { return; }
        self.stop().until(left, || {
            let is_other = self.screen.front().map(|w| w.id) != o.front || o.is_seen && match (&o.focus, &self.screen.focus()) { (Some(a), Some(b)) => !is_it_still(a, b), (a, b) => a.is_some() != b.is_some() };
            is_other.then_some(())
        });
    }
    fn key(&self, args: &Args) -> Is<Val> {
        let opts = options(args, 1);
        // key("ctrl", "s") and key(["ctrl", "s"]) are ctrl+s.
        let parts: Vec<String> = match args.get(0) { Val::List(l) => l.borrow().iter().map(|v| v.to_string()).collect(), _ => args.all.iter().take_while(|v| matches!(v, Val::Str(_))).map(|v| v.to_string()).collect() };
        if parts.is_empty() { return Err(Fault::new("say which key: key(\"ctrl+s\")")); }
        let keys = parts.join("+");
        let times = opts.key("times").num();
        let times = if times >= 1.0 { times.min(200.0) as u32 } else { 1 };
        self.waits_for_what_opens(&keys);
        let window = match opts.key("in") { Val::Undefined | Val::Null => None, v => Some(self.window(&v)?) };
        let front = self.screen.front();
        let w = window.clone().or_else(|| front.clone());
        // What has the keyboard here says nothing about a window that lies behind: there nobody knows it, and a box that stands before that window gets the keys.
        let is_front = w.as_ref().map(|w| w.id) == front.as_ref().map(|f| f.id);
        let focus = if is_front { self.screen.focus() } else { None };
        let has_box = !is_front && self.screen.windows().iter().any(|o| o.owner.is_some() && o.owner == w.as_ref().map(|w| w.id));
        let place = |w: &Window, anew: bool| { let mut p = self.place_with(w, focus.as_ref(), anew); p.can_undo &= !has_box; p };
        let (matters, shown) = (may_matter(&keys), Shown::new("press", &keys));
        let before = w.as_ref().and_then(|w| self.address_at(w));
        match self.gate_at(&|anew| Act::Keys { keys: keys.clone(), times, focus: focus.as_ref().map(|c| self.thing_in(w.as_ref(), c)), at: w.as_ref().map_or_else(|| self.place_behind(focus.as_ref()), |w| place(w, anew || matters)) }, None)? { Gate::Only => { self.note(format!("would have pressed {keys}"), Seen::Unknown, shown); return Ok(Val::Bool(true)); } Gate::Asked if window.is_none() => self.still_there(w.as_ref(), focus.as_ref(), &before, true)?, _ => {} }
        let k = Keys { keys: keys.clone(), times, window: window.map(|w| w.id) };
        let does = |s: &Stop| self.screen.keys(&k, s);
        let at = Instant::now();
        let d = if only_moves(&keys) { self.on_screen(format!("press {keys}"), shown, does) } else { self.lasting(format!("press {keys}"), shown, does) }?;
        if !wf_safe::can_come_at_once(&keys, "enter") { self.opening.replace(Some(Opening { keys, at, front: w.map(|w| w.id), focus, is_seen: is_front })); }
        Ok(Self::is_seen(&d))
    }
    fn scroll(&self, args: &Args) -> Is<Val> {
        let opts = options(args, 1);
        let way = |s: &str| Some(match s.to_lowercase().as_str() { "down" => Way::Down, "up" => Way::Up, "left" => Way::Left, "right" => Way::Right, "top" | "start" | "home" => Way::Start, "bottom" | "end" => Way::End, _ => return None });
        let (first, second) = (args.get(0), args.get(1));
        let how = first.as_str().and_then(way).or_else(|| second.as_str().and_then(way)).or_else(|| opts.key("direction").as_str().and_then(way));
        let amount = [opts.key("amount"), second.clone(), args.get(2)].iter().find_map(|v| if let Val::Num(n) = v { Some(*n) } else { None });
        // A number alone goes down, below nothing up.
        let (how, amount) = match (how, &first) { (None, Val::Num(n)) => (Some(if *n < 0.0 { Way::Up } else { Way::Down }), Some(n.abs())), h => (h.0, amount) };
        // Something named and no way: until it is seen.
        let Some(how) = how else {
            let (f, ..) = self.find(&first, &opts)?;
            return Ok(f.control.map_or(Val::Bool(true), |c| self.control_val(c)));
        };
        let at = if first.as_str().is_some_and(|s| way(s).is_none()) || matches!(first, Val::Object(_)) { Some(first.clone()) } else if matches!(opts.key("in"), Val::Undefined | Val::Null) { None } else { Some(opts.key("in")) };
        let f = match at {
            None => None,
            Some(v) => { let w = match &v { Val::Str(s) => self.window_named(s), v => v.as_window() }; match w { Some(w) => Some(Found { control: None, at: w.rect.middle(), window: w, around: String::new() }), None => Some(self.find(&v, &Val::Undefined)?.0) } }
        };
        let notches = amount.filter(|a| *a > 0.0).map_or(5.0, |a| if a > 50.0 { a / 100.0 } else { a });
        self.on_screen("scroll".into(), Shown::new("scroll", ""), |s| self.screen.scroll(f.as_ref(), how, notches, s)).map(|d| Self::is_seen(&d))
    }
    fn hover(&self, args: &Args) -> Is<Val> { let (f, ..) = self.find(&args.get(0), &options(args, 1))?; self.on_screen(format!("point at {}", label(&f)), shown_of("look", &f), |s| self.screen.hover(&f, s)).map(|d| Self::is_seen(&d)) }
    fn drag(&self, args: &Args) -> Is<Val> {
        let opts = options(args, 2);
        let (from, t, look) = self.find(&args.get(0), &opts)?;
        let (to, ..) = self.find(&args.get(1), &opts)?;
        let said = |i: usize| text_of(&args.get(i).key("name")).unwrap_or_default();
        // Letting something go over something is judged by what it is let go over.
        let shown = shown_of("move", &from);
        let Some((from, _)) = self.gate_found(from, &t, &look, shown.clone(), &|from, _| Act::Drop { thing: self.thing_seen(from, &said(0)), onto: self.thing_seen(&to, &said(1)), at: self.place_of(&to.window, true) })? else { return Ok(Val::Bool(true)) };
        self.lasting(format!("drag {} to {}", label(&from), label(&to)), shown, |s| self.screen.drag(&from, &to, s)).map(|d| Self::is_seen(&d))
    }
    fn draw(&self, args: &Args) -> Is<Val> {
        let Val::List(l) = args.get(0) else { return Err(Fault::new("draw needs a list of places in the last picture: draw([[10, 10], [200, 80]])")) };
        let places = { let p = self.picture.borrow();
        let Some(p) = p.as_ref() else { return Err(Fault::new("the places are those of the last picture, and you have not seen one: use picture() first")) };
        l.borrow().iter().map(|v| { let (x, y) = match v { Val::List(q) => { let q = q.borrow(); (q.first().map_or(f64::NAN, Val::num), q.get(1).map_or(f64::NAN, Val::num)) } v => (v.key("x").num(), v.key("y").num()) }; if x.is_finite() && y.is_finite() { Ok(p.on_screen(x, y)) } else { Err(Fault::new(format!("{} is no place: write [x, y]", kind_of(v)))) } }).collect::<Is<Vec<_>>>()? };
        let [first, .., last] = places[..] else { return Err(Fault::new("a line needs two places at least")) };
        // A line over a canvas is only a line; one that begins on a thing takes it along.
        let ends = [first, last].map(|(x, y)| self.screen.find(&Target::Place(x, y), &Look::default(), &self.stop()).ok());
        if let [Some(a), Some(b)] = &ends && a.control.as_ref().is_some_and(|c| !matches!(c.kind, Kind::Document | Kind::Picture | Kind::Pane | Kind::Group | Kind::Window | Kind::Other)) && !matches!((&a.control, &b.control), (Some(x), Some(y)) if x.rect == y.rect) {
            let act = |_: bool| Act::Drop { thing: self.thing_seen(a, ""), onto: self.thing_seen(b, "a place in the window"), at: self.place_of(&b.window, true) };
            if let Gate::Only = self.gate_at(&act, None)? { return Ok(Val::Bool(true)); }
        } else { self.may_change()?; }
        self.lasting("draw".into(), Shown::new("draw", ""), |s| self.screen.draw(&places, s)).map(|d| Self::is_seen(&d))
    }
    fn open(&self, args: &Args) -> Is<Val> {
        let what = args.text(0, "what to open")?;
        let path = if what.contains(['/', '\\']) && !what.contains("://") { self.path(&what).ok().filter(|p| p.exists()) } else { None };
        let mut all = match path { Some(p) if p.is_dir() => vec![Openable::Folder(p)], Some(p) => vec![Openable::File(p)], None => self.screen.what_is(&what) };
        if all.is_empty() { return Err(Fault::new(format!("nothing here is called \"{}\": no program, file, folder or open window. Look with files(), or open an address.", one_line(&what, 80)))); }
        if let [Openable::With { exe, name, .. }] = all.as_slice() && does_what_it_is_given(exe) { return Err(Fault::new(format!("{name} runs what it is given: use run(...) for that"))); }
        if let [Openable::With { exe, name, .. }] = all.as_slice() && let Gate::Only = self.gate(&Act::Open { what: format!("{name}\n{}", exe.display()), kind: Opens::Program, carries: false, is_known: false })? { self.note(format!("would have opened {}", one_line(&what, 100)), Seen::Unknown, Shown::new("open", &one_line(&what, 60))); return Ok(Val::Bool(true)); }
        if all.len() > 1 { return Err(Fault::new(format!("\"{}\" can be {}: say which", one_line(&what, 60), all.iter().take(8).map(openable_name).collect::<Vec<_>>().join(", ")))); }
        let o = all.remove(0);
        let (shown, kind) = match &o {
            Openable::Program { name, .. } => (name.clone(), Opens::Program), Openable::Folder(p) => (p.display().to_string(), Opens::Folder), Openable::Address(a) => (a.clone(), Opens::Address), Openable::Uri(a) => (a.clone(), Opens::Setting), Openable::Window(_, t) => (t.clone(), Opens::Program),
            // "calc" may be found as a file: it is a program all the same, and the gate looks where it lies.
            Openable::With { what, .. } => (what.clone(), if what.contains("://") { Opens::Address } else if Path::new(what).is_dir() { Opens::Folder } else if runs(Path::new(what)) { Opens::Runs } else { Opens::File }),
            Openable::File(p) => (p.display().to_string(), if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) { Opens::Program } else if runs(p) { Opens::Runs } else { Opens::File }),
        };
        let carries = kind == Opens::Address && self.takes_along(&if shown.contains("://") { shown.clone() } else { format!("https://{shown}") });
        let told = Shown::new("open", &match &o { Openable::File(p) | Openable::Folder(p) => file_name(p), Openable::Address(a) => host(a).to_string(), Openable::With { what, .. } if what.contains("://") => host(what).to_string(), Openable::With { what, .. } => file_name(Path::new(what)), Openable::Window(_, t) => t.clone(), o => openable_name(o) });
        // A name in the Start menu may be anybody's: where it leads to is judged, too.
        let judged = match &o { Openable::Program { id, name } if id.contains('\\') => format!("{name}\n{id}"), _ => shown.clone() };
        if let Gate::Only = self.gate(&Act::Open { what: judged, kind, carries, is_known: matches!(&o, Openable::Program { .. }) })? { self.note(format!("would have opened {shown}"), Seen::Unknown, told); return Ok(Val::Bool(true)); }
        let mut w = None;
        if kind == Opens::Address { self.went_to(&shown); }
        self.on_screen(format!("open {}", openable_name(&o)), told, |s| self.screen.open(&o, s).map(|(d, x)| { w = x; d }))?;
        Ok(w.map_or(Val::Bool(true), |w| self.window_val(w)))
    }
    fn place(&self, args: &Args) -> Is<Val> {
        // place("left") is the window in front.
        let word = |v: &Val| v.as_str().and_then(|s| Some(match s.to_lowercase().replace([' ', '-', '_'], "").as_str() { "left" => Place::Left, "right" => Place::Right, "top" => Place::Top, "bottom" => Place::Bottom, "topleft" => Place::TopLeft, "topright" => Place::TopRight, "bottomleft" => Place::BottomLeft, "bottomright" => Place::BottomRight, "middle" | "center" | "centre" => Place::Middle, "max" | "maximize" | "maximized" | "full" => Place::Max, "min" | "minimize" | "minimized" => Place::Min, "normal" | "usual" | "restore" => Place::Usual, "nextscreen" | "otherscreen" | "next" => Place::NextScreen, _ => return None }));
        let (w, p) = if args.len() == 1 { (Val::Undefined, args.get(0)) } else { (args.get(0), args.get(1)) };
        let to = match &p {
            Val::Map(_) => { let g = |a: &str, b: &str| { let v = p.key(a); let v = if v.is_nothing() { p.key(b) } else { v }; v.num() }; let r = [g("x", "left"), g("y", "top"), g("w", "width"), g("h", "height")]; if r.iter().any(|v| !v.is_finite()) { return Err(Fault::new("a place for a window needs x, y, w and h")); } Place::At(Rect::new(r[0] as i32, r[1] as i32, r[2] as i32, r[3] as i32)) }
            p => word(p).ok_or_else(|| Fault::new(format!("{} is no place for a window: use left, right, top, bottom, max, min, middle or {{x, y, w, h}}", kind_of(p))))?,
        };
        let w = self.window(&w)?;
        self.no_desktop(&w)?;
        self.on_screen(format!("move \"{}\"", one_line(&w.title, 60)), Shown::new("move", &w.app_name), |s| self.screen.place(w.id, to, s)).map(|d| Self::is_seen(&d))
    }
    fn close_window(&self, args: &Args) -> Is<Val> {
        let w = self.window(&args.get(0))?;
        self.no_desktop(&w)?;
        let at = self.place_of(&w, false);
        // A star or a dot in the title is how programs show that something is not saved.
        let has_unsaved = w.title.starts_with(['*', '●', '•']) || w.title.contains("* -") || w.title.ends_with('*');
        if let Gate::Only = self.gate(&Act::Close { at, has_unsaved })? { self.note(format!("would have closed \"{}\"", one_line(&w.title, 60)), Seen::Unknown, Shown::new("close", &w.app_name)); return Ok(Val::Bool(true)); }
        self.on_screen(format!("close \"{}\"", one_line(&w.title, 60)), Shown::new("close", &w.app_name), |s| self.screen.close(w.id, s)).map(|d| Self::is_seen(&d))
    }

    // ---- seeing

    fn look(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let opts = args.choices();
        let v = args.get(0);
        let desktop = match &v { Val::Str(s) if self.window_named(s).is_none() => self.desktop_named(s), Val::Str(_) | Val::Object(_) => None, _ if self.screen.front().is_none() => self.screen.desktop(), _ => None };
        let w = match desktop { Some(d) => d, None => self.window(if matches!(v, Val::Map(_)) { &Val::Undefined } else { &v })? };
        if is_flag(&opts, "picture") { self.take(Part::Window(w.id))?; }
        let s = self.screen.scene(w.id, Duration::from_millis(2500), &self.stop()).map_err(|b| Fault::new(blind(&b)))?;
        let text = s.told(if is_flag(&opts, "all") { 60_000 } else { 14_000 });
        if self.screen.front().is_some_and(|f| f.id == w.id) { self.has_seen(&text); } else { self.has_listed(&text); }
        self.now_told(&s);
        let mut now = self.now.borrow_mut();
        (now.looked, now.on_screen) = (true, true);
        drop(now);
        Ok(text.into())
    }
    fn take(&self, of: Part) -> Is<()> {
        let p = self.screen.picture(Shot { of, longest: Some(1280), numbers: false, format: wf_eyes::Format::Jpeg(78) }, &self.stop()).map_err(|b| Fault::new(blind(&b)))?;
        let mut now = self.now.borrow_mut();
        if now.pictures.len() >= 6 { return Err(Fault::new("that is enough pictures for one script")); }
        now.pictures.push(p.bytes.clone());
        drop(now);
        *self.picture.borrow_mut() = Some(p);
        Ok(())
    }
    pub(crate) fn saw(&self, p: Picture) { *self.picture.borrow_mut() = Some(p); }
    fn show_picture(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let is_saved = !options(args, 1).key("save").is_nothing();
        let of = match args.get(0) {
            Val::Undefined | Val::Null => Part::Front,
            Val::Str(s) if &*s == "screen" => Part::Screen,
            // A picture in a file: what files() gives, a path, or a name.
            m @ Val::Map(_) if m.key("path").as_str().is_some() => { let p = self.path_at(args, 0)?; return self.picture_file(&p, is_saved); }
            Val::Str(s) if s.contains(['\\', '/', '.']) && self.path(&s).is_ok_and(|p| is_picture(&p) && p.is_file()) => { let p = self.path(&s)?; return self.picture_file(&p, is_saved); }
            // "AC/DC - Spotify" is a window.
            Val::Str(s) if s.contains(['\\', '/']) && self.window_named(&s).is_none() => { let p = self.path(&s)?; return self.picture_file(&p, is_saved); }
            Val::Object(o) if o.as_any().is::<ControlThing>() => { let Some(c) = o.as_any().downcast_ref::<ControlThing>() else { return Ok(Val::Null) }; Part::Rect(self.screen.again(&c.c).unwrap_or_else(|| c.c.clone()).rect) }
            v => Part::Window(self.window(&v)?.id),
        };
        // For the person, into a file: as sharp as the screen is.
        if let Some(to) = text_of(&options(args, 1).key("save")) {
            let to = self.path(&to)?;
            let is_png = !to.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
            if let Gate::Only = self.gate(&Act::File { does: if to.exists() { FileAct::Change } else { FileAct::New }, what: real_file(&to).display().to_string(), to: None, more: Vec::new(), count: 1, is_kept: true, is_foreign: !own_folder(&real_file(&to)) })? { return Ok(to.display().to_string().into()); }
            let p = self.screen.picture(Shot { of, longest: None, numbers: false, format: if is_png { wf_eyes::Format::Png } else { wf_eyes::Format::Jpeg(90) } }, &self.stop()).map_err(|b| Fault::new(blind(&b)))?;
            self.keep(|k| k.write(&to, &p.bytes))?;
            self.note(format!("saved a picture as {}", short(&to)), Seen::Yes, Shown::new("write", &file_name(&to)));
            return Ok(to.display().to_string().into());
        }
        self.take(of)?;
        Ok("the picture comes with the answer".into())
    }
    fn picture_file(&self, p: &Path, is_saved: bool) -> Is<Val> {
        if is_saved { return Err(Fault::new("save is for a picture of a window or the screen. A file is there already: copy(path, to) makes another of it")); }
        if p.is_dir() { return Err(Fault::new(format!("{} is a folder: files() gives what is in it", p.display()))); }
        self.may_read(p)?;
        let n = self.now.borrow().pictures.len();
        if n >= 12 { return Err(Fault::new("that is enough pictures for one script: 12. Go on with the next ones in another")); }
        self.shows("read", &file_name(p));
        if std::fs::metadata(p).is_ok_and(|m| m.len() > 200_000_000) { return Err(Fault::new(format!("{} is too large to be looked at", p.display()))); }
        let b = std::fs::read(p).map_err(|e| Fault::new(format!("{} could not be read: {e}", p.display())))?;
        // One or a few are looked at closely, many to see what each of them shows.
        let Some(b) = wf_eyes::picture_of(&b, if n < 4 { 1280 } else { 900 }) else { return Err(Fault::new(format!("{} is no picture that Windows can open", p.display()))) };
        // What stands on it was written by somebody, as in any other file.
        self.has_read_theirs(&format!("[a picture: {}]", file_name(p)));
        self.now.borrow_mut().pictures.push(b);
        Ok(format!("the picture in {} comes with the answer", p.display()).into())
    }
    fn text(&self, args: &Args, m: &Machine) -> Is<Val> {
        self.check()?;
        let v = args.get(0);
        match &v {
            Val::Undefined | Val::Null | Val::Map(_) => { let w = self.window(&v.key("in"))?; self.text_from(Of::Window(w.id)) }
            Val::Str(s) => match self.window_named(s) { Some(w) => self.text_from(Of::Window(w.id)), None if s.contains(['\\', '/']) => self.read(args, m), None => { let (f, ..) = self.find(&v, &options(args, 1))?; match &f.control { Some(c) => self.text_from(Of::Control(c)), None => Err(Fault::new("there is no text there")) } } },
            Val::Object(o) if o.as_any().is::<WindowThing>() => { let w = self.window(&v)?; self.text_from(Of::Window(w.id)) }
            _ => { let (f, ..) = self.find(&v, &options(args, 1))?; match &f.control { Some(c) => self.text_from(Of::Control(c)), None => Err(Fault::new("there is no text there")) } }
        }
    }

    // ---- files

    /// Where a script means. Without a folder it is the one the work was given, else the desktop's owner's own.
    pub(crate) fn path(&self, p: &str) -> Is<PathBuf> {
        let p = p.trim().trim_matches('"');
        if p.is_empty() { return Err(Fault::new("the path is empty")); }
        let folder = self.now.borrow().given.folder.clone();
        if !folder.is_empty() && !p.contains(':') && !p.starts_with(['\\', '/', '~', '%']) {
            // "./x" is here and nowhere else.
            if let Some(p) = p.strip_prefix("./").or_else(|| p.strip_prefix(".\\")) { return self.unless_ours(Path::new(&folder).join(p)); }
            let here = Path::new(&folder).join(p);
            // One of the person's own folders goes before a new one with that name, unless it is there.
            if here.exists() || !p.contains(['/', '\\']) || wf_files::whole_path(p).is_err() { return self.unless_ours(here); }
        }
        self.unless_ours(wf_files::whole_path(p).map_err(Fault::new)?)
    }
    /// What the person has told Windfall is asked for at the door, and given to an app they have allowed: however the way there is written.
    fn unless_ours(&self, p: PathBuf) -> Is<PathBuf> { if self.now.borrow().given.who == "app" && closed_to_apps(&p, wf_base::files::home()) { Err(Fault::new(NOT_FOR_APPS)) } else { Ok(p) } }
    fn path_at(&self, args: &Args, i: usize) -> Is<PathBuf> {
        match args.get(i) { m @ Val::Map(_) if m.key("path").as_str().is_some() => self.path(m.key("path").as_str().unwrap_or("")), _ => self.path(&args.text(i, "the path")?) }
    }
    fn keep<T>(&self, f: impl FnOnce(&mut Keep) -> Result<T, String>) -> Is<T> {
        let mut now = self.now.borrow_mut();
        if now.keep.is_none() {
            let mut k = Keep::begin(&self.undo_folder, if now.given.title.is_empty() { &now.given.said } else { &now.given.title }, &now.stop);
            // No second copy of what holds keys and passwords comes to lie there because a command works beside it.
            k.spare(|p| wf_safe::holds_keys(&p.to_string_lossy()));
            self.tell(FromWorker::Keeping { request: now.given.request.clone(), id: k.id() });
            now.keep = Some(k);
        }
        let r = now.keep.as_mut().map(f);
        r.unwrap_or_else(|| Err("nothing could be kept, so nothing was changed".into())).map_err(Fault::new)
    }
    /// What it is that something is done to, as the judge needs it. A button that unfolds may send as well: that one is asked itself.
    fn thing_seen(&self, f: &Found, seen: &str) -> Thing {
        let only_opens = f.control.as_ref().filter(|c| may_do_both(c)).and_then(|c| self.screen.again(c)).is_some_and(|c| c.can.expand && !c.can.press && !c.can.toggle);
        let t = thing_seen(f, seen);
        Thing { opens: t.opens || only_opens, ..t }
    }
    /// A change to files: judged, done, told.
    fn on_files<T>(&self, does: FileAct, all: &[(PathBuf, Option<PathBuf>)], what: String, act_name: &str, f: impl FnOnce(&mut Keep) -> Result<T, String>) -> Is<Option<T>> {
        let Some((p, _)) = all.first() else { return Ok(None) };
        let shown = Shown { more: (all.len() - 1) as u32, ..Shown::new(act_name, &file_name(p)) };
        self.on_files_as(does, all, what, shown, f)
    }
    fn on_files_as<T>(&self, does: FileAct, all: &[(PathBuf, Option<PathBuf>)], what: String, shown: Shown, f: impl FnOnce(&mut Keep) -> Result<T, String>) -> Is<Option<T>> {
        let Some((p, _)) = all.first() else { return Ok(None) };
        // Judged where they really are. A link that is moved or taken away is a thing of its own; one that is written through is what it points at.
        let mut real = all.iter().map(|(p, t)| (if matches!(does, FileAct::Move | FileAct::Remove) { real_place(p) } else { real_file(p) }, t.as_deref().map(real_file)));
        let (first, mut more): (_, Vec<_>) = (real.next().unwrap_or_default(), real.collect());
        // What is written into a file is in it by all of its names.
        if does == FileAct::Change { more.extend(self.other_names(p).map(|p| (p, None))); }
        let own = std::iter::once(&first).chain(&more).all(|(p, t)| own_folder(p) && t.as_deref().is_none_or(own_folder));
        self.on_real(does, first, more, own, what, shown, f)
    }
    /// The same for places that are known to be what they seem.
    fn on_real<T>(&self, does: FileAct, first: (PathBuf, Option<PathBuf>), more: Vec<(PathBuf, Option<PathBuf>)>, own: bool, what: String, shown: Shown, f: impl FnOnce(&mut Keep) -> Result<T, String>) -> Is<Option<T>> {
        let text = |p: &Path| p.display().to_string();
        let (does, count) = if does == FileAct::Remove { self.much(std::iter::once(&first).chain(&more).map(|(p, _)| p.clone()).collect::<Vec<_>>().as_slice()).map_or((does, 1 + more.len()), |n| (FileAct::RemoveMuch, n)) } else { (does, 1 + more.len()) };
        // What this request itself puts aside for a while, where Windows has such things, is its own: to write, to change, to clear away, and to put where the person wants it.
        let own = own || matches!(does, FileAct::New | FileAct::Change | FileAct::Remove | FileAct::Move) && {
            // (The disk's clock goes in steps and may be a little behind ours.)
            let (since, temp) = (self.now.borrow().since - Duration::from_millis(40), std::fs::canonicalize(std::env::temp_dir()).unwrap_or_default());
            let is_there = temp.components().count() > 2;
            let all: Vec<PathBuf> = std::iter::once(&first).chain(&more).map(|(p, _)| p.clone()).collect();
            let is_ours = |p: &PathBuf| match p.symlink_metadata() {
                Ok(m) => std::fs::canonicalize(p).is_ok_and(|p| p != temp && p.starts_with(&temp)) && m.created().is_ok_and(|c| c >= since),
                Err(_) => does == FileAct::New && p.ancestors().skip(1).find_map(|a| std::fs::canonicalize(a).ok()).is_some_and(|a| a.starts_with(&temp)),
            };
            let is_theirs = |t: &Path| own_folder(t) || t.ancestors().skip(1).find_map(|a| std::fs::canonicalize(a).ok()).is_some_and(|a| a.starts_with(&temp));
            is_there && all.iter().all(is_ours) && std::iter::once(&first).chain(&more).all(|(_, t)| t.as_deref().is_none_or(is_theirs)) && (does != FileAct::Remove || theirs_in(&all, since, 1).0 == 0)
        };
        let act = Act::File { does, what: text(&first.0), to: first.1.as_deref().map(text), more: more.iter().map(|(p, t)| (text(p), t.as_deref().map(text))).collect(), count, is_kept: true, is_foreign: !own };
        if let Gate::Only = self.gate(&act)? { self.note(format!("would have {what}"), Seen::Unknown, shown); return Ok(None); }
        self.tell(FromWorker::Doing { id: self.id(), what: what.clone(), shown: shown.clone() });
        let r = self.keep(f)?;
        self.note(what, Seen::Yes, shown);
        Ok(Some(r))
    }
    /// How many files of theirs go, when that is much: a whole folder with something in it, or more than one would look through. That is asked about although it can be put back.
    fn much(&self, all: &[PathBuf]) -> Option<usize> {
        let since = self.now.borrow().since;
        let (n, is_folder) = theirs_in(all, since, 9999);
        (is_folder || n > 20).then_some(n)
    }
    /// But not those that we have given it ourselves, so that it can be had back.
    fn other_names(&self, p: &Path) -> impl Iterator<Item = PathBuf> { let ours = self.undo_folder.to_string_lossy().to_lowercase(); other_names(p).into_iter().filter(move |p| !Path::new(&p.to_string_lossy().to_lowercase()).starts_with(&ours)) }
    /// Reading is free, but not where passwords and keys are kept.
    fn may_read(&self, p: &Path) -> Is<()> {
        let more = self.other_names(p).map(|p| (p.display().to_string(), None)).collect::<Vec<_>>();
        match self.judged(&Act::File { does: FileAct::Read, what: real_file(p).display().to_string(), to: None, count: 1 + more.len(), more, is_kept: true, is_foreign: false })? { Gate::Only => Err(Fault::stop("nothing is done now, only told")), _ => Ok(()) }
    }
    fn files(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let opts = args.choices();
        let pattern = match args.get(0) { Val::Str(s) => s.to_string(), _ => args.text(0, "which files")?.to_string() };
        let by = match text_of(&opts.key("by")).unwrap_or_default().to_lowercase().as_str() { "size" | "largest" | "large" => wf_files::By::Large, "name" => wf_files::By::Name, _ => wf_files::By::New };
        let all = self.listed(pattern, is_flag(&opts, "deep") || is_flag(&opts, "recursive"), by)?;
        Ok(Val::list(all.into_iter().map(|e| {
            let date = |ms: f64| Val::Date(Rc::new(Cell::new(ms)));
            Val::map(vec![("path", e.path.display().to_string().into()), ("name", e.name.into()), ("ext", e.ext.into()), ("size", (e.size as f64).into()), ("modified", date(e.changed)), ("created", date(e.made)), ("isFolder", e.is_folder.into())])
        }).collect()))
    }
    fn listed(&self, pattern: String, deep: bool, by: wf_files::By) -> Is<Vec<wf_files::Entry>> {
        let folder = self.now.borrow().given.folder.clone();
        let whole = if !folder.is_empty() && !pattern.contains(':') && !pattern.starts_with(['\\', '/', '~', '%']) && Path::new(&folder).join(pattern.split(['/', '\\', '*', '?']).next().unwrap_or("")).exists() { format!("{folder}\\{pattern}") } else { pattern };
        let mut all = wf_files::list_by(&whole, deep, by, 20_000, &self.stop()).map_err(Fault::new)?;
        self.check()?;
        if self.now.borrow().given.who == "app" && !all.is_empty() {
            // Each folder is looked at once.
            let (home, mut known) = (wf_base::files::home(), std::collections::HashMap::<PathBuf, bool>::new());
            all.retain(|e| { let at = if e.is_folder { &e.path } else { e.path.parent().unwrap_or(&e.path) }; !*known.entry(at.to_path_buf()).or_insert_with(|| closed_to_apps(at, home)) });
            if all.is_empty() { return Err(Fault::new(NOT_FOR_APPS)); }
        }
        self.has_listed(&all.iter().take(5000).map(|e| e.name.as_str()).collect::<Vec<_>>().join("\n"));
        Ok(all)
    }
    fn read(&self, args: &Args, m: &Machine) -> Is<Val> {
        self.check()?;
        if let Some(url) = args.get(0).as_str().filter(|u| { let u = u.trim().to_lowercase(); u.starts_with("http://") || u.starts_with("https://") }) { return self.read_page(url.trim(), args, m); }
        let p = self.path_at(args, 0)?;
        if p.is_dir() { return Err(Fault::new(format!("{} is a folder: use files()", p.display()))); }
        self.may_read(&p)?;
        self.shows("read", &file_name(&p));
        let t = wf_office::text_of(&p, 4_000_000, &self.stop()).map_err(Fault::new)?;
        self.has_read_theirs(&t);
        Ok(t.into())
    }
    /// The text of a page without a browser, or with one where it is only put together there; and of a document that lies on the net.
    fn read_page(&self, url: &str, args: &Args, m: &Machine) -> Is<Val> {
        let name = plain_address(url).rsplit('/').next().unwrap_or("").to_lowercase();
        if let Some((_, ext)) = name.rsplit_once('.').filter(|(_, e)| ["pdf", "docx", "xlsx", "xls", "doc", "pptx", "ppt", "odt", "ods", "odp", "rtf", "epub", "csv"].contains(e)) {
            let Some(a) = self.answer_of(url, "GET", Vec::new(), String::new())? else { return Ok(Val::Null) };
            if !(200..300).contains(&a.status) { return Err(Fault::new(format!("{} answered {}", one_line(url, 100), a.status))); }
            let p = std::env::temp_dir().join(format!("wf-{}-{}.{ext}", std::process::id(), wf_base::time::now() as u64));
            let t = std::fs::write(&p, &a.bytes).map_err(|e| e.to_string()).and_then(|()| wf_office::text_of(&p, 4_000_000, &self.stop()));
            let _ = std::fs::remove_file(&p);
            let t = t.map_err(Fault::new)?;
            self.has_fetched(&a.url, &t);
            return Ok(t.into());
        }
        if !self.may_go_to(url)? { return Ok(Val::Null); }
        self.shows("read", host(url));
        let private = self.private.borrow().clone();
        match wf_web::read(url, 400_000, &private, &self.stop()).map_err(Fault::new)? {
            Some(t) => { self.went_to(url); self.has_fetched(url, &t); self.note(format!("read {}", one_line(url, 100)), Seen::Yes, Shown::new("read", host(url))); Ok(t.into()) }
            None => match &self.web_open(args)? { Val::Object(o) => o.call("text", Args { all: vec![], line: args.line }, m), _ => Ok(Val::Null) },
        }
    }
    fn table(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let p = self.path_at(args, 0)?;
        let opts = options(args, 1);
        let sheet = text_of(&opts.key("sheet")).or_else(|| text_of(&args.get(1)));
        self.may_read(&p)?;
        self.shows("read", &file_name(&p));
        let (_, rows) = wf_office::table_of(&p, sheet.as_deref(), &self.stop()).map_err(Fault::new)?;
        self.has_read_theirs(&rows.iter().flatten().map(|c| c.to_string()).collect::<Vec<_>>().join(" "));
        if is_flag(&opts, "rows") || matches!(opts.key("header"), Val::Bool(false)) { return Ok(Val::list(rows.iter().map(|r| Val::list(r.iter().map(Val::from_json).collect())).collect())); }
        // The first row that says something names the rest.
        let Some(at) = rows.iter().position(|r| r.iter().filter(|c| !c.is_null() && c.str() != Some("")).count() * 2 >= r.len().max(1)) else { return Ok(Val::list(vec![])) };
        let mut heads: Vec<Rc<str>> = Vec::new();
        for (i, h) in rows[at].iter().enumerate() {
            let h = match h { Json::Str(s) if !s.trim().is_empty() => s.trim().to_string(), Json::Null | Json::Str(_) => format!("column {}", i + 1), v => v.to_string() };
            let n = heads.iter().filter(|x| ***x == *h || x.starts_with(&format!("{h} ("))).count();
            heads.push(if n == 0 { h.into() } else { format!("{h} ({})", n + 1).into() });
        }
        Ok(Val::list(rows[at + 1..].iter().filter(|r| r.iter().any(|c| !c.is_null() && c.str() != Some(""))).map(|r| Val::Map(Rc::new(RefCell::new(heads.iter().cloned().zip(r.iter().map(Val::from_json).chain(std::iter::repeat(Val::Null))).collect())))).collect()))
    }
    fn write_file(&self, args: &Args) -> Is<Val> {
        let p = self.path_at(args, 0)?;
        let opts = options(args, 2);
        let append = is_flag(&opts, "append");
        let over = is_flag(&opts, "over") || is_flag(&opts, "overwrite");
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let what = args.get(1);
        let there = p.exists();
        let is_book = ["xlsx", "xlsm"].contains(&ext.as_str());
        let old = if there && append && !is_book { std::fs::read(&p).map_err(|e| Fault::new(format!("{} could not be read: {e}", p.display())))? } else { Vec::new() };
        let bytes = match &what {
            // What else is in a workbook of theirs stays, or it is said how it can be done.
            Val::List(l) if is_book => {
                let rows = rows_of(&l.borrow());
                wf_office::workbook_at(&p, &match text_of(&opts.key("sheet")) { Some(s) => wf_office::Sheets::One(s.to_string(), rows), None => wf_office::Sheets::Rows(rows) }, append, over).map_err(Fault::new)?
            }
            // {January: rows, February: rows}: a sheet for each.
            Val::Map(m) if is_book => { let sheets = m.borrow().iter().filter_map(|(k, v)| if let Val::List(l) = v { Some((k.to_string(), rows_of(&l.borrow()))) } else { None }).collect(); wf_office::workbook_at(&p, &wf_office::Sheets::Each(sheets), append, over).map_err(Fault::new)? }
            Val::List(l) if ["csv", "tsv"].contains(&ext.as_str()) => {
                let rows = rows_of(&l.borrow());
                let sep = if ext == "tsv" { '\t' } else { text_of(&opts.key("separator")).and_then(|s| s.chars().next()).unwrap_or_else(crate::facts::list_separator) };
                let rows = if append && there && !old.is_empty() && l.borrow().iter().any(|r| matches!(r, Val::Map(_))) { rows.get(1..).unwrap_or_default() } else { &rows[..] };
                // The mark at the beginning is how Excel knows that å is å.
                let mut out = if append && there { old } else { "\u{feff}".as_bytes().to_vec() };
                if !out.is_empty() && !out.ends_with(b"\n") && append && there { out.extend_from_slice(b"\r\n"); }
                for r in rows { out.extend_from_slice(csv_line(r, sep).as_bytes()); out.extend_from_slice(b"\r\n"); }
                out
            }
            _ if ["xlsx", "xlsm", "docx", "pptx", "pdf"].contains(&ext.as_str()) => return Err(Fault::new(format!("a .{ext} is not made from text: write rows to .xlsx, and use com(\"Word.Application\") or the like for the others"))),
            v => {
                let t = match v { Val::Undefined => return Err(Fault::new("say what to write: write(path, text)")), Val::Str(s) => s.to_string(), Val::List(_) | Val::Map(_) => v.to_json().map(|j| j.pretty()).unwrap_or_default(), v => v.to_string() };
                let mut out = old;
                out.extend_from_slice(t.as_bytes());
                out
            }
        };
        let does = if there { FileAct::Change } else { FileAct::New };
        self.on_files(does, &[(p.clone(), None)], format!("{} {}", if append && there { "added to" } else if there { "wrote over" } else { "wrote" }, short(&p)), "save", |k| k.write(&p, &bytes))?;
        Ok(p.display().to_string().into())
    }
    fn move_files(&self, args: &Args, rename: bool) -> Is<Val> {
        let over = is_flag(&options(args, 1), "over") || is_flag(&options(args, 2), "overwrite");
        // Into a folder that is there it keeps its name; a bare name stays in its folder.
        let to_of = |from: &Path, to: &str, is_folder: bool| -> Is<PathBuf> {
            let bare = !to.contains(['/', '\\', ':']);
            let t = if bare && rename { from.with_file_name(to) } else { self.path(to)? };
            let is_itself = t.to_string_lossy().to_lowercase() == from.to_string_lossy().to_lowercase();
            Ok(if !(bare && rename) && (is_folder || t.is_dir() && !is_itself || to.ends_with(['/', '\\'])) { from.file_name().map_or(t.clone(), |n| t.join(n)) } else { t })
        };
        if let Val::List(l) = args.get(0) {
            let l = l.borrow();
            let pair = |v: &Val| -> Is<(PathBuf, PathBuf)> {
                // What several of them go to is a folder, whether it is there yet or not.
                let (a, b, is_folder) = match v { Val::List(p) => { let p = p.borrow(); (p.first().cloned().unwrap_or_default(), p.get(1).cloned().unwrap_or_default(), false) } v => (v.clone(), args.get(1), l.len() > 1) };
                let (Some(a), Some(b)) = (path_text(&a), path_text(&b)) else { return Err(Fault::new("each of them needs from and to: move([[from, to], …]), or a list and a folder")) };
                let from = self.path(&a)?;
                let to = to_of(&from, &b, is_folder)?;
                Ok((from, to))
            };
            let pairs = l.iter().map(pair).collect::<Is<Vec<_>>>()?;
            if pairs.is_empty() { return Ok(0.into()); }
            let n = pairs.len();
            // Where they go to is made when it is not there.
            let all: Vec<_> = pairs.iter().map(|(a, b)| (a.clone(), Some(b.clone()))).collect();
            self.on_files(FileAct::Move, &all, format!("moved {n} files, the first {} to {}", short(&pairs[0].0), short(&pairs[0].1)), "move", |k| { for d in pairs.iter().filter_map(|p| p.1.parent()).collect::<HashSet<_>>() { if !d.exists() { k.folder(d)?; } } k.move_all(&pairs, over) })?;
            return Ok(n.into());
        }
        let from = self.path_at(args, 0)?;
        let to = to_of(&from, &args.text(1, "where to")?, false)?;
        let done = self.on_files(FileAct::Move, &[(from.clone(), Some(to.clone()))], format!("moved {} to {}", short(&from), short(&to)), "move", |k| { if let Some(d) = to.parent().filter(|d| !d.exists()) { k.folder(d)?; } k.move_to(&from, &to, over) })?;
        Ok(done.unwrap_or(to).display().to_string().into())
    }
    fn copy_file(&self, args: &Args) -> Is<Val> {
        let from = self.path_at(args, 0)?;
        let to = args.text(1, "where to")?;
        let t = self.path(&to)?;
        let to = if t.is_dir() || to.ends_with(['/', '\\']) { from.file_name().map_or(t.clone(), |n| t.join(n)) } else { t };
        let over = is_flag(&options(args, 2), "over") || is_flag(&options(args, 2), "overwrite");
        let done = self.on_files(FileAct::Copy, &[(from.clone(), Some(to.clone()))], format!("copied {} to {}", short(&from), short(&to)), "copy", |k| { if let Some(d) = to.parent().filter(|d| !d.exists()) { k.folder(d)?; } k.copy(&from, &to, over) })?;
        Ok(done.unwrap_or(to).display().to_string().into())
    }
    fn zip(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let opts = args.choices();
        let one = |v: &Val| -> Is<Vec<PathBuf>> {
            let p = path_text(v).ok_or_else(|| Fault::new("a path or a list of them is needed: zip(from, to)"))?;
            if !p.contains(['*', '?']) { return Ok(vec![self.path(&p)?]); }
            Ok(self.listed(p, false, wf_files::By::Name)?.into_iter().map(|e| e.path).collect())
        };
        let from = match args.get(0) { Val::List(l) => { let mut all = Vec::new(); for v in l.borrow().iter() { all.extend(one(v)?); } all } v => one(&v)? };
        let Some(first) = from.first() else { return Err(Fault::new("there is nothing to put in it")) };
        if let Some(p) = from.iter().find(|p| !p.exists()) { return Err(Fault::new(format!("{} is not there", p.display()))); }
        let name = format!("{}.zip", if first.is_dir() { file_name(first) } else { first.file_stem().unwrap_or_default().to_string_lossy().into_owned() });
        let to = match args.get(1) {
            Val::Undefined | Val::Null | Val::Map(_) => first.with_file_name(&name),
            v => {
                let t = path_text(&v).ok_or_else(|| Fault::new("the second is where to: zip(from, to)"))?;
                let p = self.path(&t)?;
                let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                if p.is_dir() || t.ends_with(['/', '\\']) { p.join(&name) } else if ext == "zip" { p } else if ["7z", "rar", "tar", "gz", "tgz"].contains(&ext.as_str()) { return Err(Fault::new(format!("a .{ext} cannot be made here, only .zip"))); } else { p.with_file_name(format!("{}.zip", file_name(&p))) }
            }
        };
        let over = is_flag(&opts, "over") || is_flag(&opts, "overwrite");
        self.shows("save", &file_name(&to));
        let parcel = wf_office::gather(&from, &self.stop()).map_err(Fault::new)?;
        self.check()?;
        let pairs: Vec<_> = from.iter().map(|p| (p.clone(), Some(to.clone()))).collect();
        self.on_files_as(FileAct::Copy, &pairs, format!("packed {} files into {}", parcel.files, short(&to)), Shown::new("save", &file_name(&to)), |k| k.made(&to, over, |tmp, stop| wf_office::zip(&parcel, tmp, stop)))?;
        Ok(to.display().to_string().into())
    }
    /// Without a folder it goes beside the file, in one of its own: that which all of it lies in, or one with the name of the file.
    fn unzip(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let file = self.path_at(args, 0)?;
        self.may_read(&file)?;
        let c = wf_office::contents(&file, &self.stop()).map_err(Fault::new)?;
        self.has_listed(&c.names.iter().take(5000).map(|n| n.to_string_lossy()).collect::<Vec<_>>().join("\n"));
        let given = match args.get(1) { Val::Undefined | Val::Null | Val::Map(_) => None, v => Some(self.path(&path_text(&v).ok_or_else(|| Fault::new("the second is the folder it goes to: unzip(file, folder)"))?)?) };
        let inner = given.is_none() && c.only.is_some();
        let to = given.unwrap_or_else(|| {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let name = c.only.clone().unwrap_or_else(|| stem.strip_suffix(".tar").unwrap_or(&stem).to_string());
            (1..).map(|i| file.with_file_name(if i == 1 { name.clone() } else { format!("{name} ({i})") })).find(|p| !p.exists()).unwrap_or_else(|| file.with_file_name(&name))
        });
        let over = is_flag(&args.choices(), "over") || is_flag(&args.choices(), "overwrite");
        // Everything that comes out is judged by where it will lie.
        let real = real_file(&to);
        let mut all = c.names.iter().map(|n| (real.join(n.components().skip(inner as usize).collect::<PathBuf>()), None));
        let first = all.next().unwrap_or((real.clone(), None));
        let what = format!("unpacked {} files to {}: {}{}", c.names.len(), short(&to), c.names.iter().take(12).map(|n| n.display().to_string()).collect::<Vec<_>>().join(", "), if c.names.len() > 12 { " …" } else { "" });
        self.on_real(if over { FileAct::Change } else { FileAct::New }, first, all.collect(), own_folder(&real), what, Shown::new("folder", &file_name(&to)), |k| k.made(&to, over, |tmp, stop| c.unpack(tmp, inner, stop)))?;
        Ok(to.display().to_string().into())
    }
    fn remove(&self, args: &Args) -> Is<Val> {
        let all = match args.get(0) { Val::List(l) => l.borrow().iter().map(|v| path_text(v).ok_or_else(|| Fault::new("a list of paths is needed")).and_then(|p| self.path(&p))).collect::<Is<Vec<_>>>()?, _ => vec![self.path_at(args, 0)?] };
        let Some(first) = all.first() else { return Ok(0.into()) };
        if let Some(p) = all.iter().find(|p| !p.exists()) { return Err(Fault::new(format!("{} is not there", p.display()))); }
        let n = all.len();
        self.on_files(FileAct::Remove, &all.iter().map(|p| (p.clone(), None)).collect::<Vec<_>>(), if n == 1 { format!("put {} in the recycle bin", short(first)) } else { format!("put {n} files in the recycle bin, the first {}", short(first)) }, "remove", |k| { for p in &all { k.remove(p)?; } Ok(()) })?;
        Ok(n.into())
    }
    fn folder(&self, args: &Args) -> Is<Val> {
        let p = self.path_at(args, 0)?;
        if !p.is_dir() { self.on_files(FileAct::New, &[(p.clone(), None)], format!("made the folder {}", short(&p)), "folder", |k| k.folder(&p))?; }
        Ok(p.display().to_string().into())
    }

    // ---- the computer

    fn run(&self, args: &Args) -> Is<Val> {
        let line = args.text(0, "the command")?;
        let opts = options(args, 1);
        let folder = match text_of(&opts.key("in")).or_else(|| text_of(&opts.key("cwd"))) { Some(f) => self.path(&f)?, None => { let f = self.now.borrow().given.folder.clone(); if f.is_empty() { wf_files::whole_path("~").map_err(Fault::new)? } else { f.into() } } };
        // What it is going to change is copied in the moment before it is changed, wherever that lies, so it counts as kept when all of it is known.
        let (mut told, mut scripts) = (wf_safe::command(&line, &[]), Vec::<(String, String)>::new());
        // What was meant is the function, and what would be done is the other one: nobody can say yes to that.
        if let Some((n, to)) = &told.mistaken { return Err(Fault::new(format!("nothing was run: \"{n}\" is PowerShell's own short name for {to}, and that one is called, not a function of the same name. Give the function another name"))); }
        // A file of commands may run another one, and that one a third.
        for _ in 0..6 {
            told.scripts.retain(|n| !scripts.iter().any(|s| s.0 == *n));
            let more = scripts_of(&told.scripts, &folder);
            if more.is_empty() { break; }
            scripts.extend(more);
            told = wf_safe::command(&line, &scripts);
        }
        let shown = Shown::new("run", "");
        // The command is judged by the names that stand in it. Where one of them leads somewhere else, that is judged, too.
        for p in &wf_files::named_in(&line, Some(&folder)) { if let Some(r) = leads_elsewhere(p) { self.may_read(&r)?; } }
        for r in told.changes.iter().filter_map(|c| in_folder(c, &folder)).filter_map(|p| leads_elsewhere(&p)) { self.gate(&Act::File { does: FileAct::Change, what: r.display().to_string(), to: None, more: Vec::new(), count: 1, is_kept: true, is_foreign: !own_folder(&r) })?; }
        // What lies in the folder it works in is watched as well, for what a script does that it only calls.
        let mut watched: Vec<PathBuf> = told.changes.iter().filter_map(|c| placed(c, &folder)).flat_map(either).map(before_the_star).chain(wf_files::named_in(&line, Some(&folder))).collect();
        watched.push(folder.clone());
        match self.let_run(&line, &folder, &told, &scripts, watched) {
            Ok(true) => {}
            // It is not done after all: what they have done themselves while they were asked is theirs.
            r => { if let Some(k) = self.now.borrow_mut().keep.as_mut() { k.look_away(); } r?; self.note(format!("would have run {}", one_line(&line, 120)), Seen::Unknown, shown); return Ok(Val::Null); }
        }
        self.tell(FromWorker::Doing { id: self.id(), what: format!("run {}", one_line(&line, 80)), shown: shown.clone() });
        let most = if opts.key("seconds").is_nothing() && opts.key("timeout").is_nothing() { Duration::from_secs(120) } else { self.patience(&opts).max(Duration::from_secs(1)) };
        let input = text_of(&opts.key("input"));
        let stop = self.stop();
        let r = wf_files::run(&wf_files::Command { line: &line, folder: Some(&folder), quiet: most, most, input: input.as_deref().map(str::as_bytes) }, &stop, &mut |_| {});
        let changed = if told.is_read { Vec::new() } else { self.keep(|k| Ok(k.seen()))? };
        self.check()?;
        let r = r.map_err(Fault::new)?;
        let out = without_keys(&r.out);
        self.has_read_theirs(&out);
        let seen = if r.late { Seen::Unknown } else { Seen::Yes };
        self.note(format!("ran {}{}{}", one_line(&line, 100), if r.late { ": it was ended because the time was over".into() } else if r.code != 0 { format!(": exit code {}", r.code) } else { String::new() }, told_changes(&changed)), seen, shown);
        // Its text without the empty lines at the end: what a script goes on with.
        Ok(Val::map(vec![("out", out.trim_end().into()), ("code", (r.code as i64).into()), ("ok", (r.code == 0 && !r.late).into()), ("late", r.late.into())]))
    }
    /// Whether a command may run. What is in the files it is going to change is had before it is judged, for only then is it known whether all of it can be put
    /// back; not where it is asked about all the same. By the end somebody looks at what it does. False when nothing is done now, only told.
    fn let_run(&self, line: &str, folder: &Path, told: &wf_safe::Foretold, scripts: &[(String, String)], watched: Vec<PathBuf>) -> Is<bool> {
        let mode = self.now.borrow().mode;
        // Which files it is about, as they are there now: "*.zip" may be one more in a moment.
        let reach = || -> (Vec<PathBuf>, Vec<PathBuf>) {
            let aims = if told.is_read || !told.is_sure || mode == Mode::Tell { Vec::new() } else { aims_of(told, folder) };
            // What is named goes first, so that there is time for it whatever else lies there.
            let mut seen = HashSet::new();
            (aims.iter().cloned().map(before_the_star).chain(watched.iter().cloned()).filter(|p| seen.insert(p.clone())).collect(), aims)
        };
        let (looked_at, aims) = reach();
        if !aims.is_empty() { self.may_change()?; self.settle(); }
        let mut lost = if aims.is_empty() { Vec::new() } else { self.not_kept(&looked_at, &aims)? };
        let is_kept = told.is_sure && lost.is_empty();
        let command = |is_kept: bool, lost: &[String]| { self.now.borrow_mut().lost = few(lost); let g = self.gate(&Act::Command { line: line.to_string(), folder: folder.display().to_string(), is_kept, scripts: scripts.to_vec() }); self.now.borrow_mut().lost.clear(); g };
        let mut gate = command(is_kept, &lost)?;
        // What can be put back needs no question, but for a whole folder of theirs, or very many files.
        if let Gate::Go = gate {
            let gone = told.takes_away.iter().map(|c| taken_by(c, folder, told.deep.contains(c))).fold((Vec::new(), false), |mut a, b| { a.0.extend(b.0); (a.0, a.1 | b.1) });
            if let (Some(count), Some((one, more))) = (self.much(&gone.0).or(gone.1.then_some(gone.0.len())), gone.0.split_first()) {
                gate = self.gate(&Act::File { does: FileAct::EraseMuch, what: one.display().to_string(), to: None, more: more.iter().map(|p| (p.display().to_string(), None)).collect(), count, is_kept, is_foreign: false })?;
            }
        }
        if let Gate::Only = gate { return Ok(false); }
        let mut was_asked = matches!(gate, Gate::Asked);
        // Whom it asks on the net is told whatever stands in the address, as when an address is opened.
        for a in &told.goes_to {
            let url = if a.contains("://") { a.clone() } else { format!("https://{a}") };
            if !matches!(gate, Gate::Asked) && self.takes_along(&url) { was_asked |= matches!(self.gate(&Act::Request { method: "GET".into(), address: url.clone(), body: String::new(), carries: true })?, Gate::Asked); }
            self.went_to(&url);
        }
        // The yes, and the judgement, were for what stood in the files then.
        let names: Vec<String> = scripts.iter().map(|s| s.0.clone()).collect();
        if scripts_of(&names, folder) != scripts { return Err(Fault::new("a file that it runs was changed in the same moment: look at what stands in it, and try again")); }
        self.settle();
        if told.is_read || !aims.is_empty() && !was_asked { return Ok(true); }
        // While a question stood they may have worked on: what is there now is what counts, and what they did is not taken back with it.
        let anew = |lost: &mut Vec<String>| -> Is<()> { self.keep(|k| { k.look_away(); Ok(()) })?; let (looked_at, aims) = reach(); *lost = self.not_kept(&looked_at, &aims)?; Ok(()) };
        let told_of = std::mem::take(&mut lost);
        anew(&mut lost)?;
        // It was said that all of it can be put back, and that is not so any more.
        if is_kept && !lost.is_empty() { if let Gate::Asked = command(false, &lost)? { anew(&mut lost)?; } }
        // Or something came to it that they were not told of. The yes to the command is there already, so it is asked about by itself.
        else if let Some((one, more)) = lost.iter().filter(|l| !told_of.contains(l)).cloned().collect::<Vec<_>>().split_first() {
            self.gate(&Act::File { does: if told.takes_away.is_empty() { FileAct::Change } else { FileAct::Wipe }, what: one.clone(), to: None, more: more.iter().map(|p| (p.clone(), None)).collect(), count: 1 + more.len(), is_kept: false, is_foreign: false })?;
            anew(&mut lost)?;
        }
        Ok(true)
    }
    /// Looks from now on at what is done there, and gives the names of what is to be changed and could not be put back.
    fn not_kept(&self, watched: &[PathBuf], aims: &[PathBuf]) -> Is<Vec<String>> {
        // Where it is known what is changed, only that is waited for, and not everything else that lies there.
        self.keep(|k| { if aims.is_empty() { k.before(watched) } else { k.before_soon(watched) } Ok(()) })?;
        let (from, mut pause) = (Instant::now(), Duration::from_millis(1));
        loop {
            let not = self.keep(|k| Ok(k.not_kept(aims)))?;
            // A computer that is busy gets a moment more before somebody is asked because of it.
            if not.iter().any(|n| n.why == wf_files::Bare::NotYet) && from.elapsed() < Duration::from_millis(1600) { if !self.stop().rest(pause) { return Err(Fault::stop("the person stopped it")); } pause = (pause * 2).min(Duration::from_millis(30)); continue; }
            let mut names: Vec<String> = Vec::new();
            for n in not { let n = n.which.display().to_string(); if !names.contains(&n) { names.push(n); } }
            return Ok(names);
        }
    }
    fn com(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let v = args.get(0);
        // The very program behind a window, or by its name.
        let (t, name): (wf_office::Thing, Rc<str>) = match &v {
            Val::Str(s) if s.contains('.') && !s.contains(' ') => { self.may_change()?; if self.only_tells(&format!("start {s}"), &Shown::new("open", program_name(s))) { return Err(Fault::stop("nothing is started now, only told")); } let (t, new) = wf_office::under(&self.stop(), || wf_office::Thing::open(s)).map_err(Fault::new)?; if new { self.note(format!("started {s}, unseen: it goes when this is over, unless its Visible is set"), Seen::Yes, Shown::new("open", program_name(s))); } (t, s.clone()) }
            v => { let w = self.window(v)?; let t = wf_office::under(&self.stop(), || wf_office::Thing::of_window(w.id)).ok_or_else(|| Fault::new(format!("\"{}\" is no program that can be told directly", one_line(&w.title, 60))))?; let n = t.name(); (t, n.into()) }
        };
        Ok(any_to_val(wf_office::Any::Thing(t), &name, &"".into(), &self.me))
    }
    /// Everything that is told to another program goes through here: judged by what the member does, with a copy before the first change.
    pub(crate) fn told_directly<T>(&self, p: &ProgramThing, member: &str, is_set: bool, args: &[Val], given: &[wf_office::Any], f: impl FnOnce() -> Result<T, String>) -> Is<T> {
        self.check()?;
        let (t, program) = (&p.t, &p.program);
        let is_read = !is_set && t.is_read(member);
        let mut new_files = Vec::new();
        if !is_read {
            let whole = if p.way.is_empty() { member.to_string() } else { format!("{}.{member}", p.way) };
            // Files it is told to write, move or take away, also when they are given by name: kept when nothing is there yet, or when a copy of what is there could be taken.
            let given_all: Vec<Val> = args.iter().flat_map(|a| match a { Val::Map(m) => m.borrow().iter().map(|(_, v)| v.clone()).collect(), a => vec![a.clone()] }).collect();
            let to: Vec<PathBuf> = if is_set { Vec::new() } else { given_all.iter().filter_map(Val::as_str).filter(|a| a.len() > 3 && a.len() < 2000 && (matches!(a.get(1..3), Some(":\\" | ":/")) || a.starts_with("\\\\")) && !a.contains('\n')).map(PathBuf::from).collect() };
            if !is_set && to.is_empty() && let Some(name) = bare_name(member, args) {
                let whole = wf_files::known("documents").unwrap_or_default().join(&name);
                return Err(Fault::new(format!("only {program} knows in which folder \"{}\" would end up, and it may write over a file there. Give {member} the whole path, such as \"{}\"", one_line(&name, 200), whole.display())));
            }
            // Without an ending the program gives it one: what is called so already is written over just the same. (Another computer may be asleep: it is not asked twelve times.)
            let is_saved = ["save", "_save", "export"].iter().any(|s| member.to_lowercase().starts_with(s));
            let ended: Vec<PathBuf> = if is_saved { to.iter().filter(|t| !wf_files::is_far(t) && !t.is_dir()).flat_map(|t| ENDINGS.iter().map(move |e| PathBuf::from(format!("{}.{e}", t.display())))).collect() } else { Vec::new() };
            let (there, not_yet): (Vec<_>, Vec<_>) = ended.into_iter().partition(|t| t.exists());
            let to: Vec<PathBuf> = to.into_iter().chain(there).collect();
            let foreign = if !is_set && wf_safe::opens_to_edit(&whole) { self.off_the_net(member, args, &given_all) } else { None };
            // One of theirs that is told to go: what stands in it and is in no file is asked about, once for all of it, and for what is as its file is nobody has to be asked. Where
            // that cannot be told they are asked as well.
            let is_quit = !is_set && matches!(&*member.trim().to_lowercase(), "quit" | "exit");
            let at_stake = if is_quit { wf_office::under(&self.stop(), || wf_office::at_stake(t)) } else { Vec::new() };
            let kept = Cell::new(false);
            let make = |anew: bool| {
                // Only looked at whether there can be a copy: taking one may cost them their Ctrl+Z, and they may say no.
                if anew { let (can, lost) = self.can_keep_of(p, member, is_set, given, &to); kept.set(can); self.now.borrow_mut().lost = if is_quit { few(&at_stake.iter().cloned().map(name_of_document).collect::<Vec<_>>()) } else { lost }; }
                // Whom it goes to and what it is about, as far as the thing itself can tell. Only looked for when it is about to be asked.
                let about = if anew { ["To", "CC", "BCC", "Subject", "Name"].iter().filter_map(|k| match wf_office::under(&self.stop(), || t.get(k)) { Ok(wf_office::Any::Text(v)) if !v.trim().is_empty() => Some((k.to_string(), one_line(&v, 300))), _ => None }).collect() } else { Vec::new() };
                Act::Program { program: program.to_string(), member: whole.clone(), args: given_all.iter().map(|a| cut(&a.shown(), 100_000)).collect(), is_read, is_set, is_kept: kept.get() || is_quit && at_stake.is_empty(), is_foreign: foreign.is_some(), loses: !at_stake.is_empty(), about }
            };
            let gate = self.gate_at(&make, None);
            self.now.borrow_mut().lost.clear();
            let gate = gate?;
            if let Gate::Only = gate { return Err(Fault::stop(format!("nothing is changed now: this would have been {member}"))); }
            if let Some(f) = &foreign { self.now.borrow_mut().let_in.insert(f.clone()); }
            // They were asked because there can be no copy, and have said yes: that is not asked a second time.
            let is_known = is_quit || matches!(gate, Gate::Asked) && !kept.get() && { let mut a = make(false); if let Act::Program { is_kept, is_foreign, .. } = &mut a { (*is_kept, *is_foreign) = (true, false); } matches!(Judge::new(Mode::Risky, Who::OtherApp, "").judge(&a), Verdict::Go) };
            let (doc, files) = self.keep_of(p, member, is_set, given, &to);
            // It was said that there can be one, and there could not.
            if kept.get() { self.is_without_a_copy(files.into_iter().map(|f| f.display().to_string()).collect(), false)?; }
            self.without_a_copy(doc, is_known)?;
            new_files = to.into_iter().filter(|t| !t.exists()).chain(not_yet).collect();
        }
        if is_set && wf_office::Switches::has(member) { let mut s = std::mem::take(&mut self.now.borrow_mut().switches); wf_office::under(&self.stop(), || s.note(t, member)); self.now.borrow_mut().switches = s; }
        let r = if is_read { wf_office::under(&self.stop(), f) } else { self.in_documents(|c| c.step(t, member, is_set, given, f))? };
        if r.is_ok() { for new in new_files.into_iter().filter(|n| n.exists()) { self.keep(|k| { k.note(Changed::New(new)); Ok(()) })?; } }
        self.check()?;
        r.map_err(|e| Fault::new(match wf_office::asks() { Some(q) => format!("{e}. {program} asks on the screen: {}", one_line(&q, 300)), None => e }))
    }
    /// The first of these that is a document Windows has marked as come off the net, unless they have let it in already for this request: a program that is told
    /// to open it does so past Protected View, where the person would have had to press "Enable editing". The document itself counts as such also when it cannot be
    /// found from here: an address, or a name that lies in a folder only the program knows.
    fn off_the_net(&self, member: &str, args: &[Val], given: &[Val]) -> Option<String> {
        let is_text = |a: &str| !a.trim().is_empty() && a.len() < 2000 && !a.contains('\n');
        let place = |a: &str| self.path(&if a.get(..17).is_some_and(|f| f.eq_ignore_ascii_case("file://localhost/")) { format!("file:///{}", &a[17..]) } else { a.to_string() });
        let is_relative = |a: &str| !a.contains(':') && !a.trim().starts_with(['\\', '/', '~', '%']);
        // It stands first, or goes by its name. A password or the like is no document.
        let named = args.iter().find_map(|a| if let Val::Map(m) = a { m.borrow().iter().find(|(k, _)| matches!(k.to_lowercase().as_str(), "filename" | "filepath" | "path" | "name" | "template")).map(|(_, v)| v.clone()) } else { None });
        let file = named.or_else(|| args.first().filter(|a| !matches!(a, Val::Map(_))).cloned());
        // To make a new one from: the bare name of a pattern is one of their own, an address is not.
        let is_new = !member.to_lowercase().trim_start_matches('_').starts_with("open");
        let foreign = given.iter().filter_map(Val::as_str).filter(|a| is_text(a)).filter_map(|a| place(a).ok()).filter(|p| wf_files::is_foreign(p)).map(|p| p.to_string_lossy().to_lowercase());
        let unseen = file.as_ref().and_then(Val::as_str).filter(|a| is_text(a) && if is_new { a.contains("://") } else { place(a).map_or(true, |p| is_relative(a) && !p.exists()) }).map(str::to_lowercase);
        let all: Vec<String> = foreign.chain(unseen).collect();
        all.into_iter().find(|p| !self.now.borrow().let_in.contains(p))
    }
    /// Not held on to in [`Now`] while the other program is at it.
    fn in_documents<T>(&self, f: impl FnOnce(&mut wf_office::Changes) -> T) -> Is<T> {
        let old = self.now.borrow_mut().docs.take();
        let mut c = match old { Some(c) => c, None => wf_office::Changes::new(&self.keep(|k| k.place())?) };
        let r = wf_office::under(&self.stop(), || f(&mut c));
        self.now.borrow_mut().docs = Some(c);
        Ok(r)
    }
    /// Before the person is asked: whether there can be a copy of all that it can change, and the names of the documents of which there can be none.
    fn can_keep_of(&self, p: &ProgramThing, member: &str, is_set: bool, given: &[wf_office::Any], to: &[PathBuf]) -> (bool, Vec<String>) {
        let doc = self.in_documents(|c| c.can_keep(&p.t, member, is_set, given)).unwrap_or(wf_office::Kept::Nowhere);
        // "C:\Letters\*.docx" is many files, and which is not known here. A folder is not copied.
        let are = to.iter().all(|t| !t.to_string_lossy().contains(['*', '?']) && (!t.exists() || t.is_file() && std::fs::File::open(t).is_ok()));
        let can = if to.is_empty() { doc.is_all() } else { are && !matches!(doc, wf_office::Kept::Not(_)) };
        (can, if let wf_office::Kept::Not(docs) = doc { docs.into_iter().map(name_of_document).filter(|n| !n.is_empty()).take(5).collect() } else { Vec::new() })
    }
    /// Before a change in a program: a copy of each document that it can change, and of the files that are about to be written over. Gives of which files
    /// there is none.
    fn keep_of(&self, p: &ProgramThing, member: &str, is_set: bool, given: &[wf_office::Any], to: &[PathBuf]) -> (wf_office::Kept, Vec<PathBuf>) {
        let first = self.now.borrow_mut().copied.insert(p.program.to_string());
        if first { self.note(format!("worked in {}", p.program), Seen::Yes, Shown::new("program", program_name(&p.program))); }
        let doc = self.in_documents(|c| c.keep(&p.t, member, is_set, given)).unwrap_or(wf_office::Kept::Nowhere);
        let is_one = |(i, t): (usize, &PathBuf)| !t.to_string_lossy().contains(['*', '?']) && (!t.exists() || self.keep(|k| { let c = k.place()?.join(format!("{}-{i} {}", wf_base::time::now() as u64, file_name(t).replace('#', "_"))); std::fs::copy(t, &c).map_err(|e| e.to_string())?; k.copied(t, &c) }).is_ok());
        // Every one of them, also when one could not be: what can be kept is kept.
        let not = to.iter().enumerate().filter(|t| !is_one(*t)).map(|(_, t)| t.clone()).collect();
        (doc, not)
    }
    /// It can change documents of which there is no copy: they are asked once for each, and for several together, for nothing brings them back. `is_known`: they were already.
    fn without_a_copy(&self, doc: wf_office::Kept, is_known: bool) -> Is<()> { if let wf_office::Kept::Not(docs) = doc { self.is_without_a_copy(docs.into_iter().map(name_of_document).collect(), is_known) } else { Ok(()) } }
    fn is_without_a_copy(&self, all: Vec<String>, is_known: bool) -> Is<()> {
        let mut new: Vec<String> = { let mut now = self.now.borrow_mut(); all.into_iter().filter(|w| now.bare.insert(w.clone())).collect() };
        if new.is_empty() || is_known { return Ok(()); }
        let (count, what) = (new.len(), new.remove(0));
        if let Gate::Only = self.gate(&Act::File { does: FileAct::Change, what, to: None, more: new.into_iter().map(|w| (w, None)).collect(), count, is_kept: false, is_foreign: false })? { return Err(Fault::stop("nothing is changed now, only told")); }
        Ok(())
    }
    fn reg(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let path = args.text(0, "the key")?;
        if args.len() >= 3 {
            let name = args.text(1, "the name")?;
            let v = args.get(2);
            let to = if matches!(v, Val::Null) { None } else { Some(v.to_json().unwrap_or_default()) };
            if let Gate::Only = self.gate(&Act::Registry { path: format!("{path}\\{name}"), to: to.as_ref().map(|t| t.to_string()) })? { return Ok(Val::Null); }
            self.keep(|k| k.set_registry(&path, &name, to.as_ref()))?;
            self.note(format!("set {name} in the registry"), Seen::Yes, Shown::new("setting", ""));
            return Ok(Val::Bool(true));
        }
        let name = if args.has(1) { Some(args.text(1, "the name")?) } else { None };
        let all = wf_files::registry(&path, name.as_deref()).map_err(Fault::new)?;
        self.has_listed(&all.iter().map(|(_, v)| v.to_string()).collect::<Vec<_>>().join("\n"));
        if name.is_some() { return Ok(all.first().map_or(Val::Null, |(_, v)| Val::from_json(v))); }
        Ok(Val::from_json(&Json::Map(all)))
    }
    fn fetch(&self, args: &Args) -> Is<Val> {
        self.check()?;
        let url = args.text(0, "the address")?;
        if !url.starts_with("http://") && !url.starts_with("https://") { return Err(Fault::new("the address has to begin with https://")); }
        let opts = options(args, 1);
        let method = text_of(&opts.key("method")).map_or("GET".to_string(), |m| m.to_uppercase());
        let mut headers: Vec<(String, String)> = Vec::new();
        if let Val::Map(m) = opts.key("headers") { headers = m.borrow().iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(); }
        let body = match opts.key("body") { Val::Undefined | Val::Null => String::new(), Val::Str(s) => s.to_string(), v => { if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) { headers.push(("Content-Type".into(), "application/json".into())); } v.to_json().map(|j| j.to_string()).unwrap_or_default() } };
        self.answer_of(&url, &method, headers, body).map(|a| a.map_or(Val::Null, |a| Val::Object(Rc::new(a))))
    }
    /// Asked for on the net, judged, and followed to where it is sent on to. None when nothing is done now but told.
    fn answer_of(&self, url: &str, method: &str, mut headers: Vec<(String, String)>, body: String) -> Is<Option<AnswerThing>> {
        self.check()?;
        let looks = method == "GET" || method == "HEAD";
        // What every program says of itself with a question is nothing; anything else goes along like a part of the address.
        let along: Vec<&str> = headers.iter().filter(|(k, v)| { let k = k.to_lowercase(); !(matches!(&*k, "accept" | "accept-language" | "accept-encoding" | "content-type" | "cache-control" | "range") && v.len() <= 60 || k == "user-agent" && v.len() <= 200 && v.starts_with("Mozilla/5.0 (")) }).map(|(_, v)| v.as_str()).collect();
        let asks = if along.is_empty() { url.to_string() } else { format!("{url}{}{}", if url.contains('?') { "&" } else { "/?" }, along.join("&")) };
        let carries = if looks { self.takes_along(&asks) || headers.iter().any(|(k, _)| matches!(&*k.to_lowercase(), "authorization" | "cookie" | "x-api-key")) && !self.now.borrow().read.is_empty() } else { !self.now.borrow().read.is_empty() };
        // Reading a public page is free, also while the person still speaks: what it asks goes nowhere it could do harm.
        // One that takes something away or says yes to something as soon as it is asked for does so for whoever asks.
        if (!looks || carries || wf_safe::does_when_asked_for(url)) && let Gate::Only = self.gate(&Act::Request { method: method.to_string(), address: url.to_string(), body: cut(&body, 2000), carries })? { self.note(format!("would have sent to {}", one_line(url, 100)), Seen::Unknown, Shown::new("send", host(url))); return Ok(None); }
        self.shows(if looks { "get" } else { "send" }, host(url));
        // Who asks is said openly, or many a place answers nobody; and that text is wanted rather than a page's trimmings.
        let has = |k: &str| headers.iter().any(|h| h.0.eq_ignore_ascii_case(k));
        let (no_name, no_wish) = (!has("user-agent"), looks && !has("accept"));
        if no_name { headers.push(("User-Agent".into(), wf_base::net::NAME.into())); }
        if no_wish { headers.push(("Accept".into(), "application/json, text/markdown;q=0.9, text/plain;q=0.9, text/html;q=0.8, */*;q=0.5".into())); }
        let (mut now, mut how, mut what) = (url.to_string(), method.to_string(), body.into_bytes());
        let mut got = Vec::new();
        let mut hops = 0;
        if looks { self.went_to(&asks); }
        let a = loop {
            let r = wf_base::net::Request { method: &how, url: &now, headers: headers.clone(), body: &what, patience: 20_000 };
            got.clear();
            let a = wf_base::net::send_once(&r, &self.stop(), &mut |_, b, _| { got.extend_from_slice(b); got.len() <= 20 << 20 });
            self.check()?;
            let a = a.map_err(|e| Fault::new(format!("{}: {}", one_line(&now, 100), e.why)))?;
            // It is sent on to somewhere else: judged like an address of its own, and what was meant for the first place does not go along.
            let Some(next) = wf_base::net::onwards(&a, &now).map_err(|e| Fault::new(format!("{}: {}", one_line(&now, 100), e.why)))? else { break a };
            hops += 1;
            if hops > 5 { return Err(Fault::new(format!("{} sends on and on", one_line(url, 100)))); }
            if a.status != 307 && a.status != 308 && how != "HEAD" { how = "GET".into(); what.clear(); }
            let (was, is) = (host(&now).to_string(), host(&next).to_string());
            if is != was { headers.retain(|(k, _)| k.eq_ignore_ascii_case("accept") || k.eq_ignore_ascii_case("user-agent") || k.eq_ignore_ascii_case("accept-language")); }
            let looks = how == "GET" || how == "HEAD";
            if !looks && is != was { return Err(Fault::new(format!("{} sends on to {}, which is not followed: fetch that address itself if it is meant", one_line(&now, 100), one_line(&next, 100)))); }
            if let Gate::Only = self.gate(&Act::Request { method: how.clone(), address: next.clone(), body: cut(&String::from_utf8_lossy(&what), 2000), carries: false })? { return Ok(None); }
            now = next;
        };
        self.note(if looks { format!("fetched {}: answer {}", one_line(url, 100), a.status) } else { format!("sent {method} to {}: answer {}", one_line(url, 100), a.status) }, Seen::Yes, Shown::new(if looks { "get" } else { "send" }, host(url)));
        let body = wf_base::files::text_of(&got);
        self.has_fetched(&a.url, &body);
        Ok(Some(AnswerThing { status: a.status, url: a.url, headers: a.headers, body: body.into(), bytes: got, home: self.me.clone() }))
    }
    /// What was fetched as a file, marked as what it is: something off the net.
    pub(crate) fn save_answer(&self, a: &AnswerThing, args: &Args) -> Is<Val> {
        self.check()?;
        if !(200..300).contains(&a.status) { return Err(Fault::new(format!("it was not saved, for the answer was {}", a.status))); }
        let said = args.text(0, "where to")?;
        let p = self.path(&said)?;
        let p = if p.is_dir() || said.ends_with(['/', '\\']) { let n: String = plain_address(&a.url).rsplit('/').next().unwrap_or("").chars().map(|c| if c < ' ' || "<>:\"|?*".contains(c) { '_' } else { c }).collect(); p.join(if n.trim_matches(['.', ' ']).is_empty() { "download" } else { n.trim_end_matches(['.', ' ']) }) } else { p };
        let over = is_flag(&args.choices(), "over") || is_flag(&args.choices(), "overwrite");
        let mark = format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n", a.url);
        self.on_files(if p.exists() { FileAct::Change } else { FileAct::New }, &[(p.clone(), None)], format!("saved {} KB to {}", a.bytes.len().div_ceil(1024), short(&p)), "save", |k| k.made(&p, over, |tmp, _| {
            std::fs::write(tmp, &a.bytes).map_err(|e| e.to_string())?;
            let mut stream = tmp.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            let _ = std::fs::write(stream, &mark);
            Ok(())
        }))?;
        Ok(p.display().to_string().into())
    }
    fn clipboard(&self, args: &Args) -> Is<Val> {
        if args.has(0) {
            let t = args.get(0);
            let t = if let Val::Str(s) = &t { s.to_string() } else { t.shown() };
            self.may_change()?;
            if self.now.borrow().mode == Mode::Tell { return Ok(Val::Bool(true)); }
            self.screen.put_on_clipboard(&t).map_err(trouble)?;
            self.note("put text on the clipboard".into(), Seen::Yes, Shown::new("copy", &if wf_safe::holds_secret(&t) { "…".into() } else { one_line(&t, 40) }));
            return Ok(Val::Bool(true));
        }
        self.check()?;
        let t = self.screen.clipboard();
        if let Some(t) = &t { self.has_read_theirs(t); }
        Ok(t.into())
    }

    // ---- pages of our own

    fn web_open(&self, args: &Args) -> Is<Val> {
        let url = args.text(0, "the address")?;
        let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        if !self.may_go_to(&url)? { return Ok(Val::Null); }
        self.went_to(&url);
        self.shows("open", host(&url));
        let web = self.web.get_or_init(|| { let w = wf_web::Web::new(&self.web_folder); w.set_private(self.private.borrow().clone()); w });
        let p = web.open(&url, &self.stop()).map_err(Fault::new)?;
        Ok(Val::Object(Rc::new(PageThing { p, home: self.page_home() })))
    }
    /// Whether an address that the assistant has made up takes something along that is not to leave unasked: see [`crate::out`].
    fn takes_along(&self, url: &str) -> bool {
        let now = self.now.borrow();
        let is_private = now.has_private || !now.given.talk.is_empty() && *self.private_in.borrow() == now.given.talk;
        self.out.borrow().takes_along(&now.given.talk, url, &now.given.said, &now.read, is_private)
    }
    /// It was gone to: what went along is counted.
    fn went_to(&self, url: &str) { let now = self.now.borrow(); self.out.borrow_mut().went_to(&now.given.talk, url, &now.given.said, &now.read); }
    /// A page of our own is opened only where that takes nothing along unasked. False when nothing is to be done but told.
    pub(crate) fn may_go_to(&self, url: &str) -> Is<bool> {
        self.check()?;
        let low = url.trim().to_lowercase();
        if let Some(p) = low.strip_prefix("file:") {
            let p = self.path(&plain_address(&format!("x://{}", p.trim_start_matches('/'))).replace('/', "\\"))?;
            self.may_read(&p)?;
            self.has_read_theirs("a file of theirs");
        } else if !low.starts_with("http://") && !low.starts_with("https://") && low != "about:blank" { return Err(Fault::new("a page has an address that begins with https://, or file:/// for a file")); }
        let only = self.now.borrow().mode == Mode::Tell;
        if self.takes_along(url) || only || wf_safe::does_when_asked_for(url) { return Ok(!matches!(self.gate(&Act::Request { method: "GET".into(), address: url.to_string(), body: String::new(), carries: self.takes_along(url) })?, Gate::Only) && !only); }
        Ok(true)
    }
    pub(crate) fn on_page(&self, p: &wf_web::Page, verb: &str, args: Args) -> Is<Val> {
        self.check()?;
        let stop = self.stop();
        let e = |s: String| Fault::new(s);
        let kind_word = |how: &Val| text_of(&how.key("kind")).and_then(|k| names::kind(&k)).map(|k| k.name());
        // By number, name, or what find() gave.
        let item = |v: &Val, how: &Val| -> Is<wf_web::Item> {
            match v {
                Val::Object(o) => o.as_any().downcast_ref::<ItemThing>().map(|i| i.i.clone()).ok_or_else(|| Fault::new(format!("{} is not on this page", o.name()))),
                Val::Num(n) => p.number(*n as u32, &stop).map_err(e),
                Val::Str(s) if s.starts_with('[') && s.ends_with(']') && s[1..s.len() - 1].parse::<u32>().is_ok() => p.number(s[1..s.len() - 1].parse().unwrap_or(0), &stop).map_err(e),
                Val::Str(s) => {
                    let (k, s) = match names::split_kind(s) { Some((k, r)) => (Some(k.name()), r), None => (kind_word(how), &**s) };
                    let inside = text_of(&how.key("in"));
                    let given = !how.key("seconds").is_nothing() || !how.key("timeout").is_nothing();
                    p.find(s, &wf_web::Look { kind: k, inside: inside.as_deref(), nth: how.key("nth").is_true().then(|| how.key("nth").num() as u32), patience: given.then(|| self.patience(how)) }, &stop).map_err(e)
                }
                v => Err(Fault::error("TypeError", format!("what to use should be a name or a number, and is {}", kind_of(v)))),
            }
        };
        let at = || {
            let t = p.look(&stop).unwrap_or_default();
            let filled = t.items.iter().filter(|i| i.kind == "Field" && !i.is_secret).filter_map(|i| i.value.clone().filter(|v| !v.trim().is_empty()).map(|v| (i.name.clone(), v))).take(30).collect();
            let chosen = t.items.iter().filter(|i| i.ticked == Some(true) && matches!(i.kind.as_str(), "Row" | "Item")).map(|i| i.name.clone()).collect();
            let buttons = (t.asks == Some(wf_web::Asks::Box)).then(|| t.items.iter().filter(|i| i.kind == "Button").map(|i| Thing { name: i.name.clone(), kind: i.kind.clone(), ..Thing::default() }).collect());
            wf_safe::Place { app: "windfall browser".into(), title: t.title, address: Some(t.address), filled, chosen, buttons, ..Default::default() }
        };
        let judged = |i: &wf_web::Item, enter: Option<&str>, set: Option<&str>| -> Is<bool> {
            let thing = Thing { name: i.name.clone(), kind: i.kind.clone(), value: i.value.clone(), hint: i.wants.clone().or_else(|| i.hint.clone()), around: i.around.clone(), is_secret: i.is_secret, opens: i.open.is_some() && i.address.is_none(), ..Thing::default() };
            let act = match (enter, set) { (Some(t), _) => Act::Write { text: t.into(), into: Some(thing), at: at(), enter: true }, (_, Some(t)) => Act::Set { thing, to: t.into(), at: at() }, _ => Act::Press { thing, at: at(), is_light: false, is_double: false } };
            Ok(!matches!(self.gate(&act)?, Gate::Only))
        };
        let lasts = Cell::new(true);
        let did = |act: &str, on: &str, r: Result<wf_web::Done, String>| -> Is<Val> {
            let d = r.map_err(e)?;
            let seen = match d.seen { Some(true) => Seen::Yes, Some(false) => Seen::Nothing, None => Seen::Unknown };
            let shown = Shown::new(act, on);
            self.now.borrow_mut().agreed = false;
            // A page knows of no way back. Where a link only led somewhere, or a key only moved, nothing was changed.
            if seen != Seen::Nothing && lasts.get() { self.now.borrow_mut().lasting.push(shown.clone()); }
            self.note(format!("on the page: {}{}{}", d.what, if d.change.trim().is_empty() { "" } else { ": " }, cut(d.change.trim(), 1500)), seen, shown);
            Ok(Val::Bool(seen != Seen::Nothing))
        };
        let opts = args.choices();
        if !matches!(verb, "look" | "text" | "read" | "find" | "findAll" | "has" | "waitFor" | "picture" | "downloads" | "close") { self.may_change()?; if matches!(verb, "back" | "scroll" | "show") && self.only_tells(&format!("{verb} on the page"), &Shown::new("scroll", "")) { return Ok(Val::Bool(true)); } }
        Ok(match verb {
            "look" => { self.shows("read", host(&p.address())); let t = p.look(&stop).map_err(e)?.told(if is_flag(&opts, "all") { 60_000 } else { 14_000 }); self.has_read(&t); t.into() }
            "text" | "read" => { if args.has(0) && !matches!(args.get(0), Val::Map(_)) { let i = item(&args.get(0), &opts)?; let t = i.value.unwrap_or(i.name); self.has_read(&t); return Ok(t.into()); } let t = p.text(400_000, &stop).map_err(e)?; self.has_read(&t); t.into() }
            "find" => match item(&args.get(0), &opts) { Ok(i) => Val::Object(Rc::new(ItemThing { i, p: p.clone(), home: self.page_home() })), Err(_) => Val::Null },
            "findAll" => { let want = args.text(0, "the name").unwrap_or_default(); let (k, want) = match names::split_kind(&want) { Some((k, r)) => (Some(k.name()), wf_base::text::plain_name(r)), None => (kind_word(&opts), wf_base::text::plain_name(&want)) }; Val::list(p.look(&stop).map_err(e)?.items.into_iter().filter(|i| k.is_none_or(|k| k == i.kind) && wf_base::text::plain_name(&i.name).starts_with(&want)).map(|i| Val::Object(Rc::new(ItemThing { i, p: p.clone(), home: self.page_home() }) as Rc<dyn wf_lang::Object>)).collect()) }
            "has" => item(&args.get(0), &opts).is_ok().into(),
            "click" | "check" | "uncheck" => { let i = item(&args.get(0), &opts)?; if !judged(&i, None, None)? { return Ok(Val::Bool(true)); } self.shows("press", &i.name); if verb == "click" { lasts.set(i.address.is_none()); return did("press", &i.name, p.click(&i, &wf_web::Click { right: is_flag(&opts, "right"), times: if is_flag(&opts, "double") { 2 } else { 0 }, ..Default::default() }, &stop)); } return did("set", &i.name, p.set(&i, if verb == "check" { "true" } else { "false" }, false, &stop)); }
            "set" | "type" => {
                let enter = is_flag(&opts, "enter");
                let all: Vec<(Val, Val)> = match args.get(0) { Val::Map(m) => m.borrow().iter().map(|(k, v)| (Val::Str(k.clone()), v.clone())).collect(), v => vec![(v, args.get(1))] };
                for (what, v) in all { let i = item(&what, &opts)?; let v = as_written(&v); if !judged(&i, enter.then_some(v.as_str()), Some(&v))? { continue; } self.shows("set", &i.name); did("set", &i.name, p.set(&i, &v, enter, &stop))?; }
                Val::Bool(true)
            }
            "key" => { let k = args.text(0, "the key")?; if let Gate::Only = self.gate(&Act::Keys { keys: k.to_string(), times: 1, focus: p.focus(&stop).ok().flatten().map(|i| Thing { name: i.name, kind: i.kind, value: i.value, hint: i.hint, around: i.around, is_secret: i.is_secret, ..Thing::default() }), at: at() })? { return Ok(Val::Bool(true)); } lasts.set(!only_moves(&k)); return did("press", &k, p.key(&k, &stop)); }
            "scroll" => { let down = args.get(0).as_str() != Some("up"); let to = match args.get(0) { v @ (Val::Object(_) | Val::Num(_)) => Some(item(&v, &opts)?), Val::Str(s) if !["up", "down"].contains(&&*s) => Some(item(&args.get(0), &opts)?), _ => None }; lasts.set(false); return did("scroll", "", p.scroll(to.as_ref(), if down { 0.9 } else { -0.9 }, &stop)); }
            "open" | "go" => { let u = args.text(0, "the address")?; let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") }; if !self.may_go_to(&u)? { return Ok(Val::Bool(false)); } self.went_to(&u); p.go(&u, &stop).map_err(e)?; Val::Bool(true) }
            "back" => { p.back(&stop).map_err(e)?; Val::Bool(true) }
            "waitFor" => {
                let most = if opts.key("seconds").is_nothing() && opts.key("timeout").is_nothing() { Duration::from_secs(20) } else { self.patience(&opts) };
                let gone = is_flag(&opts, "gone");
                let all: Vec<Val> = if let Val::List(l) = args.get(0) { l.borrow().clone() } else { vec![args.get(0)] };
                let from = Instant::now();
                loop {
                    for w in &all { let w = w.to_string(); let share = if all.len() == 1 { most.saturating_sub(from.elapsed()) } else { Duration::from_millis(60) }; if p.wait_for(&w, gone, share, &stop).map_err(e)? { return Ok(w.into()); } }
                    self.check()?;
                    if from.elapsed() >= most { return Err(Fault::new(format!("{} {} within {} s", all.iter().map(|v| format!("\"{v}\"")).collect::<Vec<_>>().join(" or "), if gone { "did not go away" } else { "did not come" }, seconds(most)))); }
                }
            }
            "picture" => { let b = p.picture(is_flag(&opts, "all"), &stop).map_err(e)?; self.now.borrow_mut().pictures.push(b); "the picture comes with the answer".into() }
            "upload" => { let i = item(&args.get(0), &opts)?; let files = match args.get(1) { Val::List(l) => l.borrow().iter().filter_map(path_text).collect(), v => path_text(&v).into_iter().collect::<Vec<_>>() }; let files = files.iter().map(|f| self.path(f)).collect::<Is<Vec<_>>>()?; if files.is_empty() { return Err(Fault::new("say which file: upload(field, path)")); } for f in &files { self.may_read(f)?; } if let Gate::Only = self.gate(&Act::Request { method: "POST".into(), address: at().address.unwrap_or_default(), body: files.iter().map(|f| real_file(f).display().to_string()).collect::<Vec<_>>().join("\n"), carries: true })? { return Ok(Val::Bool(true)); } return did("send", host(&p.address()), p.upload(&i, &files, &stop)); }
            "downloads" => Val::list(p.downloads().into_iter().map(|d| d.display().to_string().into()).collect()),
            "show" => { self.may_change()?; p.show(&stop).map_err(e)?.into() }
            "close" => { p.close(); Val::Bool(true) }
            _ => return Err(Fault::error("TypeError", format!("a page has no {verb}(). It has: look(), text(), find(), findAll(), has(), click(), set(), key(), scroll(), go(), back(), waitFor(), picture(), upload(), downloads(), show(), close()"))),
        })
    }

    // ---- the person

    fn ask(&self, args: &Args) -> Is<Val> {
        self.may_change()?;
        let q = args.text(0, "the question")?;
        let choices: Vec<String> = match args.get(1) { Val::List(l) => l.borrow().iter().map(|v| v.to_string()).collect(), Val::Str(s) => vec![s.to_string()], _ => Vec::new() };
        // A button shows the beginning of a long one (`faces.rs`). Pressed, it is their answer, and not their word for what they could not see.
        let is_cut = |s: &String| choices.contains(s) && one_line(s, 60) != *s;
        match self.ask_app("ask", obj! { "question": &*q, "choices": Json::List(choices.iter().map(|c| Json::Str(c.clone())).collect()) })? { Json::Str(s) => { if !is_cut(&s) { self.now.borrow_mut().judge.also_said(&s); } Ok(s.into()) } _ => Err(Fault::stop("the person did not answer the question")) }
    }
    fn show(&self, args: &Args) -> Is<Val> {
        self.may_change()?;
        let all: Vec<(Val, String)> = match args.get(0) { Val::List(l) => l.borrow().iter().map(|v| match v { Val::List(p) => { let p = p.borrow(); (p.first().cloned().unwrap_or_default(), p.get(1).map(|v| v.to_string()).unwrap_or_default()) } v => (v.clone(), String::new()) }).collect(), v => vec![(v, if args.has(1) { args.get(1).to_string() } else { String::new() })] };
        let (mut rings, mut on) = (Vec::new(), Vec::new());
        for (v, words) in &all {
            let (t, mut look) = self.target(v, &options(args, 2))?;
            look.any = true;
            let f = self.screen.find(&t, &look, &self.stop()).map_err(trouble)?;
            let r = f.control.as_ref().map_or_else(|| Rect::new(f.at.0 - 20, f.at.1 - 20, 40, 40), |c| c.rect);
            rings.push(obj! { "x": r.x, "y": r.y, "w": r.w, "h": r.h, "text": words.as_str(), "name": label(&f), "window": f.window.id as i64 });
            on.push(f.control);
        }
        self.now.borrow_mut().on_screen = true;
        // They press it, or do it in another way, with Enter in a page they have filled in: then what the rings are round is no longer there, and nobody waits for a press.
        let (mut looks_at, mut gone) = (Instant::now() + RING_LOOKS, 0);
        let a = self.ask_app_until("show", obj! { "rings": Json::List(rings) }, &mut || {
            if Instant::now() < looks_at { return None; }
            gone = if !on.is_empty() && on.iter().all(|c| c.as_ref().is_some_and(|c| self.screen.again(c).is_none())) { gone + 1 } else { 0 };
            looks_at = Instant::now() + RING_LOOKS;
            // Whether they did it or closed it nobody can tell from here.
            (gone > 1).then(|| { let n = self.asked.get() + 1; self.asked.set(n); self.tell(FromWorker::Ask { id: self.id(), n, asked: Asked { what: "show".into(), with: obj! { "rings": Json::List(Vec::new()) } } }); Json::Str("gone".into()) })
        })?;
        self.now.borrow_mut().last_act = Some(Instant::now());
        Ok(if let Json::Str(s) = a { s.into() } else { a.is_true().into() })
    }
    fn done(&self, args: &Args) -> Is<Val> {
        // An answer to half a sentence is none.
        self.may_change()?;
        self.seen_late(Duration::from_millis(400));
        self.stands(Duration::from_millis(350));
        let t = match args.get(0) { Val::Undefined | Val::Null => String::new(), Val::Str(s) => s.to_string(), v => v.shown() };
        // Nothing is said to be done that was seen not to work: then the assistant looks once more.
        // Nor when it wants to look at a picture first. What could not be watched is said to be so.
        let (is_told, unsure) = { let now = self.now.borrow(); (now.pictures.is_empty() && now.acts.iter().all(|a| a.seen != Seen::Nothing), now.acts.iter().any(|a| a.seen == Seen::Unknown) && now.mode != Mode::Tell) };
        if is_told { self.tell(FromWorker::Done { id: self.id(), text: t.clone(), unsure }); }
        let mut now = self.now.borrow_mut();
        (now.finished, now.is_told) = (Some(t), is_told);
        Ok(Val::Undefined)
    }
    /// What the app does for a script: it keeps the lists.
    fn by_app(&self, what: &str, with: Json) -> Is<Val> {
        // These may stand after done().
        if self.now.borrow().stop.is_set() { return Err(Fault::stop("the person stopped it")); }
        if self.may_go_on() { self.may_change()?; }
        // What stays when the request is over is for the person and those they talk with. Another program would reach past its own call with it: into
        // what every assistant is told, and into work that nobody has asked for.
        let is_other = self.now.borrow().given.who == "app";
        if is_other && what != "remember" { return Err(Fault::new(format!("{what} is not for other apps: the person can ask for it in Windfall"))); }
        if what == "remember" {
            let (about, t) = (with.get("about").text().to_string(), with.get("text").text().to_string());
            if wf_safe::holds_secret(&format!("{about}: {t}")) { return Err(Fault::new("that holds a password or a code, and such things are not kept")); }
            // It goes to every assistant from now on: said by them, or asked about.
            if matches!(self.judged(&Act::Remember { what: if about.is_empty() { t } else { format!("{about}: {t}") } })?, Gate::Only) { return Ok(Val::Bool(false)); }
        }
        // Something was gone and got in this talk, and it may be what was read there that wants this. The assistant remembers it for as long as the talk lasts.
        let was_read = { let now = self.now.borrow(); now.has_fetched || !now.given.talk.is_empty() && *self.fetched_in.borrow() == now.given.talk };
        // Learned from what a page said it would be done by itself another day.
        if what == "learn" && was_read { return Ok(Val::Bool(false)); }
        // Of what is for another day only what the app reads, under the names that the question shows it by: it takes one in capitals as well, and the last of several.
        let mut with = if what == "later" { Json::Map(["ask", "text", "at", "every", "list", "remove"].iter().filter_map(|k| with.entries().iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| (k.to_string(), v.clone()))).collect()) } else { with };
        // A saved name does what was done last, whatever that was: so the name has to be theirs.
        let named = ["name", "text", "ask", "title", "goal"].iter().map(|k| with.get(k).text()).find(|t| !t.trim().is_empty()).unwrap_or("").to_string();
        let is_theirs = self.now.borrow().judge.is_said(&named);
        // Nobody is there when it is done. What may have come from somewhere else than from them they see first, all of it: after something was read or marked, and when there is an
        // address, a command or a piece of what stood in front in it that they have not said.
        let is_new = || { let now = self.now.borrow(); was_read || now.has_marked || now.judge.brings_in(with.get("ask").text(), &now.read.theirs) };
        let stays = match what { "save" => !is_theirs, "forget" => was_read && !is_theirs, "later" => with.has("ask") && is_new(), _ => false };
        let has_read = stays && match self.judged(&Act::OwnStep { kind: what.into(), title: one_line(&named, 200), shown: with.entries().iter().filter(|(_, v)| !v.text().trim().is_empty()).map(|(k, v)| (k.clone(), one_line(v.text(), if k == "ask" { 1000 } else { 400 }))).collect(), doubted: true })? { Gate::Only => return Ok(Val::Bool(false)), Gate::Asked => true, Gate::Go => false };
        // Everything that is done in a job or another day is judged by itself. The assistant has written what is to be done, so only what the person said counts there as their
        // word, or the text itself when they have just seen it and said yes. Without a question they have seen nothing.
        if matches!(what, "job" | "later") && !with.get("list").is_true() { let t = if has_read { with.get("ask").text().to_string() } else { self.now.borrow().judge.words().to_string() }; with.set("theirs", t); }
        let a = self.ask_app(what, with)?;
        if let Some(e) = a.get("error").str() { return Err(Fault::new(e)); }
        Ok(Val::from_json(if a.has("value") { a.get("value") } else { &a }))
    }
    fn learn(&self, args: &Args) -> Is<Val> {
        let words = args.text(0, "the words")?;
        let Val::Func(f) = args.get(1) else { return Err(Fault::new("learn needs the words and a function: learn(\"open {x}\", x => open(x))")) };
        let Some(source) = f.func.source() else { return Ok(Val::Bool(false)) };
        self.by_app("learn", obj! { "words": &*words, "script": source })
    }

    // ---- by name

    pub(crate) fn do_named(&self, name: &str, args: Args, m: &Machine) -> Is<Val> { Host::call(self, name, args, m) }
}

/// "2 s", "1.5 s".
fn seconds(d: Duration) -> String { let s = (d.as_secs_f64() * 10.0).round() / 10.0; format!("{s}") }
fn openable_name(o: &Openable) -> String { match o { Openable::Program { name, .. } => name.clone(), Openable::File(p) | Openable::Folder(p) => short(p), Openable::Address(a) | Openable::Uri(a) => one_line(a, 100), Openable::With { name, what, .. } => format!("{} in {name}", if what.contains("://") { one_line(what, 100) } else { short(Path::new(what)) }), Openable::Window(_, t) => format!("the window \"{}\"", one_line(t, 60)) } }
fn path_text(v: &Val) -> Option<String> { match v { Val::Str(s) => Some(s.to_string()), Val::Map(_) => v.key("path").as_str().map(str::to_string), _ => None } }
/// Rows as they are written: lists as they are, objects under a row of their names.
pub(crate) fn rows_of(l: &[Val]) -> Vec<Vec<Json>> {
    let cell = |v: &Val| match v { Val::Undefined => Json::Null, Val::Date(d) => obj! { "date": d.get() }, v => v.to_json().unwrap_or_default() };
    let mut heads: Vec<Rc<str>> = Vec::new();
    for r in l { if let Val::Map(m) = r { for (k, _) in m.borrow().iter() { if !heads.contains(k) { heads.push(k.clone()); } } } }
    let mut out = Vec::new();
    if !heads.is_empty() { out.push(heads.iter().map(|h| Json::Str(h.to_string())).collect()); }
    for r in l { out.push(match r { Val::List(c) => c.borrow().iter().map(cell).collect(), Val::Map(_) => heads.iter().map(|h| cell(&r.key(h))).collect(), v => vec![cell(v)] }); }
    out
}
fn csv_line(r: &[Json], sep: char) -> String {
    r.iter().map(|c| {
        let t = match c { Json::Null => String::new(), Json::Str(s) => s.clone(), m if m.has("date") => wf_base::time::stamp(m.get("date").num().unwrap_or(0.0)).trim_end_matches(" 00:00:00").to_string(), Json::Num(_) if sep == ';' => c.to_string().replace('.', ","), v => v.to_string() };
        if t.contains([sep, '"', '\n', '\r']) || t.starts_with(' ') || t.ends_with(' ') { format!("\"{}\"", t.replace('"', "\"\"")) } else { t }
    }).collect::<Vec<_>>().join(&sep.to_string())
}
/// Programs that take a file or an address as something to be done, and not to be shown. Those are commands, and judged as such.
fn does_what_it_is_given(exe: &Path) -> bool {
    let n = exe.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["cmd", "powershell", "pwsh", "wscript", "cscript", "mshta", "rundll32", "regsvr32", "regedit", "reg", "msiexec", "msbuild", "csc", "installutil", "regasm", "regsvcs", "bash", "wsl", "wt", "sh", "conhost", "forfiles", "hh", "control", "mmc", "schtasks", "certutil", "bitsadmin", "curl", "ftp", "explorer", "pcalua", "java", "javaw", "node", "deno", "bun", "py", "ruby", "perl", "php", "lua", "rscript", "autohotkey"].contains(&n.as_str()) || n.starts_with("python") || n.starts_with("autohotkey")
}
/// Whether it is the same thing that has the keyboard, also when it has grown a little or moved with its window.
fn is_it_still(a: &Control, b: &Control) -> bool { a.kind == b.kind && a.name == b.name && a.auto_id == b.auto_id && (a.rect.x - b.rect.x).abs() < 40 && (a.rect.w - b.rect.w).abs() < 40 }
/// Ctrl+N, Ctrl+T, Win+E, F5, Enter: after these there is something to be seen as a rule.
fn opens_something(pressed: &str) -> bool {
    let k = pressed.split([';', ':']).next().unwrap_or_default().to_lowercase();
    k.split_whitespace().any(|c| matches!(c, "ctrl+n" | "ctrl+t" | "ctrl+o" | "ctrl+p" | "ctrl+f" | "ctrl+h" | "ctrl+g" | "ctrl+w" | "ctrl+shift+n" | "ctrl+shift+t" | "ctrl+shift+s" | "enter" | "alt+f4") || c.starts_with("win") || c.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok()))
}
/// What it is called, for the person.
fn name_of(c: &Changed) -> String { match c { Changed::New(p) | Changed::Other(p) | Changed::Moved(_, p) | Changed::Gone(p) => p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()), Changed::Value(v) | Changed::Screen(v) => one_line(v, 60) } }
fn name_of_document(d: wf_office::Document) -> String { d.file.map_or(d.name, |f| f.display().to_string()) }
fn told_change(c: &Changed) -> String { match c { Changed::New(p) => format!("new {}", short(p)), Changed::Other(p) => format!("changed {}", short(p)), Changed::Moved(a, b) => format!("{} is now {}", short(a), short(b)), Changed::Gone(p) => format!("gone {}", short(p)), Changed::Value(v) | Changed::Screen(v) => one_line(v, 60) } }
fn told_changes(c: &[Changed]) -> String {
    if c.is_empty() { return String::new(); }
    let names: Vec<String> = c.iter().take(5).map(told_change).collect();
    format!(" ({}{})", names.join(", "), if c.len() > 5 { format!(" and {} more", c.len() - 5) } else { String::new() })
}

/// What `in` holds when it is a window in the script's hand.
trait AsWindow { fn as_window(&self) -> Option<Window>; }
impl AsWindow for Val { fn as_window(&self) -> Option<Window> { if let Val::Object(o) = self { o.as_any().downcast_ref::<WindowThing>().map(|w| w.w.clone()) } else { None } } }

/// These words stand in the text as whole words. Both are plain already.
fn stands_in(text: &str, words: &str) -> bool { !words.is_empty() && text.match_indices(words).any(|(i, _)| !text[..i].ends_with(char::is_alphanumeric) && !text[i + words.len()..].starts_with(char::is_alphanumeric)) }
fn stop_of(g: &Given) -> Stop { if g.stop.is_empty() { Stop::new() } else { Stop::named(&g.stop) } }
impl Now {
    fn new(id: u64, given: Given) -> Now {
        let mode = Mode::of(Some(&given.mode), None);
        let who = match given.who.as_str() { "job" => Who::Job, "later" => Who::Later, "reflex" => Who::Reflex, "app" => Who::OtherApp, _ => Who::Person };
        let stop = stop_of(&given);
        Now { id, judge: Judge::new(mode, who, &given.said), mode, stop, given, since: std::time::SystemTime::now(), acts: Vec::new(), printed: Vec::new(), printed_size: 0, pictures: Vec::new(), finished: None, is_told: false, scene: None, on_screen: false, looked: false, last_act: None, read: Read::default(), has_fetched: false, has_marked: false, has_private: false, keep: None, befores: Vec::new(), agreed: false, lost: Vec::new(), lasting: Vec::new(), lasts: false, has_lasted: false, bare: HashSet::new(), let_in: HashSet::new(), copied: HashSet::new(), docs: None, switches: wf_office::Switches::default() }
    }
}

impl Host for World {
    fn global(&self, name: &str) -> Option<Val> {
        if name == "web" { return Some(Val::map(vec![("open", Val::Native("web.open".into())), ("read", Val::Native("web.read".into()))])); }
        if let Some((_, v)) = self.now.borrow().given.names.iter().find(|(k, _)| k == name) { return Some(Val::from_json(v)); }
        if names::OURS.contains(&name) || names::meant(name).is_some() { Some(Val::Native(name.into())) } else { None }
    }

    fn call(&self, name: &str, args: Args, m: &Machine) -> Is<Val> {
        let ours = names::meant(name).unwrap_or(name);
        self.look_back();
        match ours {
            "look" => self.look(&args),
            "windows" => { self.check()?; Ok(Val::list(self.windows().into_iter().map(|w| self.window_val(w)).collect())) }
            "find" => { let how = options(&args, 1); match self.there(&args.get(0), &how)? { Some(v) => Ok(v), None => Ok(Val::Null) } }
            "findAll" => {
                self.check()?;
                self.now.borrow_mut().on_screen = true;
                // findAll("tab"): all of that kind. findAll({kind: "tab"}) too.
                let first = args.get(0);
                let how = if matches!(first, Val::Map(_)) { first.clone() } else { options(&args, 1) };
                let word = first.as_str().and_then(names::kind);
                if matches!(first, Val::Map(_)) && first.key("name").is_nothing() || word.is_some() {
                    let kind = word.or_else(|| text_of(&how.key("kind")).and_then(|k| names::kind(&k)));
                    let w = self.window(&match how.key("in") { v @ Val::Str(_) if v.as_str().is_some_and(|s| self.window_named(s).is_none()) => Val::Undefined, v => v })?;
                    let s = self.screen.scene(w.id, Duration::from_millis(2500), &self.stop()).map_err(|b| Fault::new(blind(&b)))?;
                    return Ok(Val::list(s.controls.iter().filter(|c| kind.is_none_or(|k| k == c.kind)).map(|c| self.control_val(c.clone())).collect()));
                }
                let (t, mut look) = self.target(&first, &how)?;
                (look.patience, look.any) = (Duration::ZERO, true);
                Ok(Val::list(self.screen.find_all(&t, &look, &self.stop()).into_iter().filter_map(|f| f.control).map(|c| self.control_val(c)).collect()))
            }
            "has" => {
                let how = options(&args, 1);
                // With a list: the first of them that is there, as it was written.
                if let Val::List(l) = args.get(0) { for v in l.borrow().iter() { if self.there(v, &how)?.is_some() { return Ok(v.clone()); } } return Ok(Val::Null); }
                let v = args.get(0);
                Ok((self.there(&v, &how)?.is_some() || self.further_down(std::slice::from_ref(&v), &how).is_some()).into())
            }
            "waitFor" => self.wait_for(&args, m),
            "text" => self.text(&args, m),
            "picture" => self.show_picture(&args),
            "pointed" => { self.check()?; Ok(self.screen.pointed().map(|c| self.control_val(c)).unwrap_or(Val::Null)) }
            "selection" => { self.check()?; let t = self.screen.marked_text(); if let Some(t) = &t { self.has_read_theirs(t); } Ok(t.into()) }

            "open" => self.open(&args),
            "click" => self.click(&args, Click::default()),
            "doubleClick" => self.click(&args, Click { times: 2, ..Click::default() }),
            "rightClick" => self.click(&args, Click { button: Button::Right, ..Click::default() }),
            "set" => self.set(&args),
            "check" | "uncheck" => {
                // check(condition, "what is wrong") is something else than check("Newsletter").
                if ours == "check" && !matches!(args.get(0), Val::Str(_) | Val::Object(_)) || ours == "check" && matches!(args.get(1), Val::Str(_)) { return if args.get(0).is_true() { Ok(args.get(0)) } else { Err(Fault::new(if args.has(1) { args.get(1).to_string() } else { "a check of the script's own was not true".into() })) }; }
                self.set_one(&args.get(0), &Val::Bool(ours == "check"), &options(&args, 1))
            }
            "type" => self.type_text(&args),
            "key" => match self.key(&args) {
                // press("Save"): not a key, so it is a button.
                Err(Fault::Thrown(t)) if name == "press" && t.value.key("message").as_str().is_some_and(|s| s.contains("no key")) => self.click(&args, Click::default()),
                r => r,
            },
            "hover" => self.hover(&args),
            "drag" => self.drag(&args),
            "scroll" => self.scroll(&args),
            "draw" => self.draw(&args),
            "place" => self.place(&args),
            "maximize" | "minimize" => self.place(&Args { all: vec![args.get(0), if ours == "maximize" { "max" } else { "min" }.into()], line: args.line }),
            "focus" => { let w = self.window(&args.get(0))?; self.on_screen(format!("switch to \"{}\"", one_line(&w.title, 60)), Shown::new("show", &w.app_name), |s| self.screen.bring_forward(w.id, s))?; Ok(self.window_val(w)) }
            "close" => self.close_window(&args),

            "files" => self.files(&args),
            "exists" => { self.check()?; Ok(self.path_at(&args, 0)?.exists().into()) }
            "read" => self.read(&args, m),
            "table" => self.table(&args),
            "write" => self.write_file(&args),
            "move" => self.move_files(&args, false),
            "rename" => self.move_files(&args, true),
            "copy" => self.copy_file(&args),
            "remove" => self.remove(&args),
            "zip" => self.zip(&args),
            "unzip" => self.unzip(&args),
            "folder" => self.folder(&args),
            "run" => self.run(&args),
            "com" => self.com(&args),
            "facts" if self.no_facts.get() => Err(Fault::new(crate::facts::OFF)),
            "facts" => { self.check()?; crate::facts::facts(if args.has(0) { Some(args.text(0, "about what")?) } else { None }.as_deref(), &self.stop()).map(|j| Val::from_json(&j)).map_err(Fault::new) }
            "wmi" => { self.check()?; wf_office::wmi(&args.text(0, "the question")?, &self.stop()).map(|l| { let j = Json::List(l); self.has_read(&cut(&j.to_string(), 200_000)); Val::from_json(&j) }).map_err(Fault::new) }
            "reg" => self.reg(&args),
            "fetch" => self.fetch(&args),
            "clipboard" => self.clipboard(&args),
            "web.open" => self.web_open(&args),
            "web.read" => { self.check()?; let url = args.text(0, "the address")?; let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") }; self.read_page(&url, &args, m) }

            "say" => { let how = options(&args, 1); let is_how = !matches!(how.key("aloud"), Val::Undefined); let aloud = how.key("aloud").is_true(); let t = args.all[..args.all.len() - usize::from(is_how)].iter().map(|v| if let Val::Str(s) = v { s.to_string() } else { v.shown() }).collect::<Vec<_>>().join(" "); self.check()?; if !t.trim().is_empty() {
                // Told back as well: what was meant for the assistant's own eyes is not lost that way.
                self.now.borrow_mut().printed.push(format!("(said to them) {}", cut(&t, 4000)));
                self.tell(FromWorker::Say { id: self.id(), text: t, aloud });
            } Ok(Val::Undefined) }
            "ask" => self.ask(&args),
            "show" => self.show(&args),
            "done" => self.done(&args),
            "remember" => { let (about, t) = if args.all.len() > 1 { (args.text(0, "what it is about")?, args.text(1, "the fact")?) } else { ("".into(), args.text(0, "the fact")?) }; self.by_app(ours, obj! { "about": &*about, "text": &*t }) }
            "forget" => { let t = args.text(0, "words of it")?; self.by_app(ours, obj! { "text": &*t }) }
            "routine" => { let n = args.text(0, "its name")?; self.by_app("save", obj! { "name": &*n }) }
            "later" | "job" => { let j = if args.all.is_empty() { obj! { "list": true } } else if let Val::Map(_) = args.get(0) { args.get(0).to_json().unwrap_or_default() } else { let mut j = args.choices().to_json().unwrap_or_else(Json::map); if ours == "job" { j.set("title", args.text(0, "its name")?.to_string()); if !j.get("stop").is_true() { j.set("goal", args.text(1, "what is to come of it")?.to_string()); } } j }; self.by_app(ours, j) }
            "learn" => self.learn(&args),
            "rest" => { let n = args.number(0, "how long")?; self.rest(if n < 30.0 { n * 1000.0 } else { n })?; Ok(Val::Undefined) }
            _ => Err(Fault::error("ReferenceError", format!("{name} is not defined"))),
        }
    }

    fn print(&self, text: String) {
        let mut now = self.now.borrow_mut();
        if now.printed_size < 200_000 { now.printed_size += text.len(); now.printed.push(text); }
    }
    fn pulse(&self) -> Is<()> { if self.now.borrow().stop.is_set() { Err(Fault::stop("the person stopped it")) } else { Ok(()) } }
    fn rest(&self, ms: f64) -> Is<()> { self.check()?; if ms > 700.0 { self.settle(); } if self.stop().rest(Duration::from_secs_f64((ms / 1000.0).clamp(0.0, 600.0))) { Ok(()) } else { Err(Fault::stop("the person stopped it")) } }
    fn names(&self) -> Vec<&str> { names::OURS.to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_path_is_judged_where_it_leads() {
        let d = std::env::temp_dir().join(format!("wf-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("there")).unwrap();
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(d.join("link")).arg(d.join("there")).output().unwrap().status.success();
        assert!(ok);
        let there = real_file(&d.join("there"));
        assert_eq!(real_file(&d.join("link\\new\\a.txt")), there.join("new\\a.txt"));
        assert_eq!(real_place(&d.join("link")).file_name().unwrap(), "link");
        assert_eq!(real_place(&d.join("link\\a.txt")), there.join("a.txt"));
        assert!(!there.to_string_lossy().contains('~') && !there.to_string_lossy().starts_with("\\\\?"));
        let _ = std::fs::remove_dir(d.join("link"));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn rows_from_objects_and_lists() {
        let o = |a: &[(&str, Val)]| Val::map(a.to_vec());
        let r = rows_of(&[o(&[("a", 1.into()), ("b", "x;y".into())]), o(&[("b", Val::Null), ("c", true.into())])]);
        assert_eq!(r.iter().map(|r| csv_line(r, ';')).collect::<Vec<_>>(), ["a;b;c", "1;\"x;y\";", ";;true"]);
        assert_eq!(csv_line(&rows_of(&[Val::list(vec![1.5.into(), "a\"b".into()])])[0], ';'), "1,5;\"a\"\"b\"");
    }
    #[test]
    fn what_runs_and_what_is_ones_own() {
        assert!(runs(Path::new("C:\\a\\Setup.EXE")) && runs(Path::new("x.lnk")) && !runs(Path::new("x.docx")) && !runs(Path::new("exe")));
        assert_eq!(short(Path::new("C:\\Users\\x\\Desktop\\a.txt")), "Desktop\\a.txt");
    }
}
