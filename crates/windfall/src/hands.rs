//! The worker as the app knows it: a process of its own (`--work`) that runs the scripts. It may hang or fall, and then there is a new one that knows
//! what the one before it knew of our settings. Nothing here waits for it.
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use wf_base::child::{Child, Hidden, How, LONGEST, lines};
use wf_base::{log, stop::Stop};
use wf_work::{FromWorker, ToWorker};

/// The number says which worker it was: what an earlier one still says is for nobody. None: it has ended.
pub type Tell = Arc<dyn Fn(u64, Option<FromWorker>) + Send + Sync>;

/// So long one that is not wanted any more has to write down what was done until then.
const LEAVES: Duration = Duration::from_secs(10);

/// Windows may take half a second to start a program when it is busy, so that is done beside.
enum Its { Starts, Runs(Child), /** Nobody wants it any more, also when it has not begun yet. */ Over }

struct Start { program: PathBuf, args: Vec<String>, folder: PathBuf, env: Vec<(String, Option<String>)>, /** Where it works when it is not to be seen: a job beside. */ desktop: Option<Hidden> }

pub struct Hands {
    how: Arc<Start>,
    now: Option<(Arc<Mutex<Its>>, Sender<String>)>, round: u64,
    /// What every new one is told first.
    settings: Option<String>,
    /// The events that stop them, by request. Made here before the worker hears the name, and held, so that both have the same one.
    stops: VecDeque<(String, Stop)>,
    tell: Tell,
    /// When it was started last, and how many in a row have ended right after that: something keeps it from starting, and it is tried ever more seldom.
    began: Option<Instant>, falls: u32,
}

impl Hands {
    /// `guard` is the name under which it finds the one that watches the person's hand.
    pub fn new(program: PathBuf, guard: &str, folder: PathBuf, desktop: Option<Hidden>, tell: Tell) -> Hands {
        Hands { how: Arc::new(Start { program, args: vec!["--work".into(), guard.into()], folder, env: Vec::new(), desktop }), now: None, round: 0, settings: None, stops: VecDeque::new(), tell, began: None, falls: 0 }
    }
    /// Of what is told with this number: is it from the one that works now?
    pub fn is_now(&self, round: u64) -> bool { self.now.is_some() && self.round == round }
    /// Which one it is: what one of them knew by heart, the next does not.
    pub fn round(&self) -> u64 { self.round }

    pub fn send(&mut self, m: &ToWorker) {
        match m {
            ToWorker::Settings { .. } => { self.settings = Some(m.line()); if self.now.is_none() { return; } }
            ToWorker::Begin { given, .. } => { self.stop_of(&given.stop); }
            ToWorker::Undo { stop, .. } => { self.stop_of(stop); }
            _ => {}
        }
        if self.now.is_none() { self.start(); }
        // Whether it still reads is seen where it is read from.
        if let Some((_, to)) = &self.now { let _ = to.send(m.line()); }
    }
    /// Everything done under this name ends within 20 ms, whatever the worker is at.
    pub fn stop(&mut self, name: &str) { self.stop_of(name).set(); }
    pub fn is_stopped(&self, name: &str) -> bool { self.stops.iter().any(|s| s.0 == name && s.1.is_set()) }
    fn stop_of(&mut self, name: &str) -> Stop {
        if let Some((_, s)) = self.stops.iter().find(|s| s.0 == name) { return s.clone(); }
        let s = Stop::named(name);
        self.stops.push_back((name.into(), s.clone()));
        if self.stops.len() > 24 { self.stops.pop_front(); }
        s
    }
    /// That one hangs or has gone. The next is started at once, so that it is ready when something is asked of it.
    // The events are left as they are: the request may go on with the next one.
    pub fn anew(&mut self) { self.leaves(Duration::from_millis(200)); self.start(); }
    /// Nobody wants anything of it any more: what it is at is stopped, and it goes when it has written down what was done. What is given back hears when it
    /// has gone, for whoever has to wait for that.
    pub fn end(&mut self) -> Option<Receiver<()>> { if self.now.is_some() { for (_, s) in &self.stops { s.set(); } } self.leaves(LEAVES) }
    fn leaves(&mut self, most: Duration) -> Option<Receiver<()>> {
        let (its, to) = self.now.take()?;
        let (gone, is_gone) = channel();
        std::thread::spawn(move || {
            let _ = to.send(ToWorker::Quit.line());
            drop(to);
            let was = std::mem::replace(&mut *its.lock().unwrap_or_else(PoisonError::into_inner), Its::Over);
            if let Its::Runs(child) = was && child.code(most).is_none() { child.end(); }
            let _ = gone.send(());
        });
        Some(is_gone)
    }
    /// One that is nobody: what it is told can be read.
    #[cfg(test)]
    pub fn pretend() -> (Hands, std::sync::mpsc::Receiver<String>) {
        let mut h = Hands::new(PathBuf::new(), "", PathBuf::new(), None, Arc::new(|_, _| {}));
        let (to, lines) = channel();
        (h.now, h.round) = (Some((Arc::new(Mutex::new(Its::Over)), to)), 1);
        (h, lines)
    }
    fn start(&mut self) {
        self.falls = if self.began.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { self.falls + 1 } else { 0 };
        self.began = Some(Instant::now());
        let waits = if self.falls < 3 { Duration::ZERO } else { Duration::from_millis(200 << self.falls.min(8)) };
        self.round += 1;
        let (round, how, tell) = (self.round, self.how.clone(), self.tell.clone());
        let (to, lines_for_it) = channel::<String>();
        if let Some(s) = &self.settings { let _ = to.send(s.clone()); }
        let its = Arc::new(Mutex::new(Its::Starts));
        self.now = Some((its.clone(), to));
        std::thread::spawn(move || {
            if !waits.is_zero() { std::thread::sleep(waits); }
            match Child::start(&How { env: &how.env, desktop: how.desktop.as_ref().map(|d| d.name.as_str()), opens_for_them: how.desktop.is_none(), ..How::new(&how.program, &how.args, &how.folder) }) {
                Err(e) => log::note("worker", format!("not started: {e}")),
                Ok(mut child) => {
                    let (input, output, errors) = (child.input.take(), child.output.take(), child.errors.take());
                    { let mut its = its.lock().unwrap_or_else(PoisonError::into_inner); if let Its::Over = *its { child.end(); } else { *its = Its::Runs(child); } }
                    // A pipe takes 256 KB and then waits: the app must not wait with it.
                    if let Some(mut input) = input { std::thread::spawn(move || for mut l in lines_for_it { l.push('\n'); if input.write_all(l.as_bytes()).is_err() { return; } }); }
                    if let Some(e) = errors { std::thread::spawn(move || lines(e, 1 << 16, &mut |l| if let Some(l) = l { log::note("worker", String::from_utf8_lossy(l)) })); }
                    if let Some(out) = output { lines(out, LONGEST, &mut |l| match l.map(|l| std::str::from_utf8(l).ok().and_then(FromWorker::read)) { Some(Some(m)) => tell(round, Some(m)), Some(None) => {}, None => log::note("worker", "a line that was too long") }); }
                }
            }
            tell(round, None);
        });
    }
}
impl Drop for Hands { fn drop(&mut self) { self.end(); } }

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::json::Json;
    use wf_work::Given;

    /// This very test program, started as a worker: says what it was told, waits to be stopped, hangs and falls when it is asked to.
    #[test]
    fn pretend() {
        if std::env::var_os("WF_PRETEND").is_none() { return; }
        let say = |m: FromWorker| { println!("\n{}", m.line()); };
        say(FromWorker::Ready);
        for l in std::io::stdin().lines() {
            match l.ok().and_then(|l| ToWorker::read(&l)) {
                Some(ToWorker::Settings { language, .. }) => say(FromWorker::Say { id: 0, text: format!("settings {language}"), aloud: false }),
                Some(ToWorker::Begin { id, given }) => { let s = Stop::named(&given.stop); let t = Instant::now(); while !s.is_set() && t.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(5)); } say(FromWorker::Say { id, text: "stopped".into(), aloud: false }); }
                Some(ToWorker::Piece { text, .. }) => match text.as_str() { "fall" => std::process::exit(3), "hang" => loop { std::thread::sleep(Duration::from_secs(1)); }, t => say(FromWorker::Say { id: 9, text: t.len().to_string(), aloud: false }) },
                // What was done is still written down, and that takes a while.
                Some(ToWorker::Quit) => { if let Some(f) = std::env::var_os("WF_WRITES") { std::thread::sleep(Duration::from_millis(900)); let _ = std::fs::write(f, "all of it"); } std::process::exit(0) }
                _ => {}
            }
        }
    }
    fn hands() -> (Hands, Receiver<(u64, Option<FromWorker>)>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let mut h = Hands::new(std::env::current_exe().unwrap(), "wf-test", std::env::temp_dir(), None, Arc::new(move |r, m| { let _ = tx.lock().unwrap().send((r, m)); }));
        h.how = Arc::new(Start { program: std::env::current_exe().unwrap(), args: ["hands::tests::pretend", "--exact", "--nocapture"].map(String::from).to_vec(), folder: std::env::temp_dir(), env: vec![("WF_PRETEND".into(), Some("1".into()))], desktop: None });
        (h, rx)
    }
    fn next(rx: &Receiver<(u64, Option<FromWorker>)>) -> (u64, Option<String>) { let (r, m) = rx.recv_timeout(Duration::from_secs(20)).unwrap(); (r, m.map(|m| match m { FromWorker::Say { text, .. } => text, m => format!("{m:?}") })) }
    fn piece(t: &str) -> ToWorker { ToWorker::Piece { id: 1, text: t.into() } }

    #[test]
    fn one_that_falls_or_hangs_is_followed_by_one_that_knows_the_same() {
        let (mut h, rx) = hands();
        h.send(&ToWorker::Settings { private: Json::Null, own: vec![], language: "sv".into(), tells: true });
        // A line far longer than a pipe holds.
        h.send(&piece(&"å".repeat(400_000)));
        assert_eq!([next(&rx), next(&rx), next(&rx)], [(1, Some("Ready".into())), (1, Some("settings sv".into())), (1, Some("800000".into()))]);
        h.send(&piece("fall"));
        assert_eq!(next(&rx), (1, None));
        assert!(h.is_now(1));
        h.anew();
        assert!(!h.is_now(1) && h.is_now(2));
        assert_eq!([next(&rx), next(&rx)], [(2, Some("Ready".into())), (2, Some("settings sv".into()))]);
        h.send(&piece("hang"));
        let t = Instant::now();
        for i in 0..500 { h.send(&piece(&format!("{i}{}", "x".repeat(5000)))); }
        h.anew();
        assert!(t.elapsed() < Duration::from_millis(150), "the app waited for a worker that hangs: {:?}", t.elapsed());
        h.send(&piece("well"));
        let mut left = vec![(2, None), (3, Some("Ready".to_string())), (3, Some("settings sv".into())), (3, Some("4".into()))];
        while !left.is_empty() { let n = next(&rx); let i = left.iter().position(|l| *l == n).unwrap_or_else(|| panic!("{n:?}")); left.remove(i); }
    }
    #[test]
    fn one_that_is_not_wanted_any_more_is_stopped_and_writes_down_what_was_done() {
        let (mut h, rx) = hands();
        let at = std::env::temp_dir().join(format!("wf-hands-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&at);
        h.how = Arc::new(Start { env: vec![("WF_PRETEND".into(), Some("1".into())), ("WF_WRITES".into(), Some(at.display().to_string()))], program: h.how.program.clone(), args: h.how.args.clone(), folder: h.how.folder.clone(), desktop: None });
        h.send(&ToWorker::Begin { id: 4, given: Given { request: "r".into(), stop: format!("wf-test-ends-{}", std::process::id()), ..Given::default() } });
        assert_eq!(next(&rx).1.as_deref(), Some("Ready"));
        let t = Instant::now();
        let gone = h.end().expect("one was there");
        assert!(t.elapsed() < Duration::from_millis(150), "the app waited for it");
        // Its script runs for ten seconds when nobody stops it.
        gone.recv_timeout(Duration::from_secs(8)).expect("it has gone");
        assert_eq!(std::fs::read_to_string(&at).ok().as_deref(), Some("all of it"));
        let _ = std::fs::remove_file(&at);
    }
    #[test]
    fn it_is_stopped_by_name_while_it_is_busy() {
        let (mut h, rx) = hands();
        let name = format!("wf-test-{}", std::process::id());
        h.send(&ToWorker::Begin { id: 4, given: Given { request: "r".into(), stop: name.clone(), ..Given::default() } });
        assert_eq!(next(&rx).1.as_deref(), Some("Ready"));
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        let t = Instant::now();
        h.stop(&name);
        assert_eq!(next(&rx).1.as_deref(), Some("stopped"));
        assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    }
}
