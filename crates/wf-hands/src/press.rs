//! Pressing, the ladder: the control is told; else a message is put to its window; else the real mouse. And what came of it, honestly.
use crate::find::{Now, middle, stopped};
use crate::input::{Real, pointer, trouble};
use crate::keys::{self, Mods};
use crate::tell::{self, No, Order};
use crate::win::{self, hwnd};
use crate::{Button, Click, Done, Found, Hands, Seen, Snag, Trouble, aside, desk, menus, pick};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::cut;
use wf_eyes::{Change, Control, Kind, Rect, Scene, Tri, Watch, WinId};
use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};

/// What a press is to change in the control itself, so that it can be read back from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Expect { Toggled(Option<Tri>), Chosen, Opened(bool), Keyboard, /** It shows somewhere else. */ Elsewhere }

/// How a control is told what a left click on it would do. None when only a click can do it.
pub fn order_for(c: &Control) -> Option<(Order, Expect)> {
    use Kind::*;
    c.element.as_ref()?;
    let (can, st) = (&c.can, &c.state);
    let toggle = || can.toggle.then_some((Order::Toggle, Expect::Toggled(st.ticked)));
    let press = || can.press.then_some((Order::Press, Expect::Elsewhere));
    let choose = || can.choose.then_some((Order::Choose, Expect::Chosen));
    let open = || can.expand.then_some(if st.open == Some(true) { (Order::Fold, Expect::Opened(false)) } else { (Order::Open, Expect::Opened(true)) });
    let default = || can.default_action.then_some((Order::Default, Expect::Elsewhere));
    match c.kind {
        Tick | Switch => toggle().or_else(press).or_else(default),
        Radio | Tab => choose().or_else(press).or_else(default),
        ListItem | TreeItem | Row | Cell => choose().or_else(toggle).or_else(press).or_else(default),
        Combo => open().or_else(press),
        MenuItem => if can.expand && !can.press { open() } else { press().or_else(open).or_else(toggle).or_else(choose).or_else(default) },
        Field | Document | Spinner | Date | Slider => can.keyboard.then_some((Order::Focus, Expect::Keyboard)),
        Button | Link => toggle().or_else(press).or_else(open).or_else(choose).or_else(default),
        _ => press().or_else(toggle).or_else(choose).or_else(open).or_else(default),
    }
}
/// The programs whose windows take a click that is put to them as a message. Those drawn by WPF and the newer Windows parts do not.
fn takes_messages(c: &Control) -> bool { matches!(c.made_by.as_ref(), "Win32" | "WinForm" | "WinForms" | "Chrome") }
/// The older programs say of some things that they were done when nothing was: what they themselves call their default action, on what they have
/// drawn by themselves. A press they mean, and so does a button of Windows Forms. Measured: it is pressed at the order and again at a second way.
fn says_yes_to_all(c: &Control, o: &Order) -> bool { *o == Order::Default && match c.made_by.as_ref() { "Win32" | "" => true, "WinForm" | "WinForms" => c.kind != Kind::Button, _ => false } }
/// It has the click as a message, and nothing is to be seen of that. "Send" and "Pay" may have done their work all the same, and the mouse would press them
/// once more. What else a program has drawn by itself may take no messages: that one gets the mouse.
fn has_had_it(c: &Control, expect: Expect) -> bool { expect == Expect::Elsewhere && (c.kind == Kind::Button || c.made_by.as_ref() == "Chrome") }

/// What has changed, in a few words. Empty when nothing did.
pub fn told(ch: &Change) -> String {
    let mut v = Vec::new();
    for w in ch.opened.iter().take(3) { v.push(format!("the window '{}' opened", cut(&w.title, 80))); }
    for t in ch.closed.iter().take(3) { v.push(format!("the window '{}' closed", cut(t, 80))); }
    if let Some(f) = ch.front.as_ref().filter(|f| !ch.opened.iter().any(|o| o.id == f.id)) { v.push(format!("'{}' is in front now", cut(&f.title, 80))); }
    if ch.menu { v.push("a menu or list is open".into()); }
    if let Some((_, t)) = &ch.title { v.push(format!("the window is called '{}' now", cut(t, 80))); }
    if v.is_empty() && (ch.controls || ch.focus_moved || ch.picture > 0.0) { v.push("the window changed".into()); }
    v.join(", ")
}
/// Something of it shows that it was taken in, and not only that a button looks pressed.
pub fn shows(ch: &Change, own: Option<&Control>) -> bool {
    !ch.opened.is_empty() || !ch.closed.is_empty() || ch.front.is_some() || ch.menu || ch.title.is_some() || ch.controls || ch.focus_moved
        || ch.picture > 0.0 && ch.place.is_none_or(|p| own.is_none_or(|c| { let r = c.rect; p.x < r.x - 8 || p.y < r.y - 8 || p.right() > r.right() + 8 || p.bottom() > r.bottom() + 8 }))
}
pub fn done(seen: Seen, what: impl Into<String>, change: Change) -> Done { Done { seen, what: what.into(), change, before: None } }

/// Long enough for a program that answers to come to rest.
pub const CALM: Duration = Duration::from_millis(35);
pub const MOST: Duration = Duration::from_millis(1500);
/// So long after a press it is looked for something that came of it, when there is nothing to be seen.
const QUIET: Duration = Duration::from_millis(400);

/// What is known after one way was gone.
struct Had { asked: aside::Asked<Option<Control>>, /** Its place, when it is a window of its own. */ own: Option<Rect>, is: std::cell::OnceCell<Option<Control>>, from: Instant,
    /** The window as it was read last, and whether that was after the act before this one. */ old: Option<Arc<Scene>>, is_fresh: bool }
// Lives for a moment on the stack, one at a time.
#[allow(clippy::large_enum_variant)]
enum Went { /** It was pressed, and this came of it. */ Pressed(Seen, Change), /** Nothing was pressed: the next way may be tried even for what must not be done twice. */ NotTaken(String) }

impl Hands {
    pub(crate) fn press(&self, f: &Found, how: &Click, stop: &Stop) -> Result<Done, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        self.may_still(f, stop)?;
        if how.times > 3 { return Err(trouble(Snag::WrongUse, "a click is one, two or three times")); }
        let mut with = Mods(0);
        for k in &how.with { match keys::parse(k) { Ok(v) if v.len() == 1 && v.iter().all(|c| c.key.is_none()) => with = with.and(v.first().map_or(Mods(0), |c| c.mods)), _ => return Err(trouble(Snag::WrongUse, format!("'{}' cannot be held while clicking: ctrl, shift, alt and win can", cut(k, 30)))) } }
        let plain = how.button == Button::Left && how.times < 2 && with.is_none() && how.hold == 0 && how.at.is_none() && !how.real;
        let name = called(f);
        // As it is now: it was found a moment ago, and the person may have been asked in between.
        let mut own = match &f.control {
            Some(c) if c.element.is_some() => Some(match self.still(c, &name, stop) { Err(t) if t.kind == Snag::NotThere => self.drawn_anew(f, c, stop).ok_or(t)?, r => r? }),
            Some(c) => Some(c.clone()), None => None,
        };
        if own.as_ref().is_some_and(|c| c.state.is_off && c.element.is_some()) { return Err(off(&name)); }
        if own.as_ref().is_some_and(|c| self.has_closed(f, c)) { return Err(gone(&name)); }

        // The oldest lists show what they are told to choose and do not tell their program of it. They do when they are clicked.
        let is_old_line = own.as_ref().is_some_and(|c| crate::set::list_of(c, stop).is_some());
        if is_old_line && let Some(c) = &own && (c.state.is_out_of_sight || c.rect.is_empty()) { crate::set::show(c, stop); own = Some(self.still(c, &name, stop)?); }

        let mut why = String::new();
        if plain && let Some(c) = &own {
            if c.class.as_ref() == menus::CLASS {
                let (had, watch) = (self.had(f), self.i.eyes.watch(Some(f.window.id)));
                menus::press(c)?;
                let ch = self.at_rest(&watch, f.window.id, MOST, stop);
                let (seen, ch) = self.look_on(f, None, ch, &had, watch, stop)?;
                // Its program has the order. Many do their work without anything to be seen.
                let seen = if seen == Seen::Nothing { Seen::Unknown } else { seen };
                return Ok(after(format!("chose {name} in the menu"), seen, ch, None));
            }
            let order = order_for(c);
            let expect = order.as_ref().map_or(Expect::Elsewhere, |o| o.1);
            let mut tried = None;
            if let Some((order, expect)) = order && !is_old_line {
                // It said that it was done, and nothing is to be seen of it: one more way, and no third, where it can be read that it was not done, or
                // where it says so of everything. Never for what must not be done twice.
                let may_again = !how.once && (expect != Expect::Elsewhere || says_yes_to_all(c, &order));
                match self.by_telling(f, c, order, expect, how.once, stop)? {
                    // A slow one has more time first: to switch it once more would switch it back.
                    Went::Pressed(Seen::Nothing, ch) if may_again && matches!(expect, Expect::Toggled(_)) && self.has_become(c, expect, Duration::from_millis(900), stop) => return Ok(after(words(expect, &name), Seen::Yes, ch, before(c, expect))),
                    Went::Pressed(Seen::Nothing, ch) if may_again => tried = Some(ch),
                    // A button that was pressed for certain can do its work without anything to be seen.
                    Went::Pressed(Seen::Nothing, ch) if expect == Expect::Elsewhere => return Ok(after(words(expect, &name), Seen::Unknown, ch, None)),
                    Went::Pressed(seen, ch) => return Ok(after(words(expect, &name), seen, ch, before(c, expect))),
                    Went::NotTaken(w) => why = w,
                }
            }
            if (takes_messages(c) || is_old_line) && !matches!(c.kind, Kind::Field | Kind::Document | Kind::Combo | Kind::Slider) && c.window != 0 {
                match self.by_message(f, c, expect, stop)? {
                    Went::Pressed(Seen::Nothing, ch) if !is_old_line && has_had_it(c, expect) => return Ok(after(words(expect, &name), Seen::Unknown, ch, None)),
                    Went::Pressed(Seen::Nothing, _) if tried.is_none() && !how.once && !is_old_line => {}
                    Went::Pressed(seen, ch) => return Ok(after(words(expect, &name), seen, ch, if seen == Seen::Yes { before(c, expect) } else { None })),
                    Went::NotTaken(w) => if why.is_empty() { why = w },
                }
            }
        }
        // A file in a list is opened by its own order, which is what a double click on it does. Not in a page, where that is a single click.
        if how.button == Button::Left && how.times == 2 && with.is_none() && how.at.is_none() && !how.real && let Some(c) = own.as_ref().filter(|c| matches!(c.kind, Kind::ListItem | Kind::Row) && c.can.press && c.can.choose && c.made_by.as_ref() != "Chrome") {
            let watch = self.i.eyes.watch(Some(f.window.id));
            let from = Instant::now();
            match self.by_telling(f, c, Order::Press, Expect::Elsewhere, how.once, stop)? {
                // That the line is marked now is not what was asked for. What opens may take its time, and is not opened twice for that.
                Went::Pressed(_, ch) => {
                    let seen = self.has_opened(c, &watch, stop)?;
                    let ch = if seen == Seen::Yes { watch.settle(CALM, Duration::from_millis(400), stop) } else { ch };
                    self.watch_on(watch, from, seen);
                    return Ok(after(format!("opened {name}"), seen, ch, None));
                }
                Went::NotTaken(w) => why = w,
            }
        }
        self.by_hand(f, own.as_ref(), how, with, &name, stop).map_err(|mut t| { if !why.is_empty() && !matches!(t.kind, Snag::Stopped | Snag::TookOver) { t.why = format!("{}. Told directly: {why}", t.why); } t })
    }

    /// A line of a list that was drawn anew after it was found, as pages and lists of the newer kind do when they are scrolled: the one of that name in
    /// the same column. Never a button, which may be one of the same name on another line by now.
    fn drawn_anew(&self, f: &Found, c: &Control, stop: &Stop) -> Option<Control> {
        if !matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Row) || c.name.is_empty() || self.has_closed(f, c) { return None; }
        let is_it = |o: &&Control| o.kind == c.kind && o.name == c.name;
        // Where there were two of that name, nobody can say which one is left.
        if self.last_scene().is_some_and(|s| s.window.id == f.window.id && s.controls.iter().filter(is_it).nth(1).is_some()) { return None; }
        crate::trace("press: the line was drawn anew");
        stop.until(Duration::from_millis(600), || {
            let s = self.read(&f.window, stop).ok()?;
            let mut v = s.controls.iter().filter(is_it).filter(|o| !o.state.is_out_of_sight && (c.rect.is_empty() || (o.rect.x - c.rect.x).abs() < 12));
            let one = v.next()?;
            if v.next().is_some() { return None; }
            self.again(one, stop)
        })
    }

    /// Waits until the window has come to rest. Not for the last of it when the window itself is gone, or when it is clear what came of it: what is
    /// looked for next has its own patience.
    pub(crate) fn at_rest(&self, watch: &Watch, id: WinId, most: Duration, stop: &Stop) -> Change {
        const PART: Duration = Duration::from_millis(300);
        let from = Instant::now();
        loop {
            let t = Instant::now();
            let ch = watch.settle(CALM, PART.min(most.saturating_sub(from.elapsed())), stop);
            let is_clear = !ch.opened.is_empty() || !ch.closed.is_empty() || ch.front.is_some() || ch.title.is_some();
            if t.elapsed() + Duration::from_millis(5) < PART || from.elapsed() >= most || stop.is_set() || is_clear || !win::is_visible(win::root(hwnd(id))) { return ch; }
        }
    }

    /// Reads the control again until it is as it is to be.
    pub(crate) fn has_become(&self, c: &Control, e: Expect, most: Duration, stop: &Stop) -> bool {
        if e == Expect::Elsewhere { return false; }
        stop.until(most, || has_come(&self.again(c, stop)?, e).then_some(())).is_some()
    }

    /// A double click on a line opens it. That the line is marked now is not what was asked for, and what opens may take its time.
    fn has_opened(&self, c: &Control, watch: &Watch, stop: &Stop) -> Result<Seen, Trouble> {
        let is = || { let ch = watch.so_far(); !ch.opened.is_empty() || !ch.closed.is_empty() || ch.front.is_some() || ch.title.is_some() || match self.now(c, stop) { Now::Gone => true, Now::Is(n) => n.state.open != c.state.open, Now::Late => false } };
        if stop.until(Duration::from_millis(3000), || is().then_some(())).is_some() { Ok(Seen::Yes) } else if stop.is_set() { Err(stopped()) } else { Ok(Seen::Unknown) }
    }

    fn by_telling(&self, f: &Found, c: &Control, order: Order, expect: Expect, once: bool, stop: &Stop) -> Result<Went, Trouble> {
        let Some(e) = &c.element else { return Ok(Went::NotTaken(String::new())) };
        // Chosen already: telling it again does nothing, and that is right.
        if expect == Expect::Chosen && c.state.chosen == Some(true) { return Ok(Went::Pressed(Seen::Yes, Change::default())); }
        // A thing in a window that is not in front would bring it there by getting the keyboard.
        // Windows' own oldest buttons do nothing in a dialog that is not the active window (its documentation of BM_CLICK, and seen in a "Save as").
        // In every other window they are pressed where they are.
        if order == Order::Press && c.made_by.as_ref() == "Win32" && win::class(win::root(hwnd(c.window))) == "#32770" && !desk::is_in_front(hwnd(f.window.id)) { desk::forward(hwnd(f.window.id), &self.i.guard, stop)?; }
        if expect == Expect::Keyboard { if c.state.has_keyboard { return Ok(Went::Pressed(Seen::Yes, Change::default())); } desk::forward(hwnd(f.window.id), &self.i.guard, stop)?; }
        let had = (expect == Expect::Elsewhere).then(|| self.had(f));
        let (watch, began) = (self.i.eyes.watch(Some(f.window.id)), Instant::now());
        let asked = tell::begin(e, order);
        let mut answer = tell::answer(&asked, Duration::from_millis(60), stop);
        if answer == Err(No::Late) && expect != Expect::Elsewhere { answer = tell::answer(&asked, tell::MOST, stop); }
        match answer {
            Err(No::Stopped) => return Err(stopped()),
            Err(No::Cannot) => return Ok(Went::NotTaken("it takes no such order".into())),
            Err(No::Off) => return Err(off(&format!("'{}'", cut(&c.name, 80)))),
            Err(No::Gone) if !watch.so_far().is_any() => return Err(gone(&format!("'{}'", cut(&c.name, 80)))),
            // An answer that is an error can still have done its work: a button that closes its own window has nobody left to answer.
            // A picture that changed says neither that it was nor that it was not, and it is not pressed again on that.
            Err(No::Failed(why)) => { let ch = watch.settle(CALM, Duration::from_millis(300), stop); let is_more = shows(&Change { picture: 0.0, place: None, ..ch.clone() }, Some(c)); return Ok(if is_more { Went::Pressed(Seen::Yes, ch) } else if once || shows(&ch, Some(c)) { Went::Pressed(Seen::Unknown, ch) } else { Went::NotTaken(why) }); }
            Ok(()) | Err(_) => {}
        }
        if expect != Expect::Elsewhere {
            // A line of a list that closes when it is chosen from is gone, and says no more.
            let mut is_gone = 0;
            // The older programs have done it when they answer, or never will: some of their choices take no such order. To click one twice does no harm.
            let is_done = expect == Expect::Chosen && answer == Ok(()) && matches!(c.made_by.as_ref(), "Win32" | "WinForm" | "WinForms");
            let became = stop.until(Duration::from_millis(if is_done { 60 } else { 400 }), || match self.now(c, stop) { Now::Is(now) => { is_gone = 0; has_come(&now, expect).then_some(true) } Now::Gone => { is_gone += 1; (is_gone > 1).then_some(false) } Now::Late => None }) == Some(true);
            crate::trace("press: is it as it should be");
            if became {
                // The keys that come next are for what was chosen, as after a click.
                if matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Row | Kind::Cell) && desk::is_in_front(hwnd(f.window.id)) { let _ = tell::tell(e, Order::Focus, stop); }
                // What has opened is there when it has come to rest.
                let ch = if expect == Expect::Opened(true) { watch.settle(CALM, Duration::from_millis(400), stop) } else { watch.so_far() };
                // A tab or a line of a list puts another page up.
                if matches!(expect, Expect::Chosen | Expect::Opened(true)) { self.watch_on(watch, began, Seen::Yes); }
                return Ok(Went::Pressed(Seen::Yes, ch));
            }
            if stop.is_set() { return Err(stopped()); }
            let ch = watch.so_far();
            // It is gone, or something else came of it.
            let other = !ch.opened.is_empty() || !ch.closed.is_empty() || ch.front.is_some() || self.is_gone(c, stop);
            return Ok(Went::Pressed(if other { Seen::Yes } else { Seen::Nothing }, ch));
        }
        let Some(had) = had else { return Ok(Went::Pressed(Seen::Unknown, watch.so_far())) };
        let ch = self.at_rest(&watch, f.window.id, MOST, stop);
        if stop.is_set() { return Err(stopped()); }
        // Not answered yet and nothing seen: it is at work. It is not pressed again, whatever comes.
        if answer == Err(No::Late) && !shows(&ch, Some(c)) { let answered = tell::answer(&asked, MOST, stop) == Ok(()); let ch = self.at_rest(&watch, f.window.id, QUIET, stop); let is_other = self.is_other(c, stop); let seen = if is_other || answered && shows(&ch, Some(c)) { Seen::Yes } else { Seen::Unknown }; self.watch_on(watch, began, seen); return Ok(Went::Pressed(seen, ch)); }
        let (seen, ch) = self.look_on(f, Some(c), ch, &had, watch, stop)?;
        Ok(Went::Pressed(seen, ch))
    }
    /// What came of a press, looked for until something is seen or [`QUIET`] is over. Some take their time before anything shows, some only say
    /// something else of themselves after a while, and of some changes nothing is heard. All of it is looked for at once.
    fn look_on(&self, f: &Found, c: Option<&Control>, ch: Change, had: &Had, watch: Watch, stop: &Stop) -> Result<(Seen, Change), Trouble> {
        crate::trace("press: come to rest");
        let mut ch = ch;
        let mut seen = self.came_of(f, c, &ch, had, stop);
        if seen == Seen::Nothing && !ch.is_any() && had.is_fresh && !stop.is_set() {
            seen = self.read(&f.window, stop).ok().zip(had.old.as_ref()).map_or(Seen::Nothing, |(new, old)| beside(old, &new, (0, 0), None).0);
            crate::trace(&format!("press: nothing was heard, so it was read again: {seen:?}"));
        }
        while seen != Seen::Yes && let Some(left) = QUIET.checked_sub(had.from.elapsed()) {
            match stop.until(left, || if watch.so_far().calm != ch.calm { Some(false) } else { c.is_some_and(|c| c.element.is_some() && self.is_other(c, stop)).then_some(true) }) {
                Some(true) => seen = Seen::Yes,
                Some(false) => { ch = self.at_rest(&watch, f.window.id, MOST, stop); let s = self.came_of(f, c, &ch, had, stop); if s != Seen::Nothing { seen = s; } }
                None => break,
            }
        }
        // It moved on while it was looked at: what it comes to is what the next one is to read.
        if seen == Seen::Yes && ch.opened.is_empty() && ch.closed.is_empty() && watch.so_far().calm != ch.calm { ch = watch.settle(CALM, Duration::from_millis(150), stop); }
        if stop.is_set() { return Err(stopped()); }
        crate::trace("press: looked on");
        self.watch_on(watch, had.from, seen);
        Ok((seen, ch))
    }
    /// A button that says something else now, or has given its place to another: "Turn on now" is "Turn off now" when it has come through.
    fn is_other(&self, c: &Control, stop: &Stop) -> bool {
        let is_seen = |c: &Control| !c.state.is_out_of_sight && !c.rect.is_empty();
        match self.now(c, stop) { Now::Is(n) => stands_another_way(c, &n) || is_seen(c) && !is_seen(&n), Now::Gone => true, Now::Late => false }
    }
    /// What opens later than it was waited for is told by [`Hands::came_late`]. And a page that has only just come up is not trusted at once.
    fn watch_on(&self, w: Watch, began: Instant, seen: Seen) {
        let w = Arc::new(w);
        self.may_open(w.clone(), began);
        if seen != Seen::Yes { *self.i.late.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(crate::Late { watch: w, is_press: true }); }
    }
    /// A menu, a list or a tip that is no longer to be seen: some go on answering as if they were.
    fn has_closed(&self, f: &Found, c: &Control) -> bool { let own = win::root(hwnd(c.window)); c.window != 0 && c.class.as_ref() != menus::CLASS && own != win::root(hwnd(f.window.id)) && (!win::is_visible(own) || win::is_cloaked(own)) }

    /// Who has the keyboard right before a press: it looks another way when it loses it. Asked beside, so that the press does not wait for it.
    fn had(&self, f: &Found) -> Had {
        let eyes = self.i.eyes.clone();
        let own = win::keyboard_in(hwnd(f.window.id)).filter(|h| *h != win::root(*h)).map(win::outer).filter(|r| (r.w as i64 * r.h as i64) * 3 < f.window.rect.w as i64 * f.window.rect.h as i64);
        let old = self.last_scene().filter(|s| s.window.id == f.window.id);
        Had { asked: aside::ask(move || eyes.focus()), own, is: std::cell::OnceCell::new(), from: Instant::now(), is_fresh: old.as_ref().is_some_and(|s| self.is_from_after(s)), old }
    }

    /// Whether more came of a press than that the button itself was pressed and has the keyboard now. Windows only tells that something in the
    /// window has changed; when nothing else shows what, the window is read once more and laid beside what it was.
    fn came_of(&self, f: &Found, own: Option<&Control>, ch: &Change, had: &Had, stop: &Stop) -> Seen {
        if !ch.opened.is_empty() || !ch.closed.is_empty() || ch.front.is_some() || ch.menu || ch.title.is_some() { return Seen::Yes; }
        if !(ch.controls || ch.focus_moved || ch.picture > 0.0) { return if ch.blind { Seen::Unknown } else { Seen::Nothing }; }
        let now = match own.filter(|c| c.element.is_some()) { Some(c) => match self.now(c, stop) { Now::Gone => return Seen::Yes, Now::Is(n) => Some(n), Now::Late => None }, None => None };
        if let (Some(c), Some(now)) = (own, &now) && stands_another_way(c, now) { crate::trace("came of it: it stands another way itself"); return Seen::Yes; }
        // A page moves what is pressed into the middle of its view. Then all of the picture is another, and nothing came of it for that.
        // It may have done so before the press already, when it was brought into view, and the picture comes a moment later.
        let old = had.old.as_ref().filter(|s| own.is_none_or(|c| s.controls.iter().any(|o| o.n == c.n)));
        let before = own.and_then(|c| old?.controls.iter().find(|o| o.n > 0 && o.n == c.n)).or(own);
        let moved = before.zip(now.as_deref().or(own)).map_or((0, 0), |(c, n)| (n.rect.x - c.rect.x, n.rect.y - c.rect.y));
        // Answered late, it tells who has it since the press.
        let had_it = had.is.get_or_init(|| had.asked.wait(Duration::from_millis(500), stop).ok().flatten()).as_ref().filter(|h| own.is_none_or(|c| c.state.has_keyboard || !(h.n > 0 && h.n == c.n)));
        // The frame around what has the keyboard leaves one thing and comes to another.
        let edge = |r: &Rect| Rect::new(r.x - 10, r.y - 10, r.w + 20, r.h + 20);
        // And what lies under the pointer looks another way for as long as it does.
        let under = pointer().and_then(|(x, y)| old?.controls.iter().filter(|c| c.rect.has(x, y)).min_by_key(|c| c.rect.w as i64 * c.rect.h as i64));
        // And the frame that shows what Enter would press moves between the buttons in a row.
        let row = own.zip(old).into_iter().flat_map(|(c, s)| s.controls.iter().filter(move |o| o.kind == Kind::Button && c.kind == Kind::Button && o.parent == c.parent && (o.rect.y - c.rect.y).abs() < 4 && (o.rect.h - c.rect.h).abs() < 4));
        let looks: Vec<Rect> = [own, had_it, under].into_iter().flatten().chain(row).map(|c| &c.rect).chain(&had.own).map(edge).collect();
        let drew = ch.picture > 0.0 && moved == (0, 0) && ch.place.is_some_and(|p| looks.iter().copied().filter(|r| !r.both(&p).is_empty()).reduce(around_both).is_none_or(|all| all.both(&p) != p));
        if drew { crate::trace(&format!("came of it: the picture, {:.4} at {:?}, not only {looks:?}", ch.picture, ch.place)); }
        // A picture alone proves nothing: a clock ticks, a picture moves, and browsers draw more anew than has changed. It has to be read.
        if ch.focus_moved && let Some(k) = self.focused(stop) && own.is_some_and(|c| !(k.n > 0 && k.n == c.n) && !(k.name == c.name && k.kind == c.kind)) && had_it.is_some_and(|h| h.n != k.n) { crate::trace(&format!("came of it: the keyboard is in {} '{}'", k.kind.name(), k.name)); return Seen::Yes; }
        if stop.is_set() { return Seen::Unknown; }
        // What was read before the last act may have changed by that one.
        let Some(old) = old.filter(|_| had.is_fresh) else { return Seen::Unknown };
        match self.read(&f.window, stop) { Ok(new) => { let area = own.and_then(|c| page_of(old, c)); let mut r = beside(old, &new, moved, area); if drew && r.0 == Seen::Nothing { r.0 = Seen::Unknown; } crate::trace(&format!("came of it, read again: {r:?}")); r.0 } Err(_) => Seen::Unknown }
    }

    /// The window is told that it was clicked. The pointer stays where it is, and nothing has to be in front.
    fn by_message(&self, f: &Found, c: &Control, expect: Expect, stop: &Stop) -> Result<Went, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        let at = middle(c, &f.window);
        if c.state.is_out_of_sight || c.rect.is_empty() { return Ok(Went::NotTaken("it is out of sight".into())); }
        let own = win::root(hwnd(c.window));
        if !win::is_enabled(own) { return Ok(Went::NotTaken("its window takes nothing just now".into())); }
        if !crate::guard::is_hidden() && let Err(t) = self.is_clear(f, Some(c), at) { return Ok(Went::NotTaken(t.why)); }
        let (h, x, y) = win::inner_at(own, at.0, at.1);
        let place = ((y as i16 as u16 as isize) << 16) | (x as i16 as u16 as isize);
        let (had, watch) = (self.had(f), self.i.eyes.watch(Some(f.window.id)));
        win::post(h, WM_MOUSEMOVE, 0, place)?;
        win::post(h, WM_LBUTTONDOWN, 1, place)?;
        win::post(h, WM_LBUTTONUP, 0, place)?;
        let ch = self.at_rest(&watch, c.window, MOST, stop);
        if self.has_become(c, expect, Duration::from_millis(if ch.is_any() { 250 } else { 60 }), stop) { return Ok(Went::Pressed(Seen::Yes, ch)); }
        if stop.is_set() { return Err(stopped()); }
        // A box that has not changed has not been ticked, whatever else moved.
        let is_state = !matches!(expect, Expect::Elsewhere | Expect::Keyboard);
        if is_state { return Ok(Went::Pressed(if !ch.opened.is_empty() || ch.front.is_some() { Seen::Yes } else { Seen::Nothing }, ch)); }
        let (seen, ch) = self.look_on(f, Some(c), ch, &had, watch, stop)?;
        Ok(Went::Pressed(seen, ch))
    }

    /// Where a real press on it goes, with its window in front and nothing over it.
    pub(crate) fn lay_open(&self, f: &Found, c: Option<&Control>, part: Option<(f32, f32)>, stop: &Stop) -> Result<(i32, i32), Trouble> {
        let own = c.map_or(f.window.id, |c| c.window);
        // A menu goes away when its window is brought forward.
        if own == f.window.id { desk::forward(hwnd(f.window.id), &self.i.guard, stop)?; }
        let at = self.place_in(f, c, part, stop)?;
        // One that has only just come up is in front before it is to be seen, and what lies over it for a moment goes.
        let _ = stop.until(Duration::from_millis(1000), || match self.is_clear(f, c, at) { Err(t) if t.kind == Snag::Covered => None, _ => Some(()) });
        if stop.is_set() { return Err(stopped()); }
        self.is_clear(f, c, at).map(|()| at)
    }
    /// Where it stands now.
    pub(crate) fn place_in(&self, f: &Found, c: Option<&Control>, part: Option<(f32, f32)>, stop: &Stop) -> Result<(i32, i32), Trouble> {
        let now = match c { Some(c) if c.element.is_some() => Some(self.still(c, &called(f), stop)?), _ => None };
        if now.as_ref().or(c).is_some_and(|c| c.rect.is_empty()) { return Err(without_place(&called(f))); }
        let w = self.i.eyes.window(f.window.id).unwrap_or_else(|| f.window.clone());
        Ok(match (&now, part) {
            (Some(c), Some((x, y))) => (c.rect.x + (c.rect.w as f32 * x.clamp(0.0, 1.0)) as i32, c.rect.y + (c.rect.h as f32 * y.clamp(0.0, 1.0)) as i32),
            (Some(c), None) => middle(c, &w),
            // A place was meant in the window as it stood. It goes with the window if that has moved.
            (None, _) => (f.at.0 + w.rect.x - f.window.rect.x, f.at.1 + w.rect.y - f.window.rect.y),
        })
    }
    /// The mouse, with the place laid open. Something may have come over it while the person was at the keyboard: then it is laid open once more.
    pub(crate) fn hand_at<'a>(&'a self, f: &Found, c: Option<&Control>, part: Option<(f32, f32)>, stop: &'a Stop) -> Result<(Real<'a>, (i32, i32)), Trouble> {
        let at = self.lay_open(f, c, part, stop)?;
        let hand = Real::take(&self.i.guard, stop)?;
        if self.is_clear(f, c, at).is_ok() { return Ok((hand, at)); }
        drop(hand);
        let at = self.lay_open(f, c, part, stop)?;
        let hand = Real::take(&self.i.guard, stop)?;
        self.is_clear(f, c, at).map(|()| (hand, at))
    }
    /// Whether the mouse would meet it there: its own window, and no other over it, not of the same program either. Asked once more right before
    /// anything is pressed, since the turn may have been waited for.
    pub(crate) fn is_clear(&self, f: &Found, c: Option<&Control>, at: (i32, i32)) -> Result<(), Trouble> {
        let own = win::root(hwnd(c.map_or(f.window.id, |c| c.window)));
        if c.is_some_and(|c| self.has_closed(f, c)) || !win::is_there(own) { return Err(gone(&called(f))); }
        let over = win::at(at.0, at.1).ok_or_else(|| trouble(Snag::OutOfReach, format!("{} lies outside of the screens", called(f))))?;
        // Of a place it is not known what stands there: a menu of the same window is meant with it.
        let is_menu = || c.is_none() && win::chief(over) == win::chief(own) && !win::has_caption(over);
        let is_tip = || win::class(over) == "tooltips_class32" && win::thread(over).1 == win::thread(own).1;
        if over == own || is_menu() || is_tip() { Ok(()) } else { Err(trouble(Snag::Covered, format!("{} lies under the window '{}'", called(f), cut(&desk::called(over), 80)))) }
    }

    fn by_hand(&self, f: &Found, c: Option<&Control>, how: &Click, with: Mods, name: &str, stop: &Stop) -> Result<Done, Trouble> {
        let from = pointer();
        let (hand, at) = self.hand_at(f, c, how.at, stop)?;
        let expect = if how.button == Button::Left && how.times < 2 && with.is_none() { c.and_then(order_for).map_or(Expect::Elsewhere, |o| o.1) } else { Expect::Elsewhere };
        let (had, watch) = (self.had(f), self.i.eyes.watch(Some(f.window.id)));
        hand.click(at.0, at.1, how.button, how.times, with, how.hold)?;
        let ch = self.at_rest(&watch, f.window.id, MOST, stop);
        // Given back, unless something has opened that goes when the pointer does.
        if !ch.menu && let Some((x, y)) = from && pointer() == Some(at) && hand.go_on().is_ok() { let _ = hand.move_to(x, y); }
        drop(hand);
        let is_state = matches!(expect, Expect::Toggled(_) | Expect::Chosen | Expect::Opened(_));
        let became = c.is_some_and(|c| self.has_become(c, expect, Duration::from_millis(250), stop));
        let opens = c.filter(|c| how.times == 2 && how.button == Button::Left && matches!(c.kind, Kind::ListItem | Kind::Row | Kind::TreeItem) && c.made_by.as_ref() != "Chrome");
        let (seen, ch) = if became || ch.menu || !ch.opened.is_empty() { self.watch_on(watch, had.from, Seen::Yes); (Seen::Yes, ch) } else if is_state { (Seen::Nothing, ch) } else if let Some(c) = opens { let seen = self.has_opened(c, &watch, stop)?; let ch = watch.so_far(); self.watch_on(watch, had.from, seen); (seen, ch) } else {
            let (seen, ch) = self.look_on(f, c, ch, &had, watch, stop)?;
            // It lay open and was hit, and what takes a press may do its work without anything to be seen.
            (if seen == Seen::Nothing && c.is_some_and(|c| order_for(c).is_some_and(|o| o.1 == Expect::Elsewhere)) { Seen::Unknown } else { seen }, ch)
        };
        let what = match (how.button, how.times) { (Button::Right, _) => "right-clicked", (Button::Middle, _) => "middle-clicked", (_, 2) => "double-clicked", (_, 3) => "triple-clicked", _ if how.hold > 0 => "pressed and held", _ => "clicked" };
        Ok(after(format!("{what} {name}"), seen, ch, if seen == Seen::Yes { c.and_then(|c| before(c, expect)) } else { None }))
    }
}

fn around_both(a: Rect, b: Rect) -> Rect { let (x, y) = (a.x.min(b.x), a.y.min(b.y)); Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y) }
fn has_come(now: &Control, e: Expect) -> bool { match e { Expect::Toggled(was) => now.state.ticked.is_some() && now.state.ticked != was, Expect::Chosen => now.state.chosen == Some(true), Expect::Opened(o) => now.state.open == Some(o), Expect::Keyboard => now.state.has_keyboard, Expect::Elsewhere => false } }
/// How one thing stands, without which of them has the keyboard.
type Stands<'a> = (&'a str, Option<&'a str>, Option<Tri>, Option<bool>, Option<bool>, bool);
fn stands_as(c: &Control) -> Stands<'_> { (&c.name, c.value.as_deref(), c.state.ticked, c.state.chosen, c.state.open, c.state.is_off) }
/// What was not told the one time is no other than what was told the next.
fn stands_another_way(a: &Control, b: &Control) -> bool {
    fn two<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool { a.zip(b).is_some_and(|(a, b)| a != b) }
    two(a.value.as_deref(), b.value.as_deref()) || two(a.state.ticked, b.state.ticked) || two(a.state.chosen, b.state.chosen) || two(a.state.open, b.state.open) || a.state.is_off != b.state.is_off || a.kind != Kind::Tab && a.name != b.name
}
/// The page or list that `c` lies in, as far as it is seen: what is outside of it was not there to be read.
fn page_of(s: &Scene, c: &Control) -> Option<Rect> {
    let i = s.controls.iter().position(|o| o.n == c.n && o.n > 0)?;
    pick::up(s, i).filter_map(|u| s.controls.get(u)).find(|o| pick::may_scroll(o)).map(|o| o.rect.both(&s.window.rect))
}
/// What it was laid beside what it is, with the first that is another. `moved` is how far the page has gone, `page` where it is seen.
/// Only what would have been in sight both times says something, and only when all of it was read. What a tab counts beside its name does not matter.
fn beside(a: &Scene, b: &Scene, moved: (i32, i32), page: Option<Rect>) -> (Seen, String) {
    let same_name = |c: &Control| if c.kind == Kind::Tab { c.name.chars().filter(|c| !c.is_ascii_digit()).collect() } else { c.name.to_string() };
    let of = |c: &Control| { let (_, value, ticked, chosen, open, off) = stands_as(c); (c.kind, same_name(c), value.map(String::from), ticked, chosen, open, off) };
    let say = |c: &Control| format!("{} {:?}", c.kind.name(), stands_as(c));
    let mut left: Vec<&Control> = a.controls.iter().collect();
    let mut new: Vec<&Control> = Vec::new();
    for c in &b.controls {
        let i = left.iter().position(|o| c.n > 0 && o.n == c.n).or_else(|| left.iter().position(|o| (o.n == 0 || c.n == 0) && of(o) == of(c)));
        match i { Some(i) => { let o = left.swap_remove(i); if stands_another_way(o, c) || same_name(o) != same_name(c) { return (Seen::Yes, format!("{} is {} now", say(o), say(c))); } } None => new.push(c) }
    }
    // Some give a thing another number when they draw it anew.
    new.retain(|c| match left.iter().position(|o| of(o) == of(c)) { Some(i) => { left.swap_remove(i); false } None => true });
    let was_seen = |c: &Control, by: (i32, i32)| {
        let r = Rect::new(c.rect.x + by.0, c.rect.y + by.1, c.rect.w, c.rect.h);
        !c.state.is_out_of_sight && !c.rect.is_empty() && (by == (0, 0) || page.is_some_and(|p| p.both(&r) == r))
    };
    let came = new.iter().find(|c| was_seen(c, (-moved.0, -moved.1)));
    let went = left.iter().find(|c| was_seen(c, moved));
    match (came, went) {
        (Some(c), _) if a.whole => (Seen::Yes, format!("{} has come", say(c))),
        (_, Some(c)) if b.whole => (Seen::Yes, format!("{} has gone", say(c))),
        (Some(c), _) | (_, Some(c)) => (Seen::Unknown, format!("not all was read; {} perhaps", say(c))),
        _ => (Seen::Nothing, String::new()),
    }
}
pub fn seen_by(ch: &Change, own: Option<&Control>) -> Seen { if shows(ch, own) { Seen::Yes } else if ch.blind { Seen::Unknown } else { Seen::Nothing } }
pub fn called(f: &Found) -> String { f.control.as_ref().map_or_else(|| format!("({}, {})", f.at.0, f.at.1), |c| if c.name.is_empty() { format!("the {}", c.kind.name()) } else { format!("'{}'", cut(&c.name, 80)) }) }
pub fn gone(name: &str) -> Trouble { trouble(Snag::NotThere, format!("{name} is no longer there. Read the window again")) }
pub fn without_place(name: &str) -> Trouble { trouble(Snag::NotThere, format!("{name} has no place on the screen just now: something else stands there, or it is still being drawn. Read the window again")) }
fn off(name: &str) -> Trouble { trouble(Snag::SwitchedOff, format!("{name} is switched off just now: something has to be filled in or chosen first, or it is still loading")) }
fn after(what: String, seen: Seen, change: Change, before: Option<crate::Before>) -> Done {
    let t = told(&change);
    let what = match seen { Seen::Yes if t.is_empty() => what, Seen::Yes => format!("{what}: {t}"), Seen::Nothing => format!("{what}, but nothing came of it. Look before pressing again"), Seen::Unknown => format!("{what}; what came of it was not seen") };
    Done { seen, what, change, before }
}
fn words(e: Expect, name: &str) -> String { match e { Expect::Toggled(Some(Tri::Yes)) => format!("switched {name} off"), Expect::Toggled(_) => format!("switched {name} on"), Expect::Chosen => format!("chose {name}"), Expect::Opened(true) => format!("opened {name}"), Expect::Opened(false) => format!("folded {name}"), Expect::Keyboard => format!("the keyboard is in {name}"), Expect::Elsewhere => format!("pressed {name}") } }
fn before(c: &Control, e: Expect) -> Option<crate::Before> { match e { Expect::Toggled(Some(t)) if t != Tri::Partly => Some(crate::Before::Control { control: Box::new(c.clone()), value: if t == Tri::Yes { "on" } else { "off" }.into() }), _ => None } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::tests::control;
    #[test]
    fn a_picture_alone_must_be_more_than_the_button_itself() {
        let c = control(Kind::Button, "Play", (100, 100, 50, 20), None);
        let mut ch = Change { picture: 0.01, place: Some(wf_eyes::Rect::new(98, 98, 54, 24)), ..Default::default() };
        assert!(!shows(&ch, Some(&c)));
        ch.place = Some(wf_eyes::Rect::new(98, 98, 300, 24));
        assert!(shows(&ch, Some(&c)));
        assert!(!shows(&Change::default(), Some(&c)) && told(&Change::default()).is_empty() && !told(&ch).is_empty());
        assert_eq!((seen_by(&Change::default(), None), seen_by(&Change { blind: true, ..Default::default() }, None)), (Seen::Nothing, Seen::Unknown));
    }
    #[test]
    fn the_same_window_twice() {
        let one = |name: &str, on: bool, keyboard: bool| { let mut c = control(Kind::Tick, name, (0, 0, 9, 9), None); c.state.ticked = Some(if on { Tri::Yes } else { Tri::No }); c.state.has_keyboard = keyboard; c };
        let s = |v: Vec<Control>| crate::pick::tests::scene(v);
        let lay = |a: &Scene, b: &Scene| beside(a, b, (0, 0), None).0;
        assert_eq!(lay(&s(vec![one("a", true, false)]), &s(vec![one("a", true, true)])), Seen::Nothing, "only the keyboard moved");
        assert_eq!(lay(&s(vec![one("a", true, false)]), &s(vec![one("a", false, false)])), Seen::Yes);
        assert_eq!(lay(&s(vec![one("a", true, false)]), &s(vec![one("a", true, false), one("b", true, false)])), Seen::Yes);
        assert_eq!(lay(&s(vec![one("a", true, false), one("b", true, false)]), &s(vec![one("b", true, false)])), Seen::Yes);
        let part = |v: Vec<Control>| Scene { whole: false, ..s(v) };
        assert_eq!(lay(&part(vec![one("a", true, false)]), &s(vec![one("a", true, false), one("b", true, false)])), Seen::Unknown, "it may have been there");
        assert_eq!(lay(&s(vec![control(Kind::Tab, "Page - 23.1 MB", (0, 0, 9, 9), None)]), &s(vec![control(Kind::Tab, "Page - 24.6 MB", (0, 0, 9, 9), None)])), Seen::Nothing);
        // The page went up by 100: what came in from below is nothing new, what stands where something else was seen is.
        let at = |name: &str, y: i32| control(Kind::Text, name, (10, y, 20, 10), None);
        let page = Some(Rect::new(0, 50, 200, 200));
        assert_eq!(beside(&s(vec![at("a", 60), at("b", 200)]), &s(vec![at("b", 100), at("c", 180)]), (0, -100), page).0, Seen::Nothing);
        assert_eq!(beside(&s(vec![at("a", 60), at("b", 200)]), &s(vec![at("b", 100), at("sent", 120)]), (0, -100), page).0, Seen::Yes);
        assert_eq!(around_both(Rect::new(0, 0, 10, 10), Rect::new(20, 30, 5, 5)), Rect::new(0, 0, 25, 35));
    }
    #[test]
    fn a_button_does_not_get_the_same_press_twice() {
        let by = |kind, made_by: &str| wf_eyes::Control { made_by: made_by.into(), ..control(kind, "Send", (0, 0, 80, 20), None) };
        for m in ["WinForm", "WinForms"] { assert!(!says_yes_to_all(&by(Kind::Button, m), &Order::Default) && says_yes_to_all(&by(Kind::Other, m), &Order::Default)); }
        for m in ["Win32", "WinForms", "Chrome"] { assert!(has_had_it(&by(Kind::Button, m), Expect::Elsewhere) && !has_had_it(&by(Kind::Button, m), Expect::Toggled(None)), "{m}"); }
        assert!(has_had_it(&by(Kind::Link, "Chrome"), Expect::Elsewhere) && !has_had_it(&by(Kind::Other, "Win32"), Expect::Elsewhere), "one that a program has drawn by itself gets the mouse");
    }
    #[test]
    fn nothing_without_its_element_is_told_anything() { assert_eq!(order_for(&control(Kind::Button, "x", (0, 0, 9, 9), None)), None); }
}
