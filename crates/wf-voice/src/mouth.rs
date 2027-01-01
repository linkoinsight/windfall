//! Speaks a text as it is written: finds what can be said already, makes sound of it and gives that to the speakers.
use crate::out::{Out, Played, RATE};
use crate::packs;
use crate::say::{NO_VOICE, Native, Speaker, Supertonic, language_of};
use crate::sound::{loud, to_rate};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use wf_base::log::note;

pub enum Told { Played(Played), /** Nothing here speaks this language. */ NoVoice }
enum Ask { Ways(PathBuf, Vec<String>), Say { turn: u64, piece: String, language: Option<String>, last: bool } }
pub struct Mouth { ask: Sender<Ask>, out: Arc<Out> }
impl Mouth {
    pub fn start(tell: impl Fn(Told) + Send + Clone + 'static) -> Mouth {
        let (ask, from) = channel();
        let played = tell.clone();
        let out = Out::start(move |p| played(Told::Played(p)));
        let to = out.clone();
        let _ = std::thread::Builder::new().name("mouth".into()).spawn(move || Talk { out: to, folder: PathBuf::new(), languages: Vec::new(), natural: None, native: Native::default(), used: Instant::now(), turn: 0, text: String::new(), begun: false, heard: false, language: None }.run(&from, &tell));
        Mouth { ask, out }
    }
    pub fn ways(&self, folder: PathBuf, languages: Vec<String>) { let _ = self.ask.send(Ask::Ways(folder, languages)); }
    pub fn say(&self, piece: String, language: Option<String>, last: bool) { let _ = self.ask.send(Ask::Say { turn: self.out.turn(), piece, language, last }); }
    pub fn hush(&self) { self.out.hush(); }
}

/// Loading takes about a second, and it holds some 230 MB.
const KEEP: Duration = Duration::from_secs(120);
/// Four of them are little quicker, and somebody may be spoken to in the meantime.
const THREADS: usize = 4;

struct Talk { out: Arc<Out>, folder: PathBuf, languages: Vec<String>, natural: Option<Supertonic>, native: Native, used: Instant, turn: u64, /** What came and is not said yet. */ text: String, /** The first words of this turn are out. */ begun: bool, /** And something is heard of it. */ heard: bool, language: Option<String> }
impl Talk {
    fn run(mut self, from: &Receiver<Ask>, tell: &dyn Fn(Told)) {
        let _com = crate::device::Com::new();
        loop {
            let ask = match from.recv_timeout(Duration::from_secs(20)) { Ok(a) => a, Err(RecvTimeoutError::Disconnected) => return, Err(RecvTimeoutError::Timeout) => { if self.used.elapsed() > KEEP { self.natural = None; self.native = Native::default(); } continue; } };
            let (turn, piece, language, last) = match ask { Ask::Ways(f, l) => { if f != self.folder { self.natural = None; } (self.folder, self.languages) = (f, l); continue; } Ask::Say { turn, piece, language, last } => (turn, piece, language, last) };
            if turn != self.out.turn() { continue; }
            if turn != self.turn { self.turn = turn; self.text.clear(); (self.begun, self.heard, self.language) = (false, false, None); }
            self.out.warm();
            self.text.push_str(&piece);
            while let Some(n) = cut(&self.text, !self.begun, last) {
                let some: String = self.text.drain(..n).collect();
                if turn != self.out.turn() { break; }
                if some.chars().any(char::is_alphanumeric) { self.heard |= self.speak(&some, language.as_deref(), tell); self.begun = true; }
            }
            if last {
                self.out.end(turn);
                if !self.heard { tell(Told::Played(Played::Over)); }
                self.text.clear();
                (self.begun, self.heard, self.language) = (false, false, None);
            }
            self.used = Instant::now();
        }
    }
    fn speak(&mut self, text: &str, language: Option<&str>, tell: &dyn Fn(Told)) -> bool {
        let words = plain(text);
        let language = match language { Some(l) => l.to_lowercase(), None => {
            // One word tells nothing: then it is the language of the sentence before it.
            let mut among: Vec<String> = self.language.iter().cloned().collect();
            among.extend(self.languages.iter().filter(|l| Some(*l) != self.language.as_ref()).cloned());
            if among.is_empty() { among.push("en".into()); }
            language_of(&words, &among).to_string()
        } };
        self.language = Some(language.clone());
        if self.natural.is_none() && Supertonic::speaks(&language) && packs::voice_is_here(&self.folder) {
            let _t = wf_base::log::took("voice", "loading the voice");
            match Supertonic::open(&self.folder, THREADS, 0) { Ok(s) => self.natural = Some(s), Err(why) => note("voice", format!("the voice does not open: {why}")) }
        }
        let own = self.natural.as_mut().filter(|_| Supertonic::speaks(&language)).map(|n| n.speak(&words, &language));
        let made = match own { Some(Ok(s)) => Ok(s), other => { if let Some(Err(why)) = other { note("voice", format!("a sentence was not made: {why}")); } self.native.speak(&words, &language) } };
        match made {
            Ok((x, rate)) => self.out.play(self.turn, words, trimmed(&to_rate(&x, rate, RATE), pause_after(text))),
            Err(why) => { note("voice", format!("nothing is said: {why}")); if why == NO_VOICE { tell(Told::NoVoice); } return false; }
        }
        true
    }
}
/// What of a sentence is read: an address by its name, a link by its words.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    // [words](address)
    while let Some((before, words, after)) = rest.split_once("](").and_then(|(a, b)| { let (before, words) = a.rsplit_once('[')?; let (_, after) = b.split_once(')')?; Some((before, words, after)) }) { out.push_str(before); out.push_str(words); rest = after; }
    out.push_str(rest);
    out.split_whitespace().map(|w| match w.split_once("://") { Some((_, a)) => a.split(['/', '?', '#']).next().unwrap_or(a).trim_start_matches("www."), None => w }).collect::<Vec<_>>().join(" ")
}
fn pause_after(text: &str) -> f32 { if text.ends_with('\n') { 0.35 } else if text.trim_end().ends_with([',', ';', ':', '-', '–', '—']) { 0.08 } else { 0.22 } }
/// Quiet at both ends is taken away and a pause put after it: how long one is made is chance.
fn trimmed(x: &[f32], pause: f32) -> Vec<f32> {
    let step = RATE / 100;
    let heard = |c: &[f32]| loud(c) > 0.004;
    let from = x.chunks(step).position(heard).unwrap_or(0).saturating_sub(2) * step;
    let to = x.chunks(step).rposition(heard).map_or(x.len(), |i| ((i + 4) * step).min(x.len()));
    let mut out = x.get(from..to).unwrap_or(&[]).to_vec();
    let n = out.len();
    for (i, v) in out.iter_mut().enumerate() { let edge = i.min(n - 1 - i); if edge < step / 2 { *v *= edge as f32 / (step / 2) as f32; } }
    out.resize(n + (pause * RATE as f32) as usize, 0.0);
    out
}

/// How much of the text can be said now, in bytes: to the end of a sentence; at the very beginning also to a comma, so that something is heard at once.
fn cut(text: &str, first: bool, last: bool) -> Option<usize> {
    let end = sentence(text);
    let until = end.unwrap_or(text.len());
    let long = |n: usize| text.get(..n).map_or(0, |t| t.chars().count());
    if first && (end.is_none() && !last || long(until) > 70) && let Some(n) = marks(text, until, &[',', ';', ':', '–', '—']).find(|n| long(*n) >= 18) { return Some(n); }
    if long(until) > 260 {
        // Too long for one breath.
        let near = |marks: &mut dyn Iterator<Item = usize>| marks.take_while(|n| long(*n) <= 250).filter(|n| long(*n) > 80).last();
        if let Some(n) = near(&mut marks(text, until, &[',', ';', ':'])).or_else(|| near(&mut text[..until].char_indices().filter(|(_, c)| c.is_whitespace()).map(|(i, c)| i + c.len_utf8()))) { return Some(n); }
    }
    end.or((last && !text.is_empty()).then_some(text.len()))
}
/// The places after these signs, where a space follows.
fn marks<'a>(text: &'a str, until: usize, which: &'a [char]) -> impl Iterator<Item = usize> + 'a {
    text.char_indices().zip(text.chars().skip(1)).take_while(move |((i, _), _)| *i < until).filter(|((_, c), next)| which.contains(c) && next.is_whitespace()).map(|((i, c), _)| i + c.len_utf8())
}
fn sentence(text: &str) -> Option<usize> {
    let all: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in all.iter().enumerate() {
        if c == '\n' && !text[..i].trim().is_empty() { return Some(i + 1); }
        if !matches!(c, '.' | '!' | '?' | '…') { continue; }
        // Signs that close belong to it.
        let mut n = k + 1;
        while all.get(n).is_some_and(|x| matches!(x.1, '.' | '!' | '?' | '…' | '"' | '\'' | '”' | '’' | '»' | ')' | ']' | '*' | '_')) { n += 1; }
        // What comes next is not written yet, so it may go on: "3.5", "t.ex.".
        let (at, next) = all.get(n)?;
        if !next.is_whitespace() { continue; }
        if *next == '\n' { return Some(at + 1); }
        let then = all[n..].iter().find(|x| !x.1.is_whitespace())?.1;
        let word = text[..i].rsplit(char::is_whitespace).next().unwrap_or("");
        let short = c == '.' && (then.is_lowercase() || word.contains('.') || word.chars().count() == 1 && word.chars().all(char::is_uppercase) || !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) && !then.is_uppercase());
        if !short { return Some(*at); }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    /// As it comes from a model: a few letters at a time.
    fn pieces(text: &str, step: usize) -> Vec<String> {
        let (mut have, mut out) = (String::new(), Vec::new());
        let all: Vec<char> = text.chars().collect();
        let n = all.len().div_ceil(step);
        for (i, p) in all.chunks(step).enumerate() {
            have.extend(p);
            while let Some(n) = cut(&have, out.is_empty(), i + 1 == n) { out.push(have.drain(..n).collect::<String>()); }
        }
        assert_eq!(out.concat(), text);
        out.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }
    #[test]
    fn sentences_are_said_as_soon_as_they_are_whole() {
        for step in [1, 3, 7, 1000] {
            assert_eq!(pieces("Klart. Filen ligger på skrivbordet, t.ex. i mappen Bilder. Den är 3.5 MB!", step), ["Klart.", "Filen ligger på skrivbordet, t.ex. i mappen Bilder.", "Den är 3.5 MB!"], "{step}");
            assert_eq!(pieces("He said \"Stop!\" Then J. Smith left.\nOne\nTwo", step), ["He said \"Stop!\"", "Then J. Smith left.", "One", "Two"], "{step}");
        }
        // A long one begins with its first part, a short one that is all there does not fall apart.
        let long = "I have looked through all the invoices, and there are three that nobody has paid since the beginning of last year.";
        assert_eq!(pieces(long, 1000)[0], "I have looked through all the invoices,");
        assert_eq!(pieces("Yes, it is done now, and saved.", 1000).len(), 1);
        let endless = "word ".repeat(200);
        assert!(pieces(&endless, 5).iter().all(|p| p.len() <= 260));
        assert_eq!(cut("", true, true), None);
        assert_eq!(pieces("…", 1), ["…"]);
    }
    #[test]
    fn addresses_are_read_by_their_names() {
        assert_eq!(plain("See [the page](https://a.example/x?y) or https://www.example.org/long/way now."), "See the page or example.org now.");
        assert_eq!(plain("a [b] (c) [d](e"), "a [b] (c) [d](e");
    }
    #[test]
    fn quiet_ends_go() {
        let x: Vec<f32> = (0..RATE).map(|i| if (10_000..30_000).contains(&i) { 0.3 } else { 0.0 }).collect();
        let t = trimmed(&x, 0.1);
        assert!(t.len().abs_diff(20_000 + RATE / 10) < 3000 && t[0] == 0.0);
        assert!(trimmed(&[], 0.1).iter().all(|v| *v == 0.0));
    }
}
