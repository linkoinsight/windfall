//! What makes words of sound. It is other people's work and it changes often, so it stands behind one narrow trait: a new one is a new `impl Engine`
//! and new rows in the table of packs.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tinyasr::{Encoded, Hints, Recognizer, Threads};

/// More than four helps little and leaves nothing for the programs that are to be worked with.
pub const THREADS: usize = 4;
/// It was trained on sentences and writes nothing for many a word that stands alone: then it is asked again, more and more urgently. Of 550 recordings of ten
/// short English words 312 were right without this and 442 with it; 50 recordings of a room stayed empty. More than 2, and it makes sentences of noise.
const PULL: [f32; 2] = [1.0, 2.0];

/// `at`: seconds from the beginning of the sound to where it was written, some 0.2 to 0.4 s after it began to be heard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Word { pub text: String, pub at: f32, pub sure: f32 }
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read { pub words: Vec<Word>, /** 0 to 1: whether the sentence is over, by one that can judge that. */ pub over: Option<f32>, /** At first it wrote nothing at all. */ pub weak: bool }
impl Read {
    pub fn text(&self) -> String { self.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ") }
    /// 0 to 1: how likely it holds its own words to be, long ones counting for more.
    pub fn sure(&self) -> f32 {
        let (sum, n) = self.words.iter().fold((0.0, 0.0), |(s, n), w| { let k = w.text.chars().count() as f32; (s + w.sure.max(1e-6).ln() * k, n + k) });
        if n > 0.0 { (sum / n).exp() } else { 0.0 }
    }
}
/// Languages are told as "sv".
#[derive(Debug, Clone, Copy, Default)]
pub struct How<'a> { pub language: &'a str, /** Names and phrases that are likely. */ pub likely: &'a [String], /** How many ways of writing it are followed: 1 for the eye, 4 for what counts. */ pub paths: usize, /** The exact engine gives up after this: somebody waits. */ pub within: Option<Duration> }

pub trait Engine {
    /// Sound is 16 kHz, one channel, -1 to 1, and ends with a quarter second of quiet where the last word is wanted. Ends early, with an error, when `gone` is set.
    fn read(&mut self, sound: &[f32], how: &How, gone: &Arc<AtomicBool>) -> Result<Read, String>;
}

/// TinyASR, with one file for a few languages.
pub struct Tiny { ear: Recognizer, threads: Threads, /** The last few: making them takes longer than using them. */ hints: Vec<(usize, Vec<String>, Option<Hints>)> }
impl Tiny {
    pub fn open(file: &Path, threads: &Threads) -> Result<Tiny, String> { Ok(Tiny { ear: Recognizer::open(file)?, threads: threads.clone(), hints: Vec::new() }) }
    pub fn hears(&self, language: &str) -> bool { self.ear.language(language).is_some() }
}
impl Engine for Tiny {
    fn read(&mut self, sound: &[f32], how: &How, gone: &Arc<AtomicBool>) -> Result<Read, String> {
        let language = self.ear.language(how.language).ok_or("this pack does not know the language")?;
        let these = |h: &(usize, Vec<String>, Option<Hints>)| h.0 == language && h.1 == how.likely;
        if how.paths > 1 && !how.likely.is_empty() && !self.hints.iter().any(these) {
            let words: Vec<&str> = how.likely.iter().map(String::as_str).collect();
            self.hints.truncate(3);
            self.hints.insert(0, (language, how.likely.to_vec(), self.ear.hints(language, &words, 0.0)));
        }
        let hints = self.hints.iter().find(|h| how.paths > 1 && these(h)).and_then(|h| h.2.as_ref());
        let (ear, threads) = (&self.ear, &self.threads);
        let read = threads.with(gone, || {
            let e: Encoded = ear.encode(sound, language, false)?;
            if how.paths > 1 {
                let (mut words, mut weak) = (ear.words(&e, how.paths, hints, 0.0), false);
                for pull in PULL { if words.is_empty() { weak = true; words = ear.words(&e, how.paths, hints, pull); } }
                Some((words, ear.finished(&e).1, weak))
            } else { Some((ear.words(&e, 1, None, 0.0), None, false)) }
        });
        if gone.load(Ordering::Relaxed) { return Err("given up".into()); }
        let (words, over, weak) = read.ok_or("the sound could not be read")?;
        Ok(Read { words: words.into_iter().map(|w| Word { text: w.text, at: w.at, sure: w.sure }).collect(), over, weak })
    }
}
