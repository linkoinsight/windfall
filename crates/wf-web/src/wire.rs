//! The line to the browser: JSON messages with a zero byte after each, over two pipes that only the two of us hold.
//!
//! One thread reads and one writes, so nobody who asks can be held up by a browser that has stopped listening.
use std::collections::HashMap;
use std::io::{PipeReader, PipeWriter, Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_base::json::{Json, write_str};
use wf_base::stop::Stop;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};

/// Longer than any answer that makes sense: a page cannot fill our memory.
const MOST: usize = 96 << 20;

/// A lock that a thread which fell over in the middle does not take with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Fail { /** The browser is not there any more. */ Over, Late, Stopped, /** The browser's own words. */ Said(String) }
impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self { Fail::Over => "the browser has closed", Fail::Late => "the page did not answer in time", Fail::Stopped => "it was stopped", Fail::Said(s) => s })
    }
}
impl From<Fail> for String { fn from(f: Fail) -> String { f.to_string() } }
impl From<String> for Fail { fn from(s: String) -> Fail { Fail::Said(s) } }
pub type Got<T = Json> = Result<T, Fail>;

/// Rung when something has come. Waited for together with the stop, so both are heard at once.
pub struct Bell(HANDLE);
// SAFETY: an event may be set and waited for from any thread.
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}
impl Drop for Bell { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }
impl Bell {
    pub fn new() -> Arc<Bell> { Arc::new(Bell(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default())) }
    pub fn ring(&self) { let _ = unsafe { SetEvent(self.0) }; }
    /// False when it was stopped. It may come back early.
    pub fn wait(&self, most: Duration, stop: &Stop) -> bool {
        if self.0.is_invalid() { return stop.rest(most.min(Duration::from_millis(5))); }
        let ms = most.as_micros().div_ceil(1000).min(60_000) as u32;
        let r = unsafe { WaitForMultipleObjects(&[stop.event(), self.0], false, ms) };
        r != WAIT_OBJECT_0 && !stop.is_set()
    }
}

type Then = Box<dyn FnOnce(Got) + Send>;
enum Slot { Waits(Arc<Bell>), Has(Got), Then(Then) }
#[derive(Default)]
struct Inner { last: u32, slots: HashMap<u32, Slot>, bells: Vec<Arc<Bell>>, over: bool }

pub struct Wire { inner: Mutex<Inner>, out: Sender<String> }
pub type Event<'a> = (&'a str, &'a Json, Option<&'a str>);

impl Wire {
    /// `take` is called with every event, in order, on the reading thread: it has to be quick and may not wait for an answer.
    /// `wants` says which events are worth reading at all.
    pub fn new(to: PipeWriter, from: PipeReader, wants: fn(&str) -> bool, take: impl Fn(&Arc<Wire>, Event) + Send + 'static) -> std::io::Result<Arc<Wire>> {
        let (out, lines) = channel();
        let w = Arc::new(Wire { inner: Mutex::default(), out });
        let thread = |name: &str| std::thread::Builder::new().name(name.into()).stack_size(512 << 10);
        thread("web-write").spawn(move || write(to, lines))?;
        let weak = Arc::downgrade(&w);
        thread("web-read").spawn(move || {
            // Held only while something is taken in: when the last owner lets go, the pipes close and the browser ends.
            read(from, |m| match weak.upgrade() { Some(w) => { w.take(m, wants, &take); true } None => false });
            if let Some(w) = weak.upgrade() { w.end(); }
        })?;
        Ok(w)
    }

    pub fn is_over(&self) -> bool { lock(&self.inner).over }

    fn send(&self, method: &str, with: &Json, session: Option<&str>, slot: Slot) -> Got<u32> {
        let id = {
            let mut i = lock(&self.inner);
            if i.over { return Err(Fail::Over); }
            i.last = i.last.wrapping_add(1).max(1);
            let id = i.last;
            i.slots.insert(id, slot);
            id
        };
        let mut s = format!("{{\"id\":{id},\"method\":\"{method}\"");
        if let Some(on) = session { s.push_str(",\"sessionId\":"); write_str(&mut s, on); }
        if !with.is_null() { s.push_str(",\"params\":"); s.push_str(&with.to_string()); }
        s.push_str("}\0");
        if self.out.send(s).is_err() { lock(&self.inner).slots.remove(&id); return Err(Fail::Over); }
        Ok(id)
    }

    /// Asks, and leaves it to the caller when to wait for the answer: several can be under way at once.
    pub fn ask(self: &Arc<Self>, method: &str, with: Json, session: Option<&str>) -> Got<Asked> { self.ask_on(method, with, session, &Bell::new()) }
    /// With a bell of the caller's, who waits for other things as well.
    pub fn ask_on(self: &Arc<Self>, method: &str, with: Json, session: Option<&str>, bell: &Arc<Bell>) -> Got<Asked> {
        let id = self.send(method, &with, session, Slot::Waits(bell.clone()))?;
        Ok(Asked { wire: self.clone(), id, bell: bell.clone() })
    }
    pub fn call(self: &Arc<Self>, method: &str, with: Json, session: Option<&str>, most: Duration, stop: &Stop) -> Got { self.ask(method, with, session)?.wait(most, stop) }
    /// Nobody waits for it.
    pub fn post(&self, method: &str, with: Json, session: Option<&str>) { let _ = self.send(method, &with, session, Slot::Then(Box::new(|_| {}))); }
    /// `then` is called on the reading thread.
    pub fn post_then(&self, method: &str, with: Json, session: Option<&str>, then: impl FnOnce(Got) + Send + 'static) { let _ = self.send(method, &with, session, Slot::Then(Box::new(then))); }

    /// Rings `bell` for every event, for as long as the guard is held.
    pub fn listen(self: &Arc<Self>, bell: &Arc<Bell>) -> Listening { lock(&self.inner).bells.push(bell.clone()); Listening { wire: self.clone(), bell: bell.clone() } }
    pub fn ring(&self) { for b in &lock(&self.inner).bells { b.ring(); } }

    fn take(self: &Arc<Self>, message: &[u8], wants: fn(&str) -> bool, take: &dyn Fn(&Arc<Wire>, Event)) {
        // An event nobody cares for is not even read: a page that loads sends thousands.
        if let Some(rest) = message.strip_prefix(b"{\"method\":\"") && let Some(n) = rest.iter().position(|b| *b == b'"') && !std::str::from_utf8(&rest[..n]).is_ok_and(wants) { return; }
        let Ok(text) = std::str::from_utf8(message) else { return };
        let Ok(mut m) = Json::parse(text) else { return };
        if let Some(id) = m.get("id").int() {
            let got = match m.get("error") { Json::Null => Ok(m.remove("result").unwrap_or_default()), e => Err(Fail::Said(e.get("message").str().unwrap_or("it could not be done").into())) };
            let then = {
                let mut i = lock(&self.inner);
                let id = id as u32;
                match i.slots.remove(&id) {
                    Some(Slot::Waits(b)) => { i.slots.insert(id, Slot::Has(got)); b.ring(); None }
                    Some(Slot::Then(f)) => Some((f, got)),
                    _ => None,
                }
            };
            if let Some((f, got)) = then { f(got); self.ring(); }
        } else if let Some(method) = m.get("method").str() {
            take(self, (method, m.get("params"), m.get("sessionId").str()));
            self.ring();
        }
    }

    fn end(&self) {
        let left = { let mut i = lock(&self.inner); i.over = true; std::mem::take(&mut i.slots) };
        let mut has = Vec::new();
        for (id, s) in left {
            match s {
                Slot::Waits(b) => { has.push(b); lock(&self.inner).slots.insert(id, Slot::Has(Err(Fail::Over))); }
                Slot::Then(f) => f(Err(Fail::Over)),
                h => { lock(&self.inner).slots.insert(id, h); }
            }
        }
        for b in has { b.ring(); }
        self.ring();
    }
}

/// An answer that is on its way.
pub struct Asked { wire: Arc<Wire>, id: u32, bell: Arc<Bell> }
impl Drop for Asked { fn drop(&mut self) { lock(&self.wire.inner).slots.remove(&self.id); } }
impl Asked {
    /// The answer, if it is there.
    pub fn now(&self) -> Option<Got> {
        let mut i = lock(&self.wire.inner);
        match i.slots.remove(&self.id) { Some(Slot::Has(g)) => Some(g), Some(s) => { i.slots.insert(self.id, s); None } None => Some(Err(Fail::Over)) }
    }
    pub fn wait(self, most: Duration, stop: &Stop) -> Got {
        let until = Instant::now() + most;
        loop {
            if let Some(g) = self.now() { return g; }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() { return Err(Fail::Late); }
            if !self.bell.wait(left, stop) { return Err(Fail::Stopped); }
        }
    }
}

pub struct Listening { wire: Arc<Wire>, bell: Arc<Bell> }
impl Drop for Listening { fn drop(&mut self) { let mut i = lock(&self.wire.inner); if let Some(n) = i.bells.iter().position(|b| Arc::ptr_eq(b, &self.bell)) { i.bells.swap_remove(n); } } }

fn write(mut to: PipeWriter, lines: Receiver<String>) { while let Ok(s) = lines.recv() { if to.write_all(s.as_bytes()).is_err() { return; } } }

fn read(mut from: impl Read, mut each: impl FnMut(&[u8]) -> bool) {
    let mut part = vec![0u8; 1 << 16];
    let mut whole: Vec<u8> = Vec::new();
    loop {
        let n = match from.read(&mut part) { Ok(0) | Err(_) => return, Ok(n) => n };
        let mut rest = part.get(..n).unwrap_or_default();
        while let Some(end) = rest.iter().position(|b| *b == 0) {
            let go = if whole.is_empty() { each(&rest[..end]) } else { whole.extend_from_slice(&rest[..end]); let go = each(&whole); whole.clear(); go };
            if !go { return; }
            rest = &rest[end + 1..];
        }
        whole.extend_from_slice(rest);
        if whole.len() > MOST { return; }
        if whole.is_empty() && whole.capacity() > 4 << 20 { whole = Vec::new(); }
    }
}

/// Bytes written as letters, as pictures come.
pub fn from_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for c in text.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 { n -= 8; out.push((bits >> n) as u8); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::obj;
    #[test]
    fn base64() { assert_eq!(from_base64("aGVqIGTDpQ=="), "hej då".as_bytes()); assert_eq!(from_base64(""), b""); assert_eq!(from_base64("_-8="), [0xff, 0xef]); }

    /// The other end, as a browser would be.
    fn pair(wants: fn(&str) -> bool, take: impl Fn(&Arc<Wire>, Event) + Send + 'static) -> (Arc<Wire>, PipeReader, PipeWriter) {
        let ((there, to), (from, back)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
        (Wire::new(to, from, wants, take).unwrap(), there, back)
    }
    fn next(r: &mut PipeReader) -> Json { let mut b = Vec::new(); let mut c = [0]; loop { r.read_exact(&mut c).unwrap(); if c[0] == 0 { return Json::parse(std::str::from_utf8(&b).unwrap()).unwrap(); } b.push(c[0]); } }

    #[test]
    fn answers_find_their_questions_and_a_stop_is_heard_at_once() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let (w, mut there, mut back) = pair(|m| m == "A.b", move |_, (m, p, on)| lock(&s).push(format!("{m} {} {on:?}", p.get("x").text())));
        let stop = Stop::new();
        let (a, b) = (w.ask("One", obj! { "k": "å" }, None).unwrap(), w.ask("Two", Json::Null, Some("s1")).unwrap());
        let (q1, q2) = (next(&mut there), next(&mut there));
        assert_eq!((q1.get("method").text(), q1.at("params.k").text(), q2.get("sessionId").text(), q2.has("params")), ("One", "å", "s1", false));
        // The other way round, in pieces, with events in between that nobody wants.
        let answer = format!("{{\"id\":{},\"result\":{{\"v\":2}}}}\0{{\"method\":\"No.thing\",\"params\":not even json}}\0{{\"method\":\"A.b\",\"params\":{{\"x\":\"y\"}},\"sessionId\":\"s1\"}}\0{{\"id\":{},\"error\":{{\"message\":\"no\"}}}}\0", q2.get("id"), q1.get("id"));
        for piece in answer.as_bytes().chunks(7) { back.write_all(piece).unwrap(); }
        assert_eq!(b.wait(Duration::from_secs(5), &stop).unwrap().get("v").int(), Some(2));
        assert_eq!(a.wait(Duration::from_secs(5), &stop), Err(Fail::Said("no".into())));
        assert_eq!(*lock(&seen), ["A.b y Some(\"s1\")"]);
        assert_eq!(w.call("Never", Json::Null, None, Duration::from_millis(30), &stop), Err(Fail::Late));
        let s = stop.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); s.set(); });
        let t = Instant::now();
        assert_eq!(w.call("Never", Json::Null, None, Duration::from_secs(9), &stop), Err(Fail::Stopped));
        assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
        // When it goes, everybody who waits hears it.
        let w2 = w.clone();
        let t = std::thread::spawn(move || w2.call("Never", Json::Null, None, Duration::from_secs(9), &Stop::new()));
        std::thread::sleep(Duration::from_millis(50));
        drop(back);
        assert_eq!(t.join().unwrap(), Err(Fail::Over));
        assert!(w.is_over() && w.ask("X", Json::Null, None).is_err());
    }
}
