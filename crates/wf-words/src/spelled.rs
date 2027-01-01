//! Numbers as they are said: Windows has the words for them in every language itself (ICU). Loaded only when somebody has said a yes or a no
//! with something beside it.
use crate::letters::folded;
use crate::pack::LANGUAGES;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{s, w};

const MOST: i32 = 99;

/// The number these words are, in one of the languages or in digits.
pub fn number(words: &[String], languages: &[usize]) -> Option<u32> {
    // "Forty-seven" and "forty seven", "fyrtiosju" and "fyrtio sju".
    let one = words.concat();
    if !one.is_empty() && one.bytes().all(|c| c.is_ascii_digit()) { return one.parse().ok().filter(|_| one.len() <= 4); }
    languages.iter().find_map(|l| all(*l)?.iter().find(|(word, _)| *word == one).map(|(_, n)| *n))
}

type Spelled = Vec<(String, u32)>;
fn all(language: usize) -> Option<&'static Spelled> {
    static ALL: [OnceLock<Spelled>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    Some(ALL.get(language)?.get_or_init(|| LANGUAGES.get(language).and_then(|l| spell(l.0)).unwrap_or_default()))
}

type Open = unsafe extern "C" fn(style: i32, pattern: *const u16, length: i32, locale: *const u8, wrong: *mut c_void, error: *mut i32) -> *mut c_void;
type Format = unsafe extern "C" fn(it: *mut c_void, number: i32, to: *mut u16, room: i32, place: *mut c_void, error: *mut i32) -> i32;
type GetText = unsafe extern "C" fn(it: *mut c_void, tag: i32, to: *mut u16, room: i32, error: *mut i32) -> i32;
type SetText = unsafe extern "C" fn(it: *mut c_void, tag: i32, text: *const u16, length: i32, error: *mut i32);
type Close = unsafe extern "C" fn(it: *mut c_void);
const SPELLED_OUT: i32 = 5;
const DEFAULT_RULES: i32 = 6;
const PUBLIC_RULES: i32 = 7;

/// One to ninety-nine, in each way they are counted there (один, одна, одно).
fn spell(language: &str) -> Option<Spelled> {
    let locale: Vec<u8> = (if language == "no" { "nb" } else { language }).bytes().chain([0]).collect();
    let mut all = Spelled::new();
    // SAFETY: the functions are those of ICU's stable C surface, as Microsoft documents them; every room is told with its length, and what is
    // opened is closed. The library stays loaded: it is Windows' own.
    unsafe {
        let icu = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let open: Open = std::mem::transmute(GetProcAddress(icu, s!("unum_open"))?);
        let format: Format = std::mem::transmute(GetProcAddress(icu, s!("unum_format"))?);
        let get: GetText = std::mem::transmute(GetProcAddress(icu, s!("unum_getTextAttribute"))?);
        let set: SetText = std::mem::transmute(GetProcAddress(icu, s!("unum_setTextAttribute"))?);
        let close: Close = std::mem::transmute(GetProcAddress(icu, s!("unum_close"))?);
        let mut error = 0;
        let it = open(SPELLED_OUT, std::ptr::null(), 0, locale.as_ptr(), std::ptr::null_mut(), &mut error);
        if it.is_null() { return None; }
        let mut room = [0u16; 2048];
        // Below zero is only a remark, such as that Swedish is taken for Swedish in Sweden.
        let n = if error <= 0 { get(it, PUBLIC_RULES, room.as_mut_ptr(), room.len() as i32, &mut error) } else { 0 };
        let rules = String::from_utf16_lossy(room.get(..n.max(0) as usize).unwrap_or_default());
        for rule in [""].into_iter().chain(rules.split(';').filter(|r| r.starts_with("%spellout-cardinal") || *r == "%spellout-numbering")) {
            error = 0;
            if !rule.is_empty() {
                let rule: Vec<u16> = rule.encode_utf16().collect();
                set(it, DEFAULT_RULES, rule.as_ptr(), rule.len() as i32, &mut error);
                if error > 0 { continue; }
            }
            for number in 1..=MOST {
                error = 0;
                let n = format(it, number, room.as_mut_ptr(), room.len() as i32, std::ptr::null_mut(), &mut error);
                let Some(word) = room.get(..n.max(0) as usize).filter(|w| error <= 0 && !w.is_empty()) else { continue };
                let word = folded(&String::from_utf16_lossy(word)).concat();
                if !all.iter().any(|(w, _)| *w == word) { all.push((word, number as u32)); }
            }
        }
        close(it);
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_can_spell_in_every_language() {
        for (i, (code, ..)) in LANGUAGES.iter().enumerate() {
            let all = all(i).unwrap();
            let missing: Vec<u32> = (21..=99).filter(|n| !all.iter().any(|(_, v)| v == n)).collect();
            println!("{code}: {} ways, 47 is {:?}", all.len(), all.iter().filter(|(_, n)| *n == 47).map(|(w, _)| w).collect::<Vec<_>>());
            assert!(missing.is_empty(), "{code}: {missing:?}");
        }
    }
}
