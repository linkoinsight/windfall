//! Files put together in a zip, and taken out of one: in pieces on all cores, however large they are. What is no zip, Windows' own tar opens.
use crate::zip::{Source, Zip, crc_joined, crc_on, crc32, deflate_piece, inflate_to, plain_piece};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Error, Read, Seek, SeekFrom, Write};
use std::os::windows::{fs::FileExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use wf_base::stop::Stop;

const PIECE: usize = 1 << 20;
/// So far back a piece may point into the one before it.
const BACK: usize = 32 << 10;
/// Packed parts larger than this are not taken into memory: tar opens the whole.
const LARGE: u64 = 512 << 20;
const NONE: u32 = u32::MAX;
const STOPPED: &str = "it was stopped";

type Done<T = ()> = Result<T, String>;
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }
fn told(e: &Error, p: &Path) -> String {
    match e.raw_os_error() {
        Some(32 | 33) => format!("{} is in use by another program", p.display()),
        Some(112 | 39) => "there is not enough room on the disk".into(),
        Some(5) => format!("Windows gives no access to {}", p.display()),
        Some(2 | 3) => format!("{} is not there", p.display()),
        _ => format!("{}: {e}", p.display()),
    }
}
fn cores() -> usize { std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 12) }

// ---- putting together

struct One { from: PathBuf, name: String, is_folder: bool, size: u64, when: f64 }
/// What is going to be in a zip.
pub struct Parcel { all: Vec<One>, pub files: usize, pub bytes: u64 }

/// The files, and the folders with all that is in them. A link inside of a folder is left out: it leads out of it.
pub fn gather(from: &[PathBuf], stop: &Stop) -> Done<Parcel> {
    let (mut p, mut taken) = (Parcel { all: Vec::new(), files: 0, bytes: 0 }, HashSet::new());
    for f in from {
        let name = f.file_name().map_or_else(|| f.display().to_string().replace([':', '\\'], ""), |n| n.to_string_lossy().into_owned());
        p.take(f, free_name(&mut taken, &name), &std::fs::metadata(f).map_err(|e| told(&e, f))?);
        let mut open = if f.is_dir() { vec![p.all.len() - 1] } else { Vec::new() };
        while let Some(i) = open.pop() {
            if stop.is_set() { return Err(STOPPED.into()); }
            let (folder, name) = (p.all[i].from.clone(), p.all[i].name.clone());
            let mut inside = std::fs::read_dir(&folder).and_then(|d| d.collect::<Result<Vec<_>, _>>()).map_err(|e| told(&e, &folder))?;
            inside.sort_by_key(|e| e.file_name());
            for e in inside {
                let m = e.metadata().map_err(|x| told(&x, &e.path()))?;
                if m.file_type().is_symlink() { continue; }
                p.take(&e.path(), format!("{name}/{}", e.file_name().to_string_lossy()), &m);
                if m.is_dir() { open.push(p.all.len() - 1); }
            }
        }
    }
    Ok(p)
}
impl Parcel {
    fn take(&mut self, from: &Path, name: String, m: &std::fs::Metadata) {
        let when = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_millis() as f64);
        let size = if m.is_dir() { 0 } else { m.len() };
        if !m.is_dir() { self.files += 1; self.bytes += size; }
        self.all.push(One { from: from.into(), name, is_folder: m.is_dir(), size, when });
    }
}
/// "a.txt" is "a (2).txt" where there is one already.
fn free_name(taken: &mut HashSet<String>, name: &str) -> String {
    let (at, n) = (name.rfind(['/', '\\']).map_or(0, |i| i + 1), name.len());
    let dot = name[at..].rfind('.').filter(|d| *d > 0).map_or(n, |d| at + d);
    let free = (1..).map(|i| if i == 1 { name.to_string() } else { format!("{} ({i}){}", &name[..dot], &name[dot..]) }).find(|s| !taken.contains(&s.to_lowercase())).unwrap_or_default();
    taken.insert(free.to_lowercase());
    free
}

struct Piece { of: usize, at: u64, len: usize, is_only: bool, is_last: bool }
struct Made { crc: u32, len: usize, data: Vec<u8>, is_packed: bool }
fn make(o: &One, p: &Piece) -> Done<Made> {
    let f = File::open(&o.from).map_err(|e| told(&e, &o.from))?;
    let start = p.at.saturating_sub(BACK as u64);
    let before = (p.at - start) as usize;
    let mut b = vec![0; before + p.len];
    let mut n = 0;
    while n < b.len() { match f.seek_read(&mut b[n..], start + n as u64) { Ok(0) => break, Ok(k) => n += k, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {} Err(e) => return Err(told(&e, &o.from)) } }
    // One that got shorter meanwhile: what is there of it.
    b.truncate(n);
    let from = before.min(b.len());
    let new = &b[from..];
    let (crc, len) = (crc32(new), new.len());
    // Pictures, films and what is packed already do not get smaller: a look at the beginning tells.
    let is_dense = len > 4096 && { let s = &new[..len.min(64 << 10)]; deflate_piece(s, 0, false).len() * 100 > s.len() * 98 };
    let packed = (!is_dense).then(|| deflate_piece(&b, from, p.is_last)).filter(|d| d.len() < len);
    Ok(match packed { Some(data) => Made { crc, len, data, is_packed: true }, None if p.is_only => { b.drain(..from); Made { crc, len, data: b, is_packed: false } } None => Made { crc, len, data: plain_piece(new, p.is_last), is_packed: true } })
}

/// What stands before a part and once more in the list at the end.
struct Head<'a> { name: &'a str, method: u16, when: f64, crc: u32, packed: u64, size: u64, is_large: bool }
impl Head<'_> {
    fn bytes(&self, at: Option<u64>) -> Vec<u8> {
        let c = wf_base::time::local(self.when).filter(|c| (1980..2108).contains(&c.year));
        let (time, day) = c.map_or((0, 0x21), |c| ((c.hour as u16) << 11 | (c.minute as u16) << 5 | (c.second as u16 / 2), (c.year as u16 - 1980) << 9 | (c.month as u16) << 5 | c.day as u16));
        let far = at.filter(|a| *a >= NONE as u64);
        let mut more = Vec::new();
        // The time to the second, wherever in the world it is opened.
        if let Some(s) = Some((self.when / 1000.0).floor()).filter(|s| (1.0..i32::MAX as f64).contains(s)) { more.extend([0x55, 0x54, 5, 0, 1]); more.extend((s as i32).to_le_bytes()); }
        if self.is_large || far.is_some() {
            let long: Vec<u8> = (if self.is_large { vec![self.size, self.packed] } else { Vec::new() }).into_iter().chain(far).flat_map(u64::to_le_bytes).collect();
            more.extend([1, 0]); more.extend((long.len() as u16).to_le_bytes()); more.extend(long);
        }
        let needs = if self.is_large || far.is_some() { 45u16 } else { 20 };
        let short = |v: u64| if self.is_large { NONE } else { v as u32 };
        let mut h = if at.is_some() { let mut h = b"PK\x01\x02".to_vec(); h.extend(needs.to_le_bytes()); h } else { b"PK\x03\x04".to_vec() };
        for v in [needs, 0x0800, self.method, time, day] { h.extend(v.to_le_bytes()); }
        for v in [self.crc, short(self.packed), short(self.size)] { h.extend(v.to_le_bytes()); }
        h.extend((self.name.len() as u16).to_le_bytes()); h.extend((more.len() as u16).to_le_bytes());
        // No note, the first disk, nothing said of what is in it; a folder or a file.
        if let Some(at) = at { h.extend([0; 6]); h.extend(if self.name.ends_with('/') { 0x10u32 } else { 0x20 }.to_le_bytes()); h.extend(if far.is_some() { NONE } else { at as u32 }.to_le_bytes()); }
        h.extend(self.name.as_bytes()); h.extend(more);
        h
    }
}
struct Room { ready: HashMap<usize, Done<Made>>, written: usize, is_over: bool }

/// Written to `to`, where nothing may be yet.
pub fn zip(p: &Parcel, to: &Path, stop: &Stop) -> Done {
    let mut pieces = Vec::new();
    for (of, o) in p.all.iter().enumerate().filter(|o| !o.1.is_folder) {
        if o.name.len() > 60_000 { return Err(format!("{} has too long a name", o.from.display())); }
        let n = o.size.div_ceil(PIECE as u64).max(1);
        pieces.extend((0..n).map(|k| Piece { of, at: k * PIECE as u64, len: (o.size - k * PIECE as u64).min(PIECE as u64) as usize, is_only: n == 1, is_last: k + 1 == n }));
    }
    let file = File::create_new(to).map_err(|e| told(&e, to))?;
    let (room, news) = (Mutex::new(Room { ready: HashMap::new(), written: 0, is_over: false }), Condvar::new());
    let next = AtomicUsize::new(0);
    let hands = cores().min(pieces.len());
    std::thread::scope(|s| {
        let work = || while let Some(piece) = { let n = next.fetch_add(1, Ordering::Relaxed); pieces.get(n).map(|p| (n, p)) } {
            // Not further ahead of what is written than there is room for.
            { let mut r = lock(&room); while piece.0 >= r.written + 4 * hands && !r.is_over { r = news.wait(r).unwrap_or_else(PoisonError::into_inner); } if r.is_over { return; } }
            let made = make(&p.all[piece.1.of], piece.1);
            lock(&room).ready.insert(piece.0, made);
            news.notify_all();
        };
        let all: Vec<_> = (0..hands).map(|_| s.spawn(work)).collect();
        let get = |n: usize| -> Done<Made> {
            let mut r = lock(&room);
            loop {
                if stop.is_set() { return Err(STOPPED.into()); }
                if let Some(m) = r.ready.remove(&n) { r.written = n + 1; drop(r); news.notify_all(); return m; }
                if all.iter().all(|t| t.is_finished()) { return Err("packing broke off".into()); }
                r = news.wait_timeout(r, Duration::from_millis(20)).unwrap_or_else(PoisonError::into_inner).0;
            }
        };
        let done = write(p, &pieces, file, get).map_err(|e| if e == STOPPED { e } else { format!("nothing was packed: {e}") });
        lock(&room).is_over = true;
        news.notify_all();
        done
    })
}
fn write(p: &Parcel, pieces: &[Piece], file: File, get: impl Fn(usize) -> Done<Made>) -> Done {
    let e = |e: Error| told(&e, Path::new("the zip"));
    let mut f = std::io::BufWriter::with_capacity(256 << 10, file);
    let (mut at, mut list, mut n) = (0u64, Vec::new(), 0);
    for (i, o) in p.all.iter().enumerate() {
        let name = if o.is_folder { format!("{}/", o.name) } else { o.name.clone() };
        // How large it gets is only known afterwards; whether the old numbers are enough for that has to be known now.
        let mut h = Head { name: &name, method: if o.is_folder { 0 } else { 8 }, when: o.when, crc: 0, packed: 0, size: 0, is_large: o.size > 0xF000_0000 };
        let head = h.bytes(None).len() as u64;
        let mut is_first = true;
        while let Some(piece) = pieces.get(n).filter(|q| q.of == i) {
            let m = get(n)?;
            n += 1;
            if is_first && piece.is_only { (h.crc, h.packed, h.size) = (m.crc, m.data.len() as u64, m.len as u64); if !m.is_packed { h.method = 0; } }
            if is_first { f.write_all(&h.bytes(None)).map_err(e)?; is_first = false; }
            if !piece.is_only { (h.crc, h.packed, h.size) = (crc_joined(h.crc, m.crc, m.len as u64), h.packed + m.data.len() as u64, h.size + m.len as u64); }
            f.write_all(&m.data).map_err(e)?;
            if !piece.is_only && piece.is_last { f.seek(SeekFrom::Start(at)).map_err(e)?; f.write_all(&h.bytes(None)).map_err(e)?; f.seek(SeekFrom::Start(at + head + h.packed)).map_err(e)?; }
        }
        if o.is_folder { f.write_all(&h.bytes(None)).map_err(e)?; }
        list.extend(h.bytes(Some(at)));
        at += head + h.packed;
    }
    let (count, size) = (p.all.len() as u64, list.len() as u64);
    let mut end = list;
    if count >= 0xFFFF || at >= NONE as u64 || size >= NONE as u64 {
        end.extend(b"PK\x06\x06"); end.extend(44u64.to_le_bytes()); end.extend([45, 0, 45, 0]); end.extend([0; 8]);
        for v in [count, count, size, at] { end.extend(v.to_le_bytes()); }
        end.extend(b"PK\x06\x07"); end.extend([0; 4]); end.extend((at + size).to_le_bytes()); end.extend(1u32.to_le_bytes());
    }
    end.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 { end.extend((count.min(0xFFFF) as u16).to_le_bytes()); }
    for v in [size, at] { end.extend((v.min(NONE as u64) as u32).to_le_bytes()); }
    end.extend([0, 0]);
    f.write_all(&end).and_then(|()| f.flush()).map_err(e)
}

// ---- taking out

/// What is in a packed file, and where each of it goes, seen from the folder it is unpacked to.
pub struct Contents { file: PathBuf, zip: Option<Zip<'static>>, plan: Vec<(usize, PathBuf)>, folders: Vec<PathBuf>, pub names: Vec<PathBuf>, pub bytes: u64, /** The one folder that all of it lies in. */ pub only: Option<String> }

/// A name as Windows can have it, inside of where it is unpacked whatever it says.
fn fit(name: &str) -> PathBuf {
    name.split(['/', '\\']).filter(|p| !p.is_empty() && !p.chars().all(|c| c == '.')).map(|p| {
        let mut s: String = p.chars().map(|c| if c < ' ' || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
        if s.ends_with(['.', ' ']) { s.pop(); s.push('_'); }
        let stem = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
        let is_device = matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || stem.chars().count() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c));
        if is_device { format!("_{s}") } else { s }
    }).collect()
}
pub fn contents(file: &Path, stop: &Stop) -> Done<Contents> {
    let f = File::open(file).map_err(|e| told(&e, file))?;
    let len = f.metadata().map_err(|e| told(&e, file))?.len();
    let zip = Zip::open(Source::File(f, len));
    if zip.as_ref().is_some_and(|z| z.parts.iter().any(|p| p.flags & 1 != 0)) { return Err(format!("{} is locked with a password, and that Windfall cannot open", file.display())); }
    let zip = zip.filter(|z| z.is_whole && z.parts.iter().all(|p| matches!(p.method, 0 | 8) && p.packed <= LARGE));
    let mut c = Contents { file: file.into(), zip: None, plan: Vec::new(), folders: Vec::new(), names: Vec::new(), bytes: 0, only: None };
    match &zip {
        Some(z) => {
            c.bytes = z.parts.iter().map(|p| p.size).fold(0, u64::saturating_add);
            let (mut taken, mut folders) = (HashSet::new(), HashSet::new());
            let mut parts: Vec<_> = z.parts.iter().enumerate().map(|(i, p)| (i, p, fit(&p.name))).filter(|p| !p.2.as_os_str().is_empty()).collect();
            // Folders first, so that no file takes the name of one.
            parts.sort_by_key(|p| !p.1.name.ends_with('/'));
            for (_, p, to) in &parts { for f in to.ancestors().skip(if p.name.ends_with('/') { 0 } else { 1 }).filter(|f| !f.as_os_str().is_empty()) { if folders.insert(f.to_string_lossy().to_lowercase()) { taken.insert(f.to_string_lossy().to_lowercase()); c.folders.push(f.into()); } } }
            for (i, p, to) in parts { if !p.name.ends_with('/') { let to = PathBuf::from(free_name(&mut taken, &to.to_string_lossy())); c.names.push(to.clone()); c.plan.push((i, to)); } }
            c.folders.sort_by_key(|f| f.components().count());
        }
        None => c.names = tar(&["-tf".as_ref(), file.as_os_str()], file, stop)?.lines().filter(|l| !l.ends_with('/')).map(fit).filter(|p| !p.as_os_str().is_empty()).collect(),
    }
    c.zip = zip;
    if c.names.is_empty() && c.folders.is_empty() { return Err(format!("there is nothing in {}", file.display())); }
    let top = |p: &Path| p.components().next().map(|t| t.as_os_str().to_string_lossy().into_owned());
    c.only = c.names.first().and_then(|p| top(p)).filter(|t| c.names.iter().all(|p| p.components().count() > 1 && top(p).as_ref() == Some(t)) && c.folders.iter().all(|p| top(p).as_ref() == Some(t)));
    Ok(c)
}

/// Windows' own, for .7z, .rar, .tar.gz and the zips that are packed in another way. It keeps to the folder it is given.
fn tar(args: &[&std::ffi::OsStr], file: &Path, stop: &Stop) -> Done<String> {
    let place = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from).join("System32\\tar.exe");
    let read = |mut p: Box<dyn Read + Send>| std::thread::spawn(move || { let mut b = Vec::new(); let _ = p.by_ref().take(64 << 20).read_to_end(&mut b); let _ = std::io::copy(&mut p, &mut std::io::sink()); b });
    use std::process::Stdio;
    let mut c = std::process::Command::new(place).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("{} could not be opened: {e}", file.display()))?;
    let (out, err) = (c.stdout.take().map(|o| read(Box::new(o))), c.stderr.take().map(|o| read(Box::new(o))));
    let code = loop {
        if let Ok(Some(s)) = c.try_wait() { break s; }
        if stop.is_set() { let _ = c.kill(); let _ = c.wait(); return Err(STOPPED.into()); }
        std::thread::sleep(Duration::from_millis(10));
    };
    let text = |t: Option<std::thread::JoinHandle<Vec<u8>>>| t.and_then(|t| t.join().ok()).map(|b| crate::text::decode(windows::Win32::Globalization::CP_ACP, &b)).unwrap_or_default();
    let (out, err) = (text(out), text(err));
    if code.success() { return Ok(out); }
    let why = err.lines().map(|l| l.trim_start_matches("tar.exe: ")).find(|l| !l.trim().is_empty()).unwrap_or("nothing is said of why").to_string();
    Err(if why.contains("Unrecognized archive") { format!("{} is no packed file that can be opened here", file.display()) } else if why.to_lowercase().contains("passphrase") || why.contains("encrypt") { format!("{} is locked with a password, and that Windfall cannot open", file.display()) } else { format!("{} could not be opened: {}", file.display(), wf_base::text::one_line(&why, 160)) })
}

fn free_on(p: &Path) -> Option<u64> {
    let mut n = 0u64;
    let w = wf_base::text::wide(&p.ancestors().find(|a| a.is_dir())?.to_string_lossy());
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(w.as_ptr()), Some(&mut n), None, None) }.is_ok().then_some(n)
}
/// Where it came from goes on to all that was in it, or a program out of a zip off the net would pass for one of their own.
fn mark(p: &Path, from: Option<&[u8]>) { if let Some(b) = from { let mut to = p.as_os_str().to_owned(); to.push(":Zone.Identifier"); let _ = std::fs::write(to, b); } }

impl Contents {
    /// All of it into the folder `to`, where nothing is yet; `inner` leaves the one folder out that all of it lies in.
    pub fn unpack(&self, to: &Path, inner: bool, stop: &Stop) -> Done {
        if let Some(free) = free_on(to).filter(|f| f.saturating_sub(50 << 20) < self.bytes) { return Err(format!("it needs {} MB, and there are only {} MB free on the disk", self.bytes >> 20, free >> 20)); }
        std::fs::create_dir(to).map_err(|e| told(&e, to))?;
        let from = { let mut s = self.file.as_os_str().to_owned(); s.push(":Zone.Identifier"); std::fs::read(s).ok().filter(|b| b.len() < 64 << 10) };
        let strip = if inner && self.only.is_some() { 1 } else { 0 };
        let place = |p: &Path| to.join(p.components().skip(strip).collect::<PathBuf>());
        let Some(z) = &self.zip else {
            let less = format!("--strip-components={strip}");
            tar(&["-xf".as_ref(), self.file.as_os_str(), "-C".as_ref(), to.as_os_str(), less.as_ref()], &self.file, stop)?;
            if from.is_some() { let mut open = vec![to.to_path_buf()]; while let Some(d) = open.pop() { for e in std::fs::read_dir(&d).into_iter().flatten().flatten() { match e.file_type() { Ok(t) if t.is_dir() => open.push(e.path()), Ok(t) if t.is_file() => mark(&e.path(), from.as_deref()), _ => {} } } } }
            return Ok(());
        };
        for f in &self.folders { let p = place(f); if p != to { std::fs::create_dir_all(&p).map_err(|e| told(&e, &p))?; } }
        let (next, is_over, bad, large) = (AtomicUsize::new(0), AtomicBool::new(false), Mutex::new(None), Mutex::new(()));
        std::thread::scope(|s| {
            for _ in 0..cores().min(self.plan.len()) {
                s.spawn(|| while let Some((i, name)) = self.plan.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if is_over.load(Ordering::Relaxed) || stop.is_set() { return; }
                    let p = &z.parts[*i];
                    // One of the large ones at a time: they are held whole.
                    let _one = (p.packed > 32 << 20).then(|| lock(&large));
                    if let Err(e) = one(z, p, &place(name), from.as_deref(), stop) { is_over.store(true, Ordering::Relaxed); lock(&bad).get_or_insert(e); return; }
                });
            }
        });
        if stop.is_set() { return Err(STOPPED.into()); }
        bad.into_inner().unwrap_or_else(PoisonError::into_inner).map_or(Ok(()), |e| Err(format!("nothing was unpacked: {e}")))
    }
}
fn one(z: &Zip, p: &crate::zip::Part, to: &Path, from: Option<&[u8]>, stop: &Stop) -> Done {
    let broken = || format!("{} in it is damaged", p.name);
    let b = z.packed(p).filter(|b| b.len() as u64 == p.packed).ok_or_else(broken)?;
    let mut f = File::create_new(to).map_err(|e| told(&e, to))?;
    let (mut sum, mut n, mut bad) = (0, 0u64, None);
    // Never more than it says of itself.
    let mut put = |b: &[u8]| { n += b.len() as u64; sum = crc_on(sum, b); if n > p.size { return false; } match f.write_all(b) { Ok(()) => true, Err(e) => { bad = Some(told(&e, to)); false } } };
    let whole = if p.method == 0 { put(&b) } else { inflate_to(&b, stop, &mut put) };
    if let Some(e) = bad { return Err(e); }
    if stop.is_set() { return Err(STOPPED.into()); }
    if !whole || n != p.size || sum != p.crc { return Err(broken()); }
    let (time, day) = (p.clock.0 as u32, p.clock.1 as u32);
    let when = p.when.unwrap_or_else(|| wf_base::time::from_local((1980 + (day >> 9)) as f64, (day >> 5 & 15) as f64, (day & 31) as f64, (time >> 11) as f64, (time >> 5 & 63) as f64, ((time & 31) * 2) as f64, 0.0));
    mark(to, from);
    if when > 0.0 && let Some(t) = UNIX_EPOCH.checked_add(Duration::from_millis(when as u64)).filter(|_| when < 4e12) { let _ = f.set_modified(SystemTime::min(t, SystemTime::now())); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Place(PathBuf);
    impl Drop for Place { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    fn place(name: &str) -> Place { let p = std::env::temp_dir().join(format!("wf-pack-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); Place(p) }
    fn noise(n: usize) -> Vec<u8> { let mut s = 77u64; (0..n).map(|_| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s as u8 }).collect() }
    fn go() -> Stop { Stop::new() }

    #[test]
    fn there_and_back() {
        let d = place("back");
        let a = d.0.join("Bilder från Öland");
        std::fs::create_dir_all(a.join("tom")).unwrap();
        std::fs::create_dir_all(a.join("djupt/ned")).unwrap();
        let all: [(&str, Vec<u8>); 6] = [("liten.txt", b"hej".to_vec()), ("inget", vec![]), ("djupt/ned/å ä ö.txt", "text ".repeat(700_000).into_bytes()), ("stor.bin", noise(3_500_000)), ("jämn", "0123456789".repeat(PIECE / 10 * 2 + 2).into_bytes()[..2 * PIECE].to_vec()), ("nollor", vec![0; 5 << 20])];
        for (n, b) in &all { std::fs::write(a.join(n), b).unwrap(); }
        let old = UNIX_EPOCH + Duration::from_secs(1_234_567_890);
        File::options().write(true).open(a.join("liten.txt")).unwrap().set_modified(old).unwrap();
        std::fs::write(d.0.join("liten.txt"), b"den andra").unwrap();
        let p = gather(&[a.clone(), d.0.join("liten.txt")], &go()).unwrap();
        assert_eq!((p.files, p.bytes), (7, all.iter().map(|a| a.1.len() as u64).sum::<u64>() + 9));
        let z = d.0.join("a.zip");
        zip(&p, &z, &go()).unwrap();
        assert!(std::fs::metadata(&z).unwrap().len() < 3_600_000);
        // Ours opens it, and so does Windows' own.
        for (how, is_ours) in [("ours", true), ("tar", false)] {
            let mut c = contents(&z, &go()).unwrap();
            assert_eq!((c.names.len(), c.only.clone()), (7, None));
            if !is_ours { c.zip = None; }
            let to = d.0.join(how);
            c.unpack(&to, true, &go()).unwrap();
            for (n, b) in &all { assert!(&std::fs::read(to.join("Bilder från Öland").join(n)).unwrap() == b, "{how}: {n}"); }
            assert!(to.join("Bilder från Öland/tom").is_dir() && std::fs::read(to.join("liten.txt")).unwrap() == b"den andra");
            assert_eq!(std::fs::metadata(to.join("Bilder från Öland/liten.txt")).unwrap().modified().unwrap(), old, "{how}");
        }
        // Only the folder: its contents come without it.
        let z = d.0.join("b.zip");
        zip(&gather(std::slice::from_ref(&a), &go()).unwrap(), &z, &go()).unwrap();
        let c = contents(&z, &go()).unwrap();
        assert_eq!(c.only.as_deref(), Some("Bilder från Öland"));
        c.unpack(&d.0.join("inner"), true, &go()).unwrap();
        assert!(d.0.join("inner/liten.txt").exists() && d.0.join("inner/tom").is_dir());
        // Two of the same name are both in it, and where something is already, nothing is written.
        let p = gather(&[a.join("liten.txt"), d.0.join("liten.txt")], &go()).unwrap();
        assert_eq!(p.all.iter().map(|o| &*o.name).collect::<Vec<_>>(), ["liten.txt", "liten (2).txt"]);
        assert!(zip(&p, &z, &go()).is_err() && gather(&[d.0.join("nej")], &go()).is_err());
        let s = go(); s.set();
        assert_eq!(zip(&p, &d.0.join("c.zip"), &s).unwrap_err(), STOPPED);
    }
    #[test]
    fn what_is_hostile_stays_inside() {
        for (n, is) in [("../../x.txt", "x.txt"), ("C:\\Windows\\x", "C_\\Windows\\x"), ("/etc/passwd", "etc\\passwd"), ("a/./b/../c", "a\\b\\c"), ("nul", "_nul"), ("aux.txt", "_aux.txt"), ("a.txt:Zone.Identifier", "a.txt_Zone.Identifier"), ("slut. ", "slut._"), ("com1.log", "_com1.log"), ("kom1.log", "kom1.log"), ("....", ""), ("a\u{1}b", "a_b")] { assert_eq!(fit(n), PathBuf::from(is), "{n}"); }
        let d = place("evil");
        let mut m = crate::zip::Making::default();
        for n in ["../ut.txt", "A.txt", "a.txt", "mapp", "mapp/i.txt", "nul", "日本 Ελλάδα.txt"] { m.add(n, n.as_bytes()); }
        let z = d.0.join("x.zip");
        std::fs::write(&z, m.end()).unwrap();
        std::fs::write(d.0.join("x.zip:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let c = contents(&z, &go()).unwrap();
        c.unpack(&d.0.join("ut"), false, &go()).unwrap();
        let at = |n: &str| std::fs::read_to_string(d.0.join("ut").join(n)).unwrap_or_default();
        assert_eq!((at("ut.txt"), at("A.txt"), at("a (2).txt"), at("mapp (2)"), at("mapp\\i.txt"), at("_nul")), ("../ut.txt".into(), "A.txt".into(), "a.txt".into(), "mapp".into(), "mapp/i.txt".into(), "nul".into()));
        assert!(at("A.txt:Zone.Identifier").contains("ZoneId=3") && at("mapp\\i.txt:Zone.Identifier").contains("ZoneId=3"));
        assert!(!d.0.join("ut.txt").exists() && at("日本 Ελλάδα.txt").starts_with("日本"));
        // Damaged, no packed file at all, and one that says less of itself than there is.
        let mut b = std::fs::read(&z).unwrap();
        b[30 + 9 + 2] ^= 0x55;
        std::fs::write(d.0.join("y.zip"), &b).unwrap();
        assert!(contents(&d.0.join("y.zip"), &go()).unwrap().unpack(&d.0.join("y"), false, &go()).unwrap_err().contains("damaged"));
        std::fs::write(d.0.join("z.zip"), "Det här är ingen zip.").unwrap();
        assert!(contents(&d.0.join("z.zip"), &go()).is_err_and(|e| e.contains("no packed file")));
    }
    /// How quick it is: cargo test -p wf-office --release pack::tests::clock -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn clock() {
        let d = place("clock");
        let a = d.0.join("a");
        std::fs::create_dir_all(&a).unwrap();
        let words: Vec<String> = (0..60_000).map(|i| format!("{} {} kr, post {}\n", i * 7919 % 10_007, i * 31 % 977, i)).collect();
        for i in 0..2000 { std::fs::write(a.join(format!("{i}.txt")), words[i * 13 % 30_000..][..1500].concat()).unwrap(); }
        std::fs::write(a.join("stor.csv"), words.concat().repeat(150)).unwrap();
        std::fs::write(a.join("film.bin"), noise(200 << 20)).unwrap();
        let t = std::time::Instant::now();
        let p = gather(std::slice::from_ref(&a), &go()).unwrap();
        zip(&p, &d.0.join("a.zip"), &go()).unwrap();
        println!("{} files, {} MB packed to {} MB in {:?}", p.files, p.bytes >> 20, std::fs::metadata(d.0.join("a.zip")).unwrap().len() >> 20, t.elapsed());
        let t = std::time::Instant::now();
        contents(&d.0.join("a.zip"), &go()).unwrap().unpack(&d.0.join("b"), false, &go()).unwrap();
        println!("unpacked in {:?}", t.elapsed());
    }
}
