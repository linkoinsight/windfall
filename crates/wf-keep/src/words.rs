//! What is said, held against the words of a reflex: the whole sentence, and in the gaps only what can be a name of something.
use crate::small::SMALL;
use std::sync::OnceLock;
use wf_base::text::is_unseen;
use wf_base::{place, time};
use wf_words::plain;
use windows::Win32::Globalization::{NORM_FORM, NormalizationC, NormalizationD, NormalizeString};

/// Languages that are written without spaces between the words.
pub(crate) fn is_unspaced(c: char) -> bool { matches!(c as u32, 0xE00..=0xEFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) }
fn is_mark(c: char) -> bool { matches!(c as u32, 0x300..=0x36F) }

/// With its accents on the letters or beside them, one way in all of it.
fn normal(text: &str, form: NORM_FORM) -> String {
    if text.is_ascii() { return text.into(); }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut room = vec![0u16; wide.len() * 3 + 16];
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { NormalizeString(form, &wide, Some(&mut room)) };
    usize::try_from(n).ok().filter(|n| *n > 0).and_then(|n| room.get(..n)).map_or_else(|| text.into(), String::from_utf16_lossy)
}
/// Without accents, spaces and capitals, as 0.17 compared the names of routines: "Morgon rapport" and "morgonrapport" are one.
pub(crate) fn squeezed(text: &str) -> String {
    let small: String = text.chars().filter(|c| c.is_alphanumeric() || is_mark(*c)).flat_map(char::to_lowercase).collect();
    if small.is_ascii() { return small; }
    normal(&small, NormalizationD).chars().filter(|c| !is_mark(*c)).collect()
}

/// The small words of one language.
pub(crate) struct Small { refused: &'static str, /** And how many letters may follow. */ days: Vec<(String, usize)>, /** Without accents. */ pub runs: Vec<String> }
pub(crate) fn small(language: &str) -> &'static Small {
    static ALL: [OnceLock<Small>; SMALL.len()] = [const { OnceLock::new() }; SMALL.len()];
    let i = wf_words::known(language).and_then(|l| SMALL.iter().position(|(n, ..)| *n == l)).unwrap_or(0);
    // Both are as long as each other, and the first is English.
    let (cell, (name, refused, runs)) = (&ALL[i], SMALL[i]);
    cell.get_or_init(|| {
        // The days of the week as Windows calls them there, without their last letter: it is another in "on Wednesday" in many languages.
        let days = (0..7).filter_map(|d| time::utc(f64::from(d) * time::DAY)).map(|c| place::date(&c, Some(name), Some("dddd"))).filter_map(|d| {
            let d: Vec<char> = plain(&d, name).split_whitespace().next()?.chars().collect();
            Some(if d.len() > 4 { (d.iter().take(d.len() - 1).collect(), 3) } else { (d.into_iter().collect(), 0) })
        }).collect();
        Small { refused, days, runs: runs.split(' ').map(squeezed).collect() }
    })
}
impl Small {
    pub fn has(&self, word: &str) -> bool { self.refused.split(' ').any(|w| w == word) || self.days.iter().any(|(d, more)| word.strip_prefix(d.as_str()).is_some_and(|rest| rest.chars().count() <= *more)) }
}

/// What is said, word for word, with where each stands in the text it came from.
pub(crate) struct Said { text: String, words: Vec<(String, usize, usize)>, pub squeezed: String }
impl Said {
    pub fn of(text: &str, language: &str) -> Said {
        let text = normal(text, NormalizationC);
        let is = plain(&text, language);
        // "open {x}" is how it is written down, and nobody says it.
        if is.contains('{') { return Said { text: String::new(), words: Vec::new(), squeezed: String::new() }; }
        let all = cut(&text);
        let wanted: Vec<&str> = is.split(' ').filter(|w| !w.is_empty()).collect();
        // What was made plain is a piece of all the words, without the polite ones at the ends. Should it not be, nobody knows how it was written, and without a
        // text nothing stands in a gap ("C++" would be "c").
        let at = (0..=all.len().saturating_sub(wanted.len())).find(|at| all.get(*at..*at + wanted.len()).is_some_and(|w| w.iter().map(|w| w.0.as_str()).eq(wanted.iter().copied())));
        let n = wanted.len();
        let squeezed = squeezed(&is);
        match at { Some(at) => Said { text, words: all.into_iter().skip(at).take(n).collect(), squeezed }, None => Said { words: cut(&is), text: String::new(), squeezed } }
    }
    fn word(&self, i: usize) -> &str { self.words.get(i).map_or("", |w| &w.0) }
    /// What stands between this word and the next.
    fn between(&self, i: usize) -> &str { match (self.words.get(i), self.words.get(i + 1)) { (Some(a), Some(b)) => self.text.get(a.2..b.1).unwrap_or(""), _ => "" } }
}

/// The words of a text as [`wf_words::plain`] cuts them, with where each begins and ends.
fn cut(text: &str) -> Vec<(String, usize, usize)> {
    let (mut all, mut word, mut from, mut to) = (Vec::new(), String::new(), 0, 0);
    for (at, c) in text.char_indices() {
        if is_unseen(c) || matches!(c, '\'' | '’' | '‘' | 'ʼ' | 'ʹ' | '´' | '`') && !word.is_empty() { continue; }
        if c.is_alphanumeric() || is_mark(c) { if word.is_empty() { from = at; } to = at + c.len_utf8(); word.extend(c.to_lowercase()); }
        else if !word.is_empty() { all.push((std::mem::take(&mut word), from, to)); }
    }
    if !word.is_empty() { all.push((word, from, to)); }
    all
}

/// The most words that stand in one gap.
const IN_A_GAP: usize = 6;
const QUOTES: [char; 15] = ['"', '“', '”', '„', '«', '»', '\'', '‘', '’', '‚', '‹', '›', '「', '」', '`'];
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece { Word(String), Gap }
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape { pub language: &'static str, pub pieces: Vec<Piece>, /** Compared without spaces and accents too: what the person has named themselves, and has to be able to say. */ pub squeezed: Option<String> }

/// "Open {file name}" is "Open  {gap} " and a gap called "file name". None when a brace has no other half, or a gap no name.
pub(crate) fn gaps_in(words: &str) -> Option<(String, Vec<String>)> {
    let (mut out, mut names, mut rest) = (String::new(), Vec::new(), words);
    while let Some((before, after)) = rest.split_once('{') {
        let (name, after) = after.split_once('}')?;
        if before.contains('}') || name.contains('{') || !name.chars().any(char::is_alphanumeric) { return None; }
        out.push_str(before);
        out.push_str(" {gap} ");
        names.push(name.trim().to_string());
        rest = after;
    }
    if rest.contains('}') { return None; }
    out.push_str(rest);
    Some((out, names))
}

impl Shape {
    /// `words` with its gaps as [`gaps_in`] writes them.
    pub fn of(words: &str, language: &str, is_named: bool) -> Shape {
        let language = wf_words::known(language).unwrap_or("en");
        let is = plain(words, language);
        let pieces: Vec<Piece> = is.split(' ').filter(|w| !w.is_empty()).map(|w| if w == "{gap}" { Piece::Gap } else { Piece::Word(w.into()) }).collect();
        let squeezed = (is_named && !pieces.contains(&Piece::Gap)).then(|| squeezed(&is)).filter(|s| !s.is_empty());
        Shape { language, pieces, squeezed }
    }
    pub fn gaps(&self) -> usize { self.pieces.iter().filter(|p| **p == Piece::Gap).count() }
    /// A gap that follows a gap: nothing says where one ends.
    pub fn is_split(&self) -> bool { !self.pieces.windows(2).any(|p| p == [Piece::Gap, Piece::Gap]) }
    /// Something in it says what to do: "and" between two gaps would fit half of all that is said.
    /// Whether what is said for the one is said for the other too.
    pub fn is_like(&self, o: &Shape) -> bool { self.pieces == o.pieces || self.squeezed.is_some() && self.squeezed == o.squeezed }
    pub fn says_something(&self) -> bool { self.pieces.iter().any(|p| matches!(p, Piece::Word(w) if w.chars().map(|c| if is_unspaced(c) { 2 } else { 1 }).sum::<usize>() >= 3 && !small(self.language).has(w))) }

    /// Word for word, with nothing left over.
    pub fn is_said(&self, said: &Said) -> bool { !self.pieces.is_empty() && self.pieces.len() == said.words.len() && self.pieces.iter().zip(&said.words).all(|(p, w)| matches!(p, Piece::Word(p) if *p == w.0)) }

    /// What stood in the gaps, when the rest is word for word the same and there is one way only to see it.
    pub fn fills(&self, said: &Said, theirs: &[&'static Small]) -> Option<Vec<String>> {
        let (n, gaps) = (said.words.len(), self.gaps());
        if gaps == 0 || gaps > 4 || n < self.pieces.len() || n > self.pieces.len() + gaps * (IN_A_GAP - 1) || !self.is_split() { return None; }
        let (mut ways, mut now) = (Vec::new(), Vec::new());
        self.go(0, 0, said, &mut now, &mut ways);
        let [way] = ways.as_slice() else { return None };
        // One sentence and not two: "Stop. The music".
        if (0..n).any(|i| { let b = said.between(i); b.contains('\n') || b.rfind(['.', '!', '?', '…']).is_some_and(|at| b.get(at..).is_some_and(|b| b.contains(char::is_whitespace))) }) { return None; }
        way.iter().map(|&(a, b)| said.name(a, b, theirs)).collect()
    }
    fn go(&self, p: usize, w: usize, said: &Said, now: &mut Vec<(usize, usize)>, ways: &mut Vec<Vec<(usize, usize)>>) {
        if ways.len() > 1 { return; }
        match self.pieces.get(p) {
            None => if w == said.words.len() { ways.push(now.clone()); },
            Some(Piece::Word(is)) => if w < said.words.len() && said.word(w) == is { self.go(p + 1, w + 1, said, now, ways); },
            Some(Piece::Gap) => for n in 1..=IN_A_GAP.min(said.words.len().saturating_sub(w)) { now.push((w, w + n)); self.go(p + 1, w + n, said, now, ways); now.pop(); },
        }
    }
}

impl Said {
    /// The words from `a` up to `b` as they were written, when they can be a name of something: no part of a sentence, no time, no second thing.
    fn name(&self, a: usize, b: usize, theirs: &[&'static Small]) -> Option<String> {
        let words = self.words.get(a..b).filter(|w| !w.is_empty())?;
        let (from, to) = (words.first()?.1, words.last()?.2);
        // Signs that belong to it stand right beside it: C++, 50%, .NET, #1, C:\temp\.
        let is_sign = |c: &char| !c.is_whitespace() && !c.is_alphanumeric();
        let left: usize = self.text.get(..from)?.chars().rev().take_while(is_sign).map(char::len_utf8).sum();
        let right: usize = self.text.get(to..)?.chars().take_while(is_sign).map(char::len_utf8).sum();
        let whole = self.text.get(from - left..to + right)?;
        let ends = ['.', ',', '!', '?', ';', ':', '…'];
        let is_quoted = whole.starts_with(QUOTES) && whole.trim_end_matches(ends).ends_with(QUOTES);
        let name = whole.trim_end_matches(ends).trim_matches(QUOTES).trim_start_matches(['(', '[', '{', ',', ';', ':', '¿', '¡']);
        let name = if name.contains(['(', '[', '{']) { name } else { name.trim_end_matches([')', ']', '}']) }.trim_end_matches(ends).trim_matches(QUOTES);
        if name.is_empty() || name.chars().count() > 120 { return None; }
        // Put in quotes, it is a name whatever it holds, and that is why somebody put it in quotes.
        if is_quoted && !name.contains(QUOTES) { return Some(name.into()); }
        // One thing written without a space is an address, a path or a name of a file, whatever small words stand in it.
        let is_one = words.len() > 1 && !name.contains(char::is_whitespace) && name.contains(|c: char| is_sign(&c) && !matches!(c, '-' | '–' | '\'' | '’'));
        for (k, w) in words.iter().enumerate() {
            if !is_one && theirs.iter().any(|l| l.has(&w.0)) { return None; }
            // l'agenda, dell'ufficio, don't, it's: something small is written together with it. "Anna's" is Anna.
            if let Some((before, after)) = self.text.get(w.1..w.2)?.split_once(['\'', '’']) {
                let before = before.to_lowercase();
                if if after.eq_ignore_ascii_case("s") { before == "let" || theirs.iter().any(|l| l.has(&before)) } else { before.chars().count() <= 5 } { return None; }
            }
            let Some(next) = words.get(k + 1) else { continue };
            let gap = self.between(a + k);
            // "Paint, Word", "Paint - draw", "Paint & Word". Not "C++ book" or "50% off".
            let lone = gap.trim_start_matches(['+', '#', '%', '°', '*', '$', '€', '£', ')']);
            if gap.contains(char::is_whitespace) && lone.contains(['.', ',', ';', ':', '!', '?', '-', '–', '—', '&', '/', '+', '=', '\n', '"', '“', '”', '„', '«', '»', '|']) { return None; }
            // A time of day beside something else: "Anna 15:30".
            let is_number = |w: &str, n: usize| w.len() <= 2 && w.len() >= n && w.bytes().all(|b| b.is_ascii_digit());
            if words.len() > 2 && matches!(gap, ":" | ".") && is_number(&w.0, 1) && is_number(&next.0, 2) { return None; }
        }
        Some(name.into())
    }
}
