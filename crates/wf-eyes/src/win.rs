//! The windows on this desktop, as a person would count them, and what Windows itself knows of them. Nothing here asks a program anything
//! it could leave unanswered.
use crate::private::Shield;
use crate::{Rect, ShutOut, Size, WinId, Window};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use wf_base::text::{one_line, wide};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR};

pub(crate) fn hwnd(id: WinId) -> HWND { HWND(id as *mut c_void) }
pub(crate) fn id_of(h: HWND) -> WinId { h.0 as isize }
fn some(h: HWND) -> Option<HWND> { (!h.is_invalid()).then_some(h) }

/// While it is held, this thread counts in real pixels on every screen, whatever the program says of itself.
pub(crate) struct Pixels(DPI_AWARENESS_CONTEXT);
impl Pixels {
    pub fn real() -> Pixels { Pixels(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }) }
    /// As that window counts them.
    pub fn of(h: HWND) -> Pixels { Pixels(unsafe { SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(h)) }) }
}
impl Drop for Pixels { fn drop(&mut self) { if !self.0.0.is_null() { unsafe { SetThreadDpiAwarenessContext(self.0) }; } } }

unsafe extern "system" fn collect(h: HWND, to: LPARAM) -> BOOL {
    // SAFETY: `to` is the list of whoever called, alive for as long as the call.
    let list = unsafe { &mut *(to.0 as *mut Vec<HWND>) };
    list.push(h);
    BOOL((list.len() < 20_000) as i32)
}
/// Every window of the first order on this thread's desktop, the topmost first.
pub(crate) fn all() -> Vec<HWND> { let mut v = Vec::with_capacity(256); let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut v as *mut Vec<HWND> as isize)) }; v }
pub(crate) fn children(of: HWND) -> Vec<HWND> { let mut v = Vec::new(); let _ = unsafe { EnumChildWindows(Some(of), Some(collect), LPARAM(&mut v as *mut Vec<HWND> as isize)) }; v }

/// Windows' own window behind all the others: the one that holds what lies on the desktop.
pub(crate) fn desktop() -> Option<HWND> { all().into_iter().find(|h| matches!(class(*h).as_str(), "Progman" | "WorkerW") && is_visible(*h) && children(*h).into_iter().any(|c| class(c) == "SHELLDLL_DefView")) }
pub(crate) fn has_focus(h: HWND) -> Option<HWND> { let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() }; unsafe { GetGUIThreadInfo(thread(h).0, &mut g) }.ok()?; some(g.hwndFocus) }
pub(crate) fn is_window(h: HWND) -> bool { unsafe { IsWindow(Some(h)) }.as_bool() }
pub(crate) fn is_visible(h: HWND) -> bool { unsafe { IsWindowVisible(h) }.as_bool() }
/// There, and yet not to be seen: on another virtual desktop, or a Store app that sleeps.
pub(crate) fn is_cloaked(h: HWND) -> bool { let mut c = 0u32; unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut u32 as *mut c_void, 4) }.is_ok() && c != 0 }
pub(crate) fn class(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or(&[])) }
/// As Windows keeps it: the program is not asked, so it may be stuck.
pub(crate) fn title(h: HWND) -> String { let mut b = [0u16; 2048]; let n = unsafe { InternalGetWindowText(h, &mut b) }; shortened(&String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or(&[]))) }
/// The end of a long one stays: there it says which program it is, and that a window is private.
fn shortened(t: &str) -> String { let t = one_line(t, 2100); let n = t.chars().count(); if n <= 300 { t } else { t.chars().take(200).chain(['…', ' ']).chain(t.chars().skip(n - 98)).collect() } }
pub(crate) fn thread(h: HWND) -> (u32, u32) { let mut pid = 0; let t = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) }; (t, pid) }
pub(crate) fn style(h: HWND) -> WINDOW_STYLE { WINDOW_STYLE(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32) }
/// Laid out from right to left, as in Hebrew and Arabic.
pub(crate) fn is_mirrored(h: HWND) -> bool { ex_style(h).contains(WS_EX_LAYOUTRTL) }
pub(crate) fn ex_style(h: HWND) -> WINDOW_EX_STYLE { WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32) }
pub(crate) fn has_caption(h: HWND) -> bool { style(h).0 & WS_CAPTION.0 == WS_CAPTION.0 }
/// Windows itself leaves it out of every picture.
pub(crate) fn is_left_out_of_pictures(h: HWND) -> bool { let mut a = 0u32; unsafe { GetWindowDisplayAffinity(h, &mut a) }.is_ok() && a == WDA_EXCLUDEFROMCAPTURE.0 }
pub(crate) fn owner(h: HWND) -> Option<HWND> { unsafe { GetWindow(h, GW_OWNER) }.ok().and_then(some) }
/// The window it lies in as a part.
pub(crate) fn parent(h: HWND) -> Option<HWND> { if style(h).contains(WS_CHILD) { some(unsafe { GetAncestor(h, GA_PARENT) }) } else { None } }
pub(crate) fn root(h: HWND) -> HWND { some(unsafe { GetAncestor(h, GA_ROOT) }).unwrap_or(h) }
/// The window a click there would go to.
pub(crate) fn at(x: i32, y: i32) -> HWND { root(unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x, y }) }) }
/// A program can say any numbers at all. None is so large that one cannot count with it afterwards.
pub(crate) fn from_rect(r: &RECT) -> Rect { let n = |v: i32| v.clamp(-1_000_000, 1_000_000); let (x, y) = (n(r.left), n(r.top)); Rect::new(x, y, n(r.right) - x, n(r.bottom) - y) }

/// What is seen of it. Windows gives an ordinary window an unseen border of some pixels, which GetWindowRect counts.
pub(crate) fn rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    if unsafe { IsIconic(h) }.as_bool() {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if unsafe { GetWindowPlacement(h, &mut p) }.is_ok() {
            // It is counted from the corner of the part of the screen that the taskbar leaves free.
            let m = monitor(h);
            let free = m.map(|m| (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top)).unwrap_or_default();
            let n = from_rect(&p.rcNormalPosition);
            return Rect::new(n.x + free.0, n.y + free.1, n.w, n.h);
        }
    }
    if unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut c_void, size_of::<RECT>() as u32) }.is_err() || r.right <= r.left { let _ = unsafe { GetWindowRect(h, &mut r) }; }
    from_rect(&r)
}
/// A window's outer edges in real pixels, and as it counts them itself: a program that knows nothing of enlarged screens counts in small ones,
/// and Windows enlarges what it draws.
pub(crate) fn both_sizes(h: HWND) -> Option<(Rect, Rect)> {
    let edges = |_p: Pixels| { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r) }.ok().map(|_| from_rect(&r)) };
    Some((edges(Pixels::real())?, edges(Pixels::of(h))?)).filter(|(r, o)| !r.is_empty() && !o.is_empty())
}
/// Those two when they differ: the program counts in small pixels.
pub(crate) fn small_pixels(window: WinId) -> Option<(Rect, Rect)> {
    let h = hwnd(window);
    if unsafe { GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(h)) } == DPI_AWARENESS_PER_MONITOR_AWARE { return None; }
    both_sizes(h).filter(|b| b.0 != b.1)
}
/// Where something is in truth that such a program has said the place of itself. (Windows has a function for this. It fails for half of the window.)
pub(crate) fn real_place(window: WinId, r: Rect) -> Rect {
    if r.is_empty() { return r; }
    let Some((real, own)) = small_pixels(window) else { return r };
    let (fx, fy) = (real.w as f64 / own.w as f64, real.h as f64 / own.h as f64);
    let (x, y) = (|x: i32| real.x + ((x - own.x) as f64 * fx).round() as i32, |y: i32| real.y + ((y - own.y) as f64 * fy).round() as i32);
    Rect::new(x(r.x), y(r.y), x(r.right()) - x(r.x), y(r.bottom()) - y(r.y))
}
fn monitor(h: HWND) -> Option<MONITORINFO> { let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) }.as_bool().then_some(m) }

/// A program that has not answered Windows for five seconds gets a picture of its window put in front of it. This is the window it stands for.
fn behind(h: HWND) -> HWND {
    if class(h) != "Ghost" { return h; }
    type Real = unsafe extern "system" fn(HWND) -> HWND;
    static REAL: std::sync::OnceLock<Option<Real>> = std::sync::OnceLock::new();
    let real = REAL.get_or_init(|| {
        use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        let user = unsafe { GetModuleHandleW(windows::core::w!("user32.dll")) }.ok()?;
        // SAFETY: undocumented since Vista and always of this shape. When it is not there, the ghost stands for itself.
        unsafe { GetProcAddress(user, windows::core::s!("HungWindowFromGhostWindow")).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Real>(f)) }
    });
    real.and_then(|f| some(unsafe { f(h) })).unwrap_or(h)
}

/// What is known of a program while it runs. The handle is kept, so that Windows cannot give its number to another meanwhile.
#[derive(Clone, Default)]
pub(crate) struct Program { pub app: String, pub app_name: String, pub out_of_reach: bool }
struct Known { process: Option<HANDLE>, program: Program }
// SAFETY: a handle to a process may be used from any thread.
unsafe impl Send for Known {}
impl Known { fn has_ended(&self) -> bool { self.process.is_none_or(|p| unsafe { WaitForSingleObject(p, 0) } == WAIT_OBJECT_0) } }
impl Drop for Known { fn drop(&mut self) { if let Some(p) = self.process.take() { let _ = unsafe { CloseHandle(p) }; } } }

#[derive(Default)]
pub(crate) struct Programs { known: HashMap<u32, Known>, own_level: Option<u32>, /** Windows whose page has a private address, and what they were called then. */ pub private_pages: HashMap<WinId, String>, /** Windows of Chrome that were asked whether they are private, and are not. */ pub asked: HashSet<WinId>, /** The one that had the keyboard when it was last asked for. */ last_front: std::cell::Cell<WinId> }
impl Programs {
    pub fn of(&mut self, pid: u32) -> Program {
        if let Some(k) = self.known.get(&pid) && !k.has_ended() { return k.program.clone(); }
        if self.known.len() > 200 { self.known.retain(|_, k| !k.has_ended()); }
        let own = *self.own_level.get_or_insert_with(|| level(unsafe { GetCurrentProcess() }).unwrap_or(0x2000));
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) }.or_else(|_| unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) });
        let mut p = Program::default();
        match &process {
            Ok(h) => {
                let mut b = [0u16; 1024];
                let mut n = b.len() as u32;
                if unsafe { QueryFullProcessImageNameW(*h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.is_ok() {
                    let path = String::from_utf16_lossy(b.get(..n as usize).unwrap_or(&[]));
                    let file = path.rsplit('\\').next().unwrap_or_default();
                    let small = file.to_lowercase();
                    p.app = small.strip_suffix(".exe").unwrap_or(&small).to_string();
                    p.app_name = described(&path).unwrap_or_else(|| file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file).to_string());
                }
                // One that does not say how high it stands is taken to stand higher: nothing would reach it.
                p.out_of_reach = level(*h).is_none_or(|l| l > own);
            }
            Err(_) => p.out_of_reach = true,
        }
        let k = Known { process: process.ok(), program: p.clone() };
        if k.process.is_some() { self.known.insert(pid, k); }
        p
    }
}
/// How much it may do: 0x2000 for an ordinary program, 0x3000 for one that runs as administrator.
fn level(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut b = [0u64; 16];
    let mut n = 0;
    let got = unsafe { GetTokenInformation(token, TokenIntegrityLevel, Some(b.as_mut_ptr() as *mut c_void), size_of_val(&b) as u32, &mut n) };
    let _ = unsafe { CloseHandle(token) };
    got.ok()?;
    // SAFETY: Windows has filled it with a label whose id lies in the same room.
    unsafe { let sid = (*(b.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid; let count = *GetSidSubAuthorityCount(sid); (count > 0).then(|| *GetSidSubAuthority(sid, count as u32 - 1)) }
}
/// What the maker calls it, from the file itself: "Microsoft Excel".
fn described(path: &str) -> Option<String> {
    // Reading a file over the network can take as long as it likes.
    let drive = wide(path.get(..3)?);
    if path.starts_with('\\') || unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(drive.as_ptr())) } == 4 { return None; }
    let file = wide(path);
    let file = PCWSTR(file.as_ptr());
    let size = unsafe { GetFileVersionInfoSizeW(file, None) };
    if size == 0 || size > 1 << 20 { return None; }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(file, None, size, data.as_mut_ptr() as *mut c_void) }.ok()?;
    // Where in it that lies. The file itself says so, and it can say anything.
    let ask = |what: &str| -> Option<Vec<u16>> {
        let (mut at, mut n) = (std::ptr::null_mut(), 0u32);
        let what = wide(what);
        (unsafe { VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(what.as_ptr()), &mut at, &mut n) }.as_bool() && !at.is_null() && n > 0).then(|| units(&data, (at as usize).checked_sub(data.as_ptr() as usize)?, n as usize)).flatten()
    };
    // Two numbers of 16 bits each time.
    let langs = ask("\\VarFileInfo\\Translation")?;
    let (&lang, &page) = langs.first().zip(langs.get(1))?;
    for (lang, page) in [(lang, page), (0x409, 1200), (0x409, 1252)] {
        if let Some(name) = ask(&format!("\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription")) {
            let name = one_line(&wf_base::text::from_wide(&name), 80);
            if !name.is_empty() { return Some(name.strip_suffix(".exe").map_or(name.clone(), str::to_string)); }
        }
    }
    None
}

/// So many of 16 bits from there on, or as many as there are. They may lie at an odd place.
fn units(data: &[u8], from: usize, many: usize) -> Option<Vec<u16>> { Some(data.get(from..)?.as_chunks::<2>().0.iter().take(many).map(|b| u16::from_le_bytes(*b)).collect()) }

fn is_enabled(h: HWND) -> bool { unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) }.as_bool() }
/// A bubble or a small box without a bar of its own is part of the window it stands over, for as long as one can go on working in that window.
fn leader(h: HWND) -> HWND {
    let mut at = h;
    for _ in 0..8 { if has_caption(at) { break; } match owner(at) { Some(o) if is_visible(o) && is_enabled(o) && !is_cloaked(o) && !title(o).is_empty() => at = o, _ => break } }
    at
}

/// All that is needed to say which windows there are. Made anew for each question, so that owners and orders fit together.
pub(crate) struct Desk<'a> { pub programs: &'a mut Programs, pub shield: &'a Shield, pub own: &'a HashSet<WinId> }
impl Desk<'_> {
    pub fn is_own(&self, h: HWND) -> bool { self.own.contains(&id_of(h)) || std::iter::successors(owner(h), |o| owner(*o)).take(8).any(|o| self.own.contains(&id_of(o))) }
    /// Worth telling a person of.
    pub fn counts(&self, h: HWND) -> bool {
        if !is_visible(h) || is_cloaked(h) { return false; }
        let c = class(h);
        if matches!(c.as_str(), "Progman" | "WorkerW" | "Ghost" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") || is_menu_class(&c) { return false; }
        if title(h).is_empty() || self.is_own(h) || leader(h) != h { return false; }
        let r = rect(h);
        r.w >= 40 && r.h >= 20 || unsafe { IsIconic(h) }.as_bool()
    }
    pub fn windows(&mut self) -> Vec<Window> {
        let front = self.front_handle();
        let these: Vec<HWND> = all().into_iter().filter(|h| self.counts(*h)).collect();
        let mut v: Vec<Window> = these.into_iter().filter_map(|h| self.window(h, front)).collect();
        if let Some(at) = v.iter().position(|w| w.is_front) { let f = v.remove(at); v.insert(0, f); }
        v
    }
    /// The one a person would say they are in. While Windfall itself has the keyboard it is the topmost of the others, and on a desktop nobody
    /// looks at, where Windows names none, as well.
    pub fn front_handle(&self) -> Option<HWND> {
        let f = some(unsafe { GetForegroundWindow() }).map(|h| behind(root(h)));
        if let Some(f) = f {
            let c = class(f);
            if matches!(c.as_str(), "Progman" | "WorkerW") { return None; }
            if !self.is_own(f) && !matches!(c.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") && is_visible(f) {
                // Switched off, because it has put a question that has to be answered first.
                if !is_enabled(f) && let Some(q) = unsafe { GetWindow(f, GW_ENABLEDPOPUP) }.ok().and_then(some) && q != f && is_visible(q) && has_caption(q) && !self.is_own(q) { return Some(q); }
                let f = leader(f);
                self.programs.last_front.set(id_of(f));
                return Some(f);
            }
        }
        // One that is always on top is only the one they are in when they were in it before: it may be a small film in the corner.
        let mut open = all().into_iter().filter(|h| self.counts(*h) && !unsafe { IsIconic(*h) }.as_bool()).peekable();
        let first = *open.peek()?;
        if !ex_style(first).contains(WS_EX_TOPMOST) || id_of(first) == self.programs.last_front.get() { return Some(first); }
        open.find(|h| !ex_style(*h).contains(WS_EX_TOPMOST)).or(Some(first))
    }
    pub fn window(&mut self, h: HWND, front: Option<HWND>) -> Option<Window> {
        let h = behind(h);
        if !is_window(h) { return None; }
        let (thread_id, pid) = thread(h);
        let class = class(h);
        // A Store app is shown in a frame of Windows' own. The program in it is the one that is meant.
        let shown = if class == "ApplicationFrameWindow" { children(h).into_iter().map(|c| thread(c).1).find(|p| *p != pid) } else { None };
        let p = self.programs.of(shown.unwrap_or(pid));
        let (title, r) = (title(h), rect(h));
        let size = if unsafe { IsIconic(h) }.as_bool() { Size::Minimised } else if unsafe { IsZoomed(h) }.as_bool() { Size::Maximised } else { Size::Usual };
        let whole = monitor(h).map(|m| from_rect(&m.rcMonitor));
        let is_stuck = unsafe { IsHungAppWindow(h) }.as_bool();
        Some(Window {
            id: id_of(h), app: p.app, app_name: p.app_name, pid: shown.unwrap_or(pid), thread: thread_id, rect: r, size, is_front: front == Some(h), owner: owner(h).map(id_of),
            is_private: self.is_private(h, 8), is_out_of_reach: p.out_of_reach, is_stuck, is_full_screen: size != Size::Minimised && !has_caption(h) && whole.is_some_and(|m| r.both(&m) == m), title, class,
        })
    }
    /// It, or one it belongs to, holds what must not be seen.
    pub fn is_private(&mut self, h: HWND, steps: u32) -> bool {
        let (h, pid) = (behind(h), thread(h).1);
        let c = class(h);
        // Nobody can say which program the picture of a stuck one stands for.
        if c == "Ghost" { return true; }
        let p = self.programs.of(pid);
        let name = title(h);
        if self.shield.hides_window(&p.app, &name) || self.programs.private_pages.get(&id_of(h)).is_some_and(|t| t.is_empty() || *t == name) { return true; }
        // A menu belongs to nobody. Only the thread it was opened on knows for which window.
        if c == "#32768" && let Some(o) = menu_of(h) && o != h && steps > 0 && self.is_private(root(o), steps - 1) { return true; }
        steps > 0 && owner(h).is_some_and(|o| o != h && self.is_private(o, steps - 1))
    }
    /// What lies over a window and belongs to it: open menus, lists and small windows without a bar of their own.
    pub fn popups(&self, of: HWND) -> Vec<HWND> {
        let (own_thread, own_pid) = thread(of);
        let shown: Vec<u32> = if class(of) == "ApplicationFrameWindow" { children(of).into_iter().map(|c| thread(c).1).filter(|p| *p != own_pid).collect() } else { Vec::new() };
        all().into_iter().take_while(|h| *h != of).filter(|&h| {
            if !is_visible(h) || has_caption(h) || ex_style(h).contains(WS_EX_TRANSPARENT) || self.is_own(h) { return false; }
            let c = class(h);
            if matches!(c.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return false; }
            // One without a bar that belongs to another menu belongs to the window that one does.
            let mut top = owner(h);
            for _ in 0..8 { match top { Some(o) if o != of && !has_caption(o) => match owner(o) { Some(next) => top = Some(next), None => break }, _ => break } }
            let (t, pid) = thread(h);
            let belongs = match (top, if c == "#32768" { menu_of(h) } else { None }) {
                (_, Some(m)) => root(m) == of || root(m) == h && t == own_thread,
                (Some(o), _) if o == of => true,
                (Some(o), _) if has_caption(o) => false,
                _ => t == own_thread || (pid == own_pid || shown.contains(&pid)) && is_menu_class(&c),
            };
            if !belongs || is_cloaked(h) { return false; }
            let r = rect(h);
            r.w > 4 && r.h > 4
        }).collect()
    }
}
/// The kinds of window in which menus and lists are shown.
pub(crate) fn is_menu_class(c: &str) -> bool { c == "#32768" || c == "XamlExplorerHostIslandWindow" || c.contains("Popup") || c.contains("DropDown") || c == "ComboLBox" }
/// Which window an old menu was opened in.
fn menu_of(menu: HWND) -> Option<HWND> { let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() }; unsafe { GetGUIThreadInfo(thread(menu).0, &mut g) }.ok()?; some(g.hwndMenuOwner) }

/// How many rows an old list of Windows' own holds. It does not say so in any other way.
pub(crate) fn rows(h: HWND) -> Option<u32> {
    // LB_GETCOUNT, LVM_GETITEMCOUNT, TVM_GETCOUNT.
    let class = class(h).to_lowercase();
    let ask = [("listbox", 0x018B), ("syslistview32", 0x1004), ("systreeview32", 0x1105)].iter().find(|k| class.contains(k.0))?.1;
    let mut r = 0usize;
    (unsafe { SendMessageTimeoutW(h, ask, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 30, Some(&mut r)) }.0 != 0).then_some(r).and_then(|r| u32::try_from(r).ok()).filter(|r| *r > 0 && *r < i32::MAX as u32)
}

/// Of a list box: LBS_OWNERDRAWVARIABLE.
pub(crate) fn has_rows_of_their_own_height(h: HWND) -> bool { style(h).0 & 0x20 != 0 }
/// False when it does not take messages. Most answer within a tenth of a millisecond.
pub(crate) fn answers(h: HWND, ms: u32) -> bool {
    let mut r = 0usize;
    unsafe { SetLastError(ERROR_SUCCESS) };
    if unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, ms, Some(&mut r)) }.0 != 0 { return true; }
    // Not being allowed to ask is not the same as getting no answer.
    let e = unsafe { GetLastError() };
    e != ERROR_TIMEOUT && e != ERROR_SUCCESS
}

/// The name of the desktop this program is on. "Default" is the one the person sees.
pub(crate) fn desktop_name() -> String {
    let mut b = [0u16; 128];
    let mut n = 0;
    let got = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.ok().is_some_and(|d| unsafe { GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(b.as_mut_ptr() as *mut c_void), size_of_val(&b) as u32, Some(&mut n)) }.is_ok());
    if got { wf_base::text::from_wide(&b) } else { String::new() }
}
/// Only for a program on the person's own desktop: on a hidden one nothing of this stands in the way.
pub(crate) fn shut_out() -> Option<ShutOut> {
    match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) } {
        Ok(d) => {
            let mut b = [0u16; 64];
            let mut n = 0;
            let got = unsafe { GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(b.as_mut_ptr() as *mut c_void), size_of_val(&b) as u32, Some(&mut n)) }.is_ok();
            let _ = unsafe { CloseDesktop(d) };
            // An administrator may open the desktop of the sign-in too.
            if !got || wf_base::text::from_wide(&b).eq_ignore_ascii_case(&desktop_name()) { return None; }
        }
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {}
        Err(_) => return None,
    }
    Some(if is_locked() { ShutOut::Locked } else if asks_permission() { ShutOut::Permission } else { ShutOut::Other })
}
fn is_locked() -> bool {
    let (mut at, mut n) = (PWSTR::null(), 0u32);
    if unsafe { WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut at, &mut n) }.is_err() || at.is_null() { return false; }
    // SAFETY: Windows says how much lies there. 0 is locked and 1 is not.
    let locked = n as usize >= size_of::<WTSINFOEXW>() && unsafe { let i = &*(at.0 as *const WTSINFOEXW); i.Level == 1 && i.Data.WTSInfoExLevel1.SessionFlags == 0 };
    unsafe { WTSFreeMemory(at.0 as *mut c_void) };
    locked
}
/// The program that asks "Do you want to allow this app…" runs for as long as the question is there.
fn asks_permission() -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let Ok(all) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return false };
    let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut found = false;
    let mut more = unsafe { Process32FirstW(all, &mut e) }.is_ok();
    while more && !found { found = wf_base::text::from_wide(&e.szExeFile).eq_ignore_ascii_case("consent.exe"); more = unsafe { Process32NextW(all, &mut e) }.is_ok(); }
    let _ = unsafe { CloseHandle(all) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_file_says_of_itself_is_read_no_further_than_it_goes() {
        let data = [9, 0x41, 0, 0x42, 0, 0x43];
        // At an odd place, and more of them than there are.
        assert_eq!(units(&data, 1, 100), Some(vec![0x41, 0x42]));
        assert_eq!((units(&data, 1, 1), units(&data, 6, 4), units(&data, 7, 4)), (Some(vec![0x41]), Some(vec![]), None));
        assert!(described("C:\\Windows\\System32\\cmd.exe").is_some_and(|d| d.len() > 3 && !d.contains('\0')));
    }
}
