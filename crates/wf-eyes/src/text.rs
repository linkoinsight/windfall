//! Text as people read it: a document, a field, or all that a window says; and what of it is marked.
use crate::ask::{Late, lock};
use crate::gather::{Basket, Limits, Node, as_they_stand};
use crate::private::Shield;
use crate::uia::{self, Uia};
use crate::{Blind, Control, Eyes, Kind, Of, Rect, WinId, focused, is_in_private_page, read, tree, win};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::{clean, cut};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// So long may a program take to hand over a text. A long document is no reading in passing.
const LONG: Duration = Duration::from_secs(5);

/// As much of it as is wanted, without what nobody sees. A picture in the text is a sign of its own there.
fn tidy(s: &[u16], most: usize) -> Option<String> {
    // Pictures in the text, and signs out of a font of signs, say nothing. Nor do many empty lines.
    let s: String = clean(&String::from_utf16_lossy(s), true).chars().map(|c| if matches!(c, '\u{fffc}' | '\u{e000}'..='\u{f8ff}') { ' ' } else { c }).collect();
    let (mut out, mut empty) = (String::with_capacity(s.len()), 0);
    for l in s.lines() { let l = l.trim_end(); empty = if l.trim().is_empty() { empty + 1 } else { 0 }; if empty > 1 { continue; } out.push_str(if empty > 0 { "" } else { l }); out.push('\n'); }
    let t = cut(out.trim(), most);
    (!t.is_empty()).then_some(t)
}
fn letters(most: usize) -> i32 { (most + 1).min(4_000_000) as i32 }
fn is_secret(e: &IUIAutomationElement, shield: &Shield) -> bool { uia::flag(e, UIA_IsPasswordPropertyId).unwrap_or(false) || shield.hides_field(&uia::words(e, UIA_NamePropertyId, 300).unwrap_or_default(), &uia::words(e, UIA_AutomationIdPropertyId, 200).unwrap_or_default()) }

/// A page gives its text with what stands in its fields. When one of them is a secret, or nobody can say in time, the text is put together
/// from its parts instead, without that.
fn holds_secrets(u: &Uia, e: &IUIAutomationElement, text: &IUIAutomationTextPattern, shield: &Shield) -> windows::core::Result<bool> {
    let ui = u.ui()?;
    let is = |p: UIA_PROPERTY_ID, v: VARIANT| unsafe { ui.CreatePropertyCondition(p, &v) };
    let kind = |k: UIA_CONTROLTYPE_ID| is(UIA_ControlTypePropertyId, k.0.into());
    // Of the kinds that a page has made up only those that hold something: on some pages every box is one.
    let holds = unsafe { ui.CreateOrCondition(&is(UIA_IsValuePatternAvailablePropertyId, true.into())?, &is(UIA_IsPasswordPropertyId, true.into())?) }?;
    let made_up = unsafe { ui.CreateAndCondition(&kind(UIA_CustomControlTypeId)?, &holds) }?;
    let fields = unsafe { ui.CreateOrCondition(&ui.CreateOrCondition(&kind(UIA_EditControlTypeId)?, &made_up)?, &ui.CreateOrCondition(&kind(UIA_ComboBoxControlTypeId)?, &kind(UIA_SpinnerControlTypeId)?)?) }?;
    let found = unsafe { e.FindAllBuildCache(TreeScope_Subtree, &fields, &u.label()?) }?;
    for i in 0..unsafe { found.Length() }? {
        let field = unsafe { found.GetElement(i) }?;
        // One that is asked for by itself has no place in its own text, and whoever asked has looked at it already.
        let is_itself = || unsafe { ui.CompareElements(e, &field) }.is_ok_and(|s| s.as_bool());
        let is_usable = || !is_itself() && !uia::flag(&field, UIA_IsOffscreenPropertyId).unwrap_or(false) && uia::flag(&field, UIA_IsEnabledPropertyId).unwrap_or(true);
        if is_secret(&field, shield) || uia::words(&field, UIA_NamePropertyId, 8).is_none_or(|n| n.trim().is_empty()) && is_secret_by(before(text, &field).ok().as_deref(), is_usable, shield) { return Ok(true); }
    }
    Ok(false)
}
/// By what stands before it. Where nobody can say that, one that is seen and can be used may hold anything.
fn is_secret_by(before: Option<&str>, is_usable: impl Fn() -> bool, shield: &Shield) -> bool { before.map_or_else(is_usable, |b| shield.hides_field(b, "")) }
/// What stands on the line before a field that does not say what it is called. An error means that it is no part of the text.
fn before(text: &IUIAutomationTextPattern, field: &IUIAutomationElement) -> windows::core::Result<String> {
    let r = unsafe { text.RangeFromChild(field)?.Clone()? };
    unsafe { r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start)?; r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -80)?; }
    let t = String::from_utf16_lossy(&unsafe { r.GetText(200) }?);
    Ok(t.lines().map(str::trim).rfind(|l| tree::says_something(l)).unwrap_or_default().to_string())
}
/// It holds what nobody may see, or nobody can say that it does not.
struct Secret;
/// The text of a document or a field that has one.
fn written_in(u: &Uia, e: &IUIAutomationElement, shield: &Shield, most: usize) -> Result<Option<String>, Secret> {
    if is_secret(e, shield) { return Err(Secret); }
    // A page with nothing in it gives its address as its text.
    let is_address = |t: &str| t.contains("://") && !t.contains(char::is_whitespace) && uia::number(e, UIA_ControlTypePropertyId).or_else(|| unsafe { e.CurrentControlType() }.ok().map(|k| k.0)) == Some(UIA_DocumentControlTypeId.0);
    if let Ok(p) = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) } {
        if uia::is_web(e) && holds_secrets(u, e, &p, shield).unwrap_or(true) { return Err(Secret); }
        if let Some(t) = unsafe { p.DocumentRange().and_then(|r| r.GetText(letters(most))) }.ok().and_then(|t| tidy(&t, most)).filter(|t| !is_address(t)) { return Ok(Some(t)); }
    }
    let Ok(v) = (unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()) }) else { return Ok(None) };
    Ok(tidy(v.get(..v.len().min(most.saturating_mul(2))).unwrap_or(&v), most).filter(|t| !is_address(t)))
}
/// What each thing says, one to a line, those in a row beside each other. With `of` only what lies in that one, and not what it is called: the title of
/// a page does not stand in the page.
/// `secret` is where those lie of which that is known only from what stands beside them.
fn said(u: &Uia, nodes: &[Node], of: Option<usize>, title: &str, (shield, secret): (&Shield, &[Rect]), most: usize) -> String {
    let (mut names, mut out, mut used) = (uia::Names::default(), String::new(), 0);
    let trims = [UIA_ScrollBarControlTypeId, UIA_ThumbControlTypeId, UIA_SeparatorControlTypeId, UIA_TitleBarControlTypeId];
    let mut gone = vec![false; nodes.len()];
    let mut kinds = vec![Kind::Other; nodes.len()];
    // What was said last, so that a button and the word on it are one thing.
    let mut last: Vec<String> = Vec::new();
    for i in as_they_stand(nodes, of) {
        let Some(n) = nodes.get(i) else { continue };
        let is_out = n.parent.is_some_and(|p| gone.get(p).copied().unwrap_or(false)) || trims.iter().any(|t| t.0 == n.kind);
        if is_out && let Some(g) = gone.get_mut(i) { *g = true; }
        let mut c = uia::control(&n.element, if n.looked_at { n.fields } else { &[] }, Some(n.kind), Some(n.hidden), n.window, &n.made_by, &mut names);
        if let Some(k) = kinds.get_mut(i) { *k = c.kind; }
        if is_out || !n.looked_at || used > most { continue; }
        read::cover(&mut c, shield, n.is_guarded);
        if (tree::is_field(c.kind) || matches!(c.kind, Kind::Cell | Kind::Row)) && n.rect().is_some_and(|r| secret.contains(&r)) { (c.state.is_secret, c.value) = (true, None); }
        // The dots in it say how long it is.
        if c.state.is_secret && let Some(g) = gone.get_mut(i) { *g = true; }
        let mut say = Vec::new();
        if tree::says_something(&c.name) && c.name != title && of != Some(i) { say.push(c.name.clone()); }
        if let Some(v) = c.value.filter(|v| !v.is_empty() && *v != c.name && !v.contains("://") && !c.state.is_secret) {
            // Only its beginning was brought home.
            let whole = if v.chars().count() >= uia::VALUE { written_in(u, &n.element, shield, most).ok().flatten() } else { None };
            say.push(whole.unwrap_or(v));
        }
        let say = say.join(": ");
        if say.is_empty() || last.iter().any(|l| *l == say || l.len() > say.len() && l.contains(&say)) { continue; }
        let beside = matches!(c.kind, Kind::Cell | Kind::Header) || n.parent.and_then(|p| kinds.get(p)).is_some_and(|k| matches!(k, Kind::Row | Kind::ListItem));
        if !out.is_empty() { out.push(if beside { '\t' } else { '\n' }); }
        out.push_str(&say);
        used += say.chars().count() + 1;
        if last.len() > 3 { last.remove(0); }
        last.push(say);
    }
    cut(&out, most)
}
/// The document that fills most of the window, when there is one: of several pages the one that the title names.
fn main_document(nodes: &[Node], window: WinId, title: &str) -> Option<usize> {
    let all = win::rect(win::hwnd(window));
    let size = |r: Rect| r.w as i64 * r.h as i64;
    nodes.iter().enumerate().filter(|(_, n)| n.looked_at && !n.hidden && n.window == window && [UIA_DocumentControlTypeId, UIA_EditControlTypeId].iter().any(|k| k.0 == n.kind)).filter_map(|(i, n)| {
        let seen = size(n.rect()?.both(&all));
        let is_named = uia::words(&n.element, UIA_NamePropertyId, 200).is_some_and(|w| w.chars().count() >= 5 && title.contains(w.as_str()));
        (seen * 100 >= size(all) * 30).then_some((is_named, seen, i))
    }).max_by_key(|n| (n.0, n.1)).map(|n| n.2)
}
/// What is marked in one that has a text. Some(None) when nothing is, and None when it has no text.
fn marked_in(u: &Uia, e: &IUIAutomationElement, shield: &Shield, most: usize) -> Option<Option<String>> {
    let p = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.ok()?;
    let ranges = unsafe { p.GetSelection() }.ok()?;
    let mut out = String::new();
    for i in 0..unsafe { ranges.Length() }.unwrap_or(0).min(200) {
        let Ok(r) = (unsafe { ranges.GetElement(i) }) else { continue };
        let Some(t) = unsafe { r.GetText(letters(most)) }.ok().and_then(|t| tidy(&t, most)) else { continue };
        // A mark across a whole page takes with it what stands in its fields.
        if uia::is_web(e) && !is_field(e) && holds_secrets(u, e, &p, shield).unwrap_or(true) { return Some(None); }
        if !out.is_empty() { out.push('\n'); }
        out.push_str(&t);
        if out.chars().count() >= most { break; }
    }
    Some((!out.is_empty()).then(|| cut(&out, most)))
}
fn is_field(e: &IUIAutomationElement) -> bool { uia::number(e, UIA_ControlTypePropertyId) == Some(UIA_EditControlTypeId.0) }

impl Eyes {
    /// The text that is marked, wherever the keyboard is. None when nothing is, and when it stands in a field nobody may read. Some programs
    /// tell nobody what is marked in them; there only copying helps.
    pub fn marked_text(&self, most: usize) -> Option<String> {
        let front = self.front().filter(|w| !w.is_private)?;
        if most == 0 || self.shut_out().is_some() { return None; }
        let (shield, id, is_known) = (self.shield(), front.id, self.is_page_known(front.id));
        self.inner.askers.ask(win::thread(win::hwnd(id)).1, Duration::from_millis(1200), &Stop::new(), move |u| {
            let (w, whole) = (unsafe { u.ui().ok()?.RawViewWalker() }.ok()?, u.whole().ok()?);
            let mut at = focused(u, id, &whole)?;
            if !is_known && is_in_private_page(u, &at, id, &shield) { return None; }
            for step in 0..12 {
                if is_secret(&at, &shield) { return None; }
                match marked_in(u, &at, &shield, most) {
                    Some(Some(t)) => return Some(t),
                    // In the field itself nothing is marked, and then nothing is anywhere.
                    Some(None) if step == 0 && is_field(&at) => return None,
                    _ => {}
                }
                at = unsafe { w.GetParentElementBuildCache(&at, &whole) }.ok()?;
            }
            None
        }).ok().flatten()
    }
    /// All that can be read in a window or in one control, in reading order, also what is out of sight.
    pub fn text(&self, of: Of, most: usize, stop: &Stop) -> Result<String, Blind> {
        let (window, control) = match of { Of::Window(id) => (id, None), Of::Control(c) => (win::id_of(win::root(win::hwnd(c.window))), Some(c)) };
        let w = self.may_look(window)?;
        if control.is_some_and(|c| c.state.is_secret) { return Err(Blind::Private); }
        let shield = self.shield();
        let pid = win::thread(win::hwnd(window)).1;
        let late = |l| match l { Late::Stopped => Blind::Stopped, _ => Blind::Stuck };
        let mut is_there = true;
        let (got, is_all, black) = match control {
            Some(c) => {
                let Some(e) = c.element.clone() else { return Ok(cut(c.value.as_deref().unwrap_or(&c.name), most)) };
                let is_known = self.is_page_known(window);
                let (own, title, limits) = (c.window, w.title.clone(), Limits { until: Instant::now() + LONG * 6 / 10, all: 6000, stop: stop.clone() });
                let read = self.inner.askers.ask(pid, LONG, stop, move |u| {
                    let Some(e) = crate::without_value(u, &e) else { return Ok(None) };
                    // Its page may have become another one since it was read, also one that is called the same.
                    if !is_known && is_in_private_page(u, e.of(), window, &shield) { return Err(crate::is_private_by_name(u, window)); }
                    if is_secret(e.of(), &shield) { return Ok(None); }
                    Ok(written_in(u, e.of(), &shield, most).ok().flatten().or_else(|| { let nodes = crate::gather::gather_in(u, e.of(), own, &limits).0; Some(said(u, &nodes, None, &title, (&shield, &read::secret_places(&nodes, own, &title, &shield)), most)) }))
                }).map_err(late)?.map_err(|is_all| { self.hide_page(&w, is_all); Blind::Private })?;
                match read { Some(t) if !t.is_empty() => (t, true, Vec::new()), Some(_) => (cut(&c.name, most), true, Vec::new()), None => return Err(if self.again(c).is_some_and(|c| c.state.is_secret) { Blind::Private } else { Blind::Gone }) }
            }
            None => {
                let basket = Arc::new(Basket::default());
                let (inner, title, until) = (basket.clone(), w.title.clone(), Instant::now() + LONG * 6 / 10);
                let is_all = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let all = is_all.clone();
                let (limits, id, in_vain) = (Limits { until, all: 6000, stop: stop.clone() }, w.id, self.inner.in_vain.clone());
                let (got, came) = self.inner.askers.ask(pid, LONG, stop, move |u| {
                    let whole = read::read(u, id, &[], &inner, &limits, &shield, (&in_vain, read::FOR_TEXT)).unwrap_or(false);
                    let (is_browser, is_there) = (read::pages(id) == read::Pages::Is, whole || read::has_page(&inner, 0, id));
                    let nodes = std::mem::take(&mut *lock(&inner.nodes));
                    if read::is_private_page(&nodes, &shield) { all.store(read::is_private_window(&nodes), std::sync::atomic::Ordering::SeqCst); return None; }
                    // Beside something else that is open in the browser the page may be small.
                    let main = main_document(&nodes, id, &title).or_else(|| read::seen_pages(&nodes, 0, id).first().copied().filter(|_| is_browser));
                    // What stands in the picture of a page that has told of nothing may be anything, also what nobody may see.
                    if is_browser && (main.is_none() || !is_there) { return Some(((String::new(), true, Vec::new()), false)); }
                    let black = read::secret_places(&nodes, id, &title, &shield);
                    let may_say_all = |n: &&Node| black.is_empty() || !uia::is_web(&n.element) && n.rect().is_none_or(|r| !black.contains(&r));
                    let written = main.and_then(|i| nodes.get(i)).filter(may_say_all).map_or(Ok(None), |n| written_in(u, &n.element, &shield, most));
                    if let Ok(Some(t)) = written { return Some(((t, true, Vec::new()), true)); }
                    // What the browser's own buttons say is not what stands in the page.
                    let t = said(u, &nodes, main.filter(|_| is_browser), &title, (&shield, &black), most);
                    // Where something is that nobody may see, and that perhaps was not found, no picture is read.
                    let is_all = is_browser && (written.is_err() || !black.is_empty() || main.and_then(|m| nodes.get(m)).is_some_and(read::is_blank));
                    Some(((t, is_all, black), true))
                }).map_err(late)?.ok_or_else(|| { self.hide_page(&w, is_all.load(std::sync::atomic::Ordering::SeqCst)); Blind::Private })?;
                is_there = came;
                if came && !got.0.is_empty() { lock(&self.inner.in_vain).came(w.id); }
                got
            }
        };
        // It may have become another while it was read.
        let w = self.may_look(window)?;
        if !is_there { return Err(Blind::Failed("the page in it has not come yet".into())); }
        // Next to nothing in a whole window: then it draws its text itself.
        if is_all || got.chars().count() > 60 { return Ok(got); }
        let mut seen = self.words_in_window(&w, &black, LONG, stop)?;
        if read::pages(w.id) == read::Pages::Is {
            let page = win::children(win::hwnd(w.id)).into_iter().filter(|h| win::class(*h) == read::PAGE && win::is_visible(*h)).map(win::rect).max_by_key(|r| r.w as i64 * r.h as i64).unwrap_or_default();
            seen.retain(|c| page.has(c.rect.middle().0, c.rect.middle().1));
        }
        let mut out = String::new();
        let mut last: Option<&Control> = None;
        for c in &seen { if let Some(l) = last { out.push(if c.rect.y < l.rect.bottom() - l.rect.h / 2 { '\t' } else { '\n' }); } out.push_str(&c.name); last = Some(c); }
        Ok(if out.len() > got.len() { cut(&out, most) } else { got })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_field_of_which_nobody_says_what_stands_before_it() {
        let shield = Shield::new(&crate::Private::default());
        // One that is seen and can be used may hold anything. One that is not is on every other page, and says nothing.
        assert!(is_secret_by(None, || true, &shield) && !is_secret_by(None, || false, &shield));
        assert!(is_secret_by(Some("Password:"), || false, &shield) && !is_secret_by(Some("Name:"), || true, &shield));
    }
    /// Asked for by itself, a field has no place in its own text, and is no secret for that. It has to be seen: only with WINDFALL_SCREEN_TESTS.
    #[test]
    fn a_field_without_a_label_is_no_secret_to_itself() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { return; }
        let _ = windows::core::init_mta();
        let (tell, hear) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let top = CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("STATIC"), windows::core::w!("Around it"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 40, 500, 300, None, None, None, None).unwrap();
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("EDIT"), windows::core::w!("What was written there"), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 10, 10, 400, 30, Some(top), None, None, None).unwrap();
            tell.send(crate::win::id_of(h)).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 { DispatchMessageW(&m); }
        });
        let h = crate::win::hwnd(hear.recv().unwrap());
        std::thread::sleep(Duration::from_millis(300));
        let (u, shield) = (Uia::new(), Shield::new(&crate::Private::default()));
        let e = unsafe { u.ui().unwrap().ElementFromHandleBuildCache(h, &u.whole().unwrap()) }.unwrap();
        let p = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.unwrap();
        println!("   out of sight {:?}, called {:?}, before it {:?}", uia::flag(&e, UIA_IsOffscreenPropertyId), uia::words(&e, UIA_NamePropertyId, 80), before(&p, &e));
        assert!(matches!(holds_secrets(&u, &e, &p, &shield), Ok(false)));
    }
}
