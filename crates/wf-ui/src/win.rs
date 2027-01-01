//! Windows' side of a window: made, moved and listened to. What a window hears is put in a line and taken care of when nothing else is being done, so nothing here is ever in the
//! middle of itself.
use crate::gfx::R;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use wf_base::shape::Rect;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

// SAFETY, where nothing else is said: a window or a screen is named by its handle, and one that is gone gives an error; what Windows writes into is ours and says how large it is; a text
// ends with a zero.

#[derive(Debug, Clone, Copy)]
pub struct Ev { pub hwnd: isize, pub msg: u32, pub wp: usize, pub lp: isize }
impl Ev {
    pub fn point(&self) -> (i32, i32) { ((self.lp & 0xFFFF) as i16 as i32, (self.lp >> 16 & 0xFFFF) as i16 as i32) }
    pub fn wheel(&self) -> f32 { (self.wp >> 16 & 0xFFFF) as i16 as f32 / 120.0 }
}

/// Something has been put in the line by another thread.
pub const WAKE: u32 = WM_APP + 1;
/// This window lets a press through: it is gone until it is shown again.
pub const ASIDE: u32 = WM_APP + 2;
pub const FRONT: u32 = WM_APP + 3;
pub const TRAY: u32 = WM_APP + 4;
/// A screen reader wants something: the id of what, and what in `lp`.
pub const PRESSED: u32 = WM_APP + 5;
pub const FOCUSED: u32 = WM_APP + 6;
pub const WM_MOUSELEAVE: u32 = 0x2A3;
pub const WM_NCMOUSELEAVE: u32 = 0x2A2;

/// How a window with its own title bar is held: where it is dragged, and Windows' three buttons.
#[derive(Clone, Default)]
pub struct Frame { pub bar: i32, pub buttons: [R; 3], pub holes: Vec<R>, pub scale: f32, pub least: (i32, i32), pub is_fixed: bool }
thread_local! {
    static LINE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static FRAMES: RefCell<HashMap<isize, Frame>> = RefCell::default();
    static ACTIVE: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static HAND: Cell<isize> = const { Cell::new(0) };
}
pub fn next() -> Option<Ev> { LINE.with_borrow_mut(|l| l.pop_front()) }
pub fn put(hwnd: HWND, msg: u32, wp: usize, lp: isize) { LINE.with_borrow_mut(|l| l.push_back(Ev { hwnd: hwnd.0 as isize, msg, wp, lp })); }
pub fn frame(hwnd: HWND, f: Frame) { FRAMES.with_borrow_mut(|m| m.insert(hwnd.0 as isize, f)); }
/// The hand that is seen over our windows from now on.
pub fn hand(h: crate::board::Hand) {
    let id = match h { crate::board::Hand::Arrow => IDC_ARROW, crate::board::Hand::Finger => IDC_HAND, crate::board::Hand::Text => IDC_IBEAM };
    if let Ok(c) = unsafe { LoadCursorW(None, id) } && HAND.replace(c.0 as isize) != c.0 as isize { unsafe { SetCursor(Some(c)) }; }
}

pub fn class() -> HSTRING { HSTRING::from(format!("Windfall{}Ui", wf_base::files::trial())) }
pub fn register() {
    let name = class();
    let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: unsafe { GetModuleHandleW(None) }.unwrap_or_default().into(), lpszClassName: PCWSTR(name.as_ptr()), ..Default::default() };
    unsafe { RegisterClassW(&c) };
}
pub fn make(title: &str, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, at: Rect, owner: Option<HWND>) -> windows::core::Result<HWND> {
    let h = unsafe { CreateWindowExW(ex | WS_EX_NOREDIRECTIONBITMAP, &class(), &HSTRING::from(title), style, at.x, at.y, at.w, at.h, owner, None, Some(GetModuleHandleW(None)?.into()), None)? };
    if !ex.contains(WS_EX_NOACTIVATE) { ACTIVE.with_borrow_mut(|a| a.push(h.0 as isize)); }
    if ex.contains(WS_EX_LAYERED) { let _ = unsafe { SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA) }; }
    Ok(h)
}
/// Over everything, never in the task switcher, never with the keyboard. `is_air`: the mouse goes through it.
pub const FLOATS: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);
pub const AIR: WINDOW_EX_STYLE = WINDOW_EX_STYLE(FLOATS.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
/// Pictures of the screen, films of it and sharing: with it or without it.
pub fn hide_from_pictures(h: HWND, yes: bool) { let _ = unsafe { SetWindowDisplayAffinity(h, if yes { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }; }
/// `None`: where it is, as large as it is. It comes over all others and does not take the keyboard.
pub fn show(h: HWND, at: Option<Rect>) { let r = at.unwrap_or_default(); let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), r.x, r.y, r.w, r.h, SWP_NOACTIVATE | SWP_SHOWWINDOW | if at.is_none() { SWP_NOMOVE | SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) }) }; }
pub fn hide(h: HWND) { let _ = unsafe { ShowWindow(h, SW_HIDE) }; }
pub fn end(h: HWND) { crate::access::end(h); FRAMES.with_borrow_mut(|m| m.remove(&(h.0 as isize))); ACTIVE.with_borrow_mut(|a| a.retain(|x| *x != h.0 as isize)); let _ = unsafe { DestroyWindow(h) }; }
pub fn is_shown(h: HWND) -> bool { unsafe { IsWindowVisible(h).as_bool() } }
/// With the keyboard, over all others. Windows lets a program come to the front only when it had the last word from the hands: a movement of the mouse by nothing is such a word.
/// It may take a moment until that has been heard, so whoever wants it asks again a little later.
pub fn to_front(h: HWND) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
    unsafe {
        if GetForegroundWindow() == h || SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h { return true; }
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(h);
        GetForegroundWindow() == h
    }
}
/// The mouse is told to say when it leaves.
pub fn watch(h: HWND) { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = unsafe { TrackMouseEvent(&mut t) }; }

pub fn rect(r: RECT) -> Rect { Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen { pub id: isize, pub all: Rect, pub work: Rect, pub scale: f32 }
pub fn screen(m: HMONITOR) -> Option<Screen> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() { return None; }
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    Some(Screen { id: m.0 as isize, all: rect(i.rcMonitor), work: rect(i.rcWork), scale: (x as f32 / 96.0).clamp(1.0, 5.0) })
}
/// The one the person works on: where the window in front is, else where the mouse is.
pub fn screen_in_use(ours: impl Fn(isize) -> bool) -> Option<Screen> {
    let f = unsafe { GetForegroundWindow() };
    let is_real = !f.is_invalid() && !ours(f.0 as isize) && unsafe { IsWindowVisible(f).as_bool() && !IsIconic(f).as_bool() } && { let mut c = [0u16; 32]; let n = unsafe { GetClassNameW(f, &mut c) }.max(0) as usize; !matches!(String::from_utf16_lossy(c.get(..n).unwrap_or(&[])).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") };
    if is_real && let Some(s) = screen(unsafe { MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST) }) { return Some(s); }
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    screen(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY) })
}

/// A film, a game or a presentation has a whole screen.
pub fn is_full() -> bool { use windows::Win32::UI::Shell::*; matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)) }

fn taskbar_made() -> u32 { static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new(); *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }) }
pub fn is_taskbar_made(msg: u32) -> bool { msg == taskbar_made() }

static ENDS: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();
/// Windows closes down or the person signs out: `then` is called while Windows waits, and nothing that is put off is done any more. The first that is given counts.
pub fn when_windows_ends(then: Box<dyn Fn() + Send + Sync>) { let _ = ENDS.set(then); }

// Called by Windows alone, on the thread that has made the windows.
// SAFETY, of the messages in which `lp` is an address (WM_DPICHANGED here, WM_NCCALCSIZE and WM_GETMINMAXINFO in `framed`): it is what Windows says goes with that message, and is there
// until it is answered. Windows copies it over when another program sends one, as it does with all of its own messages (those below WM_USER).
extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let own = |r: isize| LRESULT(r);
    let hear = || { put(h, msg, wp.0, lp.0); crate::run::pump(); };
    match msg {
        WM_MOUSEACTIVATE if !ACTIVE.with_borrow(|a| a.contains(&(h.0 as isize))) => return own(MA_NOACTIVATE as isize),
        WM_SETCURSOR if lp.0 & 0xFFFF == HTCLIENT as isize => { let c = HAND.get(); if c != 0 { unsafe { SetCursor(Some(HCURSOR(c as _))) }; return own(1); } }
        WM_ERASEBKGND => return own(1),
        WM_GETOBJECT => if let Some(r) = crate::access::answer(h, wp, lp) { return r; },
        WM_CLOSE => { hear(); return own(0); }
        WM_ENDSESSION => { if wp.0 != 0 && let Some(f) = ENDS.get() { f(); } return own(0); }
        ASIDE => { hide(h); put(h, msg, 0, 0); return own(1); }
        // Nobody else than Windows may close the session on us, and it is not our part to refuse.
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_CHAR | WM_DEADCHAR | WM_UNICHAR | WM_INPUTLANGCHANGE | WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION | WM_IME_COMPOSITION | WM_IME_NOTIFY | WM_IME_SETCONTEXT | WM_IME_CHAR | WM_IME_REQUEST | WM_IME_CONTROL =>
            if let Some(r) = crate::run::letters(Ev { hwnd: h.0 as isize, msg, wp: wp.0, lp: lp.0 }) { return own(r); },
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_TIMER | WAKE | FRONT | TRAY | PRESSED | FOCUSED => { hear(); return own(0); }
        WM_SIZE | WM_SETFOCUS | WM_KILLFOCUS | WM_ACTIVATE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DISPLAYCHANGE | WM_POWERBROADCAST | WM_WTSSESSION_CHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_WINDOWPOSCHANGED => hear(),
        WM_DPICHANGED => {
            if let Some(r) = unsafe { (lp.0 as *const RECT).as_ref() } && FRAMES.with_borrow(|f| f.contains_key(&(h.0 as isize))) { let r = rect(*r); let _ = unsafe { SetWindowPos(h, None, r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE) }; }
            hear();
            return own(0);
        }
        // A size that is dragged keeps the thread inside of Windows: a clock wakes us meanwhile.
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => { unsafe { SetTimer(Some(h), 1, 15, None) }; hear(); }
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => { let _ = unsafe { KillTimer(Some(h), 1) }; hear(); }
        _ if is_taskbar_made(msg) => hear(),
        _ => if let Some(f) = FRAMES.with_borrow(|m| m.get(&(h.0 as isize)).cloned()) && let Some(r) = framed(h, &f, msg, wp, lp) { return own(r); },
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// A window whose title bar we draw ourselves, and that still snaps, doubles and is pulled as all others are.
fn framed(h: HWND, f: &Frame, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    let at = || { let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16 & 0xFFFF) as i16 as i32 }; let _ = unsafe { ScreenToClient(h, &mut p) }; p };
    let button = |p: POINT| f.buttons.iter().position(|b| b.has(p.x as f32, p.y as f32));
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            // Windows keeps the edges left, right and below; the top is ours, but for the part that lies outside when it fills the screen.
            let p = unsafe { (lp.0 as *mut NCCALCSIZE_PARAMS).as_mut() }?;
            let top = p.rgrc[0].top;
            let r = unsafe { DefWindowProcW(h, msg, wp, lp) };
            p.rgrc[0].top = top + if unsafe { IsZoomed(h).as_bool() } { edge(f.scale) } else { 0 };
            Some(r.0)
        }
        WM_NCHITTEST => {
            let r = unsafe { DefWindowProcW(h, msg, wp, lp) }.0;
            if r != HTCLIENT as isize { return Some(r); }
            let p = at();
            if let Some(b) = button(p) { return Some([HTMINBUTTON, HTMAXBUTTON, HTCLOSE][b.min(2)] as isize); }
            if p.y < (6.0 * f.scale) as i32 && !f.is_fixed && !unsafe { IsZoomed(h).as_bool() } { return Some(HTTOP as isize); }
            let is_hole = f.holes.iter().any(|r| r.has(p.x as f32, p.y as f32));
            Some(if p.y < f.bar && !is_hole { HTCAPTION as isize } else { HTCLIENT as isize })
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCLBUTTONDBLCLK => {
            let b = button(at());
            put(h, msg, b.unwrap_or(9), 0);
            crate::run::pump();
            if msg == WM_NCMOUSEMOVE { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | windows::Win32::UI::Input::KeyboardAndMouse::TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 }; let _ = unsafe { TrackMouseEvent(&mut t) }; }
            // Windows would draw its own old buttons there.
            b.map(|_| 0)
        }
        WM_NCMOUSELEAVE => { put(h, msg, 9, 0); crate::run::pump(); None }
        // Alt+Space, and the right button on the bar.
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize && lp.0 == ' ' as isize => { let mut p = POINT { x: 0, y: f.bar }; let _ = unsafe { ClientToScreen(h, &mut p) }; menu(h, p); Some(0) }
        WM_NCRBUTTONUP if wp.0 == HTCAPTION as usize => { menu(h, POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16 & 0xFFFF) as i16 as i32 }); Some(0) }
        WM_GETMINMAXINFO => { let m = unsafe { (lp.0 as *mut MINMAXINFO).as_mut() }?; (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = f.least; Some(0) }
        _ => None,
    }
}
/// What Windows lets one do with a window: move, size, close. It has that menu only for one that says so, and this one says so no longer than it takes to get it.
pub fn system_menu(h: HWND) -> HMENU {
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        SetWindowLongPtrW(h, GWL_STYLE, style | WS_SYSMENU.0 as isize);
        let m = GetSystemMenu(h, false);
        SetWindowLongPtrW(h, GWL_STYLE, style);
        // Windows greys what cannot be done only where it puts the menu up by itself.
        let has = |s: WINDOW_STYLE| style & s.0 as isize != 0;
        let is_big = IsZoomed(h).as_bool();
        for (what, can) in [(SC_RESTORE, is_big), (SC_MOVE, !is_big), (SC_SIZE, !is_big && has(WS_THICKFRAME)), (SC_MINIMIZE, has(WS_MINIMIZEBOX)), (SC_MAXIMIZE, !is_big && has(WS_MAXIMIZEBOX)), (SC_CLOSE, true)] {
            let _ = EnableMenuItem(m, what, MF_BYCOMMAND | if can { MF_ENABLED } else { MF_GRAYED });
        }
        m
    }
}
fn menu(h: HWND, at: POINT) {
    unsafe {
        let did = TrackPopupMenuEx(system_menu(h), (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, h, None).0;
        if did != 0 { let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(did as usize), LPARAM(0)); }
    }
}
/// How far a window that fills the screen reaches outside of it.
fn edge(scale: f32) -> i32 { let dpi = (scale * 96.0) as u32; unsafe { windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } }
