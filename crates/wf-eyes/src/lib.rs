//! Seeing: which windows there are, what is in them, what they look like, and that something has changed.
//!
//! Nothing here changes anything on the computer, brings a window forward or takes the keyboard. Every question to another program is put by
//! a thread that can be left behind, so a program that does not answer costs the time that was given and no more.
mod ask;
mod bounded;
mod camera;
mod canvas;
mod gather;
mod picture;
mod private;
mod read;
mod text;
mod told;
mod tree;
mod types;
mod uia;
mod watch;
mod win;
mod words;
pub use private::is_secret_label;
pub use types::*;
pub use watch::Watch;

use ask::{Askers, Late, lock};
use private::Shield;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::UI::Accessibility::*;

/// Set by the measuring program and the tests: then each part says how long it took.
fn is_trial() -> bool { static TRIAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *TRIAL.get_or_init(|| std::env::var_os("WF_EYES_TIMES").is_some()) }

/// A picture out of a file, as an assistant can be shown it: the file itself when that will do, else a JPEG that is upright and with its longest side at most this long. None: Windows cannot open it.
pub fn picture_of(file: &[u8], longest: u32) -> Option<Vec<u8>> {
    static COM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    COM.get_or_init(|| unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.is_ok());
    let (c, is_changed) = canvas::Canvas::of_file(file, longest).ok()?;
    let is_known = matches!(file, [0x89, b'P', b'N', b'G', ..] | [0xFF, 0xD8, 0xFF, ..] | [b'G', b'I', b'F', b'8', ..]) || file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP");
    if is_known && !is_changed && file.len() < 1_500_000 { return Some(file.to_vec()); }
    c.packed(Some(82)).ok()
}

/// One for the whole program. Cheap to clone.
#[derive(Clone)]
pub struct Eyes { inner: Arc<Inner> }
#[derive(Default)]
struct Inner {
    askers: Askers, programs: Mutex<win::Programs>, shield: Mutex<Arc<Shield>>, own: Mutex<Arc<HashSet<WinId>>>, numbers: Mutex<Option<tree::Numbers>>, in_vain: read::InVain, cameras: Mutex<camera::Cameras>, ear: Arc<watch::Ear>,
    /// The last reading, and somebody who has watched that window since before it was read.
    last: Mutex<Option<Arc<Scene>>>, standing: Mutex<Option<Arc<Watch>>>, times: Mutex<Vec<(String, f64)>>, is_getting_ready: std::sync::atomic::AtomicBool, looked: Arc<Mutex<std::collections::HashMap<WinId, picture::Looked>>>,
}
/// Those made of Chrome whose title says nothing of it. Edge's does.
const CHROMES: &[&str] = &["chrome", "chromium", "brave", "vivaldi", "opera"];
/// The most that is read of one window. A person sees some hundred things at once.
const MOST: usize = 1500;
/// So long may one control take to say how it is.
const ONE: Duration = Duration::from_millis(400);
/// A reading is not used again when it is older, even if nothing was heard: some programs do not tell when they change.
const STILL_TRUE: Duration = Duration::from_secs(4);

impl Eyes {
    pub fn open(private: Private) -> Eyes {
        // For as long as the program runs: what comes from UI Automation may then be used and let go of on every thread.
        let _ = windows::core::init_mta();
        let e = Eyes { inner: Arc::default() };
        e.set_private(private);
        *lock(&e.inner.numbers) = Some(tree::Numbers::new());
        e.inner.askers.warm(2);
        e
    }
    /// When the person changes what must not be seen.
    pub fn set_private(&self, p: Private) { *lock(&self.inner.shield) = Arc::new(Shield::new(&p)); *lock(&self.inner.last) = None; lock(&self.inner.looked).clear(); }
    /// Windfall's own windows, in whichever process: they are never told of, and nothing of ours is in a picture.
    pub fn set_own(&self, windows: Vec<WinId>) { *lock(&self.inner.own) = Arc::new(windows.into_iter().collect()); }

    /// Whether a program or a file that is only named is one nobody may see.
    pub fn is_private_name(&self, name: &str) -> bool { self.shield().hides_name(name) }

    fn shield(&self) -> Arc<Shield> { lock(&self.inner.shield).clone() }
    fn desk<T>(&self, f: impl FnOnce(&mut win::Desk) -> T) -> T { let (shield, own) = (self.shield(), lock(&self.inner.own).clone()); let _p = win::Pixels::real(); f(&mut win::Desk { programs: &mut lock(&self.inner.programs), shield: &shield, own: &own }) }
    fn is_own_window(&self, id: WinId) -> bool { let h = win::root(win::hwnd(id)); self.desk(|d| d.is_own(h)) }
    fn is_window_for_people(&self, id: WinId) -> bool { self.desk(|d| d.counts(win::hwnd(id))) }

    // ---- windows

    /// Those a person would say are open, the front one first and then in the order they lie. Windfall's own are never among them.
    pub fn windows(&self) -> Vec<Window> { let mut v = self.desk(|d| d.windows()); for w in &mut v { self.know(w); } v }
    pub fn front(&self) -> Option<Window> { self.desk(|d| { let f = d.front_handle()?; d.window(f, Some(f)) }).map(|mut w| { self.know(&mut w); w }) }
    /// What lies on the desktop: no window to a person, so it is never among them, but there are things in it to find and point at.
    pub fn desktop(&self) -> Option<Window> { if self.shut_out().is_some() { return None; } self.desk(|d| d.window(win::desktop()?, None)) }
    /// The title of a private window of Chrome does not say that it is one. It is asked once, for it stays what it is.
    fn know(&self, w: &mut Window) {
        if w.is_private || w.is_stuck || !CHROMES.contains(&w.app.as_str()) || w.owner.is_some() || lock(&self.inner.programs).asked.contains(&w.id) { return; }
        let id = w.id;
        let Ok(is) = self.inner.askers.ask(win::thread(win::hwnd(id)).1, ONE, &Stop::new(), move |u| is_private_by_name(u, id)) else { return };
        if is { self.hide_page(w, true); w.is_private = true; return; }
        let mut p = lock(&self.inner.programs);
        if p.asked.len() > 200 { p.asked.clear(); }
        p.asked.insert(id);
    }
    /// None when it is gone.
    pub fn window(&self, id: WinId) -> Option<Window> { self.desk(|d| { let f = d.front_handle(); d.window(win::hwnd(id), f) }).map(|mut w| { self.know(&mut w); w }) }
    /// What stands in front when no ordinary window does: a permission question of Windows', the lock screen.
    pub fn shut_out(&self) -> Option<ShutOut> { if self.is_on_screen() { win::shut_out() } else { None } }
    /// Whether this is the desktop the person sees, and not one of our own that nobody does.
    fn is_on_screen(&self) -> bool { win::desktop_name().eq_ignore_ascii_case("Default") }

    // ---- what is in them

    /// The window, when it may be looked into.
    fn may_look(&self, id: WinId) -> Result<Window, Blind> {
        if let Some(s) = self.shut_out() { return Err(Blind::ShutOut(s)); }
        let w = self.window(id).ok_or(Blind::Gone)?;
        if w.is_private { return Err(Blind::Private); }
        if w.is_out_of_reach { return Err(Blind::OutOfReach); }
        if w.is_stuck { return Err(Blind::Stuck); }
        Ok(w)
    }
    /// Reads a window: its controls, those of menus and lists lying over it, and its text. Comes back when it is read or when `patience` is
    /// over, with what there was by then ([`Scene::whole`]). Controls that were there before keep their numbers.
    pub fn scene(&self, id: WinId, patience: Duration, stop: &Stop) -> Result<Arc<Scene>, Blind> {
        let (from, _p) = (Instant::now(), win::Pixels::real());
        let w = self.may_look(id)?;
        self.stand_by(w.id);
        let at = Instant::now();
        let host = win::thread(win::hwnd(w.id)).1;
        let popups: Vec<WinId> = self.desk(|d| { let v = d.popups(win::hwnd(w.id)); v.into_iter().filter(|p| !d.is_private(*p, 8)).map(win::id_of).collect() });
        let basket = Arc::new(gather::Basket::default());
        let focus = self.inner.askers.put(host, move |u| focused(u, id, &u.kind().ok()?).and_then(|e| uia::mark_of(&e)));
        let job = {
            let (basket, stop, shield, in_vain, id) = (basket.clone(), stop.clone(), self.shield(), self.inner.in_vain.clone(), w.id);
            self.inner.askers.put(host, move |u| read::read(u, id, &popups, &basket, &gather::Limits { until: at + patience, all: MOST, stop }, &shield, (&in_vain, read::FOR_PAGE)))
        }.ok_or(Blind::Stuck)?;
        // Three parts of a hundred are kept back for making something of what has come.
        let whole = match job.wait((patience * 97 / 100).saturating_sub(from.elapsed()), stop) {
            Ok(Ok(whole)) => whole,
            Ok(Err(e)) => {
                if !win::is_window(win::hwnd(w.id)) { return Err(Blind::Gone); }
                if lock(&basket.nodes).is_empty() { *lock(&self.inner.times) = std::mem::take(&mut *lock(&basket.times)); return Err(if read::is_late(&e) { Blind::Stuck } else { Blind::Failed(format!("{:#010x}", e.code().0)) }); }
                false
            }
            Err(Late::Stopped) => return Err(Blind::Stopped),
            Err(Late::TimeOver | Late::Busy) => { if lock(&basket.nodes).is_empty() { return Err(Blind::Stuck); } false }
        };
        let read = at.elapsed();
        let focus = focus.and_then(|f| f.wait(Duration::from_millis(30), stop).ok().flatten());
        let with_focus = at.elapsed();
        let nodes = std::mem::take(&mut *lock(&basket.nodes));
        // It may have become another while it was read: the page of a bank, say.
        let w = self.may_look(w.id)?;
        let shield = self.shield();
        if read::is_private_page(&nodes, &shield) { self.hide_page(&w, read::is_private_window(&nodes)); return Err(Blind::Private); }
        let many = nodes.len();
        let before = Instant::now();
        let mut got = read::make(nodes, w.id, &w.title, &shield, (focus, true));
        let made = before.elapsed();
        // What only that tells which stands beside it was read with all it holds. That lies nowhere in our memory.
        if !got.bare.is_empty() {
            let these = std::mem::take(&mut got.bare);
            let new = self.inner.askers.ask(host, ONE.min(patience.saturating_sub(from.elapsed())), stop, move |u| these.iter().map(|(i, e)| (*i, without_value(u, e))).collect::<Vec<_>>());
            for (i, e) in new.unwrap_or_default() { if let Some(c) = got.all.controls.get_mut(i) { c.element = e; } }
        }
        lock(&self.inner.numbers).get_or_insert_with(tree::Numbers::new).give(&mut got.all.controls, &got.all.marks);
        for (s, own) in got.all.scrollers.iter_mut().zip(&got.all.owners) { if let Some(c) = own.and_then(|o| got.all.controls.get(o)) { s.control = c.clone(); } }
        // It draws everything itself and tells of nothing. Then what can be read in its picture is told instead.
        if whole && w.size != Size::Minimised && words::is_silent(&got.all.controls, w.id) {
            let before = Instant::now();
            let black: Vec<Rect> = got.all.controls.iter().filter(|c| c.state.is_secret).map(|c| c.rect).collect();
            match self.words_in_window(&w, &black, patience.saturating_sub(from.elapsed()), stop) { Ok(mut more) => { more.retain(|m| !got.all.controls.iter().any(|c| tree::is_used(c.kind) && c.rect.has(m.rect.middle().0, m.rect.middle().1))); got.all.controls.append(&mut more); } Err(Blind::Stopped) => return Err(Blind::Stopped), Err(_) => {} }
            if is_trial() { lock(&basket.times).push(("read in its picture".into(), before.elapsed().as_secs_f64() * 1000.0)); }
        }
        // Of a program that has taken a browser into its window nobody can say that a page will come.
        let is_to_come = got.all.page.is_none() && read::pages(w.id) == read::Pages::Is;
        let mut page = got.all.page.or_else(|| is_to_come.then(Page::to_come));
        // A program that has only just begun has a window before there is anything in it, and so has a page. What goes on having nothing in it is meant to.
        let is_empty = got.all.controls.is_empty() && w.size != Size::Minimised || page.as_ref().is_some_and(|p| !p.is_there);
        let is_settled = { let mut v = lock(&self.inner.in_vain); if is_empty { v.since(w.id, &w.title).elapsed() > read::FOR_TEXT } else { v.came(w.id); true } };
        let whole = whole && is_settled;
        if whole && is_to_come { page = None; }
        if whole && let Some(p) = &mut page { p.is_there = true; }
        let s = Arc::new(Scene { window: w, controls: got.all.controls, scrollers: got.all.scrollers, page, whole: whole && !got.all.is_cut, address: got.address, at, took: from.elapsed() });
        *lock(&self.inner.last) = Some(s.clone());
        // A picture of the whole screen need not ask it again.
        if s.whole { picture::Looked { at, rect: s.window.rect, title: s.window.title.clone(), secrets: picture::secret_places(&s) }.keep(s.window.id, &self.inner.looked); }
        self.film(s.window.id);
        if is_trial() { let mut t = std::mem::take(&mut *lock(&basket.times)); t.push((format!("read, {many} things"), read.as_secs_f64() * 1000.0)); t.push(("with the keyboard found".into(), with_focus.as_secs_f64() * 1000.0)); t.push(("made of it".into(), made.as_secs_f64() * 1000.0)); t.push((format!("in all, {} told of", s.controls.len()), from.elapsed().as_secs_f64() * 1000.0)); *lock(&self.inner.times) = t; }
        Ok(s)
    }
    /// Its title does not say that it is a bank's, and its address does. From now on it is private for as long as it has that title.
    /// A window that says itself that it is a private one stays so, whatever page comes into it: then it is kept without a title.
    pub(crate) fn hide_page(&self, w: &Window, is_all: bool) { let mut p = lock(&self.inner.programs); if p.private_pages.len() > 50 { p.private_pages.clear(); } p.private_pages.insert(w.id, if is_all { String::new() } else { w.title.clone() }); }
    /// Whether the page in that window has been read and may be seen, or it has none. Else whoever is asked for a part of it looks for its address first.
    /// Many pages are called the same, "Sign in" for one, and a bank's may come after another in the same window: a reading counts only while it is still true.
    fn is_page_known(&self, window: WinId) -> bool {
        let Some(s) = lock(&self.inner.last).clone() else { return false };
        s.window.id == window && s.whole && s.page.as_ref().is_some_and(|p| p.is_there) && s.at.elapsed() < STILL_TRUE && s.window.title == win::title(win::hwnd(window)) && self.is_still(&s)
    }
    /// What one that is asked for by itself does not say, and the last reading of its window knows: what stands beside it, and that it is a secret.
    fn as_told(&self, c: &mut Control) {
        // By itself a cell looks like a row.
        let kind = if c.kind == Kind::Row { Kind::Cell } else { c.kind };
        if !c.name.is_empty() || !(tree::is_field(kind) || kind == Kind::Cell) { return; }
        let Some(s) = lock(&self.inner.last).clone() else { return };
        let Some(o) = s.controls.iter().find(|o| o.window == c.window && o.kind == kind && (o.n == c.n && c.n > 0 || o.rect == c.rect)) else { return };
        if s.at.elapsed() < STILL_TRUE && s.window.title == win::title(win::hwnd(s.window.id)) && self.is_still(&s) { c.name = o.name.clone(); }
        // It may be another one by now that lies in the same place. Rather too little is told than too much.
        if o.state.is_secret { (c.state.is_secret, c.value, c.range) = (true, None, None); self.forget(c); }
    }
    /// It was asked for with all it holds before it was known to be a secret. It is asked for again without that, and what does not answer is not kept.
    fn forget(&self, c: &mut Control) {
        let Some(e) = c.element.take() else { return };
        c.element = self.inner.askers.ask(win::thread(win::hwnd(c.window)).1, ONE, &Stop::new(), move |u| without_value(u, &e)).ok().flatten();
    }
    /// Has somebody watch that window from now on, unless somebody does already.
    fn stand_by(&self, id: WinId) {
        if lock(&self.inner.standing).as_ref().is_some_and(|w| w.of() == Some(id)) { return; }
        let new = Arc::new(Watch::new(self, Some(id), false));
        let old = lock(&self.inner.standing).replace(new);
        drop(old);
    }
    /// The last reading of the front window if nothing has changed in it since, at once.
    pub fn known(&self) -> Option<Arc<Scene>> {
        let s = lock(&self.inner.last).clone()?;
        if s.at.elapsed() > STILL_TRUE || !s.whole { return None; }
        let w = self.front()?;
        if w.id != s.window.id || w.title != s.window.title || w.is_private { return None; }
        // One that tells nothing does not tell of a change either. Only its film would show it.
        if s.controls.iter().any(|c| &*c.made_by == words::PICTURE) && lock(&self.inner.cameras).size(w.id).is_none() { return None; }
        self.is_still(&s).then_some(s)
    }
    /// Nothing has been heard of a change in that window since it was read.
    fn is_still(&self, s: &Scene) -> bool { lock(&self.inner.standing).clone().is_some_and(|k| k.of() == Some(s.window.id) && k.is_still_since(s.at)) }
    /// Starts reading the front window beside, so that it is ready when it is asked for. Called when the person begins to speak or write.
    pub fn get_ready(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        if self.known().is_some() || self.inner.is_getting_ready.swap(true, Relaxed) { return; }
        let me = self.clone();
        let began = std::thread::Builder::new().name("eyes-ready".into()).spawn(move || { if let Some(w) = me.front() && !w.is_private { let _ = me.scene(w.id, Duration::from_millis(2500), &Stop::new()); } me.inner.is_getting_ready.store(false, Relaxed); });
        if began.is_err() { self.inner.is_getting_ready.store(false, Relaxed); }
    }
    /// The same control as it is now. None when it is gone, or when its program does not answer.
    pub fn again(&self, c: &Control) -> Option<Control> {
        let top = win::root(win::hwnd(c.window));
        if c.window != 0 && (!win::is_window(top) || self.desk(|d| d.is_private(top, 8))) { return None; }
        // A menu or a list that was closed is often only hidden, and goes on answering.
        if c.window != 0 && (!win::is_visible(top) || win::is_cloaked(top) && !win::has_caption(top)) { return None; }
        if &*c.made_by == words::PICTURE { return self.words_again(c); }
        let e = c.element.clone()?;
        let (secret, shield) = (c.state.is_secret, self.shield());
        let (window, made_by) = (c.window, c.made_by.clone());
        let (kind, had_name) = (c.kind, !c.name.is_empty());
        let (mut new, mark) = self.inner.askers.ask(win::thread(top).1, ONE, &Stop::new(), move |u| {
            let e = unsafe { e.of().BuildUpdatedCache(&if secret { u.without_value() } else { u.whole() }.ok()?) }.ok()?;
            let mut new = alone(u, &e, window, &made_by, &shield, secret)?;
            if had_name && tree::is_called_by_its_words(kind, &new.name) { let words = read::words_on(u, &e, window); if !words.is_empty() || tree::is_type_name(&new.name) { new.name = words; } }
            Some((new, uia::mark_of(&e)))
        }).ok().flatten()?;
        // Closed panels go on answering for a while, with no place and no name.
        if new.rect.is_empty() && new.name.is_empty() && !new.state.is_out_of_sight && !c.rect.is_empty() { return None; }
        // A field is called what stands beside it, and that is not asked for here. All else is called what it is called now.
        if new.name.is_empty() && (tree::is_field(c.kind) || matches!(c.kind, Kind::Tick | Kind::Radio | Kind::Switch)) { new.name = c.name.clone(); }
        if c.kind == Kind::Cell || c.kind == Kind::Row && matches!(new.kind, Kind::Other | Kind::Group | Kind::Pane) { new.kind = c.kind; }
        // What was a secret stays one: that may have been known only from what stands beside it.
        if secret || (tree::is_field(new.kind) || new.kind == Kind::Cell) && self.shield().hides_field(&new.name, "") { (new.state.is_secret, new.value, new.range) = (true, None, None); if !secret { self.forget(&mut new); } }
        (new.n, new.depth, new.parent, new.count) = (c.n, c.depth, c.parent, new.count.or(c.count));
        // Lists use the same line for another thing when they are scrolled. That one is another, and has its own number.
        if tree::is_item(new.kind) && new.name != c.name { new.n = lock(&self.inner.numbers).get_or_insert_with(tree::Numbers::new).one(&new, mark); }
        if new.element.is_none() && (secret || !new.state.is_secret) { new.element = c.element.clone(); }
        Some(new)
    }
    /// What a click there would meet, however small it is.
    pub fn at(&self, x: i32, y: i32) -> Option<Control> {
        let top = self.desk(|d| win::all().into_iter().find(|h| win::is_visible(*h) && !win::is_cloaked(*h) && !d.is_own(*h) && !win::ex_style(*h).contains(windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT) && win::rect(*h).has(x, y)))?;
        if self.desk(|d| d.is_private(top, 8)) { return None; }
        let (_, pid) = win::thread(top);
        let shield = self.shield();
        let id = win::id_of(top);
        let is_known = self.is_page_known(id);
        let (mut c, mark) = self.inner.askers.ask(pid, ONE, &Stop::new(), move |u| {
            let ui = u.ui().ok()?;
            let e = unsafe { ui.ElementFromPointBuildCache(windows::Win32::Foundation::POINT { x, y }, &u.whole().ok()?) }.ok().filter(|e| belongs(u, e, id));
            // Windows sometimes answers with the desktop, or with what lies behind. Then the window that is there is looked through itself.
            let e = match e { Some(e) => e, None => within(u, id, x, y)? };
            if !is_known && is_in_private_page(u, &e, id, &shield) { return None; }
            let e = in_real_pixels(u, used(u, &e, x, y).unwrap_or(e), id);
            let c = alone(u, &e, id, &"".into(), &shield, false)?;
            Some((c, uia::mark_of(&e)))
        }).ok().flatten()?;
        // Only a box, or nothing at all. The last reading may know what is seen there.
        if !tree::is_used(c.kind) || matches!(c.kind, Kind::Pane | Kind::Other | Kind::Document) {
            let last = lock(&self.inner.last).clone().filter(|s| s.window.id == id && (s.at.elapsed() < STILL_TRUE || self.is_still(s)));
            if let Some(o) = last.iter().flat_map(|s| s.controls.iter()).filter(|o| o.n > 0 && !o.state.is_out_of_sight && !tree::is_list(o.kind) && o.rect.has(x, y)).min_by_key(|o| o.rect.w as i64 * o.rect.h as i64) { return Some(o.clone()); }
        }
        c.n = lock(&self.inner.numbers).get_or_insert_with(tree::Numbers::new).one(&c, mark);
        self.as_told(&mut c);
        // The model knows it under another number when the reading has told of it and what lies in it as one thing.
        let last = lock(&self.inner.last).clone().filter(|s| s.window.id == id && s.by_number(c.n).is_none());
        if let Some(o) = last.iter().flat_map(|s| s.controls.iter()).find(|o| o.n > 0 && o.name == c.name && !o.name.is_empty() && !tree::is_list(o.kind) && o.rect.has(x, y) && o.rect.has(c.rect.middle().0, c.rect.middle().1)) { c.n = o.n; }
        Some(c)
    }
    /// The one that has the keyboard.
    pub fn focus(&self) -> Option<Control> {
        let front = self.desk(|d| d.front_handle())?;
        if self.desk(|d| d.is_private(front, 8)) { return None; }
        let shield = self.shield();
        let id = win::id_of(front);
        let is_known = self.is_page_known(id);
        let (mut c, mark) = self.inner.askers.ask(win::thread(front).1, ONE, &Stop::new(), move |u| { let e = focused(u, id, &u.whole().ok()?)?; if !is_known && is_in_private_page(u, &e, id, &shield) { return None; } let e = in_real_pixels(u, e, id); let c = alone(u, &e, id, &"".into(), &shield, false)?; Some((c, uia::mark_of(&e))) }).ok().flatten()?;
        c.state.has_keyboard = true;
        c.n = lock(&self.inner.numbers).get_or_insert_with(tree::Numbers::new).one(&c, mark);
        self.as_told(&mut c);
        Some(c)
    }

    // ---- changes

    /// Begins to watch before something is done, so that what it causes is not missed.
    pub fn watch(&self, id: Option<WinId>) -> Watch { Watch::new(self, id, true) }
    /// Opens a session for its picture, beside, when there is none. Not while it is read: on a computer without a graphics card both would take twice as long.
    fn film(&self, id: WinId) {
        if !self.is_on_screen() || self.inner.cameras.try_lock().is_ok_and(|mut c| c.keep(id)) { return; }
        let all = Arc::downgrade(&self.inner);
        drop(self.inner.askers.put(0, move |_| if let Some(i) = all.upgrade() { lock(&i.cameras).get_ready(id); }));
    }

    /// How long each part of the last reading took. For measuring only.
    #[doc(hidden)]
    pub fn times(&self) -> Vec<(String, f64)> { std::mem::take(&mut *lock(&self.inner.times)) }
}
pub(crate) fn host_of(address: &str) -> Option<&str> { let rest = address.split_once("://").map_or(address, |a| a.1); rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next().filter(|h| !h.is_empty()) }

/// The one with the keyboard. On a desktop that nobody looks at Windows names none, and the window's own thread knows.
fn focused(u: &uia::Uia, front: WinId, ask: &IUIAutomationCacheRequest) -> Option<IUIAutomationElement> {
    let ui = u.ui().ok()?;
    if let Ok(e) = unsafe { ui.GetFocusedElementBuildCache(ask) } && uia::number(&e, UIA_ControlTypePropertyId) != Some(UIA_PaneControlTypeId.0) { return Some(e); }
    unsafe { ui.ElementFromHandleBuildCache(win::has_focus(win::hwnd(front))?, ask) }.ok()
}
/// Whether it lies in a page whose address is one nobody may see.
fn is_in_private_page(u: &uia::Uia, e: &IUIAutomationElement, window: WinId, shield: &Shield) -> bool {
    if !uia::is_web(e) { return false; }
    if is_private_by_name(u, window) { return true; }
    let (Ok(w), Ok(some)) = (u.ui().and_then(|ui| unsafe { ui.RawViewWalker() }), u.above()) else { return false };
    // What came with a whole window does not say what it is, and what was asked for without its value not which address it has.
    let is_told = uia::number(e, UIA_ControlTypePropertyId).is_some_and(|k| k != UIA_DocumentControlTypeId.0);
    let mut at = if is_told { e.clone() } else { unsafe { e.BuildUpdatedCache(&some) }.unwrap_or_else(|_| e.clone()) };
    for _ in 0..60 {
        if uia::number(&at, UIA_ControlTypePropertyId) == Some(UIA_DocumentControlTypeId.0) && let Some(a) = uia::words(&at, UIA_ValueValuePropertyId, 300).filter(|a| a.contains("://")) && host_of(&a).is_some_and(|h| shield.hides_window("", h)) { return true; }
        match unsafe { w.GetParentElementBuildCache(&at, &some) } { Ok(p) => at = p, Err(_) => return false }
    }
    false
}
/// The window itself says so, or the frame right inside of it, whatever page it shows.
fn is_private_by_name(u: &uia::Uia, window: WinId) -> bool {
    let says = |e: &IUIAutomationElement| unsafe { e.CurrentName() }.is_ok_and(|n| private::is_private_window(&String::from_utf16_lossy(&n)));
    // SAFETY: Windows looks the handle up, and one that is gone gives an error.
    u.ui().and_then(|ui| unsafe {
        let w = ui.ElementFromHandle(win::hwnd(window))?;
        if says(&w) { return Ok(true); }
        let inside = w.FindAll(TreeScope_Children, &ui.CreateTrueCondition()?)?;
        Ok((0..inside.Length()?.min(20)).any(|i| inside.GetElement(i).is_ok_and(|e| says(&e))))
    }).unwrap_or(false)
}
/// One control that is told of by itself. When it turns out that nobody may know what it holds, it is asked for again without that.
fn alone(u: &uia::Uia, e: &IUIAutomationElement, window: WinId, made_by: &Arc<str>, shield: &Shield, is_guarded: bool) -> Option<Control> {
    let mut c = uia::control(e, if is_guarded { uia::WITHOUT_VALUE } else { uia::ALL }, None, None, window, made_by, &mut Default::default());
    read::cover(&mut c, shield, is_guarded);
    // By itself a cell looks like a row, whose name is no label. What it holds is not told, and that is all.
    if c.kind == Kind::Row && c.value.is_some() && shield.hides_field(&c.name, &c.auto_id) { c.value = None; }
    if c.state.is_secret && !is_guarded { c.element = without_value(u, &Element(e.clone())); }
    Some(c)
}
fn without_value(u: &uia::Uia, e: &Element) -> Option<Element> { u.without_value().and_then(|r| unsafe { e.of().BuildUpdatedCache(&r) }).ok().map(Element) }
/// The words on a button are told of instead of the button. What is wanted is what the click would do something to.
fn used(u: &uia::Uia, e: &IUIAutomationElement, x: i32, y: i32) -> Option<IUIAutomationElement> {
    let kind = |e: &IUIAutomationElement| uia::kind_of(uia::number(e, UIA_ControlTypePropertyId).unwrap_or(0));
    if !matches!(kind(e), Kind::Text | Kind::Picture | Kind::Group) { return None; }
    let (w, whole) = (unsafe { u.ui().ok()?.RawViewWalker() }.ok()?, u.whole().ok()?);
    let mut at = e.clone();
    for _ in 0..4 {
        at = unsafe { w.GetParentElementBuildCache(&at, &whole) }.ok()?;
        let k = kind(&at);
        if matches!(k, Kind::Pane | Kind::Window | Kind::Document | Kind::Other) || tree::is_list(k) { return None; }
        if tree::is_used(k) { return win::from_rect(&unsafe { at.CurrentBoundingRectangle() }.ok()?).has(x, y).then_some(at); }
    }
    None
}
/// What is met at a point is given with its place in the program's own pixels, and what is asked for again in real ones.
fn in_real_pixels(u: &uia::Uia, e: IUIAutomationElement, window: WinId) -> IUIAutomationElement { if win::small_pixels(window).is_none() { return e; } u.whole().and_then(|w| unsafe { e.BuildUpdatedCache(&w) }).unwrap_or(e) }
/// Whether it is in this window, seen from the window it says it is in.
fn belongs(u: &uia::Uia, e: &IUIAutomationElement, window: WinId) -> bool {
    let Ok(w) = u.ui().and_then(|ui| unsafe { ui.RawViewWalker() }) else { return false };
    let mut at = e.clone();
    for _ in 0..40 {
        let h = unsafe { at.CurrentNativeWindowHandle() }.unwrap_or_default();
        if !h.is_invalid() { let r = win::id_of(win::root(h)); return r == window; }
        match unsafe { w.GetParentElement(&at) } { Ok(p) => at = p, Err(_) => return false }
    }
    false
}
/// The innermost thing at that place, found by reading the window.
fn within(u: &uia::Uia, window: WinId, x: i32, y: i32) -> Option<IUIAutomationElement> {
    let b = gather::Basket::default();
    let _ = gather::gather(u, win::hwnd(window), &b, &gather::Limits { until: Instant::now() + ONE, all: MOST, stop: Stop::new() });
    let nodes = std::mem::take(&mut *lock(&b.nodes));
    nodes.into_iter().filter(|n| n.looked_at && !n.hidden).filter_map(|n| { let r = n.rect()?; r.has(x, y).then_some((r.w as i64 * r.h as i64, n.element)) }).min_by_key(|n| n.0).map(|n| n.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::control;
    /// Of a window that is not there: nothing on the screen is asked.
    fn read_at(at: Instant, controls: Vec<Control>) -> Arc<Scene> {
        let window = Window { id: 0, title: String::new(), app: String::new(), app_name: String::new(), pid: 0, thread: 0, class: String::new(), rect: Rect::default(), size: Size::Usual, is_front: false, owner: None, is_private: false, is_out_of_reach: false, is_stuck: false, is_full_screen: false };
        Arc::new(Scene { window, controls, scrollers: Vec::new(), page: Some(Page { is_there: true, ..Page::to_come() }), whole: true, address: None, at, took: Duration::ZERO })
    }
    #[test]
    fn a_page_is_only_known_while_its_reading_is_true() {
        let e = Eyes::open(Private::default());
        // Called the same as then, and long ago; and just now, with nobody who would have heard of a change.
        for ago in [STILL_TRUE * 2, Duration::ZERO] { *lock(&e.inner.last) = Some(read_at(Instant::now() - ago, Vec::new())); assert!(!e.is_page_known(0), "read {ago:?} ago"); }
    }
    #[test]
    fn a_cell_that_was_a_secret_does_not_say_what_it_holds() {
        let e = Eyes::open(Private::default());
        let mut told = control(Kind::Cell, "Password", (10, 10, 80, 20));
        (told.window, told.state.is_secret) = (0, true);
        *lock(&e.inner.last) = Some(read_at(Instant::now(), vec![told.clone()]));
        for kind in [Kind::Cell, Kind::Row] {
            let mut c = Control { kind, name: String::new(), value: Some("hunter2".into()), state: State::default(), ..told.clone() };
            e.as_told(&mut c);
            assert!(c.state.is_secret && c.value.is_none(), "{c:?}");
        }
    }
}
