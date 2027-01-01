//! Texts from outside made into text: whatever code page they were written in, and no more of them than was asked for.
use wf_base::stop::Stop;
use windows::Win32::Globalization::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::PCSTR;

/// What has been read so far, up to so many letters.
pub struct Out<'a> { pub s: String, left: usize, pub stop: &'a Stop }
impl<'a> Out<'a> {
    pub fn new(most: usize, stop: &'a Stop) -> Out<'a> { Out { s: String::new(), left: most, stop } }
    /// Nothing more is wanted: whoever reads can stop reading.
    pub fn is_full(&self) -> bool { self.left == 0 || self.stop.is_set() }
    pub fn add(&mut self, t: &str) {
        if t.len() <= self.left { self.left -= if t.is_ascii() { t.len() } else { t.chars().count() }; self.s += t; return; }
        match t.char_indices().nth(self.left) { Some((end, _)) => { self.s += &t[..end]; self.left = 0; } None => { self.left -= t.chars().count(); self.s += t; } }
    }
    /// Only at the end of a line that has something in it: nothing is separated by more than one empty line.
    pub fn line(&mut self) { let end = self.s.trim_end_matches([' ', '\t']).len(); self.left += self.s.len() - end; self.s.truncate(end); if !self.s.is_empty() && !self.s.ends_with("\n\n") { self.add("\n"); } }
    /// Begins a new line when there is something on this one.
    pub fn fresh(&mut self) { if !self.s.is_empty() && !self.s.ends_with('\n') { self.line(); } }
    pub fn left(&self) -> usize { self.left }
    /// Takes back the blanks at the end.
    pub fn trim(&mut self) { let end = self.s.trim_end_matches(' ').len(); self.left += self.s.len() - end; self.s.truncate(end); }
    /// All from there on in one line.
    pub fn flat(&mut self, from: usize) {
        let Some(t) = self.s.get(from..) else { return };
        let one = t.split_whitespace().collect::<Vec<_>>().join(" ");
        self.left += t.chars().count() - one.chars().count();
        self.s.truncate(from);
        self.s += &one;
    }
    /// After a cell of a table.
    pub fn cell(&mut self) { self.trim(); self.add("\t"); }
    /// A blank between two words, when there is none.
    pub fn blank(&mut self) { if !self.s.is_empty() && !self.s.ends_with([' ', '\n', '\t']) { self.add(" "); } }
    pub fn end(self) -> String { let full = self.left == 0; let mut s = self.s; s.truncate(s.trim_end().len()); if full { s.pop(); s.push('…'); } s }
}

/// `strict`: None when there is a letter in it that this code page does not have.
pub fn decode_as(cp: u32, b: &[u8], strict: bool) -> Option<String> {
    if b.is_empty() { return Some(String::new()); }
    if cp == CP_UTF8 { return if strict { std::str::from_utf8(b).ok().map(str::to_string) } else { Some(String::from_utf8_lossy(b).into_owned()) }; }
    // Not more at once than a number of 32 bits can say.
    let b = b.get(..b.len().min(1 << 30))?;
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(if strict { MB_ERR_INVALID_CHARS.0 } else { 0 });
    let n = unsafe { MultiByteToWideChar(cp, flags, b, None) };
    if n <= 0 { return None; }
    let mut w = vec![0u16; n as usize];
    unsafe { MultiByteToWideChar(cp, flags, b, Some(&mut w)) };
    Some(String::from_utf16_lossy(&w))
}
pub fn decode(cp: u32, b: &[u8]) -> String { decode_as(cp, b, false).unwrap_or_else(|| b.iter().map(|c| *c as char).collect()) }

/// The code page behind the name that mails and pages give it.
pub fn code_page(name: &str) -> Option<u32> {
    let n = name.trim().trim_matches(['"', '\'']).to_ascii_lowercase().replace('_', "-");
    let digits = |s: &str| s.parse::<u32>().ok();
    Some(match n.as_str() {
        "utf-8" | "utf8" => CP_UTF8, "us-ascii" | "ascii" | "latin1" | "iso-8859-1" | "l1" | "iso8859-1" => 1252, "utf-16" | "utf-16le" | "unicode" => 1200, "utf-16be" => 1201, "utf-7" => 65_000,
        "gb2312" | "gbk" | "x-gbk" | "euc-cn" => 936, "gb18030" => 54_936, "big5" | "big5-hkscs" => 950, "shift-jis" | "x-sjis" | "sjis" | "ms-kanji" => 932, "euc-jp" => 20_932, "iso-2022-jp" => 50_220,
        "euc-kr" | "ks-c-5601-1987" | "ksc5601" => 949, "koi8-r" => 20_866, "koi8-u" => 21_866, "tis-620" => 874, "macintosh" | "x-mac-roman" => 10_000, "iso-8859-8-i" => 28_598, "iso-8859-9" => 1254, "iso-8859-11" => 874,
        _ => { if let Some(d) = n.strip_prefix("windows-").or(n.strip_prefix("cp")).or(n.strip_prefix("ibm")).or(n.strip_prefix("x-cp")).or(n.strip_prefix("dos-")) { digits(d)? } else { let d = digits(n.strip_prefix("iso-8859-")?)?; if (2..=15).contains(&d) { 28_590 + d } else { return None } } }
    }).filter(|cp| matches!(cp, 1200 | 1201) || unsafe { IsValidCodePage(*cp) }.as_bool())
}
pub fn in_charset(name: Option<&str>, b: &[u8]) -> String {
    match name.and_then(code_page) {
        Some(1200) => wide(b, u16::from_le_bytes), Some(1201) => wide(b, u16::from_be_bytes),
        // What says it is one thing and is UTF-8 all the same is common enough.
        Some(cp) if cp != CP_UTF8 && !b.is_ascii() && std::str::from_utf8(b).is_ok() && matches!(cp, 1252 | 1250) => String::from_utf8_lossy(b).into_owned(),
        Some(cp) => decode(cp, b),
        None => any(b),
    }
}
fn wide(b: &[u8], f: fn([u8; 2]) -> u16) -> String { String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>()) }
/// Two bytes for each letter, the lower one first.
pub fn utf16(b: &[u8]) -> String { wide(b, u16::from_le_bytes) }

/// A text file in whatever code page it was written, also when it does not say which.
pub fn any(b: &[u8]) -> String {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) || b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) { return wf_base::files::text_of(b); }
    let look = &b[..b.len().min(16 << 10)];
    // Two bytes for each letter: every other one is nought where the letters are ours.
    let noughts = |from: usize| look.iter().skip(from).step_by(2).filter(|c| **c == 0).count();
    if look.len() >= 4 && noughts(1) * 5 > look.len() && noughts(0) * 20 < look.len() { return wide(b, u16::from_le_bytes); }
    if look.len() >= 4 && noughts(0) * 5 > look.len() && noughts(1) * 20 < look.len() { return wide(b, u16::from_be_bytes); }
    if let Ok(s) = std::str::from_utf8(b) { return s.into(); }
    // Cut in the middle of the last letter.
    if let Err(e) = std::str::from_utf8(b) && e.error_len().is_none() { return String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(); }
    decode(guess(b), b)
}

fn guess(b: &[u8]) -> u32 {
    let at = b.iter().position(|c| *c >= 0x80).unwrap_or(0);
    let look = &b[at.saturating_sub(200)..b.len().min(at + (16 << 10))];
    let (acp, oem) = unsafe { (GetACP(), GetOEMCP()) };
    let own = if acp == CP_UTF8 { 1252 } else { acp };
    let high = look.iter().filter(|c| **c >= 0x80).count();
    let together = look.windows(2).filter(|w| w[0] >= 0x80 && w[1] >= 0x80).count();
    // Western letters stand alone between plain ones. Where they stand in rows it is another script, and Windows knows many.
    if together * 2 > high && high > 4 && let Some(cp) = detect(look) { return cp; }
    let mut all = vec![own, 1252, if matches!(oem, 0 | CP_UTF8) { 850 } else { oem }, 850];
    all.dedup();
    let mut best = (i32::MIN, own);
    for cp in all { let s = decode_as(cp, look, false).map_or(i32::MIN, |t| natural(&t)); if s > best.0 { best = (s, cp); } }
    best.1
}
/// How much it looks like words: letters beside letters, and no signs in the middle of them.
fn natural(t: &str) -> i32 {
    let c: Vec<char> = t.chars().collect();
    let mut sum = 0;
    for (i, &x) in c.iter().enumerate().filter(|(_, x)| !x.is_ascii()) {
        let (a, b) = (i.checked_sub(1).and_then(|i| c.get(i)).copied().unwrap_or(' '), c.get(i + 1).copied().unwrap_or(' '));
        sum += if (x as u32) < 0xA0 || x == '\u{FFFD}' { -6 } else if x.is_alphabetic() { if x.is_uppercase() && a.is_lowercase() { -2 } else if a.is_alphabetic() || b.is_alphabetic() { 2 } else { 0 } } else if a.is_alphabetic() && b.is_alphabetic() && !matches!(x, '’' | '\u{AD}' | '·' | '–') { -3 } else if (0x2500..0x25FF).contains(&(x as u32)) { -1 } else { 0 };
    }
    sum
}
fn detect(b: &[u8]) -> Option<u32> {
    crate::com::ready();
    let m: IMultiLanguage2 = unsafe { CoCreateInstance(&CMultiLanguage, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let mut found = [DetectEncodingInfo::default(); 8];
    let (mut len, mut n) = (b.len() as i32, 8);
    unsafe { m.DetectInputCodepage(MLDETECTCP_NONE.0 as u32, 0, PCSTR(b.as_ptr()), &mut len, found.as_mut_ptr(), &mut n) }.ok()?;
    found.iter().take(n.clamp(0, 8) as usize).map(|f| (f.nCodePage, f.nConfidence)).filter(|(cp, _)| *cp != 20_127 && *cp != CP_UTF8 && decode_as(*cp, b.get(..b.len() - b.len().min(4)).unwrap_or(b), false).is_some()).max_by_key(|f| f.1).map(|f| match f.0 { 28_591 => 1252, cp => cp })
}

pub fn base64(t: &[u8]) -> Vec<u8> {
    let (mut out, mut hold, mut n) = (Vec::with_capacity(t.len() / 4 * 3), 0u32, 0);
    for c in t {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => break, _ => continue };
        hold = hold << 6 | v as u32;
        n += 6;
        if n >= 8 { n -= 8; out.push((hold >> n) as u8); }
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;
    fn encode(cp: u32, t: &str) -> Vec<u8> { let w: Vec<u16> = t.encode_utf16().collect(); let mut b = vec![0u8; w.len() * 4]; let n = unsafe { WideCharToMultiByte(cp, 0, &w, Some(&mut b), None, None) }; b.truncate(n as usize); b }
    #[test]
    fn in_any_code_page() {
        let swedish = "Sammanträdet börjar klockan nio på måndag. Hälsningar från Åsa, som är på väg hem över ön.\r\n";
        for cp in [1252, 850, 437, 65001] { assert_eq!(any(&encode(cp, swedish)), swedish, "{cp}"); }
        for (f, t) in [(true, "le"), (false, "be")] { let b: Vec<u8> = swedish.encode_utf16().flat_map(|c| if f { c.to_le_bytes() } else { c.to_be_bytes() }).collect(); assert_eq!(any(&b), swedish, "{t}"); }
        let russian = "Встреча начинается в понедельник в девять часов утра. С уважением, Анна Иванова, которая уже едет домой через весь город.\r\n".repeat(3);
        for cp in [1251, 20866] { assert_eq!(any(&encode(cp, &russian)), russian, "{cp}"); }
        let japanese = "会議は月曜日の午前九時に始まります。よろしくお願いいたします。東京都の本社ビルでお待ちしております。\r\n".repeat(3);
        assert_eq!(any(&encode(932, &japanese)), japanese);
        for b in [&b""[..], b"\0", b"\0\0\0", b"\xff", b"a\xff\xfe\0", b"\xe5"] { let _ = any(b); }
        assert_eq!(any(b"abc \xc3"), "abc ");
    }
    #[test]
    fn names_of_code_pages() {
        assert_eq!((code_page("UTF-8"), code_page("\"iso-8859-15\""), code_page("windows-1251"), code_page("cp850"), code_page("klingon"), code_page("windows-99999")), (Some(65001), Some(28605), Some(1251), Some(850), None, None));
        assert_eq!(in_charset(Some("iso-8859-1"), "åäö".as_bytes()), "åäö");
    }
    #[test]
    fn no_more_than_asked_for() {
        let s = Stop::new();
        let mut o = Out::new(5, &s);
        o.add("åä"); o.add("😀öabc"); assert!(o.is_full());
        assert_eq!(o.end(), "åä😀ö…");
        let mut o = Out::new(50, &s);
        o.fresh(); o.add("a "); o.fresh(); o.fresh(); o.add("b"); o.line(); o.line(); o.line(); o.add("c");
        assert_eq!(o.end(), "a\nb\n\nc");
        assert_eq!(base64(b"w6XDpA==\r\n"), "åä".as_bytes());
    }
}
