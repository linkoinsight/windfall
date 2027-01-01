//! One file of JSON, kept as it stands on the disk with all that nobody here knows, and changed so that it is always the old one or the new one.
use crate::Trouble;
use std::hash::Hasher;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use wf_base::files;
use wf_base::json::Json;

/// When it was written and how long it is: another of either is another file.
type Stamp = Option<(SystemTime, u64)>;
fn stamp(path: &Path) -> Stamp { let m = std::fs::metadata(path).ok()?; Some((m.modified().ok()?, m.len())) }

/// To know again what was read or written: a file that keeps its length and its time may hold something else all the same.
fn mark(bytes: &[u8]) -> u64 { let mut h = std::hash::DefaultHasher::new(); h.write(bytes); h.finish() }

pub(crate) struct Disk {
    path: PathBuf, doc: Json, seen: Stamp, mark: u64, is_mine: fn(&Json) -> bool,
    /// It is there and nobody here can read it as it stands, or not what is expected of it: put aside before it is written over.
    aside_first: bool,
    /// It is there and somebody else has it, or this person may not read it. Nothing is written until it could be read.
    is_shut: bool,
    /// Whether half of it is worth something: half a list of facts is, half a routine is not.
    can_mend: bool,
}

/// What a reading came to.
enum Read { Missing, Whole(Json), /** Something is wrong with it, and this could be read. */ Broken(Option<Json>, String), /** There, and nobody can read it now. */ Shut(String) }

fn read(path: &Path) -> (Read, u64) {
    let mut waits = [5u64, 20, 60].into_iter();
    let bytes = loop {
        match std::fs::read(path) {
            Ok(b) => break b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Read::Missing, 0),
            // Held for a moment by a virus scanner or a backup.
            Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => match waits.next() { Some(ms) => std::thread::sleep(Duration::from_millis(ms)), None => return (Read::Shut(e.to_string()), 0) },
            Err(e) => return (Read::Shut(e.to_string()), 0),
        }
    };
    let is_wide = matches!(bytes.get(..2), Some([0xFF, 0xFE] | [0xFE, 0xFF]));
    // A file cut in the middle of a letter is not one from an old code page: all the other letters are right.
    let (text, is_whole) = if is_wide { (files::text_of(&bytes), true) } else { let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes); (String::from_utf8_lossy(b).into_owned(), std::str::from_utf8(b).is_ok()) };
    (match Json::parse_loose(&text) {
        Ok(j) if is_whole => Read::Whole(j),
        Ok(j) => Read::Broken(Some(j), "some letters in it are broken".into()),
        Err(e) => Read::Broken(mended(&text), e.to_string()),
    }, mark(&bytes))
}

/// The whole parts at the beginning of a text that is cut or broken somewhere: what is whole in its outer map and in the lists and maps right inside it.
fn mended(text: &str) -> Option<Json> {
    let end = Json::parse(text).err().map_or(text.len(), |e| e.at.min(text.len()));
    let (mut open, mut last, mut in_text, mut is_escaped) = (Vec::new(), None, false, false);
    for (i, b) in text.bytes().enumerate().take(end) {
        if in_text { if is_escaped { is_escaped = false; } else if b == b'\\' { is_escaped = true; } else if b == b'"' { in_text = false; } continue; }
        match b {
            b'"' => in_text = true,
            b'{' => open.push(b'}'),
            b'[' => { open.push(b']'); if open.len() == 2 { last = Some((i + 1, open.clone())); } }
            b'}' | b']' => { open.pop(); if open.len() <= 2 { last = Some((i + 1, open.clone())); } }
            b',' if open.len() <= 2 => last = Some((i, open.clone())),
            _ => {}
        }
    }
    let (at, open) = last?;
    let mut whole = text.get(..at)?.as_bytes().to_vec();
    whole.extend(open.iter().rev());
    Json::parse_loose(&String::from_utf8(whole).ok()?).ok()
}

/// Gives a file a second name that no other has, so that it stays when the first one is written over.
pub(crate) fn put_aside(path: &Path) -> io::Result<PathBuf> {
    for n in 1..1000 {
        let mut to = path.as_os_str().to_owned();
        to.push(if n == 1 { ".unreadable".to_string() } else { format!(".unreadable-{n}") });
        let to = PathBuf::from(to);
        // The very same file under two names, where the disk can do that: nothing is copied, so nothing can be cut in the middle.
        match std::fs::hard_link(path, &to) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) if to.exists() => continue,
            Err(_) => {}
        }
        let bytes = std::fs::read(path)?;
        files::write(&to, &bytes)?;
        return Ok(to);
    }
    Err(io::Error::other("a thousand files were put aside already"))
}
pub(crate) fn name(path: &Path) -> String { path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()) }

/// What was being written when the program ended was never said to be written. A day later nobody writes it any more.
pub(crate) fn sweep(folder: &Path) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let is_draft = n.strip_suffix(".tmp").and_then(|n| n.rsplit_once('.')).is_some_and(|(f, pid)| (f.contains(".json")) && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
        if is_draft && e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(86_400)) { let _ = std::fs::remove_file(e.path()); }
    }
}

impl Disk {
    /// `is_mine` says whether what stands there is what is expected: something else is left alone until there is something to write, and put aside then.
    pub fn open(path: PathBuf, can_mend: bool, is_mine: fn(&Json) -> bool) -> (Disk, Option<Trouble>) {
        let mut d = Disk { path, doc: Json::map(), seen: None, mark: 0, is_mine, aside_first: false, is_shut: false, can_mend };
        let t = d.take().err();
        (d, t)
    }
    pub fn is_shut(&self) -> bool { self.is_shut }
    pub fn path(&self) -> &Path { &self.path }
    pub fn doc(&self) -> &Json { &self.doc }

    /// Reads what stands there. `Err` with a doc all the same when it was broken and mended.
    fn take(&mut self) -> Result<(), Trouble> {
        let seen = stamp(&self.path);
        let n = name(&self.path);
        self.is_shut = false;
        let (found, mark) = read(&self.path);
        self.mark = mark;
        match found {
            // Gone while the program runs: what is known here is written again with the next change.
            Read::Missing => { self.seen = None; self.aside_first = false; Ok(()) }
            Read::Shut(why) => { self.is_shut = true; Err(format!("{n} cannot be read now, and nothing is written there until it can: {why}")) }
            Read::Whole(j) if (self.is_mine)(&j) => { (self.doc, self.seen, self.aside_first) = (j, seen, false); Ok(()) }
            Read::Whole(_) => { (self.doc, self.seen, self.aside_first) = (Json::map(), seen, true); Err(format!("{n} holds something else than expected; it is put aside when there is something to write")) }
            Read::Broken(some, why) => {
                let some = some.filter(|j| self.can_mend && (self.is_mine)(j));
                (self.doc, self.seen, self.aside_first) = (some.clone().unwrap_or_else(Json::map), seen, true);
                let aside = put_aside(&self.path).map_err(|e| format!("{n} is broken ({why}) and could not be put aside: {e}"))?;
                self.aside_first = false;
                let kept = match some { Some(_) => self.write_down().map_or_else(|e| format!("what was whole in it is not written yet: {e}"), |()| "what was whole in it is kept".into()), None => { let _ = std::fs::remove_file(&self.path); self.seen = None; "nothing in it was whole".to_string() } };
                Err(format!("{n} is broken ({why}); it is put aside as {}, and {kept}", name(&aside)))
            }
        }
    }
    fn write_down(&mut self) -> Result<(), Trouble> {
        let text = self.doc.pretty() + "\n";
        files::write(&self.path, text.as_bytes()).map_err(|e| format!("{} could not be written: {e}", name(&self.path)))?;
        (self.seen, self.mark) = (stamp(&self.path), mark(text.as_bytes()));
        Ok(())
    }

    /// Somebody else has written it since, or it could not be read then: what stands there counts.
    pub fn look_again(&mut self) -> Result<(), Trouble> {
        let at = stamp(&self.path);
        if at == self.seen && !self.is_shut && (at.is_none() || std::fs::read(&self.path).is_ok_and(|b| mark(&b) == self.mark)) { return Ok(()); }
        match self.take() { Err(t) if self.is_shut => Err(t), _ => Ok(()) }
    }

    /// All or nothing: when it could not be written, everything is as it was, here and on the disk.
    pub fn change<T>(&mut self, f: impl FnOnce(&mut Json) -> Result<T, Trouble>) -> Result<T, Trouble> {
        self.look_again()?;
        let mut new = self.doc.clone();
        let out = f(&mut new)?;
        if new == self.doc { return Ok(out); }
        if self.aside_first { put_aside(&self.path).map_err(|e| format!("{} could not be put aside, so nothing is written: {e}", name(&self.path)))?; self.aside_first = false; }
        let old = std::mem::replace(&mut self.doc, new);
        if let Err(t) = self.write_down() { self.doc = old; return Err(t); }
        Ok(out)
    }
}

/// Names are read without regard to capitals, as 0.17 does, and the last of two counts.
pub(crate) fn of<'a>(j: &'a Json, name: &str) -> &'a Json { j.entries().iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map_or(&Json::Null, |(_, v)| v) }
/// In its old place and under the name it has there.
pub(crate) fn put(j: &mut Json, name: &str, value: impl Into<Json>) {
    let there = j.entries().iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(k, _)| k.clone());
    j.set(there.as_deref().unwrap_or(name), value);
}
/// The oldest first. One sort for all of them: each sort of its own is four thousand bytes.
pub(crate) fn by_time<T>(all: Vec<T>, at: fn(&T) -> f64) -> Vec<T> {
    let mut order: Vec<(f64, usize)> = all.iter().map(at).zip(0..).collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut all: Vec<Option<T>> = all.into_iter().map(Some).collect();
    order.into_iter().filter_map(|(_, i)| all.get_mut(i).and_then(Option::take)).collect()
}
/// A time in a file, or 0.
pub(crate) fn at_of(j: &Json) -> f64 { j.str().and_then(wf_base::time::parse).or_else(|| j.num()).filter(|t| t.is_finite() && *t > 0.0).unwrap_or(0.0) }
/// The text without the lines that hold a password, a code or a card number.
pub(crate) fn unsaid(t: &str) -> String {
    if !wf_safe::holds_secret(t) { return t.into(); }
    let kept = t.lines().map(|l| if wf_safe::holds_secret(l) { "•••" } else { l }).collect::<Vec<_>>().join("\n");
    // Over two lines: "the password is", and then the password.
    if wf_safe::holds_secret(&kept) { "•••".into() } else { kept }
}
