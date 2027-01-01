//! The person's own keyboard and mouse: the keys to speak and to write, Esc twice, coming back, and that they always win.
//!
//! The hooks are in the app, on a thread that does nothing else. A worker that acts says so in a small piece of shared memory and lends the
//! app the event of its stop, so that the hook itself sets it: no thread of ours has to wake up in between. While nothing is done with the
//! person's mouse no hook sits on it, since every movement of theirs would have to go through us.
use crate::keys::{self, Key, Mods};
use crate::{Hand, Shortcuts};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_base::{log, stop::Stop, text::wide};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::FILTERKEYS;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// Stands in everything we send, so that the hooks know it from what the person does, and from what other programs send for them
/// (remote control, the keyboard on the screen), which counts as theirs.
pub const MARK: usize = 0x5746_4E44;
/// Nobody has touched anything for so long: they are away, and their next touch is told as [`Hand::Back`].
const AWAY: u64 = 5 * 60_000;
/// Windows takes a hook away without a word when it once answered too late. So it is put back now and then, which also puts it first in the row.
const AFRESH: u64 = 60_000;
/// Held so long, modifiers alone are the key to speak and not the beginning of another shortcut.
const ALONE: u64 = 150;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }
fn now() -> u64 { unsafe { GetTickCount64() } }

// ---- what the app and its workers share

#[repr(C)]
struct Slate {
    /// The process with the hooks, and the one that acts now (0: nobody).
    app: AtomicU32, who: AtomicU32,
    /// Counts up with each acting; what the hooks are ready for; which one the person ended.
    turn: AtomicU32, ready: AtomicU32, took: AtomicU32,
    /// The event of the stop, as a handle in the process that acts.
    stop: AtomicU64,
    /// When the person last touched something while the hooks were there, and when we last sent something (GetTickCount64).
    touched: AtomicU64, ours: AtomicU64,
    /// The keys and mouse buttons we hold down now, one bit for each virtual key: let go of by the app when a worker dies with them.
    held: [AtomicU32; 8],
}
struct Handle(HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle { fn drop(&mut self) { if !self.0.is_invalid() { let _ = unsafe { CloseHandle(self.0) }; } } }

struct Common { map: MEMORY_MAPPED_VIEW_ADDRESS, begin: Handle, ready: Handle, _file: Handle, /** When Windows gave us no shared memory. */ own: Box<Slate> }
unsafe impl Send for Common {}
unsafe impl Sync for Common {}
impl Drop for Common { fn drop(&mut self) { if !self.map.Value.is_null() { let _ = unsafe { UnmapViewOfFile(self.map) }; } } }
impl Common {
    fn open(name: &str) -> Common {
        let named = |what: &str| wide(&format!("Local\\wf-guard-{name}{what}"));
        let event = |what: &str| { let n = named(what); Handle(unsafe { CreateEventW(None, false, false, PCWSTR(n.as_ptr())) }.unwrap_or_default()) };
        let (n, size) = (named(""), size_of::<Slate>());
        let file = Handle(unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size as u32, PCWSTR(n.as_ptr())) }.unwrap_or_default());
        let map = if file.0.is_invalid() { MEMORY_MAPPED_VIEW_ADDRESS::default() } else { unsafe { MapViewOfFile(file.0, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size) } };
        // SAFETY: atomics of zero are a slate that is wiped clean.
        Common { map, begin: event("-begin"), ready: event("-ready"), _file: file, own: Box::new(unsafe { std::mem::zeroed() }) }
    }
    fn slate(&self) -> &Slate {
        // SAFETY: the memory is as large as a Slate, begins at a page, is zero when new, lives as long as self, and is only touched through atomics.
        if self.map.Value.is_null() { &self.own } else { unsafe { &*self.map.Value.cast::<Slate>() } }
    }
    fn hold(&self, vk: u16, down: bool) {
        let Some(word) = self.slate().held.get(vk as usize / 32) else { return };
        let bit = 1u32 << (vk % 32);
        if down { word.fetch_or(bit, SeqCst); } else { word.fetch_and(!bit, SeqCst); }
    }
    fn held(&self) -> Vec<u16> { (0..256u16).filter(|k| self.slate().held[*k as usize / 32].load(SeqCst) >> (k % 32) & 1 == 1).collect() }
    fn let_go(&self) {
        let up: Vec<INPUT> = self.held().into_iter().map(crate::input::up_of).collect();
        if !up.is_empty() { unsafe { SendInput(&up, size_of::<INPUT>() as i32) }; }
        for w in &self.slate().held { w.store(0, SeqCst); }
    }
}

// ---- what is made of what they do

/// What a shortcut of the person's is made of. Without a key it is modifiers alone; `side` is one certain modifier, "right ctrl".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Combo { mods: Mods, key: Option<u16>, side: Option<u16> }
impl Combo {
    fn of(text: &str, layout: HKL) -> Option<Combo> {
        let plain: String = text.to_lowercase().chars().filter(|c| !matches!(c, ' ' | '-' | '_')).collect();
        let side = match plain.as_str() { "rightctrl" | "rctrl" | "rightcontrol" => Some(VK_RCONTROL), "rightalt" | "ralt" | "altgr" => Some(VK_RMENU), "rightshift" | "rshift" => Some(VK_RSHIFT), "rightwin" | "rwin" | "rightwindows" => Some(VK_RWIN), "leftctrl" | "lctrl" => Some(VK_LCONTROL), "leftalt" | "lalt" => Some(VK_LMENU), _ => None };
        if let Some(s) = side { return Some(Combo { mods: Mods(0), key: None, side: Some(s.0) }); }
        let all = keys::parse(text).ok()?;
        let [c] = all[..] else { return None };
        let (mods, key) = match c.key { Some(Key::Sign(_)) => keys::resolve(&c, layout).ok()?, Some(Key::Vk(v)) => (c.mods, Some((v, false))), Some(Key::PadEnter) => (c.mods, Some((VK_RETURN.0, false))), None => (c.mods, None) };
        // A letter alone would take that letter from the person in everything they write.
        let is_free = matches!(key, Some((0x70..=0x87 | 0x13 | 0x91 | 0x14 | 0x2C | 0x2D | 0x5D | 0xA6..=0xB7, _)));
        if key.is_some() && !is_free && !(mods.has(Mods::CTRL) || mods.has(Mods::ALT) || mods.has(Mods::WIN) || mods.has(Mods::ALTGR)) { return None; }
        // One modifier of either side is pressed all day long.
        if key.is_none() && mods.keys().len() < 2 { return None; }
        Some(Combo { mods, key: key.map(|k| k.0), side: None })
    }
    fn uses(&self, vk: u16) -> bool { self.side == Some(vk) || self.mods.has(Mods::of(vk)) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Say { Tell(Hand), Took, /** A key nobody uses, so that Alt or the Windows key let go alone opens no menu. */ Mask }

struct Speaking { combo: Combo, last: u64, /** Another key went down after it: then it does not repeat any more, though it is held. */ other: bool }

/// Knows nothing of Windows, so that it can be tested without a keyboard. `is_down` asks how a key is now: what was let go of on Windows'
/// own screens (Win+L) never came to us.
#[derive(Default)]
struct Mind {
    speak: Option<Combo>, write: Option<Combo>, esc_ms: u64, px: i32,
    /// When each key last said that it is down; 0 when it is up.
    down: Vec<u64>, kept: Vec<u16>, altgr: bool,
    esc: Option<u64>, speaking: Option<Speaking>, waiting: Option<u64>,
    pub acting: bool, /** Where the pointer was put last, by them or by us; how far they have gone since they began. */ at: Option<(i32, i32)>, gone: (i32, i32), moved: u64, pub away: bool,
    pub out: Vec<Say>,
}
impl Mind {
    fn set(&mut self, s: &Shortcuts, layout: HKL) {
        (self.speak, self.write) = (Combo::of(&s.speak, layout), Combo::of(&s.write, layout));
        if self.speak == self.write { self.write = None; }
        self.esc_ms = if s.esc_twice_ms == 0 { 900 } else { s.esc_twice_ms.clamp(300, 2000) as u64 };
        self.px = if s.moved_px == 0 { 16 } else { s.moved_px.clamp(4, 200) };
        self.down.resize(256, 0);
    }
    fn mods(&self, vk: u16, up: bool, is_down: &dyn Fn(u16) -> bool) -> Mods {
        let mut m = Mods(0);
        for k in [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] { if if k.0 == vk { !up } else { is_down(k.0) } { m = m.and(Mods::of(k.0)); } }
        if self.altgr { Mods(m.0 & !(Mods::CTRL.0 | Mods::ALT.0) | Mods::ALTGR.0) } else { m }
    }
    fn touched(&mut self) { if std::mem::take(&mut self.away) { self.out.push(Say::Tell(Hand::Back)); } }
    fn took(&mut self) { if std::mem::take(&mut self.acting) { self.out.push(Say::Took); } }
    fn begin(&mut self, c: Combo, now: u64) { self.speaking = Some(Speaking { combo: c, last: now, other: false }); self.waiting = None; self.out.push(Say::Tell(Hand::SpeakDown)); if c.mods.has(Mods::ALT) || c.mods.has(Mods::WIN) { self.out.push(Say::Mask); } }
    fn end(&mut self) { if self.speaking.take().is_some() { self.out.push(Say::Tell(Hand::SpeakUp)); } }

    /// True when nobody else is to hear of the key.
    fn key(&mut self, vk: u16, scan: u32, up: bool, now: u64, is_down: &dyn Fn(u16) -> bool) -> bool {
        // Keys that are no keys: other programs send them to keep a menu from opening, as we do.
        if matches!(vk, 0 | 0xE8 | 0xFF) || vk > 255 { return false; }
        self.touched();
        // AltGr presses a left Ctrl of its own first, with this mark in its scan code.
        if vk == VK_LCONTROL.0 && scan & 0x200 != 0 { self.altgr = !up; return false; }
        if vk == VK_RMENU.0 && up { self.altgr = false; }
        let Some(last) = self.down.get_mut(vk as usize) else { return false };
        let before = std::mem::replace(last, if up { 0 } else { now });
        let is_mod = Mods::of(vk).0 != 0;
        if up {
            let ours = self.kept.iter().position(|k| *k == vk).map(|i| self.kept.swap_remove(i)).is_some();
            let held = self.mods(vk, true, is_down);
            if self.speaking.as_ref().is_some_and(|s| s.combo.key == Some(vk) || s.combo.side == Some(vk) || is_mod && s.combo.mods.0 & !held.0 != 0) { self.end(); }
            if is_mod { self.waiting = None; }
            return ours;
        }
        // It repeats after a second at the most. After a longer silence it was let go of where we could not see it.
        let is_fresh = before == 0 || now.saturating_sub(before) > 1100;
        if let Some(s) = &mut self.speaking {
            if s.combo.key == Some(vk) { s.last = now; return true; }
            if s.combo.key.is_none() && !s.combo.uses(vk) { self.end(); } else if !is_mod { s.other = true; }
        }
        if !is_fresh && self.kept.contains(&vk) { return true; }
        if vk == VK_ESCAPE.0 {
            if is_fresh {
                let twice = self.esc.is_some_and(|e| now.saturating_sub(e) <= self.esc_ms);
                self.esc = if twice { None } else { Some(now) };
                self.took();
                self.out.push(Say::Tell(if twice { Hand::Stop } else { Hand::Esc }));
            }
            // While they speak Esc means us, and closes nothing in the program in front.
            if self.speaking.is_some() { self.kept.push(vk); return true; }
            return false;
        }
        if !is_mod { self.esc = None; }
        let held = self.mods(vk, false, is_down);
        if is_fresh && !is_mod && self.speaking.is_none() {
            for (c, is_speak) in [(self.speak, true), (self.write, false)] {
                let Some(c) = c.filter(|c| c.key == Some(vk) && c.mods == held) else { continue };
                self.kept.push(vk);
                if is_speak { self.begin(c, now); } else { self.out.push(Say::Tell(Hand::Write)); if held.has(Mods::ALT) || held.has(Mods::WIN) { self.out.push(Say::Mask); } }
                return true;
            }
        }
        // Modifiers alone: only when nothing else follows at once.
        let is_alone = !(0..256u16).any(|k| Mods::of(k).0 == 0 && self.down.get(k as usize).is_some_and(|t| *t != 0 && now.saturating_sub(*t) < 1100));
        self.waiting = match self.speak { Some(c) if is_mod && is_alone && c.key.is_none() && if let Some(s) = c.side { s == vk } else { c.mods == held } => self.waiting.or(Some(now)), _ => None };
        // The modifiers of their shortcuts are perhaps the beginning of one. Whoever writes waits while they are held (Guard::modifiers_held).
        if !(is_mod && [self.speak, self.write].iter().flatten().any(|c| c.uses(vk))) { self.took(); }
        false
    }
    fn moved(&mut self, x: i32, y: i32, now: u64) {
        self.touched();
        if !self.acting { return; }
        // How far their hand has gone by itself: we may be moving the pointer the whole time ourselves, and then where it stands says nothing.
        // A table that shakes is no hand: many small movements with rests between them never add up.
        let (x0, y0) = self.at.replace((x, y)).unwrap_or((x, y));
        let (dx, dy) = if now.saturating_sub(self.moved) < 500 { self.gone } else { (0, 0) };
        self.gone = (dx + x - x0, dy + y - y0);
        self.moved = now;
        if self.gone.0.abs().max(self.gone.1.abs()) >= self.px { self.took(); }
    }
    fn pressed(&mut self) { self.touched(); self.took(); }
    /// Looks after what no event tells: keys let go of unseen, and modifiers held alone long enough. True while it wants to be asked again.
    fn tick(&mut self, now: u64, repeats: bool, is_down: &dyn Fn(u16) -> bool) -> bool {
        if let Some(c) = self.speak && self.waiting.is_some_and(|w| now.saturating_sub(w) >= ALONE) && self.speaking.is_none() { self.begin(c, now); }
        if let Some(s) = &self.speaking {
            let c = s.combo;
            let gone = c.side.is_some_and(|k| !is_down(k)) || c.mods.0 & !self.mods(0, false, is_down).0 != 0 || c.key.is_some() && repeats && !s.other && now.saturating_sub(s.last) > 2500;
            if gone { self.end(); }
        }
        self.speaking.is_some() || self.waiting.is_some()
    }
}

// ---- the thread with the hooks

enum Act { /** The event of a worker's stop. */ Lent(Handle), Own(Stop) }
enum Order { Keys(Shortcuts), Act(u32, Act), Rest, Away, Afresh }

struct Hooked { mind: Mind, common: Arc<Common>, tell: Sender<Say>, act: Option<(u32, Act)>, keyboard: Option<HHOOK>, mouse: Option<HHOOK>, timer: usize }
thread_local! { static HOOKED: RefCell<Option<Hooked>> = const { RefCell::new(None) }; }

impl Hooked {
    /// What the mind has made of it goes out. The stop is set here and not on another thread: that is what makes it quick.
    fn said(&mut self) {
        for s in std::mem::take(&mut self.mind.out) {
            if s == Say::Took && let Some((turn, act)) = &self.act {
                self.common.slate().took.store(*turn, SeqCst);
                match act { Act::Lent(h) => { let _ = unsafe { SetEvent(h.0) }; } Act::Own(s) => s.set() }
            }
            let _ = self.tell.send(s);
        }
        let wants = self.mind.speaking.is_some() || self.mind.waiting.is_some();
        if wants && self.timer == 0 { self.timer = unsafe { SetTimer(None, 0, 50, None) }; } else if !wants && self.timer != 0 { let _ = unsafe { KillTimer(None, self.timer) }; self.timer = 0; }
    }
    fn watch_mouse(&mut self, on: bool) {
        if on == self.mouse.is_some() { return; }
        if on { self.mouse = hook(WH_MOUSE_LL, mouse_proc); } else if let Some(h) = self.mouse.take() { let _ = unsafe { UnhookWindowsHookEx(h) }; }
    }
    fn afresh(&mut self) {
        let new = hook(WH_KEYBOARD_LL, key_proc);
        if let Some(old) = std::mem::replace(&mut self.keyboard, new) && unsafe { UnhookWindowsHookEx(old) }.is_err() { log::note("guard", "Windows had taken the keyboard hook away; it is back"); }
    }
    fn order(&mut self, o: Order) {
        match o {
            Order::Keys(s) => self.mind.set(&s, unsafe { GetKeyboardLayout(0) }),
            Order::Act(turn, act) => {
                self.watch_mouse(true);
                let mut p = POINT::default();
                (self.mind.at, self.mind.gone, self.mind.moved) = (unsafe { GetCursorPos(&mut p) }.is_ok().then_some((p.x, p.y)), (0, 0), now());
                self.mind.acting = true;
                self.act = Some((turn, act));
                self.common.slate().ready.store(turn, SeqCst);
                let _ = unsafe { SetEvent(self.common.ready.0) };
            }
            Order::Rest => { self.mind.acting = false; self.act = None; if !self.mind.away { self.watch_mouse(false); } }
            Order::Away => { self.mind.away = true; self.watch_mouse(true); }
            Order::Afresh => self.afresh(),
        }
    }
}
fn hook(kind: WINDOWS_HOOK_ID, f: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT) -> Option<HHOOK> {
    let here = unsafe { GetModuleHandleW(None) }.ok().map(HINSTANCE::from);
    unsafe { SetWindowsHookExW(kind, Some(f), here, 0) }.inspect_err(|e| log::note("guard", format!("no hook: {e}"))).ok()
}
fn is_down(vk: u16) -> bool { (unsafe { GetAsyncKeyState(vk as i32) }) < 0 }

unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows gives a KBDLLHOOKSTRUCT with this kind of hook, for the length of the call.
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != MARK {
            let keep = HOOKED.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.as_mut().map(|h| {
                let t = now();
                h.common.slate().touched.store(t, SeqCst);
                let was_away = h.mind.away;
                let keep = h.mind.key(k.vkCode as u16, k.scanCode, k.flags.contains(LLKHF_UP), t, &is_down);
                if was_away && !h.mind.acting { h.watch_mouse(false); }
                if !h.mind.out.is_empty() || h.timer != 0 || h.mind.waiting.is_some() { h.said(); }
                keep
            }))).unwrap_or(false);
            if keep { return LRESULT(1); }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}
unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: as above, a MSLLHOOKSTRUCT.
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        HOOKED.with(|h| if let Ok(mut h) = h.try_borrow_mut() && let Some(h) = h.as_mut() {
            let (t, is_move) = (now(), w.0 as u32 == WM_MOUSEMOVE);
                        if m.dwExtraInfo == MARK { if is_move { h.mind.at = Some((m.pt.x, m.pt.y)); } return; }
            h.common.slate().touched.store(t, SeqCst);
            let was_away = h.mind.away;
            match w.0 as u32 { WM_MOUSEMOVE => h.mind.moved(m.pt.x, m.pt.y, t), WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {} _ => h.mind.pressed() }
            if !h.mind.out.is_empty() { h.said(); }
            if was_away && !h.mind.acting { h.watch_mouse(false); }
        });
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Whether this process is on a desktop nobody sees. There is no real input there, and what the person does on theirs is no concern of ours.
pub fn is_hidden() -> bool {
    static HIDDEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIDDEN.get_or_init(|| {
        let mut name = [0u16; 128];
        let Ok(d) = (unsafe { GetThreadDesktop(GetCurrentThreadId()) }) else { return false };
        unsafe { GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32, None) }.is_ok() && !wf_base::text::from_wide(&name).eq_ignore_ascii_case("default")
    })
}

// ---- what others see of it

/// The person's keyboard and mouse. The thread with the hooks does nothing else and never waits.
#[derive(Clone)]
pub struct Guard { p: Arc<Inner> }
struct Inner { common: Arc<Common>, /** Of the thread with the hooks, in the app. */ hooks: Option<(u32, Sender<Order>)>, quit: Stop, own: Arc<Mutex<Option<Stop>>>, depth: Mutex<u32>, /** The one the person has set last, by taking over. */ theirs: Mutex<Option<Stop>> }
impl Drop for Inner {
    fn drop(&mut self) { self.quit.set(); if let Some((tid, _)) = &self.hooks { self.common.slate().app.store(0, SeqCst); let _ = unsafe { PostThreadMessageW(*tid, WM_QUIT, WPARAM(0), LPARAM(0)) }; } }
}

impl Guard {
    /// `tell` is called on a thread of its own, never on that of the hooks.
    pub fn start(name: &str, keys: Shortcuts, tell: Box<dyn Fn(Hand) + Send + Sync>) -> Guard {
        let common = Arc::new(Common::open(name));
        let (quit, own) = (Stop::new(), Arc::new(Mutex::new(None)));
        let (say, said) = channel::<Say>();
        let (order, orders) = channel::<Order>();
        let _ = std::thread::Builder::new().name("guard-tell".into()).spawn(move || for s in said {
            match s { Say::Tell(h) => tell(h), Say::Took => tell(Hand::TookOver), Say::Mask => { let _ = crate::input::send(&crate::input::tap(0xE8, false, HKL::default())); } }
        });
        let (up, is_up) = channel::<u32>();
        let c = common.clone();
        let _ = std::thread::Builder::new().name("guard".into()).spawn(move || {
            let mut m = MSG::default();
            // SAFETY: only this thread's own queue and its own hooks. The first look makes the queue, so that nothing posted is lost.
            unsafe { let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); }
            let mut h = Hooked { mind: Mind::default(), common: c, tell: say, act: None, keyboard: None, mouse: None, timer: 0 };
            h.order(Order::Keys(keys));
            h.afresh();
            HOOKED.with(|x| *x.borrow_mut() = Some(h));
            let _ = up.send(unsafe { GetCurrentThreadId() });
            while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
                HOOKED.with(|x| if let Some(h) = x.borrow_mut().as_mut() {
                    while let Ok(o) = orders.try_recv() { h.order(o); }
                    if m.message == WM_TIMER { let repeats = !filter_keys(); h.mind.tick(now(), repeats, &is_down); h.said(); }
                });
            }
            if let Some(h) = HOOKED.with(|x| x.borrow_mut().take()) { for k in [h.keyboard, h.mouse].into_iter().flatten() { let _ = unsafe { UnhookWindowsHookEx(k) }; } }
        });
        let tid = is_up.recv_timeout(Duration::from_secs(5)).unwrap_or(0);
        common.slate().app.store(std::process::id(), SeqCst);
        let g = Guard { p: Arc::new(Inner { common: common.clone(), hooks: Some((tid, order.clone())), quit: quit.clone(), own: own.clone(), depth: Mutex::new(0), theirs: Mutex::default() }) };
        let _ = std::thread::Builder::new().name("guard-watch".into()).spawn(move || watch(&common, tid, &order, &quit, &own));
        g
    }
    /// In a worker: the guard of the app under this name. The hooks are there; what passes between the two are Windows' own events, not
    /// messages, so that the person's hand stops us at once. Has only [`Guard::acting`], [`Guard::idle`] and [`Guard::modifiers_held`].
    pub fn join(name: &str) -> Guard { Guard { p: Arc::new(Inner { common: Arc::new(Common::open(name)), hooks: None, quit: Stop::new(), own: Arc::default(), depth: Mutex::new(0), theirs: Mutex::default() }) } }
    pub fn set_shortcuts(&self, keys: Shortcuts) { self.order(Order::Keys(keys)); }
    /// Whether these keys can be a shortcut of the person's: one key with Ctrl, Alt or Windows, a key nobody writes with, two modifiers alone, or one of a certain side.
    pub fn can_be(keys: &str) -> bool { Combo::of(keys, unsafe { GetKeyboardLayout(0) }).is_some() }
    fn order(&self, o: Order) { if let Some((tid, q)) = &self.p.hooks { let _ = q.send(o); let _ = unsafe { PostThreadMessageW(*tid, WM_APP, WPARAM(0), LPARAM(0)) }; } }

    /// While we act: a move, press or key of the person's stops it (`stop` is set and [`Hand::TookOver`] is told). Ends when it is let go of.
    /// In a worker the stop has to be a named one: only that hears what another process sets.
    /// Only one acts at a time, since there is one mouse: another process waits here until it is free, or until it is stopped.
    pub fn acting(&self, stop: Stop) -> Acting {
        let s = self.p.common.slate();
        if is_hidden() { return Acting { p: self.clone(), turn: 0 }; }
        let mut depth = lock(&self.p.depth);
        if *depth > 0 { *depth += 1; return Acting { p: self.clone(), turn: s.turn.load(SeqCst) }; }
        let me = std::process::id();
        let is_ours = stop.until(Duration::from_secs(20), || s.who.compare_exchange(0, me, SeqCst, SeqCst).ok().or_else(|| (s.who.load(SeqCst) == me || s.app.load(SeqCst) == 0).then(|| { s.who.store(me, SeqCst); me }))).is_some();
        if !is_ours { return Acting { p: self.clone(), turn: 0 }; }
        *depth = 1;
        s.stop.store(stop.event().0 as usize as u64, SeqCst);
        *lock(&self.p.own) = Some(stop.clone());
        let turn = s.turn.fetch_add(1, SeqCst).wrapping_add(1);
        if s.app.load(SeqCst) != 0 {
            let from = Instant::now();
            let _ = unsafe { SetEvent(self.p.common.begin.0) };
            while s.ready.load(SeqCst) != turn && !stop.is_set() {
                if from.elapsed() > Duration::from_millis(300) { log::note("guard", "the hooks did not answer in 300 ms"); break; }
                unsafe { WaitForSingleObject(self.p.common.ready.0, 10) };
            }
        }
        Acting { p: self.clone(), turn }
    }
    /// Whether it was the person who set this stop, by taking over: in what is done now, or in what was done with it before.
    pub(crate) fn took(&self, stop: &Stop) -> bool {
        let is_it = |s: &Mutex<Option<Stop>>| lock(s).as_ref().is_some_and(|s| s.event() == stop.event());
        let s = self.p.common.slate();
        is_it(&self.p.theirs) || is_it(&self.p.own) && s.took.load(SeqCst) == s.turn.load(SeqCst)
    }
    /// How long nobody has touched keyboard or mouse. What we send ourselves does not count.
    pub fn idle(&self) -> Duration { Duration::from_millis(now().saturating_sub(self.p.common.last_touch())) }
    /// Whether the person holds Ctrl, Shift, Alt or the Windows key: what we typed now would be commands.
    pub fn modifiers_held(&self) -> bool {
        if is_hidden() { return false; }
        let ours = self.p.common.held();
        [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN].iter().any(|k| is_down(k.0) && !ours.contains(&k.0))
    }
    /// Told by whoever sends input, so that our own is never taken for the person's, and so that a key we hold is let go of if we die.
    pub(crate) fn sent(&self) { self.p.common.slate().ours.store(now(), SeqCst); }
    pub(crate) fn hold(&self, vk: u16, down: bool) { self.p.common.hold(vk, down); }
}
impl Common {
    fn last_touch(&self) -> u64 {
        let (s, now) = (self.slate(), now());
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let seen = s.touched.load(SeqCst);
        if !unsafe { GetLastInputInfo(&mut i) }.as_bool() { return seen; }
        let theirs = now.saturating_sub(unsafe { GetTickCount() }.wrapping_sub(i.dwTime) as u64);
        // Windows counts what we send as input too. Its clock goes in steps of 16 ms.
        if theirs > s.ours.load(SeqCst) + 40 { seen.max(theirs) } else { seen }
    }
}

/// Held while something is done with the person's own mouse and keyboard.
pub struct Acting { p: Guard, turn: u32 }
impl Acting {
    /// The person has taken over since it began.
    pub fn taken(&self) -> bool { self.turn != 0 && self.p.p.common.slate().took.load(SeqCst) == self.turn }
    /// False when it did not get its turn: then nobody watches for the person's hand, and nothing may be sent.
    pub(crate) fn is_guarded(&self) -> bool { self.turn != 0 }
}
impl Drop for Acting {
    fn drop(&mut self) {
        if self.turn == 0 { return; }
        let i = &self.p.p;
        let mut depth = lock(&i.depth);
        *depth = depth.saturating_sub(1);
        if *depth > 0 { return; }
        i.common.let_go();
        let own = lock(&i.own).take();
        if self.taken() { *lock(&i.theirs) = own; }
        i.common.slate().who.store(0, SeqCst);
        if i.common.slate().app.load(SeqCst) != 0 { let _ = unsafe { SetEvent(i.common.begin.0) }; }
    }
}

fn filter_keys() -> bool {
    let mut f = FILTERKEYS { cbSize: size_of::<FILTERKEYS>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETFILTERKEYS, f.cbSize, Some((&raw mut f).cast()), Default::default()) }.is_ok() && f.dwFlags & 1 != 0
}

/// Beside the hooks: tells them when somebody acts, sees to it that nothing is left when a worker dies, and that the hooks are still there.
fn watch(common: &Common, tid: u32, order: &Sender<Order>, quit: &Stop, own: &Mutex<Option<Stop>>) {
    let tell = |o: Order| { let _ = order.send(o); let _ = unsafe { PostThreadMessageW(tid, WM_APP, WPARAM(0), LPARAM(0)) }; };
    let s = common.slate();
    let mut worker: Option<Handle> = None;
    let (mut known, mut is_away, mut fresh) = (0u32, false, now());
    loop {
        let idle = now().saturating_sub(common.last_touch());
        if !is_away && idle >= AWAY { is_away = true; tell(Order::Away); }
        if is_away && idle < AWAY { is_away = false; }
        // While they are away nothing wakes us: their first touch is seen by the hooks. It is looked at again soon after.
        let next = if is_away { AFRESH * 5 } else { AFRESH.min(AWAY.saturating_sub(idle).max(1000)) };
        let mut on = vec![quit.event(), common.begin.0];
        if let Some(w) = &worker { on.push(w.0); }
        let r = unsafe { WaitForMultipleObjects(&on, false, next as u32) };
        if r == WAIT_OBJECT_0 || r == WAIT_FAILED { return; }
        if r.0 == WAIT_OBJECT_0.0 + 2 {
            // It died in the middle. What it held is let go of, and nobody acts any more.
            log::note("guard", "a worker ended while it was acting");
            worker = None; common.let_go(); s.who.store(0, SeqCst); tell(Order::Rest);
            continue;
        }
        let (who, turn) = (s.who.load(SeqCst), s.turn.load(SeqCst));
        if who == 0 { if worker.take().is_some() || known != 0 { known = 0; tell(Order::Rest); } }
        else if turn != known {
            known = turn; worker = None;
            if who == std::process::id() { if let Some(stop) = lock(own).clone() { tell(Order::Act(turn, Act::Own(stop))); } }
            else if let Ok(p) = unsafe { OpenProcess(PROCESS_DUP_HANDLE | PROCESS_SYNCHRONIZE, false, who) }.map(Handle) {
                let mut h = HANDLE::default();
                if unsafe { DuplicateHandle(p.0, HANDLE(s.stop.load(SeqCst) as usize as _), GetCurrentProcess(), &mut h, 0, false, DUPLICATE_SAME_ACCESS) }.is_ok() { tell(Order::Act(turn, Act::Lent(Handle(h)))); }
                worker = Some(p);
            } else { s.who.store(0, SeqCst); }
        }
        if now().saturating_sub(fresh) >= AFRESH { fresh = now(); tell(Order::Afresh); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    /// A keyboard of our own: what is down on it is known, as Windows would know it.
    struct Board { m: Mind, down: HashSet<u16>, t: u64 }
    impl Board {
        fn new(speak: &str, write: &str) -> Board { let mut m = Mind::default(); m.set(&Shortcuts { speak: speak.into(), write: write.into(), ..Default::default() }, HKL::default()); Board { m, down: HashSet::new(), t: 10_000 } }
        fn go(&mut self, vk: VIRTUAL_KEY, up: bool) -> bool {
            self.t += 20;
            let (d, t) = (self.down.clone(), self.t);
            let kept = self.m.key(vk.0, 0, up, t, &|k| d.contains(&k));
            // A key that is kept from everybody is not down to Windows either.
            if up { self.down.remove(&vk.0); } else if !kept { self.down.insert(vk.0); }
            kept
        }
        fn rest(&mut self, ms: u64) { let to = self.t + ms; while self.t < to { self.t += 50; let (d, t) = (self.down.clone(), self.t); self.m.tick(t, true, &|k| d.contains(&k)); } }
        fn out(&mut self) -> Vec<Say> { std::mem::take(&mut self.m.out) }
    }
    use Hand::{Back, Esc, SpeakDown, SpeakUp, Write};
    use Say::*;
    #[test]
    fn the_key_to_speak() {
        let mut b = Board::new("Ctrl+Space", "ctrl+shift+space");
        assert!(!b.go(VK_LCONTROL, false) && b.go(VK_SPACE, false));
        for _ in 0..200 { assert!(b.go(VK_SPACE, false)); }
        assert_eq!(b.out(), [Tell(SpeakDown)]);
        assert!(!b.go(VK_LCONTROL, true));
        assert_eq!(b.out(), [Tell(SpeakUp)]);
        assert!(b.go(VK_SPACE, true) && b.out().is_empty(), "nobody hears of a key whose going down they did not hear of");
        // Not with one modifier too many, and the other shortcut is another thing.
        b.go(VK_RCONTROL, false); b.go(VK_LSHIFT, false);
        assert!(b.go(VK_SPACE, false));
        assert_eq!(b.out(), [Tell(Write)]);
        b.go(VK_SPACE, true); b.go(VK_LMENU, false);
        assert!(!b.go(VK_SPACE, false) && b.out().is_empty());
    }
    #[test]
    fn let_go_of_where_nobody_saw_it() {
        let mut b = Board::new("Alt+F9", "");
        b.go(VK_LMENU, false); b.go(VK_F9, false);
        assert_eq!(b.out(), [Tell(SpeakDown), Mask]);
        b.down.clear();
        b.rest(100);
        assert_eq!(b.out(), [Tell(SpeakUp)]);
        // Lost on the way: the key itself was let go of behind Windows' own screen, and a second later it counts as new.
        b.t += 5000;
        b.go(VK_LMENU, false); b.go(VK_F9, false);
        assert_eq!(b.out(), [Tell(SpeakDown), Mask]);
        b.rest(3000);
        assert_eq!(b.out(), [Tell(SpeakUp)]);
    }
    #[test]
    fn modifiers_alone() {
        let mut b = Board::new("ctrl+win", "");
        b.go(VK_LCONTROL, false); b.go(VK_LWIN, false); b.rest(100);
        assert!(b.out().is_empty());
        b.rest(100);
        assert_eq!(b.out(), [Tell(SpeakDown), Mask]);
        b.go(VK_LWIN, true);
        assert_eq!(b.out(), [Tell(SpeakUp)]);
        // Ctrl+Win+Left is Windows' own.
        b.go(VK_LWIN, false); b.go(VK_LEFT, false); b.rest(400);
        assert!(b.out().is_empty());
        let mut b = Board::new("right ctrl", "");
        b.go(VK_LCONTROL, false); b.rest(400); assert!(b.out().is_empty());
        b.go(VK_LCONTROL, true); b.go(VK_RCONTROL, false); b.rest(200); b.go(VK_RCONTROL, true);
        assert_eq!(b.out(), [Tell(SpeakDown), Tell(SpeakUp)]);
        for (keys, ok) in [("Ctrl+Space", true), ("F9", true), ("a", false), ("shift+a", false), ("ctrl", false), ("ctrl+alt", true), ("right alt", true), ("", false), ("ctrl+k ctrl+s", false), ("nonsense", false), ("win+space", true)] { assert_eq!(Combo::of(keys, HKL::default()).is_some(), ok, "{keys}"); }
    }
    #[test]
    fn esc_twice() {
        let mut b = Board::new("ctrl+space", "");
        assert!(!b.go(VK_ESCAPE, false));
        for _ in 0..30 { b.go(VK_ESCAPE, false); }
        assert_eq!(b.out(), [Tell(Esc)], "held is not twice");
        b.go(VK_ESCAPE, true); b.go(VK_ESCAPE, false);
        assert_eq!(b.out(), [Tell(Hand::Stop)]);
        b.go(VK_ESCAPE, true); b.t += 1000; b.go(VK_ESCAPE, false); b.go(VK_ESCAPE, true); b.go(VK_A, false); b.go(VK_A, true); b.go(VK_ESCAPE, false);
        assert_eq!(b.out(), [Tell(Esc), Tell(Esc)], "something between them");
        b.go(VK_ESCAPE, true);
        // While they speak it is for us alone.
        b.go(VK_LCONTROL, false); b.go(VK_SPACE, false);
        assert!(b.go(VK_ESCAPE, false) && b.go(VK_ESCAPE, true));
    }
    #[test]
    fn the_person_wins() {
        let mut b = Board::new("ctrl+space", "");
        let act = |b: &mut Board| { b.m.acting = true; b.m.at = Some((500, 500)); b.m.gone = (0, 0); b.m.moved = b.t; b.m.out.clear(); };
        act(&mut b); b.m.moved(503, 498, b.t); b.m.moved(509, 501, b.t + 10); assert!(b.out().is_empty());
        b.m.moved(517, 501, b.t + 20); assert_eq!(b.out(), [Took]);
        b.m.moved(900, 501, b.t + 30); assert!(b.out().is_empty(), "told once");
        act(&mut b); for i in 0..50 { b.t += 600; b.m.moved(500 + i, 500, b.t); } assert!(b.out().is_empty(), "a table that shakes");
        act(&mut b); b.t += 5000; b.m.moved(700, 500, b.t); assert_eq!(b.out(), [Took], "one jump after a long rest");
        // While we drag something far they pull a little each time.
        act(&mut b); for i in 1..=8 { b.t += 8; b.m.at = Some((500 + i * 40, 500)); b.m.moved(500 + i * 40, 500 - 2, b.t); } assert_eq!(b.out(), [Took], "a slow hand while we move the pointer ourselves");
        act(&mut b); b.m.pressed(); assert_eq!(b.out(), [Took]);
        act(&mut b); b.go(VK_A, false); assert_eq!(b.out(), [Took]);
        act(&mut b); b.go(VK_LSHIFT, false); assert_eq!(b.out(), [Took]); b.go(VK_LSHIFT, true);
        // Speaking to us is not taking over.
        act(&mut b); b.go(VK_LCONTROL, false); b.go(VK_SPACE, false); assert_eq!(b.out(), [Tell(SpeakDown)]); b.go(VK_SPACE, true); b.go(VK_LCONTROL, true);
        act(&mut b); b.go(VK_LCONTROL, false); b.go(VK_C, false); assert_eq!(b.out(), [Took]);
        act(&mut b); b.go(VK_A, true); b.go(VIRTUAL_KEY(0xE8), false); assert!(b.out().is_empty(), "letting go, and keys that are none");
    }
    #[test]
    fn altgr_is_no_ctrl_and_coming_back_is_told() {
        let mut b = Board::new("ctrl+alt+k", "");
        b.m.away = true;
        b.m.key(VK_LCONTROL.0, 0x21D, false, b.t, &|_| false); b.down.insert(VK_LCONTROL.0);
        assert!(!b.go(VK_RMENU, false) && !b.go(VK_K, false));
        assert_eq!(b.out(), [Tell(Back)]);
    }
    #[test]
    fn the_app_and_a_worker_share_a_slate() {
        // No hooks here: only the memory, with nobody at the other end.
        let name = format!("test-{}", std::process::id());
        let (a, b) = (Common::open(&name), Common::open(&name));
        a.hold(VK_LSHIFT.0, true); a.hold(VK_C.0, true); a.hold(VK_C.0, false);
        assert_eq!(b.held(), [VK_LSHIFT.0]);
        a.hold(VK_LSHIFT.0, false);
        let (g, stop) = (Guard::join(&name), Stop::new());
        let act = g.acting(stop.clone());
        assert_eq!(b.slate().who.load(SeqCst), std::process::id());
        let more = g.acting(stop.clone());
        drop(act);
        assert!(!more.taken() && b.slate().who.load(SeqCst) != 0);
        // Who stopped it is known while it goes on, and afterwards for whatever comes with the same stop.
        assert!(!g.took(&stop));
        b.slate().took.store(b.slate().turn.load(SeqCst), SeqCst);
        assert!(more.taken() && g.took(&stop) && !g.took(&Stop::new()));
        drop(more);
        assert_eq!(b.slate().who.load(SeqCst), 0);
        assert!(g.took(&stop) && !g.took(&Stop::new()));
        let next = g.acting(Stop::new()); assert!(next.is_guarded() && !next.taken()); drop(next);
        assert!(g.took(&stop), "one that nobody took over does not make it forget");
        // Somebody else has the mouse: a stop ends the waiting at once.
        b.slate().app.store(1, SeqCst); b.slate().who.store(4, SeqCst); stop.set();
        let t = Instant::now(); let none = g.acting(stop); assert!(t.elapsed() < Duration::from_millis(100) && !none.taken() && !none.is_guarded()); drop(none);
        assert_eq!(b.slate().who.load(SeqCst), 4);
    }
}
