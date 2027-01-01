#![allow(non_snake_case)]
//! The line to write in. Windows' own text editor (the one in its settings and in WordPad) without a window of its own: it knows every keyboard, writing by signs in East Asia, words
//! from right to left, undo, dictation and the emoji panel, and draws where it is told to.
use crate::gfx::{Pen, R};
use crate::look::{Ink, Look, Rgba};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, BSTR, HRESULT, IUnknown, Interface, s, w};
use windows_core::{implement, interface};

// Windows' own descriptions of these have no number, so they are written out here, from TextServ.h: every function in its place and with its types, for they are called by their
// place. (TextServ.h has them called in another way than other interfaces, but that is so in 32 bits only.)
#[interface("c5bdd8d0-d26e-11ce-a89e-00aa006cadc5")]
unsafe trait IHost: IUnknown {
    fn TxGetDC(&self) -> HDC;
    fn TxReleaseDC(&self, dc: HDC) -> i32;
    fn TxShowScrollBar(&self, bar: i32, show: BOOL) -> BOOL;
    fn TxEnableScrollBar(&self, bar: i32, arrows: i32) -> BOOL;
    fn TxSetScrollRange(&self, bar: i32, least: i32, most: i32, redraw: BOOL) -> BOOL;
    fn TxSetScrollPos(&self, bar: i32, at: i32, redraw: BOOL) -> BOOL;
    fn TxInvalidateRect(&self, r: *const RECT, mode: BOOL);
    fn TxViewChange(&self, update: BOOL);
    fn TxCreateCaret(&self, b: HBITMAP, w: i32, h: i32) -> BOOL;
    fn TxShowCaret(&self, show: BOOL) -> BOOL;
    fn TxSetCaretPos(&self, x: i32, y: i32) -> BOOL;
    fn TxSetTimer(&self, id: u32, ms: u32) -> BOOL;
    fn TxKillTimer(&self, id: u32);
    fn TxScrollWindowEx(&self, dx: i32, dy: i32, a: *const RECT, b: *const RECT, rgn: HRGN, c: *mut RECT, flags: u32);
    fn TxSetCapture(&self, on: BOOL);
    fn TxSetFocus(&self);
    fn TxSetCursor(&self, c: HCURSOR, text: BOOL);
    fn TxScreenToClient(&self, p: *mut POINT) -> BOOL;
    fn TxClientToScreen(&self, p: *mut POINT) -> BOOL;
    fn TxActivate(&self, old: *mut i32) -> HRESULT;
    fn TxDeactivate(&self, new: i32) -> HRESULT;
    fn TxGetClientRect(&self, r: *mut RECT) -> HRESULT;
    fn TxGetViewInset(&self, r: *mut RECT) -> HRESULT;
    fn TxGetCharFormat(&self, f: *mut *const CHARFORMATW) -> HRESULT;
    fn TxGetParaFormat(&self, f: *mut *const PARAFORMAT) -> HRESULT;
    fn TxGetSysColor(&self, i: i32) -> u32;
    fn TxGetBackStyle(&self, s: *mut i32) -> HRESULT;
    fn TxGetMaxLength(&self, n: *mut u32) -> HRESULT;
    fn TxGetScrollBars(&self, b: *mut u32) -> HRESULT;
    fn TxGetPasswordChar(&self, c: *mut u16) -> HRESULT;
    fn TxGetAcceleratorPos(&self, n: *mut i32) -> HRESULT;
    fn TxGetExtent(&self, s: *mut SIZE) -> HRESULT;
    fn OnTxCharFormatChange(&self, f: *const c_void) -> HRESULT;
    fn OnTxParaFormatChange(&self, f: *const c_void) -> HRESULT;
    fn TxGetPropertyBits(&self, mask: u32, bits: *mut u32) -> HRESULT;
    fn TxNotify(&self, what: u32, p: *mut c_void) -> HRESULT;
    fn TxImmGetContext(&self) -> HIMC;
    fn TxImmReleaseContext(&self, c: HIMC);
    fn TxGetSelectionBarWidth(&self, n: *mut i32) -> HRESULT;
}
#[interface("13e670f5-1a5a-11cf-abeb-00aa00b65ea1")]
unsafe trait IHost2: IHost {
    fn TxIsDoubleClickPending(&self) -> BOOL;
    fn TxGetWindow(&self, h: *mut HWND) -> HRESULT;
    fn TxSetForegroundWindow(&self) -> HRESULT;
    fn TxGetPalette(&self) -> HPALETTE;
    fn TxGetEastAsianFlags(&self, f: *mut i32) -> HRESULT;
    fn TxSetCursor2(&self, c: HCURSOR, text: BOOL) -> HCURSOR;
    fn TxFreeTextServicesNotification(&self);
    fn TxGetEditStyle(&self, item: u32, data: *mut u32) -> HRESULT;
    fn TxGetWindowStyles(&self, a: *mut u32, b: *mut u32) -> HRESULT;
    fn TxShowDropCaret(&self, show: BOOL, dc: HDC, r: *const RECT) -> HRESULT;
    fn TxDestroyCaret(&self) -> HRESULT;
    fn TxGetHorzExtent(&self, n: *mut i32) -> HRESULT;
}
#[interface("8d33f740-cf58-11ce-a89d-00aa006cadc5")]
unsafe trait IServices: IUnknown {
    fn TxSendMessage(&self, msg: u32, wp: WPARAM, lp: LPARAM, out: *mut LRESULT) -> HRESULT;
    fn TxDraw(&self, aspect: u32, index: i32, a: *mut c_void, d: *mut c_void, dc: HDC, target: HDC, bounds: *const RECT, meta: *const RECT, update: *mut RECT, go_on: *const c_void, param: u32, view: i32) -> HRESULT;
    fn TxGetHScroll(&self, least: *mut i32, most: *mut i32, at: *mut i32, page: *mut i32, on: *mut BOOL) -> HRESULT;
    fn TxGetVScroll(&self, least: *mut i32, most: *mut i32, at: *mut i32, page: *mut i32, on: *mut BOOL) -> HRESULT;
    fn OnTxSetCursor(&self, aspect: u32, index: i32, a: *mut c_void, d: *mut c_void, dc: HDC, target: HDC, client: *const RECT, x: i32, y: i32) -> HRESULT;
    fn TxQueryHitPoint(&self, aspect: u32, index: i32, a: *mut c_void, d: *mut c_void, dc: HDC, target: HDC, client: *const RECT, x: i32, y: i32, hit: *mut u32) -> HRESULT;
    fn OnTxInPlaceActivate(&self, client: *const RECT) -> HRESULT;
    fn OnTxInPlaceDeactivate(&self) -> HRESULT;
    fn OnTxUIActivate(&self) -> HRESULT;
    fn OnTxUIDeactivate(&self) -> HRESULT;
    fn TxGetText(&self, t: *mut BSTR) -> HRESULT;
    fn TxSetText(&self, t: *const u16) -> HRESULT;
    fn TxGetCurTargetX(&self, x: *mut i32) -> HRESULT;
    fn TxGetBaseLinePos(&self, y: *mut i32) -> HRESULT;
    fn TxGetNaturalSize(&self, aspect: u32, dc: HDC, target: HDC, d: *mut c_void, mode: u32, extent: *const SIZE, w: *mut i32, h: *mut i32) -> HRESULT;
    fn TxGetDropTarget(&self, t: *mut *mut c_void) -> HRESULT;
    fn OnTxPropertyBitsChange(&self, mask: u32, bits: u32) -> HRESULT;
    fn TxGetCachedSize(&self, w: *mut u32, h: *mut u32) -> HRESULT;
}
#[interface("8d33f741-cf58-11ce-a89d-00aa006cadc5")]
unsafe trait IServices2: IServices {
    fn TxGetNaturalSize2(&self, aspect: u32, dc: HDC, target: HDC, d: *mut c_void, mode: u32, extent: *const SIZE, w: *mut i32, h: *mut i32, ascent: *mut i32) -> HRESULT;
    fn TxDrawD2D(&self, to: *mut c_void, bounds: *const RECT, update: *const RECT, view: i32) -> HRESULT;
}

const EM_SETSEL: u32 = 0xB1;
#[cfg(test)]
const EM_GETSEL: u32 = 0xB0;

/// How many of the screen's points the editor counts to a point of its own: what the screen was set to when the person signed in, whatever it is now and whatever this screen has.
/// It measures by that and draws without it, so its text is made that much smaller and drawn that much larger.
fn own_scale() -> f32 { let n = unsafe { let dc = GetDC(None); let n = GetDeviceCaps(Some(dc), LOGPIXELSY); ReleaseDC(None, dc); n }; if n > 0 { n as f32 / 96.0 } else { 1.0 } }

/// What the editor asks for and says. Everything is counted in the screen's own points, from the field's corner.
struct Host { hwnd: Cell<HWND>, size: Cell<(i32, i32)>, /** Where its corner is on the screen. */ corner: Cell<(i32, i32)>, chars: RefCell<CHARFORMATW>, paras: PARAFORMAT, bits: Cell<u32>, caret: Cell<(i32, i32, i32, i32)>, has_caret: Cell<bool>, inks: Cell<[u32; 4]>, is_new: Cell<bool>, is_other: Cell<bool>, timers: RefCell<Vec<(u32, u32, std::time::Instant)>> }
#[implement(IHost2, Agile = false)]
struct HostCom(Rc<Host>);
// SAFETY: the editor is made, used and let go of on the drawing thread alone, and calls its host only from within those calls. It is not agile, so nothing takes it to another thread.
unsafe impl Send for HostCom {}
unsafe impl Sync for HostCom {}
fn colour(c: Rgba) -> u32 { (c.0 >> 16 & 255) | c.0 & 0xFF00 | (c.0 & 255) << 16 }

// SAFETY, of what the editor asks for: every pointer is one it has just given us, and is looked at before it is written to.
macro_rules! give { ($p:expr, $v:expr) => { if $p.is_null() { E_POINTER } else { unsafe { *$p = $v }; S_OK } }; }
impl IHost_Impl for HostCom_Impl {
    unsafe fn TxGetDC(&self) -> HDC { unsafe { GetDC(Some(self.0.hwnd.get()).filter(|h| !h.is_invalid())) } }
    unsafe fn TxReleaseDC(&self, dc: HDC) -> i32 { unsafe { ReleaseDC(Some(self.0.hwnd.get()).filter(|h| !h.is_invalid()), dc) } }
    unsafe fn TxShowScrollBar(&self, _: i32, _: BOOL) -> BOOL { true.into() }
    unsafe fn TxEnableScrollBar(&self, _: i32, _: i32) -> BOOL { true.into() }
    unsafe fn TxSetScrollRange(&self, _: i32, _: i32, _: i32, _: BOOL) -> BOOL { true.into() }
    unsafe fn TxSetScrollPos(&self, _: i32, _: i32, _: BOOL) -> BOOL { self.0.is_new.set(true); true.into() }
    unsafe fn TxInvalidateRect(&self, _: *const RECT, _: BOOL) { self.0.is_new.set(true); }
    unsafe fn TxViewChange(&self, _: BOOL) { self.0.is_new.set(true); }
    unsafe fn TxCreateCaret(&self, _: HBITMAP, w: i32, h: i32) -> BOOL { let c = self.0.caret.get(); self.0.caret.set((c.0, c.1, w, h)); true.into() }
    unsafe fn TxShowCaret(&self, show: BOOL) -> BOOL { self.0.has_caret.set(show.as_bool()); self.0.is_new.set(true); true.into() }
    unsafe fn TxSetCaretPos(&self, x: i32, y: i32) -> BOOL { let c = self.0.caret.get(); self.0.caret.set((x, y, c.2, c.3)); self.0.is_new.set(true); true.into() }
    unsafe fn TxSetTimer(&self, id: u32, ms: u32) -> BOOL { let mut t = self.0.timers.borrow_mut(); t.retain(|t| t.0 != id); t.push((id, ms, std::time::Instant::now())); true.into() }
    unsafe fn TxKillTimer(&self, id: u32) { self.0.timers.borrow_mut().retain(|t| t.0 != id); }
    unsafe fn TxScrollWindowEx(&self, _: i32, _: i32, _: *const RECT, _: *const RECT, _: HRGN, _: *mut RECT, _: u32) { self.0.is_new.set(true); }
    unsafe fn TxSetCapture(&self, on: BOOL) { let _ = on; }
    unsafe fn TxSetFocus(&self) {}
    unsafe fn TxSetCursor(&self, _: HCURSOR, _: BOOL) {}
    unsafe fn TxScreenToClient(&self, p: *mut POINT) -> BOOL { let (x, y) = self.0.corner.get(); if let Some(p) = unsafe { p.as_mut() } { p.x -= x; p.y -= y; } true.into() }
    unsafe fn TxClientToScreen(&self, p: *mut POINT) -> BOOL { let (x, y) = self.0.corner.get(); if let Some(p) = unsafe { p.as_mut() } { p.x += x; p.y += y; } true.into() }
    unsafe fn TxActivate(&self, old: *mut i32) -> HRESULT { give!(old, 0) }
    unsafe fn TxDeactivate(&self, _: i32) -> HRESULT { S_OK }
    unsafe fn TxGetClientRect(&self, r: *mut RECT) -> HRESULT { let (w, h) = self.0.size.get(); give!(r, RECT { left: 0, top: 0, right: w, bottom: h }) }
    unsafe fn TxGetViewInset(&self, r: *mut RECT) -> HRESULT { give!(r, RECT::default()) }
    unsafe fn TxGetCharFormat(&self, f: *mut *const CHARFORMATW) -> HRESULT { give!(f, self.0.chars.as_ptr()) }
    unsafe fn TxGetParaFormat(&self, f: *mut *const PARAFORMAT) -> HRESULT { give!(f, &self.0.paras) }
    unsafe fn TxGetSysColor(&self, i: i32) -> u32 { let [text, back, mark, on_mark] = self.0.inks.get(); match SYS_COLOR_INDEX(i) { COLOR_WINDOWTEXT => text, COLOR_WINDOW => back, COLOR_HIGHLIGHT => mark, COLOR_HIGHLIGHTTEXT => on_mark, i => unsafe { GetSysColor(i) } } }
    unsafe fn TxGetBackStyle(&self, s: *mut i32) -> HRESULT { give!(s, 0) }
    unsafe fn TxGetMaxLength(&self, n: *mut u32) -> HRESULT { give!(n, 20_000) }
    unsafe fn TxGetScrollBars(&self, b: *mut u32) -> HRESULT { give!(b, if self.0.bits.get() & TXTBIT_MULTILINE != 0 { WS_VSCROLL.0 | ES_AUTOVSCROLL as u32 } else { ES_AUTOHSCROLL as u32 }) }
    unsafe fn TxGetPasswordChar(&self, c: *mut u16) -> HRESULT { let _ = give!(c, b'*' as u16); S_FALSE }
    unsafe fn TxGetAcceleratorPos(&self, n: *mut i32) -> HRESULT { give!(n, -1) }
    unsafe fn TxGetExtent(&self, _: *mut SIZE) -> HRESULT { E_NOTIMPL }
    unsafe fn OnTxCharFormatChange(&self, _: *const c_void) -> HRESULT { S_OK }
    unsafe fn OnTxParaFormatChange(&self, _: *const c_void) -> HRESULT { S_OK }
    unsafe fn TxGetPropertyBits(&self, mask: u32, bits: *mut u32) -> HRESULT { give!(bits, self.0.bits.get() & mask) }
    unsafe fn TxNotify(&self, what: u32, _: *mut c_void) -> HRESULT { if what == EN_CHANGE { self.0.is_other.set(true); } self.0.is_new.set(true); S_OK }
    unsafe fn TxImmGetContext(&self) -> HIMC { unsafe { ImmGetContext(self.0.hwnd.get()) } }
    unsafe fn TxImmReleaseContext(&self, c: HIMC) { let _ = unsafe { ImmReleaseContext(self.0.hwnd.get(), c) }; }
    unsafe fn TxGetSelectionBarWidth(&self, n: *mut i32) -> HRESULT { give!(n, 0) }
}
impl IHost2_Impl for HostCom_Impl {
    unsafe fn TxIsDoubleClickPending(&self) -> BOOL { false.into() }
    unsafe fn TxGetWindow(&self, h: *mut HWND) -> HRESULT { give!(h, self.0.hwnd.get()) }
    unsafe fn TxSetForegroundWindow(&self) -> HRESULT { S_OK }
    unsafe fn TxGetPalette(&self) -> HPALETTE { HPALETTE::default() }
    unsafe fn TxGetEastAsianFlags(&self, f: *mut i32) -> HRESULT { give!(f, 0) }
    unsafe fn TxSetCursor2(&self, _: HCURSOR, _: BOOL) -> HCURSOR { HCURSOR::default() }
    unsafe fn TxFreeTextServicesNotification(&self) {}
    unsafe fn TxGetEditStyle(&self, _: u32, _: *mut u32) -> HRESULT { E_NOTIMPL }
    unsafe fn TxGetWindowStyles(&self, a: *mut u32, b: *mut u32) -> HRESULT { let _ = give!(a, 0); give!(b, 0) }
    unsafe fn TxShowDropCaret(&self, _: BOOL, _: HDC, _: *const RECT) -> HRESULT { S_OK }
    unsafe fn TxDestroyCaret(&self) -> HRESULT { self.0.has_caret.set(false); S_OK }
    unsafe fn TxGetHorzExtent(&self, _: *mut i32) -> HRESULT { S_FALSE }
}

// What the editor is given to go on looking at (`chars`, `paras`) lies in the `Host`. `_com` holds that too and goes after `services`, so it is there for as long as the editor is.
pub struct Field { host: Rc<Host>, services: IServices2, _com: IHost2, pub hint: String, scale: f32, pub has_focus: bool, blink: std::time::Instant, /** The caret was there when it was last drawn. */ was_lit: Cell<bool> }

impl Field {
    pub fn new(hwnd: HWND, hint: &str, value: &str, is_long: bool, scale: f32, look: &Look) -> Option<Field> {
        // SAFETY, of the three calls that make it: `Create` is what TextServ.h says CreateTextServices is, the library is never let go of, and what it makes comes with a count for us,
        // which `from_raw` takes over.
        let dll = unsafe { LoadLibraryExW(w!("msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        type Create = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        let create: Create = unsafe { std::mem::transmute(GetProcAddress(dll, s!("CreateTextServices"))?) };
        let paras = PARAFORMAT { cbSize: size_of::<PARAFORMAT>() as u32, dwMask: PFM_ALIGNMENT, wAlignment: if look.is_rtl { PFA_RIGHT } else { PFA_LEFT }, ..Default::default() };
        let host = Rc::new(Host { hwnd: Cell::new(hwnd), size: Cell::new((100, 20)), corner: Cell::default(), chars: RefCell::default(), paras, bits: Cell::new(TXTBIT_D2DDWRITE | TXTBIT_D2DSUBPIXELLINES | TXTBIT_DISABLEDRAG | if is_long { TXTBIT_MULTILINE | TXTBIT_WORDWRAP } else { 0 }), caret: Cell::default(), has_caret: Cell::default(), inks: Cell::default(), is_new: Cell::new(true), is_other: Cell::default(), timers: RefCell::default() });
        let com: IHost2 = HostCom(host.clone()).into();
        let mut made = std::ptr::null_mut();
        unsafe { create(std::ptr::null_mut(), com.as_raw(), &mut made) }.ok().ok()?;
        if made.is_null() { return None; }
        let services: IServices2 = unsafe { IUnknown::from_raw(made) }.cast().ok()?;
        let mut f = Field { host, services, _com: com, hint: hint.into(), scale, has_focus: false, blink: std::time::Instant::now(), was_lit: Cell::new(false) };
        f.dress(scale, look);
        f.send(EM_SETTEXTMODE, TM_PLAINTEXT.0 as usize, 0);
        f.send(EM_SETLANGOPTIONS, 0, (IMF_AUTOFONT | IMF_DUALFONT | IMF_UIFONTS) as isize);
        f.send(EM_SETEVENTMASK, 0, ENM_CHANGE as isize);
        // Whatever is pasted by mistake, it stays a sentence somebody wrote.
        f.send(EM_EXLIMITTEXT, 0, 8000);
        f.set(value);
        unsafe { let _ = f.services.OnTxInPlaceActivate(std::ptr::null()); }
        f.host.is_other.set(false);
        Some(f)
    }
    // SAFETY: what `lp` is goes by `msg`: a number, or in `dress` the address of something that lives until the call is over.
    pub fn send(&self, msg: u32, wp: usize, lp: isize) -> Option<isize> { let mut out = LRESULT(0); let r = unsafe { self.services.TxSendMessage(msg, WPARAM(wp), LPARAM(lp), &mut out) }; (r == S_OK).then_some(out.0) }
    /// Colours and the size of the text, again whenever they change.
    pub fn dress(&mut self, scale: f32, look: &Look) {
        self.scale = scale;
        let mut c = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_FACE | CFM_SIZE | CFM_COLOR | CFM_BOLD | CFM_CHARSET, yHeight: (14.0 * look.text * scale * 15.0 / own_scale()).round() as i32, crTextColor: COLORREF(colour(look.of(Ink::Text))), bCharSet: DEFAULT_CHARSET, ..Default::default() };
        for (to, from) in c.szFaceName.iter_mut().zip("Segoe UI Variable Text".encode_utf16()) { *to = from; }
        // It draws on glass, so its colours are the plain ones of what is behind.
        self.host.inks.set([Ink::Text, Ink::Menu, Ink::Leaf, Ink::OnLeaf].map(|i| colour(look.of(i))));
        *self.host.chars.borrow_mut() = c;
        unsafe { let _ = self.services.OnTxPropertyBitsChange(TXTBIT_CHARFORMATCHANGE, TXTBIT_CHARFORMATCHANGE); }
        self.send(EM_SETCHARFORMAT, SCF_ALL as usize, &c as *const _ as isize);
        self.host.is_new.set(true);
    }
    pub fn text(&self) -> String { let mut b = BSTR::new(); let _ = unsafe { self.services.TxGetText(&mut b) }; String::from_utf16_lossy(&b).replace("\r\n", "\n").replace('\r', "\n") }
    pub fn is_empty(&self) -> bool { self.send(WM_GETTEXTLENGTH, 0, 0).unwrap_or(0) == 0 }
    /// Another text, with the caret at its end.
    // SAFETY: the text ends with a zero, and is copied.
    pub fn set(&self, t: &str) { let t = wf_base::text::wide(&t.replace("\r\n", "\r").replace('\n', "\r")); let _ = unsafe { self.services.TxSetText(t.as_ptr()) }; self.send(EM_SETSEL, 0x7FFF_FFFF, 0x7FFF_FFFF); }
    pub fn mark_all(&self) { self.send(EM_SETSEL, 0, -1); }
    /// True when it has to be drawn again.
    pub fn is_new(&self) -> bool { self.host.is_new.get() }
    /// True once after its text has changed.
    pub fn is_other(&self) -> bool { self.host.is_other.take() }
    pub fn place(&self, x: i32, y: i32) { self.host.corner.set((x, y)); }
    pub fn focus(&mut self, on: bool) {
        if self.has_focus == on { return; }
        self.has_focus = on;
        self.blink = std::time::Instant::now();
        unsafe { let _ = if on { self.services.OnTxUIActivate() } else { self.services.OnTxUIDeactivate() }; }
        self.send(if on { WM_SETFOCUS } else { WM_KILLFOCUS }, 0, 0);
        self.host.is_new.set(true);
    }
    fn wide_as(&self, width: f32) -> i32 { (width * self.scale).round().max(8.0) as i32 }
    fn sized(&self, w: i32, h: i32) { if self.host.size.get() != (w, h) { self.host.size.set((w, h)); unsafe { let _ = self.services.OnTxPropertyBitsChange(TXTBIT_CLIENTRECTCHANGE, TXTBIT_CLIENTRECTCHANGE); } } }
    pub fn height(&self, width: f32) -> f32 {
        let w = self.wide_as(width);
        self.sized(w, self.host.size.get().1);
        let (mut nw, mut nh, mut up) = (w, 1, 0);
        // The room it is asked to fit in, in hundredths of a millimetre; it is not looked at in this mode.
        let extent = SIZE { cx: 1, cy: 1 };
        let ok = unsafe { let dc = GetDC(None); let r = self.services.TxGetNaturalSize2(1, dc, HDC::default(), std::ptr::null_mut(), TXTNS_FITTOCONTENT2.0 as u32, &extent, &mut nw, &mut nh, &mut up); ReleaseDC(None, dc); r };
        if ok.is_err() { return 20.0; }
        (nh as f32 / self.scale).ceil()
    }
    /// The next moment the caret or the editor itself wants to be looked at.
    pub fn next(&self) -> Option<std::time::Instant> {
        let mut t: Option<std::time::Instant> = self.host.timers.borrow().iter().map(|(_, ms, from)| *from + std::time::Duration::from_millis(*ms as u64)).min();
        if self.has_focus && self.blinks() > 0 { let n = self.blink.elapsed().as_millis() as u64 / self.blinks() + 1; let c = self.blink + std::time::Duration::from_millis(n * self.blinks()); t = Some(t.map_or(c, |t| t.min(c))); }
        t
    }
    fn blinks(&self) -> u64 { match unsafe { GetCaretBlinkTime() } { 0 | u32::MAX => 0, n => n as u64 } }
    fn is_lit(&self) -> bool { self.has_focus && (self.blinks() == 0 || (self.blink.elapsed().as_millis() as u64 / self.blinks()).is_multiple_of(2)) }
    /// The editor's own clocks, and the caret that comes and goes.
    pub fn tick(&self) {
        let now = std::time::Instant::now();
        let due: Vec<u32> = self.host.timers.borrow_mut().iter_mut().filter(|t| t.2 + std::time::Duration::from_millis(t.1 as u64) <= now).map(|t| { t.2 = now; t.0 }).collect();
        for id in due { self.send(WM_TIMER, id as usize, 0); }
        let lit = self.is_lit();
        if lit != self.was_lit.replace(lit) { self.host.is_new.set(true); }
    }
    /// Whoever types wants to see where: the caret stands still for a moment.
    pub fn touched(&mut self) { self.blink = std::time::Instant::now(); }
    pub fn draw(&self, p: &Pen, at: R) {
        let (w, h) = (self.wide_as(at.w), (at.h * self.scale).round() as i32);
        self.sized(w, h);
        if !self.hint.is_empty() && self.is_empty() && let Some(s) = p.g.set(&crate::gfx::Words { text: self.hint.clone(), size: 14.0 * p.look.text, line: at.h.min(20.0 * p.look.text), most: 1, ..Default::default() }, at.w, p.look) { p.text(&s, at.x, at.y, p.look.of(Ink::Faint)); }
        unsafe {
            // SAFETY: the editor wants an ID2D1RenderTarget. A device context begins with one, at the same address, and is lent for as long as the call takes.
            let mut old = Matrix3x2::default();
            p.dc.GetTransform(&mut old);
            let (x, y) = ((at.x * old.m11 + old.m31).round(), (at.y * old.m22 + old.m32).round());
            let own = own_scale();
            p.dc.SetTransform(&Matrix3x2 { m11: own, m12: 0.0, m21: 0.0, m22: own, m31: x, m32: y });
            let all = RECT { left: 0, top: 0, right: w, bottom: h };
            let _ = self.services.TxDrawD2D(p.dc.as_raw(), &all, std::ptr::null(), 0);
            p.dc.SetTransform(&Matrix3x2::translation(x, y));
            self.was_lit.set(self.is_lit());
            if self.was_lit.get() { let c = self.caret(h); p.fill(R::new(c.x, c.y, (1.5 * self.scale).round().max(1.0), c.h), 0.0, p.look.of(Ink::Text)); }
            p.dc.SetTransform(&old);
        }
        self.settle();
    }
    /// The picture is made. The editor says that something is new while it draws, and one that is scrolled out of sight is never drawn at all: believed, they would have the window drawn
    /// without end.
    pub fn settle(&self) { self.host.is_new.set(false); }
    fn caret(&self, h: i32) -> R { let (x, y, _, ch) = self.host.caret.get(); let ch = if ch > 0 { ch } else { h }; R::new(x as f32, y as f32, 1.0, ch as f32) }
}
impl Drop for Field { fn drop(&mut self) { self.focus(false); unsafe { let _ = self.services.OnTxInPlaceDeactivate(); } } }

/// The editor keeps what it has measured for the whole program, and a program has one way of being seen. In the tests there are two, so they take turns.
#[cfg(test)]
pub static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(test)]
mod tests {
    use super::*;
    /// The numbers from the header are the ones Windows answers to.
    #[test]
    fn writes_without_a_window() {
        let _one = ONE.lock();
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let look = Look::plain(true);
        let mut f = Field::new(HWND::default(), "Write", "", true, 1.0, &look).expect("the editor");
        assert!(f.is_empty());
        f.focus(true);
        for c in "Hello åäö".encode_utf16() { f.send(WM_CHAR, c as usize, 0); }
        assert_eq!(f.text(), "Hello åäö");
        assert!(f.is_other() && !f.is_other());
        let one = f.height(400.0);
        f.set("one\ntwo\nthree");
        assert_eq!(f.text(), "one\ntwo\nthree");
        let three = f.height(400.0);
        eprintln!("one {one} three {three} caret {:?}", f.host.caret.get());
        assert!((16.0..=24.0).contains(&one) && three > one * 2.5, "{one} {three}");
        f.send(WM_UNDO, 0, 0);
        let g = crate::gfx::Gfx::new(true).unwrap();
        crate::still::sheet(&g, "field", 420.0, 90.0, 1.0, |dc| { let p = Pen { g: &g, dc, look: &look }; p.fill(R::new(0.0, 0.0, 420.0, 90.0), 0.0, look.of(Ink::Ground)); f.set("Skriv till mötet i morgon\nand on"); f.draw(&p, R::new(10.0, 10.0, 400.0, 60.0)); });
    }

    /// What the screen was set to at sign-in is not seen: one line is as high, and a press lands on the same letter.
    #[test]
    fn whatever_windows_was_set_to() {
        use windows::Win32::UI::HiDpi::*;
        let _one = ONE.lock();
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (look, g) = (Look::plain(false), crate::gfx::Gfx::new(true).unwrap());
        let mut all = Vec::new();
        // Seen as an old program Windows always says 96; seen as ours it says what this PC has, so the two differ wherever that is not 100%.
        for aware in [DPI_AWARENESS_CONTEXT_UNAWARE, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2] {
            let was = unsafe { SetThreadDpiAwarenessContext(aware) };
            for scale in [1.0f32, 1.5, 2.0] {
                let mut f = Field::new(HWND::default(), "", "", true, scale, &look).expect("the editor");
                f.focus(true);
                let h = f.height(300.0);
                assert!((17.0..=21.0).contains(&h), "{h} at {scale}");
                f.set("Remind me to call the dentist tomorrow at nine, and write down what they say about the appointment");
                let three = f.height(300.0);
                let name = format!("field-{}-{scale}", own_scale());
                f.send(EM_SETSEL, 7, 14);
                crate::still::sheet(&g, &name, 320.0, 80.0, scale, |dc| { let p = Pen { g: &g, dc, look: &look }; p.fill(R::new(0.0, 0.0, 320.0, 80.0), 0.0, look.of(Ink::Ground)); f.draw(&p, R::new(10.0, 10.0, 300.0, three)); });
                let at = ((8.0 * scale) as isize) << 16 | (80.0 * scale) as isize;
                f.send(WM_LBUTTONDOWN, 1, at);
                f.send(WM_LBUTTONUP, 0, at);
                let (mut from, mut to) = (0u32, 0u32);
                f.send(EM_GETSEL, &mut from as *mut _ as usize, &mut to as *mut _ as isize);
                let caret = f.host.caret.get();
                all.push((scale as i32, (h, three, from, to, (caret.3 as f32 / scale).round() as i32)));
            }
            unsafe { SetThreadDpiAwarenessContext(was) };
        }
        let (old, own) = all.split_at(3);
        assert_eq!(old, own);
        assert!(all.iter().all(|a| a.1.2 == all[0].1.2 && a.1.2 > 5), "{all:?}");
    }
    /// Open, and nobody at it: then there is nothing to do. With the keyboard in it, only the caret comes and goes.
    #[test]
    fn what_is_drawn_is_left_alone() {
        let _one = ONE.lock();
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (look, g) = (Look::plain(false), crate::gfx::Gfx::new(true).unwrap());
        for (focus, value, is_long) in [(false, "", false), (false, "hey windfall", false), (false, "one\ntwo", true), (true, "hey windfall", false), (true, "", true)] {
            let mut f = Field::new(HWND::default(), "Find", value, is_long, 1.5, &look).expect("the editor");
            f.focus(focus);
            for turn in 0..3 {
                let h = f.height(250.0);
                crate::still::sheet(&g, "alone", 320.0, 80.0, 1.5, |dc| f.draw(&Pen { g: &g, dc, look: &look }, R::new(10.0, 10.0, 250.0, h)));
                f.touched();
                f.tick();
                assert!(!f.is_new(), "{value:?} with the keyboard: {focus}, turn {turn}");
            }
            f.send(WM_CHAR, 'x' as usize, 0);
            assert!(f.is_new());
        }
    }
}
