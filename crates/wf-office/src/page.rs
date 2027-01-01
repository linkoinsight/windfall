//! The words on the pages of a PDF. They are drawn there piece by piece in any order, so they are put together by where they stand:
//! lines from the top, columns of running text one after the other, cells of a table with a tab between them.
use crate::pdf::{Lex, Obj, Pdf, Token};
use crate::text::{Out, decode, decode_as};
use crate::zip::{u16_at, u32_at};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Globalization::{IsDBCSLeadByteEx, NormalizationC, NormalizeString};

// ---- letters

const NAMES: &str = "space  exclam ! quotedbl \" numbersign # dollar $ percent % ampersand & quotesingle ' parenleft ( parenright ) asterisk * plus + comma , hyphen - period . slash / zero 0 one 1 two 2 three 3 four 4 five 5 six 6 seven 7 eight 8 nine 9 colon : semicolon ; less < equal = greater > question ? at @ bracketleft [ backslash \\ bracketright ] asciicircum ^ underscore _ grave ` braceleft { bar | braceright } asciitilde ~ exclamdown ¡ cent ¢ sterling £ currency ¤ yen ¥ brokenbar ¦ section § dieresis ¨ copyright © ordfeminine ª guillemotleft « logicalnot ¬ registered ® macron ¯ degree ° plusminus ± twosuperior ² threesuperior ³ acute ´ mu µ paragraph ¶ periodcentered · middot · cedilla ¸ onesuperior ¹ ordmasculine º guillemotright » onequarter ¼ onehalf ½ threequarters ¾ questiondown ¿ multiply × divide ÷ AE Æ ae æ Oslash Ø oslash ø Eth Ð eth ð Thorn Þ thorn þ germandbls ß OE Œ oe œ Lslash Ł lslash ł Dcroat Đ dcroat đ dotlessi ı endash – emdash — quoteleft ‘ quoteright ’ quotesinglbase ‚ quotedblleft “ quotedblright ” quotedblbase „ bullet • ellipsis … guilsinglleft ‹ guilsinglright › dagger † daggerdbl ‡ perthousand ‰ fraction ⁄ Euro € trademark ™ minus − florin ƒ partialdiff ∂ summation ∑ product ∏ integral ∫ infinity ∞ radical √ approxequal ≈ notequal ≠ lessequal ≤ greaterequal ≥ lozenge ◊ Omega Ω Delta Δ pi π arrowright → arrowleft ← arrowup ↑ arrowdown ↓ circumflex ˆ tilde ˜ breve ˘ dotaccent ˙ ring ˚ caron ˇ ogonek ˛ hungarumlaut ˝ alpha α beta β gamma γ delta δ epsilon ε zeta ζ eta η theta θ iota ι kappa κ lambda λ nu ν xi ξ omicron ο rho ρ sigma σ tau τ upsilon υ phi φ chi χ psi ψ omega ω Gamma Γ Theta Θ Lambda Λ Xi Ξ Pi Π Sigma Σ Phi Φ Psi Ψ ff ff fi fi fl fl ffi ffi ffl ffl checkmark ✓ a19 ✓ a20 ✓ a71 ● a73 ■";
const ACCENTS: &[(&str, u16)] = &[("acute", 0x301), ("grave", 0x300), ("circumflex", 0x302), ("dieresis", 0x308), ("tilde", 0x303), ("ring", 0x30A), ("caron", 0x30C), ("cedilla", 0x327), ("ogonek", 0x328), ("macron", 0x304), ("breve", 0x306), ("dotaccent", 0x307), ("hungarumlaut", 0x30B), ("commaaccent", 0x326)];
/// From 0xA1 on; the others stand as in ASCII, but for the two quotes.
const STANDARD: &str = "¡¢£⁄¥ƒ§¤'“«‹›ﬁﬂ –†‡·\u{a0}¶•‚„”»…‰\u{a0}¿\u{a0}`´ˆ˜¯˘˙¨\u{a0}˚¸\u{a0}˝˛ˇ—\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}Æ\u{a0}ª\u{a0}\u{a0}\u{a0}\u{a0}ŁØŒº\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}æ\u{a0}\u{a0}\u{a0}ı\u{a0}\u{a0}łøœß";
const SYMBOLS: &str = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\u{203e}αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
/// How wide the letters from the blank to ~ are when nobody says: those of the plainest font every reader has.
const WIDTHS: [u16; 95] = [278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584];

/// The letter behind the name a font gives it: `aring`, `uni00E5`, `f_i`, `A.sc`.
fn letter(name: &str) -> Option<String> {
    let name = name.split('.').next().filter(|n| !n.is_empty())?;
    if name.contains('_') { return name.split('_').map(letter).collect(); }
    let mut c = name.chars();
    if let (Some(one), None) = (c.next(), c.next()) { return Some(one.into()); }
    let mut w = NAMES.split(' ');
    if name == "space" || name == "nbspace" || name == "nonbreakingspace" { return Some(" ".into()); }
    w.nth(1);
    while let (Some(n), Some(v)) = (w.next(), w.next()) { if n == name { return Some(v.into()); } }
    if let Some((base, accent)) = ACCENTS.iter().find_map(|(a, c)| Some((name.strip_suffix(a)?, *c))) && base.len() == 1 {
        let mut out = [0u16; 8];
        let n = unsafe { NormalizeString(NormalizationC, &[base.as_bytes()[0] as u16, accent], Some(&mut out)) };
        return Some(String::from_utf16_lossy(out.get(..n.max(0) as usize)?));
    }
    let hex = |h: &str| u32::from_str_radix(h, 16).ok();
    if let Some(h) = name.strip_prefix("uni").filter(|h| h.len() >= 4 && h.is_ascii()) { let w: Vec<u16> = h.as_bytes().as_chunks::<4>().0.iter().filter_map(|c| Some(hex(std::str::from_utf8(c).ok()?)? as u16)).collect(); return Some(String::from_utf16_lossy(&w)); }
    if let Some(v) = name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len())).and_then(hex).and_then(char::from_u32) { return Some(v.into()); }
    // Cyrillic, as it was numbered before it had names.
    let n: u32 = name.strip_prefix("afii")?.parse().ok()?;
    char::from_u32(match n { 10_017..=10_022 => n - 10_017 + 0x410, 10_023 => 0x401, 10_024..=10_049 => n - 10_024 + 0x416, 10_065..=10_070 => n - 10_065 + 0x430, 10_071 => 0x451, 10_072..=10_097 => n - 10_072 + 0x436, _ => return None }).map(String::from)
}

/// Numbers looked up a hundred thousand times: Rust's own way is made for keys that come from an enemy, and costs more than all the rest here.
/// The worst an enemy can do with this one is to be slow, and that has an end.
#[derive(Default)]
struct Quick(u64);
impl std::hash::Hasher for Quick { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for c in b { self.write_u32(*c as u32); } } fn write_u32(&mut self, n: u32) { self.0 = (self.0.rotate_left(5) ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); self.0 ^= self.0 >> 32; } }
type Fast<V> = HashMap<u32, V, std::hash::BuildHasherDefault<Quick>>;

#[derive(Default)]
struct Map { chars: Fast<String>, ranges: Vec<(u32, u32, Vec<u16>)>, /** How many bytes a letter has that begins so. */ lens: Vec<(usize, u32, u32)>, codes: Vec<(u32, u32, u32)> }
fn number(b: &[u8]) -> u32 { b.iter().fold(0, |n, c| n << 8 | *c as u32) }
fn units(b: &[u8]) -> Vec<u16> { if b.len() == 1 { vec![b[0] as u16] } else { b.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect() } }
impl Map {
    fn read(b: &[u8]) -> Map {
        let (mut m, mut l, mut held) = (Map::default(), Lex { b, i: 0 }, Vec::<Obj>::new());
        loop {
            match l.next() {
                Token::End => break,
                Token::Obj(o) => { if held.len() < 400_000 { held.push(o); } }
                Token::Word(w) => {
                    match w {
                        b"endbfchar" => for c in held.as_chunks::<2>().0 { m.chars.insert(number(c[0].bytes()), String::from_utf16_lossy(&units(c[1].bytes()))); },
                        b"endbfrange" => for c in held.as_chunks::<3>().0 {
                            let (from, to) = (number(c[0].bytes()), number(c[1].bytes()));
                            if let Obj::List(l) = &c[2] { for (i, o) in l.iter().enumerate().take(65_536) { m.chars.insert(from.wrapping_add(i as u32), String::from_utf16_lossy(&units(o.bytes()))); } } else { m.ranges.push((from, to, units(c[2].bytes()))); }
                        },
                        b"endcodespacerange" => m.lens.extend(held.as_chunks::<2>().0.iter().map(|c| (c[0].bytes().len(), number(c[0].bytes()), number(c[1].bytes())))),
                        b"endcidrange" => m.codes.extend(held.as_chunks::<3>().0.iter().map(|c| (number(c[0].bytes()), number(c[1].bytes()), c[2].int().unwrap_or(0) as u32))),
                        b"endcidchar" => m.codes.extend(held.as_chunks::<2>().0.iter().map(|c| (number(c[0].bytes()), number(c[0].bytes()), c[1].int().unwrap_or(0) as u32))),
                        _ => {}
                    }
                    held.clear();
                }
            }
        }
        m
    }
    fn get(&self, code: u32) -> Option<String> {
        if let Some(s) = self.chars.get(&code) { return Some(s.clone()); }
        let r = self.ranges.iter().find(|r| r.0 <= code && code <= r.1)?;
        let mut u = r.2.clone();
        *u.last_mut()? = u.last()?.wrapping_add((code - r.0) as u16);
        Some(String::from_utf16_lossy(&u))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Codes { /** One byte each. */ One, Two, Utf16, Page(u32), /** As the font itself says. */ Own }
struct Font { codes: Codes, to: Option<Map>, own: Map, simple: Vec<String>, glyphs: HashMap<u32, char>, widths: Fast<f64>, /** The same for the letters of one byte. */ wide: Vec<f64>, usual: f64, scale: f64 }
impl Font {
    fn read(p: &Pdf, f: &Obj) -> Font {
        let to = Some(p.of(f.raw("ToUnicode"))).filter(|t| matches!(t, Obj::Stream(..))).map(|_| Map::read(&stream(p, f.raw("ToUnicode"))));
        let way = p.key(f, "Encoding");
        let mut font = Font { codes: Codes::One, to, own: Map::default(), simple: Vec::new(), glyphs: HashMap::new(), widths: Fast::default(), wide: Vec::new(), usual: 0.5, scale: 0.001 };
        if p.key(f, "Subtype").name() == "Type0" {
            let inner = p.of(p.key(f, "DescendantFonts").list().first().unwrap_or(&Obj::Nil));
            let n = way.name();
            font.codes = if n.contains("UCS2") || n.contains("UTF16") { Codes::Utf16 } else if n.contains("RKSJ") { Codes::Page(932) } else if n.starts_with("GBK2K") { Codes::Page(54_936) } else if n.starts_with("GB") { Codes::Page(936) } else if n.contains("B5") { Codes::Page(950) } else if n.starts_with("KSC") { Codes::Page(949) } else if n.starts_with("EUC") { Codes::Page(20_932) } else { Codes::Two };
            if matches!(way, Obj::Stream(..)) { font.own = Map::read(&stream(p, f.raw("Encoding"))); if !font.own.lens.is_empty() { font.codes = Codes::Own; } }
            font.usual = p.key(&inner, "DW").num().unwrap_or(1000.0) / 1000.0;
            let w = p.key(&inner, "W");
            let (mut w, mut left) = (w.list().iter().map(|o| p.of(o)), 1_000_000i64);
            while let (Some(from), Some(next)) = (w.next().and_then(|n| n.int()), w.next()) {
                if let Obj::List(l) = &next { for (i, x) in l.iter().enumerate() { if let Some(x) = p.of(x).num() { font.widths.insert((from + i) as u32, x / 1000.0); } } }
                else if let (Some(to), Some(x)) = (next.int(), w.next().and_then(|x| x.num())) { for c in from..=to.min(from + 65_535) { font.widths.insert(c as u32, x / 1000.0); left -= 1; } }
                if left < 0 { break; }
            }
            // Nothing says which letters they are but the font that is in the file.
            if font.to.is_none() && matches!(font.codes, Codes::Two) { font.glyphs = glyphs(&stream(p, p.key(&inner, "FontDescriptor").raw("FontFile2"))).unwrap_or_default(); }
            return font;
        }
        let about = p.key(f, "FontDescriptor");
        let name = p.key(f, "BaseFont");
        let name = name.name().rsplit('+').next().unwrap_or("");
        let base = p.key(&way, "BaseEncoding");
        let base = if way.name().is_empty() { base.name() } else { way.name() };
        let is_symbol = name.starts_with("Symbol") && base.is_empty();
        let is_sign = name.starts_with("ZapfDingbats") || name.starts_with("Wingdings");
        let all: Vec<u8> = (0..=255).collect();
        font.simple = match base {
            "MacRomanEncoding" => each(10_000, &all), "WinAnsiEncoding" => each(1252, &all),
            _ if is_symbol => (0..256).map(|c| match c { 0x20..=0x40 => (c as u8 as char).to_string(), 0x41..=0x7E => SYMBOLS.chars().nth(c - 0x41).map(String::from).unwrap_or_default(), 0xB7 => "•".into(), 0xAE => "→".into(), 0xA3 => "≤".into(), 0xB3 => "≥".into(), 0xB1 => "±".into(), 0xB4 => "×".into(), 0xA5 => "∞".into(), 0xB0 => "°".into(), _ => String::new() }).collect(),
            _ if is_sign => (0..256).map(|c| match c as u8 { b'3' | b'4' | 0xFC => "✓", b'5'..=b'8' | 0xFB => "✗", 0x20 | 0 => " ", _ => "•" }.into()).collect(),
            // One made for Windows with no word about its letters has those of Windows.
            _ if p.key(f, "Subtype").name() == "TrueType" => each(1252, &all),
            _ => (0..256usize).map(|c| match c { 0x27 => "’".into(), 0x60 => "‘".into(), 0x20..=0x7E => (c as u8 as char).to_string(), 0xA1.. => STANDARD.chars().nth(c - 0xA1).map(String::from).unwrap_or_default(), _ => String::new() }).collect(),
        };
        if base.is_empty() && !matches!(way, Obj::Map(_)) { inner_names(&stream(p, about.raw("FontFile")), &mut font.simple); }
        let mut at = 0;
        for d in p.key(&way, "Differences").list() { match p.of(d) { Obj::Num(n) => at = n.max(0.0) as usize, Obj::Name(n) => { if let Some(s) = font.simple.get_mut(at) { *s = letter(&n).unwrap_or_default(); } at += 1; } _ => {} } }
        let from = p.key(f, "FirstChar").int().unwrap_or(0) as u32;
        if p.key(f, "Subtype").name() == "Type3" { font.scale = p.key(f, "FontMatrix").list().first().and_then(Obj::num).map_or(0.001, f64::abs); }
        for (i, w) in p.key(f, "Widths").list().iter().enumerate().take(256) { if let Some(w) = p.of(w).num() { font.widths.insert(from.wrapping_add(i as u32), w * font.scale); } }
        if font.widths.is_empty() { let wide = name.starts_with("Courier"); for (i, w) in WIDTHS.iter().enumerate() { font.widths.insert(32 + i as u32, if wide { 0.6 } else { *w as f64 / 1000.0 }); } font.usual = 0.556; } else { font.usual = p.key(&about, "MissingWidth").num().unwrap_or(0.0) / 1000.0; }
        if let Some(t) = &font.to { for (c, s) in font.simple.iter_mut().enumerate() { if let Some(t) = t.get(c as u32).filter(|t| t != "\0" && t != "\u{FFFD}") { *s = t; } } }
        font.wide = (0..256).map(|c| font.widths.get(&c).copied().unwrap_or(font.usual)).collect();
        font
    }
    /// Adds the next letter to `to`: how wide it is, how many bytes it took, and whether anybody knows it.
    fn next(&self, b: &[u8], to: &mut String) -> (f64, usize, bool) {
        if self.codes == Codes::One { let c = b[0] as usize; let t = self.simple.get(c).map_or("", |t| t); *to += t; return (self.wide.get(c).copied().unwrap_or(0.5), 1, !t.is_empty()); }
        let len = match self.codes {
            Codes::One => 1, Codes::Two => 2, Codes::Utf16 => if b.len() >= 4 && (0xD8..0xDC).contains(&b[0]) { 4 } else { 2 },
            Codes::Page(cp) => if unsafe { IsDBCSLeadByteEx(cp, b[0]) }.is_ok() { 2 } else { 1 },
            Codes::Own => (1..=4).find(|n| b.get(..*n).is_some_and(|x| { let v = number(x); self.own.lens.iter().any(|l| l.0 == *n && (0..*n).all(|k| { let s = k * 8; (l.1 >> s & 255..=l.2 >> s & 255).contains(&(v >> s & 255)) })) })).unwrap_or(self.own.lens.iter().map(|l| l.0).min().unwrap_or(1).max(1)),
        }.min(b.len());
        let code = number(&b[..len]);
        let id = if self.codes == Codes::Own { self.own.codes.iter().find(|c| c.0 <= code && code <= c.1).map_or(0, |c| c.2.wrapping_add(code - c.0)) } else { code };
        let width = self.widths.get(&id).copied().unwrap_or(self.usual);
        if let Some(t) = self.to.as_ref().and_then(|t| t.chars.get(&code)) && t != "\0" && t != "\u{FFFD}" { *to += t; return (width, len, true); }
        let text = self.to.as_ref().and_then(|t| t.get(code)).filter(|t| t != "\0" && t != "\u{FFFD}").or_else(|| match self.codes {
            Codes::Utf16 => Some(String::from_utf16_lossy(&units(&b[..len]))), Codes::Page(cp) => decode_as(cp, &b[..len], true), _ => self.glyphs.get(&id).map(|c| c.to_string()),
        });
        if let Some(t) = &text { *to += t; }
        (width, len, text.is_some())
    }
}
fn each(cp: u32, all: &[u8]) -> Vec<String> { all.iter().map(|c| decode(cp, &[*c])).collect() }
/// `dup 65 /A put`: what an old font says in its readable part.
fn inner_names(b: &[u8], simple: &mut [String]) {
    let end = b.windows(5).position(|w| w == b"eexec").unwrap_or(0);
    let mut l = Lex { b: &b[..end], i: 0 };
    let mut held: Vec<Obj> = Vec::new();
    loop { match l.next() { Token::End => break, Token::Word(b"dup") => held.clear(), Token::Word(b"put") => { if let [Obj::Num(n), Obj::Name(g)] = &held[..] && let Some(s) = simple.get_mut(*n as usize) && let Some(t) = letter(g) { *s = t; } held.clear(); } Token::Obj(o) => { if held.len() < 8 { held.push(o); } } _ => {} } }
}
/// Which letter each drawing in a TrueType font is for, the other way round from how the font says it.
fn glyphs(b: &[u8]) -> Option<HashMap<u32, char>> {
    let tables = u16_at(&b.get(4..6)?.iter().rev().copied().collect::<Vec<_>>(), 0)? as usize;
    let (two, four) = (|i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize), |i: usize| Some(u32_at(b, i)?.swap_bytes() as usize));
    let at = (0..tables).map(|i| 12 + i * 16).find(|i| b.get(*i..i + 4) == Some(b"cmap")).and_then(|i| four(i + 8))?;
    let mut out = HashMap::new();
    // More letters than there are nobody needs, whatever the font says it has.
    let mut left = 2_000_000i64;
    for i in 0..two(at + 2)?.min(50) {
        let t = at + four(at + 8 + i * 8)?;
        match two(t)? {
            4 => {
                let n = two(t + 6)? / 2;
                for s in 0..n {
                    let (end, from, delta, off) = (two(t + 14 + s * 2)?, two(t + 16 + (n + s) * 2)?, two(t + 16 + (2 * n + s) * 2)?, two(t + 16 + (3 * n + s) * 2)?);
                    if left < 0 { return Some(out); }
                    left -= end as i64 - from as i64;
                    for c in from..=end { let g = if off == 0 { (c + delta) & 0xFFFF } else { match two(t + 16 + (3 * n + s) * 2 + off + (c - from) * 2) { Some(0) | None => 0, Some(g) => (g + delta) & 0xFFFF } }; if g != 0 && let Some(c) = char::from_u32(c as u32) { out.entry(g as u32).or_insert(c); } }
                }
            }
            12 => for k in 0..four(t + 12)?.min(b.len() / 12) { let (from, to, g) = (four(t + 16 + k * 12)?, four(t + 20 + k * 12)?, four(t + 24 + k * 12)?); if left < 0 { return Some(out); } left -= (to as i64 - from as i64).clamp(1, 0xFFFF); for c in from..=to.min(from + 0xFFFF) { if let Some(x) = char::from_u32(c as u32) { out.entry((g + c - from) as u32).or_insert(x); } } },
            _ => {}
        }
    }
    Some(out)
}

fn stream(p: &Pdf, o: &Obj) -> Vec<u8> { let id = if let Obj::Ref(id) = o { Some(*id) } else { None }; p.data(&p.of(o), id) }

// ---- where they stand

type Matrix = [f64; 6];
/// First the one, then the other.
fn times(a: &Matrix, b: &Matrix) -> Matrix { [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]] }
fn matrix(o: &[Obj]) -> Option<Matrix> { let n: Vec<f64> = o.iter().filter_map(Obj::num).collect(); n.try_into().ok() }
const ONE: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// A piece of a line without a wide gap in it.
#[derive(Clone, Debug)]
struct Seg { x: f64, end: f64, y: f64, size: f64, text: String }
#[derive(Clone)]
struct State { m: Matrix, font: Option<Rc<Font>>, size: f64, between: f64, word: f64, wide: f64, lead: f64, rise: f64 }

/// What the document says stands there, where it begins and how wide it is.
type Said = (String, Option<(Matrix, f64)>);
struct Page<'a, 'b> { p: &'a Pdf<'b>, fonts: &'a mut HashMap<u32, Rc<Font>>, /** By the way the text runs: to the right, up, to the left, down. */ segs: [Vec<Seg>; 4], drawn: HashMap<String, Vec<(f64, f64)>>, bounds: [f64; 4], steps: usize, unknown: usize, letters: usize, pictures: usize }
impl Page<'_, '_> {
    fn draw(&mut self, b: &[u8], own: &Obj, m: Matrix, deep: u32) {
        let mut l = Lex { b, i: 0 };
        let mut s = State { m, font: None, size: 1.0, between: 0.0, word: 0.0, wide: 1.0, lead: 0.0, rise: 0.0 };
        let (mut saved, mut held, mut t, mut line) = (Vec::<State>::new(), Vec::<Obj>::new(), ONE, ONE);
        // What the document says stands there instead of what is drawn, and where that began.
        let mut instead: Vec<Option<Said>> = Vec::new();
        loop {
            let w = match l.next() { Token::End => break, Token::Obj(o) => { if held.len() < 1000 { held.push(o); } continue; } Token::Word(w) => w };
            self.steps += 1;
            if self.steps > 20_000_000 || self.steps.is_multiple_of(4096) && self.p.stop.is_set() { return; }
            let n = |i: usize| held.get(i).and_then(Obj::num).unwrap_or(0.0);
            let mut shown: Vec<Obj> = Vec::new();
            match w {
                b"q" => if saved.len() < 500 { saved.push(s.clone()); }, b"Q" => if let Some(x) = saved.pop() { s = x; },
                b"cm" => if let Some(c) = matrix(&held) { s.m = times(&c, &s.m); },
                b"BT" => { t = ONE; line = ONE; }
                b"Tf" => { s.size = n(1); s.font = self.font(own, held.first().map_or("", Obj::name)); }
                b"Td" => { line = times(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &line); t = line; }
                b"TD" => { s.lead = -n(1); line = times(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &line); t = line; }
                b"Tm" => if let Some(c) = matrix(&held) { line = c; t = c; },
                b"T*" | b"'" | b"\"" => { if w == b"\"" { s.word = n(0); s.between = n(1); } line = times(&[1.0, 0.0, 0.0, 1.0, 0.0, -s.lead], &line); t = line; if w != b"T*" { shown.extend(held.pop()); } }
                b"Tj" => shown.extend(held.pop()), b"TJ" => shown = held.pop().map(|l| l.list().to_vec()).unwrap_or_default(),
                b"Tc" => s.between = n(0), b"Tw" => s.word = n(0), b"Tz" => s.wide = n(0) / 100.0, b"TL" => s.lead = n(0), b"Ts" => s.rise = n(0),
                b"BMC" => instead.push(None),
                b"BDC" => { let rules = match held.get(1) { Some(Obj::Name(n)) => self.p.key(&self.p.key(own, "Properties"), n), Some(o) => o.clone(), None => Obj::Nil }; let a = self.p.key(&rules, "ActualText"); instead.push(if let Obj::Text(b) = &a { Some((said(b), None)) } else { None }); }
                b"EMC" => if let Some(Some((text, Some((at, end))))) = instead.pop() && !instead.iter().any(Option::is_some) { self.put(&text, &at, &s, end); },
                b"Do" => {
                    let forms = self.p.key(own, "XObject");
                    let r = forms.raw(held.first().map_or("", Obj::name)).clone();
                    let o = self.p.of(&r);
                    match self.p.key(&o, "Subtype").name() {
                        "Image" => self.pictures += 1,
                        "Form" if deep < 12 => { let c = matrix(self.p.key(&o, "Matrix").list()).unwrap_or(ONE); let has = self.p.key(&o, "Resources"); let data = stream(self.p, &r); self.draw(&data, if has.is_nil() { own } else { &has }, times(&c, &s.m), deep + 1); }
                        _ => {}
                    }
                }
                // A picture in the middle of the words: up to its end, which is a word on its own.
                b"ID" => { self.pictures += 1; let mut i = l.i; while i < b.len() && !(b[i..].starts_with(b"EI") && b.get(i.wrapping_sub(1)).is_some_and(u8::is_ascii_whitespace) && b.get(i + 2).is_none_or(u8::is_ascii_whitespace)) { i += 1; } l.i = (i + 2).min(b.len()); }
                _ => {}
            }
            held.clear();
            let Some(f) = s.font.clone().filter(|_| !shown.is_empty()) else { continue };
            // Everything one order draws, in as few pieces as there are wide gaps in it.
            let (mut at, mut text, mut right) = (t, String::new(), 0.0);
            for o in &shown {
                match o {
                    Obj::Num(n) => {
                        let gap = -n / 1000.0;
                        right += gap * s.size * s.wide;
                        if text.is_empty() || !(-0.3..WIDE).contains(&gap) { self.piece(&mut text, &mut at, &mut right, &s, &mut instead); } else if gap > NARROW && !text.ends_with(' ') { text.push(' '); }
                    }
                    Obj::Text(b) => {
                        let mut b = &b[..];
                        while !b.is_empty() {
                            let (width, len, known) = f.next(b, &mut text);
                            self.letters += 1;
                            self.unknown += !known as usize;
                            right += (width * s.size + s.between + if len == 1 && b[0] == 32 { s.word } else { 0.0 }) * s.wide;
                            b = &b[len..];
                        }
                    }
                    _ => {}
                }
            }
            self.piece(&mut text, &mut at, &mut right, &s, &mut instead);
            t = at;
        }
    }
    /// What has been gathered goes onto the page, and the next one begins behind it.
    fn piece(&mut self, text: &mut String, at: &mut Matrix, right: &mut f64, s: &State, instead: &mut [Option<Said>]) {
        if let Some((_, from)) = instead.iter_mut().flatten().next() { let (at, end) = from.unwrap_or((*at, 0.0)); *from = Some((at, end + *right)); } else if !text.is_empty() { self.put(text, at, s, *right); }
        *at = times(&[1.0, 0.0, 0.0, 1.0, *right, 0.0], at);
        text.clear();
        *right = 0.0;
    }
    fn font(&mut self, own: &Obj, name: &str) -> Option<Rc<Font>> {
        let fonts = self.p.key(own, "Font");
        let r = fonts.raw(name);
        if let Obj::Ref(id) = r && let Some(f) = self.fonts.get(id) { return Some(f.clone()); }
        let o = self.p.of(r);
        if o.is_nil() { return None; }
        let f = Rc::new(Font::read(self.p, &o));
        if let Obj::Ref(id) = r { self.fonts.insert(*id, f.clone()); }
        Some(f)
    }
    /// One piece of text, `right` wide in its own measure.
    fn put(&mut self, text: &str, t: &Matrix, s: &State, right: f64) {
        let m = times(&[1.0, 0.0, 0.0, 1.0, 0.0, s.rise], &times(t, &s.m));
        let size = (m[2].hypot(m[3]) * s.size).abs();
        if !size.is_finite() || !m[4].is_finite() || !m[5].is_finite() || size < 0.1 { return; }
        // Outside of the paper nobody sees it.
        let b = self.bounds;
        if m[4] < b[0] - 3.0 || m[4] > b[2] + 3.0 || m[5] < b[1] - 3.0 || m[5] > b[3] + 3.0 { return; }
        let way = if m[0].abs() >= m[1].abs() { if m[0] >= 0.0 { 0 } else { 2 } } else if m[1] > 0.0 { 1 } else { 3 };
        let (x, y) = match way { 0 => (m[4], m[5]), 1 => (m[5], -m[4]), 2 => (-m[4], -m[5]), _ => (-m[5], m[4]) };
        let end = x + right * m[0].hypot(m[1]);
        // Letters made of two (fi) are two here, and those that are no letters are none.
        let mut clean = String::with_capacity(text.len());
        for c in text.chars() { match c { 'ﬀ' => clean += "ff", 'ﬁ' => clean += "fi", 'ﬂ' => clean += "fl", 'ﬃ' => clean += "ffi", 'ﬄ' => clean += "ffl", '\u{F0B7}' | '\u{F0A7}' | '\u{F06C}' | '\u{F06E}' => clean.push('•'), '\u{E000}'..='\u{F8FF}' | '\u{AD}' => {} '\u{a0}' | '\t' | '\r' | '\n' => clean.push(' '), c if c.is_control() => {} c => clean.push(c) } }
        if clean.trim().is_empty() { if let Some(l) = self.segs[way].last_mut() && (l.y - y).abs() < size * 0.25 && x - l.end < size * 0.5 && x > l.end - size * 0.5 && !clean.is_empty() && !l.text.ends_with(' ') { l.text.push(' '); l.end = l.end.max(end); } return; }
        // Drawn twice, a hair apart, to look bold.
        let same = self.drawn.entry(clean.clone()).or_default();
        if same.iter().rev().take(1000).any(|(a, b)| (a - x).abs() < size * 0.12 && (b - y).abs() < size * 0.12) { return; }
        same.push((x, y));
        if let Some(l) = self.segs[way].last_mut() && (l.y - y).abs() < size * 0.25 && (l.size / size - 1.0).abs() < 0.6 {
            let gap = x - l.end;
            if gap > -size * 0.35 && gap < size * WIDE { if gap > size * NARROW && !l.text.ends_with(' ') && !clean.starts_with(' ') { l.text.push(' '); } l.text += &clean; l.end = l.end.max(end); return; }
        }
        self.segs[way].push(Seg { x, end, y, size, text: clean });
    }
}
/// A gap from here on is a blank, and from there on another cell or column.
const NARROW: f64 = 0.17;
const WIDE: f64 = 1.3;
fn said(b: &[u8]) -> String { if let Some(b) = b.strip_prefix(&[0xFE, 0xFF]) { String::from_utf16_lossy(&units(b)) } else if let Some(b) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) { String::from_utf8_lossy(b).into_owned() } else { decode(1252, b) } }

// ---- in the order it is read

struct Line<'a> { y: f64, size: f64, segs: Vec<&'a Seg> }
fn lines(segs: &[Seg]) -> Vec<Line<'_>> {
    let mut all: Vec<&Seg> = segs.iter().collect();
    all.sort_by(|a, b| b.y.total_cmp(&a.y));
    let mut out: Vec<Line> = Vec::new();
    for s in all {
        // What is a little higher or lower, such as the 2 of m², is on the same line.
        if let Some(l) = out.last_mut() && ((l.y - s.y).abs() < l.size.min(s.size) * 0.5 || (l.y - s.y).abs() < l.size.max(s.size) * 0.45 && (s.text.chars().count() < 4 || l.segs.iter().all(|x| x.text.chars().count() < 4))) { if s.size > l.size { l.size = s.size; l.y = s.y; } l.segs.push(s); }
        else { out.push(Line { y: s.y, size: s.size, segs: vec![s] }); }
    }
    for l in &mut out { l.segs.sort_by(|a, b| a.x.total_cmp(&b.x)); }
    out
}
fn row(l: &Line) -> String {
    let (mut t, mut end) = (String::new(), None::<f64>);
    for s in &l.segs {
        if let Some(e) = end { let gap = s.x - e; if gap >= l.size.min(s.size * 2.0) * WIDE { t.truncate(t.trim_end().len()); t.push('\t'); } else if gap > s.size * NARROW && !t.ends_with(' ') && !s.text.starts_with(' ') { t.push(' '); } }
        t += if t.ends_with('\t') { s.text.trim_start() } else { &s.text };
        end = Some(end.map_or(s.end, |e| e.max(s.end)));
    }
    t.trim().into()
}
/// Whether it is running text: most lines go nearly all the way across.
fn is_running(lines: &[Line], keep: impl Fn(&Seg) -> bool) -> Option<(f64, f64)> {
    let (mut from, mut to, mut all) = (f64::MAX, f64::MIN, Vec::new());
    for l in lines {
        let (mut wide, mut letters) = (0.0, 0);
        for s in l.segs.iter().filter(|s| keep(s)) { from = from.min(s.x); to = to.max(s.end); wide += s.end - s.x; letters += s.text.chars().count(); }
        if letters > 0 { all.push((wide, letters)); }
    }
    if all.len() < 4 { return None; }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (wide, letters) = all[all.len() / 2];
    (wide > (to - from) * 0.6 && letters >= 18).then_some((from, to))
}
/// Two columns side by side: from which line to which, and where the space between them is.
fn columns(lines: &[Line]) -> Option<(usize, usize, f64)> {
    if lines.len() < 4 { return None; }
    let mut starts: HashMap<i64, usize> = HashMap::new();
    for s in lines.iter().flat_map(|l| &l.segs) { *starts.entry((s.x / 2.0).round() as i64).or_default() += 1; }
    let mut starts: Vec<(i64, usize)> = starts.into_iter().filter(|s| s.1 >= 4).collect();
    starts.sort_by_key(|s| (std::cmp::Reverse(s.1), s.0));
    let mut best: Option<(usize, usize, f64)> = None;
    for (x, _) in starts.into_iter().take(16) {
        let x = x as f64 * 2.0 - 1.5;
        let mut from = 0;
        for i in 0..=lines.len() {
            if i < lines.len() && !lines[i].segs.iter().any(|s| s.x < x && s.end > x + 0.5) { continue; }
            let band = &lines[from..i];
            if band.len() >= 4 && best.is_none_or(|b| b.1 - b.0 < band.len()) && let (Some(a), Some(b)) = (is_running(band, |s| s.x < x), is_running(band, |s| s.x >= x)) && b.0 - a.1 > band[0].size * 0.5 { best = Some((from, i, x)); }
            from = i + 1;
        }
    }
    best
}
fn read(lines: Vec<Line>, deep: u32, out: &mut Out) {
    if deep < 6 && let Some((from, to, x)) = columns(&lines) {
        let (mut before, mut left, mut right, mut after) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, l) in lines.into_iter().enumerate() {
            if i < from { before.push(l); } else if i >= to { after.push(l); } else {
                let (a, b): (Vec<&Seg>, Vec<&Seg>) = l.segs.iter().partition(|s| s.x < x);
                for (side, segs) in [(&mut left, a), (&mut right, b)] { if !segs.is_empty() { side.push(Line { y: l.y, size: l.size, segs }); } }
            }
        }
        for part in [before, left, right, after] { if !part.is_empty() { read(part, deep + 1, out); out.fresh(); } }
        return;
    }
    let mut above: Option<(f64, f64)> = None;
    for l in &lines {
        if let Some((y, size)) = above && y - l.y > size.max(l.size) * 1.9 { out.line(); }
        out.add(&row(l)); out.line();
        above = Some((l.y, l.size));
        if out.is_full() { return; }
    }
}

/// How it went: when hardly anything could be read, somebody else should try.
pub struct Seen { pub pages: usize, /** Of a hundred letters so many that nobody can tell. */ pub unknown: usize }
pub fn text(p: &Pdf, out: &mut Out) -> Seen {
    let pages = p.pages();
    let mut fonts = HashMap::new();
    let (mut unknown, mut letters) = (0, 0);
    for (i, page) in pages.iter().enumerate() {
        if out.is_full() { break; }
        let bounds = [p.key(page, "CropBox"), p.key(page, "MediaBox")].iter().find_map(|b| { let n: Vec<f64> = b.list().iter().filter_map(|n| p.of(n).num()).collect(); <[f64; 4]>::try_from(n).ok() }).map(|b| [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])]).filter(|b| b[2] - b[0] > 1.0 && b[3] - b[1] > 1.0).unwrap_or([f64::MIN, f64::MIN, f64::MAX, f64::MAX]);
        let mut d = Page { p, fonts: &mut fonts, segs: Default::default(), drawn: HashMap::new(), bounds, steps: 0, unknown: 0, letters: 0, pictures: 0 };
        // Its parts are one text: a word may go from one into the next.
        let what = page.raw("Contents");
        let mut data = Vec::new();
        if let Obj::List(l) = p.of(what) { for c in l.iter().take(10_000) { data.extend(stream(p, c)); data.push(b'\n'); if data.len() > 256 << 20 { break; } } } else { data = stream(p, what); }
        d.draw(&data, &p.key(page, "Resources"), ONE, 0);
        // What has been filled in is not on the page but laid on it.
        for a in p.key(page, "Annots").list().iter().take(10_000) {
            let a = p.of(a);
            if !matches!(p.key(&a, "Subtype").name(), "Widget" | "FreeText") || p.key(&a, "F").int().unwrap_or(0) & 2 != 0 { continue; }
            let looks = p.key(&a, "AP");
            let mut r = looks.raw("N").clone();
            if let Obj::Map(_) = p.of(&r) { r = p.of(&r).raw(p.key(&a, "AS").name()).clone(); }
            let o = p.of(&r);
            let corner = |o: Obj| o.list().iter().filter_map(|n| p.of(n).num()).collect::<Vec<f64>>();
            let (rect, own) = (corner(p.key(&a, "Rect")), corner(p.key(&o, "BBox")));
            let (&[x, y, x2, y2], &[a, b, _, _]) = (&rect[..], &own[..]) else { continue };
            let has = p.key(&o, "Resources");
            let data = stream(p, &r);
            d.draw(&data, &has, times(&matrix(p.key(&o, "Matrix").list()).unwrap_or(ONE), &[1.0, 0.0, 0.0, 1.0, x.min(x2) - a, y.min(y2) - b]), 1);
        }
        unknown += d.unknown; letters += d.letters;
        let mut o = Out::new(out.left(), out.stop);
        let mut ways: Vec<&Vec<Seg>> = d.segs.iter().filter(|s| !s.is_empty()).collect();
        ways.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for s in ways { read(lines(s), 0, &mut o); o.fresh(); }
        let t = o.end();
        if t.is_empty() { continue; }
        out.fresh();
        if pages.len() > 1 { out.line(); out.add(&format!("[Page {}]\n", i + 1)); }
        out.add(&t);
    }
    Seen { pages: pages.len(), unknown: unknown * 100 / letters.max(1) }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use wf_base::stop::Stop;
    /// A PDF from its objects, numbered from one; the first is the catalogue. What is after a bar is a stream.
    pub fn made(objects: &[&str]) -> Vec<u8> {
        let (mut b, mut at) = (b"%PDF-1.7\n%\xE2\xE3\n".to_vec(), Vec::new());
        for (i, o) in objects.iter().enumerate() {
            at.push(b.len());
            let (o, s) = o.split_once('|').map_or((*o, None), |(o, s)| (o, Some(s)));
            b.extend(format!("{} 0 obj\n", i + 1).bytes());
            match s { Some(s) => b.extend(format!("<</Length {}{}\nstream\n{s}\nendstream", s.len(), o.trim_start().trim_start_matches("<<")).bytes()), None => b.extend(o.bytes()) }
            b.extend(b"\nendobj\n");
        }
        let list = b.len();
        b.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).bytes());
        for a in &at { b.extend(format!("{a:010} 00000 n \n").bytes()); }
        b.extend(format!("trailer\n<</Root 1 0 R/Size {}>>\nstartxref\n{list}\n%%EOF", at.len() + 1).bytes());
        b
    }
    const FRONT: [&str; 4] = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>", "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Resources<</Font<</F 4 0 R>>>>>>", "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>"];
    fn told(b: &[u8]) -> String { let s = Stop::new(); let mut o = Out::new(100_000, &s); match Pdf::open(b, &s) { Ok(p) => { text(&p, &mut o); o.end() } Err(e) => e } }
    fn page(c: &str) -> Vec<u8> { let c = format!("<<>>|{c}"); made(&[FRONT[0], FRONT[1], FRONT[2], FRONT[3], &c]) }
    #[test]
    fn names_of_letters() { for (n, l) in [("aring", "å"), ("Zcaron", "Ž"), ("uni00E5", "å"), ("f_i", "fi"), ("A.sc", "A"), ("quotedblright", "”"), ("space", " "), ("exclam", "!"), ("u1F600", "😀"), ("afii10023", "Ё"), ("omega", "ω"), ("zero", "0")] { assert_eq!(letter(n).as_deref(), Some(l), "{n}"); } assert_eq!(letter("g123"), None); assert_eq!(STANDARD.chars().count(), 0xFB - 0xA1 + 1); }
    #[test]
    fn put_together_by_where_they_stand() {
        // Out of order, kerned, with a table, and one word drawn twice.
        let c = "BT /F 12 Tf 50 700 Td [(W)80(ord)-300(two)] TJ 0 -14 Td (r\\344kning) Tj ET BT /F 20 Tf 50 750 Td (Title) Tj 0.3 0 Td (Title) Tj ET BT /F 10 Tf 50 600 Td (Item) Tj 200 0 Td (Price) Tj -200 -12 Td (Apple) Tj 200 0 Td (1,50) Tj ET";
        assert_eq!(told(&page(c)), "Title\n\nWord two\nräkning\n\nItem\tPrice\nApple\t1,50");
        let mut c = String::from("BT /F 10 Tf 11 TL ");
        for (x, w) in [(50, "left"), (300, "right")] { c += &format!("1 0 0 1 {x} 700 Tm "); for i in 0..8 { c += &format!("(This is the {w} column with line {i} of it) Tj T* "); } }
        c += "1 0 0 1 50 730 Tm (A heading that goes all the way across the page above both of the columns that are below it here) Tj ET";
        let t = told(&page(&c));
        assert!(t.starts_with("A heading") && t.find("left column with line 7").unwrap() < t.find("right column with line 0").unwrap(), "{t}");
    }
    #[test]
    fn letters_told_by_the_document() {
        let map = "<<>>|begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <00660069> endbfchar 1 beginbfrange <0002> <0003> <00E5> endbfrange endcmap";
        let b = made(&[FRONT[0], FRONT[1], FRONT[2], "<</Type/Font/Subtype/Type0/BaseFont/X/Encoding/Identity-H/ToUnicode 6 0 R/DescendantFonts[<</DW 500/W[1[600]2 3 400]>>]>>", "<<>>|BT /F 12 Tf 50 700 Td <000100020003> Tj /Span<</ActualText<FEFF0041>>>BDC <0001> Tj EMC ET", map]);
        assert_eq!(told(&b), "fiåæA");
        // Without the list at the end, and without that end.
        let cut = b.windows(5).position(|w| w == b"xref\n").unwrap();
        assert_eq!(told(&b[..cut]), "fiåæA");
    }
    #[test]
    fn those_that_mean_harm_come_to_an_end() {
        // Everything leads back to itself.
        let all = made(&["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[2 0 R 3 0 R 3 0 R]/Parent 2 0 R>>", "<</Type/Page/Contents[3 0 R 5 0 R 5 0 R]/Resources 3 0 R/Font 4 0 R/XObject<</X 5 0 R>>/F 4 0 R>>", "4 0 R", "<</Length 5 0 R/Subtype/Form/Filter[/Crypt/Crypt]>>|/X Do BT /F 1 Tf (a) Tj ET /X Do"]);
        told(&all);
        let good = page("q 1 0 0 1 5 5 cm BT /F 12 Tf 50 700 Td [(W)80(ord)] TJ T* (x) ' ET Q BI /W 1 ID abc EI /X Do");
        let mut seed = 77u32;
        for i in 0..good.len() { told(&good[..i]); let mut b = good.clone(); for _ in 0..3 { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); let at = (seed >> 8) as usize % b.len(); b[at] = (seed >> 24) as u8; } told(&b); }
    }
}
