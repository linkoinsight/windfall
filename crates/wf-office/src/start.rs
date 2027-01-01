//! Finding the program that runs, starting one, and seeing to it that one of our own never outlives its use.
use crate::busy::{self, patient};
use crate::com::{Handed, No, Reach, ready};
use crate::keep::Left;
use crate::thing::{Origin, Thing, class_of, is_gone};
use crate::types::{Kind, Lib, Ty};
use crate::{Any, switch};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use wf_base::stop::Stop;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::ObjectFromLresult;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, IUnknown, Interface, PWSTR, w};

/// Who keeps a program alive for the things that came out of it.
pub enum Holder {
    /// One of our own: told to quit when the last thing of it is let go of, and ended when it does not.
    Own(Option<Ours>),
    /// A part that lives in our process, on a thread of its own that may be left behind when it hangs.
    Host(u32),
}
/// The program, its process, and the job that ends it.
type Ours = (IDispatch, Handle, Handle);
impl Drop for Holder {
    fn drop(&mut self) {
        match self {
            Holder::Host(thread) => { let _ = unsafe { PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0)) }; }
            Holder::Own(all) => if let Some((app, process, job)) = all.take() {
                                let handed = app.cast::<IUnknown>().ok().and_then(|u| Handed::new(&u));
                let _ = std::thread::Builder::new().name("office-quit".into()).spawn(move || {
                    let (process, job) = (process, job);
                    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                    busy::within(Duration::from_secs(5), || { if let Some(Ok(d)) = handed.map(Handed::take::<IDispatch>) { quit(&Thing::new(d, &Origin::default())); } });
                    unsafe { WaitForSingleObject(process.0, 4000) };
                    // Closing the job ends whatever is still there.
                    drop(job);
                });
            }
        }
    }
}
pub struct Handle(pub HANDLE);
unsafe impl Send for Handle {}
impl Drop for Handle { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }

/// Without a question and without saving anything.
fn quit(app: &Thing) {
    silent(app);
    let how = app.kind().and_then(|k| k.member("Quit").cloned()).and_then(|m| m.params.iter().find(|p| p.name.to_lowercase().contains("save")).map(|p| (p.name.clone(), p.ty.clone())));
    let named = match how {
        // "Do not save", by the names the library has for it.
        Some((name, Ty::Enum(lib, e))) => Lib::get(lib).choice(&e).and_then(|e| e.values.iter().find(|v| { let w = crate::types::words_in(&v.0); w.contains(&"not".into()) || w.contains(&"none".into()) || w.contains(&"no".into()) }).map(|v| v.1)).map(|v| (name, Any::Num(v))),
        Some((name, _)) => Some((name, Any::Bool(false))),
        None => None,
    };
    let _ = app.call("Quit", vec![], named.into_iter().collect());
}
fn silent(app: &Thing) { alerts(app, false); }
/// Boxes or none: true or false where that is asked for, else the choice whose name ends with All or None.
fn alerts(app: &Thing, is_on: bool) {
    let Some(m) = app.kind().and_then(|k| k.member("DisplayAlerts").cloned()) else { return };
    let to = match &m.gives { Some(Ty::Enum(lib, e)) => Lib::get(*lib).choice(e).and_then(|e| e.values.iter().find(|v| v.0.ends_with(if is_on { "All" } else { "None" })).map(|v| Any::Num(v.1))), _ => Some(Any::Bool(is_on)) };
    if let Some(to) = to { let _ = app.set("DisplayAlerts", to); }
}

pub fn in_registry(path: &str) -> Option<String> {
    let (mut b, mut n) = ([0u16; 600], 1200u32);
    unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(path), None, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok().then(|| wf_base::text::from_wide(&b))
}

/// "Excel.Application", "excel" or a number in braces, and the name it goes by.
pub fn class(program: &str) -> Result<(GUID, String), String> {
    let p = program.trim();
    for name in [p.to_string(), format!("{p}.Application")] {
        if name.contains(['\\', '\0', ' ']) && !name.starts_with('{') { break; }
        if let Ok(c) = unsafe { if name.starts_with('{') { CLSIDFromString(&HSTRING::from(&name)) } else { CLSIDFromProgID(&HSTRING::from(&name)) } } { return Ok((c, name)); }
    }
    let all = programs();
    let low = p.trim_end_matches(".Application").to_lowercase();
    let mut near: Vec<&String> = all.iter().filter(|n| { let n = n.to_lowercase(); let n = n.trim_end_matches(".application"); wf_base::text::distance(n, &low) <= 2 || low.len() > 2 && n.contains(&low) }).collect();
    if near.is_empty() { near = all.iter().collect(); }
    Err(format!("No program here goes by the name {p}. Those that can be told directly: {}", if near.is_empty() { "none that calls itself so".to_string() } else { near.iter().take(20).map(|s| s.as_str()).collect::<Vec<_>>().join(", ") }))
}
/// Every program on this computer that says of itself that it can be told what to do.
fn programs() -> Vec<String> {
    let mut all = Vec::new();
    for i in 0.. {
        let (mut b, mut n) = ([0u16; 260], 260u32);
        if unsafe { RegEnumKeyExW(HKEY_CLASSES_ROOT, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() { break; }
        let name = String::from_utf16_lossy(b.get(..n as usize).unwrap_or_default());
        if name.ends_with(".Application") { all.push(name); }
    }
    all
}

/// The process behind a thing. COM writes it into the mark it gives an object on its way out, and the thread that serves it, but there is only
/// room for the lower half of both numbers: on a computer that has been on for some days that would be another process, or none.
pub(crate) fn pid_of<T: Interface>(d: &T) -> u32 {
    let read = || -> windows::core::Result<(u16, u16)> { unsafe {
        let s = StructuredStorage::CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let raw = d.as_raw();
        let u = IUnknown::from_raw_borrowed(&raw).ok_or_else(|| windows::core::Error::from(E_POINTER))?;
        Marshal::CoMarshalInterface(&s, &T::IID, u, MSHCTX_LOCAL.0 as u32, None, MSHLFLAGS_NORMAL.0 as u32)?;
        let mut b = [0u8; 64];
        let mut n = 0;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        s.Read(b.as_mut_ptr() as _, b.len() as u32, Some(&mut n)).ok()?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let _ = Marshal::CoReleaseMarshalData(&s);
        // "MEOW", of the plain kind, and then the number of the object: its second part is the process, its third the thread.
        Ok(if b[..4] == *b"MEOW" && b[4] == 1 { (u16::from_le_bytes([b[52], b[53]]), u16::from_le_bytes([b[54], b[55]])) } else { (0, 0) })
    } };
    read().map_or(0, |(p, t)| whole_pid(p, t))
}
/// The process whose number ends so and that has a thread whose number ends so. 0 when that cannot be told: better none than another's.
fn whole_pid(process: u16, thread: u16) -> u32 {
    if process == 0 { return 0; }
    let ends = |with: u16| (0..256u32).map(move |k| k << 16 | with as u32);
    // 0 is a program that is served by any of its threads.
    let mut serving = ends(thread).filter(|_| !matches!(thread, 0 | 0xFFFF)).filter_map(|t| unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, t) }.ok().map(Handle)).map(|t| unsafe { GetProcessIdOfThread(t.0) });
    // This is no number of a process, but says that it was too large.
    if process == 0xFFFF { let mut large = serving.filter(|p| *p > 0xFFFF); return match (large.next(), large.next()) { (Some(one), None) => one, _ => 0 }; }
    if let Some(p) = serving.find(|p| *p as u16 == process) { return p; }
    // One that has ended may still have its number. One that we may not look at is there.
    let lives = |p: u32| unsafe { match OpenProcess(PROCESS_SYNCHRONIZE, false, p) { Ok(h) => WaitForSingleObject(Handle(h).0, 0) == WAIT_TIMEOUT, Err(e) => e.code() == E_ACCESSDENIED } };
    let mut all = ends(process).filter(|p| lives(*p));
    match (all.next(), all.next()) { (Some(one), None) => one, _ => 0 }
}

/// How far a program has come that is being started.
type Started = Result<(Handed, u32), No>;

/// Starts it on a thread of its own, so that a stop is heard while it takes its seconds. `local` is a program, else a part that is loaded into this process. `since`: see
/// [`is_from_after`].
fn start(c: GUID, local: bool, since: f64) -> Result<(IDispatch, Option<u32>), No> {
    let (tell, told) = std::sync::mpsc::channel::<Started>();
    let (done, left, taken) = (Stop::new(), Arc::new(AtomicBool::new(false)), Stop::new());
    let (d, l, t) = (done.clone(), left.clone(), taken.clone());
    let desk = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.map_or(0, |d| d.0 as isize);
    std::thread::Builder::new().name("office-start".into()).spawn(move || unsafe {
        let _ = SetThreadDesktop(HDESK(desk as _));
        let _ = CoInitializeEx(None, if local { COINIT_MULTITHREADED } else { COINIT_APARTMENTTHREADED });
        let made = CoCreateInstance::<_, IUnknown>(&c, None, if local { CLSCTX_LOCAL_SERVER } else { CLSCTX_INPROC_SERVER });
        let sent = match &made { Ok(u) => Handed::new(u).map(|h| (h, GetCurrentThreadId())).ok_or_else(|| No::new(E_FAIL, "it cannot be handed over")), Err(e) => Err(e.clone().into()) };
        if l.load(Ordering::SeqCst) { drop(sent); if local && let Some(d) = made.ok().and_then(|u| u.cast::<IDispatch>().ok()).filter(|d| is_from_after(pid_of(d), since)) { busy::within(Duration::from_secs(5), || quit(&Thing::new(d, &Origin::default()))); } return; }
        let good = sent.is_ok();
        let _ = tell.send(sent);
        d.set();
        if local || !good { t.rest(Duration::from_secs(20)); } else {
            // A part that lives here has to be served by the thread it was made on, and already while it is handed over.
            let (from, mut m, mut on) = (std::time::Instant::now(), MSG::default(), true);
            while on && !t.is_set() && from.elapsed() < Duration::from_secs(20) {
                MsgWaitForMultipleObjects(Some(&[t.event()]), false, 1000, QS_ALLINPUT);
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { on = false; } let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            }
            if on && t.is_set() && !l.load(Ordering::SeqCst) { while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }
        }
        drop(made);
        CoUninitialize();
    }).map_err(|_| No::new(E_FAIL, "no thread to start it on"))?;
    let stop = busy::stop().unwrap_or_default();
    let r = unsafe { WaitForMultipleObjects(&[stop.event(), done.event()], false, 90_000) };
    if r != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) { left.store(true, Ordering::SeqCst); taken.set(); return Err(if r == WAIT_OBJECT_0 { No::new(E_ABORT, busy::STOPPED) } else { No::new(E_FAIL, "it did not start within 90 seconds") }); }
    let r = told.try_recv().unwrap_or_else(|_| Err(No::new(E_FAIL, "it did not start")));
    let r = r.and_then(|(h, thread)| Ok((h.take::<IDispatch>()?, (!local).then_some(thread))));
    if r.is_err() { left.store(true, Ordering::SeqCst); }
    taken.set();
    r
}

/// A new one, wherever it lives, and whether its process is ours. One that serves everybody from one process gives us the person's own, which they may have opened a second
/// ago: how young it is does not tell, only that it was not there before we asked.
fn fresh(c: GUID, name: &str) -> Result<(IDispatch, Origin, bool), String> {
    // Windows may count the time of a process in steps of 16 ms.
    let since = wf_base::time::now() - 16.0;
    let why = |e: No| if e.is(E_ABORT) && e.words == busy::STOPPED { e.words } else { format!("{name} did not start: {}", e.words) };
    let key = format!("CLSID\\{{{c:?}}}");
    let here = in_registry(&format!("{key}\\InprocServer32")).is_some() && in_registry(&format!("{key}\\LocalServer32")).is_none();
    let (d, host) = match start(c, !here, since) { Err(e) if !here && e.is(REGDB_E_CLASSNOTREG) => start(c, false, since), r => r }.map_err(why)?;
    let from = match host { Some(thread) => Origin { holder: Some(Rc::new(Holder::Host(thread))), ..Default::default() }, None => Origin { pid: pid_of(&d), ..Default::default() } };
    let is_ours = is_from_after(from.pid, since);
    Ok((d, from, is_ours))
}

/// Programs that were started by [`open`] on this thread and not yet given over to the person, each with the way to it for a thread that is to end it.
type Begun = Vec<(GUID, Thing, Option<Reach>)>;
thread_local! { static BEGUN: RefCell<Begun> = const { RefCell::new(Vec::new()) }; }

pub fn open(program: &str) -> Result<(Thing, bool), String> {
    let (c, name) = class_of(program)?;
    if let Some(t) = BEGUN.with(|b| b.borrow().iter().find(|b| b.0 == c).map(|b| b.1.clone())) {
        if t.value().is_ok() || t.get("Name").is_ok() { return Ok((t, false)); }
        if busy::is_stopped() { return Err(busy::STOPPED.into()); }
        BEGUN.with(|b| b.borrow_mut().retain(|b| b.0 != c));
    }
    if let Some(t) = running(&c) { return Ok((t, false)); }
    if busy::is_stopped() { return Err(busy::STOPPED.into()); }
    let mut one = fresh(c, &name);
    if !going().is_empty() && one.as_ref().map_or(true, |o| is_going(o.1.pid)) {
        // One that is a single program for everybody is still on its way out: a new one comes when it is gone.
        one = Err(format!("{name} did not start: the one before it is still on its way out. It can be tried again in a while."));
        let (stop, from) = (busy::stop().unwrap_or_default(), std::time::Instant::now());
        while !going().is_empty() && from.elapsed() < Duration::from_secs(15) { if !stop.rest(Duration::from_millis(50)) { return Err(busy::STOPPED.into()); } }
        if going().is_empty() { one = fresh(c, &name); }
    }
    let (d, from, is_ours) = one?;
    let hosted = from.holder.is_some();
    let t = Thing::new(d, &from);
    if !hosted {
        if !is_ours { return Ok((t, false)); }
        let _ = t.set("AutomationSecurity", Any::Num(3.0));
        BEGUN.with(|b| b.borrow_mut().push((c, t.clone(), Reach::to(&t))));
    }
    Ok((t, true))
}

/// The one that is running where the person is. One that nobody can see belongs to some other program.
fn running(c: &GUID) -> Option<Thing> {
    // What kind it is is the same every time.
    static KINDS: Mutex<Vec<(GUID, Arc<Kind>)>> = Mutex::new(Vec::new());
    let kinds = || KINDS.lock().unwrap_or_else(|e| e.into_inner());
    busy::talk_to(0);
    let d = patient(|| unsafe { let mut u = None; GetActiveObject(c, None, &mut u)?; u.ok_or_else(|| windows::core::Error::from(E_FAIL))?.cast::<IDispatch>() }).ok()?;
    let known = kinds().iter().find(|k| k.0 == *c).map(|k| k.1.clone());
    let new = known.is_none();
    let t = Thing::new(d.clone(), &Origin { pid: pid_of(&d), kind: known, ..Default::default() });
    if new && let Some(k) = t.kind() { kinds().push((*c, k)); }
    if !is_going(t.pid()) && !matches!(t.get("Visible"), Ok(Any::Bool(false) | Any::Num(0.0))) { return Some(t); }
    let file = file_of(t.pid())?;
    let desk = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.map_or(0, |d| d.0 as isize);
    let mut seen = vec![t.pid(), 0];
    for h in busy::windows_of(desk) {
        let p = busy::pid_of(h);
        if !unsafe { IsWindowVisible(h) }.as_bool() || seen.contains(&p) || file_of(p).as_ref() != Some(&file) { continue; }
        if let Some(t) = of_window(h.0 as isize) { return Some(t); }
        seen.push(p);
    }
    None
}

fn process(pid: u32, what: PROCESS_ACCESS_RIGHTS) -> Option<Handle> { if pid == 0 { None } else { unsafe { OpenProcess(what, false, pid) }.ok().map(Handle) } }
fn file_of(pid: u32) -> Option<String> {
    let h = process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let (mut b, mut n) = ([0u16; 1000], 1000u32);
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.ok()?;
    Some(String::from_utf16_lossy(b.get(..n as usize)?).to_lowercase())
}
/// Started at this moment or later. Not when that cannot be told.
fn is_from_after(pid: u32, since: f64) -> bool {
    let Some(h) = process(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return false };
    let (mut from, mut a, mut b, mut c) = Default::default();
    if unsafe { GetProcessTimes(h.0, &mut from, &mut a, &mut b, &mut c) }.is_err() { return false; }
    ((from.dwHighDateTime as u64) << 32 | from.dwLowDateTime as u64) as f64 / 10_000.0 - 11_644_473_600_000.0 >= since
}
/// It shows a window on this desktop.
fn is_shown_on(desk: isize, pid: u32) -> bool { busy::windows_of(desk).into_iter().any(|h| busy::pid_of(h) == pid && unsafe { IsWindowVisible(h) }.as_bool()) }
/// The person has it before them, also when we are on a desktop of our own.
pub(crate) fn is_before_them(pid: u32) -> bool {
    let Ok(d) = (unsafe { OpenDesktopW(w!("Default"), DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS.0 | DESKTOP_ENUMERATE.0) }) else { return false };
    let is = is_shown_on(d.0 as isize, pid);
    let _ = unsafe { CloseDesktop(d) };
    is
}

pub fn own(program: &str) -> Result<Thing, String> {
    let (c, name) = class_of(program)?;
    let (d, mut from, is_ours) = fresh(c, &name)?;
    if from.holder.is_some() { return Ok(Thing::new(d, &from)); }
    let theirs = || format!("{name} is one single program for everybody, and it is open already: there is none of our own beside it.");
    if from.pid == 0 { return Err(format!("{name} started, but which process it is cannot be told, so it could not be ended for certain. It was let go of.")); }
    if !is_ours { return Err(theirs()); }
    let process = process(from.pid, PROCESS_SYNCHRONIZE | PROCESS_SET_QUOTA | PROCESS_TERMINATE).ok_or_else(theirs)?;
    // It goes when we go, whatever way that is.
    let job = unsafe {
        let j = Handle(CreateJobObjectW(None, None).map_err(|e| e.message())?);
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        let _ = SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &raw const l as _, size_of_val(&l) as u32);
        let _ = AssignProcessToJobObject(j.0, process.0);
        j
    };
    from.holder = Some(Rc::new(Holder::Own(Some((d.clone(), process, job)))));
    let t = Thing::new(d, &from);
    silent(&t);
    let _ = t.set("AutomationSecurity", Any::Num(3.0));
    Ok(t)
}

/// Those that a request has begun and that are not the person's yet.
pub(crate) fn begun() -> Vec<Thing> { BEGUN.with(|b| b.borrow().iter().map(|b| b.1.clone()).collect()) }
pub(crate) fn is_begun(t: &Thing) -> bool { t.pid() != 0 && BEGUN.with(|b| b.borrow().iter().any(|b| b.1.pid() == t.pid())) }
/// A window of Windows' own that shows a folder is told to quit like a program. There is nothing in it that could be lost.
pub(crate) fn is_folder(t: &Thing) -> bool { let shell = busy::pid_of(unsafe { GetShellWindow() }); shell != 0 && (t.pid() == shell || t.pid() == 0 && t.raw().is_some_and(|d| pid_of(d) == shell)) }
#[cfg(test)]
pub(crate) fn begin(t: Thing) { let way = Reach::to(&t); BEGUN.with(|b| b.borrow_mut().push((GUID::zeroed(), t, way))); }

/// Programs of ours that were told to go, by their processes. It takes them a moment, and as long as a name of a script holds on to one it does not go at all: nobody is
/// to work in it any more.
static GOING: Mutex<Vec<u32>> = Mutex::new(Vec::new());
fn going() -> MutexGuard<'static, Vec<u32>> { GOING.lock().unwrap_or_else(|e| e.into_inner()) }
pub(crate) fn is_going(pid: u32) -> bool { pid != 0 && going().contains(&pid) }

/// What is to become of one that we have begun.
enum Way { /** It is the person's, or not there any more. */ Stays, Goes, /** It is at something still, or does not answer. */ Later }
/// So long one that is at something, or does not answer, is asked again. Then it is left alone: what it does nobody knows.
pub(crate) const AT_MOST: Duration = Duration::from_secs(600);

/// A request is over, and `left` is what it has done: what it began and nobody has seen goes, and its files are free at once. Where something in it would be missed it
/// is shown instead, and is the person's from then on, like one that the script has shown.
pub fn let_go(left: &Left) {
    let all = BEGUN.take();
    // One that was stopped in the middle of something may be at it for a long time still: that is waited for elsewhere.
    let most = Duration::from_millis(if left.is_late { 300 } else { 2000 });
    if !all.is_empty() { busy::within(most, || for (_, t, reach) in all { let way = look(&t, left); if !matches!(way, Way::Stays) { end(&t, reach, Some(left.clone()), &way); } }); }
}
/// Nobody begins anything here any more: what is left goes, where nobody would ever see it, and those that are on their way out are waited for, as long as the app waits
/// for us. So is what is still to be put back in theirs. One that the person has come to have before them is theirs, whoever started it.
pub fn end_all() {
    for (_, t, reach) in BEGUN.take() { if !is_before_them(t.pid()) { end(&t, reach, None, &Way::Goes); } }
    let from = std::time::Instant::now();
    while (!going().is_empty() || switch::is_owing()) && from.elapsed() < Duration::from_secs(6) { std::thread::sleep(Duration::from_millis(20)); }
}

/// Closes what nobody would miss, and says what is to become of the program.
fn look(t: &Thing, left: &Left) -> Way {
    match t.ask_for("Visible") {
        Ok(Any::Bool(false) | Any::Num(0.0)) => {}
        Err(e) if !is_gone(e.code) && !e.is(DISP_E_UNKNOWNNAME) => return Way::Later,
        // Word that was started from outside asks nobody anything, also when nobody has told it so. Before the person it does.
        Ok(_) => { alerts(t, true); return Way::Stays; }
        Err(_) => return Way::Stays,
    }
    // One that could not be had may hold what would be missed: it is looked at again.
    let docs = match crate::keep::listed(t) { Ok((d, is_all)) if is_all || d.is_empty() => d, _ => return Way::Later };
    if left.is_at_it(t, &docs) { return Way::Later; }
    let (missed, done): (Vec<&Thing>, Vec<&Thing>) = docs.iter().partition(|d| left.would_be_missed(d));
    if busy::is_stopped() { return Way::Later; }
    for d in done {
        // Without a question: where there is no word for that, it is told that it is saved.
        let asks = d.kind().and_then(|k| k.member("Close").map(|m| !m.params.is_empty())).unwrap_or(true);
        if !asks { let _ = d.set("Saved", Any::Bool(true)); }
        let _ = d.call("Close", if asks { vec![Any::Bool(false)] } else { vec![] }, vec![]);
    }
    if missed.is_empty() { return if busy::is_stopped() { Way::Later } else { Way::Goes }; }
    let _ = t.set("Visible", Any::Bool(true));
    for d in missed {
        // One can have been made without a window, or with one that is not shown.
        let Ok(Any::Thing(all)) = d.ask_for("Windows") else { continue };
        match all.ask_for("Count") { Ok(Any::Num(0.0)) => { let _ = d.call("NewWindow", vec![], vec![]); } _ => if let Ok(Any::Thing(w)) = all.call("Item", vec![Any::Num(1.0)], vec![]) && w.has("Visible") { let _ = w.set("Visible", Any::Bool(true)); } }
    }
    alerts(t, true);
    if matches!(t.ask_for("Visible"), Ok(Any::Bool(false) | Any::Num(0.0)) | Err(_)) { Way::Later } else { Way::Stays }
}

/// Told to go on a thread of its own, so that the next request does not wait for it, and ended when it does not. With `left` the person may come to see it until then, and
/// it is looked at once more; without it nobody ever will. `way` is what it came to when it was looked at here.
fn end(t: &Thing, reach: Option<Reach>, left: Option<Left>, way: &Way) {
    const LEFT_ALONE: &str = "a program that was begun for a request does not answer, and is left alone";
    let pid = t.pid();
    // What it is told is done when it gets to it, also when nobody waits for that any more: one that has not said what is in it is not told to go.
    let (Some(process), Some(reach)) = (process(pid, PROCESS_SYNCHRONIZE | PROCESS_TERMINATE), reach) else { return if let Way::Goes = way { quit(t) } else { wf_base::log::note("office", LEFT_ALONE) } };
    let desk = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.map_or(0, |d| d.0 as isize);
    going().push(pid);
    let begun = std::thread::Builder::new().name("office-quit".into()).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let long = |s: u64| Duration::from_secs(if left.is_some() { s } else { 2 });
        let (process, from) = (process, std::time::Instant::now());
        // Without its number: from everybody else no call goes there any more.
        let way = left.as_ref().map_or(Way::Goes, |left| loop {
            let way = busy::within(Duration::from_secs(5), || match reach.take() { Ok(app) => look(&app, left), Err(e) if is_gone(e.code) => Way::Stays, Err(_) => Way::Later });
            if !matches!(way, Way::Later) || from.elapsed() > AT_MOST { break way; }
            if unsafe { WaitForSingleObject(process.0, 500) } != WAIT_TIMEOUT { break Way::Stays; }
        });
        if matches!(way, Way::Later) { wf_base::log::note("office", LEFT_ALONE); }
        if matches!(way, Way::Goes) {
            busy::within(long(5), || if let Ok(app) = reach.take() { quit(&app); });
            // It may wait for the last who holds on to it.
            drop(reach);
            // A name of a script does, or it has hung. Should the person have opened something in it meanwhile, it is theirs.
            let is_seen = || left.is_some() && is_shown_on(desk, pid) || is_before_them(pid);
            if unsafe { WaitForSingleObject(process.0, long(4).as_millis() as u32) } == WAIT_TIMEOUT && !is_seen() { let _ = unsafe { TerminateProcess(process.0, 0) }; unsafe { WaitForSingleObject(process.0, 2000) }; }
        }
        going().retain(|p| *p != pid);
    });
    if begun.is_err() { going().retain(|p| *p != pid); }
}

/// So many of a window's parts are asked, the largest first: what a document is shown in is large.
const MOST_ASKED: usize = 48;
pub fn of_window(window: isize) -> Option<Thing> { of(window, true) }
/// The same for a window that is not shown: a program that some other one, or we, have started without showing it.
pub fn of_unseen(window: isize) -> Option<Thing> { of(window, false) }
/// A program without a window that answers (a hidden PowerPoint, or nothing is open in it), by what it has put on Windows' list of what can be told
/// things: itself and its documents.
pub fn listed(pid: u32) -> Option<Thing> {
    ready();
    let list = unsafe { GetRunningObjectTable(0) }.ok()?;
    let all = unsafe { list.EnumRunning() }.ok()?;
    busy::within(Duration::from_secs(2), || loop {
        let (mut one, mut n) = ([None], 0);
        if busy::is_stopped() || unsafe { all.Next(&mut one, Some(&mut n)) }.is_err() || n == 0 { return None; }
        let Some(u) = one[0].take().and_then(|m| unsafe { list.GetObject(&m) }.ok()) else { continue };
        // Whose it is stands on the mark it has: no other program is asked anything.
        if pid_of(&u) != pid { continue; }
        busy::talk_to(pid);
        let Ok(d) = patient(|| u.cast::<IDispatch>()) else { continue };
        // A document, or the program itself: PowerPoint's own object knows no "Application".
        let t = Thing::new(d, &Origin { pid, ..Default::default() });
        if t.has("Quit") { return Some(t); }
        if let Ok(Any::Thing(app)) = t.get("Application") { return Some(app); }
    })
}
fn of(window: isize, is_seen: bool) -> Option<Thing> {
    ready();
    let top = HWND(window as _);
    let pid = busy::pid_of(top);
    if pid == 0 || unsafe { IsHungAppWindow(top) }.as_bool() { return None; }
    let mut all: Vec<(i64, HWND)> = busy::children_of(top).into_iter().chain([top]).filter(|h| !is_seen || unsafe { IsWindowVisible(*h) }.as_bool()).map(|h| { let mut r = RECT::default(); let _ = unsafe { GetWindowRect(h, &mut r) }; ((r.right - r.left) as i64 * (r.bottom - r.top) as i64, h) }).collect();
    // Of two that are as large, the inner one: it comes later in the list.
    all.reverse();
    all.sort_by_key(|a| -a.0);
    let from = std::time::Instant::now();
    for (_, h) in all.into_iter().take(MOST_ASKED) {
        if busy::is_stopped() || from.elapsed() > Duration::from_millis(400) { return None; }
        let mut answer = 0usize;
        // 15 ms at a time would lose slow ones; a stop is heard after this one at the latest.
        let ok = unsafe { SendMessageTimeoutW(h, WM_GETOBJECT, WPARAM(0), LPARAM(OBJID_NATIVEOM.0 as isize), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut answer)) };
        if ok.0 == 0 || answer == 0 { continue; }
        let mut p = std::ptr::null_mut();
        if unsafe { ObjectFromLresult(LRESULT(answer as isize), &IDispatch::IID, WPARAM(0), &mut p) }.is_err() || p.is_null() { continue; }
        let t = Thing::new(unsafe { IDispatch::from_raw(p) }, &Origin { pid, ..Default::default() });
        if let Ok(Any::Thing(app)) = t.get("Application") { return Some(app); }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What is at something, or does not answer, is not told to go yet.
    #[test]
    fn who_is_at_something_is_waited_for() {
        let app = crate::pretend::App::excel();
        app.visible.set(false);
        let d = app.open("Budget", "1");
        let now = || busy::within(Duration::from_millis(300), || look(&app.thing(), &Left::default()));
        app.prints.set(1);
        assert!(matches!(now(), Way::Later) && d.is_open.get());
        app.prints.set(0);
        app.busy.set(100_000);
        assert!(matches!(now(), Way::Later) && d.is_open.get());
        app.busy.set(0);
        assert!(matches!(now(), Way::Goes) && !d.is_open.get());
        app.goes();
        assert!(matches!(now(), Way::Stays));
    }
    /// One that was there before we asked is not ours, however young it is.
    #[test]
    fn who_was_there_before_is_not_ours() {
        let me = unsafe { GetCurrentProcessId() };
        assert!(is_from_after(me, wf_base::time::now() - 90_000_000.0) && !is_from_after(me, wf_base::time::now()) && !is_from_after(0, 0.0));
    }
    /// What stands before the person is theirs, also for somebody who works on a desktop of their own.
    #[test]
    fn who_is_before_them() {
        let shell = busy::pid_of(unsafe { GetShellWindow() });
        assert!(!is_before_them(0) && (shell == 0 || is_before_them(shell)));
    }
    /// The numbers of processes go far above what COM has room for.
    #[test]
    fn whole_numbers_of_processes() {
        let (p, t) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
        for _ in 0..3 { let at = std::time::Instant::now(); let r = whole_pid(p as u16, t as u16); eprintln!("{r} of {} in {:?}", p as u16, at.elapsed()); assert_eq!(r, p); }
        let at = std::time::Instant::now();
        let r = whole_pid(p as u16, 0);
        eprintln!("{r} without its thread in {:?}", at.elapsed());
        assert!(r == p || r == 0);
        assert_eq!(whole_pid(0, 7), 0);
    }
}
