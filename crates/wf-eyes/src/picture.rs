//! A picture of a window, of a part of the screen, or of all of it, in which nothing can be seen that nobody may see.
use crate::ask::{Answer, lock};
use crate::canvas::{Canvas, drawn, rest_of};
use crate::gather::{Basket, Limits};
use crate::{Blind, Control, Eyes, Format, Part, Picture, Rect, Scene, Shot, Size, WinId, read, win};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Graphics::Gdi::{BitBlt, CAPTUREBLT, SRCCOPY};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Of all screens together. The first one begins at 0,0, so a place on another can be less than that.
pub(crate) fn screens() -> Rect { unsafe { Rect::new(GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) } }

/// What is on the screen there, with whatever lies on top.
fn of_screen(r: Rect) -> Option<Canvas> { drawn(r.w.max(0) as u32, r.h.max(0) as u32, |to, screen| unsafe { BitBlt(to, 0, 0, r.w, r.h, Some(screen), r.x, r.y, SRCCOPY | CAPTUREBLT) }.is_ok()) }
/// The window draws itself for us. Its thread has to answer, so this is only done by one that may be left behind.
pub(crate) fn of_itself(window: WinId) -> Option<Canvas> {
    let h = win::hwnd(window);
    // One that counts in small pixels draws itself small.
    let (r, own) = win::both_sizes(h)?;
    // 2: also what the graphics card has drawn.
    let mut c = drawn(own.w as u32, own.h as u32, |to, _| unsafe { PrintWindow(h, to, PRINT_WINDOW_FLAGS(2)) }.as_bool())?;
    if (own.w, own.h) != (r.w, r.h) { c = c.sized(r.w as u32, r.h as u32); }
    let seen = win::rect(h);
    Some(c.cut(Rect::new(seen.x - r.x, seen.y - r.y, seen.w, seen.h)))
}

impl Eyes {
    /// Never one that shows what is private: that is black in it, or the picture is refused.
    pub fn picture(&self, of: Shot, stop: &Stop) -> Result<Picture, Blind> {
        let _p = win::Pixels::real();
        if let Some(s) = self.shut_out() { return Err(Blind::ShutOut(s)); }
        let from = Instant::now();
        let window = match of.of { Part::Front => Some(self.front().ok_or(Blind::Gone)?), Part::Window(id) => Some(self.window(id).ok_or(Blind::Gone)?), _ => None };
        if window.as_ref().is_some_and(|w| w.is_private) { return Err(Blind::Private); }
        if window.as_ref().is_some_and(|w| w.size == Size::Minimised) { return Err(Blind::Failed("the window is minimised".into())); }
        let on_screen = self.is_on_screen();
        // What must be black is asked for before the picture is taken and after it: something may have come up meanwhile.
        let (mut canvas, place) = match &window {
            Some(w) => {
                let secrets = self.secrets(w.id, stop)?;
                // Nothing but black, and not a word of why, is no picture.
                if secrets.contains(&w.rect) { return Err(Blind::Failed("it does not say yet what it shows, and that may be private: look again in a moment".into())); }
                let popups: Vec<WinId> = self.desk(|d| d.popups(win::hwnd(w.id)).into_iter().map(win::id_of).collect());
                let (mut c, place) = if !popups.is_empty() && w.is_front && on_screen {
                    // A menu over it belongs to what is seen of it.
                    let all = popups.iter().fold(w.rect, |r, p| around(r, win::rect(win::hwnd(*p)))).both(&screens());
                    let before = self.hidden_places();
                    let mut c = of_screen(all).ok_or_else(failed)?;
                    for r in before.into_iter().chain(self.hidden_places()) { c.black(Rect::new(r.x - all.x, r.y - all.y, r.w, r.h)); }
                    (c, all)
                } else { (self.of_window(w.id, on_screen, stop)?, w.rect) };
                if stop.is_set() { return Err(Blind::Stopped); }
                match self.window(w.id) { None => return Err(Blind::Gone), Some(n) if n.is_private => return Err(Blind::Private), Some(_) => {} }
                // A window can be filmed in another size than it has on the screen.
                let (fx, fy) = (c.w as f64 / place.w.max(1) as f64, c.h as f64 / place.h.max(1) as f64);
                for r in secrets { let (x, y) = (r.x - place.x, r.y - place.y); c.black(Rect::new((x as f64 * fx) as i32 - 1, (y as f64 * fy) as i32 - 1, (r.w as f64 * fx) as i32 + 3, (r.h as f64 * fy) as i32 + 3)); }
                (c, place)
            }
            None => {
                let place = if let Part::Rect(r) = of.of { r.both(&screens()) } else { screens() };
                if place.is_empty() { return Err(Blind::Failed("nothing is there".into())); }
                let front = self.front().filter(|f| !f.is_private).map(|f| f.id);
                // A page that turns out to be a private one is black from then on.
                // Nor is one shown of which nobody could say what stands on it: that is so when it turned out to be a private one in this very moment.
                let mut secrets = front.map(|f| self.secrets(f, stop).unwrap_or_else(|e| if matches!(e, Blind::Private) { self.window(f).map(|w| vec![w.rect]).unwrap_or_default() } else { Vec::new() })).unwrap_or_default();
                secrets.extend(self.secrets_beside(front, place, stop));
                let before = self.hidden_places();
                let mut c = if on_screen { of_screen(place).ok_or_else(failed)? } else { self.put_together(place, stop) };
                for r in before.into_iter().chain(self.hidden_places()).chain(secrets) { c.black(Rect::new(r.x - place.x, r.y - place.y, r.w, r.h)); }
                (c, place)
            }
        };
        if stop.is_set() { return Err(Blind::Stopped); }
        let taken = from.elapsed();
        if let Some(l) = of.longest { canvas = canvas.smaller(l); }
        if of.numbers {
            let last = lock(&self.inner.last).clone().filter(|s| window.as_ref().is_none_or(|w| w.id == s.window.id));
            let (fx, fy) = (canvas.w as f64 / place.w.max(1) as f64, canvas.h as f64 / place.h.max(1) as f64);
            let things: Vec<(u32, Rect)> = last.iter().flat_map(|s| s.controls.iter()).filter(|c| is_numbered(c)).map(|c| (c.n, Rect::new(((c.rect.x - place.x) as f64 * fx) as i32, ((c.rect.y - place.y) as f64 * fy) as i32, (c.rect.w as f64 * fx) as i32, (c.rect.h as f64 * fy) as i32))).collect();
            canvas.number(&things);
        }
        let small = from.elapsed();
        let bytes = match of.format { Format::Raw => std::mem::take(&mut canvas.data), Format::Jpeg(q) => canvas.packed(Some(q)).map_err(|e| Blind::Failed(e.message().to_string()))?, Format::Png => canvas.packed(None).map_err(|e| Blind::Failed(e.message().to_string()))? };
        if crate::is_trial() { let ms = |d: Duration| d.as_secs_f64() * 1000.0; *lock(&self.inner.times) = vec![("taken".into(), ms(taken)), ("made smaller, numbered".into(), ms(small - taken)), (format!("packed, {} bytes", bytes.len()), ms(from.elapsed() - small))]; }
        Ok(Picture { bytes, format: of.format, w: canvas.w, h: canvas.h, of: place })
    }
    /// From the session that is open for it, or from the window itself where there can be none.
    pub(crate) fn of_window(&self, window: WinId, on_screen: bool, stop: &Stop) -> Result<Canvas, Blind> {
        if on_screen && let Ok(c) = lock(&self.inner.cameras).picture(window, Duration::from_millis(400), stop) { return Ok(c); }
        if stop.is_set() { return Err(Blind::Stopped); }
        let pid = win::thread(win::hwnd(window)).1;
        self.inner.askers.ask(pid, Duration::from_millis(1500), stop, move |_| of_itself(window)).map_err(|l| if l == crate::ask::Late::Stopped { Blind::Stopped } else { Blind::Stuck })?.ok_or_else(failed)
    }
    /// The windows of a desktop that Windows does not put on any screen, one laid over the other as they would lie.
    fn put_together(&self, place: Rect, stop: &Stop) -> Canvas {
        let mut c = Canvas::new(place.w as u32, place.h as u32);
        let private: Vec<WinId> = self.desk(|d| win::all().into_iter().filter(|h| win::is_visible(*h) && d.is_private(*h, 8)).map(win::id_of).collect());
        for h in win::all().into_iter().rev().filter(|h| win::is_visible(*h) && !win::is_cloaked(*h) && !unsafe { IsIconic(*h) }.as_bool()) {
            let (id, r) = (win::id_of(h), win::rect(h));
            if r.both(&place).is_empty() || private.contains(&id) || self.desk(|d| d.is_own(h)) || stop.is_set() { continue; }
            if let Ok(w) = self.of_window(id, false, stop) { c.lay(&w, r.x - place.x, r.y - place.y); }
        }
        c
    }
    /// Where something private can be seen on the screen now, and where our own windows are.
    fn hidden_places(&self) -> Vec<Rect> {
        self.desk(|d| {
            let mut over: Vec<Rect> = Vec::new();
            let mut out = Vec::new();
            for h in win::all() {
                if !win::is_visible(h) || win::is_cloaked(h) || unsafe { IsIconic(h) }.as_bool() { continue; }
                let r = win::rect(h);
                if r.is_empty() { continue; }
                if d.is_private(h, 8) || d.is_own(h) && !win::is_left_out_of_pictures(h) { out.extend(rest_of(r, &over)); }
                // One can see through the others, and round the corners of these.
                else if !win::ex_style(h).contains(WS_EX_LAYERED) && !win::ex_style(h).contains(WS_EX_TRANSPARENT) && win::has_caption(h) { over.push(Rect::new(r.x + 8, r.y + 8, (r.w - 16).max(0), (r.h - 16).max(0))); }
            }
            out
        })
    }
    /// The places of the fields nobody may see. When the window has not been read lately, it is read now. Of one that does not get read what was
    /// known of it before counts, and a window that tells nothing is shown: nobody can know of a field in it.
    fn secrets(&self, window: WinId, stop: &Stop) -> Result<Vec<Rect>, Blind> {
        let last = lock(&self.inner.last).clone().filter(|s| s.window.id == window);
        if let Some(s) = &last && s.whole && (s.at.elapsed() < Duration::from_secs(1) || self.is_still(s)) { return Ok(secret_places(s)); }
        let is_known = last.is_some();
        let mut before = last.map(|s| secret_places(&s)).unwrap_or_default();
        match self.scene(window, LOOK, stop) {
            Err(e @ (Blind::Private | Blind::Stopped)) => Err(e),
            // A browser that says nothing, and has not been looked at before, may be a private one.
            Err(_) if !is_known && crate::read::pages(window) == crate::read::Pages::Is => Ok(self.window(window).map(|w| vec![w.rect]).unwrap_or_default()),
            Err(_) => Ok(before),
            Ok(s) if s.whole => Ok(secret_places(&s)),
            Ok(s) => { before.extend(secret_places(&s)); Ok(before) }
        }
    }
    /// The same for the other windows that are seen there, all at once and in no more time than one of them. Nobody has asked for these by
    /// name, so one that could not be looked at in time is black as a whole. What was found is used again for some seconds.
    fn secrets_beside(&self, front: Option<WinId>, place: Rect, stop: &Stop) -> Vec<Rect> {
        let (mut over, mut asked, mut out) = (Vec::new(), Vec::new(), Vec::new());
        // The topmost first, and not more at once than there is somebody to do it: else none of them would be ready in time.
        let (at_once, mut running) = (std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 6)), std::collections::VecDeque::<Answer<()>>::new());
        let until = Instant::now() + LOOK;
        // As they lie: the front one may have others over it, which are always on top.
        let (order, mut windows) = (win::all(), self.windows());
        windows.sort_by_key(|w| order.iter().position(|h| win::id_of(*h) == w.id));
        let found = |id: WinId, rect: Rect, title: &str| lock(&self.inner.looked).get(&id).filter(|l| l.at.elapsed() < LOOKED && l.rect == rect && l.title == title).map(|l| l.secrets.clone());
        let seen_of = |seen: &[Rect], secrets: Vec<Rect>| secrets.iter().flat_map(|r| seen.iter().map(|s| s.both(r))).filter(|r| !r.is_empty()).collect::<Vec<_>>();
        for w in windows {
            if w.size == Size::Minimised { continue; }
            let seen = rest_of(w.rect.both(&place), &over);
            over.push(w.rect);
            // Nothing can be read in an edge that shows.
            if !seen.iter().any(|r| r.w >= 24 && r.h >= 10) || Some(w.id) == front || w.is_private || w.is_out_of_reach { continue; }
            if let Some(v) = found(w.id, w.rect, &w.title) { out.extend(seen_of(&seen, v)); continue; }
            // What takes longer is ready for the next picture.
            let limits = Limits { until: until + LOOK, all: crate::MOST, stop: stop.clone() };
            let (shield, in_vain, to, id, title) = (self.shield(), self.inner.in_vain.clone(), self.inner.looked.clone(), w.id, w.title.clone());
            if running.len() >= at_once && let Some(j) = running.pop_front() { let _ = j.wait(until.saturating_duration_since(Instant::now()), stop); }
            if !w.is_stuck && asked.len() < 12 {
                running.extend(self.inner.askers.put(w.pid, move |u| {
                    let basket = Basket::default();
                    // What is secret in a page that is not there yet is not known either.
                    let Ok(whole) = read::read(u, id, &[], &basket, &limits, &shield, (&in_vain, read::FOR_PAGE)) else { return };
                    if !whole && read::pages(id) == read::Pages::Is && !read::has_page(&basket, 0, id) { return; }
                    let nodes = lock(&basket.nodes);
                    if limits.is_over() || read::is_private_page(&nodes, &shield) { return; }
                    let secrets = read::secret_places(&nodes, id, &title, &shield);
                    Looked { at: Instant::now(), rect: w.rect, title, secrets }.keep(id, &to);
                }));
            }
            asked.push((w.id, w.rect, w.title, seen));
        }
        for j in running { let _ = j.wait(until.saturating_duration_since(Instant::now()), stop); }
        for (id, rect, title, seen) in asked {
            match found(id, rect, &title) { Some(v) => out.extend(seen_of(&seen, v)), None => out.extend(seen) }
        }
        out
    }
}
pub(crate) fn secret_places(s: &Scene) -> Vec<Rect> { s.controls.iter().filter(|c| c.state.is_secret && !c.rect.is_empty()).map(|c| c.rect).collect() }
/// Where a window that is not in front has what must be black.
pub(crate) struct Looked { pub at: Instant, pub rect: Rect, pub title: String, pub secrets: Vec<Rect> }
impl Looked { pub fn keep(self, id: WinId, all: &Mutex<HashMap<WinId, Looked>>) { let mut all = lock(all); all.retain(|_, l| l.at.elapsed() < LOOKED); all.insert(id, self); } }
/// So long at most a picture waits for a window to be read for what must be black in it, and so long that counts.
const LOOK: Duration = Duration::from_millis(1500);
const LOOKED: Duration = Duration::from_secs(8);
fn is_numbered(c: &Control) -> bool { c.n > 0 && !c.state.is_out_of_sight && !crate::tree::is_list(c.kind) && !matches!(c.kind, crate::Kind::Cell | crate::Kind::Document) }
fn failed() -> Blind { Blind::Failed("Windows gives no picture".into()) }
pub(crate) fn around(a: Rect, b: Rect) -> Rect { let (x, y) = (a.x.min(b.x), a.y.min(b.y)); Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y) }
