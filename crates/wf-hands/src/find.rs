//! Finding what is meant: waiting for it, bringing it into view, and saying in one line how to go on when it cannot be had.
use crate::input::trouble;
use crate::pick::{self, Miss};
use crate::tell::{self, No, Order};
use crate::win::{self, hwnd};
use crate::{Found, Hands, Look, Snag, Target, Trouble, desk, menus};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::{cut, plain_name};
use wf_eyes::{Blind, Control, Element, Kind, Scene, ShutOut, Size, Window};
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindowAsync};

/// So long it is waited for that one of two goes, or that another comes.
const ENOUGH: Duration = Duration::from_millis(1000);
/// So long may one reading of a window take.
const READING: Duration = Duration::from_millis(1500);

pub fn stopped() -> Trouble { trouble(Snag::Stopped, "stopped before it was done") }
pub fn blind(b: Blind, w: &str) -> Trouble {
    match b {
        Blind::Private => trouble(Snag::Private, "that window is private: it is neither read nor touched"),
        Blind::Gone => trouble(Snag::NotThere, "that window is no longer there: look at which windows are open"),
        Blind::Stuck => trouble(Snag::Stuck, format!("'{w}' is not answering just now. That often passes: wait and look again. Do not close it unasked")),
        Blind::OutOfReach => trouble(Snag::OutOfReach, format!("'{w}' runs as administrator, so Windows lets nothing of ours through to it: only the person can use it")),
        Blind::ShutOut(s) => shut_out(s), Blind::Stopped => stopped(),
        Blind::Failed(why) => trouble(Snag::Failed, format!("'{w}' could not be read ({why}). Look at a picture of it")),
    }
}
pub fn shut_out(s: ShutOut) -> Trouble { trouble(Snag::ShutOut, match s { ShutOut::Permission => "Windows asks the person for permission on a screen of its own. Only they can answer: wait, and then look", ShutOut::Locked => "the screen is locked: only the person can open it", ShutOut::Other => "Windows shows a screen of its own that nothing gets into. Only the person can go on from there" }) }
/// Nothing is done to a window that must not be touched, whoever found it.
pub fn may_touch(w: &Window) -> Result<(), Trouble> { if w.is_private { Err(blind(Blind::Private, &w.title)) } else if w.is_out_of_reach { Err(blind(Blind::OutOfReach, &w.title)) } else { Ok(()) } }

/// A control as it is now.
pub enum Now { Is(Box<Control>), Gone, /** Its program did not answer in time, which says nothing. */ Late }

impl Hands {
    /// As the window is now and not as it was when something was found in it: the person was asked in between, and a page may have become another.
    /// One that waits for the answer to a question takes nothing, and its controls would do what they are told all the same.
    pub(crate) fn may_still(&self, f: &Found, stop: &Stop) -> Result<(), Trouble> {
        let w = &f.window;
        may_touch(w)?;
        may_touch(&self.i.eyes.window(w.id).ok_or_else(|| blind(Blind::Gone, &w.title))?)?;
        let own = win::root(hwnd(f.control.as_ref().map(|c| c.window).filter(|w| *w != 0).unwrap_or(w.id)));
        // The answer to a question lets go of it a moment before the window behind takes anything again.
        if !win::is_there(own) || stop.until(Duration::from_millis(300), || win::is_enabled(own).then_some(())).is_some() { return Ok(()); }
        if stop.is_set() { return Err(stopped()); }
        let title = cut(&win::title(own), 80);
        Err(match desk::question(own) { Some(q) => trouble(Snag::Covered, format!("'{title}' has put a question, '{}', which has to be answered before anything else in it", cut(&desk::called(q), 80))), None => trouble(Snag::SwitchedOff, format!("'{title}' takes nothing just now: its program has switched it off while it is at work. Wait a moment and try again")) })
    }

    /// One look at one control, which can be stopped although its program does not answer.
    pub(crate) fn now(&self, c: &Control, stop: &Stop) -> Now {
        let look = || {
            let t = Instant::now();
            let (eyes, c) = (self.i.eyes.clone(), c.clone());
            match crate::aside::ask(move || eyes.again(&c)).wait(Duration::from_millis(1000), stop) { Ok(Some(c)) => Now::Is(Box::new(c)), Ok(None) if t.elapsed() < Duration::from_millis(350) => Now::Gone, _ => Now::Late }
        };
        // A busy program can say in no time that it knows of no such thing. To be gone counts as proof that a press worked, so it is asked twice,
        // and a window that does not answer has said nothing.
        match look() { Now::Gone if win::is_there(hwnd(c.window)) => if !stop.rest(Duration::from_millis(80)) { Now::Late } else { match look() { Now::Gone if win::is_there(hwnd(c.window)) && !win::answers(hwnd(c.window), Duration::from_millis(100)) => Now::Late, n => n } }, n => n }
    }
    pub(crate) fn again(&self, c: &Control, stop: &Stop) -> Option<Control> { if let Now::Is(c) = self.now(c, stop) { Some(*c) } else { None } }
    pub(crate) fn is_gone(&self, c: &Control, stop: &Stop) -> bool { matches!(self.now(c, stop), Now::Gone) }
    /// As it is now, or why not. A program that is busy is given time: that it does not answer does not mean that the thing is gone.
    pub(crate) fn still(&self, c: &Control, name: &str, stop: &Stop) -> Result<Control, Trouble> {
        let until = Instant::now() + Duration::from_millis(2500);
        loop {
            match self.now(c, stop) { Now::Is(c) => return Ok(*c), _ if stop.is_set() => return Err(stopped()), Now::Gone => return Err(crate::press::gone(name)), Now::Late if Instant::now() > until => return Err(trouble(Snag::Stuck, format!("the program of {name} is busy and does not answer: wait a moment and try again"))), Now::Late => {} }
        }
    }
    pub(crate) fn at_point(&self, x: i32, y: i32, stop: &Stop) -> Option<Control> { let eyes = self.i.eyes.clone(); crate::aside::ask(move || eyes.at(x, y)).wait(Duration::from_millis(1000), stop).ok().flatten() }
    pub(crate) fn focused(&self, stop: &Stop) -> Option<Control> { let eyes = self.i.eyes.clone(); crate::aside::ask(move || eyes.focus()).wait(Duration::from_millis(1000), stop).ok().flatten() }
}

/// A list whose lines are the same for so long has come to rest: more than a frame, also at 60 a second.
const STANDS: Duration = Duration::from_millis(25);

pub(crate) enum Fetched { Nothing, /** It is in sight now, and is found by reading again. */ Shown, It(Box<Found>) }

impl Hands {
    /// The window that is meant, or the question it has put, which comes first.
    pub(crate) fn window_of(&self, how: &Look) -> Result<Window, Trouble> {
        let eyes = &self.i.eyes;
        let gone = || blind(Blind::Gone, "");
        let w = match how.window { Some(id) => eyes.window(id).ok_or_else(gone)?, None => match eyes.front() { Some(w) => w, None => return Err(eyes.shut_out().map(shut_out).unwrap_or_else(|| trouble(Snag::NotThere, "no window is in front: open one, or say which"))) } };
        may_touch(&w)?;
        if let Some(q) = desk::question(hwnd(w.id)) && let Some(q) = eyes.window(win::id_of(q)) { may_touch(&q)?; return Ok(q); }
        if w.size == Size::Minimised {
            // Nothing in it has a place while it is put away. It comes back without taking the keyboard.
            let _ = unsafe { ShowWindowAsync(hwnd(w.id), SW_SHOWNOACTIVATE) };
            Stop::new().until(Duration::from_millis(600), || (win::size(hwnd(w.id)) != Size::Minimised).then_some(()));
            return eyes.window(w.id).ok_or_else(gone);
        }
        Ok(w)
    }
    /// Keys go to whatever is in front, and are lost or come much later while that does not answer: then Windows itself has put a picture in its place.
    pub(crate) fn awake(&self, stop: &Stop) -> Result<(), Trouble> {
        let is_awake = || match win::front() { Some(h) => (win::class(h) != "Ghost" && win::answers(h, Duration::from_millis(100))).then_some(()), None => Some(()) };
        if stop.until(Duration::from_secs(10), is_awake).is_some() { return Ok(()); }
        Err(if stop.is_set() { stopped() } else { trouble(Snag::Stuck, format!("'{}' is busy and does not answer, so nothing was typed: wait and try again", cut(&win::front().map(win::title).unwrap_or_default(), 80))) })
    }
    pub(crate) fn scene(&self, w: &Window, stop: &Stop) -> Result<Arc<Scene>, Trouble> {
        if let Some(s) = self.known().filter(|s| s.window.id == w.id) { self.keep_scene(&s); return Ok(s); }
        self.read(w, stop)
    }
    /// What was read since the last act began, if nothing was heard to have changed after it. Of some changes nothing is heard, so what is older than
    /// an act of ours is not true any longer.
    pub fn known(&self) -> Option<Arc<Scene>> { let acted = *self.i.acted.lock().unwrap_or_else(PoisonError::into_inner); self.i.eyes.known().filter(|s| acted.is_none_or(|(began, _)| s.at >= began)) }
    /// Anew, whatever is known.
    pub(crate) fn read(&self, w: &Window, stop: &Stop) -> Result<Arc<Scene>, Trouble> {
        // What was not told of last time will not be this time either, unless there is more time for it.
        let most = self.last_scene().filter(|s| s.window.id == w.id && !s.whole && s.at.elapsed() < Duration::from_secs(30)).map_or(READING, |s| (s.took * 2).clamp(READING, READING * 4));
        let mut s = self.i.eyes.scene(w.id, most, stop).map_err(|b| blind(b, &w.title))?;
        // Asked with little time a slow program tells of next to nothing, however often it is asked. Once with much.
        if s.controls.len() < 8 && !s.whole { s = self.i.eyes.scene(w.id, READING * 4, stop).map_err(|b| blind(b, &w.title))?; }
        self.keep_scene(&s);
        crate::trace(&format!("read: {} things, whole {}", s.controls.len(), s.whole));
        Ok(s)
    }
    fn keep_scene(&self, s: &Arc<Scene>) { *self.i.last.lock().unwrap_or_else(PoisonError::into_inner) = Some((s.clone(), Instant::now())); }
    pub(crate) fn last_scene(&self) -> Option<Arc<Scene>> { self.i.last.lock().unwrap_or_else(PoisonError::into_inner).clone().map(|l| l.0) }
    /// It was read, or known to be still true, after the last act was over. What that one changed is not laid to the next.
    pub(crate) fn is_from_after(&self, s: &Arc<Scene>) -> bool {
        let acted = *self.i.acted.lock().unwrap_or_else(PoisonError::into_inner);
        self.i.last.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|l| Arc::ptr_eq(&l.0, s) && acted.is_none_or(|(_, over)| l.1 >= over))
    }

    /// Filling in a form changes the window with every field, and reading it anew each time takes most of the time. What is only filled in is
    /// taken from the reading of a moment ago, when it is still there, is called the same, and nothing lies over it. What does something by
    /// being pressed is always looked for anew: another of the same name may have come.
    fn quick(&self, w: &Window, name: &str, how: &Look, stop: &Stop) -> Option<Found> {
        if how.nth.is_some() || self.known().is_some() { return None; }
        let old = self.last_scene().filter(|s| s.window.id == w.id && s.at.elapsed() < Duration::from_secs(8))?;
        let i = pick::pick(&old, name, how).ok().filter(|i| pick::is_sure(&old, *i, name))?;
        let c = old.controls.get(i).filter(|c| c.n > 0 && c.window == w.id && matches!(c.kind, Kind::Field | Kind::Document | Kind::Tick | Kind::Switch | Kind::Radio | Kind::Combo | Kind::Slider | Kind::Spinner | Kind::Date | Kind::List))?;
        let mut now = self.again(c, stop).filter(|n| n.kind == c.kind && plain_name(&n.name) == plain_name(&c.name) && !n.state.is_off && !n.state.is_out_of_sight && !n.rect.is_empty())?;
        // Some hold their text in a field of their own inside, and asked alone they say nothing of it.
        let has_text = |c: &Control| c.value.as_ref().is_some_and(|v| !v.is_empty());
        if has_text(c) && !has_text(&now) { now.value = self.field_in(&now, stop)?.value; }
        let mut f = found(&old, i)?;
        f.window = w.clone();
        f.at = middle(&now, w);
        let there = self.at_point(f.at.0, f.at.1, stop)?;
        if stop.is_set() || there.window != now.window || there.rect.both(&now.rect) != there.rect { return None; }
        f.control = Some(now);
        Some(f)
    }

    pub(crate) fn find_one(&self, t: &Target, how: &Look, stop: &Stop) -> Result<Found, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        match t {
            Target::Name(n) => self.by_name(n, how, stop),
            Target::Number(n) => self.by_number(*n, how, stop),
            Target::Control(c) => self.as_it_is(c, how, stop),
            Target::Place(x, y) => self.at_place(*x, *y, stop),
        }
    }
    pub(crate) fn find_every(&self, t: &Target, how: &Look, stop: &Stop) -> Vec<Found> {
        let Target::Name(n) = t else { return self.find_one(t, how, stop).into_iter().collect() };
        let until = Instant::now() + how.patience;
        loop {
            let Ok(w) = self.window_of(how) else { return Vec::new() };
            let watch = self.i.eyes.watch(Some(w.id));
            let Ok(s) = self.scene(&w, stop) else { return Vec::new() };
            let mut v = pick::all(&s, n, how);
            if !how.any { v.retain(|i| s.controls.get(*i).is_some_and(|c| !c.state.is_off)); }
            if let Some(n) = how.nth { v = v.get(n.max(1) as usize - 1).copied().into_iter().collect(); }
            if !v.is_empty() || Instant::now() >= until || stop.is_set() { return v.into_iter().filter_map(|i| found(&s, i)).collect(); }
            watch.settle(Duration::from_millis(30), until.saturating_duration_since(Instant::now()), stop);
        }
    }

    fn by_number(&self, n: u32, how: &Look, stop: &Stop) -> Result<Found, Trouble> {
        let eyes = &self.i.eyes;
        let unknown = || trouble(Snag::NotThere, format!("[{n}] is not a number in what was read last. Read the window again and use the number shown there"));
        if n == 0 { return Err(unknown()); }
        if let Some(s) = self.known() && let Some(i) = s.controls.iter().position(|c| c.n == n) { return self.ready(&s, i, how, stop); }
        let first = self.window_of(how);
        let ids: Vec<Window> = first.iter().cloned().chain(if how.window.is_some() { Vec::new() } else { eyes.windows() }).collect();
        let mut done = Vec::new();
        for w in ids.into_iter().take(8) {
            if done.contains(&w.id) || w.is_private || w.size == Size::Minimised { continue; }
            done.push(w.id);
            if stop.is_set() { return Err(stopped()); }
            if let Ok(s) = self.scene(&w, stop) && let Some(i) = s.controls.iter().position(|c| c.n == n) { return self.ready(&s, i, how, stop); }
        }
        first.map(|_| ()).and(Err(unknown()))
    }

    /// A control somebody has kept: as it is now, or the one that has taken its place in a window that was drawn anew.
    fn as_it_is(&self, c: &Control, how: &Look, stop: &Stop) -> Result<Found, Trouble> {
        let eyes = &self.i.eyes;
        let w = eyes.window(c.window).or_else(|| eyes.window(win::id_of(win::root(hwnd(c.window))))).ok_or_else(|| blind(Blind::Gone, ""))?;
        may_touch(&w)?;
        if c.class.as_ref() == menus::CLASS { return Ok(Found { at: c.rect.middle(), control: Some(c.clone()), around: String::new(), window: w }); }
        if c.element.is_some() && let Some(now) = self.again(c, stop) && now.kind == c.kind && (plain_name(&now.name) == plain_name(&c.name) || pick::is_kind(c, Kind::Field)) {
            let s = Scene { window: w, controls: vec![now], scrollers: Vec::new(), page: None, whole: true, address: None, at: Instant::now(), took: Duration::ZERO };
            return self.ready(&s, 0, how, stop);
        }
        let s = self.scene(&w, stop)?;
        let same = |o: &Control| o.kind == c.kind && o.name == c.name && (c.auto_id.is_empty() || o.auto_id == c.auto_id);
        let v: Vec<usize> = s.controls.iter().enumerate().filter(|(_, o)| same(o)).map(|(i, _)| i).collect();
        // Where it was, if there are more of them.
        let near: Vec<usize> = v.iter().copied().filter(|i| s.controls.get(*i).is_some_and(|o| (o.rect.x - c.rect.x).abs() < 12 && (o.rect.y - c.rect.y).abs() < 12)).collect();
        match (&v[..], &near[..]) { ([i], _) | (_, [i]) => self.ready(&s, *i, how, stop), ([], _) => Err(trouble(Snag::NotThere, format!("{} is no longer there. Read the window again", pick::told(c)))), _ => Err(self.several(&s, &v, &c.name)) }
    }

    fn at_place(&self, x: i32, y: i32, stop: &Stop) -> Result<Found, Trouble> {
        let eyes = &self.i.eyes;
        if let Some(s) = eyes.shut_out() { return Err(shut_out(s)); }
        if win::screen_at(x, y).is_none_or(|s| !s.whole.has(x, y)) { return Err(trouble(Snag::OutOfReach, format!("{x}, {y} is outside of the screens"))); }
        let c = self.at_point(x, y, stop);
        let w = match &c { Some(c) => eyes.window(win::id_of(win::root(hwnd(c.window)))), None => win::at(x, y).and_then(|h| eyes.window(win::id_of(h))) }.ok_or_else(|| trouble(Snag::NotThere, format!("there is no window at {x}, {y}")))?;
        may_touch(&w)?;
        Ok(Found { control: c, window: w, at: (x, y), around: String::new() })
    }

    fn by_name(&self, name: &str, how: &Look, stop: &Stop) -> Result<Found, Trouble> {
        if plain_name(name).is_empty() { return Err(trouble(Snag::WrongUse, "there is no name to look for")); }
        let began = Instant::now();
        let until = began + how.patience;
        let mut fetched = false;
        let mut searched: Option<Instant> = None;
        let mut has_asked = false;
        let mut unsure = 0;
        // What there is will not become another for being waited for: which of two is meant, or that the button there does something else.
        let mut is_plain = false;
        let old = self.last_scene();
        loop {
            let last = Instant::now() >= until || is_plain && began.elapsed() > ENOUGH;
            let w = match self.window_of(how) { Ok(w) => w, Err(t) if last || !matches!(t.kind, Snag::NotThere) || how.window.is_some() => return Err(t), Err(_) => { if !stop.rest(Duration::from_millis(30)) { return Err(stopped()); } continue; } };
            // Before it is read, so that nothing that comes while it is read is missed.
            if !fetched && began.elapsed() < Duration::from_millis(100) && let Some(f) = self.quick(&w, name, how, stop) { return Ok(f); }
            let watch = (!last).then(|| self.i.eyes.watch(Some(w.id)));
            let s = match self.scene(&w, stop) { Ok(s) => s, Err(t) if last || !matches!(t.kind, Snag::Stuck | Snag::Failed | Snag::NotThere) => return Err(t), Err(_) => { if !stop.rest(Duration::from_millis(50)) { return Err(stopped()); } continue; } };
            let why = match pick::pick(&s, name, how) {
                // "Save as type" is not meant by "Save" when the button has only not been told of yet.
                Ok(i) if !pick::is_sure(&s, i, name) => {
                    unsure += 1;
                    if unsure <= 3 { if !stop.rest(Duration::from_millis(80)) { return Err(stopped()); } continue; }
                    trouble(Snag::NotThere, format!("nothing is called just '{}' in '{}', which is slow and has not told of everything yet. There is {}: say its whole name if that is meant, or try again", cut(name, 80), cut(&s.window.title, 80), s.controls.get(i).map(pick::told).unwrap_or_default()))
                }
                Ok(i) => match self.ready(&s, i, how, stop) { Ok(f) => return Ok(f), Err(t) => t },
                Err(m) => {
                    // "File > Export": the way there is gone step by step.
                    if m == Miss::None && !how.still && let Some(r) = self.by_way(&w, &s, name, how, stop) { match r { Ok(f) => return Ok(f), Err(t) if last => return Err(t), Err(_) => {} } }
                    // In a dialog that lies over the window.
                    if m == Miss::None && let Some(o) = desk::over(hwnd(w.id)).and_then(|o| self.i.eyes.window(win::id_of(o))) && may_touch(&o).is_ok() && let Ok(s) = self.read(&o, stop) && let Ok(i) = pick::pick(&s, name, how) && pick::is_sure(&s, i, name) { return self.ready(&s, i, how, stop); }
                    // Further down a page, which tells of all that is in it when it is asked by name.
                    if m == Miss::None && !how.still && is_paged(&s) && searched.is_none_or(|t| t.elapsed() > Duration::from_millis(1200)) {
                        searched = Some(Instant::now());
                        if let Some(f) = self.further_down(&w, name, how, stop)? { return Ok(f); }
                    }
                    // Out of sight in a long list, where a program tells of a line only when it is wanted.
                    let others = if m == Miss::None { pick::others(&s, name, how) } else { Vec::new() };
                    is_plain = s.whole && (matches!(m, Miss::Several(_)) || !others.is_empty());
                    if m == Miss::None && !has_asked && !how.still && others.is_empty() && how.kind.is_none_or(|k| k == Kind::ListItem) {
                        has_asked = true;
                        if let Some(f) = self.in_old_lists(&w, &s, old.as_deref(), name, stop)? { return Ok(f); }
                    }
                    if m == Miss::None && !fetched && !how.still && others.is_empty() && how.kind.is_none_or(|k| matches!(k, Kind::ListItem | Kind::Row | Kind::TreeItem | Kind::Cell | Kind::Text | Kind::Link | Kind::Button)) && (last || began.elapsed() > Duration::from_millis(400)) {
                        fetched = true;
                        match self.fetch(&w, &s.controls, name, how, stop)? { Fetched::It(f) => return Ok(*f), Fetched::Shown => continue, Fetched::Nothing => {} }
                    }
                    if others.is_empty() { self.missed(&s, m, name) } else { trouble(Snag::NotThere, format!("nothing is called just '{}' in '{}'. There is {}: say its whole name if that is meant", cut(name, 80), cut(&s.window.title, 80), others.iter().take(4).filter_map(|i| s.controls.get(*i)).map(pick::told).collect::<Vec<_>>().join(", "))) }
                }
            };
            if stop.is_set() { return Err(stopped()); }
            if last { return Err(why); }
            if let Some(watch) = watch { watch.settle(Duration::from_millis(30), until.saturating_duration_since(Instant::now()), stop); }
        }
    }

    fn several(&self, s: &Scene, v: &[usize], name: &str) -> Trouble {
        let list: Vec<String> = v.iter().take(6).filter_map(|i| Some(format!("{} {}", pick::told(s.controls.get(*i)?), pick::place_of(s, *i)))).collect();
        trouble(Snag::Several, format!("{} things are called '{}': {}{}. Say which by its number, by what it is inside, or by nth", v.len(), cut(name, 60), list.join("; "), if v.len() > 6 { "; and more" } else { "" }))
    }
    fn missed(&self, s: &Scene, m: Miss, name: &str) -> Trouble {
        let (name, title) = (cut(name, 80), cut(&s.window.title, 80));
        let named = |v: Vec<usize>| v.iter().filter_map(|i| s.controls.get(*i)).map(pick::told).collect::<Vec<_>>().join(", ");
        match m {
            Miss::Several(v) => self.several(s, &v, &name),
            Miss::Off(i) => trouble(Snag::SwitchedOff, format!("{} is there and cannot be used now: something has to be filled in or chosen first, or it is still loading", s.controls.get(i).map(pick::told).unwrap_or_default().replace(" (switched off)", ""))),
            Miss::Few(n) => trouble(Snag::NotThere, format!("only {n} are called '{name}' in '{title}'")),
            Miss::None if s.controls.is_empty() && !s.whole => trouble(Snag::Stuck, format!("'{title}' is slow and has told of nothing that is in it yet: try again in a moment")),
            Miss::None if s.controls.is_empty() => trouble(Snag::NotThere, format!("'{title}' tells of nothing that is in it. Look at a picture of it and use a place on the screen")),
            Miss::None => {
                let near = pick::like(s, &name, 5);
                let slow = if s.whole { "" } else { " It is slow and has not told of everything yet: try again." };
                let hint = if near.is_empty() { format!(" Read the window, or scroll: {} things are in sight", s.controls.iter().filter(|c| c.n > 0).count()) } else { format!(" Like it: {}", named(near)) };
                trouble(Snag::NotThere, format!("nothing is called '{name}' in '{title}'.{slow}{hint}"))
            }
        }
    }

    /// Goes through menus to the last part of "File > Export". None when it is no such name.
    fn by_way(&self, w: &Window, s: &Scene, name: &str, how: &Look, stop: &Stop) -> Option<Result<Found, Trouble>> {
        let parts: Vec<&str> = name.split(['>', '→', '›']).map(str::trim).collect();
        if parts.len() < 2 || parts.len() > 6 || parts.iter().any(|p| plain_name(p).is_empty()) { return None; }
        // An old menu says what is in it without being opened, and takes the order for it.
        if let Some(r) = menus::find(w, &parts) { return Some(r); }
        let mut s = Arc::new(s.clone());
        for (n, part) in parts.iter().enumerate() {
            let is_last = n + 1 == parts.len();
            let until = Instant::now() + if n == 0 { Duration::ZERO } else { Duration::from_millis(2000) };
            let i = loop {
                match pick::pick(&s, part, &Look { nth: None, inside: if is_last { how.inside.clone() } else { None }, kind: if is_last { how.kind } else { None }, any: how.any, ..Look::default() }) {
                    Ok(i) if pick::is_sure(&s, i, part) => break i,
                    Ok(_) if Instant::now() < until => {}
                    Ok(_) => return Some(Err(self.missed(&s, Miss::None, part))),
                    Err(m) if Instant::now() >= until || !matches!(m, Miss::None) => return Some(Err({ let mut t = self.missed(&s, m, part); if n > 0 { t.why = format!("'{}' was opened, but {}", parts.get(n - 1).unwrap_or(&""), t.why); } t })),
                    Err(_) => {}
                }
                let watch = self.i.eyes.watch(Some(w.id));
                watch.settle(Duration::from_millis(20), Duration::from_millis(250), stop);
                if stop.is_set() { return Some(Err(stopped())); }
                match self.i.eyes.scene(w.id, READING, stop) { Ok(new) => s = new, Err(b) => return Some(Err(blind(b, &w.title))) }
            };
            let f = match self.ready(&s, i, how, stop) { Ok(f) => f, Err(t) => return Some(Err(t)) };
            if is_last { return Some(Ok(f)); }
            if f.control.as_ref().is_some_and(|c| c.state.open == Some(true)) { continue; }
            if let Err(t) = self.press(&f, &crate::Click::default(), stop) { return Some(Err(t)); }
            match self.i.eyes.scene(w.id, READING, stop) { Ok(new) => s = new, Err(b) => return Some(Err(blind(b, &w.title))) }
        }
        None
    }

    /// What is called so somewhere else on a page, brought into view.
    fn further_down(&self, w: &Window, name: &str, how: &Look, stop: &Stop) -> Result<Option<Found>, Trouble> {
        let want = plain_name(name);
        // By the longest of its words, since a page may write the rest with other spaces and signs in between.
        let Some(word) = name.split_whitespace().max_by_key(|w| w.chars().count()) else { return Ok(None) };
        let all = tell::named(w.id, word, stop);
        crate::trace(&format!("find: {} on the page with '{word}'", all.len()));
        if stop.is_set() { return Err(stopped()); }
        let mut v: Vec<(u8, tell::Named)> = all.into_iter().filter_map(|n| if n.is_button { pick::means(&n.name, &want) } else { pick::fits(&n.name, &want) }.map(|t| (t, n))).collect();
        // Several texts with the same words are one place after the other; several buttons are a question.
        if v.iter().any(|(_, n)| !n.is_text) { v.retain(|(_, n)| !n.is_text); }
        let Some(best) = v.iter().map(|n| n.0).min() else { return Ok(None) };
        v.retain(|n| n.0 == best);
        let several = v.len() > 1 && how.nth.is_none() && how.inside.is_none() && v.iter().any(|(_, n)| !n.is_text);
        let all: Vec<Element> = if several { v.iter().take(12).map(|n| n.1.e.clone()).collect() } else { Vec::new() };
        let begun: Vec<tell::Named> = match how.nth { Some(n) => v.into_iter().nth(n.max(1) as usize - 1).into_iter().map(|n| n.1).collect(), None => v.into_iter().take(12).map(|n| n.1).collect() };
        for n in begun {
            let watch = self.i.eyes.watch(Some(w.id));
            if tell::tell(&n.e, Order::Show, stop) == Err(No::Stopped) { return Err(stopped()); }
            watch.settle(Duration::from_millis(35), Duration::from_millis(400), stop);
            let s = self.read(w, stop)?;
            // The one that was brought here, and not another of the same name.
            let at = tell::rect(&n.e, stop);
            let i = if how.nth.is_some() { pick::all(&s, name, &Look { nth: None, ..how.clone() }).into_iter().find(|i| s.controls.get(*i).zip(at).is_some_and(|(c, r)| (c.rect.x - r.x).abs() < 4 && (c.rect.y - r.y).abs() < 4)) } else { pick::pick(&s, name, how).ok() };
            if let Some(i) = i {
                // A thing and what lies in it often have the same name. Those somewhere else are another.
                let own = s.controls.get(i).map(|c| c.rect).unwrap_or_default();
                let others = all.iter().filter(|e| tell::rect(e, stop).is_some_and(|r| !r.is_empty() && r.both(&own).is_empty())).count();
                if others > 0 { return Err(trouble(Snag::Several, format!("{} things are called '{}' on this page, some of them out of sight. {} is in sight now. Say which by what it is inside, or by nth from the top", others + 1, cut(name, 60), s.controls.get(i).map(pick::told).unwrap_or_default()))); }
                return self.ready(&s, i, how, stop).map(Some);
            }
        }
        Ok(None)
    }

    /// The oldest lists know all their lines and are asked for one in no time, so that is not waited with. Only for a whole name, and not in a window
    /// that is just coming up: what is meant may be a button of the same name that has not been told of yet.
    fn in_old_lists(&self, w: &Window, s: &Scene, old: Option<&Scene>, name: &str, stop: &Stop) -> Result<Option<Found>, Trouble> {
        let stood = |c: &Control| self.young().is_none() || old.is_some_and(|o| o.window.id == s.window.id && o.controls.iter().any(|o| o.n > 0 && o.n == c.n));
        for l in s.controls.iter().filter(|c| c.kind == Kind::List && matches!(c.made_by.as_ref(), "Win32" | "WinForm" | "WinForms" | "") && !c.state.is_out_of_sight && !c.state.is_off && stood(c)).take(4) {
            let Some(at) = l.element.as_ref().and_then(tell::native).and_then(|h| crate::set::show_exact(h, name)) else { continue };
            self.rest(20, stop)?;
            if let Some(c) = self.at_point(at.0, at.1, stop).filter(|c| pick::fits(&c.name, &plain_name(name)) == Some(0)) { return Ok(Some(Found { at: middle(&c, w), around: l.name.clone(), window: w.clone(), control: Some(c) })); }
        }
        Ok(None)
    }

    /// Looks for a line that is not in sight in the lists of the window, and brings it there. True when it did.
    pub(crate) fn fetch(&self, w: &Window, among: &[Control], name: &str, how: &Look, stop: &Stop) -> Result<Fetched, Trouble> {
        // Not a text that is written in: its lines are nobody's to be pressed.
        let lists: Vec<&Control> = among.iter().filter(|c| pick::may_scroll(c) && c.kind != Kind::Document && !c.state.is_out_of_sight && c.element.is_some()).take(4).collect();
        for l in lists {
            let Some(e) = &l.element else { continue };
            crate::trace(&format!("find: looks through the {} '{}', scrolled {:?}", l.kind.name(), l.name, tell::scrolled(e, stop)));
            // The oldest kind of list says itself where its line stands.
            if let Some(h) = tell::native(e) && let Some(at) = crate::set::show_line(h, name) {
                self.rest(20, stop)?;
                if let Some(c) = self.at_point(at.0, at.1, stop).filter(|c| pick::fits(&c.name, &plain_name(name)).is_some()) { return Ok(Fetched::It(Box::new(Found { at: middle(&c, w), around: l.name.clone(), window: w.clone(), control: Some(c) }))); }
                return Ok(Fetched::Shown);
            }
            if let Some(line) = tell::line_of(e, name, stop) { let _ = tell::tell(&line, Order::Show, stop); self.rest(20, stop)?; return Ok(Fetched::Shown); }
            // The rest is gone through a page at a time, as a person would, and is put back when it was in vain.
            let Some((from, _)) = tell::scrolled(e, stop).filter(|(_, seen)| *seen < 99.0) else { continue };
            let until = Instant::now() + how.patience.clamp(Duration::from_secs(5), Duration::from_secs(15));
            if from > 0.5 { let _ = tell::tell(e, Order::ScrollTo(-1.0, 0.0), stop); }
            let mut before = -1.0;
            // Its lines alone are asked for much quicker than the whole window is read.
            let want = plain_name(name);
            let mut rows = if matches!(l.kind, Kind::List | Kind::Tree | Kind::Table) { tell::rows(e, stop) } else { vec![] };
            let is_here = |rows: &[(String, bool)]| rows.iter().any(|r| pick::fits(&r.0, &want).is_some());
            let seen = |rows: &[(String, bool)]| rows.iter().filter(|r| r.1).map(|r| r.0.clone()).collect::<Vec<_>>();
            // Lists of the newer kind draw their lines anew a moment after they have moved, some of them a few at a time. What is as it was a moment
            // ago stands; a full page of others is taken at once.
            let standing = |old: &[(String, bool)], full: usize| {
                let (mut last, mut since): (Vec<(String, bool)>, _) = (vec![], Instant::now());
                stop.until(Duration::from_millis(1200), || {
                    let n = tell::rows(e, stop);
                    if n != last { last = n; since = Instant::now(); }
                    (!last.is_empty() && last != old && (last.len() >= full || since.elapsed() >= STANDS)).then(|| std::mem::take(&mut last))
                })
            };
            let others = |old: &[(String, bool)]| standing(old, old.len().max(3));
            // It may only have passed by.
            let stays = |rows: &mut Vec<(String, bool)>| is_here(rows) && {
                if let Some(n) = standing(&[], usize::MAX) { *rows = n; }
                is_here(rows)
            };
            // Most long lists are in order, so it is halved a few times first. In vain it is gone through from the top all the same.
            if !rows.is_empty() && !is_here(&rows) {
                let (mut low, mut high) = (0.0, 100.0);
                for _ in 0..12 {
                    let Some(way) = pick::which_way(&seen(&rows), &want) else { break };
                    let to: f64 = if way { low = tell::scrolled(e, stop).map_or(low, |a| a.0.max(low)); (low + high) / 2.0 } else { high = tell::scrolled(e, stop).map_or(high, |a| a.0.min(high)); (low + high) / 2.0 };
                    if high - low < 0.01 || tell::tell(e, Order::ScrollTo(-1.0, to), stop).is_err() { break; }
                    match others(&rows) { Some(n) => rows = n, None => break }
                    if stays(&mut rows) { return Ok(Fetched::Shown); }
                }
                if stop.is_set() { return Err(stopped()); }
                let _ = tell::tell(e, Order::ScrollTo(-1.0, 0.0), stop);
                rows = others(&rows).unwrap_or(rows);
            }
            while !rows.is_empty() && Instant::now() < until {
                if stays(&mut rows) { return Ok(Fetched::Shown); }
                let at = tell::scrolled(e, stop).map_or(100.0, |a| a.0);
                if stop.is_set() { return Err(stopped()); }
                if at >= 99.9 || tell::tell(e, Order::Page(1), stop).is_err() { break; }
                match others(&rows) { Some(n) => rows = n, None if tell::scrolled(e, stop).is_some_and(|a| a.0 > at) => {} None => break }
            }
            if !rows.is_empty() { let _ = tell::tell(e, Order::ScrollTo(-1.0, from), stop); continue; }
            while Instant::now() < until {
                self.rest(15, stop)?;
                let now = self.i.eyes.scene(w.id, READING, stop).map_err(|b| blind(b, &w.title))?;
                if !matches!(pick::pick(&now, name, how), Err(Miss::None)) { return Ok(Fetched::Shown); }
                let at = tell::scrolled(e, stop).map_or(100.0, |a| a.0);
                if at >= 99.9 && before >= 99.9 || (at - before).abs() < 0.0001 { break; }
                before = at;
                if tell::tell(e, Order::Page(1), stop).is_err() { break; }
            }
            let _ = tell::tell(e, Order::ScrollTo(-1.0, from), stop);
        }
        Ok(Fetched::Nothing)
    }
    pub(crate) fn rest(&self, ms: u64, stop: &Stop) -> Result<(), Trouble> { if stop.rest(Duration::from_millis(ms)) { Ok(()) } else { Err(stopped()) } }

    /// In view, and with nothing of its own window lying over it.
    fn ready(&self, s: &Scene, i: usize, how: &Look, stop: &Stop) -> Result<Found, Trouble> {
        let mut f = found(s, i).ok_or_else(stopped)?;
        let Some(c) = f.control.clone() else { return Ok(f) };
        if c.state.is_off && !how.any { return Err(self.missed(s, Miss::Off(i), &c.name)); }
        if c.class.as_ref() == menus::CLASS || how.still { return Ok(f); }
        let is_away = pick::away_from(s, i).is_some_and(|o| o.can.scroll || o.element.as_ref().is_some_and(|e| tell::can_scroll(e, stop)));
        if is_away || c.state.is_out_of_sight || c.rect.is_empty() || !f.window.rect.has(f.at.0, f.at.1) && c.window == f.window.id {
            let watch = self.i.eyes.watch(Some(f.window.id));
            let shown = c.element.as_ref().map(|e| if crate::set::show(&c, stop) { Ok(()) } else { tell::tell(e, Order::Show, stop).or_else(|_| tell::tell(e, Order::Realize, stop)) });
            if matches!(shown, Some(Err(No::Stopped))) { return Err(stopped()); }
            // It has come when it is in sight and lies in the same place twice.
            let (mut at, old) = (None, c.rect);
            let now = stop.until(Duration::from_millis(if matches!(shown, Some(Ok(()))) { 700 } else { 1 }), || { let c = self.again(&c, stop)?; let is_there = !c.state.is_out_of_sight && !c.rect.is_empty(); let same = at == Some(c.rect); at = Some(c.rect); (is_there && same && !(is_away && c.rect == old)).then_some(c) });
            match now {
                // Until the picture has come to rest too: else what is pressed next would seem to have moved it.
                Some(c) => { watch.settle(Duration::from_millis(30), Duration::from_millis(250), stop); f.at = middle(&c, &f.window); f.control = Some(c); }
                None if stop.is_set() => return Err(stopped()),
                None if how.any => return Ok(f),
                // Told directly it works out of sight as well. What it can be told a reading does not say, so it is asked.
                None => if let Some(n) = self.again(&c, stop).filter(|n| n.can.set_value || n.can.set_number || crate::press::order_for(n).is_some_and(|o| !matches!(o.0, Order::Focus | Order::Default))) { f.control = Some(n); return Ok(f); } else { return Err(trouble(Snag::OutOfReach, format!("{} is out of sight, and could not be brought into view. Scroll to it", pick::told(&c)))); }
            }
        }
        if !how.any && let Some(over) = self.covers(s, i, &f, stop) { return Err(trouble(Snag::Covered, format!("{} lies under {}. Close or answer that first", pick::told(&c), over))); }
        Ok(f)
    }
    /// What lies over it in its own window. Only what is sure: a thing of the same reading that is neither in it nor around it.
    fn covers(&self, s: &Scene, i: usize, f: &Found, stop: &Stop) -> Option<String> {
        let c = f.control.as_ref()?;
        let there = self.at_point(f.at.0, f.at.1, stop)?;
        if there.window != c.window && win::root(hwnd(there.window)) != win::root(hwnd(c.window)) { return None; }
        let is = |a: &Control, b: &Control| a.n > 0 && a.n == b.n || a.kind == b.kind && a.name == b.name && a.rect == b.rect;
        if is(&there, c) || there.rect.both(&c.rect) == there.rect { return None; }
        let j = s.controls.iter().position(|o| is(o, &there))?;
        if pick::up(s, i).any(|u| u == j) || pick::up(s, j).any(|u| u == i) { return None; }
        // What is told of later in reading order and does not hold it lies over it only when it covers its middle and is no mere box.
        (there.rect.has(f.at.0, f.at.1) && !matches!(there.kind, Kind::Group | Kind::Pane | Kind::Text | Kind::Document | Kind::List | Kind::Table | Kind::Tree | Kind::Other | Kind::Picture | Kind::Bar | Kind::Menu)).then(|| pick::told(&there))
    }
}

/// Most of what is in it is made as a page.
fn is_paged(s: &Scene) -> bool { let n = s.controls.iter().filter(|c| tell::PAGES.contains(&c.made_by.as_ref()) || c.made_by.as_ref() == "XAML").count(); n * 2 > s.controls.len() }
/// Where it is pressed: its middle, or of the part that is seen.
pub fn middle(c: &Control, w: &Window) -> (i32, i32) { let seen = c.rect.both(&w.rect); if c.window != w.id || seen.is_empty() { c.rect.middle() } else { seen.middle() } }
pub fn found(s: &Scene, i: usize) -> Option<Found> { let c = s.controls.get(i)?; Some(Found { at: middle(c, &s.window), around: pick::around(s, i), window: s.window.clone(), control: Some(c.clone()) }) }
