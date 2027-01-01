//! A browser of Windfall's own, in the background: the one that is on the computer (Edge or Chrome), without a window, with a profile of its own.
//! The person goes on with what they do. When something has to be signed in to, the page is shown to them, and nobody else.
//!
//! It is spoken to over two pipes that nobody else can reach, never over a port. It belongs to the process that started it and ends with it,
//! whatever happens. Nothing is started before a page is opened. Everything here may be used from several threads at once, and every page
//! goes its own way.
mod act;
mod html;
mod main_text;
mod page;
mod private;
mod start;
mod tabs;
mod told;
mod wire;

pub use act::{Click, Done};
pub use main_text::read;
pub use page::{Look, Page};
pub use private::Private;
pub use told::{Asks, Follows, Item, Told};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};
use tabs::Book;
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::{arr, obj};
use wire::{Fail, Wire, lock};

/// One for the whole worker. Cheap to clone.
#[derive(Clone)]
pub struct Web { w: Arc<Inner> }
pub(crate) struct Inner {
    profile: PathBuf,
    live: Mutex<Option<Arc<Live>>>,
    /// The window the person signs in in, while it is open. Nobody else gets the profile meanwhile.
    shown: Mutex<Option<(start::Running, start::Hold)>>,
    pages: Mutex<Vec<Page>>,
    used: Mutex<Instant>,
    pub private: Mutex<Private>,
    fetched_to: Mutex<Option<PathBuf>>,
}

/// The browser while it is there.
pub(crate) struct Live { pub wire: Arc<Wire>, pub book: Arc<Mutex<Book>>, running: start::Running, hold: start::Hold }
impl Drop for Live {
    fn drop(&mut self) {
        // Asked in a friendly way it writes down its sign-ins first. Otherwise it is ended with its job.
        self.wire.post("Browser.close", Json::Null, None);
        if self.running.ended(Duration::from_secs(3), None) != Some(true) { self.running.end(); }
    }
}

/// Waits for a lock, and hears a stop meanwhile.
pub(crate) fn locked<'a, T>(m: &'a Mutex<T>, stop: &Stop) -> Result<MutexGuard<'a, T>, String> {
    let take = || match m.try_lock() { Ok(g) => Some(g), Err(TryLockError::Poisoned(p)) => Some(p.into_inner()), Err(TryLockError::WouldBlock) => None };
    stop.until(Duration::from_secs(90), take).ok_or_else(|| if stop.is_set() { "it was stopped".into() } else { "Windfall's own browser is busy".into() })
}

impl Web {
    /// `profile` is where it keeps its sign-ins (`browser\` in 0.17). Nothing is started before a page is opened.
    pub fn new(profile: &Path) -> Web {
        Web { w: Arc::new(Inner { profile: std::path::absolute(profile).unwrap_or_else(|_| profile.into()), live: Mutex::default(), shown: Mutex::default(), pages: Mutex::default(), used: Mutex::new(Instant::now()), private: Mutex::default(), fetched_to: Mutex::default() }) }
    }
    /// What the person keeps private, on top of what always is: pages of banks, and fields for passwords, codes and cards.
    pub fn set_private(&self, p: Private) { *lock(&self.w.private) = p; }
    /// Where files go that a page gives. The person's own Downloads folder when nothing is said.
    pub fn set_downloads(&self, folder: &Path) {
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.into());
        *lock(&self.w.fetched_to) = Some(folder.clone());
        if let Some(l) = &*lock(&self.w.live) { lock(&l.book).fetched_to = folder; }
    }
    /// Starts it beside, so that it is there when it is asked for. For as soon as it is known that a page will be wanted.
    pub fn get_ready(&self) {
        let w = self.w.clone();
        let _ = std::thread::Builder::new().name("web-start".into()).spawn(move || { let _ = w.live(&Stop::new()); });
    }

    /// Opens a page, and comes back when it can be read. An address without a beginning gets https.
    pub fn open(&self, address: &str, stop: &Stop) -> Result<Page, String> {
        let address = page::address_of(address)?;
        let p = Page::new(&self.w, &address);
        lock(&self.w.pages).push(p.clone());
        p.begin(stop).inspect_err(|_| p.close())?;
        Ok(p)
    }
    pub fn pages(&self) -> Vec<Page> { lock(&self.w.pages).clone() }
    pub fn is_running(&self) -> bool { lock(&self.w.live).as_ref().is_some_and(|l| !l.wire.is_over()) }
    /// Ends it when nobody has used it for so long. The pages are remembered: whoever uses one again finds it where it was.
    pub fn rest(&self, after: Duration) {
        if lock(&self.w.used).elapsed() < after { return; }
        // Somebody is starting it at this moment.
        let Ok(mut l) = self.w.live.try_lock() else { return };
        // Or is in the middle of something with it, as when it waits for a page to be done.
        if l.as_ref().is_some_and(|l| Arc::strong_count(l) > 1) { return; }
        let gone = l.take();
        drop(l);
        drop(gone);
    }
    /// Ends it now, with its sign-ins written down.
    pub fn end(&self) { for p in lock(&self.w.pages).drain(..) { p.forget(); } let gone = lock(&self.w.live).take(); drop(gone); }
}

impl Inner {
    pub fn touch(&self) { *lock(&self.used) = Instant::now(); }
    pub fn forget(&self, p: &Page) { lock(&self.pages).retain(|o| !o.is(p)); }

    /// The browser, started if it is not there.
    pub fn live(&self, stop: &Stop) -> Result<Arc<Live>, String> {
        self.touch();
        let mut l = locked(&self.live, stop)?;
        if let Some(l) = &*l && !l.wire.is_over() { return Ok(l.clone()); }
        *l = None;
        {
            let mut s = lock(&self.shown);
            if s.as_ref().is_some_and(|r| r.0.ended(Duration::ZERO, None) == Some(false)) { return Err("The person has Windfall's own browser open, to sign in. Wait until they have closed its window.".into()); }
            *s = None;
        }
        let mut again = 0;
        loop {
            match self.start(stop) {
                Ok(new) => { *l = Some(new.clone()); return Ok(new); }
                // It meets the one before on its way out, and gives way to it.
                Err(Fail::Over) if again < 2 => { again += 1; if !stop.rest(Duration::from_millis(300)) { return Err(page::STOPPED.into()); } }
                Err(Fail::Over) => return Err("Windfall's own browser did not start.".into()),
                // On its way up it may take its time, on a computer that is busy.
                Err(Fail::Late) => return Err("Windfall's own browser takes too long to start: the computer is busy. Try once more in a moment.".into()),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    fn start(&self, stop: &Stop) -> Result<Arc<Live>, Fail> {
        let program = start::find(&self.profile)?;
        let hold = start::hold(&self.profile)?;
        start::end_leftovers(&program, &hold.profile, stop);
        let to = lock(&self.fetched_to).clone().or_else(start::downloads).unwrap_or_else(|| hold.profile.join("Fetched"));
        let coming = hold.profile.join("Coming");
        // What was left there the last time is nobody's.
        let _ = std::fs::remove_dir_all(&coming);
        let _ = std::fs::create_dir_all(&coming);
        let book = Arc::new(Mutex::new(Book::new(coming.clone(), to)));
        let b = book.clone();
        let (running, wire) = start::start(&program, &hold.profile, tabs::wants, move |w, e| tabs::take(&b, w, e))?;
        let only = arr![obj! { "type": "page" }];
        wire.post("Target.setAutoAttach", obj! { "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true, "filter": only.clone() }, None);
        wire.post("Target.setDiscoverTargets", obj! { "discover": true, "filter": only }, None);
        wire.post("Browser.setDownloadBehavior", obj! { "behavior": "allowAndName", "downloadPath": coming.to_string_lossy().as_ref(), "eventsEnabled": true }, None);
        // There is one clipboard on a computer, and it is the person's.
        for what in ["clipboard-read", "clipboard-write"] { wire.post("Browser.setPermission", obj! { "permission": obj! { "name": what }, "setting": "denied" }, None); }
        let live = Arc::new(Live { wire, book, running, hold });
        live.wire.call("Browser.getVersion", Json::Null, None, Duration::from_secs(45), stop)?;
        // Before it goes anywhere: it is in our folder, and not in the person's, whatever else may have been laid down for it.
        if !start::is_held(&live.hold.profile) { return Err(Fail::Said("The browser on this computer does not take a folder of its own, so it is not used.".into())); }
        Ok(live)
    }

    /// Closes it, opens the same profile in an ordinary window at that address, and waits until the person has closed that.
    pub fn show(&self, address: &str, stop: &Stop) -> Result<(), String> {
        let is_open = || lock(&self.shown).as_ref().is_some_and(|r| r.0.ended(Duration::ZERO, None) == Some(false));
        let mut l = locked(&self.live, stop)?;
        if !is_open() {
            *lock(&self.shown) = None;
            if l.as_ref().is_some_and(|l| !l.hold.is_first) { return Err("Other work of Windfall's has the browser with the sign-ins open. Try again when it is done.".into()); }
            let gone = l.take();
            let weak = gone.as_ref().map(Arc::downgrade);
            drop(gone);
            // Whoever is in the middle of something with it lets go within a moment, now that it answers nothing.
            if let Some(w) = weak { stop.until(Duration::from_secs(5), || w.upgrade().is_none().then_some(())); }
            let program = start::find(&self.profile)?;
            let hold = start::hold(&self.profile).ok().filter(|h| h.is_first).ok_or("Other work of Windfall's has the browser with the sign-ins open. Try again when it is done.")?;
            start::end_leftovers(&program, &self.profile, stop);
            *lock(&self.shown) = Some((start::start_shown(&program, &self.profile, address)?, hold));
        }
        drop(l);
        // Nobody signs in for longer than this.
        let until = Instant::now() + Duration::from_secs(20 * 60);
        while is_open() {
            if Instant::now() > until { return Err("The person still has the window open to sign in.".into()); }
            if !stop.rest(Duration::from_millis(100)) { return Err("it was stopped".into()); }
        }
        *lock(&self.shown) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// It breaks down in the middle of things: the page is opened again where it was, and one that waits is told and does not hang.
    #[test]
    fn it_breaks_down_and_comes_back() {
        let d = std::env::temp_dir().join(format!("wf-web-breaks-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("page.html");
        std::fs::write(&file, "<title>Here</title><button>Press</button>").unwrap();
        let (web, stop) = (Web::new(&d.join("profile")), Stop::new());
        if start::find(&d).is_err() { return; }
        let p = web.open(&format!("file:///{}", file.display()), &stop).unwrap();
        let waits = std::thread::spawn({ let p = p.clone(); move || { let t = Instant::now(); (p.wait_for("Never", false, Duration::from_secs(60), &Stop::new()), t.elapsed()) } });
        std::thread::sleep(Duration::from_millis(500));
        // Somebody waits in it, so it is not ended though nobody has touched it.
        web.rest(Duration::ZERO);
        assert!(web.is_running());
        lock(&web.w.live).as_ref().unwrap().running.end();
        let (said, took) = waits.join().unwrap();
        // Or it had not begun to wait when it broke down. Then it waits in the page that was opened again, for as long as it was told.
        assert!(took < Duration::from_secs(30) || matches!(said, Ok(false)), "{said:?} {took:?}");
        let k = p.look(&stop).unwrap();
        assert!(k.title == "Here" && web.is_running() && p.find("Press", &Look::default(), &stop).is_ok());
        web.end();
        let _ = std::fs::remove_dir_all(&d);
    }
}
