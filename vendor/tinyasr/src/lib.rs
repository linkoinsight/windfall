// Changed for Windfall: see ../../README.md.
//! Speech recognition without other libraries: sound in, words out.
//!
//! This is Windfall's smaller copy of tinyasr (https://github.com/dkaraush/tinyasr, Apache-2.0); `../README.md` tells what was taken out and
//! what was changed. The models, the kernels and the search are theirs. This file is new: one piece of sound goes in whole, and its words come
//! out, together with whether the speaker seems to have finished, from one and the same pass of the encoder. When to listen, where to cut and what
//! to show is the caller's.
//!
//! Every file is checked while it is read: a broken one is an error, never a crash.
#![deny(unsafe_code)]

extern crate alloc;

mod compat;
mod context;
mod fbank;
mod kernels;
pub mod lid;
mod model;
mod onnx;
mod par;
mod pool;
mod text;
mod vad;
mod zapformer;

pub use context::ContextGraph as Hints;
pub use vad::{CHUNK, Vad, VadState};

/// Of all sound that goes in: one channel, -1 to 1.
pub const SAMPLE_RATE: usize = 16_000;

/// Seconds of sound from one frame of the encoder to the next: what [`Word::at`] is a multiple of.
pub const FRAME: f32 = 0.04;

/// Silence that is put after the sound: the model writes the last word only once it has heard some.
const TAIL: usize = SAMPLE_RATE * 8 / 10;
/// Less than this is filled up with silence. The features need 16 frames of 10 ms, and a word that is all there is needs some room around it.
const LEAST: usize = SAMPLE_RATE * 4 / 10;

/// A few threads that everything shares: one pass uses them at a time. They start with the first pass and rest between two.
#[derive(Clone)]
pub struct Threads(std::sync::Arc<par::Pool>);
impl Threads {
    pub fn new(n: usize) -> Threads { Threads(std::sync::Arc::new(par::Pool::new(n))) }
    /// What is reckoned in `body` is shared among them. The result is the same for any number. Once `gone` is set it is given up within a few
    /// milliseconds, and what comes back then says nothing: whoever sets it throws it away.
    pub fn with<R>(&self, gone: &std::sync::Arc<std::sync::atomic::AtomicBool>, body: impl FnOnce() -> R) -> R { let r = par::enter(&self.0, gone, body); pool::clear(); r }
}

/// A word as it is written, with its signs. `at`: seconds from the beginning of the sound to where its first piece was written, which is some 0.2 to
/// 0.4 s after it began to be heard. `sure`: how likely its pieces were, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Word { pub text: String, pub at: f32, pub end: f32, pub sure: f32 }

/// What the encoder made of a piece of sound: the costly part. Words and judgement are read off it.
pub struct Encoded { rows: Vec<f32>, n: usize, language: usize }

/// The recognizer of one group of languages.
pub struct Recognizer { model: model::Model }
impl Recognizer {
    /// From a `.tzf`, unpacked. Read piece by piece, so that the file is never in memory as a whole beside what is made of it.
    pub fn open(file: &std::path::Path) -> Result<Recognizer, &'static str> { Ok(Recognizer { model: model::Model::from_file(file)? }) }
    pub fn from_bytes(file: &[u8]) -> Result<Recognizer, &'static str> { Ok(Recognizer { model: model::Model::from_bytes(file)? }) }
    /// Their codes in the file, in its order.
    pub fn languages(&self) -> impl Iterator<Item = &str> { self.model.langs.iter().map(|l| l.code.as_str()) }
    /// The place of a language in the file: its own code, or the first way of writing it ("no" is "no-Bokmål").
    pub fn language(&self, code: &str) -> Option<usize> {
        let same = |a: &str| a.eq_ignore_ascii_case(code);
        self.languages().position(same).or_else(|| self.languages().position(|c| c.split(['-', '_']).next().is_some_and(same)))
    }
    /// Names and phrases that are likely, for [`Recognizer::words`] with more than one path. `score`: how much each piece of one is favoured; 0 is the usual.
    pub fn hints(&self, language: usize, phrases: &[&str], score: f32) -> Option<Hints> { self.model.build_context_phrases(language, phrases, score) }
    /// `tail`: with silence put after it, for sound that ends close to a word. None for a language that is not there.
    pub fn encode(&self, sound: &[f32], language: usize, tail: bool) -> Option<Encoded> {
        if language >= self.model.langs.len() { return None; }
        let n = (sound.len() + if tail { TAIL } else { 0 }).max(LEAST);
        let mut x = Vec::with_capacity(n);
        x.extend(sound.iter().map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }));
        x.resize(n, 0.0);
        let (rows, n) = self.model.encode_audio(&x, language)?;
        Some(Encoded { rows, n, language })
    }
    /// `paths`: how many ways of writing it are followed; 1 is quickest and knows no hints. The search runs on this thread alone: its steps are small.
    /// `pull`: 0, or how much writing something is favoured over writing nothing, for a sound that is known to be a word and of which nothing came:
    /// it was trained on sentences and passes over many a short word that stands alone.
    pub fn words(&self, e: &Encoded, paths: usize, hints: Option<&Hints>, pull: f32) -> Vec<Word> {
        let pieces = self.model.search(&e.rows, e.n, e.language, paths.max(1), true, hints, pull);
        self.written(&pieces, e.language)
    }
    /// How likely it is that the speaker has finished, and the words of one path, which it needs for that. It was trained on sound that ends in 0 to 0.5 s
    /// of quiet: give it that, and no tail.
    pub fn finished(&self, e: &Encoded) -> (Vec<Word>, Option<f32>) {
        let (pieces, p) = self.model.head_on(&e.rows, e.n, e.language);
        (self.written(&pieces, e.language), p.filter(|p| p.is_finite()))
    }
    fn written(&self, pieces: &[model::Token], language: usize) -> Vec<Word> {
        let Some(l) = self.model.langs.get(language) else { return Vec::new() };
        text::balance_quotes(text::words(&self.model.pieces, pieces)).into_iter().map(|w| Word { at: w.t, end: w.te, sure: (w.lp / w.n.max(1) as f32).exp().min(1.0), text: text::show_quotes(w.w, l) }).collect()
    }
}
