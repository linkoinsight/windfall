//! The reading itself. UI Automation lets us send a small program that Windows runs inside of the program that is read ("remote operation"):
//! it goes from control to control there, takes a few fields of each, and stops at a ceiling. So a list with a hundred thousand rows costs the
//! same as one with sixty, and nothing goes to and fro between the two programs meanwhile.
//!
//! The numbers of the instructions are those of Microsoft's own open source (MIT), RemoteOperationInstructions.h in Microsoft-UI-UIAutomation.
use windows::Foundation::{Collections::IVector, IReference};
use windows::UI::UIAutomation::{AutomationElement, Core::*};
use windows::Win32::UI::Accessibility::*;
use windows::core::{IInspectable, Interface, Result};
use crate::Rect;

/// What is asked of a control depends on what it is: every field costs the other program time (0.02 ms in Edge, 0.08 in WPF), and most of them
/// say nothing of most kinds. The kinds that are not named here get the last line. The rest is asked for when somebody wants to use it. Where it
/// lies is asked of all that are in sight, once: that alone is 0.3 ms in WPF.
pub(crate) const ASKED: &[(&[UIA_CONTROLTYPE_ID], &[UIA_PROPERTY_ID])] = &[
    (&[UIA_TextControlTypeId, UIA_ImageControlTypeId, UIA_SeparatorControlTypeId, UIA_ToolTipControlTypeId, UIA_ThumbControlTypeId, UIA_ScrollBarControlTypeId, UIA_TitleBarControlTypeId, UIA_HyperlinkControlTypeId, UIA_HeaderItemControlTypeId], &[UIA_NamePropertyId]),
    (&[UIA_ButtonControlTypeId, UIA_SplitButtonControlTypeId, UIA_MenuItemControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_ToggleToggleStatePropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId]),
    (&[UIA_CheckBoxControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_ToggleToggleStatePropertyId]),
    (&[UIA_RadioButtonControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_ToggleToggleStatePropertyId]),
    (&[UIA_ListItemControlTypeId], &[UIA_NamePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_ToggleToggleStatePropertyId]),
    (&[UIA_TabItemControlTypeId], &[UIA_NamePropertyId, UIA_SelectionItemIsSelectedPropertyId]),
    (&[UIA_TreeItemControlTypeId], &[UIA_NamePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_ToggleToggleStatePropertyId]),
    (&[UIA_DataItemControlTypeId], &[UIA_NamePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_ValueValuePropertyId]),
    (&[UIA_EditControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_AutomationIdPropertyId, UIA_IsPasswordPropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId]),
    (&[UIA_ComboBoxControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_AutomationIdPropertyId, UIA_IsPasswordPropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_NativeWindowHandlePropertyId]),
    (&[UIA_DocumentControlTypeId], &[UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_NativeWindowHandlePropertyId]),
    (&[UIA_SpinnerControlTypeId, UIA_SliderControlTypeId, UIA_ProgressBarControlTypeId], &[UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_ValueValuePropertyId, UIA_RangeValueValuePropertyId, UIA_RangeValueMinimumPropertyId, UIA_RangeValueMaximumPropertyId]),
    (&[UIA_CustomControlTypeId, UIA_CalendarControlTypeId], &[UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_IsPasswordPropertyId, UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_ToggleToggleStatePropertyId, UIA_NativeWindowHandlePropertyId]),
    (&[UIA_ListControlTypeId, UIA_DataGridControlTypeId, UIA_TableControlTypeId, UIA_TreeControlTypeId], &[UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_GridRowCountPropertyId, UIA_NativeWindowHandlePropertyId]),
    (&[], &[UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId]),
];
/// Out of sight: only what it is called, and of a box whether it is a window by itself. Windows may know better then.
pub(crate) const HIDDEN: &[UIA_PROPERTY_ID] = &[UIA_NamePropertyId];
const HIDDEN_BOX: &[UIA_PROPERTY_ID] = &[UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId];
const BOXES: &[UIA_CONTROLTYPE_ID] = &[UIA_PaneControlTypeId, UIA_WindowControlTypeId, UIA_CustomControlTypeId, UIA_GroupControlTypeId, UIA_DocumentControlTypeId];
/// Those of which it is asked whether they can be scrolled, once it is known that they hold something.
const SCROLLED: &[UIA_CONTROLTYPE_ID] = &[UIA_PaneControlTypeId, UIA_GroupControlTypeId, UIA_CustomControlTypeId, UIA_DocumentControlTypeId, UIA_ListControlTypeId, UIA_DataGridControlTypeId, UIA_TableControlTypeId, UIA_TreeControlTypeId];
pub(crate) fn may_scroll(kind: i32) -> bool { SCROLLED.iter().any(|k| k.0 == kind) }
pub(crate) fn asked(kind: i32, hidden: bool) -> &'static [UIA_PROPERTY_ID] { if hidden { if BOXES.iter().any(|b| b.0 == kind) { HIDDEN_BOX } else { HIDDEN } } else { ASKED.iter().find(|a| a.0.iter().any(|k| k.0 == kind)).or(ASKED.last()).map_or(HIDDEN, |a| a.1) } }
/// What these hold says nothing that their name does not say.
pub(crate) const CLOSED: &[UIA_CONTROLTYPE_ID] = &[UIA_ButtonControlTypeId, UIA_HyperlinkControlTypeId, UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId, UIA_ImageControlTypeId, UIA_ScrollBarControlTypeId, UIA_SeparatorControlTypeId, UIA_ThumbControlTypeId, UIA_ProgressBarControlTypeId, UIA_SliderControlTypeId, UIA_HeaderItemControlTypeId, UIA_EditControlTypeId, UIA_TitleBarControlTypeId];

/// So many of one go no further, and so many children of one are taken in one go.
#[derive(Clone, Copy)]
pub(crate) struct Ceiling { pub all: u32, pub each: u32 }
/// Where the children in sight begin in a long row is looked for so far (lists first, then all others), and after the last one in sight so many
/// more are taken. A list tells of ten thousand rows of which thirty are seen.
const LEAD: [i32; 2] = [40, 300];
const TAIL: [i32; 2] = [3, 13];
const LISTS: &[UIA_CONTROLTYPE_ID] = &[UIA_ListControlTypeId, UIA_DataGridControlTypeId, UIA_TableControlTypeId, UIA_TreeControlTypeId];

pub(crate) fn is_list(kind: i32) -> bool { LISTS.iter().any(|l| l.0 == kind) }
/// Where to begin with one that is gone into.
#[derive(Clone)]
pub(crate) enum Start { /** It is looked at itself too. */ Itself, First, /** With the one beside this child of it. The other says whether one in sight was met before that. */ After(IUIAutomationElement, bool) }
#[derive(Clone)]
pub(crate) struct Root { pub element: IUIAutomationElement, pub kind: i32, pub start: Start, /** Whether it can be scrolled is not known yet. */ pub asks: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum In { Root(usize), Found(usize), /** It is that root. */ Itself(usize) }
/// `of` is what it lies in. Those that were sent to be looked at come first, in the same order.
pub(crate) struct Found { pub element: IUIAutomationElement, pub kind: i32, pub hidden: bool, /** In the program's own pixels, and nowhere for hidden ones. */ pub rect: Rect, pub of: In }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Scrolls { pub down: bool, pub across: bool }
/// How far one was gone into that may hold something.
pub(crate) enum End { /** Its turn did not come. */ NotYet, /** All in it that is wanted. */ Done { is_cut: bool }, /** No further than this one of those found, or no further than before, and whether one in sight was met. */ Broken(Option<usize>, bool) }
pub(crate) struct Open { pub what: In, pub end: End, pub taken: usize, /** None when it was broken off before that was known. */ pub scrolls: Option<Scrolls> }
pub(crate) struct Got { pub found: Vec<Found>, pub open: Vec<Open> }

const INSTRUCTION: [i32; 23] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x0e, 0x1c, 0x1d, 0x1e, 0x1f, 0x22, 0x25, 0x26, 0x2a, 0x2b, 0x2d, 0x2e, 0x2f, 0x31, 0x32, 0x38, 0x39, 0x3a];
#[derive(Clone, Copy)]
#[repr(usize)]
#[allow(dead_code)]
enum Do { Set, IfTrue, IfFalse, Go, Halt, Add, Compare, Int, Uint, Bool, Text, Array, Map, Append, SetAt, GetAt, Size, Insert, HasKey, Lookup, Property, Navigate, IsNull }
const NEW_REQUEST: i32 = 0x4c;
const REQUEST_PROPERTY: i32 = 0x4e;
const POPULATE: i32 = 0x50;
const STRINGIFY: i32 = 0x51;
const RECT_FIELD: i32 = 0x29;
const IS_RECT: i32 = 0x44;
const SUM: i32 = 0x12;
const DOUBLE: i32 = 0x20;
const EQUAL: i32 = 0;
const LESS: i32 = 3;

/// Puts the instructions together. Jumps are counted in instructions from where they stand.
#[derive(Default)]
struct Program { code: Vec<u8>, starts: usize, jumps: Vec<(usize, usize, u8)>, places: [Option<usize>; 24] }
impl Program {
    fn raw(&mut self, what: i32, with: &[i32]) { self.starts += 1; self.code.extend(what.to_le_bytes()); for w in with { self.code.extend(w.to_le_bytes()); } }
    fn put(&mut self, what: Do, with: &[i32]) { self.raw(INSTRUCTION[what as usize], with); }
    fn bool(&mut self, to: i32, v: bool) { self.put(Do::Bool, &[to]); self.code.push(v as u8); }
    fn text(&mut self, to: i32, v: &str) { let w: Vec<u16> = v.encode_utf16().collect(); self.put(Do::Text, &[to, w.len() as i32]); for u in w { self.code.extend(u.to_le_bytes()); } }
    fn jump(&mut self, what: Do, with: &[i32], to: u8) { self.put(what, with); self.jumps.push((self.starts - 1, self.code.len(), to)); self.code.extend(0i32.to_le_bytes()); }
    fn place(&mut self, l: u8) { if let Some(p) = self.places.get_mut(l as usize) { *p = Some(self.starts); } }
    fn whole(mut self) -> Vec<u8> {
        for (from, at, to) in std::mem::take(&mut self.jumps) {
            let far = self.places.get(to as usize).copied().flatten().unwrap_or(from + 1) as i32 - from as i32;
            if let Some(b) = self.code.get_mut(at..at + 4) { b.copy_from_slice(&far.to_le_bytes()); }
        }
        let mut out = 0u32.to_le_bytes().to_vec();
        out.append(&mut self.code);
        out
    }
}

/// The same ones with these fields, all in one question. They must all be of one program.
pub(crate) fn more(these: &[IUIAutomationElement], fields: &[UIA_PROPERTY_ID]) -> Result<Vec<IUIAutomationElement>> {
    const OUT: i32 = 1; const REQUEST: i32 = 2;
    let op = CoreAutomationRemoteOperation::new()?;
    let id = |x: i32| AutomationRemoteOperationOperandId { Value: x };
    let mut p = Program::default();
    p.put(Do::Array, &[OUT]);
    p.raw(NEW_REQUEST, &[REQUEST]);
    for (n, f) in fields.iter().enumerate() { p.put(Do::Int, &[100 + n as i32, f.0]); p.raw(REQUEST_PROPERTY, &[REQUEST, 100 + n as i32]); }
    for (n, e) in these.iter().enumerate() {
        let at = 10_000 + n as i32;
        op.ImportElement(id(at), &e.cast::<AutomationElement>()?)?;
        p.raw(POPULATE, &[at, REQUEST]);
        p.put(Do::Append, &[OUT, at]);
    }
    p.put(Do::Halt, &[]);
    op.AddToResults(id(OUT))?;
    let got = op.Execute(&p.whole())?;
    if !got.HasOperand(id(OUT))? { return Err(windows::core::Error::from_hresult(got.ExtendedError()?)); }
    let out: IVector<IInspectable> = got.GetOperand(id(OUT))?.cast()?;
    (0..out.Size()?).map(|i| out.GetAt(i)?.cast()).collect()
}

/// Where to begin to look for the rows in sight.
#[derive(Clone, Copy)]
pub(crate) enum From<'a> { /** One that is known not to be in sight. */ After(&'a IUIAutomationElement), /** Where the newest is in a conversation. */ EndOf(&'a IUIAutomationElement), /** One that is known to be in sight. */ Seen(&'a IUIAutomationElement) }
/// What lies in a list and is no row of it.
pub(crate) const BESIDE: [UIA_CONTROLTYPE_ID; 3] = [UIA_ScrollBarControlTypeId, UIA_HeaderControlTypeId, UIA_ThumbControlTypeId];
/// The first child in sight of one that was scrolled far, looking at each of the first 64 and then at every sixteenth. A step takes 0.01 ms in
/// Edge, and there are no more than 2,400 of them: a list can hold a million.
pub(crate) fn first_seen(from: From) -> Result<Option<IUIAutomationElement>> {
    const OF: i32 = 1; const AT: i32 = 2; const TO: i32 = 3; const ON: i32 = 4; const BEFORE: i32 = 5; const OFFSCREEN: i32 = 6; const NO: i32 = 7; const IS: i32 = 8; const N: i32 = 9; const ONE: i32 = 10; const MOST: i32 = 11; const FOUND: i32 = 12; const ONE_BEFORE: i32 = 13; const BACK: i32 = 14; const HIDDEN: i32 = 15; const NEAR: i32 = 16; const KIND: i32 = 17; const ITS_KIND: i32 = 18; const BARS: i32 = 20;
    const TOP: u8 = 0; const END: u8 = 1; const GOT: u8 = 2; const UP: u8 = 3; const EACH: u8 = 4; const ON_ONE: u8 = 5;
    let op = CoreAutomationRemoteOperation::new()?;
    let id = |x: i32| AutomationRemoteOperationOperandId { Value: x };
    let mut p = Program::default();
    // The next one beside it is 1, the one before 2, the first child 3 and the last 4.
    let (first, on) = if matches!(from, From::EndOf(_)) { (4, 2) } else { (3, 1) };
    for (to, v) in [(TO, first), (ON, on), (BEFORE, 2), (OFFSCREEN, UIA_IsOffscreenPropertyId.0), (KIND, UIA_ControlTypePropertyId.0), (BARS, BESIDE[0].0), (BARS + 1, BESIDE[1].0), (BARS + 2, BESIDE[2].0)] { p.put(Do::Int, &[to, v]); }
    for (to, v) in [(N, 0), (ONE, 1), (MOST, 146), (BACK, 200), (NEAR, 64)] { p.put(Do::Uint, &[to, v]); }
    p.bool(NO, false);
    p.bool(FOUND, false);
    let (From::After(e) | From::EndOf(e) | From::Seen(e)) = from;
    op.ImportElement(id(if matches!(from, From::EndOf(_)) { OF } else { AT }), &e.cast::<AutomationElement>()?)?;
    match from { From::Seen(_) => p.jump(Do::Go, &[], GOT), From::EndOf(_) => p.put(Do::Navigate, &[AT, OF, TO]), From::After(_) => {} }
    p.place(EACH);
    p.put(Do::IsNull, &[IS, AT]);
    p.jump(Do::IfTrue, &[IS], END);
    p.put(Do::Property, &[HIDDEN, AT, OFFSCREEN, NO]);
    p.jump(Do::IfTrue, &[HIDDEN], ON_ONE);
    p.put(Do::Property, &[ITS_KIND, AT, KIND, NO]);
    for b in 0..BESIDE.len() as i32 { p.put(Do::Compare, &[IS, ITS_KIND, BARS + b, EQUAL]); p.jump(Do::IfTrue, &[IS], ON_ONE); }
    p.jump(Do::Go, &[], GOT);
    p.place(ON_ONE);
    p.put(Do::Navigate, &[AT, AT, ON]);
    p.put(Do::Add, &[N, ONE]);
    p.put(Do::Compare, &[IS, N, NEAR, LESS]);
    p.jump(Do::IfTrue, &[IS], EACH);
    p.put(Do::Uint, &[N, 0]);
    p.place(TOP);
    p.put(Do::IsNull, &[IS, AT]);
    p.jump(Do::IfTrue, &[IS], END);
    p.put(Do::Property, &[HIDDEN, AT, OFFSCREEN, NO]);
    p.jump(Do::IfFalse, &[HIDDEN], GOT);
    for _ in 0..16 { p.put(Do::Navigate, &[AT, AT, ON]); p.put(Do::IsNull, &[IS, AT]); p.jump(Do::IfTrue, &[IS], END); }
    p.put(Do::Add, &[N, ONE]);
    p.put(Do::Compare, &[IS, N, MOST, LESS]);
    p.jump(Do::IfTrue, &[IS], TOP);
    p.jump(Do::Go, &[], END);
    // Back to the first of those that are in sight together.
    p.place(GOT);
    p.bool(FOUND, true);
    p.put(Do::Uint, &[N, 0]);
    p.place(UP);
    p.put(Do::Navigate, &[ONE_BEFORE, AT, BEFORE]);
    p.put(Do::IsNull, &[IS, ONE_BEFORE]);
    p.jump(Do::IfTrue, &[IS], END);
    p.put(Do::Property, &[HIDDEN, ONE_BEFORE, OFFSCREEN, NO]);
    p.jump(Do::IfTrue, &[HIDDEN], END);
    p.put(Do::Set, &[AT, ONE_BEFORE]);
    p.put(Do::Add, &[N, ONE]);
    p.put(Do::Compare, &[IS, N, BACK, LESS]);
    p.jump(Do::IfTrue, &[IS], UP);
    p.place(END);
    p.put(Do::Halt, &[]);
    for a in [AT, FOUND] { op.AddToResults(id(a))?; }
    let got = op.Execute(&p.whole())?;
    if !got.HasOperand(id(FOUND))? || !got.GetOperand(id(FOUND))?.cast::<IReference<bool>>()?.Value()? { return Ok(None); }
    Ok(Some(got.GetOperand(id(AT))?.cast()?))
}

/// From these downwards, those nearest to the top first, each looked at when it is met. They must all be of one program. With an error nothing
/// could be read this way; when the other side broke off in the middle, what it had by then is here. It does so after 10,000 instructions: some 200
/// controls. An instruction costs nothing against a step from one control to the next (0.5 ms in WPF and Windows Forms) and against bringing one home
/// (0.25 and 0.4 ms there), so none comes home twice.
pub(crate) fn read(roots: &[Root], most: Ceiling) -> Result<Got> {
    const QUEUE: i32 = 1; const KINDS: i32 = 2; const HIDDENS: i32 = 3; const RECTS: i32 = 4; const ENDS: i32 = 5; const WHOLES: i32 = 6; const DOWNS: i32 = 7; const ACROSSES: i32 = 8; const AT: i32 = 9;
    const I: i32 = 10; const ONE: i32 = 11; const L: i32 = 12; const EACH: i32 = 13; const ALL: i32 = 14; const FIRST: i32 = 15; const NEXT: i32 = 16; const KIND: i32 = 17; const OFFSCREEN: i32 = 18; const NO: i32 = 19; const PLACE: i32 = 20; const ZERO: i32 = 21; const ROOTS: i32 = 22; const CAN_SCROLL: i32 = 23; const CAN_DOWN: i32 = 24; const CAN_ACROSS: i32 = 25;
    const REQUESTS: i32 = 26; const CLOSEDS: i32 = 27; const LISTED: i32 = 28; const TREES: i32 = 29; const SCROLLERS: i32 = 30; const BOXED: i32 = 31; const FOR_HIDDEN: i32 = 32; const FOR_BOX: i32 = 33; const FOR_OTHERS: i32 = 34;
    const LOOKS: i32 = 40; const OPEN: i32 = 41; const HOW: i32 = 42; const LEADS: i32 = 43; const TAILS: i32 = 44; const ASKS: i32 = 45; const LONG_LEAD: i32 = 46; const LONG_TAIL: i32 = 47; const SHORT_LEAD: i32 = 48; const SHORT_TAIL: i32 = 49;
    const SIZE: i32 = 50; const IS: i32 = 51; const E: i32 = 52; const ITS_KIND: i32 = 53; const KEY: i32 = 54; const REQUEST: i32 = 55; const N: i32 = 56; const CHILD: i32 = 57; const NONE_LEFT: i32 = 58; const IS_HIDDEN: i32 = 59; const RECT: i32 = 60; const HIGH: i32 = 61; const WIDE: i32 = 62; const RUN: i32 = 63; const LIMIT: i32 = 64; const TAIL_NOW: i32 = 65; const STEP_NOW: i32 = 66; const DOWN: i32 = 67; const ACROSS: i32 = 68; const IN_ROOTS: i32 = 69;
    const TOP: u8 = 0; const NEXT_ROOT: u8 = 1; const NO_ROOTS: u8 = 2; const KID: u8 = 3; const TAKE: u8 = 4; const OTHER: u8 = 5; const ASK: u8 = 6; const HIDE: u8 = 7; const BOX: u8 = 8; const PUT: u8 = 9; const GO_IN: u8 = 10; const LONG: u8 = 11; const LED: u8 = 12; const SHUT: u8 = 13; const STEP: u8 = 14; const HIDDEN_KID: u8 = 15; const NEXT_ONE: u8 = 16; const END: u8 = 17; const KNOWN: u8 = 18;
    /// Above all that can be found in one go.
    const A_ROOT: i32 = 1_000_000;
    let op = CoreAutomationRemoteOperation::new()?;
    let id = |x: i32| AutomationRemoteOperationOperandId { Value: x };
    let mut p = Program::default();
    for a in [QUEUE, KINDS, HIDDENS, RECTS, ENDS, WHOLES, DOWNS, ACROSSES, AT, LOOKS, OPEN, HOW, LEADS, TAILS, ASKS] { p.put(Do::Array, &[a]); }
    let looks = roots.iter().filter(|r| matches!(r.start, Start::Itself)).count();
    for (to, v) in [(I, 0), (L, 0), (ONE, 1), (EACH, most.each as i32), (ALL, most.all as i32), (ROOTS, looks as i32), (SHORT_LEAD, LEAD[0]), (LONG_LEAD, LEAD[1]), (SHORT_TAIL, TAIL[0]), (LONG_TAIL, TAIL[1])] { p.put(Do::Uint, &[to, v]); }
    for (to, v) in [(FIRST, 3), (NEXT, 1), (KIND, UIA_ControlTypePropertyId.0), (OFFSCREEN, UIA_IsOffscreenPropertyId.0), (PLACE, UIA_BoundingRectanglePropertyId.0), (CAN_SCROLL, UIA_IsScrollPatternAvailablePropertyId.0), (CAN_DOWN, UIA_ScrollVerticallyScrollablePropertyId.0), (CAN_ACROSS, UIA_ScrollHorizontallyScrollablePropertyId.0)] { p.put(Do::Int, &[to, v]); }
    p.bool(NO, false);
    p.bool(IN_ROOTS, true);
    p.raw(DOUBLE, &[ZERO, 0, 0]);
    for m in [REQUESTS, CLOSEDS, LISTED, TREES, SCROLLERS, BOXED] { p.put(Do::Map, &[m]); }
    let (mut free, mut ids) = (1000, std::collections::HashMap::new());
    let mut request = |p: &mut Program, to: i32, fields: &[UIA_PROPERTY_ID]| {
        p.raw(NEW_REQUEST, &[to]);
        for f in fields { let at = *ids.entry(f.0).or_insert_with(|| { free += 1; p.put(Do::Int, &[free, f.0]); free }); p.raw(REQUEST_PROPERTY, &[to, at]); }
    };
    request(&mut p, FOR_HIDDEN, HIDDEN);
    request(&mut p, FOR_BOX, HIDDEN_BOX);
    let mut key = 2000;
    for (n, (kinds, fields)) in ASKED.iter().enumerate() {
        let to = if kinds.is_empty() { FOR_OTHERS } else { 100 + n as i32 };
        request(&mut p, to, fields);
        for k in *kinds { key += 1; p.text(key, &k.0.to_string()); p.put(Do::Insert, &[REQUESTS, key, to]); }
    }
    // The lines under an open line can be in sight when it is not, and the first line of a tree can be one that is never shown.
    for (of, kinds) in [(CLOSEDS, CLOSED), (LISTED, LISTS), (TREES, &[UIA_TreeItemControlTypeId]), (SCROLLERS, SCROLLED), (BOXED, BOXES)] { for k in kinds { key += 1; p.text(key, &k.0.to_string()); p.put(Do::Insert, &[of, key, ONE]); } }
    for (n, r) in roots.iter().enumerate() {
        let (e, of) = (10_000 + n as i32, if let Start::After(a, _) = &r.start { a } else { &r.element });
        op.ImportElement(id(e), &of.cast::<AutomationElement>()?)?;
        if matches!(r.start, Start::Itself) { p.put(Do::Append, &[LOOKS, e]); continue; }
        let (is_list, met) = (is_list(r.kind), matches!(r.start, Start::After(_, true)));
        p.put(Do::Append, &[OPEN, e]);
        p.put(Do::Append, &[HOW, if matches!(r.start, Start::First) { FIRST } else { NEXT }]);
        p.put(Do::Append, &[LEADS, match (met, is_list) { (false, false) => LONG_LEAD, (false, true) => SHORT_LEAD, (true, false) => LONG_TAIL, (true, true) => SHORT_TAIL }]);
        p.put(Do::Append, &[TAILS, if is_list { SHORT_TAIL } else { LONG_TAIL }]);
        p.bool(IS, r.asks && may_scroll(r.kind)); p.put(Do::Append, &[ASKS, IS]);
        p.put(Do::Uint, &[SIZE, A_ROOT + n as i32]); p.put(Do::Append, &[AT, SIZE]);
    }

    // Those that are to be looked at themselves. Whatever they say of being out of sight, whoever sends us to them knows better.
    p.place(NEXT_ROOT);
    p.put(Do::Compare, &[IS, L, ROOTS, LESS]);
    p.jump(Do::IfFalse, &[IS], NO_ROOTS);
    p.put(Do::GetAt, &[CHILD, LOOKS, L]);
    p.put(Do::Add, &[L, ONE]);
    p.bool(IS_HIDDEN, false);
    p.jump(Do::Go, &[], TAKE);
    p.place(NO_ROOTS);
    p.bool(IN_ROOTS, false);

    p.place(TOP);
    p.put(Do::Size, &[SIZE, OPEN]);
    p.put(Do::Compare, &[IS, I, SIZE, LESS]);
    p.jump(Do::IfFalse, &[IS], END);
    p.put(Do::Size, &[SIZE, QUEUE]);
    p.put(Do::Compare, &[IS, SIZE, ALL, LESS]);
    p.jump(Do::IfFalse, &[IS], END);
    for (to, from) in [(E, OPEN), (STEP_NOW, HOW), (LIMIT, LEADS), (TAIL_NOW, TAILS), (IS, ASKS)] { p.put(Do::GetAt, &[to, from, I]); }
    for u in [N, RUN] { p.put(Do::Uint, &[u, 0]); }
    for b in [DOWN, ACROSS] { p.bool(b, false); }
    p.put(Do::Navigate, &[CHILD, E, STEP_NOW]);
    p.put(Do::IsNull, &[NONE_LEFT, CHILD]);
    p.jump(Do::IfTrue, &[NONE_LEFT], KNOWN);
    p.jump(Do::IfFalse, &[IS], KNOWN);
    p.put(Do::Property, &[IS, E, CAN_SCROLL, NO]);
    p.jump(Do::IfFalse, &[IS], KNOWN);
    p.put(Do::Property, &[DOWN, E, CAN_DOWN, NO]);
    p.put(Do::Property, &[ACROSS, E, CAN_ACROSS, NO]);
    p.place(KNOWN);
    // Said at once: with much in it the reading is broken off before the end of it.
    for (to, what) in [(DOWNS, DOWN), (ACROSSES, ACROSS)] { p.put(Do::Append, &[to, what]); }
    p.place(KID);
    p.put(Do::IsNull, &[NONE_LEFT, CHILD]);
    p.jump(Do::IfTrue, &[NONE_LEFT], NEXT_ONE);
    p.put(Do::Compare, &[IS, N, EACH, LESS]);
    p.jump(Do::IfFalse, &[IS], NEXT_ONE);
    p.put(Do::Property, &[IS_HIDDEN, CHILD, OFFSCREEN, NO]);
    p.jump(Do::IfTrue, &[IS_HIDDEN], HIDDEN_KID);
    p.put(Do::Uint, &[RUN, 0]);
    p.put(Do::Set, &[LIMIT, TAIL_NOW]);
    p.place(TAKE);
    p.put(Do::Property, &[ITS_KIND, CHILD, KIND, NO]);
    p.raw(STRINGIFY, &[KEY, ITS_KIND]);
    p.jump(Do::IfTrue, &[IS_HIDDEN], HIDE);
    p.put(Do::HasKey, &[IS, REQUESTS, KEY]);
    p.jump(Do::IfFalse, &[IS], OTHER);
    p.put(Do::Lookup, &[REQUEST, REQUESTS, KEY]);
    p.jump(Do::Go, &[], ASK);
    p.place(OTHER);
    p.put(Do::Set, &[REQUEST, FOR_OTHERS]);
    p.place(ASK);
    // It gives back another one that has the fields. The old one stays without.
    p.raw(POPULATE, &[CHILD, REQUEST]);
    p.put(Do::Property, &[RECT, CHILD, PLACE, NO]);
    for (to, what) in [(QUEUE, CHILD), (KINDS, ITS_KIND), (HIDDENS, IS_HIDDEN), (RECTS, RECT)] { p.put(Do::Append, &[to, what]); }
    p.put(Do::HasKey, &[IS, CLOSEDS, KEY]);
    p.jump(Do::IfTrue, &[IS], SHUT);
    // One that is nowhere holds nothing that is anywhere: that is how browsers keep what they do not show now. A page can lie in a box without
    // height, so it has to be both; and what we were sent to is looked into whatever it says.
    p.jump(Do::IfTrue, &[IN_ROOTS], GO_IN);
    p.put(Do::HasKey, &[IS, TREES, KEY]);
    p.jump(Do::IfTrue, &[IS], GO_IN);
    p.raw(IS_RECT, &[IS, RECT]);
    p.jump(Do::IfFalse, &[IS], GO_IN);
    p.raw(RECT_FIELD, &[HIGH, RECT, 0]);
    p.raw(RECT_FIELD, &[WIDE, RECT, 1]);
    p.raw(SUM, &[HIGH, HIGH, WIDE]);
    p.put(Do::Compare, &[IS, HIGH, ZERO, EQUAL]);
    p.jump(Do::IfTrue, &[IS], SHUT);
    p.place(GO_IN);
    p.put(Do::Append, &[OPEN, CHILD]);
    p.put(Do::Append, &[HOW, FIRST]);
    p.put(Do::HasKey, &[IS, LISTED, KEY]);
    p.jump(Do::IfFalse, &[IS], LONG);
    p.put(Do::Append, &[LEADS, SHORT_LEAD]);
    p.put(Do::Append, &[TAILS, SHORT_TAIL]);
    p.jump(Do::Go, &[], LED);
    p.place(LONG);
    p.put(Do::Append, &[LEADS, LONG_LEAD]);
    p.put(Do::Append, &[TAILS, LONG_TAIL]);
    p.place(LED);
    p.put(Do::HasKey, &[IS, SCROLLERS, KEY]);
    p.put(Do::Append, &[ASKS, IS]);
    p.put(Do::Size, &[SIZE, QUEUE]);
    p.put(Do::Append, &[AT, SIZE]);
    p.place(SHUT);
    p.jump(Do::IfTrue, &[IN_ROOTS], NEXT_ROOT);
    p.put(Do::Add, &[N, ONE]);
    p.place(STEP);
    p.put(Do::Navigate, &[CHILD, CHILD, NEXT]);
    p.jump(Do::Go, &[], KID);
    p.place(HIDDEN_KID);
    p.put(Do::Add, &[RUN, ONE]);
    p.put(Do::Compare, &[IS, RUN, LIMIT, LESS]);
    p.jump(Do::IfFalse, &[IS], NEXT_ONE);
    p.put(Do::Compare, &[IS, RUN, TAIL_NOW, LESS]);
    p.jump(Do::IfTrue, &[IS], TAKE);
    p.jump(Do::Go, &[], STEP);
    p.place(HIDE);
    p.put(Do::HasKey, &[IS, BOXED, KEY]);
    p.jump(Do::IfTrue, &[IS], BOX);
    p.raw(POPULATE, &[CHILD, FOR_HIDDEN]);
    p.jump(Do::Go, &[], PUT);
    p.place(BOX);
    p.raw(POPULATE, &[CHILD, FOR_BOX]);
    p.place(PUT);
    for (to, what) in [(QUEUE, CHILD), (KINDS, ITS_KIND), (HIDDENS, IS_HIDDEN), (RECTS, NO)] { p.put(Do::Append, &[to, what]); }
    p.put(Do::HasKey, &[IS, TREES, KEY]);
    p.jump(Do::IfTrue, &[IS], GO_IN);
    p.jump(Do::Go, &[], SHUT);
    p.place(NEXT_ONE);
    p.put(Do::Size, &[SIZE, QUEUE]);
    for (to, what) in [(WHOLES, NONE_LEFT), (ENDS, SIZE)] { p.put(Do::Append, &[to, what]); }
    p.put(Do::Add, &[I, ONE]);
    p.jump(Do::Go, &[], TOP);
    p.place(END);
    p.put(Do::Halt, &[]);

    for a in [QUEUE, KINDS, HIDDENS, RECTS, ENDS, WHOLES, DOWNS, ACROSSES, AT] { op.AddToResults(id(a))?; }
    let got = op.Execute(&p.whole())?;
    if !got.HasOperand(id(QUEUE))? { return Err(windows::core::Error::from_hresult(got.ExtendedError()?)); }
    let list = |a: i32| -> Result<IVector<IInspectable>> { got.GetOperand(id(a))?.cast() };
    let yes = |l: &IVector<IInspectable>, i: usize| l.GetAt(i as u32).and_then(|v| v.cast::<IReference<bool>>()?.Value()).unwrap_or(false);
    let many = |l: &IVector<IInspectable>, i: usize| -> Result<usize> { Ok(l.GetAt(i as u32)?.cast::<IReference<u32>>()?.Value()? as usize) };
    let (queue, kinds, hiddens, rects, ends, wholes, downs, acrosses, at) = (list(QUEUE)?, list(KINDS)?, list(HIDDENS)?, list(RECTS)?, list(ENDS)?, list(WHOLES)?, list(DOWNS)?, list(ACROSSES)?, list(AT)?);
    let (gone_in, opened, was_broken) = (ends.Size()? as usize, at.Size()? as usize, got.Status()? != AutomationRemoteOperationStatus::Success);
    let kind = |i: usize| -> Result<i32> { kinds.GetAt(i as u32)?.cast::<IReference<i32>>()?.Value() };
    let place = |i: usize| { let r = rects.GetAt(i as u32).and_then(|r| r.cast::<IReference<windows::Foundation::Rect>>()?.Value()).unwrap_or_default(); if [r.X, r.Y, r.Width, r.Height].iter().all(|n| n.is_finite()) { crate::win::from_rect(&windows::Win32::Foundation::RECT { left: r.X.round() as i32, top: r.Y.round() as i32, right: (r.X + r.Width).round() as i32, bottom: (r.Y + r.Height).round() as i32 }) } else { Rect::default() } };
    let mut out = Got { found: Vec::new(), open: Vec::with_capacity(opened) };
    let mut last_opened = 0;
    for n in 0..opened { let what = match many(&at, n)? { r if r >= A_ROOT as usize => In::Root(r - A_ROOT as usize), f => { last_opened = f; In::Found(f.saturating_sub(1)) } }; out.open.push(Open { what, end: End::NotYet, taken: 0, scrolls: None }); }
    let mut all = rects.Size()? as usize;
    // Where it broke off it may not have come to say that the last one holds something. Then that one is left for the next time.
    if was_broken && all > last_opened && let Some(last) = all.checked_sub(1) && !CLOSED.iter().any(|c| Ok(c.0) == kind(last)) && (!yes(&hiddens, last) || kind(last) == Ok(UIA_TreeItemControlTypeId.0)) { all = last; }
    let which: Vec<usize> = roots.iter().enumerate().filter(|(_, r)| matches!(r.start, Start::Itself)).map(|(n, _)| n).collect();
    out.found.reserve(all);
    let take = |found: &mut Vec<Found>, of: Option<In>, to: usize| -> Result<(usize, bool)> {
        let (before, mut met) = (found.len(), false);
        while found.len() < to.min(all) {
            let i = found.len();
            let hidden = yes(&hiddens, i);
            let Some(of) = of.or_else(|| which.get(i).map(|r| In::Itself(*r))) else { break };
            found.push(Found { element: queue.GetAt(i as u32)?.cast()?, kind: kind(i)?, hidden, rect: if hidden { Rect::default() } else { place(i) }, of });
            met |= !hidden;
        }
        Ok((found.len() - before, met))
    };
    take(&mut out.found, None, looks)?;
    let known = acrosses.Size()? as usize;
    for (n, o) in out.open.iter_mut().enumerate() {
        if n < known { o.scrolls = Some(Scrolls { down: yes(&downs, n), across: yes(&acrosses, n) }); }
        if n < gone_in {
            (o.taken, _) = take(&mut out.found, Some(o.what), many(&ends, n)?)?;
            o.end = if yes(&wholes, n) { End::Done { is_cut: false } } else if o.taken >= most.each as usize { End::Broken(out.found.len().checked_sub(1), true) } else { End::Done { is_cut: true } };
        } else if n == gone_in && was_broken && out.found.len() >= looks {
            // The one it was at when it broke off.
            let (taken, met) = take(&mut out.found, Some(o.what), all)?;
            (o.taken, o.end) = (taken, End::Broken(out.found.len().checked_sub(1).filter(|_| taken > 0), met));
        }
    }
    Ok(out)
}
