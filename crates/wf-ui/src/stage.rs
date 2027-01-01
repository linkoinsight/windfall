//! What Windows puts together on the screen for us: sheets that are drawn once and then moved, cut and faded by Windows itself, so that nothing here works while something glides or a
//! ring goes round. All of it belongs to one thread.
use crate::gfx::{Gfx, Pen, R};
use crate::look::{Ink, Look, Rgba};
use crate::mark::{self, Mark};
use std::cell::{Cell, RefCell};
use windows::Foundation::Numerics::{Matrix3x2, Vector2, Vector3};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::Foundation::{HWND, POINT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::WinRT::Composition::*;
use windows::core::{BOOL, HSTRING, Interface, Result, h};

// SAFETY, of the calls in here: the windows crate counts who holds what, all that is lent lives until the call is over, and nothing leaves the thread it was made on.

pub fn v2(x: f32, y: f32) -> Vector2 { Vector2 { x, y } }
pub fn v3(x: f32, y: f32) -> Vector3 { Vector3 { x, y, z: 0.0 } }
pub fn colour(c: Rgba) -> Color { Color { A: (c.0 >> 24) as u8, R: (c.0 >> 16) as u8, G: (c.0 >> 8) as u8, B: c.0 as u8 } }

pub struct Stage { pub c: Compositor, graphics: CompositionGraphicsDevice, pub g: Gfx, ease: CubicBezierEasingFunction, straight: LinearEasingFunction, pub moves: Cell<bool>, /** The graphics card went away, and everything has to be drawn again. */ pub is_lost: Cell<bool> }
impl Stage {
    pub fn new() -> Result<Stage> {
        let g = Gfx::new(false)?;
        let c = Compositor::new()?;
        let graphics = unsafe { c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&g.device)? };
        // Quick to come, and settles: the same curve as in Windows' own.
        let ease = c.CreateCubicBezierEasingFunction(v2(0.1, 0.9), v2(0.2, 1.0))?;
        let straight = c.CreateLinearEasingFunction()?;
        Ok(Stage { c, graphics, g, ease, straight, moves: Cell::new(true), is_lost: Cell::new(false) })
    }
    /// After a new driver, or a computer that has slept: another card, the same sheets.
    pub fn mend(&mut self) -> Result<()> {
        let g = Gfx::new(false)?;
        *g.place.borrow_mut() = self.g.place.borrow().clone();
        unsafe { self.graphics.cast::<ICompositionGraphicsDeviceInterop>()?.SetRenderingDevice(&g.device)? };
        self.g = g;
        self.is_lost.set(false);
        Ok(())
    }
    pub fn target(&self, hwnd: HWND, root: &ContainerVisual) -> Result<DesktopWindowTarget> { let t = unsafe { self.c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)? }; t.SetRoot(root)?; Ok(t) }
    pub fn expression(&self, on: &impl Interface, what: &HSTRING, says: &str, p: &CompositionPropertySet) -> Result<()> { let e = self.c.CreateExpressionAnimationWithExpression(&says.into())?; e.SetReferenceParameter(h!("p"), p)?; on.cast::<CompositionObject>()?.StartAnimation(what, &e) }
    fn long(ms: f32) -> windows::Foundation::TimeSpan { windows::Foundation::TimeSpan { duration: (ms.max(1.0) * 10_000.0) as i64 } }
    /// From wherever it is to there.
    pub fn glide(&self, on: &impl Interface, what: &HSTRING, to: f32, ms: f32) -> Result<()> { let a = self.c.CreateScalarKeyFrameAnimation()?; a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?; a.SetDuration(Self::long(if self.moves.get() { ms } else { 0.0 }))?; on.cast::<CompositionObject>()?.StartAnimation(what, &a) }
    pub fn glide2(&self, on: &impl Interface, what: &HSTRING, from: Option<Vector2>, to: Vector2, ms: f32) -> Result<()> { let a = self.c.CreateVector2KeyFrameAnimation()?; if let Some(f) = from { a.InsertKeyFrame(0.0, f)?; } a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?; a.SetDuration(Self::long(if self.moves.get() { ms } else { 0.0 }))?; on.cast::<CompositionObject>()?.StartAnimation(what, &a) }
    pub fn glide3(&self, on: &impl Interface, what: &HSTRING, from: Option<Vector3>, to: Vector3, ms: f32) -> Result<()> { let a = self.c.CreateVector3KeyFrameAnimation()?; if let Some(f) = from { a.InsertKeyFrame(0.0, f)?; } a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?; a.SetDuration(Self::long(if self.moves.get() { ms } else { 0.0 }))?; on.cast::<CompositionObject>()?.StartAnimation(what, &a) }
    pub fn fade(&self, on: &impl Interface, what: &HSTRING, from: f32, to: f32, ms: f32) -> Result<()> { let a = self.c.CreateScalarKeyFrameAnimation()?; a.InsertKeyFrame(0.0, from)?; a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?; a.SetDuration(Self::long(if self.moves.get() { ms } else { 0.0 }))?; on.cast::<CompositionObject>()?.StartAnimation(what, &a) }
}

/// Something that is drawn by us and then only moved: it is as large as it has to be, and grows in steps.
pub struct Sheet { surface: CompositionDrawingSurface, brush: CompositionSurfaceBrush, pub sprite: SpriteVisual, size: Cell<(i32, i32)> }
impl Sheet {
    pub fn new(s: &Stage) -> Result<Sheet> {
        let surface = s.graphics.CreateDrawingSurface(windows::Foundation::Size { Width: 1.0, Height: 1.0 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
        let brush = s.c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let sprite = s.c.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        Ok(Sheet { surface, brush, sprite, size: Cell::new((1, 1)) })
    }
    /// `w` and `h` in the screen's points; what draws does so in units, with `scale` points to each.
    pub fn draw(&self, s: &Stage, look: &Look, w: i32, h: i32, scale: f32, draw: impl FnOnce(&Pen)) {
        let r: Result<()> = (|| unsafe {
            let i: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let step = |v: i32| (v.clamp(1, 16_000) + 63) / 64 * 64;
            let (sw, sh) = if w * h < 4096 { (w.max(1), h.max(1)) } else { (step(w), step(h)) };
            let old = self.size.get();
            if (sw, sh) != old { i.Resize(SIZE { cx: sw, cy: sh })?; self.size.set((sw, sh)); }
            self.sprite.SetSize(v2(sw as f32, sh as f32))?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = i.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.SetTransform(&Matrix3x2::translation(at.x as f32, at.y as f32));
            dc.PushAxisAlignedClip(&D2D_RECT_F { left: 0.0, top: 0.0, right: sw as f32, bottom: sh as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
            dc.Clear(None);
            dc.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: at.x as f32, m32: at.y as f32 });
            draw(&Pen { g: &s.g, dc: &dc, look });
            dc.PopAxisAlignedClip();
            i.EndDraw()
        })();
        if let Err(e) = r && !s.is_lost.replace(true) { wf_base::log::note("ui", format!("drawing failed: {:08X}", e.code().0)); }
        s.g.next_turn();
    }
    /// Let go of the room it took, while nothing is shown.
    pub fn empty(&self) { let _: Result<()> = (|| unsafe { self.surface.cast::<ICompositionDrawingSurfaceInterop>()?.Resize(SIZE { cx: 1, cy: 1 })?; self.size.set((1, 1)); Ok(()) })(); }
}

const FAR: f32 = 36.0;
/// The capsule as Windows puts it together: shadow, glass, colour, what is drawn, the sign, the edge. Its size and corners are one set of numbers that everything else follows.
pub struct Capsule {
    pub root: ContainerVisual, body: ContainerVisual, p: CompositionPropertySet,
    shadow: Sheet, nine: CompositionNineGridBrush, shadow_sprite: SpriteVisual, glass: SpriteVisual, tint: CompositionColorBrush,
    inner: ContainerVisual, sheets: [Sheet; 2], up: Cell<usize>, sign: ContainerVisual, still: Sheet, arc: Sheet, bars: [CompositionLineGeometry; 3], bar_ink: CompositionColorBrush, bar_shapes: [CompositionSpriteShape; 3], bars_seen: ShapeVisual, mark: Cell<Option<Mark>>, loud: Cell<f32>,
    edge_ink: CompositionColorBrush, edge_shape: CompositionSpriteShape, scale: Cell<f32>, hwnd: HWND, has_glass: Cell<Option<bool>>, is_shown: Cell<bool>, size: Cell<(f32, f32)>, sign_dress: RefCell<Option<(Mark, i32, bool)>>,
}
/// Where the capsule stands in its window, in points: the middle of its upper (or lower) edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Put { pub x: f32, pub y: f32, pub is_low: bool, pub w: f32, pub h: f32, pub radius: f32, pub scale: f32, pub sign: Option<Mark>, pub sign_at: (f32, f32), pub sign_size: f32, pub edge: Rgba }

impl Capsule {
    pub fn new(s: &Stage, hwnd: HWND) -> Result<Capsule> {
        let c = &s.c;
        let (root, body, inner, sign) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let p = c.CreatePropertySet()?;
        p.InsertVector2(h!("size"), v2(38.0, 38.0))?;
        p.InsertVector2(h!("at"), v2(0.0, 0.0))?;
        p.InsertScalar(h!("low"), 0.0)?;
        p.InsertScalar(h!("radius"), 19.0)?;
        p.InsertScalar(h!("far"), FAR)?;
        p.InsertScalar(h!("thick"), 1.0)?;
        let shadow = Sheet::new(s)?;
        let nine = c.CreateNineGridBrush()?;
        shadow.brush.SetStretch(CompositionStretch::Fill)?;
        nine.SetSource(&shadow.brush)?;
        let shadow_sprite = c.CreateSpriteVisual()?;
        shadow_sprite.SetBrush(&nine)?;
        s.expression(&shadow_sprite, h!("Size"), "Vector2(p.size.X + 2 * p.far, p.size.Y + 2 * p.far)", &p)?;
        s.expression(&shadow_sprite, h!("Offset"), "Vector3(-p.far, -p.far, 0)", &p)?;
        // All that is inside is cut to the round corners.
        let inside = c.CreateContainerVisual()?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        s.expression(&shape, h!("Size"), "p.size", &p)?;
        s.expression(&shape, h!("CornerRadius"), "Vector2(p.radius, p.radius)", &p)?;
        inside.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        s.expression(&inside, h!("Size"), "p.size", &p)?;
        let (glass, colour_on_it) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        let tint = c.CreateColorBrush()?;
        colour_on_it.SetBrush(&tint)?;
        for v in [&glass, &colour_on_it] { s.expression(v, h!("Size"), "p.size", &p)?; inside.Children()?.InsertAtTop(v)?; }
        // What is written keeps its place in the middle while the capsule grows round it.
        s.expression(&inner, h!("Offset"), "Vector3((p.size.X - this.Target.Size.X) / 2, 0, 0)", &p)?;
        let sheets = [Sheet::new(s)?, Sheet::new(s)?];
        for v in &sheets { inner.Children()?.InsertAtTop(&v.sprite)?; }
        let (still, arc) = (Sheet::new(s)?, Sheet::new(s)?);
        sign.Children()?.InsertAtTop(&still.sprite)?;
        sign.Children()?.InsertAtTop(&arc.sprite)?;
        let bars_seen = c.CreateShapeVisual()?;
        let bar_ink = c.CreateColorBrush()?;
        let line = || -> Result<(CompositionLineGeometry, CompositionSpriteShape)> { let g = c.CreateLineGeometry()?; let b = c.CreateSpriteShapeWithGeometry(&g)?; b.SetStrokeBrush(&bar_ink)?; b.SetStrokeStartCap(CompositionStrokeCap::Round)?; b.SetStrokeEndCap(CompositionStrokeCap::Round)?; bars_seen.Shapes()?.Append(&b)?; Ok((g, b)) };
        let [(a, a2), (b, b2), (d, d2)] = [line()?, line()?, line()?];
        sign.Children()?.InsertAtTop(&bars_seen)?;
        inner.Children()?.InsertAtTop(&sign)?;
        inside.Children()?.InsertAtTop(&inner)?;
        let edge = c.CreateRoundedRectangleGeometry()?;
        s.expression(&edge, h!("Size"), "Vector2(p.size.X - p.thick, p.size.Y - p.thick)", &p)?;
        s.expression(&edge, h!("Offset"), "Vector2(p.thick / 2, p.thick / 2)", &p)?;
        s.expression(&edge, h!("CornerRadius"), "Vector2(p.radius - p.thick / 2, p.radius - p.thick / 2)", &p)?;
        let (edge_seen, edge_ink) = (c.CreateShapeVisual()?, c.CreateColorBrush()?);
        let edge_shape = c.CreateSpriteShapeWithGeometry(&edge)?;
        edge_shape.SetStrokeBrush(&edge_ink)?;
        edge_seen.Shapes()?.Append(&edge_shape)?;
        s.expression(&edge_seen, h!("Size"), "p.size", &p)?;
        for v in [&shadow_sprite.cast::<Visual>()?, &inside.cast()?, &edge_seen.cast()?] { body.Children()?.InsertAtTop(v)?; }
        s.expression(&body, h!("Offset"), "Vector3(p.at.X - p.size.X / 2, p.at.Y - p.low * p.size.Y, 0)", &p)?;
        s.expression(&body, h!("Size"), "p.size", &p)?;
        body.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Capsule { root, body, p, shadow, nine, shadow_sprite, glass, tint, inner, sheets, up: Cell::new(0), sign, still, arc, bars: [a, b, d], bar_ink, bar_shapes: [a2, b2, d2], bars_seen, mark: Cell::new(None), loud: Cell::new(-1.0), edge_ink, edge_shape, scale: Cell::new(0.0), hwnd, has_glass: Cell::new(None), is_shown: Cell::new(false), size: Cell::default(), sign_dress: RefCell::new(None) })
    }
    /// Colours, and glass or not. `anew`: the glass is made again, because Windows can lose what is behind it.
    pub fn dress(&self, s: &Stage, look: &Look, has_glass: bool, anew: bool) -> Result<()> {
        if self.has_glass.get() != Some(has_glass) || anew {
            let on = BOOL(has_glass as i32);
            // A BOOL: 4 bytes.
            unsafe { let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4); }
            if has_glass { self.glass.SetBrush(&s.c.CreateHostBackdropBrush()?)?; } else { self.glass.SetBrush(None::<&CompositionBrush>)?; }
            self.has_glass.set(Some(has_glass));
        }
        self.tint.SetColor(colour(if has_glass { look.of(Ink::Glass) } else { look.of(Ink::Menu) }))?;
        self.bar_ink.SetColor(colour(look.of(Ink::Leaf)))?;
        self.shadow_sprite.SetIsVisible(!look.is_contrast)?;
        self.sign_dress.replace(None);
        self.scale.set(0.0);
        Ok(())
    }
    /// The soft shadow, drawn once and stretched between its corners: wide and low, and a narrow one close by.
    fn draw_shadow(&self, s: &Stage, look: &Look, scale: f32) -> Result<()> {
        let round = crate::face::ROUND;
        let side = 2.0 * (FAR + round) + 2.0;
        let px = (side * scale).ceil();
        self.shadow.draw(s, look, px as i32, px as i32, scale, |p| {
            let _: Result<()> = (|| unsafe {
                for (deviation, down, dark) in [(11.0, 9.0, if look.is_dark { 0.50 } else { 0.26 }), (2.6, 1.8, if look.is_dark { 0.32 } else { 0.15 })] {
                    let list = p.dc.CreateCommandList()?;
                    let dc = s.g.device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                    dc.SetTarget(&list);
                    dc.BeginDraw();
                    let b = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, None)?;
                    dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: R::new(FAR, FAR + down, side - 2.0 * FAR, side - 2.0 * FAR).d2d(), radiusX: round, radiusY: round }, &b);
                    dc.EndDraw(None, None)?;
                    list.Close()?;
                    let e = p.dc.CreateEffect(&CLSID_D2D1Shadow)?;
                    e.SetInput(0, &list, true);
                    e.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_UNKNOWN, &f32::to_ne_bytes(deviation))?;
                    let ink: Vec<u8> = [0.0f32, 0.0, 0.0, dark].iter().flat_map(|v| v.to_ne_bytes()).collect();
                    e.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_UNKNOWN, &ink)?;
                    p.dc.DrawImage(&e.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                }
                Ok(())
            })();
        });
        self.shadow.sprite.SetSize(v2(px, px))?;
        self.nine.SetInsets((FAR + round) * scale)?;
        self.nine.SetIsCenterHollow(true)?;
        Ok(())
    }

    /// Puts it there with this size. `is_new`: it is shown for the first time, so it does not grow from what it was before.
    pub fn put(&self, s: &Stage, look: &Look, t: &Put) -> Result<()> {
        if self.scale.get() != t.scale {
            self.scale.set(t.scale);
            self.draw_shadow(s, look, t.scale)?;
            let thick = t.scale.round().max(1.0);
            self.p.InsertScalar(h!("far"), FAR * t.scale)?;
            self.p.InsertScalar(h!("thick"), thick)?;
            self.edge_shape.SetStrokeThickness(thick)?;
        }
        let is_new = !self.is_shown.get();
        self.p.InsertScalar(h!("low"), t.is_low as u8 as f32)?;
        self.edge_ink.SetColor(colour(t.edge))?;
        let size = v2(t.w, t.h);
        self.inner.SetSize(size)?;
        self.size.set((t.w, t.h));
        if is_new {
            let _ = self.p.StopAnimation(h!("size"));
            let _ = self.p.StopAnimation(h!("radius"));
            self.p.InsertVector2(h!("size"), size)?;
            self.p.InsertScalar(h!("radius"), t.radius)?;
            // It can be read at once, and settles into its place.
            let from = if s.moves.get() { 7.0 * t.scale } else { 0.0 };
            s.glide2(&self.p, h!("at"), Some(v2(t.x, t.y + if t.is_low { from } else { -from })), v2(t.x, t.y), 180.0)?;
            s.fade(&self.body, h!("Opacity"), 0.7, 1.0, 70.0)?;
            self.is_shown.set(true);
        } else {
            s.glide2(&self.p, h!("size"), None, size, 190.0)?;
            s.glide(&self.p, h!("radius"), t.radius, 190.0)?;
            let _ = self.p.StopAnimation(h!("at"));
            self.p.InsertVector2(h!("at"), v2(t.x, t.y))?;
        }
        self.sign.SetOffset(v3(t.sign_at.0, t.sign_at.1))?;
        self.show_sign(s, look, t)
    }
    pub fn warm(&self, s: &Stage, look: &Look, scale: f32, w: i32, h: i32, draw: impl FnOnce(&Pen)) -> Result<()> {
        self.draw_shadow(s, look, scale)?;
        self.sheets[0].draw(s, look, w, h, scale, draw);
        self.empty();
        Ok(())
    }
    pub fn leave(&self, s: &Stage) { if self.is_shown.replace(false) { let _ = s.glide(&self.body, h!("Opacity"), 0.0, 90.0); } }
    pub fn empty(&self) { for s in &self.sheets { s.empty(); } }

    /// What is written. `swap`: it is about something else than before, so the old fades away under the new.
    pub fn write(&self, s: &Stage, look: &Look, w: i32, h: i32, scale: f32, swap: bool, draw: impl FnOnce(&Pen)) -> Result<()> {
        if swap && s.moves.get() {
            let old = self.up.get();
            self.up.set(1 - old);
            self.sheets[1 - old].draw(s, look, w, h, scale, draw);
            s.fade(&self.sheets[1 - old].sprite, h!("Opacity"), 0.25, 1.0, 110.0)?;
            s.glide(&self.sheets[old].sprite, h!("Opacity"), 0.0, 60.0)?;
        } else {
            self.sheets[self.up.get()].draw(s, look, w, h, scale, draw);
            if swap || !self.is_shown.get() { for (i, v) in self.sheets.iter().enumerate() { let _ = v.sprite.StopAnimation(h!("Opacity")); v.sprite.SetOpacity((i == self.up.get()) as u8 as f32)?; } }
        }
        Ok(())
    }

    fn show_sign(&self, s: &Stage, look: &Look, t: &Put) -> Result<()> {
        let Some(m) = t.sign else { self.sign.SetIsVisible(false)?; self.mark.set(None); return Ok(()) };
        self.sign.SetIsVisible(true)?;
        let px = t.sign_size.round() as i32;
        let dress = (m, px, look.is_rtl);
        if *self.sign_dress.borrow() == Some(dress) { return Ok(()); }
        self.sign_dress.replace(Some(dress));
        let was = self.mark.replace(Some(m));
        let scale = px as f32 / 24.0;
        let place = R::new(0.0, 0.0, 24.0, 24.0);
        let turns = m == Mark::Ring || m == Mark::Behind;
        let is_arc = |d: &str| d == mark::ARC || d == mark::WIDE_ARC;
        self.bars_seen.SetIsVisible(m == Mark::Bars)?;
        self.still.sprite.SetIsVisible(m != Mark::Bars)?;
        self.arc.sprite.SetIsVisible(turns)?;
        let middle = Vector3 { x: px as f32 / 2.0, y: px as f32 / 2.0, z: 0.0 };
        if m == Mark::Bars {
            self.bars_seen.SetSize(v2(px as f32, px as f32))?;
            for b in &self.bar_shapes { b.SetStrokeThickness(3.4 * scale)?; }
            self.loud.set(-1.0);
            self.level(s, 0.0)?;
        } else {
            let parts = mark::parts(m);
            self.still.draw(s, look, px, px, scale, |p| for (d, ink, line) in parts.iter().filter(|x| !turns || !is_arc(x.0)) { p.shape(d, place, look.of(*ink), *line); });
            if turns { self.arc.draw(s, look, px, px, scale, |p| for (d, ink, line) in parts.iter().filter(|x| is_arc(x.0)) { p.shape(d, place, look.of(*ink), *line); }); }
        }
        let arc: CompositionObject = self.arc.sprite.cast()?;
        if turns && s.moves.get() {
            self.arc.sprite.SetCenterPoint(middle)?;
            let a = s.c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(0.0, 0.0, &s.straight)?;
            a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &s.straight)?;
            a.SetDuration(Stage::long(if m == Mark::Behind { 6000.0 } else { 950.0 }))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            arc.StartAnimation(h!("RotationAngleInDegrees"), &a)?;
        } else { let _ = arc.StopAnimation(h!("RotationAngleInDegrees")); }
        // A new sign comes forward a little, so that it is seen that something has changed.
        if was.is_some_and(|w| w != m) && s.moves.get() {
            self.sign.SetCenterPoint(middle)?;
            s.glide3(&self.sign, h!("Scale"), Some(Vector3 { x: 0.55, y: 0.55, z: 1.0 }), Vector3 { x: 1.0, y: 1.0, z: 1.0 }, 200.0)?;
        }
        Ok(())
    }
    /// How loud it is, 0 to 1. In silence the bars breathe by themselves, so that it is seen that somebody listens.
    pub fn level(&self, s: &Stage, v: f32) -> Result<()> {
        if self.mark.get() != Some(Mark::Bars) { return Ok(()); }
        let v = if v < 0.04 { 0.0 } else { v.clamp(0.0, 1.0).sqrt() };
        let was = self.loud.replace(v);
        if was == v { return Ok(()); }
        let Some((_, px, _)) = *self.sign_dress.borrow() else { return Ok(()) };
        let f = px as f32 / 24.0;
        for (i, b) in self.bars.iter().enumerate() {
            let (x, rest, loud) = ([5.0, 12.0, 19.0][i], [4.0, 8.0, 5.0][i], [14.0, 19.0, 12.0][i]);
            let ends = |h: f32| (v2(x * f, (12.0 - h / 2.0) * f), v2(x * f, (12.0 + h / 2.0) * f));
            let o: CompositionObject = b.cast()?;
            if !s.moves.get() { let (a, z) = ends(if v > 0.25 { loud } else { rest }); b.SetStart(a)?; b.SetEnd(z)?; continue; }
            if v > 0.0 { let (a, z) = ends(rest + (loud - rest) * v); s.glide2(&o, h!("Start"), None, a, 100.0)?; s.glide2(&o, h!("End"), None, z, 100.0)?; continue; }
            let calm = s.c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.55, 1.0))?;
            for (what, at) in [(h!("Start"), [ends(rest).0, ends(rest * 0.45).0]), (h!("End"), [ends(rest).1, ends(rest * 0.45).1])] {
                let a = s.c.CreateVector2KeyFrameAnimation()?;
                a.InsertKeyFrameWithEasingFunction(0.0, at[0], &calm)?;
                a.InsertKeyFrameWithEasingFunction(0.5, at[1], &calm)?;
                a.InsertKeyFrameWithEasingFunction(1.0, at[0], &calm)?;
                a.SetDuration(Stage::long(1500.0 + 260.0 * i as f32))?;
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                o.StartAnimation(what, &a)?;
            }
        }
        Ok(())
    }
}
