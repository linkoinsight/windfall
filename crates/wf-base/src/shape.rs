/// Physical pixels, on whichever screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect { Rect { x, y, w, h } }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn middle(&self) -> (i32, i32) { (self.x + self.w / 2, self.y + self.h / 2) }
    pub fn is_empty(&self) -> bool { self.w <= 0 || self.h <= 0 }
    pub fn has(&self, x: i32, y: i32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn both(&self, o: &Rect) -> Rect { let (x, y) = (self.x.max(o.x), self.y.max(o.y)); Rect { x, y, w: (self.right().min(o.right()) - x).max(0), h: (self.bottom().min(o.bottom()) - y).max(0) } }
}
