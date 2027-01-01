//! Time as milliseconds since 1970 (UTC), and what the clock on the wall shows then.
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::{SystemTimeToTzSpecificLocalTimeEx, TzSpecificLocalTimeToSystemTimeEx};

pub const DAY: f64 = 86_400_000.0;
/// Further from 1970 than this there is no date.
const FAR: f64 = 8.64e15;

/// Month 1–12, weekday 0 (Sunday) – 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Clock { pub year: i64, pub month: u32, pub day: u32, pub hour: u32, pub minute: u32, pub second: u32, pub milli: u32, pub weekday: u32 }

pub fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64) }

/// Days since 1970 for a day of the calendar, and back (Howard Hinnant's way).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - (month <= 2) as i64;
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// What a clock in Greenwich shows. None when there is no such time.
pub fn utc(ms: f64) -> Option<Clock> {
    if !ms.is_finite() || ms.abs() > FAR { return None; }
    let ms = ms as i64;
    let (day, rest) = (ms.div_euclid(DAY as i64), ms.rem_euclid(DAY as i64));
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    Some(Clock {
        year: yoe + era * 400 + (month <= 2) as i64, month: month as u32, day: (doy - (153 * mp + 2) / 5 + 1) as u32, weekday: (day + 4).rem_euclid(7) as u32,
        hour: (rest / 3_600_000) as u32, minute: (rest / 60_000 % 60) as u32, second: (rest / 1000 % 60) as u32, milli: (rest % 1000) as u32,
    })
}

/// The time in Greenwich. Months (from 1), days, hours … may be too large or below zero: the 0th of March is the last of February.
pub fn from_utc(year: f64, month: f64, day: f64, hour: f64, minute: f64, second: f64, milli: f64) -> f64 {
    if [year, month, day, hour, minute, second, milli].iter().any(|v| !v.is_finite() || v.abs() > 1e14) || year.abs() > 400_000.0 || month.abs() > 1e7 { return f64::NAN; }
    let m = month.trunc() - 1.0;
    let (y, m) = (year.trunc() + (m / 12.0).floor(), m.rem_euclid(12.0));
    let ms = (days(y as i64, m as i64 + 1, 1) as f64 + day.trunc() - 1.0) * DAY + hour.trunc() * 3_600_000.0 + minute.trunc() * 60_000.0 + second.trunc() * 1000.0 + milli.trunc();
    if ms.abs() > FAR { f64::NAN } else { ms }
}

fn from_clock(c: &Clock) -> f64 { from_utc(c.year as f64, c.month as f64, c.day as f64, c.hour as f64, c.minute as f64, c.second as f64, c.milli as f64) }
pub fn to_system(c: &Clock) -> SYSTEMTIME { SYSTEMTIME { wYear: c.year as u16, wMonth: c.month as u16, wDayOfWeek: c.weekday as u16, wDay: c.day as u16, wHour: c.hour as u16, wMinute: c.minute as u16, wSecond: c.second as u16, wMilliseconds: c.milli as u16 } }
fn from_system(s: &SYSTEMTIME) -> Clock { Clock { year: s.wYear as i64, month: s.wMonth as u32, day: s.wDay as u32, hour: s.wHour as u32, minute: s.wMinute as u32, second: s.wSecond as u32, milli: s.wMilliseconds as u32, weekday: s.wDayOfWeek as u32 } }

/// Minutes the clock on the wall is ahead of Greenwich at that time, with the summer time that was in force then.
pub fn ahead(ms: f64) -> f64 {
    let Some(c) = utc(ms).filter(|c| (1601..=30_827).contains(&c.year)) else { return 0.0 };
    let mut local = SYSTEMTIME::default();
    // SAFETY, of this and of the way back below: one time is read and one is written, both ours, and neither is kept. None stands for the zone of this computer.
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &to_system(&c), &mut local) }.is_err() { return 0.0; }
    (from_clock(&from_system(&local)) - ms) / 60_000.0
}

/// What the clock on the wall shows.
pub fn local(ms: f64) -> Option<Clock> { utc(ms + ahead(ms) * 60_000.0) }

/// When the clock on the wall shows that. Too large and too small are carried over as in [`from_utc`].
pub fn from_local(year: f64, month: f64, day: f64, hour: f64, minute: f64, second: f64, milli: f64) -> f64 {
    let wall = from_utc(year, month, day, hour, minute, second, milli);
    let Some(c) = utc(wall) else { return f64::NAN };
    if !(1601..=30_827).contains(&c.year) { return wall; }
    let mut there = SYSTEMTIME::default();
    if unsafe { TzSpecificLocalTimeToSystemTimeEx(None, &to_system(&c), &mut there) }.is_err() { return wall; }
    from_clock(&from_system(&there))
}

/// 2026-12-30T09:15:00.000Z
pub fn iso(ms: f64) -> Option<String> {
    let c = utc(ms)?;
    let year = if (0..=9999).contains(&c.year) { format!("{:04}", c.year) } else { format!("{}{:06}", if c.year < 0 { '-' } else { '+' }, c.year.abs()) };
    Some(format!("{year}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", c.month, c.day, c.hour, c.minute, c.second, c.milli))
}

/// 2026-12-30 10:15:00 on the clock on the wall.
pub fn stamp(ms: f64) -> String { local(ms).map_or_else(|| "no time".into(), |c| format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)) }

/// The week of the year as it is counted in Europe (ISO 8601), with the year it belongs to.
pub fn week(ms: f64) -> Option<(i64, u32)> {
    let c = local(ms)?;
    let day = days(c.year, c.month as i64, c.day as i64);
    // The Thursday of the same week says which year it is.
    let thursday = day - (c.weekday as i64 + 6) % 7 + 3;
    let year = utc(thursday as f64 * DAY)?.year;
    Some((year, ((thursday - days(year, 1, 1)) / 7 + 1) as u32))
}

/// A date as it is written in files and by programs: ISO with or without a time and a zone, "Dec 30, 2026 10:15", "30 December 2026", "12/30/2026".
/// Without a zone a date alone is Greenwich's and a date with a time is the wall's, as JavaScript has it.
pub fn parse(text: &str) -> Option<f64> {
    let t = text.trim();
    let b = t.as_bytes();
    let num = |from: usize, to: usize| -> Option<f64> { let s = t.get(from..to)?; if s.bytes().all(|c| c.is_ascii_digit()) { s.parse().ok() } else { None } };
    if b.len() >= 4 && num(0, 4).is_some() && (b.len() == 4 || b[4] == b'-') {
        let year = num(0, 4)?;
        let month = if b.len() > 4 { num(5, 7)? } else { 1.0 };
        let day = if b.len() > 7 { if b[7] != b'-' { return None; } num(8, 10)? } else { 1.0 };
        if !(1.0..=12.0).contains(&month) || !(1.0..=31.0).contains(&day) { return None; }
        if b.len() <= 10 { return Some(from_utc(year, month, day, 0.0, 0.0, 0.0, 0.0)); }
        if !matches!(b[10], b'T' | b't' | b' ') { return None; }
        let (h, m, s, ms, zone) = clock(t.get(11..)?)?;
        return Some(match zone { Some(z) => from_utc(year, month, day, h, m - z, s, ms), None => from_local(year, month, day, h, m, s, ms) });
    }
    let (mut year, mut month, mut day, mut time) = (None, None, None, (0.0, 0.0, 0.0, 0.0, None));
    let slashes: Vec<&str> = t.split([' ', ',']).next()?.split('/').collect();
    let rest = if let [m, d, y] = slashes[..] { (month, day, year) = (m.parse().ok(), d.parse().ok(), y.parse::<f64>().ok()); &t[m.len() + d.len() + y.len() + 2..] } else { t };
    for w in rest.split([' ', ',']).filter(|w| !w.is_empty()) {
        if w.contains(':') { time = clock(w)?; }
        else if let Ok(n) = w.trim_end_matches(['.', 's', 't', 'n', 'd', 'r', 'h']).parse::<f64>() { if day.is_none() && n <= 31.0 { day = Some(n); } else if year.is_none() { year = Some(n); } else { return None; } }
        else if matches!(w, "GMT" | "UTC" | "Z") { time.4 = time.4.or(Some(0.0)); }
        else if let Some(z) = w.strip_prefix("GMT").or(w.strip_prefix("UTC")) { time.4 = Some(zone(z)?); }
        else if w.eq_ignore_ascii_case("pm") { if time.0 < 12.0 { time.0 += 12.0; } }
        else if w.eq_ignore_ascii_case("am") { if time.0 == 12.0 { time.0 = 0.0; } }
        else if w.starts_with('(') { break; }
        else {
            let low = w.to_lowercase();
            if let Some(m) = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| low.starts_with(m)) { month = Some(m as f64 + 1.0); }
            else if !["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().any(|d| low.starts_with(d)) { return None; }
        }
    }
    let (y, mo, d) = (year?, month?, day.unwrap_or(1.0));
    let y = if y < 50.0 { y + 2000.0 } else if y < 100.0 { y + 1900.0 } else { y };
    if !(1.0..=12.0).contains(&mo) || !(1.0..=31.0).contains(&d) { return None; }
    let (h, m, s, ms, z) = time;
    Some(match z { Some(z) => from_utc(y, mo, d, h, m - z, s, ms), None => from_local(y, mo, d, h, m, s, ms) })
}

type Time = (f64, f64, f64, f64, Option<f64>);
/// 10:15, 10:15:30.123, with Z or +01:00 after it.
fn clock(t: &str) -> Option<Time> {
    let at = t.find(['Z', 'z', '+', '-']).unwrap_or(t.len());
    let mut parts = t[..at].trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next().map_or(Some(0.0), |p| p.parse().ok())?;
    let s: f64 = parts.next().map_or(Some(0.0), |p| p.replace(',', ".").parse().ok())?;
    if parts.next().is_some() || !(0.0..=24.0).contains(&h) || !(0.0..60.0).contains(&m) || !(0.0..61.0).contains(&s) { return None; }
    Some((h, m, s.trunc(), (s.fract() * 1000.0).round(), if at == t.len() { None } else { Some(zone(&t[at..])?) }))
}
/// The minutes of Z, +01:00, -0530, +2.
fn zone(z: &str) -> Option<f64> {
    if z.is_empty() || z.eq_ignore_ascii_case("z") { return Some(0.0); }
    let sign = if z.starts_with('-') { -1.0 } else { 1.0 };
    let d: String = z[1..].chars().filter(|c| *c != ':').collect();
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) { return None; }
    let (h, m): (f64, f64) = if d.len() <= 2 { (d.parse().ok()?, 0.0) } else { (d[..d.len() - 2].parse().ok()?, d[d.len() - 2..].parse().ok()?) };
    Some(sign * (h * 60.0 + m))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        for ms in [0.0, 1_798_621_200_123.0, -62_135_596_800_000.0, 951_782_400_000.0, -1.0, 4_107_542_399_999.0] { assert_eq!(from_clock(&utc(ms).unwrap()), ms); }
        assert_eq!(iso(951_782_400_000.0).unwrap(), "2000-02-29T00:00:00.000Z");
        assert_eq!(utc(f64::NAN), None);
        for ms in [1_798_621_200_000.0, 1_782_000_000_000.0] { let c = local(ms).unwrap(); assert_eq!(from_local(c.year as f64, c.month as f64, c.day as f64, c.hour as f64, c.minute as f64, c.second as f64, c.milli as f64), ms); }
    }
    #[test]
    fn too_much_is_carried_over() {
        assert_eq!(iso(from_utc(2026.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0)).unwrap(), "2026-02-28T00:00:00.000Z");
        assert_eq!(iso(from_utc(2026.0, 13.0, 1.0, 25.0, 0.0, 0.0, 0.0)).unwrap(), "2027-01-02T01:00:00.000Z");
        assert_eq!(iso(from_utc(2026.0, 0.0, 31.0, 0.0, 0.0, 0.0, 0.0)).unwrap(), "2025-12-31T00:00:00.000Z");
    }
    #[test]
    fn dates_as_they_are_written() {
        let day = from_utc(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(parse("2026-12-30"), Some(day));
        assert_eq!(parse("2026-12-30T10:15:00Z"), Some(day + 36_900_000.0));
        assert_eq!(parse("2026-12-30T10:15:00.5+01:00"), Some(day + 33_300_500.0));
        assert_eq!(parse("Wed, 30 Dec 2026 10:15:00 GMT"), Some(day + 36_900_000.0));
        let wall = from_local(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0);
        for t in ["12/30/2026", "December 30, 2026", "30 Dec 2026", "Dec 30th, 2026"] { assert_eq!(parse(t), Some(wall), "{t}"); }
        assert_eq!(parse("2026-12-30 14:05"), Some(wall + 50_700_000.0));
        assert_eq!(parse("12/30/2026 2:05 PM"), Some(wall + 50_700_000.0));
        for t in ["", "hello", "2026-13-01", "2026-1", "Save"] { assert_eq!(parse(t), None, "{t}"); }
    }
    #[test]
    fn weeks() {
        let w = |y: f64, m: f64, d: f64| week(from_local(y, m, d, 12.0, 0.0, 0.0, 0.0)).unwrap();
        assert_eq!((w(2026.0, 12.0, 30.0), w(2027.0, 1.0, 1.0), w(2024.0, 12.0, 30.0), w(2026.0, 1.0, 1.0)), ((2026, 53), (2026, 53), (2025, 1), (2026, 1)));
    }
}
