//! Finding files by pattern, the newest first. Nothing is opened, so nothing is fetched from the cloud.
use crate::{Entry, disk, paths};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use wf_base::stop::Stop;

fn small(c: u16) -> u16 {
    if c < 128 { return if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c }; }
    char::from_u32(c as u32).and_then(|c| { let mut l = c.to_lowercase(); l.next().filter(|_| l.next().is_none()) }).and_then(|c| u16::try_from(c as u32).ok()).unwrap_or(c)
}
#[derive(Debug, Clone, PartialEq)]
enum Bit { Is(u16), One, Any, Of(Vec<(u16, u16)>, bool) }
/// One name of a pattern: `*` and `?` as in Windows, `[a-c]` as in a shell.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Name { bits: Vec<Bit>, /** The same with brackets as they stand, for "photo [1].jpg" is a name. */ plain: Option<Vec<Bit>>, all: bool, is_wild: bool, text: String }
impl Name {
    fn new(s: &str) -> Name {
        let read = |classes: bool| {
            let c: Vec<u16> = s.encode_utf16().map(small).collect();
            let (mut bits, mut i, mut had) = (Vec::new(), 0, false);
            while i < c.len() {
                match c[i] {
                    0x2A => if bits.last() != Some(&Bit::Any) { bits.push(Bit::Any) },
                    0x3F => bits.push(Bit::One),
                    0x5B if classes && let Some(n) = c[i + 1..].iter().skip(1).position(|x| *x == 0x5D).map(|n| n + 1) => {
                        let inner = &c[i + 1..i + 1 + n];
                        let (not, inner) = match inner { [0x21 | 0x5E, r @ ..] if !r.is_empty() => (true, r), r => (false, r) };
                        let (mut of, mut j) = (Vec::new(), 0);
                        while j < inner.len() { if inner.get(j + 1) == Some(&0x2D) && let Some(&to) = inner.get(j + 2) { of.push((inner[j], to)); j += 3; } else { of.push((inner[j], inner[j])); j += 1; } }
                        bits.push(Bit::Of(of, not));
                        had = true;
                        i += n + 1;
                    }
                    x => bits.push(Bit::Is(x)),
                }
                i += 1;
            }
            (bits, had)
        };
        let ((bits, had), all) = (read(true), matches!(s, "*" | "*.*"));
        Name { is_wild: s.contains(['*', '?']) || had, plain: had.then(|| read(false).0), bits, all, text: s.into() }
    }
    fn fits(&self, name: &[u16]) -> bool { self.all || fits(&self.bits, name) || self.plain.as_ref().is_some_and(|p| fits(p, name)) }
    /// For one that [`meant_by`] gave.
    pub fn may_mean(&self, name: &[u16]) -> bool { self.fits(name) || self.fits(&name.iter().copied().filter(|c| *c != 0x20).collect::<Vec<_>>()) }
}
/// What a command means by `C:\x\*.tmp`: the folder in which it begins, and what may be called so there. Rather too much than too little, for Windows
/// also looks at the short names: "*.htm" is "a.html" too, "a.*" is "a", and a "?" may be nothing at all. Nothing when it is one path as it stands.
pub(crate) fn meant_by(p: &Path) -> Option<(PathBuf, Name)> {
    let s = p.to_str()?.replace('/', "\\");
    let from = s.split('\\').take_while(|n| !n.contains(['*', '?', '['])).map(|n| n.len() + 1).sum::<usize>();
    let (up, name) = s.split_at_checked(from)?;
    let mut name = if name.contains(['\\', '~', '`']) { "*".into() } else { name.replace('?', "*") };
    if let Some(n) = name.strip_suffix(".*").or_else(|| name.strip_suffix('.')) { name = format!("{n}*"); } else if name.rsplit_once('.').is_some_and(|(_, e)| e.chars().count() == 3) { name.push('*'); }
    Some((up.into(), Name::new(&name)))
}
/// Whether a name is meant by one name of a pattern, as a command takes it: `*`, `?` and `[a-c]`, and brackets also as they stand.
pub fn meant(pattern: &str) -> impl Fn(&std::ffi::OsStr) -> bool + use<> { let n = Name::new(pattern); move |s| n.fits(&std::os::windows::ffi::OsStrExt::encode_wide(s).collect::<Vec<_>>()) }
fn fits(p: &[Bit], n: &[u16]) -> bool {
    let (mut i, mut j, mut back) = (0, 0, None);
    while j < n.len() {
        let c = small(n[j]);
        match p.get(i) {
            Some(Bit::Any) => { back = Some((i, j)); i += 1; continue; }
            Some(Bit::One) => { i += 1; j += 1; continue; }
            Some(Bit::Is(x)) if *x == c => { i += 1; j += 1; continue; }
            Some(Bit::Of(of, not)) if of.iter().any(|(a, b)| (*a..=*b).contains(&c)) != *not => { i += 1; j += 1; continue; }
            _ => {}
        }
        match back { Some((s, at)) => { back = Some((s, at + 1)); i = s + 1; j = at + 1; } None => return false }
    }
    p[i..].iter().all(|b| *b == Bit::Any)
}

/// "{jpg,png}" written out.
fn braces(s: &str, out: &mut Vec<String>) {
    if out.len() > 200 { return; }
    if let Some(open) = s.find('{') && let Some(close) = s[open..].find('}').map(|n| n + open) && s[open..close].contains(',') {
        // The innermost first.
        let open = s[..close].rfind('{').unwrap_or(open);
        for one in s[open + 1..close].split(',') { braces(&format!("{}{}{}", &s[..open], one.trim(), &s[close + 1..]), out); }
    } else { out.push(s.into()); }
}
/// "*.jpg;*.png", "*.jpg, *.png" and "*.jpg | *.png" are several. What comes after the first is in the same folder when it names none.
fn several(s: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let is_new = |rest: &str| { let r = rest.trim_start().trim_start_matches(['"', '\'']); r.starts_with("*.") || r.starts_with("**") };
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c { '{' => depth += 1, '}' => depth -= 1, _ => {} }
        if depth <= 0 && (c == '|' || (matches!(c, ';' | ',') && (is_new(&s[i + 1..]) || (c == ';' && s.contains(['*', '?']))))) { parts.push(String::new()); } else if let Some(p) = parts.last_mut() { p.push(c); }
    }
    let parts: Vec<String> = parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    let folder = parts.first().and_then(|p| p.rfind(['/', '\\']).map(|i| p[..=i].to_string())).unwrap_or_default();
    parts.iter().enumerate().map(|(i, p)| if i > 0 && !p.contains(['/', '\\']) { format!("{folder}{p}") } else { p.clone() }).collect()
}

/// Where to begin, and what the names below it have to be. None stands for any number of folders.
#[derive(Debug, Clone, PartialEq)]
struct Pattern { from: PathBuf, names: Vec<Option<Name>> }
fn pattern(s: &str, deep: bool) -> Result<Vec<Pattern>, String> {
    let is_wild = |p: &str| p.contains(['*', '?']);
    let slashed = s.replace('/', "\\");
    // Without a folder it is about what is the person's own, not about what happens to lie in their user folder.
    if is_wild(&slashed) && slashed.split('\\').next().is_some_and(is_wild) {
        let mut all = Vec::new();
        for f in paths::own_folders() { all.extend(pattern(&format!("{}\\{slashed}", f.display()), deep)?); }
        return Ok(all);
    }
    let whole = paths::opened_up(s)?;
    let cut = whole.split('\\').take_while(|p| !is_wild(p)).map(|p| p.len() + 1).sum::<usize>().min(whole.len());
    let (from, rest) = whole.split_at(cut);
    let from = if from.is_empty() { return Err(format!("{s} is not a path")) } else { paths::where_it_is_now(paths::tidied(from)) };
    let mut names: Vec<Option<Name>> = Vec::new();
    for p in rest.split('\\').filter(|p| !p.is_empty() && *p != ".") {
        if p == "**" { if names.last() != Some(&None) { names.push(None); } }
        // "**.pdf" is what people write for "**\*.pdf".
        else if let Some(p) = p.strip_prefix("**") { if names.last() != Some(&None) { names.push(None); } names.push(Some(Name::new(&format!("*{p}")))); }
        else { names.push(Some(Name::new(p))); }
    }
    // A name with brackets may be a name or a pattern.
    if names.is_empty() && !from.exists() && let Some(n) = from.file_name().and_then(|n| n.to_str()) && n.contains('[') && let Some(up) = from.parent() { names.push(Some(Name::new(n))); return Ok(vec![Pattern { from: up.into(), names }]); }
    if names.is_empty() && from.is_dir() { names = vec![Some(Name::new("*"))]; }
    if names.last() == Some(&None) { names.push(Some(Name::new("*"))); }
    if deep && !names.is_empty() && !names.contains(&None) { names.insert(names.len() - 1, None); }
    Ok(vec![Pattern { from, names }])
}

/// A folder to look in, and which of the names what is in it has to fit.
struct Job { folder: Arc<PathBuf>, places: Vec<usize>, of: usize, is_first: bool }
struct Hit { folder: Arc<PathBuf>, name: Box<[u16]>, attributes: u32, size: i64, written: i64, made: i64 }
struct Search { patterns: Vec<Pattern>, by: By, most: usize, jobs: Mutex<Vec<Job>>, busy: AtomicUsize, more: Condvar, found: Mutex<(Vec<Hit>, Option<std::io::Error>)>, hands: AtomicUsize, left: AtomicUsize, /** Folders. */ done: AtomicUsize, is_given_up: AtomicBool, stop: Stop }

impl By {
    /// What is kept of too many: the highest. By name everything is, until all names are there.
    fn worth(self, size: i64, written: i64) -> i64 { match self { By::New => written, By::Large => size, By::Name => i64::MAX } }
}
fn best(v: &mut Vec<Hit>, by: By, most: usize) { if by != By::Name && v.len() > most { v.select_nth_unstable_by_key(most, |h| std::cmp::Reverse(by.worth(h.size, h.written))); v.truncate(most); } }

impl Search {
    fn is_over(&self) -> bool { self.stop.is_set() || self.is_given_up.load(Ordering::Relaxed) }
    /// All that there is to do in one folder. Folders in it are put with the others, for whoever is free.
    fn look(&self, job: Job, room: &mut Vec<u64>, mine: &mut Vec<Hit>, least: &mut i64) {
        let names = &self.patterns[job.of].names;
        let mut places = job.places;
        for i in 0.. { let Some(&p) = places.get(i) else { break }; if names.get(p) == Some(&None) && !places.contains(&(p + 1)) { places.push(p + 1); } }
        let last = names.len() - 1;
        let mut next = Vec::new();
        let done = disk::lines(&job.folder, room, &mut |l| {
            let (mut fits, mut on) = (false, Vec::new());
            for &p in &places {
                match names.get(p) {
                    Some(None) => if l.is_folder() && !l.is_link && !l.is_hidden() && !(l.attributes & 0x0004_0000 != 0) { on.push(p) },
                    // What is hidden is found by its name and not by a star.
                    Some(Some(n)) if n.fits(l.name) && (!l.is_hidden() || !n.is_wild) => if p == last { fits = true } else if l.is_folder() { on.push(p + 1) },
                    _ => {}
                }
            }
            if fits && self.by.worth(l.size, l.written) > *least {
                mine.push(Hit { folder: job.folder.clone(), name: l.name.into(), attributes: l.attributes, size: l.size, written: l.written, made: l.made });
                // Of a hundred thousand only the newest are wanted, or the largest: the others are not even written down.
                if self.by != By::Name && mine.len() >= (self.most * 2).max(4096) { best(mine, self.by, self.most); *least = mine.iter().map(|h| self.by.worth(h.size, h.written)).min().unwrap_or(i64::MIN); }
            }
            if !on.is_empty() { next.push(Job { folder: Arc::new(job.folder.join(OsString::from_wide(l.name))), places: on, of: job.of, is_first: false }); }
            !self.is_over()
        });
        self.done.fetch_add(1, Ordering::SeqCst);
        if let (Err(e), true) = (done, job.is_first) && let Ok(mut f) = self.found.lock() { f.1.get_or_insert(e); }
        if !next.is_empty() && let Ok(mut j) = self.jobs.lock() { j.extend(next); self.more.notify_all(); }
    }
    fn work(self: Arc<Search>) {
        let (mut room, mut mine, mut least) = (Vec::new(), Vec::new(), i64::MIN);
        loop {
            let job = {
                let Ok(mut jobs) = self.jobs.lock() else { break };
                loop {
                    if self.is_over() { break None; }
                    if let Some(j) = jobs.pop() { self.busy.fetch_add(1, Ordering::SeqCst); break Some((j, jobs.len())); }
                    if self.busy.load(Ordering::SeqCst) == 0 { break None; }
                    match self.more.wait_timeout(jobs, Duration::from_millis(10)) { Ok((j, _)) => jobs = j, Err(_) => return }
                }
            };
            let Some((job, waiting)) = job else { break };
            // One folder is done by one. More come when there is more to do than hands.
            if waiting > 0 { self.help(); }
            self.look(job, &mut room, &mut mine, &mut least);
            // Under the lock, so that nobody who found it empty goes to sleep just now.
            let _jobs = self.jobs.lock();
            if self.busy.fetch_sub(1, Ordering::SeqCst) == 1 { self.more.notify_all(); }
        }
        if let Ok(mut f) = self.found.lock() { f.0.append(&mut mine); best(&mut f.0, self.by, self.most); }
        self.left.fetch_sub(1, Ordering::SeqCst);
    }
    fn help(self: &Arc<Search>) {
        let most = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        if self.hands.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < most).then_some(n + 1)).is_err() { return; }
        self.left.fetch_add(1, Ordering::SeqCst);
        let its = self.clone();
        if std::thread::Builder::new().name("files-look".into()).spawn(move || its.work()).is_err() { self.left.fetch_sub(1, Ordering::SeqCst); }
    }
}

fn time(ft: i64) -> f64 { ((ft - 116_444_736_000_000_000) / 10_000) as f64 }
fn entry(path: PathBuf, attributes: u32, size: i64, written: i64, made: i64) -> Entry {
    let is_folder = attributes & 0x10 != 0;
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    Entry { ext: if is_folder { String::new() } else { path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }, name, path, is_folder, size: if is_folder { 0 } else { size.max(0) as u64 }, changed: time(written), made: time(made), only_in_cloud: disk::is_away(attributes) }
}

/// "Downloads/*.pdf", "C:\\x\\**\\report*", "Desktop", "Pictures/**/*.{jpg,png}", "*.jpg;*.png". The names of the person's own folders are known in English and
/// in their language, wherever OneDrive has put them; a pattern without a folder is looked for in all of them. Newest first. What only is in the cloud is listed
/// and not fetched. Hidden things are found by their whole name only, and a link is told of but not gone into. No folder there is an error; nothing that fits is not.
pub fn list(what: &str, deep: bool, most: usize, stop: &Stop) -> Result<Vec<Entry>, String> { list_by(what, deep, By::New, most, stop) }
/// What comes first, and is kept when there are too many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum By { #[default] New, Large, Name }
pub fn list_by(what: &str, deep: bool, by: By, most: usize, stop: &Stop) -> Result<Vec<Entry>, String> {
    let mut all = Vec::new();
    for one in several(what) { let mut b = Vec::new(); braces(&one, &mut b); for p in b { all.extend(pattern(&p, deep)?); } }
    if all.is_empty() { return Err("no path was given".into()); }
    let most = most.max(1);
    // One file that is named as it is.
    if let [Pattern { from, names }] = all.as_slice() && names.is_empty() {
        let from = from.clone();
        return disk::aside(stop, Duration::from_secs(30), move |_| {
            let f = disk::at(&from).map_err(|e| disk::told(&e, &from))?.ok_or_else(|| not_there(&from))?;
            let made = std::fs::symlink_metadata(disk::raw(&from)).map(|m| std::os::windows::fs::MetadataExt::creation_time(&m) as i64).unwrap_or(f.written);
            Ok(vec![entry(from, f.attributes, f.size, f.written, made)])
        }).unwrap_or_else(|| Err(if stop.is_set() { "stopped" } else { "that disk or computer does not answer" }.into()));
    }
    let is_one = all.len() == 1;
    let first = all.iter().map(|p| p.from.clone()).next().unwrap_or_default();
    let jobs = all.iter().enumerate().filter(|(_, p)| !p.names.is_empty()).map(|(of, p)| Job { folder: Arc::new(p.from.clone()), places: vec![0], of, is_first: true }).collect();
    let named: Vec<PathBuf> = all.iter().filter(|p| p.names.is_empty()).map(|p| p.from.clone()).collect();
    let s = Arc::new(Search { patterns: all, by, most, jobs: Mutex::new(jobs), busy: AtomicUsize::new(0), more: Condvar::new(), found: Mutex::default(), hands: AtomicUsize::new(0), left: AtomicUsize::new(0), done: AtomicUsize::new(0), is_given_up: AtomicBool::new(false), stop: stop.clone() });
    s.help();
    // Not joined: one that waits for a computer that is switched off is left behind.
    let (mut pause, mut done, mut since) = (0, 0, std::time::Instant::now());
    while s.left.load(Ordering::SeqCst) > 0 {
        let now = s.done.load(Ordering::SeqCst);
        if stop.is_set() { return Err("stopped".into()); }
        // However much there is, some folder is done with all the time, unless somebody does not answer.
        if now != done { (done, since) = (now, std::time::Instant::now()); } else if since.elapsed() > Duration::from_secs(30) { s.is_given_up.store(true, Ordering::SeqCst); return Err(format!("{}: that disk or computer does not answer", first.display())); }
        if pause < 60 { pause += 1; std::thread::yield_now(); std::thread::sleep(Duration::from_micros(200)); } else { stop.rest(Duration::from_millis(2)); } }
    let (mut hits, wrong) = { let mut f = s.found.lock().map_err(|_| "the search broke off")?; std::mem::take(&mut *f) };
    if stop.is_set() { return Err("stopped".into()); }
    if let (Some(e), true) = (&wrong, hits.is_empty() && (is_one || !matches!(disk::code(wrong.as_ref().unwrap_or(&disk::stopped())), 2 | 3))) { return Err(if matches!(disk::code(e), 2 | 3) { not_there(&first) } else { disk::told(e, &first) }); }
    hits.sort_unstable_by(|a, b| match by { By::New => b.written.cmp(&a.written), By::Large => b.size.cmp(&a.size), By::Name => std::cmp::Ordering::Equal }.then_with(|| a.name.cmp(&b.name)));
    // What is thrown away needs no path.
    hits.truncate(most);
    let mut out: Vec<Entry> = hits.into_iter().map(|h| entry(h.folder.join(OsString::from_wide(&h.name)), h.attributes, h.size, h.written, h.made)).collect();
    if !is_one {
        for p in named { if let Ok(Some(f)) = disk::at(&p) { out.push(entry(p, f.attributes, f.size, f.written, f.written)); } }
        out.sort_by(|a, b| match by { By::New => b.changed.total_cmp(&a.changed), By::Large => b.size.cmp(&a.size), By::Name => a.name.cmp(&b.name) });
        let mut seen = std::collections::HashSet::new();
        out.retain(|e| seen.insert(e.path.clone()));
    }
    out.truncate(most);
    Ok(out)
}

/// What is there instead: the folder that is, and the names in it that are most like the one that is not.
pub(crate) fn not_there(p: &Path) -> String {
    let up = p.ancestors().skip(1).find(|a| a.is_dir());
    let missing = up.and_then(|u| p.strip_prefix(u).ok()).and_then(|r| r.components().next()).map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    let (Some(up), false) = (up, missing.is_empty()) else { return format!("{} is not there", p.display()) };
    let (mut like, want) = (Vec::new(), missing.to_lowercase());
    let _ = disk::lines(up, &mut Vec::new(), &mut |l| {
        if !l.is_hidden() {
            let (name, low) = (String::from_utf16_lossy(l.name), String::from_utf16_lossy(l.name).to_lowercase());
            let stem = |s: &str| s.rsplit_once('.').map_or(s.to_string(), |(a, _)| a.to_string());
            let far = if low.contains(&stem(&want)) || want.contains(&stem(&low)) { 1 } else { wf_base::text::distance(&low, &want) };
            if far <= 2 + want.chars().count() / 4 { like.push((far, name)); }
        }
        true
    });
    like.sort();
    let like: Vec<String> = like.into_iter().take(5).map(|(_, n)| format!("\"{n}\"")).collect();
    format!("{} is not there. {}", p.display(), if like.is_empty() { format!("There is nothing like \"{missing}\" in {}", up.display()) } else { format!("In {} there is {}", up.display(), like.join(", ")) })
}

/// A file that came from the internet, or from somewhere Windows does not trust, and has not been let in by the person: opened with care.
/// Windows notes it beside the file, and takes the note away when they press "Unblock".
pub fn is_foreign(path: &Path) -> bool {
    let mut p = disk::raw(path).into_os_string();
    p.push(":Zone.Identifier");
    // Read by somebody who does not trust it either: as text, and no more of it than there should be.
    let Ok(f) = std::fs::File::open(PathBuf::from(p)) else { return false };
    let mut b = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(f, 4096), &mut b);
    wf_base::files::text_of(&b).lines().filter_map(|l| l.trim().split_once('=')).any(|(k, v)| k.trim().eq_ignore_ascii_case("ZoneId") && v.trim().parse::<u32>().is_ok_and(|z| z >= 3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    fn names(d: &Folder, p: &str, deep: bool) -> Vec<String> {
        let mut v: Vec<String> = list(&format!("{}\\{p}", d.0.display()), deep, 1000, &Stop::new()).unwrap().into_iter().map(|e| e.path.strip_prefix(&d.0).unwrap().display().to_string().replace('\\', "/")).collect();
        v.sort();
        v
    }
    #[test]
    fn names_that_fit() {
        for (p, n, fit) in [("*.pdf", "A.PDF", true), ("*.pdf", "a.pdfx", false), ("report*", "Report 2026.docx", true), ("*.*", "noending", true), ("?.txt", "å.txt", true), ("?.txt", "ab.txt", false), ("*Å*", "små.txt", true), ("a*b*c", "a1b2b3c", true), ("a*b*c", "a1b2b3", false),
            ("photo [1].jpg", "photo [1].jpg", true), ("[a-c]x", "Bx", true), ("[!a-c]x", "bx", false), ("[!a-c]x", "dx", true), ("*", "", true), ("[", "[", true), ("a[", "a[", true), ("[]", "[]", true), ("[a-", "[a-", true)] { assert_eq!(Name::new(p).fits(&n.encode_utf16().collect::<Vec<_>>()), fit, "{p} {n}"); }
        let mut b = Vec::new();
        braces("a/*.{jpg, png,{x,y}}", &mut b);
        assert_eq!(b.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), ["a/*.jpg", "a/*.png", "a/*.x", "a/*.y"].into());
        assert_eq!(several("Downloads/*.jpg;*.png"), ["Downloads/*.jpg", "Downloads/*.png"]);
        assert_eq!(several("Downloads/*.jpg, *.png"), ["Downloads/*.jpg", "Downloads/*.png"]);
        assert_eq!(several("Desktop/Lund, 2024/a;b.txt"), ["Desktop/Lund, 2024/a;b.txt"]);
        assert_eq!(several("a/*.{jpg,png}"), ["a/*.{jpg,png}"]);
    }
    #[test]
    fn as_a_command_means_them() {
        let means = |p: &str, n: &str| { let (up, name) = meant_by(Path::new(p)).unwrap(); assert_eq!(up, Path::new("C:\\x\\")); name.may_mean(&n.encode_utf16().collect::<Vec<_>>()) };
        for (p, n) in [("*.tmp", "a.tmp"), ("*.htm", "a.html"), ("a.*", "a"), ("????.iso", "a very long one.iso"), ("verylo*.iso", "Very long.iso"), ("*", "a"), ("LONGNA~1.*", "a long name.iso"), ("a*\\b.txt", "whatever"), ("photo [1].jpg", "photo [1].jpg"), ("photo [1].jpg", "photo 1.jpg"), ("[ab].iso", "B.iso"), ("a`[b*", "whatever")] { assert!(means(&format!("C:\\x\\{p}"), n), "{p} {n}"); }
        for (p, n) in [("*.tmp", "a.txt"), ("*.html", "a.htm"), ("b*.iso", "a.iso")] { assert!(!means(&format!("C:/x/{p}"), n), "{p} {n}"); }
        assert!(meant_by(Path::new("C:\\x\\a b.txt")).is_none());
    }
    #[test]
    fn as_people_and_models_write_it() {
        let d = Folder::new("list");
        for f in ["a.pdf", "b.PDF", "c.txt", "noending", "sub/d.pdf", "sub/deep/e.pdf", "sub/deep/f [1].jpg", "Lund, 2024/g.txt", ".git/h"] { d.file(f, f); }
        disk::mark(&d.file("hidden.pdf", ""), 2).unwrap();
        assert_eq!(names(&d, "*.pdf", false), ["a.pdf", "b.PDF"]);
        assert_eq!(names(&d, "", false), [".git", "Lund, 2024", "a.pdf", "b.PDF", "c.txt", "noending", "sub"]);
        assert_eq!(names(&d, "*.pdf", true), ["a.pdf", "b.PDF", "sub/d.pdf", "sub/deep/e.pdf"]);
        for p in ["**/*.pdf", "**\\*.pdf", "**.pdf"] { assert_eq!(names(&d, p, false), ["a.pdf", "b.PDF", "sub/d.pdf", "sub/deep/e.pdf"], "{p}"); }
        assert_eq!(names(&d, "sub/**", false), ["sub/d.pdf", "sub/deep", "sub/deep/e.pdf", "sub/deep/f [1].jpg"]);
        assert_eq!(names(&d, "s*/d*/*.{pdf,jpg}", false), ["sub/deep/e.pdf", "sub/deep/f [1].jpg"]);
        assert_eq!(names(&d, "**/deep/*", false), ["sub/deep/e.pdf", "sub/deep/f [1].jpg"]);
        assert_eq!(names(&d, "sub/deep/f [1].jpg", false), ["sub/deep/f [1].jpg"]);
        assert_eq!(names(&d, "hidden.pdf", false), ["hidden.pdf"]);
        assert_eq!(names(&d, "[ab].pdf", false), ["a.pdf", "b.PDF"]);
        assert_eq!(names(&d, "*.xyz", false), Vec::<String>::new());
        let e = list(&format!("{}\\c.txt", d.0.display()), false, 5, &Stop::new()).unwrap();
        assert_eq!((e[0].name.as_str(), e[0].ext.as_str(), e[0].size, e[0].is_folder), ("c.txt", "txt", 5, false));
        let no = |p: &str| list(&format!("{}\\{p}", d.0.display()), false, 5, &Stop::new()).unwrap_err();
        assert!(no("a.pfd").contains("\"a.pdf\"") && no("subb/*.pdf").contains("\"sub\""), "{} {}", no("a.pfd"), no("subb/*.pdf"));
        assert!(list("Desktop", false, 5, &Stop::new()).is_ok() && list("*.pdf", false, 5, &Stop::new()).is_ok());
    }
    #[test]
    fn newest_first_and_no_more_than_asked_for() {
        let d = Folder::new("newest");
        for i in 0..30 { let f = d.file(&format!("{i}.txt"), ""); std::fs::File::options().write(true).open(f).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + i * 60)).unwrap(); }
        let l = list(d.0.to_str().unwrap(), false, 3, &Stop::new()).unwrap();
        assert_eq!(l.iter().map(|e| (e.name.as_str(), e.changed)).collect::<Vec<_>>(), [("29.txt", 1_700_001_740_000.0), ("28.txt", 1_700_001_680_000.0), ("27.txt", 1_700_001_620_000.0)]);
    }
    #[test]
    fn links_are_told_of_and_not_followed() {
        let d = Folder::new("links");
        d.file("real/x.txt", "");
        d.junction("real/round", &d.0);
        d.junction("beside", &d.path("real"));
        assert_eq!(names(&d, "**/*.txt", false), ["real/x.txt"]);
        // Named as it is, it is what the person means.
        assert_eq!(names(&d, "beside/*.txt", false), ["beside/x.txt"]);
    }
    #[test]
    fn from_the_internet() {
        let d = Folder::new("foreign");
        let f = d.file("setup.exe", "x");
        let note = |s: &str| std::fs::write(format!("{}:Zone.Identifier", f.display()), s).unwrap();
        assert!(!is_foreign(&f));
        note("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/");
        assert!(is_foreign(&f));
        note("[ZoneTransfer]\r\nZoneId=0\r\n");
        assert!(!is_foreign(&f) && !is_foreign(&d.path("not there")));
    }
    #[test]
    fn a_stop_is_heard() {
        let s = Stop::new();
        s.set();
        let t = std::time::Instant::now();
        assert!(list("C:\\Windows\\**\\*", false, 10, &s).is_err() && t.elapsed() < Duration::from_millis(100));
    }
}
