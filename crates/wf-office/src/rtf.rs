//! Rich text, the old way of sharing a document between programs: words with orders in between.
use crate::text::{Out, decode};

#[derive(Clone, Copy)]
struct State { skip: bool, /** Hidden, or taken out while changes were followed. */ hidden: bool, /** So many letters stand after one in Unicode for those who do not know it. */ after: u32, cp: u32 }

impl State { fn off(&self) -> bool { self.skip || self.hidden } }

fn of_charset(n: i32, own: u32) -> u32 { match n { 128 => 932, 129 => 949, 130 => 1361, 134 => 936, 136 => 950, 161 => 1253, 162 => 1254, 163 => 1258, 177 => 1255, 178 => 1256, 186 => 1257, 204 => 1251, 222 => 874, 238 => 1250, 77 => 10_000, 255 => 850, _ => own } }

pub fn text(b: &[u8], out: &mut Out) {
    let mut own = 1252;
    let (mut now, mut up) = (State { skip: false, hidden: false, after: 1, cp: 1252 }, Vec::<State>::new());
    let mut fonts: Vec<(i32, u32)> = Vec::new();
    let (mut in_fonts, mut font) = (0usize, 0);
    let mut bytes: Vec<u8> = Vec::new();
    let (mut half, mut left_out) = (0u16, 0u32);
    let mut i = 0;
    while i < b.len() && !out.is_full() {
        let c = b[i];
        // Letters of an old code page are taken together: two of them may be one.
        if !bytes.is_empty() && !(c == b'\\' && b.get(i + 1) == Some(&b'\'')) && !(c >= 0x80 || now.cp > 900 && now.cp < 951 && !matches!(c, b'\\' | b'{' | b'}' | b'\r' | b'\n') && bytes.len() % 2 == 1) { if !now.off() { out.add(&decode(now.cp, &bytes)); } bytes.clear(); }
        match c {
            b'{' => { if up.len() < 2000 { up.push(now); } i += 1; }
            b'}' => { if up.len() == in_fonts { in_fonts = 0; } if let Some(s) = up.pop() { now = s; } left_out = 0; i += 1; }
            b'\r' | b'\n' => i += 1,
            b'\\' => {
                i += 1;
                let Some(&k) = b.get(i) else { break };
                if !k.is_ascii_alphabetic() {
                    i += 1;
                    match k {
                        b'\'' => {
                            let hex = b.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                            i += 2;
                            if left_out > 0 { left_out -= 1; } else if let Some(x) = hex && !now.off() { bytes.push(x); }
                        }
                        b'*' => now.skip = true,
                        b'~' => plain("\u{a0}", now, out), b'_' => plain("-", now, out), b'\r' | b'\n' => if !now.off() { out.line(); },
                        b'\\' | b'{' | b'}' => { if left_out > 0 { left_out -= 1; } else { plain(std::str::from_utf8(&[k]).unwrap_or(""), now, out); } }
                        _ => {}
                    }
                    continue;
                }
                let from = i;
                while b.get(i).is_some_and(u8::is_ascii_alphabetic) && i - from < 40 { i += 1; }
                let word = &b[from..i];
                let n_from = i;
                if b.get(i) == Some(&b'-') { i += 1; }
                while b.get(i).is_some_and(u8::is_ascii_digit) && i - n_from < 12 { i += 1; }
                let n: Option<i32> = std::str::from_utf8(&b[n_from..i]).ok().and_then(|n| n.parse().ok());
                if b.get(i) == Some(&b' ') { i += 1; }
                if word != b"u" { half = 0; }
                match word {
                    b"u" => {
                        let v = n.unwrap_or(63) as u16;
                        left_out = now.after;
                        if now.off() { continue; }
                        // Beyond the first 65 536 letters it takes two.
                        match v { 0xD800..=0xDBFF => half = v, 0xDC00..=0xDFFF => { out.add(&String::from_utf16_lossy(&[half, v])); half = 0; } v => plain(&String::from_utf16_lossy(&[v]), now, out) }
                        continue;
                    }
                    b"uc" => now.after = n.unwrap_or(1).clamp(0, 20) as u32,
                    b"ansicpg" => if let Some(n) = n.filter(|n| *n > 0) { own = n as u32; now.cp = own; },
                    b"fonttbl" => { in_fonts = up.len(); now.skip = true; }
                    b"f" => { font = n.unwrap_or(0); if in_fonts == 0 { now.cp = fonts.iter().find(|f| f.0 == font).map_or(own, |f| f.1); } }
                    b"fcharset" => if in_fonts > 0 && fonts.len() < 5000 { fonts.push((font, of_charset(n.unwrap_or(0), own))); },
                    b"bin" => i = i.saturating_add(n.unwrap_or(0).max(0) as usize),
                    b"colortbl" | b"stylesheet" | b"info" | b"pict" | b"object" | b"fldinst" | b"generator" | b"themedata" | b"colorschememapping" | b"datastore" | b"listtable" | b"listoverridetable" | b"rsidtbl" | b"xmlnstbl" | b"latentstyles" | b"filetbl" | b"revtbl" | b"bkmkstart" | b"bkmkend" | b"nonshppict" | b"header" | b"footer" | b"headerl" | b"headerr" | b"headerf" | b"footerl" | b"footerr" | b"footerf" | b"pntext" | b"listtext" => { if word.ends_with(b"text") && !now.off() { out.add("- "); } now.skip = true; }
                    // Hidden, or taken out while changes were followed.
                    b"v" | b"deleted" | b"htmlrtf" => now.hidden = n != Some(0),
                    b"plain" => now.hidden = false,
                    b"par" | b"line" | b"sect" | b"page" | b"row" | b"nestrow" => if !now.off() { out.line(); },
                    b"tab" => plain("\t", now, out),
                    b"cell" | b"nestcell" => if !now.off() { out.s.truncate(out.s.trim_end_matches('\n').len()); out.add("\t"); },
                    b"emdash" => plain("—", now, out), b"endash" => plain("–", now, out), b"bullet" => plain("•", now, out), b"lquote" => plain("‘", now, out), b"rquote" => plain("’", now, out), b"ldblquote" => plain("“", now, out), b"rdblquote" => plain("”", now, out), b"emspace" | b"enspace" => plain(" ", now, out),
                    _ => {}
                }
            }
            _ => {
                if left_out > 0 { left_out -= 1; i += 1; continue; }
                if c >= 0x80 || !bytes.is_empty() { if !now.off() { bytes.push(c); } i += 1; continue; }
                let from = i;
                while i < b.len() && b[i] < 0x80 && !matches!(b[i], b'\\' | b'{' | b'}' | b'\r' | b'\n') { i += 1; }
                if !now.off() { out.add(std::str::from_utf8(&b[from..i]).unwrap_or("")); }
            }
        }
    }
    if !bytes.is_empty() && !now.off() { out.add(&decode(now.cp, &bytes)); }
}
fn plain(t: &str, now: State, out: &mut Out) { if !now.off() { out.add(t); } }

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::stop::Stop;
    fn t(b: &[u8]) -> String { let s = Stop::new(); let mut o = Out::new(10_000, &s); text(b, &mut o); o.end() }
    #[test]
    fn words_between_orders() {
        let r = br"{\rtf1\ansi\ansicpg1252\uc1{\fonttbl{\f0\fnil\fcharset0 Calibri;}{\f1\fcharset204 Arial;}}{\colortbl;\red255;}{\*\generator Riched20;}{\info{\author Nobody}}\pard\f0 Hej p\'e5 \b dig\b0 !\par \u8364? 5\tab \{x\}{\v hidden}{\f1 \'cf\'f0}\par {\pict\wmetafile8 0102ff}A\cell B\cell\row \u-10179?\u-8704? end}";
        assert_eq!(t(r), "Hej på dig!\n€ 5\t{x}Пр\nA\tB\n😀 end");
        assert_eq!(t(br"{\rtf1\ansicpg932 \'93\'fa\'96{\b x}\'7b}"), "日\u{30fb}x{".replace('\u{30fb}', &decode(932, &[0x96])));
    }
    #[test]
    fn broken_ones_come_to_an_end() {
        let r = br"{\rtf1\ansi\uc2{\fonttbl{\f0\fcharset128 A;}}\f0 \'93\'fa\u1234\'3f\'3f \bin5 12345\par{\*\x}\u-10179 x}";
        for i in 0..r.len() { t(&r[..i]); t(&r[i..]); let mut b = r.to_vec(); b[i] = b'\\'; t(&b); b[i] = 0xFF; t(&b); }
        t(&b"{".repeat(100_000)); t(&b"}".repeat(1000)); t(br"\bin99999999999 x"); t(br"\bin-5 x"); t(br"\'"); t(br"\'z"); t(b"\\");
    }
}
