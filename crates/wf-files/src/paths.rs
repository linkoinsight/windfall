//! What a script means by a path: the person's own folders by the names they go by, wherever they have been moved to.
use crate::disk;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use wf_base::text::{from_wide, wide};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, PCWSTR};

/// The first six are where people keep what is theirs. The first name of each is the one of the folder itself.
const KNOWN: [(GUID, &[&str]); 25] = [
    (FOLDERID_Desktop, &["desktop"]), (FOLDERID_Documents, &["documents", "my documents", "personal"]), (FOLDERID_Downloads, &["downloads", "my downloads"]), (FOLDERID_Pictures, &["pictures", "my pictures", "photos"]), (FOLDERID_Music, &["music", "my music"]), (FOLDERID_Videos, &["videos", "my videos", "my video", "movies"]),
    (FOLDERID_Screenshots, &["screenshots"]), (FOLDERID_CameraRoll, &["camera roll"]), (FOLDERID_SavedPictures, &["saved pictures"]), (FOLDERID_AppCaptures, &["captures"]), (FOLDERID_Favorites, &["favorites", "favourites"]), (FOLDERID_Contacts, &["contacts"]), (FOLDERID_Links, &["links"]), (FOLDERID_SavedGames, &["saved games"]),
    (FOLDERID_Profile, &["home", "profile", "user folder", "~"]), (FOLDERID_Public, &["public"]), (FOLDERID_PublicDesktop, &["public desktop"]), (FOLDERID_Startup, &["startup"]), (FOLDERID_StartMenu, &["start menu"]), (FOLDERID_SendTo, &["sendto"]), (FOLDERID_Fonts, &["fonts"]), (FOLDERID_RoamingAppData, &["appdata"]), (FOLDERID_LocalAppData, &["localappdata", "local appdata"]), (FOLDERID_ProgramData, &["programdata"]), (FOLDERID_ProgramFiles, &["program files"]),
];
const OWN: usize = 6;

fn folder(id: &GUID) -> Option<PathBuf> {
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s.filter(|s| !s.is_empty()).map(PathBuf::from)
}
/// "Hämtade filer": what Windows shows, in the language it is shown in.
fn shown_names() -> &'static [(String, usize)] {
    static NAMES: OnceLock<Vec<(String, usize)>> = OnceLock::new();
    NAMES.get_or_init(|| KNOWN.iter().enumerate().filter_map(|(i, (id, _))| {
        let key = format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FolderDescriptions\{{{id:?}}}");
        let name = crate::registry::registry(&key, Some("LocalizedName")).ok()?;
        let (from, mut b) = (wide(name.first()?.1.text()), [0u16; 260]);
        unsafe { SHLoadIndirectString(PCWSTR(from.as_ptr()), &mut b, None) }.ok()?;
        let s = from_wide(&b).to_lowercase();
        (!s.is_empty()).then_some((s, i))
    }).collect())
}
/// One of the person's own folders, by its name in English or in the language of their Windows.
pub fn known(name: &str) -> Option<PathBuf> {
    let n = name.trim().to_lowercase();
    if n == "onedrive" { return std::env::var_os("OneDrive").filter(|v| !v.is_empty()).map(PathBuf::from); }
    if n == "temp" || n == "tmp" { return Some(std::env::temp_dir()); }
    let i = KNOWN.iter().position(|(_, names)| names.contains(&n.as_str())).or_else(|| shown_names().iter().find(|(s, _)| *s == n).map(|(_, i)| *i))?;
    folder(&KNOWN[i].0)
}
/// Desktop, Documents, Downloads, Pictures, Music and Videos, where they are now.
pub fn own_folders() -> Vec<PathBuf> { KNOWN[..OWN].iter().filter_map(|(id, _)| folder(id)).filter(|p| p.is_dir()).collect() }
pub(crate) fn home() -> PathBuf { folder(&FOLDERID_Profile).or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)).unwrap_or_else(std::env::temp_dir) }
/// By the name that "shell:" has for it.
fn in_shell(name: &str) -> Option<PathBuf> {
    known(name).or_else(|| {
        let all = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FolderDescriptions";
        let is_it = |id: &str| crate::registry::registry(&format!("{all}\\{id}"), Some("Name")).is_ok_and(|v| v.first().is_some_and(|(_, n)| n.text().eq_ignore_ascii_case(name)));
        let id = crate::registry::registry(all, None).ok()?.into_iter().map(|(k, _)| k.trim_end_matches('\\').to_string()).find(|id| is_it(id))?;
        folder(&GUID::try_from(id.trim_matches(['{', '}'])).ok()?)
    })
}

/// "%TEMP%", "$env:TEMP" and "${env:TEMP}" with what they stand for. What there is no such thing for stays as it is.
fn filled_in(text: &str) -> String {
    let mut s = text.to_string();
    let mut from = 0;
    while let Some(i) = s.get(from..).and_then(|r| r.to_ascii_lowercase().find("env:")).map(|i| i + from) {
        let (start, braced) = match s.get(..i) { Some(b) if b.ends_with("${") => (i - 2, true), Some(b) if b.ends_with('$') => (i - 1, false), _ => { from = i + 4; continue } };
        let rest = &s[i + 4..];
        let n = rest.find(|c: char| if braced { c == '}' } else { !(c.is_alphanumeric() || c == '_') }).unwrap_or(rest.len());
        match std::env::var(&rest[..n]) { Ok(v) => { let end = i + 4 + n + braced as usize; s = format!("{}{v}{}", &s[..start], s.get(end..).unwrap_or("")); from = start + v.len(); } Err(_) => from = i + 4 }
    }
    if !s.contains('%') { return s; }
    let (w, mut b) = (wide(&s), vec![0u16; 32_768]);
    match unsafe { ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), Some(&mut b)) } as usize { n if n > 0 && n <= b.len() => from_wide(&b), _ => s }
}
fn from_address(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(v)) => { out.push(v); i += 3; } (c, _) => { out.push(c); i += 1; } }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Everything but the last look at whether the names are ones that Windows takes: a pattern goes through here too.
pub(crate) fn opened_up(text: &str) -> Result<String, String> {
    let t = text.trim().trim_matches(['"', '“', '”', '«', '»']);
    let t = t.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')).unwrap_or(t).trim();
    if t.is_empty() { return Err("no path was given".into()); }
    if t.contains('\0') { return Err("that is not a path".into()); }
    let mut s = match t.get(..5) {
        Some(f) if f.eq_ignore_ascii_case("file:") => { let r = &t[5..]; from_address(r.strip_prefix("///").unwrap_or(r)) }
        _ => filled_in(t),
    }.replace('/', "\\");
    if let Some(r) = s.strip_prefix(r"\\?\UNC\") { s = format!(r"\\{r}"); } else if let Some(r) = s.strip_prefix(r"\\?\") { s = r.into(); }
    if s.starts_with(r"\\.\") { return Err(format!("{t} is a device and no file")); }
    if s.starts_with(r"\\") { return Ok(s); }
    let b = s.as_bytes();
    // As Git's shell writes it.
    if let [b'\\', d, b'\\', ..] | [b'\\', d] = b && d.is_ascii_alphabetic() && Path::new(&format!("{}:\\", *d as char)).exists() { return Ok(format!("{}:\\{}", *d as char, s.get(3..).unwrap_or(""))); }
    if b.get(1) == Some(&b':') && b[0].is_ascii_alphabetic() { return Ok(format!("{}\\{}", &s[..2], s[2..].trim_start_matches('\\'))); }
    if b.first() == Some(&b'\\') { return Ok(format!("{}{s}", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()))); }
    let (first, rest) = s.split_once('\\').unwrap_or((&s, ""));
    let base = match first.to_ascii_lowercase().as_str() {
        "~" | "$home" | "${home}" => Some(home()),
        "." => return opened_up(if rest.is_empty() { "~" } else { rest }),
        f if f.starts_with("shell:") => Some(in_shell(&first[6..]).ok_or_else(|| format!("Windows knows no folder called {first}"))?),
        _ => known(first).filter(|_| !home().join(first).is_file()),
    };
    // Without anything in front it is in the person's own folder, as in a shell that has just been opened.
    let (base, rest) = match base { Some(b) => (b, rest), None => (home(), s.as_str()) };
    Ok(if rest.is_empty() { base.to_string_lossy().into_owned() } else { format!("{}\\{rest}", base.to_string_lossy().trim_end_matches('\\')) })
}

/// The path without "." and "..", and without the dots and spaces at the end of a name that Windows drops, unless there is one that has them.
pub(crate) fn tidied(s: &str) -> PathBuf {
    let (head, rest) = if let Some(r) = s.strip_prefix(r"\\") { let n = r.match_indices('\\').nth(1).map_or(r.len(), |(i, _)| i); (format!(r"\\{}\", &r[..n]), r.get(n..).unwrap_or("")) } else { (format!("{}\\", s.get(..2).unwrap_or(s)), s.get(2..).unwrap_or("")) };
    let mut parts: Vec<&str> = Vec::new();
    for p in rest.split('\\').filter(|p| !p.is_empty() && *p != ".") { if p == ".." { parts.pop(); } else { parts.push(p); } }
    let mut out = PathBuf::from(head);
    for p in parts { let cut = p.trim_end_matches(['.', ' ']); out.push(if cut.len() == p.len() || cut.is_empty() || disk::at(&out.join(p)).is_ok_and(|f| f.is_some()) { p } else { cut }); }
    out
}

/// The full path a script means: "~", "Desktop/x", "%TEMP%", with / or \.
pub fn whole_path(path: &str) -> Result<PathBuf, String> {
    let s = opened_up(path)?;
    Ok(where_it_is_now(checked(tidied(&s), path)?))
}
/// Only names that Windows takes.
pub(crate) fn checked(p: PathBuf, path: &str) -> Result<PathBuf, String> {
    for name in p.components().filter_map(|c| match c { std::path::Component::Normal(n) => n.to_str(), _ => None }) {
        if let Some(c) = name.chars().find(|c| "<>|\"?*:".contains(*c) || (*c as u32) < 32) { return Err(if "?*".contains(c) { format!("{path} is a pattern and not one path: files(\"{path}\") gives what fits it") } else { format!("{path}: Windows takes no {} in a name", if (c as u32) < 32 { "line break".into() } else { c.to_string() }) }); }
        if name.encode_utf16().count() > 255 { return Err(format!("{}… is too long: Windows takes 255 characters in one name", name.chars().take(40).collect::<String>())); }
        let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && matches!(stem.get(..3), Some("COM" | "LPT")) && stem.ends_with(|c: char| c.is_ascii_digit())) { return Err(format!("{name} is a name that Windows keeps for itself")); }
    }
    Ok(p)
}
/// What must not be moved or taken away as a whole: a disk, the person's own folders and what they lie in, Windows and the programs.
pub(crate) fn is_whole_place(p: &Path) -> bool {
    p.parent().is_none() || is_one_of(p, &KNOWN.iter().filter_map(|(id, _)| folder(id)).chain(["SystemRoot", "ProgramFiles(x86)", "OneDrive"].iter().filter_map(|v| std::env::var_os(v).map(PathBuf::from))).collect::<Vec<_>>())
}
/// One of these, or what one of them lies in.
pub(crate) fn is_one_of(p: &Path, all: &[PathBuf]) -> bool {
    if all.iter().any(|k| disk::is_in(k, p)) { return true; }
    // By another name, for there are always several: a short one, one that leads over a link, one over the network.
    let at = |p: &Path| disk::at(p).ok().flatten().filter(|f| f.is_folder && !f.is_link && f.key.id != 0).map(|f| f.key);
    let Some(me) = at(p) else { return false };
    let mut ups: Vec<&Path> = all.iter().flat_map(|k| k.ancestors()).collect();
    ups.sort_unstable();
    ups.dedup();
    ups.into_iter().any(|k| at(k) == Some(me))
}
/// Whoever guesses "C:\Users\eva\Desktop" is often wrong, for OneDrive likes to move it, and what is put in the old place is never found.
pub(crate) fn where_it_is_now(p: PathBuf) -> PathBuf {
    let home = home();
    if !disk::is_in(&p, &home) { return p; }
    for (id, names) in &KNOWN[..OWN] {
        let old = home.join(names[0]);
        if disk::is_in(&p, &old) { return match folder(id) { Some(now) if !disk::same(&now, &old) && now.is_dir() && !old.exists() => disk::moved_along(&p, &old, &now), _ => p }; }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_scripts_write_them() {
        let (home, desk) = (home(), known("Desktop").unwrap());
        let ok = |s: &str| whole_path(s).unwrap();
        assert_eq!(ok("~"), home);
        assert_eq!(ok("$HOME/x.txt"), home.join("x.txt"));
        assert_eq!(ok("%USERPROFILE%\\x"), home.join("x"));
        assert_eq!((ok("$env:USERPROFILE/a b/x"), ok("${env:USERPROFILE}\\x")), (home.join("a b").join("x"), home.join("x")));
        assert_eq!((ok("Desktop/x"), ok("desktop"), ok("\"Desktop\\a\\..\\b.txt\"")), (desk.join("x"), desk.clone(), desk.join("b.txt")));
        assert_eq!((ok("shell:Desktop/x"), ok("shell:Personal")), (desk.join("x"), known("documents").unwrap()));
        assert_eq!((ok("C:"), ok("c:/Windows/"), ok("/c/Windows"), ok("file:///C:/a%20b/%C3%A5.txt")), (r"C:\".into(), r"c:\Windows".into(), r"c:\Windows".into(), "C:\\a b\\å.txt".into()));
        assert_eq!((ok(r"\\pc\share\a\..\b"), ok(r"\\?\C:\x")), (r"\\pc\share\b".into(), r"C:\x".into()));
        assert_eq!((ok("C:/a/b. "), ok("C:/../../x")), (r"C:\a\b".into(), r"C:\x".into()));
        assert_eq!(ok("C:/100% sure/%NOT_THERE_AT_ALL%"), PathBuf::from(r"C:\100% sure\%NOT_THERE_AT_ALL%"));
        for wrong in ["", "a\nb", "C:/x?.txt", "Desktop/*.pdf", "x.txt:Zone.Identifier", "C:/con.txt", r"\\.\PhysicalDrive0", "a\0b"] { assert!(whole_path(wrong).is_err(), "{wrong:?}"); }
        assert_eq!(ok("console.txt"), home.join("console.txt"));
    }
    #[test]
    fn own_folders_by_the_name_that_windows_shows() {
        assert!(shown_names().len() > 5, "{:?}", shown_names());
        for (name, i) in shown_names() { if *i < OWN { assert_eq!(known(name), folder(&KNOWN[*i].0)); } }
        assert!(own_folders().len() >= 3);
    }
    #[test]
    fn a_name_that_really_ends_in_a_dot() {
        let d = crate::tests::Folder::new("dot");
        std::fs::write(disk::raw(&d.path("a.")), "x").unwrap();
        d.file("a", "other");
        assert_eq!(whole_path(d.path("a.").to_str().unwrap()).unwrap(), d.path("a."));
        assert_eq!(whole_path(d.path("b.").to_str().unwrap()).unwrap(), d.path("b"));
    }
}
