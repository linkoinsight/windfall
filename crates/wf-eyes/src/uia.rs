//! One thread's end of UI Automation, and what is read from an answer that has come. Nothing in here asks for more than it says.
use crate::{Can, Control, Element, Kind, Rect, State, Tri, WinId};
use std::cell::RefCell;
use std::sync::Arc;
use wf_base::text::clean;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Error, Interface, Result};

/// All that is told of a control when it is asked for by itself.
pub(crate) const ALL: &[UIA_PROPERTY_ID] = &[
    UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_FrameworkIdPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_IsPasswordPropertyId, UIA_NativeWindowHandlePropertyId,
    UIA_HelpTextPropertyId, UIA_AcceleratorKeyPropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ToggleToggleStatePropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_RangeValueValuePropertyId, UIA_RangeValueMinimumPropertyId, UIA_RangeValueMaximumPropertyId, UIA_RangeValueIsReadOnlyPropertyId,
    UIA_IsInvokePatternAvailablePropertyId, UIA_IsScrollPatternAvailablePropertyId, UIA_IsScrollItemPatternAvailablePropertyId, UIA_IsTextPatternAvailablePropertyId, UIA_IsLegacyIAccessiblePatternAvailablePropertyId, UIA_GridRowCountPropertyId, UIA_SizeOfSetPropertyId,
];
const KIND: &[UIA_PROPERTY_ID] = &[UIA_ControlTypePropertyId];
/// Of what something lies in, to find the page: what it is, and its address.
const ABOVE: &[UIA_PROPERTY_ID] = &[UIA_ControlTypePropertyId, UIA_ValueValuePropertyId];
/// Of a field in a page, only whether it may be told.
const LABEL: &[UIA_PROPERTY_ID] = &[UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_IsPasswordPropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId];
/// Of the window itself, of which Windows knows the rest.
pub(crate) const ROOT: &[UIA_PROPERTY_ID] = &[UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_FrameworkIdPropertyId];
/// Of what lies right in a window, before it is looked at from inside of its program.
pub(crate) const SILL: &[UIA_PROPERTY_ID] = &[UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId, UIA_FrameworkIdPropertyId, UIA_NativeWindowHandlePropertyId];
/// Of what does not let itself be read from inside. It may be a frame around everything or a control by itself.
pub(crate) const DOOR: &[UIA_PROPERTY_ID] = &[
    UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_FrameworkIdPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_IsPasswordPropertyId, UIA_NativeWindowHandlePropertyId,
    UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ToggleToggleStatePropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_IsScrollPatternAvailablePropertyId, UIA_ScrollVerticallyScrollablePropertyId, UIA_ScrollHorizontallyScrollablePropertyId,
];
/// What may tell what a thing is that has no name, and how many there are of one in a list.
pub(crate) const MORE: &[UIA_PROPERTY_ID] = &[UIA_HelpTextPropertyId, UIA_AutomationIdPropertyId, UIA_FullDescriptionPropertyId, UIA_LegacyIAccessibleDescriptionPropertyId, UIA_SizeOfSetPropertyId];
/// The same without what it holds, for one whose value nobody may have.
pub(crate) const WITHOUT_VALUE: &[UIA_PROPERTY_ID] = &[UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_FrameworkIdPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_IsPasswordPropertyId];

pub(crate) struct Uia { ui: Result<IUIAutomation>, made: RefCell<Vec<(usize, i32, IUIAutomationCacheRequest)>> }
impl Uia {
    /// For the thread that calls. The multithreaded apartment is held open by [`crate::Eyes::open`].
    pub fn new() -> Uia {
        // For good: this thread is ours, and everything it says is in real pixels.
        std::mem::forget(crate::win::Pixels::real());
        // Two threads that make one at the same moment, the first time, get an error that says nothing. One after the other they do not.
        static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let turn = crate::ask::lock(&ONE_AT_A_TIME);
        let make = || unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.and_then(|ui| unsafe { ui.CreateCacheRequest() }.map(|_| ui));
        let mut ui = make();
        for _ in 0..4 { if ui.is_ok() { break; } wf_base::stop::rest(std::time::Duration::from_millis(3)); ui = make(); }
        drop(turn);
        if let Ok(u) = &ui && let Ok(u) = u.cast::<IUIAutomation2>() {
            // Without this Windows moves the keyboard to a control before it is told to do anything, and waits two seconds where it cannot.
            let _ = unsafe { u.SetAutoSetFocus(false) };
            let _ = unsafe { u.SetConnectionTimeout(400) };
            let _ = unsafe { u.SetTransactionTimeout(2000) };
        }
        Uia { ui, made: RefCell::default() }
    }
    pub fn ui(&self) -> Result<&IUIAutomation> { self.ui.as_ref().map_err(Error::clone) }
    /// Asks for these fields of a control, and keeps the way back to it.
    pub fn request(&self, fields: &'static [UIA_PROPERTY_ID], scope: TreeScope) -> Result<IUIAutomationCacheRequest> {
        let key = fields.as_ptr() as usize;
        if let Some((_, _, r)) = self.made.borrow().iter().find(|m| m.0 == key && m.1 == scope.0) { return Ok(r.clone()); }
        let ui = self.ui()?;
        let r = unsafe { ui.CreateCacheRequest() }?;
        for f in fields { unsafe { r.AddProperty(*f) }?; }
        unsafe { r.SetTreeScope(scope)?; r.SetAutomationElementMode(AutomationElementMode_Full)?; r.SetTreeFilter(&ui.RawViewCondition()?)?; }
        self.made.borrow_mut().push((key, scope.0, r.clone()));
        Ok(r)
    }
    pub fn whole(&self) -> Result<IUIAutomationCacheRequest> { self.request(ALL, TreeScope_Element) }
    pub fn root(&self) -> Result<IUIAutomationCacheRequest> { self.request(ROOT, TreeScope_Element) }
    pub fn sill(&self) -> Result<IUIAutomationCacheRequest> { self.request(SILL, TreeScope_Element) }
    /// Only what it is. The way back to it brings with it which one it is.
    pub fn kind(&self) -> Result<IUIAutomationCacheRequest> { self.request(KIND, TreeScope_Element) }
    pub fn above(&self) -> Result<IUIAutomationCacheRequest> { self.request(ABOVE, TreeScope_Element) }
    pub fn label(&self) -> Result<IUIAutomationCacheRequest> { self.request(LABEL, TreeScope_Element) }
    pub fn door(&self) -> Result<IUIAutomationCacheRequest> { self.request(DOOR, TreeScope_Element) }
    pub fn without_value(&self) -> Result<IUIAutomationCacheRequest> { self.request(WITHOUT_VALUE, TreeScope_Element) }
}

// ---- what has come

fn field(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<VARIANT> { unsafe { e.GetCachedPropertyValueEx(id, true) }.ok() }
/// What was not asked for, and what the control does not know, are both None.
pub(crate) fn number(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<i32> { let v = field(e, id)?; unsafe { let v = &v.Anonymous.Anonymous; (v.vt == VT_I4).then(|| v.Anonymous.lVal) } }
pub(crate) fn flag(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<bool> { let v = field(e, id)?; unsafe { let v = &v.Anonymous.Anonymous; (v.vt == VT_BOOL).then(|| v.Anonymous.boolVal.0 != 0) } }
fn real(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<f64> { let v = field(e, id)?; unsafe { let v = &v.Anonymous.Anonymous; (v.vt == VT_R8).then(|| v.Anonymous.dblVal) }.filter(|n| n.is_finite()) }
fn text_of(b: &BSTR, most: usize) -> String {
    // A field can hold a whole book. No more of it is turned into letters than is kept.
    let cut = b.len() > most * 2 + 16;
    let s = String::from_utf16_lossy(b.get(..if cut { most * 2 + 16 } else { b.len() }).unwrap_or(&[]));
    if cut { s + "\u{2026}" } else { s }
}
pub(crate) fn words(e: &IUIAutomationElement, id: UIA_PROPERTY_ID, most: usize) -> Option<String> { let v = field(e, id)?; unsafe { let v = &v.Anonymous.Anonymous; (v.vt == VT_BSTR).then(|| text_of(&v.Anonymous.bstrVal, most)) } }
/// Whether a browser made it, or it does not say who did. What came with a whole window was not asked that, and not to know it would let out what a
/// field in a page holds.
pub(crate) fn is_web(e: &IUIAutomationElement) -> bool { words(e, UIA_FrameworkIdPropertyId, 40).or_else(|| unsafe { e.CurrentFrameworkId() }.ok().map(|f| String::from_utf16_lossy(&f))).is_none_or(|f| matches!(&*f, "" | "Chrome" | "Gecko" | "InternetExplorer" | "MicrosoftEdge")) }
/// "\u{ea7f} New File...": the first letter is a picture out of a font of signs, and stands for nothing a person would say.
fn without_signs(s: &str) -> String { let is_sign = |c: char| matches!(c, '\u{e000}'..='\u{f8ff}') || c.is_whitespace(); let t = s.trim_matches(is_sign); if t.is_empty() { s.into() } else { t.into() } }
/// Which one it is, for as long as it is there.
pub(crate) fn mark_of(e: &IUIAutomationElement) -> Option<u64> { let a = unsafe { e.GetRuntimeId() }.ok()?; let h = array_hash(a); if !a.is_null() { let _ = unsafe { SafeArrayDestroy(a) }; } h }
fn array_hash(a: *const SAFEARRAY) -> Option<u64> {
    if a.is_null() { return None; }
    unsafe {
        let n = (SafeArrayGetUBound(a, 1).ok()? - SafeArrayGetLBound(a, 1).ok()? + 1).max(0) as usize;
        let mut at = std::ptr::null_mut();
        SafeArrayAccessData(a, &mut at).ok()?;
        // SAFETY: a runtime id is always a row of numbers of 32 bits, `n` of them. One with nothing in it has no place, and a slice must have one.
        let h = (!at.is_null() && n > 0).then(|| std::slice::from_raw_parts(at as *const i32, n).iter().fold(0xcbf29ce484222325u64, |h, x| (h ^ *x as u32 as u64).wrapping_mul(0x100000001b3)));
        let _ = SafeArrayUnaccessData(a);
        h
    }
}

#[allow(non_upper_case_globals)]
pub(crate) fn kind_of(id: i32) -> Kind {
    match UIA_CONTROLTYPE_ID(id) {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => Kind::Button, UIA_CalendarControlTypeId => Kind::Date, UIA_CheckBoxControlTypeId => Kind::Tick, UIA_ComboBoxControlTypeId => Kind::Combo, UIA_EditControlTypeId => Kind::Field, UIA_HyperlinkControlTypeId => Kind::Link,
        UIA_ImageControlTypeId => Kind::Picture, UIA_ListItemControlTypeId => Kind::ListItem, UIA_ListControlTypeId => Kind::List, UIA_MenuControlTypeId | UIA_MenuBarControlTypeId => Kind::Menu, UIA_MenuItemControlTypeId => Kind::MenuItem, UIA_ProgressBarControlTypeId => Kind::Progress, UIA_RadioButtonControlTypeId => Kind::Radio,
        UIA_ScrollBarControlTypeId | UIA_ThumbControlTypeId => Kind::ScrollBar, UIA_SliderControlTypeId => Kind::Slider, UIA_SpinnerControlTypeId => Kind::Spinner, UIA_StatusBarControlTypeId | UIA_ToolBarControlTypeId | UIA_AppBarControlTypeId => Kind::Bar, UIA_TabItemControlTypeId => Kind::Tab, UIA_TextControlTypeId => Kind::Text,
        UIA_ToolTipControlTypeId => Kind::Tip, UIA_TreeControlTypeId => Kind::Tree, UIA_TreeItemControlTypeId => Kind::TreeItem, UIA_DataGridControlTypeId | UIA_TableControlTypeId => Kind::Table, UIA_DataItemControlTypeId => Kind::Row, UIA_DocumentControlTypeId => Kind::Document, UIA_WindowControlTypeId => Kind::Window,
        UIA_PaneControlTypeId => Kind::Pane, UIA_HeaderItemControlTypeId => Kind::Header, UIA_GroupControlTypeId | UIA_TabControlTypeId | UIA_HeaderControlTypeId | UIA_SemanticZoomControlTypeId | UIA_TitleBarControlTypeId => Kind::Group, _ => Kind::Other,
    }
}
/// One text for each class and kind of program, however many controls have it.
#[derive(Default)]
pub(crate) struct Names(Vec<Arc<str>>);
impl Names { pub fn one(&mut self, s: &str) -> Arc<str> { if let Some(a) = self.0.iter().find(|a| &***a == s) { return a.clone(); } let a: Arc<str> = s.into(); self.0.push(a.clone()); a } }

pub(crate) const VALUE: usize = 400;
/// `kind` and `hidden` are given when they were found on the way, and else read from what has come. `fields` are those that were asked for: to
/// be refused one that was not costs more than to read ten that were. The shield is not asked here: whoever calls does it, and takes the value away.
pub(crate) fn control(e: &IUIAutomationElement, fields: &[UIA_PROPERTY_ID], kind: Option<i32>, hidden: Option<bool>, window: WinId, made_by: &Arc<str>, names: &mut Names) -> Control {
    let has = |id: UIA_PROPERTY_ID| fields.contains(&id);
    let number = |id| if has(id) { number(e, id) } else { None };
    let flag = |id| if has(id) { flag(e, id) } else { None };
    let real = |id| if has(id) { real(e, id) } else { None };
    let words = |id, most| if has(id) { words(e, id, most) } else { None };
    let id = kind.or_else(|| number(UIA_ControlTypePropertyId)).unwrap_or(0);
    let r = if has(UIA_BoundingRectanglePropertyId) { unsafe { e.CachedBoundingRectangle() }.unwrap_or_default() } else { Default::default() };
    let name = words(UIA_NamePropertyId, 600).map(|n| without_signs(&clean(&n, false))).unwrap_or_default();
    let class = words(UIA_ClassNamePropertyId, 200).unwrap_or_default();
    let auto_id = words(UIA_AutomationIdPropertyId, 200).unwrap_or_default();
    let is_password = flag(UIA_IsPasswordPropertyId).unwrap_or(false);
    let value = if is_password { None } else { words(UIA_ValueValuePropertyId, VALUE).map(|v| wf_base::text::cut(&clean(&v, true), VALUE)) };
    let read_only = flag(UIA_ValueIsReadOnlyPropertyId);
    let toggle = number(UIA_ToggleToggleStatePropertyId);
    let expand = number(UIA_ExpandCollapseExpandCollapseStatePropertyId);
    let chosen = flag(UIA_SelectionItemIsSelectedPropertyId);
    let range = real(UIA_RangeValueValuePropertyId).map(|now| (real(UIA_RangeValueMinimumPropertyId).unwrap_or(0.0), real(UIA_RangeValueMaximumPropertyId).unwrap_or(0.0), now)).filter(|r| r.1 > r.0);
    let mut kind = kind_of(id);
    // A switch says that it is a button that can be on or off.
    if toggle.is_some() && kind == Kind::Button && class.contains("Switch") { kind = Kind::Switch; }
    if class.contains("DateTimePick") || class.contains("DatePicker") { kind = Kind::Date; }
    let state = State {
        is_off: flag(UIA_IsEnabledPropertyId) == Some(false), has_keyboard: flag(UIA_HasKeyboardFocusPropertyId).unwrap_or(false), is_out_of_sight: hidden.or_else(|| flag(UIA_IsOffscreenPropertyId)).unwrap_or(false),
        is_read_only: read_only.unwrap_or(false) && matches!(kind, Kind::Field | Kind::Document | Kind::Combo | Kind::Spinner), is_secret: is_password,
        // What cannot be switched at all is told of in the same way as what is half on.
        ticked: match toggle { Some(0) => Some(Tri::No), Some(1) => Some(Tri::Yes), Some(2) if matches!(kind, Kind::Tick | Kind::TreeItem) => Some(Tri::Partly), _ => None }, chosen, open: match expand { Some(0) => Some(false), Some(1 | 2) => Some(true), _ => None },
    };
    let can = Can {
        press: flag(UIA_IsInvokePatternAvailablePropertyId).unwrap_or(false), toggle: state.ticked.is_some(), choose: chosen.is_some(), expand: state.open.is_some(), set_value: read_only == Some(false), set_number: range.is_some() && !flag(UIA_RangeValueIsReadOnlyPropertyId).unwrap_or(kind == Kind::Progress),
        scroll: flag(UIA_IsScrollPatternAvailablePropertyId).unwrap_or(false), scroll_into_view: flag(UIA_IsScrollItemPatternAvailablePropertyId).unwrap_or(false), text: flag(UIA_IsTextPatternAvailablePropertyId).unwrap_or(false), keyboard: flag(UIA_IsKeyboardFocusablePropertyId).unwrap_or(false),
        default_action: flag(UIA_IsLegacyIAccessiblePatternAvailablePropertyId).unwrap_or(false),
    };
    let hint = words(UIA_HelpTextPropertyId, 200).filter(|h| !h.is_empty()).or_else(|| words(UIA_AcceleratorKeyPropertyId, 60)).map(|h| clean(&h, false)).filter(|h| !h.is_empty() && *h != name);
    let made_by = match words(UIA_FrameworkIdPropertyId, 40).filter(|f| !f.is_empty()) { Some(f) => names.one(&f), None => made_by.clone() };
    let count = number(UIA_GridRowCountPropertyId).filter(|n| *n > 0).map(|n| n as u32);
    Control {
        n: 0, kind, name, value, hint, state, can, rect: Rect::new(r.left, r.top, r.right.saturating_sub(r.left).max(0), r.bottom.saturating_sub(r.top).max(0)), window, depth: 0, parent: None, made_by, class: names.one(&class), auto_id: names.one(&auto_id), count, range, element: Some(Element(e.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::SAFEARRAYBOUND;
    use windows::Win32::System::Ole::{SafeArrayAllocDescriptor, SafeArrayCreateVector, SafeArrayDestroyDescriptor, SafeArrayPutElement};
    #[test]
    fn a_mark_with_nothing_in_it_is_none() {
        unsafe {
            let of = |v: &[i32]| { let a = SafeArrayCreateVector(VT_I4, 0, v.len() as u32); for (i, n) in v.iter().enumerate() { SafeArrayPutElement(a, &(i as i32), (n as *const i32).cast()).unwrap(); } let h = array_hash(a); SafeArrayDestroy(a).unwrap(); h };
            assert!(of(&[42, 7]).is_some() && of(&[42, 7]) == of(&[42, 7]) && of(&[42, 7]) != of(&[42, 8]) && of(&[]).is_none());
            // It says that it holds two, and has no place where they lie.
            let a = SafeArrayAllocDescriptor(1).unwrap();
            (*a).cbElements = 4;
            (*a).rgsabound[0] = SAFEARRAYBOUND { cElements: 2, lLbound: 0 };
            assert_eq!((array_hash(a), array_hash(std::ptr::null())), (None, None));
            SafeArrayDestroyDescriptor(a).unwrap();
        }
    }
}
