//! What somebody else (a command, a program) changes in the folders it works in, noticed as it happens, and what was in a file before it.
//! Windows tells of each change together with the number of the file, so nothing has to be listed before or afterwards. What was in a file is had in
//! one of two ways. Read ahead: as much as there is time and room for, before the others begin; that asks nothing unusual of Windows. Or held: Windows
//! then lets whoever is about to write in it, move it or delete it wait until we have let go, and in that moment its contents are kept. That
//! costs less and leaves nothing out, but it is off unless it is asked for ([`hold_files`]).
use crate::disk::{self, Found, Key};
use crate::notes::{Kind, Note, Notes, Was, copy_of};
use crate::list::Name;
use crate::{Changed, paths};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read as _, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::obj;
use wf_base::stop::Stop;
use windows::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows::Wdk::Storage::FileSystem::*;
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, RtlNtStatusToDosError, UNICODE_STRING};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{PCWSTR, PWSTR};

/// So many files are held or read ahead at most.
const HELD: usize = 20_000;
/// The one who asks waits so long at most until each has been seen to: reading ahead 2,000 takes 90 to 160 ms, 20,000 take 670 to 920, and the next
/// time 12 and 100. (Holding them takes 42 and 350.) What is not done by then goes on meanwhile.
const WAIT: Duration = Duration::from_millis(800);
/// And so long for what is in the large ones, which are safe from being deleted by then.
const WAIT_MORE: Duration = Duration::from_millis(350);
/// Where less than this is done by then it is not the files that take the time but a computer that is busy: that is waited for longer.
const FEW: usize = 2000;
const MUCH: u64 = 64 << 20;
const PATIENT: Duration = Duration::from_millis(1500);
/// Up to here a file is copied into one that holds many, which is the quickest.
const SMALL: i64 = 1 << 20;
const LARGE: i64 = 512 << 20;
const IN_ALL: u64 = 2 << 30;
/// Measured on 16 processors, 20,000 files read ahead with 4, 8, 12 and 16: 1,500, 910, 720 and 670 ms.
const HANDS: usize = 16;

/// Read ahead: of one file, and of all in a request. What is larger than the last number gets a second name first, by which it is still there when
/// somebody deletes it or puts another one in its place, but not when they write in it; it is read when everything else is done.
const AHEAD: i64 = 8 << 20;
const AHEAD_IN_ALL: u64 = 256 << 20;
const AT_ONCE: i64 = 256 << 10;
const LINKED: usize = 2000;

/// Files are held by an oplock (REQUEST_OPLOCK_LEVEL_CACHE_READ and _HANDLE). A test computer went down while files were held this way (stop code
/// 0x1C6), and also when none were (0xE1), so it was probably that computer. That is not known, and so it is not for the computers of others.
static HOLDS: AtomicBool = AtomicBool::new(false);
/// Whether files that a command may change are held, and not read ahead. Never in a folder that a cloud keeps, and only on a disk of Windows' own.
pub fn hold_files(yes: bool) { HOLDS.store(yes, SeqCst); }
#[cfg(not(test))]
fn holds() -> bool { HOLDS.load(SeqCst) }
/// In the tests only where it is asked for, on a computer that is there for trying.
#[cfg(test)]
pub(crate) fn holds() -> bool { std::env::var_os("WF_HOLDS").is_some() || HOLDS.load(SeqCst) }

const ADDED: u32 = 1;
const REMOVED: u32 = 2;
const WRITTEN: u32 = 3;
const NAME_WAS: u32 = 4;
const NAME_IS: u32 = 5;
/// Why what is in a file could not be put back, whatever is done to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bare { /** It is larger than what is copied beforehand. */ Large, /** There was no time or no room for it, or somebody is writing in it at this moment. */ NotYet, /** It is never copied, as was asked for with [`crate::Keep::spare`]. */ Spared, /** It cannot be read, is a link, is hidden as a part of Windows, lies only in a cloud or on another computer, or nobody looks there. */ Unread }
/// One thing that Windows told of.
#[derive(Debug, Clone)]
pub(crate) struct Event { pub what: u32, pub path: PathBuf, /** On a disk that gives no numbers one of our own, with 0 for the disk. */ pub key: Key, pub is_folder: bool }
/// The old contents of a file.
#[derive(Debug, Clone)]
pub(crate) struct Copied { pub key: Key, pub path: PathBuf, pub kept: PathBuf, pub size: i64, pub written: i64, /** So many things had been told of when it was called that. */ pub after: usize }
impl Event { fn json(&self) -> Json { Json::List(vec![Json::from(self.what as i64), self.path.to_string_lossy().into_owned().into(), Json::from(self.key.drive), Json::from(self.key.id), Json::from(self.is_folder)]) }
    /// As it is told of when nobody can look at it. That something in a folder changed says nothing about the folder.
    pub fn told(&self) -> Option<Changed> { Some(match self.what { ADDED | NAME_IS => Changed::New, REMOVED | NAME_WAS => Changed::Gone, _ if self.is_folder => return None, _ => Changed::Other }(self.path.clone())) }
}
pub(crate) fn read_events(j: &Json) -> Vec<Event> {
    j.list().iter().filter_map(|e| Some(Event { what: u32::try_from(e.at("0").int()?).ok()?, path: PathBuf::from(e.at("1").str()?), key: Key { drive: u32::try_from(e.at("2").int()?).ok()?, id: e.at("3").int()? }, is_folder: e.at("4").is_true() })).collect()
}
impl Copied {
    fn json(&self) -> Json { obj! { "Drive": self.key.drive, "Id": self.key.id, "Path": self.path.to_string_lossy().into_owned(), "Kept": self.kept.to_string_lossy().into_owned(), "Size": self.size, "Written": self.written, "After": self.after } }
    pub fn read(j: &Json) -> Option<Copied> { Some(Copied { key: Key { drive: u32::try_from(j.get("Drive").int()?).ok()?, id: j.get("Id").int()? }, path: PathBuf::from(j.get("Path").str()?), kept: PathBuf::from(j.get("Kept").str()?), size: j.get("Size").int()?, written: j.get("Written").int()?, after: j.get("After").int().and_then(|n| usize::try_from(n).ok()).unwrap_or(0) }) }
    /// A second name for the file itself is worth nothing once that file has been written in.
    fn is_good(&self) -> bool { copy_of(&self.kept).is_some_and(|c| disk::at(&c.file).ok().flatten().is_some_and(|f| c.part.is_some() || (f.size, f.written) == (self.size, self.written))) }
}

#[repr(C)]
struct Guard { /** First, for it is what comes back. */ o: OVERLAPPED, out: REQUEST_OPLOCK_OUTPUT_BUFFER, key: Key, path: PathBuf, /** It had this name when so many things had been told of, from the beginning. */ after: usize }
/// A folder that Windows tells about.
struct Root { path: PathBuf, key: Key, is_deep: bool, dir: Option<File>, o: Box<OVERLAPPED>, room: Vec<u64>, /** How often it has been read. */ turns: u64, /** Its disk does not tell the numbers. */ is_plain: bool, names: HashMap<String, i64> }
unsafe impl Send for Root {}
#[derive(Clone, Copy)]
struct Way { drive: u32, may_hold: bool, /** Whatever has been changed after this is not what was there before. */ since: i64 }
/// As the folder told of it: its size and when it was written in.
type Known = Option<(i64, i64)>;
enum Job { /** With all that is below it or not. */ Folder(PathBuf, bool, Way), Files(Vec<(PathBuf, Key, Known)>, Way), /** One that was asked for by its name: read at once, whatever else lies there. */ Named(PathBuf, Key, Way), /** One that is large, unless it has been changed after this. */ Rest(PathBuf, Key, i64) }
/// What was in a file, read before anybody touched it: from where on in the file of all these and what it adds up to, or a second name that it was given.
#[derive(Clone)]
enum Early { At(u64, u64), Linked(PathBuf) }
struct Read { path: PathBuf, after: usize, size: i64, written: i64, what: Early }
/// Folders that got another name, each with how many things had been told of before.
#[derive(Default)]
struct Moves { was: HashMap<Key, PathBuf>, is: HashMap<Key, PathBuf>, all: Vec<(usize, PathBuf, PathBuf)> }
impl Moves {
    /// Each folder tells for itself, so the new name may come before the old one is gone.
    fn take(&mut self, i: usize, e: &Event) {
        match e.what {
            _ if !e.is_folder => {}
            REMOVED | NAME_WAS => if let Some(to) = self.is.remove(&e.key).filter(|to| *to != e.path) { self.all.push((i, e.path.clone(), to)); } else { self.was.insert(e.key, e.path.clone()); },
            ADDED | NAME_IS => if let Some(old) = self.was.remove(&e.key) { self.all.push((i, old, e.path.clone())); } else { self.is.insert(e.key, e.path.clone()); },
            _ => {}
        }
    }
    /// What it was called before all of them.
    fn back(&self, p: &Path) -> PathBuf { self.all.iter().rev().fold(p.to_path_buf(), |p, (_, from, to)| if disk::is_in(&p, to) { disk::moved_along(&p, to, from) } else { p }) }
}
/// All that a request has read ahead, in one file. What is still the same the next time is not read again. When the program is ended in the middle it
/// stays, and with the list of what is in it (see [`Shared::list`]) also that is found which nobody had the time to tell of.
#[derive(Default)]
pub(crate) struct Ahead { file: Mutex<Option<(Arc<File>, PathBuf)>>, is_closed: AtomicBool, end: AtomicU64, /** So much of it is what is in files now. */ used: AtomicU64, linked: AtomicUsize, known: Mutex<HashMap<Key, (i64, i64, Early)>> }
impl Ahead {
    /// Most of it is of no use any more, so it is better to begin anew.
    pub fn is_stale(&self) -> bool { let (end, used) = (self.end.load(SeqCst), self.used.swap(0, SeqCst)); end > AHEAD_IN_ALL / 2 && used < end / 2 }
    fn put(&self, place: &Path, b: &[u8]) -> Option<u64> {
        let from = self.end.fetch_add(b.len() as u64, SeqCst);
        if from + b.len() as u64 > AHEAD_IN_ALL { return None; }
        let f = {
            let mut f = lock(&self.file);
            if self.is_closed.load(SeqCst) { return None; }
            if f.is_none() { let p = place.join(format!("{AHEAD_IS}{}", disk::new_name(8))); *f = Some((Arc::new(std::fs::OpenOptions::new().read(true).write(true).create_new(true).attributes(FILE_ATTRIBUTE_TEMPORARY.0).open(disk::raw(&p)).ok()?), p)); }
            f.as_ref()?.0.clone()
        };
        let mut at = 0;
        while at < b.len() { match f.seek_write(b.get(at..)?, from + at as u64) { Ok(n) if n > 0 => at += n, _ => return None } }
        Some(from)
    }
    fn get(&self, from: u64, size: i64) -> Option<Vec<u8>> {
        let mut b = vec![0u8; usize::try_from(size).ok()?];
        if b.is_empty() { return Some(b); }
        let f = lock(&self.file).as_ref()?.0.clone();
        fill(&f, &mut b, from).then_some(b)
    }
    /// It is not needed any more, also when somebody is still about to write in it.
    pub fn close(&self) { self.is_closed.store(true, SeqCst); if let Some((_, p)) = lock(&self.file).take() { let _ = disk::unlink(&p); } }
}
fn fill(f: &File, b: &mut [u8], from: u64) -> bool {
    let mut at = 0;
    while let Some(rest) = b.get_mut(at..).filter(|r| !r.is_empty()) { match f.seek_read(rest, from + at as u64) { Ok(n) if n > 0 => at += n, _ => return false } }
    true
}
/// When the current goes, what was not on the disk yet is read as noughts later on.
fn sum(b: &[u8]) -> u64 {
    let (eights, rest) = b.as_chunks::<8>();
    let one = |h: u64, x: u64| (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    rest.iter().fold(eights.iter().fold(b.len() as u64 + 1, |h, e| one(h, u64::from_le_bytes(*e))), |h, x| one(h, *x as u64))
}
/// What the files are called in which it is, and in which the list of it is.
pub(crate) const AHEAD_IS: &str = "ahead-";
pub(crate) const EARLY_IS: &str = "early-";
#[derive(Default)]
struct Seen { events: Vec<Event>, /** So many were told of before these. */ before: usize, copied: Vec<Copied>, /** By the number, and by the path in small letters. */ early: HashMap<Key, Read>, early_at: HashMap<String, Key>, moves: Moves, /** Whose contents are kept already. */ had: HashSet<Key>, linked: HashSet<Key>, /** Somebody is reading it ahead already. One that is named and lies in a folder that is named comes twice, and a second name given twice makes the first reading look too old. */ begun: HashSet<Key>, is_blind: bool, /** Windows has left out some of what it had to tell since the last time. */ is_missed: bool }

/// By where the guard is. Whoever takes a file out closes it. No file is held twice.
#[derive(Default)]
struct Guards { files: HashMap<usize, File>, keys: HashSet<Key> }
impl Guards {
    /// As long as it stands in the list nobody else touches what is ours in it.
    fn at(&self, at: usize) -> Option<&Guard> { self.files.contains_key(&at).then(|| unsafe { &*(at as *const Guard) }) }
    fn take(&mut self, at: usize) -> Option<File> { let key = self.at(at)?.key; self.keys.remove(&key); self.files.remove(&at) }
}
struct Shared {
    port: usize, stop: Stop, notes: Arc<Notes>, place: PathBuf, copies: Arc<AtomicUsize>, /** What is neither read ahead nor held. */ spare: fn(&Path) -> bool, not_here: Vec<PathBuf>,
    roots: Vec<Mutex<Root>>, /** By the numbers of their disks something on each, by which files there are opened by theirs; and whether it is one that Windows itself takes care of. */ disks: Vec<(u32, File, bool)>, ahead: Arc<Ahead>, seen: Mutex<Seen>,
    guards: Mutex<Guards>, /** Asked of Windows and not come back yet. */ out: AtomicUsize, held: AtomicUsize,
    jobs: Mutex<VecDeque<Job>>, /** When there are no others. */ later: Mutex<VecDeque<Job>>, /** What has been read ahead, for whoever has to mend this when we were ended. */ list: Mutex<Option<File>>, list_at: PathBuf, clouds: Mutex<HashMap<PathBuf, bool>>, to_do: AtomicUsize, /** And of these for large files. */ large: AtomicUsize, hands: AtomicUsize,
    pack: Mutex<Option<(File, PathBuf, u64)>>, bytes: AtomicU64, is_over: AtomicBool,
}
impl Drop for Shared { fn drop(&mut self) { let _ = unsafe { CloseHandle(HANDLE(self.port as _)) }; } }
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

pub(crate) struct Watch(Arc<Shared>);
impl Drop for Watch { fn drop(&mut self) { self.0.over(); } }

impl Watch {
    /// Files and folders, also ones that are not there yet. `waits`: until all of it is read, as far as there is time.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(what: &[PathBuf], place: &Path, notes: Arc<Notes>, copies: Arc<AtomicUsize>, ahead: Arc<Ahead>, spare: fn(&Path) -> bool, waits: bool, stop: &Stop) -> Watch {
        let (mut is_blind, since) = (false, disk::clock());
        let (mut roots, mut jobs, mut tops) = (Vec::<(PathBuf, bool)>::new(), VecDeque::new(), Vec::new());
        let mut disks: Vec<(u32, File, bool)> = Vec::new();
        let mut way = |p: &Path, drive: u32| {
            if !disks.iter().any(|d| d.0 == drive) && let Some(f) = disk::top_of(p).and_then(|t| disk::hold(&t).ok()) && disk::about(&f).is_ok_and(|f| f.key.drive == drive) { let is_own = disk::is_ntfs(&f); disks.push((drive, f, is_own)); }
            Way { drive, may_hold: holds() && disks.iter().any(|d| d.0 == drive && d.2) && !disk::is_in_cloud(p), since }
        };
        let mut add = |p: &Path, is_deep: bool| if !roots.iter().any(|(r, deep)| *deep && disk::is_in(p, r) || !is_deep && disk::same(p, r)) { roots.retain(|(r, _)| !(is_deep && disk::is_in(r, p))); roots.push((p.into(), is_deep)); };
        for p in what {
            let its = p.clone();
            let look = move || disk::at(&its).ok().flatten().map(|f| if f.is_link { disk::behind(&its).ok().and_then(|p| Some((disk::at(&p).ok()??, p))) } else { Some((f, its.clone())) });
            let is_far = disk::is_far(p);
            // Contents are not fetched from another computer just in case.
            let found = if is_far { is_blind = true; let Some(f) = disk::aside(stop, Duration::from_secs(3), move |_| look()) else { continue }; f } else { look() };
            match found {
                Some(None) => {}
                Some(Some((f, p))) if f.is_folder => {
                    add(&p, true);
                    // For when it gets another name itself, or goes.
                    if let Some(up) = p.parent() { add(up, false); }
                    tops.push((p.clone(), f.key));
                    if !is_far { let way = way(&p, f.key.drive); jobs.push_back(Job::Folder(p.clone(), !is_all_there_is(&p), way)); }
                }
                Some(Some((f, p))) => { if let Some(up) = p.parent() { add(up, false); } if !is_far { let way = way(&p, f.key.drive); jobs.push_front(Job::Named(p, f.key, way)); } }
                None => if let Some(up) = p.ancestors().skip(1).find(|a| disk::at(a).ok().flatten().is_some_and(|f| f.is_folder)) { add(up, false); }
            }
        }
        // What the programs of this person write for themselves all the time, unless the work is in there.
        let own = |v: &str| std::env::var_os(v).map(PathBuf::from);
        let mut not_here: Vec<PathBuf> = [own("LOCALAPPDATA").and_then(|p| p.parent().map(Path::to_path_buf)), own("SystemRoot"), own("ProgramData")].into_iter().flatten().collect();
        for (r, _) in &roots { if let Some(drive) = r.ancestors().last() { not_here.extend(["$Recycle.Bin", "System Volume Information"].map(|n| drive.join(n))); } }
        not_here.retain(|n| !roots.iter().any(|(r, _)| disk::is_in(r, n)));
        // Where the copies are.
        not_here.extend(place.parent().map(Path::to_path_buf));
        let port = unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, None, 0, 0) }.map_or(0, |h| h.0 as usize);
        let roots = roots.into_iter().map(|(path, is_deep)| Mutex::new(Root { path, key: Key::default(), is_deep, dir: None, o: Box::default(), room: Vec::new(), turns: 0, is_plain: false, names: HashMap::new() })).collect();
        let n = jobs.len();
        let s = Arc::new(Shared { port, stop: stop.clone(), notes, place: place.into(), copies, spare, not_here, roots, disks, ahead, seen: Mutex::new(Seen { is_blind, ..Default::default() }), guards: Mutex::default(), out: AtomicUsize::new(0), held: AtomicUsize::new(0), jobs: Mutex::new(jobs), later: Mutex::default(), list: Mutex::default(), list_at: place.join(format!("{EARLY_IS}{}", disk::new_name(8))), clouds: Mutex::default(), to_do: AtomicUsize::new(n), large: AtomicUsize::new(0), hands: AtomicUsize::new(0), pack: Mutex::new(None), bytes: AtomicU64::new(0), is_over: AtomicBool::new(false) });
        let w = Watch(s.clone());
        let _ = s.notes.line(&w.line().with("Early", s.list_at.file_name().unwrap_or_default().to_string_lossy().into_owned()), false);
        s.list(&tops.iter().filter(|t| s.knows(t.1)).map(|t| line_of(&t.0, t.1, None, 0)).collect::<String>());
        for (i, r) in s.roots.iter().enumerate() { let mut r = lock(r); if !s.open(i, &mut r) { lock(&s.seen).is_blind = true; } }
        for _ in 0..3 { let s = s.clone(); let _ = std::thread::Builder::new().name("files-watch".into()).spawn(move || s.listen()); }
        s.clone().help();
        if waits { w.wait(); }
        w
    }
    /// Where the disks begin that have gone away under it: a stick was taken out, another computer does not answer any more.
    pub fn away(&self) -> Vec<PathBuf> {
        let (mut asked, mut out) = (HashSet::new(), Vec::new());
        for r in &self.0.roots {
            let (p, is_open) = { let r = lock(r); (r.path.clone(), r.dir.is_some()) };
            // As long as another computer still tells of what changes there, it is there.
            if disk::is_far(&p) && is_open || !asked.insert(disk::root_of(&p)) { continue; }
            out.extend(disk::away(&p));
        }
        out
    }
    /// The first thing there, or in it, that could not be put back as it is now, and why: nothing when all of it could. Only what was copied to the last
    /// byte counts. With `name` it is about what may be called so in that folder and below it, and about everything in folders that are called so.
    pub fn bare(&self, p: &Path, name: Option<&Name>, stop: &Stop) -> Option<(PathBuf, Bare)> {
        let s = &self.0;
        let (is_far, its) = (disk::is_far(p), p.to_path_buf());
        let found = if is_far { disk::aside(stop, Duration::from_secs(3), move |_| disk::at(&its).ok()).flatten() } else { disk::at(p).ok() };
        let Some(found) = found else { return Some((p.into(), Bare::Unread)) };
        let near = if found.is_some() { p.parent() } else { p.ancestors().skip(1).find(|a| s.roots.iter().any(|r| disk::same(&lock(r).path, a)) || disk::at(a).ok().flatten().is_some()) };
        // Whether somebody tells of what is done there. What lies behind a link is told of where it really is.
        let is_told = |p: &Path, deep: bool| !s.is_noise(p) && s.roots.iter().any(|r| { let r = lock(r); r.dir.is_some() && disk::is_in(p, &r.path) && (r.is_deep || !deep && disk::same(p, &r.path)) && !p.ancestors().take_while(|a| !disk::same(a, &r.path)).any(|a| disk::at(a).is_ok_and(|f| f.is_some_and(|f| f.is_link))) });
        let Some(f) = found else { return (!near.is_some_and(|n| is_told(n, false))).then(|| (p.into(), Bare::Unread)) };
        if is_far || f.is_link || f.is_away() { return Some((p.into(), Bare::Unread)); }
        let mut files = Vec::new();
        if !f.is_folder {
            if !near.is_some_and(|n| is_told(n, false)) || f.attributes & 6 == 6 { return Some((p.into(), Bare::Unread)); }
            files.push((p.to_path_buf(), f.key, f.size, f.written));
        } else {
            if !is_told(p, true) { return Some((p.into(), Bare::Unread)); }
                        let mut folders = vec![(p.to_path_buf(), name.is_none())];
            let mut wrong = None;
            while let Some((folder, all)) = folders.pop() {
                let done = disk::numbered(&folder, &mut |l| {
                    let is_meant = all || name.is_some_and(|n| n.may_mean(l.name));
                    let p = folder.join(OsString::from_wide(l.name));
                    if is_meant && (l.is_link || disk::is_away(l.attributes) || l.attributes & 6 == 6) || l.is_folder() && s.is_noise(&p) { wrong = Some((p, Bare::Unread)); } else if l.is_folder() { if !l.is_link { folders.push((p, is_meant)); } } else if is_meant { files.push((p, Key { drive: f.key.drive, id: l.id }, l.size, l.written)); }
                    if files.len() + folders.len() > HELD { wrong = Some((folder.clone(), Bare::NotYet)); }
                    wrong.is_none() && !stop.is_set()
                });
                if wrong.is_none() && (done.is_err() || stop.is_set()) { wrong = Some((folder, Bare::Unread)); }
                if wrong.is_some() { return wrong; }
            }
            for f in files.iter_mut().filter(|f| f.1.id == 0) { if let Ok(Some(a)) = disk::at(&f.0) { f.1 = a.key; } }
        }
        let seen = lock(&s.seen);
        let copied: HashMap<Key, &Copied> = seen.copied.iter().map(|c| (c.key, c)).collect();
        let is_whole = |k: &Key, now: (i64, i64)| match seen.early.get(k) { Some(r) => matches!(r.what, Early::At(..)) && (r.size, r.written) == now, None => copied.get(k).is_some_and(|c| (c.size, c.written) == now && copy_of(&c.kept).is_some_and(|c| c.part.is_some())) };
        let (p, _, size, _) = files.iter().find(|(_, k, size, written)| !is_whole(k, (*size, *written)))?;
        Some((p.clone(), if (s.spare)(p) { Bare::Spared } else if *size > AHEAD { Bare::Large } else if s.to_do.load(SeqCst) > 0 || s.ahead.end.load(SeqCst) + *size as u64 > AHEAD_IN_ALL || seen.copied.iter().any(|c| disk::same(&c.path, p)) { Bare::NotYet } else { Bare::Unread }))
    }
    /// Until all is held that is to be, but never long.
    fn wait(&self) {
        let (s, from) = (&self.0, Instant::now());
        loop {
            let (all, large) = (s.to_do.load(SeqCst), s.large.load(SeqCst));
            let most = if s.held.load(SeqCst) < FEW && s.ahead.end.load(SeqCst) < MUCH { PATIENT } else if all > large { WAIT } else { WAIT_MORE };
            if all == 0 || from.elapsed() > most || s.stop.is_set() { return; }
            std::thread::sleep(Duration::from_micros(300));
        }
    }
    /// For the notes: from here on what is told belongs to these.
    fn line(&self) -> Json { obj! { "Watch": Json::List(self.0.roots.iter().map(|r| lock(r).path.to_string_lossy().into_owned().into()).collect()) } }
    /// Everything that has been done up to now is heard. What Windows has been asked for is asked back: it then comes at once, with what there was to
    /// tell or with nothing. Twice, for something can have come between the answer and the next question.
    fn drain(&self) {
        let from = Instant::now();
        for _ in 0..2 {
            let turns: Vec<Option<u64>> = self.0.roots.iter().map(|r| { let r = lock(r); let dir = r.dir.as_ref()?; let _ = unsafe { CancelIoEx(disk::handle(dir), Some(&raw const *r.o)) }; Some(r.turns) }).collect();
            for (r, t) in self.0.roots.iter().zip(turns) {
                let Some(t) = t else { continue };
                loop {
                    { let r = lock(r); if r.dir.is_none() || r.turns > t { break; } }
                    if from.elapsed() > Duration::from_secs(2) { lock(&self.0.seen).is_blind = true; return; }
                    std::thread::sleep(Duration::from_micros(50));
                }
            }
        }
    }
    /// What happened since the last time, all the copies there are, and whether something was missed.
    pub fn so_far(&self) -> (Vec<Event>, Vec<Copied>, bool) { self.drain(); let mut s = lock(&self.0.seen); self.0.look_for(&mut s); let copied = s.copied.clone(); (self.0.taken(&mut s), copied, s.is_blind) }
    /// Those copies are in the notes proper now. The others are still waiting for what may come.
    pub fn go_on(&self, used: impl Fn(&Path) -> bool) {
        let from_here = self.line();
        let mut s = lock(&self.0.seen);
        s.copied.retain(|c| !used(&c.kept));
        // They may have gone along with a folder: what is told next starts from where they are now.
        for c in &mut s.copied { if disk::at(&c.path).ok().flatten().is_none_or(|f| f.key != c.key) && let Some(p) = elsewhere(&c.path, c.key, self.0.place.parent().unwrap_or(&self.0.place), Some(c)) { c.path = p; } }
        let _ = self.0.notes.line(&obj! { "Looked": true }, false);
        let _ = self.0.notes.line(&from_here, false);
        for c in &s.copied { let _ = self.0.notes.line(&obj! { "Copy": c.json() }, false); }
    }
    /// What happened since the last time was our own doing. What we have touched is held anew, as it is now.
    pub fn forget(&self) {
        let since = disk::clock();
        self.drain();
        let (mut again, mut written) = (Vec::new(), HashSet::new());
        {
            let mut s = lock(&self.0.seen);
            if std::mem::take(&mut s.is_missed) { for (k, p) in self.0.not_as_read(&s, None) { s.early.remove(&k); s.had.remove(&k); written.insert(p.clone()); again.push((p, false)); } }
            let events = self.0.taken(&mut s);
            #[cfg(test)]
            show("our own", &events, &s.copied);
            let (keys, places): (HashSet<Key>, HashSet<String>) = (events.iter().map(|e| e.key).collect(), events.iter().map(|e| disk::fold(&e.path)).collect());
            // What went along with a folder that we moved is no more theirs than that.
            let moved: Vec<&PathBuf> = events.iter().filter(|e| e.is_folder && matches!(e.what, REMOVED | NAME_WAS)).map(|e| &e.path).collect();
            let is_ours = |c: &Copied| keys.contains(&c.key) || places.contains(&disk::fold(&c.path)) || moved.iter().any(|m| disk::is_in(&c.path, m));
            let ours: Vec<Key> = s.copied.iter().filter(|c| is_ours(c)).map(|c| c.key).collect();
            s.copied.retain(|c| !is_ours(c));
            for k in &ours { s.had.remove(k); s.linked.remove(k); }
            s.begun.clear();
            for k in &keys { s.had.remove(k); s.linked.remove(k); }
            // What has been written in is read anew, also when it is as long as before and the clock of files says the same.
            written.extend(events.iter().filter(|e| !e.is_folder && e.what == WRITTEN).map(|e| e.path.clone()));
            let mut done = HashSet::new();
            for e in events.iter().rev() { if (!e.is_folder || matches!(e.what, ADDED | NAME_IS)) && done.insert(disk::fold(&e.path)) { again.push((e.path.clone(), e.is_folder)); } }
        }
        self.go_on(|_| false);
        if again.is_empty() { return; }
        for (p, is_folder) in again { if let Some(f) = disk::at(&p).ok().flatten().filter(|f| !f.is_link && !f.is_away()) { if written.contains(&p) { lock(&self.0.ahead.known).remove(&f.key); } let way = self.0.way(&p, f.key.drive, since); self.0.give(if is_folder { let is_deep = !is_all_there_is(&p); Job::Folder(p, is_deep, way) } else { Job::Files(vec![(p, f.key, Some((f.size, f.written)))], way) }); } }
        self.0.clone().help();
        self.wait();
    }
}
/// A whole disk or everything a person has: only what lies in it openly is held, or it would never come to an end.
fn is_all_there_is(p: &Path) -> bool { p.parent().is_none() || disk::is_in(&paths::home(), p) || ["SystemRoot", "ProgramFiles", "ProgramData"].iter().filter_map(std::env::var_os).any(|v| disk::is_in(Path::new(&v), p)) }

impl Shared {
    fn port(&self) -> HANDLE { HANDLE(self.port as _) }
    fn is_noise(&self, p: &Path) -> bool { self.not_here.iter().any(|n| disk::is_in(p, n)) }
    fn over(&self) {
        self.is_over.store(true, SeqCst);
        lock(&self.jobs).clear();
        lock(&self.later).clear();
        if lock(&self.list).take().is_some() { let _ = disk::unlink(&self.list_at); }
        for _ in 0..3 { let _ = unsafe { PostQueuedCompletionStatus(self.port(), 0, usize::MAX, None) }; }
    }

    // --- being told

    /// What was told of up to now, and with it goes what it was called before that: also what is held in a folder that has another name.
    fn taken(&self, s: &mut Seen) -> Vec<Event> {
        let events = std::mem::take(&mut s.events);
        s.before += events.len();
        for c in &mut s.copied { c.after = 0; }
        let moves = std::mem::take(&mut s.moves).all;
        if !moves.is_empty() {
            let along = |path: &mut PathBuf, after: usize| for (i, old, new) in &moves { if *i >= after && disk::is_in(path, old) { *path = disk::moved_along(path, old, new); } };
            for r in s.early.values_mut() { along(&mut r.path, r.after); }
            s.early_at = s.early.iter().map(|(k, r)| (disk::fold(&r.path), *k)).collect();
            let guards = lock(&self.guards);
            // Ours alone as long as the list is held: Windows writes in the first two parts of it only.
            for &at in guards.files.keys() { let (path, after) = unsafe { let g = at as *mut Guard; (&mut (*g).path, (*g).after) }; along(path, after); }
        }
        events
    }

    /// What Windows has said nothing of. Where a folder is gone, what lay in it is as well, and of a file that somebody else is reading at that moment it is told later or not at all.
    fn look_for(&self, s: &mut Seen) {
        if std::mem::take(&mut s.is_missed) { for (k, _) in self.not_as_read(s, None) { self.touched(s, k); } return; }
        if s.moves.was.is_empty() || s.early.is_empty() { return; }
        let gone: Vec<PathBuf> = s.moves.was.values().cloned().collect();
        let near = self.place.parent().unwrap_or(&self.place).to_path_buf();
        for (k, p) in self.not_as_read(s, Some(&gone)) { if elsewhere(&p, k, &near, None).is_none() { self.touched(s, k); } }
    }
    /// The files that are not what or where they were when they were read, as far as is known where that is now: all, or those in these folders.
    fn not_as_read(&self, s: &Seen, within: Option<&[PathBuf]>) -> Vec<(Key, PathBuf)> {
        s.early.iter().filter_map(|(k, r)| {
            let now = s.moves.all.iter().filter(|m| m.0 >= r.after).fold(r.path.clone(), |p, (_, from, to)| if disk::is_in(&p, from) { disk::moved_along(&p, from, to) } else { p });
            if within.is_some_and(|w| !w.iter().any(|g| disk::is_in(&now, g))) { return None; }
            let is_same = disk::at(&now).is_ok_and(|f| f.is_some_and(|f| (f.key == *k || !self.knows(*k)) && f.is_as(r.size, r.written)));
            (!is_same).then_some((*k, now))
        }).collect()
    }
    fn open(&self, i: usize, r: &mut Root) -> bool {
        let Ok(dir) = disk::open(&r.path, FILE_LIST_DIRECTORY.0, FILE_FLAG_OVERLAPPED.0) else { return false };
        r.key = disk::about(&dir).map(|f| f.key).unwrap_or_default();
        if unsafe { CreateIoCompletionPort(disk::handle(&dir), Some(self.port()), i + 1, 0) }.is_err() { return false; }
        // Over a network no more than this is taken.
        r.room = vec![0; if disk::is_far(&r.path) { 8 << 10 } else { 64 << 10 }];
        r.dir = Some(dir);
        if self.ask(r) { return true; }
        r.is_plain = true;
        self.ask(r)
    }
    fn ask(&self, r: &mut Root) -> bool {
        let Some(dir) = &r.dir else { return false };
        *r.o = OVERLAPPED::default();
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // The room and the mark lie still in memory, and are let go of only when they have come back.
        let asked = unsafe { ReadDirectoryChangesExW(disk::handle(dir), r.room.as_mut_ptr().cast(), (r.room.len() * 8) as u32, r.is_deep, filter, None, Some(&raw mut *r.o), None, if r.is_plain { ReadDirectoryNotifyInformation } else { ReadDirectoryNotifyExtendedInformation }) };
        if asked.is_ok() { self.out.fetch_add(1, SeqCst); }
        asked.is_ok()
    }
    /// Three do this, so that one large copy does not hold up the others. They go when it is over and everything has come back.
    fn listen(self: Arc<Self>) {
        let mut over_since: Option<Instant> = None;
        loop {
            let (mut bytes, mut key, mut o) = (0u32, 0usize, std::ptr::null_mut());
            let r = unsafe { GetQueuedCompletionStatus(self.port(), &mut bytes, &mut key, &mut o, if self.is_over.load(SeqCst) { 20 } else { 1000 }) };
            if !o.is_null() {
                if key == 0 { self.broke(o.cast()); } else if key != usize::MAX { self.told(key - 1, bytes, r.err().map(|e| disk::code(&disk::error(e)))); }
                self.out.fetch_sub(1, SeqCst);
            }
            if !self.is_over.load(SeqCst) { continue; }
            if over_since.is_none() {
                over_since = Some(Instant::now());
                for r in &self.roots { if let Some(d) = lock(r).dir.take() { drop(d); } }
            }
            // Again and again: a file that stays held here would keep everybody else waiting for it.
            self.let_go();
            if self.out.load(SeqCst) == 0 && self.hands.load(SeqCst) == 0 { return; }
            // Windows still has a pointer into it: then it is better to leave it lie.
            if over_since.is_some_and(|t| t.elapsed() > Duration::from_secs(20)) { std::mem::forget(self); return; }
        }
    }
    fn told(self: &Arc<Self>, i: usize, bytes: u32, wrong: Option<u32>) {
        let Some(root) = self.roots.get(i) else { return };
        let mut events = Vec::new();
        {
            let mut r = lock(root);
            r.turns += 1;
            let is_asked_back = wrong == Some(995);
            if self.is_over.load(SeqCst) { r.dir = None; return; }
            // It has been deleted itself. As long as we hold it, nothing else can take its name. What went with it is not always told of to the end: that is looked for.
            if wrong.is_some() && !is_asked_back { r.dir = None; lock(&self.seen).is_missed = true; return; }
            let mut is_blind = bytes == 0 && !is_asked_back;
            if bytes > 0 { if r.is_plain { r.read_plain(bytes as usize, &mut events) } else { r.read(bytes as usize, &mut events) } }
            events.retain(|e| !self.is_noise(&e.path));
            // Nobody waits then for an answer that will never come.
            if !self.ask(&mut r) && r.dir.take().is_some() { is_blind = true; }
            // Still held, so that they are written down in the order in which they came.
            if !events.is_empty() { let _ = self.notes.line(&obj! { "Seen": Json::List(events.iter().map(Event::json).collect()) }, false); }
            let mut s = lock(&self.seen);
            s.is_blind |= is_blind;
            s.is_missed |= is_blind;
            for e in &events {
                let i = s.before + s.events.len();
                s.moves.take(i, e);
                s.events.push(e.clone());
                if e.is_folder || s.early.is_empty() { continue; }
                self.touched(&mut s, e.key);
                // What was there before is not always told of.
                if matches!(e.what, ADDED | NAME_IS) { for p in [disk::fold(&e.path), disk::fold(&s.moves.back(&e.path))] { if let Some(k) = s.early_at.get(&p).copied().filter(|k| *k != e.key) { self.touched(&mut s, k); } } }
            }
        }
        for e in events.iter().filter(|e| matches!(e.what, ADDED | NAME_IS)) {
            if e.is_folder { for (n, r) in self.roots.iter().enumerate() { if n != i { let mut r = lock(r); if r.key == e.key { r.path = e.path.clone(); } } } }
            // Its copy is only a second name for it: when it is written in after this, that must be seen.
            else if lock(&self.seen).linked.contains(&e.key) { let way = self.way(&e.path, e.key.drive, i64::MAX); if way.may_hold { self.hold(&e.path, e.key, None, way, false, &mut String::new()); } }
        }
    }

    // --- holding files

    fn give(&self, j: Job) { self.to_do.fetch_add(1, SeqCst); lock(&self.jobs).push_back(j); }
    fn next(&self) -> Option<Job> { let j = lock(&self.jobs).pop_front(); j.or_else(|| lock(&self.later).pop_front()) }
    /// One more hand, as long as there is enough to do.
    fn help(self: Arc<Self>) {
        if lock(&self.jobs).is_empty() { return; }
        if self.hands.fetch_add(1, SeqCst) >= HANDS { self.hands.fetch_sub(1, SeqCst); return; }
        let me = self.clone();
        let is_there = std::thread::Builder::new().name("files-hold".into()).spawn(move || {
            while let Some(j) = me.next() { if lock(&me.jobs).len() + lock(&me.later).len() > 1 { me.clone().help(); } me.work_on(j); }
            me.hands.fetch_sub(1, SeqCst);
        }).is_ok();
        if !is_there { self.hands.fetch_sub(1, SeqCst); }
    }
    fn work_on(&self, j: Job) {
        match j {
            Job::Files(all, way) => { let mut lines = String::new(); for (p, k, known) in &all { if self.is_over.load(SeqCst) { break; } self.hold(p, *k, *known, way, false, &mut lines); } self.list(&lines); }
            Job::Named(p, k, way) => { let mut lines = String::new(); self.hold(&p, k, None, way, true, &mut lines); self.list(&lines); }
            Job::Rest(p, key, since) => { let mut lines = String::new(); if !self.is_over.load(SeqCst) { self.read_ahead(&p, key, None, since, (true, false), &mut lines); } self.list(&lines); self.large.fetch_sub(1, SeqCst); }
            Job::Folder(folder, is_deep, way) => {
                // A cloud may begin here, below where we began.
                let way = Way { may_hold: way.may_hold && !self.is_in_cloud(&folder), ..way };
                let (mut files, mut folders, mut hidden, mut lines) = (Vec::new(), Vec::new(), Vec::new(), String::new());
                let after = { let s = lock(&self.seen); s.before + s.events.len() };
                let _ = disk::numbered(&folder, &mut |l| {
                    if l.is_link || disk::is_away(l.attributes) || l.attributes & 6 == 6 { return true; }
                    let p = folder.join(OsString::from_wide(l.name));
                    if !l.is_folder() { let known = Some((l.size, l.written)); files.push((p, Key { drive: way.drive, id: l.id }, known)); } else if is_deep && !self.is_noise(&p) { lines.push_str(&line_of(&p, Key { drive: way.drive, id: l.id }, None, after)); if l.is_hidden() { &mut hidden } else { &mut folders }.push(p); }
                    !self.is_over.load(SeqCst) && self.held.load(SeqCst) < HELD
                });
                if self.knows(Key { drive: way.drive, id: 0 }) { self.list(&lines); }
                // Where there are too many for the time there is, first those that somebody has worked on last. What is hidden is seldom missed.
                files.sort_unstable_by_key(|f| std::cmp::Reverse(f.2.map(|k| k.1)));
                for some in files.chunks(64) { self.give(Job::Files(some.to_vec(), way)); }
                for p in folders.into_iter().chain(hidden) { self.give(Job::Folder(p, true, way)); }
            }
        }
        self.to_do.fetch_sub(1, SeqCst);
    }
    fn way(&self, p: &Path, drive: u32, since: i64) -> Way { Way { drive, may_hold: holds() && self.disks.iter().any(|d| d.0 == drive && d.2) && !disk::is_in_cloud(p), since } }
    /// Asked once for each folder.
    fn is_in_cloud(&self, folder: &Path) -> bool { if let Some(is) = lock(&self.clouds).get(folder) { return *is; } let is = disk::is_in_cloud(folder); lock(&self.clouds).insert(folder.into(), is); is }
    /// In one way or the other, what is in it now is there later on.
    fn hold(&self, p: &Path, mut key: Key, known: Known, way: Way, is_named: bool, lines: &mut String) {
        if self.held.load(SeqCst) >= HELD || (self.spare)(p) { return; }
        if key.id == 0 { let Ok(Some(f)) = disk::at(p) else { return }; key = f.key; }
        if !way.may_hold { return self.read_ahead(p, key, known, way.since, (false, is_named), lines); }
        if !lock(&self.guards).keys.insert(key) { return; }
        if !self.hold_now(p, key, way.since) { lock(&self.guards).keys.remove(&key); }
    }
    /// Whether a file there is known again by its number, whatever it is called.
    fn knows(&self, key: Key) -> bool { self.disks.iter().any(|d| d.0 == key.drive && d.2) }
    /// One line for each, a few dozen at a time.
    fn list(&self, lines: &str) {
        let mut l = lock(&self.list);
        if lines.is_empty() || self.is_over.load(SeqCst) { return; }
        if l.is_none() { *l = std::fs::OpenOptions::new().append(true).create_new(true).attributes(FILE_ATTRIBUTE_TEMPORARY.0).open(disk::raw(&self.list_at)).ok(); }
        if let Some(f) = l.as_mut() { let _ = f.write_all(lines.as_bytes()); }
    }
    fn read_ahead(&self, p: &Path, key: Key, known: Known, since: i64, (is_rest, is_named): (bool, bool), lines: &mut String) {
        let after = { let mut s = lock(&self.seen); if s.had.contains(&key) || s.early.get(&key).is_some_and(|r| !is_rest || matches!(r.what, Early::At(..))) || !is_rest && !s.begun.insert(key) { return; } s.before + s.events.len() };
        let read = self.early(p, key, known, since, is_rest, if is_named { AHEAD } else { AT_ONCE });
        let Some((size, written, what)) = read else { lock(&self.seen).begun.remove(&key); return };
        if self.knows(key) { lines.push_str(&line_of(p, key, Some((size, written, &what)), after)); }
        let mut s = lock(&self.seen);
        if let Some(r) = s.early.get_mut(&key) { if (r.size, r.written) != (size, written) { return; } if let Early::Linked(old) = std::mem::replace(&mut r.what, what) { let _ = disk::unlink(&old); self.ahead.linked.fetch_sub(1, SeqCst); } return; }
        if s.had.contains(&key) { return; }
        self.held.fetch_add(1, SeqCst);
        // Whoever came while it was being read was told of when it was not here yet.
        let is_touched = s.events.iter().skip(after.saturating_sub(s.before)).any(|e| e.key == key || disk::same(&e.path, p));
        s.early_at.insert(disk::fold(p), key);
        s.early.insert(key, Read { path: p.into(), after, size, written, what });
        // Where files have no numbers they are not known again by them.
        if is_touched || !self.knows(key) { self.touched(&mut s, key); }
    }
    /// What is in it, when nobody has changed it since then.
    fn early(&self, p: &Path, key: Key, known: Known, since: i64, is_rest: bool, at_once: i64) -> Option<(i64, i64, Early)> {
        let later = |since: i64| { self.to_do.fetch_add(1, SeqCst); self.large.fetch_add(1, SeqCst); lock(&self.later).push_back(Job::Rest(p.into(), key, since)); };
        let has_room = |size: i64| self.ahead.end.load(SeqCst) + size as u64 <= AHEAD_IN_ALL;
        // What was found the last time.
        if let Some(k) = known && let Some(o) = lock(&self.ahead.known).get(&key).filter(|o| (o.0, o.1) == k).cloned() {
            match &o.2 { Early::At(..) => { self.ahead.used.fetch_add(o.0 as u64, SeqCst); } Early::Linked(kept) => if o.0 <= AHEAD && has_room(o.0) && let Ok(f) = disk::hold(kept) { later(disk::touched(&f)); } }
            return Some(o);
        }
        // By its number where that goes: opened by name it would be in the way of whoever wants to give the folder another one. It is never fetched.
        let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN;
        let f = self.disks.iter().find(|d| d.0 == key.drive).and_then(|d| disk::by_number(&d.1, key.id, FILE_GENERIC_READ.0, flags).ok()).or_else(|| disk::open(p, FILE_GENERIC_READ.0, flags.0).ok())?;
        let a = disk::about(&f).ok().filter(|a| a.key == key && !a.is_folder && !a.is_link && !a.is_away() && disk::touched(&f) <= since)?;
        // On a stick the clock of files stands still for two seconds: what was written in just now may be written in again, and look the same.
        let known = |what: Early| { let x = (a.size, a.written, what); if self.knows(key) || disk::clock() - a.written > 30_000_000 { lock(&self.ahead.known).insert(key, x.clone()); } x };
        if !is_rest && (a.size > at_once || !has_room(a.size)) {
            drop(f);
            let linked = || {
                if self.ahead.linked.load(SeqCst) >= LINKED || p.parent().is_none_or(|up| self.is_in_cloud(up)) { return None; }
                let kept = self.place.join(self.copies.fetch_add(1, SeqCst).to_string());
                disk::link(p, &kept).ok()?;
                self.ahead.linked.fetch_add(1, SeqCst);
                let f = disk::hold(&kept).ok()?;
                if disk::about(&f).is_ok_and(|k| k.key == key && k.is_as(a.size, a.written)) { return Some((kept, disk::touched(&f))); }
                let _ = disk::unlink(&kept);
                None
            };
            let l = linked();
            if a.size <= AHEAD && has_room(a.size) { later(l.as_ref().map_or(since, |l| l.1)); }
            return l.map(|l| known(Early::Linked(l.0)));
        }
        if a.size > AHEAD || !has_room(a.size) { return None; }
        let mut b = Vec::with_capacity(a.size as usize);
        (&f).take(a.size as u64 + 1).read_to_end(&mut b).ok()?;
        if b.len() as i64 != a.size || disk::about(&f).ok().is_none_or(|n| !n.is_as(a.size, a.written)) { return None; }
        let from = self.ahead.put(&self.place, &b)?;
        self.ahead.used.fetch_add(a.size as u64, SeqCst);
        Some(known(Early::At(from, sum(&b))))
    }
    /// Somebody has done something with it: what was in it goes to the copies.
    fn touched(&self, s: &mut Seen, key: Key) {
        let Some(r) = s.early.remove(&key) else { return };
        if !s.had.insert(key) { return; }
        let kept = match r.what { Early::Linked(p) => { lock(&self.ahead.known).remove(&key); self.ahead.linked.fetch_sub(1, SeqCst); Some(p) } Early::At(from, _) => self.ahead.get(from, r.size).and_then(|b| self.pack(&b)) };
        self.keep_in(s, &r.path, r.after, &Found { key, size: r.size, written: r.written, ..Default::default() }, kept);
    }
    /// Reading it and looking at it goes on as ever. Whoever wants more waits until we have let go of it.
    fn hold_now(&self, p: &Path, key: Key, since: i64) -> bool {
        let after = { let s = lock(&self.seen); s.before + s.events.len() };
        // By its number, and not through the folder it is in: then that can get another name while it is held, and nobody is asked. Whoever moves a
        // folder with files in it that are held by name has to wait for each, and is turned away in the end by the last one that is being closed.
        // Opened and held in one: between the two whoever writes in it would be told that somebody has it (7 in 100 of those who came just then).
        // CreateFileW and OpenFileById take no notice of being asked for that, and do not say so.
        let by_number = |near: &File, in_one: bool| -> Result<HANDLE, u32> {
            let mut id = key.id;
            let name = UNICODE_STRING { Length: 8, MaximumLength: 8, Buffer: PWSTR((&raw mut id).cast()) };
            let what = OBJECT_ATTRIBUTES { Length: size_of::<OBJECT_ATTRIBUTES>() as u32, RootDirectory: disk::handle(near), ObjectName: &name, ..Default::default() };
            let how = FILE_OPEN_BY_FILE_ID | FILE_NON_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_OPEN_NO_RECALL | if in_one { FILE_OPEN_REQUIRING_OPLOCK } else { Default::default() };
            let (mut h, mut s) = (HANDLE::default(), IO_STATUS_BLOCK::default());
            let r = unsafe { NtCreateFile(&mut h, FILE_GENERIC_READ, &what, &mut s, None, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_OPEN, how, None, 0) };
            if r.is_ok() { Ok(h) } else { Err(unsafe { RtlNtStatusToDosError(r) }) }
        };
        // A disk that does not know of it says so.
        let cannot = |e: u32| matches!(e, 1 | 50 | 87);
        let Some((_, near, _)) = self.disks.iter().find(|d| d.0 == key.drive) else { return false };
        let h = by_number(near, true).or_else(|e| if cannot(e) { by_number(near, false) } else { Err(e) });
        let h = match h {
            Ok(h) => h,
            // Somebody has it open for writing already. What is in it now is kept right away, when it is small.
            Err(e) => { if e == 32 && let Ok(f) = std::fs::File::open(disk::raw(p)) && let Ok(a) = disk::about(&f) && a.size <= SMALL && !a.is_away() && disk::touched(&f) <= since { let mut b = Vec::new(); if std::io::Read::read_to_end(&mut &f, &mut b).is_ok() && b.len() as i64 == a.size { let k = self.pack(&b); self.keep(p, after, &a, k); } } return false; }
        };
        let file = unsafe { File::from_raw_handle(h.0) };
        // What is in it is not what was there before.
        if disk::touched(&file) > since { return false; }
        if unsafe { CreateIoCompletionPort(h, Some(self.port()), 0, 0) }.is_err() { return false; }
        let g = Box::into_raw(Box::new(Guard { o: OVERLAPPED::default(), out: REQUEST_OPLOCK_OUTPUT_BUFFER::default(), key, path: p.into(), after }));
        lock(&self.guards).files.insert(g as usize, file);
        self.held.fetch_add(1, SeqCst);
        self.out.fetch_add(1, SeqCst);
        let ask = REQUEST_OPLOCK_INPUT_BUFFER { StructureVersion: 1, StructureLength: size_of::<REQUEST_OPLOCK_INPUT_BUFFER>() as u16, RequestedOplockLevel: OPLOCK_LEVEL_CACHE_READ | OPLOCK_LEVEL_CACHE_HANDLE, Flags: REQUEST_OPLOCK_INPUT_FLAG_REQUEST };
        // The box is Windows' until it comes back through the port.
        let r = unsafe { DeviceIoControl(h, FSCTL_REQUEST_OPLOCK, Some((&raw const ask).cast()), size_of_val(&ask) as u32, Some((&raw mut (*g).out).cast()), size_of::<REQUEST_OPLOCK_OUTPUT_BUFFER>() as u32, None, Some(g.cast())) };
        if r.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            self.out.fetch_sub(1, SeqCst);
            self.held.fetch_sub(1, SeqCst);
            let file = lock(&self.guards).take(g as usize);
            drop((file, unsafe { Box::from_raw(g) }));
            return true;
        }
        // It may have been over while this was done. Then nobody would look after it.
        if self.is_over.load(SeqCst) && let Some(f) = lock(&self.guards).take(g as usize) { self.held.fetch_sub(1, SeqCst); drop(f); }
        true
    }
    /// Somebody wants more than to read it, and waits.
    fn broke(&self, g: *mut Guard) {
        let file = lock(&self.guards).take(g as usize);
        let g = unsafe { Box::from_raw(g) };
        let Some(file) = file else { return };
        self.held.fetch_sub(1, SeqCst);
        if self.is_over.load(SeqCst) { return; }
        let Ok(f) = disk::about(&file) else { return };
        let is_told = g.out.Flags & REQUEST_OPLOCK_OUTPUT_FLAG_MODES_PROVIDED != 0;
        // Writes, adds to it, may do everything.
        let writes = is_told && g.out.AccessMode & 0x5200_0006 != 0;
        let is_mine = { let mut s = lock(&self.seen); s.had.insert(f.key) || s.linked.contains(&f.key) && writes };
        if is_mine {
            let kept = if self.bytes.load(SeqCst) + f.size as u64 > IN_ALL && writes { None } else if f.size <= SMALL { read(&file, f.size as usize).and_then(|b| self.pack(&b)) } else { disk::path_of(&file).ok().and_then(|p| self.apart(&p, &f, writes)) };
            self.keep(&g.path, g.after, &f, kept);
        }
        drop(file);
    }
    fn let_go(&self) {
        let all: Vec<File> = std::mem::take(&mut *lock(&self.guards)).files.into_values().collect();
        self.held.fetch_sub(all.len(), SeqCst);
        let_go_of(all);
    }
}
/// Many are closed by several hands, for somebody is waiting.
fn let_go_of(mut all: Vec<File>) {
    let each = (all.len() / HANDS + 1).max(50);
    std::thread::scope(|s| while all.len() > each { let some = all.split_off(all.len() - each); if std::thread::Builder::new().spawn_scoped(s, move || drop(some)).is_err() { break; } });
}
impl Shared {
    fn pack(&self, b: &[u8]) -> Option<PathBuf> {
        let mut pack = lock(&self.pack);
        if pack.is_none() { let p = self.place.join(format!("pack{}", self.copies.fetch_add(1, SeqCst))); *pack = Some((std::fs::OpenOptions::new().append(true).create_new(true).open(disk::raw(&p)).ok()?, p, 0)); }
        let (f, p, at) = pack.as_mut()?;
        if f.write_all(b).is_err() { *pack = None; return None; }
        let kept = format!("{}#{at}+{}", p.display(), b.len());
        *at += b.len() as u64;
        self.bytes.fetch_add(b.len() as u64, SeqCst);
        Some(kept.into())
    }
    fn apart(&self, p: &Path, f: &Found, writes: bool) -> Option<PathBuf> {
        let kept = self.place.join(self.copies.fetch_add(1, SeqCst).to_string());
        if !writes && disk::link(p, &kept).is_ok() { lock(&self.seen).linked.insert(f.key); return Some(kept); }
        if f.size > LARGE || self.bytes.load(SeqCst) + f.size as u64 > IN_ALL { return None; }
        self.bytes.fetch_add(f.size as u64, SeqCst);
        disk::copy_now(p, &kept, &self.is_over).ok()?;
        let _ = disk::mark(&kept, FILE_ATTRIBUTE_NORMAL.0);
        lock(&self.seen).linked.remove(&f.key);
        Some(kept)
    }
    /// `p` is what it was called after so many things had been told of.
    fn keep(&self, p: &Path, after: usize, f: &Found, kept: Option<PathBuf>) { self.keep_in(&mut lock(&self.seen), p, after, f, kept); }
    fn keep_in(&self, s: &mut Seen, p: &Path, after: usize, f: &Found, kept: Option<PathBuf>) {
        let Some(kept) = kept else { s.had.remove(&f.key); return };
        let c = Copied { key: f.key, path: p.into(), kept, size: f.size, written: f.written, after: after.saturating_sub(s.before) };
        let _ = self.notes.line(&obj! { "Copy": c.json() }, false);
        s.had.insert(f.key);
        s.copied.push(c);
    }
}
/// Through the handle that holds it, which is one that does not wait by itself.
fn read(f: &File, size: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; size];
    if size == 0 { return Some(b); }
    let e = unsafe { CreateEventW(None, true, false, None) }.ok()?;
    // With its lowest bit set it does not come through the port.
    let mut o = OVERLAPPED { hEvent: HANDLE((e.0 as usize | 1) as _), ..Default::default() };
    let mut n = 0u32;
    let h = disk::handle(f);
    let asked = unsafe { ReadFile(h, Some(&mut b), None, Some(&raw mut o)) };
    let r = if asked.is_ok() || asked.is_err_and(|e| e.code() == ERROR_IO_PENDING.to_hresult()) { unsafe { GetOverlappedResult(h, &o, &mut n, true) }.is_ok() } else { false };
    let _ = unsafe { CloseHandle(e) };
    (r && n as usize == size).then_some(b)
}

impl Root {
    fn read(&mut self, bytes: usize, out: &mut Vec<Event>) {
        const NAME: usize = std::mem::offset_of!(FILE_NOTIFY_EXTENDED_INFORMATION, FileName);
        let (mut at, end) = (0, bytes.min(self.room.len() * 8));
        // With a name of one letter it is shorter than Windows' own description of it.
        while at + NAME < end && at + size_of::<FILE_NOTIFY_EXTENDED_INFORMATION>() <= self.room.len() * 8 {
            // Windows puts each at a multiple of four, which is less than what is in it asks for.
            let (i, name) = unsafe { let p = self.room.as_ptr().cast::<u8>().add(at); let i = p.cast::<FILE_NOTIFY_EXTENDED_INFORMATION>().read_unaligned(); (i, std::slice::from_raw_parts(p.add(NAME).cast::<u16>(), (i.FileNameLength as usize).min(end - at - NAME) / 2)) };
            // Hidden and of the system: what Windows and OneDrive keep for themselves.
            if i.FileAttributes & 6 != 6 { out.push(Event { what: i.Action.0, path: self.path.join(OsString::from_wide(name)), key: Key { drive: self.key.drive, id: i.FileId }, is_folder: i.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 }); }
            if i.NextEntryOffset == 0 { break; }
            at += i.NextEntryOffset as usize;
        }
    }
    /// A disk that does not tell the numbers of its files: they get one of ours, for as long as they can be followed by name.
    fn read_plain(&mut self, bytes: usize, out: &mut Vec<Event>) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        const NAME: usize = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
        let (mut at, end) = (0, bytes.min(self.room.len() * 8));
        let mut on_its_way = None;
        while at + NAME < end && at + size_of::<FILE_NOTIFY_INFORMATION>() <= self.room.len() * 8 {
            let (i, name) = unsafe { let p = self.room.as_ptr().cast::<u8>().add(at); let i = p.cast::<FILE_NOTIFY_INFORMATION>().read_unaligned(); (i, std::slice::from_raw_parts(p.add(NAME).cast::<u16>(), (i.FileNameLength as usize).min(end - at - NAME) / 2)) };
            let (path, what) = (self.path.join(OsString::from_wide(name)), i.Action.0);
            let name = disk::fold(&path);
            let known = match what { ADDED => None, NAME_IS => on_its_way.take(), REMOVED | NAME_WAS => self.names.remove(&name), _ => self.names.get(&name).copied() };
            let id = known.unwrap_or_else(|| NEXT.fetch_add(1, SeqCst) as i64);
            match what { NAME_WAS => on_its_way = Some(id), REMOVED => {} _ => { self.names.insert(name, id); } }
            let is_folder = disk::at(&path).ok().flatten().is_some_and(|f| f.is_folder);
            out.push(Event { what, path, key: Key { drive: 0, id }, is_folder });
            if i.NextEntryOffset == 0 { break; }
            at += i.NextEntryOffset as usize;
        }
    }
}

/// A line of the list: a folder, or a file with what was in it.
fn line_of(p: &Path, key: Key, file: Option<(i64, i64, &Early)>, after: usize) -> String {
    // One that cannot be written down is better left out than called something else.
    let Some(name) = p.to_str() else { return String::new() };
    let mut all: Vec<Json> = vec![name.into(), Json::from(key.drive), Json::from(key.id), Json::from(after)];
    if let Some((size, written, what)) = file { all.extend([Json::from(size), Json::from(written)]); all.extend(match what { Early::At(from, sum) => vec![Json::from(*from as i64), Json::from(*sum as i64)], Early::Linked(k) => vec![k.file_name().unwrap_or_default().to_string_lossy().into_owned().into()] }); }
    format!("{}\n", Json::List(all))
}
/// All that was told of while one list held, and what was copied, each with how many things had been told of by then.
#[derive(Default)]
pub(crate) struct Told { pub list: Option<PathBuf>, pub events: Vec<Event>, pub copied: Vec<(Key, usize)>, /** So many of them are in the notes proper. */ pub before: usize }
impl Told {
    /// What Windows had no time to tell of before we were ended, found by the list: what is told of folders that are not where they were, and the
    /// copies of files that are not what or where they were. What somebody has done after `ended` is their own work.
    pub fn more(&self, place: &Path, own: &[PathBuf], ended: i64) -> (Vec<Event>, Vec<Copied>) {
        let (mut events, mut copies) = (self.events.get(self.before..).unwrap_or_default().to_vec(), Vec::new());
        // What we were doing ourselves stands in the notes.
        let is_own = |p: &Path| own.iter().any(|o| disk::is_in(p, o));
        events.retain(|e| !is_own(&e.path));
        let Some(list) = self.list.as_ref().and_then(|l| std::fs::read(disk::raw(l)).ok()) else { return (events, copies) };
        let ahead = std::fs::read_dir(disk::raw(place)).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(AHEAD_IS)).filter_map(|e| { let p = place.join(e.file_name()); Some((File::open(disk::raw(&p)).ok()?, p)) }).collect::<Vec<_>>();
        struct Its { size: i64, written: i64, at: Option<(i64, i64)>, linked: Option<PathBuf> }
        struct One { path: PathBuf, key: Key, after: usize, file: Option<Its> }
        let read = |l: &str| -> Option<One> {
            let j = Json::parse(l).ok()?;
            let n = |i: &str| j.at(i).int();
            let file = if j.list().len() > 4 { Some(Its { size: n("4")?, written: n("5")?, at: n("6").zip(n("7")), linked: j.at("6").str().filter(|s| s.chars().all(|c| c.is_ascii_digit())).map(|s| place.join(s)) }) } else { None };
            Some(One { path: PathBuf::from(j.at("0").str()?), key: Key { drive: u32::try_from(n("1")?).ok()?, id: n("2")? }, after: usize::try_from(n("3")?).ok()?, file })
        };
        // The last that was written of each holds.
        let mut all: HashMap<Key, One> = HashMap::new();
        for l in String::from_utf8_lossy(&list).lines() { if let Some(o) = read(l) { all.insert(o.key, o); } }
        for (k, n) in &self.copied { if all.get(k).is_some_and(|o| o.after < *n) { all.remove(k); } }
        let mut noted = Moves::default();
        for (i, e) in self.events.iter().take(self.before).enumerate() { noted.take(i, e); }
        // What each was called when the last of the notes proper were written.
        for o in all.values_mut() { for (i, old, new) in &noted.all { if *i >= o.after && disk::is_in(&o.path, old) { o.path = disk::moved_along(&o.path, old, new); } } o.after = o.after.saturating_sub(self.before); }
        let mut all: Vec<One> = all.into_values().filter(|o| !is_own(&o.path)).collect();
        all.sort_by_key(|o| (o.file.is_some(), o.path.as_os_str().len()));
        // Only half of it was told: it went, but not where to.
        let up = place.parent().unwrap_or(place);
        let mut last: HashMap<Key, &Event> = HashMap::new();
        for e in events.iter().filter(|e| e.is_folder && e.what != WRITTEN) { last.insert(e.key, e); }
        let halves: Vec<Event> = last.values().filter(|e| matches!(e.what, REMOVED | NAME_WAS)).filter_map(|e| Some(Event { what: ADDED, path: elsewhere(&e.path, e.key, up, None)?, key: e.key, is_folder: true })).collect();
        let is_told: HashSet<Key> = last.keys().copied().collect();
        events.extend(halves);
        let mut moves: Vec<(PathBuf, PathBuf)> = { let mut m = Moves::default(); for (i, e) in events.iter().enumerate() { m.take(i, e); } m.all.into_iter().map(|(_, f, t)| (f, t)).collect() };
        let is_later = |p: &Path| disk::hold(p).is_ok_and(|f| disk::touched(&f) > ended);
        for o in all {
            let now = moves.iter().fold(o.path.clone(), |p, (f, t)| if disk::is_in(&p, f) { disk::moved_along(&p, f, t) } else { p });
            let there = disk::at(&now).ok().flatten().filter(|f| f.key == o.key);
            // It went with a folder that stands in the notes already.
            if there.is_none() && noted.was.values().any(|w| disk::is_in(&o.path, w)) { continue; }
            let Some(Its { size, written, at, linked }) = o.file else {
                if there.is_some() || is_told.contains(&o.key) { continue; }
                let gone = Event { what: REMOVED, path: now.clone(), key: o.key, is_folder: true };
                if let Some(to) = elsewhere(&now, o.key, up, None) { if is_later(&to) { continue; } events.extend([gone.clone(), Event { what: ADDED, path: to.clone(), ..gone }]); moves.push((now, to)); } else { events.push(gone); }
                continue;
            };
            if there.is_some_and(|f| (f.size, f.written) == (size, written) || f.written > ended) || there.is_none() && elsewhere(&now, o.key, up, None).is_some_and(|p| is_later(&p)) { continue; }
            let kept = match (linked, at) {
                (Some(l), _) => Some(l),
                (_, Some((from, is))) => ahead.iter().find_map(|(f, p)| { let mut b = vec![0u8; usize::try_from(size).ok().filter(|s| *s as i64 <= AHEAD)?]; (fill(f, &mut b, u64::try_from(from).ok()?) && sum(&b) as i64 == is).then(|| PathBuf::from(format!("{}#{from}+{size}", p.display()))) }),
                _ => None,
            };
            if let Some(kept) = kept { copies.push(Copied { key: o.key, path: o.path, kept, size, written, after: o.after }); }
        }
        (events, copies)
    }
}
/// Out of the file with everything into one of their own, before that goes.
pub(crate) fn take_out(notes: &mut [Note], place: &Path) -> bool {
    let mut to: Option<(File, PathBuf, u64)> = None;
    for n in notes {
        let Some(c) = n.kept.as_deref().and_then(copy_of).filter(|c| c.file.file_name().is_some_and(|n| n.to_string_lossy().starts_with(AHEAD_IS))) else { continue };
        let Some((from, long)) = c.part else { continue };
        let mut one = || -> Option<PathBuf> {
            let mut b = vec![0u8; usize::try_from(long).ok()?];
            if !fill(&File::open(disk::raw(&c.file)).ok()?, &mut b, from) { return None; }
            if to.is_none() { let p = (0..).map(|i| place.join(format!("pack{i}"))).find(|p| !disk::raw(p).exists())?; to = Some((std::fs::OpenOptions::new().append(true).create_new(true).open(disk::raw(&p)).ok()?, p, 0)); }
            let (f, p, at) = to.as_mut()?;
            f.write_all(&b).ok()?;
            let kept = format!("{}#{at}+{long}", p.display());
            *at += long;
            Some(kept.into())
        };
        let Some(kept) = one() else { return false };
        n.kept = Some(kept);
    }
    to.is_none_or(|(f, ..)| f.sync_all().is_ok())
}

/// Where the file with this number is now. The second name that we gave it does not count.
fn elsewhere(near: &Path, key: Key, place: &Path, copy: Option<&Copied>) -> Option<PathBuf> {
    let is_ours = |p: &Path| disk::is_in(p, place);
    if let Some(c) = copy && disk::at(&c.kept).ok().flatten().is_some_and(|f| f.key == key) { return names(&c.kept).into_iter().find(|p| !is_ours(p)); }
    let hint = near.ancestors().skip(1).find_map(|a| disk::hold(a).ok())?;
    if disk::about(&hint).ok()?.key.drive != key.drive { return None; }
    let id = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: key.id } };
    let h = unsafe { OpenFileById(disk::handle(&hint), &id, FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT) }.ok()?;
    let p = disk::path_of(&unsafe { File::from_raw_handle(h.0) }).ok()?;
    // One that is deleted while somebody still reads it, a guard against viruses mostly, lies in a folder of Windows' own until they let go of it: it is gone.
    if p.components().nth(2).is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("$Extend")) || disk::at(&p).ok().flatten().is_none_or(|f| f.key != key) { return None; }
    if is_ours(&p) { names(&p).into_iter().find(|p| !is_ours(p)) } else { Some(p) }
}
/// All the names that one file has.
fn names(p: &Path) -> Vec<PathBuf> {
    let (mut out, mut b) = (Vec::new(), vec![0u16; 32_768]);
    let Some(drive) = p.ancestors().last().map(|d| d.to_string_lossy().trim_end_matches('\\').to_string()) else { return out };
    let mut n = b.len() as u32;
    let Ok(h) = (unsafe { FindFirstFileNameW(PCWSTR(disk::wide(p).as_ptr()), 0, &mut n, PWSTR(b.as_mut_ptr())) }) else { return out };
    loop {
        out.push(PathBuf::from(format!("{drive}{}", wf_base::text::from_wide(&b))));
        n = b.len() as u32;
        if out.len() > 100 || unsafe { FindNextFileNameW(h, &mut n, PWSTR(b.as_mut_ptr())) }.is_err() { break; }
    }
    let _ = unsafe { FindClose(h) };
    out
}

/// One file or folder, from what it was to what it is.
#[derive(Default)]
struct Thing { first: Option<PathBuf>, last: Option<PathBuf>, was_at: Option<PathBuf>, is_folder: bool, is_written: bool }

#[cfg(test)]
pub(crate) fn show(what: &str, events: &[Event], copies: &[Copied]) {
    if std::env::var_os("WF_SHOW").is_none() { return; }
    let n = |p: &Path| p.to_string_lossy().split_once("work").map_or("-".into(), |(_, s)| s.to_string());
    eprintln!("--- {what}");
    for e in events { eprintln!("{} {:x} {} {}", e.what, e.key.id, if e.is_folder { "folder" } else { "" }, n(&e.path)); }
    for c in copies { eprintln!("copy {:x} {} {}", c.key.id, n(&c.path), c.kept.file_name().unwrap_or_default().display()); }
}
/// What the events come to, held against what is there: the notes with which it can be put back, and what cannot be.
/// The last are those of the files left that were there before and are nowhere now, and of which there is no copy.
pub(crate) fn come_to(events: &[Event], copies: &[Copied], place: &Path, step: usize, stop: &Stop) -> (Vec<Note>, Vec<Changed>, HashSet<PathBuf>) {
    #[cfg(test)]
    show("come to", events, copies);
    let (mut things, mut in_order): (HashMap<Key, Thing>, Vec<Key>) = Default::default();
    // Folders that got another name, for what lies in them has gone along; and with which event.
    let (mut moves, mut when): (Vec<(PathBuf, PathBuf)>, Vec<usize>) = Default::default();
    let back = |moves: &[(PathBuf, PathBuf)], p: &Path| moves.iter().rev().fold(p.to_path_buf(), |p, (f, t)| if disk::is_in(&p, t) { disk::moved_along(&p, t, f) } else { p });
    for (i, e) in events.iter().enumerate() {
        let is_known = things.contains_key(&e.key);
        if e.is_folder && e.what == WRITTEN { continue; }
        if !is_known { in_order.push(e.key); }
        let first = (!is_known && !matches!(e.what, ADDED | NAME_IS)).then(|| back(&moves, &e.path));
        let t = things.entry(e.key).or_default();
        t.is_folder |= e.is_folder;
        if !is_known { t.first = first; }
        match e.what {
            ADDED | NAME_IS => {
                t.last = Some(e.path.clone());
                if let Some(from) = t.was_at.replace(e.path.clone()).filter(|w| w != &e.path && t.is_folder) {
                    for x in things.values_mut() { for p in [&mut x.last, &mut x.was_at].into_iter().flatten() { if disk::is_in(p, &from) { *p = disk::moved_along(p, &from, &e.path); } } }
                    moves.push((from, e.path.clone()));
                    when.push(i);
                }
            }
            // It was already seen in its new place, for each folder tells for itself.
            REMOVED | NAME_WAS if is_known && t.last.as_ref().is_some_and(|l| !disk::same(l, &e.path)) => if t.first.is_none() { t.first = Some(back(&moves, &e.path)); },
            REMOVED | NAME_WAS => { t.last = None; t.was_at = Some(e.path.clone()); }
            _ => { t.last = Some(e.path.clone()); t.was_at = t.last.clone(); t.is_written = true; }
        }
    }
    let on = |p: &Path| moves.iter().fold(p.to_path_buf(), |p, (f, t)| if disk::is_in(&p, f) { disk::moved_along(&p, f, t) } else { p });
    let at = |p: &Path| disk::at(p).ok().flatten();
    // On a disk without numbers they are looked up by name.
    let is_it = |f: &Found, k: Key| k.drive == 0 || f.key == k;
    // Where it was before all this. What was told may have come a little late: then the right one is that from which it came to where it is now.
    let up_to = |c: &Copied, n: usize| back(moves.get(..n).unwrap_or(&moves), &c.path);
    let origin = |c: &Copied| {
        let n = when.partition_point(|&i| i < c.after);
        let (first, mut tried) = (up_to(c, n), Vec::new());
        for i in std::iter::once(n).chain(0..=moves.len().min(50)) { let p = up_to(c, i); if tried.contains(&p) { continue; } if at(&on(&p)).is_some_and(|f| f.key == c.key) { return p; } tried.push(p); }
        first
    };
    let mut by_key: HashMap<Key, &Copied> = HashMap::new();
    let mut by_path: HashMap<String, &Copied> = HashMap::new();
    for c in copies { let is_new = by_key.get(&c.key).is_none_or(|o| !o.is_good()); if is_new { by_key.insert(c.key, c); } by_path.entry(disk::fold(&up_to(c, when.partition_point(|&i| i < c.after)))).or_insert(c); }
    // Something can take the place of a file without a word about the file that was there.
    for (k, c) in &by_key {
        if things.contains_key(k) { continue; }
        let first = origin(c);
        let now = on(&first);
        if things.values().any(|t| t.first.as_ref().is_some_and(|f| disk::same(f, &first))) { continue; }
        match at(&now) { Some(f) if f.key == *k => { if (f.size, f.written) == (c.size, c.written) { continue; } things.insert(*k, Thing { first: Some(first), last: Some(now), is_written: true, ..Default::default() }); }
            // Nor of the one that stands there now: together they are one file with something else in it.
            Some(f) if f.key.id != 0 && !f.is_folder && !f.is_link && !things.contains_key(&f.key) && !by_key.contains_key(&f.key) => { things.insert(f.key, Thing { last: Some(now), ..Default::default() }); in_order.push(f.key); things.insert(*k, Thing { first: Some(first), ..Default::default() }); }
            _ => { things.insert(*k, Thing { first: Some(first), ..Default::default() }); } }
        in_order.push(*k);
    }
    let is_same = |c: &Copied, f: &Found, p: &Path| (c.size, c.written) == (f.size, f.written) && copy_of(&c.kept).is_some_and(|c| c.is_in(p));
    let copy = |k: &Key, t: &Thing| by_key.get(k).copied().or_else(|| if k.drive == 0 { by_path.get(&disk::fold(t.first.as_ref()?)).copied() } else { None }).filter(|c| c.is_good());

    // Held against what is there.
    for k in &in_order {
        let Some(t) = things.get_mut(k) else { continue };
        if t.last.as_ref().is_some_and(|l| !at(l).is_some_and(|f| is_it(&f, *k))) { t.last = None; }
        let Some(first) = &t.first else { continue };
        let is_there = at(first).is_some_and(|f| is_it(&f, *k)) && k.drive != 0;
        match &t.last {
            None if is_there => t.last = t.first.clone(),
            None if k.drive != 0 => t.last = elsewhere(first, *k, place.parent().unwrap_or(place), by_key.get(k).copied()),
            // It has two names now, and the old one is where it was.
            Some(l) if is_there && !disk::same(l, first) => t.last = t.first.clone(),
            _ => {}
        }
    }
    let (mut notes, mut left, mut lost): (Vec<Note>, Vec<Changed>, HashSet<PathBuf>) = Default::default();
    // New in the place of one that is gone: the same file, with something else in it. The same name in another folder that is called so now is not.
    let mut gone: HashMap<String, Key> = in_order.iter().filter_map(|k| { let t = things.get(k)?; if t.last.is_some() { return None; } Some((disk::fold(t.first.as_ref()?), *k)) }).collect();
    for k in &in_order {
        let Some(t) = things.get(k).filter(|t| t.first.is_none()) else { continue };
        let Some(l) = t.last.clone() else { continue };
        // It may have been moved there itself: only what the folder around it was called counts.
        let place_was = disk::fold(&l.parent().zip(l.file_name()).map_or(l.clone(), |(up, name)| back(&moves, up).join(name)));
        let Some(&g) = gone.get(&place_was) else { continue };
        let Some(old) = things.get(&g).filter(|o| o.is_folder == t.is_folder) else { continue };
        // It may have been called "a" and be "A" now.
        let called = old.first.as_ref().and_then(|f| f.file_name()).map_or(l.clone(), |n| l.with_file_name(n));
        // Taken away and made again: nothing to put back, but it goes by another number now.
        if t.is_folder { let mut n = Note::new(Kind::Folder, &called, &l, step); (n.key, n.is_folder, n.was) = (g, true, Some(Was { key: *k, size: 0, written: 0 })); notes.push(n); } else if let Some(f) = at(&l) {
            match copy(&g, old) {
                Some(c) if is_same(c, &f, &l) => if called != l { notes.push(Note::new(Kind::Back, &called, &l, step).left_as(&f)); },
                Some(c) => { let mut n = Note::new(Kind::Contents, &called, &l, step).left_as(&f); (n.kept, n.was) = (Some(c.kept.clone()), Some(Was { key: c.key, size: c.size, written: c.written })); notes.push(n); }
                None => { lost.insert(l.clone()); left.push(Changed::Other(l.clone())); }
            }
        }
        gone.remove(&place_was);
        for k in [*k, g] { things.remove(&k); }
    }
    let folders: HashMap<String, PathBuf> = things.values().filter(|t| t.is_folder).filter_map(|t| Some((disk::fold(t.first.as_ref()?), t.last.clone()?))).collect();
    let new_folders: HashSet<String> = things.values().filter(|t| t.is_folder && t.first.is_none()).filter_map(|t| Some(disk::fold(t.last.as_ref()?))).collect();
    // What was moved into something new is not new, and goes back before that goes.
    let moved_in: HashSet<String> = things.values().filter(|t| t.first.is_some()).filter_map(|t| Some(disk::fold(t.last.as_ref()?))).collect();
    for k in &in_order {
        let Some(t) = things.get(k) else { continue };
        let note = |kind: Kind, path: &Path, now: &Path, f: &Found| Note::new(kind, path, now, step).left_as(f);
        // What was somewhere else a moment ago may be gone by now.
        match (&t.first, t.last.as_ref().filter(|l| t.first.is_none() || at(l).is_some())) {
            (None, None) => {}
            (None, Some(l)) => {
                // It goes with the new folder it is in, unless an old one that was moved in there lies between: that takes it along when it goes back.
                if l.ancestors().skip(1).map(disk::fold).find(|a| new_folders.contains(a) || moved_in.contains(a)).is_some_and(|a| new_folders.contains(&a)) { continue; }
                let Some(f) = at(l) else { continue };
                let mut n = note(Kind::New, l, l, &f);
                n.print = if f.is_folder && !f.is_link {
                    disk::all_in(l, 200_000, stop).ok().flatten().map(|all| disk::print(l, std::iter::once((l.as_path(), true, 0, 0)).chain(all.iter().filter(|i| moved_in.is_empty() || !i.path.ancestors().take_while(|a| *a != l).any(|a| moved_in.contains(&disk::fold(a)))).map(|i| (i.path.as_path(), i.is_folder, i.size, i.written)))))
                } else { Some(disk::print(l, std::iter::once((l.as_path(), false, f.size, f.written)))) };
                notes.push(n);
            }
            (Some(a), None) => match copy(k, t) {
                Some(c) => { let mut n = Note::new(Kind::Gone, a, a, step); (n.key, n.size, n.written, n.kept) = (c.key, c.size, c.written, Some(c.kept.clone())); notes.push(n); }
                None if t.is_folder => { let mut n = Note::new(Kind::Folder, a, a, step); (n.key, n.is_folder) = (*k, true); notes.push(n); }
                None => { lost.insert(a.clone()); left.push(Changed::Gone(a.clone())); }
            },
            (Some(a), Some(b)) => {
                let Some(f) = at(b) else { continue };
                // It only went along with the folder it is in.
                let is_along = a.ancestors().skip(1).any(|up| folders.get(&disk::fold(up)).is_some_and(|to| to != up && disk::moved_along(a, up, to) == *b));
                if a != b && !is_along { notes.push(note(Kind::Back, a, b, &f)); }
                if !t.is_written || f.is_folder { continue; }
                match copy(k, t) {
                    Some(c) if is_same(c, &f, b) => {}
                    Some(c) => { let mut n = note(Kind::Contents, b, b, &f); (n.kept, n.was) = (Some(c.kept.clone()), Some(Was { key: c.key, size: c.size, written: c.written })); notes.push(n); }
                    None => left.push(Changed::Other(b.clone())),
                }
            }
        }
    }
    notes.sort_by_key(|n| n.kind);
    (notes, left, lost)
}
