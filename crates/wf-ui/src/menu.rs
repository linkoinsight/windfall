//! A list that opens over everything: the choices of a setting, and what stands behind the leaf in the taskbar.
use crate::board::Board;
use crate::host::{Done, Host};
use crate::kit::*;
use crate::look::Ink;
use crate::run::Env;
use crate::win::{self, Ev};
use crate::{Did, TrayItem};
use std::collections::HashSet;
use wf_base::shape::Rect;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

#[derive(Debug, Clone, PartialEq)]
pub enum What { /** The choices of the row with this id. */ Choices { row: String, options: Vec<(String, String)>, chosen: String }, Tray(Vec<TrayItem>) }
pub struct Menu { pub host: Host, pub what: What, near: Rect, work: Rect, folds: HashSet<Id>, wide: f32, is_new: bool }

const LINE: f32 = 34.0;
pub fn choice_id(o: &str) -> Id { sub(id("choice"), o) }
fn item(inside: Vec<Node>, i: Id, a: Act, name: &str) -> Node { row(inside).gap(10.0).pad(11.0, 6.0, 12.0, 8.0).min(0.0, LINE).on(i, a, Role::MenuItem, name).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 5.0, ..Default::default() }) }
pub fn tree(w: &What, folds: &HashSet<Id>) -> Node {
    let lines = match w {
        What::Choices { options, chosen, .. } => options.iter().enumerate().map(|(n, (i, t))| { let on = i == chosen; item(vec![space(3.0, 16.0).fill(if on { Ink::Leaf } else { Ink::No }, 1.5), text(t.clone(), 14.0, Ink::Text).grow()], choice_id(i), Act::Take(n), t).with(|s| s.chosen = Some(on)).pad(4.0, 6.0, 12.0, 8.0) }).collect(),
        What::Tray(items) => {
            let has_ticks = items.iter().any(|i| i.ticked.is_some());
            let mut v = Vec::new();
            lay(items, id("tray"), has_ticks, 0.0, folds, &mut v);
            v
        }
    };
    // Windows cuts the corners and lays the shadow where it can; the edge and the ground are ours, so that they are there everywhere.
    col(lines).gap(1.0).pad(4.0, 4.0, 4.0, 4.0).scrolls(id("menu")).fill(Ink::Menu, 8.0).edge(Ink::MenuRim)
}
/// What is under something unfolds in its place: nothing flies out to the side, so nothing has to be aimed at.
fn lay(items: &[TrayItem], base: Id, has_ticks: bool, deep: f32, folds: &HashSet<Id>, out: &mut Vec<Node>) {
    for (n, t) in items.iter().enumerate() {
        if t.text.is_empty() && t.under.is_empty() { out.push(col(vec![Node { kind: Kind::Line, ..Default::default() }]).pad(8.0, 4.0, 8.0, 4.0)); continue; }
        let i = sub(sub(base, &t.id), &n.to_string());
        let mut inside = Vec::new();
        if deep > 0.0 { inside.push(space(deep, 0.0)); }
        if has_ticks { inside.push(if t.ticked == Some(true) { glyph('\u{E73E}', 12.0, Ink::Leaf) } else { space(16.0, 16.0) }); }
        inside.push(text(t.text.clone(), 14.0, Ink::Text).grow());
        let is_open = folds.contains(&i);
        if !t.under.is_empty() { inside.push(glyph(if is_open { '\u{E70E}' } else { '\u{E70D}' }, 10.0, Ink::Soft)); }
        let act = if t.under.is_empty() { Act::Tell(Did::Tray(t.id.clone())) } else { Act::Fold(i) };
        out.push(item(inside, i, act, &t.text).with(|s| { s.on = t.ticked; s.open = (!t.under.is_empty()).then_some(is_open); }));
        if is_open { lay(&t.under, i, false, deep + 16.0, folds, out); }
    }
}

impl Menu {
    /// `near`: what it belongs to, on the screen. `wide`: at least as wide as that, in units.
    pub fn open(env: &Env, what: What, near: Rect, work: Rect, scale: f32) -> Result<Menu> {
        let is_tray = matches!(what, What::Tray(_));
        // The keyboard stays in the window whose list it is. The menu of the taskbar has to have it, or it would not know when to close.
        let ex = if is_tray { WS_EX_TOPMOST | WS_EX_TOOLWINDOW } else { win::FLOATS };
        let host = Host::new(env, "Windfall", ex, WS_POPUP, Rect::new(near.x, near.y, 10, 10), scale)?;
        host.dress(env, false);
        if is_tray { win::hide_from_pictures(host.hwnd, !env.looks.in_captures); }
        let wide = if is_tray { 0.0 } else { near.w as f32 / scale };
        let mut m = Menu { host, what, near, work, folds: HashSet::new(), wide, is_new: true };
        if let What::Choices { chosen, .. } = &m.what { m.host.board.hands.focus = choice_id(chosen); }
        m.lay(env);
        m.host.paint(env);
        win::show(m.host.hwnd, None);
        if is_tray { unsafe { let _ = SetForegroundWindow(m.host.hwnd); let _ = SetFocus(Some(m.host.hwnd)); } }
        Ok(m)
    }
    fn lay(&mut self, env: &Env) {
        self.is_new = false;
        let s = self.host.board.scale;
        let mut n = tree(&self.what, &self.folds);
        let (w, h) = natural(&self.host.board, env, &mut n);
        let gap = (4.0 * s) as i32;
        let (w, h) = ((w.max(self.wide) * s).ceil() as i32, (h * s).ceil() as i32);
        let h = h.min(self.work.h - 2 * gap);
        let below = self.work.bottom() - self.near.bottom();
        let is_tray = matches!(self.what, What::Tray(_));
        // Below what it belongs to when there is room, else above. The one of the taskbar goes up first.
        let y = if !is_tray && h + 2 * gap <= below { self.near.bottom() + gap } else if self.near.y - self.work.y >= h + gap { self.near.y - h - gap } else { self.near.bottom() + gap };
        let x = if is_tray { self.near.middle().0 - w / 2 } else if env.look.is_rtl { self.near.right() - w } else { self.near.x };
        let at = Rect::new(x.clamp(self.work.x + gap, (self.work.right() - w - gap).max(self.work.x + gap)), y.clamp(self.work.y + gap, (self.work.bottom() - h - gap).max(self.work.y + gap)), w, h);
        let _ = unsafe { SetWindowPos(self.host.hwnd, Some(HWND_TOPMOST), at.x, at.y, at.w, at.h, SWP_NOACTIVATE) };
        self.host.size = (w, h);
        self.host.take(env, n);
        let f = self.host.board.hands.focus;
        if f != 0 { self.host.board.reveal(f); }
        crate::access::tell(self.host.hwnd, &self.host.board, s);
    }
    pub fn turn(&mut self, env: &Env) -> bool {
        if self.is_new { self.lay(env); }
        if self.host.board.is_new { self.host.paint(env); }
        crate::access::follow(self.host.hwnd, &mut self.host.board);
        self.host.board.is_new
    }
    pub fn fold(&mut self, i: Id) { if !self.folds.remove(&i) { self.folds.insert(i); } self.is_new = true; }
    pub fn hear(&mut self, e: &Ev) -> Option<Act> { match self.host.mouse(e) { Done::Act(a) => Some(a), _ => None } }
    /// What a key does in the list. Some(None): it closes.
    pub fn key(&mut self, vk: VIRTUAL_KEY, shift: bool, is_rtl: bool) -> Option<Option<Act>> {
        match vk {
            VK_ESCAPE => Some(None),
            VK_UP | VK_DOWN if self.host.board.hands.focus == 0 => { self.host.board.next(vk == VK_UP); None }
            _ => self.host.board.key(vk, shift, is_rtl).flatten().map(|(_, a)| Some(a)),
        }
    }
    /// The first that begins with this letter, after the one that is lit.
    pub fn letter(&mut self, c: char) {
        let all: Vec<(Id, String)> = self.host.board.spots.iter().filter(|s| s.say.role == Role::MenuItem).map(|s| (s.id, s.say.name.to_lowercase())).collect();
        let at = all.iter().position(|a| a.0 == self.host.board.hands.focus).map_or(0, |a| a + 1);
        let c: String = c.to_lowercase().collect();
        if let Some(n) = (0..all.len()).map(|k| (at + k) % all.len()).find(|n| all[*n].1.starts_with(&c)) { self.host.board.go_to(all[n].0); }
    }
}
fn natural(b: &Board, env: &Env, n: &mut Node) -> (f32, f32) {
    // What grows takes all the room there is, so its own width is asked for without that.
    fn still(n: &mut Node) { n.grow = 0.0; if matches!(n.kind, Kind::Line) { n.kind = Kind::Group; } n.kids.iter_mut().for_each(still); }
    let mut c = n.clone();
    still(&mut c);
    let k = b.kit(&env.stage.g, &env.look);
    let (w, _) = k.measure(&mut c, 420.0);
    let w = (w + 24.0).clamp(160.0, 420.0);
    (w, k.measure(n, w).1)
}
