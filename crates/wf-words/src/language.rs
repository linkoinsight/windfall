//! Which language a text is in. It goes by the texts of Windfall itself: what letters stand together, two to four at a time, and which whole
//! words there are, in each of the languages. So it costs nothing in the program, and some 25 ms the first time it is asked.
//! Windows can guess languages too (Extended Linguistic Services), but it was right in 74 of 100 of the same short sentences, and this in 97.
use crate::letters::{cut, words};
use crate::pack::{KINDS, LANGUAGES};
use crate::{index, words as texts};
use std::sync::OnceLock;

const N: usize = LANGUAGES.len();
const PLACES: usize = 1 << 15;
/// So much is one step of e in the table.
const E: f32 = 16.0;
/// What the languages of the person, and the first of them, have to begin with. Two words of another language outweigh it.
const THEIRS: f32 = 10.0;
const FIRST: f32 = 12.0;
/// So much more has to speak for it than for the next one.
const MARGIN: f32 = 2.0;
/// How much of it is known at the least, for each sign of it, when the language is one of theirs and when it is another. A text in a language
/// that is not among ours, or a name, stays below it.
const KNOWN: f32 = -9.3;
const KNOWN_WELL: f32 = -8.7;
/// With such a lead it does not matter how much is known: only that language has these letters.
const CLEAR: f32 = 25.0;
/// More words than these tell nothing more.
const MOST: usize = 200;

struct Table {
    /// How seldom it is in each language: -ln of its share, in steps of 1/[`E`].
    seldom: Vec<[u8; N]>,
    /// Every word in the upper half, and the languages that have it in the lower, one bit each. In order.
    has: Vec<u64>,
}

impl Table {
    fn has(&self, word: &str) -> u32 { self.has.binary_search_by_key(&whole(word), |w| (w >> 32) as u32).ok().and_then(|at| self.has.get(at)).map_or(0, |w| *w as u32) }
}

const START: u32 = 2_166_136_261;
fn add(hash: u32, letter: char) -> u32 { (hash ^ letter as u32).wrapping_mul(16_777_619) }
fn end(hash: u32) -> u32 { hash ^ hash >> 15 }
/// Every two, three and four letters that stand together, with a sign before and after the word, and the word itself.
fn signs(word: &str, room: &mut Vec<char>, mut each: impl FnMut(usize)) {
    room.clear();
    room.extend(std::iter::once('_').chain(word.chars()).chain(['_']));
    for at in 0..room.len() {
        let mut hash = START;
        for (n, c) in room.iter().skip(at).take(4).enumerate() {
            hash = add(hash, *c);
            if n > 0 { each(end(hash) as usize % PLACES); }
        }
    }
    each(whole(word) as usize % PLACES);
}
fn whole(word: &str) -> u32 { end(word.chars().fold(add(START, '='), add)) }
fn tells(word: &str) -> bool { !word.starts_with('{') && !word.contains(|c: char| c.is_ascii_digit()) }

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Table { seldom: vec![[0; N]; PLACES], has: Vec::new() };
        let (mut count, mut room) = (vec![0u16; PLACES], Vec::new());
        for l in 0..N {
            count.fill(0);
            let mut all = 0u32;
            let phrases = (0..KINDS.len()).flat_map(|k| texts::said(l, k));
            for word in texts::texts(l).chain(phrases).flat_map(cut).filter(|w| tells(w)) {
                signs(&word, &mut room, |s| if let Some(c) = count.get_mut(s) { *c = c.saturating_add(1); all += 1; });
                table.has.push(u64::from(whole(&word)) << 32 | 1 << l);
            }
            // What is never there counts as a tenth of a time.
            let all = (all as f32 + 0.1 * PLACES as f32).ln();
            let steps: Vec<u8> = (0..1000u16).map(|c| ((all - (f32::from(c) + 0.1).ln()) * E).round().clamp(0.0, 255.0) as u8).collect();
            for (row, c) in table.seldom.iter_mut().zip(&count) {
                if let (Some(s), Some(step)) = (row.get_mut(l), steps.get(usize::from(*c).min(steps.len() - 1))) { *s = *step; }
            }
        }
        table.has.sort_unstable();
        table.has.dedup_by(|next, first| *next >> 32 == *first >> 32 && { *first |= *next; true });
        table.has.shrink_to_fit();
        table
    })
}

/// The language a text is written in, by its letters and small words. The first of `likely` is the likeliest, the others and English come next,
/// and any other has to show itself clearly. None when it cannot be told, as with a name: then it is best to stay with the one before.
pub fn language_of(text: &str, likely: &[String]) -> Option<&'static str> {
    let words: Vec<String> = words(text.get(..text.floor_char_boundary(4000)).unwrap_or_default()).into_iter().filter(|w| tells(w)).take(MOST).collect();
    if words.is_empty() { return None; }
    let table = table();
    let (mut sum, mut n, mut known, mut room) = ([0u32; N], 0u32, [0u32; N], Vec::new());
    for word in &words {
        signs(word, &mut room, |s| if let Some(row) = table.seldom.get(s) { n += 1; for (sum, s) in sum.iter_mut().zip(row) { *sum += u32::from(*s); } });
        let has = table.has(word);
        // A word that many have is a name, or belongs to nobody.
        if has.count_ones() < 9 { for (l, k) in known.iter_mut().enumerate() { *k += has >> l & 1; } }
    }
    let theirs: Vec<usize> = likely.iter().filter_map(|l| index(l)).collect();
    let start = |l: usize| if theirs.first() == Some(&l) { FIRST } else if l == 0 || theirs.contains(&l) { THEIRS } else { 0.0 };
    let (mut best, mut next, mut l) = (f32::MIN, f32::MIN, 0);
    for (at, s) in sum.iter().enumerate() {
        let all = start(at) - *s as f32 / E;
        if all > best { (best, next, l) = (all, best, at); } else if all > next { next = all; }
    }
    let (known, count) = (known.get(l).copied()?, words.len() as f32);
    let each = (start(l) - best).abs() / n.max(1) as f32;
    let enough = best - next > CLEAR || 2.0 * known as f32 / count - each >= if start(l) > 0.0 { KNOWN } else { KNOWN_WELL };
    if !enough || best - next < MARGIN || words.len() < 3 && known == 0 { return None; }
    LANGUAGES.get(l).map(|l| l.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn sentences() -> Vec<(&'static str, &'static str)> {
        let (mut all, mut language) = (Vec::new(), "");
        for line in include_str!("sentences.txt").lines().map(str::trim).filter(|l| !l.is_empty()) {
            match line.strip_prefix("# ") { Some(l) => language = l, None => all.push((language, line)) }
        }
        all
    }
    /// Right, not told, wrong, in percent, and the wrong ones.
    fn share(all: &[(&str, &str)], likely: impl Fn(&str) -> Vec<String>) -> ([f32; 3], Vec<String>) {
        let (mut n, mut wrong) = ([0; 3], Vec::new());
        for (l, text) in all {
            let is = language_of(text, &likely(l));
            let k = if is == Some(l) { 0 } else if is.is_none() { 1 } else { 2 };
            n[k] += 1;
            if k > 0 { wrong.push(format!("{l} > {}: {text}", is.unwrap_or("-"))); }
        }
        (n.map(|n| n as f32 * 100.0 / all.len() as f32), wrong)
    }
    fn of(languages: &str) -> Vec<String> { languages.split_whitespace().map(str::to_string).collect() }

    #[test]
    fn the_language_of_short_sentences() {
        let all = sentences();
        let first = Instant::now();
        table();
        println!("the table: {:?}, {} words", first.elapsed(), table().has.len());
        for (l, ..) in LANGUAGES { assert!(all.iter().filter(|(of, _)| *of == l).count() >= 20, "{l}"); }
        let once = Instant::now();
        let (own, wrong) = share(&all, of);
        println!("each: {:?}", once.elapsed() / all.len() as u32);
        println!("one of theirs: {own:?}\n  {}", wrong.join("\n  "));
        for (likely, least) in [("", 94.0), ("sv", 94.0), ("cs", 93.0), ("no da sv", 94.0), ("en", 94.0)] {
            let (r, _) = share(&all, |_| of(likely));
            println!("likely {likely:?}: {r:?}");
            assert!(r[0] >= least && r[2] <= 2.5, "{likely}: {r:?}");
        }
        for (l, ..) in LANGUAGES {
            let of_it: Vec<_> = all.iter().copied().filter(|(of, _)| *of == l).collect();
            let ((with, _), (without, w)) = (share(&of_it, of), share(&of_it, |_| Vec::new()));
            println!("{l}: {:.0} % when it is theirs, {:.0} % when nothing is known of them  {}", with[0], without[0], w.join(" | "));
            assert!(with[0] >= 90.0 && without[0] >= 80.0, "{l}");
        }
        assert!(own[0] >= 98.0 && own[2] <= 0.5);
    }

    #[test]
    fn names_and_signs_tell_nothing() {
        let mut wrong = Vec::new();
        for text in ["", " ", "47", "…?!", "{x}", "Spotify", "Volvo", "iPhone 15", "Stockholm", "Marcus Eriksson", "😀", "日本語のテキストです", "שלום עולם", "ข้อความ", "1 2 3", "___", "a\u{300}\u{301}"] {
            if let Some(l) = language_of(text, &of("sv")) { wrong.push(format!("{text}: {l}")); }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(language_of("Öppna Spotify", &of("sv")), Some("sv"));
        assert_eq!(language_of("Open Spotify", &of("sv")), Some("en"));
        assert_eq!(language_of(&"Vad är klockan? ".repeat(100_000), &[]), Some("sv"));
    }

    /// Texts from elsewhere, `{"sv": ["…"]}` in the file WF_WORDS_TRY: only prints what comes out.
    #[test]
    fn of_texts_from_elsewhere() {
        let Some(j) = std::env::var("WF_WORDS_TRY").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| wf_base::json::Json::parse(&t).ok()) else { return };
        let all: Vec<(&str, &str)> = j.entries().iter().flat_map(|(l, t)| t.list().iter().map(move |t| (l.as_str(), t.text()))).collect();
        for likely in ["", "its own", "sv", "no da sv", "cs", "en"] { println!("likely {likely:?}: {:?}", share(&all, |l| of(if likely == "its own" { l } else { likely })).0); }
    }
}
