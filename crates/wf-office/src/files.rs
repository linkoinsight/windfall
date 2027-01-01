//! What kind of file it is, by what is in it and not by its name, and who reads it.
use crate::old::{MARK, Old};
use crate::pdf::Pdf;
use crate::sheet::{self, Book, Rows};
use crate::text::{Out, any};
use crate::zip::{Source, Zip};
use crate::{biff, docs, html, mail, page, reader, rtf};
use std::fs::File;
use std::path::Path;
use std::time::Duration;
use wf_base::stop::Stop;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::WaitForMultipleObjects;

/// Larger ones are not taken into memory whole.
const LARGEST: u64 = 512 << 20;
/// A file on a disk that has to wake up, or somewhere on the network.
const LONGEST: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Zip, Old, Pdf, Rich, Page, Mail, Text, /** There are no words in it, and what it is. */ Other(&'static str), Unknown }

fn starts(b: &[u8], with: &[u8]) -> bool { b.get(..with.len()).is_some_and(|s| s.eq_ignore_ascii_case(with)) }
/// By the first few thousand bytes.
pub fn kind(head: &[u8]) -> Kind {
    let bare = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head).trim_ascii_start();
    match head {
        b if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") => return Kind::Zip,
        b if b.starts_with(MARK) => return Kind::Old,
        b if b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") => return Kind::Pdf,
        _ => {}
    }
    const PICTURE: &str = "a picture. Look at it with picture(path)";
    const SOUND: &str = "sound or a film";
    const PACKED: &str = "packed. It has to be unpacked first";
    for (at, mark, what) in [(0, &b"\x89PNG"[..], PICTURE), (0, b"\xFF\xD8\xFF", PICTURE), (0, b"GIF8", PICTURE), (0, b"BM", PICTURE), (0, b"II*\0", PICTURE), (0, b"MM\0*", PICTURE), (8, b"WEBP", PICTURE), (8, b"ftyphei", PICTURE), (4, b"ftyphei", PICTURE), (4, b"ftypmif1", PICTURE), (4, b"ftypavif", PICTURE), (0, b"\0\0\x01\0", PICTURE), (4, b"ftyp", SOUND), (0, b"ID3", SOUND), (0, b"\xFF\xFB", SOUND), (0, b"OggS", SOUND), (0, b"fLaC", SOUND), (8, b"WAVE", SOUND), (8, b"AVI ", SOUND), (0, b"\x1A\x45\xDF\xA3", SOUND), (0, b"7z\xBC\xAF", PACKED), (0, b"Rar!", PACKED), (0, b"\x1F\x8B", PACKED), (0, b"MSCF", PACKED), (0, b"MZ", "a program"), (0, b"SQLite format 3\0", "a database"), (4, b"Standard Jet DB", "an Access database"), (4, b"Standard ACE DB", "an Access database")] {
        // Two letters alone may begin a text too.
        if head.get(at..at + mark.len()) == Some(mark) && (mark.len() > 2 || head.iter().take(512).any(|c| *c == 0)) { return Kind::Other(what); }
    }
    if starts(bare, b"{\\rtf") { return Kind::Rich; }
    if mail::is_mail(head) { return Kind::Mail; }
    if ["<!doctype html", "<html", "<head", "<body", "<table", "<meta "].iter().any(|t| starts(bare, t.as_bytes())) || starts(bare, b"<!--") && bare.windows(5).any(|w| w.eq_ignore_ascii_case(b"<html")) || starts(bare, b"<?xml") && bare.windows(5).any(|w| w.eq_ignore_ascii_case(b"<html")) { return Kind::Page; }
    // Words have hardly any signs that nobody can see. In two bytes for each letter one of them is nought.
    let odd = head.iter().filter(|c| **c < 9 || (14..32).contains(*c) && **c != 27).count();
    let even = |from: usize| head.iter().skip(from).step_by(2).filter(|c| **c == 0).count() * 10 > head.len();
    if odd * 200 <= head.len() || head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) || even(0) != even(1) { Kind::Text } else { Kind::Unknown }
}

const BROKE: &str = "The file could not be read.";
/// Does it beside, so that a stop is heard also while a disk or the network does not answer.
pub fn apart<T: Send + 'static>(stop: &Stop, f: impl FnOnce(&Stop) -> Result<T, String> + Send + 'static) -> Result<T, String> { apart_for(stop, LONGEST, f) }
pub fn apart_for<T: Send + 'static>(stop: &Stop, most: Duration, f: impl FnOnce(&Stop) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    if stop.is_set() { return Err(crate::busy::STOPPED.into()); }
    let (tx, rx) = std::sync::mpsc::channel();
    // Its own stop, so that it ends also when it was given up on.
    let (done, own) = (Stop::new(), Stop::new());
    let (there, its) = (done.clone(), own.clone());
    std::thread::Builder::new().name("office-read".into()).stack_size(8 << 20).spawn(move || { let r = f(&its); let _ = tx.send(r); there.set(); }).map_err(|e| e.to_string())?;
    let r = unsafe { WaitForMultipleObjects(&[done.event(), stop.event()], false, most.as_millis() as u32) };
    own.set();
    if stop.is_set() { return Err(crate::busy::STOPPED.into()); }
    if r != WAIT_OBJECT_0 { return Err(format!("The file did not answer for {} seconds.", most.as_secs())); }
    rx.try_recv().map_err(|_| BROKE.to_string())?
}

fn name(path: &Path) -> String { path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned() }
fn open(path: &Path) -> Result<Source<'static>, String> {
    let f = File::open(path).map_err(|e| match e.raw_os_error() {
        _ if path.is_dir() => format!("{} is a folder.", path.display()),
        Some(2 | 3) => format!("There is no file {}.", path.display()),
        Some(5) => format!("Windows does not let you read {}.", path.display()),
        Some(32 | 33) => format!("Another program has {} open and keeps others from reading it.", name(path)),
        _ => format!("{} cannot be read: {e}", path.display()),
    })?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    Ok(Source::File(f, len))
}
fn whole(s: &Source, path: &Path) -> Result<Vec<u8>, String> { if s.len() > LARGEST { Err(format!("{} is too large to be read whole: {} MB.", name(path), s.len() >> 20)) } else { Ok(s.get(0, s.len() as usize).into_owned()) } }
fn locked(path: &Path) -> String { format!("{} is locked with a password.", name(path)) }

/// What a zip is, when it is a document.
enum Doc { Word(String), Book(String), Slides(String), /** Of OpenDocument, by the last word of its kind. */ Open(String), Ebook, None }
fn doc(z: &Zip, stop: &Stop) -> (Doc, String) {
    if let Some(m) = z.text("mimetype", stop) {
        let m = m.trim();
        if m == "application/epub+zip" { return (Doc::Ebook, m.into()); }
        if let Some(k) = m.strip_prefix("application/vnd.oasis.opendocument.") { return (Doc::Open(k.trim_end_matches("-template").into()), m.into()); }
    }
    if z.has("META-INF/container.xml") { return (Doc::Ebook, String::new()); }
    let Some((main, kind)) = docs::main_part(z, stop) else { return (Doc::None, String::new()) };
    let is = |w: &[&str]| w.iter().any(|w| kind.contains(w));
    (if is(&["wordprocessingml", "ms-word", "word/"]) { Doc::Word(main) } else if is(&["spreadsheetml", "ms-excel", "xl/"]) { Doc::Book(main) } else if is(&["presentationml", "ms-powerpoint", "ppt/"]) { Doc::Slides(main) } else { Doc::None }, kind)
}
fn old_kind(o: &Old) -> Option<&'static str> { [("WordDocument", "doc"), ("Workbook", "xls"), ("Book", "xls"), ("PowerPoint Document", "ppt"), ("__properties_version1.0", "msg"), ("EncryptedPackage", "")].into_iter().find(|(n, _)| o.find(0, n).is_some()).map(|k| k.1) }

/// The ending a document should have, for a copy of it that has none.
pub fn ending_of(path: &Path) -> Option<&'static str> {
    let (s, stop) = (open(path).ok()?, Stop::new());
    let head = s.get(0, 4096).into_owned();
    Some(match kind(&head) {
        Kind::Zip => {
            let z = Zip::open(s)?;
            let (d, k) = doc(&z, &stop);
            let is = |w: &str| k.contains(w);
            match d {
                Doc::Word(_) => match (is("template"), is("macroEnabled")) { (true, true) => "dotm", (true, false) => "dotx", (false, true) => "docm", _ => "docx" },
                Doc::Book(_) => if is("binary") { "xlsb" } else { match (is("template"), is("macroEnabled")) { (true, true) => "xltm", (true, false) => "xltx", (false, true) => "xlsm", _ => "xlsx" } },
                Doc::Slides(_) => if is("slideshow") { "ppsx" } else { match (is("template"), is("macroEnabled")) { (true, true) => "potm", (true, false) => "potx", (false, true) => "pptm", _ => "pptx" } },
                Doc::Open(k) => match k.as_str() { "text" => "odt", "spreadsheet" => "ods", "presentation" => "odp", _ => return None },
                Doc::Ebook => "epub", Doc::None => return None,
            }
        }
        Kind::Old => old_kind(&Old::open(&whole(&s, path).ok()?)?).filter(|k| !k.is_empty())?,
        Kind::Pdf => "pdf", Kind::Rich => "rtf", _ => return None,
    })
}

pub fn text_of(path: &Path, most: usize, stop: &Stop) -> Result<String, String> { let path = path.to_path_buf(); apart(stop, move |stop| read(&path, most, stop)) }
fn read(path: &Path, most: usize, stop: &Stop) -> Result<String, String> {
    let s = open(path)?;
    let mut out = Out::new(most.max(1), stop);
    let head = s.get(0, 8192).into_owned();
    if head.is_empty() { return Ok(String::new()); }
    // Somebody else's reader, by the ending it should have.
    let other = |ending: &str| reader::ask(path, ending, most, stop);
    let own = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match kind(&head) {
        Kind::Zip => {
            let z = Zip::open(s).ok_or_else(|| format!("{} is broken: the list of what is in it is missing.", name(path)))?;
            match doc(&z, stop) {
                (Doc::Word(m), _) => docs::word(&z, &m, &mut out), (Doc::Slides(m), _) => docs::slides(&z, &m, &mut out),
                (Doc::Book(m), k) => if k.contains("binary") { cells(&biff::Book::new(&z, &m, stop).ok_or("The workbook is broken and cannot be read.")?, &mut out)?; } else { Book::open(&z, &m, stop).ok_or("The workbook is broken and cannot be read.")?.text(&mut out) },
                (Doc::Open(k), _) => {
                    if z.text("META-INF/manifest.xml", stop).is_some_and(|m| m.contains("encryption-data")) { return Err(locked(path)); }
                    let x = z.text("content.xml", stop).ok_or("The document is broken: its text is missing.")?;
                    if k == "spreadsheet" { let mut last = String::new(); sheet::open_document(&x, stop, &mut |name, _, row| { if name != last { last = name.into(); out.fresh(); out.line(); out.add(&format!("## {name}\n")); } sheet::line(row, &mut out); !out.is_full() }); } else { docs::open_document(&x, &mut out); }
                }
                (Doc::Ebook, _) => docs::book(&z, &mut out).ok_or("The book is broken: its list of pages is missing.")?,
                (Doc::None, _) => { out.add(&format!("A zip with {} files:\n", z.parts.len())); for p in &z.parts { out.add(&p.name); out.line(); if out.is_full() { break; } } }
            }
        }
        Kind::Old => {
            let b = whole(&s, path)?;
            let o = Old::open(&b);
            match o.as_ref().and_then(old_kind) { Some("") => return Err(locked(path)), Some("msg") => if let Some(o) = &o { mail::outlook(o, &mut out); }, Some("xls") => cells(&old_book(o.as_ref(), path)?, &mut out)?, k => {
                if o.as_ref().is_some_and(Old::is_locked) { return Err(locked(path)); }
                let t = other(k.unwrap_or(&own))?;
                return if t.trim().is_empty() { Err(format!("Windows finds no text in {}. It may hold only pictures, or be broken.", name(path))) } else { Ok(t) };
            } }
        }
        Kind::Pdf => {
            let b = whole(&s, path)?;
            let seen = match Pdf::open(&b, stop) { Ok(p) => page::text(&p, &mut out), Err(e) if e.contains("password") => return Err(locked(path)), Err(_) => page::Seen { pages: 0, unknown: 0 } };
            if stop.is_set() { return Err(crate::busy::STOPPED.into()); }
            let t = out.end();
            // Hardly any letter that can be told: then Windows has a try.
            if t.trim().is_empty() || seen.unknown > 25 {
                match other("pdf") { Ok(o) if o.trim().chars().count() > t.trim().chars().count() / 2 => return Ok(o), Err(e) if e == crate::busy::STOPPED => return Err(e), _ => {} }
                if t.trim().is_empty() { return Err(if seen.pages > 0 { format!("There is no text in {}: its {} pages are pictures, as a scanner makes them. They have to be looked at.", name(path), seen.pages) } else { format!("{} is broken and cannot be read.", name(path)) }); }
            }
            return Ok(t);
        }
        Kind::Rich => rtf::text(&whole(&s, path)?, &mut out),
        Kind::Page => html::text(&html::decoded(&whole(&s, path)?), &mut out),
        Kind::Mail => mail::mail(&whole(&s, path)?, &mut out),
        Kind::Text => {
            // No more of it than can be used: no letter takes more than four bytes.
            let b = s.get(0, (s.len().min(LARGEST) as usize).min(most.saturating_mul(4).saturating_add(8192)));
            let t = any(&b);
            return Ok(match t.char_indices().nth(most) { Some((end, _)) => { let end = t[..end].char_indices().next_back().map_or(0, |c| c.0); format!("{}…", &t[..end]) } None => t });
        }
        Kind::Other(what) => return Err(format!("There is no text in {}: it is {what}.", name(path))),
        Kind::Unknown => return match other(&own) { Err(e) if e == crate::busy::STOPPED => Err(e), Ok(t) if !t.trim().is_empty() => Ok(t), _ => Err(format!("Nobody here knows how to read {}.", name(path))) },
    }
    if stop.is_set() { return Err(crate::busy::STOPPED.into()); }
    Ok(out.end())
}

fn old_book(o: Option<&Old>, path: &Path) -> Result<biff::Book, String> {
    let b = o.and_then(|o| Some(o.read(o.find(0, "Workbook").or_else(|| o.find(0, "Book"))?))).unwrap_or_default();
    biff::Book::old(&b).map_err(|_| locked(path))
}
fn cells(b: &biff::Book, out: &mut Out) -> Result<(), String> {
    for (i, (n, hidden, _)) in b.sheets.iter().enumerate() {
        if out.is_full() { break; }
        out.fresh(); out.line();
        out.add(&format!("## {n}{}\n", if *hidden { " (hidden)" } else { "" }));
        for r in b.table(i, out.stop)? { if !r.is_empty() { sheet::line(&r, out); } if out.is_full() { break; } }
    }
    Ok(())
}
/// Which sheet is meant: the one of that name in any letters, else the first that is shown.
fn which(names: &[String], hidden: impl Fn(usize) -> bool, sheet: Option<&str>) -> Result<usize, String> {
    match sheet {
        Some(n) => names.iter().position(|s| s == n).or_else(|| names.iter().position(|s| s.to_lowercase() == n.trim().to_lowercase())).ok_or_else(|| sheet::no_sheet(n, names)),
        None => (0..names.len()).find(|i| !hidden(*i)).or((!names.is_empty()).then_some(0)).ok_or_else(|| "There is no sheet with cells in it.".into()),
    }
}
fn of_biff(b: &biff::Book, sheet: Option<&str>, stop: &Stop) -> Result<(Vec<String>, Rows), String> {
    let names: Vec<String> = b.sheets.iter().map(|s| s.0.clone()).collect();
    let i = which(&names, |i| b.sheets[i].1, sheet)?;
    b.table(i, stop).map(|t| (names, t))
}

pub fn table_of(path: &Path, sheet: Option<&str>, stop: &Stop) -> Result<(Vec<String>, Rows), String> { let (path, sheet) = (path.to_path_buf(), sheet.map(str::to_string)); apart(stop, move |stop| rows(&path, sheet.as_deref(), stop)) }
fn rows(path: &Path, sheet: Option<&str>, stop: &Stop) -> Result<(Vec<String>, Rows), String> {
    let s = open(path)?;
    let head = s.get(0, 8192).into_owned();
    let only = |rows: Rows| { let n = path.file_stem().unwrap_or_default().to_string_lossy().into_owned(); match sheet { Some(s) if s.to_lowercase() != n.to_lowercase() => Err(sheet::no_sheet(s, &[n])), _ => Ok((vec![n], rows)) } };
    let none = |what: &str| Err(format!("There is no table in {} that can be read this way: it is {what}. Read it as text.", name(path)));
    match kind(&head) {
        Kind::Zip => {
            let z = Zip::open(s).ok_or_else(|| format!("{} is broken: the list of what is in it is missing.", name(path)))?;
            match doc(&z, stop) {
                (Doc::Book(m), k) if k.contains("binary") => of_biff(&biff::Book::new(&z, &m, stop).ok_or("The workbook is broken and cannot be read.")?, sheet, stop),
                (Doc::Book(m), _) => {
                    let b = Book::open(&z, &m, stop).ok_or("The workbook is broken and cannot be read.")?;
                    let names: Vec<String> = b.sheets.iter().map(|s| s.name.clone()).collect();
                    let i = which(&names, |i| b.sheets[i].is_hidden, sheet)?;
                    b.table(&b.sheets[i].part).map(|t| (names, t))
                }
                (Doc::Open(k), _) if k == "spreadsheet" => { if z.text("META-INF/manifest.xml", stop).is_some_and(|m| m.contains("encryption-data")) { return Err(locked(path)); } sheet::of_open_document(&z.text("content.xml", stop).ok_or("The workbook is broken: its cells are missing.")?, sheet, stop) }
                _ => none("a document"),
            }
        }
        Kind::Old => { let b = whole(&s, path)?; let o = Old::open(&b); match o.as_ref().and_then(old_kind) { Some("xls") => of_biff(&old_book(o.as_ref(), path)?, sheet, stop), Some("") => Err(locked(path)), _ => none("a document of the old kind") } }
        // Many systems call a web page with a table in it a workbook.
        Kind::Page => {
            let page = html::decoded(&whole(&s, path)?);
            let mut out = Out::new(usize::MAX, stop);
            html::text(&page, &mut out);
            let t: String = out.end().lines().filter(|l| l.contains('\t')).map(|l| l.split('\t').map(|c| format!("\"{}\"", c.trim().replace('"', "\"\""))).collect::<Vec<_>>().join("\t") + "\n").collect();
            if t.is_empty() { return none("a web page without one"); }
            only(sheet::separated(&t, stop)?)
        }
        Kind::Text => only(sheet::separated(&any(&whole(&s, path)?), stop)?),
        Kind::Other(what) => none(what), Kind::Pdf => none("a PDF"), Kind::Rich => none("rich text"), Kind::Mail => none("a mail"), Kind::Unknown => none("of a kind nobody here knows"),
    }
}

/// Used by those who only have the bytes.
#[cfg(test)]
pub fn first_rows(b: &[u8], stop: &Stop) -> Option<(Vec<String>, Vec<Rows>)> {
    let z = Zip::open(Source::Bytes(b))?;
    let (Doc::Book(m), _) = doc(&z, stop) else { return None };
    let b = Book::open(&z, &m, stop)?;
    let all: Vec<Vec<Vec<wf_base::json::Json>>> = b.sheets.iter().filter_map(|s| b.table(&s.part).ok()).collect();
    Some((b.sheets.iter().map(|s| s.name.clone()).collect(), all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use wf_base::json::Json;
    use crate::docs::tests::{a_word, zipped};
    use std::time::Instant;
    fn there(name: &str, b: &[u8]) -> PathBuf { let d = std::env::temp_dir().join(format!("wf-office-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let p = d.join(name); std::fs::write(&p, b).unwrap(); p }
    #[test]
    fn known_by_what_is_in_them() {
        let s = Stop::new();
        for (name, b, want) in [
            ("a word without an ending", a_word(), Ok("# Headä")), ("b.txt", "Smörgås\nå".into(), Ok("Smörgås\nå")), ("c.xyz", b"\xFF\xFEh\0i\0".to_vec(), Ok("hi")), ("d.docx", br"{\rtf1 hi\par there}".to_vec(), Ok("hi\nthere")),
            ("e", b"<!DOCTYPE html><p>x</p>".to_vec(), Ok("x")), ("f.eml", b"From: a@example.com\r\nTo: b@example.com\r\nSubject: s\r\n\r\nhello".to_vec(), Ok("From: a@example.com\nTo: b@example.com\nSubject: s\n\nhello")), ("g", Vec::new(), Ok("")),
            ("h.zip", zipped(&[("x/y.txt", "1"), ("z", "2")]), Ok("A zip with 2 files:\nx/y.txt\nz")), ("i.docx", b"\x89PNG\r\n\x1a\n\0\0".to_vec(), Err("a picture")), ("j", b"MZ\x90\0\x03".to_vec(), Err("a program")), ("k", b"MZ is how it begins".to_vec(), Ok("MZ is how")), ("l.docx", b"PK\x03\x04 and no more".to_vec(), Err("broken")),
            ("m.pdf", crate::page::tests::made(&["<</Type/Catalog/Pages 2 0 R>>", "<</Kids[3 0 R]>>", "<</Type/Page/Contents 5 0 R/Resources<</Font<</F 4 0 R>>>>>>", "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>", "<<>>|BT /F 12 Tf 9 9 Td (In a PDF) Tj ET"]), Ok("In a PDF")),
            ("n.docx", crate::old::made(&[("EncryptedPackage", vec![1; 5000])]), Err("password")), ("o.msg", crate::old::made(&[("__properties_version1.0", vec![0; 64]), ("__substg1.0_0037001E", b"Hello".to_vec())]), Ok("Subject: Hello")),
        ] {
            let p = there(name, &b);
            match (text_of(&p, 1000, &s), want) { (Ok(t), Ok(w)) => assert!(t.starts_with(w), "{name}: {t:?}"), (Err(e), Err(w)) => assert!(e.contains(w) && e.contains(name), "{name}: {e}"), (r, _) => panic!("{name}: {r:?}") }
        }
        assert_eq!((ending_of(&there("p", &a_word())), ending_of(&there("q", b"x"))), (Some("docx"), None));
        assert_eq!(text_of(&there("r", "åäö".repeat(5000).as_bytes()), 4, &s).unwrap(), "åäö…");
        assert!(text_of(Path::new("C:/not/there"), 9, &s).unwrap_err().contains("no file") && text_of(&std::env::temp_dir(), 9, &s).unwrap_err().contains("folder"));
        let t = there("s.xls", b"<html><table><tr><th>A<th>B</tr><tr><td>1<td>x \"y\"</tr></table>");
        assert_eq!(table_of(&t, None, &s).unwrap(), (vec!["s".into()], vec![vec!["A".into(), "B".into()], vec![Json::Int(1), "x \"y\"".into()]]));
        assert!(table_of(&there("t.csv", b"a;b\n1,5;2\n"), Some("other"), &s).unwrap_err().contains("\"t\""));
        assert!(table_of(&there("u.docx", &a_word()), None, &s).is_err());
        s.set();
        assert_eq!(text_of(&t, 9, &s), Err(crate::busy::STOPPED.into()));
        let _ = std::fs::remove_dir_all(t.parent().unwrap());
    }
    /// Real files with a few bytes changed, taken away or doubled, over and over: with WF_OFFICE_FOLDER set, WF_OFFICE_SECONDS for each of them.
    #[test]
    fn changed_here_and_there() {
        let (Some(folder), s) = (std::env::var_os("WF_OFFICE_FOLDER"), Stop::new()) else { return };
        let seconds = std::env::var("WF_OFFICE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
        // Others every time. One that breaks something is told with its number.
        let mut r = std::env::var("WF_OFFICE_SEED").ok().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()).unwrap_or(wf_base::time::now().to_bits() | 1);
        let row = [vec![Json::Int(1), "2026-12-30".into(), "=SUM(A1:A2)".into(), "x".into()]];
        for f in std::fs::read_dir(folder).unwrap().flatten().map(|f| f.path()).filter(|f| f.is_file()) {
            let b = std::fs::read(&f).unwrap();
            let z = Zip::open(Source::Bytes(&b));
            let (at, mut n, mut most) = (Instant::now(), 0, (Duration::ZERO, 0));
            while at.elapsed() < Duration::from_secs(seconds) {
                let seed = r;
                let mut next = |of: usize| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r >> 11) as usize % of.max(1) };
                let change = |b: &mut Vec<u8>, next: &mut dyn FnMut(usize) -> usize| for _ in 0..1 + next(6) {
                    let i = next(b.len());
                    let end = (i + 1 + next(40)).min(b.len());
                    match next(8) {
                        0 | 1 => if let Some(c) = b.get_mut(i) { *c = next(256) as u8; }, 2 => if let Some(c) = b.get_mut(i) { *c = [0, 1, 0x7F, 0x80, 0xFF, b'<', b'>', b'"', b'9', b'(', b'{', b'-'][next(12)]; },
                        3 => { b.drain(i..end); } 4 => { let part = b[i..end].to_vec(); b.splice(i..i, part); } 5 => b.truncate(i.max(8)),
                        6 => { b.splice(i..i, *b"99999999999999999999"); } _ => { let to = next(b.len()); let part = b[i..end].to_vec(); b.splice(to..to, part); }
                    }
                };
                let mut c = b.clone();
                match &z {
                    Some(z) if next(5) > 0 && !z.parts.is_empty() => {
                        let (mut m, k) = (crate::zip::Making::default(), next(z.parts.len()));
                        for (i, p) in z.parts.iter().enumerate() { if i == k { let mut x = z.read(&p.name, &s).unwrap(); change(&mut x, &mut next); m.add(&p.name, &x); } else { m.copy(z, p); } }
                        c = m.end();
                    }
                    _ => change(&mut c, &mut next),
                }
                // Its ending is one that nobody here reads: Windows' own readers are not what is tried.
                let p = there("changed.wf", &c);
                let one = Instant::now();
                let table = table_of(&p, None, &s);
                let names = table.as_ref().map(|t| t.0.clone()).unwrap_or_default();
                for e in [text_of(&p, 100_000, &s).err(), table.err()].into_iter().flatten() { assert!(e != BROKE, "{} with {seed:#x}", f.display()); }
                let more = std::panic::catch_unwind(|| { ending_of(&p); if c.starts_with(b"PK") { let _ = crate::book::workbook_with(&c, "New", &row, false); if let Some(n) = names.first() { let _ = crate::book::workbook_with(&c, n, &row, true); } } });
                assert!(more.is_ok(), "{} with {seed:#x}", f.display());
                n += 1;
                if one.elapsed() > most.0 { most = (one.elapsed(), seed); }
            }
            eprintln!("{:<16} {n} times, {:?} at most ({:#x})", f.file_name().unwrap().to_string_lossy(), most.0, most.1);
        }
        let p = there("changed.wf", b""); let _ = (std::fs::remove_file(&p), std::fs::remove_dir(p.parent().unwrap()));
    }
    #[test]
    fn those_that_grow() {
        // A few kilobytes that unpack to hundreds of millions: as text, as cells, and one in the other.
        let s = Stop::new();
        let at = Instant::now();
        let long = "<w:p><w:r><w:t>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</w:t></w:r></w:p>".repeat(3_000_000);
        let p = there("bomb.docx", &zipped(&[("word/document.xml", &long)]));
        drop(long);
        eprintln!("made {:?}, {} KB", at.elapsed(), std::fs::metadata(&p).unwrap().len() / 1024);
        let at = Instant::now();
        assert_eq!(text_of(&p, 1000, &s).unwrap().chars().count(), 1000);
        eprintln!("a bomb: {:?}", at.elapsed());
        let rows = format!("<worksheet><sheetData>{}</sheetData></worksheet>", "<row><c><v>1</v></c><c r=\"XFD1\"><v>1</v></c></row>".repeat(100_000));
        let b = there("bomb.xlsx", &zipped(&[("xl/workbook.xml", "<workbook><sheets><sheet name=\"a\" r:id=\"r1\"/></sheets></workbook>"), ("xl/_rels/workbook.xml.rels", "<Relationships><Relationship Id=\"r1\" Type=\"/worksheet\" Target=\"worksheets/a.xml\"/></Relationships>"), ("xl/worksheets/a.xml", &rows)]));
        let at = Instant::now();
        assert!(table_of(&b, None, &s).unwrap_err().contains("million"));
        eprintln!("cells far apart: {:?}", at.elapsed());
        // A stop while it is at it.
        let (t, at) = (s.clone(), Instant::now());
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(20)); t.set(); });
        let r = text_of(&p, usize::MAX, &s);
        eprintln!("stopped after {:?}", at.elapsed());
        assert!(r.is_err() && at.elapsed() < Duration::from_millis(400), "{:?}", r.map(|t| t.len()));
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
