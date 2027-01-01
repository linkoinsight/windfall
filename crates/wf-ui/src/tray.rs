//! The leaf in the taskbar.
use crate::gfx::{Pen, R};
use crate::look::{Ink, Look, Rgba};
use crate::mark;
use crate::run::Env;
use crate::win;
use std::ffi::c_void;
use wf_base::shape::Rect;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

// SAFETY, where nothing else is said: what the taskbar reads is ours and says how large it is. For what draws, it is as in gfx.rs.

pub struct Tray { hwnd: HWND, tip: String, icon: HICON, is_there: bool }
impl Tray {
    pub fn new(hwnd: HWND) -> Tray { Tray { hwnd, tip: String::new(), icon: HICON::default(), is_there: false } }
    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_MESSAGE | NIF_TIP | NIF_ICON | NIF_SHOWTIP, uCallbackMessage: win::TRAY, hIcon: self.icon, ..Default::default() };
        // A sign is one or two units: what does not fit goes whole.
        let mut n = 0;
        for c in self.tip.chars() { let mut b = [0; 2]; let u = c.encode_utf16(&mut b); if n + u.len() > d.szTip.len() - 1 { break; } for v in u.iter() { if let Some(t) = d.szTip.get_mut(n) { *t = *v; } n += 1; } }
        d
    }
    pub fn show(&mut self, env: &Env, tip: &str) { self.tip = tip.into(); self.renew(env, false); }
    /// Drawn anew: another tip, another colour of the taskbar, another scale. `is_gone`: the taskbar has been started again and knows nothing.
    pub fn renew(&mut self, env: &Env, is_gone: bool) {
        if self.tip.is_empty() { return; }
        let old = std::mem::replace(&mut self.icon, leaf(env, unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64), Some(env.look.is_bar_dark)));
        let mut d = self.data();
        unsafe {
            if is_gone || !self.is_there || !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
                self.is_there = Shell_NotifyIconW(NIM_ADD, &d).as_bool();
                d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
            }
            if !old.is_invalid() { let _ = DestroyIcon(old); }
        }
    }
    /// The taskbar was not there yet when we asked.
    pub fn is_missing(&self) -> bool { !self.tip.is_empty() && !self.is_there }
    pub fn hide(&mut self) {
        if std::mem::take(&mut self.is_there) { let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) }; }
        self.tip.clear();
        let old = std::mem::take(&mut self.icon);
        if !old.is_invalid() { let _ = unsafe { DestroyIcon(old) }; }
    }
    pub fn at(&self) -> Option<Rect> { let i = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }; unsafe { Shell_NotifyIconGetRect(&i) }.ok().map(win::rect) }
}

/// The leaf as an icon. `on_bar`: for the taskbar, dark or light; else as it is on the program.
pub fn leaf(env: &Env, px: i32, on_bar: Option<bool>) -> HICON {
    let px = px.clamp(16, 256);
    let made: Result<HICON> = (|| unsafe {
        let g = &env.stage.g;
        let size = D2D_SIZE_U { width: px as u32, height: px as u32 };
        let of = |o: D2D1_BITMAP_OPTIONS| D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: o, ..Default::default() };
        let dc = g.device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let to = dc.CreateBitmap(size, None, 0, &of(D2D1_BITMAP_OPTIONS_TARGET))?;
        let back = dc.CreateBitmap(size, None, 0, &of(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
        dc.SetTarget(&to);
        dc.BeginDraw();
        dc.Clear(None);
        let look = Look::plain(on_bar.unwrap_or(true));
        let p = Pen { g, dc: &dc, look: &look };
        // A little larger than its grid, so that it fills its place as other icons do.
        let f = px as f32 / 24.0;
        let r = R::new(-1.6 * f, -1.8 * f, 27.4 * f, 27.4 * f);
        match on_bar {
            None => mark::icon(&p, r),
            Some(is_dark) => { let c = look.of(Ink::Leaf); p.shape(mark::BLADE, r, c, None); p.shape(mark::STEM, r, c, Some(2.4)); p.shape(mark::VEIN, r, Rgba(if is_dark { 0xFF14351F } else { 0xFFFFFFFF }), Some(1.7)); }
        }
        dc.EndDraw(None, None)?;
        dc.SetTarget(None);
        back.CopyFromBitmap(None, &to, None)?;
        let m = back.Map(D2D1_MAP_OPTIONS_READ)?;
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px, biHeight: -px, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let colours = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0);
        if colours.is_ok() && !bits.is_null() {
            let wide = px as usize * 4;
            for y in 0..px as usize {
                // SAFETY: both hold px rows of px points of 4 bytes; the one that is read has its own length of a row.
                let (from, to) = (std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), wide), std::slice::from_raw_parts_mut((bits as *mut u8).add(y * wide), wide));
                for (o, i) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) { full(o, i); }
            }
        }
        let _ = back.Unmap();
        let colours = colours?;
        let mask = CreateBitmap(px, px, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: colours, ..Default::default() });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(colours.into());
        icon
    })();
    made.unwrap_or_default()
}
/// An icon wants its colours as they are, not dimmed by how much is seen through them.
fn full(to: &mut [u8], from: &[u8]) {
    let Some(a) = from.get(3).copied() else { return };
    for (i, (o, v)) in to.iter_mut().zip(from).enumerate() { *o = if i == 3 { a } else if a == 0 { 0 } else { (*v as u32 * 255 / a as u32).min(255) as u8 }; }
}
