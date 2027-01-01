//! A control to a value, whatever kind it is, and read back.
use crate::find::{self, found, stopped};
use crate::input::trouble;
use crate::pick;
use crate::press::{CALM, Expect, called, gone, told};
use crate::tell::{self, No, Order};
use crate::win;
use crate::{Before, Click, Done, Found, Hands, Look, Put, Seen, Set, Snag, Target, Trouble, Write};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::{cut, plain_name};
use wf_eyes::{Change, Control, Kind, Rect, Tri};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SLONGDATE, LOCALE_SSHORTDATE, LOCALE_STIMEFORMAT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// How it stands, as [`Hands::set`] takes it. None when it holds nothing that can be set.
pub fn value_of(c: &Control) -> Option<String> {
    if c.state.is_secret { return None; }
    if let Some(t) = c.state.ticked { return Some(match t { Tri::Yes => "on", Tri::No => "off", Tri::Partly => "partly" }.into()); }
    if matches!(c.kind, Kind::Slider | Kind::Spinner) && let Some((_, _, now)) = c.range { return Some(number_text(now)); }
    if let Some(v) = &c.value { return Some(v.clone()); }
    c.state.chosen.map(|c| if c { "on" } else { "off" }.into())
}
/// For comparing: without what a program adds by itself.
pub fn plain_value(v: &str) -> String { v.replace("\r\n", "\n").replace('\r', "\n").trim().to_string() }
fn number_text(n: f64) -> String { format!("{}", (n * 1e6).round() / 1e6) }

/// "on", "yes", "ja" and their like.
pub fn is_on(v: &str) -> Option<bool> {
    match plain_name(v).as_str() {
        "on" | "yes" | "true" | "1" | "ticked" | "checked" | "chosen" | "selected" | "enabled" | "på" | "ja" | "an" | "ein" | "oui" | "sí" | "si" | "x" => Some(true),
        "off" | "no" | "false" | "0" | "unticked" | "unchecked" | "disabled" | "av" | "nej" | "aus" | "nein" | "non" => Some(false),
        _ => None,
    }
}
/// "12,5", "12.5 %", "80 %", "1 000", and "1,000" where the scale goes that far.
pub fn number_in(v: &str, most: f64) -> Option<f64> {
    let t: String = v.trim().trim_end_matches('%').chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')) { return None; }
    let marks = t.chars().filter(|c| matches!(c, '.' | ',')).count();
    let at = t.rfind(['.', ',']);
    let last_three = at.is_some_and(|i| t.len() - i == 4);
    let clean = if marks == 0 { t } else if marks > 1 || last_three && most >= 1000.0 {
        // Of marks of two kinds the last one is the decimal one; marks of one kind part the thousands.
        let kinds = t.contains('.') && t.contains(',');
        t.char_indices().filter_map(|(i, c)| match c { '.' | ',' if kinds && Some(i) == at => Some('.'), '.' | ',' => None, c => Some(c) }).collect()
    } else { t.replace(',', ".") };
    clean.parse::<f64>().ok().filter(|n| n.is_finite())
}
/// The line that is meant: the whole name, else the only one that begins with it. An error holds those it could be.
pub fn choice(all: &[String], want: &str) -> Result<usize, Vec<usize>> {
    let want = plain_name(want);
    let tier = |t: u8| all.iter().enumerate().filter(|(_, a)| pick::fits(a, &want) == Some(t)).map(|(i, _)| i).collect::<Vec<_>>();
    if let Some(i) = tier(0).first() { return Ok(*i); }
    let begun = tier(1);
    match begun[..] { [i] => Ok(i), _ => Err(begun) }
}
fn listed(all: &[String]) -> String {
    let shown: Vec<String> = all.iter().filter(|a| !a.is_empty()).take(40).map(|a| cut(a, 60)).collect();
    if shown.is_empty() { return "nothing".into(); }
    format!("{}{}", shown.join(", "), if all.len() > shown.len() { format!(" and {} more", all.len() - shown.len()) } else { String::new() })
}
/// Year, month and day, from how people and pages write it. None when day and month cannot be told apart.
pub fn date_in(v: &str) -> Option<(i32, u32, u32)> {
    // Some add the time of day to it, which is midnight and was never given.
    let day: Vec<&str> = v.split_whitespace().take_while(|w| !w.contains(':')).collect();
    let day = day.join(" ");
    let p: Vec<&str> = day.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    let [a, b, c] = p[..] else { return None };
    let (x, y, z): (i32, i32, i32) = (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
    let (year, month, day) = if a.len() == 4 { (x, y, z) } else if c.len() == 4 && x > 12 { (z, y, x) } else if c.len() == 4 && (y > 12 || x == y) { (z, x, y) } else { return None };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 => if leap { 29 } else { 28 }, _ => return None };
    ((1..=days).contains(&day) && year > 0).then_some((year, month as u32, day as u32))
}

/// Whether a program that was given this day shows it. 5/6/2026 is one of two days, and which is told by how dates are written on this computer.
fn is_day(v: &str, want: (i32, u32, u32), month_first: bool) -> bool {
    if let Some(d) = date_in(v) { return d == want; }
    let day = v.split_whitespace().take_while(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
    let n: Vec<u32> = day.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
    let (y, m, d) = want;
    n == [if month_first { m } else { d }, if month_first { d } else { m }, y as u32]
}
fn is_month_first() -> bool {
    let mut b = [0u16; 90];
    if unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTDATE, Some(&mut b)) } == 0 { return false; }
    let v = order_of(&wf_base::text::from_wide(&b));
    v.iter().position(|c| *c == 'M') < v.iter().position(|c| *c == 'd')
}

/// Hours, minutes and seconds: "10:30", "22:15:10", "10.30 pm" with a colon in it.
pub fn time_in(v: &str) -> Option<(u32, u32, u32)> {
    let low = plain_name(v);
    let (pm, am) = (["pm", "p.m.", "em"].iter().any(|p| low.ends_with(p)), ["am", "a.m.", "fm"].iter().any(|p| low.ends_with(p)));
    let word = low.split([' ', 't']).find(|w| w.contains(':'))?;
    let mut p = word.split(':').map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).split('.').next().unwrap_or("").parse::<u32>().ok());
    let (h, m, s) = (p.next()??, p.next()??, p.next().flatten().unwrap_or(0));
    let h = if pm && h < 12 { h + 12 } else if am && h == 12 { 0 } else { h };
    (h < 24 && m < 60 && s < 60).then_some((h, m, s))
}
/// What each part of a date or a time is to be, known by how far it goes. None for what was not given.
fn plan(parts: &[(f64, f64)], v: &str) -> Vec<Option<f64>> {
    // The time taken away from the date, and a month alone: "2026-12".
    let day: String = v.split([' ', 'T']).filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
    let date = date_in(&day);
    let month = date.map(|d| (d.0, d.1)).or_else(|| { let (y, m) = day.trim().split_once('-')?; Some((y.parse().ok()?, m.parse().ok().filter(|m| (1..=12).contains(m))?)) });
    // A week as pages write it: "2026-W52".
    let week = day.trim().split_once("-W").and_then(|(y, w)| Some((y.parse::<i32>().ok()?, w.parse::<u32>().ok().filter(|w| (1..=53).contains(w))?)));
    let time = time_in(v);
    let mut minutes = false;
    let mut one = |i: usize, least: f64, most: f64| Some(match (least as i64, most as i64) {
        (1, 12) if parts.get(i + 1).is_some_and(|n| (n.0, n.1) == (0.0, 59.0)) => { let h = time?.0 % 12; if h == 0 { 12.0 } else { h as f64 } }
        (1, 12) => month?.1 as f64,
        (0, 23) => time?.0 as f64, (1, 24) => { let h = time?.0; if h == 0 { 24.0 } else { h as f64 } }, (0, 11) => (time?.0 % 12) as f64,
        (1, 28..=31) => date?.2 as f64,
        (1, 52 | 53) => week?.1 as f64,
        (0, 59) if !minutes => { minutes = true; time?.1 as f64 }, (0, 59) => time?.2 as f64,
        (0, 999) => 0.0,
        (a, b) if b == a + 1 => if time?.0 >= 12 { most } else { least },
        (_, b) if b > 2500 => month.map(|m| m.0).or(week.map(|w| w.0))? as f64,
        _ => return None,
    });
    parts.iter().enumerate().map(|(i, p)| one(i, p.0, p.1)).collect()
}

impl Hands {
    pub(crate) fn set_to(&self, f: &Found, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        if stop.is_set() { return Err(stopped()); }
        self.may_still(f, stop)?;
        let Some(c) = &f.control else { return Err(trouble(Snag::WrongUse, "a place on the screen has no value: say which control is meant")) };
        let c = if c.element.is_some() { self.still(c, &called(f), stop)? } else { c.clone() };
        let name = called(f);
        if c.state.is_secret { return Err(trouble(Snag::Secret, "that is a password or another secret: the person fills it in themselves")); }
        if c.state.is_off { return Err(trouble(Snag::SwitchedOff, format!("{name} is switched off just now: something has to be filled in or chosen first, or it is still loading"))); }
        let is_line = matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Row | Kind::Cell);
        // The field in a date takes any text, and the date itself only hears of it later or not at all.
        if c.kind == Kind::Field && c.n > 0 && let Some(s) = self.last_scene().filter(|s| s.window.id == f.window.id) && let Some(d) = s.controls.iter().position(|o| o.n == c.n).and_then(|i| pick::up(&s, i).next()).and_then(|i| s.controls.get(i)).filter(|d| d.kind == Kind::Date && d.can.set_value && d.element.is_some()) {
            return self.set_to(&Found { at: f.at, window: f.window.clone(), around: f.around.clone(), control: Some(d.clone()) }, value, how, stop);
        }
        // A number with arrows beside it, and others of the older programs, have their field as a window of its own in them.
        if matches!(c.kind, Kind::Combo | Kind::Spinner | Kind::Pane | Kind::Group) && c.range.is_none() && !c.can.expand && let Some(inner) = self.field_in(&c, stop) { return self.set_to(&Found { at: inner.rect.middle(), window: f.window.clone(), around: f.around.clone(), control: Some(Control { name: c.name.clone(), ..inner }) }, value, how, stop); }
        // A label means what stands beside it.
        if c.kind == Kind::Text && !c.can.set_value && let Some(beside) = self.beside(&c, f, stop) { return self.set_to(&beside, value, how, stop); }
        let mut d = match c.kind {
            Kind::Tick | Kind::Switch => self.set_tick(f, &c, &name, value, how, stop)?,
            _ if c.state.ticked.is_some() && !is_line => self.set_tick(f, &c, &name, value, how, stop)?,
            Kind::Radio => self.set_radio(f, &c, &name, value, how, stop)?,
            _ if is_line && c.state.ticked.is_some() && is_on(value).is_some() => self.set_tick(f, &c, &name, value, how, stop)?,
            _ if (is_line || c.kind == Kind::Tab) && c.can.choose && let Some(on) = is_on(value) && !c.can.set_value => self.set_chosen(f, &c, &name, on, how, stop)?,
            Kind::TreeItem | Kind::Group | Kind::Pane | Kind::Button | Kind::Row if c.can.expand && let Some(open) = is_open(value) => self.set_open(f, &c, &name, open, how, stop)?,
            Kind::Combo => self.set_combo(f, &c, &name, value, how, stop)?,
            Kind::Button | Kind::MenuItem if c.can.expand => self.set_combo(f, &c, &name, value, how, stop)?,
            Kind::Field | Kind::Group | Kind::Date | Kind::Spinner if let Some(parts) = Some(c.element.as_ref().filter(|_| c.range.is_none()).map(|e| tell::parts(e, stop)).unwrap_or_default()).filter(|p| !p.is_empty()) => self.at_the_keyboard(stop, || self.set_parts(f, &c, &name, value, &parts, stop))?,
            Kind::Group | Kind::Pane if c.can.set_value || tell::is_page(&c) && c.can.keyboard && c.element.as_ref().is_some_and(|e| tell::takes_text(e, stop)) => self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop)?,
            Kind::List | Kind::Tree | Kind::Table | Kind::Group | Kind::Pane | Kind::Bar | Kind::Menu => self.set_one_in(f, &c, &name, value, how, stop)?,
            Kind::Slider => self.set_number(f, &c, &name, value, stop)?,
            Kind::Spinner if c.range.is_some() => self.set_number(f, &c, &name, value, stop)?,
            Kind::Date => self.set_date(f, &c, &name, value, stop)?,
            Kind::Button | Kind::MenuItem | Kind::Link | Kind::Text | Kind::Picture | Kind::Header | Kind::Tip | Kind::Progress | Kind::ScrollBar | Kind::Tab => return Err(trouble(Snag::WrongUse, format!("{name} is a {} and holds no value. Click it instead", c.kind.name()))),
            _ => self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop)?,
        };
        if how.enter && d.seen != Seen::Nothing {
            let e = self.write_in("", Some(f), &Write { clear: false, enter: true }, stop)?;
            d.what = format!("{} and {}", d.what, e.what);
            d.change = e.change;
        }
        Ok(d)
    }

    fn set_open(&self, f: &Found, c: &Control, name: &str, open: bool, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        let word = if open { "open" } else { "closed" };
        if c.state.open == Some(open) { return Ok(already(format!("{name} is {word} already"))); }
        let e = c.element.as_ref().ok_or_else(|| gone(name))?;
        let watch = self.i.eyes.watch(Some(f.window.id));
        if tell::tell(e, if open { Order::Open } else { Order::Fold }, stop) == Err(No::Stopped) { return Err(stopped()); }
        let ok = self.has_become(c, Expect::Opened(open), Duration::from_millis(900), stop);
        if stop.is_set() { return Err(stopped()); }
        let ch = watch.settle(CALM, Duration::from_millis(400), stop);
        // Told twice it would be back where it was, so what does not take the order is only told of.
        let _ = how;
        Ok(Done { seen: if ok { Seen::Yes } else { Seen::Nothing }, what: if ok { format!("{name} is {word} now") } else { format!("{name} was told to be {word} and is not. Try a double click") }, change: ch, before: None })
    }

    /// The only field that is a window of its own in it, when it is no drop-down list of Windows' own: those are told in another way.
    pub(crate) fn field_in(&self, c: &Control, stop: &Stop) -> Option<Control> {
        let h = c.element.as_ref().and_then(tell::native).filter(|h| old_list(*h).is_none())?;
        let v: Vec<HWND> = win::children(h).into_iter().filter(|h| win::is_visible(*h) && { let c = win::class(*h).to_lowercase(); c == "edit" || c.contains(".edit.") }).collect();
        let [edit] = v[..] else { return None };
        self.again(&Control { element: Some(tell::of_window(edit, stop)?), ..c.clone() }, stop).filter(|c| c.kind == Kind::Field)
    }

    /// What can be set beside a label, on the side that is read next, or right under it: as it was read, else as it lies on the screen.
    fn beside(&self, c: &Control, f: &Found, stop: &Stop) -> Option<Found> {
        let r = c.rect;
        let is_turned = reads_from_right(&c.name) || win::is_turned(win::hwnd(c.window));
        if let Some(s) = self.last_scene().filter(|s| s.window.id == f.window.id) {
            let far = |o: &Control| from_label(r, o.rect, is_turned);
            let one = s.controls.iter().filter(|o| o.element.is_some() && !o.state.is_out_of_sight && matches!(o.kind, Kind::Field | Kind::Document | Kind::Combo | Kind::Tick | Kind::Switch | Kind::Slider | Kind::Spinner | Kind::Date | Kind::List | Kind::Tree | Kind::Table)).filter_map(|o| Some((far(o)?, o))).min_by_key(|o| o.0);
            if let Some((_, o)) = one { return Some(Found { at: o.rect.middle(), window: f.window.clone(), around: f.around.clone(), control: Some(o.clone()) }); }
        }
        let middle = r.y + r.h / 2;
        let places = [12, 40, 90, 160, 250].map(|x| (if is_turned { r.x - x } else { r.right() + x }, middle)).into_iter().chain([(if is_turned { r.right() - 12 } else { r.x + 12 }, r.bottom() + 14)]);
        let one = places.filter(|p| f.window.rect.has(p.0, p.1)).map_while(|p| if stop.is_set() { None } else { Some(self.at_point(p.0, p.1, stop)) }).flatten().find(|o| matches!(o.kind, Kind::Field | Kind::Combo | Kind::Tick | Kind::Switch | Kind::Slider | Kind::Spinner | Kind::Date | Kind::List))?;
        Some(Found { at: one.rect.middle(), window: f.window.clone(), around: f.around.clone(), control: Some(one) })
    }

    /// Done, with what was there before, which is remembered for [`Hands::put_back`].
    fn was(&self, c: &Control, was: Option<String>, what: String, change: Change, stop: &Stop) -> Done {
        let before = was.filter(|_| c.element.is_some()).map(|value| {
            if let Some(e) = &c.element && let Some(put) = self.again(c, stop).and_then(|c| self.whole_value(&c, stop).or_else(|| value_of(&c))) { self.keep(Put::Control { element: crate::key(e), was: value.clone(), put }); }
            Before::Control { control: Box::new(c.clone()), value }
        });
        Done { seen: Seen::Yes, what, change, before }
    }

    fn set_tick(&self, f: &Found, c: &Control, name: &str, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        let want = is_on(value).ok_or_else(|| trouble(Snag::WrongUse, format!("{name} can be on or off, not '{}'", cut(value, 40))))?;
        let is = |c: &Control| c.state.ticked == Some(if want { Tri::Yes } else { Tri::No });
        let word = if want { "on" } else { "off" };
        if is(c) { return Ok(already(format!("{name} is {word} already"))); }
        let mut change = Change::default();
        // One with three states takes two steps.
        for _ in 0..if how.once { 1 } else { 2 } {
            // A line is chosen by a click, not ticked: its box is told.
            let d = if let Some(e) = c.element.as_ref().filter(|_| c.can.toggle) {
                let before = self.again(c, stop).and_then(|c| c.state.ticked);
                let watch = self.i.eyes.watch(Some(f.window.id));
                match tell::tell(e, Order::Toggle, stop) { Err(No::Stopped) => return Err(stopped()), Ok(()) | Err(No::Late) if self.has_become(c, Expect::Toggled(before), Duration::from_millis(400), stop) => crate::press::done(Seen::Yes, "", watch.so_far()), Err(No::Late) => crate::press::done(Seen::Nothing, "", watch.so_far()), _ if how.once => crate::press::done(Seen::Nothing, "", watch.so_far()), _ => self.press(f, &Click { real: true, ..Default::default() }, stop)? }
            } else { self.press(f, &Click { once: how.once, ..Default::default() }, stop)? };
            change = d.change;
            if stop.is_set() { return Err(stopped()); }
            // A switch that changes how the whole window looks is away for a moment.
            let now = stop.until(Duration::from_millis(1200), || self.again(c, stop).filter(|n| n.state.ticked.is_some()));
            if now.as_ref().is_some_and(is) { return Ok(self.was(c, value_of(c), format!("{name} is {word} now"), change, stop)); }
            // One that does not say how it stands cannot be read back.
            if now.is_none_or(|n| n.state.ticked.is_none()) { return Ok(Done { seen: Seen::Unknown, what: format!("pressed {name}, which does not say whether it is on or off"), change, before: None }); }
            if d.seen == Seen::Nothing { break; }
        }
        Ok(Done { seen: Seen::Nothing, what: format!("{name} was told to be {word} and is not"), change, before: None })
    }
    fn set_radio(&self, f: &Found, c: &Control, name: &str, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        match is_on(value) {
            _ if value.trim().is_empty() || pick::fits(&c.name, &plain_name(value)) == Some(0) => self.set_chosen(f, c, name, true, how, stop),
            Some(false) => Err(trouble(Snag::WrongUse, format!("{name} is one of several: choose another of them instead"))),
            Some(true) => self.set_chosen(f, c, name, true, how, stop),
            // Another of the same group, by its name.
            None => self.set_one_in(f, c, name, value, how, stop),
        }
    }
    fn set_chosen(&self, f: &Found, c: &Control, name: &str, want: bool, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        if c.state.chosen == Some(want) { return Ok(already(format!("{name} is {} already", if want { "chosen" } else { "not chosen" }))); }
        if want { return self.press(f, &Click { once: how.once, ..Default::default() }, stop); }
        let e = c.element.as_ref().ok_or_else(|| gone(name))?;
        let _ = tell::tell(e, Order::Leave, stop);
        let ok = stop.until(Duration::from_millis(400), || (self.again(c, stop)?.state.chosen == Some(false)).then_some(())).is_some();
        if stop.is_set() { return Err(stopped()); }
        Ok(Done { seen: if ok { Seen::Yes } else { Seen::Nothing }, what: if ok { format!("{name} is no longer chosen") } else { format!("{name} is still chosen") }, change: Change::default(), before: None })
    }
    /// One of those that lie in it, or beside it for a radio button.
    fn set_one_in(&self, f: &Found, c: &Control, name: &str, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        if let Some(h) = c.element.as_ref().and_then(tell::native).filter(|h| c.kind == Kind::List && is_plain_list(*h)) && let Some(all) = lines(h) { return self.choose_line(h, &all, c, name, value, stop); }
        let s = self.scene(&f.window, stop)?;
        let i = s.controls.iter().position(|o| is_it(o, c)).ok_or_else(|| gone(name))?;
        let is_radio = c.kind == Kind::Radio;
        let holder = if is_radio { pick::up(&s, i).next() } else { Some(i) };
        let is_one = |k: Kind| if is_radio { k == Kind::Radio } else { matches!(k, Kind::ListItem | Kind::TreeItem | Kind::Row | Kind::Radio | Kind::Tick | Kind::Tab | Kind::MenuItem) };
        let v: Vec<usize> = (0..s.controls.len()).filter(|j| s.controls.get(*j).is_some_and(|o| is_one(o.kind)) && holder.is_none_or(|h| pick::up(&s, *j).any(|u| u == h))).collect();
        let names: Vec<String> = v.iter().filter_map(|j| s.controls.get(*j)).map(|c| c.name.clone()).collect();
        let was = v.iter().filter_map(|j| s.controls.get(*j)).find(|c| c.state.chosen == Some(true)).cloned();
        let one = match choice(&names, value) {
            Ok(j) => v.get(j).and_then(|j| found(&s, *j)).ok_or_else(stopped)?,
            // A long list has more than was read.
            Err(e) if e.is_empty() && !is_radio => {
                let how = Look { window: Some(f.window.id), inside: (!c.name.is_empty()).then(|| c.name.clone()), patience: Duration::from_millis(2000), ..Look::default() };
                // It is known which list is meant, so it is worth going through all of it.
                match self.fetch(&f.window, std::slice::from_ref(c), value, &Look { patience: Duration::from_secs(15), ..how.clone() }, stop)? {
                    find::Fetched::It(f) => *f,
                    find::Fetched::Shown => self.find_one(&Target::Name(value.into()), &how, stop)?,
                    find::Fetched::Nothing => return Err(trouble(Snag::NotThere, format!("{name} has no '{}'. It has: {}", cut(value, 60), listed(&names)))),
                }
            }
            Err(e) if e.is_empty() => return Err(trouble(Snag::NotThere, format!("there is no '{}' beside {name}. There are: {}", cut(value, 60), listed(&names)))),
            Err(e) => return Err(many(name, value, e.iter().filter_map(|j| names.get(*j)).cloned().collect())),
        };
        let mut d = self.press(&one, &Click { once: how.once, ..Default::default() }, stop)?;
        // What was chosen before is what brings it back.
        if d.seen == Seen::Yes && d.before.is_none() && let Some(w) = was && let Some(e) = &w.element {
            self.keep(Put::Control { element: crate::key(e), was: "on".into(), put: "off".into() });
            d.before = Some(Before::Control { control: Box::new(w.clone()), value: "on".into() });
        }
        Ok(d)
    }

    /// The oldest kind of list, which knows all its lines and takes a choice without being scrolled.
    fn choose_line(&self, h: HWND, all: &[String], c: &Control, name: &str, value: &str, stop: &Stop) -> Result<Done, Trouble> {
        let i = choice(all, value).map_err(|e| if e.is_empty() { none_such(name, value, all) } else { many(name, value, e.iter().filter_map(|i| all.get(*i)).cloned().collect()) })?;
        let several = win::style(h).0 & (LBS_MULTIPLESEL | LBS_EXTENDEDSEL) as u32 != 0;
        let is = || win::ask(h, LB_GETSEL, i, 0).is_some_and(|s| s > 0);
        let said = all.get(i).cloned().unwrap_or_default();
        if is() { return Ok(already(format!("'{said}' is chosen in {name} already"))); }
        let was = if several { None } else { win::ask(h, LB_GETCURSEL, 0, 0).and_then(|n| all.get(usize::try_from(n).ok()?).cloned()) };
        if several { win::ask(h, LB_SETSEL, 0, -1); win::ask(h, LB_SETSEL, 1, i as isize); } else { win::ask(h, LB_SETCURSEL, i, 0); }
        tell_owner(h, LBN_SELCHANGE);
        if stop.is_set() { return Err(stopped()); }
        if !is() { return Ok(Done { seen: Seen::Nothing, what: format!("{name} did not take '{said}'"), change: Change::default(), before: None }); }
        let before = was.filter(|_| c.element.is_some()).map(|value| { if let Some(e) = &c.element { self.keep(Put::Control { element: crate::key(e), was: value.clone(), put: said.clone() }); } Before::Control { control: Box::new(c.clone()), value } });
        Ok(Done { seen: Seen::Yes, what: format!("chose '{said}' in {name}"), change: Change::default(), before })
    }

    fn set_number(&self, f: &Found, c: &Control, name: &str, value: &str, stop: &Stop) -> Result<Done, Trouble> {
        // The old slider: Windows' own stand-in counts in hundredths of the way and tells its program nothing.
        let old = c.element.as_ref().and_then(tell::native).filter(|h| win::class(*h).to_lowercase().contains("trackbar")).and_then(Old::of);
        let read = || match &old { Some(o) => o.now(), None => self.again(c, stop)?.range.map(|r| r.2) };
        let (least, most) = match (&old, c.range) { (Some(o), _) => (o.least as f64, o.most as f64), (None, Some(r)) => (r.0, r.1), _ => return self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop) };
        let now = read().unwrap_or(least);
        let want = number_in(value, most).ok_or_else(|| trouble(Snag::WrongUse, format!("{name} takes a number from {} to {}, not '{}'", number_text(least), number_text(most), cut(value, 40))))?;
        if most > least && (want < least || want > most) { return Err(trouble(Snag::WrongUse, format!("{name} goes from {} to {}: {} is outside of that", number_text(least), number_text(most), number_text(want)))); }
        if (now - want).abs() < 1e-9 { return Ok(already(format!("{name} is at {} already", number_text(now)))); }
        let watch = self.i.eyes.watch(Some(f.window.id));
        let slack = if old.is_some() { 0.51 } else { ((most - least) / 1000.0).max(1e-6) };
        let near = |n: f64| (n - want).abs() <= slack;
        let mut at = None;
        if let Some(o) = &old { o.move_to(want.round() as i32); at = stop.until(Duration::from_millis(300), || read().filter(|n| near(*n))); }
        else if let Some(e) = &c.element {
            for (can, o) in [(c.can.set_number, Order::Number(want)), (c.can.set_value, Order::Value(number_text(want)))] {
                if !can { continue; }
                match tell::tell(e, o, stop) { Err(No::Stopped) => return Err(stopped()), Err(_) => continue, Ok(()) => {} }
                at = stop.until(Duration::from_millis(400), || read().filter(|n| near(*n)));
                if at.is_some() { break; }
            }
            // It takes neither, or has gone back: a number field is written in, a slider is walked with the keys.
            if at.is_none() && !stop.is_set() && read().is_none_or(|n| (n - now).abs() < 1e-9) {
                if c.kind == Kind::Spinner { return self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop); }
                self.focus(f, Some(c), stop)?;
                at = by_steps(want, &read, &|k, n| self.strike(f.window.id, k, n, stop), stop)?;
            }
        }
        if stop.is_set() { return Err(stopped()); }
        let ch = watch.settle(CALM, Duration::from_millis(300), stop);
        Ok(match read().or(at) {
            Some(n) if near(n) => self.was(c, Some(number_text(now)), format!("{name} is at {} now", number_text(n)), ch, stop),
            Some(n) if (n - now).abs() > 1e-9 => self.was(c, Some(number_text(now)), format!("{name} is at {} now, the nearest it takes to {}", number_text(n), number_text(want)), ch, stop),
            Some(n) => Done { seen: Seen::Nothing, what: format!("{name} is still at {}. Drag it instead", number_text(n)), change: ch, before: None },
            None => Done { seen: Seen::Unknown, what: format!("{name} was set to {}, and does not say where it is", number_text(want)), change: ch, before: None },
        })
    }
    /// A date or a time in a page: every part gets its number as if it were typed. Nothing else reaches it (measured in Edge: a value that is set
    /// from outside says that it was taken, and changes nothing).
    /// What the whole of it says. Browsers go on telling the date from before the last change, while its parts tell the new one, until the whole field has
    /// got the keyboard again. The page hears nothing of that.
    fn told_as_it_is(&self, c: &Control, parts: &[tell::Part], stop: &Stop) -> Option<String> {
        let told = self.whole_value(c, stop);
        let (Some(_), Some(e)) = (&c.value, &c.element) else { return told };
        let sorted = |mut v: Vec<i64>| { v.sort_unstable(); v };
        let now = sorted(parts.iter().filter_map(|p| tell::number(&p.e, stop)).map(|n| n.round() as i64).filter(|n| *n > 0).collect());
        let agrees = sorted(told.iter().flat_map(|v| v.split(|c: char| !c.is_ascii_digit())).filter_map(|n| n.parse().ok()).filter(|n| *n > 0).collect()) == now;
        if agrees || tell::tell(e, Order::Focus, stop).is_err() { return told; }
        stop.until(Duration::from_millis(150), || self.whole_value(c, stop).filter(|v| Some(v) != told.as_ref())).or(told)
    }
    fn set_parts(&self, f: &Found, c: &Control, name: &str, value: &str, parts: &[tell::Part], stop: &Stop) -> Result<Done, Trouble> {
        let want = plan(&parts.iter().map(|p| (p.least, p.most)).collect::<Vec<_>>(), value);
        if want.iter().all(Option::is_none) { return Err(trouble(Snag::WrongUse, format!("{name} takes a date as 2026-12-24 and a time as 10:30, or both as 2026-12-24 10:30. '{}' says none of its parts", cut(value, 40)))); }
        let rest = if want.iter().any(Option::is_none) { ". Its other parts are as they were" } else { "" };
        let every = parts;
        let (parts, want): (Vec<&tell::Part>, Vec<f64>) = parts.iter().zip(want).filter_map(|(p, n)| Some((p, n?))).unzip();
        let is = |p: &tell::Part, n: f64| tell::number(&p.e, stop).is_some_and(|v| (v - n).abs() < 0.01);
        if parts.iter().zip(&want).all(|(p, n)| is(p, *n)) { return Ok(already(format!("{name} is {} already", value.trim()))); }
        crate::desk::forward(win::hwnd(f.window.id), &self.i.guard, stop)?;
        let was = self.told_as_it_is(c, every, stop);
        for (p, n) in parts.iter().zip(&want) {
            if is(p, *n) { continue; }
            if tell::tell(&p.e, Order::Focus, stop) == Err(No::Stopped) { return Err(stopped()); }
            let Some(h) = win::keyboard_in(win::hwnd(f.window.id)) else { return Err(trouble(Snag::Failed, format!("the keyboard did not land in {name}"))) };
            self.letters_to(h, &number_text(*n), stop)?;
            if stop.until(Duration::from_millis(600), || is(p, *n).then_some(())).is_none() {
                if stop.is_set() { return Err(stopped()); }
                return Ok(Done { seen: Seen::Nothing, what: format!("{name} did not take {} as one of its parts. Look at it", number_text(*n)), change: Change::default(), before: None });
            }
        }
        // All of them once more: one can have changed another, as a day that this month does not have.
        let ok = parts.iter().zip(&want).all(|(p, n)| is(p, *n));
        if ok { self.told_as_it_is(c, every, stop); }
        Ok(if ok { self.was(c, was, format!("{name} is {} now{rest}", value.trim()), Change::default(), stop) } else { Done { seen: Seen::Nothing, what: format!("{name} shows something else than {}. Look at it", value.trim()), change: Change::default(), before: None } })
    }

    fn set_old_date(&self, f: &Found, c: &Control, name: &str, value: &str, o: &OldDate, stop: &Stop) -> Result<Done, Trouble> {
        let plan = o.plan(value).ok_or_else(|| trouble(Snag::WrongUse, format!("{name} takes a date like 2026-12-24, or a time like 10:30, and not '{}'", cut(value, 40))))?;
        if o.shows(&plan) { return Ok(already(format!("{name} is {} already", o.text()))); }
        self.focus(f, Some(c), stop)?;
        // The cursor can be in any of its parts: when it was not in the first, one step on and once more.
        for _ in 0..plan.len() {
            for p in &plan { self.letters_to(o.h, p, stop)?; win::post(o.h, WM_KEYDOWN, VK_RIGHT.0 as usize, 1)?; self.rest(8, stop)?; }
            if stop.until(Duration::from_millis(250), || o.shows(&plan).then_some(())).is_some() { return Ok(Done { seen: Seen::Yes, what: format!("{name} is {} now", o.text()), change: Change::default(), before: None }); }
            if stop.is_set() { return Err(stopped()); }
            win::post(o.h, WM_KEYDOWN, VK_RIGHT.0 as usize, 1)?;
        }
        Ok(Done { seen: Seen::Nothing, what: format!("{name} shows '{}' now, which is not what was asked for. Look at it", o.text()), change: Change::default(), before: None })
    }

    fn set_date(&self, f: &Found, c: &Control, name: &str, value: &str, stop: &Stop) -> Result<Done, Trouble> {
        if let Some(o) = c.element.as_ref().and_then(tell::native).and_then(OldDate::of) { return self.at_the_keyboard(stop, || self.set_old_date(f, c, name, value, &o, stop)); }
        let was = self.whole_value(c, stop);
        let want = date_in(value);
        let (month_first, asked) = (is_month_first(), value);
        let is_it = |v: &str| plain_value(v) == plain_value(asked) || want.is_some_and(|w| is_day(v, w, month_first));
        if was.as_deref().is_some_and(is_it) { return Ok(already(format!("{name} is {} already", value.trim()))); }
        if let Some(e) = c.element.as_ref().filter(|_| c.can.set_value) {
            let given = want.map_or_else(|| value.trim().to_string(), |(y, m, d)| format!("{y:04}-{m:02}-{d:02}"));
            match tell::tell(e, Order::Value(given), stop) {
                Err(No::Stopped) => return Err(stopped()),
                // Written the way of the country it is in, once the program has understood it.
                Ok(()) => if let Some(v) = stop.until(Duration::from_millis(1500), || self.whole_value(c, stop).filter(|v| is_it(v))) { return Ok(self.was(c, was, format!("{name} is {v} now"), Change::default(), stop)); },
                Err(_) => {}
            }
        }
        self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop)
    }

    fn set_combo(&self, f: &Found, c: &Control, name: &str, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        let was = c.value.clone().filter(|v| !v.is_empty());
        let want = plain_name(value);
        if was.as_deref().is_some_and(|v| plain_name(v) == want) { return Ok(already(format!("{name} is '{}' already", cut(value, 60)))); }
        // The oldest kind says what it holds and takes a choice without being opened, and its program is told as if a person had chosen.
        if let Some(h) = c.element.as_ref().and_then(tell::native).and_then(old_list) && let Some(all) = choices(h).filter(|a| !a.is_empty()) {
            match choice(&all, value) {
                Ok(i) => {
                    take(h, i);
                    let said = all.get(i).cloned().unwrap_or_default();
                    if win::ask(h, CB_GETCURSEL, 0, 0) == Some(i as isize) { return Ok(self.was(c, was, format!("{name} is '{said}' now"), Change::default(), stop)); }
                    return Ok(Done { seen: Seen::Nothing, what: format!("{name} did not take '{said}'"), change: Change::default(), before: None });
                }
                Err(e) if !e.is_empty() => return Err(many(name, value, e.iter().filter_map(|i| all.get(*i)).cloned().collect())),
                // One may be written in as well: its field is a window of its own in it.
                Err(_) => {
                    let Some(e) = win::children(h).into_iter().find(|c| win::class(*c).eq_ignore_ascii_case("edit")) else { return Err(none_such(name, value, &all)) };
                    win::ask(e, EM_SETSEL, 0, -1);
                    win::ask(e, EM_REPLACESEL, 1, wf_base::text::wide(value).as_ptr() as isize);
                    let now = self.whole_value(c, stop).unwrap_or_default();
                    return Ok(if plain_name(&now) == want { self.was(c, was, format!("{name} is '{}' now, which is not one of its list", cut(value, 60)), Change::default(), stop) } else { Done { seen: Seen::Nothing, what: format!("{name} did not take '{}': it holds '{}'", cut(value, 60), cut(&now, 60)), change: Change::default(), before: None } });
                }
            }
        }
        // One that is written in: its lines come when something is.
        if c.state.open != Some(true) && c.can.set_value && tell::is_page(c) && c.element.as_ref().is_some_and(|e| tell::takes_text(e, stop)) { return self.at_the_keyboard(stop, || self.set_by_letters(f, c, name, value, how, stop)); }
        // It is opened, since many hold nothing until they are.
        let before = if c.state.open == Some(true) { None } else { self.last_scene().filter(|s| s.window.id == f.window.id) };
        crate::trace("list: about to open");
        if c.state.open != Some(true) { self.unfold(f, c, how, stop)?; }
        crate::trace("list: opened");
        // Its own lines first: they are asked for in one go, and take the choice by an order.
        if let Some(e) = &c.element {
            let own = tell::lines(e, stop);
            let names: Vec<String> = own.iter().map(|l| l.name.clone()).collect();
            if stop.is_set() { self.fold(c); return Err(stopped()); }
            match choice(&names, value) {
                Ok(i) if let Some(l) = own.get(i) => {
                    let watch = self.i.eyes.watch(Some(f.window.id));
                    let told = tell::tell(&l.e, Order::Choose, stop);
                    if told == Err(No::Stopped) { self.fold(c); return Err(stopped()); }
                    let ok = stop.until(Duration::from_millis(500), || (tell::is_chosen(&l.e, stop) == Some(true)).then_some(())).is_some();
                    crate::trace(&format!("list: its own line told, {told:?}, chosen {ok}"));
                    if ok {
                        self.fold(c);
                        // Some give it up again when they close.
                        let holds = |n: &Control| n.value.as_deref().filter(|v| !v.is_empty()).map(|v| plain_name(v) == plain_name(&l.name));
                        let after = stop.until(Duration::from_millis(400), || self.again(c, stop).and_then(|n| holds(&n)).filter(|h| *h)).or_else(|| self.again(c, stop).and_then(|n| holds(&n)));
                        if stop.is_set() { return Err(stopped()); }
                        if after != Some(false) && (after == Some(true) || tell::is_chosen(&l.e, stop) != Some(false)) { return Ok(self.was(c, was, format!("{name} is '{}' now", cut(&l.name, 80)), watch.so_far(), stop)); }
                    }
                    if how.once || told == Err(No::Late) { self.fold(c); return Ok(Done { seen: Seen::Unknown, what: format!("chose '{}' in {name}, and it is not seen whether it took it. Look at it", cut(&l.name, 80)), change: watch.so_far(), before: None }); }
                }
                Err(e) if !e.is_empty() => { self.fold(c); return Err(many(name, value, e.iter().filter_map(|i| names.get(*i)).cloned().collect())); }
                _ => {}
            }
            if self.again(c, stop).is_some_and(|c| c.state.open == Some(false)) { self.unfold(f, c, how, stop)?; }
        }
        let until = Instant::now() + Duration::from_millis(1800);
        let mut last = (0, Instant::now());
        let (s, v, names) = loop {
            if stop.is_set() { self.fold(c); return Err(stopped()); }
            let watch = self.i.eyes.watch(Some(f.window.id));
            let s = self.read(&f.window, stop)?;
            let v = lines_of(&s, c, before.as_deref());
            let names: Vec<String> = v.iter().filter_map(|i| s.controls.get(*i)).map(|c| c.name.clone()).collect();
            if choice(&names, value).is_ok() { break (s, v, names); }
            if names.len() != last.0 { last = (names.len(), Instant::now()); }
            // As many as there will be, when no more have come for a while.
            let is_shut = names.is_empty() && self.again(c, stop).is_some_and(|c| c.state.open == Some(false));
            if Instant::now() >= until || (!names.is_empty() || is_shut) && last.1.elapsed() > Duration::from_millis(450) { break (s, v, names); }
            watch.settle(Duration::from_millis(20), Duration::from_millis(250), stop);
        };
        let one = match choice(&names, value) {
            Ok(i) => v.get(i).and_then(|i| found(&s, *i)),
            Err(e) if !e.is_empty() => { self.fold(c); return Err(many(name, value, e.iter().filter_map(|i| names.get(*i)).cloned().collect())); }
            // All of its lines have been told of, and it is none of them.
            Err(_) if !names.is_empty() && !v.first().and_then(|i| pick::up(&s, *i).filter_map(|u| s.controls.get(u)).find(|c| c.kind == Kind::List || c.kind == Kind::Combo)).is_some_and(|l| l.count.map_or_else(|| l.element.as_ref().is_some_and(|e| tell::can_scroll(e, stop)), |n| n as usize > names.len())) => None,
            // Only made when it is scrolled to.
            Err(_) => self.find_one(&Target::Name(value.into()), &Look { window: Some(f.window.id), kind: Some(Kind::ListItem), ..Look::default() }, stop).ok(),
        };
        crate::trace("list: read");
        let Some(one) = one else {
            self.fold(c);
            // One that can be written in takes what is not in its list. A plain list of a page says that it takes a value, and does not.
            if names.is_empty() && stop.is_set() { return Err(stopped()); }
            if names.is_empty() && tell::is_page(c) { return Err(trouble(Snag::Failed, format!("{name} was opened, and no lines showed in it. Click it, look, and click the line"))); }
            if c.can.set_value && c.can.keyboard && c.kind == Kind::Combo && names.is_empty() { return self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop); }
            return Err(none_such(name, value, &names));
        };
        let said = one.control.as_ref().map(|c| c.name.clone()).unwrap_or_default();
        let d = self.press(&one, &Click { once: how.once, ..Default::default() }, stop)?;
        crate::trace("list: line pressed");
        let said_name = plain_name(&said);
        let shows = |n: &Control| { let v = n.value.as_deref().map(plain_name).unwrap_or_default(); !v.is_empty() && (v == said_name || v == want || pick::fits(&said, &v).is_some()) || !said_name.is_empty() && plain_name(&n.name).ends_with(&said_name) && !plain_name(&c.name).ends_with(&said_name) };
        let reads = |most: u64| stop.until(Duration::from_millis(most), || self.again(c, stop).filter(|n| shows(n)).map(|_| ())).is_some();
        let mut ok = reads(500);
        // Some only take the choice when it is confirmed.
        if !how.once && self.again(c, stop).is_some_and(|n| n.state.open == Some(true)) { if !ok { self.strike(f.window.id, "enter", 1, stop)?; ok = reads(400); } self.fold(c); if ok { ok = reads(100); } }
        if stop.is_set() { return Err(stopped()); }
        crate::trace("list: looked whether it shows it");
        if ok { return Ok(self.was(c, was, format!("{name} is '{said}' now"), d.change, stop)); }
        // One that does not say what it holds: the choice was taken, and that is all that is known.
        let t = told(&d.change);
        let silent = self.again(c, stop).is_none_or(|n| n.value.as_deref().unwrap_or("").is_empty());
        Ok(if silent { Done { seen: if d.seen == Seen::Yes { Seen::Yes } else { Seen::Unknown }, what: format!("chose '{said}' in {name}{}", if t.is_empty() { String::new() } else { format!(": {t}") }), change: d.change, before: None } } else { Done { seen: Seen::Nothing, what: format!("chose '{said}' in {name}, but it does not show it. Look at it"), change: d.change, before: None } })
    }
    /// Written, and then the line that comes up for it is taken: many of these only count what was chosen.
    fn set_by_letters(&self, f: &Found, c: &Control, name: &str, value: &str, how: &Set, stop: &Stop) -> Result<Done, Trouble> {
        let before = self.last_scene().filter(|s| s.window.id == f.window.id);
        let mut d = self.write_in(value, Some(f), &Write { clear: true, enter: false }, stop)?;
        if d.seen != Seen::Yes { return Ok(d); }
        // Those that ask somebody else for their lines need a moment.
        let is_open = |c: &Control| self.again(c, stop).is_some_and(|c| c.state.open == Some(true));
        if stop.until(Duration::from_millis(if c.state.open.is_some() { 900 } else { 0 }), || is_open(c).then_some(())).is_none() { return if stop.is_set() { Err(stopped()) } else { Ok(d) }; }
        let until = Instant::now() + Duration::from_millis(900);
        let one = loop {
            let watch = self.i.eyes.watch(Some(f.window.id));
            let s = self.read(&f.window, stop)?;
            let v = lines_of(&s, c, before.as_deref());
            let names: Vec<String> = v.iter().filter_map(|i| s.controls.get(*i)).map(|c| c.name.clone()).collect();
            match choice(&names, value) {
                Ok(i) => break v.get(i).and_then(|i| found(&s, *i)),
                Err(e) if !e.is_empty() => { d.what = format!("wrote '{}' in {name}, and several lines fit it: {}. Click the one that is meant", cut(value, 60), listed(&e.iter().filter_map(|i| names.get(*i)).cloned().collect::<Vec<_>>())); return Ok(d); }
                Err(_) if Instant::now() >= until || !names.is_empty() => { if !names.is_empty() { d.what = format!("{}. The list under it has no such line: {}", d.what, listed(&names)); } return Ok(d); }
                Err(_) => {}
            }
            watch.settle(Duration::from_millis(20), Duration::from_millis(250), stop);
        };
        let Some(one) = one else { return Ok(d) };
        let said = one.control.as_ref().map(|c| c.name.clone()).unwrap_or_default();
        let p = self.press(&one, &Click { once: how.once, ..Default::default() }, stop)?;
        // It is gone from the list when it was taken, or the list itself is.
        let ok = stop.until(Duration::from_millis(500), || self.again(c, stop).filter(|n| n.state.open != Some(true) && n.value.as_deref().is_some_and(|v| choice(&[said.clone(), v.to_string()], v).is_ok() && !v.is_empty())).map(|_| ())).is_some();
        if stop.is_set() { return Err(stopped()); }
        let now = self.whole_value(c, stop).unwrap_or_default();
        d.seen = if ok { Seen::Yes } else { p.seen };
        d.what = format!("wrote '{}' in {name} and chose '{said}' from its list{}", cut(value, 60), if now.is_empty() { String::new() } else { format!(": it is '{}' now", cut(&now, 80)) });
        d.change = p.change;
        Ok(d)
    }
    /// Opened, and come to rest.
    fn unfold(&self, f: &Found, c: &Control, how: &Set, stop: &Stop) -> Result<(), Trouble> {
        let watch = self.i.eyes.watch(Some(f.window.id));
        let told = match c.element.as_ref().filter(|_| c.can.expand) { Some(e) => tell::tell(e, Order::Open, stop), None => Err(No::Cannot) };
        match told {
            Err(No::Stopped) => return Err(stopped()),
            // Says that it was opened, and may not have been: some pages' own lists open only by a press. One that is only slow would be closed by
            // that, so it gets its time.
            Ok(()) | Err(No::Late) if self.has_become(c, Expect::Opened(true), Duration::from_millis(900), stop) || how.once => {}
            _ => { self.press(f, &Click { once: how.once, real: told.is_ok(), ..Default::default() }, stop)?; }
        }
        watch.settle(CALM, Duration::from_millis(600), stop);
        Ok(())
    }
    /// Closed again, if it is open: it lies over what is under it. Also when we have been stopped.
    fn fold(&self, c: &Control) {
        let s = Stop::new();
        if let Some(n) = self.again(c, &s) && n.state.open == Some(true) && let Some(e) = &n.element { let _ = tell::tell(e, Order::Fold, &s); let _ = self.has_become(&n, Expect::Opened(false), Duration::from_millis(200), &s); }
    }
}
/// With the arrow keys: how much one step is, and which way they go, is seen after the first. Where it is read from right to left, they go the other way.
fn by_steps(want: f64, read: &dyn Fn() -> Option<f64>, press: &dyn Fn(&str, u32) -> Result<(), Trouble>, stop: &Stop) -> Result<Option<f64>, Trouble> {
    let Some(mut now) = read() else { return Ok(None) };
    // What it is when it has come to where it should, or has stood still for a while: a slow program takes many keys one after the other.
    let still = |goal: f64, from: f64| {
        let mut last = (from, Instant::now());
        stop.until(Duration::from_millis(1500), || { let n = read()?; if (n - last.0).abs() > 1e-9 { last = (n, Instant::now()); } ((n - goal).abs() < 1e-6 || last.1.elapsed() > Duration::from_millis(250)).then_some(n) }).unwrap_or(last.0)
    };
    let (mut is_turned, mut moved) = (false, false);
    for n in 0..8 {
        let key = |now: f64, is_turned: bool| if (want > now) != is_turned { "right" } else { "left" };
        press(key(now, is_turned), 1)?;
        let Some(new) = stop.until(Duration::from_millis(250), || read().filter(|n| (*n - now).abs() > 1e-9)) else {
            // It may stand at its end, and that key is the one that goes past it.
            if moved || n > 0 || stop.is_set() { return Ok(Some(now)); }
            is_turned = true;
            continue;
        };
        if !moved && (new > now) != (want > now) { is_turned = !is_turned; }
        moved = true;
        let step = (new - now).abs();
        now = new;
        let left = ((want - now).abs() / step).round();
        if left < 1.0 { return Ok(Some(now)); }
        press(key(now, is_turned), left.min(400.0) as u32)?;
        now = still(want, now);
        if stop.is_set() { return Err(stopped()); }
        if (now - want).abs() < step * 0.75 { return Ok(Some(now)); }
    }
    Ok(Some(now))
}
/// Arabic, Hebrew and those written like them.
fn reads_from_right(t: &str) -> bool { t.chars().any(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')) }
/// How far what lies at `q` is from a label at `r`, as somebody reads: on beside it, or else right under it. None when it is not its own.
fn from_label(r: Rect, q: Rect, is_turned: bool) -> Option<i32> {
    let (mid, gap) = (r.y + r.h / 2, if is_turned { r.x - q.right() } else { q.x - r.right() });
    if q.y <= mid && q.bottom() >= mid && (-6..300).contains(&gap) { return Some(gap); }
    let under = q.y - r.bottom();
    ((-6..24).contains(&under) && q.x < r.right() && q.right() > r.x).then_some(300 + under)
}
fn already(what: String) -> Done { Done { seen: Seen::Yes, what, change: Change::default(), before: None } }
fn many(name: &str, value: &str, v: Vec<String>) -> Trouble { trouble(Snag::Several, format!("several in {name} begin with '{}': {}. Give the whole name", cut(value, 60), listed(&v))) }
fn none_such(name: &str, value: &str, v: &[String]) -> Trouble { trouble(Snag::NotThere, format!("{name} has no '{}'. It has: {}", cut(value, 60), listed(v))) }
fn is_it(o: &Control, c: &Control) -> bool { o.n > 0 && o.n == c.n || o.kind == c.kind && o.name == c.name && o.rect == c.rect }

/// The lines of an open drop-down list: those inside it, else in what lies over the window, else those that were not there before it was opened;
/// when that is not known, in a list that touches it.
fn lines_of(s: &wf_eyes::Scene, c: &Control, before: Option<&wf_eyes::Scene>) -> Vec<usize> {
    let all: Vec<usize> = s.controls.iter().enumerate().filter(|(_, o)| matches!(o.kind, Kind::ListItem | Kind::MenuItem | Kind::TreeItem | Kind::Radio) && !o.name.is_empty()).map(|(i, _)| i).collect();
    let own = s.controls.iter().position(|o| is_it(o, c));
    let inside: Vec<usize> = all.iter().copied().filter(|i| own.is_some_and(|c| pick::up(s, *i).any(|u| u == c))).collect();
    if !inside.is_empty() { return inside; }
    let over: Vec<usize> = all.iter().copied().filter(|i| s.controls.get(*i).is_some_and(|o| o.window != c.window)).collect();
    if !over.is_empty() { return over; }
    let is_list = |p: &Control| matches!(p.kind, Kind::List | Kind::Menu | Kind::Tree);
    let touches = |p: &Control| is_list(p) && (p.rect.x - c.rect.x).abs() < c.rect.w.max(60) && ((p.rect.y - c.rect.bottom()).abs() < 40 || (p.rect.bottom() - c.rect.y).abs() < 40 || !p.rect.both(&c.rect).is_empty());
    if let Some(b) = before {
        let known: std::collections::HashSet<u32> = b.controls.iter().map(|c| c.n).collect();
        // Another list that stood there all the time may have been scrolled, and has other lines for that.
        let is_other = |i: usize| pick::up(s, i).filter_map(|u| s.controls.get(u)).any(|p| is_list(p) && p.n > 0 && known.contains(&p.n) && !touches(p));
        return all.into_iter().filter(|i| s.controls.get(*i).is_some_and(|o| !known.contains(&o.n) && !o.state.is_out_of_sight) && !is_other(*i)).collect();
    }
    all.iter().copied().filter(|i| pick::up(s, *i).filter_map(|p| s.controls.get(p)).any(touches)).collect()
}

// ---- the oldest kinds, by the messages they have always taken

/// A slider of Windows' own. Some count from the other end.
struct Old { h: HWND, least: i32, most: i32, turned: bool }
impl Old {
    fn of(h: HWND) -> Option<Old> { Some(Old { h, least: win::ask(h, TBM_GETRANGEMIN, 0, 0)? as i32, most: win::ask(h, TBM_GETRANGEMAX, 0, 0)? as i32, turned: win::style(h).0 & TBS_REVERSED != 0 }).filter(|o| o.most > o.least) }
    fn turn(&self, at: i32) -> i32 { if self.turned { self.least.saturating_add(self.most).saturating_sub(at) } else { at } }
    /// TBM_GETPOS is the first of its own messages.
    fn now(&self) -> Option<f64> { win::ask(self.h, WM_USER, 0, 0).map(|p| self.turn(p as i32) as f64) }
    /// As if its handle had been pulled there and let go, so that its program hears of it.
    fn move_to(&self, at: i32) {
        let to = self.turn(at);
        win::ask(self.h, TBM_SETPOS, 1, to as isize);
        let Some(owner) = win::some(unsafe { GetAncestor(self.h, GA_PARENT) }) else { return };
        let m = if win::style(self.h).0 & TBS_VERT != 0 { WM_VSCROLL } else { WM_HSCROLL };
        for what in [TB_THUMBPOSITION | ((to as u32 & 0xFFFF) << 16), TB_ENDTRACK] { win::ask(owner, m, what as usize, self.h.0 as isize); }
    }
}
/// A drop-down list of Windows' own. One with pictures has one of the older kind inside, and passes on what it is told.
fn old_list(h: HWND) -> Option<HWND> {
    let is = |h: HWND| win::class(h).to_lowercase().contains("combobox");
    if win::class(h).to_lowercase().contains("comboboxex") { return win::children(h).into_iter().find(|c| win::class(*c).eq_ignore_ascii_case("combobox")); }
    if is(h) { return Some(h); }
    win::some(unsafe { GetAncestor(h, GA_PARENT) }).filter(|p| is(*p))
}
/// "open", "closed" and their like, for what can be folded.
fn is_open(v: &str) -> Option<bool> { match plain_name(v).as_str() { "open" | "opened" | "expanded" | "öppen" | "utfälld" => Some(true), "closed" | "close" | "shut" | "collapsed" | "folded" | "stängd" | "hopfälld" => Some(false), _ => None } }
/// None when only its program knows what is painted in it.
fn choices(h: HWND) -> Option<Vec<String>> {
    let st = win::style(h).0;
    if st & (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) as u32 != 0 && st & CBS_HASSTRINGS as u32 == 0 { return None; }
    let n = win::ask(h, CB_GETCOUNT, 0, 0).filter(|n| (0..3000).contains(n))?;
    (0..n as usize).map(|i| {
        let len = win::ask(h, CB_GETLBTEXTLEN, i, 0).filter(|l| (0..4096).contains(l))? as usize;
        // Room to spare, for a program that changes its list just then.
        let mut b = vec![0u16; len + 512];
        win::ask(h, CB_GETLBTEXT, i, b.as_mut_ptr() as isize)?;
        Some(wf_base::text::from_wide(&b).trim().to_string())
    }).collect()
}
fn take(h: HWND, i: usize) { win::ask(h, CB_SETCURSEL, i, 0); for said in [CBN_SELENDOK, CBN_SELCHANGE] { tell_owner(h, said); } }
/// What the control itself says when a person has used it.
fn tell_owner(h: HWND, said: u32) {
    let Some(owner) = win::some(unsafe { GetAncestor(h, GA_PARENT) }) else { return };
    let id = unsafe { GetWindowLongW(h, GWL_ID) } as u32 & 0xFFFF;
    win::ask(owner, WM_COMMAND, (id | (said << 16)) as usize, h.0 as isize);
}
pub fn is_plain_list(h: HWND) -> bool { win::class(h).to_lowercase().contains("listbox") && { let st = win::style(h).0; st & (LBS_OWNERDRAWFIXED | LBS_OWNERDRAWVARIABLE) as u32 == 0 || st & LBS_HASSTRINGS as u32 != 0 } }
/// Every line of such a list.
fn lines(h: HWND) -> Option<Vec<String>> {
    let n = win::ask(h, LB_GETCOUNT, 0, 0).filter(|n| (1..5000).contains(n))?;
    (0..n as usize).map(|i| {
        let len = win::ask(h, LB_GETTEXTLEN, i, 0).filter(|l| (0..4096).contains(l))? as usize;
        let mut b = vec![0u16; len + 512];
        win::ask(h, LB_GETTEXT, i, b.as_mut_ptr() as isize)?;
        Some(wf_base::text::from_wide(&b).trim().to_string())
    }).collect()
}
/// The list of that kind that a line lies in.
pub fn list_of(c: &Control, stop: &Stop) -> Option<HWND> {
    if c.kind != Kind::ListItem || !matches!(c.made_by.as_ref(), "Win32" | "WinForm" | "WinForms" | "") { return None; }
    tell::native_around(c.element.as_ref()?, stop).filter(|h| is_plain_list(*h))
}
/// Such a line is brought into view by its list: told by itself it does not come.
pub fn show(c: &Control, stop: &Stop) -> bool { list_of(c, stop).is_some_and(|h| show_line(h, &c.name).is_some()) }
/// Scrolls such a list to the line with this name. None when it is another kind, or has no such line; else where the line stands on the screen now.
pub fn show_line(h: HWND, name: &str) -> Option<(i32, i32)> {
    if !is_plain_list(h) { return None; }
    bring(h, choice(&lines(h)?, name).ok()?)
}
/// The same for a whole name, without going through all of its lines.
pub fn show_exact(h: HWND, name: &str) -> Option<(i32, i32)> {
    if !is_plain_list(h) { return None; }
    bring(h, usize::try_from(win::ask(h, LB_FINDSTRINGEXACT, usize::MAX, wf_base::text::wide(name).as_ptr() as isize)?).ok()?)
}
fn bring(h: HWND, i: usize) -> Option<(i32, i32)> {
    win::ask(h, LB_SETTOPINDEX, i, 0).filter(|r| *r != -1)?;
    let mut r = RECT::default();
    win::ask(h, LB_GETITEMRECT, i, &raw mut r as isize).filter(|r| *r != -1)?;
    let mut p = POINT { x: r.left + (r.right - r.left).min(40) / 2, y: (r.top + r.bottom) / 2 };
    unsafe { ClientToScreen(h, &mut p) }.as_bool().then_some((p.x, p.y))
}

/// The order in which such a date or time is written on this computer: 'd', 'M', 'y', 'h', 'm', 's', 't'. The name of the day is not a part.
fn order_of(pattern: &str) -> Vec<char> {
    let (mut v, mut quoted, mut last, mut many) = (Vec::new(), false, ' ', 0);
    for c in pattern.chars().chain([' ']) {
        if c == '\'' { quoted = !quoted; }
        if c == last && !quoted { many += 1; continue; }
        if "dMyhHmst".contains(last) && !(last == 'd' && many > 2) { v.push(if last == 'H' { 'h' } else { last }); }
        (last, many) = (if quoted { ' ' } else { c }, 1);
    }
    v
}
/// The date field of older programs, and of those made with Windows Forms.
struct OldDate { h: HWND, order: Vec<char>, twelve: bool }
impl OldDate {
    fn of(h: HWND) -> Option<OldDate> {
        if !win::class(h).to_lowercase().contains("sysdatetimepick32") { return None; }
        let st = win::style(h).0;
        let what = if st & 0x1F == DTS_TIMEFORMAT { LOCALE_STIMEFORMAT } else if st & 0x1F == DTS_LONGDATEFORMAT { LOCALE_SLONGDATE } else { LOCALE_SSHORTDATE };
        let mut b = [0u16; 90];
        if unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut b)) } == 0 { return None; }
        let p = wf_base::text::from_wide(&b);
        Some(OldDate { h, order: order_of(&p), twelve: p.contains('h') })
    }
    fn text(&self) -> String { let mut b = [0u16; 128]; win::ask(self.h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize); wf_base::text::from_wide(&b) }
    /// What is typed for each part. None when something is missing.
    fn plan(&self, v: &str) -> Option<Vec<String>> {
        let day: String = v.split([' ', 'T']).filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
        let (date, time) = (date_in(&day), time_in(v));
        self.order.iter().map(|c| Some(match c { 'd' => date?.2.to_string(), 'M' => date?.1.to_string(), 'y' => date?.0.to_string(), 'h' if self.twelve => { let h = time?.0 % 12; if h == 0 { 12 } else { h }.to_string() } 'h' => time?.0.to_string(), 'm' => time?.1.to_string(), 's' => time?.2.to_string(), _ => if time?.0 >= 12 { "p".into() } else { "a".into() } })).collect()
    }
    /// Its numbers are those that were meant, as far as it shows them as numbers.
    fn shows(&self, plan: &[String]) -> bool {
        let is: Vec<u32> = self.text().split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        let want: Vec<u32> = plan.iter().filter_map(|p| p.parse().ok()).collect();
        let same = |a: &u32, b: &u32| a == b || *b > 1000 && *a == b % 100;
        if is.len() == want.len() { is.iter().zip(&want).all(|(a, b)| same(a, b)) } else { is.len() + 1 == want.len() && is.iter().all(|a| want.iter().any(|b| same(a, b))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::tests::{control, scene};
    #[test]
    fn numbers_as_people_write_them() {
        for (t, most, n) in [("12,5", 100.0, Some(12.5)), ("12.5 %", 100.0, Some(12.5)), ("80 %", 100.0, Some(80.0)), ("1,000", 5000.0, Some(1000.0)), ("1,000", 10.0, Some(1.0)), ("1\u{a0}000", 5000.0, Some(1000.0)), ("1.234,5", 5000.0, Some(1234.5)), ("1,234.5", 5000.0, Some(1234.5)), ("-3", 5.0, Some(-3.0)), ("ten", 100.0, None), ("", 1.0, None), ("5 px", 9.0, None), ("1,234,567", 1e7, Some(1234567.0))] { assert_eq!(number_in(t, most), n, "{t}"); }
        assert_eq!([number_text(12.0), number_text(12.5), number_text(0.1 + 0.2)], ["12", "12.5", "0.3"]);
    }
    #[test]
    fn a_slider_is_walked_whichever_way_its_keys_go() {
        for (from, want, is_turned, step) in [(0.0, 40.0, false, 1.0), (0.0, 40.0, true, 1.0), (100.0, 40.0, true, 1.0), (50.0, 40.0, true, 5.0), (50.0, 90.0, false, 5.0), (0.0, 100.0, true, 5.0), (100.0, 0.0, false, 5.0)] {
            let (at, pressed) = (std::cell::Cell::<f64>::new(from), std::cell::Cell::new(0));
            let press = |k: &str, n: u32| { for _ in 0..n { at.set((at.get() + if (k == "right") != is_turned { step } else { -step }).clamp(0.0, 100.0)); } pressed.set(pressed.get() + n); Ok(()) };
            assert_eq!(by_steps(want, &|| Some(at.get()), &press, &Stop::new()).ok(), Some(Some(want)), "{from} to {want}, turned {is_turned}");
            let least = ((want - from) / step).abs() as u32;
            assert!(pressed.get() <= least + 2, "{from} to {want}, turned {is_turned}: {} keys", pressed.get());
        }
        // One that takes no keys is left as it is after two.
        let pressed = std::cell::Cell::new(0);
        assert_eq!((by_steps(5.0, &|| Some(1.0), &|_, n| { pressed.set(pressed.get() + n); Ok(()) }, &Stop::new()).ok(), pressed.get()), (Some(Some(1.0)), 2));
    }
    #[test]
    fn a_label_is_read_on_from() {
        let (label, right, left, under) = (Rect::new(400, 100, 60, 20), Rect::new(470, 98, 100, 24), Rect::new(280, 98, 110, 24), Rect::new(380, 124, 100, 24));
        assert_eq!([from_label(label, right, false), from_label(label, left, false), from_label(label, under, false)], [Some(10), None, Some(304)]);
        assert_eq!([from_label(label, right, true), from_label(label, left, true), from_label(label, under, true)], [None, Some(10), Some(304)]);
        assert_eq!([reads_from_right("\u{5e9}\u{5dd}"), reads_from_right("\u{627}\u{644}\u{627}\u{633}\u{645}:"), reads_from_right("Name"), reads_from_right("\u{41f}\u{443}\u{442}\u{44c}")], [true, true, false, false]);
    }
    #[test]
    fn a_choice_by_its_name() {
        let all: Vec<String> = ["Sweden (+46)", "Switzerland (+41)", "Small", "Small caps"].iter().map(|s| s.to_string()).collect();
        assert_eq!((choice(&all, "sweden"), choice(&all, "small"), choice(&all, "S"), choice(&all, "none")), (Ok(0), Ok(2), Err(vec![]), Err(vec![])));
        assert_eq!(choice(&["Red wine".into(), "Red car".into()], "red"), Err(vec![0, 1]));
    }
    #[test]
    fn dates_that_cannot_be_mistaken() {
        assert_eq!([date_in("2026-12-24"), date_in("24.12.2026"), date_in("12/24/2026"), date_in("05/06/2026"), date_in("2026-02-30"), date_in("tomorrow")], [Some((2026, 12, 24)), Some((2026, 12, 24)), Some((2026, 12, 24)), None, None, None]);
        assert_eq!([date_in("2028-02-29"), date_in("2026-02-29")], [Some((2028, 2, 29)), None]);
        assert_eq!([date_in("12/24/2026 12:00:00 AM"), date_in("2026-12-24 00:00:00"), date_in("5/6/2026 12:00:00 AM")], [Some((2026, 12, 24)), Some((2026, 12, 24)), None]);
        let may = (2026, 5, 6);
        assert_eq!([is_day("5/6/2026 12:00:00 AM", may, true), is_day("5/6/2026", may, false), is_day("06/05/2026", may, false), is_day("2026-05-06", may, true), is_day("", may, true), is_day("5/6/26", may, true)], [true, false, true, true, false, false]);
    }
    #[test]
    fn the_parts_of_dates_and_times() {
        assert_eq!([time_in("10:30"), time_in("10:30 PM"), time_in("12:05 am"), time_in("2026-12-24T22:15:09"), time_in("25:00"), time_in("noon")], [Some((10, 30, 0)), Some((22, 30, 0)), Some((0, 5, 0)), Some((22, 15, 9)), None, None]);
        let (m, d, y, h12, h24, min, ap) = ((1.0, 12.0), (1.0, 31.0), (1.0, 275760.0), (1.0, 12.0), (0.0, 23.0), (0.0, 59.0), (1.0, 2.0));
        let all = |v: Vec<Option<f64>>| v.into_iter().collect::<Option<Vec<f64>>>();
        assert_eq!(all(plan(&[m, d, y], "2026-12-24")), Some(vec![12.0, 24.0, 2026.0]));
        assert_eq!(all(plan(&[y, m, d, h24, min], "2026-12-24 22:15")), Some(vec![2026.0, 12.0, 24.0, 22.0, 15.0]));
        assert_eq!(all(plan(&[m, d, y, h12, min, ap], "2026-12-24T22:15")), Some(vec![12.0, 24.0, 2026.0, 10.0, 15.0, 2.0]));
        assert_eq!(all(plan(&[h12, min, ap], "0:05")), Some(vec![12.0, 5.0, 1.0]));
        assert_eq!(all(plan(&[m, y], "2026-11")), Some(vec![11.0, 2026.0]));
        assert_eq!((all(plan(&[(1.0, 53.0), y], "2026-W52")), all(plan(&[(1.0, 53.0), y], "2026-W54"))), (Some(vec![52.0, 2026.0]), None));
        assert_eq!((plan(&[d, h24], "10:30"), plan(&[h24, min], "2026-12-24"), plan(&[m, d, y], "05/06/2026")), (vec![None, Some(10.0)], vec![None, None], vec![None, None, None]));
        assert_eq!([order_of("M/d/yyyy"), order_of("yyyy-MM-dd"), order_of("dddd, MMMM d, yyyy"), order_of("h:mm:ss tt"), order_of("dddd 'den' d MMMM yyyy")], [vec!['M', 'd', 'y'], vec!['y', 'M', 'd'], vec!['M', 'd', 'y'], vec!['h', 'm', 's', 't'], vec!['d', 'M', 'y']]);
    }
    #[test]
    fn on_and_off_in_a_few_languages() { assert_eq!([is_on("On"), is_on("nej"), is_on("ja"), is_on("maybe")], [Some(true), Some(false), Some(true), None]); }
    #[test]
    fn the_lines_of_a_list_that_has_come_up() {
        let mut combo = control(Kind::Combo, "Colour", (0, 0, 100, 20), None);
        combo.n = 1;
        let mut s = scene(vec![control(Kind::ListItem, "Red", (0, 20, 100, 20), None), control(Kind::ListItem, "Mail", (0, 300, 100, 20), None), combo.clone()]);
        for (i, c) in s.controls.iter_mut().enumerate() { c.n = [8, 9, 1][i]; }
        s.controls[0].window = combo.window + 5;
        assert_eq!(lines_of(&s, &combo, None), [0]);
        s.controls[0].window = combo.window;
        let mut before = s.clone();
        before.controls.remove(0);
        assert_eq!(lines_of(&s, &combo, Some(&before)), [0], "what was there before does not belong to it");
        // A list further down has been scrolled meanwhile.
        let numbered = |v: Vec<Control>, n: &[u32]| { let mut s = scene(v); for (c, n) in s.controls.iter_mut().zip(n) { c.n = *n; } s };
        let far = control(Kind::List, "Mails", (0, 300, 100, 200), None);
        let now = numbered(vec![far.clone(), control(Kind::ListItem, "Mail 40", (0, 320, 100, 20), Some(0)), combo.clone()], &[7, 12, 1]);
        assert!(lines_of(&now, &combo, Some(&numbered(vec![far, combo.clone()], &[7, 1]))).is_empty(), "the lines of another list");
    }
}
