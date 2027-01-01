//! The files of the languages that are ticked on the first page, fetched while it stands there: when the person has pressed the button most of it is
//! there, and the first words that are said are heard.
//!
//! What is unticked is no longer fetched. When the page is closed without the button only what it fetched itself goes away again. When the button has
//! been pressed what is half here stays, and Windfall goes on with it once it is in its place. Where the connection costs all of it waits for that.
use crate::packs::{self, File, Why};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use wf_base::log;
use wf_base::stop::Stop;

/// So long it waits before it tries again what did not come, and before it asks again whether the connection still costs.
const AGAIN: Duration = Duration::from_secs(15);

#[derive(Default)]
struct State {
    languages: Vec<String>,
    is_over: bool,
    /// What is on its way, and what stops it.
    now: Option<(&'static str, Stop)>,
    /// Of these nothing lay here before the page.
    ours: Vec<&'static File>,
    /// These have come while the page stood.
    came: Vec<&'static str>,
    /// So often one came to its end and was not right.
    falls: u32,
}
struct Shared { state: Mutex<State>, changed: Condvar, folder: PathBuf }
impl Shared { fn state(&self) -> MutexGuard<'_, State> { self.state.lock().unwrap_or_else(PoisonError::into_inner) } }

/// How far it has come.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comes { /** So much of what was missing, 0 to 1. */ Part(f32), /** All of it is here, or it is tried again in a moment. */ Nothing, /** The connection costs by how much comes: Windfall fetches it once it is installed. */ Waits, /** So many bytes more are needed on the disk. Nothing is fetched, and the room is looked at again now and then. */ Full(u64) }

type Fetch = dyn Fn(&File, &Path, &Stop, &mut dyn FnMut(u64)) -> Result<(), Why> + Send;
/// What a test does otherwise.
struct Hands { fetch: Box<Fetch>, costs: Box<dyn Fn() -> bool + Send>, lacks: Box<dyn Fn(&Path, u64) -> Option<u64> + Send>, again: Duration }

/// It ends with this, however that goes.
pub struct Ahead { shared: Arc<Shared>, thread: Option<std::thread::JoinHandle<()>> }
impl Drop for Ahead { fn drop(&mut self) { self.stop(); } }
impl Ahead {
    pub fn start(folder: &Path, languages: &[String], tell: impl Fn(Comes) + Send + 'static) -> Ahead {
        Ahead::with(folder, languages, tell, Hands { fetch: Box::new(File::fetch), costs: Box::new(wf_base::net::costs), lacks: Box::new(packs::lacks), again: AGAIN })
    }
    fn with(folder: &Path, languages: &[String], tell: impl Fn(Comes) + Send + 'static, hands: Hands) -> Ahead {
        let shared = Arc::new(Shared { state: Mutex::new(State { languages: languages.to_vec(), ..State::default() }), changed: Condvar::new(), folder: folder.to_path_buf() });
        let its = shared.clone();
        // Without a thread nothing comes ahead, and Windfall fetches it all by itself later.
        let thread = std::thread::Builder::new().name("ahead".into()).spawn(move || run(&its, &hands, &tell)).ok();
        Ahead { shared, thread }
    }
    /// These are ticked now.
    pub fn want(&self, languages: &[String]) {
        let mut s = self.shared.state();
        s.languages = languages.to_vec();
        if let Some((name, stop)) = &s.now && !packs::files_for(languages).iter().any(|f| f.name == *name) { stop.set(); }
        self.shared.changed.notify_all();
    }
    /// Ends it and waits until nobody writes any more. All that is here stays, the half of a file too.
    pub fn end(self) {}
    /// Ends it, and takes away what has come here through this page and nothing else. What these languages need stays: a Windfall that is in its place
    /// listens with it.
    pub fn forget(mut self, keep: &[String]) {
        self.stop();
        if self.shared.state().ours.is_empty() { return; }
        // For a moment after the last one Windows refuses it. Longer than that, and somebody else fetches in there now, who may be going on with what we began.
        let Some(_held) = (0..10).find_map(|n| { if n > 0 { std::thread::sleep(Duration::from_millis(50)); } packs::hold_now(&self.shared.folder) }) else { return };
        let keep = packs::files_for(keep);
        for f in self.shared.state().ours.drain(..).filter(|f| !keep.iter().any(|k| k.name == f.name)) { f.take_away(&self.shared.folder); }
    }
    fn stop(&mut self) {
        let mut s = self.shared.state();
        s.is_over = true;
        if let Some((_, stop)) = &s.now { stop.set(); }
        drop(s);
        self.shared.changed.notify_all();
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

/// How much of what was missing has come, with `n` bytes of the file `name`.
fn far(s: &State, folder: &Path, name: &str, n: u64) -> f32 {
    let (mut all, mut had) = (0, 0);
    for f in packs::files_for(&s.languages) {
        let has_come = s.came.contains(&f.name);
        if !has_come && f.name != name && f.is_here(folder) { continue; }
        all += f.bytes;
        had += if has_come { f.bytes } else if f.name == name { n.min(f.bytes) } else { 0 };
    }
    if all == 0 { 1.0 } else { had as f32 / all as f32 }
}

fn run(shared: &Shared, hands: &Hands, tell: &dyn Fn(Comes)) {
    let folder = &shared.folder;
    loop {
        // Asked before each file: the computer may have been carried from one network to another.
        let costs = (hands.costs)();
        let (file, stop) = {
            let mut s = shared.state();
            if s.is_over { return; }
            let missing: Vec<&'static File> = packs::files_for(&s.languages).into_iter().filter(|f| !f.is_here(folder)).collect();
            // Room for all of them, or none is begun: half of what somebody has ticked helps nobody.
            let f = match (missing.first(), (hands.lacks)(folder, packs::room_for(&missing, folder))) {
                (Some(f), None) if !costs => *f,
                (f, lacks) => {
                    tell(match (f, lacks) { (None, _) => Comes::Nothing, (_, Some(n)) => Comes::Full(n), _ => Comes::Waits });
                    drop(shared.changed.wait_timeout(s, hands.again));
                    continue;
                }
            };
            let stop = Stop::new();
            s.now = Some((f.name, stop.clone()));
            (f, stop)
        };
        let mut most = 0;
        let r = packs::hold(folder, &stop).map_err(Why::Other).and_then(|_held| {
            // Somebody else may have brought it while we waited for our turn.
            if file.is_here(folder) { return Ok(()); }
            if !file.is_begun(folder) { shared.state().ours.push(file); }
            let mut told: Option<f32> = None;
            (hands.fetch)(file, folder, &stop, &mut |n| {
                most = n.max(most);
                let part = far(&shared.state(), folder, file.name, n);
                if told.is_none_or(|t| (part - t).abs() >= 0.01) { told = Some(part); tell(Comes::Part(part)); }
            })
        });
        let mut s = shared.state();
        s.now = None;
        match r {
            Ok(()) => { s.came.push(file.name); s.falls = 0; }
            Err(_) if stop.is_set() => {}
            Err(why) => {
                log::note("setup", format!("{} has not come: {}", file.name, wf_base::text::one_line(&why.to_string(), 200)));
                tell(if let Why::Full(n) = why { Comes::Full(n) } else { Comes::Nothing });
                // What came to its end and was not right is no better a moment later, and all of it is fetched anew each time: it is asked for ever more seldom.
                s.falls = if most >= file.bytes { s.falls + 1 } else { 0 };
                let wait = hands.again * (1 << s.falls.min(6));
                if !s.is_over { drop(shared.changed.wait_timeout(s, wait)); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::time::Instant;

    fn langs(l: &[&str]) -> Vec<String> { l.iter().map(|l| l.to_string()).collect() }
    fn until(what: &str, mut is: impl FnMut() -> bool) { let t = Instant::now(); while !is() { assert!(t.elapsed() < Duration::from_secs(20), "never: {what}"); std::thread::sleep(Duration::from_millis(5)); } }
    struct Place(PathBuf);
    impl Drop for Place { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    impl Place {
        fn new(name: &str) -> Place { let d = std::env::temp_dir().join(format!("wf-ahead-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); Place(d) }
        fn has(&self, name: &str) -> bool { self.0.join(name).exists() }
        fn all(&self) -> Vec<String> { let mut l: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); l.sort(); l }
    }
    /// No net: half a file comes at once, and the other half only when `may_end` says so.
    fn hands(may_end: Arc<AtomicBool>, costs: Arc<AtomicBool>) -> Hands {
        Hands { lacks: Box::new(|_, _| None), again: AGAIN, costs: Box::new(move || costs.load(SeqCst)), fetch: Box::new(move |f, folder, stop, each| {
            let to = folder.join(f.name);
            let part = to.with_added_extension("fetch.part");
            let have = std::fs::metadata(&part).map_or(0, |m| m.len());
            if have == 0 { std::fs::write(&part, "half").unwrap(); }
            each(f.bytes / 2);
            while !may_end.load(SeqCst) { if !stop.rest(Duration::from_millis(5)) { return Err(Why::Other("it was stopped".into())); } }
            std::fs::File::options().write(true).open(&part).unwrap().set_len(f.full).unwrap();
            std::fs::rename(&part, &to).unwrap();
            each(f.bytes);
            Ok(())
        }) }
    }
    fn ahead(d: &Place, l: &[&str], may_end: bool, costs: bool) -> (Ahead, Arc<AtomicBool>, Arc<Mutex<Vec<Comes>>>) {
        let (e, c, told) = (Arc::new(AtomicBool::new(may_end)), Arc::new(AtomicBool::new(costs)), Arc::new(Mutex::new(Vec::new())));
        let its = told.clone();
        (Ahead::with(&d.0, &langs(l), move |p| its.lock().unwrap().push(p), hands(e.clone(), c)), e, told)
    }

    #[test]
    fn what_is_unticked_is_stopped_and_what_is_ticked_comes() {
        let d = Place::new("ticks");
        let (a, may_end, told) = ahead(&d, &["de"], false, false);
        until("the first is begun", || d.has("silero_vad.onnx.fetch.part"));
        may_end.store(true, SeqCst);
        until("all of it is here", || told.lock().unwrap().last() == Some(&Comes::Nothing) && d.has("fr-de.tzf"));
        assert_eq!(d.all(), ["fr-de.tzf", "silero_vad.onnx"]);
        let parts: Vec<f32> = told.lock().unwrap().iter().filter_map(|c| if let Comes::Part(p) = c { Some(*p) } else { None }).collect();
        assert!(parts.len() > 1 && parts.is_sorted() && parts.iter().all(|p| (0.0..=1.0).contains(p)));
        // Another language: what it needs is begun, and stopped when it is unticked.
        may_end.store(false, SeqCst);
        a.want(&langs(&["el"]));
        until("the other is begun", || d.has("el.tzf.fetch.part"));
        a.want(&langs(&["de"]));
        until("it is stopped", || a.shared.state().now.is_none());
        assert!(!d.has("el.tzf") && d.has("fr-de.tzf"));
        // What is still wanted goes on when another one is ticked beside it.
        a.want(&langs(&["fi"]));
        until("the third is begun", || a.shared.state().now.as_ref().is_some_and(|n| n.0 == "hu-fi-et.tzf"));
        a.want(&langs(&["fi", "et"]));
        assert!(a.shared.state().now.as_ref().is_some_and(|n| !n.1.is_set()));
        a.end();
    }
    #[test]
    fn a_closed_page_takes_away_only_what_it_fetched() {
        let d = Place::new("closed");
        // One is here, one was begun by Windfall before, and one is somebody's own.
        std::fs::File::create(d.0.join("silero_vad.onnx")).unwrap().set_len(2_204_103).unwrap();
        for f in ["fr-de.tzf.fetch.part", "mine.txt"] { std::fs::write(d.0.join(f), "before").unwrap(); }
        let (a, may_end, _) = ahead(&d, &["de", "el"], true, false);
        until("both are here", || d.has("fr-de.tzf") && d.has("el.tzf"));
        may_end.store(false, SeqCst);
        a.want(&langs(&["fi"]));
        until("a third is begun", || d.has("hu-fi-et.tzf.fetch.part"));
        a.forget(&[]);
        assert_eq!(d.all(), ["fr-de.tzf", "mine.txt", "silero_vad.onnx"]);
    }
    #[test]
    fn after_the_button_the_half_stays_and_nobody_writes_any_more() {
        let d = Place::new("half");
        let (a, _, _) = ahead(&d, &["de"], false, false);
        until("it is begun", || d.has("silero_vad.onnx.fetch.part"));
        let (t, thread) = (Instant::now(), a.shared.clone());
        a.end();
        assert!(t.elapsed() < Duration::from_secs(2) && Arc::strong_count(&thread) == 1, "its thread is over");
        assert_eq!(d.all(), ["silero_vad.onnx.fetch.part"]);
        // Whoever comes next goes on with it, and closing that page leaves alone what this one began.
        let (a, may_end, _) = ahead(&d, &["de"], true, false);
        until("all of it is here", || d.has("fr-de.tzf"));
        may_end.store(false, SeqCst);
        a.forget(&[]);
        assert_eq!(d.all(), ["silero_vad.onnx"]);
    }
    /// Two pages were open, and the button was pressed in the other one.
    #[test]
    fn a_closed_page_leaves_what_an_installed_windfall_hears_with() {
        let d = Place::new("two");
        let (a, _, told) = ahead(&d, &["de", "el"], true, false);
        until("all of it is here", || told.lock().unwrap().last() == Some(&Comes::Nothing) && d.has("el.tzf") && d.has("fr-de.tzf"));
        // The other one has the folder for a moment, and is waited for.
        let held = packs::hold(&d.0, &Stop::new()).unwrap();
        let other = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(120)); drop(held); });
        a.forget(&langs(&["de"]));
        other.join().unwrap();
        assert_eq!(d.all(), ["fr-de.tzf", "silero_vad.onnx"]);
    }
    #[test]
    fn what_comes_whole_and_wrong_is_asked_for_ever_more_seldom() {
        for comes in [true, false] {
            let d = Place::new(if comes { "wrong" } else { "nothing" });
            let tries = Arc::new(Mutex::new(Vec::new()));
            let its = tries.clone();
            let fetch: Box<Fetch> = Box::new(move |f, _, _, each| { its.lock().unwrap().push(Instant::now()); if comes { each(f.bytes); } Err(Why::Other("another file came".into())) });
            let a = Ahead::with(&d.0, &langs(&["de"]), |_| (), Hands { fetch, again: Duration::from_millis(40), ..hands(Arc::default(), Arc::default()) });
            until("the fifth time", || tries.lock().unwrap().len() >= 5);
            let t = tries.lock().unwrap().clone();
            // After the fourth it waits sixteen times as long. Without a net nothing is lost by asking, and it is asked for as before.
            if comes { assert!(t[4] - t[3] >= Duration::from_millis(640), "{:?}", t[4] - t[3]); } else { assert_eq!(a.shared.state().falls, 0); }
            a.end();
        }
    }
    #[test]
    fn a_connection_that_costs_is_not_used_and_that_is_told() {
        let d = Place::new("costs");
        let (costs, told) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(Vec::new())));
        let its = told.clone();
        let a = Ahead::with(&d.0, &langs(&["de"]), move |p| its.lock().unwrap().push(p), hands(Arc::new(AtomicBool::new(true)), costs.clone()));
        until("it waits", || told.lock().unwrap().last() == Some(&Comes::Waits));
        // Nothing is ticked: there is nothing to wait for.
        a.want(&[]);
        until("nothing is wanted", || told.lock().unwrap().last() == Some(&Comes::Nothing));
        assert!(d.all().is_empty());
        costs.store(false, SeqCst);
        a.want(&langs(&["de"]));
        until("all of it is here", || d.has("fr-de.tzf"));
        a.end();
    }
    #[test]
    fn nothing_is_fetched_onto_a_disk_without_room_for_all_of_it() {
        let d = Place::new("room");
        let (free, told, tries) = (Arc::new(Mutex::new(50_000_000u64)), Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (its, f, t) = (told.clone(), free.clone(), tries.clone());
        let mut h = hands(Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        h.lacks = Box::new(move |_, bytes| bytes.checked_sub(*f.lock().unwrap()).filter(|n| *n > 0));
        let fetch = std::mem::replace(&mut h.fetch, Box::new(|_, _, _, _| Ok(())));
        h.fetch = Box::new(move |f, folder, stop, each| { t.store(true, SeqCst); fetch(f, folder, stop, each) });
        let a = Ahead::with(&d.0, &langs(&["de"]), move |p| its.lock().unwrap().push(p), h);
        until("it is told", || told.lock().unwrap().last() == Some(&Comes::Full(2_204_103 + 37_013_290 + 32_274_593 - 50_000_000)));
        assert!(!tries.load(SeqCst) && d.all().is_empty());
        // They have made room.
        *free.lock().unwrap() = 80_000_000;
        a.want(&langs(&["de"]));
        until("all of it is here", || d.has("fr-de.tzf"));
    }
    #[test]
    fn however_it_goes_nobody_goes_on_fetching() {
        let d = Place::new("dropped");
        let (a, _, _) = ahead(&d, &["de"], false, false);
        until("it is begun", || d.has("silero_vad.onnx.fetch.part"));
        let its = a.shared.clone();
        drop(a);
        assert_eq!(Arc::strong_count(&its), 1, "its thread is over");
    }
    #[test]
    fn only_one_at_a_time_fetches_into_a_folder() {
        let d = Place::new("turns");
        let held = packs::hold(&d.0, &Stop::new()).unwrap();
        assert!(packs::hold_now(&d.0).is_none());
        let (a, _, _) = ahead(&d, &["de"], true, false);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(d.all(), ["fetching"]);
        // Whoever is stopped does not wait on.
        let (stop, t) = (Stop::new(), Instant::now());
        stop.set();
        assert!(packs::hold(&d.0, &stop).is_err() && t.elapsed() < Duration::from_secs(1));
        drop(held);
        until("its turn comes", || d.has("fr-de.tzf"));
        a.end();
        assert_eq!(d.all(), ["fr-de.tzf", "silero_vad.onnx"]);
    }
}
