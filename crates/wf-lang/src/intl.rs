//! How a country writes numbers and dates and sorts words. Every JavaScript engine asks ICU for it, and so do we: Windows has it as
//! icu.dll since 2019 (version 1903). It is loaded when it is needed first, which takes a few milliseconds. An older Windows is asked in
//! its own way, without the choices.
use crate::run::Fault;
use crate::value::Val;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::ffi::c_void;
use std::sync::OnceLock;
use wf_base::{place, time};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

// SAFETY, where nothing else is said: a text goes with its length, or ends with a zero where ICU wants that (the name of a place, of a currency). What it writes goes into the room that
// `said` has, which it is told the size of. What `kept` gives is good until `kept` is called again, and is used before that.

type P = *mut c_void;
macro_rules! icu {
    ($($n:ident($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Icu { $($n: unsafe extern "C" fn($($a),*) $(-> $r)?),* }
        // SAFETY: the types above are those of icu.h, where every one of these functions has been since Windows brought it. The library is never let go of.
        // The signatures are those of icu.h.
        fn load() -> Option<Icu> { unsafe { let h = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?; Some(Icu { $($n: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($a),*) $(-> $r)?>(GetProcAddress(h, PCSTR(concat!(stringify!($n), "\0").as_ptr()))?)),* }) } }
    };
}
icu! {
    ucol_open(*const u8, *mut i32) -> P; ucol_close(P); ucol_setAttribute(P, i32, i32, *mut i32); ucol_strcollUTF8(P, *const u8, i32, *const u8, i32, *mut i32) -> i32;
    udatpg_open(*const u8, *mut i32) -> P; udatpg_close(P); udatpg_getBestPatternWithOptions(P, *const u16, i32, i32, *mut u16, i32, *mut i32) -> i32;
    udat_open(i32, i32, *const u8, *const u16, i32, *const u16, i32, *mut i32) -> P; udat_close(P); udat_format(P, f64, *mut u16, i32, P, *mut i32) -> i32;
    ucal_getCanonicalTimeZoneID(*const u16, i32, *mut u16, i32, *mut i8, *mut i32) -> i32; ucal_getDefaultTimeZone(*mut u16, i32, *mut i32) -> i32;
    unumf_openForSkeletonAndLocale(*const u16, i32, *const u8, *mut i32) -> P; unumf_close(P); unumf_openResult(*mut i32) -> P; unumf_closeResult(P); unumf_formatDouble(P, f64, P, *mut i32); unumf_resultToString(P, *mut u16, i32, *mut i32) -> i32;
    ucurr_getDefaultFractionDigits(*const u16, *mut i32) -> i32;
}
fn icu() -> Option<&'static Icu> { static ICU: OnceLock<Option<Icu>> = OnceLock::new(); ICU.get_or_init(load).as_ref() }

/// What was opened and is used again: a sorter, a format.
struct Kept { key: String, p: P, close: unsafe extern "C" fn(P) }
// SAFETY: closed once, by the function that belongs to it, and on the thread that opened it, which is the only one that sees it.
impl Drop for Kept { fn drop(&mut self) { unsafe { (self.close)(self.p) } } }
thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
    static SORTER: RefCell<(String, u8, P)> = const { RefCell::new((String::new(), u8::MAX, std::ptr::null_mut())) };
}
fn kept(key: String, close: unsafe extern "C" fn(P), make: impl FnOnce(&mut i32) -> P) -> Option<P> {
    if let Some(p) = KEPT.with(|k| k.borrow().iter().find(|k| k.key == key).map(|k| k.p)) { return Some(p); }
    let mut bad = 0;
    let p = make(&mut bad);
    if p.is_null() { return None; }
    let new = Kept { key, p, close };
    // Above 0 it is an error, below only a remark.
    if bad > 0 { return None; }
    KEPT.with(|k| { let mut k = k.borrow_mut(); if k.len() > 40 { k.clear(); SORTER.with(|s| s.borrow_mut().1 = u8::MAX); } k.push(new); });
    Some(p)
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
/// The text that something writes into the room it is given.
fn said(f: impl FnOnce(*mut u16, i32, *mut i32) -> i32) -> Option<String> {
    let (mut b, mut bad) = ([0u16; 300], 0);
    let n = f(b.as_mut_ptr(), b.len() as i32, &mut bad);
    if bad > 0 { return None; }
    Some(String::from_utf16_lossy(b.get(..n.max(0) as usize)?))
}
/// The name of a place with a 0 after it. Nothing means the person's own.
fn name(at: Option<&str>) -> String { let mut n = at.filter(|a| !a.is_empty() && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')).map_or_else(place::own, |a| a.replace('_', "-")); n.push('\0'); n }

/// The place that was asked for: "sv-SE", or the first of a list of them. What does not look like one never reaches ICU: a very long one
/// writes over memory in there.
pub fn place_of(v: &Val) -> Result<Option<String>, Fault> {
    let short = |s: &str| wf_base::text::cut(s, 61);
    let at = match v { Val::Str(s) => short(s), Val::List(l) => match l.borrow().first().and_then(Val::as_str) { Some(s) => short(s), None => return Ok(None) }, _ => return Ok(None) };
    let parts: Vec<&str> = at.split(['-', '_']).collect();
    let good = |p: &&str| (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric());
    if at.len() > 60 || !parts.iter().all(good) || parts[0].len() < 2 || !parts[0].bytes().all(|c| c.is_ascii_alphabetic()) { return Err(Fault::error("RangeError", format!("Incorrect locale information provided: {}. A place is written like sv-SE", wf_base::text::cut(&at, 40)))); }
    Ok(Some(at))
}

pub fn compare(a: &str, b: &str, at: Option<&str>, how: &Val) -> Ordering {
    let has = |k: &str| if how.is_nothing() { false } else { how.key(k).is_true() };
    let strong = if how.is_nothing() { 0 } else { match how.key("sensitivity").as_str() { Some("base") => 1, Some("accent") => 2, Some("case") => 3, _ => 0 } };
    let flags = strong | (has("numeric") as u8) << 2 | (has("ignorePunctuation") as u8) << 3 | match how.key("caseFirst").as_str() { Some("upper") => 16, Some("lower") => 32, _ => 0 };
    let Some(icu) = icu() else { return place::compare(a, b, at, matches!(strong, 1 | 2), has("numeric")) };
    let place = at.unwrap_or("");
    let p = SORTER.with(|s| { let s = s.borrow(); (s.1 == flags && s.0 == place).then_some(s.2) }).or_else(|| {
        let p = kept(format!("sort {place} {flags}"), icu.ucol_close, |bad| unsafe {
            let c = (icu.ucol_open)(name(at).as_ptr(), bad);
            let mut set = |what, to| if !c.is_null() { (icu.ucol_setAttribute)(c, what, to, bad) };
            // The numbers are those of icu.h: UCOL_NORMALIZATION_MODE, UCOL_STRENGTH, UCOL_CASE_LEVEL, UCOL_NUMERIC_COLLATION, UCOL_ALTERNATE_HANDLING, UCOL_CASE_FIRST.
            set(4, 17);
            if strong > 0 { set(5, if strong == 2 { 1 } else { 0 }); }
            if strong == 3 { set(3, 17); }
            if flags & 4 > 0 { set(7, 17); }
            if flags & 8 > 0 { set(1, 20); }
            if flags & 48 > 0 { set(2, if flags & 16 > 0 { 25 } else { 24 }); }
            c
        })?;
        SORTER.with(|s| *s.borrow_mut() = (place.into(), flags, p));
        Some(p)
    });
    let Some(p) = p else { return a.cmp(b) };
    let mut bad = 0;
    unsafe { (icu.ucol_strcollUTF8)(p, a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, &mut bad) }.cmp(&0)
}

pub fn number(n: f64, at: Option<&str>, o: &Val) -> Result<String, Fault> {
    let word = |k: &str| if o.is_nothing() { None } else { o.key(k).as_str().map(str::to_string) };
    let count = |k: &str, least: f64, most: f64| -> Result<Option<usize>, Fault> {
        let v = if o.is_nothing() { Val::Undefined } else { o.key(k) };
        if matches!(v, Val::Undefined) { return Ok(None); }
        let x = v.num().floor();
        if (least..=most).contains(&x) { Ok(Some(x as usize)) } else { Err(Fault::error("RangeError", format!("{k} value is out of range."))) }
    };
    let style = word("style").unwrap_or_default();
    let money = match (&*style, word("currency")) { ("currency", None) => return Err(Fault::error("TypeError", "Currency code is required with currency style.")), ("currency", c) => c.map(|c| c.to_uppercase()), _ => None };
    if money.as_ref().is_some_and(|c| c.len() != 3 || !c.bytes().all(|c| c.is_ascii_uppercase())) { return Err(Fault::error("RangeError", format!("Invalid currency code : {}", o.key("currency")))); }
    let (least, most) = (count("minimumFractionDigits", 0.0, 100.0)?, count("maximumFractionDigits", 0.0, 100.0)?);
    let Some(icu) = icu() else { return Ok(place::number(n, at, least.unwrap_or(0), most.unwrap_or(3)) + &money.map_or(String::new(), |c| format!("\u{a0}{c}"))) };
    let mut s = match &*style { "percent" => "percent scale/100".into(), "unit" => format!("unit/{}", word("unit").filter(|u| u.len() <= 50 && u.bytes().all(|c| c.is_ascii_lowercase() || c == b'-')).ok_or_else(|| Fault::error("RangeError", format!("Invalid unit argument '{}'", o.key("unit"))))?), _ => money.as_ref().map_or(String::new(), |c| format!("currency/{c}")) };
    let mut add = |t: &str| { s.push(' '); s += t; };
    match word("currencyDisplay").or(word("unitDisplay")).as_deref() { Some("narrowSymbol" | "narrow") => add("unit-width-narrow"), Some("code") => add("unit-width-iso-code"), Some("name" | "long") => add("unit-width-full-name"), _ => {} }
    match (word("notation").as_deref(), word("compactDisplay").as_deref()) { (Some("compact"), Some("long")) => add("compact-long"), (Some("compact"), _) => add("compact-short"), (Some("scientific"), _) => add("scientific"), (Some("engineering"), _) => add("engineering"), _ => {} }
    let compact = word("notation").as_deref() == Some("compact");
    let (figures, all) = (count("minimumSignificantDigits", 1.0, 21.0)?, count("maximumSignificantDigits", 1.0, 21.0)?);
    if figures.is_some() || all.is_some() { let x = figures.unwrap_or(1); add(&format!("{}{}", "@".repeat(x), "#".repeat(all.unwrap_or(21).saturating_sub(x)))); }
    else if !compact || least.is_some() || most.is_some() {
        let usual = match &money { Some(c) => unsafe { let w = wide(&format!("{c}\0")); (icu.ucurr_getDefaultFractionDigits)(w.as_ptr(), &mut 0) }.clamp(0, 10) as usize, None => 0 };
        let more = if money.is_some() { usual } else if style == "percent" || compact { 0 } else { 3 };
        let x = least.unwrap_or_else(|| usual.min(most.unwrap_or(usual)));
        let y = most.unwrap_or(more.max(x));
        if x > y { return Err(Fault::error("RangeError", "maximumFractionDigits value is out of range.")); }
        add(&if y == 0 { "precision-integer".into() } else { format!(".{}{}", "0".repeat(x), "#".repeat(y - x)) });
    }
    add("rounding-mode-half-up");
    if let Some(n) = count("minimumIntegerDigits", 1.0, 21.0)? { add(&format!("integer-width/+{}", "0".repeat(n))); }
    let grouping = if o.is_nothing() { Val::Undefined } else { o.key("useGrouping") };
    if grouping.same(&Val::Bool(false)) { add("group-off"); } else if compact || grouping.as_str() == Some("min2") { add("group-min2"); }
    match (word("signDisplay").as_deref(), word("currencySign").as_deref() == Some("accounting")) { (Some("always"), _) => add("sign-always"), (Some("never"), _) => add("sign-never"), (Some("exceptZero"), _) => add("sign-except-zero"), (Some("negative"), _) => add("sign-negative"), (_, true) => add("sign-accounting"), _ => {} }
    let open = |s: &str| kept(format!("number {} {s}", at.unwrap_or("")), icu.unumf_close, |bad| { let w = wide(s); unsafe { (icu.unumf_openForSkeletonAndLocale)(w.as_ptr(), w.len() as i32, name(at).as_ptr(), bad) } });
    let Some(f) = open(s.trim()) else { return Err(Fault::error("RangeError", format!("these choices for a number do not go together: {o}"))) };
    let r = Kept { key: String::new(), p: unsafe { (icu.unumf_openResult)(&mut 0) }, close: icu.unumf_closeResult };
    let r = if r.p.is_null() { None } else { Some(&r) };
    let out = r.and_then(|r| said(|b, room, bad| unsafe { (icu.unumf_formatDouble)(f, n, r.p, bad); (icu.unumf_resultToString)(r.p, b, room, bad) }));
    Ok(out.unwrap_or_else(|| crate::value::number(n)))
}

/// What is written when nothing is asked for: the day, the clock, or both; and whether any part that is asked for is enough.
#[derive(Clone, Copy, PartialEq)]
pub enum Usual { Day, Clock, Both, DayOrAny }

/// None for a time that is none.
pub fn date(ms: f64, at: Option<&str>, o: &Val, usual: Usual) -> Result<Option<String>, Fault> {
    let word = |k: &str| if o.is_nothing() { None } else { let v = o.key(k); if v.is_nothing() { None } else { Some(v.to_string()) } };
    let Some(c) = time::local(ms) else { return Ok(None) };
    let zone = word("timeZone");
    let Some(icu) = icu() else {
        if zone.is_some_and(|z| z != "UTC") { return Err(Fault::error("RangeError", "time zones need a newer Windows")); }
        return Ok(Some([(usual != Usual::Clock).then(|| place::date(&c, at, None)), matches!(usual, Usual::Clock | Usual::Both).then(|| place::time(&c, at, true))].into_iter().flatten().collect::<Vec<_>>().join(" ")));
    };
    let far = zone.as_ref().is_some_and(|z| z.is_empty() || z.len() > 60 || !z.is_ascii());
    let zone = zone.map(|z| wide(&z));
    if let Some(z) = &zone && (far || said(|b, room, bad| unsafe { (icu.ucal_getCanonicalTimeZoneID)(z.as_ptr(), z.len() as i32, b, room, std::ptr::null_mut(), bad) }).is_none()) { return Err(Fault::error("RangeError", format!("Invalid time zone specified: {}", o.key("timeZone")))); }
    let twelve = if o.is_nothing() { Val::Undefined } else { o.key("hour12") };
    let hours = match (&twelve, word("hourCycle").as_deref()) { (Val::Bool(true), _) | (Val::Undefined, Some("h12" | "h11")) => "h", (Val::Bool(false), _) | (Val::Undefined, Some("h23" | "h24")) => "H", _ => "j" };
    let (day, clock) = (word("dateStyle"), word("timeStyle"));
    let style = |s: &Option<String>| match s.as_deref() { Some("full") => 0, Some("long") => 1, Some("medium") => 2, Some(_) => 3, None => -1 };
    let (mut parts, mut has_day, mut has_clock) = (String::new(), false, false);
    if let (None, Some(s), "h" | "H") = (&day, &clock, hours) { parts = format!("{hours}mm{}", if s == "short" { "" } else { "ss" }); }
    let by_style = parts.is_empty() && (day.is_some() || clock.is_some());
    if parts.is_empty() && !by_style {
        for (k, ways) in [("weekday", "EEE EEEE EEEEE"), ("era", "G GGGG GGGGG"), ("year", "y yy"), ("month", "M MM MMM MMMM MMMMM"), ("day", "d dd"), ("hour", "j jj"), ("minute", "m mm"), ("second", "s ss")] {
            let Some(v) = word(k) else { continue };
            let ways: Vec<&str> = ways.split(' ').collect();
            let named = ways.len() - ways.len().min(3);
            let way = match &*v { "numeric" => 0, "2-digit" => 1, "short" => named, "long" => named + 1, "narrow" => named + 2, v => return Err(Fault::error("RangeError", format!("Value {v} out of range for the option {k}"))) };
            parts += &ways.get(way).copied().unwrap_or(ways[0]).replace('j', hours);
            if matches!(k, "weekday" | "year" | "month" | "day") { has_day = true; } else if k != "era" { has_clock = true; }
        }
        if let Some(n) = word("fractionalSecondDigits") { parts += &"S".repeat(n.parse::<usize>().unwrap_or(3).clamp(1, 3)); has_clock = true; }
        let none = match usual { Usual::Day => !has_day, Usual::Clock => !has_clock, _ => !has_day && !has_clock };
        if none { if usual != Usual::Clock { parts += "yMd"; } if matches!(usual, Usual::Clock | Usual::Both) { parts += hours; parts += "ms"; } }
        match word("timeZoneName").as_deref() { Some("long") => parts += "zzzz", Some("shortOffset") => parts += "O", Some("longOffset") => parts += "OOOO", Some("shortGeneric") => parts += "v", Some("longGeneric") => parts += "vvvv", Some(_) => parts += "z", None => {} }
    }
    if !by_style { return Ok(by_parts(icu, ms, at, &parts, &zone)); }
    Ok(kept(format!("style {} {}{} {zone:?}", at.unwrap_or(""), style(&day), style(&clock)), icu.udat_close, |bad| {
        let (z, zn) = zone.as_ref().map_or((std::ptr::null(), 0), |z| (z.as_ptr(), z.len() as i32));
        unsafe { (icu.udat_open)(style(&clock), style(&day), name(at).as_ptr(), z, zn, std::ptr::null(), 0, bad) }
    }).and_then(|f| written(icu, f, ms)))
}
/// The narrow space before AM is a plain one in every browser too, because so many scripts look for it.
fn written(icu: &Icu, f: P, ms: f64) -> Option<String> { said(|b, room, bad| unsafe { (icu.udat_format)(f, ms, b, room, std::ptr::null_mut(), bad) }).map(|s| s.replace('\u{202f}', " ")) }
/// The parts as ICU names them, "yMMMd", in the order of the place.
fn by_parts(icu: &Icu, ms: f64, at: Option<&str>, parts: &str, zone: &Option<Vec<u16>>) -> Option<String> {
    let place = at.unwrap_or("");
    let f = kept(format!("date {place} {parts} {zone:?}"), icu.udat_close, |bad| {
        let (z, zn) = zone.as_ref().map_or((std::ptr::null(), 0), |z| (z.as_ptr(), z.len() as i32));
        let n = name(at);
        let Some(g) = kept(format!("dates {place}"), icu.udatpg_close, |bad| unsafe { (icu.udatpg_open)(n.as_ptr(), bad) }) else { return std::ptr::null_mut() };
        let w = wide(parts);
        // UDATPG_MATCH_HOUR_FIELD_LENGTH: 09 stays 09 when two digits were asked for.
        let Some(p) = said(|b, room, bad| unsafe { (icu.udatpg_getBestPatternWithOptions)(g, w.as_ptr(), w.len() as i32, 1 << 11, b, room, bad) }) else { return std::ptr::null_mut() };
        let p = wide(&p);
        unsafe { (icu.udat_open)(-2, -2, n.as_ptr(), z, zn, p.as_ptr(), p.len() as i32, bad) }
    })?;
    written(icu, f, ms)
}

/// "Central European Standard Time", as it stands after a date.
pub fn zone_name(ms: f64) -> Option<String> { by_parts(icu()?, ms, None, "zzzz", &None) }
/// "Europe/Stockholm"
pub fn zone() -> Option<String> { let icu = icu()?; said(|b, room, bad| unsafe { (icu.ucal_getDefaultTimeZone)(b, room, bad) }) }
