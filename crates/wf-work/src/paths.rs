//! Where a path really leads, and whose it is.
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileNameW, FindNextFileNameW};
use windows::core::{HSTRING, PWSTR};

/// A path as it is told: the last two parts.
pub(crate) fn short(p: &Path) -> String { let all: Vec<String> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().trim_end_matches('\\').to_string()).collect(); all.into_iter().rev().collect::<Vec<_>>().join("\\") }
/// What does something of its own when it is opened.
pub(crate) fn runs(p: &Path) -> bool {
    const RUNS: [&str; 32] = ["exe", "com", "scr", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "reg", "inf", "cpl", "jar", "lnk", "url", "pif", "application", "gadget", "msc", "diagcab"];
    p.extension().is_some_and(|e| RUNS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}
/// Where a path leads in the end: through links, short names and drives that stand for folders. What is not there yet is put after what is.
pub(crate) fn real_file(p: &Path) -> PathBuf {
    for a in p.ancestors() {
        if let Ok(r) = std::fs::canonicalize(a) {
            let rest = p.strip_prefix(a).unwrap_or(Path::new(""));
            let r = r.to_string_lossy();
            let r = r.strip_prefix(r"\\?\UNC\").map_or_else(|| r.strip_prefix(r"\\?\").unwrap_or(&r).to_string(), |s| format!(r"\\{s}"));
            return if rest.as_os_str().is_empty() { r.into() } else { Path::new(&r).join(rest) };
        }
    }
    p.to_path_buf()
}
/// The same for the thing itself: a link is not followed, only the way to it.
pub(crate) fn real_place(p: &Path) -> PathBuf { match (p.parent(), p.file_name()) { (Some(d), Some(n)) => real_file(d).join(n), _ => real_file(p) } }
/// Below the person's own folder, and not in the parts of it that belong to programs.
pub(crate) fn own_folder(p: &Path) -> bool {
    let Ok(home) = wf_files::whole_path("~").map(|h| real_file(&h)) else { return false };
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    let (p, home) = (low(p), low(&home));
    p.strip_prefix(&home).is_some_and(|r| r.starts_with('\\') && !r.starts_with("\\appdata\\")) || !p.starts_with(&home[..home.find("\\users\\").map_or(home.len(), |i| i + 1).min(home.len())])
}
/// What is there by a name with `*`, `?` or `[a-c]` in it, in any part of it, folders and hidden things too: what a command takes that is told such a name. `deep`: in
/// all the folders below as well. The second is true when it took too long to look everywhere, so that there may be more.
pub(crate) fn named_by(p: &Path, deep: bool) -> (Vec<PathBuf>, bool) {
    let until = Instant::now() + LOOKS;
    let (mut all, mut is_cut) = (vec![PathBuf::new()], false);
    let parts: Vec<Component> = p.components().collect();
    for (i, c) in parts.iter().enumerate() {
        let name = c.as_os_str().to_string_lossy();
        let goes_down = deep && i + 1 == parts.len();
        if !matches!(c, Component::Normal(_)) || !name.contains(STARS) && !goes_down { for a in &mut all { a.push(c); } continue; }
        let is_meant = wf_files::meant(&name);
        let (mut found, mut left) = (Vec::new(), std::mem::take(&mut all));
        while let Some(d) = left.pop().filter(|_| !is_cut) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if found.len() >= 20_000 || Instant::now() > until { is_cut = true; break; }
                // What lies in a folder that is meant goes with it. A link is not followed.
                if is_meant(&e.file_name()) { found.push(e.path()); } else if goes_down && e.file_type().is_ok_and(|t| t.is_dir()) { left.push(e.path()); }
            }
        }
        all = found;
    }
    all.retain(|p| p.symlink_metadata().is_ok());
    (all, is_cut)
}
const STARS: [char; 3] = ['*', '?', '['];
/// So long it is looked at most what a name with a star stands for. What takes longer is much.
const LOOKS: Duration = Duration::from_millis(300);
/// Where a name in a command means that is run in `folder`, with its stars as they stand.
pub(crate) fn placed(name: &str, folder: &Path) -> Option<PathBuf> {
    let name = name.trim().trim_matches(['"', '\'']);
    let upto = name.find(STARS).map_or(name.len(), |i| name[..i].rfind(['\\', '/']).map_or(0, |i| i + 1));
    let (head, rest) = name.split_at(upto);
    let from = if head.is_empty() { (!rest.is_empty()).then(|| folder.to_path_buf()) } else { crate::place::in_folder(head, folder) };
    from.map(|f| if rest.is_empty() { f } else { f.join(rest) })
}
/// "~\Desktop\a.png" in a command can be what Windows calls the desktop, which may lie in OneDrive, or really the folder of that name: both count where they are two.
pub(crate) fn either(p: PathBuf) -> impl Iterator<Item = PathBuf> {
    let twin = || {
        let (home, low) = (wf_files::whole_path("~").ok()?, |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase());
        let rest = p.strip_prefix(&home).ok()?;
        let first = low(rest.components().next()?.as_os_str());
        if !["desktop", "documents", "pictures", "music", "videos", "downloads"].contains(&first.as_str()) { return None; }
        let now = wf_files::known(&first)?;
        (now.is_dir() && low(now.as_os_str()) != low(home.join(&first).as_os_str())).then(|| rest.components().skip(1).fold(now, |a, c| a.join(c)))
    };
    let twin = twin();
    std::iter::once(p).chain(twin)
}
/// The same as [`named_by`] for a name as it stands in a command.
pub(crate) fn taken_by(name: &str, folder: &Path, deep: bool) -> (Vec<PathBuf>, bool) {
    let Some(p) = placed(name, folder) else { return Default::default() };
    let all = named_by(&p, deep && !p.is_dir());
    if all.1 && all.0.is_empty() { (vec![p], true) } else { all }
}
/// What a command is going to change, thing for thing, for whoever has to say whether all of it could be put back. What only gets another place or name is not among
/// it, for nothing in it is another; and of a folder that something is put into only what has the same name there.
pub(crate) fn aims_of(told: &wf_safe::Foretold, folder: &Path) -> Vec<PathBuf> {
    let has_star = |p: &Path| p.to_string_lossy().contains(STARS);
    let mut out: Vec<PathBuf> = Vec::new();
    for c in told.changes.iter().filter(|c| !told.moved.contains(c)) {
        let Some(p) = placed(c, folder) else { out.push(folder.join(c)); continue };
        for p in either(p) {
        let deep = told.deep.contains(c) && !p.is_dir();
        if has_star(&p) || deep {
            let (all, is_cut) = named_by(&p, deep);
            if is_cut || all.len() > 300 { out.push(p); } else { out.extend(all); }
        } else if p.is_dir() && !told.takes_away.contains(c) {
            let from = told.reads.iter().chain(&told.moved).filter_map(|s| placed(s, folder)).flat_map(|s| if has_star(&s) { named_by(&s, false).0 } else { vec![s] });
            out.extend(from.filter_map(|s| Some(p.join(s.file_name()?))).filter(|t| t.symlink_metadata().is_ok()));
        } else { out.push(p); }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}
/// Whether it lies in Windfall's own folder, and not in the one there in which other apps work.
pub(crate) fn closed_to_apps(p: &Path, home: &Path) -> bool {
    let real = |p: &Path| p.ancestors().find_map(|a| std::fs::canonicalize(a).ok()).unwrap_or_default();
    let p = real(p);
    p.starts_with(real(home)) && !std::fs::canonicalize(home.join("work")).is_ok_and(|w| p.starts_with(w))
}
/// How many files of theirs go with it, at most `most`: what was made since then is our own, and what Windows itself puts into a folder counts for nothing. The second is true when a folder of theirs goes with something in it.
pub(crate) fn theirs_in(all: &[PathBuf], since: std::time::SystemTime, most: usize) -> (usize, bool) {
    let is_theirs = |m: &std::fs::Metadata, name: &str| !["desktop.ini", "thumbs.db"].contains(&name.to_lowercase().as_str()) && !m.created().is_ok_and(|c| c >= since);
    let (mut n, mut is_folder, mut left) = (0, false, all.iter().map(|p| (p.clone(), false)).collect::<Vec<_>>());
    let mut looked = 0;
    while let Some((p, is_inside)) = left.pop() {
        looked += 1;
        if n >= most || looked > most * 4 { break; }
        // A link is a thing of its own: what it leads to stays.
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.is_dir() && !m.is_symlink() { left.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| (e.path(), true))); continue; }
        if is_theirs(&m, &p.file_name().unwrap_or_default().to_string_lossy()) { n += 1; is_folder |= is_inside; }
    }
    (n, is_folder)
}
/// The other names of the same file: a second name in another folder is a second way to what is in it.
pub(crate) fn other_names(p: &Path) -> Vec<PathBuf> {
    let (mut out, mut b) = (Vec::new(), [0u16; 1024]);
    let Some(drive) = p.to_str().filter(|t| t.as_bytes().get(1) == Some(&b':')).and_then(|t| t.get(..2)) else { return out };
    let mut n = b.len() as u32;
    // SAFETY, of this and of the next: `n` says how many letters there is room for, and `h` is closed once, when the last name was read.
    let Ok(h) = (unsafe { FindFirstFileNameW(&HSTRING::from(p.to_string_lossy().as_ref()), 0, &mut n, PWSTR(b.as_mut_ptr())) }) else { return out };
    loop {
        let name = String::from_utf16_lossy(b.get(..(n as usize).saturating_sub(1)).unwrap_or_default());
        let q = PathBuf::from(format!("{drive}{}", name.trim_end_matches('\0')));
        if !q.as_os_str().eq_ignore_ascii_case(p.as_os_str()) { out.push(q); }
        n = b.len() as u32;
        if out.len() >= 16 || unsafe { FindNextFileNameW(h, &mut n, PWSTR(b.as_mut_ptr())) }.is_err() { break; }
    }
    let _ = unsafe { FindClose(h) };
    out
}
/// It is somewhere else than its name says.
pub(crate) fn leads_elsewhere(p: &Path) -> Option<PathBuf> { let r = real_file(p); (!r.as_os_str().eq_ignore_ascii_case(p.as_os_str())).then_some(r) }

#[cfg(test)]
mod tests {
    use super::*;
    /// As deep as the command goes, and with brackets as PowerShell reads them.
    #[test]
    fn names_with_stars_are_looked_up_as_deep_as_the_command_goes() {
        let d = std::env::temp_dir().canonicalize().unwrap().join(format!("wf-stars-{}", std::process::id()));
        for f in ["2024/a.jpg", "2025/more/b.jpg", "2025/IMG_1.jpg", "2025/IMG_x.jpg", "2025/photo [1].jpg"] { std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap(); std::fs::write(d.join(f), "x").unwrap(); }
        let n = |name: &str, deep| taken_by(name, &d, deep).0.len();
        assert_eq!((n("*.jpg", false), n("*.jpg", true), n("2025\\*.jpg", false), n("2025\\IMG_[0-9].jpg", false), n("2025\\photo [1].jpg", false), n("b.jpg", true), n("*", true)), (0, 5, 3, 1, 1, 1, 2));
        std::fs::remove_dir_all(&d).unwrap();
    }
    /// Windfall's own folder is not for other apps, however the way there is written; the one in it that they work in is.
    #[test]
    fn the_own_folder_is_closed_to_apps() {
        let home = std::env::temp_dir().join(format!("wf-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("undo")).unwrap();
        assert!(closed_to_apps(&home.join("work\\a.txt"), &home));
        std::fs::create_dir_all(home.join("work")).unwrap();
        for (p, is) in [("work", false), ("work\\new.txt", false), ("work\\..\\config.json", true), ("undo\\x", true), ("", true), ("..", false)] { assert_eq!(closed_to_apps(&home.join(p), &home), is, "{p}"); }
        std::fs::remove_dir_all(&home).unwrap();
    }
    #[test]
    fn a_second_name_is_found() {
        let d = std::env::temp_dir().canonicalize().unwrap().join(format!("wf-names-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (real_file(&d).join("a.txt"), real_file(&d).join("b.txt"));
        std::fs::write(&a, "x").unwrap();
        assert!(other_names(&a).is_empty());
        std::fs::hard_link(&a, &b).unwrap();
        assert_eq!(other_names(&a), std::slice::from_ref(&b));
        assert!(leads_elsewhere(&a).is_none());
        std::fs::remove_dir_all(&d).unwrap();
        assert!(other_names(&a).is_empty());
    }
}
