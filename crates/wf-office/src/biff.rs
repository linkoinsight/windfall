//! Workbooks that are not XML: the old .xls, which many systems still give out, and .xlsb, the quick one for large tables. Both are a row of
//! records, each with a number for what it is and a length.
use crate::docs::rels;
use crate::sheet::{Rows, Shown, date, number, put, shown_as};
use crate::text::{decode, utf16};
use crate::zip::{Zip, u16_at, u32_at, u64_at};
use wf_base::json::Json;
use std::rc::Rc;
use wf_base::stop::Stop;

/// The records of a sheet: in which bytes, and from where on.
type Cells = (Rc<Vec<u8>>, usize);
/// Each sheet with its name and whether it is hidden.
pub struct Book { pub sheets: Vec<(String, bool, Cells)>, words: Vec<String>, styles: Vec<Shown>, since_1904: bool, /** For the way letters were written before Unicode. */ page: Option<u32>, is_new: bool }

fn f64_at(b: &[u8], i: usize) -> Option<f64> { u64_at(b, i).map(f64::from_bits) }
/// A number packed into 30 bits, with two that say how.
fn small(v: u32) -> f64 { let n = if v & 2 != 0 { (v as i32 >> 2) as f64 } else { f64::from_bits(((v & !3) as u64) << 32) }; if v & 1 != 0 { n / 100.0 } else { n } }
fn wrong(c: u8) -> Json { Json::from(match c { 0 => "#NULL!", 7 => "#DIV/0!", 15 => "#VALUE!", 23 => "#REF!", 29 => "#NAME?", 36 => "#NUM!", _ => "#N/A" }) }

/// The records of the old kind: what it is, and its bytes.
fn old_records(b: &[u8], mut at: usize) -> impl Iterator<Item = (u16, &[u8])> { std::iter::from_fn(move || { let (id, n) = (u16_at(b, at)?, u16_at(b, at + 2)? as usize); let d = b.get(at + 4..(at + 4 + n).min(b.len()))?; at += 4 + n; Some((id, d)) }) }
/// The same of the new: both numbers are as long as they need to be.
fn new_records(b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0;
    let long = move |most: u32, at: &mut usize| -> Option<u32> { let mut v = 0u32; for i in 0..most { let c = *b.get(*at)?; *at += 1; v |= ((c & 127) as u32) << (7 * i); if c & 128 == 0 { break; } } Some(v) };
    std::iter::from_fn(move || { let (id, n) = (long(2, &mut at)?, long(4, &mut at)? as usize); let d = b.get(at..(at + n).min(b.len()))?; at += n; Some((id, d)) })
}
/// A text with its length in four bytes, and where it ends.
fn new_text(b: &[u8], at: usize) -> Option<(String, usize)> { let n = u32_at(b, at)? as usize; let end = at + 4 + n.checked_mul(2)?; Some((utf16(b.get(at + 4..end)?), end)) }

impl Book {
    pub fn old(b: &[u8]) -> Result<Book, String> {
        let is_new = u16_at(b, 4) == Some(0x600);
        let mut k = Book { sheets: Vec::new(), words: Vec::new(), styles: Vec::new(), since_1904: false, page: (!is_new).then_some(1252), is_new: false };
        let (mut formats, mut shared): (Vec<(u32, Shown)>, Vec<&[u8]>) = (Vec::new(), Vec::new());
        let (mut last, all) = (0, Rc::new(b.to_vec()));
        for (id, d) in old_records(b, 0) {
            match id {
                0x2F => return Err("password".into()),
                0x42 if !is_new => k.page = u16_at(d, 0).map(|p| if p == 0x8001 { 1252 } else if p == 0x8000 { 10_000 } else { p as u32 }),
                0x22 => k.since_1904 = u16_at(d, 0) == Some(1),
                0x85 if d.get(5) == Some(&0) => { let from = u32_at(d, 0).unwrap_or(0) as usize; k.sheets.push((k.text(d, 6, true), d.get(4).is_some_and(|s| s & 3 != 0), (all.clone(), from))); if k.sheets.len() > 1000 { break; } }
                0x41E => formats.push((u16_at(d, 0).unwrap_or(0) as u32, crate::sheet::shown(&k.text(d, 2, !is_new)))),
                0xE0 => { let f = u16_at(d, 2).unwrap_or(0) as u32; k.styles.push(shown_as(f, &formats)); }
                0xFC => shared.push(d), 0x3C if last == 0xFC => { shared.push(d); continue; }
                0x0A => break,
                _ => {}
            }
            last = id;
        }
        k.words = shared_words(&shared);
        Ok(k)
    }
    /// A short text as it stands in a record: how many letters, then (since 1997) how they are written, then they.
    fn text(&self, d: &[u8], at: usize, one: bool) -> String {
        let (n, at) = if one { (d.get(at).copied().unwrap_or(0) as usize, at + 1) } else { (u16_at(d, at).unwrap_or(0) as usize, at + 2) };
        let rest = |at: usize, n: usize| d.get(at.min(d.len())..(at + n).min(d.len())).unwrap_or_default();
        match self.page { Some(p) => decode(p, rest(at, n)), None => if d.get(at).is_some_and(|f| f & 1 != 0) { utf16(rest(at + 1, n * 2)) } else { rest(at + 1, n).iter().map(|c| *c as char).collect() } }
    }

    pub fn new(z: &Zip, main: &str, stop: &Stop) -> Option<Book> {
        let mut k = Book { sheets: Vec::new(), words: Vec::new(), styles: Vec::new(), since_1904: false, page: None, is_new: true };
        let rel = rels(z, main, stop);
        let of = |kind: &str| rel.iter().find(|r| r.kind == kind).and_then(|r| z.read(&r.to, stop)).unwrap_or_default();
        let (mut formats, mut in_cells) = (Vec::new(), false);
        for (id, d) in new_records(&of("styles")) { match id { 44 => if let (Some(i), Some((t, _))) = (u16_at(d, 0), new_text(d, 2)) { formats.push((i as u32, crate::sheet::shown(&t))); }, 617 => in_cells = true, 618 => break, 47 if in_cells => k.styles.push(shown_as(u16_at(d, 2).unwrap_or(0) as u32, &formats)), _ => {} } }
        for (id, d) in new_records(&of("sharedStrings")) { if id == 19 { k.words.push(new_text(d, 1).map(|t| t.0).unwrap_or_default()); } }
        let mut had: Vec<(&str, Rc<Vec<u8>>)> = Vec::new();
        for (id, d) in new_records(&z.read(main, stop)?) {
            match id {
                153 => k.since_1904 = d.first().is_some_and(|f| f & 1 != 0),
                156 => if let Some((way, at)) = new_text(d, 8) && let Some((name, _)) = new_text(d, at) && let Some(r) = rel.iter().find(|r| r.id == way && r.kind == "worksheet") {
                    let cells = match had.iter().find(|h| h.0 == r.to) { Some(h) => h.1.clone(), None => { let c = Rc::new(z.read(&r.to, stop)?); had.push((&r.to, c.clone())); c } };
                    if had.iter().map(|h| h.1.len()).sum::<usize>() > 4 * crate::zip::MOST { return None; }
                    k.sheets.push((name, u32_at(d, 0) != Some(0), (cells, 0)));
                },
                _ => {}
            }
        }
        Some(k)
    }

    fn value(&self, v: f64, style: usize) -> Json { if !v.is_finite() { return Json::Null; } self.styles.get(style).and_then(|s| date(v, *s, self.since_1904)).unwrap_or_else(|| number(v)) }
    pub fn table(&self, i: usize, stop: &Stop) -> Result<Rows, String> {
        let b = self.sheets.get(i).and_then(|s| s.2.0.get(s.2.1..)).unwrap_or_default();
        let (mut all, mut cells) = (Rows::new(), 0usize);
        let mut add = |row: usize, column: usize, v: Json| -> Result<(), String> {
            if v.is_null() || v.str() == Some("") || column >= 16_384 || row >= 1_048_576 { return Ok(()); }
            cells += 1;
            if cells % 4096 == 0 && stop.is_set() { return Err(crate::busy::STOPPED.into()); }
            if all.len() <= row { put(&mut all, row, Vec::new()); }
            let r = &mut all[row];
            if r.len() <= column { cells += column - r.len(); r.resize(column + 1, Json::Null); }
            if cells > crate::sheet::MOST_CELLS { return Err(crate::sheet::too_many()); }
            r[column] = v;
            Ok(())
        };
        if self.is_new {
            let mut row = 0;
            for (id, d) in new_records(b) {
                if id == 0 { row = u32_at(d, 0).unwrap_or(0) as usize; continue; }
                if id == 146 { break; }
                let (Some(c), Some(s)) = (u32_at(d, 0), u32_at(d, 4)) else { continue };
                let v = match id {
                    2 => u32_at(d, 8).map(|v| self.value(small(v), s as usize & 0xFF_FFFF)), 5 | 9 => f64_at(d, 8).map(|v| self.value(v, s as usize & 0xFF_FFFF)),
                    3 | 11 => d.get(8).map(|c| wrong(*c)), 4 | 10 => d.get(8).map(|v| Json::Bool(*v != 0)),
                    6 | 8 => new_text(d, 8).map(|t| Json::Str(t.0)), 62 => new_text(d, 9).map(|t| Json::Str(t.0)),
                    7 => u32_at(d, 8).and_then(|i| self.words.get(i as usize)).map(|w| Json::Str(w.clone())),
                    _ => None,
                };
                if let Some(v) = v { add(row, c as usize, v)?; }
            }
            return Ok(all);
        }
        // Charts and the like within a sheet begin and end like a sheet.
        let (mut deep, mut waits) = (0, None);
        for (id, d) in old_records(b, 0) {
            if id & 0xFF == 9 && id != 0x209 || id == 0x209 { deep += 1; continue; }
            if id == 0x0A { deep -= 1; if deep <= 0 { break; } continue; }
            if deep > 1 { continue; }
            // What a formula gave stands in the record after it, when it is a text.
            if id == 0x207 { if let Some((r, c)) = waits.take() { add(r, c, Json::Str(self.text(d, 0, false)))?; } continue; }
            let (Some(r), Some(c), Some(s)) = (u16_at(d, 0), u16_at(d, 2), u16_at(d, 4)) else { continue };
            let (r, c, s) = (r as usize, c as usize, s as usize);
            let v = match id {
                0xFD => u32_at(d, 6).and_then(|i| self.words.get(i as usize)).map(|w| Json::Str(w.clone())),
                0x203 => f64_at(d, 6).map(|v| self.value(v, s)), 0x27E => u32_at(d, 6).map(|v| self.value(small(v), s)),
                0xBD => { for (k, x) in d.get(4..).unwrap_or_default().as_chunks::<6>().0.iter().enumerate() { if let (Some(s), Some(v)) = (u16_at(x, 0), u32_at(x, 2)) { add(r, c + k, self.value(small(v), s as usize))?; } } None }
                0x204 | 0xD6 => Some(Json::Str(self.text(d, 6, false))),
                0x205 => match (d.get(6), d.get(7)) { (Some(v), Some(0)) => Some(Json::Bool(*v != 0)), (Some(v), Some(_)) => Some(wrong(*v)), _ => None },
                0x06 | 0x206 | 0x406 => match d.get(6..14) { Some([0, .., 255, 255]) => { waits = Some((r, c)); None } Some([1, _, v, .., 255, 255]) => Some(Json::Bool(*v != 0)), Some([2, _, v, .., 255, 255]) => Some(wrong(*v)), Some([_, .., 255, 255]) => None, _ => f64_at(d, 6).map(|v| self.value(v, s)) },
                _ => None,
            };
            if let Some(v) = v { add(r, c, v)?; }
        }
        Ok(all)
    }
}

/// All texts of an old workbook. The list is cut into records wherever one is full, also in the middle of a word, and then it says again how
/// the letters are written.
fn shared_words(parts: &[&[u8]]) -> Vec<String> {
    let mut out = Vec::new();
    let (mut p, mut at) = (0, 8);
    let total = parts.first().and_then(|d| u32_at(d, 4)).unwrap_or(0) as usize;
    // Past bytes that are no letters, over as many records as it takes.
    let skip = |p: &mut usize, at: &mut usize, mut n: usize| while n > 0 && *p < parts.len() { let here = parts[*p].len().saturating_sub(*at).min(n); *at += here; n -= here; if n > 0 { *p += 1; *at = 0; } };
    while out.len() < total && p < parts.len() {
        if at >= parts[p].len() { p += 1; at = 0; continue; }
        let d = parts[p];
        let (Some(n), Some(mut how)) = (u16_at(d, at), d.get(at + 2).copied()) else { break };
        at += 3;
        let mut runs = 0;
        if how & 8 != 0 { runs = u16_at(d, at).unwrap_or(0) as usize * 4; at += 2; }
        if how & 4 != 0 { runs = runs.saturating_add(u32_at(d, at).unwrap_or(0) as usize); at += 4; }
        let (mut left, mut units) = (n as usize, Vec::<u16>::with_capacity(n as usize));
        while left > 0 && p < parts.len() {
            let size = 1 + (how & 1) as usize;
            let here = parts[p].get(at..).unwrap_or_default();
            let k = (here.len() / size).min(left);
            if size == 2 { units.extend(here[..k * 2].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]]))); } else { units.extend(here[..k].iter().map(|c| *c as u16)); }
            at += k * size; left -= k;
            if left > 0 { p += 1; at = 1; how = parts.get(p).and_then(|d| d.first()).copied().unwrap_or(0); }
        }
        skip(&mut p, &mut at, runs);
        out.push(String::from_utf16_lossy(&units));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rec(id: u16, d: &[u8]) -> Vec<u8> { [&id.to_le_bytes()[..], &(d.len() as u16).to_le_bytes(), d].concat() }
    fn at(r: u16, c: u16, s: u16, rest: &[u8]) -> Vec<u8> { [&r.to_le_bytes()[..], &c.to_le_bytes(), &s.to_le_bytes(), rest].concat() }
    fn made() -> Vec<u8> {
        // "Åb" in one byte each, cut after its first letter and going on in two bytes each; and one with marks after it.
        let (one, two) = (rec(0xFC, &[&[2, 0, 0, 0, 2, 0, 0, 0][..], &[2, 0, 0, 0xC5]].concat()), rec(0x3C, &[1, b'b', 0, 3, 0, 8, 1, 0, b'x', b'y', b'z', 9, 9, 9, 9]));
        let head = |pos: u32| [rec(0x809, &[0, 6, 5, 0]), rec(0x22, &[0, 0]), rec(0x41E, &[&[164, 0, 10, 0, 0][..], b"yyyy-mm-dd"].concat()), rec(0xE0, &[0; 20]), rec(0xE0, &[&[0, 0, 164, 0][..], &[0; 16]].concat()), rec(0x85, &[&pos.to_le_bytes()[..], &[0, 0, 4, 0], b"Data"].concat()), one.clone(), two.clone(), rec(0x0A, &[])].concat();
        let n = head(0).len() as u32;
        [head(n), rec(0x809, &[0, 6, 16, 0]), rec(0xFD, &at(0, 0, 0, &0u32.to_le_bytes())), rec(0xFD, &at(0, 1, 0, &1u32.to_le_bytes())), rec(0x203, &at(1, 0, 0, &1.5f64.to_le_bytes())), rec(0x27E, &at(1, 1, 1, &((46_386u32 << 2) | 2).to_le_bytes())), rec(0xBD, &at(2, 1, 0, &[&(7u32 << 2 | 2).to_le_bytes()[..], &[0, 0], &((-250i32 as u32) << 2 | 3).to_le_bytes(), &[2, 0]].concat())), rec(0x06, &at(3, 0, 0, &[0, 0, 0, 0, 0, 0, 255, 255, 0, 0])), rec(0x207, &[2, 0, 0, b'o', b'k']), rec(0x205, &at(3, 1, 0, &[7, 1])), rec(0x0A, &[])].concat()
    }
    #[test]
    fn the_old_kind() {
        let b = made();
        let k = Book::old(&b).unwrap();
        assert_eq!((k.sheets.len(), k.sheets[0].0.as_str(), &k.words[..]), (1, "Data", &["Åb".to_string(), "xyz".to_string()][..]));
        assert_eq!(Json::List(k.table(0, &Stop::new()).unwrap().into_iter().map(Json::List).collect()).to_string(), r##"[["Åb","xyz"],[1.5,"2026-12-30"],[null,7,-2.5],["ok","#DIV/0!"]]"##);
        assert_eq!((small(0x3FF0_0000), small(5 << 2 | 3)), (1.0, 0.05));
    }
    #[test]
    fn broken_ones_come_to_an_end() {
        let (b, s) = (made(), Stop::new());
        for i in 0..b.len() { for v in [0, 1, 0x7F, 0xFF] { let mut c = b.clone(); c[i] = v; if let Ok(k) = Book::old(&c) { for j in 0..k.sheets.len() { let _ = k.table(j, &s); } } } let _ = Book::old(&b[..i]).map(|k| k.table(0, &s)); assert!(new_records(&b[i..]).count() < 1000); }
    }
}
