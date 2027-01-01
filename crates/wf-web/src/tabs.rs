//! What the browser has told: which tabs there are, what stands in them, what is on its way. One place takes in every event, in the order
//! they come, and [`Tab::rest`] is the one that says whether a page has come to rest.
use crate::wire::{Event, Wire, lock};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::{arr, obj};

pub const ASKS_FILE: &str = "The page asks for a file: upload() gives it one.";
pub const WORLD: &str = "windfall";
pub const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/page.js"));

/// One frame, spoken to by itself. `serial` is another for each page that has stood in it.
#[derive(Debug, Clone)]
pub struct Frame { pub id: String, pub session: String, pub world: Option<i64>, pub serial: u32 }

/// A box the page has put up. Nothing else can happen on the page before it is answered.
#[derive(Debug, Clone)]
pub struct Box_ { pub kind: String, pub words: String, pub given: String, /** A number for each time one comes. */ pub nth: u32 }

#[derive(Debug, Clone)]
struct Request { at: Instant, kind: Kind, is_main: bool, path: String }
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind { Page, Data, Part }

#[derive(Debug)]
pub struct Tab {
    pub target: String, pub session: String, pub opener: Option<String>, pub address: String, pub title: String, pub frames: Vec<Frame>,
    pub asks: Option<Box_>,
    /// What the page has said by itself and nobody has been told.
    pub notes: Vec<String>,
    /// What the browser calls the page that is on its way.
    loader: String,
    /// Since when another page is on its way and has not begun to come. Until then it is still the one before, and that may not answer.
    pub away: Option<Instant>,
    /// It was sent there from here and has not set out yet: what is told of until then is about the page before.
    pub is_sent: bool,
    /// It shows a PDF, of which nothing can be read here: it is fetched as a file, once.
    pub is_pdf: bool,
    /// How many pages have stood in it, and when the text of this one had all come.
    pub visit: u32, pub read_at: Option<Instant>, came_at: Instant, pub born: Instant,
    /// Why the page that was asked for did not come.
    pub failed: Option<String>,
    requests: HashMap<String, Request>,
    /// Addresses that let one wait for as long as nothing happens. They belong to nothing that is done.
    slow: HashSet<String>,
    /// A field that asks for a file: its session, the browser's number for it, and whether it takes several.
    pub chooser: Option<(String, i64, bool)>,
    /// What is being dragged.
    pub dragged: Option<Json>,
    boxes: u32,
}

/// Something that is being fetched, or was.
#[derive(Debug, Clone)]
pub struct Fetched { pub guid: String, /** The first of the tabs that opened each other. */ pub root: String, pub name: String, pub state: Got, pub at: Instant, pub is_told: bool }
#[derive(Debug, Clone, PartialEq)]
pub enum Got { Coming, Kept(PathBuf), Not(String), /** One that nobody asked for. */ Unasked }

#[derive(Default)]
pub struct Book { pub tabs: Vec<Tab>, /** The empty tab the browser starts with has been given to a page. */ pub first_is_taken: bool, pub files: Vec<Fetched>, /** For each page until when a file that comes was asked for, and how many more may. */ may_fetch: HashMap<String, (Instant, u32)>, /** Where files come to under their number, and where they go when they are whole. */ pub coming: PathBuf, pub fetched_to: PathBuf }
impl Book { pub fn new(coming: PathBuf, fetched_to: PathBuf) -> Book { Book { coming, fetched_to, ..Default::default() } } }

/// Whether the page can be read and used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rest { /** Nothing is on its way; the page itself has to be asked whether it stands still. */ Yes, /** Look again when something happens, or after so long. */ Not(Duration), /** The same, but only what the page asks for by itself is on its way: it may have all that matters already. */ Fetches(Duration), Asks }

/// Never the same twice, also not after the browser has been started anew: numbers that were told hang on it.
fn serial() -> u32 { static N: AtomicU32 = AtomicU32::new(1); N.fetch_add(1, Ordering::Relaxed) }

pub fn wants(event: &str) -> bool {
    matches!(event, "Target.attachedToTarget" | "Target.detachedFromTarget" | "Target.targetInfoChanged" | "Target.targetCrashed" | "Page.frameNavigated" | "Page.frameDetached" | "Page.frameStartedNavigating" | "Page.navigatedWithinDocument" | "Page.frameStoppedLoading" | "Page.domContentEventFired" | "Page.javascriptDialogOpening" | "Page.javascriptDialogClosed" | "Page.fileChooserOpened" | "Input.dragIntercepted"
        | "Network.requestWillBeSent" | "Network.responseReceived" | "Network.loadingFinished" | "Network.loadingFailed" | "Browser.downloadWillBegin" | "Browser.downloadProgress")
}

/// Makes a tab, or a frame from another site, ready. All of it is sent at once; the page stands still until the last of it.
fn prepare(book: &Arc<Mutex<Book>>, wire: &Arc<Wire>, session: &str, frame: &str, is_page: bool) {
    let on = Some(session);
    wire.post("Page.enable", Json::Null, on);
    // The bodies of what is fetched are not kept for us.
    wire.post("Network.enable", obj! { "maxTotalBufferSize": 0, "maxResourceBufferSize": 0 }, on);
    wire.post("Page.addScriptToEvaluateOnNewDocument", obj! { "source": SCRIPT, "worldName": WORLD, "runImmediately": true }, on);
    wire.post("Target.setAutoAttach", obj! { "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true, "filter": arr![obj! { "type": "iframe" }] }, on);
    wire.post("Page.setInterceptFileChooserDialog", obj! { "enabled": true }, on);
    if is_page {
        // The page may have begun to come before it was listened to.
        let (b, w, its) = (book.clone(), Arc::downgrade(wire), session.to_string());
        wire.post_then("Page.getFrameTree", Json::Null, on, move |got| {
            let (Ok(got), Some(w)) = (got, w.upgrade()) else { return };
            let frame = got.at("frameTree.frame");
            let is_new = lock(&b).tabs.iter().any(|t| t.session == its && t.visit == 0);
            if is_new && !matches!(frame.get("url").text(), "" | ":" | "about:blank") { came(&b, &w, &its, frame); }
        });
        // The page behaves as if somebody sat in front of it, and does without the movements that somebody would only wait for.
        wire.post("Emulation.setFocusEmulationEnabled", obj! { "enabled": true }, on);
        wire.post("Emulation.setEmulatedMedia", obj! { "features": arr![obj! { "name": "prefers-reduced-motion", "value": "reduce" }] }, on);
    }
    world(book, wire, session, frame);
    wire.post("Runtime.runIfWaitingForDebugger", Json::Null, on);
}
/// Asks for the place where our script runs in that frame.
pub fn world(book: &Arc<Mutex<Book>>, wire: &Arc<Wire>, session: &str, frame: &str) {
    let (b, id) = (book.clone(), frame.to_string());
    let Some(serial) = lock(book).frame(frame).map(|f| f.serial) else { return };
    wire.post_then("Page.createIsolatedWorld", obj! { "frameId": frame, "worldName": WORLD }, Some(session), move |got| {
        if let Some(n) = got.ok().and_then(|g| g.get("executionContextId").int()) && let Some(f) = lock(&b).frame(&id) && f.serial == serial { f.world = Some(n); }
    });
}

/// Gives a file its name, in the folder where the person looks for it. Never over one that is there.
fn keep(from: &Path, to: &Path, name: &str) -> std::io::Result<PathBuf> {
    static ONE: Mutex<()> = Mutex::new(());
    std::fs::create_dir_all(to)?;
    let name = match wf_base::files::name_for(name, 150) { n if n.is_empty() => "file".into(), n => n };
    // Windows asks before it opens something from the web, for as long as this goes along with it.
    let mut mark = from.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
    let _one = lock(&ONE);
    let (stem, end) = match name.rsplit_once('.') { Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")), _ => (name.clone(), String::new()) };
    let at = (0..10_000).map(|i| to.join(if i == 0 { name.clone() } else { format!("{stem} ({i}){end}") })).find(|p| !p.exists()).ok_or(std::io::ErrorKind::AlreadyExists)?;
    // Another disk: copied, with its mark, and taken away here.
    if std::fs::rename(from, &at).is_err() { std::fs::copy(from, &at)?; let _ = std::fs::remove_file(from); }
    Ok(at)
}

impl Book {
    /// Something is done in the page that a file may come of.
    pub fn may_fetch(&mut self, root: &str, until: Instant, most: u32) { self.may_fetch.retain(|_, m| m.0 > Instant::now()); self.may_fetch.insert(root.into(), (until, most)); }
    pub fn has_file(&self, root: &str, since: Instant) -> bool { self.files.iter().any(|f| f.at >= since && f.root == root) }
    pub fn tab(&mut self, target: &str) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.target == target) }
    pub fn frame(&mut self, id: &str) -> Option<&mut Frame> { self.tabs.iter_mut().find_map(|t| t.frames.iter_mut().find(|f| f.id == id)) }
    fn of_session(&mut self, session: &str) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.session == session || t.frames.iter().any(|f| f.session == session)) }
    /// The tab that is worked in: the last one that was opened from `root`, or from one that was.
    pub fn top(&self, root: &str) -> Option<&Tab> { self.tabs.iter().rev().find(|t| self.leads_to(t, root)) }
    pub fn leads_to(&self, tab: &Tab, root: &str) -> bool {
        let mut t = tab;
        for _ in 0..20 {
            if t.target == root { return true; }
            match t.opener.as_ref().and_then(|o| self.tabs.iter().find(|t| t.target == *o)) { Some(o) => t = o, None => return t.opener.as_deref() == Some(root) }
        }
        false
    }
}

impl Tab {
    /// `since` is when what is waited for began. What was on its way before that is nobody's business.
    pub fn rest(&self, since: Instant, now: Instant, is_act: bool) -> Rest {
        if self.asks.is_some() { return Rest::Asks; }
        let soon = Duration::from_millis(250);
        // One that another page has opened empty, to write in it itself, never goes anywhere.
        if self.away.is_some() || self.visit == 0 && self.read_at.is_none() && !(self.opener.is_some() && now - self.came_at > Duration::from_millis(400)) { return Rest::Not(soon); }
        // A page whose last part never comes can be read all the same.
        if self.visit > 0 && self.read_at.is_none() && now - self.came_at < Duration::from_secs(6) { return Rest::Not(soon); }
        // What a press asks for is waited for longer than what a page goes on fetching by itself; and what never ends is not waited for at all.
        let is_after_press = is_act && self.came_at < since;
        let since = since.max(self.came_at);
        let left = self.requests.values().filter(|r| r.at >= since && !self.slow.contains(&r.path)).filter_map(|r| {
            let at_once = r.at - since < Duration::from_millis(600);
            let most = match (r.is_main, r.kind) {
                (true, Kind::Part) => 1500, (true, _) => if at_once { 6000 } else { 2000 },
                // One within the page: only when it may be what was pressed.
                (false, Kind::Page) if is_after_press && at_once => 4000,
                // Those that belong to the page from the beginning, and not what comes into it later to sell something.
                (false, Kind::Page) if !is_after_press && self.read_at.is_none_or(|t| r.at <= t) => 2500,
                (false, Kind::Data) if is_after_press && at_once => 1500,
                _ => return None,
            };
            Duration::from_millis(most).checked_sub(now - r.at).filter(|l| !l.is_zero()).map(|l| (r.kind == Kind::Data, l))
        });
        match left.reduce(|a, b| (a.0 && b.0, a.1.max(b.1))) { Some((true, l)) => Rest::Fetches(l.min(soon)), Some((_, l)) => Rest::Not(l.min(soon)), _ => Rest::Yes }
    }
    /// The frames that can be read now. Another list is another page.
    pub fn serials(&self) -> Vec<u32> { let mut l: Vec<u32> = self.frames.iter().filter(|f| f.world.is_some()).map(|f| f.serial).collect(); l.sort_unstable(); l }
    /// The page that was on its way is not waited for any more.
    pub fn leave(&mut self) { (self.away, self.is_sent) = (None, false); self.requests.retain(|_, r| !(r.is_main && r.kind == Kind::Page)); }
    pub fn is_fetching(&self) -> bool { self.requests.values().any(|r| r.is_main && r.kind != Kind::Part && !self.slow.contains(&r.path) && r.at.elapsed() < Duration::from_secs(8)) }
}

/// Another page stands in a frame.
fn came(book: &Arc<Mutex<Book>>, wire: &Arc<Wire>, on: &str, frame: &Json) {
    let (id, address, failed) = (frame.get("id").text().to_string(), frame.get("url").text().to_string() + frame.get("urlFragment").text(), frame.get("unreachableUrl").str().map(String::from));
    {
        let (now, mut b) = (Instant::now(), lock(book));
        let serial = serial();
        let Some(t) = b.of_session(on) else { return };
        match t.frames.iter_mut().find(|f| f.id == id) { Some(f) => (f.world, f.serial, f.session) = (None, serial, on.into()), None => { if t.frames.len() < 60 { t.frames.push(Frame { id: id.clone(), session: on.into(), world: None, serial }); } } }
        if id == t.target {
            t.is_pdf = frame.get("mimeType").text() == "application/pdf";
            (t.away, t.is_sent, t.read_at, t.came_at, t.visit, t.address, t.chooser) = (None, false, None, now, t.visit + 1, address, None);
            // The browser's own page about it is not waited for.
            if failed.is_none() { t.failed = None; } else { t.read_at = Some(now); t.failed.get_or_insert_with(|| "it could not be reached".into()); }
            // What the page before was fetching is not waited for by anybody.
            t.requests.retain(|_, r| r.kind == Kind::Page && r.is_main);
        }
    }
    world(book, wire, on, &id);
}

pub fn take(book: &Arc<Mutex<Book>>, wire: &Arc<Wire>, (event, with, session): Event) {
    let now = Instant::now();
    let text = |path: &str| with.at(path).text().to_string();
    match (event, session) {
        ("Target.attachedToTarget", _) => {
            let (its, target, kind) = (text("sessionId"), text("targetInfo.targetId"), text("targetInfo.type"));
            let is_page = kind == "page" && session.is_none();
            {
                let mut b = lock(book);
                let frame = Frame { id: target.clone(), session: its.clone(), world: None, serial: serial() };
                if is_page {
                    b.tabs.push(Tab { target: target.clone(), session: its.clone(), opener: with.at("targetInfo.openerId").str().map(String::from), address: text("targetInfo.url"), title: String::new(), frames: vec![frame], asks: None, loader: String::new(), is_pdf: false, notes: Vec::new(), away: None, is_sent: false, visit: 0, read_at: None, came_at: now, born: now, failed: None, requests: HashMap::new(), slow: HashSet::new(), chooser: None, dragged: None, boxes: 0 });
                } else if let Some(t) = session.and_then(|s| b.of_session(s)) {
                    t.frames.retain(|f| f.id != target);
                    t.frames.push(frame);
                } else { drop(b); wire.post("Runtime.runIfWaitingForDebugger", Json::Null, Some(&its)); return; }
            }
            prepare(book, wire, &its, &target, is_page);
        }
        ("Target.detachedFromTarget", _) => {
            let gone = text("sessionId");
            let mut b = lock(book);
            b.tabs.retain(|t| t.session != gone);
            for t in &mut b.tabs { t.frames.retain(|f| f.session != gone); }
        }
        ("Target.targetCrashed", _) => { let gone = text("targetId"); lock(book).tabs.retain(|t| t.target != gone); }
        ("Target.targetInfoChanged", _) => if let Some(t) = lock(book).tab(&text("targetInfo.targetId")) { t.title = text("targetInfo.title"); t.address = text("targetInfo.url"); },
        ("Page.frameNavigated", Some(on)) => {
            came(book, wire, on, with.get("frame"));
            // One that was kept comes back as it was, whole, and nothing more is said about it.
            if with.get("type").text() == "BackForwardCacheRestore" { let id = text("frame.id"); if let Some(t) = lock(book).of_session(on) && t.target == id { t.read_at = Some(now); t.requests.clear(); } }
        }
        // Another one takes its place in a program of its own; that one is told of by itself.
        ("Page.frameDetached", Some(on)) => { let id = text("frameId"); if let Some(t) = lock(book).of_session(on) { t.frames.retain(|f| f.id != id || f.session != on); } }
        ("Page.frameStartedNavigating", Some(on)) if !with.get("navigationType").text().to_lowercase().contains("samedocument") => { let id = text("frameId"); if let Some(t) = lock(book).of_session(on) && t.target == id { (t.away, t.is_sent) = (Some(now), false); t.loader = text("loaderId"); } }
        ("Page.navigatedWithinDocument", Some(on)) => { let id = text("frameId"); if let Some(t) = lock(book).of_session(on) && t.target == id && t.is_sent { (t.away, t.is_sent) = (None, false); } }
        // It was a file, or it came to nothing.
        ("Page.frameStoppedLoading", Some(on)) => { let id = text("frameId"); if let Some(t) = lock(book).of_session(on) && t.target == id && !t.is_sent { t.away = None; if t.visit > 0 || !t.loader.is_empty() { t.read_at.get_or_insert(now); } } }
        ("Page.domContentEventFired", Some(on)) => if let Some(t) = lock(book).tabs.iter_mut().find(|t| t.session == on) { t.read_at = Some(now); },
        ("Network.requestWillBeSent", Some(on)) => {
            let kind = match with.get("type").text() { "Document" => Kind::Page, "XHR" | "Fetch" => Kind::Data, "Script" | "Stylesheet" => Kind::Part, _ => return };
            let (id, frame) = (text("requestId"), text("frameId"));
            if let Some(t) = lock(book).of_session(on) {
                let is_main = t.target == frame;
                for r in t.requests.values().filter(|r| r.kind == Kind::Data && now - r.at > Duration::from_millis(2500)) { if t.slow.len() < 200 { t.slow.insert(r.path.clone()); } }
                if t.requests.len() < 2000 { t.requests.insert(id, Request { at: now, kind, is_main, path: with.at("request.url").text().split(['?', '#']).next().unwrap_or("").into() }); }
                // A site that sends one on to the next, as when one signs in, has answered each time.
                if kind == Kind::Page && is_main && t.away.is_some() { t.away = Some(now); }
            }
        }
        // One that goes on for as long as the page is there.
        ("Network.responseReceived", Some(on)) if matches!(with.at("response.mimeType").text(), "text/event-stream" | "application/x-ndjson" | "application/grpc-web-text" | "application/grpc-web+proto" | "multipart/x-mixed-replace") => { let id = text("requestId"); if let Some(t) = lock(book).of_session(on) { t.requests.remove(&id); } }
        ("Network.loadingFinished" | "Network.loadingFailed", Some(on)) => {
            let id = text("requestId");
            // One that is refused before anything is sent has no beginning.
            if event == "Network.loadingFailed" && with.get("canceled").bool() != Some(true) && let Some(t) = lock(book).tabs.iter_mut().find(|t| t.session == on && t.loader == id) { t.failed = Some(text("errorText")); }
            if let Some(t) = lock(book).of_session(on) && let Some(r) = t.requests.remove(&id) && r.kind == Kind::Data && now - r.at > Duration::from_millis(2500) && t.slow.len() < 200 { t.slow.insert(r.path); }
        }
        ("Page.javascriptDialogOpening", Some(on)) => {
            let (kind, words, given) = (text("type"), text("message"), text("defaultPrompt"));
            let yes = {
                let mut b = lock(book);
                let Some(t) = b.of_session(on) else { return };
                t.boxes += 1;
                // Nobody has to answer these: one only tells something, and the other is asked when the page is left, which is what was wanted. A page can go on with them for ever.
                let yes = match kind.as_str() { "alert" => Some(true), "beforeunload" => Some(true), _ if t.boxes > 40 => Some(false), _ => None };
                if kind == "alert" && t.notes.len() < 20 { t.notes.push(format!("The page said: \"{}\"", crate::told::plain(&words, 300))); }
                if yes.is_none() { t.asks = Some(Box_ { kind, words, given, nth: t.boxes }); }
                yes
            };
            if let Some(yes) = yes { wire.post("Page.handleJavaScriptDialog", obj! { "accept": yes }, Some(on)); }
        }
        ("Page.javascriptDialogClosed", Some(on)) => if let Some(t) = lock(book).of_session(on) { t.asks = None; if t.away.is_some() { t.away = Some(now); } },
        ("Page.fileChooserOpened", Some(on)) => if let Some(t) = lock(book).of_session(on) { t.notes.push(ASKS_FILE.into()); t.chooser = with.get("backendNodeId").int().map(|n| (on.to_string(), n, with.get("mode").text() == "selectMultiple")); },
        ("Input.dragIntercepted", Some(on)) => if let Some(t) = lock(book).of_session(on) { t.dragged = Some(with.get("data").clone()); },
        ("Browser.downloadWillBegin", _) => {
            let (guid, frame, name) = (text("guid"), text("frameId"), text("suggestedFilename"));
            let mut b = lock(book);
            // A tab that was there for the file only may have gone already: it was opened by what was done last.
            let mut root = b.tabs.iter().find(|t| t.frames.iter().any(|f| f.id == frame)).map(|t| t.target.clone()).or_else(|| b.may_fetch.iter().max_by_key(|m| m.1.0).map(|m| m.0.clone())).unwrap_or(frame);
            for _ in 0..20 { match b.tabs.iter().find(|t| t.target == root).and_then(|t| t.opener.clone()) { Some(o) => root = o, None => break } }
            // A page that wants to leave files on the computer by itself does not get to.
            let is_asked = b.may_fetch.get_mut(&root).is_some_and(|(until, left)| { let ok = *until > now && *left > 0; if ok { *left -= 1; } ok });
            b.files.push(Fetched { guid: guid.clone(), root, name, state: if is_asked { Got::Coming } else { Got::Unasked }, at: now, is_told: false });
            if b.files.len() > 200 { b.files.remove(0); }
            if !is_asked { wire.post("Browser.cancelDownload", obj! { "guid": guid }, None); }
        }
        ("Browser.downloadProgress", _) => {
            let (guid, state) = (text("guid"), text("state"));
            let mut b = lock(book);
            let (from, to) = (b.coming.join(&guid), b.fetched_to.clone());
            let Some(f) = b.files.iter_mut().find(|f| f.guid == guid && f.state == Got::Coming) else { return };
            match state.as_str() {
                "canceled" => f.state = Got::Not("it was broken off".into()),
                "completed" => {
                    // Not here, where the browser is listened to: a large file that goes to another disk takes a while.
                    let (book, wire, name) = (book.clone(), wire.clone(), f.name.clone());
                    let _ = std::thread::Builder::new().name("web-file".into()).spawn(move || {
                        let kept = keep(&from, &to, &name);
                        if let Some(f) = lock(&book).files.iter_mut().find(|f| f.guid == guid) { f.state = match kept { Ok(p) => Got::Kept(p), Err(e) => Got::Not(e.to_string()) }; }
                        wire.ring();
                    });
                }
                _ => {}
            }
        }
        _ => {}
    }
}
