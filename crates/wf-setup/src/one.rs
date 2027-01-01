//! Only one for each person, under the names 0.17 used, so that the two never run together.
use crate::run::{is_over, own, raw};
use std::os::windows::io::OwnedHandle;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::wide;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::PCWSTR;

// SAFETY, where nothing else is said: a handle in a call is owned (`own`) for longer than the call takes, and a name ends with a zero.

pub(crate) struct Names { one: Vec<u16>, show: Vec<u16>, end: Vec<u16> }
impl Names {
    pub(crate) fn new(mark: &str) -> Names { let n = |s: &str| wide(&format!("Local\\{s}{mark}")); Names { one: n("WindfallDesktopDaemon"), show: n("WindfallShow"), end: n("WindfallEnd") } }
    /// Nobody holds the name. One that we are not even allowed to look at does.
    pub(crate) fn is_free(&self) -> bool { match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(self.one.as_ptr())) } { Ok(h) => { own(h); false } Err(e) => e.code() == ERROR_FILE_NOT_FOUND.to_hresult() } }
    /// False when there is nobody who listens for it: none, or 0.17.
    pub(crate) fn ask_to_end(&self) -> bool { unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(self.end.as_ptr())) }.map(own).is_ok_and(|e| unsafe { SetEvent(raw(&e)) }.is_ok()) }
}

/// Only one for each person: the first gets this and holds it while it lives. Let go of, the next may begin.
pub struct Only { _one: OwnedHandle, show: OwnedHandle, end: OwnedHandle, over: Stop }
pub enum Start { First(Only), Other, /** 0.17 or one before it holds the place and could not be closed, as when it runs as administrator. Nobody has been shown anything. */ Stuck }

/// And whether nobody had made it before.
fn event(name: &[u16]) -> Option<(OwnedHandle, bool)> { let h = own(unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }.ok()?); Some((h, unsafe { GetLastError() } != ERROR_ALREADY_EXISTS)) }
/// The mutex is held by being there, not by a thread. None when somebody has it.
fn take(name: &[u16]) -> Option<OwnedHandle> {
    let h = own(unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.ok()?);
    (unsafe { GetLastError() } != ERROR_ALREADY_EXISTS).then_some(h)
}
/// `make_way` closes those before 0.18 that run, and says whether there were any; None where they are none of our business.
pub(crate) fn only_one(names: &Names, quietly: bool, make_way: Option<&dyn Fn() -> bool>) -> Start {
    // The events first: whoever finds the mutex taken finds them too, and one that is set before anybody listens stays set.
    let (show, end) = (event(&names.show).map(|e| e.0), event(&names.end));
    // Every one of ours has made the second event before it took the mutex, and 0.17 knows nothing of it.
    let nobody_listens = end.as_ref().is_some_and(|e| e.1);
    let mut end = end.map(|e| e.0);
    let mut one = take(&names.one);
    let after = std::env::var(crate::run::AFTER).ok().and_then(|v| v.parse::<u32>().ok());
    // SAFETY: on Windows this may be done whatever other threads do, says its documentation.
    if after.is_some() { unsafe { std::env::remove_var(crate::run::AFTER) }; }
    if one.is_none() && let Some(before) = after {
        // The one that has started us is about to end.
        let from = Instant::now();
        if let Ok(p) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, before) }.map(own) { is_over(raw(&p), Duration::from_secs(10)); }
        while one.is_none() && from.elapsed() < Duration::from_secs(11) { one = take(&names.one); if one.is_none() { wf_base::stop::rest(Duration::from_millis(10)); } }
    }
    if one.is_none() && nobody_listens && let Some(make_way) = make_way {
        if make_way() { let from = Instant::now(); while one.is_none() && from.elapsed() < Duration::from_secs(5) { one = take(&names.one); if one.is_none() { wf_base::stop::rest(Duration::from_millis(10)); } } }
        if one.is_none() {
            // Another one of ours may have been faster to the mutex although we had made the event before it. It holds the event as well, which 0.17 never does.
            drop(end.take());
            if unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(names.end.as_ptr())) }.map(own).is_err() {
                // Whoever held the place may have gone while we looked.
                one = take(&names.one);
                if one.is_none() { return Start::Stuck; }
                end = event(&names.end).map(|e| e.0);
            }
        }
    }
    match (one, show, end) {
        (Some(one), Some(show), Some(end)) => {
            // Asked of the one before us.
            let _ = unsafe { ResetEvent(raw(&end)) };
            Start::First(Only { _one: one, show, end, over: Stop::new() })
        }
        (_, show, _) => {
            // Somebody who opens it wants to see it. Whoever has just been clicked may hand the foreground on.
            if !quietly && let Some(show) = show { unsafe { let _ = AllowSetForegroundWindow(ASFW_ANY); let _ = SetEvent(raw(&show)); } }
            Start::Other
        }
    }
}

impl Only {
    fn listen(&self, to: &OwnedHandle, then: Box<dyn Fn() + Send>) {
        let Ok(to) = to.try_clone() else { return };
        let over = self.over.clone();
        let _ = std::thread::Builder::new().name("only".into()).stack_size(256 << 10).spawn(move || while unsafe { WaitForMultipleObjects(&[over.event(), raw(&to)], false, INFINITE) } == WAIT_EVENT(WAIT_OBJECT_0.0 + 1) { then(); });
    }
    /// Somebody has started it again: `shown` is called on a thread of its own.
    pub fn when_shown(&self, shown: Box<dyn Fn() + Send>) { self.listen(&self.show, shown); }
    /// An installer, or "Uninstall" in Windows' settings, wants this one to end: `ended` is called on a thread of its own, and there are 8 s for it. One that does
    /// not hear this is told as Windows tells programs when it closes down (WM_ENDSESSION), and ended when it does not hear that either.
    pub fn when_to_end(&self, ended: Box<dyn Fn() + Send>) { self.listen(&self.end, ended); }
}
impl Drop for Only { fn drop(&mut self) { self.over.set(); } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicU32, Ordering::SeqCst}};
    #[test]
    fn of_two_that_start_at_once_none_is_told_that_it_is_stuck() {
        let names = Names::new(&format!("Race{}", std::process::id()));
        // The other one comes between our event and our mutex.
        let (mutex, its) = (std::cell::Cell::new(take(&names.one)), std::cell::Cell::new(None));
        assert!(matches!(only_one(&names, true, Some(&|| { its.set(event(&names.end)); false })), Start::Other));
        // 0.17 holds the mutex and knows nothing of the event.
        drop(its.take());
        assert!(matches!(only_one(&names, true, Some(&|| false)), Start::Stuck));
        // It has gone while we looked for it.
        let Start::First(only) = only_one(&names, true, Some(&|| { drop(mutex.take()); false })) else { panic!() };
        assert!(names.ask_to_end());
        drop(only);
    }
    #[test]
    fn of_many_that_start_at_once_one_is_first_and_nobody_is_stuck() {
        // In whatever order Windows lets them run. There is none before 0.18, so `make_way` finds nobody; the page that installs has nobody to ask.
        for round in 0..200 {
            let names = Names::new(&format!("Many{}-{round}", std::process::id()));
            let go = std::sync::Barrier::new(3);
            let all: Vec<Start> = std::thread::scope(|s| {
                let each: Vec<_> = (0..3).map(|_| s.spawn(|| { go.wait(); only_one(&names, true, if round % 2 == 0 { Some(&|| false) } else { None }) })).collect();
                each.into_iter().map(|t| t.join().unwrap()).collect()
            });
            let n = |f: fn(&Start) -> bool| all.iter().filter(|s| f(s)).count();
            assert_eq!((n(|s| matches!(s, Start::First(_))), n(|s| matches!(s, Start::Stuck))), (1, 0), "round {round}");
        }
    }
    #[test]
    fn the_second_one_shows_the_first_unless_it_is_quiet() {
        let names = Names::new(&format!("Test{}", std::process::id()));
        assert!(!names.ask_to_end());
        let Start::First(only) = only_one(&names, false, None) else { panic!() };
        // Before anybody listens.
        assert!(matches!(only_one(&names, false, None), Start::Other));
        let (shown, ended) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (s, e) = (shown.clone(), ended.clone());
        only.when_shown(Box::new(move || { s.fetch_add(1, SeqCst); }));
        only.when_to_end(Box::new(move || { e.fetch_add(1, SeqCst); }));
        let is = |n: &AtomicU32, want| Stop::new().until(Duration::from_secs(5), || (n.load(SeqCst) == want).then_some(())).is_some();
        assert!(is(&shown, 1));
        assert!(matches!(only_one(&names, true, None), Start::Other));
        assert!(matches!(only_one(&names, false, None), Start::Other));
        assert!(is(&shown, 2) && names.ask_to_end() && is(&ended, 1));
        drop(only);
        // The two who listened let go within a moment, and it can be had again.
        let Start::First(only) = only_one(&names, true, None) else { panic!() };
        wf_base::stop::rest(Duration::from_millis(50));
        assert_eq!((shown.load(SeqCst), ended.load(SeqCst)), (2, 1));
        drop(only);
    }
}
