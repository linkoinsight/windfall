//! Where Windfall keeps what is the person's, and files that are either the old one or the new one, never half of it.
use crate::json::Json;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The folder of settings, routines, memory and the rest. `WINDFALL_HOME` gives a trial its own, so that it never touches the real one.
pub fn home() -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| { let p = std::env::var_os("WINDFALL_HOME").filter(|v| !v.is_empty()).map_or_else(|| of_the_store().unwrap_or_else(|| local().join("Windfall")), PathBuf::from); let _ = std::fs::create_dir_all(&p); p })
}
/// What the Store has installed keeps its things with its package, as 0.17 from there does: they go when it goes. Another app from the Store that has started us
/// is told by its name, and is not us.
fn of_the_store() -> Option<PathBuf> {
    let (mut n, mut b) = (256u32, [0u16; 256]);
    // SAFETY: it is told how many letters there is room for, and writes none when the name would not fit.
    let is = unsafe { windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName(&mut n, Some(windows::core::PWSTR(b.as_mut_ptr()))) }.0 == 0;
    let family = crate::text::from_wide(&b);
    (is && family.starts_with("UseWindfall.Windfall_")).then(|| local().join("Packages").join(family).join("LocalCache").join("Windfall"))
}
/// `%LOCALAPPDATA%`
pub fn local() -> PathBuf { std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from) }
/// Goes after every name that two Windfalls on one computer must not share: the pipe, the mutex, the registry entries. Empty for the real one.
pub fn trial() -> &'static str { static NAME: OnceLock<String> = OnceLock::new(); NAME.get_or_init(|| std::env::var("WINDFALL_TRIAL").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).collect()) }

/// Writes beside and moves into place. The folder is made when it is not there.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".{}.tmp", std::process::id()));
    let beside = PathBuf::from(beside);
    let done = (|| { let mut f = std::fs::File::create(&beside)?; f.write_all(bytes)?; f.sync_all()?; drop(f); swap(&beside, path) })();
    if done.is_err() { let _ = std::fs::remove_file(&beside); }
    done
}
/// Somebody who reads the old one for a moment (a virus scanner, a backup) holds it. That passes.
fn swap(from: &Path, to: &Path) -> io::Result<()> {
    for wait in [5, 20, 60, 150] { match std::fs::rename(from, to) { Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(wait)), r => return r } }
    std::fs::rename(from, to)
}

/// A text file in whatever way it was written: UTF-8 with or without a mark, UTF-16, or the old code page of the country.
pub fn text_of(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()),
        b => match std::str::from_utf8(b) { Ok(s) => s.into(), Err(_) => crate::place::from_code_page(b) },
    }
}
pub fn read_text(path: &Path) -> io::Result<String> { std::fs::read(path).map(|b| text_of(&b)) }

/// A file of settings or facts. `Err` says that it is there and cannot be read: then nothing may be written over it.
pub fn read_json(path: &Path) -> Result<Option<Json>, String> { json_of(std::fs::read(path)) }
/// The same, and one that another program holds for a moment (a virus scanner, a backup) is tried again for up to so long.
pub fn read_json_within(path: &Path, most: Duration) -> Result<Option<Json>, String> {
    let from = Instant::now();
    loop { match std::fs::read(path) { Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) && from.elapsed() < most => std::thread::sleep(Duration::from_millis(20)), r => return json_of(r) } }
}
pub(crate) fn json_of(read: io::Result<Vec<u8>>) -> Result<Option<Json>, String> {
    match read {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(b) => Json::parse_loose(&text_of(&b)).map(Some).map_err(|e| e.to_string()),
    }
}
pub fn write_json(path: &Path, j: &Json) -> io::Result<()> { write(path, (j.pretty() + "\n").as_bytes()) }

/// A name that Windows takes for a file or a folder.
pub fn name_for(text: &str, most: usize) -> String {
    let s: String = crate::text::clean(text, false).chars().map(|c| if "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.chars().take(most).collect();
    let s = s.trim_end_matches(['.', ' ']).to_string();
    let stem = s.split('.').next().unwrap_or("").to_uppercase();
    if s.is_empty() || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit())) { format!("_{s}") } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf { let p = std::env::temp_dir().join(format!("wf-base-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); p }
    #[test]
    fn whole_or_not_at_all() {
        let d = folder("whole");
        let f = d.join("in/a.txt");
        write(&f, b"one").unwrap();
        write(&f, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(f.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn settings_with_remarks_are_read_and_broken_ones_told_apart_from_missing_ones() {
        let d = folder("json");
        let f = d.join("config.json");
        assert_eq!(read_json(&f), Ok(None));
        write(&f, "\u{feff}{ // mine\n \"a\": 1, /* two */ \"b\": [1, 2,], \"url\": \"http://x\", }".as_bytes()).unwrap();
        assert_eq!(read_json(&f).unwrap().unwrap().to_string(), r#"{"a":1,"b":[1,2],"url":"http://x"}"#);
        write(&f, b"{ \"a\": ").unwrap();
        assert!(read_json(&f).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn texts_in_every_way_they_are_written() {
        assert_eq!(text_of("åäö".as_bytes()), "åäö");
        assert_eq!(text_of(&[0xFF, 0xFE, 0xE5, 0]), "å");
        assert!(text_of(b"abc \xff").len() >= 4);
    }
    #[test]
    fn names_for_files() { assert_eq!((name_for("a/b: c?. ", 60), name_for("con", 60), name_for("...", 60), name_for("Rapport 2026", 7)), ("a b c".into(), "_con".into(), "_".into(), "Rapport".into())); }
}
