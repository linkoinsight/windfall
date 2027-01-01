//! Rows out of workbooks and tables: numbers as numbers, dates as `2026-12-30` or `2026-12-30T09:15:00`, everything else as text.
use crate::docs::{Rel, rels};
use crate::text::Out;
use crate::xml::{Piece, Xml, plain};
use crate::zip::Zip;
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::time::{DAY, utc};

/// More cells than this are not taken into memory.
pub const MOST_CELLS: usize = 5_000_000;
const LAST_ROW: usize = 1_048_576;
const LAST_COLUMN: usize = 16_384;
pub type Rows = Vec<Vec<Json>>;

/// What a number in a cell is shown as.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown { Number, Day, Time, Both, /** Hours that go on after 24. */ Span }

/// By the code of the format, as in `yyyy-mm-dd` and `[$-409]h:mm\ AM/PM;@`.
pub fn shown(code: &str) -> Shown {
    let (mut day, mut time, mut month, mut span) = (false, false, false, false);
    let mut c = code.chars();
    while let Some(x) = c.next() {
        match x.to_ascii_lowercase() {
            ';' => break,
            '"' => { c.by_ref().find(|x| *x == '"'); }
            '\\' | '_' | '*' => { c.next(); }
            '[' => { let inside: String = c.by_ref().take_while(|x| *x != ']').collect(); if !inside.is_empty() && inside.chars().all(|x| matches!(x.to_ascii_lowercase(), 'h' | 'm' | 's')) { span = true; } }
            'y' | 'd' => day = true, 'h' | 's' => time = true, 'm' => month = true,
            'g' if c.as_str().get(..6).is_some_and(|r| r.eq_ignore_ascii_case("eneral")) => c.by_ref().take(6).for_each(drop),
            // A number first: the E of 1.0E+00 and what else comes is no date.
            '0' | '#' | '?' if !(day || month || time || span) => return Shown::Number,
            _ => {}
        }
    }
    match (day || month && !time && !span, time) { _ if span => Shown::Span, (true, true) => Shown::Both, (true, false) => Shown::Day, (false, true) => Shown::Time, _ => Shown::Number }
}
/// By its number: one of this workbook's own, or one that every Excel has.
pub fn shown_as(id: u32, own: &[(u32, Shown)]) -> Shown { own.iter().find(|o| o.0 == id).map_or_else(|| built_in(id), |o| o.1) }
fn built_in(id: u32) -> Shown { match id { 14..=17 | 27..=31 | 34..=36 | 50..=54 | 57 | 58 => Shown::Day, 18..=21 | 32 | 33 | 45 | 47 | 55 | 56 => Shown::Time, 22 => Shown::Both, 46 => Shown::Span, _ => Shown::Number } }

pub fn number(v: f64) -> Json { if v.fract() == 0.0 && v.abs() < 9e15 { Json::Int(v as i64) } else { Json::Num(v) } }
/// Days since the last day of 1899, as Excel counts them, as people write them.
pub fn date(serial: f64, how: Shown, since_1904: bool) -> Option<Json> {
    if how == Shown::Number || !serial.is_finite() || !(0.0..2_958_466.0).contains(&serial) { return None; }
    let seconds = (serial * 86_400.0).round();
    let clock = |s: f64| { let s = s as i64; format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) };
    if how == Shown::Span || how == Shown::Time && serial < 1.0 { return Some(Json::Str(clock(seconds))); }
    // The 29th of February 1900 that never was: before it all days are one off.
    let days = if since_1904 { 1462.0 } else if serial < 60.0 { 1.0 } else { 0.0 };
    let c = utc((seconds / 86_400.0 + days - 25_569.0) * DAY)?;
    let day = format!("{:04}-{:02}-{:02}", c.year, c.month, c.day);
    let rest = seconds.rem_euclid(86_400.0);
    Some(Json::Str(if rest == 0.0 && how != Shown::Time { day } else { format!("{day}T{}", clock(rest)) }))
}

/// `AB12` is column 27 of row 11, counted from nought.
pub fn place(r: &str) -> Option<(usize, usize)> {
    let letters = r.bytes().take_while(u8::is_ascii_alphabetic).count();
    let column = r[..letters].bytes().try_fold(0usize, |n, c| Some(n.checked_mul(26)? + (c.to_ascii_uppercase() - b'A') as usize + 1).filter(|n| *n <= LAST_COLUMN))?;
    let row: usize = r[letters..].parse().ok().filter(|r| (1..=LAST_ROW).contains(r))?;
    Some((column.checked_sub(1)?, row - 1))
}

pub struct Sheet { pub name: String, pub part: String, pub is_hidden: bool }
pub struct Book<'z> { z: &'z Zip<'z>, stop: &'z Stop, pub sheets: Vec<Sheet>, words: String, ends: Vec<usize>, styles: Vec<Shown>, pub since_1904: bool }

/// What the styles of a workbook show, one for each number a cell may name.
pub fn styles(x: &str) -> Vec<Shown> {
    let (mut own, mut out, mut in_cells): (Vec<(u32, Shown)>, _, _) = (Vec::new(), Vec::new(), false);
    for p in Xml::new(x) {
        match p {
            Piece::Open(t) if t.name == "numFmt" => if let (Some(id), Some(code)) = (t.raw("numFmtId").and_then(|i| i.parse().ok()), t.get("formatCode")) { own.push((id, shown(&code))); },
            Piece::Open(t) if t.name == "cellXfs" => in_cells = true,
            Piece::Close("cellXfs") => break,
            Piece::Open(t) if in_cells && t.name == "xf" => { let id = t.raw("numFmtId").and_then(|i| i.parse().ok()).unwrap_or(0); out.push(shown_as(id, &own)); }
            _ => {}
        }
    }
    out
}
pub fn sheets(x: &str, rel: &[Rel]) -> Vec<Sheet> {
    Xml::new(x).filter_map(|p| match p {
        Piece::Open(t) if t.name == "sheet" => { let id = t.each().find(|(n, _)| n.ends_with(":id")).map(|(_, v)| v)?; let r = rel.iter().find(|r| r.id == id && r.kind == "worksheet")?; Some(Sheet { name: t.get("name")?.into(), part: r.to.clone(), is_hidden: t.raw("state").is_some_and(|s| s != "visible") }) }
        _ => None,
    }).collect()
}

impl<'z> Book<'z> {
    pub fn open(z: &'z Zip<'z>, main: &str, stop: &'z Stop) -> Option<Book<'z>> {
        let rel = rels(z, main, stop);
        let x = z.text(main, stop)?;
        let of = |kind: &str| rel.iter().find(|r| r.kind == kind).and_then(|r| z.text(&r.to, stop));
        let since_1904 = Xml::new(&x).any(|p| matches!(p, Piece::Open(t) if t.name == "workbookPr" && matches!(t.raw("date1904"), Some("1" | "true"))));
        let mut b = Book { sheets: sheets(&x, &rel), z, stop, words: String::new(), ends: Vec::new(), styles: of("styles").map(|s| styles(&s)).unwrap_or_default(), since_1904 };
        if let Some(x) = of("sharedStrings") {
            b.words.reserve(x.len() / 2);
            let (mut x, mut in_text) = (Xml::new(&x), false);
            while let Some(p) = x.next() {
                match p {
                    Piece::Open(t) if t.name == "t" => in_text = true,
                    // How it is spoken, beside how it is written.
                    Piece::Open(t) if t.name == "rPh" => x.past("rPh"),
                    Piece::Close("t") => in_text = false,
                    Piece::Close("si") => { let from = b.ends.last().copied().unwrap_or(0); if let Some(t) = b.words.get(from..).and_then(unescaped) { b.words.truncate(from); b.words += &t; } b.ends.push(b.words.len()); }
                    Piece::Text(t) if in_text => b.words += &plain(t),
                    Piece::Plain(t) if in_text => b.words += t,
                    _ => {}
                }
                if b.ends.len() % 4096 == 4095 && stop.is_set() { return None; }
            }
        }
        Some(b)
    }
    /// What a style shows, by its number.
    pub fn shown(&self, style: usize) -> Shown { self.styles.get(style).copied().unwrap_or(Shown::Number) }
    fn word(&self, i: usize) -> &str { let from = i.checked_sub(1).and_then(|i| self.ends.get(i)).copied().unwrap_or(0); self.ends.get(i).and_then(|end| self.words.get(from..*end)).unwrap_or("") }

    /// Every row that has something in it, with its number from nought, until one says it is enough.
    pub fn rows(&self, part: &str, f: &mut dyn FnMut(usize, Vec<Json>) -> bool) -> Option<()> {
        let x = self.z.text(part, self.stop)?;
        let mut x = Xml::new(&x);
        let (mut row, mut next, mut at, mut column) = (Vec::new(), 0, 0, 0);
        let (mut kind, mut how, mut value, mut formula, mut word) = ("", Shown::Number, "", "", String::new());
        let mut inside = "";
        while let Some(p) = x.next() {
            match p {
                Piece::Open(t) => match t.name {
                    "row" => { at = t.raw("r").and_then(|r| r.parse::<usize>().ok()).filter(|r| (1..=LAST_ROW).contains(r)).map_or(next, |r| r - 1); next = at + 1; column = 0; }
                    "c" => {
                        (kind, how, value, formula) = ("", Shown::Number, "", "");
                        word.clear();
                        for (n, v) in t.each() { match n { "r" => if let Some(p) = place(v) { column = p.0; }, "t" => kind = v, "s" => how = v.parse::<usize>().ok().and_then(|s| self.styles.get(s)).copied().unwrap_or(Shown::Number), _ => {} } }
                    }
                    "rPh" => x.past("rPh"),
                    n => inside = n,
                },
                Piece::Text(t) => match inside { "v" => value = t, "f" => formula = t, "t" => word += &plain(t), _ => {} },
                Piece::Plain(t) => match inside { "t" => word += t, "v" => value = t, _ => {} },
                Piece::Close(n) => {
                    inside = "";
                    match n {
                        "c" => {
                            let v = match kind {
                                "s" => value.trim().parse().map_or(Json::Null, |i| Json::from(self.word(i))),
                                "b" => Json::Bool(value.trim() == "1"),
                                "str" | "e" | "d" => Json::Str(plain(value).into()),
                                "inlineStr" => Json::Str(unescaped(&word).unwrap_or_else(|| std::mem::take(&mut word))),
                                _ => match value.trim().parse::<f64>() { Ok(v) if v.is_finite() => date(v, how, self.since_1904).unwrap_or_else(|| number(v)), _ => Json::Null },
                            };
                            // Nobody has worked it out yet: then what it says.
                            let v = if value.is_empty() && kind != "inlineStr" && !formula.is_empty() { Json::Str(format!("={}", plain(formula))) } else { v };
                            if !v.is_null() && column < LAST_COLUMN && v.str() != Some("") { if row.len() < column { row.resize(column, Json::Null); } if row.len() == column { row.push(v); } else { row[column] = v; } }
                            column += 1;
                        }
                        "row" => { if !row.is_empty() && !f(at, std::mem::take(&mut row)) { return Some(()); } if self.stop.is_set() { return None; } }
                        "sheetData" => break,
                        _ => {}
                    }
                }
            }
        }
        Some(())
    }
    pub fn table(&self, part: &str) -> Result<Rows, String> {
        let (mut all, mut cells) = (Rows::new(), 0);
        let whole = self.rows(part, &mut |at, row| { cells += row.len() + 1 + at.saturating_sub(all.len()) / 8; if cells > MOST_CELLS { return false; } put(&mut all, at, row); true });
        if self.stop.is_set() { return Err(crate::busy::STOPPED.into()); }
        if cells > MOST_CELLS { return Err(too_many()); }
        whole.map(|()| all).ok_or_else(|| "The sheet is broken and cannot be read.".into())
    }
    pub fn text(&self, out: &mut Out) {
        for s in &self.sheets {
            if out.is_full() { return; }
            out.fresh(); out.line();
            out.add(&format!("## {}{}\n", s.name, if s.is_hidden { " (hidden)" } else { "" }));
            self.rows(&s.part, &mut |_, row| { line(&row, out); !out.is_full() });
        }
    }
}
/// `_x000D_` is how Excel writes a letter that XML does not have.
fn unescaped(t: &str) -> Option<String> {
    let (mut out, mut rest) = (String::new(), t);
    while let Some(i) = rest.find("_x") {
        let code = rest.get(i + 2..i + 6).filter(|_| rest.as_bytes().get(i + 6) == Some(&b'_')).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u32::from_str_radix(h, 16).ok());
        out += &rest[..i];
        match code { Some(13) => rest = &rest[i + 7..], Some(c) => { out.extend(char::from_u32(c)); rest = &rest[i + 7..]; } None => { out += "_x"; rest = &rest[i + 2..]; } }
    }
    if rest.len() == t.len() { None } else { out += rest; Some(out) }
}
pub fn too_many() -> String { format!("There are more than {} million cells in it. Ask for them from the program itself, part by part.", MOST_CELLS / 1_000_000) }
pub fn put(all: &mut Rows, at: usize, row: Vec<Json>) { if all.len() < at { all.resize(at, Vec::new()); } if all.len() == at { all.push(row); } else { all[at] = row; } }
pub fn line(row: &[Json], out: &mut Out) {
    for (i, v) in row.iter().enumerate() {
        if i > 0 { out.add("\t"); }
        match v { Json::Null => {} Json::Str(s) if s.contains(['\n', '\t']) => out.add(&s.split_whitespace().collect::<Vec<_>>().join(" ")), Json::Str(s) => out.add(s), v => out.add(&v.to_string()) }
    }
    out.fresh();
}

/// The sheets of an OpenDocument one, all in one part. Empty rows at the end are written there as one that is repeated a million times.
pub fn open_document(x: &str, stop: &Stop, f: &mut dyn FnMut(&str, usize, &[Json]) -> bool) -> Vec<String> {
    let mut x = Xml::new(x);
    let mut names = Vec::new();
    let (mut name, mut at, mut row, mut again, mut column, mut times) = (String::new(), 0usize, Vec::<Json>::new(), 1usize, 0usize, 1usize);
    let (mut value, mut words, mut paragraphs, mut in_p) = (Json::Null, String::new(), 0, 0u32);
    let many = |t: Option<&str>, most: usize| t.and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, most);
    let mut wanted = true;
    while let Some(p) = x.next() {
        match p {
            Piece::Open(t) => match t.name {
                "table" => { name = t.get("name").unwrap_or_default().into(); at = 0; names.push(name.clone()); wanted = true; }
                "table-row" => { row.clear(); column = 0; again = many(t.raw("number-rows-repeated"), LAST_ROW); }
                "table-cell" | "covered-table-cell" => {
                    times = many(t.raw("number-columns-repeated"), LAST_COLUMN);
                    words.clear(); paragraphs = 0;
                    value = match t.raw("value-type") {
                        Some("float" | "percentage" | "currency") => t.raw("value").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(Json::Null, number),
                        Some("date") => t.raw("date-value").map_or(Json::Null, |d| Json::from(d.strip_suffix("T00:00:00").unwrap_or(d))),
                        Some("time") => t.raw("time-value").and_then(span).map_or(Json::Null, Json::Str),
                        Some("boolean") => Json::Bool(t.raw("boolean-value") == Some("true")),
                        _ => t.get("string-value").map_or(Json::Null, |s| Json::Str(s.into())),
                    };
                }
                "p" => { in_p += 1; paragraphs += 1; if paragraphs > 1 { words.push('\n'); } }
                "s" => words.push_str(&" ".repeat(many(t.raw("c"), 200))), "tab" => words.push('\t'), "line-break" => words.push('\n'),
                "annotation" | "shapes" | "tracked-changes" | "forms" | "frame" => x.past(t.name),
                _ => {}
            },
            Piece::Text(t) if in_p > 0 => words += &plain(t),
            Piece::Plain(t) if in_p > 0 => words += t,
            Piece::Close(n) => match n {
                "p" => in_p = in_p.saturating_sub(1),
                "table-cell" | "covered-table-cell" => {
                    let v = if value.is_null() && !words.is_empty() { Json::Str(std::mem::take(&mut words)) } else { std::mem::take(&mut value) };
                    if !v.is_null() { let end = (column + times).min(LAST_COLUMN); if row.len() < column { row.resize(column, Json::Null); } for _ in column..end { row.push(v.clone()); } }
                    column = (column + times).min(LAST_COLUMN);
                }
                "table-row" => {
                    if !row.is_empty() && wanted { for k in 0..again { if !f(&name, at + k, &row) { wanted = false; break; } } }
                    at = (at + again).min(LAST_ROW);
                    if stop.is_set() { return names; }
                }
                _ => {}
            },
            _ => {}
        }
    }
    names
}
/// `PT26H30M00S`
fn span(t: &str) -> Option<String> {
    let (mut n, mut all) = (String::new(), [0.0f64; 3]);
    for c in t.strip_prefix("PT")?.chars() { match c { 'H' | 'M' | 'S' => { all["HMS".find(c)?] = n.parse().ok()?; n.clear(); } c => n.push(if c == ',' { '.' } else { c }) } }
    Some(format!("{:02}:{:02}:{:02}", all[0] as i64, all[1] as i64, all[2] as i64))
}
pub fn of_open_document(x: &str, sheet: Option<&str>, stop: &Stop) -> Result<(Vec<String>, Rows), String> {
    let (mut all, mut cells, mut first) = (Rows::new(), 0, None::<String>);
    let names = open_document(x, stop, &mut |name, at, row| {
        if !sheet.map_or_else(|| first.get_or_insert_with(|| name.into()).as_str() == name, |s| s.eq_ignore_ascii_case(name) || s.to_lowercase() == name.to_lowercase()) { return false; }
        cells += row.len() + 1;
        if cells > MOST_CELLS { return false; }
        put(&mut all, at, row.to_vec());
        true
    });
    if stop.is_set() { return Err(crate::busy::STOPPED.into()); }
    if cells > MOST_CELLS { return Err(too_many()); }
    if let Some(s) = sheet && !names.iter().any(|n| n.to_lowercase() == s.to_lowercase()) { return Err(no_sheet(s, &names)); }
    // The first one that has rows is not the first one when that is empty.
    if sheet.is_none() && first.is_some() && first.as_ref() != names.first() { return Ok((names, Rows::new())); }
    Ok((names, all))
}
pub fn no_sheet(s: &str, names: &[String]) -> String { format!("There is no sheet \"{s}\" in it. It has: {}.", names.iter().take(60).map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")) }

// ---- values with something between them

/// What stands between the values: the sign that is there equally often in the first lines.
fn between(t: &str) -> char {
    let mut best = (0, ',');
    for d in [',', ';', '\t', '|'] {
        let (mut counts, mut n, mut quoted) = (Vec::new(), 0u32, false);
        for c in t.chars().take(40_000) { match c { '"' => quoted = !quoted, '\n' if !quoted => { counts.push(n); n = 0; if counts.len() == 25 { break; } } c if c == d && !quoted => n += 1, _ => {} } }
        if n > 0 || counts.is_empty() { counts.push(n); }
        let most = counts.iter().copied().max().unwrap_or(0);
        if most == 0 { continue; }
        let usual = counts.iter().copied().filter(|c| *c > 0).max_by_key(|c| counts.iter().filter(|x| *x == c).count()).unwrap_or(0);
        let same = counts.iter().filter(|c| **c == usual).count() * 100 / counts.len();
        // In a list with semicolons there are commas inside of the numbers, and in all of them there are commas inside of the texts.
        let score = same * 10 + (usual.min(20) as usize) * 4 + if d == ',' { 0 } else { 15 };
        if score > best.0 { best = (score, d); }
    }
    best.1
}
pub fn separated(t: &str, stop: &Stop) -> Result<Rows, String> {
    let t = t.trim_start_matches('\u{feff}');
    // Excel's own way of saying it.
    let (d, t) = match t.strip_prefix("sep=").or(t.strip_prefix("SEP=")).and_then(|r| Some((r.chars().next()?, r.split_once('\n')?.1))) { Some(x) => x, None => (between(t), t) };
    let (mut all, mut row, mut cells) = (Vec::<Vec<(String, bool)>>::new(), Vec::new(), 0usize);
    let (mut one, mut quoted, mut was) = (String::new(), false, false);
    let mut c = t.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '"' if quoted => if c.peek() == Some(&'"') { c.next(); one.push('"'); } else { quoted = false; },
            '"' if one.is_empty() && !was => { quoted = true; was = true; }
            '\r' if !quoted && c.peek() == Some(&'\n') => {}
            '\n' | '\r' if !quoted => {
                cells += row.len() + 1;
                if cells > MOST_CELLS { return Err(too_many()); }
                if all.len() % 1024 == 1023 && stop.is_set() { return Err(crate::busy::STOPPED.into()); }
                row.push((std::mem::take(&mut one), std::mem::take(&mut was)));
                all.push(std::mem::take(&mut row));
            }
            x if x == d && !quoted => row.push((std::mem::take(&mut one), std::mem::take(&mut was))),
            x => one.push(x),
        }
    }
    if !one.is_empty() || was || !row.is_empty() { row.push((one, was)); all.push(row); }
    // 1,5 is a number where commas do not stand between the values.
    let comma = d != ',' && all.iter().take(5000).flatten().any(|v| is_number(&v.0, ','));
    let point = if comma { ',' } else { '.' };
    let mut rows: Rows = all.into_iter().map(|r| { let mut r: Vec<Json> = r.into_iter().map(|(t, _)| value(t, point)).collect(); while r.last().is_some_and(Json::is_null) { r.pop(); } r }).collect();
    while rows.last().is_some_and(Vec::is_empty) { rows.pop(); }
    Ok(rows)
}
fn is_number(t: &str, point: char) -> bool {
    let t = t.trim();
    let (whole, part) = t.strip_prefix('-').unwrap_or(t).split_once(point).unwrap_or((t.strip_prefix('-').unwrap_or(t), "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    digits(whole) && digits(part) && t.contains(point)
}
/// A number when nothing is lost by it: not what begins with a nought, or is longer than a number can hold.
fn value(t: String, point: char) -> Json {
    let s = t.trim();
    if s.is_empty() { return Json::Null; }
    let bare = s.strip_prefix('-').unwrap_or(s);
    if bare.len() <= 16 && bare.bytes().next().is_some_and(|c| c.is_ascii_digit()) && !(bare.len() > 1 && bare.starts_with('0') && !bare[1..].starts_with(point)) && (bare.bytes().all(|c| c.is_ascii_digit()) || is_number(s, point)) && let Ok(v) = s.replacen(point, ".", 1).parse::<f64>() { return number(v); }
    Json::Str(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn j(t: &str) -> Json { Json::parse(t).unwrap() }
    fn all(t: &str) -> Json { Json::List(separated(t, &Stop::new()).unwrap().into_iter().map(Json::List).collect()) }
    #[test]
    fn formats() {
        for (c, s) in [("General", Shown::Number), ("0.00E+00", Shown::Number), ("#,##0.00\\ \"kr\";[Red]-#,##0.00\\ \"kr\"", Shown::Number), ("yyyy-mm-dd", Shown::Day), ("[$-41D]d mmmm yyyy;@", Shown::Day), ("mmm-yy", Shown::Day), ("h:mm:ss\\ AM/PM", Shown::Time), ("mm:ss.0", Shown::Time), ("[h]:mm:ss", Shown::Span), ("m/d/yy\\ h:mm", Shown::Both), ("0\" days\"", Shown::Number), ("@", Shown::Number), ("0%", Shown::Number), ("_-* #,##0\\ _k_r_-", Shown::Number), ("[Red]0", Shown::Number), ("", Shown::Number)] { assert_eq!(shown(c), s, "{c}"); }
        for (v, s, t) in [(46_386.0, Shown::Day, "2026-12-30"), (46_386.385_416_666_67, Shown::Both, "2026-12-30T09:15:00"), (0.5, Shown::Time, "12:00:00"), (1.104_166_666_666_67, Shown::Span, "26:30:00"), (1.0, Shown::Day, "1900-01-01"), (61.0, Shown::Day, "1900-03-01")] { assert_eq!(date(v, s, false).unwrap().text(), t); }
        assert_eq!((place("A1"), place("XFD1048576"), place("AB12"), place("XFE1"), place("A0"), place("1"), place("A"), place("å1")), (Some((0, 0)), Some((16_383, 1_048_575)), Some((27, 11)), None, None, None, None, None));
    }
    #[test]
    fn values_with_something_between() {
        assert_eq!(all("a,b\r\n1,\"x, \"\"y\"\"\nz\"\r\n007,2.5\n\n"), j(r#"[["a","b"],[1,"x, \"y\"\nz"],["007",2.5]]"#));
        assert_eq!(all("Namn;Pris;Dag\nÄpple;1,50;2026-12-30\nPäron;12,00;x, y\n"), j(r#"[["Namn","Pris","Dag"],["Äpple",1.5,"2026-12-30"],["Päron",12,"x, y"]]"#));
        assert_eq!(all("sep=|\na|b\n"), j(r#"[["a","b"]]"#));
        assert_eq!(all("a\tb\n-1\t\n1.234,5\t0\n"), j(r#"[["a","b"],[-1],["1.234,5",0]]"#));
        assert_eq!(all("12345678901234567890,1e5,+46"), j(r#"[["12345678901234567890","1e5","+46"]]"#));
        for t in ["", "\"", "\"\"", "\"a", ",,,", "\n\n", "\r", "a\"b,c", "sep=", "sep=å", "\"a\"b\"c"] { let _ = separated(t, &Stop::new()); }
        assert_eq!(all("one\ntwo\n"), j(r#"[["one"],["two"]]"#));
    }
}
