//! Windfall's leaf and the signs beside it, on a grid of 24: what is going on, told at a glance and never by colour alone.
use crate::gfx::{Pen, R};
use crate::look::{Ink, Rgba};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mark {
    #[default] Leaf,
    /// Three bars that follow the voice.
    Bars,
    /// Goes round while there is work.
    Ring,
    Tick, Unsure, Undone, Clock,
    /// Can be made good again: a triangle. Cannot: a shield.
    Care, Grave,
    Wrong, Pause,
    /// Something is being made in the background: the leaf, and a ring that goes slowly round it.
    Behind,
}

pub const BLADE: &str = "M5.2 18.8|C3.4 11.2 8.8 4.4 20 4|C20.6 15.2 13.2 20.6 5.2 18.8|Z";
pub const STEM: &str = "M2.9 21.1|L5.8 18.2";
pub const VEIN: &str = "M6 18|L13.6 10.4";
pub const SMALL_BLADE: &str = "M8 15.8|C7 11.6 10.1 7.6 16.6 7.4|C16.9 13.8 12.6 16.8 8 15.8|Z";
pub const SMALL_STEM: &str = "M6.7 17.1|L8.4 15.4";
pub const ROUND: &str = "O12 12 9.2";
/// A quarter of the ring.
pub const ARC: &str = "M12 2.8|C17.08 2.8 21.2 6.92 21.2 12";
/// The same, further out, with room for the leaf inside.
pub const WIDE: &str = "O12 12 11.1";
pub const WIDE_ARC: &str = "M12 0.9|C18.13 0.9 23.1 5.87 23.1 12";
pub const TICK: &str = "M4.5 12.8|L9.8 18|L19.8 6.6";
pub const QUERY: &str = "M8.4 8.9|C8.6 6.6 10.2 5.4 12.1 5.4|C14.2 5.4 15.8 6.7 15.8 8.7|C15.8 11.5 12.1 11.6 12.1 14.4|M12.1 18.55|L12.1 18.6";
pub const BACK: &str = "M8.2 4.6|L4 8.8|L8.2 13|M4.4 8.8|L14.2 8.8|C17.6 8.8 20 11.1 20 14|C20 17 17.6 19.2 14.2 19.2|L9 19.2";
pub const HANDS: &str = "M12 6.6|L12 12.2|L15.8 14.4";
pub const TRIANGLE: &str = "M12 4|L21.3 20|L2.7 20|Z";
pub const SHIELD: &str = "M12 2.6|L20.4 5.4|L20.4 11.4|C20.4 16.4 17 19.9 12 21.6|C7 19.9 3.6 16.4 3.6 11.4|L3.6 5.4|Z";
pub const LONG: &str = "M12 9.6|L12 14.2|M12 17.4|L12 17.45";
pub const HIGH: &str = "M12 7.6|L12 12.8|M12 16.5|L12 16.55";
pub const SLIP: &str = "M8.6 8.6|L15.4 15.4|M15.4 8.6|L8.6 15.4";
pub const BLOCKS: &str = "M8 6|L8 18|M16 6|L16 18";
pub const POINTER: &str = "M0 0|L0 17|L4.6 12.9|L7.7 19.7|L10.9 18.3|L7.9 11.7|L13.8 11.4|Z";

/// What a sign is made of: a shape, its colour, and how thick the line is when it is one.
pub fn parts(m: Mark) -> &'static [(&'static str, Ink, Option<f32>)] {
    use Ink::*;
    match m {
        Mark::Leaf => &[(BLADE, Leaf, None), (STEM, Leaf, Some(1.9)), (VEIN, Glass, Some(1.5))],
        Mark::Bars => &[("M5 9|L5 15", Leaf, Some(3.6)), ("M12 6.5|L12 17.5", Leaf, Some(3.6)), ("M19 8.5|L19 15.5", Leaf, Some(3.6))],
        Mark::Ring => &[(ROUND, LeafWash, Some(2.8)), (ARC, Leaf, Some(2.8))],
        Mark::Tick => &[(TICK, Leaf, Some(2.6))],
        Mark::Unsure => &[(QUERY, Care, Some(2.4))],
        Mark::Undone => &[(BACK, Soft, Some(2.2))],
        Mark::Clock => &[(ROUND, Soft, Some(2.0)), (HANDS, Soft, Some(2.0))],
        Mark::Care => &[(TRIANGLE, Care, None), (TRIANGLE, Care, Some(2.6)), (LONG, OnCare, Some(2.2))],
        Mark::Grave => &[(SHIELD, Grave, None), (SHIELD, Grave, Some(2.0)), (HIGH, OnGrave, Some(2.3))],
        Mark::Wrong => &[(ROUND, Grave, None), (SLIP, OnGrave, Some(2.2))],
        Mark::Behind => &[(WIDE, LeafWash, Some(1.6)), (SMALL_BLADE, Leaf, None), (SMALL_STEM, Leaf, Some(1.3)), (WIDE_ARC, Leaf, Some(1.6))],
        Mark::Pause => &[(BLOCKS, Soft, Some(3.8))],
    }
}
pub fn draw(p: &Pen, m: Mark, r: R) { for (d, ink, line) in parts(m) { p.shape(d, r, p.look.of(*ink), *line); } }

/// The leaf as on the icon: light falls on it from above.
pub fn icon(p: &Pen, r: R) {
    if p.look.is_contrast { return draw(p, Mark::Leaf, r); }
    let (Some(blade), Some(stem)) = (p.g.path(BLADE), p.g.path(STEM)) else { return };
    // SAFETY: as in gfx.rs.
    let _: windows::core::Result<()> = (|| unsafe {
        use windows::core::Interface;
        let mut old = Matrix3x2::default();
        p.dc.GetTransform(&mut old);
        let stops = p.dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&[D2D1_GRADIENT_STOP { position: 0.0, color: Rgba(0xFF52D996).d2d() }, D2D1_GRADIENT_STOP { position: 1.0, color: Rgba(0xFF189A5B).d2d() }], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let b = p.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: 7.0, y: 6.0 }, endPoint: Vector2 { x: 16.0, y: 18.0 } }, None, &stops)?;
        p.dc.SetTransform(&(Matrix3x2 { m11: r.w / 24.0, m12: 0.0, m21: 0.0, m22: r.h / 24.0, m31: r.x, m32: r.y } * old));
        p.dc.FillGeometry(&blade, &b, None);
        p.dc.DrawGeometry(&stem, &b, 2.1, &p.g.round);
        p.dc.SetTransform(&old);
        Ok(())
    })();
    p.shape(VEIN, r, Rgba(0xFFFFFFFF), Some(1.6));
}

impl From<crate::Sign> for Mark {
    fn from(s: crate::Sign) -> Mark { match s { crate::Sign::None => Mark::Leaf, crate::Sign::Done => Mark::Tick, crate::Sign::Unsure => Mark::Unsure, crate::Sign::Trouble => Mark::Wrong, crate::Sign::Undone => Mark::Undone, crate::Sign::Time => Mark::Clock, crate::Sign::Paused => Mark::Pause } }
}
