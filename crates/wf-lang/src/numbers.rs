//! Numbers and their texts, digit for digit as in JavaScript.
use crate::intl;
use crate::run::{Args, Fault, Machine};
use crate::text::whole;
use crate::value::{Val, number, skimmed, with_sign};
use std::sync::OnceLock;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

type Is<T = Val> = Result<T, Fault>;

/// Digits after the last that is wanted. Whoever lies between two is then seen, and goes up; Rust would take the even one.
const MORE: usize = 40;
/// Cuts off [`MORE`] digits at the end and rounds what is left.
fn cut(s: &str) -> String {
    let (keep, rest) = s.split_at(s.len() - MORE);
    let mut b = keep.trim_end_matches('.').as_bytes().to_vec();
    if rest.as_bytes()[0] >= b'5' {
        let mut i = b.len();
        loop {
            if i == 0 { b.insert(0, b'1'); break; }
            i -= 1;
            match b[i] { b'.' => {} b'9' => b[i] = b'0', c => { b[i] = c + 1; break; } }
        }
    }
    b.into_iter().map(char::from).collect()
}
fn fixed(n: f64, d: usize) -> String { let s = cut(&format!("{:.*}", d + MORE, n.abs())); if n < 0.0 { format!("-{s}") } else { s } }
/// So many digits of a number that is not below 0, and how many places the point stands after the first.
fn digits(x: f64, p: usize) -> (String, i32) {
    let s = format!("{:.*e}", p - 1 + MORE, x);
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let mut e: i32 = e.parse().unwrap_or(0);
    let mut d = cut(m).replace('.', "");
    if d.len() > p { d.pop(); e += 1; }
    (d, e)
}
fn with_point(d: &str, at: usize) -> String { if d.len() > at { format!("{}.{}", &d[..at], &d[at..]) } else { d.into() } }

pub const CAN: &str = "toFixed toPrecision toExponential toString toLocaleString valueOf";
pub fn method(m: &Machine, n: f64, name: &str, a: &Args) -> Is<Option<Val>> {
    let d = a.get(0);
    let none = matches!(d, Val::Undefined);
    let count = |least: f64| -> Is<usize> { let x = whole(m.number(&d)?); if (least..=100.0).contains(&x) { Ok(x as usize) } else { Err(Fault::error("RangeError", format!("{name}() {} must be between {least} and 100", if name == "toPrecision" { "argument" } else { "digits argument" }))) } };
    let sign = if n < 0.0 { "-" } else { "" };
    Ok(Some(match name {
        "toFixed" => { let d = count(0.0)?; if n.is_finite() && n.abs() < 1e21 { fixed(n, d) } else { number(n) }.into() }
        "toString" => { let r = if none { 10.0 } else { whole(m.number(&d)?) }; if !(2.0..=36.0).contains(&r) { return Err(Fault::error("RangeError", "toString() radix must be between 2 and 36")); } if r == 10.0 || !n.is_finite() { number(n) } else { in_radix(n, r as u32) }.into() }
        "toPrecision" => {
            if none || !n.is_finite() { return Ok(Some(number(n).into())); }
            let p = count(1.0)?;
            let (d, e) = digits(n.abs(), p);
            if e < -6 || e >= p as i32 { format!("{sign}{}e{}{}", with_point(&d, 1), if e < 0 { '-' } else { '+' }, e.abs()) } else if e >= 0 { format!("{sign}{}", with_point(&d, e as usize + 1)) } else { format!("{sign}0.{}{d}", "0".repeat((-e - 1) as usize)) }.into()
        }
        "toExponential" => {
            if !n.is_finite() { return Ok(Some(number(n).into())); }
            if none { return Ok(Some(with_sign(format!("{:e}", n + 0.0)).into())); }
            let (d, e) = digits(n.abs(), count(0.0)? + 1);
            format!("{sign}{}e{}{}", with_point(&d, 1), if e < 0 { '-' } else { '+' }, e.abs()).into()
        }
        "toLocaleString" => intl::number(n, intl::place_of(&d)?.as_deref(), &a.get(1))?.into(),
        "valueOf" => n.into(),
        _ => return Ok(None),
    }))
}

/// The way of V8: as many digits after the point as are needed to tell the number from its neighbours.
fn in_radix(n: f64, r: u32) -> String {
    let radix = r as f64;
    let digit = |v: f64| char::from_digit(v as u32, r).unwrap_or('0');
    let (mut whole, mut rest) = (n.abs().trunc(), n.abs().fract());
    let mut delta = (0.5 * (n.abs().next_up() - n.abs())).max(f64::MIN_POSITIVE);
    let mut after: Vec<u32> = Vec::new();
    if rest >= delta {
        loop {
            rest *= radix;
            delta *= radix;
            let d = rest as u32;
            after.push(d);
            rest -= d as f64;
            if (rest > 0.5 || (rest == 0.5 && d & 1 == 1)) && rest + delta > 1.0 {
                loop { match after.pop() { None => { whole += 1.0; break; } Some(d) if d + 1 < r => { after.push(d + 1); break; } _ => {} } }
                break;
            }
            if rest < delta { break; }
        }
    }
    let mut out = Vec::new();
    // Beyond 53 bits there is nothing in the number any more, but halves of halves are always right.
    while !r.is_power_of_two() && whole >= 9_007_199_254_740_992.0 { whole /= radix; out.push('0'); }
    loop { let d = whole % radix; out.push(digit(d)); whole = (whole - d) / radix; if whole <= 0.0 { break; } }
    if n < 0.0 { out.push('-'); }
    let mut s: String = out.into_iter().rev().collect();
    if !after.is_empty() { s.push('.'); s.extend(after.into_iter().map(|d| digit(d as f64))); }
    s
}

pub fn parse_int(s: &str, radix: f64) -> f64 {
    let t = skimmed(s);
    let (neg, t) = match t.strip_prefix('-') { Some(r) => (true, r), None => (false, t.strip_prefix('+').unwrap_or(t)) };
    let mut r = crate::run::int(radix);
    let t = match t.strip_prefix("0x").or(t.strip_prefix("0X")) { Some(h) if r == 0 || r == 16 => { r = 16; h } _ => t };
    if r == 0 { r = 10; }
    if !(2..=36).contains(&r) { return f64::NAN; }
    let end = t.find(|c: char| c.to_digit(r as u32).is_none()).unwrap_or(t.len());
    if end == 0 { return f64::NAN; }
    let v = if r == 10 { t[..end].parse().unwrap_or(f64::NAN) } else { t[..end].chars().filter_map(|c| c.to_digit(r as u32)).fold(0.0, |v, d| v * r as f64 + d as f64) };
    if neg { -v } else { v }
}
pub fn parse_float(s: &str) -> f64 {
    let t = skimmed(s);
    if let Some(r) = t.strip_prefix(['-', '+']).or(Some(t)) && r.starts_with("Infinity") { return if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }; }
    let b = t.as_bytes();
    let digits = |mut i: usize| { while b.get(i).is_some_and(u8::is_ascii_digit) { i += 1; } i };
    let from = matches!(b.first(), Some(b'-' | b'+')) as usize;
    let mut end = digits(from);
    if b.get(end) == Some(&b'.') && (end > from || b.get(end + 1).is_some_and(u8::is_ascii_digit)) { end = digits(end + 1); }
    if end > from && matches!(b.get(end), Some(b'e' | b'E')) { let s = end + 1 + matches!(b.get(end + 1), Some(b'-' | b'+')) as usize; let e = digits(s); if e > s { end = e; } }
    t[..end].parse().unwrap_or(f64::NAN)
}

pub const IN_MATH: &str = "abs ceil floor round trunc sign sqrt cbrt pow min max random log log2 log10 log1p exp expm1 hypot sin cos tan asin acos atan atan2 sinh cosh tanh asinh acosh atanh fround clz32 imul";
pub fn math(m: &Machine, f: &str, a: &Args) -> Is<Option<Val>> {
    let n = m.number(&a.get(0))?;
    let second = || m.number(&a.get(1));
    Ok(Some(Val::Num(match f {
        "abs" => n.abs(), "ceil" => n.ceil(), "floor" => n.floor(), "trunc" => n.trunc(), "sqrt" => n.sqrt(), "fround" => n as f32 as f64,
        // The nearest whole number, and a half goes up.
        "round" => { let f = n.floor(); if n - f >= 0.5 { (f + 1.0).copysign(n) } else { f } }
        "sign" => if n == 0.0 || n.is_nan() { n } else { n.signum() },
        "pow" => pow(n, second()?), "atan2" => by_windows(f, n, second()?), "clz32" => (crate::run::int(n) as u32).leading_zeros() as f64, "imul" => crate::run::int(n).wrapping_mul(crate::run::int(second()?)) as f64,
        "min" | "max" => {
            let min = f == "min";
            let mut r = if min { f64::INFINITY } else { f64::NEG_INFINITY };
            let mut none = false;
            for v in &a.all { let v = m.number(v)?; none |= v.is_nan(); if (min && (v < r || (v == r && v.is_sign_negative()))) || (!min && (v > r || (v == r && v.is_sign_positive()))) { r = v; } }
            if none { f64::NAN } else { r }
        }
        "hypot" => {
            let all = a.all.iter().map(|v| m.number(v).map(f64::abs)).collect::<Is<Vec<f64>>>()?;
            if all.iter().any(|x| x.is_infinite()) { return Ok(Some(Val::Num(f64::INFINITY))); }
            if all.iter().any(|x| x.is_nan()) { return Ok(Some(Val::Num(f64::NAN))); }
            let most = all.iter().copied().fold(0.0, f64::max);
            if most == 0.0 { return Ok(Some(Val::Num(0.0))); }
            let (mut sum, mut lost) = (0.0, 0.0);
            for x in all { let x = x / most; let one = x * x - lost; let next = sum + one; lost = (next - sum) - one; sum = next; }
            sum.sqrt() * most
        }
        "random" => { let mut s = m.seed.get(); s ^= s << 13; s ^= s >> 7; s ^= s << 17; m.seed.set(s); (s >> 11) as f64 / (1u64 << 53) as f64 }
        _ if IN_MATH.split(' ').any(|x| x == f) => by_windows(f, n, 0.0),
        _ => return Ok(None),
    })))
}

/// What the C library works out that is a part of Windows since 10, under the name it has there too: its tables need not come along with us.
fn by_windows(name: &str, x: f64, y: f64) -> f64 {
    static LIBRARY: OnceLock<usize> = OnceLock::new();
    let name = format!("{name}\0");
    // SAFETY: the names that get here are those of `IN_MATH` that `math` does not work out itself, and "pow". In C they all take one f64 and give one, but for the two that take two.
    // The library is never let go of.
    unsafe {
        let at = *LIBRARY.get_or_init(|| LoadLibraryExW(w!("ucrtbase.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_or(0, |h| h.0 as usize));
        let Some(f) = GetProcAddress(HMODULE(at as _), PCSTR(name.as_ptr())) else { return f64::NAN };
        if matches!(&*name, "pow\0" | "atan2\0") { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(f64, f64) -> f64>(f)(x, y) } else { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(f64) -> f64>(f)(x) }
    }
}
/// One to the power of what has no end is no number, other than for C.
pub fn pow(x: f64, y: f64) -> f64 { if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) { f64::NAN } else { by_windows("pow", x, y) } }
