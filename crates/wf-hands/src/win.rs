//! What Windows itself knows of the windows on this desktop. Nothing here asks a program anything it could leave unanswered, except [`answers`].
use crate::{Snag, Trouble, input::trouble};
use std::ffi::c_void;
use std::time::Duration;
use wf_base::text::one_line;
use wf_eyes::{Rect, Size, WinId};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, ScreenToClient};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, PWSTR};

pub fn hwnd(id: WinId) -> HWND { HWND(id as *mut c_void) }
pub fn id_of(h: HWND) -> WinId { h.0 as isize }
pub fn some(h: HWND) -> Option<HWND> { (!h.is_invalid()).then_some(h) }

/// While it is held, this thread counts in real pixels on every screen, whatever the program says of itself.
pub struct Pixels(DPI_AWARENESS_CONTEXT);
impl Pixels { pub fn real() -> Pixels { Pixels(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }) } }
impl Drop for Pixels { fn drop(&mut self) { if !self.0.0.is_null() { unsafe { SetThreadDpiAwarenessContext(self.0) }; } } }

unsafe extern "system" fn collect(h: HWND, to: LPARAM) -> BOOL {
    // SAFETY: `to` is the list of whoever called, alive for as long as the call.
    let list = unsafe { &mut *(to.0 as *mut Vec<HWND>) };
    list.push(h);
    BOOL((list.len() < 20_000) as i32)
}
/// Every window of the first order on this thread's desktop, the topmost first.
pub fn all() -> Vec<HWND> { let mut v = Vec::with_capacity(256); let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut v as *mut Vec<HWND> as isize)) }; v }
pub fn children(of: HWND) -> Vec<HWND> { let mut v = Vec::new(); let _ = unsafe { EnumChildWindows(Some(of), Some(collect), LPARAM(&mut v as *mut Vec<HWND> as isize)) }; v }

pub fn is_there(h: HWND) -> bool { unsafe { IsWindow(Some(h)) }.as_bool() }
pub fn is_visible(h: HWND) -> bool { unsafe { IsWindowVisible(h) }.as_bool() }
pub fn is_enabled(h: HWND) -> bool { unsafe { IsWindowEnabled(h) }.as_bool() }
/// There, and yet not to be seen: on another virtual desktop, or a Store app that sleeps.
pub fn is_cloaked(h: HWND) -> bool { let mut c = 0u32; unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut c).cast(), 4) }.is_ok() && c != 0 }
pub fn class(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or(&[])) }
/// As Windows keeps it: the program is not asked, so it may be stuck.
pub fn title(h: HWND) -> String { let mut b = [0u16; 512]; let n = unsafe { InternalGetWindowText(h, &mut b) }; one_line(&String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or(&[])), 300) }
pub fn thread(h: HWND) -> (u32, u32) { let mut pid = 0; let t = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) }; (t, pid) }
pub fn style(h: HWND) -> WINDOW_STYLE { WINDOW_STYLE(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32) }
pub fn ex_style(h: HWND) -> WINDOW_EX_STYLE { WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32) }
/// Its places are counted from its right side: it is written from right to left.
pub fn is_turned(h: HWND) -> bool { ex_style(h).contains(WS_EX_LAYOUTRTL) }
pub fn has_caption(h: HWND) -> bool { style(h).0 & WS_CAPTION.0 == WS_CAPTION.0 }
pub fn owner(h: HWND) -> Option<HWND> { unsafe { GetWindow(h, GW_OWNER) }.ok().and_then(some) }
pub fn root(h: HWND) -> HWND { some(unsafe { GetAncestor(h, GA_ROOT) }).unwrap_or(h) }
/// The one it all belongs to, however many dialogs lie between.
pub fn chief(h: HWND) -> HWND { some(unsafe { GetAncestor(h, GA_ROOTOWNER) }).unwrap_or(h) }
pub fn front() -> Option<HWND> { some(unsafe { GetForegroundWindow() }).map(root) }
pub fn size(h: HWND) -> Size { if unsafe { IsIconic(h) }.as_bool() { Size::Minimised } else if unsafe { IsZoomed(h) }.as_bool() { Size::Maximised } else { Size::Usual } }

fn from_rect(r: &RECT) -> Rect { Rect::new(r.left, r.top, r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top)) }
/// With the unseen border of some pixels that Windows gives an ordinary window.
pub fn outer(h: HWND) -> Rect { let mut r = RECT::default(); let _ = unsafe { GetWindowRect(h, &mut r) }; from_rect(&r) }
/// What is seen of it.
pub fn seen(h: HWND) -> Rect {
    let mut r = RECT::default();
    if unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32) }.is_err() || r.right <= r.left { return outer(h); }
    from_rect(&r)
}
/// Where it stands when it is neither the whole screen nor put away, as GetWindowRect counts.
pub fn usual(h: HWND) -> Rect {
    if size(h) == Size::Usual { return outer(h); }
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if unsafe { GetWindowPlacement(h, &mut p) }.is_err() { return outer(h); }
    // It is counted from the corner of what the taskbar leaves free.
    let (dx, dy) = screen_of(h).map_or((0, 0), |s| (s.free.x - s.whole.x, s.free.y - s.whole.y));
    let r = from_rect(&p.rcNormalPosition);
    Rect::new(r.x + dx, r.y + dy, r.w, r.h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen { pub whole: Rect, /** What the taskbar leaves. */ pub free: Rect }
fn screen(m: HMONITOR) -> Option<Screen> { let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; unsafe { GetMonitorInfoW(m, &mut i) }.as_bool().then(|| Screen { whole: from_rect(&i.rcMonitor), free: from_rect(&i.rcWork) }) }
pub fn screen_of(h: HWND) -> Option<Screen> { screen(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }) }
pub fn screen_at(x: i32, y: i32) -> Option<Screen> { screen(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }) }
/// From left to right.
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
        // SAFETY: as in `collect`.
        if let Some(s) = screen(m) { unsafe { &mut *(to.0 as *mut Vec<Screen>) }.push(s); }
        true.into()
    }
    let mut v: Vec<Screen> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut v as *mut Vec<Screen> as isize)) };
    v.sort_by_key(|s| (s.whole.x, s.whole.y));
    v
}

/// False when it does not take messages. Most answer within a tenth of a millisecond.
pub fn answers(h: HWND, most: Duration) -> bool {
    let mut r = 0usize;
    // 0 as answer and 0 for "no answer" are told apart by the error only.
    unsafe { SetLastError(ERROR_SUCCESS) };
    let got = unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, most.as_millis().clamp(1, 5000) as u32, Some(&mut r)) };
    got.0 != 0
}
/// The answer to a message, which it is waited for a while. None when it did not come. Windows carries the text of its own old messages over.
pub fn ask(h: HWND, m: u32, w: usize, l: isize) -> Option<isize> { ask_within(Duration::from_millis(800), h, m, w, l) }
pub fn ask_within(most: Duration, h: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    let mut r = 0usize;
    let got = unsafe { SendMessageTimeoutW(h, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, most.as_millis().clamp(1, 5000) as u32, Some(&mut r)) };
    (got.0 != 0).then_some(r as isize)
}
/// It has not taken a message for some seconds. Windows says so of the window everything is in.
pub fn is_hung(h: HWND) -> bool { unsafe { IsHungAppWindow(root(h)) }.as_bool() }
/// The window in it that gets what is typed.
pub fn keyboard_in(h: HWND) -> Option<HWND> {
    let own = thread(h);
    // A window of the newer kind is only the frame: what is in it belongs to another program. Any other knows it itself, and may have thousands in it.
    let inner = if class(h) == "ApplicationFrameWindow" { children(h).into_iter().map(thread).find(|t| t.1 != own.1) } else { None };
    inner.into_iter().chain([own]).find_map(|(id, _)| {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        unsafe { GetGUIThreadInfo(id, &mut g) }.ok()?;
        some(g.hwndFocus)
    })
}
/// Windows without which a person would not call the program open: not its tips, menus, trays and pictures while it starts.
pub fn is_real(h: HWND) -> bool {
    if !is_visible(h) || is_cloaked(h) { return false; }
    let (s, x) = (style(h), ex_style(h));
    if x.contains(WS_EX_TOOLWINDOW) && !x.contains(WS_EX_APPWINDOW) || x.contains(WS_EX_NOACTIVATE) { return false; }
    // What has no name is a picture while something starts, or a helper.
    if title(h).is_empty() { return false; }
    let c = class(h);
    if matches!(c.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "#32768" | "Ghost" | "tooltips_class32") { return false; }
    // Some draw their own bar and have none of Windows'. Those can be made larger, or stand on the taskbar; a picture while it starts does neither.
    if !has_caption(h) && s.0 & (WS_THICKFRAME.0 | WS_MINIMIZEBOX.0) == 0 && !x.contains(WS_EX_APPWINDOW) { return false; }
    size(h) == Size::Minimised || { let r = outer(h); r.w >= 60 && r.h >= 30 }
}
/// The program in it. A Store app stands in a frame of Windows' own.
pub fn program(h: HWND) -> u32 {
    let own = thread(h).1;
    if class(h) != "ApplicationFrameWindow" { return own; }
    children(h).into_iter().map(|c| thread(c).1).find(|p| *p != own).unwrap_or(own)
}

struct Process(HANDLE);
impl Drop for Process { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }
impl Process { fn open(pid: u32) -> Option<Process> { unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok().map(Process) } }
/// The whole path of its .exe in small letters.
pub fn exe(pid: u32) -> Option<String> {
    let p = Process::open(pid)?;
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.ok()?;
    b.get(..n as usize).map(|b| String::from_utf16_lossy(b).to_lowercase())
}
fn whole(t: FILETIME) -> u64 { (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64 }
/// By the same clock as [`began`].
pub fn clock() -> u64 { whole(unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() }) }
/// When a program was started.
pub fn began(pid: u32) -> Option<u64> {
    let p = Process::open(pid)?;
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    unsafe { GetProcessTimes(p.0, a, b, c, d) }.ok()?;
    Some(whole(t[0]))
}
/// The identity of a program that was installed as a package.
fn package_id(pid: u32) -> Option<String> {
    let p = Process::open(pid)?;
    let mut b = [0u16; 512];
    let mut n = b.len() as u32;
    let r = unsafe { GetApplicationUserModelId(p.0, &mut n, Some(PWSTR(b.as_mut_ptr()))) };
    (r == ERROR_SUCCESS).then(|| wf_base::text::from_wide(&b))
}
/// The identity by which the taskbar and the Start menu know a window.
pub fn identity(h: HWND) -> Option<String> {
    const ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    let own = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(h) }.and_then(|s| unsafe { s.GetValue(&ID) }).ok().and_then(|v| {
        let t = unsafe { windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc(&v) }.ok()?;
        let s = String::from_utf16_lossy(unsafe { t.as_wide() });
        unsafe { CoTaskMemFree(Some(t.0.cast())) };
        (!s.is_empty()).then_some(s)
    });
    own.or_else(|| package_id(program(h)))
}
/// What it was started with. Windows keeps it for each process, and tells it to whoever may ask about the process at all.
pub fn command_line(pid: u32) -> Option<String> {
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtQueryInformationProcess(p: HANDLE, what: i32, to: *mut c_void, size: u32, got: *mut u32) -> i32; }
    let p = Process::open(pid)?;
    // 60 is ProcessCommandLineInformation: a UNICODE_STRING with its letters right after it.
    let mut b = vec![0u64; 8192];
    let mut n = 0;
    if unsafe { NtQueryInformationProcess(p.0, 60, b.as_mut_ptr().cast(), (b.len() * 8) as u32, &mut n) } < 0 { return None; }
    // SAFETY: Windows has filled it as said above. The length is held against the room there is.
    let (len, at) = unsafe { let s = &*b.as_ptr().cast::<UNICODE_STRING>(); (s.Length as usize / 2, s.Buffer.0 as usize) };
    let from = at.checked_sub(b.as_ptr() as usize)? / 2;
    let letters = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u16>(), b.len() * 4) };
    letters.get(from..from.checked_add(len)?).map(String::from_utf16_lossy)
}

/// For an ordinary window. Messages that are answered with nothing to say otherwise.
pub fn post(h: HWND, m: u32, w: usize, l: isize) -> Result<(), Trouble> {
    unsafe { PostMessageW(Some(h), m, WPARAM(w), LPARAM(l)) }.map_err(|e| match WIN32_ERROR::from_error(&e) {
        Some(ERROR_ACCESS_DENIED) => trouble(Snag::OutOfReach, format!("'{}' runs as administrator, so Windows lets nothing of ours through to it: only the person can use it", title(root(h)))),
        _ => trouble(Snag::NotThere, "the window is no longer there"),
    })
}
/// The window of the first order that a click there would meet.
pub fn at(x: i32, y: i32) -> Option<HWND> { some(unsafe { WindowFromPoint(POINT { x, y }) }).map(root) }
/// The innermost window at that place among those in `h`, whatever else lies over them, with the place as it counts.
pub fn inner_at(h: HWND, x: i32, y: i32) -> (HWND, i32, i32) {
    let mut h = h;
    loop {
        let mut p = POINT { x, y };
        let _ = unsafe { ScreenToClient(h, &mut p) };
        let c = unsafe { ChildWindowFromPointEx(h, p, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT | CWP_SKIPDISABLED) };
        if c.is_invalid() || c == h { return (h, p.x, p.y); }
        h = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_windows_knows() {
        // Only looks. Names and titles of what is open here are not told.
        let me = std::process::id();
        assert!(exe(me).is_some_and(|e| e.ends_with(".exe") && e.contains("wf_hands")));
        assert!(command_line(me).is_some_and(|c| c.to_lowercase().contains("wf_hands")));
        assert_eq!((exe(0), command_line(0), package_id(me)), (None, None, None));
        for s in screens() { assert!(s.whole.w > 0 && s.free.both(&s.whole) == s.free); }
        let t = std::time::Instant::now();
        let n = all().into_iter().filter(|h| is_real(*h)).count();
        eprintln!("{n} real windows found in {:?}", t.elapsed());
        assert!(!is_there(hwnd(0)) && !answers(hwnd(1), Duration::from_millis(5)));
    }
}
