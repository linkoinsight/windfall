//! Doing: pressing, writing, choosing, opening, placing. And noticing the person's own hands, so that they always win.
//!
//! Finding a target and using it are two steps, because `wf-safe` stands between them: whoever acts first asks [`Hands::find`], has what was
//! found judged, and then hands the same thing over. Nothing here asks the person or decides whether something may be done.
mod aside;
mod clip;
mod desk;
#[cfg(test)]
mod faults;
mod find;
mod guard;
mod input;
pub mod keys;
mod menus;
#[cfg(test)]
mod old_window;
mod open;
mod pick;
mod pointer;
mod press;
#[cfg(test)]
mod screen_tests;
mod set;
mod shell;
mod tell;
mod types;
mod win;
mod write;
pub use guard::{Acting, Guard, MARK};
pub use pick::around;
pub use types::*;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::{Change, Control, Eyes, Kind, Scene, Size, WinId, Window};

/// Cheap to clone. Its calls come back when it is done or known not to be; each hears its [`Stop`] within 20 ms.
#[derive(Clone)]
pub struct Hands { i: Arc<Inner> }
struct Inner { eyes: Eyes, guard: Guard, menu: shell::Menu, put: Mutex<Vec<Put>>,
    /// The last reading something was looked for in. What is only filled in may still be found in it when the window has changed since.
    last: Mutex<Option<(Arc<wf_eyes::Scene>, Instant)>>, /** When the last act began, and when it was over. */ acted: Mutex<Option<(Instant, Instant)>>,
    /// Goes on watching after keys or a press that nothing was seen of: see [`Hands::came_late`].
    late: Mutex<Option<Late>>,
    /// What was last opened or pressed that may still be putting its new page up.
    young: Mutex<Option<Young>>, /** What was written into it: see [`Hands::still_stands`]. */ wrote: Mutex<Option<write::Wrote>> }
/// `is_press`: that something in the window changed can be the button itself, and says nothing.
struct Late { watch: Arc<wf_eyes::Watch>, is_press: bool }
/// A window that something was opened in, or that was, listened to from right before that.
#[derive(Clone)]
struct Young { at: Instant, watch: Arc<wf_eyes::Watch>, began: Instant }
/// For so long.
const YOUNG: Duration = Duration::from_millis(2500);
/// What we have put somewhere, for as long as it may be taken back: only what is still there as we left it is put back.
#[derive(Clone)]
enum Put { Control { element: usize, was: String, put: String }, Window { id: WinId, rect: wf_eyes::Rect, size: Size, put: (wf_eyes::Rect, Size) } }

impl Hands {
    /// Begins to read the Start menu beside, so that it is known when the first name is asked for.
    pub fn new(eyes: Eyes, guard: Guard) -> Hands {
        // For as long as the program runs: every thread may then ask the shell and UI Automation.
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        let menu = shell::Menu::default();
        menu.read_ahead();
        Hands { i: Arc::new(Inner { eyes, guard, menu, put: Mutex::default(), last: Mutex::default(), acted: Mutex::default(), late: Mutex::default(), young: Mutex::default(), wrote: Mutex::default() }) }
    }

    /// Finds what is meant, waiting up to `patience` for it to come and to be usable, and brings it into view.
    /// An error says in one line what is there instead: names like it, that it is switched off, what lies over it, which two it could be.
    pub fn find(&self, t: &Target, how: &Look, stop: &Stop) -> Result<Found, Trouble> { let _p = win::Pixels::real(); self.whose(stop, self.find_one(t, how, stop)) }
    pub fn find_all(&self, t: &Target, how: &Look, stop: &Stop) -> Vec<Found> { let _p = win::Pixels::real(); self.find_every(t, how, stop) }

    /// Without the mouse where the control can be told, and it is known to work for how its program is made; else with the mouse, which is given back.
    pub fn click(&self, f: &Found, how: &Click, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); let d = self.act(stop, || self.press(f, how, stop))?; self.remember(&d); Ok(d) }
    /// Writes where the keyboard is, or into what was found. Read back where it can be.
    pub fn write(&self, text: &str, into: Option<&Found>, how: &Write, stop: &Stop) -> Result<Done, Trouble> { self.write_down(text, into, None, how, stop) }
    /// Writes where the keyboard is, if that is still what was judged: another window in front, or another field with the keyboard, is an error that
    /// says so, and nothing is written.
    pub fn write_here(&self, text: &str, judged: &Judged, how: &Write, stop: &Stop) -> Result<Done, Trouble> { self.write_down(text, None, Some(judged), how, stop) }
    fn write_down(&self, text: &str, into: Option<&Found>, judged: Option<&Judged>, how: &Write, stop: &Stop) -> Result<Done, Trouble> {
        let _p = win::Pixels::real();
        // What had only just come up may still throw away what is written into it.
        let was_up = self.young().map(|y| y.watch.so_far().calm.map_or(y.began, |c| y.began + c).elapsed() > write::UP);
        let r = self.act(stop, || self.write_to(text, into, judged, how, stop));
        if let Some(was_up) = was_up && let Ok(d) = &r { self.note_written(text, into, how, d, was_up); }
        r
    }
    /// What was written where something had only just opened is looked at once more, this long after it was written. A program that is still putting its
    /// page up can throw away what already stood there to be read. Then it is written again, unless the person has touched anything since. None when
    /// it stands, or nobody can say.
    pub fn still_stands(&self, most: Duration, stop: &Stop) -> Option<Done> { let _p = win::Pixels::real(); self.stands(most, stop) }
    /// A field, tick box, slider, list, date: whatever it is, to that value.
    pub fn set(&self, f: &Found, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.set_to(f, value, how, stop)) }
    /// "ctrl+s", "enter", "win+left", "ctrl+k ctrl+s", "volume up", or a sign as it is on this keyboard.
    pub fn keys(&self, keys: &Keys, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.press_keys(keys, stop)) }
    /// What came of the last keys or the last press after it was told as not known: a program that is busy opens its new page a moment later. Waits so long
    /// at most. Tells it once.
    pub fn came_late(&self, most: Duration, stop: &Stop) -> Option<String> {
        let l = self.i.late.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        let came = || { let mut ch = l.watch.so_far(); if l.is_press { (ch.controls, ch.focus_moved, ch.picture) = (false, false, 0.0); } Some(press::told(&ch)).filter(|t| !t.is_empty()) };
        stop.until(most.max(Duration::from_millis(1)), came)
    }
    pub fn hover(&self, f: &Found, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.whose(stop, self.hover_over(f, stop)) }
    /// So many notches of the wheel, 3 when 0; a notch is about a ninth of what is seen.
    pub fn scroll(&self, at: Option<&Found>, way: Way, notches: f64, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.scroll_at(at, way, notches, stop)) }
    pub fn drag(&self, from: &Found, to: &Found, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.drag_to(from, to, stop)) }
    pub fn draw(&self, places: &[(i32, i32)], stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.draw_through(places, stop)) }

    /// What a name, path or address stands for on this computer. Several when it could be more than one.
    pub fn what_is(&self, name: &str) -> Vec<Openable> {
        let w: Vec<(WinId, String)> = self.i.eyes.windows().into_iter().filter(|w| !w.is_private).map(|w| (w.id, w.title)).collect();
        shell::what_is(&self.i.menu, name, &w)
    }
    /// Opens it, or brings forward the window that shows it already, and comes back when it can be used.
    pub fn open(&self, o: &Openable, stop: &Stop) -> Result<(Done, Option<Window>), Trouble> {
        let _p = win::Pixels::real();
        if stop.is_set() { return self.whose(stop, Err(find::stopped())); }
        if let Openable::Window(id, _) = o { find::may_touch(&self.i.eyes.window(*id).ok_or_else(|| press::gone("that window"))?)?; }
        let watch = self.i.eyes.watch(None);
        let (d, h) = open::open(o, &self.i.menu, &self.i.guard, &|| { let c = watch.so_far(); c.controls || c.picture > 0.01 }, self.i.eyes.front().is_some_and(|w| w.is_out_of_reach), stop).map_err(|t| self.who(stop, t))?;
        let w = h.and_then(|h| self.i.eyes.window(win::id_of(h)));
        if let Some(w) = &w { self.may_open(Arc::new(self.i.eyes.watch(Some(w.id))), Instant::now()); }
        Ok((press::done(d.seen, d.what, watch.so_far()), w))
    }
    /// An error when Windows does not let it. The question a window has put comes with it, and is told of.
    pub fn bring_forward(&self, id: WinId, stop: &Stop) -> Result<Done, Trouble> { self.whose(stop, self.with_window(id, |h| desk::forward(h, &self.i.guard, stop))) }
    pub fn place(&self, id: WinId, p: Place, stop: &Stop) -> Result<Done, Trouble> {
        let _p = win::Pixels::real();
        let h = win::root(win::hwnd(id));
        let was = (win::usual(h), win::size(h));
        let mut d = self.whose(stop, self.with_window(id, |h| desk::place(h, p, stop)))?;
        let now = (win::usual(h), win::size(h));
        if now != was { d.before = Some(Before::Window { id: win::id_of(h), rect: was.0, size: was.1 }); self.remember(&d); }
        Ok(d)
    }
    /// Asks it to close, as the cross does. A question it puts is told, not answered.
    pub fn close(&self, id: WinId, stop: &Stop) -> Result<Done, Trouble> { self.act(stop, || self.close_it(id, stop)) }
    fn close_it(&self, id: WinId, stop: &Stop) -> Result<Done, Trouble> {
        let known = self.known().filter(|s| s.window.id == id);
        let known = known.or_else(|| self.last_scene().filter(|s| s.window.id == id && self.is_from_after(s))).or_else(|| {
            // What is not known of it is read before it is told, when that goes quickly.
            let (eyes, end) = (self.i.eyes.clone(), Stop::new());
            let r = { let end = end.clone(); aside::ask(move || eyes.scene(id, Duration::from_millis(400), &end).ok()).wait(Duration::from_millis(200), stop).ok().flatten() };
            end.set();
            r
        });
        let is_fresh = known.is_some();
        let old = known.or_else(|| self.last_scene().filter(|s| s.window.id == id));
        let watch = self.i.eyes.watch(Some(id));
        // One that asks inside its own window has changed, has come to rest, and is still there. It is read when it has: what is new in it is the
        // question. One that only saves for a while has nothing new to press.
        let from = Instant::now();
        let (looked, question) = (std::cell::Cell::new(None), std::cell::RefCell::new(None));
        let asks = || {
            let c = watch.so_far();
            let Some(calm) = c.calm.filter(|_| c.controls || c.picture > 0.0) else { return false };
            let still = from.elapsed().saturating_sub(calm);
            if still > Duration::from_millis(120) && looked.get() != Some(calm) && is_fresh && let Some(old) = &old {
                looked.set(Some(calm));
                let w = self.i.eyes.window(id);
                if let Some(q) = w.and_then(|w| self.read(&w, stop).ok()).and_then(|new| question_of(old, &new)) { *question.borrow_mut() = Some(q); return true; }
            }
            let is_no_question = is_fresh && looked.get() == Some(calm) && old.as_ref().is_some_and(|o| o.whole);
            c.controls && from.elapsed() > Duration::from_millis(600) && still > Duration::from_millis(if is_no_question { 1500 } else { 350 })
        };
        let mut d = self.with_window(id, |h| desk::close(h, stop, &asks))?;
        d.change = watch.so_far();
        if d.seen != Seen::Yes && let Some(q) = question.take().or_else(|| self.question_in(id, old.as_deref(), stop)) { d.what = format!("{}. It says: {q}", d.what); }
        Ok(d)
    }

    /// Only when what is there now is what we put there: what the person has done since is theirs. To be asked of the same Hands that did it.
    pub fn put_back(&self, b: &Before, stop: &Stop) -> Result<Done, Trouble> { let _p = win::Pixels::real(); self.act(stop, || self.take_back(b, stop)) }

    /// The text on it. None as well when whoever put it there has marked it as nobody's business, as password managers do.
    pub fn clipboard(&self) -> Option<String> { clip::text(&Stop::new()) }
    pub fn put_on_clipboard(&self, text: &str) -> Result<(), Trouble> { if clip::set(text, &Stop::new()) { Ok(()) } else { Err(input::trouble(Snag::Failed, "another program is holding the clipboard: try again")) } }

    /// That the person took over is another thing than that somebody stopped it, also when they did it in the act before with the same stop.
    fn who(&self, stop: &Stop, t: Trouble) -> Trouble { if t.kind == Snag::Stopped && self.i.guard.took(stop) { input::taken_over() } else { t } }
    fn whose<T>(&self, stop: &Stop, r: Result<T, Trouble>) -> Result<T, Trouble> { r.map_err(|t| self.who(stop, t)) }
    fn act<T>(&self, stop: &Stop, f: impl FnOnce() -> Result<T, Trouble>) -> Result<T, Trouble> {
        let began = Instant::now();
        // What still comes of the act before is nothing of this one.
        *self.i.late.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let r = f();
        *self.i.acted.lock().unwrap_or_else(PoisonError::into_inner) = Some((began, Instant::now())); *self.i.wrote.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.whose(stop, r)
    }
    fn may_open(&self, watch: Arc<wf_eyes::Watch>, began: Instant) { *self.i.young.lock().unwrap_or_else(PoisonError::into_inner) = Some(Young { at: Instant::now(), watch, began }); }
    /// It is not listened to for longer than it is young.
    fn young(&self) -> Option<Young> { let mut y = self.i.young.lock().unwrap_or_else(PoisonError::into_inner); if y.as_ref().is_some_and(|y| y.at.elapsed() >= YOUNG) { *y = None; } y.clone() }
    fn with_window(&self, id: WinId, f: impl FnOnce(windows::Win32::Foundation::HWND) -> Result<desk::Did, Trouble>) -> Result<Done, Trouble> {
        let _p = win::Pixels::real();
        find::may_touch(&self.i.eyes.window(id).ok_or_else(|| press::gone("that window"))?)?;
        let d = f(win::hwnd(id))?;
        Ok(press::done(d.seen, d.what, Change::default()))
    }
}

/// What a target means when nothing was found by hand: kept so that a control and a place are used in the same way.
pub fn found_of(c: Control) -> Found {
    let w = win::hwnd(c.window);
    let (thread, pid) = win::thread(w);
    let window = Window { id: win::id_of(win::root(w)), title: win::title(win::root(w)), app: String::new(), app_name: String::new(), pid, thread, class: win::class(win::root(w)), rect: win::seen(win::root(w)), size: win::size(win::root(w)), is_front: win::front() == Some(win::root(w)), owner: win::owner(win::root(w)).map(win::id_of), is_private: false, is_out_of_reach: false, is_stuck: false, is_full_screen: false };
    Found { at: c.rect.middle(), window, control: Some(c), around: String::new() }
}

impl Hands {
    fn question_in(&self, id: WinId, old: Option<&Scene>, stop: &Stop) -> Option<String> {
        let w = self.window_of(&Look { window: Some(id), ..Look::default() }).ok()?;
        let s = self.scene(&w, stop).ok()?;
        // In a dialog all of it; in a window that asks inside itself, what was not there before.
        if w.id == id && let Some(old) = old { return question_of(old, &s); }
        if w.id == id && s.controls.len() > 30 { return None; }
        asked(&s.controls.iter().collect::<Vec<_>>())
    }
    fn remember(&self, d: &Done) {
        let put = match &d.before {
            Some(Before::Control { control, value }) => { let Some(e) = &control.element else { return }; let Some(now) = self.i.eyes.again(control).and_then(|c| set::value_of(&c)) else { return }; Put::Control { element: key(e), was: value.clone(), put: now } }
            Some(Before::Window { id, rect, size }) => { let h = win::hwnd(*id); Put::Window { id: *id, rect: *rect, size: *size, put: (win::usual(h), win::size(h)) } }
            None => return,
        };
        self.keep(put);
    }
    fn keep(&self, put: Put) { let mut v = self.i.put.lock().unwrap_or_else(PoisonError::into_inner); if v.len() >= 400 { v.drain(..100); } v.push(put); }
    fn take_back(&self, b: &Before, stop: &Stop) -> Result<Done, Trouble> {
        let v = self.i.put.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let unknown = || input::trouble(Snag::Refused, "it is not known what was put there, so it was left as it is");
        let theirs = |what: &str| input::trouble(Snag::Refused, format!("{what} has been changed since, so it was left as it is"));
        match b {
            Before::Window { id, rect, size } => {
                let h = win::hwnd(*id);
                desk::there(h)?;
                let put = v.iter().rev().find_map(|p| match p { Put::Window { id: i, rect: r, size: s, put } if i == id && r == rect && s == size => Some(*put), _ => None }).ok_or_else(unknown)?;
                if (win::usual(h), win::size(h)) != put { return Err(theirs(&format!("the place of '{}'", win::title(h)))); }
                self.with_window(*id, |h| desk::put_back(h, *rect, *size, stop))
            }
            Before::Control { control, value } => {
                let e = control.element.as_ref().ok_or_else(unknown)?;
                let put = v.iter().rev().find_map(|p| match p { Put::Control { element, was, put } if *element == key(e) && was == value => Some(put.clone()), _ => None }).ok_or_else(unknown)?;
                let f = self.find_one(&Target::Control(control.clone()), &Look::default(), stop)?;
                let c = f.control.as_ref().ok_or_else(unknown)?;
                let now = self.whole_value(c, stop);
                if now.as_deref().map(set::plain_value) != Some(set::plain_value(&put)) { return Err(theirs(&press::called(&f))); }
                let mut d = self.set_to(&f, value, &Set::default(), stop)?;
                d.what = format!("{} is as it was before", press::called(&f));
                Ok(d)
            }
        }
    }
}
/// The words and the buttons of what asks something.
fn asked(all: &[&Control]) -> Option<String> {
    let say = |k: Kind| all.iter().filter(|c| c.kind == k && !c.name.is_empty() && !c.state.is_out_of_sight).take(6).map(|c| wf_base::text::cut(&c.name, 160)).collect::<Vec<_>>();
    let (words, buttons) = (say(Kind::Text), say(Kind::Button));
    Some(format!("{} [{}]", words.join(" "), buttons.join("] ["))).filter(|q| q.len() > 3)
}
/// What has come into a window that asks inside itself: something to read or more than one thing to press. None when nothing to press has come.
fn question_of(old: &Scene, new: &Scene) -> Option<String> {
    let is_known = |c: &Control| old.controls.iter().any(|o| c.n > 0 && o.n == c.n && !o.state.is_out_of_sight || o.kind == c.kind && o.name == c.name && (c.n == 0 || o.rect == c.rect));
    let come: Vec<&Control> = new.controls.iter().filter(|c| matches!(c.kind, Kind::Text | Kind::Button) && !c.name.is_empty() && !c.state.is_out_of_sight && !is_known(c)).collect();
    let buttons = come.iter().filter(|c| c.kind == Kind::Button && !c.state.is_off).count();
    if buttons == 0 || buttons == 1 && come.len() == 1 { return None; }
    asked(&come)
}
/// For measuring where the time goes, in a build for trying things out and only when it is asked for.
#[cfg(debug_assertions)]
fn trace(what: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if !*ON.get_or_init(|| std::env::var_os("WF_HANDS_TIMES").is_some()) { return; }
    let now = Instant::now();
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).replace(now);
    println!("                 {:>7.1} {what}", last.map_or(0.0, |l| (now - l).as_secs_f64() * 1000.0));
}
#[cfg(not(debug_assertions))]
fn trace(_: &str) {}
fn key(e: &wf_eyes::Element) -> usize { windows::core::Interface::as_raw(&e.0) as usize }

#[cfg(test)]
mod tests {
    use super::*;
    use pick::tests::{control, scene};
    #[test]
    fn a_question_is_what_has_come_and_can_be_answered() {
        let one = |k: Kind, n: &str| control(k, n, (10, 10 * n.len() as i32, 80, 20), None);
        let old = scene(vec![one(Kind::Button, "Send"), one(Kind::Text, "Ready"), one(Kind::Button, "Cancel")]);
        let with = |v: Vec<Control>| { let mut all = old.controls.clone(); all.extend(v); scene(all) };
        assert_eq!(question_of(&old, &with(vec![one(Kind::Text, "Save it?"), one(Kind::Button, "Save"), control(Kind::Button, "Cancel", (200, 200, 80, 20), None)])).as_deref(), Some("Save it? [Save] [Cancel]"));
        assert_eq!(question_of(&old, &with(vec![one(Kind::Button, "Yes"), one(Kind::Button, "No")])).as_deref(), Some(" [Yes] [No]"));
        assert_eq!((question_of(&old, &with(vec![one(Kind::Text, "Saving")])), question_of(&old, &with(vec![one(Kind::Button, "Restore")])), question_of(&old, &old)), (None, None, None), "at work, and not asking");
    }
}
