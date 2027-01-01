//! What was done to the person's files and what it takes to undo it. A line of it is written before the thing is done, so that it holds when
//! the program is ended in the middle. The folder and `undo.json` are those of 0.17; what 0.17 did not know stands under names of its own.
use crate::disk::{self, Found, Key};
use crate::watch::{AHEAD_IS, EARLY_IS, Told};
use crate::{Changed, Kept, registry};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use wf_base::json::Json;
use wf_base::{obj, time};
use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
use windows::Win32::System::SystemInformation::GetTickCount64;

/// As numbers, in the order in which they are put back: a folder that is gone is made again, something goes back to where it was, a new one goes
/// to the recycle bin, a file gets its old contents, one that is gone is there again. The last two are not from 0.17.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind { Folder, Back, New, Contents, Gone, Value, Screen }
const KINDS: [Kind; 7] = [Kind::Folder, Kind::Back, Kind::New, Kind::Contents, Kind::Gone, Kind::Value, Kind::Screen];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Was { pub key: Key, pub size: i64, pub written: i64 }
impl From<Found> for Was { fn from(f: Found) -> Was { Was { key: f.key, size: f.size, written: f.written } } }

/// One thing that was done.
#[derive(Debug, Clone)]
pub(crate) struct Note {
    pub kind: Kind,
    /** Where it belongs. */ pub path: PathBuf,
    /** Where it was left. */ pub now: PathBuf,
    pub key: Key, /** As it was left; -1 when that is only known later. */ pub size: i64, pub written: i64, pub is_folder: bool,
    /** What something new looked like. */ pub print: Option<String>, /** What was in a file as it was left. */ pub sum: Option<String>,
    /** The copy with its old contents: a file, or `pack#from+length`. */ pub kept: Option<PathBuf>,
    /** What was done in one go has one number, and goes back in one go. */ pub step: usize,
    /** Seen to be done. */ pub is_sure: bool,
    /** What was there before it. */ pub was: Option<Was>,
    /** Windfall wrote it itself, out of its own head: it cannot be all there is of something else. */ pub is_own: bool,
    /** Its name while it is on its way. */ pub beside: Option<PathBuf>,
    /** The original, on its way out after it has been copied to another disk. */ pub away: Option<PathBuf>,
    /** What was there is changed by somebody else later on, or in its place. */ pub is_open: bool,
    /** Of a value: name, old, new, the keys made for it. Of a window: what it takes. */ pub more: Json,
}
impl Note {
    pub fn new(kind: Kind, path: &Path, now: &Path, step: usize) -> Note { Note { kind, path: path.into(), now: now.into(), key: Key::default(), size: 0, written: 0, is_folder: false, print: None, sum: None, kept: None, step, is_sure: false, was: None, is_own: false, beside: None, away: None, is_open: false, more: Json::Null } }
    pub fn left_as(mut self, f: &Found) -> Note { (self.key, self.size, self.written, self.is_folder) = (f.key, f.size, f.written, f.is_folder); self }
    pub fn json(&self) -> Json {
        let p = |p: &Path| p.to_string_lossy().into_owned();
        let mut j = obj! { "Kind": self.kind as i64, "Path": p(&self.path), "Now": p(&self.now), "Key": key(self.key), "Size": self.size, "Written": self.written, "Print": self.print.clone(), "Kept": self.kept.as_deref().map(p), "Step": self.step };
        if let Some(w) = self.was { j.set("Was", obj! { "Key": key(w.key), "Size": w.size, "Written": w.written }); }
        for (k, v) in [("Beside", &self.beside), ("Away", &self.away)] { if let Some(v) = v { j.set(k, p(v)); } }
        if let Some(s) = &self.sum { j.set("Sum", s.as_str()); }
        if self.is_folder { j.set("IsFolder", true); }
        if self.is_own { j.set("Own", true); }
        if self.is_open { j.set("Open", true); }
        if !self.more.is_null() { j.set("More", self.more.clone()); }
        j
    }
    pub fn read(j: &Json) -> Option<Note> {
        let n = |k: &str| j.get(k).int().unwrap_or(0);
        let p = |k: &str| j.get(k).str().filter(|s| !s.is_empty()).map(PathBuf::from);
        let was = j.get("Was");
        Some(Note {
            kind: *KINDS.get(usize::try_from(j.get("Kind").int()?).ok()?)?, path: PathBuf::from(j.get("Path").str()?), now: PathBuf::from(j.get("Now").str()?), key: read_key(j.get("Key")), size: n("Size"), written: n("Written"), is_folder: j.get("IsFolder").is_true(), print: j.get("Print").str().map(str::to_string), sum: j.get("Sum").str().map(str::to_string), kept: p("Kept"), step: n("Step").max(0) as usize,
            is_sure: !j.get("Unsure").is_true(), was: was.has("Key").then(|| Was { key: read_key(was.get("Key")), size: was.get("Size").int().unwrap_or(0), written: was.get("Written").int().unwrap_or(0) }), is_own: j.get("Own").is_true(), beside: p("Beside"), away: p("Away"), is_open: j.get("Open").is_true(), more: j.get("More").clone(),
        })
    }
    /// It was taken away, as the person sees it: it is in the recycle bin, or with the copies.
    pub fn is_put_away(&self, place: &Path) -> bool { self.kind == Kind::Back && (disk::is_in(&self.now, place) || is_in_bin(&self.now)) }
    /// Without regard to what was done before and after it.
    pub fn by_itself(&self, place: &Path) -> Changed {
        match self.kind {
            Kind::New => Changed::New(self.now.clone()), Kind::Contents => Changed::Other(self.now.clone()),
            Kind::Back if !self.is_put_away(place) => Changed::Moved(self.path.clone(), self.now.clone()),
            Kind::Back | Kind::Folder | Kind::Gone => Changed::Gone(self.path.clone()),
            Kind::Value => Changed::Value(format!("{}\\{}", self.path.display(), self.more.get("Name").text())), Kind::Screen => Changed::Screen(self.more.text().into()),
        }
    }
}
pub(crate) fn is_in_bin(p: &Path) -> bool { p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin")) }
fn key(k: Key) -> Json { obj! { "Drive": k.drive, "Id": k.id } }
fn read_key(j: &Json) -> Key { Key { drive: j.get("Drive").int().and_then(|n| u32::try_from(n).ok()).unwrap_or(0), id: j.get("Id").int().unwrap_or(0) } }

/// What one request did.
#[derive(Debug, Clone, Default)]
pub(crate) struct Record { pub title: String, pub at: f64, pub place: PathBuf, pub notes: Vec<Note>, /** Changed, and nothing is known of how to put it back. */ pub left: Vec<Changed>, pub left_more: usize, /** The last step at which a whole file went of which there is no copy, and 0 when none did. What others made up to then may be all there is of it. */ pub lost_at: usize, /** Some of it was where nobody could follow. */ pub is_blind: bool, /** Undone as far as it goes. What was kept stays its time. */ pub is_over: bool, /** When it was last tried to be undone. */ pub tried: Option<f64>, /** It was broken off and cannot be mended yet, for the disk that begins here is not there: only to be looked at, and never written down. */ pub away: Option<PathBuf> }

const FILE: &str = "undo.json";
const NOTES: &str = "notes.jsonl";
const GOING: &str = "going";
/// What a command had begun may be done a moment after we have ended.
const A_MOMENT: i64 = 2 * 10_000_000;

impl Record {
    pub fn read(place: &Path) -> Option<Record> {
        let j = wf_base::files::read_json(&disk::raw(&place.join(FILE))).ok()??;
        let mut r = Record { title: j.get("Title").text().into(), at: time::parse(j.get("At").text())?, place: place.into(), notes: j.get("Changes").list().iter().filter_map(Note::read).collect(), left: j.get("Lost").list().iter().filter_map(read_changed).collect(), left_more: 0, lost_at: 0, is_blind: j.get("IsBlind").is_true(), is_over: j.get("Over").is_true(), tried: j.get("Tried").str().and_then(time::parse), away: None };
        r.left_more = (j.get("Left").int().unwrap_or(0).max(0) as usize).saturating_sub(r.left.len());
        // One of 0.17 does not say when that was.
        r.lost_at = j.get("LostAt").int().map_or_else(|| if r.left.iter().any(|c| matches!(c, Changed::Gone(p) if disk::at(p).is_ok_and(|f| f.is_none()))) { usize::MAX } else { 0 }, |n| n.max(0) as usize);
        // The whole folder may have been moved to another place since.
        for k in r.notes.iter_mut().filter_map(|n| n.kept.as_mut()) { if !disk::is_in(k, place) && let Some(n) = k.file_name() { let here = place.join(n); if copy_of(&here).is_some_and(|c| disk::raw(&c.file).exists()) && !copy_of(k).is_some_and(|c| disk::raw(&c.file).exists()) { *k = here; } } }
        Some(r)
    }
    pub fn write(&self) -> std::io::Result<()> {
        let mut j = obj! { "Title": &self.title, "At": time::iso(self.at), "Folder": self.place.to_string_lossy().into_owned(), "Changes": Json::List(self.notes.iter().map(Note::json).collect()), "Left": self.left.len() + self.left_more, "LostAt": self.lost_at.min(i64::MAX as usize) as i64, "IsBlind": self.is_blind };
        if !self.left.is_empty() { j.set("Lost", Json::List(self.left.iter().map(changed_json).collect())); }
        if self.is_over { j.set("Over", true); }
        if let Some(t) = self.tried { j.set("Tried", time::iso(t)); }
        wf_base::files::write(&disk::raw(&self.place.join(FILE)), j.pretty().as_bytes())
    }
    /// Copies of what came to nothing.
    pub fn sweep(&self) {
        let used: std::collections::HashSet<String> = self.notes.iter().flat_map(|n| [n.kept.as_deref().and_then(copy_of).map(|c| c.file), Some(n.now.clone())]).flatten().filter(|p| disk::is_in(p, &self.place)).map(|p| disk::fold(&p)).collect();
        let is_ours = |n: &str| n.starts_with(AHEAD_IS) || n.starts_with(EARLY_IS) || n.strip_prefix("pack").unwrap_or(n).chars().all(|c| c.is_ascii_digit());
        for e in std::fs::read_dir(disk::raw(&self.place)).into_iter().flatten().flatten() { let n = e.file_name(); if is_ours(&n.to_string_lossy()) && !used.contains(&disk::fold(&self.place.join(&n))) { let _ = disk::delete_all(&self.place.join(&n)); } }
    }
    pub fn told(&self) -> Kept {
        let mut left = self.left.clone();
        left.truncate(1000);
        Kept { id: self.place.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), title: self.title.clone(), at: self.at, changes: in_all(&self.notes, &self.place).into_iter().map(|(c, _)| c).collect(), more_left: self.left.len() + self.left_more - left.len(), left, is_blind: self.is_blind }
    }
}

pub(crate) fn changed_json(c: &Changed) -> Json {
    let p = |p: &Path| p.to_string_lossy().into_owned();
    match c { Changed::New(a) => obj! { "New": p(a) }, Changed::Other(a) => obj! { "Other": p(a) }, Changed::Moved(a, b) => obj! { "Moved": p(a), "To": p(b) }, Changed::Gone(a) => obj! { "Gone": p(a) }, Changed::Value(s) => obj! { "Value": s }, Changed::Screen(s) => obj! { "Screen": s } }
}
fn read_changed(j: &Json) -> Option<Changed> {
    let p = |k: &str| j.get(k).str().map(PathBuf::from);
    p("New").map(Changed::New).or_else(|| p("Other").map(Changed::Other)).or_else(|| Some(Changed::Moved(p("Moved")?, p("To")?))).or_else(|| p("Gone").map(Changed::Gone)).or_else(|| j.get("Value").str().map(|s| Changed::Value(s.into()))).or_else(|| j.get("Screen").str().map(|s| Changed::Screen(s.into())))
}

/// What it comes to when all is said and done, for a file that was moved twice and written in was moved once. With each, which notes it is made of.
pub(crate) fn in_all(notes: &[Note], place: &Path) -> Vec<(Changed, Vec<usize>)> {
    struct Thing { first: Option<PathBuf>, last: Option<PathBuf>, is_written: bool, of: Vec<usize>, other: Option<Changed> }
    let mut all: Vec<Thing> = Vec::new();
    // Thousands of files are done in one request: looked up, and not walked through.
    let mut by_last: std::collections::HashMap<String, usize> = Default::default();
    // What is done in one go is done at the same time: a name that one gets may be the one that another had.
    let mut in_step: std::collections::HashMap<String, usize> = Default::default();
    let mut step = 0;
    for (i, n) in notes.iter().enumerate() {
        if n.step != step { step = n.step; by_last.extend(in_step.drain()); }
        let mut thing = |all: &mut Vec<Thing>, at: &Path, first: Option<&Path>| -> usize {
            let known = match n.kind { Kind::New => None, Kind::Contents => in_step.remove(&disk::fold(at)).or_else(|| by_last.remove(&disk::fold(at))), _ => by_last.remove(&disk::fold(at)) };
            let t = known.unwrap_or_else(|| { all.push(Thing { first: first.map(Into::into), last: None, is_written: false, of: Vec::new(), other: None }); all.len() - 1 });
            all[t].of.push(i);
            t
        };
        match n.kind {
            Kind::New => { let t = thing(&mut all, &n.now, None); all[t].last = Some(n.now.clone()); in_step.insert(disk::fold(&n.now), t); }
            Kind::Back => {
                let t = thing(&mut all, &n.path, Some(&n.path));
                all[t].last = (!n.is_put_away(place)).then(|| n.now.clone());
                if all[t].last.is_some() { in_step.insert(disk::fold(&n.now), t); }
                // What was done below a folder has gone along with it.
                let below: Vec<usize> = if n.is_folder { by_last.values().copied().filter(|x| *x != t && all[*x].last.as_ref().is_some_and(|l| disk::is_in(l, &n.path))).collect() } else { Vec::new() };
                for b in below { if let Some(l) = all[b].last.take() { by_last.remove(&disk::fold(&l)); if !n.is_put_away(place) { let l = disk::moved_along(&l, &n.path, &n.now); by_last.insert(disk::fold(&l), b); all[b].last = Some(l); } } }
            }
            Kind::Contents => { let t = thing(&mut all, &n.now, Some(&n.path)); all[t].is_written = true; all[t].last = Some(n.now.clone()); in_step.insert(disk::fold(&n.now), t); }
            Kind::Folder if n.was.is_some() => {}
            Kind::Folder | Kind::Gone => { let t = thing(&mut all, &n.path, Some(&n.path)); all[t].last = None; }
            Kind::Value | Kind::Screen => all.push(Thing { first: None, last: None, is_written: false, of: vec![i], other: Some(n.by_itself(place)) }),
        }
    }
    // Something new in the place of something that is gone is the same thing with something else in it.
    let gone: std::collections::HashMap<String, usize> = all.iter().enumerate().filter(|(_, t)| t.last.is_none()).filter_map(|(i, t)| Some((disk::fold(t.first.as_ref()?), i))).collect();
    for i in 0..all.len() {
        if let (None, Some(l)) = (&all[i].first, all[i].last.clone()) && let Some(&g) = gone.get(&disk::fold(&l)) && all[g].last.is_none() && all[g].first.is_some() { let of = std::mem::take(&mut all[g].of); all[g].first = None; all[i].of.extend(of); all[i].first = Some(l); all[i].is_written = true; }
    }
    let mut out: Vec<(Changed, Vec<usize>)> = all.into_iter().filter_map(|t| Some((match (t.other, t.first, t.last) {
        (Some(o), ..) => o,
        (_, None, None) => return None,
        (_, None, Some(b)) => Changed::New(b),
        (_, Some(a), None) => Changed::Gone(a),
        (_, Some(a), Some(b)) => if a != b { Changed::Moved(a, b) } else if t.is_written { Changed::Other(a) } else { return None },
    }, t.of))).collect();
    // A folder that is gone tells it for all that was in it.
    let gone: std::collections::HashMap<String, usize> = out.iter().enumerate().filter_map(|(i, (c, _))| if let Changed::Gone(p) = c { Some((disk::fold(p), i)) } else { None }).collect();
    if gone.len() > 1 {
        for i in 0..out.len() {
            let Changed::Gone(p) = &out[i].0 else { continue };
            if let Some(&up) = p.ancestors().skip(1).filter_map(|a| gone.get(&disk::fold(a))).last() { let of = std::mem::take(&mut out[i].1); out[up].1.extend(of); }
        }
        out.retain(|(_, of)| !of.is_empty());
    }
    out
}

/// Where the old contents are.
pub(crate) struct Copy { pub file: PathBuf, /** From where to how many in a file that holds many. */ pub part: Option<(u64, u64)> }
pub(crate) fn copy_of(kept: &Path) -> Option<Copy> {
    let name = kept.file_name()?.to_str()?;
    let part = || { let (pack, part) = name.split_once('#')?; let (from, long) = part.split_once('+')?; Some((pack, from.parse().ok()?, long.parse().ok()?)) };
    // Any other "#" is one of the person's own: "Invoice #42.pdf".
    Some(match part() { Some((pack, from, long)) => Copy { file: kept.with_file_name(pack), part: Some((from, long)) }, None => Copy { file: kept.into(), part: None } })
}

impl Copy {
    /// The clock of files stands still for up to 16 ms: the same size and the same time may still be other contents.
    pub fn is_in(&self, p: &Path) -> bool {
        use std::io::{Read, Seek, SeekFrom};
        let all = || -> std::io::Result<bool> {
            let (mut a, mut b) = (std::fs::File::open(disk::raw(&self.file))?, std::fs::File::open(disk::raw(p))?);
            let long = match self.part { Some((from, long)) => { a.seek(SeekFrom::Start(from))?; long } None => a.metadata()?.len() };
            if b.metadata()?.len() != long { return Ok(false); }
            let (mut a, mut x, mut y) = (a.take(long), vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
            loop { let n = a.read(&mut x)?; if n == 0 { return Ok(true); } b.read_exact(&mut y[..n])?; if x[..n] != y[..n] { return Ok(false); } }
        };
        all().unwrap_or(false)
    }
}

/// The notes of a request that is still going on. While it is open nobody else can write in it, and that is how others see that it is.
pub(crate) struct Notes { file: std::sync::Mutex<Option<std::fs::File>>, /** Goes by itself when we do, and by that the folder tells when it was. */ going: std::sync::Mutex<Option<std::fs::File>> }
impl Notes {
    pub fn begin(place: &Path, title: &str, at: f64) -> Result<Notes, String> {
        let no = |e: std::io::Error| format!("nothing was done, for what was there cannot be kept: {}", disk::told(&e, place));
        std::fs::create_dir_all(disk::raw(place)).map_err(no)?;
        let file = std::fs::OpenOptions::new().create(true).append(true).share_mode(1).open(disk::raw(&place.join(NOTES))).map_err(no)?;
        let going = std::fs::OpenOptions::new().write(true).create(true).truncate(true).custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0).open(disk::raw(&place.join(GOING))).ok();
        let n = Notes { file: std::sync::Mutex::new(Some(file)), going: std::sync::Mutex::new(going) };
        n.line(&obj! { "Title": title, "At": time::iso(at) }, false)?;
        Ok(n)
    }
    /// `lasting` when somebody's work would be lost if the current went now.
    pub fn line(&self, j: &Json, lasting: bool) -> Result<(), String> {
        let held = self.file.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut f) = held.as_ref() else { return Err("that request has ended".into()) };
        f.write_all(format!("{j}\n").as_bytes()).and_then(|()| if lasting { #[cfg(test)] LASTING.with(|l| l.set(f.metadata().map_or(0, |m| m.len() as usize))); f.sync_data() } else { Ok(()) }).map_err(|e| format!("nothing was done, for it could not be noted what was there: {}", disk::told(&e, Path::new("the disk of Windfall"))))
    }
    pub fn note(&self, no: usize, n: &Note, lasting: bool) -> Result<(), String> { let mut j = n.json().with("No", no); if !n.is_sure { j.set("Unsure", true); } self.line(&j, lasting) }
    pub fn not(&self, no: usize) { let _ = self.line(&obj! { "Not": no }, false); }
    /// They stay as they are, for whoever mends them.
    pub fn leave(&self) { *self.going.lock().unwrap_or_else(|e| e.into_inner()) = None; *self.file.lock().unwrap_or_else(|e| e.into_inner()) = None; }
    /// Also for those who may still have something to write.
    pub fn end(&self, place: &Path) { *self.going.lock().unwrap_or_else(|e| e.into_inner()) = None; *self.file.lock().unwrap_or_else(|e| e.into_inner()) = None; let _ = std::fs::remove_file(disk::raw(&place.join(NOTES))); }
}

// For the tests: up to here the notes are on the disk itself, whatever happens.
#[cfg(test)]
thread_local! { pub(crate) static LASTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
/// Whether a request is still going on there: its notes are held.
pub(crate) fn is_going_on(place: &Path) -> bool { std::fs::OpenOptions::new().append(true).open(disk::raw(&place.join(NOTES))).is_err_and(|e| disk::code(&e) == 32) }

/// A request that was broken off: what was noted is held against what is there. What was not done is forgotten, what was half done is finished or
/// taken back, and then it can be undone like any other.
fn mend(place: &Path) -> Option<Record> {
    let path = disk::raw(&place.join(NOTES));
    // Nobody else mends it at the same time.
    let mut f = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&path).ok()?;
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut b).ok()?;
    let ended = ended(place);
    let mut r = Record { place: place.into(), ..Default::default() };
    let mut notes: std::collections::BTreeMap<usize, (Note, Option<Note>)> = Default::default();
    let (mut watched, mut copies, mut beside, mut own, mut told) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Told::default());
    for l in String::from_utf8_lossy(&b).lines() {
        // The last line may be half of one.
        let Ok(j) = Json::parse(l) else { continue };
        if j.has("Title") { r.title = j.get("Title").text().into(); r.at = time::parse(j.get("At").text()).unwrap_or_else(time::now); continue; }
        if let Some(n) = j.get("Not").int() { notes.remove(&(n as usize)); continue; }
        if let Some(b) = j.get("Beside").str().filter(|_| !j.has("Kind")) { beside.push(PathBuf::from(b)); own.push(PathBuf::from(b)); continue; }
        if j.has("Lost") { r.left.extend(read_changed(j.get("Lost"))); continue; }
        if let Some(n) = j.get("LostAt").int() { r.lost_at = n.max(0) as usize; continue; }
        if j.has("Watch") { watched = j.get("Watch").list().iter().map(|p| PathBuf::from(p.text())).collect(); if let Some(l) = j.get("Early").str().filter(|l| l.starts_with(EARLY_IS) && !l.contains(['\\', '/', ':'])) { told = Told { list: Some(place.join(l)), ..Default::default() }; } told.before = told.events.len(); own.clear(); continue; }
        if j.has("Seen") { told.events.extend(crate::watch::read_events(j.get("Seen"))); continue; }
        if j.has("Copy") { if let Some(c) = crate::watch::Copied::read(j.get("Copy")) { told.copied.push((c.key, told.events.len())); copies.push(c); } continue; }
        if j.has("Looked") { told.before = told.events.len(); copies.clear(); watched.clear(); own.clear(); continue; }
        let (Some(n), Some(no)) = (Note::read(&j), j.get("No").int()) else { continue };
        own.extend([Some(&n.path), Some(&n.now), n.beside.as_ref(), n.away.as_ref()].into_iter().flatten().filter(|p| !p.as_os_str().is_empty()).cloned());
        // Something that was sure and is being changed once more: if that did not come to pass, the first still holds.
        let old = notes.remove(&(no as usize)).and_then(|(n, old)| if n.is_sure { Some(n) } else { old });
        notes.insert(no as usize, (n, old));
    }
    // On a disk that is not there nothing can be looked at, and what is not seen there is not gone: all of it waits as it is until that is back.
    if let Some(root) = away_of(notes.values().map(|(n, _)| n), beside.iter().chain(&watched).chain(told.events.iter().map(|e| &e.path)), place) {
        // Also what may not have come to pass, for that cannot be seen from here.
        r.notes = notes.into_values().map(|(n, old)| if n.is_sure { n } else { old.unwrap_or(n) }).collect();
        r.away = Some(root);
        return Some(r);
    }
    for (_, (n, old)) in notes { if n.is_sure { r.notes.push(n); } else if let Some(n) = settle(n, place).or(old) { r.notes.push(n); } }
    for b in beside { if !r.notes.iter().any(|n| disk::is_in(&n.now, &b)) { let _ = disk::delete_all(&b); } }
    if !watched.is_empty() {
        let step = r.notes.iter().map(|n| n.step).max().unwrap_or(0) + 1;
        let (events, found) = told.more(place, &own, ended);
        copies.retain(|c| !own.iter().any(|o| disk::is_in(&c.path, o)));
        copies.extend(found);
        let (mut more, left, lost) = crate::watch::come_to(&events, &copies, place, step, &wf_base::stop::Stop::new());
        if !crate::watch::take_out(&mut more, place) { return None; }
        r.notes.extend(more);
        if !lost.is_empty() { r.lost_at = step; }
        r.left.extend(left);
    }
    // Windows had no time to tell that a folder went. What was in it is known by its copies.
    let last = r.notes.iter().map(|n| n.step).max().unwrap_or(0) + 1;
    let gone: Vec<Note> = r.notes.iter().filter(|n| n.kind == Kind::Back && n.is_folder && !n.now.as_os_str().is_empty() && disk::at(&n.now).is_ok_and(|f| f.is_none()) && !r.notes.iter().any(|o| o.step > n.step && (o.kind == Kind::Folder || o.kind == Kind::Back) && disk::is_in(&n.now, &o.path))).map(|n| { let mut g = Note::new(Kind::Folder, &n.now, &n.now, last); (g.key, g.is_folder) = (n.key, true); g }).collect();
    r.notes.extend(gone);
    r.notes = r.notes.into_iter().filter_map(closed).map(|n| not_later(n, ended)).collect();
    // Somebody may be waiting for this. What there is no time for is known by its size and its time.
    let since = std::time::Instant::now();
    for n in r.notes.iter_mut().take_while(|_| since.elapsed().as_secs() < 2) { let _ = summed(n); }
    r.write().ok()?;
    drop(f);
    // First these: without what is swept away they would come to something else the next time.
    if std::fs::remove_file(path).is_ok() {
        r.sweep();
        // Nothing had been done yet. The folder only goes when it is empty.
        if r.notes.is_empty() && r.left.is_empty() { let _ = std::fs::remove_file(disk::raw(&place.join(FILE))); let _ = std::fs::remove_dir(disk::raw(place)); return None; }
    }
    Some(r)
}
/// Where the first of their disks begins that is not there now. Asked once for each folder, for there may be thousands.
pub(crate) fn away_of<'a>(notes: impl Iterator<Item = &'a Note> + Clone, others: impl Iterator<Item = &'a PathBuf>, place: &Path) -> Option<PathBuf> {
    let disks = crate::back::Disks::of(notes.clone(), place);
    let mut asked = std::collections::HashSet::new();
    let mut roots = std::collections::HashSet::new();
    notes.filter(|n| !matches!(n.kind, Kind::Value | Kind::Screen)).flat_map(|n| [Some(&n.path), Some(&n.now), n.beside.as_ref(), n.away.as_ref()]).flatten().filter(|p| asked.insert(p.parent())).find_map(|p| disks.away(p, None))
        .or_else(|| others.filter_map(|p| disk::root_of(p)).filter(|r| roots.insert(r.clone())).find(|r| disk::away(r).is_some()))
}
/// When the one who did it came to an end. Nothing was written in its folder after that.
fn ended(place: &Path) -> i64 {
    let at = |p: &Path| disk::at(p).ok().flatten();
    // Nobody had the time to take that away: the computer went down, and is on again since then.
    if at(&place.join(GOING)).is_some() { return disk::clock().saturating_sub(unsafe { GetTickCount64() } as i64 * 10_000); }
    at(place).map_or(i64::MAX, |f| f.written.saturating_add(A_MOMENT))
}
/// How it was left is only looked at now. When somebody has worked on it after the end, that is theirs, and undo leaves it alone.
fn not_later(mut n: Note, ended: i64) -> Note {
    let Some(f) = disk::at(&n.now).ok().flatten().filter(|f| f.key == n.key && matches!(n.kind, Kind::New | Kind::Contents)) else { return n };
    let is_later = if f.is_folder && !f.is_link { disk::all_in(&n.now, 200_000, &wf_base::stop::Stop::new()).ok().flatten().is_some_and(|all| all.iter().any(|i| !i.is_folder && i.written > ended)) } else { f.written > ended };
    if is_later { n.size = -1; if n.kind == Kind::New { n.print = Some(String::new()); } }
    n
}
/// What is in it goes into the note, when it is still as it was left. An error when it could not be read just now.
pub(crate) fn summed(n: &mut Note) -> std::io::Result<()> {
    if n.sum.is_some() || n.is_folder || n.is_open || n.size < 0 || !matches!(n.kind, Kind::New | Kind::Contents) { return Ok(()); }
    if let Some((f, sum)) = disk::sum_at(&n.now)? && f.key == n.key && f.is_as(n.size, n.written) { n.sum = Some(sum); }
    Ok(())
}
/// What somebody else has made of it by now. None when that is nothing.
pub(crate) fn closed(mut n: Note) -> Option<Note> {
    n.is_sure = true;
    if std::mem::take(&mut n.is_open) { n.sum = None; match (disk::at(&n.now), n.was) { (Ok(Some(f)), _) => { let read = if n.kind == Kind::Contents { disk::sum_at(&n.now).ok().flatten() } else { None }; let f = read.as_ref().map_or(f, |r| r.0); (n.key, n.size, n.written, n.sum) = (f.key, f.size, f.written, read.map(|r| r.1)); } (Ok(None), Some(w)) => (n.kind, n.key, n.size, n.written) = (Kind::Gone, w.key, w.size, w.written), _ => {} } }
    if n.kind == Kind::Contents && n.was.is_some_and(|w| (w.size, w.written) == (n.size, n.written)) && n.kept.as_deref().and_then(copy_of).is_some_and(|c| c.is_in(&n.now)) { None } else { Some(n) }
}
/// Whether it came to pass. None when it did not.
pub(crate) fn settle(mut n: Note, place: &Path) -> Option<Note> {
    let at = |p: &Path| disk::at(p).ok().flatten();
    let is = |p: &Path, k: Key| at(p).is_some_and(|f| f.key == k);
    let forget = |p: &Option<PathBuf>| if let Some(p) = p { let _ = disk::delete_all(p); };
    match n.kind {
        // A folder has no number before it is made.
        Kind::New => if at(&n.now).is_some_and(|f| f.key == n.key || (f.is_folder && n.key == Key::default())) { Some(n) } else { forget(&n.beside); None },
        Kind::Contents => match at(&n.now) {
            Some(f) if n.is_open => (n.was != Some(f.into())).then(|| { (n.key, n.size, n.written) = (f.key, f.size, f.written); n }),
            Some(f) if f.key == n.key && (f.size, f.written) == (n.size, n.written) => Some(n),
            // Broken off between the two: the new one is put in its place, or the old one goes back.
            None if n.beside.as_ref().is_some_and(|b| disk::rename(b, &n.now).is_ok()) => Some(n),
            None if n.beside.is_some() && n.kept.as_ref().is_some_and(|k| disk::rename(k, &n.now).is_ok()) => None,
            f => {
                forget(&n.beside);
                // Only where the old one still stands has nothing come of it. Else what was in it is in the copy and nowhere else.
                let is_old = |f: Found| n.was.is_none_or(|w| f.key == w.key && (w.key != n.key || (f.size, f.written) == (w.size, w.written)));
                (!f.is_some_and(is_old) && n.kept.as_deref().and_then(copy_of).is_some_and(|c| at(&c.file).is_some())).then_some(n)
            }
        },
        Kind::Back => {
            let was = n.was.map_or(n.key, |w| w.key);
            if n.now.as_os_str().is_empty() {
                // Sent to the recycle bin, and nobody was told where in it.
                if is(&n.path, n.key) { return None; }
                n.now = crate::bin::find(&n.path, n.key)?;
                return Some(n);
            }
            if let Some(b) = &n.beside && is(b, n.key) {
                // On its way to another disk: the original is still there.
                if was != n.key { forget(&n.beside); return None; }
                // One of many, out of the way of another: back to where it was, else to where it was to go, else it stays where it is.
                if disk::rename(b, &n.path).is_ok() { return None; }
                if disk::rename(b, &n.now).is_err() { n.now = b.clone(); }
                return Some(n);
            }
            if !is(&n.now, n.key) { return if is(&n.path, was) { None } else { Some(n) }; }
            // It is there whole, and so what is left of the original can go: but only what was already on its way out.
            if let Some(a) = &n.away && disk::delete_all(a).is_err() { return Some(n); }
            if was != n.key && is(&n.path, was) && disk::is_in(&n.now, place) { let _ = disk::delete_all(&n.now); return None; }
            if was != n.key && is(&n.path, was) { n.kind = Kind::New; n.print = disk::print_of(&n.now, &wf_base::stop::Stop::new()); n.path = n.now.clone(); }
            Some(n)
        }
        Kind::Gone | Kind::Folder => match at(&n.path) { None => Some(n), Some(_) => { if let Some(k) = n.kept.as_ref().filter(|k| disk::is_in(k, place) && copy_of(k).is_some_and(|c| c.part.is_none())) { let _ = disk::delete(k); } None } },
        Kind::Value => { let now = registry::get(&n.path.to_string_lossy(), n.more.get("Name").text()).ok()?; (now == read_value(n.more.get("New"))).then_some(n) }
        Kind::Screen => Some(n),
    }
}
pub(crate) fn value_json(v: Option<&registry::Value>) -> Json { v.map_or(Json::Null, |v| obj! { "Kind": v.kind, "Bytes": wf_base::hash::hex(&v.bytes) }) }
pub(crate) fn read_value(j: &Json) -> Option<registry::Value> { let h = j.get("Bytes").str()?; Some(registry::Value { kind: j.get("Kind").int()? as u32, bytes: (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()).collect() }) }

fn places(folder: &Path) -> Vec<PathBuf> { std::fs::read_dir(disk::raw(folder)).map(|d| d.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| folder.join(e.file_name())).collect()).unwrap_or_default() }
/// Each that is finished; one that was broken off is mended first.
fn records(folder: &Path) -> Vec<Record> {
    let mut all: Vec<Record> = places(folder).iter().filter_map(|p| if is_going_on(p) { None } else if disk::raw(&p.join(NOTES)).exists() { mend(p) } else { Record::read(p) }).collect();
    all.sort_by(|a, b| b.at.total_cmp(&a.at));
    all
}
pub(crate) fn record(folder: &Path, id: &str) -> Result<Record, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return Err(format!("nothing is kept under the name {id}")); }
    let place = folder.join(id);
    if is_going_on(&place) { return Err("that is still being done".into()); }
    (if disk::raw(&place.join(NOTES)).exists() { mend(&place) } else { Record::read(&place) }).ok_or_else(|| format!("nothing is kept under the name {id}"))
}

/// What was done lately and can still be undone, the newest first. What is going on at this moment is not among them.
pub fn kept(folder: &Path) -> Vec<Kept> { records(folder).iter().filter(|r| !r.is_over && !(r.notes.is_empty() && r.left.is_empty())).map(Record::told).collect() }

/// How the files are called that lie with the copies for three days, whatever comes after them.
pub(crate) const THEIRS_IS: &str = "theirs-";
pub(crate) const EARLIER_IS: &str = "earlier-";
const REQUESTS: usize = 100;
const DAYS: f64 = 3.0;
const BYTES: u64 = 2 << 30;
/// Those that are older or larger than they may be go: a hundred requests, three days, 2 GB. The last one is never too large, and one in which lies
/// what was thrown away and found no room in a bin goes by its days alone.
pub fn tidy(folder: &Path) { tidy_but(folder, &[]) }
/// The same, but what somebody still points to stays, whatever its age and size, and takes no room from the others: a job of the last days that has not
/// been undone, by its ids. One whose undoing was begun and is not over stays by itself for three days more.
pub fn tidy_but(folder: &Path, needed: &[String]) {
    let mut all = records(folder);
    // What was changed in documents is taken back after the files, and from the same folder: only then is it over.
    for r in &mut all { r.is_over &= !has_open_documents(&r.place); }
    let (mut bytes, mut n) = (0, 0);
    let size = |p: &Path| { let mut sum = 0; let _ = disk::lines(p, &mut Vec::new(), &mut |l| { sum += l.size.max(0) as u64; true }); sum };
    // What was taken away there without our knowing what it was, and what they were told they would find there for three days.
    let holds_theirs = |p: &Path| std::fs::read_dir(disk::raw(p)).is_ok_and(|d| d.flatten().any(|e| { let n = e.file_name(); let n = n.to_string_lossy(); n.starts_with(THEIRS_IS) || n.starts_with(EARLIER_IS) }));
    let mut gone = Vec::new();
    for r in &all {
        if r.place.file_name().is_some_and(|id| needed.iter().any(|n| id.eq_ignore_ascii_case(n))) || !r.is_over && r.tried.is_some_and(|t| time::now() - t <= DAYS * time::DAY) { continue; }
        // They were told of it, or it was put there, when it was undone, and that may have been on the last day.
        let holds = holds_theirs(&r.place);
        if time::now() - if holds { r.tried.unwrap_or(r.at).max(r.at) } else { r.at } > DAYS * time::DAY { gone.push(r.place.clone()); continue; }
        // What the person has thrown away and only lies here because no bin would take it is theirs for all the days. It took that room before too.
        if r.notes.iter().any(|n| n.kind == Kind::Back && disk::is_in(&n.now, &r.place)) || holds { n += 1; continue; }
        bytes += size(&r.place);
        if n > 0 && (bytes > BYTES || (n >= REQUESTS && !r.is_over)) { gone.push(r.place.clone()); continue; }
        if !r.is_over { n += 1; }
    }
    // What nobody can read any more has its days too: 0.17 may be at work on it right now.
    for p in places(folder) {
        if all.iter().any(|r| r.place == p) || is_going_on(&p) || p.file_name().is_some_and(|id| needed.iter().any(|n| id.eq_ignore_ascii_case(n))) { continue; }
        if std::fs::metadata(disk::raw(&p)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs_f64() > DAYS * 86_400.0) { gone.push(p); }
    }
    // What is being undone at this moment still needs its copies.
    for p in gone { let Ok(held) = hold_for_undo(&p) else { continue }; drop(held); let _ = disk::delete_all(&p); }
}
/// The notes of wf-office, which lie beside ours, tell of a document that was changed and has not been put back.
fn has_open_documents(place: &Path) -> bool {
    wf_base::files::read_json(&disk::raw(&place.join("office.json"))).ok().flatten().is_some_and(|j| j.get("Documents").list().iter().any(|d| d.get("Changed").is_true() && d.get("End").is_null()))
}
/// The titles go, which are the person's own words, and all that it takes to undo stays: for when they clear their history. False when one could not be
/// had just now, for it is being undone or waits for a disk that is not there: then ask again later. What is going on at this moment is not among them.
pub fn clear_titles(folder: &Path) -> bool {
    let mut is_all = true;
    for r in records(folder).into_iter().filter(|r| !r.title.is_empty()) {
        if r.away.is_some() { is_all = false; continue; }
        // Whoever is undoing it writes the title anew from what they have read.
        let Ok(held) = hold_for_undo(&r.place) else { is_all = false; continue };
        is_all &= Record::read(&r.place).is_some_and(|mut r| { r.title.clear(); r.write().is_ok() });
        let_go(&r.place, held);
    }
    is_all
}
const UNDOING: &str = "undoing";
/// Nobody else undoes it or writes in its record as long as this is held.
pub(crate) fn hold_for_undo(place: &Path) -> std::io::Result<std::fs::File> { std::fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(disk::raw(&place.join(UNDOING))) }
pub(crate) fn let_go(place: &Path, held: std::fs::File) { drop(held); let _ = std::fs::remove_file(disk::raw(&place.join(UNDOING))); }
