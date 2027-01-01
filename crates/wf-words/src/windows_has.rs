//! The languages of the person, as this computer knows them.
use crate::known;
use windows::Win32::Globalization::{GetUserPreferredUILanguages, LCIDToLocaleName, MUI_LANGUAGE_NAME};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_MULTI_SZ, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
use windows::core::{PWSTR, w};

/// The person's languages as Windows has them, best first, only those we know; "en" when none is. First what Windows itself is shown in,
/// then those chosen in its settings, then those there is a keyboard for, then the one dates and numbers are written in.
pub fn of_windows() -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for tag in shown().into_iter().chain(chosen()).chain(keyboards()).chain([wf_base::place::own()]) {
        if let Some(l) = known(&tag) && !all.iter().any(|a| a == l) { all.push(l.to_string()); }
    }
    if all.is_empty() { all.push("en".into()); }
    all
}

/// Texts one after another, each ended by a zero.
fn split(all: &[u16]) -> Vec<String> { all.split(|c| *c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect() }

fn shown() -> Vec<String> {
    let (mut count, mut size) = (0, 0);
    // SAFETY: asked for the size first, and the second time given a room of that size.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut size).is_err() { return Vec::new(); }
        let mut room = vec![0u16; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(room.as_mut_ptr())), &mut size).is_err() { return Vec::new(); }
        split(&room)
    }
}

fn chosen() -> Vec<String> {
    let mut room = [0u16; 2048];
    let mut size = size_of_val(&room) as u32;
    // SAFETY: the size of the room is told in bytes; a longer list is refused by Windows, and then there is none.
    let went = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Control Panel\International\User Profile"), w!("Languages"), RRF_RT_REG_MULTI_SZ, None, Some(room.as_mut_ptr().cast()), Some(&mut size)) };
    if went.is_err() { return Vec::new(); }
    split(room.get(..size as usize / 2).unwrap_or_default())
}

fn keyboards() -> Vec<String> {
    // SAFETY: as many as there is room for are written, and their number is told.
    let all = unsafe {
        let mut all = vec![Default::default(); GetKeyboardLayoutList(None).clamp(0, 64) as usize];
        let n = if all.is_empty() { 0 } else { GetKeyboardLayoutList(Some(&mut all)) };
        all.truncate(n.max(0) as usize);
        all
    };
    // The lower half says for which language it is used, the upper which keyboard it is.
    all.iter().filter_map(|k| name_of((k.0 as usize & 0xffff) as u32)).collect()
}
fn name_of(id: u32) -> Option<String> {
    let mut room = [0u16; 85];
    // SAFETY: the room is as long as Windows says a name can be.
    let n = unsafe { LCIDToLocaleName(id, Some(&mut room), 0) };
    (n > 1).then(|| wf_base::text::from_wide(&room))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_is_always_one_and_never_the_same_twice() {
        let all = of_windows();
        println!("{all:?} of {:?} {:?} {:?}", shown(), chosen(), keyboards());
        assert!(!all.is_empty() && all.iter().all(|l| known(l) == Some(l)));
        assert!(all.iter().enumerate().all(|(i, l)| !all[..i].contains(l)));
        assert_eq!(name_of(0x041d).as_deref(), Some("sv-SE"));
    }
}
