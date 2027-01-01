//! What Windfall itself says, and the words it listens for itself, in every language it knows. Everything a person reads or hears from
//! Windfall and not from their assistant comes from here.
//!
//! The texts of all languages lie packed in the program (they are small); what has to be fetched for a language is only its speech.
//! They are written in `texts/<area>.<language>.json`, `{"key": "text with {name}"}`, one area for each owner (`ask` belongs to wf-safe).
//! `KEYS.md` lists them.
#[cfg(test)]
mod all_texts;
mod aloud;
mod language;
mod letters;
mod number;
mod pack;
mod said;
mod spelled;
mod windows_has;
mod words;

pub use aloud::aloud;
pub use language::language_of;
pub use said::{Answer, Meant, answer, meant, plain};
pub use windows_has::of_windows;
pub use words::Words;

/// The languages there are texts for: code, its name in itself, its name in English.
pub fn languages() -> &'static [(&'static str, &'static str, &'static str)] { &pack::LANGUAGES }
/// Our code for a language as Windows or a model writes it ("nb-NO", "sv_SE", "PT"). None when it is not one of ours.
pub fn known(tag: &str) -> Option<&'static str> { index(tag).and_then(|i| pack::LANGUAGES.get(i)).map(|l| l.0) }

fn index(tag: &str) -> Option<usize> {
    let first = tag.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    let code = match first.as_str() { "nb" | "nn" => "no", "mo" => "ro", c => c };
    pack::LANGUAGES.iter().position(|l| l.0 == code)
}
