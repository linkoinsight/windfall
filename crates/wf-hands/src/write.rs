//! Text that is really there. An ordinary field gets it through the control or its own window; a rich one gets letters or a paste, since its
//! page or program would not hear of anything else. In every case the field is read afterwards, and what is told is what was read.
//!
//! Measured on a test PC (docs in the report): keys sent quickly lose Shift and signs in Notepad, at every pace that was tried; letters posted
//! to the window that has the keyboard arrived whole in Notepad, Edge and LibreOffice; a paste of the same 166 signs took a tenth of the time.
use crate::find::{self, stopped};
use crate::input::{Pace, Real, Word, trouble};
use crate::press::{CALM, called, gone, told};
use crate::tell::{self, No, Order};
use crate::win::{self, hwnd};
use crate::{Before, Click, Done, Found, Hands, Judged, Look, Put, Seen, Snag, Trouble, Write, YOUNG, clip, desk, guard, keys};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::cut;
use wf_eyes::{Change, Control, Kind, Watch, WinId, Window};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::WindowsAndMessaging::{ES_MULTILINE, WM_CHAR, WM_CLEAR, WM_PASTE};

/// More than this is pasted, less goes letter by letter: then the person's clipboard is left alone for the small things.
const SHORT: usize = 40;
/// Longer texts than this are not compared letter by letter.
const LONGEST: usize = 200_000;

/// How much of a text is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum There { All, /** Written its own way: other quotation marks, a capital letter, a word put right. */ Nearly, Twice, /** So many signs of it, from the start. */ Start(usize), Mixed, Nothing }

/// Without what a program puts in or takes away by itself: spaces and line ends, and the shape of quotation marks.
fn bare(s: &str) -> Vec<char> {
    s.chars().filter(|c| !c.is_whitespace() && !c.is_control() && !wf_base::text::is_unseen(*c) && *c != '\u{fffc}').map(|c| match c { '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{ab}' | '\u{bb}' => '"', '\u{2018}' | '\u{2019}' | '\u{201a}' => '\'', '\u{2013}' | '\u{2014}' => '-', c => c }).collect()
}
fn count(all: &[char], part: &[char]) -> usize { if part.is_empty() || part.len() > all.len() { 0 } else { all.windows(part.len()).filter(|w| *w == part).count() } }
/// What has come of `text` in a field that held `was` and holds `now`.
pub fn there(was: &str, now: &str, text: &str) -> There {
    let (was, now, want) = (bare(was), bare(now), bare(text));
    if want.is_empty() { return There::All; }
    let new = count(&now, &want).saturating_sub(count(&was, &want));
    let grown = now.len().saturating_sub(was.len());
    if new >= 2 && grown >= want.len() * 2 { return There::Twice; }
    // What stood there already was not written now. Put in place of all there was, it is nothing but that.
    if new >= 1 || now == want && was != now { return There::All; }
    if now == was { return There::Nothing; }
    let low = |v: &[char]| v.iter().flat_map(|c| c.to_lowercase()).collect::<Vec<char>>();
    if count(&low(&now), &low(&want)) > count(&low(&was), &low(&want)) { return There::Nearly; }
    // What stands between what was there before and after it.
    let front = was.iter().zip(&now).take_while(|(a, b)| a == b).count();
    let back = was.iter().rev().zip(now.iter().rev()).take(was.len().min(now.len()) - front).take_while(|(a, b)| a == b).count();
    let mine = now.get(front..now.len() - back).unwrap_or(&[]);
    let start = mine.iter().zip(&want).take_while(|(a, b)| a == b).count();
    if start == mine.len() && start > 0 { return There::Start(start); }
    if want.len() >= 6 && want.len() <= 1500 && mine.len() <= 3000 {
        let same = shared(mine, &want);
        if same * 100 >= want.len() * 90 && same * 100 >= mine.len() * 85 { return There::Nearly; }
    }
    if mine.is_empty() { There::Nothing } else { There::Mixed }
}
/// It was to come in place of what there was, and that stands before it or behind it still.
fn is_beside(was: &str, now: &str, text: &str) -> bool {
    let (was, now, want) = (bare(was), bare(now), bare(text));
    !was.is_empty() && !want.is_empty() && now.len() >= was.len() + want.len() && (now.starts_with(&was) || now.ends_with(&was))
}
/// How many signs stand in both in the same order.
fn shared(a: &[char], b: &[char]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a { let mut before = 0; for (j, y) in b.iter().enumerate() { let up = row.get(j + 1).copied().unwrap_or(0); let v = if x == y { before + 1 } else { up.max(row.get(j).copied().unwrap_or(0)) }; before = up; if let Some(r) = row.get_mut(j + 1) { *r = v; } } }
    row.last().copied().unwrap_or(0)
}

/// One and the same, also when it was drawn anew in between.
fn is_one(a: &Control, b: &Control) -> bool { a.n > 0 && a.n == b.n || a.kind == b.kind && a.auto_id == b.auto_id && (a.name == b.name || (a.rect.x - b.rect.x).abs() < 40 && (a.rect.y - b.rect.y).abs() < 40 && (a.rect.w - b.rect.w).abs() < 40) }
fn described(c: &Control) -> String { if c.name.is_empty() { format!("a {} without a name", c.kind.name()) } else { format!("the {} '{}'", c.kind.name(), cut(&c.name, 80)) } }
/// A remark for a field that cannot be read, and what was read when it had come.
#[derive(Default)]
struct Landed { note: Option<String>, now: Option<String> }

/// So long another computer gets at least to fetch what is pasted into it.
const FAR: Duration = Duration::from_millis(400);
/// Shown by Windows' own remote desktop, whichever program it is in: as a window of its own, as one window of the other computer, or as a part.
fn shows_another_computer(id: WinId) -> bool {
    let own = win::root(hwnd(id));
    matches!(win::class(own).as_str(), "TscShellContainerClass" | "RAIL_WINDOW") || win::keyboard_in(own).is_some_and(|h| win::class(h) == "IHWindowClass")
}
/// Where letters would press something instead of being written.
fn takes_no_text(k: Kind) -> bool { matches!(k, Kind::Button | Kind::Link | Kind::Tick | Kind::Radio | Kind::Switch | Kind::Menu | Kind::MenuItem | Kind::Tab | Kind::Slider | Kind::Progress | Kind::ScrollBar | Kind::Header | Kind::Picture | Kind::Tip | Kind::TreeItem | Kind::ListItem) }

/// Something that was written into what had only just come up, read back, and may not last. `was` is what stood there before, also when it was
/// taken away for it; `was_quiet`: nothing had moved in the window for a while, so its page was up.
pub(crate) struct Wrote { control: Control, into: Option<Found>, was: String, text: String, clear: bool, at: Instant, watch: Watch, was_quiet: bool }
/// So long nothing moves in a window whose page is up.
pub(crate) const UP: Duration = Duration::from_millis(300);

impl Hands {
    pub(crate) fn note_written(&self, text: &str, into: Option<&Found>, how: &Write, d: &Done, was_quiet: bool) {
        let Some(Before::Control { control, value }) = &d.before else { return };
        if how.enter || text.trim().is_empty() || text.ends_with(['\n', '\r']) || d.seen != Seen::Yes { return; }
        let at = Instant::now();
        *self.i.wrote.lock().unwrap_or_else(|e| e.into_inner()) = Some(Wrote { control: (**control).clone(), into: into.cloned(), was: value.clone(), text: text.into(), clear: how.clear, at, watch: self.i.eyes.watch(Some(control.window)), was_quiet });
    }
    /// Whether it has gone again: it is as it was before, or there is nothing in it. None when nobody can say.
    fn is_thrown_away(&self, w: &Wrote, stop: &Stop) -> Option<(Control, String, bool)> {
        // First what has the keyboard now: a page that was made anew has another field in the same place, and the old one can go on telling what it held.
        let is_it = |c: &Control| c.window == w.control.window && c.kind == w.control.kind && (c.n > 0 && c.n == w.control.n || c.auto_id == w.control.auto_id && c.name == w.control.name);
        let (c, now) = self.focused(stop).filter(is_it).and_then(|c| { let v = self.whole_value(&c, stop)?; Some((c, v)) }).or_else(|| self.whole_value(&w.control, stop).map(|v| (w.control.clone(), v)))?;
        let gone = there(if w.clear { "" } else { &w.was }, &now, &w.text) != There::All && (bare(&now).is_empty() || bare(&now) == bare(&w.was));
        Some((c, now, gone))
    }
    pub(crate) fn stands(&self, most: Duration, stop: &Stop) -> Option<Done> {
        let slot = || self.i.wrote.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = slot().take()?;
        let (control, now) = loop {
            // While nothing has moved in the window since it was read, it stands.
            if w.watch.so_far().is_any() {
                w.watch = self.i.eyes.watch(Some(w.control.window));
                let (c, now, is_gone) = self.is_thrown_away(&w, stop)?;
                if is_gone { break (c, now); }
            }
            let left = most.saturating_sub(w.at.elapsed());
            // It can be asked for once more after a look that did not wait.
            if w.was_quiet || left.is_zero() { if w.at.elapsed() < YOUNG { *slot() = Some(w); } return None; }
            stop.until(left, || w.watch.so_far().is_any().then_some(()))?;
        };
        // They may have taken it away themselves, or have gone somewhere else.
        if self.i.guard.idle() < w.at.elapsed() || stop.is_set() || self.may_type_in(w.control.window).is_err() { return None; }
        crate::trace("write: it was there, and is gone");
        let watch = self.i.eyes.watch(Some(w.control.window));
        let _ = watch.settle(CALM * 3, Duration::from_millis(600), stop);
        let into = w.into.as_ref().filter(|f| f.control.as_ref().is_some_and(|c| c.n == control.n || self.again(c, stop).is_some()));
        // With what stood before it, if that has gone too.
        let text = if !w.clear && bare(&now).is_empty() { format!("{}{}", w.was, w.text) } else { w.text.clone() };
        let judged = Judged { window: w.control.window, control: Some(Box::new(control)) };
        let again = self.write_to(&text, into, into.is_none().then_some(&judged), &Write { clear: w.clear, enter: false }, stop);
        let n = w.text.chars().count();
        Some(match again {
            Ok(d) if d.seen == Seen::Yes => Done { what: format!("wrote {n} signs; the program threw them away as it was still opening, so they were written once more and read back"), ..d },
            _ => Done { seen: Seen::Nothing, what: format!("wrote {n} signs, which stood there and were gone a moment later: the program has thrown them away. Look before writing them again"), change: Change::default(), before: None },
        })
    }
    pub(crate) fn may_write(&self, c: &Control, is_focus: bool) -> Result<(), Trouble> {
        let name = if c.name.is_empty() { format!("the {}", c.kind.name()) } else { format!("'{}'", cut(&c.name, 80)) };
        if c.state.is_secret { return Err(trouble(Snag::Secret, "that is a password or another secret: the person fills it in themselves")); }
        if c.state.is_off { return Err(trouble(Snag::SwitchedOff, format!("{name} is switched off just now: something has to be filled in or chosen first, or it is still loading"))); }
        if c.state.is_read_only { return Err(trouble(Snag::Refused, format!("{name} can only be read"))); }
        if takes_no_text(c.kind) || !is_focus && matches!(c.kind, Kind::Text) { return Err(trouble(Snag::WrongUse, if is_focus { format!("the keyboard is on {name}, a {}, where letters can press something. Say which field is meant", c.kind.name()) } else { format!("{name} is a {} and takes no text. Say which field is meant", c.kind.name()) })); }
        Ok(())
    }

    pub(crate) fn write_in(&self, text: &str, into: Option<&Found>, how: &Write, stop: &Stop) -> Result<Done, Trouble> { self.write_to(text, into, None, how, stop) }
    /// What has the keyboard. In what has only just come up it goes from one to another: there it has to be the same one twice, with everything
    /// done in between that its program had been given.
    fn has_the_keyboard(&self, w: &Window, judged: Option<&Judged>, stop: &Stop) -> Result<Option<Control>, Trouble> {
        let (began, is_young) = (Instant::now(), self.young().is_some());
        // As long as only the window itself has it, it is still being built. One that has stood for a while and tells of nothing will not do so later.
        let look = || self.focused(stop).filter(|c| !matches!(c.kind, Kind::Window | Kind::Pane) || c.can.set_value || began.elapsed() > Duration::from_millis(1000));
        let mut c = stop.until(Duration::from_millis(if is_young { 1200 } else { 200 }), look).or_else(|| self.focused(stop));
        if is_young && c.is_some() {
            let from = Instant::now();
            while from.elapsed() < Duration::from_millis(600) && !stop.is_set() {
                win::answers(win::keyboard_in(hwnd(w.id)).unwrap_or(hwnd(w.id)), Duration::from_millis(600).saturating_sub(from.elapsed()));
                let now = self.focused(stop);
                let is_same = match (&c, &now) { (Some(a), Some(b)) => is_one(a, b), (a, b) => a.is_none() && b.is_none() };
                c = now;
                if is_same { break; }
            }
        }
        if stop.is_set() { return Err(stopped()); }
        // What was looked at and allowed is what is written into.
        if let Some(j) = judged {
            match (&j.control, &c) {
                (Some(a), Some(b)) if !is_one(a, b) => return Err(trouble(Snag::Refused, format!("the keyboard is in {} now, and no longer in {}, so nothing was written. Say which field is meant", described(b), described(a)))),
                (Some(a), None) => return Err(trouble(Snag::Refused, format!("the keyboard is no longer in {}, so nothing was written. Say which field is meant", described(a)))),
                _ => {}
            }
        }
        Ok(c)
    }
    pub(crate) fn write_to(&self, text: &str, into: Option<&Found>, judged: Option<&Judged>, how: &Write, stop: &Stop) -> Result<Done, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        if text.is_empty() && !how.clear && !how.enter { return Err(trouble(Snag::WrongUse, "there is nothing to write")); }
        let (c, w) = match into {
            Some(f) => { self.may_still(f, stop)?; let c = match &f.control { Some(c) if c.element.is_some() => Some(self.still(c, &called(f), stop)?), c => c.clone() }; if let Some(c) = &c { self.may_write(c, false)?; } (c, f.window.clone()) }
            // A window that has just come up needs a moment to say where its cursor is.
            None => {
                self.awake(stop)?;
                let w = self.window_of(&Look::default())?;
                if let Some(j) = judged && win::root(hwnd(j.window)) != win::root(hwnd(w.id)) { return Err(trouble(Snag::Refused, format!("'{}' is in front now, and no longer the window that was looked at, so nothing was written. Look again", cut(&w.title, 80)))); }
                let c = self.has_the_keyboard(&w, judged, stop)?;
                if let Some(c) = &c { self.may_write(c, true)?; }
                // Enter sends what stands there, and to clear takes it away: nobody has looked at that.
                if let (Some(c), Some(Judged { control: None, .. }), true) = (&c, judged, how.enter || how.clear || text.ends_with(['\n', '\r'])) && !matches!(c.kind, Kind::Window | Kind::Pane | Kind::Other) { return Err(trouble(Snag::Refused, format!("the keyboard is in {} now, which did not say so before, so nothing was written. Try again", described(c)))); }
                (c, w)
            }
        };
        let name = match (&c, into) { (Some(c), _) if !c.name.is_empty() => format!("'{}'", cut(&c.name, 80)), (None, Some(f)) => called(f), _ => "the field with the cursor".into() };
        let was = c.as_ref().and_then(|c| self.whole_value(c, stop));
        crate::trace("write: how it was");
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut enter = how.enter;
        // A line end at the end of a text for a field of one line is meant as Enter.
        if text.ends_with('\n') && c.as_ref().is_some_and(|c| c.kind == Kind::Field && !self.has_lines(c)) { text = text.trim_end_matches('\n').to_string(); enter = true; }

        let mut seen = Seen::Yes;
        let mut what = String::new();
        let mut now = was.clone();
        if !text.is_empty() || how.clear {
            let base = if how.clear { "" } else { was.as_deref().unwrap_or("") };
            // What was read when it had come is what counts, and is not read again.
            let put = |was: Option<&str>| { let r = self.put_text(c.as_ref(), &w, into, &text, how.clear, was, stop)?; Ok::<_, Trouble>((r.now.or_else(|| c.as_ref().and_then(|c| self.whole_value(c, stop))), r.note)) };
            let is_beside = |now: &Option<String>| how.clear && was.as_deref().zip(now.as_deref()).is_some_and(|(was, now)| is_beside(was, now, &text));
            let (is, mut note) = put(was.as_deref())?;
            now = is;
            // A program that was busy with something of its own lets go of what was marked.
            if is_beside(&now) { crate::trace("write: beside what there was"); (now, note) = put(now.clone().as_deref())?; }
            crate::trace("write: put, and how it is");
            (seen, what) = self.how_it_went(c.as_ref(), &name, base, now.as_deref(), &text, how.clear, note);
            // Or it puts that there itself, as the sign of a currency.
            if is_beside(&now) && seen == Seen::Yes { (seen, what) = (Seen::Unknown, format!("wrote {} signs in {name}, and what stood there before stands beside them still: read it", text.chars().count())); }
            // The display of a calculator tells what it shows by what it is called.
            if now.is_none() && !shows_another_computer(w.id) && let Some(c) = c.as_ref().filter(|c| !c.name.is_empty()) && let Some(new) = stop.until(Duration::from_millis(400), || self.again(c, stop).filter(|n| !n.name.is_empty() && n.name != c.name)) {
                (seen, what) = (Seen::Yes, format!("wrote {} signs in {name}, which is '{}' now", text.chars().count(), cut(&new.name, 120)));
            }
        }
        let before = c.as_ref().filter(|c| c.element.is_some()).zip(was.clone()).map(|(c, value)| Before::Control { control: Box::new(c.clone()), value });
        if let (Some(c), Some(was), Some(now)) = (&c, &was, &now) && let Some(e) = &c.element { self.keep(Put::Control { element: crate::key(e), was: was.clone(), put: now.clone() }); }
        let mut change = Change::default();
        if enter {
            if seen == Seen::Nothing { return Ok(Done { seen, what: format!("{what}. Enter was not pressed"), change, before }); }
            // Only where the text went. Somebody may have moved on meanwhile.
            if let Some(f) = into && (!desk::is_in_front(hwnd(w.id)) || c.as_ref().and_then(|c| self.again(c, stop)).is_some_and(|c| !c.state.has_keyboard)) { self.focus(f, c.as_ref(), stop)?; }
            let watch = self.i.eyes.watch(Some(w.id));
            let had = now;
            let _word = Word::end(hwnd(w.id), stop);
            self.strike(w.id, "enter", 1, stop)?;
            change = self.at_rest(&watch, w.id, Duration::from_millis(1500), stop);
            let mut t = told(&change);
            if let Some(had) = had && let Some(now) = c.as_ref().and_then(|c| self.whole_value(c, stop)) { if now.lines().count() > had.lines().count() || now.len() > had.len() && now.trim_end().len() == had.trim_end().len() { t = "a new line began".into(); } else if t.is_empty() && now != had { t = "the field changed".into(); } }
            what = format!("{what}{}pressed Enter{}", if what.is_empty() { "" } else { " and " }, if t.is_empty() { ", but nothing changed in the window".into() } else { format!(": {t}") });
            if what.starts_with("pressed Enter") { seen = if t.is_empty() { Seen::Nothing } else { Seen::Yes }; }
        }
        Ok(Done { seen, what, change, before })
    }

    /// All of what it holds, as text. None when it does not tell.
    pub(crate) fn whole_value(&self, c: &Control, stop: &Stop) -> Option<String> {
        if c.state.is_secret { return None; }
        if !matches!(c.kind, Kind::Field | Kind::Document | Kind::Combo | Kind::Spinner | Kind::Date | Kind::Cell | Kind::Other | Kind::Pane | Kind::Group | Kind::Table) { return self.again(c, stop).and_then(|c| crate::set::value_of(&c)); }
        tell::text_of(c.element.as_ref()?, LONGEST, stop)
    }
    /// It takes more than one line.
    fn has_lines(&self, c: &Control) -> bool { c.kind == Kind::Document || c.rect.h > 60 || c.element.as_ref().and_then(tell::native).is_some_and(|h| win::class(h).to_lowercase().contains("edit") && win::style(h).0 & ES_MULTILINE as u32 != 0) }

    #[allow(clippy::too_many_arguments)]
    fn how_it_went(&self, c: Option<&Control>, name: &str, was: &str, now: Option<&str>, text: &str, clear: bool, note: Option<String>) -> (Seen, String) {
        let n = text.chars().count();
        let Some(now) = now else { return (Seen::Unknown, format!("wrote {n} signs in {name}, which does not show its text, so it was not read back{}", note.map_or_else(String::new, |n| format!(" ({n})")))) };
        if text.is_empty() { return if clear && bare(now).is_empty() { (Seen::Yes, format!("{name} is empty now")) } else { (Seen::Nothing, format!("{name} was to be emptied, and still holds text")) }; }
        let limit = c.and_then(|c| c.element.as_ref()).and_then(tell::native).filter(|h| win::class(*h).eq_ignore_ascii_case("edit")).and_then(|h| win::ask(h, EM_GETLIMITTEXT, 0, 0));
        match there(was, now, text) {
            There::All => (Seen::Yes, format!("wrote {n} signs in {name} and read them back")),
            There::Nearly => (Seen::Yes, format!("wrote {n} signs in {name}; the program changed some of them its own way: read it if every sign counts")),
            There::Twice => (Seen::Nothing, format!("the text stands in {name} twice: clear it and write it again")),
            There::Start(k) => (Seen::Nothing, format!("only the first {k} of {n} signs are in {name}{}", if limit.is_some_and(|l| l as usize <= now.chars().count() + 1) { ": it takes no more" } else { ". Clear it and write it again" })),
            There::Mixed => (Seen::Nothing, format!("wrote in {name}, but what stands there now is something else: read it before going on")),
            There::Nothing if limit.is_some_and(|l| l > 0 && l as usize <= now.encode_utf16().count()) => (Seen::Nothing, format!("nothing more goes into {name}: it is full, and holds what it held")),
            There::Nothing => (Seen::Nothing, format!("wrote in {name}, but the text does not show there. Look before trying again")),
        }
    }

    /// Puts it there in the way that arrives. What comes back is a remark for a field that cannot be read.
    #[allow(clippy::too_many_arguments)]
    fn put_text(&self, c: Option<&Control>, w: &Window, into: Option<&Found>, text: &str, clear: bool, was: Option<&str>, stop: &Stop) -> Result<Landed, Trouble> {
        let is_empty = was.is_some_and(|w| bare(w).is_empty());
        let arrived = |most: u64| { let c = c?; let base = if clear { "" } else { was.unwrap_or("") }; self.until_there(c, base, text, Duration::from_millis(most), stop) };
        let at_end = into.is_some() && c.is_some_and(|c| !c.state.has_keyboard && c.kind == Kind::Field) && was.is_some_and(|w| w.len() < LONGEST / 2);
        if let Some(c) = c && let Some(e) = &c.element {
            let native = tell::native(e).filter(|h| win::class(*h).to_lowercase().contains("edit") && !win::class(*h).starts_with("ComboBoxEx"));
            if let Some(h) = native && let Some(r) = self.in_edit(h, c, text, clear, was, stop)? { if r.is_some() { return Ok(Landed { note: None, now: r }); } let now = arrived(900); if now.is_some() { return Ok(Landed { note: None, now }); } }
            // Only what is surely an ordinary field: a page's own editor says yes, shows the text, and its page never hears of it.
            // Added at the end, it gets what it held and the new behind it.
            else if (clear || is_empty || at_end) && c.can.set_value && matches!(c.kind, Kind::Field | Kind::Combo | Kind::Spinner) && !tell::is_rich(e, c, stop) {
                match tell::tell(e, Order::Value(if clear || is_empty { text.into() } else { format!("{}{text}", was.unwrap_or("")) }), stop) {
                    Err(No::Stopped) => return Err(stopped()),
                    Ok(()) => {
                        // Some take it back when their own program has looked at it. And if there are things in it now it was an editor after all,
                        // whose page has not heard of this: then it is written once more, by hand.
                        self.rest(20, stop)?;
                        let now = arrived(300);
                        if now.is_some() && !(tell::is_page(c) && !text.is_empty() && tell::holds_things(e, stop)) { return Ok(Landed { note: None, now }); }
                    }
                    _ => {}
                }
            }
        }
        if stop.is_set() { return Err(stopped()); }
        crate::trace("write: not through the control");
        self.at_the_keyboard(stop, || self.by_keyboard(c, w, into, text, clear, was, stop))
    }
    /// While something goes to whatever has the keyboard, a key or a move of the person's stops it.
    pub(crate) fn at_the_keyboard<T>(&self, stop: &Stop, f: impl FnOnce() -> Result<T, Trouble>) -> Result<T, Trouble> {
        let act = self.i.guard.acting(stop.clone());
        if !act.is_guarded() && !crate::guard::is_hidden() && !stop.is_set() { return Err(crate::input::no_turn()); }
        f().map_err(|t| if t.kind == Snag::Stopped && act.taken() { crate::input::taken_over() } else { t })
    }
    #[allow(clippy::too_many_arguments)]
    fn by_keyboard(&self, c: Option<&Control>, w: &Window, into: Option<&Found>, text: &str, clear: bool, was: Option<&str>, stop: &Stop) -> Result<Landed, Trouble> {
        let is_empty = was.is_some_and(|w| bare(w).is_empty());
        let arrived = |most: u64| { let c = c?; let base = if clear { "" } else { was.unwrap_or("") }; self.until_there(c, base, text, Duration::from_millis(most), stop) };
        // From here on it goes to whatever has the keyboard, so that has to be the field.
        let has_it = match (into, c) { (Some(f), c) => { let fresh = !c.is_some_and(|c| self.again(c, stop).is_some_and(|c| c.state.has_keyboard)) || !desk::is_in_front(hwnd(w.id)); if fresh { self.focus(f, c, stop)?; } fresh } _ => false };
        // Something that is still coming up can take the keyboard to another one a moment later.
        if into.is_some() && self.young().is_some() && let Some(c) = c.filter(|c| c.element.is_some()) && !self.has_the_keyboard(w, None, stop)?.is_some_and(|n| is_one(c, &n) || c.rect.both(&n.rect) == n.rect && !n.rect.is_empty()) && let Some(f) = into { self.focus(f, Some(c), stop)?; }
        let now = c.and_then(|c| self.whole_value(c, stop));
        // It was empty, and what was tried before has left something in it.
        let clear = clear || is_empty && now.as_deref().is_some_and(|n| !bare(n).is_empty());
        self.awake(stop)?;
        // Only now, when the keys surely go there. A word that was half written in an empty field is the person's, and is not cleared for having been ended.
        let word = Word::end(hwnd(w.id), stop);
        let now = if word.is_some() { c.and_then(|c| self.whole_value(c, stop)) } else { now };
        crate::trace("write: has the keyboard, and read");
        if clear && !now.as_deref().is_some_and(|n| bare(n).is_empty()) {
            let e = c.and_then(|c| c.element.as_ref());
            let is_marked = || e.and_then(|e| tell::cursor(e, stop)).is_some_and(|c| c.0);
            // An editor in a page takes no letters when it was told through UI Automation what is marked, only when the key has marked it.
            let mut marked = false;
            if c.is_some_and(|c| c.made_by.as_ref() == "Chrome") && !guard::is_hidden() {
                let had = is_marked();
                self.strike(w.id, "ctrl+a", 1, stop)?;
                if had { self.rest(40, stop)?; }
                marked = stop.until(Duration::from_millis(300), || is_marked().then_some(())).is_some();
                if stop.is_set() { return Err(stopped()); }
            }
            if !marked { marked = e.is_some_and(|e| tell::tell(e, Order::MarkAll, stop).is_ok()) && is_marked(); }
            if !marked { self.strike(w.id, "ctrl+a", 1, stop)?; }
            if text.is_empty() { self.strike(w.id, "delete", 1, stop)?; return Ok(Landed { note: None, now: c.and_then(|c| stop.until(Duration::from_millis(500), || self.whole_value(c, stop).filter(|v| bare(v).is_empty()))) }); }
        } else if has_it && !clear && !is_empty {
            // By telling it, which is sure to be done before the letters come. A key would be on its way still.
            let told = c.and_then(|c| c.element.as_ref()).is_some_and(|e| tell::tell(e, Order::ToEnd, stop).is_ok() && tell::is_at_end(e, stop));
            if !told { self.strike(w.id, "ctrl+end", 1, stop)?; self.rest(30, stop)?; }
        }

        crate::trace("write: cleared or gone to the end");
        let readable = c.is_some() && now.is_some();
        let short = text.chars().count() <= SHORT && !text.contains(['\n', '\t']);
        // Letters go to the window with the keyboard one by one, as the keyboard itself gives them.
        let wpf = c.is_some_and(|c| c.made_by.as_ref() == "WPF");
        if (short && readable && !wpf || guard::is_hidden()) && let Some(h) = win::keyboard_in(hwnd(w.id)) {
            self.may_type_in(w.id)?;
            self.letters_to(h, text, stop)?;
            crate::trace("write: letters sent");
            if !readable { return Ok(Landed::default()); }
            let is = arrived(900).or_else(|| self.whole_value(c?, stop).filter(|v| Some(v) != now.as_ref()));
            if is.is_some() || guard::is_hidden() { return Ok(Landed { note: None, now: is }); }
        }
        if stop.is_set() { return Err(stopped()); }
        // What does not show its text is mostly no field at all, as a calculator: it knows keys, and would take a paste for something else.
        let is_far = shows_another_computer(w.id);
        if (text.chars().count() > SHORT || readable && text.chars().count() > 1) && let Some(mut loan) = clip::borrow(text, is_far, stop) {
            let (watch, from) = (is_far.then(|| self.i.eyes.watch(Some(w.id))), Instant::now());
            self.strike(w.id, "ctrl+v", 1, stop)?;
            if let Some(watch) = watch {
                // The keys go there, the other computer asks for the text, and it comes from here: what was on the clipboard may not be back before that.
                watch.settle(Duration::from_millis(120), Duration::from_millis(1500), stop);
                self.rest(FAR.saturating_sub(from.elapsed()).as_millis() as u64, stop)?;
                return Ok(Landed { note: Some("it was pasted into another computer, which this one only shows".into()), now: None });
            }
            crate::trace("write: lent and pasted");
            let taken = loan.is_fetched(Duration::from_millis(700), stop);
            crate::trace("write: fetched");
            if taken {
                let now = if readable { arrived(3000) } else { self.rest(120, stop)?; None };
                return Ok(Landed { note: Some("the program took it from the clipboard".into()), now });
            }
            // It may be slow and take it yet: then it would stand there twice.
            if readable && self.whole_value(c.ok_or_else(stopped)?, stop) != now { return Ok(Landed::default()); }
            drop(loan);
        }
        // Last, the keyboard itself, one at a time as a person would.
        let hand = Real::take(&self.i.guard, stop)?;
        self.may_type_in(w.id)?;
        let line = keys::parse(if c.is_some_and(|c| c.kind == Kind::Document && c.made_by.as_ref() != "Chrome") { "enter" } else { "shift+enter" }).ok().and_then(|v| v.first().copied()).ok_or_else(stopped)?;
        hand.write(text, &line, Pace { at_once: 1, breath_ms: 6, signs: false })?;
        drop(hand);
        Ok(Landed { note: Some("it was typed key by key".into()), now: if readable { arrived(1500) } else { None } })
    }
    /// Keys go to whatever is in front, and that can have become another while the turn was waited for. A menu or a list of its own goes with it.
    pub(crate) fn may_type_in(&self, id: WinId) -> Result<(), Trouble> {
        if guard::is_hidden() { return Ok(()); }
        let own = win::root(hwnd(id));
        // Between two windows there is none for a moment.
        let front = Stop::new().until(Duration::from_millis(150), win::front);
        if front.is_some_and(|f| f == own || win::chief(f) == win::chief(own) && !win::has_caption(f)) { return Ok(()); }
        Err(trouble(Snag::Covered, format!("'{}' came in front of '{}' just then, so nothing was typed. Look again", cut(&front.map(desk::called).unwrap_or_default(), 80), cut(&win::title(own), 80))))
    }

    /// The oldest kind of field of Windows', which takes text by a message: as if typed where its cursor is, its program hears of it, and nothing
    /// has to be in front. None when it is not one; else what it holds when that is another than before, and None when it has to be looked at whether it came.
    fn in_edit(&self, h: HWND, c: &Control, text: &str, clear: bool, was: Option<&str>, stop: &Stop) -> Result<Option<Option<String>>, Trouble> {
        let is_empty = was.is_some_and(|w| bare(w).is_empty());
        let class = win::class(h).to_lowercase();
        // Only one that is half written in this very field would get the text inside of it.
        let _word = if win::keyboard_in(h) == Some(h) { Word::end(h, stop) } else { None };
        if clear { win::ask(h, EM_SETSEL, 0, -1); } else if !c.state.has_keyboard && !is_empty { win::ask(h, EM_SETSEL, i32::MAX as usize, i32::MAX as isize); }
        if class.contains("rich") {
            if text.is_empty() { win::post(h, WM_CLEAR, 0, 0)?; return Ok(Some(None)); }
            // It comes where the cursor is, and the person's own keys would come in between.
            return self.at_the_keyboard(stop, || {
                if text.chars().count() <= SHORT && !text.contains('\n') { self.letters_to(h, text, stop)?; return Ok(Some(None)); }
                let Some(mut loan) = clip::borrow(text, false, stop) else { return Ok(None) };
                win::post(h, WM_PASTE, 0, 0)?;
                if !loan.is_fetched(Duration::from_millis(1200), stop) { return Ok(None); }
                Ok(Some(self.until_there(c, if clear { "" } else { was.unwrap_or("") }, text, Duration::from_millis(1500), stop).or_else(|| self.whole_value(c, stop))))
            });
        }
        // Not for boxes that only have the word in their name.
        if !(class == "edit" || class.contains(".edit.")) { return Ok(None); }
        let limit = win::ask(h, EM_GETLIMITTEXT, 0, 0).unwrap_or(0) as usize;
        let given = if win::style(h).0 & ES_MULTILINE as u32 != 0 { text.replace('\n', "\r\n") } else { text.replace('\n', " ") };
        let given: String = if limit > 0 { given.chars().take(limit).collect() } else { given };
        let b = wf_base::text::wide(&given);
        // It is answered when it is done. A field that has taken only a part of it takes no more in another way either.
        let is_full = |now: &str| limit > 0 && now.encode_utf16().count() >= limit;
        Ok(win::ask(h, EM_REPLACESEL, 1, b.as_ptr() as isize).map(|_| self.whole_value(c, stop).filter(|now| clear || Some(now.as_str()) != was || is_full(now))))
    }
    pub(crate) fn letters_to(&self, h: HWND, text: &str, stop: &Stop) -> Result<(), Trouble> {
        for (n, u) in text.replace('\n', "\r").encode_utf16().enumerate() {
            // A queue takes ten thousand. So many at a time, and it can be stopped in between.
            if n % 200 == 199 { self.rest(10, stop)?; }
            win::post(h, WM_CHAR, u as usize, 1)?;
        }
        Ok(())
    }

    /// Looks until all of it is there, or nothing has moved for a while. What it holds then, when it is there.
    fn until_there(&self, c: &Control, was: &str, text: &str, still: Duration, stop: &Stop) -> Option<String> {
        let (mut last, mut moved) = (String::new(), Instant::now());
        let most = Instant::now() + still + Duration::from_secs(20);
        let mut pause = 4;
        loop {
            let now = self.whole_value(c, stop)?;
            if if text.is_empty() { bare(&now).is_empty() } else { matches!(there(was, &now, text), There::All | There::Nearly) } { return Some(now); }
            if cfg!(debug_assertions) && now != last { crate::trace(&format!("write: there is {:?} now, {:?}", now.chars().rev().take(30).collect::<Vec<_>>().iter().rev().collect::<String>(), there(was, &now, text))); }
            if now != last { last = now; moved = Instant::now(); pause = 8; }
            if moved.elapsed() > still || Instant::now() > most || !stop.rest(Duration::from_millis(pause)) { return None; }
            pause = (pause * 3 / 2).min(60);
        }
    }

    /// The field gets the keyboard, and it is looked whether it has it.
    pub(crate) fn focus(&self, f: &Found, c: Option<&Control>, stop: &Stop) -> Result<(), Trouble> {
        desk::forward(hwnd(f.window.id), &self.i.guard, stop)?;
        if let Some(c) = c && let Some(e) = &c.element {
            let has = |most: u64| stop.until(Duration::from_millis(most), || self.again(c, stop).filter(|c| c.state.has_keyboard).or_else(|| self.focused(stop).filter(|n| n.n > 0 && n.n == c.n || n.rect == c.rect && n.kind == c.kind || c.rect.both(&n.rect) == n.rect && !n.rect.is_empty())).map(|_| ())).is_some();
            if has(1) { return Ok(()); }
            if tell::tell(e, Order::Focus, stop).is_ok() && has(250) { return Ok(()); }
            if stop.is_set() { return Err(stopped()); }
            self.press(f, &Click { real: true, ..Default::default() }, stop)?;
            if has(400) { return Ok(()); }
            if stop.is_set() { return Err(stopped()); }
            return Err(trouble(Snag::Failed, format!("nothing was written: the cursor did not land in {}", called(f))));
        }
        self.press(f, &Click { real: true, ..Default::default() }, stop).map(|_| ())
    }
    /// Keys that are only a means here.
    pub(crate) fn strike(&self, id: WinId, k: &str, times: u32, stop: &Stop) -> Result<(), Trouble> {
        let hand = Real::take(&self.i.guard, stop)?;
        self.may_type_in(id)?;
        for c in keys::parse(k).map_err(|e| trouble(Snag::WrongUse, e))? { hand.chord(&c, times)?; }
        Ok(())
    }

    pub(crate) fn press_keys(&self, k: &crate::Keys, stop: &Stop) -> Result<Done, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        if k.times > 500 { return Err(trouble(Snag::WrongUse, "at most 500 times")); }
        let all = keys::parse(&k.keys).map_err(|e| trouble(Snag::WrongUse, e))?;
        let w = match k.window { Some(id) => { let w = self.i.eyes.window(id).ok_or_else(|| gone("that window"))?; find::may_touch(&w)?; desk::forward(hwnd(id), &self.i.guard, stop)?; Some(w) } None => self.i.eyes.front() };
        // What belongs to Windows itself goes whichever window is in front, also none.
        let is_windows = all.iter().all(|c| c.mods.has(keys::Mods::WIN));
        if let Some(w) = &w && !is_windows { find::may_touch(w)?; }
        if let Some(s) = self.i.eyes.shut_out() { return Err(find::shut_out(s)); }
        if !is_windows { self.awake(stop)?; }
        crate::trace("keys: ready");
        let (watch, began) = (Arc::new(self.i.eyes.watch(w.as_ref().map(|w| w.id))), Instant::now());
        crate::trace("keys: watched");
        let hand = Real::take(&self.i.guard, stop)?;
        crate::trace("keys: our turn");
        if let Some(w) = &w && !is_windows { self.may_type_in(w.id)?; }
        for (n, c) in all.iter().enumerate() { if n > 0 { hand.rest(30)?; } hand.chord(c, k.times)?; }
        crate::trace("keys: sent");
        drop(hand);
        let ch = match &w { Some(w) => self.at_rest(&watch, w.id, Duration::from_millis(1500), stop), None => watch.settle(CALM, Duration::from_millis(1500), stop) };
        crate::trace("keys: come to rest");
        let shown = all.iter().map(keys::shown).collect::<Vec<_>>().join(" ");
        let t = told(&ch);
        // What only moves the cursor or takes a letter away puts no page up.
        let opens = !ch.opened.is_empty() || ch.front.is_some() || ch.title.is_some() || ch.menu || all.iter().any(|c| c.mods.has(keys::Mods(keys::Mods::CTRL.0 | keys::Mods::ALT.0 | keys::Mods::WIN.0)) || matches!(c.key, Some(keys::Key::Vk(0x0D | 0x70..=0x87) | keys::Key::PadEnter)));
        if opens { self.may_open(watch.clone(), began); }
        *self.i.late.lock().unwrap_or_else(|e| e.into_inner()) = t.is_empty().then_some(crate::Late { watch, is_press: false });
        // Many keys do their work without anything to be seen, so nothing seen is nothing known.
        Ok(Done { seen: if t.is_empty() { Seen::Unknown } else { Seen::Yes }, what: format!("pressed {shown}{}{}", if k.times > 1 { format!(" {} times", k.times) } else { String::new() }, if t.is_empty() { "; nothing was seen to come of it".into() } else { format!(": {t}") }), change: ch, before: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_came_of_a_text() {
        assert_eq!(there("", "Hello you", "Hello you"), There::All);
        assert_eq!(there("Dear Bo, ", "Dear Bo, Hello\r\nyou ", "Hello\nyou"), There::All);
        assert_eq!(there("", "Hello youHello you", "Hello you"), There::Twice);
        assert_eq!(there("Hello you", "Hello youHello you", "Hello you"), There::All, "it was there once before");
        assert_eq!(there("", "Hello", "Hello you"), There::Start(5));
        assert_eq!(there("abc", "abc", "Hello you"), There::Nothing);
        assert_eq!(there("ab", "axyb", "Hello you"), There::Mixed);
        assert_eq!(there("", "He said \u{201c}yes\u{201d} \u{2013} twice", "He said \"yes\" - twice"), There::All);
        assert_eq!(there("", "Teh quick brown fox jumps over", "The quick brown fox jumps over"), There::Nearly);
        assert_eq!(there("", "hej!????????????????", "Hej! This is a longer text"), There::Mixed);
        assert_eq!(there("same", "same", "same"), There::Nothing, "it stood there before");
        assert_eq!((there("", "same", "same"), there("same and more", "same", "same"), there("same, and more", "same, and mor", "same")), (There::All, There::All, There::Nothing), "in place of what there was");
        assert_eq!((there("", "SMALL LETTERS", "small letters"), there("ab", "ab Small", "small")), (There::Nearly, There::Nearly));
        assert_eq!(there("", "", ""), There::All);
        for (was, now, text, is) in [("old", "oldnew", "new", true), ("old", "new old", "new", true), ("old", "new", "new", false), ("old", "old news", "old news", false), ("", "new", "new", false), ("a", "a", "a", false)] { assert_eq!(is_beside(was, now, text), is, "{was} {now} {text}"); }
    }
    #[test]
    fn emoji_and_lines_count_as_they_are() { assert_eq!(there("", "a\u{1f642}b", "a\u{1f642}\nb"), There::All); assert_eq!(shared(&['a', 'b', 'c'], &['a', 'c']), 2); }
}
