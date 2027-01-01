//! The one thread that draws: what it is told, what the windows hear, and what time it is. When nothing moves it sleeps until somebody says something.
use crate::capsule::Cap;
use crate::guide::{Pointer, Rings, Tip};
use crate::kit::Act;
use crate::look::{Ink, Look};
use crate::menu::{Menu, What};
use crate::stage::Stage;
use crate::tray::Tray;
use crate::win::{self, Ev};
use crate::window::{Page, Window};
use crate::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// SAFETY, where nothing else is said: a window is named by its handle, and a word to one that is gone gives an error; what is made in `live` is used on that thread and closed at its end.

type Tell = Arc<dyn Fn(Did) + Send + Sync>;
pub enum Msg { Looks(Box<Looks>), Show(Box<Face>), Withdraw(String), PutAway, Remind, Again, Behind(String), Write(String, Vec<String>), CloseLine, Rings(Vec<Ring>), Point(i32, i32), Window(Vec<Pane>, String), Row(String, Box<Row>), CloseWindow, Setup(Box<Setup>, /** Only news. */ bool), Tray(String, Vec<TrayItem>), Press(i32, i32, bool), RingPress(usize), End }

/// What other threads have to know at once.
#[derive(Default)]
pub struct Guard { pub asking: Option<Rect>, pub capsule: Option<(isize, Rect)>, pub windows: Vec<isize>, pub rings: Vec<Rect>, is_pressing: bool }
#[derive(Default)]
pub struct Shared { line: Mutex<VecDeque<Msg>>, hwnd: AtomicIsize, level: AtomicU32, has_level: AtomicBool, guard: Mutex<Guard>, is_over: AtomicBool, /** Since when a face waits to be drawn. */ asked: Mutex<Option<Instant>> }
impl Shared {
    pub fn send(&self, m: Msg) {
        if matches!(m, Msg::Show(_)) && let Ok(mut a) = self.asked.lock() { a.get_or_insert_with(Instant::now); }
        if let Ok(mut l) = self.line.lock() {
            // What is heard comes many times a second: only the latest is of any use.
            if let (Msg::Show(f), Some(Msg::Show(last))) = (&m, l.back_mut()) && matches!((&**f, &**last), (Face::Listening { .. }, Face::Listening { .. })) { l.pop_back(); }
            l.push_back(m);
        }
        self.wake();
    }
    fn wake(&self) { let h = self.hwnd.load(Ordering::SeqCst); if h != 0 { let _ = unsafe { PostMessageW(Some(HWND(h as _)), win::WAKE, WPARAM(0), LPARAM(0)) }; } }
    pub fn level(&self, v: f32) { self.level.store(v.to_bits(), Ordering::Relaxed); if !self.has_level.swap(true, Ordering::Relaxed) { self.wake(); } }
    /// There is nothing to draw on, at least not now. What is to be shown is kept for when there is, but nobody waits for the answer to a question that cannot be seen. True when it is over.
    fn meanwhile(&self, tell: &Tell) -> bool {
        let Some(all) = self.line.lock().ok().map(|mut l| { l.drain(..).collect::<Vec<_>>() }) else { return true };
        let is_over = all.iter().any(|m| matches!(m, Msg::End));
        let mut kept = VecDeque::new();
        for m in all { if let Msg::Show(f) = m { if let Face::Question(q) = *f { tell(Did::Unanswered(q.no.id)); } else { kept.push_back(Msg::Show(f)); } } else { kept.push_back(m); } }
        // Of a long time only the latest is of any use.
        while kept.len() > 200 { kept.pop_front(); }
        if !is_over && let Ok(mut l) = self.line.lock() { while let Some(m) = kept.pop_back() { l.push_front(m); } }
        is_over
    }
    fn next(&self) -> Option<Msg> { self.line.lock().ok()?.pop_front() }
    pub fn guard<T>(&self, f: impl FnOnce(&mut Guard) -> T) -> Option<T> { self.guard.lock().ok().map(|mut g| f(&mut g)) }
    pub fn is_ours(&self, h: isize) -> bool { self.guard(|g| g.windows.contains(&h)).unwrap_or(false) }
    pub fn windows(&self) -> Vec<isize> { self.guard(|g| g.windows.clone()).unwrap_or_default() }
    pub fn make_way(&self, r: Rect) -> bool {
        let Some((asking, capsule)) = self.guard(|g| (g.asking, g.capsule)) else { return true };
        if asking.is_some_and(|a| !a.both(&r).is_empty()) { return false; }
        let Some((h, _)) = capsule.filter(|(_, c)| !c.both(&r).is_empty()) else { return true };
        let mut out = 0;
        unsafe { SendMessageTimeoutW(HWND(h as _), win::ASIDE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut out)) };
        out == 1
    }
    pub fn press(&self, x: i32, y: i32, is_down: bool) -> bool {
        // Whoever asks holds up every press of the mouse in the whole computer, so nothing is waited for.
        let Ok(mut g) = self.guard.try_lock() else { return false };
        if is_down && let Some(i) = g.rings.iter().position(|r| x >= r.x - 24 && y >= r.y - 24 && x < r.right() + 24 && y < r.bottom() + 24) { self.send(Msg::RingPress(i)); }
        let ours = if is_down { g.asking.is_some_and(|a| a.has(x, y)) } else { g.is_pressing };
        g.is_pressing = ours && is_down;
        drop(g);
        if ours { self.send(Msg::Press(x, y, is_down)); }
        ours
    }
    pub fn end(&self) {
        self.send(Msg::End);
        // Told from the thread that draws, there is nobody to wait for.
        if unsafe { GetWindowThreadProcessId(HWND(self.hwnd.load(Ordering::SeqCst) as _), None) == GetCurrentThreadId() } { return; }
        for _ in 0..50 { if self.is_over.load(Ordering::SeqCst) || self.hwnd.load(Ordering::SeqCst) == 0 { return; } std::thread::sleep(Duration::from_millis(10)); }
    }
}

/// What every part of it needs.
pub struct Env { pub stage: Stage, pub look: Look, pub looks: Looks, pub shared: Arc<Shared>, pub main: HWND, tell: Tell, start: Instant, ui: Option<UISettings> }
impl Env {
    pub fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    pub fn tell(&self, d: Did) { (self.tell)(d) }
    /// Glass only where Windows has it and a graphics card draws it: by the processor it is black, and slow.
    pub fn has_glass(&self) -> bool { self.look.has_glass && !self.look.is_contrast && !self.looks.is_solid && !self.stage.g.is_soft }
    pub fn failed(&self, what: &str, e: &windows::core::Error) { wf_base::log::note("ui", format!("{what} could not be drawn: {:08X}", e.code().0)); self.stage.is_lost.set(true); }
    fn read_look(&mut self) -> bool {
        let mut l = Look::read(self.ui.as_ref());
        l.is_rtl = is_rtl(&self.looks.language);
        self.stage.moves.set(l.moves);
        *self.stage.g.place.borrow_mut() = windows::core::HSTRING::from(if self.looks.language.is_empty() { "en-US" } else { &self.looks.language });
        self.stage.g.forget();
        if l == self.look { return false; }
        self.look = l;
        true
    }
}
fn is_rtl(language: &str) -> bool {
    use windows::Win32::Globalization::*;
    // SAFETY: with LOCALE_RETURN_NUMBER Windows writes one number of 4 bytes, and wants that told as two letters of 2.
    let mut v = 0u32;
    !language.is_empty() && unsafe { GetLocaleInfoEx(&windows::core::HSTRING::from(language), LOCALE_IREADINGLAYOUT | LOCALE_RETURN_NUMBER, Some(std::slice::from_raw_parts_mut(&mut v as *mut u32 as *mut u16, 2))) } > 0 && v == 1
}

/// How quick it has been, told in the log when it is over.
#[derive(Default)]
struct Tempo { faces: u32, sum: f32, slowest: f32, pictures: u32, slowest_picture: f32 }
impl Tempo {
    fn face(&mut self, ms: f32) { self.faces += 1; self.sum += ms; self.slowest = self.slowest.max(ms); }
    fn picture(&mut self, ms: f32) { self.pictures += 1; self.slowest_picture = self.slowest_picture.max(ms); }
}

struct App { tempo: Tempo, env: Env, cap: Cap, window: Option<Window>, tray: Tray, items: Vec<TrayItem>, menu: Option<Menu>, rings: Rings, /** Round what a question is about. */ about: Rings, tip: Tip, pointer: Pointer, pressed: f64, period: Duration, is_ending: bool, /** Windows drives while a window is being pulled at. */ in_loop: bool, _events: Vec<Box<dyn std::any::Any>> }
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }
/// Takes care of all that has been heard, unless that is being done already: then whoever does it comes to this too.
pub fn pump() { with(|a| a.drain()); }
pub fn letters(e: Ev) -> Option<isize> { with(|a| a.letters(&e)).flatten() }

pub fn start(looks: Looks, tell: Box<dyn Fn(Did) + Send + Sync>) -> Arc<Shared> {
    let shared = Arc::new(Shared::default());
    try_it(looks, tell.into(), shared.clone(), 0);
    shared
}
/// Right after signing in, Windows may have nothing to draw on yet: then it is tried again, each time on a new thread, since what the last one began cannot be begun twice on one.
fn try_it(looks: Looks, tell: Tell, s: Arc<Shared>, tries: u32) {
    let made = std::thread::Builder::new().name("ui".into()).spawn(move || {
        for _ in 0..if tries == 0 { 0 } else { 10u32 << tries.min(5) } { if s.meanwhile(&tell) { s.is_over.store(true, Ordering::SeqCst); return; } std::thread::sleep(Duration::from_millis(100)); }
        let r = live(looks.clone(), tell.clone(), s.clone());
        s.hwnd.store(0, Ordering::SeqCst);
        match r {
            Ok(()) => s.is_over.store(true, Ordering::SeqCst),
            Err(e) => { if tries == 0 { wf_base::log::note("ui", format!("nothing can be shown yet: {:08X} {}", e.code().0, e.message())); } try_it(looks, tell, s, tries + 1); }
        }
    });
    if made.is_err() { wf_base::log::note("ui", "no thread to draw on"); }
}

fn live(looks: Looks, tell: Tell, shared: Arc<Shared>) -> windows::core::Result<()> {
    let _took = wf_base::log::took("ui", "being ready to show");
    unsafe { let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); RoInitialize(RO_INIT_SINGLETHREADED)?; }
    // Without this Windows' own glass can go black when the last of its threads leaves.
    let _mta = unsafe { CoIncrementMTAUsage() };
    let _queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })? };
    win::register();
    let main = win::make("Windfall", WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP, Rect::default(), None)?;
    let stage = Stage::new()?;
    let ui = UISettings::new().ok();
    let mut env = Env { stage, look: Look::plain(true), looks, shared: shared.clone(), main, tell, start: Instant::now(), ui };
    env.read_look();
    let cap = Cap::new(&env)?;
    let mut events: Vec<Box<dyn std::any::Any>> = Vec::new();
    if let Some(u) = &env.ui {
        let at = main.0 as isize;
        let told = move || { let _ = unsafe { PostMessageW(Some(HWND(at as _)), WM_SETTINGCHANGE, WPARAM(0), LPARAM(0)) }; Ok(()) };
        if let Ok(t) = u.TextScaleFactorChanged(&TypedEventHandler::new(move |_, _| told())) { events.push(Box::new(t)); }
        if let Ok(t) = u.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| told())) { events.push(Box::new(t)); }
        if let Ok(t) = u.ColorValuesChanged(&TypedEventHandler::new(move |_, _| told())) { events.push(Box::new(t)); }
    }
    MAIN.set(main.0 as isize);
    let hook = unsafe { windows::Win32::UI::Accessibility::SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
    let _ = unsafe { windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(main, windows::Win32::System::RemoteDesktop::NOTIFY_FOR_THIS_SESSION) };
    let app = App { tempo: Tempo::default(), env, cap, window: None, tray: Tray::new(main), items: Vec::new(), menu: None, rings: Rings::new(Ink::Leaf), about: Rings::new(Ink::Care), tip: Tip::default(), pointer: Pointer::default(), pressed: 0.0, period: period(), is_ending: false, in_loop: false, _events: events };
    app.list();
    // Whoever is asked for already is shown first.
    let is_asked = shared.line.lock().is_ok_and(|l| !l.is_empty());
    if !is_asked { app.cap.warm(&app.env); }
    APP.with(|a| *a.borrow_mut() = Some(app));
    shared.hwnd.store(main.0 as isize, Ordering::SeqCst);
    drop(_took);
    let clock = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.or_else(|_| unsafe { CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0) })?;
    loop {
        let mut m = MSG::default();
        // However much comes in, a letter that was written is seen before the next lot is heard.
        let began = Instant::now();
        while began.elapsed().as_millis() < 10 && unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() { unsafe { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }
        pump();
        let Some(next) = with(|a| if a.is_ending { None } else { Some(a.turn()) }).flatten() else { break };
        // While something moves there is a picture for each of the screen's; else it sleeps for as long as nothing is due.
        if let Some(t) = next { let due = -((t.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64); let _ = unsafe { SetWaitableTimer(clock, &due, 0, None, None, false) }; }
        unsafe { MsgWaitForMultipleObjectsEx(Some(&[clock][..next.is_some() as usize]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
    shared.hwnd.store(0, Ordering::SeqCst);
    let app = APP.with(|a| a.borrow_mut().take());
    if let Some(mut a) = app { a.end(); }
    unsafe { let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(hook); let _ = CloseHandle(clock); }
    win::end(main);
    Ok(())
}
thread_local! { static MAIN: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }; }
extern "system" fn front(_: windows::Win32::UI::Accessibility::HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) { win::put(HWND(MAIN.get() as _), win::FRONT, 0, 0); pump(); }

/// `open`: whether the window that is there is the page for installing. News of it that were on their way when the person closed it do not open it again.
fn is_wanted(is_news: bool, open: Option<bool>) -> bool { !is_news || open == Some(true) }

/// The time between two pictures of this screen.
fn period() -> Duration {
    use windows::Win32::Graphics::Dwm::*;
    let mut i = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let mut f = 0i64;
    let ok = unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut i).is_ok() && windows::Win32::System::Performance::QueryPerformanceFrequency(&mut f).is_ok() };
    let s = if ok && f > 0 { i.qpcRefreshPeriod as f64 / f as f64 } else { 0.0 };
    Duration::from_secs_f64(if s > 0.0 { s.clamp(0.004, 0.0167) } else { 0.0167 })
}

impl App {
    fn list(&self) {
        let mut all: Vec<isize> = vec![self.env.main.0 as isize];
        all.extend(self.cap.windows().iter().map(|h| h.0 as isize));
        all.extend(self.window.iter().flat_map(|w| w.windows()));
        all.extend(self.menu.iter().map(|m| m.host.hwnd.0 as isize));
        all.extend(self.rings.windows().chain(self.about.windows()).chain(self.tip.window()).chain(self.pointer.window()));
        self.env.shared.guard(|g| if g.windows != all { g.windows = all });
    }
    fn drain(&mut self) {
        for _ in 0..10_000 {
            if let Some(m) = self.env.shared.next() { self.told(m); } else if let Some(e) = win::next() { self.heard(e); } else { break; }
        }
        if self.env.shared.has_level.swap(false, Ordering::Relaxed) { self.cap.level(&self.env, f32::from_bits(self.env.shared.level.load(Ordering::Relaxed))); }
        // Inside of Windows' own loop nobody else asks what time it is.
        if self.in_loop { self.turn(); }
    }
    fn told(&mut self, m: Msg) {
        let env = &mut self.env;
        match m {
            Msg::Looks(l) => { env.looks = *l; env.read_look(); self.dress(false); }
            Msg::Show(f) => self.cap.show(env, *f),
            Msg::Withdraw(id) => { self.cap.cover.withdraw(&id, env.now()); self.cap.is_new = true; }
            Msg::PutAway => { self.cap.cover.close_answer(); self.cap.cover.close_line(); self.cap.is_new = true; }
            Msg::Remind => self.cap.remind(env),
            Msg::Again => { self.cap.cover.again(env.now()); self.cap.is_new = true; }
            Msg::Behind(w) => self.cap.behind(w),
            Msg::Write(h, e) => self.cap.write(env, h, e),
            Msg::CloseLine => self.cap.close_line(env),
            Msg::Press(x, y, down) => self.cap.pressed(env, x, y, down),
            Msg::Rings(r) => { self.rings.set(env, r, Ink::Leaf); let at = self.rings.places(); env.shared.guard(|g| g.rings = at); }
            Msg::RingPress(i) => env.tell(Did::RingDone(i)),
            Msg::Point(x, y) => self.pointer.go(env, x, y),
            Msg::Tray(tip, items) => { self.menu_shut(); if items.is_empty() { self.tray.hide(); } else { self.tray.show(&self.env, &tip); } self.items = items; }
            Msg::Window(panes, open) => {
                if self.window.as_ref().is_some_and(|w| w.is_setup()) { self.window_gone(); }
                match self.open(Page::Panes) { Ok(w) => w.panes(panes, &open), Err(e) => return self.env.failed("the window", &e) }
                self.window_front();
            }
            Msg::Setup(s, is_news) => {
                if !is_wanted(is_news, self.window.as_ref().map(Window::is_setup)) { return; }
                if self.window.as_ref().is_some_and(|w| !w.is_setup()) { self.window_gone(); }
                let is_new = self.window.is_none();
                match self.open(Page::Setup(s.clone())) { Ok(w) => w.setup(*s), Err(e) => return self.env.failed("the installer", &e) }
                // How far it has come is told many times: only the first brings it to the front.
                if is_new { self.window_front(); }
            }
            Msg::Row(pane, r) => if let Some(w) = &mut self.window { w.row(&pane, *r); },
            Msg::CloseWindow => self.window_gone(),
            Msg::End => self.is_ending = true,
        }
    }
    fn open(&mut self, p: Page) -> windows::core::Result<&mut Window> { if self.window.is_none() { self.window = Some(Window::new(&self.env, p)?); } self.window.as_mut().ok_or_else(|| E_FAIL.into()) }
    fn window_front(&mut self) { self.list(); if let Some(w) = &mut self.window { w.show(&self.env); } }
    fn window_gone(&mut self) { if let Some(mut w) = self.window.take() { w.end(); } }
    fn menu_shut(&mut self) { if let Some(m) = self.menu.take() { m.host.end(); } }
    fn menu_did(&mut self, a: Option<Act>) { match a { Some(Act::Fold(i)) => if let Some(m) = &mut self.menu { m.fold(i); }, Some(Act::Tell(d)) => { self.menu_shut(); self.env.tell(d); } _ => {} } }
    fn tray_heard(&mut self, e: &Ev) {
        const PRESSED: u32 = 0x400;
        const BY_KEY: u32 = 0x401;
        let now = self.env.now();
        match (e.lp & 0xFFFF) as u32 {
            // Windows tells of Enter twice.
            PRESSED | BY_KEY => if now - self.pressed > 0.25 { self.pressed = now; self.env.tell(Did::TrayPressed); },
            WM_CONTEXTMENU => {
                self.menu_shut();
                let (x, y) = ((e.wp & 0xFFFF) as i16 as i32, (e.wp >> 16 & 0xFFFF) as i16 as i32);
                let near = self.tray.at().unwrap_or(Rect::new(x, y, 1, 1));
                let Some(s) = win::screen(unsafe { windows::Win32::Graphics::Gdi::MonitorFromPoint(POINT { x: near.x, y: near.y }, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST) }) else { return };
                match Menu::open(&self.env, What::Tray(self.items.clone()), near, s.work, s.scale) { Ok(m) => self.menu = Some(m), Err(e) => self.env.failed("the menu", &e) }
            }
            _ => {}
        }
    }
    fn heard(&mut self, e: Ev) {
        if matches!(e.msg, WM_ENTERSIZEMOVE | WM_ENTERMENULOOP | WM_EXITSIZEMOVE | WM_EXITMENULOOP) { self.in_loop = matches!(e.msg, WM_ENTERSIZEMOVE | WM_ENTERMENULOOP); return; }
        let env = &mut self.env;
        if e.hwnd == self.cap.touch.0 as isize { return self.cap.hear(env, &e); }
        if let Some(w) = &mut self.window && w.windows().contains(&e.hwnd) { w.hear(env, &e); if w.is_over { self.window_gone(); self.env.tell(Did::WindowClosed); } return; }
        if let Some(m) = &mut self.menu && m.host.hwnd.0 as isize == e.hwnd {
            if e.msg == WM_ACTIVATE && e.wp & 0xFFFF == 0 { return self.menu_shut(); }
            let a = if e.msg == win::PRESSED { m.host.board.spot(e.wp as u64).map(|s| s.act.clone()) } else { m.hear(&e) };
            return self.menu_did(a);
        }
        if e.hwnd != env.main.0 as isize { return; }
        if win::is_taskbar_made(e.msg) { return self.tray.renew(env, true); }
        match e.msg {
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => if env.read_look() { self.dress(false); },
            WM_DISPLAYCHANGE => { self.period = period(); self.cap.is_new = true; self.again(); }
            // The computer woke, or somebody came back to it.
            WM_POWERBROADCAST if e.wp as u32 == PBT_APMRESUMEAUTOMATIC => self.again(),
            WM_WTSSESSION_CHANGE if e.wp as u32 == WTS_SESSION_UNLOCK || e.wp as u32 == WTS_CONSOLE_CONNECT || e.wp as u32 == WTS_REMOTE_CONNECT => self.again(),
            win::FRONT => self.cap.is_new = true,
            win::TRAY => self.tray_heard(&e),
            _ => {}
        }
    }
    fn letters(&mut self, e: &Ev) -> Option<isize> {
        if e.hwnd == self.cap.touch.0 as isize { return self.cap.letters(&self.env, e); }
        if let Some(w) = &mut self.window && w.host.hwnd.0 as isize == e.hwnd { return w.letters(&self.env, e); }
        if let Some(m) = &mut self.menu && m.host.hwnd.0 as isize == e.hwnd {
            if e.msg == WM_KEYDOWN { let shift = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0; match m.key(windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(e.wp as u16), shift, self.env.look.is_rtl) { Some(None) => self.menu_shut(), Some(a) => self.menu_did(a), None => {} } return Some(0); }
            if e.msg == WM_CHAR { if let Some(c) = char::from_u32(e.wp as u32) && !c.is_control() && c != ' ' { m.letter(c); } return Some(0); }
        }
        None
    }
    fn again(&mut self) { let now = self.env.now(); self.cap.remake = vec![now + 0.3, now + 2.0]; }
    fn dress(&mut self, anew: bool) {
        let env = &self.env;
        let _ = self.cap.dress(env, anew);
        self.cap.is_new = true;
        if let Some(w) = &mut self.window { w.dress(env); }
        self.rings.again(env);
        self.about.again(env);
        self.pointer.forget();
        self.tip = Tip::default();
        self.tray.renew(env, false);
        self.menu_shut();
    }
    fn turn(&mut self) -> Option<Duration> {
        if self.env.stage.is_lost.get() {
            // Tried once more at the next turn if there is no card to draw with yet.
            if let Err(e) = self.env.stage.mend() { wf_base::log::note("ui", format!("no way to draw: {:08X}", e.code().0)); return Some(Duration::from_millis(500)); }
            self.dress(true);
        }
        let env = &self.env;
        let began = Instant::now();
        let mut next = self.cap.turn(env);
        if let Some(t) = env.shared.asked.lock().ok().and_then(|mut a| a.take()) { self.tempo.face(t.elapsed().as_secs_f32() * 1000.0); }
        let mut soon = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        if let Some(w) = &mut self.window {
            if w.turn(env) { soon(Duration::ZERO); } else if let Some(t) = w.host.board.next_text() { soon(t.saturating_duration_since(Instant::now()).max(Duration::from_millis(5))); }
        }
        if self.menu.as_mut().is_some_and(|m| m.turn(env)) { soon(Duration::ZERO); }
        let about = self.cap.cover.question().and_then(|a| a.q.at.map(|at| (Ring { at, ..Default::default() }, a.q.is_serious)));
        self.about.set(env, about.iter().map(|a| a.0.clone()).collect(), if about.is_some_and(|a| a.1) { Ink::Grave } else { Ink::Care });
        let tip = self.window.as_ref().and_then(|w| w.tip()).or_else(|| self.cap.tip());
        for t in [self.tip.turn(env, tip), self.pointer.turn(env)].into_iter().flatten() { soon(Duration::from_secs_f64(t.clamp(0.001, 60.0))); }
        // It was signed in before the taskbar was there.
        if self.tray.is_missing() { if env.now() - self.pressed > 2.0 { self.pressed = env.now(); self.tray.renew(env, false); } soon(Duration::from_secs(2)); }
        self.list();
        if next == Some(Duration::ZERO) { self.tempo.picture(began.elapsed().as_secs_f32() * 1000.0); next = Some(self.period); }
        if self.env.stage.is_lost.get() { return Some(Duration::from_millis(500)); }
        next
    }
    fn end(&mut self) {
        let t = &self.tempo;
        if t.faces > 0 { wf_base::log::note("ui", format!("{} faces, drawn after {:.1} ms, the slowest after {:.1}; {} pictures of what moved, the slowest took {:.1}", t.faces, t.sum / t.faces as f32, t.slowest, t.pictures, t.slowest_picture)); }
        self.menu_shut(); self.window_gone(); self.tray.hide(); self.cap.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nobody_waits_for_a_question_that_cannot_be_shown() {
        let (s, told) = (Shared::default(), Arc::new(Mutex::new(Vec::new())));
        let to = told.clone();
        let tell: Tell = Arc::new(move |d| to.lock().unwrap().push(d));
        s.send(Msg::Tray("Windfall".into(), vec![]));
        s.send(Msg::Show(Box::new(Face::Question(Question { no: Button { id: "no-7".into(), ..Default::default() }, ..Default::default() }))));
        for i in 0..300 { s.send(Msg::Point(i, i)); }
        assert!(!s.meanwhile(&tell));
        assert_eq!(*told.lock().unwrap(), [Did::Unanswered("no-7".into())]);
        assert_eq!(s.line.lock().unwrap().len(), 200);
        assert!(matches!(s.line.lock().unwrap().back(), Some(Msg::Point(299, _))));
        s.send(Msg::End);
        assert!(s.meanwhile(&tell));
    }
    #[test]
    fn news_do_not_open_a_page_that_was_closed() {
        assert!(is_wanted(false, None) && is_wanted(false, Some(false)) && is_wanted(true, Some(true)));
        assert!(!is_wanted(true, None) && !is_wanted(true, Some(false)));
    }
    #[test]
    fn a_press_is_ours_only_where_something_is_asked_and_so_is_letting_go() {
        let s = Shared::default();
        assert!(!s.press(10, 10, true) && !s.press(10, 10, false));
        s.guard(|g| g.asking = Some(Rect::new(0, 0, 100, 50)));
        assert!(s.press(10, 10, true));
        // The question is answered by the press: letting go is still ours, wherever that is.
        s.guard(|g| g.asking = None);
        assert!(s.press(300, 300, false));
        assert!(!s.press(300, 300, false));
        assert!(s.make_way(Rect::new(10, 10, 5, 5)));
        s.guard(|g| g.asking = Some(Rect::new(0, 0, 100, 50)));
        assert!(!s.make_way(Rect::new(90, 40, 50, 50)) && s.make_way(Rect::new(100, 50, 50, 50)));
    }
}
