//! The pipe itself, from both of its ends: lines in and out at the same time on one thread, and nothing the other side does or leaves undone
//! holds up anybody else.
use std::collections::VecDeque;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::child::LONGEST;
use wf_base::rights::{OnlyMe, person};
use wf_base::text::wide;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, Result};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle` for longer than the call takes, and a text ends with a zero.

pub fn raw(h: &OwnedHandle) -> HANDLE { HANDLE(h.as_raw_handle()) }
// SAFETY: called with what Windows has just made for us and with nothing else, so nobody but us closes it.
pub fn own(h: HANDLE) -> OwnedHandle { unsafe { OwnedHandle::from_raw_handle(h.0) } }
fn event(by_hand: bool) -> Result<OwnedHandle> { unsafe { CreateEventW(None, by_hand, false, None) }.map(own) }
pub fn is(e: &windows::core::Error, code: WIN32_ERROR) -> bool { e.code() == code.to_hresult() }

#[cfg(test)]
pub fn name() -> Vec<u16> { let [usual, _] = names(); usual }
/// The name is one for the whole computer. When somebody else who is signed in has it, the person has one of their own: the second.
pub fn names() -> [Vec<u16>; 2] {
    let usual = format!("\\\\.\\pipe\\windfall-desktop-v1{}", crate::trial());
    [wide(&usual), wide(&format!("{usual}-{}", person().unwrap_or_default()))]
}

/// What is on its way to the other side. Putting something here never waits, whatever the other side does.
pub struct Out { all: Mutex<Queue>, news: OwnedHandle }
#[derive(Default)]
struct Queue { lines: VecDeque<(u64, String)>, size: usize, over: bool }
impl Out {
    pub fn new() -> Result<Out> { Ok(Out { all: Mutex::default(), news: event(false)? }) }
    fn all(&self) -> std::sync::MutexGuard<'_, Queue> { self.all.lock().unwrap_or_else(|e| e.into_inner()) }
    /// `n` is for taking it back, as long as it has not been sent. False when the connection is over.
    pub fn put(&self, n: u64, mut line: String) -> bool {
        line.push('\n');
        { let mut q = self.all(); if q.over { return false; } q.size += line.len(); q.lines.push_back((n, line)); }
        self.wake();
        true
    }
    pub fn take_back(&self, n: u64) -> bool { let mut q = self.all(); let Some(i) = q.lines.iter().position(|l| l.0 == n) else { return false }; if let Some(l) = q.lines.remove(i) { q.size -= l.1.len(); } true }
    pub fn has(&self, n: u64) -> bool { self.all().lines.iter().any(|l| l.0 == n) }
    /// The connection ends now, wherever it is.
    pub fn end(&self) { self.all().over = true; self.wake(); }
    pub fn is_over(&self) -> bool { self.all().over }
    pub fn event(&self) -> HANDLE { raw(&self.news) }
    /// Until something has happened here. That may turn out to be nothing.
    pub fn wait(&self) { unsafe { WaitForSingleObject(raw(&self.news), INFINITE) }; }
    pub fn wake(&self) { let _ = unsafe { SetEvent(raw(&self.news)) }; }
    pub fn next(&self) -> Vec<u8> { let mut q = self.all(); let l = q.lines.pop_front().map(|l| l.1).unwrap_or_default(); q.size -= l.len(); l.into_bytes() }
}

/// One thing asked of Windows that goes on by itself. Its buffer has to outlive it: letting go of it takes it back and waits until Windows has let go too.
pub struct Going { h: HANDLE, over: Box<OVERLAPPED>, done: OwnedHandle, goes: bool }
impl Going {
    pub fn new(h: HANDLE) -> Result<Going> { let done = event(true)?; Ok(Going { h, over: Box::new(OVERLAPPED { hEvent: raw(&done), ..Default::default() }), done, goes: false }) }
    pub fn event(&self) -> HANDLE { raw(&self.done) }
    fn begun(&mut self, r: Result<()>) -> bool { self.goes = match &r { Ok(()) => true, Err(e) => is(e, ERROR_IO_PENDING) }; self.goes }
    // SAFETY, of these two: Windows holds on to the room after the call has come back, until the thing is over or this is let go of. `talk` is the only one that calls them. It makes its
    // rooms before the two `Going`, so they go after them, and changes neither while one of them `goes`.
    fn read(&mut self, to: &mut [u8]) -> bool { let r = unsafe { ReadFile(self.h, Some(to), None, Some(&mut *self.over)) }; self.begun(r) }
    fn write(&mut self, from: &[u8]) -> bool { let r = unsafe { WriteFile(self.h, Some(from), None, Some(&mut *self.over)) }; self.begun(r) }
    /// Somebody may be there already, and may have gone again as well.
    pub fn listen(&mut self) -> bool {
        for _ in 0..100 {
            match unsafe { ConnectNamedPipe(self.h, Some(&mut *self.over)) } {
                Err(e) if is(&e, ERROR_PIPE_CONNECTED) => return unsafe { SetEvent(self.event()) }.is_ok(),
                Err(e) if is(&e, ERROR_NO_DATA) => { let _ = unsafe { DisconnectNamedPipe(self.h) }; }
                r => return self.begun(r),
            }
        }
        false
    }
    /// None while it goes on.
    fn over(&mut self) -> Option<Result<usize>> {
        if !self.goes { return None; }
        let mut n = 0;
        let r = unsafe { GetOverlappedResult(self.h, &*self.over, &mut n, false) };
        if r.as_ref().is_err_and(|e| is(e, ERROR_IO_INCOMPLETE)) { return None; }
        self.goes = false;
        Some(r.map(|_| n as usize))
    }
    /// What it listened for has come, or has failed.
    pub fn came(&mut self) -> bool { !self.goes || self.over().is_some_and(|r| r.is_ok()) }
}
// SAFETY: the last call waits until Windows has let go. Only then do `over` and the room, which it was writing in, go.
impl Drop for Going { fn drop(&mut self) { if self.goes { let mut n = 0; unsafe { let _ = CancelIoEx(self.h, Some(&*self.over)); let _ = GetOverlappedResult(self.h, &*self.over, &mut n, true); } } } }

const PIECE: usize = 64 << 10;
/// More than this waiting for somebody who does not read: then nothing more is read from them either.
const MUCH: usize = 4 << 20;
/// Nobody who still means to read lets one piece lie for so long.
const STUCK: Duration = Duration::from_secs(60);

/// Until the other side goes away, [`Out::end`] is called, or `each` says that it is enough: then what is on its way still goes out, and they have a second
/// to read it. `first` goes before everything else. `each` is given None for a line that is too long.
pub fn talk(h: HANDLE, out: &Out, first: String, each: &mut dyn FnMut(Option<&[u8]>) -> bool) {
    let (mut room, mut have, mut seen, mut passing) = (vec![0u8; PIECE], Vec::<u8>::new(), 0, false);
    let (mut goes, mut sent) = (first.into_bytes(), 0);
    let (Ok(mut read), Ok(mut write)) = (Going::new(h), Going::new(h)) else { return };
    let (mut moved, mut leaves) = (Instant::now(), None::<Instant>);
    loop {
        if !write.goes {
            if sent >= goes.len() { (goes, sent) = (out.next(), 0); }
            if !goes.is_empty() { moved = Instant::now(); if !write.write(&goes[sent..goes.len().min(sent + PIECE)]) { return; } }
        }
        if !read.goes && (out.all().size < MUCH || leaves.is_some()) && !read.read(&mut room) { return; }
        let mut on = vec![raw(&out.news)];
        for g in [&read, &write] { if g.goes { on.push(g.event()); } }
        let left = match leaves { _ if write.goes => Some(if leaves.is_some() { Duration::from_secs(1) } else { STUCK }.saturating_sub(moved.elapsed())), Some(l) => Some(Duration::from_secs(1).saturating_sub(l.elapsed())), None => None };
        if left.is_some_and(|l| l.is_zero()) { return; }
        let w = unsafe { WaitForMultipleObjects(&on, false, left.map_or(INFINITE, |l| l.as_millis() as u32 + 1)) };
        if w == WAIT_FAILED || out.is_over() { return; }
        match write.over() { Some(Ok(n)) => { sent += n; if leaves.is_some() { leaves = Some(Instant::now()); } } Some(Err(_)) => return, None => {} }
        match read.over() {
            None => {}
            Some(Err(_)) => return,
            Some(Ok(_)) if leaves.is_some() => {}
            Some(Ok(n)) => {
                have.extend_from_slice(room.get(..n).unwrap_or_default());
                let mut from = 0;
                while let Some(i) = have.iter().skip(seen).position(|&b| b == b'\n').map(|i| i + seen) {
                    let line = have.get(from..i).unwrap_or_default();
                    let long = std::mem::take(&mut passing) || line.len() > LONGEST;
                    if !each((!long).then_some(line)) { leaves = Some(Instant::now()); break; }
                    (from, seen) = (i + 1, i + 1);
                }
                if from > 0 || leaves.is_some() { have.drain(..from); if have.is_empty() && have.capacity() > 1 << 20 { have = Vec::new(); } }
                if have.len() > LONGEST { have = Vec::new(); passing = true; }
                if passing { have.clear(); }
                seen = have.len();
            }
        }
    }
}

/// Every place there will ever be, made at once: as long as they stand nobody can put one of their own beside them.
pub fn places(name: &[u16], n: u32) -> Result<Vec<OwnedHandle>> {
    let mine = OnlyMe::new()?;
    let mut all = Vec::new();
    for i in 0..n {
        let how = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if i == 0 { FILE_FLAG_FIRST_PIPE_INSTANCE } else { Default::default() };
        let h = unsafe { CreateNamedPipeW(PCWSTR(name.as_ptr()), how, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, n, PIECE as u32, PIECE as u32, 0, Some(mine.attributes())) };
        if h.is_invalid() { return Err(windows::core::Error::from_thread()); }
        all.push(own(h));
    }
    Ok(all)
}

/// The end of somebody who calls. It may ask who we are, and may not act as us.
pub fn call(name: &[u16], most: Duration) -> Result<OwnedHandle> {
    let from = Instant::now();
    loop {
        let r = unsafe { CreateFileW(PCWSTR(name.as_ptr()), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) };
        match r {
            Ok(h) => return Ok(own(h)),
            Err(e) if is(&e, ERROR_PIPE_BUSY) && from.elapsed() < most => { let _ = unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), 100) }; }
            Err(e) => return Err(e),
        }
    }
}
