//! One page: opening it, waiting until it stands still, and what is on it.
use crate::tabs::{Box_, Frame, Got as Has, Rest, Tab};
use crate::told::{by_name, is_kind, like, plain};
use crate::wire::{Asked, Bell, Fail, Got, from_base64, lock};
use crate::{Asks, Follows, Inner, Item, Live, Told, main_text, private};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use wf_base::json::{Json, write_str};
use wf_base::obj;
use wf_base::stop::Stop;
use wf_base::text::{cut, plain_name};

/// Of an ordinary page all is read. Of one with more things than this only what lies near the screen, for so many milliseconds at most.
const NODES: u32 = 15_000;
const READ_MS: u32 = 250;
const LETTERS: u32 = 400_000;
pub(crate) const STOPPED: &str = "it was stopped";
const GONE: &str = "Windfall's own browser has closed.";

/// How to look for something.
#[derive(Debug, Clone, Default)]
pub struct Look<'a> {
    pub kind: Option<&'a str>,
    /// It stands in something with these words: a row, a dialog, under a heading.
    pub inside: Option<&'a str>,
    /// Which of several with the same name, from 1. Without it several are an error.
    pub nth: Option<u32>,
    /// How long to wait for it to come. None is for as long as the page gives reason to: a few seconds, and less when it has long stood still.
    pub patience: Option<Duration>,
}

/// A page, with the tabs it has opened: the last of them is the one that is worked in, until it is closed. Cheap to clone. When the
/// browser has gone, whoever uses the page again finds it opened anew where it was.
#[derive(Clone)]
pub struct Page { pub(crate) p: Arc<Of> }
pub(crate) struct Of {
    web: Weak<Inner>,
    live: Mutex<Weak<Live>>,
    root: Mutex<String>,
    /// Where it was last, and what was asked for.
    pub address: Mutex<String>,
    pub wanted: Mutex<String>,
    numbers: Mutex<Numbers>,
    pub known: Mutex<Option<Arc<Known>>>,
    /// When it last came to rest.
    rested: Mutex<Option<Instant>>,
    /// One thing at a time is done on a page.
    pub one: Mutex<()>,
    /// What is to be written in a box that asks for a text.
    pub answer: Mutex<String>,
}
#[derive(Default)]
struct Numbers { last: u32, of: HashMap<(u32, i64), u32>, back: HashMap<u32, Place>, for_box: Option<(u32, u32)> }
/// Where a number leads to.
#[derive(Debug, Clone)]
pub(crate) enum Place { In { frame: String, serial: u32, local: i64, kind: String, name: String }, /** The parts of a box: its text, yes, no. */ Field, Yes, No }

/// One reading, and what is needed to know whether it still holds.
pub(crate) struct Known { pub told: Arc<Told>, pub target: String, changes: Vec<(Frame, i64)>, serials: Vec<u32>, /** Which frame stands where: "0.2". */ pub paths: HashMap<String, Frame> }

/// The address as the browser wants it. Only the web, and files that are looked at and not run.
pub(crate) fn address_of(said: &str) -> Result<String, String> {
    let s = said.trim();
    let no = || Err(format!("{} is no address of a page", cut(said, 80)));
    if s.is_empty() || s.contains(char::is_whitespace) && !s.contains("://") { return no(); }
    let (scheme, rest) = s.split_once("://").unwrap_or(("", s));
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let has_port = host.rsplit_once(':').is_some_and(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    let looked_at = [".html", ".htm", ".svg", ".pdf", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".txt", ".md"];
    match scheme.to_ascii_lowercase().as_str() {
        "" if host.contains(':') && !has_port => no(),
        "" if host.starts_with("localhost") || host.starts_with("127.") => Ok(format!("http://{s}")),
        "" => Ok(format!("https://{s}")),
        "http" | "https" if !host.is_empty() => Ok(s.into()),
        "file" if looked_at.iter().any(|e| rest.split(['?', '#']).next().unwrap_or("").to_lowercase().ends_with(e)) => Ok(s.into()),
        _ => Err("Only pages of the web can be opened here.".into()),
    }
}
/// The next page never began to come.
const LEFT: &str = "left";
/// What went wrong on the way, in words.
fn in_words(net: &str) -> String {
    match net.trim_start_matches("net::") {
        "ERR_NAME_NOT_RESOLVED" => "the address was not found",
        "ERR_INTERNET_DISCONNECTED" => "there is no internet",
        "ERR_CONNECTION_REFUSED" | "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" | "ERR_EMPTY_RESPONSE" => "the site does not answer",
        "ERR_CONNECTION_TIMED_OUT" | "ERR_TIMED_OUT" => "the site did not answer in time",
        "ERR_TOO_MANY_REDIRECTS" => "the site sends one round in a circle",
        "ERR_ABORTED" => "it was broken off",
        LEFT => "the site did not answer in time, so it was left, and the page before is still there",
        "ERR_FILE_NOT_FOUND" => "there is no such file",
        "ERR_INVALID_AUTH_CREDENTIALS" => "it wants a name and a password: show() lets the person give them",
        e if e.starts_with("ERR_CERT") || e.starts_with("ERR_SSL") => "its certificate is not to be trusted",
        e => e,
    }.into()
}
/// A text as JavaScript has it.
pub(crate) fn js(text: &str) -> String { let mut s = String::with_capacity(text.len() + 2); write_str(&mut s, text); s }
pub(crate) fn answer(got: Got) -> Got {
    let mut g = got?;
    let e = g.get("exceptionDetails");
    if e.is_null() { return Ok(g.remove("result").and_then(|mut r| r.remove("value")).unwrap_or_default()); }
    let why = e.at("exception.description").str().or(e.get("text").str()).unwrap_or("the page could not be read");
    Err(Fail::Said(why.lines().next().unwrap_or("").into()))
}

impl Page {
    pub(crate) fn new(web: &Arc<Inner>, address: &str) -> Page {
        Page { p: Arc::new(Of { web: Arc::downgrade(web), live: Mutex::new(Weak::new()), root: Mutex::default(), address: Mutex::new(address.into()), wanted: Mutex::new(address.into()), numbers: Mutex::default(), known: Mutex::default(), rested: Mutex::default(), one: Mutex::default(), answer: Mutex::default() }) }
    }
    pub(crate) fn is(&self, o: &Page) -> bool { Arc::ptr_eq(&self.p, &o.p) }
    pub(crate) fn web(&self) -> Result<Arc<Inner>, String> { self.p.web.upgrade().ok_or_else(|| GONE.into()) }
    pub(crate) fn root(&self) -> String { lock(&self.p.root).clone() }
    pub(crate) fn forget(&self) { *lock(&self.p.rested) = None; *lock(&self.p.live) = Weak::new(); *lock(&self.p.known) = None; }
    pub(crate) fn top<T>(&self, live: &Live, f: impl FnOnce(&Tab) -> T) -> Option<T> { let root = self.root(); lock(&live.book).top(&root).map(f) }
    /// Where it is, as far as is known without asking.
    pub fn address(&self) -> String { lock(&self.p.address).clone() }

    /// Opens a tab for it and waits until it can be read.
    pub(crate) fn begin(&self, stop: &Stop) -> Result<(), String> {
        let live = self.web()?.live(stop)?;
        let since = Instant::now();
        // Empty first, until it listens: one that has an address at once may have come and asked for things before that.
        let is_first = !std::mem::replace(&mut lock(&live.book).first_is_taken, true);
        let first = if is_first { self.until(&live, Duration::from_secs(20), stop, || lock(&live.book).tabs.iter().find(|t| t.opener.is_none()).map(|t| t.target.clone()))? } else { None };
        let root = match first { Some(t) => t, None => live.wire.call("Target.createTarget", obj! { "url": "about:blank", "newWindow": true }, None, Duration::from_secs(20), stop)?.get("targetId").text().into() };
        *lock(&self.p.root) = root;
        *lock(&self.p.live) = Arc::downgrade(&live);
        *lock(&self.p.known) = None;
        let to = self.address();
        self.until(&live, Duration::from_secs(20), stop, || self.top(&live, |t| t.frames.iter().any(|f| f.world.is_some()).then_some(())).flatten())?;
        self.navigate(&live, &to, since)?;
        self.arrive(&live, since, stop)
    }
    /// Sends the tab that is worked in to an address, and does not wait.
    pub(crate) fn navigate(&self, live: &Arc<Live>, to: &str, since: Instant) -> Result<(), String> {
        let session = {
            let mut b = lock(&live.book);
            b.may_fetch(&self.root(), since + Duration::from_secs(30), 3);
            let target = b.top(&self.root()).map(|t| t.target.clone()).ok_or("The page has closed.")?;
            let t = b.tab(&target).ok_or("The page has closed.")?;
            (t.away, t.is_sent, t.failed) = (Some(since), true, None);
            t.session.clone()
        };
        let (book, wire, s) = (live.book.clone(), Arc::downgrade(&live.wire), session.clone());
        live.wire.post_then("Page.navigate", obj! { "url": to }, Some(&session), move |got| {
            if let Some(t) = lock(&book).tabs.iter_mut().find(|t| t.session == s) {
                t.is_sent = false;
                match got {
                    Ok(g) => { if let Some(e) = g.get("errorText").str() { t.failed.get_or_insert_with(|| e.into()); t.away = None; } else if !g.has("loaderId") { t.away = None; } }
                    Err(e) => { t.failed = Some(e.to_string()); t.away = None; }
                }
            }
            if let Some(w) = wire.upgrade() { w.ring(); }
        });
        Ok(())
    }
    /// The browser with this page in it, opened again where it was if one of them has gone.
    pub(crate) fn live(&self, stop: &Stop) -> Result<Arc<Live>, String> {
        let web = self.web()?;
        web.touch();
        let had = lock(&self.p.live).upgrade();
        if let Some(l) = had && !l.wire.is_over() && self.top(&l, |_| ()).is_some() { return Ok(l); }
        self.begin(stop)?;
        lock(&self.p.live).upgrade().ok_or_else(|| GONE.into())
    }

    /// Waits for a page that was asked for, and says why it did not come.
    pub(crate) fn arrive(&self, live: &Arc<Live>, since: Instant, stop: &Stop) -> Result<(), String> {
        self.settle(live, since, None, stop)?;
        let site = match private::host_of(&self.address()) { s if s.is_empty() => "The page".to_string(), s => s };
        let Some((visit, failed, address)) = self.top(live, |t| (t.visit, t.failed.clone(), t.address.clone())) else { return Err("The page closed itself.".into()) };
        let has_file = lock(&live.book).has_file(&self.root(), since);
        if let Some(why) = failed && !(has_file && why.contains("ABORTED")) { return Err(format!("{site} could not be opened: {}.", in_words(&why))); }
        if visit == 0 && !has_file { return Err(format!("{site} did not answer in time, so it was left. Use another page if there is one. If it has to be this one, try it once more.")); }
        if !address.is_empty() { *lock(&self.p.address) = address; }
        Ok(())
    }

    /// Waits until nothing that began after `since` is on its way any more and the page stands still. `before` is how often each part of it had
    /// changed then; None for a new page. Never longer than somebody would wait: what never ends is left to itself.
    pub(crate) fn settle(&self, live: &Arc<Live>, since: Instant, before: Option<&[(u32, i64)]>, stop: &Stop) -> Result<(), String> {
        self.settle_in(live, since, before, stop)?;
        *lock(&self.p.rested) = Some(Instant::now());
        Ok(())
    }
    fn settle_in(&self, live: &Arc<Live>, since: Instant, before: Option<&[(u32, i64)]>, stop: &Stop) -> Result<(), String> {
        // Somebody only looks: nothing has been done that something could come of.
        let (began, only_looks) = (Instant::now(), before.is_some_and(|b| b.is_empty()));
        let bell = Bell::new();
        let _ears = live.wire.listen(&bell);
        let root = self.root();
        let mut end = since.max(Instant::now() - Duration::from_secs(1)) + Duration::from_secs(if before.is_none() { 40 } else { 25 });
        let (mut quiet, mut calm, mut start, mut done) = (None::<(Vec<Asked>, u32)>, None::<(Asked, u32)>, None, None::<u32>);
        loop {
            if stop.is_set() { return Err(STOPPED.into()); }
            if live.wire.is_over() { return Err(GONE.into()); }
            let now = Instant::now();
            // The page, and those within it that something was done in.
            let state = lock(&live.book).top(&root).map(|t| {
                let its: Vec<Frame> = t.frames.iter().filter(|f| f.id == t.target).chain(t.frames.iter().filter(|f| f.id != t.target && f.world.is_some() && before.is_some_and(|b| b.iter().any(|b| b.0 == f.serial)))).cloned().collect();
                (t.rest(since, now, before.is_some()), its, t.away.map(|a| (now - a, t.visit)), t.session.clone(), t.read_at.is_some())
            });
            // A tab that has closed itself: what is under it comes up. The last one has nothing under it.
            let Some((rest, its, away, session, is_read)) = state else { return Err("The page has closed.".into()) };
            let main = its.first();
            let start = *start.get_or_insert(main.map(|f| f.serial));
            if now >= end || only_looks && is_read && away.is_none() && now - began > Duration::from_millis(600) { return Ok(()); }
            let is_new = before.is_none() || main.map(|f| f.serial) != start;
            match (rest, main) {
                (Rest::Asks, _) => return Ok(()),
                (Rest::Fetches(d), Some(f)) if f.world.is_some() => {
                    (done, quiet) = (None, None);
                    if calm.as_ref().is_none_or(|(_, s)| *s != f.serial) {
                        let before = if is_new { -1 } else { before.and_then(|b| b.iter().find(|b| b.0 == f.serial)).map_or(0, |b| b.1) };
                        calm = live.ask(f, &format!("windfall.calm({before},900,8000)"), &bell).ok().map(|a| (a, f.serial));
                    }
                    match calm.as_ref().and_then(|(a, _)| a.now()).map(answer) { Some(Ok(v)) if v.is_true() => return Ok(()), Some(Err(_)) => calm = None, _ => {} }
                    bell.wait(d.min(end - now), stop);
                }
                (Rest::Not(d) | Rest::Fetches(d), _) => {
                    // One that never begins to come is left, and the page before is still there.
                    if away.is_some_and(|(a, visit)| a > Duration::from_secs(if visit > 0 { 10 } else { 20 })) {
                        live.wire.post("Page.stopLoading", Json::Null, Some(&session));
                        let mut b = lock(&live.book);
                        if let Some(t) = b.tabs.iter_mut().find(|t| t.session == session) {
                            t.leave();
                            if t.visit > 0 { if before.is_none() { t.failed = Some(LEFT.into()); } else { t.notes.push("The next page never began to come, so it was left. This is still the one before.".into()); } }
                        }
                        return Ok(());
                    }
                    (done, quiet) = (None, None);
                    bell.wait(d.min(end - now), stop);
                }
                (Rest::Yes, Some(f)) if f.world.is_some() => {
                    if done == Some(f.serial) { return Ok(()); }
                    if quiet.as_ref().is_none_or(|(_, s)| *s != f.serial) {
                        // A page that is there but never stands still is not waited for longer than this.
                        end = end.min(now + Duration::from_millis(if only_looks { 400 } else { 2500 }));
                        let most = (end - now).as_millis();
                        quiet = Some((its.iter().filter_map(|f| {
                            let (before, still, first) = if is_new { (-1, 80, 80) } else { (before.and_then(|b| b.iter().find(|b| b.0 == f.serial)).map_or(-1, |b| b.1), 60, 300) };
                            live.ask(f, &format!("windfall.quiet({before},{still},{first},{most})"), &bell).ok()
                        }).collect(), f.serial));
                    }
                    let mut has_failed = false;
                    let left = quiet.as_mut().map_or(0, |(q, _)| { has_failed = q.is_empty(); q.retain(|a| match a.now() { None => true, Some(got) => { has_failed |= answer(got).is_err(); false } }); q.len() });
                    if has_failed { quiet = None; bell.wait(Duration::from_millis(10), stop); }
                    // Asked once more whether nothing has begun meanwhile.
                    else if left == 0 { done = Some(f.serial); quiet = None; }
                    else { bell.wait((end - now).min(Duration::from_millis(200)), stop); }
                }
                _ => { bell.wait(Duration::from_millis(50), stop); }
            }
        }
    }
    /// Until `look` gives something. It is asked each time the browser has said anything.
    pub(crate) fn until<T>(&self, live: &Arc<Live>, most: Duration, stop: &Stop, mut look: impl FnMut() -> Option<T>) -> Result<Option<T>, String> {
        let bell = Bell::new();
        let _ears = live.wire.listen(&bell);
        let end = Instant::now() + most;
        loop {
            if let Some(t) = look() { return Ok(Some(t)); }
            if stop.is_set() { return Err(STOPPED.into()); }
            let now = Instant::now();
            if now >= end || live.wire.is_over() { return Ok(None); }
            bell.wait(end - now, stop);
        }
    }

    // ---- what is on it

    /// What is on it now, when it has come to rest.
    pub fn look(&self, stop: &Stop) -> Result<Told, String> { Ok(self.current(stop)?.1.told.as_ref().clone()) }
    /// The page, when what it is in the middle of has ended, and what is on it. When nothing has happened since the last time, that still holds.
    pub(crate) fn current(&self, stop: &Stop) -> Result<(Arc<Live>, Arc<Known>), String> {
        let live = self.live(stop)?;
        let k = lock(&self.p.known).clone();
        if let Some(k) = k && self.holds(&live, &k, stop) { return Ok((live, k)); }
        // What began before it last came to rest has been judged then.
        let (soon, rested) = (Instant::now() - Duration::from_millis(700), *lock(&self.p.rested));
        self.settle(&live, rested.map_or(soon, |r| r.max(soon)), Some(&[]), stop)?;
        let k = self.read(&live, stop)?;
        Ok((live, k))
    }
    /// Whether a reading still says how it is.
    fn holds(&self, live: &Arc<Live>, k: &Known, stop: &Stop) -> bool {
        let is_so = self.top(live, |t| t.target == k.target && t.asks.is_none() && t.notes.is_empty() && t.away.is_none() && t.serials() == k.serials);
        if is_so != Some(true) || k.changes.is_empty() || k.told.asks == Some(Asks::Box) { return false; }
        // A file has come meanwhile.
        if lock(&live.book).files.iter().any(|f| !f.is_told && f.state != Has::Coming && f.root == self.root()) { return false; }
        let asked: Vec<_> = k.changes.iter().map(|(f, n)| (live.ask(f, "windfall.count()", &Bell::new()), n)).collect();
        asked.into_iter().all(|(a, n)| a.and_then(|a| answer(a.wait(Duration::from_secs(2), stop))).is_ok_and(|v| v.int() == Some(*n)))
    }
    /// The last reading, if nothing has changed since.
    pub(crate) fn fresh(&self, live: &Arc<Live>, stop: &Stop) -> Result<Arc<Known>, String> {
        let known = lock(&self.p.known).clone();
        match known { Some(k) if self.holds(live, &k, stop) => Ok(k), _ => self.read(live, stop) }
    }
    pub(crate) fn read(&self, live: &Arc<Live>, stop: &Stop) -> Result<Arc<Known>, String> {
        let mut why = String::from("it does not answer");
        for _ in 0..8 {
            let state = self.top(live, |t| (t.target.clone(), t.asks.clone(), t.frames.clone(), t.address.clone(), t.title.clone(), t.opener.is_some(), t.serials()));
            let Some((target, asks, frames, address, title, opened, serials)) = state else { return Err("The page has closed.".into()) };
            if let Some(b) = asks { return Ok(self.known(live, self.box_told(&b, address, title), target, Vec::new(), Vec::new(), HashMap::new())); }
            let Some(main) = frames.iter().find(|f| f.id == target && f.world.is_some()) else {
                let bell = Bell::new();
                let _ears = live.wire.listen(&bell);
                if !bell.wait(Duration::from_millis(500), stop) { return Err(STOPPED.into()); }
                continue;
            };
            let is_pdf = { let mut b = lock(&live.book); let is = b.tab(&target).is_some_and(|t| std::mem::take(&mut t.is_pdf)); if is { b.may_fetch(&self.root(), Instant::now() + Duration::from_secs(10), 1); } is };
            if is_pdf {
                let since = Instant::now();
                let root = self.root();
                let _ = live.eval(main, "{const a=document.createElement('a');a.href=location.href;a.download='';a.click()}", Duration::from_secs(5), stop);
                self.until(live, Duration::from_secs(20), stop, || lock(&live.book).files.iter().any(|f| f.at >= since && f.root == root && f.state != Has::Coming).then_some(()))?;
            }
            let code = format!("globalThis.windfall?.look?.({NODES},{READ_MS},{LETTERS})??null");
            let others = frames.iter().filter(|f| f.id != target && f.world.is_some()).take(40);
            let asked: Vec<(&Frame, Got<Asked>)> = std::iter::once(main).chain(others).map(|f| (f, live.ask(f, &code, &Bell::new()))).collect();
            let mut has: HashMap<String, (Frame, Json)> = HashMap::new();
            let mut serials = serials;
            let mut changes = Vec::new();
            for (i, (f, a)) in asked.into_iter().enumerate() {
                // A part that does not answer does not keep the rest waiting.
                let most = if i == 0 { Duration::from_secs(10) } else { Duration::from_millis(400) };
                match a.and_then(|a| answer(a.wait(most, stop))) {
                    Ok(Json::Str(s)) => if let Ok(j) = Json::parse(&s) { changes.push((f.clone(), j.get("changes").int().unwrap_or(0))); has.insert(j.get("path").text().into(), (f.clone(), j)); },
                    Err(Fail::Stopped) => return Err(STOPPED.into()),
                    Err(e) if i == 0 => { why = e.to_string(); break; }
                    // Asked again the next time.
                    Err(_) => serials.retain(|s| *s != f.serial),
                    _ => {}
                }
            }
            let Some((_, top)) = has.get("") else {
                if live.wire.is_over() { return Err(GONE.into()); }
                if !stop.rest(Duration::from_millis(30)) { return Err(STOPPED.into()); }
                continue;
            };
            // Parts whose maker has shut them: a person sees them as well as the rest.
            let shut: Vec<Frame> = has.values().filter(|(_, j)| j.get("shut").int().unwrap_or(0) > 0).map(|(f, _)| f.clone()).collect();
            if shut.iter().filter(|f| self.open_shut(live, f, stop).unwrap_or(false)).count() > 0 { continue; }
            let own = lock(&self.web()?.private).clone();
            if private::is_private_page(top.get("title").text(), top.get("address").text(), &own) { *lock(&self.p.known) = None; return Err("This page is private, and can be neither read nor used.".into()); }
            let number = |k: &str| top.get(k).int().unwrap_or(1).clamp(1, 1_000_000) as u32;
            let mut t = Told { address: top.get("address").text().into(), title: top.get("title").text().into(), whole: true, screen: (number("screen"), number("screens")), layer: top.get("layer").str().map(String::from), is_new_tab: opened, ..Default::default() };
            t.status = top.get("status").int().filter(|s| (400..600).contains(s)).map(|s| s as u16);
            let mut asks = 0;
            let mut told = HashSet::new();
            self.gather("", &has, &own, &mut t, &mut asks, &mut told, stop);
            for (f, j) in has.values() {
                let l = j.get("lacks").list();
                if let [n, name, why] = l { let i = Item { kind: "Field".into(), name: name.text().into(), ..Default::default() }; let n = lock(&self.p.numbers).give(f, n.int().unwrap_or(0), &i); t.notes.push(format!("The form was not taken: [{n}] \"{}\": {}", plain(name.text(), 80), plain(why.text(), 200))); }
            }
            t.asks = if asks & 4 != 0 { Some(Asks::Person) } else if asks & 1 != 0 { Some(Asks::SignIn) } else if asks & 2 != 0 { Some(Asks::Cookies) } else { None };
            surround(&mut t);
            for i in t.items.iter().filter(|i| i.n == 0 && i.kind != "Progress") {
                if !t.text.is_empty() { t.text.push(if i.follows == Follows::Line { '\n' } else { ' ' }); }
                t.text.push_str(&i.name);
            }
            // The browser's own page about one that did not come.
            if t.address.starts_with("chrome-error:") {
                t.address = address;
                if let Some(why) = self.top(live, |t| t.failed.clone()).flatten() { t.notes.push(format!("This page could not be opened: {}.", in_words(&why))); }
            }
            *lock(&self.p.address) = t.address.clone();
            if t.asks != Some(Asks::SignIn) { *lock(&self.p.wanted) = t.address.clone(); }
            // What has not been told, because it is private or cannot be seen, is neither searched nor pressed.
            has.retain(|p, _| told.contains(p));
            let paths = has.into_iter().map(|(p, (f, _))| (p, f)).collect();
            return Ok(self.known(live, t, target, changes, serials, paths));
        }
        Err(format!("The page cannot be read just now: {why}."))
    }
    /// Lets our script into the closed shadow roots it has seen the outside of. True when there were any.
    fn open_shut(&self, live: &Live, f: &Frame, stop: &Stop) -> Got<bool> {
        let (on, most, group) = (Some(f.session.as_str()), Duration::from_secs(2), "shut");
        let all = live.wire.call("Runtime.evaluate", obj! { "expression": "windfall.shutHosts()", "contextId": f.world.unwrap_or(0), "objectGroup": group }, on, most, stop)?;
        let all = live.wire.call("Runtime.getProperties", obj! { "objectId": all.at("result.objectId").text(), "ownProperties": true }, on, most, stop)?;
        let hosts: Vec<String> = all.get("result").list().iter().filter(|p| p.get("name").text().bytes().all(|b| b.is_ascii_digit())).filter_map(|p| p.at("value.objectId").str().map(String::from)).collect();
        let asked: Vec<_> = hosts.iter().map(|h| live.wire.ask("DOM.describeNode", obj! { "objectId": h.as_str(), "depth": 0, "pierce": true }, on)).collect();
        let mut any = false;
        for (h, a) in hosts.iter().zip(asked) {
            let Some(n) = a.and_then(|a| a.wait(most, stop)).ok().and_then(|n| n.at("node.shadowRoots").list().first().and_then(|r| r.get("backendNodeId").int())) else { continue };
            let its = live.wire.call("DOM.resolveNode", obj! { "backendNodeId": n, "executionContextId": f.world.unwrap_or(0), "objectGroup": group }, on, most, stop)?;
            live.wire.call("Runtime.callFunctionOn", obj! { "functionDeclaration": "function(h){windfall.adopt(h,this)}", "objectId": its.at("object.objectId").text(), "arguments": wf_base::arr![obj! { "objectId": h.as_str() }] }, on, most, stop)?;
            any = true;
        }
        live.wire.post("Runtime.releaseObjectGroup", obj! { "objectGroup": group }, on);
        Ok(any)
    }
    fn known(&self, live: &Live, mut t: Told, target: String, changes: Vec<(Frame, i64)>, serials: Vec<u32>, paths: HashMap<String, Frame>) -> Arc<Known> {
        let root = self.root();
        let mut b = lock(&live.book);
        if let Some(tab) = b.tab(&target) { t.notes.append(&mut tab.notes); }
        let mut refused = 0;
        for f in b.files.iter_mut().filter(|f| !f.is_told && f.root == root) {
            // A page can go on wanting to for ever.
            if f.state == Has::Unasked { f.is_told = true; refused += 1; if refused > 1 { continue; } }
            let name = plain(&f.name, 100);
            t.notes.push(match &f.state { Has::Coming => continue, Has::Kept(p) => format!("The file \"{name}\" has been saved: {}", p.display()), Has::Not(why) => format!("The file \"{name}\" could not be fetched: {why}."), Has::Unasked => format!("The page wanted to leave the file \"{name}\" by itself. It was not fetched.") });
            f.is_told = true;
        }
        if refused > 1 { t.notes.push(format!("And so with {} more.", refused - 1)); }
        drop(b);
        let k = Arc::new(Known { told: Arc::new(t), target, changes, serials, paths });
        *lock(&self.p.known) = Some(k.clone());
        k
    }

    /// Puts what the frames have told together in the order it is seen.
    fn gather(&self, path: &str, has: &HashMap<String, (Frame, Json)>, own: &private::Private, t: &mut Told, asks: &mut i64, told: &mut HashSet<String>, stop: &Stop) {
        let Some((frame, j)) = has.get(path) else { return };
        if !told.insert(path.into()) { return; }
        *asks |= j.get("asks").int().unwrap_or(0);
        t.whole &= j.get("whole").is_true();
        // Pages within it that it can reach by itself, and how many deep one that is private lies.
        let (mut kept, mut hides) = (Vec::new(), 0);
        for e in j.get("items").list() {
            let e = e.list();
            let at = |i: usize| e.get(i).unwrap_or(&Json::Null);
            match at(1).text() {
                "page" => {
                    let is = hides == 0 && private::is_private_page(at(3).text(), at(7).text(), own);
                    if is { kept.push(Json::from(at(7).text())); t.items.push(Item { kind: "Text".into(), name: PRIVATE_PART.into(), ..Default::default() }); }
                    if is || hides > 0 { hides += 1; }
                    continue;
                }
                "end" => { hides = (hides - 1).max(0); continue; }
                _ if hides > 0 => continue,
                _ => {}
            }
            if at(1).text() == "frame" {
                let (from, its) = (t.items.len(), at(5).text());
                if !has.contains_key(its) { t.items.push(Item { kind: "Text".into(), name: format!("(There is a part here from {} that has not come yet.)", private::host_of(at(7).text())), in_view: at(4).int().unwrap_or(0) & 64 != 0, ..Default::default() }); }
                if let Some((_, inner)) = has.get(its) {
                    if private::is_private_page(inner.get("title").text(), inner.get("address").text(), own) { t.items.push(Item { kind: "Text".into(), name: PRIVATE_PART.into(), ..Default::default() }); } else { self.gather(its, has, own, t, asks, told, stop); }
                }
                if let Some(i) = t.items.get_mut(from) { i.follows = Follows::Line; }
                continue;
            }
            let mut i = item(e, own);
            if let Some(local) = at(2).int().filter(|n| *n > 0) { i.n = lock(&self.p.numbers).give(frame, local, &i); }
            t.items.push(i);
        }
        if !kept.is_empty() && let Some(l) = lock(&self.p.live).upgrade() && let Ok(a) = l.ask(frame, &format!("windfall.keep({})", Json::List(kept)), &Bell::new()) { let _ = a.wait(Duration::from_secs(1), stop); }
    }

    /// The box as things that can be used like all others.
    fn box_told(&self, b: &Box_, address: String, title: String) -> Told {
        let mut n = lock(&self.p.numbers);
        let first = match n.for_box {
            Some((nth, first)) if nth == b.nth => first,
            _ => {
                let f = n.last + 1;
                n.last += 3;
                n.for_box = Some((b.nth, f));
                n.back.extend([(f, Place::Field), (f + 1, Place::Yes), (f + 2, Place::No)]);
                *lock(&self.p.answer) = b.given.clone();
                f
            }
        };
        drop(n);
        let words = plain(&b.words, 1500);
        let it = |n: u32, kind: &str, name: &str| Item { n, kind: kind.into(), name: name.into(), around: words.clone(), in_view: true, ..Default::default() };
        let mut items = vec![it(0, "Text", &words)];
        if b.kind == "prompt" { items.push(Item { value: Some(lock(&self.p.answer).clone()), ..it(first, "Field", "Answer") }); }
        items.push(it(first + 1, "Button", "OK"));
        items.push(Item { follows: Follows::Space, ..it(first + 2, "Button", "Cancel") });
        Told { address, title, items, text: words, whole: true, asks: Some(Asks::Box), screen: (1, 1), ..Default::default() }
    }
    pub(crate) fn place(&self, n: u32) -> Option<Place> { lock(&self.p.numbers).back.get(&n).cloned() }

    // ---- finding

    /// By name or CSS, or a number in brackets: "[12]". Waits for it to come. The name is the whole name, else its beginning in whole words, never
    /// something in the middle of it; two that fit are an error that names both. "Basket > Remove" is the one that stands by "Basket".
    pub fn find(&self, what: &str, how: &Look, stop: &Stop) -> Result<Item, String> {
        let mut all = self.search(what, how, false, stop)?;
        if all.is_empty() { Err(format!("There is no \"{}\" on the page.", plain(what, 80))) } else { Ok(all.swap_remove(0)) }
    }
    /// All that fit. Waits only when `patience` says so.
    pub fn find_all(&self, what: &str, how: &Look, stop: &Stop) -> Result<Vec<Item>, String> { self.search(what, how, true, stop) }
    /// By the number it was told with.
    pub fn number(&self, n: u32, stop: &Stop) -> Result<Item, String> {
        let live = self.live(stop)?;
        let place = self.place(n);
        if let Some(Place::In { frame, serial, local, .. }) = &place && let Some(f) = self.frame(&live, frame, *serial) && let Ok(a) = live.eval(&f, &format!("windfall.about({local})"), Duration::from_secs(3), stop) && !a.is_null() { return Ok(self.full(&f, &a)); }
        let k = self.fresh(&live, stop)?;
        if let Some(i) = k.told.by_number(n) { return Ok(i.clone()); }
        let Some(Place::In { kind, name, .. }) = place else { return Err(format!("There is no number {n} on the page.")) };
        // Drawn anew, it is another thing with the same name.
        if let Ok(Some(i)) = by_name(&k.told.items, &name, Some(&kind)) && plain_name(&i.name) == plain_name(&name) { return self.about(&live, i.clone(), stop); }
        Err(format!("Number {n}{} is no longer there: the page has changed. Look at it again.", if name.is_empty() { String::new() } else { format!(", \"{}\",", plain(&name, 60)) }))
    }
    pub(crate) fn frame(&self, live: &Live, id: &str, serial: u32) -> Option<Frame> { self.top(live, |t| t.frames.iter().find(|f| f.id == id && f.serial == serial && f.world.is_some()).cloned()).flatten() }

    /// What fits in this reading. By name first; then by CSS, or words that are no control but can be pressed all the same.
    fn fits(&self, live: &Live, k: &Known, said: &str, how: &Look, stop: &Stop) -> Vec<Item> {
        let items = &k.told.items;
        let named = |name: &str, inside: Option<&str>| {
            let some;
            let from = match inside { Some(w) => { some = within(items, w); &some } None => items };
            match by_name(from, name, how.kind) { Ok(i) => i.into_iter().cloned().collect(), Err(l) => l.into_iter().cloned().collect::<Vec<_>>() }
        };
        let found = named(said, how.inside);
        if !found.is_empty() { return found; }
        let is_css = is_css(said);
        if how.inside.is_none() && !is_css && let Some((w, name)) = said.rsplit_once(" > ") { let f = named(name, Some(w)); if !f.is_empty() { return f; } }
        let mut paths: Vec<_> = k.paths.iter().collect();
        paths.sort_by_key(|p| p.0);
        for css in [true, false] {
            if css && !is_css { continue; }
            let mut found: Vec<Item> = Vec::new();
            for (_, f) in &paths {
                if let Ok(got) = live.eval(f, &format!("windfall.search({},{css})", js(said)), Duration::from_secs(5), stop) { found.extend(got.list().iter().map(|a| self.full(f, a))); }
            }
            if let Some(kind) = how.kind { found.retain(|i| is_kind(&i.kind, kind)); }
            if let Some(w) = how.inside { let w = plain_name(w); found.retain(|i| plain_name(&i.around).contains(&w)); }
            let mut seen = HashSet::new();
            found.retain(|i| seen.insert(i.n));
            if !found.is_empty() { return found; }
        }
        Vec::new()
    }
    fn search(&self, what: &str, how: &Look, all: bool, stop: &Stop) -> Result<Vec<Item>, String> {
        let said = what.trim();
        if let Some(n) = said.strip_prefix('[').and_then(|s| s.strip_suffix(']')).and_then(|s| s.trim().parse().ok()) { return self.number(n, stop).map(|i| vec![i]); }
        if said.is_empty() { return Err("Say what to look for: a name, or a number in brackets.".into()); }
        let began = Instant::now();
        loop {
            let live = self.live(stop)?;
            let k = self.fresh(&live, stop)?;
            let mut found = self.fits(&live, &k, said, how, stop);
            if stop.is_set() { return Err(STOPPED.into()); }
            if all && !found.is_empty() { return Ok(found); }
            match (how.nth.map(|n| n as usize), found.len()) {
                (Some(n), l) if (1..=l).contains(&n) => return self.about(&live, found.swap_remove(n - 1), stop).map(|i| vec![i]),
                (None, 1) => return self.about(&live, found.swap_remove(0), stop).map(|i| vec![i]),
                (None, l) if l > 1 => return Err(format!("\"{}\" could be {l} things: {}. Say which by number, by what it stands by, or with nth.", plain(said, 60), found.iter().take(6).map(told_with_line).collect::<Vec<_>>().join("; "))),
                _ => {}
            }
            // A page that has long stood still brings nothing by itself.
            let is_busy = self.top(&live, Tab::is_fetching).unwrap_or(false);
            let most = how.patience.unwrap_or(Duration::from_millis(if all { 0 } else if is_busy { 8000 } else { 1500 }));
            if began.elapsed() >= most { return if all { Ok(Vec::new()) } else { Err(none_like(&k.told, said, how, found.len())) }; }
            self.wait_change(&live, &k, (most - began.elapsed()).min(Duration::from_millis(700)), stop)?;
        }
    }
    /// Until something on the page has changed, or the time is over.
    pub(crate) fn wait_change(&self, live: &Arc<Live>, k: &Known, most: Duration, stop: &Stop) -> Result<(), String> {
        let bell = Bell::new();
        let _ears = live.wire.listen(&bell);
        let end = Instant::now() + most;
        let asked: Vec<Asked> = k.changes.iter().take(8).filter_map(|(f, n)| live.ask(f, &format!("windfall.changed({n},{})", most.as_millis()), &bell).ok()).collect();
        // Not over and over for a page that never stands still.
        if !stop.rest(most.min(Duration::from_millis(40))) { return Err(STOPPED.into()); }
        loop {
            let now = Instant::now();
            let is_another = self.top(live, |t| t.target != k.target || t.asks.is_some() || t.serials() != k.serials) != Some(false);
            if stop.is_set() { return Err(STOPPED.into()); }
            if now >= end || is_another || asked.iter().any(|a| a.now().is_some()) { return Ok(()); }
            bell.wait(end - now, stop);
        }
    }

    /// The same with the words around it, for whoever judges it.
    pub(crate) fn about(&self, live: &Live, i: Item, stop: &Stop) -> Result<Item, String> {
        let Some(Place::In { frame, serial, local, .. }) = self.place(i.n) else { return Ok(i) };
        let Some(f) = self.frame(live, &frame, serial) else { return Ok(i) };
        match live.eval(&f, &format!("windfall.about({local})"), Duration::from_secs(3), stop) { Ok(a) if !a.is_null() => Ok(Item { follows: i.follows, level: i.level, ..self.full(&f, &a) }), Err(Fail::Stopped) => Err(STOPPED.into()), _ => Ok(i) }
    }
    pub(crate) fn full(&self, f: &Frame, a: &Json) -> Item {
        let own = self.web().map(|w| lock(&w.private).clone()).unwrap_or_default();
        let e = a.get("item").list();
        let mut i = item(e, &own);
        i.n = lock(&self.p.numbers).give(f, e.get(2).and_then(Json::int).unwrap_or(0), &i);
        i.around = plain(a.get("around").text(), 3000);
        i.sends = a.get("sends").str().filter(|s| !s.is_empty()).map(String::from);
        i
    }
    /// What has the keyboard, for whoever judges a key.
    pub fn focus(&self, stop: &Stop) -> Result<Option<Item>, String> {
        let live = self.live(stop)?;
        let k = self.fresh(&live, stop)?;
        self.focus_in(&live, &k, stop)
    }
    pub(crate) fn focus_in(&self, live: &Live, k: &Known, stop: &Stop) -> Result<Option<Item>, String> {
        let mut path = String::new();
        for _ in 0..6 {
            let Some(f) = k.paths.get(&path) else { return if path.is_empty() { Ok(None) } else { Err("The keyboard is in a part of the page that cannot be read.".into()) } };
            let a = live.eval(f, "windfall.focused()", Duration::from_secs(3), stop)?;
            match a.get("frame").str() { Some(p) if *p != path => path = p.into(), _ if a.has("item") => return Ok(Some(self.full(f, &a))), _ => return Ok(None) }
        }
        Ok(None)
    }

    /// Whether it came (or went, with `gone`) in time: something with that name, or those words anywhere on the page.
    pub fn wait_for(&self, what: &str, gone: bool, most: Duration, stop: &Stop) -> Result<bool, String> {
        let (began, said) = (Instant::now(), plain_name(what));
        if said.is_empty() { return Err("Say what to wait for.".into()); }
        loop {
            let live = self.live(stop)?;
            let k = self.fresh(&live, stop)?;
            let t = &k.told;
            let mut is_there = !matches!(by_name(&t.items, what, None), Ok(None)) || plain_name(&t.text).contains(&said) || plain_name(&t.title).contains(&said);
            if !is_there {
                let code = if is_css(what) { format!("windfall.search({},true).length>0", js(what)) } else { format!("windfall.says({})", js(what)) };
                is_there = k.paths.values().any(|f| live.eval(f, &code, Duration::from_secs(3), stop).is_ok_and(|v| v.is_true()));
            }
            if is_there != gone { return Ok(true); }
            if stop.is_set() { return Err(STOPPED.into()); }
            let Some(left) = most.checked_sub(began.elapsed()).filter(|l| !l.is_zero()) else { return Ok(false) };
            self.wait_change(&live, &k, left.min(Duration::from_secs(1)), stop)?;
        }
    }

    // ---- reading and pictures

    /// The main text as Markdown, without menus and advertisements.
    pub fn text(&self, most: usize, stop: &Stop) -> Result<String, String> {
        let (live, k) = self.current(stop)?;
        let f = k.paths.get("").ok_or("The page cannot be read before its box is answered.")?;
        let j = live.eval(f, "windfall.source(6e6)", Duration::from_secs(10), stop)?;
        Ok(main_text::markdown(j.get("html").text(), j.get("title").text(), j.get("address").text(), most))
    }
    /// As it looks now, or all of it: a JPEG. Never of a private page, and what is secret is dots in it.
    pub fn picture(&self, whole: bool, stop: &Stop) -> Result<Vec<u8>, String> {
        let (live, k) = self.current(stop)?;
        if k.told.asks == Some(Asks::Box) { return Err("The page cannot be seen before its box is answered.".into()); }
        if k.told.items.iter().any(|i| i.n == 0 && i.name == PRIVATE_PART) { return Err("A part of the page is private, so no picture is made of it.".into()); }
        let session = self.top(&live, |t| t.session.clone()).ok_or("The page has closed.")?;
        let mut with = obj! { "format": "jpeg", "quality": 75, "optimizeForSpeed": true };
        if whole {
            let m = live.wire.call("Page.getLayoutMetrics", Json::Null, Some(&session), Duration::from_secs(5), stop)?;
            let size = |p: &str, most: f64| m.at(p).num().unwrap_or(1000.0).clamp(1.0, most);
            with.set("captureBeyondViewport", true).set("clip", obj! { "x": 0, "y": 0, "width": size("cssContentSize.width", 2560.0), "height": size("cssContentSize.height", 12000.0), "scale": 1 });
        }
        // Those that are secret by what they are called are known here only.
        let secret: Vec<(u32, i64)> = k.told.items.iter().filter(|i| i.is_secret).filter_map(|i| match self.place(i.n) { Some(Place::In { serial, local, .. }) => Some((serial, local)), _ => None }).collect();
        let hide = |on: bool| k.paths.values().filter_map(|f| { let its = secret.iter().filter(|s| s.0 == f.serial).map(|s| s.1.to_string()).collect::<Vec<_>>().join(","); live.ask(f, &format!("windfall.hide({on},[{its}])"), &Bell::new()).ok() }).collect::<Vec<_>>();
        // No picture is made before that is done.
        for a in hide(true) { let done = answer(a.wait(Duration::from_secs(2), stop)); if let Err(e) = done { hide(false); return Err(e.into()); } }
        let got = live.wire.call("Page.captureScreenshot", with, Some(&session), Duration::from_secs(15), stop);
        hide(false);
        let b = from_base64(got?.get("data").text());
        if b.is_empty() { Err("The page gave no picture.".into()) } else { Ok(b) }
    }
    /// Where the files are that came from this page.
    pub fn downloads(&self) -> Vec<PathBuf> {
        let Some(l) = lock(&self.p.live).upgrade() else { return Vec::new() };
        let root = self.root();
        let b = lock(&l.book);
        b.files.iter().filter(|f| f.root == root).filter_map(|f| match &f.state { Has::Kept(p) => Some(p.clone()), _ => None }).collect()
    }
    /// Closes it, with the tabs it has opened.
    pub fn close(&self) {
        let live = lock(&self.p.live).upgrade();
        if let Some(l) = live {
            let root = self.root();
            let all: Vec<String> = { let b = lock(&l.book); b.tabs.iter().filter(|t| b.leads_to(t, &root)).map(|t| t.target.clone()).collect() };
            for t in all { l.wire.post("Target.closeTarget", obj! { "targetId": t }, None); }
        }
        self.forget();
        if let Ok(w) = self.web() { w.forget(self); }
    }
}
const PRIVATE_PART: &str = "(There is a part here that is private, and is left out.)";

fn none_like(t: &Told, said: &str, how: &Look, had: usize) -> String {
    if let Some(n) = how.nth && had > 0 { return format!("There are only {had} called \"{}\", and no number {n} of them.", plain(said, 60)); }
    let some = |l: Vec<&Item>| l.iter().map(|i| i.told()).collect::<Vec<_>>().join("; ");
    let of = how.kind.map(|k| format!(" {k}")).unwrap_or_default();
    let head = format!("There is no{of} \"{}\"{} on the page \"{}\".", plain(said, 80), how.inside.map(|w| format!(" by \"{}\"", plain(w, 60))).unwrap_or_default(), plain(&t.title, 60));
    let near = like(&t.items, said);
    if !near.is_empty() { return format!("{head} Like it: {}", some(near)); }
    if let Some(l) = &t.layer { return format!("{head} A layer lies over it, \"{}\", with: {}", plain(l, 60), some(t.items.iter().filter(|i| i.n > 0).take(8).collect())); }
    format!("{head} There is: {}", some(t.items.iter().filter(|i| i.n > 0 && i.in_view && !i.name.is_empty()).take(8).collect()))
}

impl Numbers {
    fn give(&mut self, f: &Frame, local: i64, i: &Item) -> u32 {
        if local <= 0 { return 0; }
        if let Some(n) = self.of.get(&(f.serial, local)) { return *n; }
        self.last += 1;
        self.of.insert((f.serial, local), self.last);
        self.back.insert(self.last, Place::In { frame: f.id.clone(), serial: f.serial, local, kind: i.kind.clone(), name: i.name.clone() });
        // Those of pages long left.
        if self.back.len() > 30_000 { let from = self.last - 20_000; self.back.retain(|n, _| *n > from); self.of.retain(|_, n| *n > from); }
        self.last
    }
}

impl Live {
    pub fn ask(&self, f: &Frame, code: &str, bell: &Arc<Bell>) -> Got<Asked> {
        let world = f.world.ok_or_else(|| Fail::Said("the page is still on its way".into()))?;
        self.wire.ask_on("Runtime.evaluate", obj! { "expression": code, "contextId": world, "returnByValue": true, "awaitPromise": true }, Some(&f.session), bell)
    }
    pub fn eval(&self, f: &Frame, code: &str, most: Duration, stop: &Stop) -> Got { answer(self.ask(f, code, &Bell::new())?.wait(most, stop)) }
}

/// From the row that page.js writes.
fn item(e: &[Json], own: &private::Private) -> Item {
    let at = |i: usize| e.get(i).unwrap_or(&Json::Null);
    let some = |i: usize| at(i).str().filter(|s| !s.is_empty()).map(String::from);
    let flags = at(4).int().unwrap_or(0);
    let has = |b: i64| flags & b != 0;
    let mut i = Item {
        n: 0,
        follows: match at(0).int() { Some(1) => Follows::Space, Some(2) => Follows::Beside, _ => Follows::Line },
        kind: at(1).text().into(), name: at(3).text().into(), value: at(5).str().map(String::from), hint: some(6), address: some(7), wants: some(8),
        choices: at(9).list().iter().skip(1).map(|c| c.text().into()).collect(), count: at(9).list().first().and_then(Json::int).unwrap_or(0).max(0) as usize,
        level: at(10).int().unwrap_or(0).clamp(0, 6) as u8, depth: at(11).int().unwrap_or(0).clamp(0, 50) as u16,
        is_off: has(1), is_secret: has(2), ticked: if has(256) { None } else { has(4).then_some(has(8)) }, open: has(16).then_some(has(32)), in_view: has(64), is_read_only: has(128), has_keyboard: has(512),
        ..Default::default()
    };
    let mut also = |s: &str| i.hint = Some(i.hint.take().map_or(s.into(), |h| format!("{s}; {h}")));
    if has(256) { also("partly on"); }
    if has(1024) && at(5).str().is_some_and(|v| v.trim().is_empty()) { also("needed"); }
    if matches!(i.kind.as_str(), "Field" | "Number" | "Date") && !i.is_secret && private::is_secret_field(&i.name, at(12).text(), own) { i.is_secret = true; }
    if i.is_secret { i.value = None; }
    i
}
/// Gives each the words of its line and the heading it stands under.
fn surround(t: &mut Told) {
    let mut heading = t.layer.clone().filter(|l| l != "without a name").unwrap_or_default();
    for line in t.items.chunk_by_mut(|_, b| b.follows != Follows::Line) {
        if let Some(h) = line.iter().find(|i| i.level > 0) { heading = h.name.clone(); }
        let words = line.iter().filter(|i| !i.name.is_empty()).map(|i| i.name.as_str()).collect::<Vec<_>>().join(" | ");
        let around = cut(&if heading.is_empty() || words.starts_with(&heading) { words } else { format!("{heading}: {words}") }, 200);
        for i in line.iter_mut().filter(|i| i.n > 0) { i.around = around.clone(); }
    }
}
/// Those that stand on a line with these words, else those under a heading with them.
fn within(items: &[Item], words: &str) -> Vec<Item> {
    let said = plain_name(words);
    let has = |s: &str| { let s = plain_name(s); s.match_indices(&said).any(|(i, w)| !s[..i].ends_with(char::is_alphanumeric) && !s[i + w.len()..].starts_with(char::is_alphanumeric)) };
    let (mut beside, mut below, mut under) = (Vec::new(), Vec::new(), None::<u8>);
    for line in items.chunk_by(|_, b| b.follows != Follows::Line) {
        if let Some(h) = line.iter().find(|i| i.level > 0) { if has(&h.name) { under = Some(h.level); } else if under.is_some_and(|u| h.level <= u) { under = None; } }
        if line.iter().any(|i| has(&i.name)) { beside.extend_from_slice(line); } else if under.is_some() { below.extend_from_slice(line); }
    }
    beside.extend(below);
    beside
}
fn told_with_line(i: &Item) -> String { let a = plain(&i.around, 80); if a.is_empty() || a == i.name { i.told() } else { format!("{} (by: {a})", i.told()) } }
/// Whether it can only be meant as CSS: nobody calls a button "#save" or "button[name=q]".
fn is_css(s: &str) -> bool {
    if s.contains('\n') || s.len() > 300 { return false; }
    let word = |t: &str| t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '-');
    let tags = ["div", "ul", "li", "a", "button", "input", "form", "table", "tr", "td", "span", "p", "main", "section", "body"];
    s.strip_prefix(['#', '.']).is_some_and(|r| word(r) && !s.ends_with('.')) || s.contains('[') && s.ends_with(']') && s.contains('=') || s.contains(":nth-") || s.contains(":has(")
        || s.contains(" > ") && s.split(" > ").all(|p| p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "#.-_[]=\"'*".contains(c)) && p.split(['.', '#', '[']).next().is_some_and(|t| tags.contains(&t)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for (a, b) in [("example.com", "https://example.com"), ("localhost:80/x", "http://localhost:80/x"), (" http://a.b/c ", "http://a.b/c"), ("a.example:8080", "https://a.example:8080"), ("file:///C:/x/a.HTML", "file:///C:/x/a.HTML")] { assert_eq!(address_of(a).as_deref(), Ok(b)); }
        for a in ["", "two words", "javascript:alert(1)", "file:///C:/x.exe", "chrome://settings", "http://", "about:blank", "data:text/html,x", "edge://flags"] { assert!(address_of(a).is_err(), "{a}"); }
    }
    #[test]
    fn css_is_told_from_names() {
        for s in ["#save", ".btn.primary", "button[name=q]", "li:nth-child(2)", "ul > li", "div.a > a"] { assert!(is_css(s), "{s}"); }
        for s in ["Save", "File > Export", "#1", ".5 mg", "No. 5", "...", "[12]", "a > B", "Price (kr)", "#", "å"] { assert!(!is_css(s), "{s}"); }
    }
    #[test]
    fn what_stands_by_something() {
        let it = |n: u32, name: &str, follows: Follows, level: u8| Item { n, name: name.into(), kind: if n == 0 { "Text".into() } else { "Button".into() }, follows, level, ..Default::default() };
        let mut t = Told { items: vec![it(0, "Milk", Follows::Line, 0), it(1, "Remove", Follows::Beside, 0), it(0, "Bread", Follows::Line, 0), it(2, "Remove", Follows::Beside, 0), it(0, "Order", Follows::Line, 2), it(3, "Remove", Follows::Line, 0)], ..Default::default() };
        surround(&mut t);
        assert_eq!((t.items[1].around.as_str(), t.items[5].around.as_str()), ("Milk | Remove", "Order: Remove"));
        let of = |w: &str| by_name(&within(&t.items, w), "Remove", None).ok().flatten().map(|i| i.n);
        assert_eq!((of("Bread"), of("Order"), of("Brea"), of("milk")), (Some(2), Some(3), None, Some(1)));
    }
}
