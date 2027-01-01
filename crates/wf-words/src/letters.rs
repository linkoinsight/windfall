//! Words as they are compared, however they were written or heard.
use wf_base::text::is_unseen;
use windows::Win32::Globalization::{NORM_FORM, NormalizationC, NormalizationD, NormalizeString};

/// One way of writing each letter: å as one sign or as a and a ring. What is no text comes back as it was.
fn normal(text: &str, form: NORM_FORM) -> String {
    if text.is_ascii() || text.is_empty() { return text.to_string(); }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut room = vec![0u16; wide.len() * 3 + 16];
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { NormalizeString(form, &wide, Some(&mut room)) };
    usize::try_from(n).ok().filter(|n| *n > 0).and_then(|n| room.get(..n)).map_or_else(|| text.to_string(), String::from_utf16_lossy)
}
fn is_mark(c: char) -> bool { matches!(c as u32, 0x300..=0x36F) }

/// The words of a text in small letters, without what stands between them. "don't" is one word: dont. A gap, `{x}`, is kept as it is.
pub fn words(text: &str) -> Vec<String> { cut(&normal(text, NormalizationC)) }
/// The same for a text that has one sign for each letter already, as all of ours have.
pub fn cut(text: &str) -> Vec<String> {
    let (mut all, mut word) = (Vec::new(), String::new());
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if is_unseen(c) || matches!(c, '\'' | '’' | '‘' | 'ʼ' | 'ʹ' | '´' | '`') && !word.is_empty() { continue; }
        if c.is_alphanumeric() || is_mark(c) { word.extend(c.to_lowercase()); continue; }
        if !word.is_empty() { all.push(std::mem::take(&mut word)); }
        if c == '{' && let Some(rest) = text.get(at..) && let Some(end) = rest.find('}') && let Some(gap) = rest.get(..=end)
            && gap.len() > 2 && gap.chars().all(|c| c.is_alphanumeric() || matches!(c, '{' | '}' | '_')) {
            all.push(gap.to_string());
            while chars.next_if(|(i, _)| *i <= at + end).is_some() {}
        }
    }
    if !word.is_empty() { all.push(word); }
    all
}

/// Without accents and with one sign for letters that sound the same: "sänk" and "sank", "groß" and "gros".
pub fn fold(word: &str) -> String {
    if word.is_ascii() { return word.to_ascii_lowercase(); }
    let mut out = String::with_capacity(word.len());
    for c in normal(&word.to_lowercase(), NormalizationD).chars().filter(|c| !is_mark(*c)) {
        out.push(match c { 'ø' => 'o', 'đ' => 'd', 'ł' => 'l', 'ß' => 's', 'ħ' => 'h', 'ı' => 'i', 'ς' => 'σ', 'æ' => 'a', c => c });
    }
    out
}
pub fn folded(text: &str) -> Vec<String> { words(text).iter().map(|w| fold(w)).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_come_out_the_same_however_they_are_written() {
        assert_eq!(words("Don’t — stop, it's «fine»!"), ["dont", "stop", "its", "fine"]);
        assert_eq!(words("A\u{30a}ngra det\u{ad}ta 47"), ["ångra", "detta", "47"]);
        assert_eq!(words("Open {x} and {two_words}, {not this}"), ["open", "{x}", "and", "{two_words}", "not", "this"]);
        assert_eq!(folded("Příště GROSSE Straße Ελλάς ħin Łódź"), ["priste", "grosse", "strase", "ελλασ", "hin", "lodz"]);
        assert!(words("{").is_empty() && words("{}'").is_empty() && words("").is_empty());
    }
}
