//! The menus of older programs: Windows itself knows what is in them, and gives their orders to the program without opening anything.
use crate::input::trouble;
use crate::pick::means;
use crate::win::{ask, hwnd};
use crate::{Found, Snag, Trouble};
use wf_base::text::{cut, plain_name};
use wf_eyes::{Can, Control, Kind, State, Tri, Window};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PWSTR;

/// The kind of control that is a line in such a menu. It has no element: its number in the program stands in `auto_id`.
pub const CLASS: &str = "#menu";

struct Line { name: String, id: u32, sub: Option<HMENU>, is_off: bool, is_ticked: bool }
/// None when it holds something without words, painted by its program: then nobody knows what is what.
fn lines(m: HMENU) -> Option<Vec<Line>> {
    let n = unsafe { GetMenuItemCount(Some(m)) };
    if !(0..=500).contains(&n) { return None; }
    let mut v = Vec::new();
    for i in 0..n as u32 {
        let mut b = [0u16; 260];
        let mut it = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU, dwTypeData: PWSTR(b.as_mut_ptr()), cch: b.len() as u32 - 1, ..Default::default() };
        unsafe { GetMenuItemInfoW(m, i, true, &mut it) }.ok()?;
        if it.fType.contains(MFT_SEPARATOR) { continue; }
        let name = wf_base::text::from_wide(&b);
        if it.fType.contains(MFT_OWNERDRAW) && name.is_empty() { return None; }
        v.push(Line { name: name.split('\t').next().unwrap_or("").replace('&', ""), id: it.wID, sub: (!it.hSubMenu.is_invalid()).then_some(it.hSubMenu), is_off: it.fState.0 & (MFS_DISABLED.0 | MFS_GRAYED.0) != 0, is_ticked: it.fState.contains(MFS_CHECKED) });
    }
    Some(v)
}

/// None when the window has no such menu, or one that does not say what is in it: then it is opened like any other.
pub fn find(w: &Window, way: &[&str]) -> Option<Result<Found, Trouble>> {
    let h = hwnd(w.id);
    let top = Some(unsafe { GetMenu(h) }).filter(|m| !m.is_invalid())?;
    // Some want the place of the line and not its number. Those are few, and are opened.
    let mut info = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_STYLE, ..Default::default() };
    if unsafe { GetMenuInfo(top, &mut info) }.is_ok() && info.dwStyle.contains(MNS_NOTIFYBYPOS) { return None; }
    if lines(top)?.is_empty() { return None; }
    // Programs switch their lines on and off when the menu is about to be shown.
    ask(h, WM_INITMENU, top.0 as usize, 0);
    let mut menu = top;
    for (n, part) in way.iter().enumerate() {
        let all = lines(menu)?;
        let want = plain_name(part);
        let best = all.iter().filter_map(|l| means(&l.name, &want)).min();
        let hits: Vec<(usize, &Line)> = all.iter().enumerate().filter(|(_, l)| best.is_some() && means(&l.name, &want) == best).collect();
        let (at, l) = match hits[..] {
            [one] => one,
            [] => { if n == 0 { return None; } return Some(Err(trouble(Snag::NotThere, format!("the menu '{}' has no '{}'. It has: {}", way.get(n - 1).unwrap_or(&""), cut(part, 60), cut(&all.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", "), 600))))); }
            _ => return Some(Err(trouble(Snag::Several, format!("several lines begin with '{}': {}. Give the whole name", cut(part, 60), hits.iter().map(|h| h.1.name.as_str()).collect::<Vec<_>>().join(", "))))),
        };
        if n + 1 == way.len() {
            if let Some(m) = l.sub { ask(h, WM_INITMENUPOPUP, m.0 as usize, at as isize); return Some(Err(trouble(Snag::WrongUse, format!("'{}' is a menu of its own. It has: {}", l.name, lines(m).map(|v| v.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(", ")).unwrap_or_default())))); }
            if l.is_off { return Some(Err(trouble(Snag::SwitchedOff, format!("'{}' is there and cannot be used now", l.name)))); }
            let c = Control { n: 0, kind: Kind::MenuItem, name: l.name.clone(), value: None, hint: None, state: State { ticked: l.is_ticked.then_some(Tri::Yes), ..Default::default() }, can: Can { press: true, ..Default::default() }, rect: w.rect, window: w.id, depth: 0, parent: None, made_by: "Win32".into(), class: CLASS.into(), auto_id: l.id.to_string().into(), count: None, range: None, element: None };
            return Some(Ok(Found { at: w.rect.middle(), around: way.join(" > "), window: w.clone(), control: Some(c) }));
        }
        menu = l.sub?;
        ask(h, WM_INITMENUPOPUP, menu.0 as usize, at as isize);
    }
    None
}
/// The order the line stands for, as the menu itself would send it.
pub fn press(c: &Control) -> Result<(), Trouble> {
    let Ok(id) = c.auto_id.parse::<u32>() else { return Err(trouble(Snag::Failed, "that line of the menu has no number")) };
    let h = hwnd(c.window);
    crate::win::post(h, WM_COMMAND, (id & 0xFFFF) as usize, 0)
}
