//! Workbooks made from rows, and rows put into workbooks that are there. A formula is only one when it can be nothing else: texts from
//! outside must neither break the file nor reach out of it.
use crate::docs::{main_part, rels};
use crate::sheet::{Book, Shown, place};
use crate::xml::{Piece, Xml, safe};
use crate::zip::{Making, Source, Zip};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::time::{self, DAY};

const LAST_ROW: usize = 1_048_576;
const LAST_COLUMN: usize = 16_384;
/// So many letters fit into a cell.
const LONGEST: usize = 32_767;
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const TYPES: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

pub fn letters(mut column: usize) -> String { let mut s = Vec::new(); loop { s.push(b'A' + (column % 26) as u8); if column < 26 { break; } column = column / 26 - 1; } s.reverse(); String::from_utf8(s).unwrap_or_default() }

// ---- what a value is in a cell

enum Cell { Nothing, Yes(bool), Num(f64), When(f64, Shown), Words(String), Formula(String) }

/// `2026-12-30`, `2026-12-30T09:15:00` with or without a zone, `09:15:00`: as days since the end of 1899, and how that is shown.
fn when(t: &str) -> Option<(f64, Shown)> {
    let b = t.as_bytes();
    let two = |i: usize| b.get(i..i + 2).filter(|d| d.iter().all(u8::is_ascii_digit)).map(|d| ((d[0] - b'0') * 10 + d[1] - b'0') as f64);
    let clock = |i: usize| -> Option<(f64, usize)> {
        let (h, m) = (two(i)?, two(i + 3)?);
        if b.get(i + 2) != Some(&b':') || m > 59.0 { return None; }
        if b.get(i + 5) != Some(&b':') { return Some((h * 3600.0 + m * 60.0, i + 5)); }
        let s = two(i + 6).filter(|s| *s < 60.0)?;
        let mut end = i + 8;
        if b.get(end) == Some(&b'.') { end += 1; while b.get(end).is_some_and(u8::is_ascii_digit) { end += 1; } }
        Some((h * 3600.0 + m * 60.0 + s, end))
    };
    if b.len() == 8 && b[2] == b':' { let (s, end) = clock(0)?; return (end == 8).then_some((s / 86_400.0, if s < 86_400.0 { Shown::Time } else { Shown::Span })); }
    if b.len() < 10 || !b[..4].iter().all(u8::is_ascii_digit) || b[4] != b'-' || b[7] != b'-' { return None; }
    let (y, m, d) = (two(0)? * 100.0 + two(2)?, two(5)?, two(8)?);
    let day = time::from_utc(y, m, d, 0.0, 0.0, 0.0, 0.0);
    // The 31st of a month that has 30 is no date.
    if y < 1900.0 || time::utc(day).is_none_or(|c| c.month as f64 != m || c.day as f64 != d) { return None; }
    let days = day / DAY + 25_569.0;
    let days = if days < 61.0 { days - 1.0 } else { days };
    if b.len() == 10 { return Some((days, Shown::Day)); }
    if !matches!(b[10], b'T' | b' ') { return None; }
    let (s, end) = clock(11).filter(|c| c.0 < 86_400.0)?;
    if end == b.len() { return Some((days + s / 86_400.0, Shown::Both)); }
    // With a zone it is a moment, and what the clock on the wall shows then goes into the cell.
    let zone = &t.get(end..)?;
    if *zone != "Z" && !(zone.len() == 6 && zone.starts_with(['+', '-'])) { return None; }
    let c = time::local(time::parse(t)?)?;
    let (s, day) = ((c.hour * 3600 + c.minute * 60 + c.second) as f64, time::from_utc(c.year as f64, c.month as f64, c.day as f64, 0.0, 0.0, 0.0, 0.0) / DAY + 25_569.0);
    Some((day + s / 86_400.0, Shown::Both))
}
fn cell(v: &Json, known: &Known) -> Cell {
    match v {
        Json::Null => Cell::Nothing,
        Json::Bool(b) => Cell::Yes(*b),
        // More than fifteen digits Excel does not keep: such as the numbers of accounts and cards.
        Json::Int(i) if i.unsigned_abs() > 999_999_999_999_999 => Cell::Words(i.to_string()),
        Json::Int(i) => Cell::Num(*i as f64),
        Json::Num(n) if n.is_finite() => Cell::Num(*n),
        Json::Num(_) => Cell::Nothing,
        Json::Str(s) if s.is_empty() => Cell::Nothing,
        Json::Str(s) => if let Some((v, how)) = when(s) { Cell::When(v, how) } else if let Some(f) = s.strip_prefix('=').and_then(|f| formula(f, known)) { Cell::Formula(f) } else { Cell::Words(s.clone()) },
        v => Cell::Words(v.to_string()),
    }
}

// ---- formulas

#[derive(Default)]
struct Known { sheets: Vec<String>, names: Vec<String> }
/// How many arguments the common ones take. With too few Excel calls the whole file broken.
const TAKES: &str = " SUM 1- AVERAGE 1- MIN 1- MAX 1- COUNT 1- COUNTA 1- COUNTBLANK 1-1 IF 2-3 IFS 2- IFERROR 2-2 IFNA 2-2 ROUND 2-2 ROUNDUP 2-2 ROUNDDOWN 2-2 INT 1-1 ABS 1-1 MOD 2-2 SQRT 1-1 POWER 2-2 VLOOKUP 3-4 HLOOKUP 3-4 XLOOKUP 3-6 LOOKUP 2-3 INDEX 2-4 MATCH 2-3 XMATCH 2-4 SUMIF 2-3 SUMIFS 3- COUNTIF 2-2 COUNTIFS 2- AVERAGEIF 2-3 AVERAGEIFS 3- MAXIFS 3- MINIFS 3- SUMPRODUCT 1- SUBTOTAL 2- TODAY 0-0 NOW 0-0 PI 0-0 RAND 0-0 RANDBETWEEN 2-2 DATE 3-3 TIME 3-3 YEAR 1-1 MONTH 1-1 DAY 1-1 HOUR 1-1 MINUTE 1-1 SECOND 1-1 DATEDIF 3-3 DAYS 2-2 EDATE 2-2 EOMONTH 2-2 WEEKDAY 1-2 WEEKNUM 1-2 ISOWEEKNUM 1-1 NETWORKDAYS 2-3 WORKDAY 2-3 DATEVALUE 1-1 LEFT 1-2 RIGHT 1-2 MID 3-3 LEN 1-1 TRIM 1-1 UPPER 1-1 LOWER 1-1 PROPER 1-1 TEXT 2-2 VALUE 1-1 SUBSTITUTE 3-4 REPLACE 4-4 FIND 2-3 SEARCH 2-3 CONCATENATE 1- CONCAT 1- TEXTJOIN 3- REPT 2-2 CHAR 1-1 CODE 1-1 AND 1- OR 1- NOT 1-1 TRUE 0-0 FALSE 0-0 ISBLANK 1-1 ISNUMBER 1-1 ISTEXT 1-1 ISERROR 1-1 NA 0-0 LARGE 2-2 SMALL 2-2 MEDIAN 1- STDEV 1- VAR 1- RANK 2-3 PERCENTILE 2-2 QUARTILE 2-2 CHOOSE 2- ROW 0-1 COLUMN 0-1 ROWS 1-1 COLUMNS 1-1 ADDRESS 2-5 INDIRECT 1-2 OFFSET 3-5 TRANSPOSE 1-1 PMT 3-5 PV 3-5 FV 3-5 NPV 2- IRR 1-2 RATE 3-6 EXP 1-1 LN 1-1 LOG 1-2 LOG10 1-1 SIGN 1-1 CEILING 2-2 FLOOR 2-2 TRUNC 1-2 EVEN 1-1 ODD 1-1 PRODUCT 1- SWITCH 3- HYPERLINK 1-2 ";
/// These came later than the kind of file, and are written there with a mark before them. So are those with a point in their name.
const LATER: &str = " XLOOKUP XMATCH IFS SWITCH TEXTJOIN CONCAT MAXIFS MINIFS DAYS IFNA XOR ISFORMULA FORMULATEXT NUMBERVALUE UNICODE UNICHAR ISOWEEKNUM SHEET SHEETS RRI PDURATION ARABIC BASE DECIMAL COMBINA AGGREGATE ";
const POINTED: &str = " NETWORKDAYS.INTL WORKDAY.INTL ERROR.TYPE ISO.CEILING ECMA.CEILING ";
/// These reach out of the workbook, or run something.
const OUTWARD: &str = " WEBSERVICE FILTERXML IMAGE CALL REGISTER REGISTER.ID RTD EXEC DDE DDEAUTO SQL.REQUEST CUBEVALUE CUBEMEMBER CUBESET CUBEKPIMEMBER CUBEMEMBERPROPERTY CUBERANKEDMEMBER CUBESETCOUNT IMPORTXML IMPORTDATA IMPORTHTML IMPORTFEED IMPORTRANGE EVALUATE PY COPILOT STOCKHISTORY TRANSLATE DETECTLANGUAGE ";
fn has(list: &str, word: &str) -> bool { list.contains(&format!(" {word} ")) }

/// The formula as the file wants it, when it is one from its first letter to its last.
fn formula(t: &str, known: &Known) -> Option<String> {
    if t.len() > 8000 || t.trim().is_empty() { return None; }
    let mut f = Formula { t, i: 0, out: String::with_capacity(t.len() + 8), known };
    f.whole(0)?;
    (f.i == t.len()).then_some(f.out)
}
struct Formula<'a> { t: &'a str, i: usize, out: String, known: &'a Known }
impl Formula<'_> {
    fn see(&self) -> Option<char> { self.t[self.i..].chars().next() }
    fn take(&mut self) -> Option<char> { let c = self.see()?; self.i += c.len_utf8(); self.out.push(c); Some(c) }
    fn blanks(&mut self) { while self.see() == Some(' ') { self.take(); } }
    fn whole(&mut self, deep: u32) -> Option<()> {
        if deep > 40 { return None; }
        loop {
            self.blanks();
            while matches!(self.see(), Some('+' | '-')) { self.take(); self.blanks(); }
            self.one(deep)?;
            while self.see() == Some(':') { self.take(); self.one(deep)?; }
            self.blanks();
            while self.see() == Some('%') { self.take(); }
            self.blanks();
            match self.see() { Some('<') => { self.take(); if matches!(self.see(), Some('=' | '>')) { self.take(); } } Some('>') => { self.take(); if self.see() == Some('=') { self.take(); } } Some('+' | '-' | '*' | '/' | '^' | '&' | '=') => { self.take(); } _ => return Some(()) }
        }
    }
    fn one(&mut self, deep: u32) -> Option<()> {
        match self.see()? {
            '(' => { self.take(); self.whole(deep + 1)?; while self.see() == Some(',') { self.take(); self.whole(deep + 1)?; } (self.take()? == ')').then_some(()) }
            '"' => { self.quoted('"')?; Some(()) }
            '\'' => { let from = self.i; self.quoted('\'')?; let name = self.t[from + 1..self.i - 1].replace("''", "'"); if self.take()? != '!' { return None; } self.sheet(&name)?; self.cells() }
            '0'..='9' | '.' => {
                let from = self.i;
                while matches!(self.see(), Some('0'..='9' | '.')) { self.take(); }
                let n = &self.t[from..self.i];
                // 3:5 are rows.
                if self.see() == Some(':') { return n.parse().ok().filter(|r: &usize| (1..=LAST_ROW).contains(r)).map(|_| ()); }
                if matches!(self.see(), Some('E' | 'e')) { self.take(); if matches!(self.see(), Some('+' | '-')) { self.take(); } let k = self.i; while matches!(self.see(), Some('0'..='9')) { self.take(); } if k == self.i { return None; } }
                self.t[from..self.i].parse::<f64>().ok().filter(|v| v.is_finite()).map(|_| ())
            }
            c if c.is_alphabetic() || matches!(c, '_' | '$') => {
                let (from, back) = (self.i, self.out.len());
                while self.see().is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '$')) { self.take(); }
                let w = &self.t[from..self.i];
                match self.see() {
                    Some('!') => { self.sheet(w)?; self.take(); self.cells() }
                    Some('(') => {
                        let name = w.trim_start_matches("_xlfn.").to_ascii_uppercase();
                        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') || has(OUTWARD, &name) { return None; }
                        self.out.truncate(back);
                        if has(LATER, &name) || name.contains('.') && !has(POINTED, &name) { self.out += "_xlfn."; }
                        self.out += &name;
                        self.take();
                        let (first, mut n) = (self.i, 0u32);
                        self.blanks();
                        if self.see() != Some(')') { loop { n += 1; self.blanks(); if !matches!(self.see(), Some(',' | ')')) { self.whole(deep + 1)?; } if self.see() == Some(',') { self.take(); } else { break; } } }
                        // A link may be shown, but not one that carries what is in the cells away.
                        if name == "HYPERLINK" { let a = self.t[first..self.i].trim(); let end = a.strip_prefix('"')?.find('"')?; if !matches!(a[end + 2..].trim_start().chars().next(), None | Some(',')) { return None; } }
                        if let Some(l) = TAKES.split_once(&format!(" {name} ")).and_then(|(_, r)| r.split(' ').next()) { let (least, most) = l.split_once('-')?; if n < least.parse::<u32>().ok()? || !most.is_empty() && n > most.parse::<u32>().ok()? { return None; } }
                        (self.take()? == ')').then_some(())
                    }
                    _ => { let up = w.to_ascii_uppercase(); (matches!(&*up, "TRUE" | "FALSE") || is_cells(w) || self.known.names.iter().any(|n| n.eq_ignore_ascii_case(w))).then_some(()) }
                }
            }
            _ => None,
        }
    }
    fn quoted(&mut self, q: char) -> Option<()> { self.take(); loop { if self.take()? == q { if self.see() == Some(q) { self.take(); } else { return Some(()); } } } }
    /// One that is not there would make the whole file broken.
    fn sheet(&self, name: &str) -> Option<()> { self.known.sheets.iter().any(|s| s.to_lowercase() == name.to_lowercase()).then_some(()) }
    fn cells(&mut self) -> Option<()> { let from = self.i; while self.see().is_some_and(|c| c.is_ascii_alphanumeric() || c == '$') { self.take(); } is_cells(&self.t[from..self.i]).then_some(()) }
}
/// `$B$12`, or a column alone as in `B:B`, or a row.
fn is_cells(w: &str) -> bool { let bare = w.replace('$', ""); place(&bare).is_some() || place(&format!("{bare}1")).is_some() && bare.bytes().all(|b| b.is_ascii_alphabetic()) || w.contains('$') && bare.parse().is_ok_and(|r: usize| (1..=LAST_ROW).contains(&r)) }

// ---- cells written down

/// Which style shows what, by its number in the file.
#[derive(Clone, Copy)]
struct Looks { head: usize, day: usize, time: usize, both: usize, span: usize, lines: usize }
const OWN: Looks = Looks { head: 1, day: 2, time: 3, both: 4, span: 5, lines: 6 };
/// In the order of [`Looks`], after the one without any.
fn styles_from(bold: usize) -> String { format!("<xf numFmtId=\"0\" fontId=\"{bold}\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>") + &[14, 21, 22, 46].map(|f| format!("<xf numFmtId=\"{f}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>")).concat() + "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyAlignment=\"1\"><alignment vertical=\"top\" wrapText=\"1\"/></xf>" }
impl Looks { fn of(&self, s: Shown) -> usize { match s { Shown::Day => self.day, Shown::Time => self.time, Shown::Both => self.both, Shown::Span => self.span, Shown::Number => 0 } } }

/// Excel takes `_x0041_` for a letter it stands for.
fn words(t: &str) -> String {
    let mut s = safe(&if t.chars().nth(LONGEST).is_some() { t.chars().take(LONGEST - 1).chain(['…']).collect::<String>() } else { t.replace("\r\n", "\n") });
    if s.contains("_x") { let b = s.as_bytes(); let at: Vec<usize> = (0..b.len().saturating_sub(6)).filter(|i| b[*i] == b'_' && b[i + 1] == b'x' && b[i + 6] == b'_' && b[i + 2..i + 6].iter().all(u8::is_ascii_hexdigit)).collect(); for i in at.into_iter().rev() { s.insert_str(i, "_x005F"); } }
    s
}
/// One cell. `like` is the number of a style it takes over, and what that one shows.
fn put(out: &mut String, p: &str, at: (usize, usize), v: Cell, looks: &Looks, like: Option<(usize, Shown)>, since_1904: bool) {
    let kept = like.map(|l| l.0).filter(|s| *s > 0);
    let plain = like.filter(|l| l.1 == Shown::Number).map(|l| l.0).filter(|s| *s > 0);
    let (kind, inside, style) = match v {
        Cell::Nothing => match kept { Some(s) => ("", String::new(), Some(s)), None => return },
        Cell::Yes(b) => (" t=\"b\"", format!("<{p}v>{}</{p}v>", b as u8), plain),
        Cell::Num(n) => ("", format!("<{p}v>{n}</{p}v>"), plain),
        Cell::When(d, how) => ("", format!("<{p}v>{}</{p}v>", if since_1904 && d >= 1462.0 { d - 1462.0 } else { d }), like.filter(|l| l.1 != Shown::Number && (l.1 == how || how != Shown::Both)).map(|l| l.0).or(Some(looks.of(how)))),
        Cell::Formula(f) => ("", format!("<{p}f>{}</{p}f>", safe(&f)), kept),
        Cell::Words(t) => { let s = plain.or(t.contains('\n').then_some(looks.lines)); (" t=\"inlineStr\"", format!("<{p}is><{p}t xml:space=\"preserve\">{}</{p}t></{p}is>", words(&t)), s) }
    };
    *out += &format!("<{p}c r=\"{}{}\"", letters(at.1), at.0 + 1);
    if let Some(s) = style { *out += &format!(" s=\"{s}\""); }
    if inside.is_empty() { *out += "/>"; } else { *out += &format!("{kind}>{inside}</{p}c>"); }
}

fn is_header(rows: &[Vec<Json>]) -> bool { rows.len() > 1 && rows[0].iter().any(|v| !v.is_null()) && rows[0].iter().all(|v| v.is_null() || v.str().is_some_and(|s| !s.trim().is_empty())) }
fn large_enough(rows: usize, columns: usize) -> Result<(), String> { if rows > LAST_ROW || columns > LAST_COLUMN { Err(format!("A sheet has room for {LAST_ROW} rows and {LAST_COLUMN} columns, and this would be {rows} rows and {columns} columns.")) } else { Ok(()) } }

/// As many letters as are seen of it.
fn seen(v: &Cell) -> usize { match v { Cell::Nothing => 0, Cell::Yes(_) => 6, Cell::Num(n) => format!("{n}").len().min(12), Cell::When(_, Shown::Both) => 17, Cell::When(..) => 11, Cell::Formula(_) => 11, Cell::Words(t) => t.lines().map(|l| l.chars().count()).max().unwrap_or(0) } }

/// A whole sheet from rows.
fn sheet(rows: &[Vec<Json>], known: &Known, looks: &Looks, first: bool, since_1904: bool) -> Result<String, String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    large_enough(rows.len(), columns)?;
    let header = is_header(rows);
    let mut wide = vec![0usize; columns];
    let mut cells = String::with_capacity(rows.iter().map(Vec::len).sum::<usize>() * 40);
    for (r, row) in rows.iter().enumerate() {
        cells += &format!("<row r=\"{}\">", r + 1);
        for (c, v) in row.iter().enumerate() {
            let v = match v { Json::Str(s) if header && r == 0 => Cell::Words(s.clone()), v => cell(v, known) };
            let n = seen(&v);
            wide[c] = wide[c].max(if header && r == 0 { n + n / 8 + 1 } else { n });
            put(&mut cells, "", (r, c), v, looks, (header && r == 0).then_some((looks.head, Shown::Number)), since_1904);
        }
        cells += "</row>";
    }
    let mut out = format!("{HEAD}<worksheet xmlns=\"{MAIN}\"><dimension ref=\"A1{}\"/><sheetViews><sheetView{} workbookViewId=\"0\">", if columns > 0 { format!(":{}{}", letters(columns - 1), rows.len()) } else { String::new() }, if first { " tabSelected=\"1\"" } else { "" });
    if header { out += "<pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/><selection pane=\"bottomLeft\" activeCell=\"A2\" sqref=\"A2\"/>"; }
    out += "</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>";
    if columns > 0 { out += "<cols>"; for (i, w) in wide.iter().enumerate() { out += &format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", i + 1, (w + 2).clamp(9, 60)); } out += "</cols>"; }
    out += "<sheetData>"; out += &cells; out += "</sheetData><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/></worksheet>";
    Ok(out)
}
/// One that Excel takes, and that is not there yet.
fn name(wanted: &str, there: &[String]) -> String {
    let clean: String = wanted.chars().map(|c| if c.is_control() || "[]:*?/\\".contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches('\'');
    // Counted as Windows counts letters. "History" Excel keeps for itself.
    let cut = |t: &str, most: usize| { let (mut n, mut s) = (0, String::new()); for c in t.chars() { n += c.len_utf16(); if n > most { break; } s.push(c); } s.trim_end_matches([' ', '\'']).to_string() };
    let base = cut(clean, 31);
    let base = if base.is_empty() || base.eq_ignore_ascii_case("history") { format!("Sheet{}", there.len() + 1) } else { base };
    let free = |n: &String| !there.iter().any(|t| t.to_lowercase() == n.to_lowercase());
    std::iter::once(base.clone()).chain((2..).map(|i| { let end = format!(" ({i})"); cut(&base, 31 - end.len()) + &end })).find(free).unwrap_or(base)
}

pub fn workbook(sheets: &[(String, Vec<Vec<Json>>)]) -> Result<Vec<u8>, String> {
    let empty = [("Sheet1".to_string(), Vec::new())];
    let sheets = if sheets.is_empty() { &empty[..] } else { sheets };
    let mut known = Known::default();
    for (n, _) in sheets { let n = name(n, &known.sheets); known.sheets.push(n); }
    let mut z = Making::default();
    let mut types = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{TYPES}.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{TYPES}.styles+xml\"/>");
    let mut list = format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{RELS}\"><bookViews><workbookView/></bookViews><sheets>");
    let mut ways = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId0\" Type=\"{RELS}/styles\" Target=\"styles.xml\"/>");
    let mut parts = Vec::new();
    for (i, (n, (_, rows))) in known.sheets.iter().zip(sheets).enumerate() {
        let k = i + 1;
        parts.push((format!("xl/worksheets/sheet{k}.xml"), sheet(rows, &known, &OWN, i == 0, false)?));
        types += &format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"{TYPES}.worksheet+xml\"/>");
        list += &format!("<sheet name=\"{}\" sheetId=\"{k}\" r:id=\"rId{k}\"/>", safe(n));
        ways += &format!("<Relationship Id=\"rId{k}\" Type=\"{RELS}/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>");
    }
    z.add("[Content_Types].xml", (types + "</Types>").as_bytes());
    z.add("_rels/.rels", format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{RELS}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>").as_bytes());
    // Worked out when it is opened: nobody has done that yet.
    z.add("xl/workbook.xml", (list + "</sheets><calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>").as_bytes());
    z.add("xl/_rels/workbook.xml.rels", (ways + "</Relationships>").as_bytes());
    z.add("xl/styles.xml", styles().as_bytes());
    for (n, x) in parts { z.add(&n, x.as_bytes()); }
    Ok(z.end())
}
fn styles() -> String {
    let font = |b: &str| format!("<font>{b}<sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font>");
    format!("{HEAD}<styleSheet xmlns=\"{MAIN}\"><fonts count=\"2\">{}{}</fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"7\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>", font(""), font("<b/>"), styles_from(1))
}

// ---- into one that is there

/// Where `<name …>` begins and where its end `</name>` begins, with what stands before the colon. `<name/>` has none.
fn around(x: &str, name: &str) -> Option<(usize, usize, Option<usize>, String)> {
    let mut i = 0;
    loop {
        i += x.get(i..)?.find('<')?;
        let r = &x[i + 1..];
        if let Some(c) = r.strip_prefix("!--") { i = x.len() - c.split_once("-->")?.1.len(); continue; }
        let tag = &r[..r.find(['>', ' ', '\t', '\r', '\n', '/']).unwrap_or(r.len())];
        let (p, n) = tag.rsplit_once(':').map_or(("", tag), |(p, n)| (&tag[..p.len() + 1], n));
        if n == name {
            let end = i + 1 + r.find('>')?;
            let close = if x[..end].ends_with('/') { None } else { Some(end + x[end..].rfind(&format!("</{p}{name}"))?) };
            return Some((i, end + 1, close, p.to_string()));
        }
        i += 1;
    }
}
/// Puts `new` at the end of what is in `<name>`, and counts its `count` up.
fn into(x: &str, name: &str, new: &str, more: usize) -> Option<String> {
    let (from, end, close, p) = around(x, name)?;
    let mut tag = x[from..end].trim_end_matches(['>', '/']).to_string();
    if let Some(at) = tag.find(" count=\"") { let r = &tag[at + 8..]; let n: usize = r[..r.find('"')?].parse().ok()?; tag = tag.replacen(&format!(" count=\"{n}\""), &format!(" count=\"{}\"", n + more), 1); }
    Some(match close { Some(c) => format!("{}{tag}>{}{new}{}", &x[..from], &x[end..c], &x[c..]), None => format!("{}{tag}>{new}</{p}{name}>{}", &x[..from], &x[end..]) })
}
/// How many of these there are directly in it.
fn count(x: &str, inside: &str, one: &str) -> Option<usize> { let (_, end, close, _) = around(x, inside)?; Some(Xml::new(&x[end..close?]).filter(|p| matches!(p, Piece::Open(t) if t.name == one)).count()) }
/// The styles with ours after them, and which numbers they got.
fn more_styles(x: &str) -> Option<(String, Looks)> {
    let (_, _, _, p) = around(x, "cellXfs")?;
    // Written with something before each name: then ours need it too.
    let own = |t: String| if p.is_empty() { t } else { t.replace("</", "\u{1}").replace('<', &format!("<{p}")).replace('\u{1}', &format!("</{p}")) };
    let (fonts, xfs) = (count(x, "fonts", "font")?, count(x, "cellXfs", "xf")?);
    // Bold like the usual one of this workbook, and not of ours.
    let (_, end, close, _) = around(x, "fonts")?;
    let first = &x[end..close?];
    let (a, b, c, _) = around(first, "font")?;
    let bold = match c { Some(_) => { let c = b + first[b..].find(&format!("</{p}font>"))?; let inside = &first[b..c]; if inside.contains(&format!("<{p}b/>")) { first[a..c].to_string() + &format!("</{p}font>") } else { format!("<{p}font><{p}b/>{inside}</{p}font>") } } None => format!("<{p}font><{p}b/></{p}font>") };
    let x = into(x, "fonts", &bold, 1)?;
    let x = into(&x, "cellXfs", &own(styles_from(fonts)), 6)?;
    let n = |k: usize| xfs + k;
    Some((x, Looks { head: n(0), day: n(1), time: n(2), both: n(3), span: n(4), lines: n(5) }))
}

// ---- what a script writes, by the name of the file

pub enum Sheets { Rows(Vec<Vec<Json>>), One(String, Vec<Vec<Json>>), Each(Vec<(String, Vec<Vec<Json>>)>) }
/// What of a workbook would be gone if another one came in its place: the names of its sheets, hidden ones and charts too, and whether it can do things by itself.
struct Has { sheets: Vec<String>, macros: bool }
fn has_in(old: Source) -> Option<Has> {
    let stop = Stop::new();
    let z = Zip::open(old)?;
    let (main, kind) = main_part(&z, &stop)?;
    let sheets: Vec<String> = Xml::new(&z.text(&main, &stop)?).filter_map(|p| match p { Piece::Open(t) if t.name == "sheet" => Some(t.get("name").unwrap_or_default().to_string()), _ => None }).collect();
    let macros = kind.to_ascii_lowercase().contains("macro") || z.parts.iter().any(|p| { let n = p.name.to_ascii_lowercase(); n.ends_with("vbaproject.bin") || n.contains("macrosheets/") });
    (!sheets.is_empty()).then_some(Has { sheets, macros })
}
pub fn workbook_at(file: &std::path::Path, what: &Sheets, append: bool, over: bool) -> Result<Vec<u8>, String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let is_plain = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx"));
    let f = match std::fs::File::open(file) { Ok(f) => Some(f), Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound) => None, Err(e) => return Err(format!("{name} could not be read: {e}")) };
    let old = match f { Some(f) => { let n = f.metadata().map_err(|e| format!("{name} could not be read: {e}"))?.len(); (n > 0).then_some(Source::File(f, n)) } None => None };
    let new = || match what { Sheets::Rows(r) => workbook(&[("Sheet1".into(), r.clone())]), Sheets::One(n, r) => workbook(&[(n.clone(), r.clone())]), Sheets::Each(all) => workbook(all) };
    let Some(old) = old else { return if is_plain { new() } else { Err(format!("A workbook with macros is not made here, and {name} would be none that Excel opens: write to .xlsx.")) } };
    let has = has_in(old);
    let macros = !is_plain || has.as_ref().is_some_and(|h| h.macros);
    let each = |all: &[(&str, &[Vec<Json>])], how: How| { let mut b = std::fs::read(file).map_err(|e| format!("{name} could not be read: {e}"))?; for (n, r) in all { b = change(&b, n, r, how)?; } Ok(b) };
    let listed = |h: &Has| h.sheets.iter().take(12).map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ") + if h.sheets.len() > 12 { ", …" } else { "" };
    // It names what it is about: all else in it stays.
    if let Sheets::One(n, r) = what {
        let there = has.as_ref().is_some_and(|h| h.sheets.iter().any(|s| is_called(s, n)));
        return if append { each(&[(n, r)], How::After) } else if !there { each(&[(n, r)], How::Added) } else if over { each(&[(n, r)], How::Over) }
            else { Err(format!("There is a sheet \"{n}\" in {name} already. {{append: true}} puts the rows after those that are in it, {{over: true}} writes over this one sheet, and under another name they come on a sheet of their own.")) };
    }
    if append { return match (what, &has) {
        (Sheets::Each(all), _) => each(&all.iter().map(|(n, r)| (n.as_str(), &r[..])).collect::<Vec<_>>(), How::After),
        (Sheets::Rows(r), Some(h)) => if let [one] = &h.sheets[..] { each(&[(one, r)], How::After) } else { Err(format!("{name} has {} sheets: {}. Say after which rows: {{sheet: \"…\", append: true}}.", h.sheets.len(), listed(h))) },
        (Sheets::Rows(r), _) => each(&[("", r)], How::After),
        (Sheets::One(..), _) => each(&[], How::After),
    }; }
    // All of it would be another one.
    if macros {
        // New ones beside those that are there take nothing away.
        if let (Sheets::Each(all), Some(h)) = (what, &has) && !over && !all.is_empty() && !all.iter().any(|(n, _)| h.sheets.iter().any(|s| is_called(s, n))) { return each(&all.iter().map(|(n, r)| (n.as_str(), &r[..])).collect::<Vec<_>>(), How::Added); }
        return Err(format!("{name} has macros, and all of it would be gone with them: it is never written over{}. Sheet by sheet it goes: {{sheet: \"New name\"}} adds one, {{sheet: \"…\", append: true}} puts rows after those of one, {{sheet: \"…\", over: true}} writes over that one alone. Or write to another file that ends in .xlsx.", has.as_ref().map_or(String::new(), |h| format!(" (its sheets: {})", listed(h)))));
    }
    match &has {
        _ if over => new(),
        Some(h) if h.sheets.len() > 1 => Err(format!("{name} has {} sheets, and all of them would be gone: {}. {{sheet: \"New name\"}} adds one, {{sheet: \"…\", append: true}} puts rows after those of one, {{sheet: \"…\", over: true}} writes over that one alone, and {{over: true}} writes over all of it.", h.sheets.len(), listed(h))),
        Some(_) => new(),
        None => Err(format!("What is in {name} cannot be seen: it is locked with a password, broken, or no workbook. {{over: true}} writes over all of it.")),
    }
}
fn is_called(there: &str, wanted: &str) -> bool { let l = there.to_lowercase(); l == wanted.trim().to_lowercase() || l == name(wanted, &[]).to_lowercase() }

/// Rows after those of a sheet, a sheet more, or a sheet whose rows are others.
#[derive(Clone, Copy, PartialEq)]
enum How { After, Added, Over }
pub fn workbook_with(old: &[u8], wanted: &str, rows: &[Vec<Json>], after: bool) -> Result<Vec<u8>, String> { change(old, wanted, rows, if after { How::After } else { How::Added }) }
fn change(old: &[u8], wanted: &str, rows: &[Vec<Json>], how: How) -> Result<Vec<u8>, String> {
    const BROKEN: &str = "The workbook is made in a way that cannot be added to without changing something else in it. Do it in the program for it.";
    let stop = Stop::new();
    let not = || "It is not a workbook of the kind .xlsx, or it is locked with a password.".to_string();
    let z = Zip::open(Source::Bytes(old)).ok_or_else(not)?;
    let (main, kind) = main_part(&z, &stop).filter(|m| m.1.contains("spreadsheetml") || m.1.contains("ms-excel.sheet.macro") || m.1.contains("ms-excel.template.macro")).ok_or_else(not)?;
    if kind.contains("binary") { return Err(not()); }
    if z.parts.iter().any(|p| p.name.to_ascii_lowercase().starts_with("_xmlsignatures/")) { return Err("The workbook is signed, and any change would break the signature.".into()); }
    let x = z.text(&main, &stop).ok_or(BROKEN)?;
    let b = Book::open(&z, &main, &stop).ok_or(BROKEN)?;
    let rel = rels(&z, &main, &stop);
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut known = Known { sheets: b.sheets.iter().map(|s| s.name.clone()).collect(), names: Vec::new() };
    for p in Xml::new(&x) { if let Piece::Open(t) = p && t.name == "definedName" && let Some(n) = t.get("name") { known.names.push(n.into()); } }
    // The parts that change, and those that are new. All others are copied as they lie there.
    let mut changed: Vec<(String, String)> = Vec::new();
    let mut fresh: Vec<(String, String, String)> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    let styles = rel.iter().find(|r| r.kind == "styles").map(|r| r.to.clone());
    let looks = match &styles { Some(s) => { let (x, l) = more_styles(&z.text(s, &stop).ok_or(BROKEN)?).ok_or(BROKEN)?; changed.push((s.clone(), x)); l } None => { fresh.push((crate::docs::from(&main, "styles.xml"), styles_part(), "styles".into())); OWN } };
    if how != How::Added {
        let is_over = how == How::Over;
        let s = b.sheets.iter().find(|s| s.name.to_lowercase() == wanted.trim().to_lowercase()).or_else(|| b.sheets.iter().find(|s| is_over && is_called(&s.name, wanted))).ok_or_else(|| crate::sheet::no_sheet(wanted, &known.sheets))?;
        let sx = z.text(&s.part, &stop).ok_or(BROKEN)?;
        if is_over && let Some(r) = rels(&z, &s.part, &stop).iter().find(|r| matches!(&*r.kind, "table" | "pivotTable" | "queryTable")) { return Err(format!("There is a {} on the sheet {}, and it would be broken if the rows under it were others. {{append: true}} puts rows after it, and under another name they come on a sheet of their own. Or do it in the program for it.", match &*r.kind { "table" => "table", "pivotTable" => "pivot table", _ => "table that is fetched from elsewhere" }, s.name)); }
        let (mut last, mut full) = (None, 0);
        b.rows(&s.part, &mut |at, _| { last = Some(at); full += 1; true }).ok_or(BROKEN)?;
        let from = if is_over { 0 } else { last.map_or(0, |l| l + 1) };
        large_enough(from + rows.len(), columns)?;
        // How the row above looks, so do these, unless it is the only one: then it is the head.
        let there = cells_of(&sx, if is_over { 0 } else { last.unwrap_or(0) }, (from + rows.len()).max(last.map_or(0, |l| l + 1)));
        let is_head = is_over && is_header(rows);
        let like = |r: usize, c: usize| -> Option<(usize, Shown)> {
            // Where other rows stood, these look as those did, and further down as the first one below the head.
            if is_over { let k = if last.is_some_and(|l| r <= l) { r } else { 1 }; return there.iter().find(|t| t.0 == k).and_then(|t| t.1.iter().find(|x| x.0 == c)).map(|x| (x.1, b.shown(x.1))).or((is_head && r == 0).then_some((looks.head, Shown::Number))); }
            let own = there.iter().find(|t| t.0 == r && r >= from).and_then(|t| t.1.iter().find(|x| x.0 == c)).map(|x| x.1);
            let above = if full > 1 { there.iter().find(|t| Some(t.0) == last).and_then(|t| t.1.iter().find(|x| x.0 == c)).map(|x| x.1) } else { None };
            own.or(above).map(|s| (s, b.shown(s)))
        };
        let (_, end, close, p) = around(&sx, "sheetData").ok_or(BROKEN)?;
        // How much room each column needs, so that no number and no date is shown as ####.
        let (mut new, mut need) = (String::new(), vec![0usize; columns]);
        for (i, row) in rows.iter().enumerate() {
            let r = from + i;
            new += &format!("<{p}row r=\"{}\">", r + 1);
            let wide = row.len().max(there.iter().find(|t| t.0 == r).map_or(0, |t| t.1.iter().map(|c| c.0 + 1).max().unwrap_or(0)));
            for c in 0..wide {
                let v = row.get(c).map_or(Cell::Nothing, |v| match v { Json::Str(s) if is_head && r == 0 => Cell::Words(s.clone()), v => cell(v, &known) });
                if let (Cell::Num(_) | Cell::When(..), Some(n)) = (&v, need.get_mut(c)) { *n = (*n).max(seen(&v)); }
                put(&mut new, &p, (r, c), v, &looks, like(r, c), b.since_1904);
            }
            new += &format!("</{p}row>");
        }
        // Rows below that are there only for how they look stay, but for those that are written now.
        let inside = close.map_or("", |c| &sx[end..c]);
        let (keep, below) = split_rows(inside, &p, from).ok_or(BROKEN)?;
        let rest = if is_over { "" } else { split_rows(below, &p, from + rows.len()).ok_or(BROKEN)?.1 };
        let head = sx[..end].trim_end_matches(['>', '/']);
        let tail = match close { Some(c) => &sx[c..], None => &sx[end..] };
        let mut whole = format!("{head}>{keep}{new}{rest}{}{tail}", if close.is_none() { format!("</{p}sheetData>") } else { String::new() });
        if is_over {
            // What was joined and what led somewhere was about the rows that are gone. And the list of what is worked out in which order names cells that
            // have nothing to work out any more: with that Excel calls the file broken. It makes a new one.
            for n in ["mergeCells", "hyperlinks"] { whole = without(&whole, n).ok_or(BROKEN)?; }
            gone.extend(rel.iter().filter(|r| r.kind == "calcChain").map(|r| r.to.clone()));
        }
        if let Some(d) = Xml::new(&sx).find_map(|p| match p { Piece::Open(t) if t.name == "dimension" => t.raw("ref"), _ => None }) && let Some(n) = if is_over { Some(if rows.is_empty() || columns == 0 { "A1".into() } else { format!("A1:{}{}", letters(columns - 1), rows.len()) }) } else { larger(d, from + rows.len(), columns) } { whole = whole.replacen(&format!("ref=\"{d}\""), &format!("ref=\"{n}\""), 1); }
        let whole = widened(&whole, &need).unwrap_or(whole);
        changed.push((s.part.clone(), whole));
        // A table that ends where the rows did goes on over the new ones.
        for r in rels(&z, &s.part, &stop).iter().filter(|r| r.kind == "table") {
            let t = z.text(&r.to, &stop).ok_or(BROKEN)?;
            let tag = Xml::new(&t).find_map(|p| match p { Piece::Open(t) if t.name == "table" => Some(t), _ => None }).ok_or(BROKEN)?;
            let area = tag.raw("ref").ok_or(BROKEN)?;
            let (_, end) = area.split_once(':').ok_or(BROKEN)?;
            if place(end).ok_or(BROKEN)?.1 + 1 != from || rows.is_empty() { continue; }
            if tag.raw("totalsRowCount").is_some_and(|n| n != "0") { return Err(format!("The table {} on the sheet {} ends with a row of sums, and rows cannot be put after that. Do it in the program for it.", tag.get("displayName").unwrap_or_default(), s.name)); }
            let letters: String = end.chars().take_while(char::is_ascii_alphabetic).collect();
            let new = format!("{}:{letters}{}", area.split(':').next().unwrap_or(""), from + rows.len());
            changed.push((r.to.clone(), t.replace(&format!("ref=\"{area}\""), &format!("ref=\"{new}\""))));
        }
        // What was worked out before the rows came is wrong now, and not every program works it out anew when it opens the file. So where a
        // formula sees them, none keeps its old answer.
        if !rows.is_empty() || is_over {
            let sheets: Vec<(&str, &str, String)> = b.sheets.iter().filter_map(|o| Some((o.name.as_str(), o.part.as_str(), changed.iter().find(|c| c.0 == o.part).map(|c| c.1.clone()).or_else(|| z.text(&o.part, &stop))?))).collect();
            let new = |f: &str, own: &str, down: usize| sees(f, own, &s.name, from + 1, down);
            let mut names = Xml::new(&x);
            let mut found = false;
            while let Some(p) = names.next() { if let Piece::Open(t) = p && t.name == "definedName" && !t.raw("name").is_some_and(|n| n.starts_with("_xlnm.")) { found |= new(&names.text("definedName"), "", 0); } }
            if found || sheets.iter().any(|(n, _, x)| formulas(x).any(|(f, down)| new(&f, n, down))) {
                for (_, part, x) in sheets { if let Some(x) = without_answers(&x) { changed.retain(|c| c.0 != part); changed.push((part.into(), x)); } }
            }
        }
    } else {
        let n = name(wanted, &[]);
        if known.sheets.iter().any(|s| s.to_lowercase() == n.to_lowercase()) { return Err(format!("There is a sheet {n} in it already.")); }
        known.sheets.push(n.clone());
        let k = (known.sheets.len()..).find(|k| !z.has(&crate::docs::from(&main, &format!("worksheets/sheet{k}.xml")))).unwrap_or(1);
        fresh.push((crate::docs::from(&main, &format!("worksheets/sheet{k}.xml")), sheet(rows, &known, &looks, false, b.since_1904)?, "worksheet".into()));
    }
    if !fresh.is_empty() { list_new(&z, &main, &x, &fresh, known.sheets.last().map_or("", |s| s), &stop, &mut changed).ok_or(BROKEN)?; }
    // Sums over what is new were worked out before it came.
    let book = changed.iter().position(|c| c.0 == main).map_or(x, |i| changed.remove(i).1);
    changed.push((main.clone(), worked_out_anew(&book).ok_or(BROKEN)?));
    if !gone.is_empty() {
        let list = list_of(&main);
        for (part, tag, attr) in [(list.as_str(), "Relationship", "Target"), ("[Content_Types].xml", "Override", "PartName")] {
            let x = changed.iter().position(|c| c.0 == part).map(|i| changed.remove(i).1).or_else(|| z.text(part, &stop)).ok_or(BROKEN)?;
            changed.push((part.into(), unlisted(&x, tag, |t| t.get(attr).is_some_and(|n| gone.iter().any(|g| g.eq_ignore_ascii_case(&crate::docs::from(if tag == "Override" { "" } else { &main }, &n))))).ok_or(BROKEN)?));
        }
    }
    let mut out = Making::default();
    for p in z.parts.iter().filter(|p| !gone.iter().any(|g| g.eq_ignore_ascii_case(p.name.trim_start_matches('/')))) { match changed.iter().find(|c| c.0.eq_ignore_ascii_case(p.name.trim_start_matches('/'))) { Some(c) => out.add(&p.name, c.1.as_bytes()), None => out.copy(&z, p).ok_or(BROKEN)? } }
    for (n, x, _) in &fresh { out.add(n, x.as_bytes()); }
    Ok(out.end())
}
fn styles_part() -> String { styles() }

/// The formulas of a sheet, each with how many rows further down the last cell stands that shares it.
fn formulas(x: &str) -> impl Iterator<Item = (String, usize)> {
    let mut x = Xml::new(x);
    std::iter::from_fn(move || loop {
        let Piece::Open(t) = x.next()? else { continue };
        if t.name != "f" { continue; }
        let down = t.raw("ref").and_then(|r| r.split_once(':')).and_then(|(a, b)| place(b)?.1.checked_sub(place(a)?.1)).unwrap_or(0);
        return Some((x.text("f"), down));
    })
}
/// Whether a formula on the sheet `own` may look at `sheet` from that row on, counted from 1. In doubt it does.
fn sees(f: &str, own: &str, sheet: &str, from: usize, down: usize) -> bool {
    // A part of a table, and places that are only known when they are worked out.
    if f.contains('[') || ["INDIRECT(", "OFFSET("].iter().any(|w| f.to_ascii_uppercase().contains(w)) { return true; }
    let same = |n: &str| n.to_lowercase() == sheet.to_lowercase();
    let (b, mut i, mut here) = (f.as_bytes(), 0, same(own));
    while let Some(&c) = b.get(i) {
        let start = i;
        i += 1;
        match c {
            b'"' => { while b.get(i).is_some_and(|c| *c != b'"') { i += 1; } i += 1; }
            b'\'' => { while b.get(i).is_some_and(|c| *c != b'\'' || b.get(i + 1) == Some(&b'\'')) { i += if b.get(i) == Some(&b'\'') { 2 } else { 1 }; } let n = f.get(start + 1..i).unwrap_or("").replace("''", "'"); if n.contains(':') { return true; } here = same(&n); i += 2; }
            _ if c.is_ascii_alphanumeric() || matches!(c, b'$' | b'_' | b'.') || c >= 0x80 => {
                while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'$' | b'_' | b'.') || *c >= 0x80) { i += 1; }
                let (w, next) = (f.get(start..i).unwrap_or(""), b.get(i));
                // From one sheet to another: all that lie between.
                let after = start > 0 && b.get(start - 1) == Some(&b':');
                if next == Some(&b'!') { if after { return true; } here = same(w); i += 1; continue; }
                if here && next != Some(&b'(') {
                    let w = w.replace('$', "");
                    let letters = w.bytes().take_while(u8::is_ascii_alphabetic).count();
                    let row = w.get(letters..).unwrap_or("");
                    let ranged = next == Some(&b':') || after;
                    if letters <= 3 && (row.is_empty() && ranged || (letters > 0 || ranged) && row.parse::<usize>().is_ok_and(|r| r + down >= from)) { return true; }
                }
                if next != Some(&b':') { here = same(own); }
            }
            _ => {}
        }
    }
    false
}
/// The sheet with its formulas but without what they gave. None when there are none.
fn without_answers(x: &str) -> Option<String> {
    let (_, from, to, p) = around(x, "sheetData")?;
    let (open, close, value, value_end) = (format!("<{p}c "), format!("</{p}c>"), format!("<{p}v>"), format!("</{p}v>"));
    let (mut out, mut rest, mut changed) = (x.get(..from)?.to_string(), x.get(from..to?)?, false);
    while let Some(i) = rest.find(&open) {
        out += rest.get(..i)?;
        rest = rest.get(i..)?;
        let tag = rest.find('>')? + 1;
        // One without anything in it ends with its own mark.
        let end = if rest.get(..tag)?.ends_with("/>") { tag } else { rest.find(&close)? + close.len() };
        let (cell, after) = rest.split_at_checked(end)?;
        rest = after;
        match (cell.contains(&format!("<{p}f")), cell.find(&value), cell.find(&value_end)) {
            (true, Some(a), Some(b)) if a >= tag && a < b => {
                let head = cell.get(..tag)?;
                let head = match head.find(" t=\"") { Some(t) => { let r = head.get(t + 4..)?; format!("{}{}", head.get(..t)?, r.get(r.find('"')? + 1..)?) } None => head.to_string() };
                out += &head; out += cell.get(tag..a)?; out += cell.get(b + value_end.len()..)?;
                changed = true;
            }
            _ => out += cell,
        }
    }
    out += rest;
    out += x.get(to?..)?;
    changed.then_some(out)
}

/// The workbook with the wish that Excel works out everything when it opens it.
fn worked_out_anew(x: &str) -> Option<String> {
    if let Some((from, end, _, _)) = around(x, "calcPr") {
        let tag = &x[from..end];
        let tag = if let Some(at) = tag.find(" fullCalcOnLoad=\"") { let r = &tag[at + 17..]; format!("{}{}", &tag[..at], &r[r.find('"')? + 1..]) } else { tag.to_string() };
        let cut = tag.find("calcPr")? + 6;
        return Some(format!("{}{} fullCalcOnLoad=\"1\"{}{}", &x[..from], &tag[..cut], &tag[cut..], &x[end..]));
    }
    // The order in it is fixed: it comes after these.
    let (at, p) = ["definedNames", "externalReferences", "functionGroups", "sheets"].iter().find_map(|n| { let (_, end, close, p) = around(x, n)?; Some((close.map_or(Some(end), |c| Some(c + x[c..].find('>')? + 1))?, p)) })?;
    Some(format!("{}<{p}calcPr fullCalcOnLoad=\"1\"/>{}", &x[..at], &x[at..]))
}
/// Where a part says which others it leads to.
fn list_of(part: &str) -> String { let (f, n) = part.rsplit_once('/').unwrap_or(("", part)); if f.is_empty() { format!("_rels/{n}.rels") } else { format!("{f}/_rels/{n}.rels") } }
/// Without the part of that name, and all that is in it.
fn without(x: &str, name: &str) -> Option<String> {
    let Some((from, end, close, _)) = around(x, name) else { return Some(x.to_string()) };
    let to = match close { Some(c) => c + x.get(c..)?.find('>')? + 1, None => end };
    Some(format!("{}{}", x.get(..from)?, x.get(to..)?))
}
/// Without each `<tag …/>` that is one of those.
fn unlisted(x: &str, tag: &str, is: impl Fn(&crate::xml::Tag) -> bool) -> Option<String> {
    let (mut out, mut rest) = (String::with_capacity(x.len()), x);
    while let Some((from, end, close, _)) = around(rest, tag) {
        // What is found as its end is that of the last one: these have nothing in them, and end by themselves or right after.
        let one = rest.get(from..end)?;
        let to = if close.is_some() { end + rest.get(end..)?.find('>')? + 1 } else { end };
        let is_it = Xml::new(one).any(|p| matches!(p, Piece::Open(t) if is(&t)));
        out += rest.get(..if is_it { from } else { to })?;
        rest = rest.get(to..)?;
    }
    Some(out + rest)
}
/// New parts are told of in three places: what kind each is, that the workbook has it, and, for a sheet, what it is called.
fn list_new(z: &Zip, main: &str, x: &str, fresh: &[(String, String, String)], sheet: &str, stop: &Stop, changed: &mut Vec<(String, String)>) -> Option<()> {
    let list = list_of(main);
    let (mut ways, mut types, mut book) = (z.text(&list, stop)?, z.text("[Content_Types].xml", stop)?, x.to_string());
    let base = Xml::new(&ways).find_map(|p| match p { Piece::Open(t) if t.name == "Relationship" => t.raw("Type").and_then(|t| t.rsplit_once('/')).map(|t| t.0.to_string()), _ => None })?;
    for (i, (part, _, kind)) in fresh.iter().enumerate() {
        let id = (1..).map(|k| format!("rIdNew{}", i + k)).find(|id| !ways.contains(&format!("\"{id}\"")))?;
        let p = around(&ways, "Relationships")?.3;
        ways = into(&ways, "Relationships", &format!("<{p}Relationship Id=\"{id}\" Type=\"{base}/{kind}\" Target=\"/{part}\"/>"), 0)?;
        let p = around(&types, "Types")?.3;
        types = into(&types, "Types", &format!("<{p}Override PartName=\"/{part}\" ContentType=\"{TYPES}.{kind}+xml\"/>"), 0)?;
        if kind == "worksheet" {
            let ids = Xml::new(&book).filter_map(|p| match p { Piece::Open(t) if t.name == "sheet" => t.raw("sheetId")?.parse::<u32>().ok(), _ => None }).max().unwrap_or(0) + 1;
            // By the name this workbook gives to where the ways are told.
            let r = Xml::new(&book).find_map(|p| match p { Piece::Open(t) if t.name == "sheet" => t.each().find(|(n, _)| n.ends_with(":id")).map(|(n, _)| n.to_string()), _ => None })?;
            let p = around(&book, "sheets")?.3;
            book = into(&book, "sheets", &format!("<{p}sheet name=\"{}\" sheetId=\"{ids}\" {r}=\"{id}\"/>", safe(sheet)), 0)?;
        }
    }
    changed.extend([(list, ways), ("[Content_Types].xml".into(), types), (main.into(), book)]);
    Some(())
}
/// The styles of the cells in these rows.
type Styled = Vec<(usize, Vec<(usize, usize)>)>;
fn cells_of(x: &str, from: usize, to: usize) -> Styled {
    let (mut out, mut next, mut column): (Styled, _, _) = (Vec::new(), 0, 0);
    for p in Xml::new(x) {
        let Piece::Open(t) = p else { continue };
        if t.name == "row" { let at = t.raw("r").and_then(|r| r.parse::<usize>().ok()).map_or(next, |r| r.saturating_sub(1)); next = at + 1; column = 0; if (from..to).contains(&at) { out.push((at, Vec::new())); } }
        else if t.name == "c" { if let Some(c) = t.raw("r").and_then(place) { column = c.0; } if let Some(o) = out.last_mut() && o.0 + 1 == next && let Some(s) = t.raw("s").and_then(|s| s.parse().ok()) { o.1.push((column, s)); } column += 1; }
    }
    out
}
/// The sheet with its columns at least so many letters wide, as Excel does it when somebody types a number that does not fit. None when that
/// changes nothing.
fn widened(x: &str, need: &[usize]) -> Option<String> {
    let usual = Xml::new(x).take_while(|p| !matches!(p, Piece::Open(t) if t.name == "sheetData")).find_map(|p| match p { Piece::Open(t) if t.name == "sheetFormatPr" => t.raw("defaultColWidth")?.parse::<f64>().ok(), _ => None }).unwrap_or(9.14);
    let (at, _, _, p) = around(x, "sheetData")?;
    let old = around(x.get(..at)?, "cols");
    // From which column to which, how wide, and what else is said of them.
    let mut all: Vec<(usize, usize, f64, String)> = Vec::new();
    if let Some((_, end, Some(close), _)) = &old {
        for c in Xml::new(x.get(*end..*close)?) {
            let Piece::Open(t) = c else { continue };
            let n = |k: &str| t.raw(k).and_then(|v| v.parse::<usize>().ok());
            // One that is hidden stays as it is.
            let wide = if t.raw("hidden").is_some_and(|h| h != "0" && h != "false") { f64::MAX } else { t.raw("width").and_then(|w| w.parse().ok()).unwrap_or(usual) };
            all.push((n("min")?, n("max")?, wide, t.each().filter(|(k, _)| !matches!(*k, "min" | "max")).map(|(k, v)| format!(" {k}=\"{v}\"")).collect()));
        }
    }
    let mut changed = false;
    for (c, n) in need.iter().enumerate().filter(|n| *n.1 > 0) {
        let (c, n) = (c + 1, *n as f64 + 1.0);
        let own = |rest: &str| { let mut r = String::new(); for part in rest.split_inclusive("\" ") { if !part.trim_start().starts_with("width=") && !part.trim_start().starts_with("customWidth=") { r += part; } } format!(" width=\"{n}\" customWidth=\"1\" {}", r.trim()).trim_end().to_string() };
        match all.iter().position(|a| a.0 <= c && c <= a.1) {
            Some(i) if all.get(i).is_some_and(|a| a.2 < n) => {
                let (from, to, wide, rest) = all.remove(i);
                let parts = [(from, c - 1, wide, rest.clone()), (c, c, n, own(&rest)), (c + 1, to, wide, rest)];
                for part in parts.into_iter().rev().filter(|p| p.0 <= p.1) { all.insert(i, part); }
                changed = true;
            }
            None if usual < n => { let i = all.iter().position(|a| a.0 > c).unwrap_or(all.len()); all.insert(i, (c, c, n, own(""))); changed = true; }
            _ => {}
        }
    }
    if !changed { return None; }
    let list = format!("<{p}cols>{}</{p}cols>", all.iter().map(|(a, b, _, rest)| format!("<{p}col min=\"{a}\" max=\"{b}\"{rest}/>")).collect::<String>());
    Some(match old { Some((from, end, close, _)) => { let to = close.map_or(Some(end), |c| Some(c + x.get(c..)?.find('>')? + 1))?; format!("{}{list}{}", x.get(..from)?, x.get(to..)?) } None => format!("{}{list}{}", x.get(..at)?, x.get(at..)?) })
}
/// The rows before that number, and the others.
fn split_rows<'a>(x: &'a str, p: &str, at: usize) -> Option<(&'a str, &'a str)> {
    let (tag, mut i, mut next) = (format!("<{p}row"), 0, 0);
    while let Some(k) = x[i..].find(&tag) {
        i += k;
        let r = &x[i + tag.len()..];
        if !r.starts_with([' ', '>', '/', '\t', '\r', '\n']) { i += tag.len(); continue; }
        let inside = &r[..r.find('>')?];
        let row = match inside.split_once(" r=\"") { Some((_, n)) => n[..n.find('"')?].parse::<usize>().ok()?.checked_sub(1)?, None => next };
        if row >= at { return Some(x.split_at(i)); }
        next = row + 1;
        i += tag.len();
    }
    Some((x, ""))
}
fn larger(area: &str, rows: usize, columns: usize) -> Option<String> { let (a, b) = area.split_once(':').unwrap_or((area, area)); let (a, b) = (place(a)?, place(b)?); Some(format!("{}{}:{}{}", letters(if columns > 0 { 0 } else { a.0 }), a.1 + 1, letters(b.0.max(columns.saturating_sub(1))), (b.1 + 1).max(rows))) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::first_rows;
    fn j(t: &str) -> Vec<Vec<Json>> { Json::parse(t).unwrap().list().iter().map(|r| r.list().to_vec()).collect() }
    fn back(b: &[u8]) -> (Vec<String>, Vec<String>) { let (n, r) = first_rows(b, &Stop::new()).unwrap(); (n, r.into_iter().map(|r| Json::List(r.into_iter().map(Json::List).collect()).to_string()).collect()) }
    #[test]
    fn there_and_back() {
        let rows = r#"[["Name","Price","Day","At","Long","Ok"],["Ä & <b> \"x\" _x0041_",4.5,"2026-12-30","2026-12-30T09:15:00","26:30:00",true],[" two\nlines ",-1200,"1900-01-01","1999-12-31T23:59:59","09:05:00",false],[null,12345678901234567,"2026-02-30","=SUM(B2:B3)","=cmd|' /c calc'!A1",0.1]]"#;
        let b = workbook(&[("One: two?".into(), j(rows)), ("one two".into(), j(r#"[[1,2]]"#)), (String::new(), vec![])]).unwrap();
        let (names, all) = back(&b);
        assert_eq!(names, ["One two", "one two (2)", "Sheet3"]);
        assert_eq!(all[0], rows.replace("12345678901234567", "\"12345678901234567\""));
        assert_eq!(all[1..], ["[[1,2]]", "[]"]);
        assert_eq!((letters(0), letters(25), letters(26), letters(701), letters(702), letters(16_383)), ("A".into(), "Z".into(), "AA".into(), "ZZ".into(), "AAA".into(), "XFD".into()));
        assert!(workbook(&[("x".into(), vec![vec![Json::Null; 16_385]])]).is_err());
        assert_eq!(name("'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()]), "aaaaaaaaaaaaaaaaaaaaaaaaaaa (2)");
    }
    #[test]
    fn what_is_a_formula() {
        let k = Known { sheets: vec!["Sheet1".into(), "My 'own'".into()], names: vec!["Rate".into()] };
        for f in ["SUM(A1:B2)", "A1*1.25+$B$2%", "IF(A1>=2,\"a \"\"b\"\"\",Sheet1!C3)", "'My ''own'''!A1&\"x\"", "SUM(A:A)", "SUM(3:5)", "-A1^2", "(1+2)*3", "TODAY()", "IF(A1,,1)", "1E-3", "HYPERLINK(\"https://example.com\",\"x\")", "SUM( A1 , B2 )", "Rate*2", "TRUE"] { assert_eq!(formula(f, &k).as_deref(), Some(f)); }
        assert_eq!(formula("xlookup(A1,B:B,C:C)+stdev.s(A1:A9)", &k).unwrap(), "_xlfn.XLOOKUP(A1,B:B,C:C)+_xlfn.STDEV.S(A1:A9)");
        for f in ["", "=", "hello", "hello world", "SUM(A1;B2)", "SUM()", "SUM(A1", "A1)", "cmd|'/c calc'!A1", "WEBSERVICE(\"http://x\")", "HYPERLINK(\"http://x/?\"&A1,\"x\")", "HYPERLINK(A1)", "[1]Sheet1!A1", "'[b.xlsx]Sheet1'!A1", "Nope!A1", "1+", "\"a", "XFE1", "A1048577", "a1!", "IF(1)", "1..2", "å", "#REF!", "@SUM(A1)", "{1,2}"] { assert_eq!(formula(f, &k), None, "{f}"); }
        let deep = "(".repeat(5000); formula(&deep, &k);
    }
    #[test]
    fn answers_that_are_no_longer_true() {
        for (f, want) in [("SUM(B2:B3)", false), ("SUM(B:B)", true), ("SUM($B$2:$B$9)", true), ("B4", true), ("B3*2", false), ("Other!B9+B1", false), ("SUM(Other!B:B)", false), ("SUM(Data!B:B)", true), ("SUM('Data'!B2:B7)", true), ("SUM('It''s'!B2:B7)", false), ("SUM(T[Sum])", true), ("\"B99\"&B1", false), ("INDIRECT(\"B\"&1)", true), ("3:3", false), ("SUM(One:Two!B1)", true), ("SUM('One:Two'!B1)", true), ("3:9", true), ("LOG10(5)+ROUND(B1,2)", false), ("'", false), ("'a''", false), ("å!A9:", false), ("A99999999999999999999999", false)] { assert_eq!(sees(f, "data", "Data", 4, 0), want, "{f}"); }
        assert!(sees("Data!A1", "Other", "Data", 4, 3) && !sees("A9", "Other", "Data", 4, 0));
        let x = |a: &str| format!("<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>3</v></c><c r=\"B1\"/>{a}</row></sheetData><x/></worksheet>");
        assert_eq!(without_answers(&x(r#"<c r="C1" s="2" t="str"><f>A1</f><v>x</v></c><c r="D1"><f t="shared" si="0"/><v>4</v></c>"#)).unwrap(), x(r#"<c r="C1" s="2"><f>A1</f></c><c r="D1"><f t="shared" si="0"/></c>"#));
        assert_eq!(without_answers(&x("")), None);
        assert_eq!(formulas(&x(r#"<c><f t="shared" ref="C1:C5" si="0">A1&amp;"x"</f></c><c><f>B2</f></c>"#)).collect::<Vec<_>>(), [("A1&\"x\"".to_string(), 4), ("B2".to_string(), 0)]);
    }
    #[test]
    fn room_for_what_is_new() {
        let one = |cols: &str, need: &[usize]| widened(&format!("<worksheet>{cols}<sheetData/></worksheet>"), need).map(|x| x.replace("<worksheet>", "").replace("<sheetData/></worksheet>", ""));
        assert_eq!(one("", &[0, 5]), None);
        assert_eq!(one("", &[11, 0, 17]).unwrap(), r#"<cols><col min="1" max="1" width="12" customWidth="1"/><col min="3" max="3" width="18" customWidth="1"/></cols>"#);
        assert_eq!(one(r#"<cols><col min="1" max="3" width="4.5" style="2" customWidth="1"/><col min="5" max="5" width="0" hidden="1"/></cols>"#, &[0, 11, 0, 3, 17]).unwrap(), r#"<cols><col min="1" max="1" width="4.5" style="2" customWidth="1"/><col min="2" max="2" width="12" customWidth="1" style="2"/><col min="3" max="3" width="4.5" style="2" customWidth="1"/><col min="5" max="5" width="0" hidden="1"/></cols>"#);
        assert_eq!(one(r#"<cols><col min="1" max="16384" width="30"/></cols>"#, &[11, 11]), None);
    }
    #[test]
    fn into_one_that_is_there() {
        let b = workbook(&[("Data".into(), j(r#"[["When","What"],["2026-01-01",1],["2026-01-02",2]]"#)), ("Other".into(), j("[[7]]"))]).unwrap();
        let c = workbook_with(&b, "data", &j(r#"[["2026-01-03",3,"new"],[null,"x\ny"],["text",0.5]]"#), true).unwrap();
        let (names, all) = back(&c);
        assert_eq!((names, &all[..]), (vec!["Data".into(), "Other".into()], &[r#"[["When","What"],["2026-01-01",1],["2026-01-02",2],["2026-01-03",3,"new"],[null,"x\ny"],["text",0.5]]"#.to_string(), "[[7]]".to_string()][..]));
        let d = workbook_with(&c, "Third & last", &j(r#"[["A"],["2026-01-03"]]"#), false).unwrap();
        assert_eq!((back(&d).0.last().unwrap().as_str(), back(&d).1.last().unwrap().as_str()), ("Third & last", r#"[["A"],["2026-01-03"]]"#));
        assert!(workbook_with(&d, "third & LAST", &[], false).is_err() && workbook_with(&d, "none", &[], true).unwrap_err().contains("\"Third & last\"") && workbook_with(b"nothing", "x", &[], true).is_err());
        // Rows that are there only for how they look, a table, and names with something before them.
        let x = "<x:worksheet xmlns:x=\"m\"><x:dimension ref=\"A1:B4\"/><x:sheetData><x:row r=\"1\"><x:c r=\"A1\" t=\"str\"><x:v>h</x:v></x:c></x:row><x:row r=\"2\"><x:c r=\"A2\" s=\"0\"><x:v>1</x:v></x:c></x:row><x:row r=\"3\" ht=\"40\"><x:c r=\"B3\" s=\"0\"/></x:row><x:row r=\"9\" ht=\"50\"/></x:sheetData></x:worksheet>";
        assert_eq!(split_rows(&x[60..x.len() - 28], "x:", 2).unwrap().1, "<x:row r=\"3\" ht=\"40\"><x:c r=\"B3\" s=\"0\"/></x:row><x:row r=\"9\" ht=\"50\"/>");
        assert_eq!(cells_of(x, 1, 3), [(1, vec![(0, 0)]), (2, vec![(1, 0)])]);
        assert_eq!((larger("A1:B4", 6, 3).as_deref(), larger("B2", 6, 0).as_deref()), (Some("A1:C6"), Some("B2:B6")));
        assert_eq!(into("<a><f count=\"1\"/></a>", "f", "<g/>", 2).unwrap(), "<a><f count=\"3\"><g/></f></a>");
        assert_eq!(worked_out_anew("<a><x:calcPr calcId=\"1\" fullCalcOnLoad=\"0\"/></a>").unwrap(), "<a><x:calcPr fullCalcOnLoad=\"1\" calcId=\"1\"/></a>");
        assert_eq!(worked_out_anew("<a><sheets><b/></sheets><c/></a>").unwrap(), "<a><sheets><b/></sheets><calcPr fullCalcOnLoad=\"1\"/><c/></a>");
        let mut seed = 9u32;
        for _ in 0..300 { let mut e = c.clone(); for _ in 0..4 { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); let at = (seed >> 8) as usize % e.len(); e[at] = (seed >> 24) as u8; } let _ = workbook_with(&e, "Data", &j("[[1]]"), true); let _ = workbook_with(&e, "New", &j("[[1]]"), false); first_rows(&e, &Stop::new()); }
    }
    /// A file with these parts changed or added, as Excel would have made it.
    fn with(b: &[u8], new: &[(&str, &str)], change: impl Fn(&str, String) -> String) -> Vec<u8> {
        let z = Zip::open(Source::Bytes(b)).unwrap();
        let mut out = Making::default();
        for p in &z.parts { out.add(&p.name, change(&p.name, z.text(&p.name, &Stop::new()).unwrap()).as_bytes()); }
        for (n, x) in new { out.add(n, x.as_bytes()); }
        out.end()
    }
    fn part(b: &[u8], n: &str) -> Option<String> { Zip::open(Source::Bytes(b)).unwrap().text(n, &Stop::new()) }
    /// What it takes to be one with macros.
    fn with_macros(b: &[u8]) -> Vec<u8> { with(b, &[("xl/vbaProject.bin", "the macros")], |n, x| match n { "[Content_Types].xml" => x.replace(&format!("{TYPES}.sheet.main+xml"), "application/vnd.ms-excel.sheet.macroEnabled.main+xml").replace("</Types>", "<Default Extension=\"bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>"), "xl/_rels/workbook.xml.rels" => x.replace("</Relationships>", "<Relationship Id=\"rId77\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>"), _ => x }) }
    #[test]
    fn nobody_loses_a_sheet_or_a_macro() {
        let dir = crate::pretend::Folder::new();
        let at = |n: &str, b: &[u8]| { let p = dir.0.join(n); std::fs::write(&p, b).unwrap(); p };
        let rows = || Sheets::Rows(j(r#"[["New"],[9]]"#));
        let one = |n: &str| Sheets::One(n.into(), j(r#"[["New"],[9]]"#));
        let each = |n: &[&str]| Sheets::Each(n.iter().map(|n| (n.to_string(), j(r#"[["New"],[9]]"#))).collect());
        let single = workbook(&[("Data".into(), j(r#"[["Old"],[1]]"#))]).unwrap();
        let three = workbook(&[("Jan".into(), j(r#"[["Old"],[1]]"#)), ("Feb".into(), j(r#"[["Old"],[2]]"#)), ("Sums".into(), j(r#"[["=SUM(Jan!A:A)"]]"#))]).unwrap();
        let new = r#"[["New"],[9]]"#;
        // Nothing is there: a new one, but none with macros.
        for what in [rows(), one("Data"), each(&["Jan", "Feb"])] { for append in [false, true] { for over in [false, true] {
            assert_eq!(back(&workbook_at(&dir.0.join("New.xlsx"), &what, append, over).unwrap()).1[0], new);
            assert!(back(&workbook_at(&at("Empty.xlsx", b""), &what, append, over).unwrap()).1[0] == new);
            for p in [dir.0.join("New.xlsm"), at("Empty.xlsm", b"")] { assert!(workbook_at(&p, &what, append, over).unwrap_err().contains(".xlsx")); }
        } } }
        // One sheet: written over as it always was, and rows after those that are there without saying where.
        let p = at("Single.xlsx", &single);
        assert_eq!(back(&workbook_at(&p, &rows(), false, false).unwrap()), (vec!["Sheet1".into()], vec![new.into()]));
        assert_eq!(back(&workbook_at(&p, &rows(), true, false).unwrap()), (vec!["Data".into()], vec![r#"[["Old"],[1],["New"],[9]]"#.into()]));
        assert_eq!(back(&workbook_at(&p, &one("Other"), false, false).unwrap()).0, ["Data", "Other"]);
        // Several: only with `over`, and it is said how else.
        let p = at("Several.xlsx", &three);
        for what in [rows(), each(&["Jan"]), each(&["Jan", "Feb", "Sums"]), each(&["Another"])] {
            let e = workbook_at(&p, &what, false, false).unwrap_err();
            assert!(["Several.xlsx", "3 sheets", "\"Feb\"", "{sheet: ", "append: true}", "{over: true}"].iter().all(|w| e.contains(w)), "{e}");
            assert!(!back(&workbook_at(&p, &what, false, true).unwrap()).0.contains(&"Sums".to_string()) || matches!(&what, Sheets::Each(a) if a.len() == 3));
        }
        assert!(workbook_at(&p, &rows(), true, false).unwrap_err().contains("\"Sums\""), "after which of them");
        // One that is hidden, or only a chart, is one more.
        let hidden = with(&single, &[], |n, x| if n == "xl/workbook.xml" { x.replace("</sheets>", "<sheet name=\"Kept\" sheetId=\"9\" state=\"veryHidden\" r:id=\"rId1\"/></sheets>") } else { x });
        assert!(workbook_at(&at("Hidden.xlsx", &hidden), &rows(), false, false).unwrap_err().contains("\"Kept\""));
        // One sheet by its name: for others only when it is said, and all else stays.
        for (n, book) in [("Several.xlsx", three.clone()), ("Macros.xlsm", with_macros(&three)), ("Macros.xlsx", with_macros(&three))] {
            let p = at(n, &book);
            let e = workbook_at(&p, &one("jan"), false, false).unwrap_err();
            assert!(["already", "{append: true}", "{over: true}"].iter().all(|w| e.contains(w)), "{e}");
            let b = workbook_at(&p, &one("jan"), false, true).unwrap();
            assert_eq!(back(&b), (vec!["Jan".into(), "Feb".into(), "Sums".into()], vec![new.into(), r#"[["Old"],[2]]"#.into(), back(&three).1[2].clone()]), "{n}");
            assert_eq!(part(&b, "xl/vbaProject.bin"), part(&book, "xl/vbaProject.bin"));
            assert_eq!(back(&workbook_at(&p, &one("Jan"), true, false).unwrap()).1[0], r#"[["Old"],[1],["New"],[9]]"#);
            let b = workbook_at(&p, &one("Apr"), false, false).unwrap();
            assert!(back(&b).0 == ["Jan", "Feb", "Sums", "Apr"] && part(&b, "xl/vbaProject.bin") == part(&book, "xl/vbaProject.bin"));
            assert!(workbook_at(&p, &one("Apr"), true, false).unwrap_err().contains("\"Jan\""), "no such sheet to put them after");
            assert_eq!(back(&workbook_at(&p, &each(&["Jan", "Feb"]), true, false).unwrap()).1[1], r#"[["Old"],[2],["New"],[9]]"#);
        }
        // With macros never the whole of it, whatever is said and whatever it is called.
        for n in ["Macros.xlsm", "Macros.xlsx"] { for book in [with_macros(&three), with_macros(&single)] { for what in [rows(), each(&["Jan", "Data"])] { for over in [false, true] {
            let e = workbook_at(&at(n, &book), &what, false, over).unwrap_err();
            assert!(["macros", "{sheet: ", ".xlsx"].iter().all(|w| e.contains(w)), "{e}");
        } } } }
        assert_eq!(back(&workbook_at(&at("Macros.xlsm", &with_macros(&single)), &each(&["A", "B"]), false, false).unwrap()).0, ["Data", "A", "B"], "beside it nothing is lost");
        assert!(workbook_at(&at("NoMacros.xlsm", &single), &rows(), false, true).is_err(), "Excel would not open it under that name");
        // Nobody can see what is in it.
        for (n, b) in [("Locked.xlsx", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 1, 2, 3][..]), ("Half.xlsx", &three[..three.len() / 2])] {
            let p = at(n, b);
            assert!(workbook_at(&p, &rows(), false, false).unwrap_err().contains("{over: true}") && workbook_at(&p, &rows(), true, false).is_err() && workbook_at(&p, &one("Jan"), false, true).is_err());
            assert_eq!(back(&workbook_at(&p, &rows(), false, true).unwrap()).1, [new]);
        }
        assert!(workbook_at(&dir.0, &rows(), false, true).is_err());
        assert!(dir.names().len() > 5 && std::fs::read(dir.0.join("Several.xlsx")).unwrap() == three, "nothing is written here");
    }
    /// What was about the rows that are gone goes with them, and what is about the sheet stays.
    #[test]
    fn a_sheet_with_other_rows() {
        let old = workbook(&[("Jan".into(), j(r#"[["Day","Sum","What"],["2026-01-01",1.5,"=B2*2"],["2026-01-02",2,"=B3*2"],["2026-01-03",3,"=B4*2"]]"#)), ("Sums".into(), j(r#"[["=SUM(Jan!B:B)"]]"#))]).unwrap();
        let chain = "<calcChain xmlns=\"m\"><c r=\"C2\" i=\"1\"/><c r=\"C3\"/><c r=\"A1\" i=\"2\"/></calcChain>";
        let old = with(&old, &[("xl/calcChain.xml", chain)], |n, x| match n {
            "xl/worksheets/sheet1.xml" => x.replace("</sheetData>", "</sheetData><sheetProtection sheet=\"0\"/><mergeCells count=\"1\"><mergeCell ref=\"A2:B2\"/></mergeCells><dataValidations count=\"0\"/><hyperlinks><hyperlink ref=\"A2\" display=\"x\"/></hyperlinks>"),
            "xl/worksheets/sheet2.xml" => x.replace("</f></c>", "</f><v>6.5</v></c>"),
            "[Content_Types].xml" => x.replace("</Types>", &format!("<Override PartName=\"/xl/calcChain.xml\" ContentType=\"{TYPES}.calcChain+xml\"/></Types>")),
            "xl/_rels/workbook.xml.rels" => x.replace("</Relationships>", &format!("<Relationship Id=\"rId88\" Type=\"{RELS}/calcChain\" Target=\"calcChain.xml\"/></Relationships>")),
            _ => x,
        });
        let change = |rows: &str| super::change(&old, "Jan", &j(rows), How::Over).unwrap();
        let b = change(r#"[["Day","Sum"],["2026-02-01",7],["2026-02-02",8],["2026-02-03",9],["2026-02-04",10],["2026-02-05","=SUM(B2:B5)"]]"#);
        assert_eq!(back(&b).1[0], r#"[["Day","Sum"],["2026-02-01",7],["2026-02-02",8],["2026-02-03",9],["2026-02-04",10],["2026-02-05","=SUM(B2:B5)"]]"#);
        let x = part(&b, "xl/worksheets/sheet1.xml").unwrap();
        assert!(!x.contains("mergeCell") && !x.contains("hyperlink") && x.contains("<sheetProtection") && x.contains("<dataValidations") && x.contains("ySplit") && x.contains("<dimension ref=\"A1:B6\"/>"), "{x}");
        assert!(part(&b, "xl/calcChain.xml").is_none() && !part(&b, "[Content_Types].xml").unwrap().contains("calcChain") && !part(&b, "xl/_rels/workbook.xml.rels").unwrap().contains("calcChain"));
        assert!(part(&b, "xl/_rels/workbook.xml.rels").unwrap().contains("styles.xml") && part(&b, "[Content_Types].xml").unwrap().matches("<Override").count() == 4);
        // An answer that was worked out from the old rows is no answer any more.
        assert!(!part(&b, "xl/worksheets/sheet2.xml").unwrap().contains("<v>") && part(&b, "xl/worksheets/sheet2.xml").unwrap().contains("SUM(Jan!B:B)") && part(&b, "xl/workbook.xml").unwrap().contains("fullCalcOnLoad=\"1\""));
        // The head is as the old one was, and a new day looks as those before it.
        assert!(x.contains("<c r=\"A1\" s=\"1\"") && x.contains("<c r=\"A2\" s=\"2\"") && x.contains("<c r=\"A6\" s=\"2\""), "{x}");
        // Fewer rows, or none.
        assert_eq!(back(&change(r#"[["Only"]]"#)).1[0], r#"[["Only"]]"#);
        let b = change("[]");
        assert!(back(&b).1[0] == "[]" && part(&b, "xl/worksheets/sheet1.xml").unwrap().contains("<dimension ref=\"A1\"/>"));
        // What hangs on the rows themselves is not broken in silence.
        for (kind, said) in [("table", "a table"), ("pivotTable", "pivot table"), ("queryTable", "fetched")] {
            let hung = with(&old, &[("xl/worksheets/_rels/sheet1.xml.rels", &format!("<Relationships><Relationship Id=\"rId1\" Type=\"{RELS}/{kind}\" Target=\"../t.xml\"/></Relationships>"))], |_, x| x);
            let e = super::change(&hung, "Jan", &j("[[1]]"), How::Over).unwrap_err();
            assert!(e.contains(said) && e.contains("Jan"), "{e}");
            assert!(super::change(&hung, "Sums", &j("[[1]]"), How::Over).is_ok());
        }
        // The ways of writing the same: each closed by an end of its own.
        assert_eq!(unlisted("<a><o n=\"1\"></o><o n=\"2\"/><o n=\"3\"></o></a>", "o", |t| t.raw("n") != Some("2")).unwrap(), "<a><o n=\"2\"/></a>");
        assert_eq!(without("<a><b c=\"1\"><d/></b><e/></a>", "b").unwrap(), "<a><e/></a>");
        assert_eq!(without("<a><x:b/><e/></a>", "b").unwrap(), "<a><e/></a>");
        let mut seed = 9u32;
        for _ in 0..300 { let mut e = old.clone(); for _ in 0..4 { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); let at = (seed >> 8) as usize % e.len(); e[at] = (seed >> 24) as u8; } let _ = super::change(&e, "Jan", &j("[[1]]"), How::Over); }
    }
    #[test]
    fn dates() {
        for (t, v) in [("2026-12-30", Some(46_386.0)), ("1900-01-01", Some(1.0)), ("1900-03-01", Some(61.0)), ("12:00:00", Some(0.5)), ("2026-12-30T12:00", Some(46_386.5)), ("2026-12-30 12:00:00.000", Some(46_386.5)), ("2026-13-01", None), ("2026-12-30x", None), ("2026-12-30T25:00", None), ("1234-56-78", None), ("å026-12-30", None), ("12:00:0å", None), ("20260-1-30", None)] { assert_eq!(when(t).map(|w| w.0), v, "{t}"); }
        assert!(when("2026-12-30T09:15:00.000Z").is_some());
    }
}
