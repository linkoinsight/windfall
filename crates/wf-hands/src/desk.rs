//! Windows as a person moves them about: one brought forward, placed, closed.
use crate::guard::{Guard, MARK, is_hidden};
use crate::input::trouble;
use crate::win::*;
use crate::{Place, Seen, Snag, Trouble};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::{Rect, Size};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What came of it, before it is told with everything else that changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Did { pub seen: Seen, pub what: String }
fn did(seen: Seen, what: impl Into<String>) -> Did { Did { seen, what: what.into() } }

pub fn there(h: HWND) -> Result<(), Trouble> {
    if !is_there(h) { return Err(trouble(Snag::NotThere, "that window is no longer there: look at which windows are open")); }
    Ok(())
}
/// Its title, or what kind of window it is when it has none.
pub fn called(h: HWND) -> String { let t = title(h); if t.is_empty() { class(h) } else { t } }
/// The question a window has put, which has to be answered before anything else in it.
pub fn question(h: HWND) -> Option<HWND> {
    if is_enabled(h) { return None; }
    unsafe { GetWindow(h, GW_ENABLEDPOPUP) }.ok().and_then(some).filter(|q| *q != h && is_visible(*q) && is_enabled(*q))
}

/// A dialog of the same window that lies over it, in front, and leaves the window itself usable: a "Find", or a question of a program that does
/// not do as Windows does.
pub fn over(h: HWND) -> Option<HWND> { front().filter(|f| *f != h && chief(*f) == h && is_visible(*f) && has_caption(*f)) }

/// Windows lets only a program that got the last input put a window in front. This is an input that does nothing.
fn earn(guard: &Guard) {
    let nothing = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwExtraInfo: MARK, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } };
    unsafe { SendInput(&[nothing], size_of::<INPUT>() as i32) };
    guard.sent();
}
/// While one that runs as administrator is in front, nothing we send counts as the last input, and Windows lets nobody else come before it. What is
/// put away on the taskbar and comes back is in front all the same (measured, with the Task Manager in front). Only this one window moves, and it
/// stands where it stood.
pub fn come_back(h: HWND, stop: &Stop) -> bool {
    // A dialog cannot be put away.
    if style(h).0 & WS_MINIMIZEBOX.0 == 0 { return false; }
    let stood = outer(h);
    let _ = unsafe { ShowWindowAsync(h, SW_SHOWMINNOACTIVE) };
    let is = stop.until(Duration::from_millis(400), || (size(h) == Size::Minimised).then_some(())).is_some();
    // One as large as the screen that has not been put away would lose its size by this. When it was only slow it must not stay away either.
    if !is {
        let id = id_of(h);
        let _ = std::thread::Builder::new().name("hands-back".into()).spawn(move || if Stop::new().until(Duration::from_secs(3), || (size(hwnd(id)) == Size::Minimised).then_some(())).is_some() { let _ = unsafe { ShowWindowAsync(hwnd(id), SW_RESTORE) }; });
        return false;
    }
    let _ = unsafe { ShowWindowAsync(h, SW_RESTORE) };
    // It is in front before it has its size and place again, and whoever reads it meanwhile finds a strip of 146 by 28 far off the screen.
    stop.until(Duration::from_millis(400), || (size(h) != Size::Minimised && outer(h) == stood).then_some(()));
    true
}
/// So that a program we start may put its own window in front.
pub fn let_come(guard: &Guard) { if !is_hidden() { earn(guard); let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) }; } }

pub fn is_in_front(h: HWND) -> bool { front().is_some_and(|f| f == h || chief(f) == h) && size(h) != Size::Minimised }
pub fn forward(h: HWND, guard: &Guard, stop: &Stop) -> Result<Did, Trouble> {
    there(h)?;
    let h = root(h);
    let (name, asked) = (title(h), question(h));
    let to = asked.unwrap_or(h);
    if is_hidden() {
        // Nothing is in front on a desktop nobody looks at. The topmost is the nearest to it.
        unsafe { SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) }.map_err(|_| trouble(Snag::Failed, format!("'{name}' could not be put on top")))?;
        return Ok(did(Seen::Yes, format!("'{name}' is on top")));
    }
    let told = |did_what: &str| match asked { Some(q) => format!("'{name}' {did_what}, with its question '{}', which has to be answered first", title(q)), None => format!("'{name}' {did_what}") };
    if front() == Some(to) && size(h) != Size::Minimised { return Ok(did(Seen::Yes, told("is in front"))); }
    if unsafe { IsHungAppWindow(h) }.as_bool() { return Err(trouble(Snag::Stuck, format!("'{name}' is not answering just now. That often passes: wait and look again. Do not close it unasked"))); }
    if size(h) == Size::Minimised { let _ = unsafe { ShowWindowAsync(h, SW_RESTORE) }; }
    // Its own dialog in front counts only when it stays there: some hand it on to that.
    let is_front = |by: u64| { let from = Instant::now(); stop.until(Duration::from_millis(by), || (front() == Some(to) && size(to) != Size::Minimised || from.elapsed() > Duration::from_millis(120) && is_in_front(h)).then_some(())).is_some() };
    let mut refused = 0;
    for way in 0..4 {
        if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped")); }
        // The second is what Alt+Tab does. The third is for one that was still coming up. The last is for when Windows said no each time.
        let most = match way {
            1 => { earn(guard); unsafe { SwitchToThisWindow(to, true) }; if refused > 0 { 100 } else { 400 } }
            3 => {
                if refused < 2 || !come_back(chief(to), stop) { break; }
                // It comes itself a moment after the question it has put, and that is to be in front.
                if stop.until(Duration::from_millis(500), || is_in_front(chief(to)).then_some(())).is_some() && to != chief(to) {
                    let mut stays = 0;
                    for _ in 0..15 {
                        if stays == 3 || !stop.rest(Duration::from_millis(20)) { break; }
                        if front() == Some(to) { stays += 1; } else { stays = 0; earn(guard); let _ = unsafe { SetForegroundWindow(to) }; }
                    }
                }
                250
            }
            _ => { earn(guard); if unsafe { SetForegroundWindow(to) }.as_bool() { if way == 0 { 250 } else { 400 } } else { refused += 1; 40 } }
        };
        let is = is_front(most);
        crate::trace(&format!("forward: way {way}, in front {is}"));
        if is {
            // It is told that it is in front by a message. What we send it next must come after that.
            answers(to, Duration::from_millis(150));
            return Ok(did(Seen::Yes, told("is in front now")));
        }
        there(h)?;
    }
    let in_the_way = front().map_or_else(String::new, |f| format!(": '{}' stays in front", called(f)));
    Err(trouble(Snag::OutOfReach, format!("Windows did not let '{name}' come to the front{in_the_way}")))
}

/// Where it is to be on its screen. `now` is what is seen of it.
pub fn spot(p: Place, on: Rect, now: Rect) -> Rect {
    let (w, h) = (on.w / 2, on.h / 2);
    match p {
        Place::Left => Rect::new(on.x, on.y, w, on.h), Place::Right => Rect::new(on.x + w, on.y, on.w - w, on.h), Place::Top => Rect::new(on.x, on.y, on.w, h), Place::Bottom => Rect::new(on.x, on.y + h, on.w, on.h - h),
        Place::TopLeft => Rect::new(on.x, on.y, w, h), Place::TopRight => Rect::new(on.x + w, on.y, on.w - w, h), Place::BottomLeft => Rect::new(on.x, on.y + h, w, on.h - h), Place::BottomRight => Rect::new(on.x + w, on.y + h, on.w - w, on.h - h),
        Place::Middle => { let (w, h) = (now.w.min(on.w), now.h.min(on.h)); Rect::new(on.x + (on.w - w) / 2, on.y + (on.h - h) / 2, w, h) }
        Place::At(r) => r, Place::Max | Place::NextScreen => on, Place::Min | Place::Usual => now,
    }
}
/// The same part of another screen.
fn moved(now: Rect, from: Rect, to: Rect) -> Rect {
    let part = |p: i32, of: i32, all: i32, new: i32| ((p - of) as i64 * new as i64 / all.max(1) as i64) as i32;
    let (w, h) = (now.w.min(to.w), now.h.min(to.h));
    Rect::new((to.x + part(now.x, from.x, from.w, to.w)).clamp(to.x, to.x + to.w - w), (to.y + part(now.y, from.y, from.h, to.h)).clamp(to.y, to.y + to.h - h), w, h)
}
fn is_near(a: Rect, b: Rect, by: i32) -> bool { (a.x - b.x).abs() <= by && (a.y - b.y).abs() <= by && (a.w - b.w).abs() <= by && (a.h - b.h).abs() <= by }

fn show(h: HWND, how: SHOW_WINDOW_CMD, want: Size, stop: &Stop) -> bool {
    if size(h) == want { return true; }
    let _ = unsafe { ShowWindowAsync(h, how) };
    stop.until(Duration::from_millis(1200), || (size(h) == want).then_some(())).is_some()
}
/// What is seen of it goes there. Its unseen border is another on every screen, so it is measured again after it has moved.
fn go(h: HWND, to: Rect, stop: &Stop) -> Result<Rect, Trouble> {
    // Longer the last time: a busy program moves when it comes to it.
    for wait in [250, 250, 1500] {
        let (o, s) = (outer(h), seen(h));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        unsafe { SetWindowPos(h, None, to.x - (s.x - o.x), to.y - (s.y - o.y), to.w + (o.w - s.w), to.h + (o.h - s.h), flags) }
            .map_err(|e| if WIN32_ERROR::from_error(&e) == Some(ERROR_ACCESS_DENIED) { trouble(Snag::OutOfReach, format!("'{}' runs as administrator, so only the person can move it", title(h))) } else { trouble(Snag::Failed, format!("Windows would not move it: {}", e.message())) })?;
        if stop.until(Duration::from_millis(wait), || is_near(seen(h), to, 1).then_some(())).is_some() { return Ok(to); }
        // A size of its own, and it has moved: asking longer changes nothing.
        if wait < 1500 && answers(h, Duration::from_millis(50)) && seen(h) != s { break; }
        if stop.is_set() { break; }
    }
    Ok(seen(h))
}

pub fn place(h: HWND, p: Place, stop: &Stop) -> Result<Did, Trouble> {
    there(h)?;
    let h = root(h);
    let name = title(h);
    if unsafe { IsHungAppWindow(h) }.as_bool() { return Err(trouble(Snag::Stuck, format!("'{name}' is not answering just now, so it cannot be moved. Wait and try again"))); }
    let on = screen_of(h).ok_or_else(|| trouble(Snag::Failed, "Windows tells of no screen"))?;
    let was = size(h);
    let shown = |ok: bool, to: &str| if ok { Ok(did(Seen::Yes, format!("'{name}' {to}"))) } else if stop.is_set() { Err(trouble(Snag::Stopped, "stopped")) } else { Ok(did(Seen::Nothing, format!("'{name}' was told, and did not do it"))) };
    let sized = |s: Size, how: SHOW_WINDOW_CMD| show(h, how, s, stop);
    match p {
        Place::Max if style(h).0 & WS_MAXIMIZEBOX.0 == 0 => return Err(trouble(Snag::Refused, format!("'{name}' cannot fill the screen: its size is fixed"))),
        Place::Max => return shown(sized(Size::Maximised, SW_MAXIMIZE), "fills the screen"),
        Place::Min => return shown(sized(Size::Minimised, SW_MINIMIZE), "is put away on the taskbar"),
        Place::Usual => return shown(sized(Size::Usual, SW_RESTORE), "has its usual size"),
        _ => {}
    }
    let to = match p {
        Place::NextScreen => {
            let all = screens();
            if all.len() < 2 { return Err(trouble(Snag::WrongUse, "there is only one screen")); }
            let at = all.iter().position(|s| *s == on).unwrap_or(0);
            let next = all[(at + 1) % all.len()];
            let now = if was == Size::Usual { seen(h) } else { usual(h) };
            moved(now, on.free, next.free)
        }
        Place::At(r) if r.w < 1 || r.h < 1 || !screens().iter().any(|s| !s.free.both(&r).is_empty()) => return Err(trouble(Snag::WrongUse, format!("{}, {} with {} x {} is not on any screen", r.x, r.y, r.w, r.h))),
        p => spot(p, on.free, if was == Size::Usual { seen(h) } else { usual(h) }),
    };
    // One that fills the screen or is put away has no place until it is itself again.
    if !sized(Size::Usual, if was == Size::Minimised { SW_SHOWNOACTIVATE } else { SW_RESTORE }) { return shown(false, ""); }
    let before = seen(h);
    // One of a fixed size, or that cannot be so small or so large, stands at the edge it was sent to.
    let edge = |w: i32, h: i32| Rect::new(if matches!(p, Place::Right | Place::TopRight | Place::BottomRight) { to.right() - w } else { to.x }, if matches!(p, Place::Bottom | Place::BottomLeft | Place::BottomRight) { to.bottom() - h } else { to.y }, w, h);
    let mut at = go(h, if style(h).0 & WS_THICKFRAME.0 == 0 { edge(before.w, before.h) } else { to }, stop)?;
    if was == Size::Maximised && p == Place::NextScreen { return shown(sized(Size::Maximised, SW_MAXIMIZE), "fills the next screen"); }
    if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped")); }
    if !is_near(at, to, 2) && (at.w != to.w || at.h != to.h) {
        let edge = edge(at.w, at.h);
        if !is_near(at, edge, 2) { at = go(h, edge, stop)?; }
        if is_near(at, edge, 2) { return Ok(did(Seen::Yes, format!("'{name}' stands there, but {} x {} is the size it takes and not {} x {}", at.w, at.h, to.w, to.h))); }
    }
    if is_near(at, to, 2) { Ok(did(Seen::Yes, format!("'{name}' stands at {}, {} and is {} x {}", at.x, at.y, at.w, at.h))) } else if is_near(at, before, 2) { shown(false, "") } else { Ok(did(Seen::Unknown, format!("'{name}' moved, but stands at {}, {} and is {} x {}", at.x, at.y, at.w, at.h))) }
}
/// As it was before it was placed: `at` as GetWindowRect counts.
pub fn put_back(h: HWND, at: Rect, how: Size, stop: &Stop) -> Result<Did, Trouble> {
    there(h)?;
    let name = title(h);
    if usual(h) != at {
        show(h, if how == Size::Minimised || size(h) == Size::Minimised { SW_SHOWNOACTIVATE } else { SW_RESTORE }, Size::Usual, stop);
        let _ = unsafe { SetWindowPos(h, None, at.x, at.y, at.w, at.h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS) };
        stop.until(Duration::from_millis(500), || is_near(outer(h), at, 1).then_some(()));
    }
    show(h, match how { Size::Usual => SW_SHOWNOACTIVATE, Size::Maximised => SW_MAXIMIZE, Size::Minimised => SW_SHOWMINNOACTIVE }, how, stop);
    if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped")); }
    Ok(if size(h) == how && is_near(usual(h), at, 2) { did(Seen::Yes, format!("'{name}' stands where it stood before")) } else { did(Seen::Nothing, format!("'{name}' could not be put back where it stood")) })
}

/// It is gone, or has hidden itself as some do that go on working.
fn is_away(h: HWND) -> bool { !is_there(h) || !is_visible(h) || is_cloaked(h) }
/// `asks` says that something in it changed as if it had put a question, for those that ask inside their own window.
pub fn close(h: HWND, stop: &Stop, asks: &dyn Fn() -> bool) -> Result<Did, Trouble> {
    there(h)?;
    let h = root(h);
    let name = title(h);
    if let Some(q) = question(h).or_else(|| over(h)) { return Err(trouble(Snag::Covered, format!("'{name}' has put a question, '{}', which has to be answered before it can close", title(q)))); }
    if unsafe { IsHungAppWindow(h) }.as_bool() { return Err(trouble(Snag::Stuck, format!("'{name}' is not answering just now. Wait and look again: what is not saved in it would be lost if it were ended"))); }
    let others: Vec<HWND> = all();
    post(h, WM_SYSCOMMAND, SC_CLOSE as usize, 0)?;
    let asked = std::cell::Cell::new(None);
    let gone = stop.until(Duration::from_millis(4000), || {
        if is_away(h) { return Some(true); }
        // A question of its own, or one inside it.
        asked.set(question(h).or_else(|| all().into_iter().find(|w| !others.contains(w) && is_visible(*w) && has_caption(*w) && !is_cloaked(*w) && chief(*w) == h)));
        (asked.get().is_some() || asks()).then_some(false)
    });
    match gone {
        // Windows goes on calling it the one in front for a moment.
        Some(true) => { let _ = stop.until(Duration::from_millis(400), || (front() != Some(h)).then_some(())); Ok(did(Seen::Yes, format!("closed '{name}'"))) }
        None if stop.is_set() => Err(trouble(Snag::Stopped, "stopped")),
        _ => Ok(did(Seen::Nothing, match asked.get() { Some(q) => format!("'{name}' is still open: it asks something first, in '{}'. Read it and answer, or ask the person", title(q)), None => format!("'{name}' is still open. It may be asking whether to save: look at it") })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_cover_the_screen_and_no_more() {
        let on = Rect::new(-1921, 40, 1921, 1041);
        let now = Rect::new(10, 10, 700, 500);
        let area = |p: &[Place]| p.iter().map(|p| { let r = spot(*p, on, now); assert_eq!(r.both(&on), r, "{p:?}"); r.w as i64 * r.h as i64 }).sum::<i64>();
        let all = on.w as i64 * on.h as i64;
        assert_eq!(area(&[Place::Left, Place::Right]), all);
        assert_eq!(area(&[Place::Top, Place::Bottom]), all);
        assert_eq!(area(&[Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight]), all);
        assert_eq!(spot(Place::Middle, on, now), Rect::new(-1311, 310, 700, 500));
        assert_eq!(spot(Place::Middle, on, Rect::new(0, 0, 5000, 5000)), on);
    }
    #[test]
    fn the_same_part_of_the_next_screen() {
        let (a, b) = (Rect::new(0, 0, 1920, 1040), Rect::new(1920, 100, 2560, 1400));
        assert_eq!(moved(Rect::new(960, 0, 960, 1040), a, b), Rect::new(3200, 100, 960, 1040));
        // Never over the edge.
        assert_eq!(moved(Rect::new(1900, 1000, 400, 300), a, b), Rect::new(4080, 1200, 400, 300));
        assert_eq!(moved(Rect::new(0, 0, 4000, 4000), b, a).w, 1920);
    }
}
