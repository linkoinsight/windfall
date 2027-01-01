//! The texts, unpacked once, and put together with what goes into them.
use crate::pack::{FORM, ITEM, LANGUAGES, PART, WAY};
use crate::{index, number};
use std::sync::OnceLock;
use windows::Win32::Storage::Compression::{COMPRESS_ALGORITHM, CloseDecompressor, CreateDecompressor, DECOMPRESSOR_HANDLE, Decompress};

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/words.bin"));

/// The keys in order, and after them each language's texts in the same order.
fn parts() -> &'static [&'static str] {
    static PARTS: OnceLock<Vec<&'static str>> = OnceLock::new();
    PARTS.get_or_init(|| {
        let raw = unpack().unwrap_or_else(|| { wf_base::log::note("words", "the texts could not be unpacked"); Vec::new() });
        let text: &'static str = String::from_utf8(raw).unwrap_or_default().leak();
        text.split(PART).collect()
    })
}
fn unpack() -> Option<Vec<u8>> {
    let size: usize = env!("WF_WORDS_BYTES").parse().ok()?;
    let mut out = vec![0u8; size];
    let (mut h, mut done) = (DECOMPRESSOR_HANDLE::default(), 0);
    // SAFETY: both pieces are ours, and their sizes are told as they are. The handle is let go of on every way out.
    let went = unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM(WAY), None, &mut h).ok()?;
        let went = Decompress(h, Some(PACKED.as_ptr().cast()), PACKED.len(), Some(out.as_mut_ptr().cast()), out.len(), Some(&mut done));
        let _ = CloseDecompressor(h);
        went
    };
    (went.is_ok() && done == size).then_some(out)
}

fn list(part: usize) -> Vec<&'static str> { parts().get(part).map(|p| p.split(ITEM).collect()).unwrap_or_default() }
fn keys() -> &'static [&'static str] { static KEYS: OnceLock<Vec<&'static str>> = OnceLock::new(); KEYS.get_or_init(|| list(0)) }
/// "" when it is missing in that language.
fn text(language: usize, key: usize) -> &'static str {
    static TEXTS: [OnceLock<Vec<&'static str>>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    TEXTS.get(language).and_then(|l| l.get_or_init(|| list(language + 1)).get(key).copied()).unwrap_or_default()
}

/// All of them, and the forms of a number each for itself, as they were written.
pub fn texts(language: usize) -> impl Iterator<Item = &'static str> {
    parts().get(language + 1).copied().unwrap_or_default().split(ITEM).flat_map(|t| {
        let sign = usize::from(t.starts_with(FORM));
        t.split(FORM).map(move |form| form.get(sign..).unwrap_or_default())
    })
}

/// As it was written, with all its forms.
#[cfg(test)]
pub fn raw(language: usize, key: &str) -> &'static str { keys().binary_search(&key).map_or("", |k| text(language, k)) }

/// The phrases of a kind ([`crate::pack::KINDS`]) in that language.
pub fn said(language: usize, kind: usize) -> impl Iterator<Item = &'static str> {
    parts().get(1 + LANGUAGES.len() + language).and_then(|p| p.split(ITEM).nth(kind)).unwrap_or_default().split(FORM).filter(|p| !p.is_empty())
}

/// One language's texts. Costs nothing to copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Words(usize);
impl Words {
    /// "sv", or as Windows writes it, "sv-SE". What is missing in it is said in English, and so is everything in a language we do not know.
    pub fn of(language: &str) -> Words { Words(index(language).unwrap_or_default()) }
    pub fn language(&self) -> &'static str { LANGUAGES.get(self.0).map_or("en", |l| l.0) }
    /// Whether there is a text with that key.
    pub fn has(&self, key: &str) -> bool { keys().binary_search(&key).is_ok() }
    /// "undone.files" with ("n", "3"): "Put back: 3 files." Knows how many forms the language has for numbers: it goes by the gap `n`, or
    /// else by the first that is a whole number.
    pub fn say(&self, key: &str, with: &[(&str, &str)]) -> String {
        let Ok(at) = keys().binary_search(&key) else {
            wf_base::log::note("words", format!("no text is called {key}"));
            return key.to_string();
        };
        let (language, text) = match text(self.0, at) { "" => (0, text(0, at)), t => (self.0, t) };
        let n = with.iter().find(|(name, _)| *name == "n").and_then(|(_, v)| number::whole(v)).or_else(|| with.iter().find_map(|(_, v)| number::whole(v)));
        fill(number::choose(text, LANGUAGES.get(language).map_or("en", |l| l.0), n), with)
    }
}

/// What is put in is never looked through for gaps itself.
fn fill(text: &str, with: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len() + with.iter().map(|(_, v)| v.len()).sum::<usize>());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        match after.split_once('}').and_then(|(name, after)| with.iter().find(|(n, _)| *n == name).map(|(_, v)| (v, after))) {
            Some((value, after)) => { out.push_str(value); rest = after; }
            None => { out.push('{'); rest = after; }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps_and_forms() {
        let (en, sv) = (Words::of("en"), Words::of("sv-SE"));
        assert_eq!((en.language(), sv.language(), Words::of("nb-NO").language(), Words::of("ja").language()), ("en", "sv", "no", "en"));
        assert_eq!(en.say("undo.files", &[("n", "1")]), "Put back: 1 file.");
        assert_eq!(en.say("undo.files", &[("n", "3")]), "Put back: 3 files.");
        assert_eq!(sv.say("undo.ask", &[("title", "a {n} b"), ("n", "4")]), "Ångra ”a {n} b”?");
        assert_eq!(sv.say("when.days", &[("n", "1")]), "Varje dag");
        assert_eq!(sv.say("when.days", &[("n", "2")]), "Varannan dag");
        assert_eq!(sv.say("act.open", &[]), "Öppnar {x}");
        assert_eq!(sv.say("no.such.key", &[]), "no.such.key");
        assert!(sv.has("button.stop") && !sv.has("button"));
    }
}
