//! How a country writes dates and numbers and sorts words. Windows knows it for every language, so nothing of it is carried along.
use crate::text::{from_wide, wide};
use crate::time::{Clock, to_system};
use windows::Win32::Globalization::*;
use windows::core::{HSTRING, PCWSTR};

// SAFETY, of all calls in here: a text is an `HSTRING`, ends with a zero, or goes with its length; a room is told with its size; and nothing is kept after the call.

/// "sv-SE". Nothing means the person's own settings.
fn name(place: Option<&str>) -> Option<HSTRING> {
    let p = place?;
    let h = HSTRING::from(p);
    unsafe { IsValidLocaleName(&h) }.as_bool().then_some(h)
}
fn at(n: &Option<HSTRING>) -> PCWSTR { n.as_ref().map_or(PCWSTR::null(), |h| PCWSTR(h.as_ptr())) }

/// The language and country the person has chosen in Windows, like "sv-SE".
pub fn own() -> String { let mut b = [0u16; 85]; unsafe { GetUserDefaultLocaleName(&mut b) }; from_wide(&b) }

/// `picture` as Windows writes them: "dddd d MMMM yyyy". None is the short date of the place.
pub fn date(c: &Clock, place: Option<&str>, picture: Option<&str>) -> String {
    let (n, p) = (name(place), picture.map(HSTRING::from));
    let mut b = [0u16; 200];
    unsafe { GetDateFormatEx(at(&n), if p.is_none() { DATE_SHORTDATE } else { ENUM_DATE_FORMATS_FLAGS(0) }, Some(&to_system(c)), at(&p), Some(&mut b), PCWSTR::null()) };
    from_wide(&b)
}
pub fn time(c: &Clock, place: Option<&str>, seconds: bool) -> String {
    let n = name(place);
    let mut b = [0u16; 100];
    unsafe { GetTimeFormatEx(at(&n), if seconds { TIME_FORMAT_FLAGS(0) } else { TIME_NOSECONDS }, Some(&to_system(c)), PCWSTR::null(), Some(&mut b)) };
    from_wide(&b)
}

fn info(n: &Option<HSTRING>, what: u32) -> String { let mut b = [0u16; 80]; unsafe { GetLocaleInfoEx(at(n), what, Some(&mut b)) }; from_wide(&b) }

/// 1 234 567,5 in Sweden, 1,234,567.5 in England.
pub fn number(v: f64, place: Option<&str>, least: usize, most: usize) -> String {
    if !v.is_finite() { return if v.is_nan() { "NaN" } else if v > 0.0 { "∞" } else { "-∞" }.into(); }
    let n = name(place);
    let (point, comma) = (info(&n, LOCALE_SDECIMAL), info(&n, LOCALE_STHOUSAND));
    let plain = format!("{:.most$}", v.abs());
    let (whole, part) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut part = part.to_string();
    while part.len() > least && part.ends_with('0') { part.pop(); }
    let mut out = String::new();
    if v < 0.0 && plain.bytes().any(|c| matches!(c, b'1'..=b'9')) { out.push('-'); }
    for (i, c) in whole.chars().enumerate() { if i > 0 && (whole.len() - i) % 3 == 0 { out += &comma; } out.push(c); }
    if !part.is_empty() { out += &point; out += &part; }
    out
}

/// A text from before Unicode, in the code page the computer is set to.
pub fn from_code_page(b: &[u8]) -> String {
    if b.is_empty() { return String::new(); }
    let n = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, None) };
    let mut w = vec![0u16; n.max(0) as usize];
    unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w)) };
    String::from_utf16_lossy(&w)
}

/// Which of the two comes first where the person lives: å, ä and ö after z in Sweden.
pub fn compare(a: &str, b: &str, place: Option<&str>, any_case: bool, by_number: bool) -> std::cmp::Ordering {
    let n = name(place);
    let mut flags = COMPARE_STRING_FLAGS(0);
    if any_case { flags |= LINGUISTIC_IGNORECASE; }
    if by_number { flags |= SORT_DIGITSASNUMBERS; }
    let (x, y) = (wide(a), wide(b));
    match unsafe { CompareStringEx(at(&n), flags, &x[..x.len() - 1], &y[..y.len() - 1], None, None, None) } { CSTR_LESS_THAN => std::cmp::Ordering::Less, CSTR_GREATER_THAN => std::cmp::Ordering::Greater, CSTR_EQUAL => std::cmp::Ordering::Equal, _ => a.cmp(b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_each_country_writes_it() {
        let c = crate::time::utc(1_798_621_200_000.0).unwrap();
        assert_eq!((date(&c, Some("sv-SE"), None), date(&c, Some("en-US"), None), date(&c, Some("sv-SE"), Some("dddd d MMMM yyyy"))), ("2026-12-30".into(), "12/30/2026".into(), "onsdag 30 december 2026".into()));
        assert_eq!((number(-1234567.891, Some("sv-SE"), 0, 2), number(1234.5, Some("en-US"), 2, 2), number(5.0, Some("en-US"), 0, 3)), ("-1\u{a0}234\u{a0}567,89".into(), "1,234.50".into(), "5".into()));
        assert_eq!(time(&c, Some("sv-SE"), false), "09:00");
    }
    #[test]
    fn sorted_as_in_the_country() {
        use std::cmp::Ordering::*;
        assert_eq!((compare("ö", "z", Some("sv-SE"), false, false), compare("ö", "z", Some("de-DE"), false, false)), (Greater, Less));
        assert_eq!((compare("file10", "file9", None, false, true), compare("A", "a", None, true, false)), (Greater, Equal));
    }
}
