//! The question before everything else: do glass, being left out of pictures and drawn text go together, and what do they cost? Shows windows: only for a test PC.
//!   probe <glass 0|1> <hidden 0|1> <seconds>
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::*;
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

static STEP: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_PAINT && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1 {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let step = STEP.load(std::sync::atomic::Ordering::Relaxed);
            for i in 0..20 {
                let c = [0x3030F0u32, 0x30C060, 0xF09030, 0xFFFFFF, 0x101010][((i + step) % 5) as usize];
                let b = CreateSolidBrush(COLORREF(c));
                FillRect(dc, &RECT { left: i * 40, top: 0, right: i * 40 + 40, bottom: 400 }, b);
                let _ = DeleteObject(b.into());
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        if msg == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as _); }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { println!("only with WINDFALL_SCREEN_TESTS=1"); return Ok(()); }
    let on = |i: usize| a.get(i).is_none_or(|v| v != "0");
    let seconds: f32 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(4.0);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("WindfallProbe"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let under = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, class.lpszClassName, w!("under"), WS_POPUP, 200, 100, 800, 400, None, None, Some(instance.into()), None)?;
        SetWindowLongPtrW(under, GWLP_USERDATA, 1);
        let _ = ShowWindow(under, SW_SHOWNOACTIVATE);
        let t = Instant::now();
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, class.lpszClassName, w!("glass"), WS_POPUP, 300, 150, 600, 300, None, None, Some(instance.into()), None)?;
        let yes = BOOL(1);
        println!("host backdrop {:?}", DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4));
        if on(2) { println!("left out {:?}", SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)); }
        let mut d3d = None;
        let kind = [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP].into_iter().find(|k| D3D11CreateDevice(None, *k, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok());
        println!("drawn by {kind:?}");
        let Some(d3d) = d3d else { return Err(Error::from(E_FAIL)) };
        let dxgi: IDXGIDevice = d3d.cast()?;
        let d2d = D2D1CreateDevice(&dxgi, None)?;
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let compositor = Compositor::new()?;
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)?;
        let graphics = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;
        let root = compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let size = Vector2 { x: 400.0, y: 160.0 };
        let shape = compositor.CreateRoundedRectangleGeometry()?;
        shape.SetSize(size)?;
        shape.SetCornerRadius(Vector2 { x: 19.0, y: 19.0 })?;
        let glass = compositor.CreateSpriteVisual()?;
        glass.SetSize(size)?;
        glass.SetOffset(Vector3 { x: 60.0, y: 40.0, z: 0.0 })?;
        if on(1) { glass.SetBrush(&compositor.CreateHostBackdropBrush()?)?; } else { glass.SetBrush(&compositor.CreateColorBrushWithColor(Color { A: 255, R: 0x2c, G: 0x2c, B: 0x2c })?)?; }
        glass.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
        root.Children()?.InsertAtTop(&glass)?;
        let surface = graphics.CreateDrawingSurface(windows::Foundation::Size { Width: 400.0, Height: 160.0 }, windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, windows::Graphics::DirectX::DirectXAlphaMode::Premultiplied)?;
        let words = compositor.CreateSpriteVisual()?;
        words.SetSize(size)?;
        words.SetOffset(Vector3 { x: 60.0, y: 40.0, z: 0.0 })?;
        words.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        root.Children()?.InsertAtTop(&words)?;
        let mut at = POINT::default();
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
        dc.SetTransform(&Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: at.x as f32, m32: at.y as f32 });
        dc.Clear(None);
        let format = dwrite.CreateTextFormat(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 20.0, w!(""))?;
        let line: Vec<u16> = "Glass, left out of pictures, and text".encode_utf16().collect();
        let layout = dwrite.CreateTextLayout(&line, &format, 380.0, 100.0)?;
        let ink = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        dc.DrawTextLayout(Vector2 { x: 20.0, y: 20.0 }, &layout, &ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        interop.EndDraw()?;
        println!("ready after {:?}", t.elapsed());
        let t = Instant::now();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = DwmFlush();
        println!("shown after {:?}", t.elapsed());
        let t = Instant::now();
        let mut last = Instant::now();
        while t.elapsed().as_secs_f32() < seconds {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            if a.get(4).is_some() && last.elapsed() > Duration::from_millis(33) { last = Instant::now(); STEP.fetch_add(1, std::sync::atomic::Ordering::Relaxed); let _ = InvalidateRect(Some(under), None, false); }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}
