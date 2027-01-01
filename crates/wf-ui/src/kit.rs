//! What every face and window is built from: a tree of rows, columns, words and controls that is made anew whenever something changes, measured, drawn, and read by
//! screen readers. What lasts from one tree to the next (what the pointer is on, what moves, how far something is scrolled) is kept by the ids.
use crate::Did;
use crate::gfx::{Gfx, Pen, R, Run, Words, Weight};
use crate::look::{Ink, Look, Rgba};
use crate::mark::{self, Mark};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS;

pub type Id = u64;
pub fn id(s: &str) -> Id { sub(0xcbf2_9ce4_8422_2325, s) }
pub fn sub(i: Id, s: &str) -> Id { s.bytes().fold(i ^ 0x9E37_79B9, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) | 1 }

/// What a press does.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Act {
    #[default] No,
    Tell(Did),
    Link(String),
    Copy(String),
    /// Opens or folds what is under it.
    Fold(Id),
    Pane(String),
    /// Another tab of choices: opens the list under this control.
    Open(Id),
    /// The nth of the open list.
    Take(usize),
    /// Waits for keys to be pressed for this row.
    Keys(String),
    Yes, No_, More(String), Close, Stop, Send, Clear, Minimize, Maximize, CloseWindow, Write, Leaf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role { #[default] Group, Text, Heading, Button, Link, Switch, Tick, Combo, Edit, Item, Picture, Bar, Tab, MenuItem, Search, Status }
/// What a screen reader is told about it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Say { pub role: Role, pub name: String, pub help: String, pub value: String, pub on: Option<bool>, pub open: Option<bool>, pub chosen: Option<bool>, pub part: Option<f32>, pub is_off: bool }

pub struct Pic { pub bitmap: ID2D1Bitmap1, pub w: f32, pub h: f32 }

#[derive(Clone, Default)]
pub enum Kind { #[default] Group, Text(Words), Mark(Mark), Icon, Glyph(char, f32, Ink), Picture(Rc<Pic>), Field, Switch(bool), Tick(bool), Bar(Option<f32>), /** So many columns, kids row by row. */ Grid(usize), Line }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side { #[default] Start, Middle, End, Fill }

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Skin { pub fill: Ink, pub over: Ink, pub press: Ink, pub edge: Ink, pub radius: f32, /** A darker line below, as under a field. */ pub foot: Ink }

#[derive(Clone, Default)]
pub struct Node {
    pub kind: Kind, pub kids: Vec<Node>, pub id: Id, pub act: Act, pub say: Option<Say>, pub skin: Skin, pub tip: String,
    pub is_row: bool, pub gap: f32, pub pad: [f32; 4], pub grow: f32, pub min_w: f32, pub max_w: f32, pub min_h: f32, pub max_h: f32, pub across: Side, pub along: Side,
    /// A row that goes on in the next line when it is full.
    pub flows: bool,
    /// When what grows would get less than this, the row is a column instead.
    pub stack: f32,
    pub scrolls: bool, pub is_wide: bool, pub is_faint: bool, /** Seen only while the pointer or the keyboard is on the nearest thing above it that can be pressed. */ pub on_hover: bool,
    pub at: R, pub size: (f32, f32), pub stacked: bool, pub lines: Vec<(usize, f32)>, pub cols: Vec<f32>,
}

pub fn col(kids: Vec<Node>) -> Node { Node { kids, across: Side::Fill, ..Default::default() } }
pub fn row(kids: Vec<Node>) -> Node { Node { kids, is_row: true, across: Side::Middle, ..Default::default() } }
pub fn text(t: impl Into<String>, size: f32, ink: Ink) -> Node { Node { kind: Kind::Text(Words { text: t.into(), size, ink, line: line_of(size), ..Default::default() }), ..Default::default() } }
pub fn glyph(c: char, size: f32, ink: Ink) -> Node { Node { kind: Kind::Glyph(c, size, ink), min_w: size + 4.0, min_h: size + 4.0, ..Default::default() } }
pub fn mark(m: Mark, size: f32) -> Node { Node { kind: Kind::Mark(m), min_w: size, min_h: size, max_w: size, max_h: size, ..Default::default() } }
pub fn space(w: f32, h: f32) -> Node { Node { min_w: w, min_h: h, ..Default::default() } }
/// Windows' own steps: 12 on 16, 14 on 20, 18 on 24, 20 on 28, 28 on 36.
fn line_of(size: f32) -> f32 { if size <= 12.0 { 16.0 } else if size <= 13.0 { 18.0 } else if size <= 14.5 { 20.0 } else if size <= 16.5 { 22.0 } else if size <= 18.5 { 24.0 } else if size <= 21.0 { 28.0 } else { (size * 1.3).round() } }

impl Node {
    pub fn gap(mut self, g: f32) -> Node { self.gap = g; self }
    pub fn pad(mut self, l: f32, t: f32, r: f32, b: f32) -> Node { self.pad = [l, t, r, b]; self }
    pub fn grow(mut self) -> Node { self.grow = 1.0; self }
    pub fn wide(mut self) -> Node { self.is_wide = true; self }
    pub fn min(mut self, w: f32, h: f32) -> Node { (self.min_w, self.min_h) = (w, h); self }
    pub fn max(mut self, w: f32, h: f32) -> Node { (self.max_w, self.max_h) = (w, h); self }
    pub fn across(mut self, s: Side) -> Node { self.across = s; self }
    pub fn along(mut self, s: Side) -> Node { self.along = s; self }
    pub fn flows(mut self) -> Node { self.flows = true; self }
    pub fn stack(mut self, w: f32) -> Node { self.stack = w; self }
    pub fn skin(mut self, s: Skin) -> Node { self.skin = s; self }
    pub fn fill(mut self, i: Ink, radius: f32) -> Node { (self.skin.fill, self.skin.radius) = (i, radius); self }
    pub fn edge(mut self, i: Ink) -> Node { self.skin.edge = i; self }
    pub fn id(mut self, i: Id) -> Node { self.id = i; self }
    pub fn on(mut self, i: Id, a: Act, role: Role, name: impl Into<String>) -> Node { self.id = i; self.act = a; self.say = Some(Say { role, name: name.into(), ..Default::default() }); self }
    pub fn say(mut self, role: Role, name: impl Into<String>) -> Node { self.say = Some(Say { role, name: name.into(), ..Default::default() }); self }
    pub fn with(mut self, f: impl FnOnce(&mut Say)) -> Node { if let Some(s) = &mut self.say { f(s); } self }
    pub fn tip(mut self, t: impl Into<String>) -> Node { self.tip = t.into(); self }
    pub fn faint(mut self, yes: bool) -> Node { self.is_faint = yes; self }
    pub fn words(mut self, f: impl FnOnce(&mut Words)) -> Node { if let Kind::Text(w) = &mut self.kind { f(w); } self }
    pub fn half(self) -> Node { self.words(|w| w.weight = Weight::Half) }
    pub fn most(self, lines: u32) -> Node { self.words(|w| w.most = lines) }
    pub fn middle(self) -> Node { self.words(|w| w.is_middle = true) }
    pub fn runs(self, r: Vec<Run>) -> Node { self.words(|w| w.runs = r) }
    pub fn scrolls(mut self, i: Id) -> Node { (self.scrolls, self.id) = (true, i); self }
}

/// What holds the texts that are being written.
pub trait Fields { fn height(&self, id: Id, width: f32) -> f32; fn draw(&self, id: Id, pen: &Pen, at: R); }
pub struct NoFields;
impl Fields for NoFields { fn height(&self, _: Id, _: f32) -> f32 { 20.0 } fn draw(&self, _: Id, _: &Pen, _: R) {} }

/// Where the hands are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hands { pub over: Id, pub press: Id, pub focus: Id, /** The keyboard is being used to go round, so it is shown where it is. */ pub by_key: bool }

#[derive(Debug, Default, Clone, Copy)]
pub struct Scroll { pub at: f32, pub to: f32, pub most: f32, pub view: f32 }

/// From, to, since when, and for how many milliseconds.
type Way = (f32, f32, Instant, f32);
/// Values on their way, each by its id. They begin from where they are, so they can be turned round in the middle.
pub struct Moves { map: RefCell<HashMap<(Id, u8), Way>>, pub now: Cell<Instant>, pub is_on: Cell<bool>, pub busy: Cell<bool> }
impl Default for Moves { fn default() -> Self { Moves { map: Default::default(), now: Cell::new(Instant::now()), is_on: Cell::new(true), busy: Cell::new(false) } } }
/// Windows' curve for what arrives: quick to come, and settles.
pub fn settle(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(4) }
impl Moves {
    pub fn to(&self, i: Id, slot: u8, goal: f32, ms: f32) -> f32 {
        let (mut m, now) = (self.map.borrow_mut(), self.now.get());
        let Some(v) = m.get_mut(&(i, slot)) else { m.insert((i, slot), (goal, goal, now, 0.0)); return goal; };
        let at = |v: &Way| if v.3 <= 0.0 { v.1 } else { v.0 + (v.1 - v.0) * settle(now.saturating_duration_since(v.2).as_secs_f32() * 1000.0 / v.3) };
        if v.1 != goal { let from = at(v); *v = (from, goal, now, if self.is_on.get() { ms } else { 0.0 }); }
        let x = at(v);
        if v.3 > 0.0 && now.saturating_duration_since(v.2) < Duration::from_secs_f32(v.3 / 1000.0) { self.busy.set(true); } else { v.3 = 0.0; }
        x
    }
}

pub struct Kit<'a> { pub g: &'a Gfx, pub look: &'a Look, pub scale: f32, pub fields: &'a dyn Fields, pub moves: &'a Moves, pub scrolls: &'a RefCell<HashMap<Id, Scroll>>, pub hands: Hands }

/// Something that can be pressed, read or found, where it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot { pub id: Id, pub at: R, /** What of it can be seen. */ pub seen: R, pub act: Act, pub say: Say, pub tip: String, pub up: Option<usize>, pub scroll: Id }

impl Kit<'_> {
    fn sized(&self, w: &Words) -> Words { let mut w = w.clone(); let f = self.look.text; w.size *= f; w.line = (w.line * f * self.scale).round() / self.scale; w }
    pub fn lay(&self, n: &mut Node, x: f32, y: f32, w: f32, h: Option<f32>) -> (f32, f32) {
        let (nw, nh) = self.measure(n, w);
        self.put(n, R::new(x, y, if n.is_wide || h.is_some() { w } else { nw }, h.unwrap_or(nh)));
        (nw, nh)
    }
    pub fn measure(&self, n: &mut Node, avail: f32) -> (f32, f32) {
        let avail = if n.max_w > 0.0 { avail.min(n.max_w) } else { avail };
        let (px, py) = (n.pad[0] + n.pad[2], n.pad[1] + n.pad[3]);
        let inner = (avail - px).max(1.0);
        let (mut w, mut h) = match &n.kind {
            Kind::Text(t) => self.g.set(&self.sized(t), inner, self.look).map_or((0.0, 0.0), |s| (s.w, s.h)),
            Kind::Picture(p) => { let most = if n.max_h > 0.0 { n.max_h } else { 1e6 }; let f = (inner / p.w).min(most / p.h).min(1.0); (p.w * f, p.h * f) }
            Kind::Field => (inner, self.fields.height(n.id, inner)),
            Kind::Grid(c) => { let c = (*c).max(1); self.grid(n, c, inner) }
            Kind::Bar(_) => (inner, 4.0),
            Kind::Line => (inner, (self.scale).round().max(1.0) / self.scale),
            Kind::Group if n.is_row => self.row(n, inner),
            Kind::Group => {
                let gaps = n.gap * n.kids.iter().filter(|k| !k.is_nothing()).count().saturating_sub(1) as f32;
                n.kids.iter_mut().fold((0.0f32, gaps), |(w, h), k| { let (kw, kh) = self.measure(k, inner); (w.max(kw), h + kh) })
            }
            _ => (0.0, 0.0),
        };
        if n.is_wide { w = inner; }
        w = (w + px).max(n.min_w);
        h = (h + py).max(n.min_h);
        if n.max_h > 0.0 { h = h.min(n.max_h); }
        n.size = (w.min(avail.max(n.min_w)), h);
        n.size
    }
    fn row(&self, n: &mut Node, inner: f32) -> (f32, f32) {
        n.lines.clear();
        n.stacked = false;
        if n.flows {
            let (mut x, mut wide, mut high, mut all) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for i in 0..n.kids.len() {
                let (kw, kh) = self.measure(&mut n.kids[i], inner);
                if x > 0.0 && x + n.gap + kw > inner + 0.5 { n.lines.push((i, high)); all += high + n.gap; (x, high) = (0.0, 0.0); }
                x += kw + if x > 0.0 { n.gap } else { 0.0 };
                (wide, high) = (wide.max(x), high.max(kh));
            }
            n.lines.push((n.kids.len(), high));
            return (wide, all + high);
        }
        let gaps = n.gap * n.kids.iter().filter(|k| !k.is_nothing()).count().saturating_sub(1) as f32;
        let (mut rest, grows) = (inner - gaps, n.kids.iter().map(|k| k.grow).sum::<f32>());
        let mut high = 0.0f32;
        // Words are measured last: they can go on in the next line, and nothing else can.
        for is_text in [false, true] { for k in n.kids.iter_mut().filter(|k| k.grow == 0.0 && matches!(k.kind, Kind::Text(_)) == is_text) { let (w, h) = self.measure(k, rest.max(1.0)); rest -= w; high = high.max(h); } }
        if grows > 0.0 {
            if n.stack > 0.0 && rest < n.stack * self.look.text.min(1.5) {
                n.stacked = true;
                return n.kids.iter_mut().fold((0.0f32, gaps), |(w, h), k| { let (kw, kh) = self.measure(k, inner); (w.max(kw), h + kh) });
            }
            for k in n.kids.iter_mut().filter(|k| k.grow > 0.0) { let share = (rest * k.grow / grows).max(1.0); let (_, h) = self.measure(k, share); k.size.0 = share; high = high.max(h); }
            return (inner, high);
        }
        (inner - rest, high)
    }
    fn grid(&self, n: &mut Node, c: usize, inner: f32) -> (f32, f32) {
        let inner = inner - n.gap * (c - 1) as f32;
        let (mut natural, mut least) = (vec![0.0f32; c], vec![0.0f32; c]);
        for (i, k) in n.kids.iter_mut().enumerate() { let w = self.measure(k, 1e4).0; natural[i % c] = natural[i % c].max(w); let l = w.min(56.0 * self.look.text); least[i % c] = least[i % c].max(l); }
        let (all, low): (f32, f32) = (natural.iter().sum(), least.iter().sum());
        n.cols = if all <= inner { let more = (inner - all) / c as f32; natural.iter().map(|w| w + more).collect() }
            // Those that are short keep what they need, and the long ones share what is left.
            else if low < inner { let f = (inner - low) / (all - low).max(1.0); natural.iter().zip(&least).map(|(w, l)| l + (w - l) * f).collect() } else { vec![inner / c as f32; c] };
        n.lines.clear();
        let mut high = 0.0;
        for r in 0..n.kids.len().div_ceil(c) {
            let mut h = 0.0f32;
            for i in 0..c { if let Some(k) = n.kids.get_mut(r * c + i) { h = h.max(self.measure(k, n.cols[i]).1); } }
            n.lines.push((r, h));
            high += h;
        }
        (inner + n.gap * (c - 1) as f32, high)
    }
    fn inner(&self, n: &Node, r: R) -> R { let [l, t, e, b] = n.pad; R::new(r.x + if self.look.is_rtl { e } else { l }, r.y + t, (r.w - l - e).max(0.0), (r.h - t - b).max(0.0)) }
    fn snap(&self, v: f32) -> f32 { (v * self.scale).round() / self.scale }
    pub fn put(&self, n: &mut Node, r: R) {
        let (x, y) = (self.snap(r.x), self.snap(r.y));
        n.at = R::new(x, y, self.snap(r.right()) - x, self.snap(r.bottom()) - y);
        let i = self.inner(n, r);
        let mirror = |x: f32, w: f32| if self.look.is_rtl { i.x + i.right() - x - w } else { x };
        let side = |s: Side, room: f32, size: f32| match s { Side::Start | Side::Fill => 0.0, Side::Middle => (room - size) / 2.0, Side::End => room - size };
        if let Kind::Grid(c) = n.kind {
            let (c, mut y) = (c.max(1), i.y);
            for (row, h) in n.lines.clone() {
                let mut x = i.x;
                for (j, w) in n.cols.clone().into_iter().enumerate() { if let Some(k) = n.kids.get_mut(row * c + j) { self.put(k, R::new(mirror(x, w), y, w, h)); } x += w + n.gap; }
                y += h;
            }
        } else if n.is_row && n.flows {
            let (mut from, mut y) = (0, i.y);
            for (to, h) in n.lines.clone() {
                let kids = &mut n.kids[from..to];
                let all = kids.iter().map(|k| k.size.0).sum::<f32>() + n.gap * kids.len().saturating_sub(1) as f32;
                let mut x = i.x + side(n.along, i.w, all).max(0.0);
                for k in kids { let (w, kh) = k.size; self.put(k, R::new(mirror(x, w), y + (h - kh) / 2.0, w, kh)); x += w + n.gap; }
                (from, y) = (to, y + h + n.gap);
            }
        } else if n.is_row && !n.stacked {
            let all = n.kids.iter().map(|k| k.size.0).sum::<f32>() + n.gap * n.kids.iter().filter(|k| !k.is_nothing()).count().saturating_sub(1) as f32;
            let mut x = i.x + side(n.along, i.w, all).max(0.0);
            for k in &mut n.kids {
                let ((w, kh), nothing) = (k.size, k.is_nothing());
                let h = if n.across == Side::Fill { i.h } else { kh };
                self.put(k, R::new(mirror(x, w), i.y + side(n.across, i.h, h).max(0.0), w, h));
                if !nothing { x += w + n.gap; }
            }
        } else {
            let (all, grows) = (n.kids.iter().map(|k| k.size.1).sum::<f32>() + n.gap * n.kids.iter().filter(|k| !k.is_nothing()).count().saturating_sub(1) as f32, n.kids.iter().map(|k| k.grow).sum::<f32>());
            let more = if grows > 0.0 && !n.is_row { (i.h - all).max(0.0) / grows } else { 0.0 };
            // When there is too little room, what scrolls gives way: what stands below it is always seen.
            let mut less = if n.scrolls { 0.0 } else { (all - i.h).max(0.0) };
            let mut y = i.y + if more > 0.0 { 0.0 } else { side(n.along, i.h, all).max(0.0) };
            let across = if n.is_row { Side::Start } else { n.across };
            for k in &mut n.kids {
                let ((kw, kh), nothing) = (k.size, k.is_nothing());
                let kh = if k.scrolls && less > 0.5 { let to = (kh - less).max(kh.min(72.0)); less -= kh - to; to } else { kh };
                let (w, h) = (if across == Side::Fill && !matches!(k.kind, Kind::Picture(_)) { if k.max_w > 0.0 { i.w.min(k.max_w) } else { i.w } } else { kw.min(i.w) }, kh + if n.is_row { 0.0 } else { more * k.grow });
                self.put(k, R::new(mirror(i.x + side(across, i.w, w).max(0.0), w), y, w, h));
                if !nothing { y += h + n.gap; }
            }
        }
        if n.scrolls {
            let all = n.kids.iter().map(|k| k.at.bottom()).fold(i.y, f32::max) - i.y + n.pad[1] + n.pad[3];
            let mut s = self.scrolls.borrow_mut();
            let s = s.entry(n.id).or_default();
            (s.most, s.view) = ((all - n.at.h).max(0.0), n.at.h);
            (s.at, s.to) = (s.at.clamp(0.0, s.most), s.to.clamp(0.0, s.most));
        }
    }
    fn scrolled(&self, n: &Node) -> f32 { if n.scrolls { self.scrolls.borrow().get(&n.id).map_or(0.0, |s| self.snap(s.at)) } else { 0.0 } }

    /// Everything that can be pressed, read or found, from the back to the front. This is also what a screen reader is given.
    pub fn spots(&self, n: &Node, out: &mut Vec<Spot>) { self.gather(n, out, n.at, 0.0, None, 0); }
    fn gather(&self, n: &Node, out: &mut Vec<Spot>, clip: R, dy: f32, up: Option<usize>, scroll: Id) {
        let at = n.at.moved(0.0, -dy);
        let mut up = up;
        let words = match &n.kind { Kind::Text(w) => Some(w), _ => None };
        if n.act != Act::No || n.say.is_some() || words.is_some() {
            let say = n.say.clone().unwrap_or_else(|| Say { role: Role::Text, name: words.map(|w| w.text.clone()).unwrap_or_default(), ..Default::default() });
            // The words inside of something that has a name are that name.
            let is_told = n.say.is_some() || n.act != Act::No || !up.and_then(|u| out.get(u)).is_some_and(|s: &Spot| s.act != Act::No || matches!(s.say.role, Role::Switch | Role::Combo));
            if is_told && !(say.name.is_empty() && n.act == Act::No && matches!(say.role, Role::Text)) {
                out.push(Spot { id: if n.id != 0 { n.id } else { sub(sub(up.and_then(|u| out.get(u)).map_or(7, |s| s.id), &say.name), &out.len().to_string()) }, at, seen: at.both(&clip), act: n.act.clone(), say, tip: n.tip.clone(), up, scroll });
                up = Some(out.len() - 1);
            }
        }
        if let Some(w) = words {
            for (i, run) in w.runs.iter().enumerate() {
                let Some(link) = &run.link else { continue };
                for (k, r) in self.places(w, n, run.from, run.to).into_iter().enumerate() {
                    let r = r.moved(0.0, -dy);
                    let name = String::from_utf16_lossy(&w.text.encode_utf16().skip(run.from as usize).take((run.to - run.from) as usize).collect::<Vec<_>>());
                    out.push(Spot { id: sub(sub(sub(n.id, link), &i.to_string()), &format!("{:.0} {k}", n.at.y)), at: r, seen: r.both(&clip), act: Act::Link(link.clone()), say: Say { role: Role::Link, name, ..Default::default() }, tip: wf_base::text::one_line(link, 200), up, scroll });
                }
            }
        }
        let (clip, dy, scroll) = if n.scrolls { (clip.both(&at), dy + self.scrolled(n), n.id) } else { (clip, dy, scroll) };
        for k in &n.kids { self.gather(k, out, clip, dy, up, scroll); }
    }
    /// Where those letters stand: one place for each line.
    fn places(&self, w: &Words, n: &Node, from: u32, to: u32) -> Vec<R> {
        let i = self.inner(n, n.at);
        let Some(s) = self.g.set(&self.sized(w), i.w.max(n.size.0 - n.pad[0] - n.pad[2]), self.look) else { return Vec::new() };
        let (mut m, mut n) = ([DWRITE_HIT_TEST_METRICS::default(); 8], 0u32);
        // SAFETY: it is told that there is room for eight lines, and writes no more than those.
        if unsafe { s.layout.HitTestTextRange(from, to.saturating_sub(from), i.x, i.y, Some(&mut m), &mut n) }.is_err() { return Vec::new(); }
        m.iter().take(n as usize).map(|m| R::new(m.left, m.top, m.width, m.height)).collect()
    }

    pub fn draw(&self, n: &Node, p: &Pen) { self.paint(n, p, n.at, 1.0, false); }
    fn paint(&self, n: &Node, p: &Pen, clip: R, lit: f32, is_hot: bool) {
        if n.at.y > clip.bottom() + 40.0 || n.at.bottom() < clip.y - 40.0 { return; }
        if n.is_faint { return p.faded(n.at.inset(-4.0), 0.42, || self.paint_in(n, p, clip, lit, is_hot)); }
        self.paint_in(n, p, clip, lit, is_hot)
    }
    fn paint_in(&self, n: &Node, p: &Pen, clip: R, lit: f32, is_hot: bool) {
        let (h, s, k) = (&self.hands, &n.skin, self.look);
        let is_mine = n.id != 0 && n.act != Act::No;
        let is_hot = if is_mine { h.over == n.id || h.by_key && h.focus == n.id } else { is_hot };
        if n.on_hover && !is_hot { return; }
        let mut fill = k.of(s.fill);
        // Somebody's own contrast colours come in pairs, and words keep theirs: what is chosen or under the pointer gets an edge, never another ground.
        let is_plain = k.is_contrast && s.over != Ink::Shut;
        let mut marked = 0.0;
        if is_plain && matches!(s.fill, Ink::Over | Ink::Press) { (fill, marked) = (Rgba(0), 1.0); }
        if is_mine && s.over != Ink::No {
            let over = self.moves.to(n.id, 0, (h.over == n.id || s.over == Ink::Shut && is_hot) as u8 as f32, 83.0);
            let press = self.moves.to(n.id, 1, (h.press == n.id && h.over == n.id) as u8 as f32, 60.0);
            if is_plain { marked = over.max(press).max(marked); } else { fill = fill.mix(k.of(s.over), over).mix(k.of(if s.press == Ink::No { s.over } else { s.press }), press); }
        }
        p.fill(n.at, s.radius, fill);
        if s.edge != Ink::No { p.edge(n.at, s.radius, (self.scale).round().max(1.0) / self.scale, k.of(s.edge)); }
        if marked > 0.0 { let c = k.of(Ink::Focus); p.edge(n.at, s.radius, 2.0, (if fill == c { k.of(Ink::Text) } else { c }).faded(marked)); }
        if s.foot != Ink::No {
            // The line below follows the corners, as in Windows' own fields.
            let on = n.id != 0 && h.focus == n.id || h.focus != 0 && n.kids.iter().any(|k| k.id == h.focus && matches!(k.kind, Kind::Field));
            let thick = if on { 2.0 } else { 1.0 };
            p.clipped(R::new(n.at.x, n.at.bottom() - thick, n.at.w, thick), || p.edge(n.at, s.radius, thick, k.of(if on { Ink::Leaf } else { s.foot })));
        }
        let i = self.inner(n, n.at);
        match &n.kind {
            Kind::Text(w) => if let Some(set) = self.g.set(&self.sized(w), i.w.max(n.size.0 - n.pad[0] - n.pad[2]), k) { p.text(&set, i.x, i.y, k.of(w.ink)); },
            Kind::Mark(m) => mark::draw(p, *m, i),
            Kind::Icon => mark::icon(p, i),
            Kind::Glyph(c, size, ink) => p.glyph(*c, size * k.text.min(1.5), i, k.of(if *ink == Ink::OnShut && !is_hot { Ink::Text } else { *ink })),
            Kind::Picture(b) => { p.picture(&b.bitmap, i, 8.0); p.edge(i, 8.0, 1.0 / self.scale, k.of(Ink::Rim)); }
            Kind::Field => p.clipped(i, || self.fields.draw(n.id, p, i)),
            Kind::Switch(on) => self.switch(n, p, *on),
            Kind::Tick(on) => self.tick(n, p, *on),
            Kind::Bar(v) => { p.fill(i, 2.0, k.of(Ink::Line)); if let Some(v) = v { let v = self.moves.to(n.id, 4, v.clamp(0.0, 1.0), 250.0); p.fill(R::new(i.x, i.y, (i.w * v).max(4.0), i.h), 2.0, k.of(Ink::Leaf)); } }
            Kind::Line => p.fill(n.at, 0.0, k.of(Ink::Line)),
            Kind::Grid(_) => { let mut y = i.y; for (_, h) in n.lines.iter().take(n.lines.len().saturating_sub(1)) { y += h; p.fill(R::new(i.x, self.snap(y), i.w, 1.0 / self.scale), 0.0, k.of(Ink::Line)); } }
            _ => {}
        }
        if n.scrolls {
            let off = self.scrolled(n);
            let seen = R::new(n.at.x, n.at.y + off, n.at.w, n.at.h);
            p.clipped(n.at, || p.shifted(0.0, -off, || for c in &n.kids { self.paint(c, p, seen, lit, is_hot); }));
            self.thumb(n, p, off);
        } else { for c in &n.kids { self.paint(c, p, clip, lit, is_hot); } }
        if h.by_key && h.focus == n.id && n.id != 0 && !matches!(n.kind, Kind::Field) { let r = n.at.inset(-3.0); p.edge(r, s.radius + 3.0, 2.0, k.of(Ink::Focus)); }
    }
    fn thumb(&self, n: &Node, p: &Pen, off: f32) {
        let Some(s) = self.scrolls.borrow().get(&n.id).copied() else { return };
        if s.most <= 0.5 { return; }
        let wide = self.moves.to(n.id, 2, if self.hands.over == n.id || self.hands.press == sub(n.id, "bar") { 6.0 } else { 3.0 }, 120.0);
        let (track, high) = (n.at.h - 8.0, (n.at.h - 8.0) * s.view / (s.view + s.most));
        let high = high.max(24.0).min(track);
        let x = if self.look.is_rtl { n.at.x + 3.0 } else { n.at.right() - 3.0 - wide };
        p.fill(R::new(x, n.at.y + 4.0 + (track - high) * off / s.most, wide, high), wide / 2.0, self.look.of(Ink::Faint));
    }
    fn switch(&self, n: &Node, p: &Pen, on: bool) {
        let (k, r) = (self.look, R::new(n.at.x, n.at.y + (n.at.h - 20.0) / 2.0, 40.0, 20.0));
        let v = self.moves.to(n.id, 3, on as u8 as f32, 167.0);
        let over = self.moves.to(n.id, 0, (self.hands.over == n.id) as u8 as f32, 83.0);
        p.fill(r, 10.0, k.of(Ink::Well).mix(k.of(Ink::Leaf).mix(k.of(Ink::LeafOver), over), v));
        if v < 1.0 || k.is_contrast { p.edge(r, 10.0, 1.0, k.of(Ink::KnobEdge).faded(1.0 - v * !k.is_contrast as u8 as f32)); }
        let d = 12.0 + 2.0 * over;
        let x = if k.is_rtl { r.right() - 10.0 - 20.0 * v } else { r.x + 10.0 + 20.0 * v };
        p.fill(R::new(x - d / 2.0, r.y + 10.0 - d / 2.0, d, d), d / 2.0, k.of(Ink::Knob).mix(k.of(Ink::OnLeaf), v));
    }
    fn tick(&self, n: &Node, p: &Pen, on: bool) {
        let (k, r) = (self.look, R::new(n.at.x, n.at.y + (n.at.h - 20.0) / 2.0, 20.0, 20.0));
        let v = self.moves.to(n.id, 3, on as u8 as f32, 100.0);
        p.fill(r, 5.0, k.of(Ink::Well).mix(k.of(Ink::Leaf), v));
        if v < 1.0 || k.is_contrast { p.edge(r, 5.0, 1.0, k.of(Ink::KnobEdge).faded(1.0 - v * !k.is_contrast as u8 as f32)); }
        if v > 0.0 { p.shape(mark::TICK, r.inset(4.0), k.of(Ink::OnLeaf).faded(v), Some(3.4)); }
    }
}
impl Node {
    /// Takes no room, and no gap either.
    fn is_nothing(&self) -> bool { matches!(self.kind, Kind::Group) && self.kids.is_empty() && self.min_w == 0.0 && self.min_h == 0.0 && self.grow == 0.0 && self.pad == [0.0; 4] }
}
