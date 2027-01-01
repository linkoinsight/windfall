//! What points at things: rings with words, a tip, and our own pointer. The mouse goes through all of it.
use crate::gfx::{R, Set, Words};
use crate::host::Float;
use crate::look::{Ink, Rgba};
use crate::run::Env;
use crate::stage::{Sheet, v3};
use crate::win::{self, Screen};
use crate::{Ring, mark, place};
use std::rc::Rc;
use wf_base::shape::Rect;
use windows::Foundation::Numerics::Vector3;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, h};

fn screen_at(x: i32, y: i32) -> Option<Screen> { win::screen(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }) }
fn all_screens() -> Rect { let m = |i| unsafe { GetSystemMetrics(i) }; Rect::new(m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)) }
/// Words for a pill, set in at most three lines.
fn words(env: &Env, t: &str, most: f32, ink: Ink) -> Option<Rc<Set>> { let f = env.look.text; env.stage.g.set(&Words { text: wf_base::text::one_line(t, 400), size: 13.0 * f, line: 18.0 * f, most: 3, ink, ..Default::default() }, most * f, &env.look) }

pub struct Rings { all: Vec<(Ring, Float)>, colour: Ink }
impl Rings {
    pub fn new(colour: Ink) -> Rings { Rings { all: Vec::new(), colour } }
    pub fn windows(&self) -> impl Iterator<Item = isize> + '_ { self.all.iter().map(|r| r.1.hwnd.0 as isize) }
    pub fn places(&self) -> Vec<Rect> { self.all.iter().map(|r| r.0.at).collect() }
    /// One that is where it was is let be, so that nothing blinks while the others go on.
    pub fn set(&mut self, env: &Env, want: Vec<Ring>, colour: Ink) {
        let mut old = std::mem::take(&mut self.all);
        if std::mem::replace(&mut self.colour, colour) != colour { old.clear(); }
        for r in want.into_iter().filter(|r| !r.at.is_empty()).take(40) {
            let kept = old.iter().position(|o| o.0 == r).map(|i| old.swap_remove(i).1);
            let is_kept = kept.is_some();
            let Some(mut f) = kept.or_else(|| Float::new(env).ok()) else { continue };
            if !is_kept { draw_ring(env, &mut f, &r, colour); }
            self.all.push((r, f));
        }
    }
    pub fn again(&mut self, env: &Env) { for (r, f) in &mut self.all { win::hide_from_pictures(f.hwnd, !env.looks.in_captures); draw_ring(env, f, r, self.colour); } }
}
fn draw_ring(env: &Env, f: &mut Float, r: &Ring, colour: Ink) {
    let (mx, my) = r.at.middle();
    let Some(s) = screen_at(mx, my) else { return };
    let (z, look) = (s.scale, &env.look);
    let px = |v: f32| (v * z).round() as i32;
    // A little outside of the thing, and never so small that it is not seen.
    let grown = |at: i32, size: i32| { let to = (size + px(10.0)).max(px(28.0)); (at - (to - size) / 2, to) };
    let ((x, w), (y, h)) = (grown(r.at.x, r.at.w), grown(r.at.y, r.at.h));
    let is_round = w.max(h) <= px(60.0) && (w - h).abs() <= px(10.0);
    let ring = if is_round { let d = w.max(h); Rect::new(mx - d / 2, my - d / 2, d, d) } else { Rect::new(x, y, w, h) };
    // As much of it as lies on the screen: a thing that fills it is ringed along its edges.
    let inside = Rect::new(s.all.x + px(2.0), s.all.y + px(2.0), s.all.w - px(4.0), s.all.h - px(4.0));
    let ring = if is_round { ring } else { ring.both(&inside) };
    let on = match colour { Ink::Care => Ink::OnCare, Ink::Grave => Ink::OnGrave, _ => Ink::OnLeaf };
    let said = (!r.text.trim().is_empty()).then(|| words(env, &r.text, 300.0, on)).flatten();
    let label = said.as_ref().map(|t| { let (w, h) = (px(t.w + 24.0), px(t.h + 10.0)); let (x, y) = place::label(s.all, ring, w, h, px(6.0)); Rect::new(x, y, w, h) });
    let pad = px(8.0);
    let (l, t, e, b) = label.map_or((ring.x, ring.y, ring.right(), ring.bottom()), |p| (ring.x.min(p.x), ring.y.min(p.y), ring.right().max(p.right()), ring.bottom().max(p.bottom())));
    let at = Rect::new(l - pad, t - pad, e - l + 2 * pad, b - t + 2 * pad);
    let to = |r: Rect| R::new((r.x - at.x) as f32 / z, (r.y - at.y) as f32 / z, r.w as f32 / z, r.h as f32 / z);
    let is_later = r.is_later;
    f.show(env, at, z, |p| {
        p.faded(R::new(0.0, 0.0, at.w as f32 / z, at.h as f32 / z), if is_later { 0.5 } else { 1.0 }, || {
            let r = to(ring);
            let radius = if is_round { r.w / 2.0 } else { 9.0 };
            // Something dark and something light beside the colour, so that it is seen on whatever it lies.
            p.edge(r.inset(-2.0), radius + 2.0, 7.0, Rgba(0x30000000));
            p.edge(r.inset(-1.0), radius + 1.0, 5.0, Rgba(0xF0FFFFFF));
            p.edge(r, radius, 3.0, look.of(colour));
        });
        // What comes later is quieter, but its words are as easy to read.
        if let (Some(t), Some(l)) = (&said, label) {
            let l = to(l);
            let radius = (l.h / 2.0).min(14.0);
            for d in 1..6 { p.fill(l.inset(-(d as f32)).moved(0.0, 1.0), radius + d as f32, Rgba(0x0D000000)); }
            p.fill(l, radius, look.of(if is_later { Ink::Menu } else { colour }));
            if is_later { p.edge(l, radius, 1.0, look.of(Ink::Rim)); }
            p.text(t, l.x + 12.0, l.y + 4.0, look.of(if is_later { Ink::Text } else { on }));
        }
    });
}

/// What a button does, when the pointer has rested on it for a while.
#[derive(Default)]
pub struct Tip { float: Option<Float>, now: Option<(String, Rect)>, since: f64, is_up: bool }
impl Tip {
    pub fn window(&self) -> Option<isize> { self.float.as_ref().map(|f| f.hwnd.0 as isize) }
    /// Says when it wants to be asked again.
    pub fn turn(&mut self, env: &Env, want: Option<(String, Rect)>) -> Option<f64> {
        const REST: f64 = 0.55;
        let now = env.now();
        if want != self.now { if std::mem::take(&mut self.is_up) && let Some(f) = &self.float { f.hide(); } (self.now, self.since) = (want, now); }
        if self.is_up { return None; }
        let (t, near) = self.now.as_ref()?;
        if now - self.since < REST { return Some(self.since + REST - now); }
        self.is_up = true;
        let s = screen_at(near.x, near.y)?;
        if self.float.is_none() { self.float = Float::new(env).ok(); }
        let said = words(env, t, 300.0, Ink::Text)?;
        let z = s.scale;
        let px = |v: f32| (v * z).ceil() as i32;
        let (w, h, gap, pad) = (px(said.w + 20.0), px(said.h + 11.0), px(6.0), px(10.0));
        // Below what it is about: at the top of the screen there is nothing above.
        let y = if near.bottom() + gap + h <= s.work.bottom() { near.bottom() + gap } else { near.y - gap - h };
        let x = (near.middle().0 - w / 2).clamp(s.work.x + gap, (s.work.right() - w - gap).max(s.work.x + gap));
        self.float.as_mut()?.show(env, Rect::new(x - pad, y - pad, w + 2 * pad, h + 2 * pad), z, |p| {
            let r = R::new(10.0, 10.0, w as f32 / z, h as f32 / z);
            for d in 1..9 { p.fill(r.inset(-(d as f32)).moved(0.0, 1.5), 5.0 + d as f32, Rgba(0x08000000)); }
            p.fill(r, 5.0, p.look.of(Ink::Menu));
            p.edge(r, 5.0, 1.0, p.look.of(if p.look.is_contrast { Ink::Text } else { Ink::Rim }));
            p.text(&said, r.x + 10.0, r.y + 5.0, p.look.of(Ink::Text));
        });
        None
    }
}

/// Our own pointer: it glides to where something is done, and a ring beats once there. The person's own stays where it is.
#[derive(Default)]
pub struct Pointer { float: Option<(Float, Sheet)>, at: Option<(i32, i32)>, until: f64, scale: f32 }
const SIDE: f32 = 64.0;
impl Pointer {
    pub fn window(&self) -> Option<isize> { self.float.as_ref().map(|f| f.0.hwnd.0 as isize) }
    pub fn go(&mut self, env: &Env, x: i32, y: i32) { if let Err(e) = self.gone(env, x, y) { env.failed("the pointer", &e); } }
    fn gone(&mut self, env: &Env, x: i32, y: i32) -> Result<()> {
        let z = screen_at(x, y).map_or(1.0, |s| s.scale);
        let s = &env.stage;
        let px = (SIDE * z) as i32;
        if self.float.is_none() {
            let (f, beat) = (Float::new(env)?, Sheet::new(s)?);
            f.root.Children()?.InsertAtBottom(&beat.sprite)?;
            (self.float, self.scale) = (Some((f, beat)), 0.0);
        }
        let Some((f, beat)) = &self.float else { return Ok(()) };
        if self.scale != z {
            self.scale = z;
            let (c, m) = (env.look.of(Ink::Leaf), SIDE / 2.0);
            f.sheet.draw(s, &env.look, px, px, z, |p| {
                let r = R::new(m, m, 27.0, 27.0);
                for d in [4.2, 2.6] { p.shape(mark::POINTER, r.moved(0.5, 1.4), Rgba(0x1E000000), Some(d)); }
                p.shape(mark::POINTER, r, Rgba(0xFFFFFFFF), Some(3.2));
                p.shape(mark::POINTER, r, c, None);
            });
            beat.draw(s, &env.look, px, px, z, |p| { let r = R::new(m - 18.0, m - 18.0, 36.0, 36.0); p.edge(r, 18.0, 4.0, Rgba(0x80FFFFFF)); p.edge(r.inset(0.8), 17.2, 2.4, c); });
        }
        let all = all_screens();
        let to = |(x, y): (i32, i32)| v3((x - all.x - px / 2) as f32, (y - all.y - px / 2) as f32);
        let mut here = POINT::default();
        let _ = unsafe { GetCursorPos(&mut here) };
        // It comes from where it was last, or from the person's own.
        let from = self.at.filter(|_| self.until > env.now()).unwrap_or((here.x, here.y));
        let is_same = from == (x, y);
        s.glide3(&f.sheet.sprite, h!("Offset"), Some(to(from)), to((x, y)), if is_same { 0.0 } else { 150.0 })?;
        beat.sprite.SetOffset(to((x, y)))?;
        beat.sprite.SetCenterPoint(Vector3 { x: px as f32 / 2.0, y: px as f32 / 2.0, z: 0.0 })?;
        let long = windows::Foundation::TimeSpan { duration: 5_200_000 };
        // One beat when it is there. Without movement the ring stands there until it goes.
        let moves = s.moves.get();
        let wait = if is_same || !moves { 0.0 } else { 0.28 };
        let a = s.c.CreateScalarKeyFrameAnimation()?;
        for (at, v) in [(wait, 0.0), (wait + 0.12, 1.0), (1.0, if moves { 0.0 } else { 1.0 })] { a.InsertKeyFrame(at, v)?; }
        a.SetDuration(long)?;
        beat.sprite.StartAnimation(h!("Opacity"), &a)?;
        if moves {
            let a = s.c.CreateVector3KeyFrameAnimation()?;
            for (at, v) in [(wait, 0.35), (1.0, 1.0)] { a.InsertKeyFrame(at, Vector3 { x: v, y: v, z: 1.0 })?; }
            a.SetDuration(long)?;
            beat.sprite.StartAnimation(h!("Scale"), &a)?;
        }
        let _ = f.root.StopAnimation(h!("Opacity"));
        f.root.SetOpacity(1.0)?;
        win::show(f.hwnd, Some(all));
        (self.at, self.until) = (Some((x, y)), env.now() + 1.7);
        Ok(())
    }
    pub fn turn(&mut self, env: &Env) -> Option<f64> {
        let (now, f) = (env.now(), &self.float.as_ref()?.0);
        if self.until == 0.0 { return None; }
        if now < self.until { return Some(self.until - now); }
        // First it fades, then it is gone.
        if now < self.until + 0.2 && env.look.moves { let _ = env.stage.glide(&f.root, h!("Opacity"), 0.0, 180.0); return Some(self.until + 0.21 - now); }
        f.hide();
        self.until = 0.0;
        None
    }
    /// Other colours, or another card to draw with.
    pub fn forget(&mut self) { *self = Pointer::default(); }
}
