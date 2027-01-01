//! One tree of controls in one window, and the hands on it: the pointer, the wheel, the keyboard. It says what was asked for; what that leads to is somebody else's to know.
use crate::field::Field;
use crate::gfx::{Gfx, Pen, R};
use crate::kit::*;
use crate::look::Look;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Default)]
pub struct Texts(pub RefCell<HashMap<Id, Field>>);
impl Fields for Texts {
    fn height(&self, id: Id, width: f32) -> f32 { self.0.borrow().get(&id).map_or(20.0, |f| f.height(width)) }
    fn draw(&self, id: Id, pen: &Pen, at: R) { if let Some(f) = self.0.borrow().get(&id) { f.draw(pen, at); } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hand { #[default] Arrow, Finger, Text }
/// What a press landed on.
#[derive(Debug, Clone, PartialEq)]
pub enum Press { /** Nothing that can be pressed. */ Empty, Control(Id), Field(Id, f32, f32), Thumb }

#[derive(Default)]
pub struct Board { pub tree: Node, pub spots: Vec<Spot>, pub hands: Hands, pub moves: Moves, pub scrolls: RefCell<HashMap<Id, Scroll>>, pub texts: Texts, pub scale: f32, pub is_new: bool, /** What scrolls stands somewhere else than when its places were found. */ is_off: bool, /** And whoever was told of the places has not heard of that yet. */ pub is_untold: bool, thumb: Option<(Id, f32, f32)>, pub held: Option<Id>, last: Option<Instant>, /** Where the pointer was, so that what comes under it is lit without it moving. */ at: Option<(f32, f32)> }

impl Board {
    pub fn new(scale: f32) -> Board { Board { scale, ..Default::default() } }
    pub fn kit<'a>(&'a self, g: &'a Gfx, look: &'a Look) -> Kit<'a> { self.moves.is_on.set(look.moves); Kit { g, look, scale: self.scale, fields: &self.texts, moves: &self.moves, scrolls: &self.scrolls, hands: self.hands } }
    /// A tree that has been laid out already.
    pub fn take(&mut self, tree: Node, g: &Gfx, look: &Look) {
        self.tree = tree;
        self.find(g, look);
        let there = |i: Id| self.spots.iter().any(|s| s.id == i);
        let (focus, held) = (self.hands.focus, self.held);
        if focus != 0 && !there(focus) { self.hands.focus = 0; }
        if held.is_some_and(|h| !there(h)) { self.held = None; self.hands.press = 0; }
        self.is_new = true;
        self.hover();
    }
    fn find(&mut self, g: &Gfx, look: &Look) { let mut spots = Vec::new(); self.kit(g, look).spots(&self.tree, &mut spots); self.spots = spots; }
    pub fn draw(&mut self, pen: &Pen) {
        if std::mem::take(&mut self.is_off) { self.find(pen.g, pen.look); self.hover(); self.is_untold = true; }
        self.moves.now.set(Instant::now());
        self.moves.busy.set(false);
        self.kit(pen.g, pen.look).draw(&self.tree, pen);
        self.texts.0.borrow().values().for_each(Field::settle);
        // What glides wants the next picture as much as a colour that changes.
        self.is_new = self.moves.busy.get() || self.scrolls.borrow().values().any(|s| s.at != s.to);
    }

    fn is_control(s: &Spot) -> bool { (s.act != Act::No && !s.say.is_off) || matches!(s.say.role, Role::Edit | Role::Search) }
    pub fn at(&self, x: f32, y: f32) -> Option<&Spot> { self.spots.iter().rev().find(|s| Self::is_control(s) && s.seen.has(x, y)) }
    pub fn spot(&self, i: Id) -> Option<&Spot> { self.spots.iter().find(|s| s.id == i) }
    /// Words of help for what the pointer rests on.
    pub fn tip(&self) -> Option<&Spot> { self.spots.iter().find(|s| s.id == self.hands.over && !s.tip.is_empty()) }
    fn hover(&mut self) {
        let over = self.at.and_then(|(x, y)| self.at(x, y).map(|s| s.id).or_else(|| self.bar(x, y).map(|b| b.0))).unwrap_or(0);
        if over != self.hands.over { self.hands.over = over; self.is_new = true; }
    }
    /// The bar beside what scrolls, when the pointer is on it.
    fn bar(&self, x: f32, y: f32) -> Option<(Id, R, Scroll)> { bars(&self.tree, &self.scrolls.borrow()).into_iter().find(|(_, r, _)| (x - r.right() + 5.0).abs() < 8.0 && y >= r.y && y <= r.bottom()) }
    pub fn moved(&mut self, x: f32, y: f32) -> Hand {
        self.at = Some((x, y));
        if let Some((i, from, start)) = self.thumb {
            if let Some(s) = self.scrolls.borrow_mut().get_mut(&i) { s.at = (start + (y - from) * (s.view + s.most) / (s.view - 8.0).max(1.0)).clamp(0.0, s.most); s.to = s.at; }
            (self.is_new, self.is_off) = (true, true);
            return Hand::Arrow;
        }
        self.hover();
        match self.at(x, y) { Some(s) if matches!(s.say.role, Role::Edit | Role::Search) => Hand::Text, Some(s) if s.say.role == Role::Link => Hand::Finger, _ => Hand::Arrow }
    }
    pub fn left(&mut self) { self.at = None; if self.hands.over != 0 { self.hands.over = 0; self.is_new = true; } }
    pub fn down(&mut self, x: f32, y: f32) -> Press {
        self.at = Some((x, y));
        self.is_new = true;
        self.hands.by_key = false;
        if let Some((i, r, s)) = self.bar(x, y) {
            let (track, high) = (r.h - 8.0, ((r.h - 8.0) * s.view / (s.view + s.most)).max(24.0));
            let top = r.y + 4.0 + (track - high) * s.at / s.most.max(1.0);
            // Beside the thumb: a page that way, as everywhere.
            if y >= top && y <= top + high { self.thumb = Some((i, y, s.at)); self.hands.press = sub(i, "bar"); } else { self.scroll(i, if y < top { -s.view * 0.9 } else { s.view * 0.9 }); }
            return Press::Thumb;
        }
        let Some(s) = self.at(x, y) else { return Press::Empty };
        let (i, r, is_field) = (s.id, s.at, matches!(s.say.role, Role::Edit | Role::Search));
        self.hands.focus = i;
        if is_field { return Press::Field(i, x - r.x, y - r.y); }
        (self.hands.press, self.held, self.hands.over) = (i, Some(i), i);
        Press::Control(i)
    }
    /// A press counts when it is let go on the same thing.
    pub fn up(&mut self, x: f32, y: f32) -> Option<(Id, Act)> {
        self.is_new = true;
        self.thumb = None;
        self.hands.press = 0;
        let i = self.held.take()?;
        self.at(x, y).filter(|s| s.id == i).map(|s| (s.id, s.act.clone()))
    }
    pub fn let_go(&mut self) { self.thumb = None; self.held = None; self.hands.press = 0; self.is_new = true; }

    fn scroll(&self, i: Id, by: f32) -> bool { self.scrolls.borrow_mut().get_mut(&i).is_some_and(|s| { let to = (s.to + by).clamp(0.0, s.most); let is_other = to != s.to; s.to = to; is_other }) }
    pub fn wheel(&mut self, x: f32, y: f32, by: f32) {
        let over: Vec<Id> = bars(&self.tree, &self.scrolls.borrow()).into_iter().rev().filter(|(_, r, _)| r.has(x, y)).map(|b| b.0).collect();
        // One that is at its end lets the one round it go on.
        if over.into_iter().any(|i| self.scroll(i, -by)) { self.is_new = true; }
    }
    /// Lets what scrolls glide on. Called once for each picture.
    pub fn step(&mut self) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0.016, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.05);
        let mut busy = false;
        for s in self.scrolls.borrow_mut().values_mut() {
            if s.at == s.to { continue; }
            busy = true;
            s.at = if self.moves.is_on.get() && (s.to - s.at).abs() > 0.4 { s.at + (s.to - s.at) * (1.0 - (-dt / 0.045).exp()) } else { s.to };
        }
        if busy { (self.is_new, self.is_off) = (true, true); } else { self.last = None; }
    }
    /// Shows the whole of it, when it is somewhere that scrolls.
    pub fn reveal(&mut self, i: Id) {
        let Some(s) = self.spot(i).cloned() else { return };
        if s.scroll == 0 { return; }
        let view = bars_all(&self.tree).into_iter().find(|(b, _)| *b == s.scroll).map(|b| b.1);
        if let (Some(v), Some(c)) = (view, self.scrolls.borrow_mut().get_mut(&s.scroll)) {
            // What is found was laid out at the place where the scrolling is now.
            let (top, bottom) = (s.at.y + c.at - c.to - v.y, s.at.bottom() + c.at - c.to - v.bottom());
            if top < 12.0 { c.to = (c.to + top - 12.0).clamp(0.0, c.most); } else if bottom > -12.0 { c.to = (c.to + bottom + 12.0).clamp(0.0, c.most); }
        }
        self.is_new = true;
    }

    /// Everything that can be reached with Tab, in the order it is read.
    pub fn order(&self) -> Vec<Id> { let mut v: Vec<Id> = Vec::new(); for s in &self.spots { if Self::is_control(s) && !v.contains(&s.id) { v.push(s.id); } } v }
    pub fn next(&mut self, back: bool) {
        let all = self.order();
        if all.is_empty() { return; }
        let n = all.len();
        let at = all.iter().position(|i| *i == self.hands.focus);
        let to = match at { None => if back { n - 1 } else { 0 }, Some(a) => (a + if back { n - 1 } else { 1 }) % n };
        self.go_to(all[to]);
    }
    pub fn go_to(&mut self, i: Id) { self.hands.focus = i; self.hands.by_key = true; self.is_new = true; self.reveal(i); }
    /// What the key does here: Tab goes on, arrows go to the next of the same kind, or scroll; space and Enter press.
    pub fn key(&mut self, vk: VIRTUAL_KEY, shift: bool, is_rtl: bool) -> Option<Option<(Id, Act)>> {
        let focus = self.spot(self.hands.focus).cloned();
        let in_field = focus.as_ref().is_some_and(|s| matches!(s.say.role, Role::Edit | Role::Search));
        match vk {
            VK_TAB => { self.next(shift); Some(None) }
            VK_RETURN | VK_SPACE if !in_field => { let s = focus?; self.hands.by_key = true; self.is_new = true; Some((s.act != Act::No && !s.say.is_off).then_some((s.id, s.act))) }
            VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT if !in_field => {
                let back = vk == VK_UP || vk == if is_rtl { VK_RIGHT } else { VK_LEFT };
                if let Some(f) = &focus && matches!(f.say.role, Role::Tab | Role::MenuItem | Role::Item) {
                    let same: Vec<Id> = self.spots.iter().filter(|s| Self::is_control(s) && s.say.role == f.say.role).map(|s| s.id).collect();
                    if let Some(a) = same.iter().position(|i| *i == f.id) { let n = same.len(); self.go_to(same[(a + if back { n - 1 } else { 1 }) % n]); return Some(None); }
                }
                if vk == VK_UP || vk == VK_DOWN { self.page(if back { -48.0 } else { 48.0 }); return Some(None); }
                None
            }
            VK_PRIOR => { self.page(-0.9); Some(None) }
            VK_NEXT => { self.page(0.9); Some(None) }
            VK_HOME if !in_field => { self.page(-1e6); Some(None) }
            VK_END if !in_field => { self.page(1e6); Some(None) }
            _ => None,
        }
    }
    /// Scrolls where the focus is, or else the largest there is. Below 1 it is that much of a page.
    fn page(&mut self, by: f32) {
        let all = bars_all(&self.tree);
        let i = self.spot(self.hands.focus).map(|s| s.scroll).filter(|s| *s != 0).or_else(|| all.iter().max_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h))).map(|b| b.0));
        if let Some(i) = i { let view = self.scrolls.borrow().get(&i).map_or(300.0, |s| s.view); self.scroll(i, if by.abs() < 1.0 { by * view } else { by }); self.is_new = true; }
    }
    pub fn tick(&mut self) { if self.texts.0.borrow().values().any(|f| { f.tick(); f.is_new() }) { self.is_new = true; } }
    /// When something has to be drawn again without anybody touching it: a caret that blinks.
    pub fn next_text(&self) -> Option<Instant> { self.texts.0.borrow().values().filter(|f| f.has_focus).filter_map(|f| f.next()).min() }
}
type Bars = Vec<(Id, R, Scroll)>;
/// What scrolls and has more than it shows.
fn bars(n: &Node, s: &HashMap<Id, Scroll>) -> Bars { bars_all(n).into_iter().filter_map(|(i, r)| s.get(&i).filter(|s| s.most > 0.5).map(|s| (i, r, *s))).collect() }
fn bars_all(n: &Node) -> Vec<(Id, R)> { let mut v = Vec::new(); if n.scrolls { v.push((n.id, n.at)); } for k in &n.kids { v.extend(bars_all(k)); } v }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Ink;
    fn board(g: &Gfx, look: &Look) -> Board {
        let mut b = Board { scale: 1.0, ..Default::default() };
        let line = |i: usize| row(vec![text(format!("line {i}"), 14.0, Ink::Text)]).pad(0.0, 10.0, 0.0, 10.0).on(id(&format!("b{i}")), Act::Tell(crate::Did::Button(i.to_string())), Role::Button, format!("line {i}"));
        let mut n = col((0..20).map(line).collect()).scrolls(id("list")).max(0.0, 200.0);
        b.kit(g, look).lay(&mut n, 0.0, 0.0, 300.0, None);
        b.take(n, g, look);
        b
    }
    #[test]
    fn a_press_counts_only_where_it_began() {
        let (g, look) = (Gfx::new(true).unwrap(), Look::plain(true));
        let mut b = board(&g, &look);
        assert_eq!(b.down(10.0, 10.0), Press::Control(id("b0")));
        assert_eq!(b.up(10.0, 60.0), None);
        b.down(10.0, 60.0);
        assert_eq!(b.up(12.0, 62.0), Some((id("b1"), Act::Tell(crate::Did::Button("1".into())))));
        // What is scrolled out of sight cannot be pressed.
        assert!(b.at(10.0, 230.0).is_none());
    }
    /// In sight, scrolled away or not on the page at all: once the picture is made there is nothing more to draw until something happens. With the keyboard in it, that is its caret.
    #[test]
    fn a_field_nobody_writes_in_lets_the_window_rest() {
        let _one = crate::field::ONE.lock();
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (g, look) = (Gfx::new(true).unwrap(), Look::plain(true));
        for (above, is_there) in [(0, true), (20, true), (0, false)] {
            let mut b = Board { scale: 1.0, ..Default::default() };
            b.texts.0.borrow_mut().insert(id("write"), Field::new(Default::default(), "Write", "", false, 1.0, &look).unwrap());
            let mut lines: Vec<Node> = (0..above).map(|i| row(vec![text(format!("line {i}"), 14.0, Ink::Text)]).pad(0.0, 10.0, 0.0, 10.0)).collect();
            if is_there { lines.push(row(vec![Node { kind: Kind::Field, ..Default::default() }.id(id("write")).say(Role::Edit, "Write").grow()])); }
            let mut n = col(lines).scrolls(id("list")).max(0.0, 200.0);
            b.kit(&g, &look).lay(&mut n, 0.0, 0.0, 300.0, None);
            b.take(n, &g, &look);
            for has_keys in [false, true] {
                b.texts.0.borrow_mut().get_mut(&id("write")).unwrap().focus(has_keys);
                crate::still::sheet(&g, "rests", 300.0, 200.0, 1.0, |dc| b.draw(&Pen { g: &g, dc, look: &look }));
                let t = Instant::now();
                let mut pictures = 0;
                while t.elapsed().as_millis() < 300 { b.tick(); if b.is_new { pictures += 1; crate::still::sheet(&g, "rests", 300.0, 200.0, 1.0, |dc| b.draw(&Pen { g: &g, dc, look: &look })); } std::thread::sleep(std::time::Duration::from_millis(5)); }
                assert!(pictures <= has_keys as u32 * 2, "{pictures} pictures, {above} lines above it, on the page: {is_there}, with the keyboard: {has_keys}");
            }
        }
    }
    #[test]
    fn what_was_scrolled_glides_to_its_end_without_being_asked_again() {
        let (g, look) = (Gfx::new(true).unwrap(), Look::plain(true));
        let mut b = board(&g, &look);
        crate::still::sheet(&g, "glide", 300.0, 200.0, 1.0, |dc| {
            let p = Pen { g: &g, dc, look: &look };
            b.draw(&p);
            for _ in 0..3 { b.wheel(10.0, 10.0, -72.0); }
            let mut n = 0;
            while b.is_new && n < 500 { b.step(); b.draw(&p); n += 1; std::thread::sleep(std::time::Duration::from_millis(3)); }
            assert!(n > 3 && n < 500, "{n} pictures");
        });
        let s = b.scrolls.borrow()[&id("list")];
        assert_eq!((s.at, s.to), (216.0, 216.0));
        assert!(b.is_untold, "a screen reader is to hear of it");
        assert_eq!(b.spot(id("b0")).map(|s| s.seen.h), Some(0.0));
    }
    #[test]
    fn the_keyboard_reaches_everything_and_shows_it() {
        let (g, look) = (Gfx::new(true).unwrap(), Look { moves: false, ..Look::plain(true) });
        let mut b = board(&g, &look);
        for i in 0..20 { assert_eq!(b.key(VK_TAB, false, false), Some(None)); assert_eq!(b.hands.focus, id(&format!("b{i}"))); b.kit(&g, &look); b.step(); let n = std::mem::take(&mut b.tree); b.take(n, &g, &look); let s = b.spot(b.hands.focus).unwrap(); assert!(s.seen.h > 30.0, "{i}: {:?} of {:?}", s.seen, s.at); }
        assert_eq!(b.key(VK_RETURN, false, false), Some(Some((id("b19"), Act::Tell(crate::Did::Button("19".into()))))));
        b.key(VK_TAB, false, false);
        assert_eq!(b.hands.focus, id("b0"));
        b.key(VK_TAB, true, false);
        assert_eq!(b.hands.focus, id("b19"));
        b.wheel(10.0, 10.0, 48.0);
        b.step();
        assert!(b.scrolls.borrow()[&id("list")].at < b.scrolls.borrow()[&id("list")].most);
    }
}
