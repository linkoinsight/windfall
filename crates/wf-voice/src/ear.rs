//! The process that hears and speaks. One loop has all there is to decide; the microphone, the reading and the speaking are threads that tell it.
use crate::core::Core;
use crate::echo::Echo;
use crate::line::{FromEar, ToEar};
use crate::mic::{self, Came, Mic};
use crate::mouth::{Mouth, Told};
use crate::out::{self, Played};
use crate::reader::{self, Ask, Done};
use crate::sound::{RATE, Rate};
use crate::{Heard, Ill, Listen, Ways, packs};
use std::io::Write;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use wf_base::log::note;

enum To { App(ToEar), Gone, Mic(u64, Came), Read(Done), Mouth(Told) }

fn tell(m: &FromEar) {
    let mut line = m.line();
    line.push('\n');
    let mut out = std::io::stdout().lock();
    // Nobody listens any more: the app has ended.
    if out.write_all(line.as_bytes()).and_then(|_| out.flush()).is_err() { std::process::exit(0); }
}

pub fn run() -> i32 {
    full_speed();
    let (to, from) = channel();
    let app = to.clone();
    let _ = std::thread::Builder::new().name("app".into()).spawn(move || {
        wf_base::child::lines(std::io::stdin().lock(), 4 << 20, &mut |l| if let Some(m) = l.and_then(|l| ToEar::read(&String::from_utf8_lossy(l))) { let _ = app.send(To::App(m)); });
        let _ = app.send(To::Gone);
    });
    let mut ear = Ear::new(to);
    loop {
        match from.recv_timeout(ear.rest()) {
            Ok(To::Gone | To::App(ToEar::Quit)) | Err(RecvTimeoutError::Disconnected) => return 0,
            Ok(To::App(m)) => ear.asked(m),
            Ok(To::Mic(n, came)) => if n == ear.n { ear.came(came); },
            Ok(To::Read(d)) => ear.read(d),
            Ok(To::Mouth(t)) => ear.spoke(t),
            Err(RecvTimeoutError::Timeout) => {}
        }
        ear.look();
        // The app begins it again, and tells what was open to its end.
        if ear.core.is_stuck() { note("voice", "the engine hangs"); return 3; }
    }
}

struct Ear { to: Sender<To>, core: Core, reader: Sender<Ask>, mouth: Mouth, ways: Ways, mic: Option<Mic>, /** Which microphone: what still comes from the one before is not heard. */ n: u64, no_pack: bool, looked: Option<Instant>, told: Instant, sound: Instant,
    /** Our own voice in the microphone. Both are counted in samples since `start`: what comes next, and what goes out next. */ echo: Echo, start: Instant, mic_at: i64, out_at: i64, down: Rate }
impl Ear {
    fn new(to: Sender<To>) -> Ear {
        let back = to.clone();
        let reader = reader::start(move |d| { let _ = back.send(To::Read(d)); });
        let (ask, warm) = (reader.clone(), reader.clone());
        let core = Core::new(Box::new(|h| tell(&FromEar::Heard(h))), Box::new(move |j| { let _ = ask.send(Ask::Job(j)); }), Box::new(move |ours| { let _ = warm.send(Ask::Warm(ours)); }));
        let out = to.clone();
        let mouth = Mouth::start(move |t| { let _ = out.send(To::Mouth(t)); });
        #[allow(unused_mut)]
        let mut echo = Echo::new();
        #[cfg(debug_assertions)]
        { echo.off = crate::room::is_raw(); }
        Ear { to, core, reader, mouth, ways: Ways::default(), mic: None, n: 0, no_pack: false, looked: None, told: Instant::now(), sound: Instant::now(), echo, start: Instant::now(), mic_at: 0, out_at: 0, down: Rate::new(out::RATE, RATE) }
    }
    /// How long nothing has to be done when nothing comes. With the microphone closed that is for ever.
    fn rest(&self) -> Duration { Duration::from_millis(if self.core.is_busy() { 50 } else if self.core.is_open() { 500 } else { 3_600_000 }) }

    fn asked(&mut self, m: ToEar) {
        match m {
            ToEar::Ways(w) => {
                if w.microphone != self.ways.microphone { self.mic = None; }
                (self.core.wake, self.core.heard_as, self.core.always) = (w.wake.clone(), w.wake_heard_as.clone(), w.always.clone());
                let _ = self.reader.send(Ask::Ways(w.folder.clone(), w.languages.clone(), w.wake.clone(), w.always.clone()));
                self.mouth.ways(w.folder.clone(), w.languages.clone());
                self.ways = w;
                self.looked = None;
            }
            ToEar::Listen(l) => { self.core.set_listen(l); self.looked = None; }
            ToEar::Discard => self.core.discard(),
            ToEar::Likely(words) => { let _ = self.reader.send(Ask::Likely(words)); }
            ToEar::Say { piece, language, last } => self.mouth.say(piece, language, last),
            ToEar::Hush => self.mouth.hush(),
            ToEar::Quit => {}
        }
    }
    fn came(&mut self, c: Came) {
        match c {
            Came::Sound(x) => {
                self.sound = Instant::now();
                // It comes unevenly, but it is one sound: while something is taken out of it, it is counted on.
                let real = self.time(self.sound) - x.len() as i64;
                if !self.echo.is_on(self.mic_at) || (real - self.mic_at).abs() > RATE as i64 / 10 { self.mic_at = real; }
                let x = { let at = self.mic_at; self.mic_at += x.len() as i64; self.echo.clean(at, &x) };
                self.core.theirs = self.echo.theirs();
                self.core.hear(&x);
            }
            Came::Ill(i) => tell(&FromEar::Heard(Heard::Trouble(i))),
            Came::Well => tell(&FromEar::Heard(Heard::Well)),
        }
    }
    fn time(&self, t: Instant) -> i64 { (t.saturating_duration_since(self.start).as_secs_f64() * RATE as f64) as i64 }
    fn spoke(&mut self, t: Told) {
        match t {
            Told::NoVoice => tell(&FromEar::Heard(Heard::Trouble(Ill::NoVoice))),
            Told::Played(Played::Begins) => tell(&FromEar::Heard(Heard::WeSpeak(true))),
            Told::Played(Played::Over) => { let now = self.time(Instant::now()); self.echo.cut(now); self.core.we_are_quiet(); tell(&FromEar::Heard(Heard::WeSpeak(false))); }
            Told::Played(Played::Words(w)) => self.core.we_say(w),
            Told::Played(Played::Sound(when, x)) => {
                let when = self.time(when);
                if (when - self.out_at).abs() > RATE as i64 / 33 { self.out_at = when; self.down = Rate::new(out::RATE, RATE); }
                let x = self.down.add(&x);
                self.echo.sent(self.out_at, &x);
                self.out_at += x.len() as i64;
            }
        }
    }
    fn read(&mut self, d: Done) { if d.found.is_none() { self.looked = None; } self.core.found(d); }

    /// What has to be so after everything that happens.
    fn look(&mut self) {
        let open = self.core.is_open();
        if open && self.mic.is_none() {
            self.n += 1;
            let (to, n) = (self.to.clone(), self.n);
            self.sound = Instant::now();
            self.mic = Some(mic::open(self.ways.microphone.clone(), move |c| { let _ = to.send(To::Mic(n, c)); }));
        }
        if !open { self.mic = None; return; }
        if self.looked.is_none_or(|l| self.no_pack && l.elapsed() > Duration::from_secs(1)) { self.looked = Some(Instant::now()); self.is_it_all_here(); }
        // Nothing comes from the microphone any more, and something is not told to its end: as if it were quiet now.
        let quiet = self.sound.elapsed();
        if self.core.is_busy() && quiet > Duration::from_millis(400) { self.sound = Instant::now(); self.core.hear(&vec![0.0; (quiet.as_secs_f32().min(2.0) * RATE as f32) as usize]); }
        if self.told.elapsed() > Duration::from_secs(2) { self.told = Instant::now(); tell(&FromEar::Here); }
    }
    fn is_it_all_here(&mut self) {
        let ways = &self.ways;
        if !self.core.has_voice() { match std::fs::read(ways.folder.join(packs::VAD)).map_err(|e| e.to_string()).and_then(|b| tinyasr::Vad::from_onnx(&b).map_err(String::from)) {
            Ok(v) => { let mut s = tinyasr::VadState::new(); self.core.set_voice(Box::new(move |x| match x { Some(x) => v.chunk(&mut s, x), None => { s = tinyasr::VadState::new(); 0.0 } })); }
            Err(why) => if !self.no_pack { note("voice", format!("the finder of voices does not open: {why}")); }
        } }
        let missing = self.core.listen != Listen::Off && (!self.core.has_voice() || !ways.languages.iter().any(|l| packs::hears(l, &ways.languages, &ways.folder)));
        if missing != self.no_pack { self.no_pack = missing; tell(&FromEar::Heard(if missing { Heard::Trouble(Ill::NoPack) } else { Heard::Well })); }
    }
}

/// A process without a window is put on the slow cores of some computers, and there everything takes three times as long.
fn full_speed() {
    use windows::Win32::System::Threading::*;
    let how = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    // SAFETY: it reads `how`, told with its size, and keeps nothing.
    let _ = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, std::ptr::from_ref(&how).cast(), size_of_val(&how) as u32) };
}
