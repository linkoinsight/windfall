//! Programs that do not answer at once: a cell is being written in, a box is open, a long job runs. We wait for them, can say what for,
//! and are free again within 20 ms when the person says stop.
use crate::com::{Is, No, ready};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HRESULT, Interface};

/// So long a program may say "not now" before the line of the script fails.
const MOST_REFUSED: Duration = Duration::from_secs(15);
/// So long a question may stand open: the person can see it and may be about to answer, or nobody ever will.
const ASKED_SEEN: Duration = Duration::from_secs(30);
const ASKED_UNSEEN: Duration = Duration::from_millis(1500);
pub const STOPPED: &str = "Stopped.";

struct Call { thread: u32, pid: u32, desk: isize, since: Instant, refused: Option<Instant>, given_up: Option<String> }
/// So long one call may take without any question. What the program was doing it goes on with.
const LONGEST: Duration = Duration::from_secs(600);
static CALLS: Mutex<Vec<Call>> = Mutex::new(Vec::new());
fn calls() -> MutexGuard<'static, Vec<Call>> { CALLS.lock().unwrap_or_else(|e| e.into_inner()) }

thread_local! {
    static STOPS: RefCell<Vec<Stop>> = const { RefCell::new(Vec::new()) };
    static WITH: Cell<u32> = const { Cell::new(0) };
    /// A call was broken off, and none was answered since in which nobody was in a hurry: the program is at it still.
    static CUT: Cell<bool> = const { Cell::new(false) };
    static IN_A_HURRY: Cell<bool> = const { Cell::new(false) };
    static ME: (u32, isize) = unsafe { let t = GetCurrentThreadId(); (t, GetThreadDesktop(t).map_or(0, |d| d.0 as isize)) };
}
pub fn stop() -> Option<Stop> { STOPS.with(|s| s.borrow().last().cloned()) }
pub fn is_stopped() -> bool { STOPS.with(|s| s.borrow().iter().any(Stop::is_set)) }
/// Which program the next calls of this thread go to.
pub fn talk_to(pid: u32) { WITH.set(pid); }

pub fn is_busy(code: HRESULT) -> bool { code == RPC_E_CALL_REJECTED || code == RPC_E_SERVERCALL_RETRYLATER || code == RPC_E_SERVERCALL_REJECTED || code.0 as u32 == 0x800A_C472 }

/// One call to another program. When it says that it is busy it has not done anything, and is asked again.
pub fn patient<T>(f: impl FnMut() -> windows::core::Result<T>) -> Is<T> {
    // Without a stop of the caller's it still does not stand before a question for ever.
    let _on = STOPS.with(|s| s.borrow().is_empty()).then(|| Under::new(&Stop::new()));
    asked(f)
}
fn asked<T>(mut f: impl FnMut() -> windows::core::Result<T>) -> Is<T> {
    if is_stopped() { return Err(No::new(E_ABORT, STOPPED)); }
    let (thread, desk) = ME.with(|m| *m);
    calls().push(Call { thread, desk, pid: WITH.get(), since: Instant::now(), refused: None, given_up: None });
    let done = loop {
        // In the middle of something long it answers now and then, so what is asked in a hurry says nothing about what comes next.
        let e = match f() { Ok(v) => { if !IN_A_HURRY.get() { CUT.set(false); } break Ok(v) } Err(e) => e };
        if is_stopped() { CUT.set(true); break Err(No::new(E_ABORT, STOPPED)); }
        if !is_busy(e.code()) || ONCE.get() { break Err(e.into()); }
        let since = { let mut all = calls(); let c = all.iter_mut().rev().find(|c| c.thread == thread); c.map_or_else(Instant::now, |c| *c.refused.get_or_insert_with(Instant::now)) };
        if since.elapsed() > MOST_REFUSED { break Err(No::new(e.code(), question(WITH.get(), desk).map_or_else(|| REFUSES.to_string(), |q| format!("It asks something first: {q}")))); }
        match stop() { Some(s) => { s.rest(Duration::from_millis(12)); } None => wf_base::stop::rest(Duration::from_millis(12)) }
    };
    let call = { let mut all = calls(); all.iter().rposition(|c| c.thread == thread).map(|i| all.remove(i)) };
    match (done, call.and_then(|c| c.given_up)) {
        (Err(e), Some(why)) if e.is(RPC_E_CALL_CANCELED) => Err(No::new(e.code, why)),
        (done, _) => done,
    }
}
pub const REFUSES: &str = "It takes no orders just now: somebody is writing in a cell of it, or has a menu or a box open there. Nothing was done by this line.";

/// While `f` runs, every call to another program on this thread hears this stop and comes back within 20 ms of it, with an error.
pub fn under<T>(stop: &Stop, f: impl FnOnce() -> T) -> T { ready(); let _on = Under::new(stop); f() }

/// Letting go of an object is a call to its program as well, one that hears no stop and cannot fail. Where a call was broken off before, this one gets
/// a moment and is broken off too: the program hears it when it gets there.
pub fn release(f: impl FnOnce()) {
    if !CUT.get() { return f(); }
    let (thread, from, is_over) = (ME.with(|m| m.0), Instant::now(), AtomicBool::new(false));
    let _ = unsafe { CoEnableCallCancellation(None) };
    std::thread::scope(|s| {
        // Windows wakes nobody in less than 15 ms, which is a lot for each of many: it stays awake for this.
        let breaks = || while !is_over.load(Relaxed) { if from.elapsed() > Duration::from_millis(2) { let _ = unsafe { CoCancelCall(thread, 0) }; } std::thread::yield_now(); };
        let _ = std::thread::Builder::new().name("office-release".into()).stack_size(128 << 10).spawn_scoped(s, breaks);
        f();
        is_over.store(true, Relaxed);
    });
    let _ = unsafe { CoDisableCallCancellation(None) };
}

struct Under { live: Arc<Mutex<bool>>, over: Stop }
impl Under {
    fn new(stop: &Stop) -> Under {
        let _ = unsafe { CoEnableCallCancellation(None) };
        STOPS.with(|s| s.borrow_mut().push(stop.clone()));
        let u = Under { live: Arc::new(Mutex::new(true)), over: Stop::new() };
        let (live, over, stop, thread) = (u.live.clone(), u.over.clone(), stop.clone(), ME.with(|m| m.0));
        let _ = std::thread::Builder::new().name("office-watch".into()).stack_size(256 << 10).spawn(move || watch(thread, &live, &stop, &over));
        u
    }
}
impl Drop for Under {
    fn drop(&mut self) {
        STOPS.with(|s| { s.borrow_mut().pop(); });
        *self.live.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.over.set();
        let _ = unsafe { CoDisableCallCancellation(None) };
    }
}

/// Breaks the call that `thread` is in, as long as it is still that work it is in. The other program goes on with what it was doing.
fn free(thread: u32, live: &Mutex<bool>) -> bool { let on = live.lock().unwrap_or_else(|e| e.into_inner()); if *on { let _ = unsafe { CoCancelCall(thread, 0) }; } *on }

fn watch(thread: u32, live: &Mutex<bool>, stop: &Stop, over: &Stop) {
    // Since when a question has stood, and in which call.
    let mut asked: Option<(Instant, Instant)> = None;
    loop {
        match unsafe { WaitForMultipleObjects(&[over.event(), stop.event()], false, 200) } {
            WAIT_TIMEOUT => {}
            WAIT_OBJECT_0 => return,
            _ => { while free(thread, live) { if !over.rest(Duration::from_millis(3)) { return; } } return; }
        }
        let Some((pid, desk, since)) = calls().iter().rev().find(|c| c.thread == thread && c.since.elapsed() > Duration::from_millis(600)).map(|c| (c.pid, c.desk, c.since)) else { asked = None; continue };
        let give_up = |why: String| { if let Some(c) = calls().iter_mut().rev().find(|c| c.thread == thread && c.since == since) { c.given_up = Some(why); } free(thread, live); };
        if since.elapsed() > LONGEST { give_up("It has not answered for ten minutes. It may still be at it: look at it before you ask again.".into()); continue; }
        let Some(q) = question(pid, desk) else { asked = None; continue };
        let from = match asked { Some((from, call)) if call == since => from, _ => Instant::now() };
        asked = Some((from, since));
        if from.elapsed() < if is_seen(desk) { ASKED_SEEN } else { ASKED_UNSEEN } { continue; }
        give_up(format!("It stands still with a question, which is still open: {q}"));
    }
}

/// While a member is called: what the program asks, in its own words, when it stands still with a question, or that it takes no orders just
/// now. From any thread; quick enough to be asked a few times a second.
pub fn asks() -> Option<String> {
    let slow: Vec<(u32, isize, bool, Duration)> = calls().iter().map(|c| (c.pid, c.desk, c.refused.is_some(), c.since.elapsed())).filter(|c| c.3 > Duration::from_millis(120)).collect();
    // A box that is just being drawn has no words yet.
    slow.iter().find_map(|(pid, desk, _, long)| question(*pid, *desk).filter(|q| !q.ends_with(UNREAD) || *long > Duration::from_secs(2))).or_else(|| slow.iter().any(|c| c.2).then(|| REFUSES.to_string()))
}

/// Whether the person has this desktop before them.
pub fn is_seen(desk: isize) -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { GetUserObjectInformationW(HANDLE(desk as _), UOI_IO, Some(&raw mut on as _), size_of::<BOOL>() as u32, None) };
    on.as_bool()
}

extern "system" fn collect(h: HWND, all: LPARAM) -> BOOL { unsafe { (*(all.0 as *mut Vec<HWND>)).push(h); } BOOL(1) }
pub fn windows_of(desk: isize) -> Vec<HWND> { let mut all: Vec<HWND> = Vec::new(); let _ = unsafe { EnumDesktopWindows((desk != 0).then_some(HDESK(desk as _)), Some(collect), LPARAM(&raw mut all as isize)) }; all }
pub fn children_of(h: HWND) -> Vec<HWND> { let mut all: Vec<HWND> = Vec::new(); let _ = unsafe { EnumChildWindows(Some(h), Some(collect), LPARAM(&raw mut all as isize)) }; all }
pub fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)) }; p }
fn class_of(h: HWND) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or_default()) }
fn title_of(h: HWND) -> String { let mut b = [0u16; 400]; let n = unsafe { GetWindowTextW(h, &mut b) }; String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or_default()) }
/// The text a control shows. Asked of its program, and never waited for long.
fn text_in(h: HWND) -> String {
    let (mut b, mut n) = ([0u16; 1000], 0usize);
    if unsafe { SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(b.len()), LPARAM(b.as_mut_ptr() as isize), SMTO_ABORTIFHUNG | SMTO_BLOCK, 60, Some(&mut n)) }.0 == 0 { return String::new(); }
    String::from_utf16_lossy(b.get(..n).unwrap_or_default())
}

const UNREAD: &str = "(its words cannot be read)";
/// A box that has to be answered before the program goes on: seen, usable, and what it belongs to is switched off.
fn question(pid: u32, desk: isize) -> Option<String> {
    if pid == 0 { return None; }
    let h = windows_of(desk).into_iter().find(|&h| unsafe {
        pid_of(h) == pid && IsWindowVisible(h).as_bool() && IsWindowEnabled(h).as_bool() && (class_of(h) == "#32770" || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid() && !IsWindowEnabled(o).as_bool()))
    })?;
    static LAST: Mutex<Option<(isize, Instant, String)>> = Mutex::new(None);
    if let Some((w, at, words)) = &*LAST.lock().unwrap_or_else(|e| e.into_inner()) && *w == h.0 as isize && at.elapsed() < Duration::from_secs(1) { return Some(words.clone()); }
    let (mut said, mut buttons) = (Vec::new(), Vec::new());
    for c in children_of(h) {
        if !unsafe { IsWindowVisible(c) }.as_bool() { continue; }
        let (class, text) = (class_of(c), wf_base::text::one_line(&text_in(c), 300));
        if text.is_empty() { continue; }
        if class.contains("Button") { buttons.push(text.replace('&', "")); } else if class.contains("Static") { said.push(text); }
    }
    if said.is_empty() && buttons.is_empty() { (said, buttons) = drawn(h); }
    let title = wf_base::text::one_line(&title_of(h), 120);
    if said.is_empty() && buttons.is_empty() { return Some(format!("{title} {UNREAD}").trim().to_string()); }
    let words = format!("{title}: \"{}\" {}", said.join(" "), buttons.iter().map(|b| format!("[{b}]")).collect::<Vec<_>>().join(" ")).trim().to_string();
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((h.0 as isize, Instant::now(), words.clone()));
    Some(words)
}

/// The words of a box that draws its own controls, through what it tells screen readers. Asked by a thread that may be left behind, and
/// never by more than one.
fn drawn(h: HWND) -> (Vec<String>, Vec<String>) {
    static AT_IT: AtomicBool = AtomicBool::new(false);
    if AT_IT.swap(true, Relaxed) { return Default::default(); }
    let (tell, told) = std::sync::mpsc::channel();
    let at = h.0 as isize;
    let begun = std::thread::Builder::new().name("office-box".into()).stack_size(256 << 10).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (mut said, mut buttons, mut left) = (Vec::new(), Vec::new(), 200);
        let mut p = std::ptr::null_mut();
        if unsafe { AccessibleObjectFromWindow(HWND(at as _), OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p) }.is_ok() && !p.is_null() { read(&unsafe { IAccessible::from_raw(p) }, 0, &mut left, &mut said, &mut buttons); }
        AT_IT.store(false, Relaxed);
        let _ = tell.send((said, buttons));
        unsafe { CoUninitialize() };
    });
    if begun.is_err() { AT_IT.store(false, Relaxed); }
    told.recv_timeout(Duration::from_millis(700)).unwrap_or_default()
}

fn read(a: &IAccessible, depth: u32, left: &mut i32, said: &mut Vec<String>, buttons: &mut Vec<String>) {
    use windows::Win32::System::Variant::*;
    /// Invisible, or out of what is shown.
    const UNSEEN: u32 = 0x8000 | 0x10000;
    /// False for what is out of sight, or belongs to the window and not to the question: then nothing in it is read either.
    fn note(a: &IAccessible, id: &VARIANT, said: &mut Vec<String>, buttons: &mut Vec<String>) -> bool {
        let number = |r: windows::core::Result<VARIANT>| r.ok().and_then(|r| i32::try_from(&r).ok()).unwrap_or(0) as u32;
        let (role, state) = unsafe { (number(a.get_accRole(id)), number(a.get_accState(id))) };
        if state & UNSEEN != 0 || matches!(role, ROLE_SYSTEM_TITLEBAR | ROLE_SYSTEM_SCROLLBAR | ROLE_SYSTEM_GRIP) { return false; }
        let name = unsafe { a.get_accName(id) }.map(|n| wf_base::text::one_line(&crate::com::text(&n), 300)).unwrap_or_default();
        if name.is_empty() { return true; }
        if role == ROLE_SYSTEM_PUSHBUTTON { buttons.push(name) } else if role == ROLE_SYSTEM_STATICTEXT && !said.contains(&name) { said.push(name) }
        true
    }
    if !note(a, &VARIANT::from(0i32), said, buttons) { return; }
    let mut kids = vec![VARIANT::default(); unsafe { a.accChildCount() }.unwrap_or(0).clamp(0, 60) as usize];
    let mut got = 0;
    if kids.is_empty() || unsafe { AccessibleChildren(a, 0, &mut kids, &mut got) }.is_err() { return; }
    for k in kids.iter().take(got.max(0) as usize) {
        *left -= 1;
        if *left < 0 { return; }
        match IDispatch::try_from(k).ok().and_then(|d| d.cast::<IAccessible>().ok()) {
            Some(child) if depth < 8 => read(&child, depth + 1, left, said, buttons),
            Some(_) => {}
            None => { note(a, k, said, buttons); }
        }
    }
}

thread_local! { static ONCE: Cell<bool> = const { Cell::new(false) }; }
/// For what is only nice to know: a program that is busy is not waited for.
pub fn once<T>(f: impl FnOnce() -> T) -> T { let was = ONCE.replace(true); let r = f(); ONCE.set(was); r }

/// While `f` runs, its calls are broken after so long. A stop that is set already does not keep it from what has to be done at the end.
pub fn within<T>(time: Duration, f: impl FnOnce() -> T) -> T {
    let before = STOPS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let (stop, over, was) = (Stop::new(), Stop::new(), IN_A_HURRY.replace(true));
    let (s, o) = (stop.clone(), over.clone());
    let _ = std::thread::Builder::new().name("office-limit".into()).stack_size(128 << 10).spawn(move || if o.rest(time) { s.set() });
    let r = under(&stop, f);
    over.set();
    IN_A_HURRY.set(was);
    STOPS.with(|s| *s.borrow_mut() = before);
    r
}
