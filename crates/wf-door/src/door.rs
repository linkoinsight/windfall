//! The app's side of the pipe.
use crate::pipe::{self, Going, Out, raw};
use crate::who::{self, Running};
use crate::{Answer, Asked, Call, Caller, Part, note, old};
use std::os::windows::io::OwnedHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use wf_base::json::{Json, write_str};
use wf_base::stop::Stop;
use wf_base::{obj, text};
use windows::Win32::Foundation::*;
use windows::Win32::System::Pipes::DisconnectNamedPipe;
use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};

/// Windows waits for 64 things at once at most.
const PLACES: u32 = 60;
/// So that one program that has gone wrong does not take all of them.
const EACH: usize = if cfg!(test) { 40 } else { 12 };
/// Of one caller, at the same time.
const CALLS: usize = 64;

struct Key { key: String, whom: String, by: Option<Arc<Line>> }
pub struct Inner { tell: Box<dyn Fn(Call) + Send + Sync>, keys: Mutex<Vec<Key>>, lines: Mutex<Vec<Arc<Line>>>, /** Threads that still have to do with the pipe. */ busy: Mutex<usize>, less: Condvar, back: Mutex<Vec<OwnedHandle>>, wake: Out }
/// The app's end. Let go of, it ends every connection and the pipe is free for another.
pub struct Door(Arc<Inner>);

/// One connection.
struct Line { out: Out, pid: u32, at: Mutex<Option<Running>>, who: OnceLock<Caller>, ours: OnceLock<String>, open: Mutex<Vec<(u64, Json, Stop)>>, next: AtomicU64 }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

impl Door {
    pub fn open(tell: Box<dyn Fn(Call) + Send + Sync>) -> Result<Door, String> {
        let [usual, own] = pipe::names();
        let places = pipe::places(&usual, PLACES).or_else(|e| match pipe::call(&usual, Duration::ZERO) {
            // It is there already, and we may not speak with it: another person is signed in as well, and it is theirs.
            Err(no) if pipe::is(&no, ERROR_ACCESS_DENIED) => pipe::places(&own, PLACES),
            _ => Err(e),
        }).map_err(|e| {
            let who = pipe::names().iter().find_map(|n| pipe::call(n, Duration::ZERO).ok()).and_then(|h| Running::holds(raw(&h))).and_then(|r| r.file.file_name().map(|n| n.to_string_lossy().into_owned()));
            format!("the pipe could not be opened: {}{}", e.message().trim(), who.map(|w| format!(" ({w} holds it)")).unwrap_or_default())
        })?;
        let door = Arc::new(Inner { tell, keys: Mutex::default(), lines: Mutex::default(), busy: Mutex::new(1), less: Condvar::new(), back: Mutex::default(), wake: Out::new().map_err(|e| e.message())? });
        let its = door.clone();
        std::thread::Builder::new().name("door".into()).spawn(move || { let _one = Busy(its.clone()); listen(&its, places); }).map_err(|e| e.to_string())?;
        Ok(Door(door))
    }

    pub fn key_for(&self, whom: &str) -> String {
        let key = secret();
        lock(&self.0.keys).push(Key { key: key.clone(), whom: whom.into(), by: None });
        key
    }

    pub fn take_away(&self, key: &str) {
        let mut all = lock(&self.0.keys);
        let Some(i) = all.iter().position(|k| k.key == key) else { return };
        if let Some(l) = all.remove(i).by { l.out.end(); }
    }
}
impl Drop for Door {
    fn drop(&mut self) {
        self.0.wake.end();
        for l in lock(&self.0.lines).iter() { l.out.end(); }
        let busy = lock(&self.0.busy);
        let _ = self.0.less.wait_timeout_while(busy, Duration::from_secs(1), |b| *b > 0);
    }
}
/// Counted before the thread begins.
struct Busy(Arc<Inner>);
impl Drop for Busy { fn drop(&mut self) { *lock(&self.0.busy) -= 1; self.0.less.notify_all(); } }

fn secret() -> String {
    use windows::Win32::Security::Cryptography::*;
    let mut b = [0u8; 32];
    // It has no way to fail that could be told from here; a key that is no secret is not given out.
    if unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_err() { std::process::abort(); }
    wf_base::hash::hex(&b)
}

struct Place { going: Going, h: OwnedHandle }
impl Place { fn new(h: OwnedHandle) -> Option<Place> { let mut going = Going::new(raw(&h)).ok()?; going.listen().then_some(Place { going, h }) } }

fn listen(door: &Arc<Inner>, places: Vec<OwnedHandle>) {
    let mut free: Vec<Place> = places.into_iter().filter_map(Place::new).collect();
    loop {
        let on: Vec<HANDLE> = std::iter::once(door.wake.event()).chain(free.iter().map(|p| p.going.event())).collect();
        // SAFETY: the events belong to the door and to those in `free`, and all of them stay where they are while this waits.
        if unsafe { WaitForMultipleObjects(&on, false, INFINITE) } == WAIT_FAILED { note("the door has stopped listening"); return; }
        if door.wake.is_over() { return; }
        free.extend(std::mem::take(&mut *lock(&door.back)).into_iter().filter_map(Place::new));
        let mut i = 0;
        while i < free.len() {
            if !free.get_mut(i).is_some_and(|p| p.going.came()) { i += 1; continue; }
            let Place { going, h } = free.swap_remove(i);
            drop(going);
            let (came, its) = (who::now(), door.clone());
            *lock(&door.busy) += 1;
            let begun = std::thread::Builder::new().name("caller".into()).stack_size(256 << 10).spawn(move || {
                let one = Busy(its);
                let door = &one.0;
                if let Ok(out) = Out::new() { serve(door, raw(&h), came, out); }
                let _ = unsafe { DisconnectNamedPipe(raw(&h)) };
                lock(&door.back).push(h);
                door.wake.wake();
            });
            if begun.is_err() { *lock(&door.busy) -= 1; note("no thread could be made for a caller"); }
        }
    }
}

fn serve(door: &Arc<Inner>, h: HANDLE, came: u64, out: Out) {
    let at = Running::at(h, came);
    let line = Arc::new(Line { out, pid: at.as_ref().map_or(0, |r| r.pid), at: Mutex::new(at), who: OnceLock::new(), ours: OnceLock::new(), open: Mutex::default(), next: AtomicU64::new(0) });
    let many = { let mut all = lock(&door.lines); all.push(line.clone()); all.iter().filter(|l| l.pid == line.pid).count() > EACH };
    let mut first = true;
    pipe::talk(h, &line.out, String::new(), &mut |l| {
        if many { line.fails(&Json::Null, "too many connections from one program: keep one and use it again"); return false; }
        let Some(l) = l else { line.fails(&Json::Null, "a line may have 32 MB at most"); return false };
        let Some(l) = std::str::from_utf8(l).ok().map(|l| l.trim_start_matches('\u{feff}').trim()) else { line.fails(&Json::Null, "this is no UTF-8"); return false };
        if l.is_empty() { return true; }
        let Ok(j @ Json::Map(_)) = Json::parse(l) else { line.fails(&Json::Null, "one JSON object on each line: {\"id\", \"method\", \"params\"}"); return false };
        said(door, &line, &j, std::mem::take(&mut first));
        true
    });
    line.out.end();
    for (_, _, stop) in lock(&line.open).drain(..) { stop.set(); }
    lock(&door.lines).retain(|l| !Arc::ptr_eq(l, &line));
    for k in lock(&door.keys).iter_mut() { if k.by.as_ref().is_some_and(|b| Arc::ptr_eq(b, &line)) { k.by = None; } }
}

/// How the answer is to look.
enum Form { Parts, Text, /** As 0.17's tools program reads it, by the method it called. */ Old(String) }

fn said(door: &Arc<Inner>, line: &Arc<Line>, j: &Json, first: bool) {
    let (id, method, params) = (j.get("id"), j.get("method").text(), j.get("params"));
    let (asked, form) = match method {
        "hello" if first => {
            let is_ours = params.get("key").str().is_some_and(|k| key(door, line, k));
            line.gives(id, &obj! { "version": env!("CARGO_PKG_VERSION"), "ours": is_ours });
            // It will want something soon, and by then it is known who it is.
            if !is_ours { let l = line.clone(); let _ = std::thread::Builder::new().name("who".into()).spawn(move || { l.who(); }); }
            return;
        }
        "hello" => return line.fails(id, "hello is the first line or none"),
        "cancel" => { let its = params.get("id"); for (_, i, stop) in lock(&line.open).iter() { if i == its { stop.set(); } } return; }
        "ping" => return line.gives(id, &obj! { "status": "ok", "version": env!("CARGO_PKG_VERSION") }),
        "script" => match params.get("script").str() { Some(s) => (Ok(Asked::Script(s.into())), Form::Parts), None => return line.fails(id, "\"params\" needs a \"script\"") },
        "memory" => (Ok(Asked::Memory), Form::Text),
        m => (old(m, params), Form::Old(m.to_ascii_lowercase())),
    };
    let asked = match asked { Ok(Asked::Ping) => return line.gives(id, &obj! { "status": "ok", "version": env!("CARGO_PKG_VERSION") }), Ok(a) => a, Err(why) => return line.fails(id, &why) };
    let (n, stop) = (line.next.fetch_add(1, Ordering::Relaxed), Stop::new());
    { let mut open = lock(&line.open); if open.len() >= CALLS { drop(open); return line.fails(id, "too many at once: wait for an answer"); } open.push((n, id.clone(), stop.clone())); }
    let (door, line, its) = (door.clone(), line.clone(), id.clone());
    let (to, back) = (line.clone(), its.clone());
    let begun = std::thread::Builder::new().name("call".into()).spawn(move || {
        let from = line.who();
        let l = line.clone();
        let answer = Answer::new(move |r, last| {
            lock(&l.open).retain(|o| o.0 != n);
            match r { Ok(parts) => match answer_in(&form, parts, last) { Ok(a) => l.puts(&its, true, "result", &a), Err(why) => l.fails(&its, &why) }, Err(why) => l.fails(&its, &why) }
        });
        // Gone before it began.
        if stop.is_set() || line.out.is_over() { return; }
        (door.tell)(Call { from, what: asked, stop, answer });
    });
    if begun.is_err() { lock(&to.open).retain(|o| o.0 != n); to.fails(&back, "Windfall has no room for this now: try again"); }
}

/// A key is good from inside the family, and for one connection at a time: the newest.
fn key(door: &Inner, line: &Arc<Line>, key: &str) -> bool {
    let is_family = lock(&line.at).as_ref().is_some_and(Running::is_family);
    let mut all = lock(&door.keys);
    let Some(k) = all.iter_mut().find(|k| k.key == key) else { drop(all); note("a caller had a key that is not good, or not any more"); return false };
    if !is_family { drop(all); note("a key came from a program that Windfall has not started: it is taken for a stranger"); return false; }
    if line.ours.set(k.whom.clone()).is_err() { return false; }
    if let Some(before) = k.by.replace(line.clone()) { before.out.end(); drop(all); note("a key came a second time: the first connection with it is ended"); }
    true
}

impl Line {
    fn who(&self) -> Caller {
        self.who.get_or_init(|| {
            let at = lock(&self.at).take();
            match self.ours.get() { Some(o) => Caller { pid: at.as_ref().map_or(0, |r| r.pid), program: at.map(|r| r.file.to_string_lossy().into_owned()).unwrap_or_default(), ours: Some(o.clone()), ..Default::default() }, None => who::caller(at) }
        }).clone()
    }
    fn gives(&self, id: &Json, r: &Json) { self.puts(id, true, "result", &r.to_string()); }
    fn fails(&self, id: &Json, why: &str) { let mut s = String::new(); write_str(&mut s, why); self.puts(id, false, "error", &s); }
    /// "ok" is what 0.17's program looks at.
    fn puts(&self, id: &Json, ok: bool, key: &str, value: &str) { self.out.put(0, format!("{{\"id\":{id},\"ok\":{ok},\"{key}\":{value}}}")); }
}

/// What a picture is, by how it begins: whoever gets it refuses one that is called something else.
pub fn type_of(picture: &[u8]) -> &'static str { if picture.starts_with(b"\x89PNG") { "image/png" } else if picture.starts_with(b"GIF8") { "image/gif" } else if picture.starts_with(b"RIFF") { "image/webp" } else { "image/jpeg" } }

fn answer_in(form: &Form, parts: Vec<Part>, last: bool) -> Result<String, String> {
    let words = |parts: &[Part]| parts.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n");
    Ok(match form {
        Form::Parts => {
            let all: Vec<Json> = parts.into_iter().map(|p| match p { Part::Text(t) => obj! { "text": t }, Part::Picture(p) => obj! { "picture": text::base64(&p), "type": type_of(&p) } }).collect();
            obj! { "parts": all, "last": last }.to_string()
        }
        Form::Text => obj! { "text": words(&parts) }.to_string(),
        Form::Old(method) => {
            let picture = parts.iter().find_map(|p| if let Part::Picture(p) = p { Some(p) } else { None });
            crate::old::told(method, words(&parts), picture.map(|p| (text::base64(p), type_of(p))))?.to_string()
        }
    })
}
