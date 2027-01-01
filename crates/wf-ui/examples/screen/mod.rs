//! What an example or a test needs of a real screen: pictures of it, one point of it, a calm ground to stand on, and Windows' own colours.
use super::*;

pub fn size() -> (i32, i32) { unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) } }
pub fn pixel(x: i32, y: i32) -> COLORREF { unsafe { let dc = GetDC(None); let c = GetPixel(dc, x, y); ReleaseDC(None, dc); c } }
/// One point of the screen, asked for until it is another: the time until something can really be seen.
pub fn seen(x: i32, y: i32, before: COLORREF, most: Duration) -> Option<Duration> {
    let t = Instant::now();
    let dc = unsafe { GetDC(None) };
    let r = loop { if unsafe { GetPixel(dc, x, y) } != before { break Some(t.elapsed()); }
        if t.elapsed() > most { break None; }
    };
    unsafe { ReleaseDC(None, dc) };
    r
}

/// A picture of the screen, or of a part of it, in the folder `uishots` beside where it was started.
pub fn photo(name: &str, part: Option<(i32, i32, i32, i32)>) {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    use windows::core::{HSTRING, Result};
    let folder = std::env::current_dir().unwrap_or_default().join("uishots");
    let _ = std::fs::create_dir_all(&folder);
    let r: Result<()> = (|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let (x, y, w, h) = part.unwrap_or((0, 0, size().0, size().1));
        let from = GetDC(None);
        let dc = CreateCompatibleDC(Some(from));
        let map = CreateCompatibleBitmap(from, w, h);
        let old = SelectObject(dc, map.into());
        BitBlt(dc, 0, 0, w, h, Some(from), x, y, SRCCOPY | CAPTUREBLT)?;
        SelectObject(dc, old);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let source = wic.CreateBitmapFromHBITMAP(map, HPALETTE::default(), WICBitmapIgnoreAlpha)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(folder.join(format!("{name}.png")).to_string_lossy().as_ref()), GENERIC_WRITE.0)?;
        let e = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        if let Some(f) = frame { f.Initialize(None)?; f.WriteSource(&source, std::ptr::null())?; f.Commit()?; }
        e.Commit()?;
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, from);
        Ok(())
    })();
    if let Err(e) = r { println!("no picture of {name}: {e:?}"); }
}

const KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
/// Programs, and the taskbar: dark or not.
pub fn theme() -> (bool, bool) {
    use windows::Win32::System::Registry::*;
    let get = |n| { let (mut v, mut l) = (1u32, 4u32); let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, n, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut l)) }; v == 0 };
    (get(w!("AppsUseLightTheme")), get(w!("SystemUsesLightTheme")))
}
pub fn set_theme((apps, bar): (bool, bool)) {
    use windows::Win32::System::Registry::*;
    for (n, dark) in [(w!("AppsUseLightTheme"), apps), (w!("SystemUsesLightTheme"), bar)] { let v = !dark as u32; let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, n, REG_DWORD.0, Some(&v as *const u32 as _), 4) }; }
    let s = w!("ImmersiveColorSet");
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None) };
    std::thread::sleep(Duration::from_millis(300));
}

/// The text size of Windows' settings, 100 to 225; the one before.
pub fn set_text(percent: u32) -> u32 {
    use windows::Win32::System::Registry::*;
    let (key, n) = (w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor"));
    let (mut old, mut l) = (100u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, n, RRF_RT_REG_DWORD, None, Some(&mut old as *mut _ as _), Some(&mut l)) };
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, n, REG_DWORD.0, Some(&percent as *const u32 as _), 4) };
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, None) };
    std::thread::sleep(Duration::from_millis(500));
    old
}
/// Windows' contrast colours, on or off.
pub fn set_contrast(on: bool) {
    use windows::Win32::UI::Accessibility::*;
    let mut name: Vec<u16> = "High Contrast Black\0".encode_utf16().collect();
    let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, dwFlags: if on { HCF_HIGHCONTRASTON | HCF_AVAILABLE } else { HCF_AVAILABLE }, lpszDefaultScheme: windows::core::PWSTR(name.as_mut_ptr()) };
    let r = unsafe { SystemParametersInfoW(SPI_SETHIGHCONTRAST, c.cbSize, Some(&mut c as *mut _ as _), SPIF_SENDCHANGE) };
    println!("contrast {on}: {r:?}");
    std::thread::sleep(Duration::from_secs(4));
}
/// The first screen's scaling, in steps from the one Windows recommends; the step before. Windows has no documented call for it: this is what its own settings use.
pub fn set_scale(step: i32) -> Option<i32> {
    use windows::Win32::Devices::Display::*;
    #[repr(C)] struct Get { h: DISPLAYCONFIG_DEVICE_INFO_HEADER, min: i32, now: i32, max: i32 }
    #[repr(C)] struct Set { h: DISPLAYCONFIG_DEVICE_INFO_HEADER, to: i32 }
    unsafe {
        let (mut p, mut m) = (0u32, 0u32);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m).ok().ok()?;
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize]);
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), None).ok().ok()?;
        let s = paths.first()?.sourceInfo;
        let head = |t: i32, n: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(t), size: n as u32, adapterId: s.adapterId, id: s.id };
        let mut g = Get { h: head(-3, size_of::<Get>()), min: 0, now: 0, max: 0 };
        let r = DisplayConfigGetDeviceInfo(&mut g.h);
        let v = Set { h: head(-4, size_of::<Set>()), to: step.clamp(g.min, g.max) };
        let to = DisplayConfigSetDeviceInfo(&v.h);
        println!("scaling from {} (of {} to {}) to {}: {r} {to}", g.now, g.min, g.max, v.to);
        std::thread::sleep(Duration::from_millis(1500));
        Some(g.now)
    }
}

/// Something calm behind everything, so that each picture stands on the same ground. It counts the presses that reach it.
pub struct Paper { hwnd: isize, thread: Option<std::thread::JoinHandle<()>> }
pub static REACHED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
impl Paper {
    pub fn new(dark: bool) -> Paper {
        let (tell, told) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
                match m {
                    WM_LBUTTONDOWN => { REACHED.fetch_add(1, std::sync::atomic::Ordering::SeqCst); LRESULT(0) }
                    WM_DESTROY => { unsafe { PostQuitMessage(0) }; LRESULT(0) }
                    WM_PAINT => {
                        let mut p = PAINTSTRUCT::default();
                        let (dc, (w, h2), dark) = (unsafe { BeginPaint(h, &mut p) }, size(), unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } == 1);
                        let (a, b) = if dark { ([24, 34, 48], [62, 84, 104]) } else { ([150, 186, 210], [226, 232, 230]) };
                        for y in (0..h2).step_by(2) { let f = y as f32 / h2 as f32; let c = |i: usize| (a[i] as f32 + (b[i] - a[i]) as f32 * f) as u32; let brush = unsafe { CreateSolidBrush(COLORREF(c(0) | c(1) << 8 | c(2) << 16)) }; unsafe { FillRect(dc, &RECT { left: 0, top: y, right: w, bottom: y + 2 }, brush); let _ = DeleteObject(brush.into()); } }
                        let _ = unsafe { EndPaint(h, &p) };
                        LRESULT(0)
                    }
                    _ => unsafe { DefWindowProcW(h, m, wp, lp) },
                }
            }
            let i = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: w!("WindfallPaper"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            let (w, h) = size();
            let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("WindfallPaper"), w!("Paper"), WS_POPUP, 0, 0, w, h - 48, None, None, Some(i.into()), None) else { let _ = tell.send(0); return };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, dark as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = UpdateWindow(hwnd);
            let _ = tell.send(hwnd.0 as isize);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        });
        Paper { hwnd: told.recv().unwrap_or(0), thread: Some(thread) }
    }
    pub fn hwnd(&self) -> HWND { HWND(self.hwnd as _) }
    /// Over whatever else is open there, without taking the keyboard.
    pub fn lift(&self) { for on in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = unsafe { SetWindowPos(self.hwnd(), Some(on), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }; } }
    /// Windows covers the whole screen while it changes its colours.
    pub fn is_seen(&self) -> bool { let (w, h) = size(); unsafe { WindowFromPoint(POINT { x: w / 2, y: h / 2 }) == self.hwnd() } }
}
impl Drop for Paper { fn drop(&mut self) { let _ = unsafe { PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)) }; if let Some(t) = self.thread.take() { let _ = t.join(); } } }
