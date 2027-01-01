//! The thread that makes words of sound: it has the packs, finds the language and lets go of the memory when nobody speaks.
use crate::engine::{Engine, How, Read, THREADS, Tiny};
use crate::exact::Transcribe;
use crate::packs;
use crate::phrase::{bare, with_names};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use wf_base::log::note;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { /** For the eye. */ Live, /** What ended in a pause of a long one: counts. */ Part, /** What is likely the end: counts, and is judged. */ Final, /** Whether it is the phrase that wakes. */ Wake }
pub struct Job { pub id: u64, /** Which utterance: the language is found once for it. */ pub said: u64, pub kind: Kind, pub sound: Vec<f32>, /** Where in it the voice begins. */ pub voice: usize, /** Set when nobody wants it any more. */ pub gone: Arc<AtomicBool> }
#[derive(Debug, Clone, Default)]
pub struct Found { pub read: Read, pub language: String }
pub struct Done { pub id: u64, /** None: no pack is there that could. */ pub found: Option<Found>, pub took: Duration }

pub enum Ask { Job(Job), /** Folder, languages in the order they were chosen, the phrase that wakes, those that always count. */ Ways(PathBuf, Vec<String>, Option<String>, Vec<String>), Likely(Vec<String>), /** Somebody has begun to speak: load what is needed. To us, and not only maybe the phrase that wakes: the large file too. */ Warm(bool) }
/// Begins the thread. What it finds goes to `tell`.
pub fn start(tell: impl Fn(Done) + Send + 'static) -> Sender<Ask> {
    let (to, from) = channel();
    let _ = std::thread::Builder::new().name("reader".into()).spawn(move || Reader::new().run(&from, &tell));
    to
}

/// Loading takes 120 to 330 ms, which passes while somebody says the first word: so little is gained by keeping some 100 MB for longer.
const KEEP: Duration = Duration::from_secs(180);
/// This much of the beginning tells the language; more of it changes nothing.
const TELLS: usize = 3 * crate::sound::RATE;
/// What speaks for a language, as logarithms: the finder's chance, how sure its pack is of what it wrote, and that it wrote anything without being asked twice.
/// Fitted on 1,870 recordings in 16 pairs of 14 languages, each pair tried with what the others gave. Right were 85 % of the single words and 98 % of what
/// was longer than 0.8 s; with the language of the one before to lean on 98 and 99 %, and 57 and 96 % when it had just been changed.
const FINDER: f32 = 0.8;
const SURE: f32 = 0.4;
const WEAK: f32 = 1.6;
/// So long is waited for what the exact engine makes of the end, and twice as long for a piece in the middle. Then what the small one wrote has to do: soon is
/// worth more than exact.
const AWAIT: Duration = Duration::from_millis(1200);
/// It is just one of the phrases that are waited for.
const AWAITED: f32 = 1.5;
/// From here on little of it hangs on what was spoken before.
const SHORT: usize = crate::sound::RATE * 8 / 10;

pub struct Reader { threads: tinyasr::Threads, folder: PathBuf, languages: Vec<String>, wake: Vec<String>, likely: Vec<String>, /** As they are compared. */ awaited: Vec<String>, always: Vec<String>, ears: Vec<(&'static str, Tiny)>, lid: Option<tinyasr::lid::Model>, /** The large files that are open, the one that is being opened, and those that are no good on this computer. */ exact: Vec<(&'static str, Transcribe)>, coming: Option<(&'static str, Receiver<Result<Transcribe, String>>)>, unfit: Vec<&'static str>, slow: u32, said: u64,
    /** What was spoken lately, -1 to 1 for each language. */ lean: Vec<f32>, choice: Option<Choice>, used: Instant }
/// How likely each language is for one utterance, as logarithms, the likeliest first.
struct Choice { said: u64, heard: usize, of: Vec<(usize, f32)> }

impl Reader {
    pub fn new() -> Reader { Reader { threads: tinyasr::Threads::new(THREADS), folder: PathBuf::new(), languages: Vec::new(), wake: Vec::new(), likely: Vec::new(), awaited: Vec::new(), always: Vec::new(), ears: Vec::new(), lid: None, exact: Vec::new(), coming: None, unfit: Vec::new(), slow: 0, said: 0, lean: Vec::new(), choice: None, used: Instant::now() } }
    fn run(mut self, from: &Receiver<Ask>, tell: &dyn Fn(Done)) {
        loop {
            let ask = match from.recv_timeout(Duration::from_secs(20)) { Ok(a) => a, Err(RecvTimeoutError::Disconnected) => return, Err(RecvTimeoutError::Timeout) => { if self.used.elapsed() > KEEP { self.cool(); } continue; } };
            self.asked(ask, tell);
        }
    }
    pub fn asked(&mut self, ask: Ask, tell: &dyn Fn(Done)) {
        match ask {
            Ask::Ways(folder, languages, wake, always) => {
                if (&folder, &languages) != (&self.folder, &self.languages) {
                    self.cool();
                    // The first is what they speak at home, until it is heard otherwise.
                    self.lean = languages.iter().enumerate().map(|(i, _)| if i == 0 { 0.5 } else { -0.5 }).collect();
                }
                (self.folder, self.languages, self.wake, self.always) = (folder, languages, wake.into_iter().collect(), always.iter().map(|a| bare(a)).collect());
            }
            Ask::Likely(words) => { self.awaited = words.iter().map(|w| bare(w)).collect(); self.likely = words; }
            Ask::Warm(ours) => {
                self.used = Instant::now();
                if let Some(l) = self.likeliest() { let _ = self.ear(&l); if ours { self.fetch_exact(&l); } }
                if self.languages.len() > 1 { self.finder(); }
            }
            Ask::Job(job) => {
                if job.gone.load(Ordering::Relaxed) { return; }
                let t = Instant::now();
                self.used = t;
                // One that has just come is taken into use between two sentences.
                if job.said != self.said { self.said = job.said; self.take_exact(Duration::ZERO); }
                let found = self.read(&job);
                if t.elapsed() > Duration::from_millis(1000) { note("voice", format!("reading {:.1} s of sound took {} ms ({:?})", job.sound.len() as f32 / crate::sound::RATE as f32, t.elapsed().as_millis(), job.kind)); }
                if !job.gone.load(Ordering::Relaxed) { tell(Done { id: job.id, found, took: t.elapsed() }); }
            }
        }
    }
    fn likeliest(&self) -> Option<String> { self.languages.iter().zip(&self.lean).fold(None, |a: Option<(&String, f32)>, (l, v)| if a.is_none_or(|a| *v > a.1) { Some((l, *v)) } else { a }).map(|a| a.0.clone()) }
    /// Everything is let go of. What was too slow gets another try: the computer may have been busy.
    fn cool(&mut self) { self.ears.clear(); self.exact.clear(); self.unfit.clear(); self.slow = 0; self.coming = None; self.lid = None; self.choice = None; }
    fn ear(&mut self, language: &str) -> Option<&mut Tiny> {
        if let Some(i) = self.ears.iter().position(|e| e.1.hears(language)) { return self.ears.get_mut(i).map(|e| &mut e.1); }
        let name = packs::ear_for(language, &self.languages, &self.folder)?;
        let _t = wf_base::log::took("voice", "loading a pack");
        match Tiny::open(&self.folder.join(name), &self.threads) { Ok(e) => self.ears.push((name, e)), Err(why) => { note("voice", format!("{name} does not open: {why}")); return None; } }
        self.ears.last_mut().map(|e| &mut e.1).filter(|e| e.hears(language))
    }
    /// Opens the large file for a language on the side, when it is here: it takes a second or more, and meanwhile the small one goes on.
    fn fetch_exact(&mut self, language: &str) -> Option<&'static str> {
        let name = packs::exact_for(language, &self.folder).filter(|n| !self.unfit.contains(n))?;
        if self.coming.is_none() && !self.exact.iter().any(|e| e.0 == name) {
            let (to, from) = channel();
            let (tools, file) = (self.folder.join(packs::TRANSCRIBE), self.folder.join(name));
            let _ = std::thread::Builder::new().name("opening".into()).spawn(move || { let _t = wf_base::log::took("voice", "opening the exact engine"); let _ = to.send(Transcribe::open(&tools, &file, packs::EXACT_THREADS)); });
            self.coming = Some((name, from));
        }
        Some(name)
    }
    fn take_exact(&mut self, wait: Duration) {
        let Some((name, from)) = &self.coming else { return };
        let (name, came) = (*name, match from.recv_timeout(wait) { Ok(r) => r, Err(RecvTimeoutError::Timeout) => return, Err(_) => Err("it fell".into()) });
        self.coming = None;
        // Each takes 400 MB: two of them stay only where there is plenty.
        if self.exact.len() > usize::from(packs::memory() > 14.0) { self.exact.remove(0); }
        match came { Ok(e) => self.exact.push((name, e)), Err(why) => { note("voice", format!("{name} does not open: {why}")); self.unfit.push(name); } }
    }
    fn exactly(&mut self, sound: &[f32], how: &How, gone: &Arc<AtomicBool>) -> Option<Result<Read, String>> {
        let name = self.fetch_exact(how.language)?;
        let it = &mut self.exact.iter_mut().find(|e| e.0 == name)?.1;
        let t = Instant::now();
        let r = it.read(sound, how, gone);
        // Where it did not come to an end twice in a row it is not used any more.
        self.slow = if r.is_err() && how.within.is_some_and(|w| t.elapsed() >= w) { self.slow + 1 } else { 0 };
        if self.slow > 1 { note("voice", format!("{name} is too slow here: {} ms", t.elapsed().as_millis())); self.unfit.push(name); self.exact.retain(|e| e.0 != name); self.slow = 0; }
        Some(r)
    }
    fn finder(&mut self) -> Option<&tinyasr::lid::Model> {
        if self.lid.is_none() { self.lid = std::fs::read(self.folder.join(packs::LID)).ok().and_then(|b| tinyasr::lid::Model::from_bytes(&b).map_err(|why| note("voice", format!("the finder of languages does not open: {why}"))).ok()); }
        self.lid.as_ref()
    }

    /// Which languages it may be, the likeliest first, and how much speaks for each. Found once for each utterance, and again while it is still short.
    fn choose(&mut self, job: &Job) -> Vec<(usize, f32)> {
        if self.languages.len() < 2 { return vec![(0, 0.0)]; }
        let voice = job.sound.get(job.voice..).unwrap_or(&[]);
        let voice = &voice[..voice.len().min(TELLS)];
        if let Some(c) = self.choice.as_ref().filter(|c| c.said == job.said && (c.heard >= TELLS || voice.len() < c.heard + crate::sound::RATE / 3)) { return c.of.clone(); }
        let languages = self.languages.clone();
        let names: Vec<&str> = languages.iter().map(String::as_str).collect();
        let chances = self.finder().map(|f| f.among(&f.predict(voice), &names));
        // Nothing is ruled out: the finder is sometimes wrong and sure of it.
        let all: Vec<f32> = (0..languages.len()).map(|i| chances.as_ref().and_then(|c| c.get(i)).copied().filter(|p| p.is_finite()).unwrap_or(0.0).max(0.0) + 1e-5).collect();
        let sum: f32 = all.iter().sum();
        let mut of: Vec<(usize, f32)> = all.iter().enumerate().map(|(i, p)| (i, FINDER * (p / sum).ln().max(-6.0))).collect();
        let much = if voice.len() < SHORT { 1.0 } else { 0.5 };
        let with = |o: &(usize, f32)| o.1 + much * self.lean.get(o.0).copied().unwrap_or(0.0);
        of.sort_by(|a, b| with(b).total_cmp(&with(a)));
        self.choice = Some(Choice { said: job.said, heard: voice.len(), of: of.clone() });
        of
    }
    fn read(&mut self, job: &Job) -> Option<Found> {
        let (wake, likely) = (self.wake.clone(), self.likely.clone());
        let one = |me: &mut Self, language: &str| {
            let how = match job.kind { Kind::Live => How { language, likely: &[], paths: 1, within: None }, Kind::Wake => How { language, likely: &wake, paths: 2, within: None }, _ => How { language, likely: &likely, paths: 4, within: None } };
            let read = if let Some(e) = me.ear(language) { e.read(&job.sound, &how, &job.gone) } else {
                // Only the large file hears this one: it is waited for.
                me.fetch_exact(language)?;
                while me.coming.is_some() && !job.gone.load(Ordering::Relaxed) { me.take_exact(Duration::from_millis(20)); }
                me.exactly(&job.sound, &how, &job.gone)?
            };
            match read { Ok(r) => Some(r), Err(_) if job.gone.load(Ordering::Relaxed) => None, Err(why) => { note("voice", format!("reading failed: {why}")); Some(Read::default()) } }
        };
        // The phrase is always looked for in the same language: it was tried out in that one.
        if job.kind == Kind::Wake { let l = self.languages.iter().find(|l| packs::hears(l, &self.languages, &self.folder))?.clone(); return one(self, &l).map(|read| Found { read, language: l }); }
        let mut of = self.choose(job);
        let much = if job.sound.len().saturating_sub(job.voice) < SHORT { 1.0 } else { 0.5 };
        let mut best: Option<(Found, f32)> = None;
        for i in 0..of.len().min(2) {
            let Some((at, speaks)) = of.get(i).copied() else { break };
            let Some(language) = self.languages.get(at).cloned() else { break };
            let lean = much * self.lean.get(at).copied().unwrap_or(0.0);
            // The second is read when it can still win: being surer or awaited it gains little, and much only against one that was written half by force.
            if best.as_ref().is_some_and(|b| job.kind == Kind::Live || !b.0.read.words.is_empty() && b.1 - speaks - lean > AWAITED) { break; }
            let Some(read) = one(self, &language) else { if job.gone.load(Ordering::Relaxed) { return None; } continue; };
            let text = bare(&read.text());
            let awaited = !text.is_empty() && self.awaited.iter().chain(&self.always).any(|a| *a == text);
            let speaks = speaks + if awaited { AWAITED } else { 0.0 } + SURE * read.sure().max(0.01).ln() - if read.weak { WEAK } else { 0.0 } - if read.words.is_empty() { 3.0 } else { 0.0 };
            if let Some(o) = of.get_mut(i) { o.1 = speaks; }
            if best.as_ref().is_none_or(|b| speaks + lean > b.1) { best = Some((Found { read, language }, speaks + lean)); }
        }
        let mut found = best?.0;
        // It is better at words, and the small one at knowing which language it is and whether anybody has spoken.
        if matches!(job.kind, Kind::Part | Kind::Final) && !found.read.words.is_empty() && self.ears.iter().any(|e| e.1.hears(&found.language)) {
            match self.exactly(&job.sound, &How { language: &found.language, likely: &likely, paths: 4, within: Some(if job.kind == Kind::Final { AWAIT } else { 2 * AWAIT }) }, &job.gone) { Some(Ok(r)) if !r.words.is_empty() => found.read.words = with_names(r.words, &found.read.words, &likely), Some(Err(why)) if !job.gone.load(Ordering::Relaxed) => note("voice", format!("reading failed: {why}")), _ => {} }
            if job.gone.load(Ordering::Relaxed) { return None; }
        }
        if job.kind != Kind::Live && !found.read.words.is_empty() {
            // One word says little of what they will speak next.
            let much = (job.sound.len().saturating_sub(job.voice) as f32 / (1.5 * crate::sound::RATE as f32)).min(1.0);
            for (at, speaks) in &of {
                let other = of.iter().filter(|o| o.0 != *at).map(|o| o.1).fold(f32::MIN, f32::max);
                if let Some(l) = self.lean.get_mut(*at).filter(|_| other > f32::MIN) { *l = ((1.0 - 0.5 * much) * *l + much * (speaks - other) / 2.0).clamp(-1.0, 1.0); }
            }
        }
        Some(found)
    }
}
