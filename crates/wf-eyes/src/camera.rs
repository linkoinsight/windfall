//! Pictures of a window as Windows itself puts them together, also when something lies over it, from a session that is kept open for a while:
//! the first one takes some tens of milliseconds, those after it next to nothing. The same session tells that something in the window looks
//! different, which is how changes are seen in programs that tell nothing.
use crate::ask::{Event, lock};
use crate::canvas::Canvas;
use crate::{Rect, WinId, win};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::WaitForMultipleObjects;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Interface, Result};

/// So long is a session kept that nobody uses. A film in the window would cost for all of that time.
const KEPT: Duration = Duration::from_secs(20);
const SESSIONS: usize = 2;

/// Something in the window looked different from then on.
#[derive(Clone, Copy)]
pub(crate) struct Glimpse { pub at: Instant, pub place: Rect }

struct Gpu { device: ID3D11Device, context: ID3D11DeviceContext, winrt: IDirect3DDevice }
/// What the frames are put into. Windows' own threads do that.
#[derive(Default)]
struct Film { frame: Option<Direct3D11CaptureFrame>, glimpses: Vec<Glimpse>, used: Option<Instant>, count: u64, tells: bool, waiting: Vec<Weak<Event>> }
struct Camera { window: WinId, pool: Direct3D11CaptureFramePool, session: GraphicsCaptureSession, film: Arc<Mutex<Film>>, arrived: Arc<Event>, size: SizeInt32, kept: Option<(ID3D11Texture2D, u32, u32)> }
// SAFETY: everything in it may be used from any thread; the context is only used while the lock on all of them is held.
unsafe impl Send for Gpu {}
unsafe impl Send for Film {}
unsafe impl Send for Camera {}
impl Drop for Camera { fn drop(&mut self) { let _ = self.session.Close(); let _ = self.pool.Close(); lock(&self.film).frame = None; } }

#[derive(Default)]
pub(crate) struct Cameras { gpu: Option<Gpu>, open: Vec<Camera> }

fn gpu() -> Result<Gpu> {
    let make = |kind: D3D_DRIVER_TYPE| -> Result<Gpu> {
        let (mut device, mut context) = (None, None);
        unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)) }?;
        let (device, context) = (device.ok_or_else(windows::core::Error::empty)?, context.ok_or_else(windows::core::Error::empty)?);
        // Windows puts its frames in from threads of its own.
        if let Ok(m) = context.cast::<ID3D11Multithread>() { let _ = unsafe { m.SetMultithreadProtected(true) }; }
        let winrt = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>()?) }?.cast()?;
        Ok(Gpu { device, context, winrt })
    };
    make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))
}

fn open(gpu: &Gpu, window: WinId) -> Result<Camera> {
    let item: GraphicsCaptureItem = unsafe { windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(win::hwnd(window)) }?;
    let size = item.Size()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&gpu.winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    // Without this there would be a yellow frame round the window on the screen. Then rather no session.
    session.SetIsBorderRequired(false)?;
    let film = Arc::new(Mutex::new(Film { used: Some(Instant::now()), tells: session.SetDirtyRegionMode(GraphicsCaptureDirtyRegionMode::ReportOnly).is_ok(), ..Default::default() }));
    let arrived = Arc::new(Event::new());
    let (to, bell) = (Arc::downgrade(&film), arrived.clone());
    let closes = session.clone();
    pool.FrameArrived(&TypedEventHandler::new(move |pool: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
        let (Some(pool), Some(to)) = (pool.as_ref(), to.upgrade()) else { return Ok(()) };
        let mut f = lock(&to);
        if f.used.is_none_or(|u| u.elapsed() > KEPT) { f.used = None; f.frame = None; let _ = closes.Close(); return Ok(()); }
        // Only the newest is held. The one before it goes back, or there would soon be no more.
        while let Ok(new) = pool.TryGetNextFrame() {
            let at = Instant::now();
            let size = new.ContentSize().unwrap_or_default();
            let all = Rect::new(0, 0, size.Width, size.Height);
            let places: Vec<Rect> = if f.tells { new.DirtyRegions().map(|r| r.into_iter().map(|r| Rect::new(r.X, r.Y, r.Width, r.Height)).collect()).unwrap_or_default() } else { vec![all] };
            // The first one is all new, and nothing has happened.
            if f.count > 0 { let room = 400usize.saturating_sub(f.glimpses.len()); f.glimpses.extend(places.into_iter().take(room).map(|place| Glimpse { at, place })); }
            f.count += 1;
            if let Some(old) = f.frame.replace(new) { let _ = old.Close(); }
        }
        f.waiting.retain(|w| w.upgrade().map(|e| e.set()).is_some());
        bell.set();
        Ok(())
    }))?;
    session.StartCapture()?;
    Ok(Camera { window, pool, session, film, arrived, size, kept: None })
}

impl Cameras {
    fn camera(&mut self, window: WinId) -> Result<usize> {
        self.open.retain(|c| lock(&c.film).used.is_some_and(|u| u.elapsed() < KEPT) && win::is_window(win::hwnd(c.window)));
        if let Some(i) = self.open.iter().position(|c| c.window == window) { lock(&self.open[i].film).used = Some(Instant::now()); return Ok(i); }
        if self.gpu.as_ref().is_some_and(|g| unsafe { g.device.GetDeviceRemovedReason() }.is_err()) { self.gpu = None; self.open.clear(); }
        if self.gpu.is_none() { self.gpu = Some(gpu()?); }
        let new = open(self.gpu.as_ref().ok_or_else(windows::core::Error::empty)?, window)?;
        if self.open.len() >= SESSIONS { let oldest = (0..self.open.len()).min_by_key(|i| lock(&self.open[*i].film).used).unwrap_or(0); self.open.remove(oldest); }
        self.open.push(new);
        Ok(self.open.len() - 1)
    }
    /// Opens a session, so that it is there when a picture or a change is asked for.
    pub fn get_ready(&mut self, window: WinId) { let _ = self.camera(window); }
    /// Whether there is one, which is then kept for a while longer.
    pub fn keep(&mut self, window: WinId) -> bool { self.open.iter().find(|c| c.window == window).is_some_and(|c| { let mut f = lock(&c.film); f.used = f.used.map(|_| Instant::now()); f.used.is_some() }) }
    /// Has `bell` rung whenever the window looks different. False when nobody films it.
    pub fn listen(&self, window: WinId, bell: &Arc<Event>) -> bool { self.open.iter().find(|c| c.window == window).map(|c| { let mut f = lock(&c.film); if f.used.is_some() { f.used = Some(Instant::now()); f.waiting.push(Arc::downgrade(bell)); } f.used.is_some() }).unwrap_or(false) }
    /// What looked different after that moment.
    pub fn glimpses(&self, window: WinId, after: Instant) -> Vec<Glimpse> {
        let Some(c) = self.open.iter().find(|c| c.window == window) else { return Vec::new() };
        let mut f = lock(&c.film);
        f.used = f.used.map(|_| Instant::now());
        let now = Instant::now();
        f.glimpses.retain(|g| now.duration_since(g.at) < Duration::from_secs(10));
        f.glimpses.iter().filter(|g| g.at > after).copied().collect()
    }
    pub fn size(&self, window: WinId) -> Option<(i32, i32)> { self.open.iter().find(|c| c.window == window).map(|c| (c.size.Width, c.size.Height)) }

    /// How the window looks now.
    pub fn picture(&mut self, window: WinId, most: Duration, stop: &Stop) -> Result<Canvas> {
        let i = self.camera(window)?;
        let until = Instant::now() + most;
        let none = || windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL);
        let Cameras { gpu, open } = self;
        let (Some(c), Some(gpu)) = (open.get_mut(i), gpu.as_ref()) else { return Err(none()) };
        loop {
            // It has grown or shrunk: the frames have the old size until that is said.
            let is = { let f = lock(&c.film); f.frame.as_ref().and_then(|f| f.ContentSize().ok()) };
            match is {
                Some(s) if s == c.size => break,
                Some(s) if s.Width > 0 && s.Height > 0 => { c.size = s; lock(&c.film).frame = None; let _ = unsafe { windows::Win32::System::Threading::ResetEvent(c.arrived.0) }; c.pool.Recreate(&gpu.winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, s)?; }
                _ => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || stop.is_set() { return Err(none()); }
            unsafe { WaitForMultipleObjects(&[c.arrived.0, stop.event()], false, left.as_millis().min(40) as u32 + 1) };
            let _ = unsafe { windows::Win32::System::Threading::ResetEvent(c.arrived.0) };
        }
        let (w, h) = (c.size.Width as u32, c.size.Height as u32);
        unsafe {
            if c.kept.as_ref().is_none_or(|k| (k.1, k.2) != (w, h)) {
                let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0 };
                let mut t = None;
                gpu.device.CreateTexture2D(&d, None, Some(&mut t))?;
                c.kept = Some((t.ok_or_else(none)?, w, h));
            }
            let Some((to, ..)) = &c.kept else { return Err(none()) };
            {
                let f = lock(&c.film);
                let from: ID3D11Texture2D = f.frame.as_ref().ok_or_else(none)?.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
                let part = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
                gpu.context.CopySubresourceRegion(to, 0, 0, 0, 0, &from, 0, Some(&part));
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context.Map(to, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Canvas::new(w, h);
            let line = w as usize * 4;
            // SAFETY: Windows has put `h` rows there, `RowPitch` bytes apart, each at least `line` long.
            if !m.pData.is_null() && m.RowPitch as usize >= line { for (y, row) in out.data.chunks_mut(line).enumerate() { std::ptr::copy_nonoverlapping((m.pData as *const u8).add(y * m.RowPitch as usize), row.as_mut_ptr(), line); } }
            gpu.context.Unmap(to, 0);
            Ok(out)
        }
    }
}
