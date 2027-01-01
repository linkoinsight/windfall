//! Where the pointer itself is the point: resting on something, the wheel, dragging, drawing.
use crate::find::{self, stopped};
use crate::input::{Real, pointer, trouble};
use crate::press::{CALM, MOST, called, done, seen_by, shows, told, without_place};
use crate::tell::{self, Order};
use crate::win::{self, hwnd};
use crate::{Button, Done, Found, Hands, Look, Seen, Snag, Trouble, Way, desk, pick};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::cut;
use wf_eyes::{Change, Element, Rect, Window};

impl Hands {
    pub(crate) fn hover_over(&self, f: &Found, stop: &Stop) -> Result<Done, Trouble> {
        self.may_still(f, stop)?;
        let (hand, at) = self.hand_at(f, f.control.as_ref(), None, stop)?;
        let watch = self.i.eyes.watch(Some(f.window.id));
        // A page wants to see it come: from beside it, not out of nowhere.
        hand.move_to(at.0 - 3, at.1 - 2)?;
        hand.rest(12)?;
        hand.move_to(at.0, at.1)?;
        let ch = watch.settle(Duration::from_millis(60), Duration::from_millis(900), stop);
        if stop.is_set() { return Err(stopped()); }
        let t = told(&ch);
        Ok(done(if pointer() == Some(at) { Seen::Yes } else { Seen::Unknown }, format!("the pointer is on {}{}", called(f), if t.is_empty() { String::new() } else { format!(": {t}") }), ch))
    }

    pub(crate) fn scroll_at(&self, at: Option<&Found>, way: Way, notches: f64, stop: &Stop) -> Result<Done, Trouble> {
        if !notches.is_finite() || !(0.0..=1000.0).contains(&notches) { return Err(trouble(Snag::WrongUse, "scroll by 1 to 1000 notches")); }
        let notches = if notches == 0.0 { 3.0 } else { notches };
        let w = match at { Some(f) => f.window.clone(), None => self.window_of(&Look::default())? };
        match at { Some(f) => self.may_still(f, stop)?, None => self.may_still(&Found { control: None, window: w.clone(), at: w.rect.middle(), around: String::new() }, stop)? }
        let holder = self.holder(at, &w, stop);
        let what = match way { Way::Up => "up", Way::Down => "down", Way::Left => "left", Way::Right => "right", Way::Start => "to the beginning", Way::End => "to the end" };
        let watch = self.i.eyes.watch(Some(w.id));
        // Told directly nobody's pointer moves, and how far it came can be read.
        if let Some((e, _)) = &holder && matches!(way, Way::Up | Way::Down | Way::Start | Way::End) && let Some((from, seen)) = tell::scrolled(e, stop) {
            let to = goal(way, notches, from, seen);
            if (to - from).abs() < 0.001 { return Ok(done(Seen::Nothing, format!("it is at {} already", if to < 50.0 { "the beginning" } else { "the end" }), Change::default())); }
            if tell::tell(e, Order::ScrollTo(-1.0, to), stop).is_ok() && let Some(now) = stop.until(Duration::from_millis(500), || tell::scrolled(e, stop).map(|n| n.0).filter(|n| (n - from).abs() > 0.001)) {
                let ch = watch.settle(CALM, Duration::from_millis(400), stop);
                let now = tell::scrolled(e, stop).map_or(now, |n| n.0);
                return Ok(done(Seen::Yes, format!("scrolled {what}: {now:.0} % of the way down{}", if now >= 99.5 { ", the end" } else { "" }), ch));
            }
            if stop.is_set() { return Err(stopped()); }
        }
        // The wheel turns over whatever lies under the pointer.
        let over = |at: (i32, i32)| Found { control: None, window: w.clone(), at, around: String::new() };
        let place = match (at, &holder) {
            (Some(f), _) if f.control.is_none() => f.clone(),
            (_, Some((_, r))) if !r.both(&w.rect).is_empty() => over(r.both(&w.rect).middle()),
            (Some(f), _) if f.control.as_ref().is_some_and(|c| c.rect.is_empty()) => return Err(without_place(&called(f))),
            (Some(f), _) => over(f.at), _ => over(w.rect.middle()),
        };
        let from = pointer();
        let (hand, p) = self.hand_at(&place, None, None, stop)?;
        hand.move_to(p.0, p.1)?;
        hand.wheel(way, if matches!(way, Way::Start | Way::End) { 400.0 } else { notches })?;
        let ch = watch.settle(CALM, Duration::from_millis(800), stop);
        if let Some((x, y)) = from && pointer() == Some(p) && hand.go_on().is_ok() { let _ = hand.move_to(x, y); }
        if stop.is_set() { return Err(stopped()); }
        let seen = if shows(&ch, None) { Seen::Yes } else { Seen::Unknown };
        Ok(done(seen, format!("turned the wheel {what}{}", if seen == Seen::Yes { ", and the window moved" } else { "; whether it moved was not seen" }), ch))
    }
    /// What is scrolled: what was found or lies around it, else the largest one in the window that can be.
    /// It is asked of the things themselves: a reading leaves out the boxes that only hold others, and does not say which of the rest can be moved.
    fn holder(&self, at: Option<&Found>, w: &Window, stop: &Stop) -> Option<(Element, Rect)> {
        let own = |x: i32, y: i32| self.at_point(x, y, stop).filter(|c| win::root(hwnd(c.window)) == win::root(hwnd(w.id)))?.element;
        if let Some(f) = at { return tell::scroller_of(&match &f.control { Some(c) => c.element.clone(), None => own(f.at.0, f.at.1) }?, stop); }
        let size = |r: &Rect| r.w as i64 * r.h as i64;
        let (x, y) = w.rect.middle();
        let middle = own(x, y).and_then(|e| tell::scroller_of(&e, stop));
        // What fills most of the window is the largest there is.
        if middle.as_ref().is_some_and(|m| size(&m.1) * 2 > size(&w.rect)) { return middle; }
        let s = self.scene(w, stop).ok()?;
        let mut v: Vec<_> = s.controls.iter().filter(|c| pick::may_scroll(c) && !c.state.is_out_of_sight).filter_map(|c| Some((c.element.clone()?, c.rect))).collect();
        v.sort_by_key(|c| -size(&c.1));
        v.into_iter().take(4).filter(|(e, _)| tell::scrolled(e, stop).is_some()).chain(middle).max_by_key(|c| size(&c.1))
    }

    pub(crate) fn drag_to(&self, a: &Found, b: &Found, stop: &Stop) -> Result<Done, Trouble> {
        self.may_still(a, stop)?;
        self.may_still(b, stop)?;
        let from = self.lay_open(a, a.control.as_ref(), None, stop)?;
        // As it stands now that the other window has come forward.
        let to = self.place_in(b, b.control.as_ref(), None, stop)?;
        // Both have to be seen at once: the place it goes to may be in another window beside it.
        let side = |t: Trouble| if t.kind == Snag::Covered { trouble(Snag::Covered, format!("the place to drop it, in '{}': {}. Place the two windows side by side first", cut(&b.window.title, 60), t.why)) } else { t };
        self.is_clear(b, b.control.as_ref(), to).map_err(side)?;
        let watch = self.i.eyes.watch(Some(b.window.id));
        self.stroke(&[from, to], 25, &|| { self.is_clear(a, a.control.as_ref(), from)?; self.is_clear(b, b.control.as_ref(), to).map_err(side) }, stop)?;
        let ch = watch.settle(CALM, MOST, stop);
        let t = told(&ch);
        Ok(done(seen_by(&ch, None), format!("dragged {} to {}{}", called(a), called(b), if t.is_empty() { ", and nothing was seen to come of it".into() } else { format!(": {t}") }), ch))
    }
    pub(crate) fn draw_through(&self, places: &[(i32, i32)], stop: &Stop) -> Result<Done, Trouble> {
        let [first, _, ..] = places else { return Err(trouble(Snag::WrongUse, "a line needs two places or more")) };
        if places.len() > 5000 { return Err(trouble(Snag::WrongUse, "at most 5000 places in one stroke")); }
        let w = win::at(first.0, first.1).and_then(|h| self.i.eyes.window(win::id_of(h))).ok_or_else(|| trouble(Snag::NotThere, "there is no window where the line begins"))?;
        find::may_touch(&w)?;
        if places.iter().any(|p| !w.rect.has(p.0, p.1)) { return Err(trouble(Snag::OutOfReach, format!("the line leaves '{}', which goes from {}, {} to {}, {}", cut(&w.title, 60), w.rect.x, w.rect.y, w.rect.right(), w.rect.bottom()))); }
        desk::forward(hwnd(w.id), &self.i.guard, stop)?;
        let watch = self.i.eyes.watch(Some(w.id));
        // Who gets the first of it gets all of it.
        let f = Found { control: None, window: w.clone(), at: *first, around: String::new() };
        self.stroke(places, 0, &|| self.is_clear(&f, None, *first), stop)?;
        let ch = watch.settle(CALM, Duration::from_millis(500), stop);
        // The picture tells, not the controls: a place where one draws says nothing of itself.
        Ok(done(if ch.picture > 0.0 { Seen::Yes } else { Seen::Unknown }, format!("drew through {} places in '{}'", places.len(), cut(&w.title, 60)), ch))
    }
    /// Down at the first place, through all of them, up at the last. `hold` is how long it is held at both ends, for a drag to be taken as one.
    /// `may` is asked when the turn has come: something may lie there by then.
    fn stroke(&self, places: &[(i32, i32)], hold: u64, may: &dyn Fn() -> Result<(), Trouble>, stop: &Stop) -> Result<(), Trouble> {
        let (Some(first), Some(last)) = (places.first(), places.last()) else { return Ok(()) };
        let from = pointer();
        let mut hand = Real::take(&self.i.guard, stop)?;
        may()?;
        hand.move_to(first.0, first.1)?;
        hand.rest(8)?;
        hand.button_down(Button::Left)?;
        hand.rest(hold.max(8))?;
        // Small steps, as a hand makes: a program that hears only of the ends draws a straight line, or takes it for no drag.
        let began = Instant::now();
        for p in places.windows(2) {
            let [a, b] = p else { continue };
            let far = ((b.0 as f64 - a.0 as f64).powi(2) + (b.1 as f64 - a.1 as f64).powi(2)).sqrt();
            let steps = if hold > 0 { (far / 40.0).ceil().clamp(6.0, 30.0) } else { (far / 12.0).ceil().clamp(1.0, 200.0) } as i64;
            for i in 1..=steps {
                let part = |a: i32, b: i32| (a as i64 + (b as i64 - a as i64) * i / steps) as i32;
                hand.move_to(part(a.0, b.0), part(a.1, b.1))?;
                hand.rest(if hold > 0 { 6 } else if began.elapsed() > Duration::from_secs(20) { 0 } else { 2 })?;
            }
        }
        hand.rest(hold.max(8))?;
        hand.let_go();
        if hold == 0 && let Some((x, y)) = from && pointer() == Some(*last) && hand.go_on().is_ok() { let _ = hand.move_to(x, y); }
        Ok(())
    }
}

/// How far down it is to be, in percent. Three notches are about a third of what is seen.
fn goal(way: Way, notches: f64, from: f64, seen: f64) -> f64 {
    let step = notches / 9.0 * seen * 100.0 / (100.0 - seen).max(1.0);
    match way { Way::Start => 0.0, Way::End => 100.0, Way::Up => (from - step).max(0.0), _ => (from + step).min(100.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_at_a_time_and_never_past_the_end() {
        // A tenth is seen: nine notches are one page, a ninth of the way.
        assert!((goal(Way::Down, 9.0, 0.0, 10.0) - 11.11).abs() < 0.01);
        assert_eq!((goal(Way::Down, 900.0, 0.0, 10.0), goal(Way::Up, 3.0, 1.0, 50.0), goal(Way::End, 1.0, 5.0, 5.0), goal(Way::Start, 1.0, 5.0, 5.0)), (100.0, 0.0, 100.0, 0.0));
    }
}
