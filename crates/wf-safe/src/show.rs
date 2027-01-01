//! What is about to be done, written so that a person sees all of it: what cannot be seen is written out, and what looks like something else says what it is.

use crate::words::{is_other_alphabet, looks_like};
use wf_base::text::is_unseen;

/// The most that is shown of one thing. The middle goes first: what matters hides at the end.
const HEAD: usize = 1500;
const TAIL: usize = 700;

/// Everything that is there, on lines of its own when `lines` is set.
pub fn whole(text: &str, lines: bool) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    let mut spaces = 0;
    let mut last = ' ';
    while let Some(c) = chars.next() {
        if matches!(c, ' ' | '\u{a0}' | '\u{3000}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}') { spaces += 1; if chars.peek().is_some() { continue; } }
        // Spaces enough to push the end of a name out of sight are counted instead of shown.
        if spaces > 0 { if spaces > 8 { out.push_str(&format!(" [{spaces} spaces] ")); } else { out.extend(std::iter::repeat_n(' ', spaces)); } spaces = 0; if c == ' ' || c == '\u{a0}' { continue; } }
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{85}' => if lines { out.push('\n') } else { out.push_str(" ⏎ ") },
            '\t' => out.push(if lines { '\t' } else { ' ' }),
            // One picture made of several: a family, a flag.
            '\u{200d}' if last as u32 > 0x2190 && chars.peek().is_some_and(|n| *n as u32 > 0x2190) => out.push(c),
            c if c.is_control() || is_unseen(c) || is_blank(c) => out.push_str(&format!("[U+{:04X}]", c as u32)),
            c => out.push(c),
        }
        last = c;
    }
    let mut out = out.trim().to_string();
    for note in disguises(&out) { out.push_str(&note); }
    middle_out(&out)
}
pub fn line(text: &str) -> String { whole(text, false) }

/// Letters that take up room and show nothing.
fn is_blank(c: char) -> bool { matches!(c as u32, 0x115F | 0x1160 | 0x3164 | 0xFFA0 | 0x2800 | 0x34F | 0x17B4 | 0x17B5 | 0xFE00..=0xFE0E) }

/// "pаypal.com" with a Cyrillic а in it: which letters are not what they look like.
fn disguises(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if out.len() >= 4 || !word.chars().any(|c| c.is_ascii_alphabetic()) { continue; }
        let other: Vec<char> = word.chars().filter(|c| is_other_alphabet(*c) && looks_like(*c).is_some() || is_other_alphabet(*c)).collect();
        if let Some(c) = other.first() { out.push(format!(" [“{word}”: {c} is U+{:04X}, {}]", *c as u32, if (*c as u32) < 0x400 { "Greek" } else { "Cyrillic" })); }
    }
    out
}

fn middle_out(text: &str) -> String {
    let count = text.chars().count();
    if count <= HEAD + TAIL + 40 { return text.to_string(); }
    let head: String = text.chars().take(HEAD).collect();
    let tail: String = text.chars().skip(count - TAIL).collect();
    format!("{head} [… {} more characters …] {tail}", count - HEAD - TAIL)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_stays_hidden() {
        assert_eq!(line("a\u{202e}gpj.exe"), "a[U+202E]gpj.exe");
        assert_eq!(line("invoice.pdf                      .exe"), "invoice.pdf [22 spaces] .exe");
        assert_eq!(line("a\nb"), "a ⏎ b");
        assert_eq!(whole("a\r\nb", true), "a\nb");
        assert!(line("p\u{430}ypal.com").contains("Cyrillic"));
        assert_eq!(line("Привет мир"), "Привет мир");
        assert_eq!(line("Ordinary  text, two spaces"), "Ordinary  text, two spaces");
        let long = "x".repeat(5000) + "rm -rf";
        assert!(line(&long).ends_with("rm -rf") && line(&long).contains("2806 more characters"));
    }
}
