//! Questions to other programs, put by a thread that can be left behind: a program that does not answer costs the time it was given and no more.
//! The threads are kept: a new one costs more than most of the questions do.
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Late { /** No answer in time. It may still be done, later. */ TooLong, Stopped }

struct Done(HANDLE);
unsafe impl Send for Done {}
unsafe impl Sync for Done {}
impl Drop for Done { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }

/// A question, and what tells that it was answered.
struct Task { ask: Box<dyn FnOnce() + Send>, done: Arc<Done> }
/// Those that have nothing to do. One that is still at a question whose answer nobody waits for is not among them.
static IDLE: Mutex<Vec<Sender<Task>>> = Mutex::new(Vec::new());
/// So many are kept.
const KEPT: usize = 6;
fn idle() -> MutexGuard<'static, Vec<Sender<Task>>> { IDLE.lock().unwrap_or_else(PoisonError::into_inner) }

/// What is being asked. It may be waited for in several goes, so that somebody can look at the screen in between.
pub struct Asked<T> { answer: Arc<Mutex<Option<T>>>, done: Arc<Done>, from: Instant }
impl<T: Send + 'static> Asked<T> {
    pub fn wait(&self, most: Duration, stop: &Stop) -> Result<T, Late> {
        let r = unsafe { WaitForMultipleObjects(&[self.done.0, stop.event()], false, most.as_millis().min(3_600_000) as u32) };
        if r == WAIT_OBJECT_0 { return self.answer.lock().unwrap_or_else(PoisonError::into_inner).take().ok_or(Late::TooLong); }
        Err(if stop.is_set() { Late::Stopped } else { Late::TooLong })
    }
    pub fn took(&self) -> Duration { self.from.elapsed() }
}
pub fn ask<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Asked<T> {
    let asked = Asked { answer: Arc::new(Mutex::new(None)), done: Arc::new(Done(unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default())), from: Instant::now() };
    let to = asked.answer.clone();
    let mut task = Task { ask: Box::new(move || *to.lock().unwrap_or_else(PoisonError::into_inner) = Some(f())), done: asked.done.clone() };
    // The one that was at work last has everything at hand.
    let one = idle().pop();
    if let Some(one) = one { match one.send(task) { Ok(()) => return asked, Err(back) => task = back.0 } }
    let _ = std::thread::Builder::new().name("asker".into()).spawn(move || work(task));
    asked
}
fn work(mut task: Task) {
    // For good: this thread is ours, and what it is told of places is in real pixels.
    std::mem::forget(crate::win::Pixels::real());
    let (me, more) = channel();
    loop {
        (task.ask)();
        // It is free again before the answer is told, so that whoever asks one thing after the other needs only one.
        let is_kept = { let mut v = idle(); let has_room = v.len() < KEPT; if has_room { v.push(me.clone()); } has_room };
        let _ = unsafe { SetEvent(task.done.0) };
        if !is_kept { return; }
        match more.recv() { Ok(t) => task = t, Err(_) => return }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nobody_is_waited_for_without_an_end() {
        let s = Stop::new();
        assert_eq!(ask(|| 7).wait(Duration::from_secs(5), &s), Ok(7));
        let t = Instant::now();
        assert_eq!(ask(|| wf_base::stop::rest(Duration::from_millis(400))).wait(Duration::from_millis(30), &s), Err(Late::TooLong));
        assert!(t.elapsed() < Duration::from_millis(300), "{:?}", t.elapsed());
        let other = s.clone();
        std::thread::spawn(move || { wf_base::stop::rest(Duration::from_millis(20)); other.set(); });
        let t = Instant::now();
        assert_eq!(ask(|| wf_base::stop::rest(Duration::from_millis(900))).wait(Duration::from_secs(5), &s), Err(Late::Stopped));
        assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
    }
    #[test]
    fn one_thread_answers_one_after_the_other() {
        let s = Stop::new();
        let who = || ask(|| std::thread::current().id()).wait(Duration::from_secs(5), &s).unwrap();
        // Others may be asking meanwhile, so it is not always the same one; but far fewer than questions.
        let t = Instant::now();
        let all: std::collections::HashSet<_> = (0..200).map(|_| who()).collect();
        println!("200 questions, {} threads, {:?}", all.len(), t.elapsed());
        assert!(all.len() <= KEPT + 4, "{}", all.len());
        // Many at once are all answered.
        let v: Vec<_> = (0..40).map(|n| ask(move || { wf_base::stop::rest(Duration::from_millis(5)); n })).collect();
        assert_eq!(v.iter().map(|a| a.wait(Duration::from_secs(5), &s).unwrap()).sum::<i32>(), 780);
        assert!(idle().len() <= KEPT);
    }
}
