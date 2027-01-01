//! Threads that put the questions to other programs. One that gets no answer is left behind; whoever asked goes on when the time is over.
use crate::uia::Uia;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;
use wf_base::stop::Stop;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};

/// Never fails: what a thread that broke left behind is still there to be used.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }

pub(crate) struct Event(pub HANDLE);
// SAFETY: a handle to an event may be used from any thread.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    pub fn new() -> Event { Event(unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default()) }
    pub fn set(&self) { let _ = unsafe { SetEvent(self.0) }; }
}
impl Drop for Event { fn drop(&mut self) { if !self.0.is_invalid() { let _ = unsafe { CloseHandle(self.0) }; } } }

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Late { Stopped, TimeOver, /** It has not answered the questions before this one yet. */ Busy }

type Job = Box<dyn FnOnce(&Uia) + Send>;
/// So many unanswered questions may one program have. Then it is left alone until it has answered one of them.
const UNANSWERED: u32 = 3;

#[derive(Clone, Default)]
pub(crate) struct Askers(Arc<Inner>);
#[derive(Default)]
struct Inner { free: Mutex<Vec<mpsc::Sender<Job>>>, waiting: Mutex<HashMap<u32, u32>> }

impl Askers {
    /// Puts it to the program with this process number, and waits so long for the answer. It hears the stop at once.
    pub fn ask<T: Send + 'static>(&self, pid: u32, most: Duration, stop: &Stop, question: impl FnOnce(&Uia) -> T + Send + 'static) -> Result<T, Late> {
        let answer = self.put(pid, question).ok_or(Late::Busy)?;
        answer.wait(most, stop)
    }
    /// Puts it and comes back at once. None when the program owes too many answers.
    pub fn put<T: Send + 'static>(&self, pid: u32, question: impl FnOnce(&Uia) -> T + Send + 'static) -> Option<Answer<T>> {
        { let mut w = lock(&self.0.waiting); let n = w.entry(pid).or_default(); if *n >= UNANSWERED && pid != 0 { return None; } *n += 1; }
        let slot = Arc::new((Mutex::new(None), Event::new()));
        let (there, all) = (slot.clone(), self.0.clone());
        let mut job: Job = Box::new(move |uia| {
            let got = question(uia);
            { let mut w = lock(&all.waiting); if let Some(n) = w.get_mut(&pid) { *n -= 1; if *n == 0 { w.remove(&pid); } } }
            *lock(&there.0) = Some(got);
            there.1.set();
        });
        loop {
            let Some(one) = lock(&self.0.free).pop() else { break };
            match one.send(job) { Ok(()) => return Some(Answer(slot)), Err(back) => job = back.0 }
        }
        let started = self.start(job);
        started.then_some(Answer(slot))
    }
    /// So many threads that are ready, so that the first question does not wait for one to be made.
    pub fn warm(&self, n: usize) { for _ in 0..n { self.start(Box::new(|_| {})); } }

    fn start(&self, first: Job) -> bool {
        let (tell, hear) = mpsc::channel::<Job>();
        let (inner, own) = (Arc::downgrade(&self.0), tell);
        std::thread::Builder::new().name("eyes-ask".into()).spawn(move || {
            let uia = Uia::new();
            let mut job = first;
            loop {
                job(&uia);
                // Free again. When there are enough of them, or Eyes is gone, it ends.
                { let Some(all) = inner.upgrade() else { return }; let mut free = lock(&all.free); if free.len() >= 6 { return; } free.push(own.clone()); }
                job = loop { match hear.recv_timeout(Duration::from_secs(20)) { Ok(next) => break next, Err(_) if inner.strong_count() == 0 => return, Err(_) => {} } };
            }
        }).is_ok()
    }
}

pub(crate) struct Answer<T>(Arc<(Mutex<Option<T>>, Event)>);
impl<T> Answer<T> {
    pub fn wait(&self, most: Duration, stop: &Stop) -> Result<T, Late> {
        if stop.is_set() { return Err(Late::Stopped); }
        let r = unsafe { WaitForMultipleObjects(&[self.0.1.0, stop.event()], false, most.as_millis().min(u32::MAX as u128 - 1) as u32) };
        if let Some(v) = lock(&self.0.0).take() { return Ok(v); }
        Err(if r.0 == WAIT_OBJECT_0.0 + 1 || stop.is_set() { Late::Stopped } else { Late::TimeOver })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    #[test]
    fn nobody_waits_longer_than_said_and_no_program_gets_a_pile() {
        let a = Askers::default();
        let stop = Stop::new();
        assert_eq!(a.ask(7, Duration::from_secs(5), &stop, |_| 3), Ok(3));
        let t = Instant::now();
        for _ in 0..UNANSWERED { assert_eq!(a.ask(7, Duration::from_millis(20), &stop, |_| std::thread::sleep(Duration::from_millis(3000))), Err(Late::TimeOver)); }
        assert_eq!(a.ask(7, Duration::from_secs(5), &stop, |_| ()), Err(Late::Busy));
        assert!(t.elapsed() < Duration::from_millis(2500), "{:?}", t.elapsed());
        assert_eq!(a.ask(8, Duration::from_secs(5), &stop, |_| 4), Ok(4));
        std::thread::sleep(Duration::from_millis(3500));
        assert_eq!(a.ask(7, Duration::from_secs(5), &stop, |_| 5), Ok(5));
        let (s, t) = (stop.clone(), Instant::now());
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); s.set(); });
        assert_eq!(a.ask(9, Duration::from_secs(5), &stop, |_| std::thread::sleep(Duration::from_secs(4))), Err(Late::Stopped));
        // Far less than the four seconds it would have taken; a busy computer needs some of it.
        assert!(t.elapsed() < Duration::from_millis(2500), "{:?}", t.elapsed());
    }
}
