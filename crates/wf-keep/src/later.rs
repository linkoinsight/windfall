//! What is arranged for a time of its own: later.json.
//!
//! What was arranged by the clock ("every day at 8") is kept as what the clock on the wall shows, and only made a moment in time when somebody asks. So it is
//! still eight after summer time has begun and in another country. "+10 minutes" and "every 2 hours" are moments, whatever the clock shows.
use crate::{Back, Trouble};
use crate::disk::{Disk, by_time, of, put, sweep};
use std::path::Path;
use wf_base::json::Json;
use wf_base::text::{cut, one_line};
use wf_base::time::{self, DAY};
use wf_base::obj;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Arranged {
    pub id: String, /** Said to the person, or done as if they had asked for it now. */ pub is_work: bool, pub text: String,
    /// The next time, in milliseconds since 1970, by the clock as it is now.
    pub next: f64, /** "day", "2 weeks" … A day of the week is "week", beginning on that day. */ pub every: Option<String>, /** In the person's words, when it came from them. */ pub said: String,
    /// Hour and minute on the wall, for what was arranged by the clock ("every day at 8", "18:30"): the time after that is reckoned from these, so
    /// that it is still eight after summer time or in another country. None for "+10 minutes".
    pub clock: Option<(u8, u8)>,
    /// When it was arranged. The very same again gives the one that was there, with the time of that one: then "undo" has nothing to take away.
    pub made: f64,
}
/// Its time has come. `was_for` is when it should have been: long ago when the computer was off.
#[derive(Debug, Clone, PartialEq)]
pub struct Due { pub what: Arranged, pub was_for: f64 }

const MOST: usize = 50;
/// Given and never said to be over. More than that is a program that never says it.
const GIVEN: usize = 200;
const TEXT: usize = 1000;
const MINUTE: f64 = 60_000.0;
const FAR: f64 = 3653.0 * DAY;
const TOO_FAR: &str = "ten years ahead is the most";
/// What a clock on the wall shows, reckoned as if it stood in Greenwich.
type Wall = f64;

pub struct Later { disk: Disk, /** Minutes ahead of Greenwich at a moment. */ ahead: fn(f64) -> f64, /** It could not be written: not again at once. */ not_before: f64, gone: Vec<(Arranged, Json)> }

#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit { Minute, Hour, Day, Weekday, Week, Month, Year }
#[derive(Debug, Clone, Copy, PartialEq)]
struct Every { n: u32, unit: Unit }

struct Item { id: String, is_work: bool, text: String, first: Wall, next: Wall, /** The moment, for what does not go by the clock. */ at: Option<f64>, made: Option<f64>, every: Option<Every>, said: String }

// ---- the clock on the wall

fn shown(t: f64, ahead: fn(f64) -> f64) -> Wall { t + ahead(t) * MINUTE }
/// The moment a clock here shows that. Of the two when it goes back an hour, the first; when it jumps over it, the moment it jumps.
fn moment(w: Wall, ahead: fn(f64) -> f64) -> f64 {
    // No clock on earth is a day and a half from Greenwich.
    let (mut from, mut to) = (w - 1.5 * DAY, w + 1.5 * DAY);
    let (before, after) = (ahead(from), ahead(to));
    let fits = |a: f64| { let t = w - a * MINUTE; (ahead(t) == a).then_some(t) };
    match (fits(before), fits(after)) {
        (Some(a), Some(b)) => a.min(b),
        (Some(t), None) | (None, Some(t)) => t,
        (None, None) => { while to - from > 1.0 { let mid = ((from + to) / 2.0).floor(); if ahead(mid) == before { from = mid; } else { to = mid; } } to }
    }
}
fn date(w: Wall) -> (i64, i64, i64) { time::utc(w).map_or((1970, 1, 1), |c| (c.year, i64::from(c.month), i64::from(c.day))) }
/// 0 is Sunday.
fn weekday(w: Wall) -> i64 { ((w / DAY).floor() as i64 + 4).rem_euclid(7) }
fn day_of(w: Wall) -> Wall { (w / DAY).floor() * DAY }
fn at(y: i64, m: i64, d: i64) -> Wall { time::from_utc(y as f64, m as f64, d as f64, 0.0, 0.0, 0.0, 0.0) }
fn days_in(y: i64, m: i64) -> i64 { match m { 4 | 6 | 9 | 11 => 30, 2 => if y % 4 == 0 && y % 100 != 0 || y % 400 == 0 { 29 } else { 28 }, _ => 31 } }

fn written(w: Wall) -> String { time::utc(w).map_or_else(String::new, |c| format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)) }
/// "2027-01-02T09:00:00", with whatever stands behind it: a part of a second, a zone.
fn read_wall(t: &str, ahead: fn(f64) -> f64) -> Option<Wall> {
    let t = t.trim();
    let (d, rest) = (t.get(..10)?, t.get(10..)?.trim_start_matches(['T', 't', ' ']));
    let [y, m, day] = d.split('-').map(|p| p.parse::<i64>().ok()).collect::<Option<Vec<_>>>()?[..] else { return None };
    if !(1..=12).contains(&m) || !(1970..=9000).contains(&y) || day < 1 || day > days_in(y, m) { return None; }
    let end = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = (rest.get(..end)?, rest.get(end..)?);
    let mut p = clock.split(':');
    let h: f64 = p.next()?.parse().ok()?;
    let min: f64 = p.next()?.parse().ok()?;
    let s: f64 = p.next().map_or(Some(0.0), |s| s.trim().parse().ok())?;
    if p.next().is_some() || !(0.0..24.0).contains(&h) || !(0.0..60.0).contains(&min) || !(0.0..60.0).contains(&s) { return None; }
    let w = at(y, m, day) + (h * 60.0 + min) * MINUTE + s.floor() * 1000.0;
    if zone.is_empty() { return Some(w); }
    let away = if zone.eq_ignore_ascii_case("z") { 0.0 } else { let digits: String = zone.chars().filter(char::is_ascii_digit).collect(); let (h, m) = (digits.get(..2)?.parse::<f64>().ok()?, digits.get(2..4).map_or(Some(0.0), |m| m.parse().ok())?); (h * 60.0 + m) * if zone.starts_with('-') { -1.0 } else { 1.0 } };
    Some(shown(w - away * MINUTE, ahead))
}

// ---- again and again

impl Every {
    fn of(t: &str) -> Option<Every> {
        let t = t.trim().to_lowercase();
        let t = t.strip_prefix("every ").unwrap_or(&t).trim();
        let (n, unit) = match t.split_once(char::is_whitespace) { Some(("other" | "second", u)) => (2, u.trim()), Some((n, u)) => (n.parse().ok()?, u.trim()), None => (1, t) };
        let unit = match unit.strip_suffix('s').unwrap_or(unit) {
            "minute" | "min" => Unit::Minute, "hour" | "hourly" | "h" => Unit::Hour, "day" | "daily" => Unit::Day, "weekday" | "workday" => Unit::Weekday,
            "week" | "weekly" => Unit::Week, "month" | "monthly" => Unit::Month, "year" | "yearly" => Unit::Year, _ => return None,
        };
        (1..=1000).contains(&n).then_some(Every { n, unit })
    }
    fn name(self) -> String {
        let u = match self.unit { Unit::Minute => "minute", Unit::Hour => "hour", Unit::Day => "day", Unit::Weekday => "weekday", Unit::Week => "week", Unit::Month => "month", Unit::Year => "year" };
        if self.n == 1 { u.into() } else { format!("{} {u}s", self.n) }
    }
    /// Its length when it does not go by the clock.
    fn length(self) -> Option<f64> { match self.unit { Unit::Minute => Some(f64::from(self.n) * MINUTE), Unit::Hour => Some(f64::from(self.n) * 60.0 * MINUTE), _ => None } }
    /// At most this long from one time to the next.
    fn days(self) -> f64 { f64::from(self.n) * match self.unit { Unit::Minute | Unit::Hour => 1.0, Unit::Day => 1.0, Unit::Weekday => 3.0, Unit::Week => 7.0, Unit::Month => 31.0, Unit::Year => 366.0 } }

    /// The k-th time after the first. Always reckoned from the first: the 31st is the 31st again after a month of thirty days, and 29 February after three years without one.
    fn time(self, first: Wall, k: i64) -> Wall {
        let (n, clock) = (i64::from(self.n) * k, first - day_of(first));
        match self.unit {
            Unit::Minute | Unit::Hour => first + self.length().unwrap_or(DAY) * k as f64,
            Unit::Day => first + n as f64 * DAY,
            Unit::Week => first + (7 * n) as f64 * DAY,
            Unit::Weekday => {
                // Monday is 0. The first is never on a Saturday or Sunday.
                let day = (weekday(first) + 6) % 7;
                let all = day + n;
                first + (all.div_euclid(5) * 7 + all.rem_euclid(5) - day) as f64 * DAY
            }
            Unit::Month | Unit::Year => {
                let (y, m, d) = date(first);
                let all = y * 12 + (m - 1) + if self.unit == Unit::Year { 12 * n } else { n };
                let (y, m) = (all.div_euclid(12), all.rem_euclid(12) + 1);
                at(y, m, d.min(days_in(y, m))) + clock
            }
        }
    }
    /// The last time that `is_past` says has gone by, and the first that has not. None before the first.
    fn around(self, first: Wall, near: Wall, is_past: impl Fn(Wall) -> bool) -> (Option<Wall>, Wall) {
        // Near enough, and then step by step.
        let one = match self.unit { Unit::Weekday => self.days() / 3.0 * 1.4, Unit::Month => f64::from(self.n) * 30.44, Unit::Year => f64::from(self.n) * 365.25, _ => self.length().unwrap_or(self.days() * DAY) / DAY };
        let mut k = (((near - first) / DAY / one).floor() as i64 - 2).max(0);
        while k > 0 && !is_past(self.time(first, k)) { k -= 1; }
        if !is_past(self.time(first, k)) { return (None, first); }
        while is_past(self.time(first, k + 1)) { k += 1; }
        (Some(self.time(first, k)), self.time(first, k + 1))
    }
}

// ---- what stands in the file

fn is_mine(j: &Json) -> bool { matches!(j, Json::Map(_)) && ["Arranged", "Untold", "Given"].iter().all(|n| matches!(of(j, n), Json::Null | Json::List(_))) }
/// The highest number that was ever given, as far as the file tells. 0.17 wrote nothing down about it.
fn last_id(doc: &Json) -> i64 { ["Arranged", "Given"].iter().flat_map(|n| of(doc, n).list()).filter_map(|j| of(j, "Id").int()).chain(of(doc, "LastId").int()).max().unwrap_or(0).max(0) }
fn id_of(j: &Json) -> String { let id = of(j, "Id"); id.int().map_or_else(|| id.text().to_string(), |i| i.to_string()) }

fn item(j: &Json, ahead: fn(f64) -> f64) -> Option<Item> {
    // As far as a date goes at all.
    let at = of(j, "At").num().filter(|t| t.abs() <= 8.64e15);
    let next = read_wall(of(j, "Next").text(), ahead).or_else(|| at.map(|t| shown(t, ahead)))?;
    let every = match of(j, "Every").str().filter(|e| !e.trim().is_empty()) { Some(e) => Some(Every::of(e)?), None => None };
    let first = read_wall(of(j, "First").text(), ahead).filter(|f| *f <= next).unwrap_or(next);
    let said = of(j, "Said");
    // 0.17 wrote everything as the clock shows it. What has seconds was "in ten minutes".
    let is_moment = at.is_some() || every.is_some_and(|e| e.length().is_some()) || every.is_none() && next % MINUTE != 0.0;
    Some(Item { id: id_of(j), is_work: of(j, "IsWork").is_true(), text: of(j, "Text").text().into(), first, next, at: at.or_else(|| is_moment.then(|| moment(next, ahead))), made: of(j, "Made").num(),
        every, said: said.str().map_or_else(|| said.list().iter().filter_map(Json::str).collect::<Vec<_>>().join("\n"), str::to_string) })
}
impl Item {
    fn moment(&self, ahead: fn(f64) -> f64) -> f64 { self.at.unwrap_or_else(|| moment(self.next, ahead)) }
    fn arranged(&self, ahead: fn(f64) -> f64) -> Arranged {
        let clock = self.at.is_none().then(|| { let m = ((self.first - day_of(self.first)) / MINUTE) as u32; ((m / 60) as u8, (m % 60) as u8) });
        Arranged { id: self.id.clone(), is_work: self.is_work, text: self.text.clone(), next: self.moment(ahead), every: self.every.map(Every::name), said: self.said.clone(), clock, made: self.made.unwrap_or(0.0) }
    }
    /// Its time has come: the latest that has gone by, and the next.
    fn turn(&self, e: Every, now: f64, ahead: fn(f64) -> f64) -> (f64, Wall, Option<f64>) {
        match self.at {
            Some(t) => { let long = e.length().unwrap_or(DAY); let missed = ((now - t) / long).floor(); let next = t + (missed + 1.0) * long; (t + missed * long, shown(next, ahead), Some(next)) }
            None => { let (last, next) = e.around(self.first, shown(now, ahead), |w| moment(w, ahead) <= now); (last.map_or(self.moment(ahead), |w| moment(w, ahead)), next, None) }
        }
    }
    /// The clock was set back a long way, because it had been wrong: what was moved on by the wrong clock comes at the first right time from now, and what
    /// was to come in ten minutes comes in ten minutes. None when nothing is wrong. What has not begun yet waits for its day.
    fn put_right(&self, now: f64, ahead: fn(f64) -> f64) -> Option<(Wall, Option<f64>)> {
        let t = self.moment(ahead);
        match (self.every, self.at) {
            (Some(e), Some(t)) => { let long = e.length()?; (self.next > self.first && t - now > long + MINUTE).then(|| (shown(now + long, ahead), Some(now + long))) }
            (Some(e), None) => (self.next > self.first && t - now > (e.days() + 2.0) * DAY).then(|| (e.around(self.first, shown(now, ahead), |w| moment(w, ahead) <= now).1, None)),
            (None, Some(t)) => { let made = self.made?; (now < made - 2.0 * MINUTE && t > made).then(|| (shown(now + t - made, ahead), Some(now + t - made))) }
            _ => None,
        }
    }
}
fn set_time(j: &mut Json, next: Wall, at: Option<f64>) { put(j, "Next", written(next)); if let Some(t) = at { put(j, "At", t); } }

impl Later {
    pub fn open(folder: &Path) -> (Later, Vec<Trouble>) {
        sweep(folder);
        let (disk, trouble) = Disk::open(folder.join("later.json"), true, is_mine);
        let l = Later { disk, ahead: time::ahead, not_before: 0.0, gone: Vec::new() };
        let odd = of(l.disk.doc(), "Arranged").list().iter().filter(|j| item(j, l.ahead).is_none()).count();
        let odd = (odd > 0).then(|| format!("{odd} of what is arranged in later.json cannot be read here, and is left there as it is"));
        (l, trouble.into_iter().chain(odd).collect())
    }
    fn items(&self) -> impl Iterator<Item = Item> + '_ { of(self.disk.doc(), "Arranged").list().iter().filter_map(|j| item(j, self.ahead)) }
    /// The next one first.
    pub fn all(&self) -> Vec<Arranged> { by_time(self.items().map(|i| i.arranged(self.ahead)).collect(), |a| a.next) }

    /// `{at: "+10 minutes" | "18:30" | "2027-01-02 09:00" | "tomorrow 8" | "monday 9:00", every?: "day" | "weekday" | "2 weeks" …, text | ask}`. The error says how to write it. In English, since the assistant writes it. A time of day that has gone by today is
    /// tomorrow's; a date that has gone by is an error. `every`: "minute" and "hour" with a number of at least 5 minutes, "day", "weekday", "week", "month",
    /// "year", names of days ("monday"), each also with a number before it. Without `at` only what comes every so many minutes or hours.
    /// A time that no clock shows (the night summer time begins) is the next that one does; "weekday" from a Saturday begins on Monday.
    /// The very same thing at the same time is arranged once. At most 50, and ten years ahead.
    pub fn arrange(&mut self, what: &Json, said: &str, now: f64) -> Result<Arranged, String> {
        let (text, ask) = (of(what, "text").text().trim(), of(what, "ask").text().trim());
        let (text, is_work) = match (text.is_empty(), ask.is_empty()) { (false, true) => (text, false), (true, false) => (ask, true), _ => return Err("give text (what to say to them then) or ask (what to do then, as if they asked for it), and not both".into()) };
        if text.chars().count() > TEXT { return Err(format!("the text is longer than {TEXT} letters: say it shorter")); }
        if wf_safe::holds_secret(text) { return Err("not arranged: it looks as if it holds a password, a code or a card number, and those are never written down".into()); }
        let every = match of(what, "every") { Json::Null => None, Json::Str(e) if e.trim().is_empty() => None, Json::Str(e) => Some(read_every(e).ok_or_else(|| format!("every \"{}\" is not known. {EVERY}", one_line(e, 40)))?), _ => return Err(EVERY.into()) };
        if every.is_some_and(|(e, _)| e.length().is_some_and(|l| l < 5.0 * MINUTE)) { return Err("every 5 minutes is the most often".into()); }
        let when = match of(what, "at") { Json::Null => String::new(), Json::Str(s) => s.trim().to_lowercase(), Json::Int(_) | Json::Num(_) => of(what, "at").num().filter(|t| *t > 1e11).and_then(time::iso).unwrap_or_else(|| of(what, "at").to_string()), _ => return Err(AT.into()) };
        let mut t = match (when.is_empty(), every.and_then(|(e, _)| e.length())) { (false, _) => read_at(&when, now, self.ahead)?, (true, Some(long)) => When { wall: shown(now + long, self.ahead), at: Some(now + long) }, (true, None) => return Err(format!("say when in at. {AT}")) };
        if let Some((e, day)) = every {
            if e.length().is_some() { t.at = Some(t.at.unwrap_or_else(|| moment(t.wall, self.ahead))); } else { t.at = None; }
            if let Some(day) = day { t.wall += ((day - weekday(t.wall)).rem_euclid(7)) as f64 * DAY; if moment(t.wall, self.ahead) <= now { t.wall += 7.0 * DAY; } }
            if e.unit == Unit::Weekday { match weekday(t.wall) { 6 => t.wall += 2.0 * DAY, 0 => t.wall += DAY, _ => {} } }
        }
        let next = t.at.unwrap_or_else(|| moment(t.wall, self.ahead));
        if next > now + FAR { return Err(TOO_FAR.into()); }
        let every = every.map(|(e, _)| e.name());
        let ahead = self.ahead;
        let j = self.disk.change(|doc| {
            let all = of(doc, "Arranged").list();
            if let Some(same) = all.iter().find(|j| item(j, ahead).is_some_and(|i| i.text == text && i.is_work == is_work && i.every.map(Every::name) == every && (i.moment(ahead) - next).abs() < MINUTE)) { return Ok(same.clone()); }
            if all.len() >= MOST { return Err(format!("{MOST} things are arranged already, and that is the most. Take one away first")); }
            let id = last_id(doc).saturating_add(1);
            let j = obj! { "Id": id, "IsWork": is_work, "Text": text, "First": written(t.wall), "Next": written(t.wall), "Every": every.clone(), "Said": Json::List(cut(said, TEXT).lines().filter(|l| !l.trim().is_empty()).map(|l| one_line(l, TEXT).into()).collect()) }.with_some("At", t.at).with("Made", now);
            let mut all = all.to_vec();
            all.push(j.clone());
            put(doc, "Arranged", Json::List(all));
            put(doc, "LastId", id);
            Ok(j)
        })?;
        item(&j, ahead).map(|i| i.arranged(ahead)).ok_or_else(|| AT.to_string())
    }
    pub fn take_away(&mut self, id: &str) -> Result<Option<Arranged>, Trouble> {
        let ahead = self.ahead;
        let gone = self.disk.change(|doc| {
            let mut all = of(doc, "Arranged").list().to_vec();
            let Some(i) = all.iter().position(|j| id_of(j) == id) else { return Ok(None) };
            // Its number is not given to another: it may come back.
            let last = last_id(doc);
            let j = all.remove(i);
            put(doc, "Arranged", Json::List(all));
            if of(doc, "LastId").int() != Some(last) { put(doc, "LastId", last); }
            Ok(item(&j, ahead).map(|i| (i.arranged(ahead), j)))
        })?;
        Ok(gone.map(|(a, j)| { if self.gone.len() >= MOST { self.gone.remove(0); } self.gone.push((a.clone(), j)); a }))
    }
    /// As it was arranged. The times that came while it was away are not made up for when it comes again and again: then it was not arranged. What was
    /// to come once and should have come by now is due at once.
    pub fn put_back(&mut self, a: Arranged) -> Result<Back, Trouble> { self.put_back_at(a, time::now()) }
    pub(crate) fn put_back_at(&mut self, a: Arranged, now: f64) -> Result<Back, Trouble> {
        let ahead = self.ahead;
        // Nobody can say when it is to come.
        if !a.next.is_finite() { return Err("what was arranged cannot be put back: it says no time".into()); }
        let is_it = |g: &Arranged| g.id == a.id && g.text == a.text && g.is_work == a.is_work;
        let stood = self.gone.iter().rfind(|(g, _)| *g == a).or_else(|| self.gone.iter().rfind(|(g, _)| is_it(g))).map(|(_, j)| j.clone());
        let back = self.disk.change(|doc| {
            let mut all = of(doc, "Arranged").list().to_vec();
            let next = shown(a.next, ahead);
            let mut j = stood.unwrap_or_else(|| obj! { "Id": a.id.parse::<i64>().map_or_else(|_| Json::from(a.id.as_str()), Json::from), "IsWork": a.is_work, "Text": a.text.as_str(), "First": written(next), "Next": written(next), "Every": a.every.as_deref(), "Said": Json::List(vec![a.said.as_str().into()]) }.with_some("At", a.clock.is_none().then_some(a.next)).with_some("Made", (a.made > 0.0).then_some(a.made)));
            if item(&j, ahead).is_none() { return Err("what was arranged cannot be put back: how often it comes is not known here".into()); }
            if let Some(i) = item(&j, ahead) && let Some(e) = i.every && i.moment(ahead) <= now { let (_, next, at) = i.turn(e, now, ahead); set_time(&mut j, next, at); }
            // Arranged anew by now: it would be done twice.
            if all.iter().any(|o| id_of(o) == a.id && of(o, "Text").text() == a.text && of(o, "IsWork").is_true() == a.is_work || item(o, ahead).zip(item(&j, ahead)).is_some_and(|(o, i)| o.text == i.text && o.is_work == i.is_work && o.every == i.every && (o.moment(ahead) - i.moment(ahead)).abs() < MINUTE)) { return Ok(Back::There); }
            // Something else has its number by now.
            if all.iter().any(|o| id_of(o) == a.id) { let id = last_id(doc).saturating_add(1); put(&mut j, "Id", id); put(doc, "LastId", id); }
            all.push(j);
            put(doc, "Arranged", Json::List(all));
            Ok(Back::Whole)
        })?;
        self.gone.retain(|(g, _)| !is_it(g));
        Ok(back)
    }
    /// When somebody has to look next. Ask again whenever the clock or its zone has changed and when the computer has woken, after [`Later::due`].
    pub fn next(&self) -> Option<f64> {
        // Somebody else had the file: it is looked at again.
        if self.disk.is_shut() { return Some(time::now() + MINUTE); }
        self.items().map(|i| i.moment(self.ahead)).min_by(f64::total_cmp).map(|t| t.max(self.not_before))
    }
    /// Those whose time has come, the oldest first. Written down as given (or moved on to the next time) before they are given, so that nothing is ever done twice.
    /// Of what repeats and was missed many times, only the latest. Say when each is done ([`Later::over`]): what the program ended in the middle of
    /// is found in [`Later::left`] the next time.
    pub fn due(&mut self, now: f64) -> Result<Vec<Due>, Trouble> {
        let ahead = self.ahead;
        let r = self.disk.look_again().and_then(|()| self.disk.change(|doc| {
            let (mut all, mut due, mut given) = (Vec::new(), Vec::new(), of(doc, "Given").list().to_vec());
            let mut has_changed = false;
            for j in of(doc, "Arranged").list() {
                let mut j = j.clone();
                let Some(mut i) = item(&j, ahead) else { all.push(j); continue };
                if let Some((next, at)) = i.put_right(now, ahead) { (i.next, i.at, has_changed) = (next, at, true); set_time(&mut j, next, at); if i.every.is_none() { put(&mut j, "Made", now); } }
                let t = i.moment(ahead);
                if t > now { all.push(j); continue; }
                has_changed = true;
                let (was_for, next) = match i.every { None => (t, None), Some(e) => { let (last, next, at) = i.turn(e, now, ahead); (last, Some((next, at))) } };
                given.push(j.clone().with("WasFor", was_for));
                let mut what = i.arranged(ahead);
                if let Some((next, at)) = next { set_time(&mut j, next, at); what.next = at.unwrap_or_else(|| moment(next, ahead)); all.push(j); }
                due.push(Due { what, was_for });
            }
            if has_changed {
                put(doc, "Arranged", Json::List(all));
                if given.len() > GIVEN { given.drain(..given.len() - GIVEN); }
                put(doc, "Given", Json::List(given));
            }
            Ok(by_time(due, |d| d.was_for))
        }));
        self.not_before = if r.is_err() { now + MINUTE } else { 0.0 };
        r
    }
    /// What was given by [`Later::due`] and never said to be over: the program ended in the middle of it, and nobody knows how far it came. So it is for the
    /// person to say whether it is done again, and never done again by itself. Also what 0.17 had not told them yet. To be asked for once, at the start. The oldest first.
    pub fn left(&self) -> Vec<Due> {
        let doc = self.disk.doc();
        let given = of(doc, "Given").list().iter().filter_map(|j| Some(Due { what: item(j, self.ahead)?.arranged(self.ahead), was_for: of(j, "WasFor").num()? }));
        by_time(given.chain(of(doc, "Untold").list().iter().filter_map(|j| self.untold(j))).collect(), |d| d.was_for)
    }
    fn untold(&self, j: &Json) -> Option<Due> {
        let text: Vec<&str> = [of(j, "Title").text().trim(), of(j, "Text").text().trim()].into_iter().filter(|t| !t.is_empty()).collect();
        let at = moment(read_wall(of(j, "At").text(), self.ahead)?, self.ahead);
        (!text.is_empty()).then(|| Due { what: Arranged { text: text.join(": "), next: at, ..Arranged::default() }, was_for: at })
    }
    /// It is said, or done, or the person has been told that it is not.
    pub fn over(&mut self, d: &Due) -> Result<(), Trouble> {
        self.disk.look_again()?;
        let untold: Vec<Json> = of(self.disk.doc(), "Untold").list().iter().filter(|j| !(d.what.id.is_empty() && self.untold(j).as_ref() == Some(d))).cloned().collect();
        self.disk.change(|doc| {
            let mut given = of(doc, "Given").list().to_vec();
            given.retain(|j| !(id_of(j) == d.what.id && of(j, "WasFor").num() == Some(d.was_for)));
            if given.len() != of(doc, "Given").list().len() { put(doc, "Given", Json::List(given)); }
            if untold.len() != of(doc, "Untold").list().len() { put(doc, "Untold", Json::List(untold)); }
            Ok(())
        })
    }
}

// ---- as the assistant writes it

const AT: &str = "at is \"+10 minutes\", \"18:30\", \"tomorrow 8:00\", \"monday 9:00\" or \"2027-01-02 09:00\"";
const EVERY: &str = "every is \"day\", \"weekday\", \"week\", \"month\", \"year\", \"monday\", or with a number: \"30 minutes\", \"2 hours\", \"2 weeks\"";
const DAYS: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
fn day_named(t: &str) -> Option<i64> { let t = t.trim_end_matches(','); let t = if t.len() > 6 { t.strip_suffix('s').unwrap_or(t) } else { t }; DAYS.iter().position(|d| *d == t || t.len() >= 3 && t.len() <= 5 && d.starts_with(t)).map(|i| i as i64) }

/// And the day of the week it falls on, when that was said.
fn read_every(t: &str) -> Option<(Every, Option<i64>)> {
    if let Some(e) = Every::of(t) { return Some((e, None)); }
    let t = t.trim().to_lowercase();
    let mut words = t.strip_prefix("every ").unwrap_or(&t).split_whitespace();
    let (first, second) = (words.next()?, words.next());
    if words.next().is_some() { return None; }
    let (n, day) = match second { None => (1, day_named(first)?), Some(d) => (if first == "other" { 2 } else { first.parse().ok().filter(|n| (1..=1000).contains(n))? }, day_named(d)?) };
    Some((Every { n, unit: Unit::Week }, Some(day)))
}

struct When { wall: Wall, at: Option<f64> }
fn read_at(t: &str, now: f64, ahead: fn(f64) -> f64) -> Result<When, String> {
    let wrong = || format!("\"{}\" is no time that is known here. {AT}", one_line(t, 40));
    let gone = || format!("\"{}\" has gone by; it is {} now", one_line(t, 40), written(shown(now, ahead)).replace('T', " "));
    let here = shown(now, ahead);
    let by_clock = |wall: Wall| Ok(When { wall, at: None });
    // A little while ago is now: it was reckoned a moment before.
    let is_gone = |w: Wall| moment(w, ahead) < now - MINUTE;
    if let Some(rest) = t.strip_prefix('+').or_else(|| t.strip_prefix("in ")) {
        let (mut ms, mut wall, mut number, mut is_any, mut by_day) = (0.0, here, None, false, false);
        // "+1h30m", "+1 hour 30 minutes", "+1 hour and 30 minutes"
        let mut parts: Vec<String> = Vec::new();
        for c in rest.chars() {
            let is_digit = c.is_ascii_digit() || c == '.';
            if c.is_whitespace() || c == ',' { parts.push(String::new()); } else if let Some(p) = parts.last_mut().filter(|p| p.is_empty() || p.starts_with(|d: char| d.is_ascii_digit() || d == '.') == is_digit) { p.push(c); } else { parts.push(c.to_string()); }
        }
        for p in parts.iter().filter(|p| !p.is_empty() && *p != "and") {
            // Not "nan" and "inf", which are numbers to a parser.
            if p.starts_with(|c: char| c.is_ascii_digit() || c == '.') { if number.is_some() { return Err(wrong()); } number = Some(p.parse::<f64>().map_err(|_| wrong())?); continue; }
            let n = match number.take() { Some(n) => n, None if p == "a" || p == "an" => { number = Some(1.0); continue; } None => return Err(wrong()) };
            is_any = true;
            let whole = || if n.fract() == 0.0 && n <= 4000.0 { Ok(n as u32) } else { Err(wrong()) };
            match p.as_str() {
                "s" | "sec" | "secs" | "second" | "seconds" => ms += n * 1000.0,
                "m" | "min" | "mins" | "minute" | "minutes" => ms += n * MINUTE,
                "h" | "hour" | "hours" => ms += n * 60.0 * MINUTE,
                "d" | "day" | "days" => { wall = Every { n: 1, unit: Unit::Day }.time(wall, i64::from(whole()?)); by_day = true; }
                "week" | "weeks" => { wall += f64::from(whole()?) * 7.0 * DAY; by_day = true; }
                "month" | "months" => { wall = Every { n: 1, unit: Unit::Month }.time(wall, i64::from(whole()?)); by_day = true; }
                "year" | "years" => { wall = Every { n: 1, unit: Unit::Year }.time(wall, i64::from(whole()?)); by_day = true; }
                _ => return Err(wrong()),
            }
        }
        if !is_any || number.is_some() { return Err(wrong()); }
        // In two days is when the clock shows the same again. In two hours is in two hours.
        if by_day { let wall = ((wall + ms) / MINUTE).floor() * MINUTE; return by_clock(wall); }
        if ms > FAR { return Err(TOO_FAR.into()); }
        let at = now + ms;
        return Ok(When { wall: shown(at, ahead), at: Some(at) });
    }
    if t.as_bytes().get(4) == Some(&b'-') {
        let w = read_wall(t, ahead).ok_or_else(|| if t.len() <= 10 { format!("say at what time on that day: \"{} 09:00\"", one_line(t, 10)) } else { wrong() })?;
        return if is_gone(w) { Err(gone()) } else { by_clock(w) };
    }
    let words: Vec<&str> = t.split_whitespace().filter(|w| !matches!(*w, "at" | "on" | "next" | "this" | "o'clock" | "kl")).collect();
    let (mut day, mut rest) = (None, words.as_slice());
    if let [first, more @ ..] = rest && (matches!(*first, "today" | "tomorrow" | "tonight") || day_named(first).is_some()) { (day, rest) = (Some(*first), more); }
    if day.is_none() && let [more @ .., last] = rest && (matches!(*last, "today" | "tomorrow" | "tonight") || day_named(last).is_some()) { (day, rest) = (Some(*last), more); }
    if rest.is_empty() && day.is_some() { return Err(format!("say at what time on that day: \"{} 9:00\"", one_line(t, 20))); }
    let mut clock = read_clock(&rest.join("")).ok_or_else(wrong)?;
    let today = day_of(here);
    match day {
        None => { let w = today + clock; by_clock(if moment(w, ahead) <= now { w + DAY } else { w }) }
        Some("tomorrow") => by_clock(today + DAY + clock),
        Some(d @ ("today" | "tonight")) => { if d == "tonight" && clock < DAY / 2.0 && clock > 0.0 { clock += DAY / 2.0; } let w = today + clock; if is_gone(w) { Err(gone()) } else { by_clock(w) } }
        Some(d) => { let w = today + (day_named(d).unwrap_or(0) - weekday(today)).rem_euclid(7) as f64 * DAY + clock; by_clock(if moment(w, ahead) <= now { w + 7.0 * DAY } else { w }) }
    }
}
/// "8", "8:30", "8.30", "18:30:15", "8am", "8:30pm", "noon": how long after midnight.
fn read_clock(t: &str) -> Option<f64> {
    match t { "noon" => return Some(DAY / 2.0), "midnight" => return Some(0.0), _ => {} }
    let t = t.replace("a.m.", "am").replace("p.m.", "pm");
    let (t, half) = if let Some(t) = t.strip_suffix("am") { (t, Some(0.0)) } else if let Some(t) = t.strip_suffix("pm") { (t, Some(12.0)) } else { (t.as_str(), None) };
    let p: Vec<f64> = t.split([':', '.']).map(|p| p.parse::<u32>().ok().filter(|_| p.len() <= 2).map(f64::from)).collect::<Option<_>>()?;
    let (h, m, s) = match p[..] { [h] => (h, 0.0, 0.0), [h, m] => (h, m, 0.0), [h, m, s] => (h, m, s), _ => return None };
    let h = match half { Some(half) if (1.0..=12.0).contains(&h) => h % 12.0 + half, Some(_) => return None, None => h };
    (h < 24.0 && m < 60.0 && s < 60.0).then_some((h * 60.0 + m) * MINUTE + s * 1000.0)
}

/// Another place than this computer's.
#[cfg(test)]
pub(crate) fn at_place(mut l: Later, ahead: fn(f64) -> f64) -> Later { l.ahead = ahead; l }
