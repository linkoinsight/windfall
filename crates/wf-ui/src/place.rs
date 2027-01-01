//! Where the capsule stands: always whole inside the part of the screen that programs may use.
use wf_base::shape::Rect;

/// `at` is a share of the work area: across to its middle, and down to its upper edge, or to its lower one when it stands in the lower half and grows upward.
pub fn place(work: Rect, w: i32, h: i32, at: Option<(f32, f32)>, gap: i32) -> (Rect, bool) {
    let (across, down) = at.filter(|(a, d)| a.is_finite() && d.is_finite()).map_or((0.5, None), |(a, d)| (a.clamp(0.0, 1.0), Some(d.clamp(0.0, 1.0))));
    let is_low = down.is_some_and(|d| d > 0.5);
    let x = work.x + (across * work.w as f32).round() as i32 - w / 2;
    let y = match down { None => work.y + gap, Some(d) => { let edge = work.y + (d * work.h as f32).round() as i32; if is_low { edge - h } else { edge } } };
    let within = |v: i32, from: i32, size: i32, all: i32| { let g = if size + 2 * gap <= all { gap } else { ((all - size) / 2).max(0) }; v.clamp(from + g, (from + all - size - g).max(from + g)) };
    (Rect::new(within(x, work.x, w, work.w), within(y, work.y, h, work.h), w, h), is_low)
}
/// The share to keep when it has been let go of there.
pub fn share(work: Rect, r: Rect) -> (f32, f32) {
    let four = |v: f32| (v * 10_000.0).round() / 10_000.0;
    let (mx, my) = r.middle();
    let is_low = my > work.y + work.h / 2;
    let down = (if is_low { r.bottom() } else { r.y } - work.y) as f32 / work.h.max(1) as f32;
    (four((mx - work.x) as f32 / work.w.max(1) as f32), four(if is_low { down.clamp(0.5001, 1.0) } else { down.clamp(0.0, 0.5) }))
}

/// Where the words of a ring go: above it, below when there is no room, and never off the screen. All in points; `gap` is 6 units.
pub fn label(screen: Rect, at: Rect, w: i32, h: i32, gap: i32) -> (i32, i32) {
    let y = if at.y - screen.y >= h + 2 * gap { at.y - h - gap } else if screen.bottom() - at.bottom() >= h + 2 * gap { at.bottom() + gap } else { screen.y + gap };
    let x = (at.middle().0 - w / 2).clamp(screen.x + gap, (screen.right() - w - gap).max(screen.x + gap));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_on_every_screen() {
        for work in [Rect::new(0, 0, 1920, 1032), Rect::new(-2560, -300, 2560, 1400), Rect::new(1920, 0, 800, 480), Rect::new(0, 0, 400, 300)] {
            for (w, h) in [(38, 38), (440, 38), (440, 600), (660, 250)] {
                for a in [None, Some((0.5, 0.0)), Some((0.92, 0.1)), Some((1.0, 1.0)), Some((0.0, 0.51)), Some((0.3, 0.5)), Some((f32::NAN, 2.0)), Some((9.0, -4.0))] {
                    let (r, _) = place(work, w, h, a, 10);
                    if w <= work.w { assert!(r.x >= work.x && r.right() <= work.right(), "{work:?} {w} {a:?}: {r:?}"); }
                    if h <= work.h { assert!(r.y >= work.y && r.bottom() <= work.bottom(), "{work:?} {h} {a:?}: {r:?}"); } else { assert_eq!(r.y, work.y, "its beginning is seen"); }
                }
            }
        }
        assert_eq!(place(Rect::new(0, 0, 1000, 800), 440, 38, None, 10), (Rect::new(280, 10, 440, 38), false));
        assert_eq!(place(Rect::new(0, 0, 1000, 800), 440, 100, Some((0.5, 0.9)), 10), (Rect::new(280, 620, 440, 100), true));
    }
    #[test]
    fn stays_where_it_was_let_go() {
        let work = Rect::new(-100, 50, 1700, 900);
        for (x, y) in [(0, 60), (700, 300), (900, 700), (300, 880)] { let r = Rect::new(x, y, 440, 38); let (back, _) = place(work, 440, 38, Some(share(work, r)), 10); assert!((back.x - r.x).abs() <= 1 && (back.y - r.y).abs() <= 1, "{r:?} {back:?}"); }
    }
    #[test]
    fn words_of_a_ring_can_be_read() {
        let s = Rect::new(0, 0, 1000, 700);
        assert_eq!(label(s, Rect::new(400, 300, 100, 30), 200, 27, 6), (350, 267));
        assert_eq!(label(s, Rect::new(0, 5, 20, 20), 200, 27, 6), (6, 31));
        assert_eq!(label(s, Rect::new(950, 300, 100, 30), 200, 27, 6), (794, 267));
        assert_eq!(label(s, Rect::new(0, 0, 1000, 700), 200, 27, 6), (400, 6));
    }
}
