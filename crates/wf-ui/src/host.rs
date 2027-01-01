//! A window with one sheet that we draw on: those that are used (the window, the installer, menus), and those that are only looked at.
use crate::board::Board;
use crate::gfx::{Pen, R};
use crate::kit::Node;
use crate::look::{Ink, Rgba};
use crate::run::Env;
use crate::stage::{Sheet, colour, v2};
use crate::win::{self, Ev, WM_MOUSELEAVE};
use wf_base::shape::Rect;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionColorBrush, ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, h};

pub struct Host { pub hwnd: HWND, _target: DesktopWindowTarget, back: SpriteVisual, ink: CompositionColorBrush, sheet: Sheet, pub board: Board, pub size: (i32, i32), field: Option<u64> }

/// What came of something that was done with the hands.
pub enum Done { Nothing, Act(crate::kit::Act), /** The keyboard goes to this field. */ Write(u64) }

impl Host {
    pub fn new(env: &Env, title: &str, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, at: Rect, scale: f32) -> Result<Host> {
        let hwnd = win::make(title, ex, style, at, None)?;
        let s = &env.stage;
        let root = s.c.CreateContainerVisual()?;
        let (back, ink) = (s.c.CreateSpriteVisual()?, s.c.CreateColorBrush()?);
        back.SetBrush(&ink)?;
        // As large as the window, whatever that is, also while it is being pulled at.
        back.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let sheet = Sheet::new(s)?;
        root.Children()?.InsertAtTop(&back)?;
        root.Children()?.InsertAtTop(&sheet.sprite)?;
        let _target = s.target(hwnd, &root)?;
        Ok(Host { hwnd, _target, back, ink, sheet, board: Board::new(scale), size: (at.w, at.h), field: None })
    }
    /// Colours of what Windows draws round it: dark or light, round corners, and its own stuff behind when there is glass.
    pub fn dress(&self, env: &Env, is_main: bool) {
        // SAFETY: all that are set here are numbers of 4 bytes.
        let set = |a: DWMWINDOWATTRIBUTE, v: i32| { let _ = unsafe { DwmSetWindowAttribute(self.hwnd, a, &v as *const i32 as _, 4) }; };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, env.look.is_dark as i32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        let has_glass = is_main && env.has_glass();
        if is_main {
            let m = windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = unsafe { DwmExtendFrameIntoClientArea(self.hwnd, &m) };
            set(DWMWA_SYSTEMBACKDROP_TYPE, if has_glass { DWMSBT_MAINWINDOW.0 } else { DWMSBT_NONE.0 });
        }
        let _ = self.ink.SetColor(colour(if has_glass { Rgba(0) } else { env.look.of(Ink::Ground) }));
        let _ = self.back.SetIsVisible(is_main && !has_glass);
    }
    pub fn size(&self) -> (f32, f32) { (self.size.0 as f32 / self.board.scale, self.size.1 as f32 / self.board.scale) }
    /// Another tree, laid out over all of the window.
    pub fn take(&mut self, env: &Env, mut n: Node) {
        let (w, h) = self.size();
        self.board.kit(&env.stage.g, &env.look).lay(&mut n, 0.0, 0.0, w, Some(h));
        self.board.take(n, &env.stage.g, &env.look);
    }
    pub fn paint(&mut self, env: &Env) { let b = &mut self.board; b.step(); let s = b.scale; self.sheet.draw(&env.stage, &env.look, self.size.0, self.size.1, s, |p| b.draw(p)); }
    /// Where something of it is on the screen.
    pub fn on_screen(&self, r: R) -> Rect { let s = self.board.scale; let mut p = windows::Win32::Foundation::POINT { x: (r.x * s) as i32, y: (r.y * s) as i32 }; let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut p) }; Rect::new(p.x, p.y, (r.w * s) as i32, (r.h * s) as i32) }

    pub fn mouse(&mut self, e: &Ev) -> Done {
        let s = self.board.scale;
        let (px, py) = e.point();
        let (x, y) = (px as f32 / s, py as f32 / s);
        match e.msg {
            WM_MOUSEMOVE => {
                if let Some(f) = self.field { self.to_field(f, WM_MOUSEMOVE, 1, x, y); return Done::Nothing; }
                if self.board.hands.over == 0 { win::watch(self.hwnd); }
                win::hand(self.board.moved(x, y));
            }
            WM_MOUSELEAVE => self.board.left(),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                unsafe { SetCapture(self.hwnd) };
                if let crate::board::Press::Field(i, ..) = self.board.down(x, y) { self.to_field(i, e.msg, 1, x, y); self.field = Some(i); return Done::Write(i); }
            }
            WM_LBUTTONUP => {
                if let Some(f) = self.field.take() { self.to_field(f, WM_LBUTTONUP, 0, x, y); }
                let did = self.board.up(x, y);
                let _ = unsafe { ReleaseCapture() };
                if let Some((_, a)) = did { return Done::Act(a); }
            }
            WM_CAPTURECHANGED => { self.field = None; self.board.let_go(); }
            WM_MOUSEWHEEL => { let mut p = windows::Win32::Foundation::POINT { x: px, y: py }; let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut p) }; self.board.wheel(p.x as f32 / s, p.y as f32 / s, e.wheel() * 72.0); }
            _ => {}
        }
        Done::Nothing
    }
    fn to_field(&self, i: u64, msg: u32, wp: usize, x: f32, y: f32) {
        let (s, Some(r)) = (self.board.scale, self.board.spot(i).map(|s| s.at)) else { return };
        let (px, py) = (((x - r.x) * s) as i32, ((y - r.y) * s) as i32);
        if let Some(f) = self.board.texts.0.borrow_mut().get_mut(&i) { f.touched(); f.send(msg, wp, (px & 0xFFFF) as isize | ((py & 0xFFFF) as isize) << 16); }
    }
    pub fn end(&self) { win::end(self.hwnd); }
}

/// Something that is only looked at: the mouse goes through it.
pub struct Float { pub hwnd: HWND, _target: DesktopWindowTarget, pub root: ContainerVisual, pub sheet: Sheet, pub at: Rect }
impl Float {
    pub fn new(env: &Env) -> Result<Float> {
        let hwnd = win::make("Windfall", win::AIR, WS_POPUP, Rect::new(0, 0, 8, 8), None)?;
        win::hide_from_pictures(hwnd, !env.looks.in_captures);
        let root = env.stage.c.CreateContainerVisual()?;
        let sheet = Sheet::new(&env.stage)?;
        root.Children()?.InsertAtTop(&sheet.sprite)?;
        let _target = env.stage.target(hwnd, &root)?;
        Ok(Float { hwnd, _target, root, sheet, at: Rect::default() })
    }
    pub fn show(&mut self, env: &Env, at: Rect, scale: f32, draw: impl FnOnce(&Pen)) {
        self.sheet.draw(&env.stage, &env.look, at.w, at.h, scale, draw);
        if !win::is_shown(self.hwnd) { let _ = env.stage.fade(&self.root, h!("Opacity"), 0.0, 1.0, 110.0); }
        self.at = at;
        win::show(self.hwnd, Some(at));
    }
    pub fn hide(&self) { win::hide(self.hwnd); }
}
impl Drop for Float { fn drop(&mut self) { win::end(self.hwnd); } }
