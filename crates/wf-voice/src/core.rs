//! What is made of the sound: when somebody speaks, when they are done, and what is told of it. It reckons in samples and not in time, waits for nothing, and
//! knows neither the microphone nor the engine.
use crate::phrase;
use crate::reader::{Done, Found, Job, Kind};
use crate::sound::{RATE, loud};
use crate::{Heard, Listen};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sound is looked at in these steps: 32 ms.
pub const STEP: usize = 512;
const fn ms(n: u64) -> u64 { n * RATE as u64 / 1000 }
/// A voice begins above the first and ends below the second.
const ON: f32 = 0.5;
const OFF: f32 = 0.35;
/// What is given to the engine from before the voice: without it the first word can get lost.
const BEFORE: u64 = ms(300);
/// What is kept while nobody speaks.
const KEPT: u64 = ms(1200);
/// So much quiet, and it is read. Shorter ones are inside of words.
const QUIET: u64 = ms(224);
/// The longest wait for them to go on.
const LONGEST: u64 = ms(1200);
/// Nothing that was said in the first one was a word: it is over sooner.
const NO_WORDS: u64 = ms(500);
/// Between two readings for the eye, and how long somebody has to have spoken before the first.
const LIVE: u64 = ms(400);
/// From here on a long one is finished piece by piece, at a pause, and from there on without one.
const LONG: u64 = ms(7000);
const TOO_LONG: u64 = ms(14_000);
/// The same where a second of sound takes longer than SLOW to read: what is left to be read at the end is what they wait for.
const SLOW: f32 = 0.08;
const SLOW_LONG: u64 = ms(3500);
const SLOW_TOO_LONG: u64 = ms(8000);
/// The next piece is read with this much from before it: the engine then knows whether a new sentence begins.
const CONTEXT: u64 = ms(2000);
/// After the keys are let go.
const AFTER: u64 = ms(250);

/// One utterance. All places are counted in samples since the microphone was opened first.
struct Said {
    n: u64,
    /** Where the voice began, when it has. */ begun: Option<u64>,
    /** Up to where it was heard last. */ last: u64,
    /** What is not finished yet is read from here … */ open: u64,
    /** … and only words that were said after this belong to it. */ edge: u64, /** The last ones of before that. */ tail: Vec<String>,
    done: String,
    /** Quiet places inside: from, to. */ pauses: Vec<(u64, u64)>,
    /** What is being read: up to where, and where the next piece begins. */ job: Option<Reading>,
    next_live: u64,
    shown: String,
    /** What it is when nothing more comes, and how long to wait for that. */ end: Option<(Found, u64)>,
    told: bool,
    /** The keys are, or were, held. */ held: bool, /** Then it is over here. */ over: Option<u64>,
    /** Nobody knows of it yet: it may be the phrase that wakes. */ asleep: Option<Asleep>,
    found: Found,
    /** It began while we were speaking, so our own words are taken out; and nobody knows yet whether anything else is in it. */ over_us: bool, doubt: bool, /** What was written the last time, meanwhile. */ before: String, /** For how many steps it has been clearly louder than what is left of us. */ clear: u64,
}
struct Reading { id: u64, kind: Kind, gone: Arc<AtomicBool>, to: u64, next: u64, asked: u64 }
/// How far the first try reaches, and whether there is still something to be tried.
struct Asleep { until: u64, tries: u8 }

/// How likely 32 ms are a voice, by what came before it. With nothing given it forgets that.
pub type Voice = Box<dyn FnMut(Option<&[f32]>) -> f32>;

/// Tells the app. What belongs to the next one waits until the one before it is told to its end.
struct Teller { to: Box<dyn FnMut(Heard)>, waits: bool, waiting: Vec<Heard> }
impl Teller {
    fn to(&mut self, h: Heard) { if self.waits && !matches!(h, Heard::Level(_)) { self.waiting.push(h); } else { (self.to)(h); } }
    fn go_on(&mut self) { self.waits = false; for h in std::mem::take(&mut self.waiting) { (self.to)(h); } }
}

pub struct Core {
    pub listen: Listen,
    pub wake: Option<String>, pub heard_as: Vec<String>, pub always: Vec<String>,
    /** What we are saying, the last sentences, and until when it can be heard: for ever while we speak. */ ours: Vec<String>, we_until: u64, /** How much of what is heard is not us, 0 to 1, when that is known. */ pub theirs: Option<f32>,
    tell: Teller, ask: Box<dyn FnMut(Job)>, /** Somebody speaks, or is about to; and whether it is to us. */ warm: Box<dyn FnMut(bool)>,
    /** None while it is not there. */ voice: Option<Voice>, /** Steps in a row in which nothing was. */ still: u32, /** How loud the room is by itself: falls at once and rises slowly. */ room: f32,
    sound: Vec<f32>, /** Where `sound` begins. */ base: u64, at: u64,
    /** Steps in a row that were a voice. */ run: u64, quiet: u64, speaking: bool,
    said: Option<Said>, /** The keys were pressed again while this one was still being read. */ closing: Option<Said>, deaf: bool, n: u64,
    /** How long one second took to read lately, for the eye and to count; long until it is known. */ pace: [f32; 2],
}

impl Core {
    pub fn new(tell: Box<dyn FnMut(Heard)>, ask: Box<dyn FnMut(Job)>, warm: Box<dyn FnMut(bool)>) -> Core {
        Core { listen: Listen::Off, wake: None, heard_as: Vec::new(), always: Vec::new(), ours: Vec::new(), we_until: 0, theirs: None, tell: Teller { to: tell, waits: false, waiting: Vec::new() }, ask, warm, voice: None, still: 0, room: 1.0, sound: Vec::new(), base: 0, at: 0, run: 0, quiet: 0, speaking: false, said: None, closing: None, deaf: false, n: 0, pace: [0.0, 1.0] }
    }
    pub fn set_voice(&mut self, v: Voice) { self.voice = Some(v); }
    pub fn has_voice(&self) -> bool { self.voice.is_some() }
    /// Something is being said, and not all of it is told.
    pub fn is_busy(&self) -> bool { self.said.is_some() || self.closing.is_some() }
    /// Something was given to be read and nothing came back, for longer than anything takes: the engine hangs.
    pub fn is_stuck(&self) -> bool { [&self.said, &self.closing].into_iter().flatten().any(|s| s.job.as_ref().is_some_and(|j| self.at > j.asked + ms(30_000))) }
    /// Whether sound is still wanted.
    pub fn is_open(&self) -> bool { self.listen != Listen::Off || self.said.is_some() }

    pub fn set_listen(&mut self, l: Listen) {
        if l == self.listen { return; }
        self.listen = l;
        self.deaf = false;
        if matches!(l, Listen::Held | Listen::Talk) { (self.warm)(true); }
        if l == Listen::Held {
            // What is being said already belongs to it, also when the keys were let go only a moment ago.
            let at = self.at;
            if let Some(s) = self.said.as_mut().filter(|s| s.over.is_none_or(|o| at < o)) {
                let news = s.begun.is_some() && (s.doubt || s.asleep.is_some());
                (s.held, s.doubt, s.over_us, s.over, s.asleep) = (true, false, false, None, None);
                self.goes_on();
                if news { self.tell.to(Heard::Speaks); }
            } else {
                self.close();
                if let Some(s) = self.said.take() { self.closing = Some(s); self.tell.waits = true; }
                self.begin(None);
            }
        } else if let Some(s) = self.said.as_mut().filter(|s| s.held) {
            s.over.get_or_insert(self.at + AFTER);
        } else if l != Listen::Talk || self.said.as_ref().is_some_and(|s| s.asleep.is_some()) { self.forget(); }
        if l == Listen::Off && self.said.is_none() { self.rest(); }
    }
    /// What is being said is not for us.
    pub fn discard(&mut self) { self.deaf = self.said.is_some() || self.listen == Listen::Held; self.forget(); if self.listen == Listen::Off { self.rest(); } }
    /// What was still being read is told as far as it is known.
    fn close(&mut self) {
        let Some(s) = self.closing.take() else { return };
        if let Some(j) = &s.job { j.gone.store(true, Ordering::Relaxed); }
        (self.tell.to)(Heard::Whole { text: s.shown, language: s.found.language, sure: 0.5 });
        self.tell.go_on();
    }
    fn forget(&mut self) { self.stop_reading(); self.said = None; }
    /// The microphone is closed: nothing of before belongs to what comes.
    fn rest(&mut self) { self.sound.clear(); self.base = self.at; (self.run, self.quiet, self.speaking, self.deaf, self.room) = (0, 0, false, false, 1.0); if let Some(v) = &mut self.voice { v(None); } }
    fn stop_reading(&mut self) { if let Some(Reading { gone, .. }) = self.said.as_mut().and_then(|s| s.job.take()) { gone.store(true, Ordering::Relaxed); } }

    /// We say this from now on.
    pub fn we_say(&mut self, words: String) { self.we_until = u64::MAX; if self.ours.len() > 7 { self.ours.remove(0); } self.ours.push(words); }
    /// Not any more. The last of it is still in the air, and on its way through Windows.
    pub fn we_are_quiet(&mut self) { self.we_until = self.at + AFTER; }

    pub fn hear(&mut self, x: &[f32]) {
        if !self.is_open() { return; }
        // Nothing is read for so long.
        if self.closing.as_ref().and_then(|s| s.over).is_some_and(|o| self.at > o + ms(40_000)) { self.close(); }
        self.sound.extend_from_slice(x);
        while let Some(step) = self.sound.get((self.at - self.base) as usize..).and_then(|s| s.get(..STEP)) {
            let l = loud(step);
            if matches!(self.listen, Listen::Talk | Listen::Held) { self.tell.to(Heard::Level(level(l))); }
            // Real silence costs nothing, once the one that finds voices has seen that it is quiet: else it still thinks of the last word when the next begins.
            // While only the phrase is waited for, for hours, neither does a room that is as loud as before.
            self.room = (self.room * 1.002).min(l.max(1e-5));
            self.still = if l < 0.0002 || self.listen == Listen::Wake && self.said.is_none() && l < self.room * 2.0 { self.still.saturating_add(1) } else { 0 };
            if let Some(v) = self.voice.as_mut().filter(|_| self.still == 10) { v(None); }
            let p = if self.still >= 10 { 0.0 } else { self.voice.as_mut().map_or(0.0, |v| v(Some(step))) };
            // What is left of our own voice is none.
            let p = if self.at < self.we_until && self.theirs.is_some_and(|t| t < 0.1) { 0.0 } else { p };
            self.at += STEP as u64;
            self.step(p);
            if !self.is_open() { self.rest(); return; }
        }
        let wanted = self.said.as_ref().map_or(self.at.saturating_sub(KEPT), |s| s.open.min(self.at.saturating_sub(KEPT)));
        // Not at every step: moving what is left costs more than keeping it.
        if wanted > self.base + 4 * RATE as u64 || self.said.is_none() && wanted > self.base + ms(500) { self.sound.drain(..((wanted - self.base) as usize).min(self.sound.len())); self.base = wanted; }
    }
    fn step(&mut self, p: f32) {
        self.run = if p > ON { self.run + 1 } else { 0 };
        self.speaking = if self.speaking { p > OFF } else { p > ON };
        // One step alone can be a click.
        let sure = self.run >= 2 || p > 0.9;
        if !self.speaking { self.quiet += STEP as u64; }
        if self.deaf {
            if self.speaking { self.quiet = 0; } else if self.quiet >= ms(400) && self.listen != Listen::Held { self.deaf = false; }
            return;
        }
        let from = self.at - self.run.max(1) * STEP as u64;
        let Some(s) = self.said.as_mut() else {
            if self.speaking { self.quiet = 0; }
            if sure && self.listen != Listen::Off { self.begin(Some(from)); }
            return;
        };
        if self.speaking && (self.quiet < QUIET || sure) {
            if s.begun.is_none() {
                if !sure { return; }
                (s.begun, s.open) = (Some(from), s.open.max(from.saturating_sub(BEFORE)));
                s.edge = s.open;
                s.next_live = from + LIVE;
                self.tell.to(Heard::Speaks);
            } else if self.quiet >= ms(192) { s.pauses.push((s.last, from)); }
            if self.quiet >= QUIET { self.goes_on(); }
            self.quiet = 0;
            if let Some(s) = self.said.as_mut() { s.last = self.at; }
        }
        self.somebody_after_all(from);
        self.look();
    }
    /// It began as what is left of our own voice, and now somebody speaks.
    fn somebody_after_all(&mut self, from: u64) {
        let Some(s) = self.said.as_mut().filter(|s| s.doubt) else { return };
        let Some(theirs) = self.theirs else { return };
        if !self.speaking || theirs < 0.12 { s.clear = 0; return; }
        if theirs > 0.3 { s.clear += 1; }
        if s.clear < 4 { return; }
        // From here on it is theirs, whatever the words are: they may say what we say.
        (s.doubt, s.over_us) = (false, false);
        let from = from.max(self.at.saturating_sub(8 * STEP as u64)).max(s.begun.unwrap_or(0));
        s.begun = Some(from);
        s.open = s.open.max(from.saturating_sub(BEFORE));
        s.edge = s.open;
        s.pauses.clear();
        s.next_live = from + LIVE;
        match &mut s.asleep { Some(a) => *a = Asleep { until: from + ms(1500), tries: 0 }, None => self.tell.to(Heard::Speaks) }
        self.stop_reading();
    }

    fn begin(&mut self, voice: Option<u64>) {
        self.n += 1;
        let from = voice.unwrap_or(self.at).saturating_sub(BEFORE).max(self.base);
        let asleep = matches!(self.listen, Listen::Wake | Listen::Phrase).then(|| Asleep { until: voice.unwrap_or(self.at) + ms(1500), tries: 0 });
        let over_us = self.at < self.we_until && self.listen != Listen::Held;
        if !over_us { self.ours.clear(); }
        if voice.is_some() { (self.warm)(asleep.is_none()); if asleep.is_none() && !over_us { self.tell.to(Heard::Speaks); } }
        self.said = Some(Said { n: self.n, begun: voice, last: self.at, open: from, edge: from, tail: Vec::new(), done: String::new(), pauses: Vec::new(), job: None, next_live: voice.unwrap_or(self.at) + LIVE, shown: String::new(), end: None, told: false, held: self.listen == Listen::Held, over: None, asleep, found: Found::default(), over_us, doubt: over_us, before: String::new(), clear: 0 });
    }
    /// It was not the end after all.
    fn goes_on(&mut self) {
        if self.said.as_ref().is_some_and(|s| s.job.as_ref().is_some_and(|j| j.kind == Kind::Final)) { self.stop_reading(); }
        let Some(s) = self.said.as_mut() else { return };
        s.end = None;
        if std::mem::take(&mut s.told) { self.tell.to(Heard::GoesOn); }
        s.next_live = s.next_live.max(self.at + ms(100));
    }

    /// Asks for what is wanted now, and ends what is over.
    fn look(&mut self) {
        let (at, quiet) = (self.at, self.quiet);
        let Some(s) = self.said.as_mut() else { return };
        if let Some(over) = s.over {
            if at < over || s.end.is_some() || s.job.as_ref().is_some_and(|j| j.kind == Kind::Final) { return; }
            // Nobody was heard: nothing is read, or words would be made of noise.
            if s.begun.is_none() { return self.whole(); }
            let to = at.min(s.last + ms(320));
            return self.read(Kind::Final, to, 0);
        }
        let Some(begun) = s.begun else {
            // The keys are held and nobody speaks: only the last moments can matter.
            s.open = s.open.max(at.saturating_sub(BEFORE + ms(200)));
            return;
        };
        if let Some(a) = &s.asleep {
            if a.tries < 9 && s.job.is_none() && (at >= a.until || quiet >= QUIET) { let to = at.min(a.until.max(begun + QUIET)); return self.read(Kind::Wake, to, 0); }
            if s.job.is_none() && quiet >= ms(320) { self.said = None; }
            return;
        }
        if quiet >= QUIET && !s.held {
            match &s.end {
                None if s.job.as_ref().is_none_or(|j| j.kind != Kind::Final) => { let to = s.last + QUIET; self.read(Kind::Final, to, 0); }
                Some((_, wait)) if quiet >= *wait => self.whole(),
                _ => {}
            }
            return;
        }
        if s.job.is_some() { return; }
        // What comes after a pause can begin a little later than now.
        let long = at.saturating_sub(s.edge.max(begun));
        let (most, too_long) = if self.pace.iter().any(|p| *p > SLOW) { (SLOW_LONG, SLOW_TOO_LONG) } else { (LONG, TOO_LONG) };
        if long > most {
            // The longest pause of those that leave enough on both sides.
            let first = s.edge.max(begun) + ms(2500);
            let pause = s.pauses.iter().copied().filter(|p| p.0 > first).max_by_key(|p| p.1 - p.0);
            if let Some((from, to)) = pause { return self.read(Kind::Part, from + (to - from).min(QUIET), to + ms(120)); }
            if long > too_long { let cut = self.quietest(at.saturating_sub(ms(5000)), at.saturating_sub(ms(1000))); return self.read(Kind::Part, cut + ms(700), cut + ms(300)); }
        }
        // Less often where reading is slow: never more than a third of the time.
        if at >= s.next_live && quiet < ms(100) { self.read(Kind::Live, at, 0); }
    }
    /// The middle of the 60 ms where it was least loud.
    fn quietest(&self, from: u64, to: u64) -> u64 {
        let (w, i) = (ms(60) as usize, |p: u64| p.saturating_sub(self.base) as usize);
        let (from, to) = (i(from).min(self.sound.len()), i(to).min(self.sound.len()));
        let best = (from..to.saturating_sub(w)).step_by(160).min_by(|a, b| loud(&self.sound[*a..*a + w]).total_cmp(&loud(&self.sound[*b..*b + w])));
        self.base + (best.unwrap_or(from) + w / 2) as u64
    }
    fn read(&mut self, kind: Kind, to: u64, next: u64) {
        self.stop_reading();
        self.n += 1;
        let Some(s) = self.said.as_mut() else { return };
        let i = |p: u64| (p.saturating_sub(self.base) as usize).min(self.sound.len());
        let mut sound = self.sound[i(s.open)..i(to).max(i(s.open))].to_vec();
        // The last word is only written when there is quiet after it.
        if kind != Kind::Live { let quiet = to.saturating_sub(s.last.min(to)); sound.resize(sound.len() + QUIET.saturating_sub(quiet) as usize, 0.0); }
        let gone = Arc::new(AtomicBool::new(false));
        s.job = Some(Reading { id: self.n, kind, gone: gone.clone(), to, next, asked: self.at });
        if kind == Kind::Live { s.next_live = self.at + LIVE; }
        let voice = s.begun.unwrap_or(s.open).saturating_sub(s.open) as usize;
        (self.ask)(Job { id: self.n, said: s.n, kind, sound, voice, gone });
    }

    /// What a reading found.
    pub fn found(&mut self, d: Done) {
        if self.closing.as_ref().is_some_and(|s| s.job.as_ref().is_some_and(|j| j.id == d.id)) {
            let next = std::mem::replace(&mut self.said, self.closing.take());
            self.tell.waits = false;
            self.is_found(d);
            self.said = next;
            self.tell.go_on();
        } else { self.is_found(d); }
        if self.said.is_none() && self.listen == Listen::Off { self.rest(); }
    }
    fn is_found(&mut self, d: Done) {
        let Some(s) = self.said.as_mut().filter(|s| s.job.as_ref().is_some_and(|j| j.id == d.id)) else { return };
        let Some(Reading { kind, to, next, .. }) = s.job.take() else { return };
        let mut f = d.found.unwrap_or_default();
        let open = s.open;
        let when = |at: f32| open + (at * RATE as f32) as u64;
        if kind == Kind::Wake { return self.woken(f); }
        f.read.words.drain(..phrase::joint(&s.tail, &f.read.words, (s.edge - open) as f32 / RATE as f32).min(f.read.words.len()));
        if s.over_us {
            let theirs = phrase::theirs(&f.read.words, &self.ours, &self.always);
            let (stop, other) = phrase::is_somebody(&f.read.words, &theirs, &self.always);
            let mut theirs = theirs.into_iter();
            f.read.words.retain(|_| theirs.next().unwrap_or(true));
            let new = phrase::bare(&f.read.text());
            // Where loudness cannot tell it the words have to, and what is left of us in the first seconds makes other words each time.
            if s.doubt && (stop || other && self.theirs.is_none() && !s.before.is_empty() && new.starts_with(s.before.get(..s.before.len().div_ceil(2)).unwrap_or(&s.before))) { s.doubt = false; if s.asleep.is_none() { self.tell.to(Heard::Speaks); } }
            // Only ourselves, so far or to the end.
            if s.doubt {
                if kind == Kind::Final { return self.forget(); }
                s.before = new;
                s.next_live = s.next_live.max(self.at + (d.took.as_secs_f32() * 2.0 * RATE as f32) as u64);
                // It is not kept: whoever begins now is not to be behind a minute of us.
                s.open = s.open.max(self.at.saturating_sub(ms(3000)));
                s.edge = s.open;
                return;
            }
        }
        let took = d.took.as_secs_f32() * RATE as f32;
        self.pace[usize::from(kind != Kind::Live)] = took / to.saturating_sub(open).max(RATE as u64) as f32;
        match kind {
            Kind::Live => {
                s.next_live = s.next_live.max(self.at + (took * 2.0) as u64);
                let text = join(&s.done, &f.read.text());
                if !text.is_empty() && text != s.shown { s.shown.clone_from(&text); let sure = firm(&s.done).min(text.chars().count()); self.tell.to(Heard::SoFar { text, sure }); }
            }
            Kind::Part => {
                // After a pause all of it is before the edge, whatever the engine thinks of when it was.
                if to > next { f.read.words.retain(|w| when(w.at) < next); }
                if !f.read.words.is_empty() { s.tail = f.read.words.iter().rev().take(3).rev().map(|w| w.text.clone()).collect(); }
                s.done = join(&s.done, &f.read.text());
                s.found.language = f.language;
                s.found.read.words.append(&mut f.read.words);
                (s.edge, s.open) = (next, next.saturating_sub(CONTEXT).max(s.open));
                s.pauses.retain(|p| p.1 > next);
            }
            Kind::Final => {
                let text = join(&s.done, &f.read.text());
                let wait = if text.is_empty() { NO_WORDS } else { patience(&text, f.read.over) };
                let over = s.over.is_some();
                if !text.is_empty() && !over && self.quiet < wait { s.told = true; self.tell.to(Heard::Maybe { text, language: f.language.clone() }); }
                if let Some(s) = self.said.as_mut() { s.end = Some((f, wait)); }
                if over || self.quiet >= wait { self.whole(); }
            }
            Kind::Wake => {}
        }
    }
    fn whole(&mut self) {
        let Some(s) = self.said.take() else { return };
        let (last, _) = s.end.unwrap_or_default();
        let text = join(&s.done, &last.read.text());
        let language = if last.language.is_empty() { s.found.language } else { last.language };
        let mut all = s.found.read;
        all.words.extend(last.read.words);
        self.tell.to(Heard::Whole { text, language, sure: all.sure() });
    }
    /// The first words of somebody who may be speaking to us.
    fn woken(&mut self, f: Found) {
        let Some(s) = self.said.as_mut() else { return };
        let Some(a) = s.asleep.as_mut() else { return };
        let ended = self.quiet >= QUIET;
        if self.listen == Listen::Phrase {
            // Tried out: what is written of it is what has to be found again.
            let sure = f.read.sure();
            self.said = None;
            self.deaf = !ended;
            return self.tell.to(Heard::Whole { text: f.read.text(), language: f.language, sure });
        }
        let phrase = self.wake.as_deref().unwrap_or("");
        // Said by ourselves it wakes nobody.
        let ours = s.over_us && !phrase::theirs(&f.read.words, &self.ours, &[]).contains(&true);
        match phrase::woken(&f.read.words, phrase, &self.heard_as).filter(|_| !ours) {
            Some(n) => {
                let words = &f.read.words;
                let last = words.get(n - 1).map_or(0.0, |w| w.at);
                // Halfway to the next word, when there is one: the same words are written a little sooner or later each time.
                let edge = words.get(n).map_or(last + 0.1, |w| (last + w.at) / 2.0);
                s.edge = s.open + (edge * RATE as f32) as u64;
                s.tail = words.iter().take(n).map(|w| w.text.clone()).collect();
                (s.asleep, s.doubt) = (None, false);
                self.tell.to(Heard::Woken);
                (self.warm)(true);
                if ended && words.len() == n { self.said = None; return; }
                self.tell.to(Heard::Speaks);
                self.look();
            }
            // A long phrase, said slowly: once more when there is more of it.
            None if !ended && a.tries < 2 && phrase::may_become(&f.read.words, phrase) => { a.tries += 1; a.until = self.at + ms(700); }
            None => a.tries = 9,
        }
    }
}

/// How long to wait whether they go on: `over` is the engine's own judgement, where the pack has one (English, Spanish, Italian, Portuguese, Russian, Ukrainian);
/// elsewhere the mark at the end has to do. Weighed on 206 pauses in read sentences: at the end it waits 0.6 s in the mean, and 7 pauses inside of a clip were
/// longer than it waited, most of them between two sentences.
fn patience(text: &str, over: Option<f32>) -> u64 {
    let marked = text.ends_with(['.', '?', '!', '…', '"', '»', '”', ';']) && !text.ends_with("...");
    let wait = match over { Some(p) if p >= 0.9 => 450, Some(p) if p >= 0.6 => 700, Some(p) if p >= 0.3 => 1000, Some(_) => 1200, None if marked => 650, None => 1100 };
    ms(if marked { wait } else { wait.max(1000) }).min(LONGEST)
}
/// What is finished and what comes after it. A full stop was too much when it goes on with a small letter.
fn join(done: &str, more: &str) -> String {
    if done.is_empty() || more.is_empty() { return [done, more].concat(); }
    let done = if more.starts_with(char::is_lowercase) { done.strip_suffix('.').unwrap_or(done) } else { done };
    format!("{done} {more}")
}
/// How many letters of what is finished stay as they are.
fn firm(done: &str) -> usize { done.trim_end_matches('.').chars().count() }
/// For what is drawn: 0 is a quiet room, 1 is somebody who speaks up.
fn level(l: f32) -> f32 { ((20.0 * l.max(1e-6).log10() + 55.0) / 40.0).clamp(0.0, 1.0) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Read, Word};
    use std::cell::RefCell;
    use std::rc::Rc;
    /// An ear whose voice is loudness, and whose engine writes "w" and a number for every 0.4 s of sound that is not quiet.
    struct Try { core: Core, told: Rc<RefCell<Vec<Heard>>>, jobs: Rc<RefCell<Vec<Job>>>, words: fn(&Job) -> Vec<(f32, String)>, over: Option<f32>, took: std::time::Duration }
    impl Try {
        fn new(l: Listen) -> Try {
            let (told, jobs) = (Rc::<RefCell<Vec<Heard>>>::default(), Rc::<RefCell<Vec<Job>>>::default());
            let (t, j) = (told.clone(), jobs.clone());
            let mut core = Core::new(Box::new(move |h| if !matches!(h, Heard::Level(_)) { t.borrow_mut().push(h) }), Box::new(move |job| j.borrow_mut().push(job)), Box::new(|_| ()));
            core.set_voice(Box::new(|x| if x.is_some_and(|x| loud(x) > 0.05) { 0.95 } else { 0.0 }));
            core.set_listen(l);
            let words = |j: &Job| j.sound.chunks(6400).enumerate().filter(|(_, c)| loud(c) > 0.05).map(|(i, c)| (i as f32 * 0.4 + 0.2, format!("w{}", (c.iter().fold(0.0f32, |a, b| a.max(*b)) * 1000.0).round()))).collect();
            Try { core, told, jobs, words, over: None, took: std::time::Duration::from_millis(20) }
        }
        fn answer(&mut self) {
            loop {
                let Some(j) = self.jobs.borrow_mut().pop() else { return };
                if j.gone.load(Ordering::Relaxed) { continue; }
                let words = (self.words)(&j).into_iter().map(|(at, text)| Word { text, at, sure: 0.9 }).collect();
                self.core.found(Done { id: j.id, found: Some(Found { read: Read { words, over: self.over, weak: false }, language: "sv".into() }), took: self.took });
            }
        }
        fn voice(&mut self, s: f32) { self.tone(s, 0.3) }
        fn tone(&mut self, s: f32, a: f32) { for i in 0..(s * 100.0) as usize { let x: Vec<f32> = (0..160).map(|k| if (i + k) % 2 == 0 { a } else { -a }).collect(); self.core.hear(&x); self.answer(); } }
        fn quiet(&mut self, s: f32) { self.tone(s, 0.0) }
        fn told(&self) -> Vec<&'static str> { self.told.borrow().iter().map(|h| match h { Heard::Woken => "woken", Heard::Speaks => "speaks", Heard::SoFar { .. } => "so far", Heard::Maybe { .. } => "maybe", Heard::GoesOn => "goes on", Heard::Whole { text, .. } => if text.is_empty() { "nothing" } else { "whole" }, _ => "?" }).fold(Vec::new(), |mut v, x| { if v.last() != Some(&x) { v.push(x); } v }) }
    }
    #[test]
    fn a_sentence_is_told_as_it_comes_and_once() {
        let mut t = Try::new(Listen::Talk);
        t.quiet(2.0); t.voice(1.6); t.quiet(0.5);
        assert_eq!(t.told(), ["speaks", "so far", "maybe"]);
        t.voice(0.5); t.quiet(2.0);
        assert_eq!(t.told(), ["speaks", "so far", "maybe", "goes on", "so far", "maybe", "whole"]);
        assert_eq!(t.told.borrow().iter().filter(|h| matches!(h, Heard::Whole { .. })).count(), 1);
    }
    #[test]
    fn a_click_is_nothing_and_a_sound_without_words_is_told_as_such() {
        let mut t = Try::new(Listen::Talk);
        t.words = |_| Vec::new();
        t.core.set_voice(Box::new(|x| if x.is_some_and(|x| loud(x) > 0.05) { 0.7 } else { 0.0 }));
        t.quiet(1.0); t.voice(0.02); t.quiet(1.0);
        assert!(t.told().is_empty());
        t.voice(0.3); t.quiet(2.0);
        assert_eq!(t.told(), ["speaks", "nothing"]);
    }
    #[test]
    fn while_the_keys_are_held_only_letting_go_ends_it() {
        let mut t = Try::new(Listen::Held);
        t.quiet(1.0); t.voice(1.0); t.quiet(3.0); t.voice(1.0);
        assert!(!t.told().contains(&"whole") && !t.told().contains(&"maybe"));
        t.core.set_listen(Listen::Off);
        assert!(t.core.is_open());
        t.voice(0.4);
        assert_eq!(t.told().last(), Some(&"whole"));
        assert!(!t.core.is_open());
        // let go without a word, and thrown away
        for throw in [false, true] {
            t.told.borrow_mut().clear();
            t.core.set_listen(Listen::Held);
            t.quiet(1.0);
            if throw { t.voice(1.0); t.core.discard(); t.told.borrow_mut().clear(); t.voice(1.0); }
            t.core.set_listen(Listen::Off);
            t.quiet(1.0);
            assert_eq!(t.told(), if throw { vec![] } else { vec!["nothing"] });
            assert!(!t.core.is_open());
        }
    }
    #[test]
    fn an_engine_that_hangs_is_seen() {
        let mut t = Try::new(Listen::Held);
        for i in 0..4200 { t.core.hear(&[if i % 2 == 0 { 0.3 } else { -0.3 }; 160]); assert!(i > 3000 || !t.core.is_stuck()); }
        assert!(t.core.is_stuck());
    }
    #[test]
    fn keys_that_are_pressed_again_at_once_lose_nothing() {
        // While the end of the last one is still heard it is one.
        let mut t = Try::new(Listen::Held);
        t.voice(0.8);
        t.core.set_listen(Listen::Off); t.quiet(0.1); t.core.set_listen(Listen::Held);
        t.voice(0.8); t.core.set_listen(Listen::Off); t.quiet(1.0);
        assert_eq!(t.told(), ["speaks", "so far", "whole"]);
        // While it is read there are two, and the first is told to its end before anything of the second.
        let mut t = Try::new(Listen::Held);
        t.voice(0.8);
        t.core.set_listen(Listen::Off);
        let loud = |a: f32, s: f32| -> Vec<f32> { (0..(s * 16000.0) as usize).map(|k| if k % 2 == 0 { a } else { -a }).collect() };
        for _ in 0..40 { t.core.hear(&loud(0.0, 0.01)); }
        t.core.set_listen(Listen::Held);
        for _ in 0..50 { t.core.hear(&loud(0.2, 0.01)); }
        assert_eq!(t.told(), ["speaks", "so far"]);
        // The reader answers one after the other.
        let jobs: Vec<Job> = t.jobs.borrow_mut().drain(..).collect();
        for j in jobs { t.jobs.borrow_mut().push(j); t.answer(); }
        assert_eq!(t.told()[..4], ["speaks", "so far", "whole", "speaks"]);
        t.core.set_listen(Listen::Off); t.quiet(1.0);
        let whole: Vec<String> = t.told.borrow().iter().filter_map(|h| if let Heard::Whole { text, .. } = h { Some(text.clone()) } else { None }).collect();
        assert!(whole.len() == 2 && whole[0].contains("w300") && !whole[0].contains("w200") && whole[1].contains("w200"), "{whole:?}");
    }
    #[test]
    fn a_long_one_is_finished_piece_by_piece_and_loses_nothing() {
        for (gap, took) in [(0.0, 20), (0.3, 20), (0.0, 700), (0.3, 700)] {
            let mut t = Try::new(Listen::Held);
            t.took = std::time::Duration::from_millis(took);
            // Every word has a loudness of its own, so each is known again.
            let mut want = Vec::new();
            for i in 0..60 { let a = 0.2 + i as f32 * 0.01; t.tone(0.4, a); if i % 8 == 7 { t.quiet(gap); } want.push(format!("w{}", (a * 1000.0).round())); }
            t.core.set_listen(Listen::Off);
            t.quiet(0.4);
            let told = t.told.borrow();
            let Some(Heard::Whole { text, .. }) = told.last() else { panic!("{told:?}") };
            // Its engine cuts sound into 0.4 s from wherever it begins, so a word can come twice or fall between two: most of them have to be there, in order.
            let got: Vec<&str> = text.split(' ').collect();
            let there = want.iter().filter(|w| got.contains(&w.as_str())).count();
            assert!(there >= 54, "{gap}: {there} of 60, {text}");
            assert!(got.windows(2).filter(|w| w[0] > w[1] && w[0].len() == w[1].len()).count() <= 2, "{text}");
            // What was said to be sure has stayed.
            let far: Vec<(&String, usize)> = told.iter().filter_map(|h| if let Heard::SoFar { text, sure } = h { Some((text, *sure)) } else { None }).collect();
            for (t, sure) in &far { assert!(text.chars().take(*sure).eq(t.chars().take(*sure))); }
            assert!(far.last().unwrap().1 > 100);
        }
    }
    #[test]
    fn the_phrase_wakes_and_is_not_told() {
        let mut t = Try::new(Listen::Wake);
        t.core.wake = Some("hej windfall".into());
        t.words = |j| { let n = j.sound.len() as f32 / RATE as f32; [(0.7, "Hej"), (1.1, "Vindfall,"), (1.7, "öppna"), (2.2, "räknaren.")].into_iter().filter(|w| w.0 < n).map(|(a, w)| (a, w.to_string())).collect() };
        t.quiet(1.0); t.voice(2.2); t.quiet(2.0);
        assert_eq!(t.told(), ["woken", "speaks", "so far", "maybe", "whole"]);
        assert!(matches!(t.told.borrow().last(), Some(Heard::Whole { text, .. }) if text == "öppna räknaren."));
        // Only the phrase.
        t.told.borrow_mut().clear();
        t.voice(0.9); t.quiet(2.0);
        assert_eq!(t.told(), ["woken"]);
        // Something else, and the phrase after it.
        t.told.borrow_mut().clear();
        t.words = |_| vec![(0.5, "Imorgon".into()), (0.8, "regnar".into())];
        t.voice(4.0); t.quiet(0.5);
        assert!(t.told().is_empty());
    }
    /// Whatever comes in whatever order: nothing overflows, every one that was told of ends once, and what is kept stays small.
    #[test]
    fn it_stands_anything() {
        let mut n = 1u32;
        let mut any = move |most: u32| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; n % most };
        for _ in 0..60 {
            let mut t = Try::new([Listen::Off, Listen::Talk, Listen::Held, Listen::Wake, Listen::Phrase][any(5) as usize]);
            t.core.wake = Some("w300".into());
            t.over = [None, Some(0.95), Some(0.1)][any(3) as usize];
            for _ in 0..60 {
                match any(12) {
                    0 => t.core.set_listen([Listen::Off, Listen::Talk, Listen::Held, Listen::Wake, Listen::Phrase][any(5) as usize]),
                    1 => t.core.discard(),
                    2 => { t.core.we_say("w300 w200".into()); t.core.theirs = [None, Some(0.0), Some(0.2), Some(0.8)][any(4) as usize]; }
                    3 => t.core.we_are_quiet(),
                    4 | 5 => t.quiet(any(300) as f32 / 100.0),
                    6 => t.voice(any(2500) as f32 / 100.0),
                    7 => t.tone(any(100) as f32 / 100.0, 0.2),
                    8 => t.core.hear(&vec![f32::NAN; any(5000) as usize]),
                    _ => { t.voice(any(200) as f32 / 100.0); t.quiet(any(60) as f32 / 100.0); }
                }
                assert!(t.core.sound.len() < 26 * RATE, "{} s are kept", t.core.sound.len() / RATE);
            }
            t.core.set_listen(Listen::Off);
            t.quiet(1.0);
            assert!(!t.core.is_open());
            let mut open = false;
            for h in t.told.borrow().iter() { match h { Heard::Speaks => open = true, Heard::SoFar { .. } | Heard::Maybe { .. } => assert!(open), Heard::Whole { .. } => open = false, _ => {} } }
        }
    }
    /// Hours of a room with a fan must cost next to nothing, and nobody who speaks up in it may be missed.
    #[test]
    fn a_room_that_stays_as_it_is_is_not_looked_at() {
        let looked = Rc::new(RefCell::new(0));
        let mut t = Try::new(Listen::Wake);
        t.core.wake = Some("w300".into());
        let l = looked.clone();
        t.core.set_voice(Box::new(move |x| { *l.borrow_mut() += usize::from(x.is_some()); if x.is_some_and(|x| loud(x) > 0.05) { 0.95 } else { 0.0 } }));
        t.tone(20.0, 0.004);
        assert!(*looked.borrow() < 20, "{}", looked.borrow());
        t.voice(0.5); t.tone(1.0, 0.004);
        assert_eq!(t.told().first(), Some(&"woken"));
        t.tone(3.0, 0.004);
        // Another fan is switched on: soon that is the room.
        *looked.borrow_mut() = 0;
        t.tone(60.0, 0.03);
        assert!(*looked.borrow() < 60 * 31 * 2 / 3, "{}", looked.borrow());
    }
    #[test]
    fn pieces_go_together() {
        assert_eq!(join("Ett curry är en rätt.", "baserad på örter."), "Ett curry är en rätt baserad på örter.");
        assert_eq!(join("Ja.", "Nej."), "Ja. Nej.");
        assert_eq!((join("", "x"), join("x.", "")), ("x".into(), "x.".into()));
        assert!(patience("Öppna det", None) > patience("Öppna det.", None) && patience("x.", Some(0.95)) < ms(500) && patience("x", Some(0.95)) == ms(1000));
    }
}
