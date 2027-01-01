//! Goes through a window and brings its controls home, never more than the ceiling and never longer than the time that was given.
use crate::ask::lock;
use crate::bounded::{self, Ceiling, End, In, Root, Scrolls, Start};
use crate::uia::{Uia, number};
use crate::{Rect, win};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use wf_base::stop::Stop;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;

/// One control on its way home.
#[derive(Clone)]
pub(crate) struct Node { pub element: IUIAutomationElement, pub kind: i32, pub hidden: bool, pub looked_at: bool, pub parent: Option<usize>, /** Not all of its children were taken. */ pub cut: bool, /** It does not let itself be read in one go. */ pub refused: bool, /** Nobody may have what it holds, and it was asked for again without it. */ pub is_guarded: bool, /** The part of the program it was read from: those of one part can be asked together. */ pub part: usize, /** It once more, with what may say what it is. */ pub more: Option<IUIAutomationElement>, /** How many rows Windows knows of. */ pub rows: Option<u32>, /** It was read inside of the program, which may count in pixels of its own. */ pub from_inside: bool, /** Where it said it was, when it was read there. */ pub place: Rect, pub scrolls: Scrolls, /** What was asked for. */ pub fields: &'static [UIA_PROPERTY_ID], pub made_by: Arc<str>, pub window: isize }
// SAFETY: all of our threads are in the multithreaded apartment, where elements may go from one to the other.
unsafe impl Send for Node {}
impl Node {
    fn new(element: IUIAutomationElement, kind: i32, parent: Option<usize>, part: usize, made_by: Arc<str>, window: isize) -> Node { Node { element, kind, hidden: false, looked_at: true, parent, cut: false, refused: false, is_guarded: false, part, more: None, rows: None, from_inside: false, place: Rect::default(), scrolls: Scrolls::default(), fields: &[], made_by, window } }
    /// Where it is, in real pixels.
    pub fn rect(&self) -> Option<Rect> { if self.from_inside { (!self.hidden).then(|| win::real_place(self.window, self.place)) } else { Some(win::from_rect(&unsafe { self.element.CachedBoundingRectangle() }.ok()?)) } }
    /// The window it is by itself, when it says so.
    pub fn own_window(&self) -> HWND { win::hwnd(number(&self.element, UIA_NativeWindowHandlePropertyId).unwrap_or(0) as isize) }
}

/// What has come so far. Whoever waits for it may take it at any moment.
#[derive(Default)]
pub(crate) struct Basket { pub nodes: Mutex<Vec<Node>>, pub times: Mutex<Vec<(String, f64)>> }
impl Basket {
    fn note(&self, what: impl FnOnce() -> String, from: Instant) { if crate::is_trial() { lock(&self.times).push((what(), from.elapsed().as_secs_f64() * 1000.0)); } }
    fn len(&self) -> usize { lock(&self.nodes).len() }
}

pub(crate) struct Limits { pub until: Instant, /** Looked at in one window at most. */ pub all: usize, pub stop: Stop }
impl Limits { pub fn is_over(&self) -> bool { self.stop.is_set() || Instant::now() >= self.until } }

/// Read in one go, and so many children of one at most: some programs say of ten thousand that they are in sight.
const EACH_TIME: u32 = 220;
const CHILDREN: usize = 250;
/// What holds nothing that its name does not say, and texts.
fn is_leaf(kind: i32) -> bool { kind == UIA_TextControlTypeId.0 || bounded::CLOSED.iter().any(|c| c.0 == kind) }

pub(crate) fn is_chromium(window: isize) -> bool { win::class(win::hwnd(window)).starts_with("Chrome_WidgetWin_") }

/// Those right in it, one after the other: for what does not let itself be read in any other way, where asking for all could mean a million.
fn walk(u: &Uia, of: &IUIAutomationElement, most: usize, limits: &Limits) -> windows::core::Result<(Vec<IUIAutomationElement>, bool)> {
    let (w, whole) = (unsafe { u.ui()?.RawViewWalker() }?, u.door()?);
    let mut v = Vec::new();
    let mut next = unsafe { w.GetFirstChildElementBuildCache(of, &whole) }.ok();
    let mut unseen = 0;
    while let Some(e) = next {
        if v.len() >= most || limits.is_over() { return Ok((v, true)); }
        unseen = if crate::uia::flag(&e, UIA_IsOffscreenPropertyId).unwrap_or(false) { unseen + 1 } else { 0 };
        next = unsafe { w.GetNextSiblingElementBuildCache(&e, &whole) }.ok();
        v.push(e);
        if unseen > 8 { return Ok((v, true)); }
    }
    Ok((v, false))
}
fn is_there(h: HWND) -> bool { win::is_visible(h) && !win::rect(h).is_empty() }
/// The same, and not scrolled out of what it lies in.
pub(crate) fn is_seen(h: HWND) -> bool { !h.is_invalid() && is_there(h) && !std::iter::successors(win::parent(h), |p| win::parent(*p)).take(40).fold(win::rect(h), |r, p| r.both(&win::rect(p))).is_empty() }
/// Whether there is a window in it that can be seen. Windows knows that without asking the program.
fn holds_windows(h: HWND) -> bool { !h.is_invalid() && win::children(h).into_iter().any(is_there) }
/// Some programs tell of the same window twice: as a window that says it holds nothing, and as a part of theirs with everything in it.
fn is_told_elsewhere(nodes: &[Node], door: usize) -> bool {
    let place = |i: usize| nodes.get(i).filter(|n| n.looked_at && !n.hidden).and_then(Node::rect);
    let Some(r) = place(door) else { return false };
    let holds = |i: usize| nodes.iter().skip(i + 1).any(|n| n.parent == Some(i));
    let mut above = vec![door];
    while let Some(p) = above.last().and_then(|l| nodes.get(*l)).and_then(|n| n.parent) { if above.len() > 200 { break; } above.push(p); }
    (0..nodes.len()).any(|i| !above.contains(&i) && place(i).is_some_and(|o| (o.x - r.x).abs() < 3 && (o.y - r.y).abs() < 3 && (o.right() - r.right()).abs() < 3 && (o.bottom() - r.bottom()).abs() < 3) && (nodes.get(i).is_some_and(|n| n.kind == UIA_ScrollBarControlTypeId.0) || holds(i)))
}
/// What is right in it, asked for from the outside with one question. In a list it is gone from one to the next for as long as they are in sight; when
/// none is, it is scrolled, and all of it is asked for if it is known not to hold a million.
fn right_in_it(u: &Uia, from: &Node, limits: &Limits) -> windows::core::Result<(Vec<IUIAutomationElement>, bool)> {
    let is_hidden = |e: &IUIAutomationElement| crate::uia::flag(e, UIA_IsOffscreenPropertyId).unwrap_or(false);
    let is_list = from.refused && bounded::is_list(from.kind);
    if is_list {
        let (rows, more) = walk(u, &from.element, CHILDREN, limits)?;
        if !more || rows.iter().any(|e| !is_hidden(e)) || win::rows(from.own_window()).is_none_or(|r| r > 400) { return Ok((rows, more)); }
    }
    let k = unsafe { from.element.FindAllBuildCache(TreeScope_Children, &u.ui()?.RawViewCondition()?, &if from.refused { u.door() } else { u.sill() }?) }?;
    let many = unsafe { k.Length() }?;
    let mut all: Vec<IUIAutomationElement> = (0..many.min(400)).filter_map(|i| unsafe { k.GetElement(i) }.ok()).collect();
    if is_list && let (Some(first), Some(last)) = (all.iter().position(|e| !is_hidden(e)), all.iter().rposition(|e| !is_hidden(e))) { all.truncate(last + 4); all.drain(..first); return Ok((all, true)); }
    Ok((all, many > 400))
}
/// All that Chromium shows is the last thing in its window. Beside it is the window the graphics card draws in, and that answers slowly that it is empty.
fn right_in_chromium(u: &Uia, of: &IUIAutomationElement) -> windows::core::Result<(Vec<IUIAutomationElement>, bool)> {
    let (w, door) = (unsafe { u.ui()?.RawViewWalker() }?, u.sill()?);
    let is_drawn_in = |e: &IUIAutomationElement| win::class(win::hwnd(number(e, UIA_NativeWindowHandlePropertyId).unwrap_or(0) as isize)) == DRAWN_IN;
    let mut at = unsafe { w.GetLastChildElementBuildCache(of, &door) }.ok();
    for _ in 0..4 { match at { Some(e) if is_drawn_in(&e) => at = unsafe { w.GetPreviousSiblingElementBuildCache(&e, &door) }.ok(), _ => break } }
    Ok((at.into_iter().collect(), false))
}

/// Windows in it that are seen, and that no part of it has told of: Notepad's text for one, while it begins. With each the thing that it lies in.
fn not_reached(nodes: &[Node], base: usize) -> Vec<(HWND, usize)> {
    let Some(window) = nodes.get(base).map(|n| n.window).filter(|w| !is_chromium(*w)) else { return Vec::new() };
    let known: HashMap<isize, usize> = nodes.iter().enumerate().skip(base).filter(|(_, n)| !n.own_window().is_invalid()).map(|(i, n)| (win::id_of(n.own_window()), i)).collect();
    let mut out: Vec<(HWND, usize)> = Vec::new();
    for h in win::children(win::hwnd(window)) {
        if known.contains_key(&win::id_of(h)) || !is_seen(h) { continue; }
        let r = win::rect(h);
        if r.w < 40 || r.h < 40 || win::class(h) == DRAWN_IN { continue; }
        let mut above = std::iter::successors(win::parent(h), |p| win::parent(*p)).take(40);
        // What lies in one of them comes with it.
        if above.any(|p| out.iter().any(|o| o.0 == p)) { continue; }
        let boxes = [UIA_PaneControlTypeId, UIA_GroupControlTypeId, UIA_WindowControlTypeId, UIA_CustomControlTypeId];
        let is_told = nodes.iter().skip(base).any(|n| n.looked_at && !n.hidden && !boxes.iter().any(|b| b.0 == n.kind) && n.rect().is_some_and(|p| !p.is_empty() && p.w <= r.w && p.h <= r.h && r.has(p.middle().0, p.middle().1)));
        if is_told { continue; }
        let of = std::iter::successors(win::parent(h), |p| win::parent(*p)).take(40).find_map(|p| known.get(&win::id_of(p)).copied()).unwrap_or(base);
        out.push((h, of));
        if out.len() > 3 { break; }
    }
    out
}
/// The window in which the graphics card draws for Chromium.
const DRAWN_IN: &str = "Intermediate D3D Window";

/// True when all of it was read.
pub(crate) fn gather(u: &Uia, h: HWND, basket: &Basket, limits: &Limits) -> windows::core::Result<bool> {
    let t = Instant::now();
    let root = unsafe { u.ui()?.ElementFromHandleBuildCache(h, &u.root()?) }?;
    basket.note(|| "the window itself".into(), t);
    let made_by: Arc<str> = crate::uia::words(&root, UIA_FrameworkIdPropertyId, 40).unwrap_or_default().into();
    let kind = number(&root, UIA_ControlTypePropertyId).unwrap_or(0);
    let base = { let mut n = lock(&basket.nodes); n.push(Node { fields: crate::uia::ROOT, ..Node::new(root, kind, None, 0, made_by, win::id_of(h)) }); n.len() - 1 };
    through(u, Some(base), Vec::new(), vec![base], basket, limits)
}
/// One thing and all that lies in it, first itself. The other says whether that is all.
pub(crate) fn gather_in(u: &Uia, e: &IUIAutomationElement, window: isize, limits: &Limits) -> (Vec<Node>, bool) {
    let (basket, kind) = (Basket::default(), number(e, UIA_ControlTypePropertyId).unwrap_or(0));
    lock(&basket.nodes).push(Node { fields: crate::uia::WITHOUT_VALUE, ..Node::new(e.clone(), kind, None, 0, crate::uia::words(e, UIA_FrameworkIdPropertyId, 40).unwrap_or_default().into(), window) });
    let whole = through(u, None, vec![(0, Root { element: e.clone(), kind, start: Start::Itself, asks: true })], Vec::new(), &basket, limits);
    (std::mem::take(&mut *lock(&basket.nodes)), matches!(whole, Ok(true)))
}
/// `base` is the window itself, when it is one that is gone through.
fn through(u: &Uia, base: Option<usize>, these: Vec<(usize, Root)>, mut doors: Vec<usize>, basket: &Basket, limits: &Limits) -> windows::core::Result<bool> {
    let mut refusing: Refusing = HashMap::new();
    let mut complete = inside(u, these, basket, limits, &mut doors, &mut refusing);
    let mut is_looked_over = base.is_none();
    loop {
        let Some(door) = doors.pop() else {
            if std::mem::replace(&mut is_looked_over, true) || limits.is_over() { break; }
            let t = Instant::now();
            let missed = base.map(|b| not_reached(&lock(&basket.nodes), b)).unwrap_or_default();
            for (h, of) in &missed {
                let Ok(e) = u.sill().and_then(|s| unsafe { u.ui()?.ElementFromHandleBuildCache(*h, &s) }) else { complete = false; continue };
                let kind = number(&e, UIA_ControlTypePropertyId).unwrap_or(0);
                let made_by: Arc<str> = crate::uia::words(&e, UIA_FrameworkIdPropertyId, 40).unwrap_or_default().into();
                let at = { let mut nodes = lock(&basket.nodes); let (at, window) = (nodes.len(), nodes.get(*of).map_or(0, |n| n.window)); nodes.push(Node { fields: crate::uia::SILL, looked_at: false, ..Node::new(e.clone(), kind, Some(*of), at, made_by, window) }); at };
                complete &= inside(u, vec![(at, Root { element: e, kind, start: Start::Itself, asks: true })], basket, limits, &mut doors, &mut refusing);
            }
            if !missed.is_empty() { basket.note(|| format!("{} windows that nobody had told of", missed.len()), t); }
            continue;
        };
        if limits.is_over() || basket.len() >= limits.all { return Ok(false); }
        let Some(from) = lock(&basket.nodes).get(door).cloned() else { continue };
        if Some(door) != base && !from.refused {
            let mut nodes = lock(&basket.nodes);
            if is_told_elsewhere(&nodes, door) { if let Some(n) = nodes.get_mut(door) { n.looked_at = false; } continue; }
        }
        let t = Instant::now();
        // Behind it there may be another child window, or another way of making programs.
        let got = if Some(door) == base && is_chromium(from.window) { right_in_chromium(u, &from.element) } else { right_in_it(u, &from, limits) };
        let (kids, more) = match got {
            Ok(g) => g,
            // The whole program is busy just now. It is asked again for as long as there is time, as the window itself is.
            Err(e) if Some(door) == base && (crate::read::is_late(&e) || t.elapsed() > std::time::Duration::from_secs(1)) && limits.stop.rest(std::time::Duration::from_millis(30)) => { doors.push(door); continue; }
            Err(_) => { complete = false; continue }
        };
        if more && let Some(n) = lock(&basket.nodes).get_mut(door) { n.cut = true; }
        basket.note(|| format!("{} behind the door {door}, {}", kids.len(), win::class(from.own_window())), t);
        let mut these = Vec::new();
        for k in kids {
            if limits.is_over() || basket.len() >= limits.all { return Ok(false); }
            let kind = number(&k, UIA_ControlTypePropertyId).unwrap_or(0);
            if kind == UIA_TitleBarControlTypeId.0 { continue; }
            let made_by: Arc<str> = crate::uia::words(&k, UIA_FrameworkIdPropertyId, 40).filter(|f| !f.is_empty()).map_or(from.made_by.clone(), Into::into);
            let mut n = Node { fields: if from.refused { crate::uia::DOOR } else { crate::uia::SILL }, scrolls: if from.refused { scrolls(&k) } else { Scrolls::default() }, ..Node::new(k.clone(), kind, Some(door), 0, made_by, from.window) };
            // Newer parts of Windows say of themselves that they are out of sight. Windows knows better.
            n.hidden = crate::uia::flag(&k, UIA_IsOffscreenPropertyId).unwrap_or(false) && !is_seen(n.own_window());
            // What lies in one that refused will refuse as well, and has said all it says.
            let is_known = from.refused && n.own_window().is_invalid();
            // Nothing is asked of a program while the basket is held: whoever waits wants it when the time is over.
            if n.hidden && !from.refused && let Ok(e) = u.door().and_then(|r| unsafe { k.BuildUpdatedCache(&r) }) { (n.element, n.fields) = (e, crate::uia::DOOR); }
            // Until it has been looked at itself nothing is known but that it is there.
            n.looked_at = std::ptr::eq(n.fields, crate::uia::DOOR);
            let mut nodes = lock(&basket.nodes);
            n.part = nodes.len();
            if n.hidden {}
            else if !is_known { these.push((nodes.len(), Root { element: k, kind, start: Start::Itself, asks: true })); }
            else if !is_leaf(kind) { n.refused = true; doors.push(nodes.len()); }
            nodes.push(n);
        }
        complete &= inside(u, these, basket, limits, &mut doors, &mut refusing);
    }
    Ok(complete)
}
fn scrolls(e: &IUIAutomationElement) -> Scrolls { let is = |p| crate::uia::flag(e, p).unwrap_or(false); if is(UIA_IsScrollPatternAvailablePropertyId) { Scrolls { down: is(UIA_ScrollVerticallyScrollablePropertyId), across: is(UIA_ScrollHorizontallyScrollablePropertyId) } } else { Scrolls::default() } }

/// One that holds more than was taken, and in the middle of which nothing that was taken can be seen: it is scrolled, and what is in sight
/// lies far behind what always stays at the top.
struct Scrolled { at: usize, element: IUIAutomationElement, kind: i32, own_window: HWND, /** What is seen of it: less than its own place, which can be as high as all of its rows. */ seen: Rect, window: isize, is_list: bool, /** A list box from before there was UI Automation. In the tables of that time one gets quickly from row to row. */ is_old: bool, /** Where the reading stopped. */ last: IUIAutomationElement, /** Where those lie that are known, and whether they are rows. */ known: Vec<(Rect, bool)> }
fn scrolled(nodes: &[Node], from: usize) -> Vec<Scrolled> {
    let mut kids: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for (i, n) in nodes.iter().enumerate().skip(from) { if let Some(p) = n.parent { kids.entry(p).or_default().push(i); } }
    let mut out: Vec<Scrolled> = Vec::new();
    for (p, kids) in kids {
        let Some(n) = nodes.get(p).filter(|n| n.looked_at && !n.hidden && n.cut && !n.refused) else { continue };
        let is_row = |n: &&Node| !bounded::BESIDE.iter().any(|b| b.0 == n.kind);
        let Some(last) = kids.iter().rev().filter_map(|k| nodes.get(*k)).find(is_row).filter(|k| k.hidden) else { continue };
        let mut seen = win::rect(win::hwnd(n.window));
        let mut up = Some(p);
        while let Some(n) = up.and_then(|p| nodes.get(p)) { if let Some(r) = n.rect().filter(|r| !r.is_empty()) { seen = seen.both(&r); } up = n.parent; }
        if seen.w < 30 || seen.h < 30 { continue; }
        let known: Vec<(Rect, bool)> = kids.iter().filter_map(|k| nodes.get(*k)).filter(|k| k.looked_at && !k.hidden).filter_map(|k| Some((k.rect().filter(|r| !r.is_empty())?, is_row(&k)))).collect();
        let middle = Rect::new(seen.x, seen.y + seen.h * 3 / 8, seen.w, seen.h / 4);
        if known.iter().any(|k| k.1 && !k.0.both(&middle).is_empty()) { continue; }
        out.push(Scrolled { at: p, element: n.element.clone(), kind: n.kind, own_window: n.own_window(), seen, window: n.window, is_list: bounded::is_list(n.kind), is_old: win::class(n.own_window()).to_lowercase().contains("listbox"), last: last.element.clone(), known });
    }
    out.sort_by_key(|s| s.at);
    out
}
/// The one right in it that is met there, and where it lies.
fn met(u: &Uia, s: &Scrolled, x: i32, y: i32) -> Option<(IUIAutomationElement, Rect)> { let e = there(u, s, x, y)?; right_in(u, s, e) }
/// Asked for anew: what is met at a point comes with a place in the program's own pixels from some, and in real ones from others.
fn place_of(e: &IUIAutomationElement) -> Option<Rect> { Some(win::from_rect(&unsafe { e.CurrentBoundingRectangle() }.ok()?)) }
fn there(u: &Uia, s: &Scrolled, x: i32, y: i32) -> Option<IUIAutomationElement> {
    if win::id_of(win::at(x, y)) != s.window { return None; }
    unsafe { u.ui().ok()?.ElementFromPointBuildCache(windows::Win32::Foundation::POINT { x, y }, &u.door().ok()?) }.ok()
}
fn right_in(u: &Uia, s: &Scrolled, mut e: IUIAutomationElement) -> Option<(IUIAutomationElement, Rect)> {
    let (ui, door, w) = (u.ui().ok()?, u.door().ok()?, unsafe { u.ui().ok()?.RawViewWalker() }.ok()?);
    for _ in 0..12 {
        let up = unsafe { w.GetParentElementBuildCache(&e, &door) }.ok()?;
        if unsafe { ui.CompareElements(&up, &s.element) }.ok()?.as_bool() { let r = place_of(&e)?; return Some((e, r)); }
        e = up;
    }
    None
}
/// The rows of an old list box, met one below the other. To go from one to the next costs 160 ms the first time when the list is long: Windows
/// counts its way there. None when they do not fill its breadth, or when something lies over it.
fn met_downwards(u: &Uia, s: &Scrolled, limits: &Limits) -> Option<Vec<IUIAutomationElement>> {
    let (x, mut y, mut out) = (s.seen.x + s.seen.w / 2, s.seen.y + 6, Vec::new());
    // What a row is, is known from the first one, and mostly how high they are: to ask of each costs as much again.
    let (mut kind, mut high) = (None, None);
    let is_even = !win::has_rows_of_their_own_height(s.own_window);
    while y < s.seen.bottom() - 2 && out.len() < 120 && !limits.is_over() {
        let met = there(u, s, x, y).and_then(|e| if kind.is_some() && number(&e, UIA_ControlTypePropertyId) == kind { let r = if let Some(h) = high { Rect::new(s.seen.x, y - 4, s.seen.w, h) } else { place_of(&e)? }; Some((e, r)) } else { right_in(u, s, e) });
        let Some((e, r)) = met else { if out.is_empty() { return None; } break };
        if r.w * 2 < s.seen.w || r.h < 4 || r.bottom() <= y - 4 { return None; }
        if !s.known.iter().any(|(k, _)| (k.y - r.y).abs() < 4 && (k.h - r.h).abs() < 4) { kind = number(&e, UIA_ControlTypePropertyId).filter(|k| [UIA_ListItemControlTypeId, UIA_DataItemControlTypeId, UIA_TreeItemControlTypeId].iter().any(|l| l.0 == *k)); if is_even && kind.is_some() { high = Some(r.h); } out.push(e); }
        y = r.bottom().max(y) + 4;
    }
    (!out.is_empty()).then_some(out)
}
/// The first row in sight: what lies at a place in it, or else looked for from both ends.
fn first_in_sight(u: &Uia, s: &Scrolled) -> Option<IUIAutomationElement> {
    // Right at the top, or under what always stays there. Nothing is before it then, and to step back is dear in old lists.
    let (x, mut y) = (s.seen.x + s.seen.w / 2, s.seen.y + 6);
    for _ in 0..3 {
        let Some((e, r)) = met(u, s, x, y) else { break };
        let is_known = s.known.iter().any(|(k, _)| (k.y - r.y).abs() < 4 && (k.h - r.h).abs() < 4 && (k.x - r.x).abs() < 4);
        if !is_known { if r.y <= y - 4 { return Some(e); } break; }
        if r.bottom() + 6 <= y || r.bottom() + 6 >= s.seen.bottom() { break; }
        y = r.bottom() + 6;
    }
    let middle = s.seen.y + s.seen.h / 2;
    if let Some((e, _)) = met(u, s, x, middle) && let Ok(Some(f)) = bounded::first_seen(bounded::From::Seen(&e)) { return Some(f); }
    // The last ones may be something that always stays at the bottom.
    if let Ok(Some(e)) = bounded::first_seen(bounded::From::EndOf(&s.element)) && unsafe { e.CurrentBoundingRectangle() }.is_ok_and(|r| win::real_place(s.window, win::from_rect(&r)).y <= middle) { return Some(e); }
    bounded::first_seen(bounded::From::After(&s.last)).ok().flatten()
}

/// One that is to be gone into. `taken` is how many of its children are here already.
#[derive(Clone)]
struct Todo { at: usize, root: Root, taken: usize }
/// Those of one part of the program each time: things from different parts cannot always be sent together, not even in one program. The buttons of a
/// toolbar and the fields under it cannot in Windows Forms.
fn packs(these: Vec<Todo>, nodes: &[Node]) -> impl DoubleEndedIterator<Item = Vec<Todo>> + use<> {
    let mut by: std::collections::BTreeMap<usize, Vec<Todo>> = Default::default();
    for t in these { by.entry(nodes.get(t.at).map_or(0, |n| n.part)).or_default().push(t); }
    by.into_values()
}
/// What was asked for from the outside once more, with all there is to know of it.
fn take_door(n: &mut Node, e: IUIAutomationElement) { (n.kind, n.scrolls, n.element, n.fields, n.from_inside, n.looked_at) = (number(&e, UIA_ControlTypePropertyId).unwrap_or(n.kind), scrolls(&e), e, crate::uia::DOOR, false, true); }
/// For trying what is done with programs that do not let themselves be read from inside. A finished program cannot be made to do this.
fn refuses_all() -> bool { cfg!(debug_assertions) && std::env::var_os("WF_EYES_REFUSE").is_some() }
/// How often those of one make have refused to be read from inside, without one that did not. What is a window by itself counts with its like: that a
/// menu bar refuses says nothing of a list.
type Refusing = HashMap<(Arc<str>, String), u32>;
/// Reads these and what lies in them, with as many goes as it takes. They must be of one program.
fn inside(u: &Uia, these: Vec<(usize, Root)>, basket: &Basket, limits: &Limits, doors: &mut Vec<usize>, refusing: &mut Refusing) -> bool {
    let Some(first) = these.first().map(|t| t.0) else { return true };
    let mut todo: VecDeque<Vec<Todo>> = VecDeque::from([these.into_iter().map(|(at, root)| Todo { at, root, taken: 0 }).collect()]);
    let (mut complete, mut gone_down, mut each_time, mut looked_through) = (true, Vec::<usize>::new(), EACH_TIME, first);
    let make = |at: usize| lock(&basket.nodes).get(at).map_or_else(|| ("".into(), String::new()), |n| { let own = n.own_window(); (n.made_by.clone(), if own.is_invalid() { String::new() } else { win::class(own) }) });
    loop {
        while let Some(mut sent) = todo.pop_front() {
            if limits.is_over() || basket.len() >= limits.all { return false; }
            let t = Instant::now();
            if sent.len() > 400 { todo.push_front(sent.split_off(400)); }
            let is_hopeless = sent.first().is_some_and(|s| sent.len() == 1 && matches!(s.root.start, Start::Itself) && refusing.get(&make(s.at)).is_some_and(|n| *n > 1));
            let got = if is_hopeless || refuses_all() { Err(windows::Win32::Foundation::E_NOTIMPL.into()) } else { bounded::read(&sent.iter().map(|s| s.root.clone()).collect::<Vec<_>>(), Ceiling { all: each_time, each: each_time.min(CHILDREN as u32) }) };
            let got = match got {
                Ok(g) => g,
                // On a computer with much to do it did not come to an end in time, and nothing of it came home: Windows says so with several errors. So
                // smaller pieces.
                Err(e) if (crate::read::is_late(&e) || t.elapsed() > std::time::Duration::from_secs(1)) && each_time > 30 => {
                    basket.note(|| format!("too slow for {each_time} in one go"), t);
                    each_time = (each_time / 8).max(30);
                    todo.push_front(sent);
                    continue;
                }
                // One of them does not want to, or not together with the others.
                Err(_) if sent.len() > 1 => { todo.push_front(sent.split_off(sent.len() / 2)); todo.push_front(sent); continue; }
                Err(e) => {
                    // Menu bars and the like, which Windows itself tells of in the program's place, and programs that were made with something of their own.
                    // They are gone through from the outside.
                    let Some(s) = sent.pop() else { continue };
                    basket.note(|| format!("refused: {:#x} at {}", e.code().0, s.at), t);
                    *refusing.entry(make(s.at)).or_default() += 1;
                    let ask = { let nodes = lock(&basket.nodes); nodes.get(s.at).filter(|n| s.taken == 0 && !std::ptr::eq(n.fields, crate::uia::DOOR)).map(|n| n.element.clone()) };
                    let new = ask.map(|e| u.door().and_then(|r| unsafe { e.BuildUpdatedCache(&r) }));
                    if let Some(n) = lock(&basket.nodes).get_mut(s.at) {
                        if s.taken > 0 { n.cut = true; complete = false; continue; }
                        n.refused = true;
                        match new { Some(Ok(e)) => take_door(n, e), Some(Err(_)) => { complete = false; continue; } None => {} }
                        if is_leaf(n.kind) { continue; }
                    }
                    if !doors.contains(&s.at) { doors.push(s.at); }
                    continue;
                }
            };
            basket.note(|| format!("{} in one go from {}", got.found.len(), sent.len()), t);
            if !refusing.is_empty() { for s in &sent { refusing.remove(&make(s.at)); } }
            let was_vain = got.found.is_empty() && got.open.iter().all(|o| matches!(o.end, End::NotYet | End::Broken(None, _)));
            let mut nodes = lock(&basket.nodes);
            let mut places = Vec::with_capacity(got.found.len());
            for f in &got.found {
                let parent = match f.of {
                    In::Itself(r) => { let Some(s) = sent.get(r) else { continue }; if let Some(n) = nodes.get_mut(s.at) { (n.kind, n.looked_at, n.element, n.place, n.from_inside, n.fields) = (f.kind, true, f.element.clone(), f.rect, true, bounded::asked(f.kind, false)); } places.push(s.at); continue; }
                    In::Root(r) => sent.get(r).map(|s| s.at), In::Found(p) => places.get(p).copied(),
                };
                let Some((part, made_by, window)) = parent.and_then(|p| nodes.get(p)).map(|p| (p.part, p.made_by.clone(), p.window)) else { places.push(usize::MAX); continue };
                places.push(nodes.len());
                nodes.push(Node { hidden: f.hidden, place: f.rect, from_inside: true, fields: bounded::asked(f.kind, f.hidden), ..Node::new(f.element.clone(), f.kind, parent, part, made_by, window) });
            }
            let mut back: Vec<Todo> = sent.iter().enumerate().filter(|(r, s)| matches!(s.root.start, Start::Itself) && !got.found.iter().any(|f| f.of == In::Itself(*r))).map(|(_, s)| s.clone()).collect();
            for o in got.open {
                let (at, had) = match o.what { In::Root(r) | In::Itself(r) => match sent.get(r) { Some(s) => (s.at, Some(s)), None => continue }, In::Found(f) => match places.get(f) { Some(p) => (*p, None), None => continue } };
                let Some(n) = nodes.get_mut(at) else { continue };
                if let Some(s) = o.scrolls && s != Scrolls::default() { n.scrolls = s; }
                let asks = o.scrolls.is_none() && had.is_none_or(|s| s.root.asks);
                let (taken, met) = (had.map_or(0, |s| s.taken) + o.taken, had.is_some_and(|s| matches!(s.root.start, Start::After(_, true))));
                let start = match o.end {
                    End::Done { is_cut } => { n.cut = is_cut; continue; }
                    End::Broken(Some(l), now) => got.found.get(l).map(|l| Start::After(l.element.clone(), met || now)),
                    End::NotYet | End::Broken(None, _) => None,
                };
                n.cut = true;
                if taken >= CHILDREN { continue; }
                let start = start.or_else(|| had.map(|s| s.root.start.clone())).unwrap_or(Start::First);
                back.push(Todo { at, root: Root { element: n.element.clone(), kind: n.kind, start, asks }, taken });
            }
            // The first of them stopped it. It is left out, and the others go on.
            if was_vain && !back.is_empty() { let bad = back.remove(0); if let Some(n) = nodes.get_mut(bad.at) { n.cut = true; } complete = false; }
            for p in packs(back, &nodes).rev() { todo.push_front(p); }
        }
        // A window of its own that says it holds nothing, or that it is out of sight: what is in it is told only when asked from the outside.
        let mut in_truth_seen: Vec<(usize, IUIAutomationElement)> = Vec::new();
        {
            let nodes = lock(&basket.nodes);
            let mut has_kids = vec![false; nodes.len()];
            for n in nodes.iter() { if let Some(h) = n.parent.and_then(|p| has_kids.get_mut(p)) { *h = true; } }
            for (p, n) in nodes.iter().enumerate().skip(looked_through) {
                if !n.looked_at || n.refused || is_leaf(n.kind) || has_kids.get(p).copied().unwrap_or(true) || doors.contains(&p) { continue; }
                let own = n.own_window();
                if holds_windows(own) || n.hidden && is_seen(own) { if n.hidden { in_truth_seen.push((p, n.element.clone())); } doors.push(p); }
            }
            looked_through = nodes.len();
        }
        // Of what is out of sight next to nothing was asked.
        for (p, e) in in_truth_seen { let new = u.door().and_then(|r| unsafe { e.BuildUpdatedCache(&r) }); if let Some(n) = lock(&basket.nodes).get_mut(p) { n.hidden = false; match new { Ok(e) => take_door(n, e), Err(_) => complete = false } } }
        // Once all of it has been looked at: what lies far down in something that is scrolled. It is taken in where the rest of that went.
        let far = scrolled(&lock(&basket.nodes), first);
        for s in far {
            if limits.is_over() { return false; }
            if gone_down.contains(&s.at) || gone_down.len() > 8 { continue; }
            gone_down.push(s.at);
            let t = Instant::now();
            let mut rows = Vec::new();
            let mut add = |e: IUIAutomationElement| {
                let mut nodes = lock(&basket.nodes);
                let Some((part, made_by, window)) = nodes.get(s.at).map(|n| (n.part, n.made_by.clone(), n.window)) else { return };
                let at = nodes.len();
                nodes.push(Node { looked_at: false, from_inside: true, ..Node::new(e.clone(), 0, Some(s.at), part, made_by, window) });
                rows.push(Todo { at, root: Root { element: e, kind: 0, start: Start::Itself, asks: true }, taken: 0 });
            };
            if s.is_old && let Some(met) = met_downwards(u, &s, limits) { basket.note(|| format!("{} met one below the other in {}", met.len(), s.at), t); for e in met { add(e); } todo.push_back(rows); continue; }
            let Some(f) = first_in_sight(u, &s) else { basket.note(|| format!("nothing far down in {}", s.at), t); complete &= !s.is_list; continue };
            basket.note(|| format!("the first in sight far down in {}", s.at), t);
            add(f.clone());
            rows.push(Todo { at: s.at, root: Root { element: s.element.clone(), kind: s.kind, start: Start::After(f, true), asks: false }, taken: 0 });
            todo.push_back(rows);
        }
        if todo.is_empty() { return complete; }
    }
}

/// Each with all that lies in it before what stands beside it: they come home level by level. With `of` only what lies in that one.
pub(crate) fn as_they_stand(nodes: &[Node], of: Option<usize>) -> Vec<usize> {
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut pile = Vec::new();
    for (i, n) in nodes.iter().enumerate() { match n.parent.filter(|p| *p < nodes.len() && *p != i) { Some(p) => if let Some(k) = kids.get_mut(p) { k.push(i); }, None => pile.push(i) } }
    if let Some(o) = of { pile = vec![o]; }
    pile.reverse();
    let mut out = Vec::with_capacity(nodes.len());
    while let Some(i) = pile.pop() { out.push(i); if let Some(k) = kids.get_mut(i) { pile.extend(std::mem::take(k).into_iter().rev()); } }
    out
}
/// What has no name is asked for a hint, and long lists for how many there are in them. One question for each part of the program.
pub(crate) fn ask_more(basket: &Basket, from: usize, limits: &Limits) {
    let mut parts: std::collections::BTreeMap<usize, Vec<(usize, IUIAutomationElement)>> = Default::default();
    {
        let mut nodes = lock(&basket.nodes);
        let mut rows = Vec::new();
        let mut first: std::collections::HashMap<usize, usize> = Default::default();
        for (i, n) in nodes.iter().enumerate().skip(from) { if let Some(p) = n.parent { first.entry(p).or_insert(i); } }
        for (i, n) in nodes.iter().enumerate().skip(from) {
            if !n.looked_at || n.refused { continue; }
            let long = n.cut && bounded::is_list(n.kind) && number(&n.element, UIA_GridRowCountPropertyId).unwrap_or(0) <= 0;
            if long && let Some(r) = win::rows(n.own_window()) { rows.push((i, r)); continue; }
            let ask = if long { first.get(&i).copied() } else { (!n.hidden && is_unnamed(n)).then_some(i) };
            let Some(e) = ask.and_then(|a| Some((a, nodes.get(a)?.element.clone()))) else { continue };
            let v = parts.entry(n.part).or_default();
            if v.len() < 60 && !v.iter().any(|x| x.0 == e.0) { v.push(e); }
        }
        for (i, r) in rows { if let Some(n) = nodes.get_mut(i) { n.rows = Some(r); } }
    }
    for these in parts.into_values() {
        if limits.is_over() { return; }
        let t = Instant::now();
        let all: Vec<IUIAutomationElement> = these.iter().map(|t| t.1.clone()).collect();
        // Some cannot be asked together, a window and what lies in it for one. Then one after the other.
        let got: Vec<Option<IUIAutomationElement>> = match bounded::more(&all, crate::uia::MORE) {
            Ok(g) => g.into_iter().map(Some).collect(),
            Err(_) if all.len() > 1 => all.iter().map(|e| if limits.is_over() { None } else { bounded::more(std::slice::from_ref(e), crate::uia::MORE).ok()?.pop() }).collect(),
            Err(_) => continue,
        };
        basket.note(|| format!("more of {}", these.len()), t);
        let mut nodes = lock(&basket.nodes);
        for ((i, _), e) in these.into_iter().zip(got) { if let Some(n) = nodes.get_mut(i) && e.is_some() { n.more = e; } }
    }
}
/// Something that can be used, is somewhere, and does not say what it is.
fn is_unnamed(n: &Node) -> bool {
    let k = crate::uia::kind_of(n.kind);
    crate::tree::is_used(k) && !matches!(k, crate::Kind::Pane | crate::Kind::Other | crate::Kind::Cell | crate::Kind::Row | crate::Kind::Document) && !crate::tree::is_list(k)
        && crate::uia::words(&n.element, UIA_NamePropertyId, 8).is_none_or(|w| !crate::tree::says_something(&w)) && n.rect().is_some_and(|r| r.w > 1 && r.h > 1)
}
