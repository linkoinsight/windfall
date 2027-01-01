//! A stop that everything which waits can hear at once, and waits that keep their time to the millisecond.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::*;

// SAFETY, where nothing else is said: the handles are made in here and closed by `Drop` and nowhere else. One that could not be made is zero: Windows says no to it at once.

struct Inner { event: HANDLE, set: AtomicBool, shared: bool }
// SAFETY: an event may be set and waited for from any thread. It is closed when the last who holds this lets go.
unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}
impl Drop for Inner { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.event) }; } }

/// Given along to everything that one request sets going. Once set it stays set: the next request gets a new one.
#[derive(Clone)]
pub struct Stop(Arc<Inner>);
impl Default for Stop { fn default() -> Self { Stop::new() } }
impl Stop {
    pub fn new() -> Stop { Stop(Arc::new(Inner { event: unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default(), set: AtomicBool::new(false), shared: false })) }
    /// The same one in every process that asks for this name, for as long as one of them holds it. Used between the app and its workers.
    pub fn named(name: &str) -> Stop {
        let name = crate::text::wide(&format!("Local\\{name}"));
        Stop(Arc::new(Inner { event: unsafe { CreateEventW(None, true, false, windows::core::PCWSTR(name.as_ptr())) }.unwrap_or_default(), set: AtomicBool::new(false), shared: true }))
    }
    pub fn set(&self) { self.0.set.store(true, Ordering::SeqCst); let _ = unsafe { SetEvent(self.0.event) }; }
    pub fn is_set(&self) -> bool { self.0.set.load(Ordering::SeqCst) || self.0.shared && unsafe { WaitForSingleObject(self.0.event, 0) } == WAIT_OBJECT_0 }
    /// For waiting on it together with something else.
    pub fn event(&self) -> HANDLE { self.0.event }
    /// Waits so long, or until it is stopped. False when it was stopped.
    pub fn rest(&self, time: Duration) -> bool {
        if time.is_zero() { return !self.is_set(); }
        match Timer::after(time) { Some(t) => { let r = unsafe { WaitForMultipleObjects(&[self.0.event, t.0], false, time.as_millis() as u32 + 50) }; r != WAIT_OBJECT_0 && !self.is_set() } None => { std::thread::sleep(time); !self.is_set() } }
    }
    /// Looks again and again, soon at first and then more seldom, until it is so or the time is over. None when it was stopped or the time was over.
    pub fn until<T>(&self, most: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
        let start = Instant::now();
        let mut pause = Duration::from_millis(4);
        loop {
            if let Some(v) = look() { return Some(v); }
            let left = most.checked_sub(start.elapsed())?;
            if !self.rest(pause.min(left)) { return None; }
            pause = (pause * 3 / 2).min(Duration::from_millis(40));
        }
    }
}

/// Windows' own sleep is only as exact as 16 ms. This one is exact to about half a millisecond.
struct Timer(HANDLE);
impl Drop for Timer { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }
impl Timer {
    fn after(t: Duration) -> Option<Timer> {
        let h = Timer(unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok()?);
        unsafe { SetWaitableTimer(h.0, &-((t.as_nanos() / 100) as i64).max(1), 0, None, None, false) }.ok()?;
        Some(h)
    }
}
pub fn rest(t: Duration) { match Timer::after(t) { Some(h) => { unsafe { WaitForSingleObject(h.0, INFINITE) }; } None => std::thread::sleep(t) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_and_heard_at_once() {
        let t = Instant::now();
        for _ in 0..20 { rest(Duration::from_millis(2)); }
        assert!((38..200).contains(&(t.elapsed().as_millis() as u64)), "{:?}", t.elapsed());
        let s = Stop::new();
        let other = s.clone();
        std::thread::spawn(move || { rest(Duration::from_millis(30)); other.set(); });
        let t = Instant::now();
        assert!(!s.rest(Duration::from_secs(5)) && t.elapsed() < Duration::from_secs(1));
        assert!(s.is_set() && !s.rest(Duration::ZERO) && s.until(Duration::from_secs(5), || None::<()>).is_none());
        let name = format!("wf-test-{}", std::process::id());
        let (here, there) = (Stop::named(&name), Stop::named(&name));
        assert!(!there.is_set());
        here.set();
        assert!(there.is_set() && !there.rest(Duration::from_secs(5)));
        let mut n = 0;
        assert_eq!(Stop::new().until(Duration::from_secs(5), || { n += 1; (n == 5).then_some(n) }), Some(5));
    }
}
