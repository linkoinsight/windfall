#![allow(non_upper_case_globals)]
//! What screen readers are told. After each layout a plain list of what stands where is put aside; Windows asks for it from whatever thread it likes, and never waits for the one that draws.
//! What a screen reader presses comes back as a message to the window, as from any other hand.
use crate::board::Board;
use crate::kit::{Act, Id, Role};
use crate::win;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, PostMessageW};
use windows::core::{BOOL, BSTR, IUnknown, IUnknownImpl, PCWSTR, Result, implement};

// SAFETY, where nothing else is said: a window is named by its number, and one that is gone gives an error. The windows crate counts who holds what. A screen reader asks from threads of
// Windows' own, so an answer looks at nothing but its own two numbers and what is behind a lock (`ALL`, `WRITTEN`).

/// `at`: left, top, wide and high in points of the window.
#[derive(Debug, Clone, PartialEq)]
struct Part { id: Id, up: Option<usize>, at: [f32; 4], is_seen: bool, role: Role, name: String, help: String, value: String, on: Option<bool>, open: Option<bool>, chosen: Option<bool>, part: Option<f32>, is_off: bool, can: bool }
#[derive(Debug, Default)]
struct Shot { parts: Vec<Part>, focus: Id }
static ALL: Mutex<BTreeMap<isize, Arc<Shot>>> = Mutex::new(BTreeMap::new());
/// What was written by somebody who has no keyboard: window, field, text.
static WRITTEN: Mutex<Vec<(isize, Id, String)>> = Mutex::new(Vec::new());
pub const PRESS: isize = 0;
pub const REVEAL: isize = 1;
pub const WRITE: isize = 2;

fn shot(h: isize) -> Option<Arc<Shot>> { ALL.lock().ok()?.get(&h).cloned() }
fn fault(code: u32) -> windows::core::Error { windows::core::HRESULT(code as i32).into() }
fn gone() -> windows::core::Error { fault(UIA_E_ELEMENTNOTAVAILABLE) }
/// "There is none", which is not a fault.
fn none<T>() -> Result<T> { Err(windows::core::Error::empty()) }
pub fn written(h: HWND, i: Id) -> Option<String> { let mut all = WRITTEN.lock().ok()?; let n = all.iter().position(|w| w.0 == h.0 as isize && w.1 == i)?; Some(all.remove(n).2) }

/// The answer to somebody who asks a window of ours what it is.
pub fn answer(h: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId || shot(h.0 as isize).is_none() { return None; }
    Some(unsafe { UiaReturnRawElementProvider(h, wp, lp, &whole(h.0 as isize)) })
}
/// The window goes away: nobody holds on to it.
pub fn end(h: HWND) { let was = ALL.lock().ok().and_then(|mut a| a.remove(&(h.0 as isize))); if was.is_some() && is_heard() { unsafe { UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None) }; } }
fn is_heard() -> bool { unsafe { UiaClientsAreListening() }.as_bool() }

/// After each layout.
pub fn tell(h: HWND, b: &Board, scale: f32) {
    // Windows itself tells of the three buttons every window has.
    let mut places = Vec::with_capacity(b.spots.len());
    let parts: Vec<Part> = b.spots.iter().filter_map(|s| {
        let up = s.up.and_then(|u| places.get(u).copied().flatten());
        let is_told = !matches!(s.act, Act::Minimize | Act::Maximize | Act::CloseWindow);
        places.push(is_told.then(|| places.iter().flatten().count()));
        if !is_told { return None; }
        let value = if matches!(s.say.role, Role::Edit | Role::Search) { b.texts.0.borrow().get(&s.id).map(|f| f.text()).unwrap_or_default() } else { s.say.value.clone() };
        Some(Part { id: s.id, up, at: [s.at.x, s.at.y, s.at.w, s.at.h].map(|v| v * scale), is_seen: s.seen.w > 0.5 && s.seen.h > 0.5, role: s.say.role, name: s.say.name.clone(), help: s.say.help.clone(), value, on: s.say.on, open: s.say.open, chosen: s.say.chosen, part: s.say.part, is_off: s.say.is_off, can: s.act != Act::No })
    }).collect();
    let new = Arc::new(Shot { parts, focus: b.hands.focus });
    let h = h.0 as isize;
    let Some(old) = ALL.lock().ok().map(|mut a| a.insert(h, new.clone())) else { return };
    if !is_heard() { return; }
    let is_other = old.as_ref().is_none_or(|o| o.parts.len() != new.parts.len() || o.parts.iter().zip(&new.parts).any(|(a, b)| a.id != b.id));
    if is_other { let _ = unsafe { UiaRaiseStructureChangedEvent(&whole(h), StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0) }; }
    for p in &new.parts {
        let Some(was) = old.as_ref().and_then(|o| o.parts.iter().find(|w| w.id == p.id)) else { continue };
        let say = |what: UIA_PROPERTY_ID, a: VARIANT, b: VARIANT| { let _ = unsafe { UiaRaiseAutomationPropertyChangedEvent(&one(h, p.id), what, &a, &b) }; };
        if was.on != p.on { say(UIA_ToggleToggleStatePropertyId, toggled(was.on).0.into(), toggled(p.on).0.into()); }
        if was.open != p.open { say(UIA_ExpandCollapseExpandCollapseStatePropertyId, opened(was.open).0.into(), opened(p.open).0.into()); }
        if was.value != p.value { say(UIA_ValueValuePropertyId, was.value.as_str().into(), p.value.as_str().into()); }
        if was.name != p.name && p.role == Role::Status { say(UIA_NamePropertyId, was.name.as_str().into(), p.name.as_str().into()); }
    }
    if new.focus != 0 && old.map(|o| o.focus) != Some(new.focus) { focused(h, new.focus); }
}
/// The hands went on to something else, or what scrolls has come to rest, and nothing was laid out for that.
pub fn follow(h: HWND, b: &mut Board) {
    if b.is_untold && !b.is_new { b.is_untold = false; tell(h, b, b.scale); return; }
    let (h, focus) = (h.0 as isize, b.hands.focus);
    let is_new = ALL.lock().ok().is_some_and(|mut a| a.get_mut(&h).is_some_and(|s| { let is_new = s.focus != focus; if is_new { *s = Arc::new(Shot { parts: s.parts.clone(), focus }); } is_new }));
    if is_new && focus != 0 && is_heard() { focused(h, focus); }
}
fn focused(h: isize, i: Id) { let _ = unsafe { UiaRaiseAutomationEvent(&one(h, i), UIA_AutomationFocusChangedEventId) }; }
/// Said aloud by a screen reader, wherever the person is. What is urgent is said to its end; of the rest only the latest.
pub fn say(h: HWND, text: &str, is_urgent: bool) {
    if text.is_empty() || !is_heard() { return; }
    let _ = unsafe { UiaRaiseNotificationEvent(&whole(h.0 as isize), NotificationKind_Other, if is_urgent { NotificationProcessing_ImportantAll } else { NotificationProcessing_MostRecent }, &BSTR::from(wf_base::text::cut(text, 4000)), &BSTR::from("Windfall")) };
}

fn whole(h: isize) -> IRawElementProviderSimple { Whole { h }.into() }
fn one(h: isize, i: Id) -> IRawElementProviderSimple { One { h, i }.into() }
fn fragment(h: isize, i: Id) -> IRawElementProviderFragment { One { h, i }.into() }
fn toggled(v: Option<bool>) -> ToggleState { if v == Some(true) { ToggleState_On } else { ToggleState_Off } }
fn opened(v: Option<bool>) -> ExpandCollapseState { match v { Some(true) => ExpandCollapseState_Expanded, Some(false) => ExpandCollapseState_Collapsed, None => ExpandCollapseState_LeafNode } }
fn on_screen(h: isize, r: [f32; 4]) -> UiaRect { let mut p = POINT { x: r[0] as i32, y: r[1] as i32 }; let _ = unsafe { ClientToScreen(HWND(h as _), &mut p) }; UiaRect { left: p.x as f64, top: p.y as f64, width: r[2] as f64, height: r[3] as f64 } }
fn child(h: isize, s: &Shot, up: Option<usize>, last: bool) -> Result<IRawElementProviderFragment> { let mut all = s.parts.iter().filter(|p| p.up == up); match if last { all.next_back() } else { all.next() } { Some(p) => Ok(fragment(h, p.id)), None => none() } }
fn post(h: isize, i: Id, msg: u32, what: isize) -> Result<()> { unsafe { PostMessageW(Some(HWND(h as _)), msg, WPARAM(i as usize), LPARAM(what)) } }

/// The window as a whole.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Whole { h: isize }
/// One part of it, found by its id each time it is asked something: what it was may be gone by then.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, IExpandCollapseProvider, ISelectionItemProvider, IValueProvider, IRangeValueProvider, IScrollItemProvider)]
struct One { h: isize, i: Id }

impl IRawElementProviderSimple_Impl for Whole_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> { none() }
    fn GetPropertyValue(&self, what: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match what {
            UIA_NamePropertyId => "Windfall".into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            // A question of ours is read as Windows' own are.
            UIA_IsDialogPropertyId => shot(self.h).is_some_and(|s| s.parts.iter().any(|p| p.id == crate::kit::id(crate::face::NO))).into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { unsafe { UiaHostProviderFromHwnd(HWND(self.h as _)) } }
}
impl IRawElementProviderFragment_Impl for Whole_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = shot(self.h).ok_or_else(gone)?;
        if to == NavigateDirection_FirstChild || to == NavigateDirection_LastChild { child(self.h, &s, None, to == NavigateDirection_LastChild) } else { none() }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn BoundingRectangle(&self) -> Result<UiaRect> { let mut r = RECT::default(); unsafe { GetClientRect(HWND(self.h as _), &mut r)? }; Ok(on_screen(self.h, [0.0, 0.0, r.right as f32, r.bottom as f32])) }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> { Ok(()) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Whole { h: self.h }.into()) }
}
impl IRawElementProviderFragmentRoot_Impl for Whole_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let s = shot(self.h).ok_or_else(gone)?;
        let mut p = POINT { x: x as i32, y: y as i32 };
        let _ = unsafe { ScreenToClient(HWND(self.h as _), &mut p) };
        let (x, y) = (p.x as f32, p.y as f32);
        // What stands last lies on top of what stands before it.
        match s.parts.iter().rev().find(|p| p.is_seen && x >= p.at[0] && y >= p.at[1] && x < p.at[0] + p.at[2] && y < p.at[1] + p.at[3]) { Some(p) => Ok(fragment(self.h, p.id)), None => Ok(Whole { h: self.h }.into()) }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> { match shot(self.h) { Some(s) if s.parts.iter().any(|p| p.id == s.focus) => Ok(fragment(self.h, s.focus)), _ => none() } }
}

impl One {
    fn part(&self) -> Result<Part> { shot(self.h).and_then(|s| s.parts.iter().find(|p| p.id == self.i).cloned()).ok_or_else(gone) }
    fn press(&self) -> Result<()> { let p = self.part()?; if p.is_off || !p.can { return Err(fault(UIA_E_ELEMENTNOTENABLED)); } post(self.h, self.i, win::PRESSED, PRESS) }
}
impl IRawElementProviderSimple_Impl for One_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, what: UIA_PATTERN_ID) -> Result<IUnknown> {
        let p = self.part()?;
        let has = match what {
            UIA_InvokePatternId => p.can && p.on.is_none() && p.chosen.is_none() && p.open.is_none(),
            UIA_TogglePatternId => p.on.is_some(),
            UIA_ExpandCollapsePatternId => p.open.is_some(),
            UIA_SelectionItemPatternId => p.chosen.is_some(),
            UIA_ValuePatternId => matches!(p.role, Role::Edit | Role::Search) || !p.value.is_empty(),
            UIA_RangeValuePatternId => p.part.is_some(),
            UIA_ScrollItemPatternId => true,
            _ => false,
        };
        if has { Ok(self.to_interface::<IUnknown>()) } else { none() }
    }
    fn GetPropertyValue(&self, what: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let p = self.part()?;
        Ok(match what {
            UIA_NamePropertyId => p.name.as_str().into(),
            UIA_HelpTextPropertyId if !p.help.is_empty() => p.help.as_str().into(),
            UIA_AutomationIdPropertyId => format!("{:x}", p.id).as_str().into(),
            UIA_ControlTypePropertyId => kind(p.role).0.into(),
            UIA_HeadingLevelPropertyId if p.role == Role::Heading => HeadingLevel1.0.into(),
            UIA_LiveSettingPropertyId if p.role == Role::Status => Polite.0.into(),
            UIA_IsEnabledPropertyId => (!p.is_off).into(),
            UIA_IsKeyboardFocusablePropertyId => (p.can && !p.is_off || matches!(p.role, Role::Edit | Role::Search)).into(),
            UIA_HasKeyboardFocusPropertyId => shot(self.h).is_some_and(|s| s.focus == self.i).into(),
            UIA_IsOffscreenPropertyId => (!p.is_seen).into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { none() }
}
fn kind(r: Role) -> UIA_CONTROLTYPE_ID {
    match r {
        Role::Group => UIA_GroupControlTypeId, Role::Text | Role::Heading | Role::Status => UIA_TextControlTypeId, Role::Button | Role::Switch => UIA_ButtonControlTypeId, Role::Link => UIA_HyperlinkControlTypeId,
        Role::Tick => UIA_CheckBoxControlTypeId, Role::Combo => UIA_ComboBoxControlTypeId, Role::Edit | Role::Search => UIA_EditControlTypeId, Role::Item => UIA_ListItemControlTypeId, Role::Picture => UIA_ImageControlTypeId,
        Role::Bar => UIA_ProgressBarControlTypeId, Role::Tab => UIA_TabItemControlTypeId, Role::MenuItem => UIA_MenuItemControlTypeId,
    }
}
impl IRawElementProviderFragment_Impl for One_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = shot(self.h).ok_or_else(gone)?;
        let n = s.parts.iter().position(|p| p.id == self.i).ok_or_else(gone)?;
        let up = s.parts.get(n).and_then(|p| p.up);
        let beside = |p: Option<&Part>| match p { Some(p) => Ok(fragment(self.h, p.id)), None => none() };
        match to {
            NavigateDirection_Parent => Ok(match up.and_then(|u| s.parts.get(u)) { Some(p) => fragment(self.h, p.id), None => Whole { h: self.h }.into() }),
            NavigateDirection_FirstChild | NavigateDirection_LastChild => child(self.h, &s, Some(n), to == NavigateDirection_LastChild),
            NavigateDirection_NextSibling => beside(s.parts.iter().skip(n + 1).find(|p| p.up == up)),
            NavigateDirection_PreviousSibling => beside(s.parts.iter().take(n).rev().find(|p| p.up == up)),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // SAFETY, of the three calls: three numbers of 4 bytes go into a list made for just that. It is given away to whoever asked, or let go of when one of them would not go in.
        let a = unsafe { SafeArrayCreateVector(VT_I4, 0, 3) };
        if a.is_null() { return Err(E_OUTOFMEMORY.into()); }
        for (n, v) in (0i32..).zip([UiaAppendRuntimeId as i32, (self.i >> 32) as i32, self.i as i32]) {
            if let Err(e) = unsafe { SafeArrayPutElement(a, &n, &v as *const i32 as _) } { let _ = unsafe { SafeArrayDestroy(a) }; return Err(e); }
        }
        Ok(a)
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> { Ok(on_screen(self.h, self.part()?.at)) }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> { post(self.h, self.i, win::FOCUSED, 0) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Whole { h: self.h }.into()) }
}
impl IInvokeProvider_Impl for One_Impl { fn Invoke(&self) -> Result<()> { self.press() } }
impl IToggleProvider_Impl for One_Impl { fn Toggle(&self) -> Result<()> { self.press() } fn ToggleState(&self) -> Result<ToggleState> { Ok(toggled(self.part()?.on)) } }
impl IExpandCollapseProvider_Impl for One_Impl {
    fn Expand(&self) -> Result<()> { if self.part()?.open == Some(false) { self.press() } else { Ok(()) } }
    fn Collapse(&self) -> Result<()> { if self.part()?.open == Some(true) { self.press() } else { Ok(()) } }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> { Ok(opened(self.part()?.open)) }
}
impl ISelectionItemProvider_Impl for One_Impl {
    fn Select(&self) -> Result<()> { self.press() }
    fn AddToSelection(&self) -> Result<()> { self.press() }
    fn RemoveFromSelection(&self) -> Result<()> { Ok(()) }
    fn IsSelected(&self) -> Result<BOOL> { Ok((self.part()?.chosen == Some(true)).into()) }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> { Ok(whole(self.h)) }
}
impl IValueProvider_Impl for One_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> {
        if v.is_null() || !matches!(self.part()?.role, Role::Edit | Role::Search) { return Err(fault(UIA_E_INVALIDOPERATION)); }
        // SAFETY: a text of Windows', which ends with a nought.
        let t = String::from_utf16_lossy(unsafe { v.as_wide() });
        if let Ok(mut all) = WRITTEN.lock() { all.retain(|w| (w.0, w.1) != (self.h, self.i)); all.push((self.h, self.i, wf_base::text::cut(&t, 20_000).to_string())); }
        post(self.h, self.i, win::PRESSED, WRITE)
    }
    fn Value(&self) -> Result<BSTR> { Ok(BSTR::from(self.part()?.value)) }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok((!matches!(self.part()?.role, Role::Edit | Role::Search)).into()) }
}
impl IRangeValueProvider_Impl for One_Impl {
    fn SetValue(&self, _: f64) -> Result<()> { Err(fault(UIA_E_INVALIDOPERATION)) }
    fn Value(&self) -> Result<f64> { Ok(self.part()?.part.unwrap_or(0.0) as f64 * 100.0) }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok(true.into()) }
    fn Maximum(&self) -> Result<f64> { Ok(100.0) }
    fn Minimum(&self) -> Result<f64> { Ok(0.0) }
    fn LargeChange(&self) -> Result<f64> { Ok(10.0) }
    fn SmallChange(&self) -> Result<f64> { Ok(1.0) }
}
impl IScrollItemProvider_Impl for One_Impl { fn ScrollIntoView(&self) -> Result<()> { post(self.h, self.i, win::PRESSED, REVEAL) } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Gfx;
    use crate::kit::*;
    use crate::look::{Ink, Look};
    use windows::core::Interface;
    fn name(f: &impl Interface) -> String { unsafe { f.cast::<IRawElementProviderSimple>().unwrap().GetPropertyValue(UIA_NamePropertyId).unwrap().to_string() } }
    /// Asked as Windows asks, but without a window: the tree, the names, and what can be done.
    #[test]
    fn a_screen_reader_finds_everything() {
        let (g, look) = (Gfx::new(true).unwrap(), Look::plain(true));
        let h = HWND(0x7FFF_1234 as _);
        let mut b = Board::new(1.5);
        let line = |i: &str, on: bool| row(vec![text(i, 14.0, Ink::Text)]).on(id(i), Act::Tell(crate::Did::Stop), Role::Switch, i).with(|s| s.on = Some(on));
        let mut n = col(vec![text("Title", 20.0, Ink::Text).id(9).say(Role::Heading, "Title"), col(vec![line("one", true), line("two", false)]).id(11).say(Role::Group, "both"), Node { kind: Kind::Bar(Some(0.4)), ..Default::default() }.id(13).say(Role::Bar, "far").with(|s| s.part = Some(0.4))]);
        b.kit(&g, &look).lay(&mut n, 0.0, 0.0, 300.0, None);
        b.take(n, &g, &look);
        b.hands.focus = id("two");
        tell(h, &b, 1.5);
        let root: IRawElementProviderFragment = Whole { h: h.0 as isize }.into();
        let mut names = Vec::new();
        let mut next = unsafe { root.Navigate(NavigateDirection_FirstChild) }.ok();
        while let Some(f) = next {
            names.push(name(&f));
            if let Ok(k) = unsafe { f.Navigate(NavigateDirection_FirstChild) } {
                let k2 = unsafe { k.Navigate(NavigateDirection_NextSibling) }.unwrap();
                names.extend([name(&k), name(&k2)]);
                assert_eq!(name(&unsafe { k2.Navigate(NavigateDirection_Parent) }.unwrap()), name(&f));
                assert!(unsafe { k2.Navigate(NavigateDirection_NextSibling) }.is_err());
            }
            next = unsafe { f.Navigate(NavigateDirection_NextSibling) }.ok();
        }
        assert_eq!(names, ["Title", "both", "one", "two", "far"]);
        let root = root.cast::<IRawElementProviderFragmentRoot>().unwrap();
        let two = unsafe { root.GetFocus() }.unwrap().cast::<IRawElementProviderSimple>().unwrap();
        assert_eq!(name(&two), "two");
        let t = unsafe { two.GetPatternProvider(UIA_TogglePatternId) }.unwrap().cast::<IToggleProvider>().unwrap();
        assert_eq!(unsafe { t.ToggleState() }.unwrap(), ToggleState_Off);
        assert!(unsafe { two.GetPatternProvider(UIA_InvokePatternId) }.is_err());
        let far = one(h.0 as isize, 13).cast::<IRangeValueProvider>().unwrap();
        assert!((unsafe { far.Value() }.unwrap() - 40.0).abs() < 0.01);
        // When it is gone it says so, and nothing falls.
        end(h);
        assert!(unsafe { t.ToggleState() }.is_err());
    }
}
