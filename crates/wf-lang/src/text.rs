//! What texts can do. Characters are counted as whole characters, also those that JavaScript counts as two: a text here cannot hold half
//! of one, and so whatever takes a text apart and puts it together again keeps them.
use crate::regex::{Found, Regex};
use crate::run::{Args, Fault, Machine, type_error};
use crate::table::Table;
use crate::value::{Row, Val, all_blank, first, is_space};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

type Is<T = Val> = Result<T, Fault>;

/// The long text that was looked into last: how many characters it has, and where the last of them that was asked for begins.
struct Walk { s: Rc<str>, chars: usize, c: usize, b: usize }
thread_local! {
    static LAST: RefCell<Option<Walk>> = const { RefCell::new(None) };
    static LETTERS: RefCell<Vec<Rc<str>>> = const { RefCell::new(Vec::new()) };
}
/// Lets go of the text that was looked into last.
pub fn forget() { let _ = LAST.try_with(|w| w.take()); }

fn walk<T>(s: &Rc<str>, f: impl FnOnce(&mut Walk) -> T) -> T {
    let mut w = LAST.with(|w| w.take()).filter(|w| Rc::ptr_eq(&w.s, s)).unwrap_or_else(|| Walk { s: s.clone(), chars: if s.is_ascii() { s.len() } else { s.chars().count() }, c: 0, b: 0 });
    let r = f(&mut w);
    LAST.with(|l| *l.borrow_mut() = Some(w));
    r
}
const SHORT: usize = 100;
/// Whether its characters were counted already.
pub fn is_known(s: &Rc<str>) -> bool { s.len() < SHORT || LAST.with(|w| w.borrow().as_ref().is_some_and(|w| Rc::ptr_eq(&w.s, s))) }

/// Long texts are gone through in parts of this size, so that a stop is heard in between.
pub const PART: usize = 1 << 16;
/// The part ends before white space or else before another character of ASCII, where nothing belongs together with what comes after.
pub fn in_parts(m: &Machine, mut s: &str, mut f: impl FnMut(&str)) -> Is<()> {
    while !s.is_empty() {
        let mut n = PART.min(s.len());
        if n < s.len() {
            let b = &s.as_bytes()[1..n];
            n = b.iter().rposition(u8::is_ascii_whitespace).or_else(|| b.iter().rposition(u8::is_ascii)).map_or(n, |i| i + 1);
            while !s.is_char_boundary(n) { n += 1; }
        }
        m.work(n)?;
        let (now, rest) = s.split_at(n);
        f(now);
        s = rest;
    }
    Ok(())
}
/// Without the blanks before it and after it, of which there may be millions.
pub fn trimmed<'a>(m: &Machine, mut s: &'a str, start: bool, end: bool) -> Is<&'a str> {
    const N: usize = 1024;
    while start && s.len() > N && all_blank(&s.as_bytes()[..N]) { m.work(N)?; s = &s[N..]; }
    while end && s.len() > N && all_blank(&s.as_bytes()[s.len() - N..]) { m.work(N)?; s = &s[..s.len() - N]; }
    if start { s = s.trim_start_matches(is_space); }
    if end { s = s.trim_end_matches(is_space); }
    Ok(s)
}
/// Whether a text begins with another.
fn begins(m: &Machine, s: &[u8], w: &[u8]) -> Is<bool> {
    let Some(s) = s.get(..w.len()) else { return Ok(false) };
    for (x, y) in s.chunks(PART).zip(w.chunks(PART)) { m.work(x.len())?; if x != y { return Ok(false); } }
    Ok(true)
}
/// Where a text stands in another, looked for from a place on, or up to it from the end.
fn seek(m: &Machine, s: &str, w: &str, at: usize, back: bool) -> Is<Option<usize>> {
    const FAR: usize = 1 << 20;
    // For what is very long itself a sum over as many bytes goes along, and only where it is the same the two are compared.
    if w.len() > FAR {
        const BY: u64 = 0x100_0000_01b3;
        let (b, w, n) = (s.as_bytes(), w.as_bytes(), w.len());
        let byte = |i: usize| if back { b[at - 1 - i] } else { b[at + i] } as u64;
        let Some(more) = (if back { at } else { b.len() - at }).checked_sub(n) else { return Ok(None) };
        let (mut sum, mut wanted, mut top) = (0u64, 0u64, 1u64);
        for i in 0..n {
            if i % 4096 == 0 { m.work(PART)?; }
            sum = sum.wrapping_mul(BY).wrapping_add(byte(i));
            wanted = wanted.wrapping_mul(BY).wrapping_add(w[if back { n - 1 - i } else { i }] as u64);
            if i > 0 { top = top.wrapping_mul(BY); }
        }
        for i in 0..=more {
            if i % 4096 == 0 { m.work(PART)?; }
            let x = if back { at - i - n } else { at + i };
            if sum == wanted && begins(m, &b[x..], w)? { return Ok(Some(x)); }
            if i < more { sum = sum.wrapping_sub(byte(i).wrapping_mul(top)).wrapping_mul(BY).wrapping_add(byte(i + n)); }
        }
        return Ok(None);
    }
    let (mut from, mut to) = if back { (0, at) } else { (at, s.len()) };
    loop {
        let (mut x, mut y) = if back { (to.saturating_sub(FAR + w.len()).max(from), to) } else { (from, from.saturating_add(FAR + w.len()).min(to)) };
        while !s.is_char_boundary(x) { x -= 1; }
        while !s.is_char_boundary(y) { y += 1; }
        let part = &s[x..y];
        let one = if let [b] = w.as_bytes() { Some(*b as char) } else { None };
        let i = match (one, back) { (Some(c), false) => part.find(c), (Some(c), true) => part.rfind(c), (None, false) => part.find(w), (None, true) => part.rfind(w) };
        m.work(128 + match i { None => y - x, Some(i) if back => y - x - i, Some(i) => i })?;
        if let Some(i) = i { return Ok(Some(x + i)); }
        if back { if x <= from { return Ok(None); } to = x + w.len(); while !s.is_char_boundary(to) { to += 1; } } else { if y >= to { return Ok(None); } from = y - w.len(); while !s.is_char_boundary(from) { from -= 1; } }
    }
}

pub fn length(s: &Rc<str>) -> usize { if s.len() < SHORT { if s.is_ascii() { s.len() } else { s.chars().count() } } else { walk(s, |w| w.chars) } }
/// Where a character begins, in bytes.
pub fn byte(s: &Rc<str>, i: usize) -> usize {
    if s.len() < SHORT { return if s.is_ascii() { i.min(s.len()) } else { s.char_indices().nth(i).map_or(s.len(), |(b, _)| b) }; }
    walk(s, |w| {
        if i >= w.chars { return s.len(); }
        if w.chars == s.len() { return i; }
        if i < w.c / 2 { (w.c, w.b) = (0, 0); }
        w.b = if i >= w.c { w.b + s[w.b..].char_indices().nth(i - w.c).map_or(0, |(b, _)| b) } else { s[..w.b].char_indices().rev().nth(w.c - i - 1).map_or(0, |(b, _)| b) };
        w.c = i;
        w.b
    })
}
/// Which character a byte belongs to.
pub fn index(s: &Rc<str>, b: usize) -> usize {
    if s.len() < SHORT { return if s.is_ascii() { b } else { s[..b].chars().count() }; }
    walk(s, |w| {
        if w.chars == s.len() { return b; }
        w.c = if b >= w.b { w.c + s[w.b..b].chars().count() } else { w.c - s[b..w.b].chars().count() };
        w.b = b;
        w.c
    })
}
pub fn char_at(s: &Rc<str>, i: usize) -> Option<char> { s[byte(s, i)..].chars().next() }
/// A text of one character. Those of ASCII are there already.
pub fn letter(c: char) -> Val {
    if c.is_ascii() { return Val::Str(LETTERS.with(|l| { let mut l = l.borrow_mut(); if l.is_empty() { l.extend((0..128u8).map(|b| Rc::from((b as char).to_string()))); } l[c as usize].clone() })); }
    Val::from(&*c.encode_utf8(&mut [0; 4]))
}
fn part(m: &Machine, s: &Rc<str>, from: usize, to: usize) -> Is { if from >= to { return Ok("".into()); } let (x, y) = (byte(s, from), byte(s, to)); if (x, y) == (0, s.len()) { Ok(Val::Str(s.clone())) } else { m.piece(&s[x..y]) } }

/// As a whole number: NaN is 0.
pub fn whole(n: f64) -> f64 { if n.is_nan() { 0.0 } else { n.trunc() } }
/// A place that may be counted from the end.
pub fn place_in(m: &Machine, v: &Val, len: usize, or: usize) -> Is<usize> {
    if matches!(v, Val::Undefined) { return Ok(or); }
    let n = whole(m.number(v)?);
    Ok(if n < 0.0 { (len as f64 + n).max(0.0) as usize } else { n.min(len as f64) as usize })
}

/// The order of the code units of UTF-16, which is not that of the bytes for what lies beyond the first 65536.
pub fn by_units(a: &str, b: &str) -> Ordering {
    // Most of what is long and the same is passed over quickly.
    let same = a.as_bytes().chunks(256).zip(b.as_bytes().chunks(256)).take_while(|(x, y)| x == y).count() * 256;
    let n = a.bytes().skip(same).zip(b.bytes().skip(same)).position(|(x, y)| x != y).map(|i| same + i);
    match n { Some(i) if a.as_bytes()[i] >= 0xEE && b.as_bytes()[i] >= 0xEE => a.encode_utf16().cmp(b.encode_utf16()), _ => a.cmp(b) }
}

pub const CAN: &str = "at charAt charCodeAt codePointAt concat endsWith includes indexOf lastIndexOf localeCompare match matchAll normalize padEnd padStart repeat replace replaceAll search slice split startsWith substring substr toLowerCase toUpperCase toLocaleLowerCase toLocaleUpperCase trim trimStart trimEnd trimLeft trimRight toString valueOf";

pub fn method(m: &Machine, s: &Rc<str>, name: &str, a: &Args) -> Is<Option<Val>> {
    let arg = |i: usize| m.text_of(&a.get(i));
    let num = |i: usize| m.number(&a.get(i)).map(whole);
    if !is_known(s) { m.work(s.len())?; }
    let len = || length(s);
    // Where the search begins.
    let from = |i: usize| -> Is<usize> { let n = num(i)?; Ok(if n <= 0.0 { 0 } else { byte(s, n.min(s.len() as f64) as usize) }) };
    let no_pattern = || if let Val::Regex(_) = a.get(0) { type_error(format!("{name} takes a text and no pattern: use .test, .match or .search")) } else { Ok(()) };
    let place = |b: Option<usize>| b.map_or(Val::Num(-1.0), |b| index(s, b).into());
    Ok(Some(match name {
        "at" => { let n = num(0)?; let n = if n < 0.0 { n + len() as f64 } else { n }; if n < 0.0 || n > s.len() as f64 { Val::Undefined } else { char_at(s, n as usize).map_or(Val::Undefined, letter) } }
        "charAt" | "charCodeAt" | "codePointAt" => {
            let n = num(0)?;
            let c = if n < 0.0 || n > s.len() as f64 { None } else { char_at(s, n as usize) };
            match name { "charAt" => c.map_or("".into(), letter), "charCodeAt" => c.map_or(f64::NAN, |c| c as u32 as f64).into(), _ => c.map_or(Val::Undefined, |c| (c as u32 as f64).into()) }
        }
        "concat" => { let mut o = m.build(); o.add(s); for v in &a.all { o.add(&m.text_of(v)?); m.may_be(o.len())?; } o.done(m)? }
        "startsWith" => { no_pattern()?; begins(m, &s.as_bytes()[from(1)?..], arg(0)?.as_bytes())?.into() }
        "endsWith" => { no_pattern()?; let to = if matches!(a.get(1), Val::Undefined) { s.len() } else { from(1)? }; s[..to].ends_with(&*arg(0)?).into() }
        "includes" => { no_pattern()?; seek(m, s, &arg(0)?, from(1)?, false)?.is_some().into() }
        "indexOf" => place(seek(m, s, &arg(0)?, from(1)?, false)?),
        "lastIndexOf" => {
            let w = arg(0)?;
            let n = m.number(&a.get(1))?;
            let mut end = if n.is_nan() { s.len() } else { byte(s, n.clamp(0.0, s.len() as f64) as usize).saturating_add(w.len()).min(s.len()) };
            while !s.is_char_boundary(end) { end -= 1; }
            place(seek(m, s, &w, end, true)?)
        }
        "localeCompare" => {
            let (o, t) = (a.get(2), arg(0)?);
            let at = crate::intl::place_of(&a.get(1))?;
            // Very long ones part by part: ICU would not hear a stop.
            let (mut x, mut y, mut is) = (&s[..], &t[..], Ordering::Equal);
            while is.is_eq() && !(x.is_empty() && y.is_empty()) {
                let (a, b) = (x.split_at(first(x, PART * 4).len()), y.split_at(first(y, PART * 4).len()));
                m.work((a.0.len() + b.0.len()) * 4)?;
                is = crate::intl::compare(a.0, b.0, at.as_deref(), &o);
                (x, y) = (a.1, b.1);
            }
            Val::Num(is as i32 as f64)
        }
        "normalize" => { let f = if matches!(a.get(0), Val::Undefined) { "NFC".into() } else { arg(0)? }; normal(m, s, &f)? }
        "padStart" | "padEnd" => {
            let (want, l) = (num(0)?.max(0.0), len());
            let with = if matches!(a.get(1), Val::Undefined) { " ".into() } else { arg(1)? };
            if want <= l as f64 || with.is_empty() { return Ok(Some(Val::Str(s.clone()))); }
            if want > m.limits.text as f64 { return Err(Fault::error("RangeError", format!("Invalid string length: {want}"))); }
            m.may_be(want as usize)?;
            let (n, chars) = (want as usize - l, with.chars().count());
            if n / chars * with.len() + s.len() > m.limits.text { return Err(Fault::error("RangeError", "Invalid string length")); }
            let mut out = String::with_capacity(n / chars * with.len() + s.len() + with.len());
            if name == "padEnd" { out += s; }
            // Many at a time, with a look at whether it is to stop.
            let (block, mut left) = (with.repeat((PART / with.len()).clamp(1, n / chars + 1)), n / chars);
            while left > 0 { let some = left.min(block.len() / with.len()); m.work(some * with.len())?; out += &block[..some * with.len()]; left -= some; }
            out.extend(with.chars().take(n % chars));
            if name == "padStart" { out += s; }
            m.text(out)?
        }
        "repeat" => {
            let n = num(0)?;
            if n < 0.0 || n.is_infinite() { return Err(Fault::error("RangeError", format!("Invalid count value: {}", Val::Num(m.number(&a.get(0))?)))); }
            if n * s.len() as f64 > m.limits.text as f64 { return Err(Fault::error("RangeError", "Invalid string length")); }
            m.may_be(n as usize * s.len())?;
            let (all, mut out) = (n as usize * s.len(), String::new());
            if all == 0 { return Ok(Some("".into())); }
            out.reserve_exact(all);
            let some = s.repeat((n as usize).min(1 + PART / s.len()));
            while out.len() + some.len() <= all { m.work(some.len())?; out += &some; }
            out += some.get(..all - out.len()).unwrap_or("");
            m.text(out)?
        }
        "slice" => { let l = len(); part(m, s, place_in(m, &a.get(0), l, 0)?, place_in(m, &a.get(1), l, l)?)? }
        "substring" => { let l = len(); let n = |i| -> Is<usize> { Ok(num(i)?.clamp(0.0, l as f64) as usize) }; let (x, y) = (n(0)?, if matches!(a.get(1), Val::Undefined) { l } else { n(1)? }); part(m, s, x.min(y), x.max(y))? }
        "substr" => { let l = len(); let f = place_in(m, &a.get(0), l, 0)?; part(m, s, f, if matches!(a.get(1), Val::Undefined) { l } else { (f as f64 + num(1)?.max(0.0)).min(l as f64) as usize })? }
        "toLowerCase" | "toLocaleLowerCase" => { let mut o = String::with_capacity(s.len()); in_parts(m, s, |p| o += &p.to_lowercase())?; m.text(o)? }
        "toUpperCase" | "toLocaleUpperCase" => { let mut o = String::with_capacity(s.len()); in_parts(m, s, |p| o += &p.to_uppercase())?; m.text(o)? }
        "trim" | "trimStart" | "trimLeft" | "trimEnd" | "trimRight" => {
            let t = trimmed(m, s, !name.ends_with("End") && !name.ends_with("Right"), !name.ends_with("Start") && !name.ends_with("Left"))?;
            if t.len() == s.len() { Val::Str(s.clone()) } else { m.piece(t)? }
        }
        "split" => split(m, s, &a.get(0), &a.get(1))?,
        "search" => { let r = regex(m, &a.get(0), "")?; place(find(m, &r, s, 0)?.and_then(|f| f[0]).map(|(b, _)| b)) }
        "match" => {
            let r = regex(m, &a.get(0), "")?;
            if !r.all { return of_pattern(m, &r, "exec", &Args { all: vec![Val::Str(s.clone())], line: a.line }); }
            let mut all = Row::default();
            every(m, &r, s, &mut |f| { all.push(group(m, s, &f[0])?); Ok(()) })?;
            if all.is_empty() { Val::Null } else { all.into() }
        }
        "matchAll" => { let r = regex(m, &a.get(0), "g")?; let mut all = Row::default(); every(m, &r, s, &mut |f| { all.push(found(m, &r, s, &f)?); Ok(()) })?; crate::methods::iterator(all) }
        "replace" | "replaceAll" => replace(m, s, name == "replaceAll", a)?,
        "toString" | "valueOf" | "toLocaleString" => Val::Str(s.clone()),
        _ => return Ok(None),
    }))
}

/// å as one character or as a with a ring, and the like.
fn normal(m: &Machine, s: &str, form: &str) -> Is {
    use windows::Win32::Globalization::{NormalizationC, NormalizationD, NormalizationKC, NormalizationKD, NormalizeString};
    let form = match form { "NFC" => NormalizationC, "NFD" => NormalizationD, "NFKC" => NormalizationKC, "NFKD" => NormalizationKD, f => return Err(Fault::error("RangeError", format!("The normalization form should be one of NFC, NFD, NFKC, NFKD, and is {}", wf_base::text::cut(f, 40)))) };
    let mut all = String::with_capacity(s.len());
    in_parts(m, s, |s| {
        if s.is_ascii() { all += s; return; }
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY, of both calls: the pieces go with their lengths.
        // What Windows says first is a guess, and it says a larger one when that was too small.
        let mut room = unsafe { NormalizeString(form, &wide, None) };
        for _ in 0..10 {
            let mut out = vec![0u16; room.unsigned_abs() as usize];
            let n = unsafe { NormalizeString(form, &wide, Some(&mut out)) };
            if n > 0 { all += &String::from_utf16_lossy(&out[..(n as usize).min(out.len())]); return; }
            if n == 0 { break; }
            room = n;
        }
        all += s;
    })?;
    m.text(all)
}

fn regex(m: &Machine, v: &Val, flags: &str) -> Is<Rc<Regex>> { Ok(match v { Val::Regex(r) => r.clone(), Val::Undefined => Rc::new(m.pattern("(?:)", flags)?), v => Rc::new(m.pattern(&m.text_of(v)?, flags)?) }) }
fn find(m: &Machine, r: &Regex, s: &str, from: usize) -> Is<Option<Found>> { r.find_while(s, from, &mut |steps| m.work(steps << 5)) }
fn every(m: &Machine, r: &Regex, s: &str, each: &mut dyn FnMut(Found) -> Is<()>) -> Is<()> {
    let (mut n, mut at) = (0, 0);
    while at <= s.len() {
        let Some(f) = find(m, r, s, at)? else { break };
        let (x, y) = f[0].unwrap_or((at, at));
        // Nothing found is still a step on.
        at = if y > x { y } else { after(s, y) };
        each(f)?;
        n += 1;
        m.tick()?;
        m.grown(n)?;
    }
    Ok(())
}
fn after(s: &str, at: usize) -> usize { at + s[at..].chars().next().map_or(1, char::len_utf8) }

/// What match and exec give: a list of the whole and the groups, that also knows where it was found.
fn found(m: &Machine, r: &Regex, s: &Rc<str>, f: &Found) -> Is {
    let l = Val::list(f.iter().map(|g| group(m, s, g)).collect::<Is<_>>()?);
    if let Val::List(l) = &l { l.borrow_mut().more().named = [("index".into(), index(s, f[0].map_or(0, |(x, _)| x)).into()), ("input".into(), Val::Str(s.clone())), ("groups".into(), groups(m, r, s, f)?)].into_iter().collect(); }
    Ok(l)
}
fn group(m: &Machine, s: &str, g: &Option<(usize, usize)>) -> Is { g.map_or(Ok(Val::Undefined), |(x, y)| m.piece(&s[x..y])) }
fn groups(m: &Machine, r: &Regex, s: &str, f: &Found) -> Is { if r.names.is_empty() { return Ok(Val::Undefined); } Ok(r.names.iter().map(|(n, g)| Ok((n.clone(), group(m, s, f.get(*g).unwrap_or(&None))?))).collect::<Is<Table<Rc<str>>>>()?.into()) }

fn split(m: &Machine, s: &Rc<str>, by: &Val, most: &Val) -> Is {
    let most = if matches!(most, Val::Undefined) { u32::MAX as usize } else { crate::run::int(m.number(most)?) as u32 as usize };
    if most == 0 { return Ok(Vec::new().into()); }
    let mut all = Row::default();
    // y does not hold it to one place here.
    let free = if let Val::Regex(r) = by && r.sticky { Val::Regex(Rc::new(r.free())) } else { by.clone() };
    match &free {
        Val::Undefined => all.push(Val::Str(s.clone())),
        Val::Regex(r) if s.is_empty() => if find(m, r, s, 0)?.is_none() { all.push("".into()); },
        Val::Regex(r) => {
            let (mut last, mut at) = (0, 0);
            while at < s.len() && all.len() < most {
                let Some(f) = find(m, r, s, at)? else { break };
                let (x, y) = f[0].unwrap_or((at, at));
                if x >= s.len() { break; }
                // Nothing, where the last part ended, parts nothing.
                if y == last { at = after(s, at); continue; }
                all.push(m.piece(&s[last..x])?);
                for g in &f[1..] { all.push(group(m, s, g)?); }
                last = y;
                at = if y > x { y } else { after(s, y) };
                m.grown(all.len())?;
            }
            all.push(m.piece(&s[last..])?);
        }
        v => {
            let by = m.text_of(v)?;
            if by.is_empty() { for c in s.chars().take(most) { all.push(letter(c)); m.grown(all.len())?; } return Ok(all.into()); }
            let mut last = 0;
            while all.len() < most && let Some(i) = seek(m, s, &by, last, false)? { all.push(m.piece(&s[last..i])?); last = i + by.len(); m.grown(all.len())?; }
            if all.len() < most { all.push(m.piece(&s[last..])?); }
        }
    }
    all.truncate(most);
    Ok(all.into())
}

fn replace(m: &Machine, s: &Rc<str>, all: bool, a: &Args) -> Is {
    let (what, with) = (a.get(0), a.get(1));
    let (r, word) = match &what { Val::Regex(r) => (Some(r), "".into()), v => (None, m.text_of(v)?) };
    let all = all || r.is_some_and(|r| r.all);
    let named = r.filter(|r| !r.names.is_empty());
    let (mut out, mut last, mut at) = (String::with_capacity(s.len().min(PART)), 0, 0);
    let text = if with.can_be_called() { None } else { Some(m.text_of(&with)?) };
    // With y and without g it goes on from where the last one ended.
    let goes_on = r.filter(|r| r.sticky && !r.all);
    if let Some(r) = goes_on { let n = r.last.take(); at = if n > length(s) { usize::MAX } else { byte(s, n) }; }
    while at <= s.len() {
        let f = match r { Some(r) => find(m, r, s, at)?, None => seek(m, s, &word, at, false)?.map(|i| vec![Some((i, i + word.len()))]) };
        let Some(f) = f else { break };
        let (x, y) = f[0].unwrap_or((at, at));
        if let Some(r) = goes_on { r.last.set(index(s, y)); }
        // Nothing found is still a step on.
        at = if !all || goes_on.is_some() { usize::MAX } else if y > x { y } else { after(s, y) };
        m.tick()?;
        in_parts(m, &s[last..x], |p| out += p)?;
        let piece = |n: usize| f.get(n).copied().flatten().map_or("", |(a, b)| &s[a..b]);
        match &text {
            None => {
                let mut args = f.iter().map(|g| group(m, s, g)).collect::<Is<Vec<_>>>()?;
                args.push(index(s, x).into());
                args.push(Val::Str(s.clone()));
                if let Some(r) = named { args.push(groups(m, r, s, &f)?); }
                let v = crate::methods::awaited(m.call(&with, args, a.line)?)?;
                m.write_text(&v, &mut out)?;
            }
            Some(t) if !t.contains('$') => out += t,
            Some(t) => {
                let mut rest = &t[..];
                while let Some(i) = rest.find('$') {
                    out += &rest[..i];
                    rest = &rest[i + 1..];
                    let digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
                    let n = (1..=digits).rev().map(|d| (d, rest[..d].parse::<usize>().unwrap_or(0))).find(|(_, n)| *n > 0 && *n < f.len());
                    if let Some((d, n)) = n { out += piece(n); rest = &rest[d..]; }
                    else if let Some(r) = rest.strip_prefix('$') { out.push('$'); rest = r; }
                    else if let Some(r) = rest.strip_prefix('&') { out += &s[x..y]; rest = r; }
                    else if let Some(r) = rest.strip_prefix('`') { out += &s[..x]; rest = r; }
                    else if let Some(r) = rest.strip_prefix('\'') { out += &s[y..]; rest = r; }
                    else if let (Some(r), Some((n, more))) = (named, rest.strip_prefix('<').and_then(|r| r.split_once('>'))) { if let Some((_, g)) = r.names.iter().find(|(x, _)| **x == *n) { out += piece(*g); } rest = more; }
                    else { out.push('$'); }
                    m.may_be(out.len().min(4096) + if out.len() > m.limits.text { out.len() } else { 0 })?;
                }
                out += rest;
            }
        }
        last = y;
        if out.len() > m.limits.text { return Err(Fault::stop("a text grew too large")); }
    }
    in_parts(m, &s[last..], |p| out += p)?;
    m.text(out)
}

pub fn of_pattern(m: &Machine, r: &Regex, name: &str, a: &Args) -> Is<Option<Val>> {
    if name == "toString" { let mut o = String::new(); m.write_text(&Val::Regex(Rc::new(r.again())), &mut o)?; return Ok(Some(o.into())); }
    if !matches!(name, "test" | "exec") { return Ok(None); }
    let s = m.text_of(&a.get(0))?;
    let goes_on = r.all || r.sticky;
    let none = || if name == "test" { false.into() } else { Val::Null };
    if goes_on && r.last.get() > length(&s) { r.last.set(0); return Ok(Some(none())); }
    let from = if goes_on { byte(&s, r.last.get()) } else { 0 };
    let f = find(m, r, &s, from)?;
    if goes_on { r.last.set(f.as_ref().and_then(|f| f[0]).map_or(0, |(_, y)| index(&s, y))); }
    Ok(Some(match f { None => none(), Some(_) if name == "test" => true.into(), Some(f) => found(m, r, &s, &f)? }))
}
