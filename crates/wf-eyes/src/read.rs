//! One reading of a window, from the question to the scene.
use crate::ask::lock;
use crate::gather::{Basket, Limits, Node, gather};
use crate::private::Shield;
use crate::tree::{self, Arranged, Raw};
use crate::uia::{self, Uia};
use crate::win;
use crate::{Control, Kind, Tri, WinId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::UI::Accessibility::*;

/// The windows in which nothing is yet, or not the page: since when that is waited for and what the window was called then. Another title is another page.
/// Whoever finds something in it says so.
#[derive(Default)]
pub(crate) struct Awaited(HashMap<WinId, (Instant, String)>);
pub(crate) type InVain = Arc<Mutex<Awaited>>;
impl Awaited {
    pub fn since(&mut self, window: WinId, title: &str) -> Instant {
        self.0.retain(|w, a| a.0.elapsed() < Duration::from_secs(300) && (*w != window || a.1 == title));
        self.0.entry(window).or_insert_with(|| (Instant::now(), title.into())).0
    }
    pub fn came(&mut self, window: WinId) { self.0.remove(&window); }
}
/// So long is a page waited for: by a reading, and by whoever wants the text of it and nothing else.
pub(crate) const FOR_PAGE: Duration = Duration::from_millis(1500);
pub(crate) const FOR_TEXT: Duration = Duration::from_secs(5);
/// Whether a window shows a page: a browser does, a program that is made as one, and a program that has taken a browser into its window. Of the last
/// one nobody can say that it will ever show anything there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pages { None, Is, Holds }
pub(crate) fn pages(window: WinId) -> Pages {
    let h = win::hwnd(window);
    let parts = win::children(h);
    if crate::gather::is_chromium(window) { return if win::owner(h).is_none() && parts.iter().any(|p| win::class(*p) == PAGE) { Pages::Is } else { Pages::None }; }
    if parts.iter().any(|p| win::class(*p) == PAGE && crate::gather::is_seen(*p) && { let (r, all) = (win::rect(*p), win::rect(h)); r.w as i64 * r.h as i64 * 4 >= all.w as i64 * all.h as i64 }) { Pages::Holds } else { Pages::None }
}
/// The part of Chromium's window that shows the page.
pub(crate) const PAGE: &str = "Chrome_RenderWidgetHostHWND";

/// Reads what lies over the window first, then the window. Runs on a thread that may be left behind; what it has found so far is in the basket.
/// `for_page` is how long a page may be waited for that does not come.
pub(crate) fn read(u: &Uia, window: WinId, popups: &[WinId], basket: &Basket, limits: &Limits, shield: &Shield, (in_vain, for_page): (&InVain, Duration)) -> windows::core::Result<bool> {
    let mut whole = true;
    // One that closes while it is read is no reason not to read the window.
    for p in popups { whole &= gather(u, win::hwnd(*p), basket, limits).unwrap_or(true); }
    guard(u, basket, shield);
    let from = lock(&basket.nodes).len();
    let mut got = gather(u, win::hwnd(window), basket, limits);
    // One that has only just begun, or has much to do, is asked again for as long as there is time.
    while got.as_ref().is_err_and(is_late) && win::is_window(win::hwnd(window)) && !limits.is_over() && limits.stop.rest(Duration::from_millis(30)) { lock(&basket.nodes).truncate(from); got = gather(u, win::hwnd(window), basket, limits); }
    // A browser begins to tell of its page only once it is asked, and that takes about a second the first time. And from one page to the next there is
    // none at all until the new one is loaded, while the title is the new one's already.
    let pages = if got.is_ok() { pages(window) } else { Pages::None };
    if pages != Pages::None {
        let mut is_asked = false;
        while !has_page(basket, from, window) {
            let since = lock(in_vain).since(window, &win::title(win::hwnd(window)));
            // One that is there and goes on having nothing in it is as it should be: a drawing, or an empty one.
            if since.elapsed() >= for_page { whole = since.elapsed() > FOR_TEXT && (pages == Pages::Holds || !seen_pages(&lock(&basket.nodes), from, window).is_empty()); break; }
            if !std::mem::replace(&mut is_asked, true) { wake(window); }
            if limits.is_over() || !limits.stop.rest(Duration::from_millis(60)) { return Ok(false); }
            got = anew(u, window, basket, from, limits);
        }
    }
    // Some programs begin to tell only when they are asked in the old way.
    else if got.is_ok() && lock(&basket.nodes).iter().skip(from + 1).all(|n| n.kind == UIA_TitleBarControlTypeId.0 || n.kind == UIA_MenuBarControlTypeId.0) && wake(window) { got = anew(u, window, basket, from, limits); }
    guard(u, basket, shield);
    crate::gather::ask_more(basket, 0, limits);
    Ok(got? && whole)
}
/// It did not answer in time: one error is UI Automation's own, the other Windows'.
pub(crate) fn is_late(e: &windows::core::Error) -> bool { matches!(e.code().0 as u32, UIA_E_TIMEOUT | 0x8007_05B4) }
/// Reads it once more. What there is stays until there is something better.
fn anew(u: &Uia, window: WinId, basket: &Basket, from: usize, limits: &Limits) -> windows::core::Result<bool> {
    let next = Basket::default();
    let got = gather(u, win::hwnd(window), &next, limits);
    lock(&basket.times).append(&mut lock(&next.times));
    let mut new = std::mem::take(&mut *lock(&next.nodes));
    let mut nodes = lock(&basket.nodes);
    if new.len() + from >= nodes.len() || holds_page(&new, 0, window) && !holds_page(&nodes, from, window) {
        for n in &mut new { n.parent = n.parent.map(|p| p + from); }
        nodes.truncate(from);
        nodes.append(&mut new);
    }
    got
}
pub(crate) fn has_page(basket: &Basket, from: usize, window: WinId) -> bool { holds_page(&lock(&basket.nodes), from, window) }
fn holds_page(nodes: &[Node], from: usize, window: WinId) -> bool {
    let pages = seen_pages(nodes, from, window);
    pages.iter().any(|p| nodes.get(*p).is_some_and(is_blank)) || nodes.iter().skip(from).any(|n| n.parent.is_some_and(|p| pages.contains(&p)))
}
/// The pages that are not part of another one: those that the title of the window names, when it names any. The others are behind it.
pub(crate) fn seen_pages(nodes: &[Node], from: usize, window: WinId) -> Vec<usize> {
    let mut in_page = vec![false; nodes.len()];
    let (mut pages, title) = (Vec::new(), win::title(win::hwnd(window)));
    for (i, n) in nodes.iter().enumerate().skip(from) {
        let is_in = n.parent.filter(|p| *p < i).and_then(|p| in_page.get(p).copied()).unwrap_or(false);
        let is_page = n.kind == UIA_DocumentControlTypeId.0 && !n.hidden && n.looked_at && uia::words(&n.element, UIA_ValueValuePropertyId, 8).is_some_and(|v| !v.is_empty());
        if let Some(to) = in_page.get_mut(i) { *to = is_in || is_page; }
        if is_page && !is_in { pages.push((i, uia::words(&n.element, UIA_NamePropertyId, 300).is_some_and(|w| w.chars().count() >= 5 && title.contains(w.as_str())))); }
    }
    let is_named = pages.iter().any(|p| p.1);
    pages.into_iter().filter(|p| p.1 || !is_named).map(|p| p.0).collect()
}
/// A page that was never meant to have anything in it: nothing more is to come.
pub(crate) fn is_blank(n: &Node) -> bool { n.kind == UIA_DocumentControlTypeId.0 && n.looked_at && uia::words(&n.element, UIA_ValueValuePropertyId, 20).is_some_and(|v| v == tree::BLANK) }
/// Asks in the old way: the part of a browser that shows the page, or else the window itself and what lies in it. True when anybody answered.
fn wake(window: WinId) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let all = win::children(win::hwnd(window));
    let pages: Vec<_> = all.iter().copied().filter(|h| win::class(*h) == PAGE).collect();
    // For UI Automation and in the way from before that: newer browsers begin with the one, older ones with the other.
    let ask = |h| [UiaRootObjectId as isize, OBJID_CLIENT.0 as isize].into_iter().filter(|of| { let mut r = 0usize; unsafe { SendMessageTimeoutW(h, WM_GETOBJECT, WPARAM(0), LPARAM(*of), SMTO_ABORTIFHUNG, 45, Some(&mut r)) }.0 != 0 && r != 0 }).count() > 0;
    let these: Vec<_> = if pages.is_empty() { std::iter::once(win::hwnd(window)).chain(all.into_iter().filter(|h| win::is_visible(*h))).collect() } else { pages };
    these.into_iter().take(8).filter(|h| ask(*h)).count() > 0
}
/// What must not be known is asked for once more without it, so that it lies nowhere in our memory.
fn guard(u: &Uia, basket: &Basket, shield: &Shield) {
    let these: Vec<(usize, IUIAutomationElement)> = lock(&basket.nodes).iter().enumerate().filter(|(_, n)| !n.is_guarded && !n.hidden && n.looked_at && is_secret(n, shield)).map(|(i, n)| (i, n.element.clone())).collect();
    for (i, e) in these {
        let without = u.without_value().and_then(|r| unsafe { e.BuildUpdatedCache(&r) });
        if let Some(n) = lock(&basket.nodes).get_mut(i) && let Ok(e) = without { n.element = e; n.from_inside = false; n.is_guarded = true; n.fields = uia::WITHOUT_VALUE; }
    }
}
fn may_hold(kind: i32) -> bool { [UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_SpinnerControlTypeId, UIA_CustomControlTypeId].iter().any(|k| k.0 == kind) }
pub(crate) fn is_secret(n: &Node, shield: &Shield) -> bool {
    may_hold(n.kind) && (uia::flag(&n.element, UIA_IsPasswordPropertyId).unwrap_or(false) || shield.hides_field(&String::from_utf16_lossy(&unsafe { n.element.CachedName() }.unwrap_or_default()), &String::from_utf16_lossy(&unsafe { n.element.CachedAutomationId() }.unwrap_or_default())))
}
/// Chrome says that it is a private one on the frame right inside of the window, and only there (tried with 143 on 1 Jan 2027); others on the window itself.
pub(crate) fn is_private_window(nodes: &[Node]) -> bool { nodes.iter().filter(|n| n.parent.is_none_or(|p| p == 0)).any(|n| uia::words(&n.element, UIA_NamePropertyId, 600).is_some_and(|w| crate::private::is_private_window(&w))) }
/// Whether a browser shows what nobody may see: by the address of a page in it, or by what stands in its address field while the page is not
/// awake yet and tells of nothing.
pub(crate) fn is_private_page(nodes: &[Node], shield: &Shield) -> bool {
    if is_private_window(nodes) { return true; }
    let value = |n: &Node| uia::words(&n.element, UIA_ValueValuePropertyId, 300);
    let hides = |a: &str| crate::host_of(a).is_some_and(|h| shield.hides_window("", h));
    let mut in_page = vec![false; nodes.len()];
    let mut fields = 0;
    for (i, n) in nodes.iter().enumerate() {
        let is_page = n.kind == UIA_DocumentControlTypeId.0;
        if let Some(p) = in_page.get(i).copied().map(|p| p || is_page || n.parent.is_some_and(|p| in_page.get(p).copied().unwrap_or(false))) && let Some(to) = in_page.get_mut(i) { *to = p; }
        if !n.looked_at { continue; }
        if is_page && value(n).is_some_and(|v| v.contains("://") && hides(&v)) { return true; }
        if n.kind == UIA_EditControlTypeId.0 && !in_page.get(i).copied().unwrap_or(true) && fields < 3 { fields += 1; if value(n).is_some_and(|v| v.contains('.') && !v.contains(' ') && hides(&v)) { return true; } }
    }
    false
}
/// The same for one that is told of by itself. Its value goes, and so does the thing that would still have it.
pub(crate) fn cover(c: &mut Control, shield: &Shield, is_guarded: bool) {
    if !(c.state.is_secret || matches!(c.kind, Kind::Field | Kind::Combo | Kind::Document | Kind::Spinner | Kind::Other | Kind::Cell) && shield.hides_field(&c.name, &c.auto_id)) { return; }
    c.state.is_secret = true; c.value = None; c.range = None;
    if !is_guarded { c.element = None; }
}

/// What stands on one that does not say what it is called, in the same words as when the whole window is read.
pub(crate) fn words_on(u: &Uia, e: &IUIAutomationElement, window: WinId) -> String {
    let limits = Limits { until: Instant::now() + Duration::from_millis(250), all: 60, stop: wf_base::stop::Stop::new() };
    let (nodes, mut names) = (crate::gather::gather_in(u, e, window, &limits).0, uia::Names::default());
    let mut found: Vec<String> = Vec::new();
    for n in crate::gather::as_they_stand(&nodes, None).into_iter().skip(1).filter_map(|i| nodes.get(i)).filter(|n| n.looked_at && n.kind == UIA_TextControlTypeId.0) {
        let name = uia::control(&n.element, n.fields, Some(n.kind), Some(n.hidden), n.window, &n.made_by, &mut names).name;
        if tree::says_something(&name) && !found.contains(&name) { found.push(name); }
        if found.len() >= tree::WORDS_ON_IT.0 { break; }
    }
    wf_base::text::cut(&found.join(", "), tree::WORDS_ON_IT.1)
}

fn hint(c: &mut Control, more: &IUIAutomationElement) {
    let word = |id| uia::words(more, id, 200).map(|w| wf_base::text::one_line(&w, 120)).filter(|w| tree::says_something(w) && *w != c.name);
    let said = word(UIA_HelpTextPropertyId).or_else(|| word(UIA_FullDescriptionPropertyId)).or_else(|| word(UIA_LegacyIAccessibleDescriptionPropertyId));
    let id = uia::words(more, UIA_AutomationIdPropertyId, 200).unwrap_or_default();
    if said.is_some() { c.hint = said; }
    if c.auto_id.is_empty() && !id.is_empty() { c.auto_id = id.into(); }
    if let Some(n) = uia::number(more, UIA_SizeOfSetPropertyId).filter(|n| *n > 0) { c.count = Some(n as u32); }
}
/// Where something lies that nobody may see, also when only what stands beside it says so.
pub(crate) fn secret_places(nodes: &[Node], window: WinId, title: &str, shield: &Shield) -> Vec<crate::Rect> {
    if !nodes.iter().any(|n| may_hold(n.kind) || n.kind == UIA_DataItemControlTypeId.0) { return Vec::new(); }
    let told = make(nodes.to_vec(), window, title, shield, (None, false)).all.controls.into_iter().filter(|c| c.state.is_secret).map(|c| c.rect);
    let own = nodes.iter().filter(|n| n.looked_at && !n.hidden && (n.is_guarded || is_secret(n, shield))).filter_map(Node::rect);
    told.chain(own).filter(|r| !r.is_empty()).collect()
}
/// `bare` are those of the controls, by their place, that turned out to be secrets when they had been read with all they hold: they do not have themselves any longer.
pub(crate) struct Got { pub all: Arranged, pub address: Option<String>, pub bare: Vec<(usize, crate::Element)> }
/// Nothing in here asks the program anything. `window` is the one that was read: others lie over it.
pub(crate) fn make(nodes: Vec<Node>, window: WinId, title: &str, shield: &Shield, (focus, with_marks): (Option<u64>, bool)) -> Got {
    let mut names = uia::Names::default();
    let trims = [UIA_ScrollBarControlTypeId, UIA_ThumbControlTypeId, UIA_SeparatorControlTypeId, UIA_TitleBarControlTypeId];
    let mut address = None;
    let mut raws: Vec<Raw> = Vec::with_capacity(nodes.len());
    // What Windows tells of for an old program has none, and to be told so takes 0.9 ms each time. What lies in such a one has none either, nor what is of
    // the same kind in one of the same kind, when none of those has had one. In a box beside it there may be one that has.
    let mut without: HashMap<u64, i64> = HashMap::new();
    let mut is_marked: Vec<bool> = Vec::with_capacity(nodes.len());
    let mut twins: HashMap<u64, u32> = HashMap::new();
    for n in nodes {
        // Seen in passing and never looked at: what it is called has not come.
        let is_trim = !n.looked_at || trims.iter().any(|t| t.0 == n.kind);
        let mut c = uia::control(&n.element, n.fields, Some(n.kind), Some(n.hidden), n.window, &n.made_by, &mut names);
        if let Some(r) = n.rect().filter(|_| n.from_inside) { c.rect = r; }
        if let Some(m) = &n.more { hint(&mut c, m); }
        if c.count.is_none() { c.count = n.rows; }
        cover(&mut c, shield, n.is_guarded);
        let like = { let p = n.parent.and_then(|p| raws.get(p)).map(|r| r.control.kind); let box_ = n.parent.filter(|_| p.is_none_or(tree::is_box)); [&n.kind.to_le_bytes(), n.made_by.as_bytes(), &n.window.to_le_bytes(), &p.map_or(0, |p| p as u32 + 1).to_le_bytes(), &box_.map_or(0, |b| b + 1).to_le_bytes()].iter().fold(7, |h, b| tree::mix(h, b)) };
        let is_hopeless = without.get(&like).is_some_and(|n| *n > 1) || n.parent.is_some_and(|p| is_marked.get(p) == Some(&false));
        let mut mark = if is_trim || is_hopeless || !with_marks { None } else { uia::mark_of(&n.element) };
        if !is_trim && !is_hopeless { let many = without.entry(like).or_default(); *many = if mark.is_some() { i64::MIN } else { *many + 1 }; }
        is_marked.push(mark.is_some() || is_trim);
        c.state.has_keyboard = mark.is_some() && mark == focus;
        if address.is_none() && !n.hidden && n.window == window && tree::is_page(&c) { address = c.value.clone(); }
        // Then it is known by where it lies, what it is called, and the how-manieth of its kind it is there.
        if mark.is_none() { let k = [n.parent.and_then(|p| raws.get(p)).and_then(|p: &Raw| p.mark).unwrap_or(0).to_le_bytes().as_slice(), &n.kind.to_le_bytes(), c.name.as_bytes()].iter().fold(7, |h, b| tree::mix(h, b)); let twin = twins.entry(k).or_default(); *twin += 1; mark = Some(tree::mix(k, &twin.to_le_bytes())); }
        raws.push(Raw { control: c, parent: n.parent, mark, cut: n.cut, is_trim, scrolls: n.scrolls, is_the_page: false });
    }
    // How many there are in all is told by the first of them.
    let sets: Vec<(usize, u32)> = raws.iter().filter_map(|r| Some((r.parent?, r.control.count.filter(|_| tree::is_item(r.control.kind))?))).collect();
    for r in raws.iter_mut() { if tree::is_item(r.control.kind) { r.control.count = None; } }
    for (p, n) in sets { if let Some(r) = raws.get_mut(p) && r.control.count.is_none() { r.control.count = Some(n); } }
    // A line in a tree that cannot be ticked at all says the same as one that is half ticked. Where none is ticked or unticked, none can be.
    if !raws.iter().any(|r| r.control.kind == Kind::TreeItem && matches!(r.control.state.ticked, Some(Tri::Yes | Tri::No))) { for r in raws.iter_mut().filter(|r| r.control.kind == Kind::TreeItem) { r.control.state.ticked = None; r.control.can.toggle = false; } }
    hide_pages_behind(&mut raws, window, title);
    // For looking for what is told wrongly. A finished program cannot be made to do this: it is what stands on the screen.
    #[cfg(debug_assertions)]
    if std::env::var_os("WF_EYES_RAW").is_some() { for (i, r) in raws.iter().enumerate() { println!("{i:4} <{:>4} {}{}{} {:?} {:?} {:?} {:?} {} {}", r.parent.map_or(-1, |p| p as i64), if r.is_trim { "-" } else { "" }, if r.control.state.is_out_of_sight { "h" } else { "" }, if r.cut { "…" } else { "" }, r.control.kind, wf_base::text::cut(&r.control.name, 60), r.control.value.as_ref().map(|v| wf_base::text::one_line(v, 40)), r.control.rect, r.control.class, r.control.auto_id); } }
    // The page inside of an inner frame has an address as well. The one that counts is the first that is not left out.
    let first = raws.iter_mut().find(|r| !r.is_trim && !r.control.state.is_out_of_sight && r.control.window == window && tree::is_page(&r.control)).and_then(|r| { r.is_the_page = true; r.control.value.clone() });
    // A program that is made as a page has one too, and it says nothing to anybody.
    let for_people = |a: &String| ["http://", "https://", "file://"].iter().any(|s| a.starts_with(s));
    let mut all = tree::arrange(raws, title);
    // What a field is called may only stand beside it, and then nobody could know before that it is a secret.
    let bare = cover_by_label(&mut all.controls, shield);
    if let Some(p) = &mut all.page { p.address = p.address.take().filter(for_people); }
    Got { all, address: first.or(address).filter(for_people), bare }
}
fn cover_by_label(all: &mut [Control], shield: &Shield) -> Vec<(usize, crate::Element)> {
    let mut bare = Vec::new();
    for (i, c) in all.iter_mut().enumerate().filter(|(_, c)| !c.state.is_secret && (tree::is_field(c.kind) || c.kind == Kind::Cell)) { if shield.hides_field(&c.name, "") { (c.state.is_secret, c.value, c.range) = (true, None, None); bare.extend(c.element.take().map(|e| (i, e))); } }
    bare
}
/// A browser can tell of several pages that all fill the window: those of the other tabs. The one that the title names is the one that is seen.
fn hide_pages_behind(raws: &mut [Raw], window: WinId, title: &str) {
    // What a browser lays over itself, its list of downloads for one, is a page as well.
    let mut pages: Vec<usize> = raws.iter().enumerate().filter(|(_, r)| r.control.window == window && tree::is_page(&r.control) && !r.control.state.is_out_of_sight && !r.control.rect.is_empty()).map(|(i, _)| i).collect();
    // A page in a page is part of it.
    let inside = |raws: &[Raw], i: usize, of: &[usize]| { let mut p = raws.get(i).and_then(|r| r.parent); while let Some(at) = p { if of.contains(&at) { return true; } p = raws.get(at).and_then(|r| r.parent).filter(|n| *n < at); } false };
    let all = pages.clone();
    pages.retain(|p| !inside(raws, *p, &all));
    let Some(seen) = pages.iter().copied().max_by_key(|p| { let c = raws.get(*p).map(|r| &r.control); (c.is_some_and(|c| c.name.chars().count() >= 5 && title.contains(c.name.as_str())), *p) }) else { return };
    let Some(of) = raws.get(seen).map(|r| r.control.rect) else { return };
    for p in pages { if p != seen && let Some(r) = raws.get_mut(p) { let b = r.control.rect.both(&of); let least = (r.control.rect.w as i64 * r.control.rect.h as i64).min(of.w as i64 * of.h as i64); if b.w as i64 * b.h as i64 * 10 >= least * 8 { r.is_trim = true; } } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::raw;
    #[test]
    fn a_page_behind_goes_and_one_that_lies_over_the_window_stays() {
        let page = |over: bool, name: &str, rect| { let mut r = raw(-1, Kind::Document, name, rect); r.control.value = Some("https://a.example/".into()); if over { r.control.window = 8; } r };
        let mut raws = vec![page(true, "Downloads", (500, 90, 280, 300)), page(false, "Other tab", (0, 80, 800, 520)), page(false, "The one seen", (0, 80, 800, 520))];
        hide_pages_behind(&mut raws, 9, "The one seen - Browser");
        assert_eq!(raws.iter().map(|r| r.is_trim).collect::<Vec<_>>(), [false, true, false]);
    }
    /// Only what stands beside it says that it is a secret, so it had been read with all it holds. The thing itself still has that.
    #[test]
    fn what_turns_out_to_be_a_secret_is_not_kept() {
        let _ = windows::core::init_mta();
        let u = Uia::new();
        // Any will do: nothing of it is read.
        let any = crate::Element(unsafe { u.ui().unwrap().GetRootElement() }.unwrap());
        let mut all: Vec<Control> = [(Kind::Field, "Name"), (Kind::Field, "Password"), (Kind::Cell, "PIN code"), (Kind::Button, "Password")].map(|(k, n)| Control { value: Some("hunter2".into()), element: Some(any.clone()), ..tree::tests::control(k, n, (0, 0, 80, 20)) }).into();
        let bare = cover_by_label(&mut all, &Shield::new(&crate::Private::default()));
        assert_eq!(all.iter().map(|c| (c.state.is_secret, c.value.is_some(), c.element.is_some())).collect::<Vec<_>>(), [(false, true, true), (true, false, false), (true, false, false), (false, true, true)]);
        assert_eq!(bare.iter().map(|b| b.0).collect::<Vec<_>>(), [1, 2]);
    }
}
