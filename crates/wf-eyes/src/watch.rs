//! That something has happened, told by Windows itself: a thread hears its events while somebody watches. It costs nothing while nobody does.
use crate::ask::{Answer, Event, lock};
use crate::camera;
use crate::canvas::Canvas;
use crate::win;
use crate::{Change, Eyes, Inner, Rect, Size, WinId, Window};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{GetCurrentThreadId, WaitForMultipleObjects, WaitForSingleObject};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub(crate) struct Sign { pub at: Instant, pub what: u32, pub window: isize, pub object: i32, pub child: i32, pub pid: u32 }
#[derive(Default)]
struct Log { signs: Mutex<(u64, VecDeque<Sign>)>, waiting: Mutex<Vec<Weak<Event>>> }
impl Log {
    fn add(&self, s: Sign) {
        { let mut l = lock(&self.signs); l.0 += 1; l.1.push_back(s); if l.1.len() > 6000 { l.1.pop_front(); } }
        lock(&self.waiting).retain(|w| w.upgrade().map(|e| e.set()).is_some());
    }
    /// Those after the number, and the number of the last.
    fn since(&self, n: u64) -> (u64, Vec<Sign>) { let l = lock(&self.signs); let new = (l.0 - n.min(l.0)).min(l.1.len() as u64) as usize; (l.0, l.1.iter().skip(l.1.len() - new).copied().collect()) }
}
thread_local! { static HERE: RefCell<Option<Arc<Log>>> = const { RefCell::new(None) }; }
unsafe extern "system" fn heard(_: HWINEVENTHOOK, what: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The mouse pointer tells of every step it takes.
    if object == OBJID_CURSOR.0 { return; }
    let s = Sign { at: Instant::now(), what, window: win::id_of(window), object, child, pid: win::thread(window).1 };
    HERE.with(|h| if let Ok(h) = h.try_borrow() && let Some(l) = h.as_ref() { l.add(s); });
}

/// The thread that hears. Which programs it listens to is counted, since several may watch the same.
#[derive(Default)]
pub(crate) struct Ear { log: Arc<Log>, thread: Mutex<Option<u32>>, wanted: Arc<Mutex<HashMap<u32, u32>>>, orders: Arc<Mutex<Vec<Arc<Event>>>> }
/// Everything of windows as a whole, from all programs.
const WINDOWS: [(u32, u32); 4] = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MENUPOPUPEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)];
/// Everything of what is in the windows, from the one program that is watched.
const INSIDE: (u32, u32) = (EVENT_CONSOLE_CARET, EVENT_OBJECT_END);
impl Ear {
    /// Comes back when it is listening, so that nothing that is done afterwards is missed.
    fn listen(&self, pid: u32, more: bool) -> bool {
        { let mut w = lock(&self.wanted); let n = w.entry(pid).or_default(); if more { *n += 1; if *n > 1 { return true; } } else { *n = n.saturating_sub(1); if *n > 0 { return true; } w.remove(&pid); } }
        let done = Arc::new(Event::new());
        lock(&self.orders).push(done.clone());
        let mut t = lock(&self.thread);
        let id = match *t { Some(id) => id, None => { let Some(id) = self.start() else { return false }; *t = Some(id); id } };
        if unsafe { PostThreadMessageW(id, WM_APP, WPARAM(0), LPARAM(0)) }.is_err() { return false; }
        // Nobody has to wait for it to stop listening.
        !more || unsafe { WaitForSingleObject(done.0, 100) } == WAIT_OBJECT_0
    }
    fn start(&self) -> Option<u32> {
        let (log, wanted, orders) = (self.log.clone(), self.wanted.clone(), self.orders.clone());
        let (tell, hear) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("eyes-ear".into()).spawn(move || {
            let mut m = MSG::default();
            // The first question for a message gives the thread its queue. Only then can anything be sent to it.
            let _ = unsafe { PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE) };
            HERE.with(|h| *h.borrow_mut() = Some(log));
            let _ = tell.send(unsafe { GetCurrentThreadId() });
            let hook = |r: (u32, u32), pid: u32| unsafe { SetWinEventHook(r.0, r.1, None, Some(heard), pid, 0, WINEVENT_OUTOFCONTEXT) };
            let mut hooks: HashMap<u32, Vec<HWINEVENTHOOK>> = HashMap::new();
            while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
                if m.message != WM_APP || !m.hwnd.is_invalid() { let _ = unsafe { DispatchMessageW(&m) }; continue; }
                let done = std::mem::take(&mut *lock(&orders));
                let mut want: HashSet<u32> = lock(&wanted).keys().copied().collect();
                if !want.is_empty() { want.insert(0); }
                hooks.retain(|pid, h| { let stays = want.contains(pid); if !stays { for x in h.iter() { let _ = unsafe { UnhookWinEvent(*x) }; } } stays });
                for pid in want { hooks.entry(pid).or_insert_with(|| if pid == 0 { WINDOWS.iter().map(|r| hook(*r, 0)).collect() } else { vec![hook(INSIDE, pid)] }); }
                for d in done { d.set(); }
            }
            for x in hooks.into_values().flatten() { let _ = unsafe { UnhookWinEvent(x) }; }
        }).ok()?;
        hear.recv_timeout(Duration::from_millis(500)).ok()
    }
}
impl Drop for Ear { fn drop(&mut self) { if let Some(id) = lock(&self.thread).take() { let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) }; } } }

/// What has happened since it began. Fed by Windows' events and by the picture.
pub struct Watch { eyes: Weak<Inner>, ear: Arc<Ear>, id: Option<WinId>, pid: u32, listens: bool, begun: Instant, from: u64, woke: Arc<Event>, windows: Vec<Window>, popups: HashSet<WinId>, films: bool, /** On a desktop that Windows does not show there is no film, only how it looked before. */ before: Option<Canvas> }
impl Drop for Watch { fn drop(&mut self) { if self.pid != 0 { self.ear.listen(self.pid, false); } } }

/// What was found out while it waited.
#[derive(Default)]
struct Heard { looks: HashMap<(i32, i32, i32, i32), u32>, looked: Option<Instant>, places: Vec<Rect>, first: Option<Instant>, last: Option<Instant>, menu: bool, focus: bool, controls: bool, seen: HashMap<(isize, i32, i32, u32), u32>, upto: u64 }

/// So long at most does a program take to begin, when it has begun to do something at all and answers. Less when its picture is watched as
/// well: then it is known that nothing has moved.
const BEGIN: Duration = Duration::from_millis(250);
const BEGIN_FILMED: Duration = Duration::from_millis(180);

impl Watch {
    /// With `looks` what the window looks like is watched as well. Whoever only stands by hears of that from the film, when there is one.
    pub(crate) fn new(eyes: &Eyes, id: Option<WinId>, looks: bool) -> Watch {
        let _p = win::Pixels::real();
        let (windows, popups) = eyes.desk(|d| { let w = d.windows(); let of = id.or(w.first().filter(|w| w.is_front).map(|w| w.id)); (w, of.map(|o| d.popups(win::hwnd(o)).into_iter().map(win::id_of).collect()).unwrap_or_default()) });
        // The window of a Store app belongs to Windows; what is in it to the program that is meant.
        let of = id.or(windows.first().filter(|w| w.is_front).map(|w| w.id));
        let pid = of.and_then(|o| windows.iter().find(|w| w.id == o).map(|w| w.pid).or_else(|| Some(win::thread(win::hwnd(o)).1))).unwrap_or(0);
        let woke = Arc::new(Event::new());
        let ear = eyes.inner.ear.clone();
        lock(&ear.log.waiting).push(Arc::downgrade(&woke));
        let listens = pid != 0 && ear.listen(pid, true);
        let from = ear.log.since(u64::MAX).0;
        let (mut films, mut before) = (false, None);
        if looks && let Some(o) = of && windows.iter().any(|w| w.id == o && !w.is_private && w.size != Size::Minimised) {
            if eyes.is_on_screen() {
                films = eyes.inner.cameras.try_lock().is_ok_and(|c| c.listen(o, &woke));
                // It takes some tens of milliseconds to begin. Whoever watches does not wait for it; from the next time on it is there.
                if !films { let all = Arc::downgrade(&eyes.inner); let bell = woke.clone(); drop(eyes.inner.askers.put(0, move |_| if let Some(i) = all.upgrade() { let mut c = lock(&i.cameras); c.get_ready(o); c.listen(o, &bell); })); }
            } else { before = Watch::look(eyes, o).and_then(|a| a.wait(Duration::from_millis(60), &Stop::new()).ok().flatten()); }
        }
        Watch { films, before, eyes: Arc::downgrade(&eyes.inner), ear, id: of, pid, listens, begun: Instant::now(), from, woke, windows, popups }
    }
    fn look(eyes: &Eyes, id: WinId) -> Option<Answer<Option<Canvas>>> { eyes.inner.askers.put(win::thread(win::hwnd(id)).1, move |_| crate::picture::of_itself(id)) }
    /// Whether anything in its window has changed since then.
    pub(crate) fn is_still_since(&self, t: Instant) -> bool { self.listens && self.glimpses(t).is_empty() && !self.ear.log.since(self.from).1.iter().any(|s| s.at > t && self.counts(s) && s.object != OBJID_CARET.0) }
    pub(crate) fn of(&self) -> Option<WinId> { self.id }

    fn eyes(&self) -> Option<Eyes> { self.eyes.upgrade().map(|inner| Eyes { inner }) }
    fn counts(&self, s: &Sign) -> bool {
        if s.what < EVENT_CONSOLE_CARET && s.what != EVENT_SYSTEM_FOREGROUND { return s.pid == self.pid || (EVENT_SYSTEM_MINIMIZESTART..=EVENT_SYSTEM_MINIMIZEEND).contains(&s.what); }
        let Some(eyes) = self.eyes() else { return false };
        if eyes.is_own_window(s.window) { return false; }
        if s.pid == self.pid || s.what == EVENT_SYSTEM_FOREGROUND { return true; }
        // Of other programs only that a window came or went, not what goes on in it.
        matches!(s.what, EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_UNCLOAKED) && s.object == OBJID_WINDOW.0 && (self.windows.iter().any(|w| w.id == s.window) || eyes.is_window_for_people(s.window))
    }
    /// What looked different in the picture since then.
    fn glimpses(&self, after: Instant) -> Vec<camera::Glimpse> {
        let (Some(id), Some(eyes)) = (self.id, self.eyes()) else { return Vec::new() };
        // Somebody may be taking a picture just now. Then it is seen the next time.
        let g = eyes.inner.cameras.try_lock().map(|c| c.glimpses(id, after)).unwrap_or_default();
        g.into_iter().filter(|g| g.place.w > 4 && g.place.w as i64 * g.place.h as i64 >= 200).collect()
    }
    fn hear(&self, h: &mut Heard) {
        let _ = unsafe { windows::Win32::System::Threading::ResetEvent(self.woke.0) };
        for g in self.glimpses(h.looked.unwrap_or(self.begun)) {
            h.looked = Some(h.looked.map_or(g.at, |l| l.max(g.at)));
            // What moves in the same place again and again is a film.
            let n = h.looks.entry((g.place.x / 16, g.place.y / 16, g.place.w / 16, g.place.h / 16)).or_default();
            *n += 1;
            if *n > 6 { continue; }
            h.places.push(g.place);
            h.first = Some(h.first.map_or(g.at, |f| f.min(g.at)));
            h.last = Some(h.last.map_or(g.at, |l| l.max(g.at)));
        }
        let (upto, signs) = self.ear.log.since(h.upto.max(self.from));
        h.upto = upto;
        for s in signs {
            if !self.counts(&s) { continue; }
            match s.what { EVENT_SYSTEM_MENUSTART | EVENT_SYSTEM_MENUPOPUPSTART => h.menu = true, EVENT_OBJECT_FOCUS => h.focus = true, w if w >= EVENT_CONSOLE_CARET && s.object != OBJID_CARET.0 => h.controls = true, _ => {} }
            h.first = Some(h.first.map_or(s.at, |f| f.min(s.at)));
            // One thing that tells of itself again and again is a clock or a film, and never comes to rest.
            let n = h.seen.entry((s.window, s.object, s.child, s.what)).or_default();
            *n += 1;
            if *n <= 6 { h.last = Some(h.last.map_or(s.at, |l| l.max(s.at))); }
        }
    }
    /// Waits for the first change, then until the screen has been still for `calm`, at most `most` in all.
    pub fn settle(&self, calm: Duration, most: Duration, stop: &Stop) -> Change {
        let from = Instant::now();
        let until = from + most;
        let mut begin = from + if self.films { BEGIN_FILMED } else { BEGIN }.min(most);
        let mut h = Heard { upto: self.from, ..Default::default() };
        loop {
            self.hear(&mut h);
            let now = Instant::now();
            if stop.is_set() || now >= until { break; }
            let next = match h.last {
                Some(last) => { let end = last + calm; if now >= end { if self.answers() { break; } now + Duration::from_millis(15) } else { end } }
                None => { if now >= begin { if self.answers() { if self.looks_different(&mut h, stop) { continue; } break; } begin = now + Duration::from_millis(60); } begin }
            };
            unsafe { WaitForMultipleObjects(&[self.woke.0, stop.event()], false, next.min(until).saturating_duration_since(now).as_millis() as u32 + 1) };
        }
        self.change(h)
    }
    /// What there is so far, without waiting.
    pub fn so_far(&self) -> Change { let mut h = Heard { upto: self.from, ..Default::default() }; self.hear(&mut h); self.change(h) }

    /// Only where there is no film: the window is asked to draw itself once more, and the two are laid side by side.
    fn looks_different(&self, h: &mut Heard, stop: &Stop) -> bool {
        let (Some(before), Some(id), Some(eyes)) = (&self.before, self.id, self.eyes()) else { return false };
        let Some(now) = Watch::look(&eyes, id).and_then(|a| a.wait(Duration::from_millis(200), stop).ok().flatten()) else { return false };
        let Some(place) = now.differs(before) else { return false };
        (h.first, h.last) = (Some(Instant::now()), Some(Instant::now()));
        h.places.push(place);
        true
    }
    /// A program that does not answer now is at work, and what comes of it has not come yet.
    fn answers(&self) -> bool { self.id.is_none_or(|id| !win::is_window(win::hwnd(id)) || win::answers(win::hwnd(id), 12)) }
    fn change(&self, h: Heard) -> Change {
        let _p = win::Pixels::real();
        let of = self.id;
        let Some(eyes) = self.eyes() else { return Change { blind: true, ..Default::default() } };
        let (now, popups) = eyes.desk(|d| (d.windows(), of.map(|o| d.popups(win::hwnd(o)).into_iter().map(win::id_of).collect::<HashSet<_>>()).unwrap_or_default()));
        let opened: Vec<Window> = now.iter().filter(|w| !self.windows.iter().any(|b| b.id == w.id)).cloned().collect();
        let closed: Vec<String> = self.windows.iter().filter(|b| !now.iter().any(|w| w.id == b.id)).map(|b| if b.is_private { b.app_name.clone() } else { b.title.clone() }).collect();
        let front_of = |v: &[Window]| v.iter().find(|w| w.is_front).cloned();
        let (was, is) = (front_of(&self.windows), front_of(&now));
        let front = is.filter(|f| was.as_ref().is_none_or(|w| w.id != f.id));
        let seen = |v: &[Window]| v.iter().find(|w| Some(w.id) == of && !w.is_private).map(|w| w.title.clone());
        let title = seen(&self.windows).zip(seen(&now)).filter(|t| t.0 != t.1);
        let menu = popups.iter().any(|p| !self.popups.contains(p) && win::is_menu_class(&win::class(win::hwnd(*p)))) || h.menu && !popups.is_empty();
        // The film has its own size and its corner at 0,0.
        let size = of.and_then(|o| eyes.inner.cameras.try_lock().ok().and_then(|c| c.size(o))).or(self.before.as_ref().map(|b| (b.w as i32, b.h as i32)));
        let place = h.places.iter().copied().reduce(crate::picture::around);
        let picture = match (place, size) { (Some(p), Some((w, h))) if w > 0 && h > 0 => ((p.w as f32 * p.h as f32) / (w as f32 * h as f32)).min(1.0), _ => 0.0 };
        let place = place.zip(of).map(|(p, o)| { let r = win::rect(win::hwnd(o)); Rect::new(p.x + r.x, p.y + r.y, p.w, p.h) });
        let any = !opened.is_empty() || !closed.is_empty() || front.is_some() || title.is_some() || menu;
        let first = h.first.or(any.then(Instant::now));
        Change { opened, closed, front, menu, title, focus_moved: h.focus, controls: h.controls, picture, place, first: first.map(|f| f.saturating_duration_since(self.begun)), calm: h.last.or(first).map(|l| l.saturating_duration_since(self.begun)), blind: !self.listens && !self.films && self.before.is_none() }
    }
}
