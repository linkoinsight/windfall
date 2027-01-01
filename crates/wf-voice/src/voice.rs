//! The app's end: keeps the process, starts it anew when it falls, and tells it then the same as before.
use crate::line::{FromEar, ToEar};
use crate::{Heard, Ill, Listen, Ways, packs};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use wf_base::child::{self, Child};
use wf_base::log::note;

/// The microphone is open while it is not Off, and what was said a second before is kept, so that the first word is never cut. Nothing here waits.
/// The process is there from the beginning once a pack is: starting it can take most of a second, too long for the first word, and at rest it holds 2 MB.
/// Else it is started with the first thing asked of it, and again when it falls: then it is told the same as before, and nobody has to know. One
/// that falls three times in ten seconds is let be until something is asked of it again, and that is told as [`Ill::Other`].
#[derive(Clone)]
pub struct Voice { to: Arc<Line> }
struct Line(Sender<To>);
impl Drop for Line { fn drop(&mut self) { let _ = self.0.send(To::Gone); } }
enum To { Ear(ToEar), /** Let go of when it is done. */ End(Sender<()>), /** The last one who could ask has gone. */ Gone, /** From the process with this number. */ Came(u64, FromEar), Fell(u64) }

impl Voice {
    pub fn start(w: Ways, tell: Box<dyn Fn(Heard) + Send + Sync>) -> Voice {
        let (to, from) = channel();
        let mut k = Keeper { to: to.clone(), tell, ways: w, listen: Listen::Off, likely: Vec::new(), it: None, n: 0, falls: VecDeque::new(), open: false, to_say: false, speaking: false, silent: 0, is_ill: false };
        let _ = std::thread::Builder::new().name("voice".into()).spawn(move || { if k.is_used() { k.start(); } loop {
            // Counted in steps and not in time: after the computer has slept only one of them has gone.
            let wait = if k.it.is_some() && (k.listen != Listen::Off || k.speaking) { Duration::from_secs(1) } else { Duration::from_secs(3600) };
            match from.recv_timeout(wait) {
                Ok(To::Ear(m)) => k.ask(m),
                Ok(To::Came(n, m)) => if k.it.as_ref().is_some_and(|i| i.n == n) { k.came(m); },
                Ok(To::Fell(n)) => if k.it.as_ref().is_some_and(|i| i.n == n) { k.fell("ended by itself"); },
                Ok(To::End(_done)) => k.quit(),
                Ok(To::Gone) | Err(RecvTimeoutError::Disconnected) => return k.quit(),
                Err(RecvTimeoutError::Timeout) => { k.silent += 1; if k.silent > 6 { k.fell("hung"); } }
            }
        } });
        Voice { to: Arc::new(Line(to)) }
    }
    fn ask(&self, m: ToEar) { let _ = self.to.0.send(To::Ear(m)); }
    pub fn set(&self, w: Ways) { self.ask(ToEar::Ways(w)); }
    pub fn listen(&self, l: Listen) { self.ask(ToEar::Listen(l)); }
    /// What is being said now is not for us (Esc while the keys are held): nothing more is told of it.
    pub fn discard(&self) { self.ask(ToEar::Discard); }
    /// Names that are likely now: of windows, programs, controls, people.
    pub fn likely(&self, names: Vec<String>) { self.ask(ToEar::Likely(names)); }
    /// Said as it comes: sentences are spoken as soon as they are whole. After the last piece [`Heard::WeSpeak`]\(false) always comes, also when nothing could be said. In the language of the text when none is given; with Windows' own voice for
    /// that language where ours is not there yet.
    pub fn say(&self, piece: &str, language: Option<&str>, is_last: bool) { self.ask(ToEar::Say { piece: piece.into(), language: language.map(Into::into), last: is_last }); }
    /// Quiet within 30 ms.
    pub fn hush(&self) { self.ask(ToEar::Hush); }
    /// Closes the microphone and ends the process. Waits for it, half a second at most: a new Windfall that is put in our place would find both still taken.
    pub fn end(&self) { let (done, is_done) = channel(); if self.to.0.send(To::End(done)).is_ok() { let _ = is_done.recv_timeout(Duration::from_millis(500)); } }
}

struct Running { n: u64, child: Child, line: Sender<String> }
struct Keeper {
    to: Sender<To>, tell: Box<dyn Fn(Heard) + Send + Sync>,
    ways: Ways, listen: Listen, likely: Vec<String>,
    it: Option<Running>, n: u64, falls: VecDeque<Instant>,
    /** Somebody was told to speak, and not yet what was said. */ open: bool, /** Something is to be said, and its end was not told. */ to_say: bool, speaking: bool, /** Seconds without a sign. */ silent: u32, /** It was told that nothing goes any more. */ is_ill: bool,
}
impl Keeper {
    fn send(&self, m: &ToEar) { if let Some(i) = &self.it { let _ = i.line.send(m.line()); } }
    fn ask(&mut self, m: ToEar) {
        match &m {
            ToEar::Ways(w) => { if *w == self.ways { return; } self.ways = w.clone(); }
            ToEar::Listen(l) => { if self.listen == *l { return; } self.listen = *l; self.silent = 0; }
            ToEar::Likely(l) => { if *l == self.likely { return; } self.likely = l.clone(); }
            ToEar::Discard => self.open = false,
            ToEar::Say { .. } => self.to_say = true,
            ToEar::Hush if !self.speaking => self.close_said(),
            _ => {}
        }
        // The rest is nothing to begin for.
        let wanted = matches!(m, ToEar::Ways(_)) && self.is_used() || matches!(&m, ToEar::Listen(l) if *l != Listen::Off) || matches!(m, ToEar::Say { .. });
        if self.it.is_none() && (!wanted || !self.start() || matches!(m, ToEar::Listen(_) | ToEar::Ways(_))) { if self.it.is_none() { self.close_said(); } return; }
        self.send(&m);
    }
    fn is_used(&self) -> bool { self.ways.languages.iter().any(|l| packs::hears(l, &self.ways.languages, &self.ways.folder)) }
    /// With everything it has to know, how it is to listen too.
    fn start(&mut self) -> bool {
        let program = std::env::var_os("WINDFALL_EAR").map(PathBuf::from).or_else(|| std::env::current_exe().ok()).unwrap_or_default();
        let args = ["--ear".to_string()];
        let folder = program.parent().map(PathBuf::from).unwrap_or_default();
        let mut child = match Child::start(&child::How::new(&program, &args, &folder)) { Ok(c) => c, Err(e) => { note("voice", format!("the ear does not start: {}", e.message())); self.listen = Listen::Off; self.is_ill = true; (self.tell)(Heard::Trouble(Ill::Other)); return false; } };
        self.n += 1;
        let n = self.n;
        let (line, lines) = channel::<String>();
        let (input, output, errors) = (child.input.take(), child.output.take(), child.errors.take());
        // A process that hangs does not read: this thread may stand still then, and ends when the process is ended.
        std::thread::spawn(move || if let Some(mut to) = input { for l in lines { if to.write_all(l.as_bytes()).and_then(|_| to.write_all(b"\n")).is_err() { break; } } });
        let to = self.to.clone();
        std::thread::spawn(move || { if let Some(from) = output { child::lines(from, 4 << 20, &mut |l| if let Some(m) = l.and_then(|l| FromEar::read(&String::from_utf8_lossy(l))) { let _ = to.send(To::Came(n, m)); }); } let _ = to.send(To::Fell(n)); });
        // Where it fell, and not why: that line can hold what somebody said.
        std::thread::spawn(move || if let Some(from) = errors { child::lines(from, 1 << 16, &mut |l| if let Some(l) = l.map(String::from_utf8_lossy).filter(|l| l.contains("panicked at ")) { note("voice", l.trim()); }); });
        self.it = Some(Running { n, child, line });
        self.silent = 0;
        self.send(&ToEar::Ways(self.ways.clone()));
        if !self.likely.is_empty() { self.send(&ToEar::Likely(self.likely.clone())); }
        if self.listen != Listen::Off { self.send(&ToEar::Listen(self.listen)); }
        true
    }
    fn came(&mut self, m: FromEar) {
        self.silent = 0;
        if std::mem::take(&mut self.is_ill) { (self.tell)(Heard::Well); }
        let FromEar::Heard(h) = m else { return };
        match &h { Heard::Speaks => self.open = true, Heard::Whole { .. } => self.open = false, Heard::WeSpeak(true) => self.speaking = true, Heard::WeSpeak(false) => return self.close_said(), _ => {} }
        (self.tell)(h);
    }
    /// What had begun has to end for the app too.
    fn close(&mut self) {
        if std::mem::take(&mut self.open) { (self.tell)(Heard::Whole { text: String::new(), language: String::new(), sure: 0.0 }); }
        self.close_said();
    }
    /// Told once for each time it was begun or asked for.
    fn close_said(&mut self) { if std::mem::take(&mut self.speaking) | std::mem::take(&mut self.to_say) { (self.tell)(Heard::WeSpeak(false)); } }
    fn fell(&mut self, how: &str) {
        if let Some(i) = self.it.take() { note("voice", format!("the ear {how}: {:?}", i.child.code(Duration::from_millis(20)))); i.child.end(); }
        self.close();
        self.falls.push_back(Instant::now());
        self.falls.retain(|f| f.elapsed() < Duration::from_secs(10));
        if self.listen == Listen::Off && !self.is_used() { return; }
        if self.falls.len() < 3 { self.start(); return; }
        self.falls.clear();
        if std::mem::take(&mut self.listen) != Listen::Off { self.is_ill = true; (self.tell)(Heard::Trouble(Ill::Other)); }
    }
    fn quit(&mut self) {
        self.listen = Listen::Off;
        self.send(&ToEar::Quit);
        if let Some(i) = self.it.take().filter(|i| i.child.code(Duration::from_millis(300)).is_none()) { i.child.end(); }
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    #[test]
    fn when_it_has_ended_nothing_goes_on() {
        // There is no such program: nothing is started, and all that is asked is answered at once. Nobody else here looks at this name.
        // SAFETY: on Windows this may be done whatever other threads do, says its documentation.
        unsafe { std::env::set_var("WINDFALL_EAR", "Z:\\there is none.exe") };
        for _ in 0..5 {
            let told = Arc::new(Mutex::new(Vec::new()));
            let its = told.clone();
            let v = Voice::start(Ways::default(), Box::new(move |h| { std::thread::sleep(Duration::from_millis(60)); its.lock().unwrap().push(h); }));
            v.say("Hello.", Some("en"), true);
            let t = Instant::now();
            v.end();
            // On a computer that is busy it rightly gives up after its half second, and then nothing is shown by it.
            if t.elapsed() < Duration::from_millis(450) { assert_eq!(*told.lock().unwrap(), [Heard::Trouble(Ill::Other), Heard::WeSpeak(false)]); break; }
        }
        // And it is not waited for one that has hung.
        let v = Voice::start(Ways::default(), Box::new(|_| std::thread::sleep(Duration::from_secs(3))));
        v.say("Hello.", Some("en"), true);
        let t = Instant::now();
        v.end();
        assert!((400..1500).contains(&t.elapsed().as_millis()), "{:?}", t.elapsed());
    }
}
