//! Text from anywhere made safe to show or to pass on, and names compared as a person would.

/// Control characters and those nobody sees (marks for direction, tags, zero width) are taken away. They could hide an instruction or turn a line round.
pub fn clean(text: &str, keep_lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => { if chars.peek() != Some(&'\n') { out.push(if keep_lines { '\n' } else { ' ' }); } }
            '\n' | '\u{2028}' | '\u{2029}' => out.push(if keep_lines { '\n' } else { ' ' }),
            '\t' => out.push(if keep_lines { '\t' } else { ' ' }),
            c if c.is_control() || is_unseen(c) => {}
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

/// Unicode's format characters (Cf): there, and not to be seen.
pub fn is_unseen(c: char) -> bool {
    matches!(c as u32, 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x8E2 | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// At most that many characters, with … when something was left out.
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) { None => text.to_string(), Some(_) => { let end = text.char_indices().nth(max.saturating_sub(1)).map_or(0, |(i, _)| i); format!("{}…", text[..end].trim_end()) } }
}

pub fn one_line(text: &str, max: usize) -> String { cut(&clean(text, false), max) }

/// Small letters without accents that only some keyboards have, and without what a label carries for the keyboard or the eye (& … :).
/// "&Spara som…" and "spara som" are the same name.
pub fn plain_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    let mut space = false;
    while let Some(c) = chars.next() {
        if c == '&' && chars.peek().is_some_and(|n| n.is_alphanumeric()) { continue; }
        if c.is_whitespace() || c == '\u{a0}' { space = !out.is_empty(); continue; }
        if c.is_control() || is_unseen(c) || matches!(c, '…') { continue; }
        if space { out.push(' '); space = false; }
        match c { '’' | '‘' | '`' => out.push('\''), '“' | '”' | '„' => out.push('"'), '–' | '—' => out.push('-'), c => out.extend(c.to_lowercase()) }
    }
    while out.ends_with(['.', ':', ' ', '*']) { out.pop(); }
    out
}

/// The words of a text, in small letters, without marks between them.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).map(|w| w.trim_matches(['\'', '’']).to_lowercase()).filter(|w| !w.is_empty()).collect()
}

/// How many letters have to be changed, added, taken away or swapped with the next to come from one to the other.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut before2: Vec<usize> = Vec::new();
    let mut before: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let same = (a[i - 1] != b[j - 1]) as usize;
            row[j] = (before[j] + 1).min(row[j - 1] + 1).min(before[j - 1] + same);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { row[j] = row[j].min(before2[j - 2] + 1); }
        }
        before2 = std::mem::replace(&mut before, row);
    }
    before[b.len()]
}

/// UTF-16 with a zero at the end, as Windows wants it.
pub fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }
pub fn from_wide(text: &[u16]) -> String { String::from_utf16_lossy(&text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())]) }

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn base64(b: &[u8]) -> String {
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { o.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); } }
    o
}
/// Also the kind that is written in addresses. None when something else stands in it.
pub fn from_base64(s: &str) -> Option<Vec<u8>> {
    const VALUE: [u8; 256] = { let mut v = [255u8; 256]; let mut i = 0; while i < 64 { v[B64[i] as usize] = i as u8; i += 1; } v[b'-' as usize] = 62; v[b'_' as usize] = 63; v };
    let (mut n, mut bits, mut out) = (0u32, 0, Vec::with_capacity(s.len() / 4 * 3));
    for c in s.bytes() {
        if c.is_ascii_whitespace() || c == b'=' { continue; }
        let v = VALUE[c as usize];
        if v == 255 { return None; }
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((n >> bits) as u8); }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bytes_as_text_and_back() {
        for (b, t) in [(&b""[..], ""), (b"f", "Zg=="), (b"fo", "Zm8="), (b"foo", "Zm9v"), (&[255, 254, 0][..], "//4A")] { assert_eq!(base64(b), t); assert_eq!(from_base64(t).as_deref(), Some(b)); }
        assert_eq!((from_base64("__4A"), from_base64("a?")), (Some(vec![255, 254, 0]), None));
    }
    #[test]
    fn labels_are_compared_as_people_read_them() {
        for (a, b) in [("&Spara som…", "Spara som"), ("OK", "ok"), ("Name:", "name"), ("Don’t\u{a0}save", "don't save"), ("Save  As...", "save as")] { assert_eq!(plain_name(a), plain_name(b), "{a} | {b}"); }
        assert_ne!(plain_name("R&D"), plain_name("R & D"));
        assert_eq!(plain_name("Tom & Jerry"), "tom & jerry");
    }
    #[test]
    fn nothing_hidden_comes_along() { assert_eq!(clean("a\u{202e}b\u{e0041}\u{200b}c\r\nd\u{7}", false), "abc d"); }
    #[test]
    fn cutting_keeps_whole_characters() { assert_eq!(cut("😀😀😀", 2), "😀…"); assert_eq!(cut("abc", 3), "abc"); assert_eq!(cut("", 0), ""); }
    #[test]
    fn distances() { assert_eq!((distance("windfall", "windfal"), distance("ab", "ba"), distance("", "abc")), (1, 1, 3)); }
}
