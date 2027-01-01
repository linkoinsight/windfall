//! What a Date can do. The calendar and the clock on the wall are wf-base's; how a country writes them, Windows knows.
use crate::intl::{self, Usual};
use crate::run::{Args, Fault, Machine};
use crate::value::Val;
use std::cell::Cell;
use wf_base::time::{self, Clock};

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Wed Dec 30 2026 10:15:00 GMT+0100 (Central European Standard Time)
pub fn text(ms: f64) -> String { time::local(ms).map_or("Invalid Date".into(), |c| format!("{} {}", day_text(&c), clock_text(ms, &c))) }
fn clock_text(ms: f64, c: &Clock) -> String {
    let ahead = time::ahead(ms) as i64;
    format!("{:02}:{:02}:{:02} GMT{}{:02}{:02}{}", c.hour, c.minute, c.second, if ahead < 0 { '-' } else { '+' }, ahead.abs() / 60, ahead.abs() % 60, intl::zone_name(ms).map_or(String::new(), |z| format!(" ({z})")))
}
fn day_text(c: &Clock) -> String { format!("{} {} {:02} {:04}", DAYS[c.weekday as usize], MONTHS[c.month as usize - 1], c.day, c.year) }

/// new Date(…)
pub fn make(m: &Machine, args: &Args) -> Result<f64, Fault> {
    Ok(match (args.len(), args.get(0)) {
        (0, _) => time::now(),
        (1, Val::Date(d)) => d.get(),
        (1, Val::Num(n)) => in_time(n),
        (1, v @ (Val::Undefined | Val::Null | Val::Bool(_))) => in_time(v.num()),
        (1, v) => parse(&m.text_of(&v)?),
        _ => from_parts(m, args, time::from_local)?,
    })
}
fn in_time(ms: f64) -> f64 { let n = ms.trunc(); if time::utc(n).is_some() { n + 0.0 } else { f64::NAN } }
pub fn parse(s: &str) -> f64 { if s.len() > 1 << 16 { return f64::NAN; } time::parse(s).or_else(|| time::parse(&american(s)?)).unwrap_or(f64::NAN) }
/// 2026/12/30 and 2026-1-5 as 12/30/2026 and 1/5/2026, which means a day on the calendar here, and not in Greenwich.
fn american(s: &str) -> Option<String> {
    let s = s.trim();
    let end = s.find([' ', 'T', ',']).unwrap_or(s.len());
    let (day, rest) = s.split_at(end);
    let p: Vec<&str> = day.split(if day.contains('/') { '/' } else { '-' }).collect();
    if let [y, m, d] = p[..] && y.len() == 4 && [y, m, d].iter().all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|c| c.is_ascii_digit())) && (day.contains('/') || m.len() < 2 || d.len() < 2) { Some(format!("{m}/{d}/{y} {}", rest.trim_start_matches([' ', 'T', ',']))) } else { None }
}
pub fn from_parts(m: &Machine, args: &Args, f: fn(f64, f64, f64, f64, f64, f64, f64) -> f64) -> Result<f64, Fault> {
    let n = |i: usize, or: f64| args.all.get(i).map_or(Ok(or), |v| m.number(v));
    let y = n(0, f64::NAN)?;
    Ok(f(if (0.0..100.0).contains(&y) { y + 1900.0 } else { y }, n(1, 0.0)? + 1.0, n(2, 1.0)?, n(3, 0.0)?, n(4, 0.0)?, n(5, 0.0)?, n(6, 0.0)?))
}

pub const CAN: &str = "getTime getFullYear getMonth getDate getDay getHours getMinutes getSeconds getMilliseconds getTimezoneOffset getUTCFullYear getUTCMonth getUTCDate getUTCDay getUTCHours getUTCMinutes getUTCSeconds getUTCMilliseconds setTime setFullYear setMonth setDate setHours setMinutes setSeconds setMilliseconds setUTCFullYear setUTCMonth setUTCDate setUTCHours setUTCMinutes setUTCSeconds setUTCMilliseconds toISOString toJSON toString toDateString toTimeString toUTCString toLocaleDateString toLocaleTimeString toLocaleString valueOf";

pub fn method(_: &Machine, d: &Cell<f64>, name: &str, args: &Args) -> Result<Option<Val>, Fault> { date_method(d, name, args).transpose() }
fn date_method(d: &Cell<f64>, name: &str, args: &Args) -> Option<Result<Val, Fault>> {
    let ms = d.get();
    let (utc, rest) = match name.strip_prefix("getUTC").or(name.strip_prefix("setUTC")) { Some(r) => (true, r), None => (false, name.strip_prefix("get").or(name.strip_prefix("set")).unwrap_or(name)) };
    let c = if utc { time::utc(ms) } else { time::local(ms) };
    let ok = |v: Val| Some(Ok(v));
    if name.starts_with("get") {
        let part = |f: fn(&Clock) -> f64| ok(Val::Num(c.as_ref().map_or(f64::NAN, f)));
        return match rest {
            "Time" => ok(Val::Num(ms)), "FullYear" => part(|c| c.year as f64), "Month" => part(|c| c.month as f64 - 1.0), "Date" => part(|c| c.day as f64), "Day" => part(|c| c.weekday as f64), "Hours" => part(|c| c.hour as f64), "Minutes" => part(|c| c.minute as f64), "Seconds" => part(|c| c.second as f64), "Milliseconds" => part(|c| c.milli as f64),
            "TimezoneOffset" => ok(Val::Num(-time::ahead(ms))), _ => None,
        };
    }
    if name.starts_with("set") {
        let c = c.unwrap_or(Clock { year: 1970, month: 1, day: 1, ..Clock::default() });
        let mut p = [c.year as f64, c.month as f64 - 1.0, c.day as f64, c.hour as f64, c.minute as f64, c.second as f64, c.milli as f64];
        // From which part on, and how many.
        let (from, most) = match rest { "Time" => { d.set(args.get(0).num()); return ok(Val::Num(d.get())); } "FullYear" => (0, 3), "Month" => (1, 2), "Date" => (2, 1), "Hours" => (3, 4), "Minutes" => (4, 3), "Seconds" => (5, 2), "Milliseconds" => (6, 1), _ => return None };
        for (i, v) in args.all.iter().take(most).enumerate() { if let Some(x) = p.get_mut(from + i) { *x = v.num(); } }
        d.set((if utc { time::from_utc } else { time::from_local })(p[0], p[1] + 1.0, p[2], p[3], p[4], p[5], p[6]));
        return ok(Val::Num(d.get()));
    }
    let said = |s: Option<String>| ok(s.unwrap_or("Invalid Date".into()).into());
    match name {
        "valueOf" => ok(Val::Num(ms)),
        "toISOString" => Some(time::iso(ms).map(Val::from).ok_or_else(|| Fault::error("RangeError", "Invalid time value"))),
        "toJSON" => ok(time::iso(ms).into()),
        "toString" => said(Some(text(ms))),
        "toDateString" => said(c.map(|c| day_text(&c))),
        "toTimeString" => said(c.map(|c| clock_text(ms, &c))),
        "toUTCString" | "toGMTString" => said(time::utc(ms).map(|c| format!("{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT", DAYS[c.weekday as usize], c.day, MONTHS[c.month as usize - 1], c.year, c.hour, c.minute, c.second))),
        "toLocaleDateString" | "toLocaleTimeString" | "toLocaleString" => Some(intl::place_of(&args.get(0)).and_then(|at| intl::date(ms, at.as_deref(), &args.get(1), match name { "toLocaleDateString" => Usual::Day, "toLocaleTimeString" => Usual::Clock, _ => Usual::Both }).map(|s| s.unwrap_or("Invalid Date".into()).into()))),
        _ => None,
    }
}
