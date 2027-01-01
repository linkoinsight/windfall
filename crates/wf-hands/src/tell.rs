//! What a control can be told through UI Automation: pressed, ticked, chosen, opened, filled in. The mouse and the keyboard stay where they are.
//!
//! Each is put by a thread that can be left behind. A press that has not come back may still be done: it opens a question, for one, and comes
//! back when that is answered. So a late answer is never a reason to press again.
use crate::aside::{Asked, Late, ask};
use std::time::Duration;
use wf_base::stop::Stop;
use wf_eyes::Element;
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Error, HRESULT, Interface, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    /** As a button is pressed. */ Press, /** The one chosen of several. */ Choose, /** No longer chosen. */ Leave, /** On to its next state. */ Toggle, Open, Fold,
    /** What it says of itself that it does when it is pressed. */ Default, Value(String), Number(f64), /** Gets the keyboard. */ Focus, /** Comes into view. */ Show, /** A line of a long list that is only made when it is needed. */ Realize,
    /** Across and down, in percent; -1 leaves that as it is. */ ScrollTo(f64, f64), /** So many pages down, or up when less than nothing. */ Page(i32), /** Its text is marked, all of it. */ MarkAll, /** Its cursor goes behind all of its text. */ ToEnd,
}
/// Why it was not done.
#[derive(Debug, Clone, PartialEq)]
pub enum No { /** It takes no such order. */ Cannot, Off, Gone, /** It has not answered in time, and may do it yet. */ Late, Stopped, Failed(String) }

const NOT_ENABLED: HRESULT = HRESULT(0x80040200u32 as i32);
const NOT_THERE: HRESULT = HRESULT(0x80040201u32 as i32);
/// It runs on, but nobody waited for it any longer.
const TIMEOUT: [HRESULT; 2] = [HRESULT(0x80131505u32 as i32), HRESULT(0x800705B4u32 as i32)];
/// What the program had thrown when it was told something that is not so just now.
const NOT_NOW: HRESULT = HRESULT(0x80131509u32 as i32);
/// The connection to the program has broken off, mostly because it is no more.
const CUT_OFF: [HRESULT; 4] = [HRESULT(0x800706BAu32 as i32), HRESULT(0x800706BEu32 as i32), HRESULT(0x80010108u32 as i32), HRESULT(0x80010012u32 as i32)];

fn no(e: Error) -> No {
    let c = e.code();
    if c.is_ok() { No::Cannot } else if c == NOT_ENABLED { No::Off } else if c == NOT_THERE || CUT_OFF.contains(&c) { No::Gone } else if TIMEOUT.contains(&c) { No::Late } else if c == NOT_NOW { No::Failed("it does not take that just now".into()) } else { let m = e.message(); No::Failed(if m.is_empty() { format!("error {:x}", c.0) } else { m }) }
}
/// This thread's end of UI Automation, made once: to make one costs more than most of what it is asked.
fn ui() -> Option<IUIAutomation> {
    thread_local! { static UI: std::cell::OnceCell<IUIAutomation> = const { std::cell::OnceCell::new() }; }
    UI.with(|u| {
        if let Some(u) = u.get() { return Some(u.clone()); }
        let new: IUIAutomation = unsafe { windows::Win32::System::Com::CoCreateInstance(&CUIAutomation8, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER) }.ok()?;
        // Without the first Windows gives a control the keyboard before it is told to do anything.
        if let Ok(n) = new.cast::<IUIAutomation2>() { unsafe { let _ = n.SetAutoSetFocus(false); let _ = n.SetConnectionTimeout(400); let _ = n.SetTransactionTimeout(2000); } }
        let _ = u.set(new.clone());
        Some(new)
    })
}
fn has<T: Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Result<T> { unsafe { e.GetCurrentPatternAs::<T>(id) } }

fn put(e: &IUIAutomationElement, o: &Order) -> Result<()> {
    unsafe {
        match o {
            Order::Press => has::<IUIAutomationInvokePattern>(e, UIA_InvokePatternId)?.Invoke(),
            Order::Choose => has::<IUIAutomationSelectionItemPattern>(e, UIA_SelectionItemPatternId)?.Select(),
            Order::Leave => has::<IUIAutomationSelectionItemPattern>(e, UIA_SelectionItemPatternId)?.RemoveFromSelection(),
            Order::Toggle => has::<IUIAutomationTogglePattern>(e, UIA_TogglePatternId)?.Toggle(),
            Order::Open => has::<IUIAutomationExpandCollapsePattern>(e, UIA_ExpandCollapsePatternId)?.Expand(),
            Order::Fold => has::<IUIAutomationExpandCollapsePattern>(e, UIA_ExpandCollapsePatternId)?.Collapse(),
            Order::Default => { let p = has::<IUIAutomationLegacyIAccessiblePattern>(e, UIA_LegacyIAccessiblePatternId)?; if p.CurrentDefaultAction()?.is_empty() { return Err(Error::empty()); } p.DoDefaultAction() }
            Order::Value(v) => has::<IUIAutomationValuePattern>(e, UIA_ValuePatternId)?.SetValue(&BSTR::from(v.as_str())),
            Order::Number(n) => has::<IUIAutomationRangeValuePattern>(e, UIA_RangeValuePatternId)?.SetValue(*n),
            Order::Focus => e.SetFocus(),
            Order::Show => has::<IUIAutomationScrollItemPattern>(e, UIA_ScrollItemPatternId)?.ScrollIntoView(),
            Order::Realize => has::<IUIAutomationVirtualizedItemPattern>(e, UIA_VirtualizedItemPatternId)?.Realize(),
            Order::ScrollTo(x, y) => has::<IUIAutomationScrollPattern>(e, UIA_ScrollPatternId)?.SetScrollPercent(*x, *y),
            Order::Page(n) => { let p = has::<IUIAutomationScrollPattern>(e, UIA_ScrollPatternId)?; for _ in 0..n.unsigned_abs().min(200) { p.Scroll(ScrollAmount_NoAmount, if *n < 0 { ScrollAmount_LargeDecrement } else { ScrollAmount_LargeIncrement })?; } Ok(()) }
            Order::MarkAll => has::<IUIAutomationTextPattern>(e, UIA_TextPatternId)?.DocumentRange()?.Select(),
            Order::ToEnd => { let r = has::<IUIAutomationTextPattern>(e, UIA_TextPatternId)?.DocumentRange()?; r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End)?; r.Select() }
        }
    }
}

/// Puts it and comes back at once, so that somebody can look meanwhile at what it causes.
pub fn begin(e: &Element, o: Order) -> Asked<std::result::Result<(), No>> { let e = e.clone(); ask(move || { let e = e; put(&e.0, &o).map_err(no) }) }
pub fn answer(a: &Asked<std::result::Result<(), No>>, most: Duration, stop: &Stop) -> std::result::Result<(), No> { match a.wait(most, stop) { Ok(r) => r, Err(Late::Stopped) => Err(No::Stopped), Err(Late::TooLong) => Err(No::Late) } }
/// Longer than this no control needs for something that is only a state of its own.
pub const MOST: Duration = Duration::from_millis(1500);
pub fn tell(e: &Element, o: Order, stop: &Stop) -> std::result::Result<(), No> { if stop.is_set() { return Err(No::Stopped); } answer(&begin(e, o), MOST, stop) }

/// It can be moved down or to the side.
fn moves(e: &IUIAutomationElement) -> Option<bool> { unsafe { let p = has::<IUIAutomationScrollPattern>(e, UIA_ScrollPatternId).ok()?; Some(p.CurrentVerticallyScrollable().is_ok_and(|b| b.as_bool()) || p.CurrentHorizontallyScrollable().is_ok_and(|b| b.as_bool())) } }
pub fn can_scroll(e: &Element, stop: &Stop) -> bool { let e = e.clone(); ask(move || { let e = e; moves(&e.0) }).wait(Duration::from_millis(600), stop).ok().flatten() == Some(true) }
/// The nearest thing around it, or itself, that can be scrolled down, and where it stands. A reading leaves out most boxes that only hold others.
pub fn scroller_of(e: &Element, stop: &Stop) -> Option<(Element, wf_eyes::Rect)> {
    let e = e.clone();
    ask(move || unsafe {
        let e = e;
        let walk = ui()?.ControlViewWalker().ok()?;
        let mut at = e.0.clone();
        for _ in 0..40 {
            if has::<IUIAutomationScrollPattern>(&at, UIA_ScrollPatternId).and_then(|p| p.CurrentVerticallyScrollable()).is_ok_and(|b| b.as_bool()) { let r = at.CurrentBoundingRectangle().ok()?; return Some((Element(at), wf_eyes::Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))); }
            at = walk.GetParentElement(&at).ok()?;
        }
        None
    }).wait(MOST, stop).ok().flatten()
}
/// How far down it is and how much of it is seen, both in percent. None when it cannot be scrolled down.
pub fn scrolled(e: &Element, stop: &Stop) -> Option<(f64, f64)> {
    let e = e.clone();
    ask(move || { let e = e; unsafe { let p = has::<IUIAutomationScrollPattern>(&e.0, UIA_ScrollPatternId).ok()?; if !p.CurrentVerticallyScrollable().ok()?.as_bool() { return None; } Some((p.CurrentVerticalScrollPercent().ok()?, p.CurrentVerticalViewSize().ok()?)) } }).wait(MOST, stop).ok().flatten()
}
/// The line of a list that is called so, also one that is not made yet because it is far out of sight.
pub fn line_of(list: &Element, name: &str, stop: &Stop) -> Option<Element> {
    let (e, name) = (list.clone(), name.to_string());
    ask(move || {
        let e = e;
        unsafe {
            let p = has::<IUIAutomationItemContainerPattern>(&e.0, UIA_ItemContainerPatternId).ok()?;
            let i = p.FindItemByProperty(None, UIA_NamePropertyId, &windows::Win32::System::Variant::VARIANT::from(BSTR::from(name.as_str()))).ok()?;
            if let Ok(v) = has::<IUIAutomationVirtualizedItemPattern>(&i, UIA_VirtualizedItemPatternId) { let _ = v.Realize(); }
            Some(Element(i))
        }
    }).wait(MOST, stop).ok().flatten()
}
/// The lines that a list or a drop-down has in itself and that can be chosen by an order. What shows them on the screen may be another thing, which cannot.
pub struct Line { pub e: Element, pub name: String }
pub fn lines(list: &Element, stop: &Stop) -> Vec<Line> {
    let e = list.clone();
    ask(move || unsafe {
        let e = e;
        let u = ui()?;
        let r = u.CreateCacheRequest().ok()?;
        r.AddProperty(UIA_NamePropertyId).ok()?;
        let is = u.CreatePropertyCondition(UIA_ControlTypePropertyId, &windows::Win32::System::Variant::VARIANT::from(UIA_ListItemControlTypeId.0)).ok()?;
        let can = u.CreatePropertyCondition(UIA_IsSelectionItemPatternAvailablePropertyId, &windows::Win32::System::Variant::VARIANT::from(true)).ok()?;
        let all = e.0.FindAllBuildCache(TreeScope_Descendants, &u.CreateAndCondition(&is, &can).ok()?, &r).ok()?;
        Some((0..all.Length().ok()?.min(2000)).filter_map(|i| { let e = all.GetElement(i).ok()?; Some(Line { name: String::from_utf16_lossy(&e.CachedName().ok()?), e: Element(e) }) }).collect())
    }).wait(MOST, stop).ok().flatten().unwrap_or_default()
}
/// Whether it is the chosen one. None when it does not say.
pub fn is_chosen(e: &Element, stop: &Stop) -> Option<bool> {
    let e = e.clone();
    ask(move || { let e = e; unsafe { has::<IUIAutomationSelectionItemPattern>(&e.0, UIA_SelectionItemPatternId).ok()?.CurrentIsSelected() }.ok().map(|b| b.as_bool()) }).wait(Duration::from_millis(600), stop).ok().flatten()
}
/// The names of the lines a list tells of just now, and whether each is in sight. Many tell of some that are not: the first ones, the one that is chosen.
pub fn rows(list: &Element, stop: &Stop) -> Vec<(String, bool)> {
    let e = list.clone();
    ask(move || unsafe {
        let e = e;
        let u = ui()?;
        let r = u.CreateCacheRequest().ok()?;
        r.AddProperty(UIA_NamePropertyId).ok()?;
        r.AddProperty(UIA_IsOffscreenPropertyId).ok()?;
        let is = |k: UIA_CONTROLTYPE_ID| u.CreatePropertyCondition(UIA_ControlTypePropertyId, &windows::Win32::System::Variant::VARIANT::from(k.0));
        let any = u.CreateOrCondition(&u.CreateOrCondition(&is(UIA_ListItemControlTypeId).ok()?, &is(UIA_DataItemControlTypeId).ok()?).ok()?, &is(UIA_TreeItemControlTypeId).ok()?).ok()?;
        let all = e.0.FindAllBuildCache(TreeScope_Descendants, &any, &r).ok()?;
        Some((0..all.Length().ok()?.min(300)).filter_map(|i| { let e = all.GetElement(i).ok()?; Some((String::from_utf16_lossy(&e.CachedName().ok()?), !e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()))) }).collect())
    }).wait(Duration::from_millis(1500), stop).ok().flatten().unwrap_or_default()
}
/// All in a window with these words in their name, also what is far out of sight, in the order they stand. Only for windows that are made as a page:
/// others may have a sheet in them with a million cells, and would be busy for minutes.
pub struct Named { pub e: Element, pub name: String, /** It only says something. */ pub is_text: bool, /** It does what it is called. */ pub is_button: bool }
pub fn named(window: isize, words: &str, stop: &Stop) -> Vec<Named> {
    let words = words.to_string();
    ask(move || unsafe {
        let u = ui()?;
        let r = u.CreateCacheRequest().ok()?;
        for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId] { r.AddProperty(p).ok()?; }
        let has = u.CreatePropertyConditionEx(UIA_NamePropertyId, &windows::Win32::System::Variant::VARIANT::from(BSTR::from(words.as_str())), PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0)).ok()?;
        let all = u.ElementFromHandle(crate::win::hwnd(window)).ok()?.FindAllBuildCache(TreeScope_Descendants, &has, &r).ok()?;
        Some((0..all.Length().ok()?.min(300)).filter_map(|i| {
            let e = all.GetElement(i).ok()?;
            let kind = e.CachedControlType().ok()?;
            Some(Named { name: String::from_utf16_lossy(&e.CachedName().ok()?), is_text: [UIA_TextControlTypeId, UIA_GroupControlTypeId, UIA_PaneControlTypeId, UIA_ImageControlTypeId, UIA_HeaderControlTypeId, UIA_DocumentControlTypeId, UIA_WindowControlTypeId].contains(&kind), is_button: [UIA_ButtonControlTypeId, UIA_MenuItemControlTypeId, UIA_SplitButtonControlTypeId].contains(&kind), e: Element(e) })
        }).collect())
    }).wait(Duration::from_millis(2500), stop).ok().flatten().unwrap_or_default()
}
/// Where it stands on the screen.
pub fn rect(e: &Element, stop: &Stop) -> Option<wf_eyes::Rect> { let e = e.clone(); ask(move || { let e = e; unsafe { e.0.CurrentBoundingRectangle() }.ok().map(|r| wf_eyes::Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)) }).wait(Duration::from_millis(400), stop).ok().flatten() }
/// Whether its cursor stands behind all of its text, with nothing marked.
pub fn is_at_end(e: &Element, stop: &Stop) -> bool {
    let e = e.clone();
    ask(move || {
        let e = e;
        unsafe {
            let p = has::<IUIAutomationTextPattern>(&e.0, UIA_TextPatternId).ok()?;
            let r = p.GetSelection().ok().filter(|a| a.Length().is_ok_and(|n| n == 1))?.GetElement(0).ok()?;
            let all = p.DocumentRange().ok()?;
            Some(r.CompareEndpoints(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End).ok()? == 0 && r.CompareEndpoints(TextPatternRangeEndpoint_End, &all, TextPatternRangeEndpoint_End).ok()? == 0)
        }
    }).wait(Duration::from_millis(400), stop).ok().flatten() == Some(true)
}
/// Whether there is text marked in it, and what lies right before the cursor. None when it does not tell.
pub fn cursor(e: &Element, stop: &Stop) -> Option<(bool, Option<char>)> {
    let e = e.clone();
    ask(move || {
        let e = e;
        unsafe {
            let p = has::<IUIAutomationTextPattern>(&e.0, UIA_TextPatternId).ok()?;
            let all = p.GetSelection().ok()?;
            if all.Length().ok()? == 0 { return None; }
            let r = all.GetElement(0).ok()?;
            let marked = r.CompareEndpoints(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End).ok()? != 0;
            let b = r.Clone().ok()?;
            b.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start).ok()?;
            let moved = b.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).ok()?;
            let before = if moved == 0 { None } else { String::from_utf16_lossy(&b.GetText(2).ok()?).chars().next_back() };
            Some((marked, before))
        }
    }).wait(Duration::from_millis(400), stop).ok().flatten()
}
/// All it holds, up to so many letters. None when it does not tell.
pub fn text_of(e: &Element, most: usize, stop: &Stop) -> Option<String> {
    let e = e.clone();
    ask(move || {
        let e = e;
        unsafe {
            let value = has::<IUIAutomationValuePattern>(&e.0, UIA_ValuePatternId).and_then(|p| p.CurrentValue()).ok().map(|b| String::from_utf16_lossy(&b));
            // An empty value can also mean that it has to be asked in the other way. Not in a page: there an empty field says its own name.
            let is_page = e.0.CurrentFrameworkId().is_ok_and(|f| PAGES.contains(&String::from_utf16_lossy(&f).as_str()));
            if let Some(v) = value.as_ref().filter(|v| is_page || !v.is_empty()) { return Some(wf_base::text::cut(v, most)); }
            let text = has::<IUIAutomationTextPattern>(&e.0, UIA_TextPatternId).and_then(|p| p.DocumentRange()).and_then(|r| r.GetText(i32::try_from(most).unwrap_or(-1))).ok().map(|b| String::from_utf16_lossy(&b).replace('\u{fffc}', ""));
            if is_page && text.is_some() && text == e.0.CurrentName().ok().map(|n| String::from_utf16_lossy(&n)) && first_in(&e.0).is_none() { return Some(String::new()); }
            text.or(value)
        }
    }).wait(MOST, stop).ok().flatten()
}
/// Its own window, when it is one: so it is in programs of the older kind. Mostly it was told of when the control was read, and is not asked again.
pub fn native(e: &Element) -> Option<windows::Win32::Foundation::HWND> {
    if let Ok(h) = unsafe { e.0.CachedNativeWindowHandle() } { return (!h.is_invalid()).then_some(h); }
    let e = e.clone();
    let h = ask(move || { let e = e; unsafe { e.0.CurrentNativeWindowHandle() }.ok().map(|h| h.0 as isize) }).wait(Duration::from_millis(400), &Stop::new()).ok().flatten()?;
    (h != 0).then_some(windows::Win32::Foundation::HWND(h as *mut _))
}
/// The window of what it lies in: a line of an older list is none itself.
pub fn native_around(e: &Element, stop: &Stop) -> Option<windows::Win32::Foundation::HWND> {
    let e = e.clone();
    let h = ask(move || { let e = e; unsafe { ui()?.ControlViewWalker().ok()?.GetParentElement(&e.0).ok()?.CurrentNativeWindowHandle() }.ok().map(|h| h.0 as isize) }).wait(Duration::from_millis(400), stop).ok().flatten()?;
    (h != 0).then_some(windows::Win32::Foundation::HWND(h as *mut _))
}
/// The control that a window is itself, whatever lies over it.
pub fn of_window(h: windows::Win32::Foundation::HWND, stop: &Stop) -> Option<Element> {
    let h = h.0 as isize;
    ask(move || unsafe { ui()?.ElementFromHandle(crate::win::hwnd(h)) }.ok().map(Element)).wait(Duration::from_millis(400), stop).ok().flatten()
}
/// Made as a page, whatever program shows it.
pub const PAGES: [&str; 2] = ["Chrome", "Gecko"];
pub fn is_page(c: &wf_eyes::Control) -> bool { PAGES.contains(&c.made_by.as_ref()) }
fn first_in(e: &IUIAutomationElement) -> Option<IUIAutomationElement> { unsafe { ui()?.RawViewWalker().ok()?.GetFirstChildElement(e).ok() } }
/// Something lies in it: the lines and words of a page's own editor. A page's plain fields hold nothing but their value.
pub fn holds_things(e: &Element, stop: &Stop) -> bool { let e = e.clone(); ask(move || { let e = e; first_in(&e.0).is_some() }).wait(Duration::from_millis(400), stop).unwrap_or(false) }
/// It is written in as in a document: a page's own editor, or a box with formatted text. When in doubt it is one, since letters and a paste
/// arrive in both. Measured in Edge: a plain field of one line says "multiline=false" and has nothing in it, an editor says "multiline=true" or
/// has its words in it; only when both are empty can a field of several lines not be told from an editor.
pub fn is_rich(e: &Element, c: &wf_eyes::Control, stop: &Stop) -> bool {
    if c.kind == wf_eyes::Kind::Document { return true; }
    if !is_page(c) { return false; }
    let e = e.clone();
    !ask(move || {
        let e = e;
        if first_in(&e.0).is_some() { return false; }
        let one_line = unsafe { e.0.CurrentAriaProperties() }.is_ok_and(|p| String::from_utf16_lossy(&p).split(';').any(|p| p.trim() == "multiline=false"));
        one_line || unsafe { has::<IUIAutomationValuePattern>(&e.0, UIA_ValuePatternId).and_then(|p| p.CurrentValue()) }.is_ok_and(|v| !v.is_empty())
    }).wait(Duration::from_millis(600), stop).unwrap_or(false)
}
/// Its text may be changed by whoever has the keyboard in it. For what does not call itself a field.
pub fn takes_text(e: &Element, stop: &Stop) -> bool {
    let e = e.clone();
    ask(move || { let e = e; unsafe { has::<IUIAutomationTextPattern>(&e.0, UIA_TextPatternId).and_then(|p| p.DocumentRange()).and_then(|r| r.GetAttributeValue(UIA_IsReadOnlyAttributeId)) }.ok().and_then(|v| bool::try_from(&v).ok()) == Some(false) }).wait(Duration::from_millis(600), stop).unwrap_or(false)
}
/// A field of several numbers, as pages make their dates and times: each with the least and the most it can be.
#[derive(Clone)]
pub struct Part { pub e: Element, pub least: f64, pub most: f64 }
pub fn parts(e: &Element, stop: &Stop) -> Vec<Part> {
    let e = e.clone();
    ask(move || {
        let e = e;
        unsafe {
            let u = ui()?;
            let all = e.0.FindAll(TreeScope_Descendants, &u.CreatePropertyCondition(UIA_ControlTypePropertyId, &windows::Win32::System::Variant::VARIANT::from(UIA_SpinnerControlTypeId.0)).ok()?).ok()?;
            let v: Vec<Part> = (0..all.Length().ok()?.min(12)).filter_map(|i| { let e = all.GetElement(i).ok()?; let r = has::<IUIAutomationRangeValuePattern>(&e, UIA_RangeValuePatternId).ok()?; Some(Part { least: r.CurrentMinimum().ok()?, most: r.CurrentMaximum().ok()?, e: Element(e) }) }).collect();
            Some(v)
        }
    }).wait(MOST, stop).ok().flatten().filter(|v| v.len() >= 2).unwrap_or_default()
}
/// The number a part, a slider or a number field stands at.
pub fn number(e: &Element, stop: &Stop) -> Option<f64> { let e = e.clone(); ask(move || { let e = e; unsafe { has::<IUIAutomationRangeValuePattern>(&e.0, UIA_RangeValuePatternId).and_then(|p| p.CurrentValue()) }.ok() }).wait(MOST, stop).ok().flatten() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn why_not_is_told_apart() {
        let e = |c: u32| no(Error::from_hresult(HRESULT(c as i32)));
        assert_eq!((e(0x80040200), e(0x80040201), e(0x800706BA), e(0x80131505)), (No::Off, No::Gone, No::Gone, No::Late));
        assert_eq!(no(Error::empty()), No::Cannot);
        assert!(matches!(e(0x80131509), No::Failed(_)) && matches!(e(0x80070057), No::Failed(_)));
    }
}
