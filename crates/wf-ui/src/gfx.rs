//! Drawing: Windows' own Direct2D and DirectWrite, opened once. Everything is drawn in units of 1/96 inch, and the scale of the screen is in the transform, so text is sharp on all of them.
use crate::look::{Ink, Look, Rgba};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIDevice};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{BOOL, HSTRING, Interface, Result, w};

// SAFETY, of all calls in here: the windows crate counts who holds what, all that is lent lives until the call is over, and all of it stays on the thread that made it. The card is asked
// to be used by one thread only, and the compiler sees to that: `Gfx` holds an `Rc`.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn inset(&self, by: f32) -> R { R { x: self.x + by, y: self.y + by, w: self.w - 2.0 * by, h: self.h - 2.0 * by } }
    pub fn both(&self, o: &R) -> R { let (x, y) = (self.x.max(o.x), self.y.max(o.y)); R { x, y, w: (self.right().min(o.right()) - x).max(0.0), h: (self.bottom().min(o.bottom()) - y).max(0.0) } }
    pub fn moved(&self, dx: f32, dy: f32) -> R { R { x: self.x + dx, y: self.y + dy, ..*self } }
    pub fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Weight { #[default] Plain, Half }
impl Weight { fn d(self) -> DWRITE_FONT_WEIGHT { match self { Weight::Plain => DWRITE_FONT_WEIGHT_NORMAL, Weight::Half => DWRITE_FONT_WEIGHT_SEMI_BOLD } } }

/// A part of a text that looks different. Counted in UTF-16, as DirectWrite does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Run { pub from: u32, pub to: u32, pub weight: Option<Weight>, pub is_italic: bool, pub is_code: bool, pub is_struck: bool, pub ink: Option<Ink>, pub link: Option<String> }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Words { pub text: String, pub size: f32, pub line: f32, pub weight: Weight, pub ink: Ink, pub runs: Vec<Run>, /** 0 is as many as it takes. */ pub most: u32, pub is_code: bool, pub is_middle: bool, pub is_end: bool, /** All digits as wide, so that nothing trembles. */ pub is_counting: bool }

/// A text that has been set: how large it is, and ready to be drawn.
pub struct Set { pub layout: IDWriteTextLayout, pub w: f32, pub h: f32 }

/// What has been set, by all that made it so, and the turn it was last used in.
type Sets = HashMap<u64, (Rc<Set>, Cell<u32>)>;
pub struct Gfx {
    pub device: ID2D1Device, pub factory: ID2D1Factory1, pub dwrite: IDWriteFactory, pub dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush, pub round: ID2D1StrokeStyle,
    text_font: HSTRING, large_font: HSTRING, code_font: HSTRING, icon_font: HSTRING, pub place: RefCell<HSTRING>,
    sets: RefCell<Sets>, turn: Cell<u32>, paths: RefCell<HashMap<&'static str, ID2D1PathGeometry1>>, pub is_soft: bool,
}

impl Gfx {
    /// `soft`: drawn by the processor, always the same. For tests, and where there is no graphics card.
    pub fn new(soft: bool) -> Result<Gfx> {
        unsafe {
            let mut d3d = None;
            let mut is_soft = soft;
            if !soft { let _ = D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None); }
            if d3d.is_none() { is_soft = true; D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?; }
            let dxgi: IDXGIDevice = d3d.ok_or(E_FAIL)?.cast()?;
            // Where there is no card Windows says there is one, and draws by the processor.
            if let Ok(d) = dxgi.GetAdapter().and_then(|a| a.cast::<IDXGIAdapter1>()).and_then(|a| a.GetDesc1()) && (d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId, d.DeviceId) == (0x1414, 0x8C)) { is_soft = true; }
            let device = D2D1CreateDevice(&dxgi, None)?;
            let factory: ID2D1Factory1 = device.GetFactory()?.cast()?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let brush = dc.CreateSolidColorBrush(&Rgba(!0).d2d(), None)?;
            let round: ID2D1StrokeStyle = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?.cast()?;
            let mut all = None;
            dwrite.GetSystemFontCollection(&mut all, false)?;
            let pick = |names: [&str; 2]| { let [first, other] = names; let (mut n, mut there) = (0, BOOL(0)); if let Some(c) = &all { let _ = c.FindFamilyName(&HSTRING::from(first), &mut n, &mut there); } HSTRING::from(if there.as_bool() { first } else { other }) };
            Ok(Gfx {
                text_font: pick(["Segoe UI Variable Text", "Segoe UI"]), large_font: pick(["Segoe UI Variable Display", "Segoe UI"]), code_font: pick(["Cascadia Mono", "Consolas"]), icon_font: pick(["Segoe Fluent Icons", "Segoe MDL2 Assets"]),
                device, factory, dwrite, dc, brush, round, place: HSTRING::from("en-US").into(), sets: Default::default(), turn: Cell::new(0), paths: Default::default(), is_soft,
            })
        }
    }

    /// Colours are part of what is kept, so everything goes when they change.
    pub fn forget(&self) { self.sets.borrow_mut().clear(); }
    /// Called when something has been drawn: what has not been used for a while is let go.
    pub fn next_turn(&self) {
        let t = self.turn.get().wrapping_add(1);
        self.turn.set(t);
        if t % 64 == 0 { self.sets.borrow_mut().retain(|_, (_, last)| t.wrapping_sub(last.get()) < 128); }
    }

    pub fn set(&self, t: &Words, width: f32, look: &Look) -> Option<Rc<Set>> {
        let width = width.clamp(1.0, 20_000.0);
        let mut h = std::hash::DefaultHasher::new();
        (&t.text, t.size.to_bits(), t.line.to_bits(), t.weight, &t.runs, t.most, t.is_code, t.is_middle, t.is_end, t.is_counting, (width * 8.0) as i32).hash(&mut h);
        let key = h.finish();
        if let Some((s, last)) = self.sets.borrow().get(&key) { last.set(self.turn.get()); return Some(s.clone()); }
        let s = Rc::new(self.set_anew(t, width, look).ok()?);
        self.sets.borrow_mut().insert(key, (s.clone(), Cell::new(self.turn.get())));
        Some(s)
    }
    fn set_anew(&self, t: &Words, width: f32, look: &Look) -> Result<Set> {
        unsafe {
            let family = if t.is_code { &self.code_font } else if t.size >= 20.0 { &self.large_font } else { &self.text_font };
            let format = self.dwrite.CreateTextFormat(family, None, t.weight.d(), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.size, &*self.place.borrow())?;
            let line = if t.line > 0.0 { t.line } else { (t.size * 1.43).round() };
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line / 2.0 + t.size * 0.365)?;
            format.SetWordWrapping(if t.most == 1 { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK })?;
            if t.is_middle { format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?; }
            if t.is_end { format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?; }
            if look.is_rtl { format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
            let most_h = if t.most == 0 { 1e6 } else { line * t.most as f32 + 0.5 };
            if t.most > 0 { let sign = self.dwrite.CreateEllipsisTrimmingSign(&format)?; format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?; }
            let text: Vec<u16> = t.text.encode_utf16().collect();
            let layout = self.dwrite.CreateTextLayout(&text, &format, width, most_h)?;
            for r in &t.runs {
                let range = DWRITE_TEXT_RANGE { startPosition: r.from, length: r.to.saturating_sub(r.from) };
                if range.length == 0 { continue; }
                if let Some(v) = r.weight { layout.SetFontWeight(v.d(), range)?; }
                if r.is_italic { layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?; }
                if r.is_code { layout.SetFontFamilyName(&self.code_font, range)?; layout.SetFontSize(t.size * 0.93, range)?; }
                if r.is_struck { layout.SetStrikethrough(true, range)?; }
                if r.link.is_some() { layout.SetUnderline(true, range)?; }
                if let Some(i) = r.ink { let b = self.dc.CreateSolidColorBrush(&look.of(i).d2d(), None)?; layout.SetDrawingEffect(&b, range)?; }
            }
            if t.is_counting { let f = self.dwrite.CreateTypography()?; f.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?; layout.SetTypography(&f, DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 })?; }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let lines = if t.most == 0 { m.lineCount } else { m.lineCount.min(t.most) }.max(1);
            Ok(Set { layout, w: m.widthIncludingTrailingWhitespace.min(width).ceil(), h: line * lines as f32 })
        }
    }

    pub fn picture(&self, bytes: &[u8]) -> Option<(ID2D1Bitmap1, f32, f32)> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let stream = wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad).ok()?.GetFrame(0).ok()?;
            let to = wic.CreateFormatConverter().ok()?;
            to.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            let b = self.dc.CreateBitmapFromWicBitmap(&to, None).ok()?;
            let s = b.GetPixelSize();
            // Nothing larger than Direct2D can hold gets here: it would have failed above.
            Some((b, s.width as f32, s.height as f32))
        }
    }

    /// A shape written as in SVG: M, L, C, Z and O (a whole circle: middle and radius).
    pub fn path(&self, d: &'static str) -> Option<ID2D1PathGeometry1> {
        if let Some(p) = self.paths.borrow().get(d) { return Some(p.clone()); }
        let p = self.path_anew(d).ok()?;
        self.paths.borrow_mut().insert(d, p.clone());
        Some(p)
    }
    fn path_anew(&self, d: &str) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let p = self.factory.CreatePathGeometry()?;
            let s = p.Open()?;
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for part in d.split('|') {
                let part = part.trim();
                let Some(c) = part.chars().next() else { continue };
                let n: Vec<f32> = part[1..].split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
                let at = |i: usize| Vector2 { x: n.get(i).copied().unwrap_or(0.0), y: n.get(i + 1).copied().unwrap_or(0.0) };
                match c {
                    'M' => { if open { s.EndFigure(D2D1_FIGURE_END_OPEN); } s.BeginFigure(at(0), D2D1_FIGURE_BEGIN_FILLED); open = true; }
                    'L' if open => s.AddLine(at(0)),
                    'C' if open => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: at(0), point2: at(2), point3: at(4) }),
                    'Z' if open => { s.EndFigure(D2D1_FIGURE_END_CLOSED); open = false; }
                    'O' => {
                        if open { s.EndFigure(D2D1_FIGURE_END_OPEN); open = false; }
                        let (m, r) = (at(0), n.get(2).copied().unwrap_or(1.0));
                        let arc = |to: f32| D2D1_ARC_SEGMENT { point: Vector2 { x: m.x, y: m.y + to }, size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL };
                        s.BeginFigure(Vector2 { x: m.x, y: m.y - r }, D2D1_FIGURE_BEGIN_FILLED);
                        s.AddArc(&arc(r));
                        s.AddArc(&arc(-r));
                        s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    }
                    _ => {}
                }
            }
            if open { s.EndFigure(D2D1_FIGURE_END_OPEN); }
            s.Close()?;
            Ok(p)
        }
    }
}

/// What draws on one surface, for one turn.
pub struct Pen<'a> { pub g: &'a Gfx, pub dc: &'a ID2D1DeviceContext, pub look: &'a Look }
impl Pen<'_> {
    fn ink(&self, c: Rgba) -> &ID2D1SolidColorBrush { unsafe { self.g.brush.SetColor(&c.d2d()) }; &self.g.brush }
    pub fn fill(&self, r: R, radius: f32, c: Rgba) {
        if c.0 >> 24 == 0 || r.w <= 0.0 || r.h <= 0.0 { return; }
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        unsafe { if radius > 0.0 { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.ink(c)) } else { self.dc.FillRectangle(&r.d2d(), self.ink(c)) } }
    }
    /// The line lies inside of the edge.
    pub fn edge(&self, r: R, radius: f32, thick: f32, c: Rgba) {
        if c.0 >> 24 == 0 || r.w <= thick || r.h <= thick { return; }
        let i = r.inset(thick / 2.0);
        let radius = (radius - thick / 2.0).clamp(0.0, i.w.min(i.h) / 2.0);
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: i.d2d(), radiusX: radius, radiusY: radius }, self.ink(c), thick, None) }
    }
    pub fn text(&self, s: &Set, x: f32, y: f32, c: Rgba) { unsafe { self.dc.DrawTextLayout(Vector2 { x, y }, &s.layout, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) } }
    /// One sign of Windows' own icons, in the middle of the place.
    pub fn glyph(&self, sign: char, size: f32, r: R, c: Rgba) {
        let _: Result<()> = (|| unsafe {
            let f = self.g.dwrite.CreateTextFormat(&self.g.icon_font, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let l = self.g.dwrite.CreateTextLayout(sign.encode_utf16(&mut [0; 2]), &f, r.w, r.h)?;
            self.dc.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
            Ok(())
        })();
    }
    /// A shape on a grid of 24, filled or as a line of this thickness.
    pub fn shape(&self, d: &'static str, r: R, c: Rgba, line: Option<f32>) {
        let Some(p) = self.g.path(d) else { return };
        unsafe {
            let mut old = Matrix3x2::default();
            self.dc.GetTransform(&mut old);
            self.dc.SetTransform(&(Matrix3x2 { m11: r.w / 24.0, m12: 0.0, m21: 0.0, m22: r.h / 24.0, m31: r.x, m32: r.y } * old));
            match line { Some(t) => self.dc.DrawGeometry(&p, self.ink(c), t, &self.g.round), None => self.dc.FillGeometry(&p, self.ink(c), None) }
            self.dc.SetTransform(&old);
        }
    }
    pub fn picture(&self, b: &ID2D1Bitmap1, r: R, radius: f32) {
        unsafe {
            let s = b.GetSize();
            let how = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let place = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { m11: r.w / s.width.max(1.0), m12: 0.0, m21: 0.0, m22: r.h / s.height.max(1.0), m31: r.x, m32: r.y } };
            if let Ok(brush) = self.dc.CreateBitmapBrush(b, Some(&how), Some(&place)) { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &brush); }
        }
    }
    /// Only what lies inside of the round corners is seen.
    #[cfg(test)]
    pub fn rounded(&self, r: R, radius: f32, draw: impl FnOnce()) {
        let Ok(g) = (unsafe { self.g.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }) }) else { return draw() };
        unsafe { self.dc.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: r.d2d(), geometricMask: std::mem::ManuallyDrop::new(g.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1.0, ..Default::default() }, None) };
        draw();
        unsafe { self.dc.PopLayer() }
    }
    pub fn clipped(&self, r: R, draw: impl FnOnce()) { unsafe { self.dc.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) }; draw(); unsafe { self.dc.PopAxisAlignedClip() } }
    /// Everything in it a shade fainter.
    pub fn faded(&self, r: R, by: f32, draw: impl FnOnce()) {
        if by >= 1.0 { return draw(); }
        unsafe { self.dc.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: r.d2d(), maskTransform: Matrix3x2::identity(), opacity: by, ..Default::default() }, None) };
        draw();
        unsafe { self.dc.PopLayer() }
    }
    /// From one colour at the top to another at the bottom.
    pub fn slope(&self, r: R, radius: f32, top: Rgba, bottom: Rgba) {
        let _: Result<()> = (|| unsafe {
            let stops = self.dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&[D2D1_GRADIENT_STOP { position: 0.0, color: top.d2d() }, D2D1_GRADIENT_STOP { position: 1.0, color: bottom.d2d() }], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let b = self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.x, y: r.y }, endPoint: Vector2 { x: r.x, y: r.bottom() } }, None, &stops)?;
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &b);
            Ok(())
        })();
    }
}
impl Pen<'_> {
    pub fn shifted(&self, dx: f32, dy: f32, draw: impl FnOnce()) {
        unsafe {
            let mut old = Matrix3x2::default();
            self.dc.GetTransform(&mut old);
            self.dc.SetTransform(&(Matrix3x2::translation(dx, dy) * old));
            draw();
            self.dc.SetTransform(&old);
        }
    }
}
