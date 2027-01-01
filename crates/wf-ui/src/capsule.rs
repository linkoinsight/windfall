//! The capsule at the top of the screen: one window with what is seen, that the mouse goes through, and under the hand one that is never seen, exactly as large as the capsule. So what is
//! soft at the edges stands in nobody's way, and what is seen can grow without a window being moved.
use crate::board::{Board, Press};
use crate::cover::{Cover, Going};
use crate::face::{self, NO, REPLY, Show, Writing, YES};
use crate::field::Field;
use crate::kit::*;
use crate::look::{Ink, Rgba};
use crate::run::Env;
use crate::win::{self, Ev, Screen, WM_MOUSELEAVE};
use crate::{Did, Face, access, place, stage};
use std::rc::Rc;
use std::time::{Duration, Instant};
use wf_base::shape::Rect;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

/// So high a card gets, in points, and what is longer is scrolled: an answer that hides half of what they are doing is closed unread.
const MOST_HIGH: f32 = 340.0;

// SAFETY, where nothing else is said: a window is named by its handle, and one that is gone gives an error and nothing worse.

struct Line { hint: String, earlier: Vec<String>, at: usize, /** What they had begun before they looked at an earlier one. */ is_past: bool }
struct Grab { x: i32, y: i32, from: Rect, is_moving: bool, is_field: bool }

pub struct Cap {
    pic: HWND, pub touch: HWND, _target: DesktopWindowTarget, v: stage::Capsule, pub cover: Cover, board: Board, shape: face::Shape, screen: Option<Screen>, at: Rect, is_up: bool, kind: u64,
    line: Option<Line>, before: HWND, picture: Option<(u64, Option<Rc<Pic>>)>, copied: f64, grab: Option<Grab>, aside: f64, leaves: f64, looked: f64, behind: String, pub is_new: bool, pub remake: Vec<f64>, shown: (u64, Option<bool>), /** By a screen reader. */ told: String, was_dead: (bool, i32), /** Where it was let go of, until we are told where it stands. */ moved: Option<(f32, f32)>, /** Somebody watches something over the whole screen, and when that was looked at. */ full: (bool, f64), reminds: f64, /** A reply that was begun, while something else is written. */ kept: String, /** It asks for the keyboard until then. */ wants: f64,
}

impl Cap {
    pub fn new(env: &Env) -> Result<Cap> {
        let pic = win::make("Windfall", win::AIR, WS_POPUP, Rect::new(0, 0, 10, 10), None)?;
        let touch = win::make("Windfall", win::FLOATS, WS_POPUP, Rect::new(0, 0, 10, 10), None)?;
        let v = stage::Capsule::new(&env.stage, pic)?;
        let _target = env.stage.target(pic, &v.root)?;
        let c = Cap { pic, touch, _target, v, cover: Cover::default(), board: Board::new(1.0), shape: Default::default(), screen: None, at: Rect::default(), is_up: false, kind: 0, line: None, before: HWND::default(), picture: None, copied: 0.0, grab: None, aside: 0.0, leaves: 0.0, looked: 0.0, behind: String::new(), is_new: true, remake: vec![1.5, 4.0, 10.0], shown: (0, None), told: String::new(), was_dead: (false, 0), moved: None, full: (false, 0.0), reminds: 0.0, kept: String::new(), wants: 0.0 };
        c.dress(env, false)?;
        Ok(c)
    }
    /// Draws a face nobody sees, so that the letters, the signs and the shadow are there when the first real one is asked for.
    pub fn warm(&self, env: &Env) {
        let Some(s) = win::screen_in_use(|h| env.shared.is_ours(h)) else { return };
        let mut c = Cover::default();
        c.show(Face::Listening { text: "Windfall".into(), sure: 4, hint: String::new() }, 0.0);
        c.show(Face::Card(crate::Card { title: "Windfall".into(), text: "**Windfall** 0".into(), ..Default::default() }), 0.0);
        let show = Show { cover: &c, labels: &env.looks.labels, now: 0.0, writing: None, keep_leaf: false, behind: "", picture: None, copied: false, reminds: false };
        let Some((mut tree, mut shape)) = face::build(&show, &env.stage.g, &env.look) else { return };
        let mut b = Board::new(s.scale);
        face::fit(&mut tree, &mut shape, 400.0, &b.kit(&env.stage.g, &env.look));
        b.take(tree, &env.stage.g, &env.look);
        let _ = self.v.warm(&env.stage, &env.look, s.scale, (shape.w * s.scale) as i32, (shape.h * s.scale) as i32, |p| paint(&mut b, p, &shape));
    }
    pub fn windows(&self) -> [HWND; 2] { [self.pic, self.touch] }
    pub fn dress(&self, env: &Env, anew: bool) -> Result<()> {
        for h in self.windows() { win::hide_from_pictures(h, !env.looks.in_captures); }
        for f in self.board.texts.0.borrow_mut().values_mut() { f.dress(self.board.scale, &env.look); }
        self.v.dress(&env.stage, &env.look, env.has_glass(), anew)
    }

    pub fn show(&mut self, env: &Env, f: Face) {
        let is_card = matches!(f, Face::Card(_) | Face::Question(_));
        self.cover.show(f, env.now());
        // An answer begins at its beginning, whatever was scrolled before it.
        if is_card { self.board.scrolls.borrow_mut().clear(); }
        self.is_new = true;
    }
    pub fn remind(&mut self, env: &Env) { if self.cover.question().is_some() { self.reminds = env.now() + 2.5; self.told.clear(); self.is_new = true; } }
    pub fn behind(&mut self, what: String) { self.behind = what; self.is_new = true; }
    pub fn level(&self, env: &Env, v: f32) { if self.is_up { let _ = self.v.level(&env.stage, v); } }

    fn is_writing(&self) -> bool { self.line.is_some() || self.cover.question().is_none() && self.cover.answer.as_ref().is_some_and(|a| a.card.reply.is_some()) }
    fn field<T>(&self, f: impl FnOnce(&mut Field) -> T) -> Option<T> { self.board.texts.0.borrow_mut().get_mut(&id(REPLY)).map(f) }
    /// Stays where it is while there is something on it to read or to answer.
    fn may_move(&self) -> bool { !self.is_up || self.cover.question().is_none() && self.cover.answer.is_none() && self.grab.is_none() && self.line.is_none() }

    /// Everything anew from what goes on. The only place where anything of it is laid out or shown.
    pub fn refresh(&mut self, env: &Env) -> Result<()> {
        self.is_new = false;
        let (now, look) = (env.now(), &env.look);
        if self.may_move() && let Some(s) = win::screen_in_use(|h| env.shared.is_ours(h)) && self.screen != Some(s) {
            // To another screen it does not fly: it goes, and is there.
            if self.is_up && self.screen.is_some_and(|o| o.id != s.id) { self.v.leave(&env.stage); }
            self.screen = Some(s);
        }
        let Some(screen) = self.screen else { return Ok(()) };
        self.board.scale = screen.scale;
        let writes = self.is_writing();
        let hint = self.line.as_ref().map(|l| l.hint.clone()).or_else(|| self.cover.answer.as_ref().and_then(|a| a.card.reply.clone())).unwrap_or_default();
        if writes && self.field(|f| f.hint = hint.clone()).is_none() && let Some(f) = Field::new(self.touch, &hint, if self.line.is_some() { "" } else { &self.kept }, true, screen.scale, look) {
            if self.line.is_none() { self.kept.clear(); }
             self.board.texts.0.borrow_mut().insert(id(REPLY), f); }
        // A reply that was begun waits under the question, and is there again after it.
        if !writes && self.cover.question().is_none() { self.board.texts.0.borrow_mut().clear(); self.kept.clear(); }
        let is_empty = self.field(|f| f.is_empty()).unwrap_or(true);

        let (serial, bytes) = match self.cover.question() { Some(a) => (a.serial, a.q.picture.as_deref()), None => (self.cover.answer_id(), self.cover.answer.as_ref().and_then(|a| a.card.picture.as_deref())) };
        if self.picture.as_ref().map(|p| p.0) != bytes.map(|_| serial) { self.picture = bytes.map(|b| (serial, env.stage.g.picture(b).map(|(bitmap, w, h)| Rc::new(Pic { bitmap, w: w / screen.scale, h: h / screen.scale })))); }
        let gap = (10.0 * screen.scale) as i32;
        let room = (screen.work.h - 2 * gap) as f32 / screen.scale;
        let show = Show { cover: &self.cover, labels: &env.looks.labels, now, writing: writes.then_some(Writing { hint: &hint, is_empty }), keep_leaf: self.has_leaf(env) && !self.full.0, behind: &self.behind, picture: self.picture.as_ref().and_then(|p| p.1.clone()), copied: self.copied > now, reminds: self.reminds > now };
        let Some((mut tree, mut shape)) = face::build(&show, &env.stage.g, look) else { self.leave(env); return Ok(()) };
        { let kit = self.board.kit(&env.stage.g, look); let room = if shape.is_asking { room } else { room.min(MOST_HIGH * look.text.min(1.5)) }; face::fit(&mut tree, &mut shape, room, &kit); }
        self.board.take(tree, &env.stage.g, look);
        let kind = match (self.cover.question(), &self.cover.answer, &self.cover.line, &self.cover.going) { (Some(a), ..) => a.serial * 8 + 1, (_, Some(_), ..) => self.cover.answer_id() * 8 + 2, (_, _, Some(l), _) => 3 + l.sign as u64 * 8, (.., Going::Listening { .. }) => 4, (.., Going::Working { .. }) => 5, _ => 6 };
        let is_other = std::mem::replace(&mut self.kind, kind) != kind;
        if is_other { self.board.let_go(); if self.grab.as_ref().is_some_and(|g| !g.is_moving) { self.grab = None; } }

        let (w, h) = ((shape.w * screen.scale).round() as i32, (shape.h * screen.scale).round() as i32);
        let (mut at, is_low) = place::place(screen.work, w, h, self.moved.or(env.looks.place), gap);
        if let Some(g) = &self.grab && g.is_moving { let (x, y) = win_pointer(); at = Rect::new(g.from.x + g.from.w / 2 + x - g.x - w / 2, g.from.y + y - g.y, w, h); }
        let s = screen.scale;
        let edge = match () { _ if shape.is_serious => look.of(Ink::GraveRim), _ => look.of(Ink::Rim) };
        let is_first = !self.is_up;
        if is_first { win::show(self.pic, Some(Rect { h: screen.work.h - 1, ..screen.work })); }
        self.shape = shape;
        self.v.write(&env.stage, look, w, h, s, is_other && !is_first, |p| paint(&mut self.board, p, &shape))?;
        self.v.put(&env.stage, look, &stage::Put { x: (at.x - screen.work.x) as f32 + w as f32 / 2.0, y: (if is_low { at.bottom() } else { at.y } - screen.work.y) as f32, is_low, w: w as f32, h: h as f32, radius: shape.radius * s, scale: s, sign: shape.sign, sign_at: (shape.sign_at.0 * s, shape.sign_at.1 * s), sign_size: shape.sign_size * s, edge })?;
        if self.aside <= now && (is_first || at != self.at || !win::is_shown(self.touch)) {
            if (w, h) != (self.at.w, self.at.h) || is_first { let r = (shape.radius * s * 2.0) as i32; unsafe { SetWindowRgn(self.touch, Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, r, r)), false); } }
            win::show(self.touch, Some(at));
        }
        self.at = at;
        self.is_up = true;
        self.leaves = 0.0;
        self.field(|f| if let Some(p) = place_of(&self.board, id(REPLY)) { f.place(at.x + (p.x * s) as i32, at.y + (p.y * s) as i32) });
        env.shared.guard(|g| { g.capsule = Some((self.touch.0 as isize, at)); g.asking = shape.is_asking.then_some(at); });
        access::tell(self.touch, &self.board, s);
        let (what, is_urgent) = self.aloud();
        if what != self.told { access::say(self.touch, &what, is_urgent); self.told = what; }
        Ok(())
    }
    /// What a screen reader says of it without being asked: a question whole, an answer whole, else the line. Never what the person says themselves.
    fn aloud(&self) -> (String, bool) {
        let c = &self.cover;
        if let Some(a) = c.question() { let q = &a.q; let mut all = vec![q.title.clone()]; all.extend(q.about.iter().map(|t| face::as_written(t))); all.extend([q.note.clone(), q.hint.clone(), q.yes.text.clone()]); all.extend(q.more.iter().map(|m| m.text.clone())); all.push(q.no.text.clone()); all.retain(|t| !t.is_empty()); return (all.join(". "), true); }
        if let Some(l) = &c.line { return (l.text.clone(), l.sign == crate::Sign::Trouble); }
        match (&c.going, &c.answer) { (Going::Working { doing, .. }, _) => (doing.clone(), false), (Going::Listening { hint, .. }, _) => (hint.clone(), false), (_, Some(a)) => (format!("{}. {}", a.card.title, crate::md::plain(&a.blocks)), false), _ => (String::new(), false) }
    }
    /// Only what is under the hands is another colour, or a caret blinks: nothing is laid out again.
    fn repaint(&mut self, env: &Env) {
        let (s, shape) = (self.board.scale, self.shape);
        self.board.step();
        let _ = self.v.write(&env.stage, &env.look, self.at.w, self.at.h, s, false, |p| paint(&mut self.board, p, &shape));
    }
    fn leave(&mut self, env: &Env) {
        if !self.is_up { return; }
        self.is_up = false;
        self.kind = 0;
        self.told.clear();
        self.v.leave(&env.stage);
        win::hide(self.touch);
        self.board.left();
        self.leaves = env.now() + if env.look.moves { 0.13 } else { 0.0 };
        env.shared.guard(|g| { g.capsule = None; g.asking = None; });
    }

    fn has_leaf(&self, env: &Env) -> bool { env.looks.keep_leaf || !self.behind.is_empty() }
    /// Whatever its time has come for. Says when it wants to be asked again, and whether it moves.
    pub fn turn(&mut self, env: &Env) -> Option<Duration> {
        let now = env.now();
        if self.leaves > 0.0 && self.leaves <= now { self.leaves = 0.0; if !self.is_up { win::hide(self.pic); self.v.empty(); } }
        if let Some(q) = self.cover.question() {
            // It has to lie there to be read: not behind a locked door, not under somebody else's window.
            if self.is_up && (now - self.looked >= 0.4 || q.seen.is_none()) {
                self.looked = now;
                let is_seen = self.can_be_seen();
                if !is_seen { win::show(self.pic, None); win::show(self.touch, None); }
                if is_seen != q.seen.is_some() { self.cover.seen(is_seen, now); self.is_new = true; }
            }
        }
        if self.cover.tick(now) && let Some(q) = self.cover.answered(now) { env.tell(Did::Unanswered(q.no.id)); self.is_new = true; }
        let shown = (self.cover.answer_id(), self.cover.line.as_ref().map(|l| l.rests));
        if self.is_up && self.shown != shown { self.is_new = true; }
        self.shown = shown;
        if self.copied > 0.0 && self.copied <= now { self.copied = 0.0; self.is_new = true; }
        if self.aside > 0.0 && self.aside <= now { self.aside = 0.0; self.is_new = true; }
        // Windows can lose what is behind the glass when the computer has just started: it is made again a few times, which nobody sees.
        if self.remake.first().is_some_and(|t| *t <= now) { self.remake.remove(0); if env.has_glass() { let _ = self.dress(env, true); self.is_new = true; } }
        if self.wants > 0.0 && (self.wants <= now || !self.is_writing() || win::to_front(self.touch)) { self.wants = 0.0; }
        if self.reminds > 0.0 && self.reminds <= now { self.reminds = 0.0; self.is_new = true; }
        // The leaf does not lie over a film. Nobody tells when one begins, so it is looked at now and then, and only while there is a leaf.
        if self.has_leaf(env) && now >= self.full.1 { let was = self.full.0; self.full = (win::is_full(), now + 3.0); self.is_new |= was != self.full.0; }
        if self.dead_until(now) { self.is_new = true; }
        self.board.tick();
        if self.is_new { if let Err(e) = self.refresh(env) { env.failed("the capsule", &e); } }
        else if self.is_up && self.board.is_new { self.repaint(env); }
        access::follow(self.touch, &mut self.board);
        if self.is_up && self.board.is_new { return Some(Duration::ZERO); }
        let mut next = self.cover.next(now).map(|t| t - now);
        for t in [self.leaves, self.copied, self.aside, self.reminds, if self.wants > 0.0 { now + 0.03 } else { 0.0 }, if self.has_leaf(env) { self.full.1 } else { 0.0 }, self.remake.first().copied().unwrap_or(0.0)] { if t > 0.0 { next = Some(next.map_or(t - now, |n| n.min(t - now))); } }
        let text = self.board.next_text().map(|t| t.saturating_duration_since(Instant::now()));
        let next = next.map(|s| Duration::from_secs_f64(s.clamp(0.001, 3600.0)));
        match (next, text) { (Some(a), Some(b)) => Some(a.min(b.max(Duration::from_millis(5)))), (a, b) => a.or(b) }
    }
    /// The moment a question wakes up, and each second it counts down.
    fn dead_until(&mut self, now: f64) -> bool {
        let Some(q) = self.cover.question() else { self.was_dead = (false, 0); return false };
        let left = q.left(now);
        let state = (q.is_dead(now), if left < 15.0 { left.ceil() as i32 } else { 99 });
        std::mem::replace(&mut self.was_dead, state) != state
    }
    fn can_be_seen(&self) -> bool {
        // On the lock screen and under Windows' own permission dialog another desktop has the hands.
        match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) } { Ok(d) => { let _ = unsafe { CloseDesktop(d) }; } Err(_) => return false }
        if self.aside > 0.0 { return false; }
        [YES, NO].iter().filter_map(|b| place_of(&self.board, id(b))).all(|r| { let p = POINT { x: self.at.x + ((r.x + r.w / 2.0) * self.board.scale) as i32, y: self.at.y + ((r.y + r.h / 2.0) * self.board.scale) as i32 }; unsafe { WindowFromPoint(p) == self.touch } })
    }

    /// The words for what the pointer rests on, and where that is.
    pub fn tip(&self) -> Option<(String, Rect)> { let s = self.board.scale; self.board.tip().filter(|_| self.is_up && self.grab.is_none()).map(|t| (t.tip.clone(), Rect::new(self.at.x + (t.at.x * s) as i32, self.at.y + (t.at.y * s) as i32, (t.at.w * s) as i32, (t.at.h * s) as i32))) }

    pub fn aside(&mut self, env: &Env) { self.aside = env.now() + 2.0; }
    /// A press that was taken before anybody else heard of it.
    pub fn pressed(&mut self, env: &Env, x: i32, y: i32, down: bool) { let (msg, p) = (if down { WM_LBUTTONDOWN } else { WM_LBUTTONUP }, (x - self.at.x, y - self.at.y)); self.hear(env, &Ev { hwnd: self.touch.0 as isize, msg, wp: 0, lp: (p.0 & 0xFFFF) as isize | ((p.1 & 0xFFFF) as isize) << 16 }); }

    pub fn hear(&mut self, env: &Env, e: &Ev) {
        let (px, py) = e.point();
        let (x, y) = (px as f32 / self.board.scale, py as f32 / self.board.scale);
        match e.msg {
            WM_MOUSEMOVE => {
                let p = win_pointer();
                if let Some(g) = &mut self.grab {
                    if g.is_field { self.to_field(WM_MOUSEMOVE, 1, x, y); return; }
                    if !g.is_moving && (p.0 - g.x).abs() + (p.1 - g.y).abs() >= 4 { g.is_moving = true; self.board.let_go(); }
                    if g.is_moving { self.drag(env); return; }
                }
                if self.board.hands.over == 0 { win::watch(self.touch); }
                let h = self.board.moved(x, y);
                win::hand(h);
                self.hold(env, true);
            }
            WM_MOUSELEAVE => { self.board.left(); self.hold(env, false); }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let p = win_pointer();
                let what = self.board.down(x, y);
                let is_leaf = matches!(&what, Press::Control(i) if *i == id("leaf"));
                let is_field = matches!(what, Press::Field(..));
                if is_field { self.take_keys(env); self.to_field(e.msg, 1, x, y); }
                if is_field || is_leaf || what == Press::Empty { self.grab = Some(Grab { x: p.0, y: p.1, from: self.at, is_moving: false, is_field }); }
                if e.wp != 0 { unsafe { SetCapture(self.touch); } }
            }
            WM_LBUTTONUP => {
                let grab = self.grab.take();
                if grab.as_ref().is_some_and(|g| g.is_field) { self.to_field(WM_LBUTTONUP, 0, x, y); }
                let did = self.board.up(x, y);
                let _ = unsafe { ReleaseCapture() };
                if grab.is_some_and(|g| g.is_moving) { self.dropped(env); } else if let Some((i, a)) = did { self.act(env, i, a); }
            }
            WM_CAPTURECHANGED => { if self.grab.take().is_some_and(|g| g.is_moving) { self.dropped(env); } self.board.let_go(); }
            WM_MOUSEWHEEL => { let p = win_pointer(); self.board.wheel((p.0 - self.at.x) as f32 / self.board.scale, (p.1 - self.at.y) as f32 / self.board.scale, e.wheel() * 72.0); }
            // Told a little later than it happened: what counts is who has the keyboard now.
            WM_KILLFOCUS if unsafe { GetFocus() } == self.touch => {}
            WM_SETFOCUS => { self.field(|f| f.focus(true)); self.board.hands.focus = id(REPLY); self.hold(env, true); self.board.is_new = true; }
            WM_KILLFOCUS => {
                self.field(|f| f.focus(false));
                self.board.is_new = true;
                self.board.hands.by_key = false;
                self.hold(env, false);
                // What has been begun is not lost because they looked somewhere else.
                if self.line.is_some() && self.field(|f| f.is_empty()).unwrap_or(true) { self.close_line(env); }
            }
            WM_CLOSE => self.escape(env),
            win::ASIDE => self.aside(env),
            win::PRESSED if e.lp == access::REVEAL => self.board.reveal(e.wp as u64),
            win::PRESSED if e.lp == access::WRITE => if let Some(t) = access::written(self.touch, e.wp as u64) { self.field(|f| f.set(&t)); self.is_new = true; },
            win::PRESSED => if let Some(s) = self.board.spots.iter().find(|s| s.id == e.wp as u64).cloned() && !s.say.is_off { if matches!(s.say.role, Role::Edit) { self.take_keys(env); } else { self.act(env, s.id, s.act); } },
            win::FOCUSED if self.board.spot(e.wp as u64).is_some_and(|s| matches!(s.say.role, Role::Edit)) => self.take_keys(env),
            _ => {}
        }
    }
    fn hold(&mut self, env: &Env, on: bool) { let is_writing = self.field(|f| f.has_focus).unwrap_or(false); self.cover.hold(on || is_writing || self.line.is_some(), env.now()); }
    fn to_field(&self, msg: u32, wp: usize, x: f32, y: f32) { if let Some(r) = place_of(&self.board, id(REPLY)) { let s = self.board.scale; let (px, py) = (((x - r.x) * s) as i32, ((y - r.y) * s) as i32); self.field(|f| { f.touched(); f.send(msg, wp, (px & 0xFFFF) as isize | ((py & 0xFFFF) as isize) << 16) }); } }
    fn drag(&mut self, _: &Env) { self.is_new = true; }
    fn dropped(&mut self, env: &Env) {
        let m = unsafe { MonitorFromRect(&windows::Win32::Foundation::RECT { left: self.at.x, top: self.at.y, right: self.at.right(), bottom: self.at.bottom() }, MONITOR_DEFAULTTONEAREST) };
        if let Some(s) = win::screen(m) { self.screen = Some(s); let (x, y) = place::share(s.work, self.at); env.tell(Did::Moved(x, y)); self.moved = Some((x, y)); }
        self.is_new = true;
    }

    pub fn act(&mut self, env: &Env, _: Id, a: Act) {
        let now = env.now();
        self.is_new = true;
        match a {
            Act::Yes | Act::More(_) => {
                if self.cover.question().is_none_or(|q| q.is_dead(now)) { return; }
                let Some(q) = self.cover.answered(now) else { return };
                env.tell(if let Act::More(m) = a { Did::More(m) } else { Did::Yes(q.yes.id) });
            }
            Act::No_ => if let Some(q) = self.cover.answered(now) { env.tell(Did::No(q.no.id)) },
            Act::Tell(d) => { if matches!(d, Did::Button(_)) { if self.cover.line.as_ref().is_some_and(|l| l.button.as_ref().is_some_and(|b| Did::Button(b.id.clone()) == d)) { self.cover.close_line(); } else { self.cover.close_answer(); } } env.tell(d); }
            Act::Link(l) => env.tell(Did::Link(l)),
            Act::Copy(t) => if copy(self.touch, &t) { self.copied = now + 2.0; env.tell(Did::Copied); },
            Act::Close => { self.cover.close_answer(); self.drop_line(env); env.tell(Did::Close); }
            Act::Clear => { self.cover.close_line(); env.tell(Did::Close); }
            Act::Stop => env.tell(Did::Stop),
            Act::Write => env.tell(Did::Write),
            Act::Leaf => env.tell(Did::Leaf),
            Act::Send => self.send(env),
            _ => {}
        }
    }

    // ---- writing ----
    pub fn write(&mut self, env: &Env, hint: String, earlier: Vec<String>) {
        let at = earlier.len();
        if self.cover.question().is_some() && self.line.is_none() && let Some(t) = self.field(|f| f.text()).filter(|t| !t.trim().is_empty()) { self.kept = t; self.field(|f| f.set("")); }
        self.line = Some(Line { hint, earlier, at, is_past: false });
        if let Err(e) = self.refresh(env) { env.failed("the line", &e); }
        self.take_keys(env);
    }
    fn take_keys(&mut self, env: &Env) {
        let front = unsafe { GetForegroundWindow() };
        if front != self.touch {
            self.before = front;
            self.wants = if win::to_front(self.touch) { 0.0 } else { env.now() + 0.6 };
        }
        unsafe { let _ = SetFocus(Some(self.touch)); }
        self.board.hands.focus = id(REPLY);
        self.is_new = true;
    }
    fn give_back(&mut self) {
        let b = std::mem::take(&mut self.before);
        if unsafe { GetForegroundWindow() } == self.touch && !b.is_invalid() && unsafe { IsWindow(Some(b)).as_bool() } { let _ = unsafe { SetForegroundWindow(b) }; }
    }
    fn drop_line(&mut self, env: &Env) { self.line = None; self.board.texts.0.borrow_mut().clear(); self.give_back(); self.hold(env, false); self.is_new = true; }
    pub fn close_line(&mut self, env: &Env) { if self.line.is_some() { self.drop_line(env); env.tell(Did::LineClosed); } }
    fn send(&mut self, env: &Env) {
        // What was written before a question came is not an answer to it.
        if self.cover.question().is_some_and(|q| q.is_dead(env.now())) { return; }
        let Some(t) = self.field(|f| f.text()) else { return };
        let t = t.trim().to_string();
        if t.is_empty() { return; }
        self.cover.wrote();
        self.field(|f| f.set(""));
        self.drop_line(env);
        env.tell(Did::Wrote(t));
    }
    fn escape(&mut self, env: &Env) { if self.line.is_some() { self.close_line(env); } else { self.field(|f| f.set("")); self.give_back(); self.is_new = true; } }
    /// What is typed while the line has the keyboard. None: Windows does with it what it always does.
    pub fn letters(&mut self, env: &Env, e: &Ev) -> Option<isize> {
        // The keyboard is still here, but there is nothing to write in while something is asked: a letter is not to end up where nobody sees it.
        if !self.is_writing() { return if matches!(e.msg, WM_SYSKEYDOWN | WM_SYSKEYUP) { None } else { Some(0) }; }
        let vk = VIRTUAL_KEY(e.wp as u16);
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let on_field = self.board.hands.focus == id(REPLY) || self.board.hands.focus == 0;
        self.is_new |= matches!(e.msg, WM_KEYDOWN | WM_CHAR | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION);
        match e.msg {
            WM_KEYDOWN if vk == VK_ESCAPE => { self.escape(env); return Some(0); }
            WM_KEYDOWN if vk == VK_TAB => { self.board.key(vk, shift, env.look.is_rtl); return Some(0); }
            WM_KEYDOWN if !on_field => { if let Some(Some((i, a))) = self.board.key(vk, shift, env.look.is_rtl) { self.act(env, i, a); } return Some(0); }
            WM_CHAR if !on_field => return Some(0),
            WM_KEYDOWN if vk == VK_RETURN && !shift => { self.send(env); return Some(0); }
            WM_CHAR if matches!(e.wp, 9 | 27) || e.wp == 13 && !shift || e.wp == 10 => return Some(0),
            WM_KEYDOWN if vk == VK_UP || vk == VK_DOWN => if self.recall(vk == VK_UP) { return Some(0); },
            WM_KEYDOWN if vk == VK_BACK && ctrl => {}
            WM_SYSKEYDOWN | WM_SYSKEYUP => return None,
            WM_KEYDOWN | WM_CHAR => if let Some(l) = &mut self.line { l.is_past = false; },
            _ => {}
        }
        self.field(|f| { f.touched(); f.send(e.msg, e.wp, e.lp) }).flatten()
    }
    /// What was sent before, but never over something they have begun.
    fn recall(&mut self, back: bool) -> bool {
        let is_empty = self.field(|f| f.is_empty()).unwrap_or(true);
        let Some(l) = &mut self.line else { return false };
        if !is_empty && !l.is_past || l.earlier.is_empty() { return false; }
        let at = if back { l.at.saturating_sub(1) } else { (l.at + 1).min(l.earlier.len()) };
        l.at = at;
        l.is_past = true;
        let t = l.earlier.get(at).cloned().unwrap_or_default();
        self.field(|f| f.set(&t));
        true
    }
    pub fn end(&mut self) { for h in self.windows() { win::end(h); } }
}

fn paint(b: &mut Board, p: &crate::gfx::Pen, shape: &face::Shape) {
    if shape.is_serious { let c = p.look.of(Ink::GraveWash); p.slope(crate::gfx::R::new(0.0, 0.0, shape.w, 90.0), 0.0, c, Rgba(c.0 & 0xFF_FFFF)); }
    b.draw(p);
}
fn place_of(b: &Board, i: Id) -> Option<crate::gfx::R> { b.spot(i).map(|s| s.at) }
fn win_pointer() -> (i32, i32) { let mut p = POINT::default(); let _ = unsafe { GetCursorPos(&mut p) }; (p.x, p.y) }

/// Onto the clipboard. Another program may hold it for a moment, so it is asked for a few times.
pub fn copy(h: HWND, t: &str) -> bool {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let text = wf_base::text::wide(&t.replace("\r\n", "\n").replace('\n', "\r\n"));
    for _ in 0..8 {
        if unsafe { OpenClipboard(Some(h)) }.is_ok() {
            // SAFETY: the memory is ours until Windows has taken it, and it is as long as what is copied into it.
            let ok = (|| unsafe {
                EmptyClipboard()?;
                let m = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
                let p = GlobalLock(m) as *mut u16;
                if p.is_null() { return Err(windows::core::Error::from_thread()); }
                std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
                let _ = GlobalUnlock(m);
                // From here it is Windows' own.
                SetClipboardData(13, Some(HANDLE(m.0)))?;
                Ok(())
            })().is_ok();
            let _ = unsafe { CloseClipboard() };
            return ok;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    false
}
