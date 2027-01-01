use super::*;
use crate::later::{Later, at_place};
use crate::{Arranged, Due};
use wf_base::obj;
use wf_base::time::{DAY, from_utc, iso};

const HOUR: f64 = 3_600_000.0;
const MIN: f64 = 60_000.0;
fn t(y: i32, m: i32, d: i32, h: i32, min: i32) -> f64 { from_utc(y.into(), m.into(), d.into(), h.into(), min.into(), 0.0, 0.0) }
/// The last Sunday of March and of October at one in Greenwich.
fn is_summer(ms: f64) -> bool { let y = wf_base::time::utc(ms).unwrap().year as i32; let last = |m: i32| { let end = t(y, m, 31, 1, 0); end - (((end / DAY).floor() as i64 + 4).rem_euclid(7)) as f64 * DAY }; ms >= last(3) && ms < last(10) }
fn sweden(ms: f64) -> f64 { if is_summer(ms) { 120.0 } else { 60.0 } }
fn new_york(_: f64) -> f64 { -300.0 }
fn tokyo(_: f64) -> f64 { 540.0 }
/// Half an hour, as on Lord Howe, and at midnight, as in Havana.
fn odd(ms: f64) -> f64 { if ms >= t(2027, 3, 14, 5, 0) { -240.0 } else { -300.0 } }

fn open(f: &Folder, zone: fn(f64) -> f64) -> Later { let (l, tr) = Later::open(f); assert!(tr.is_empty(), "{tr:?}"); at_place(l, zone) }
fn arrange(l: &mut Later, at: &str, every: &str, now: f64) -> Result<Arranged, String> { let mut j = obj! { "text": if at.is_empty() && every.is_empty() { "tea" } else { [at, " ", every].concat().leak().trim() } };
    if !at.is_empty() { j.set("at", at); }
    if !every.is_empty() { j.set("every", every); } l.arrange(&j, "", now) }
fn times(l: &mut Later, from: f64, to: f64) -> Vec<String> {
    // As the app does it: sleep until the next, and see what is due.
    let mut all = Vec::new();
    while let Some(n) = l.next().filter(|n| *n <= to) { for d in l.due(n.max(from)).unwrap() { all.push(iso(d.was_for).unwrap()[..16].to_string()); l.over(&d).unwrap(); } }
    all
}

#[test]
fn as_the_assistant_writes_it() {
    // A Wednesday in winter, a quarter to three in Sweden.
    let now = t(2026, 12, 30, 13, 45);
    for (at, every, is) in [
        ("+10 minutes", "", "2026-12-30T13:55"), ("in 10 minutes", "", "2026-12-30T13:55"), ("+1h30m", "", "2026-12-30T15:15"), ("+1 hour and 30 minutes", "", "2026-12-30T15:15"), ("in an hour", "", "2026-12-30T14:45"), ("+90 seconds", "", "2026-12-30T13:46"), ("+0.5 hours", "", "2026-12-30T14:15"),
        ("+2 days", "", "2027-01-01T13:45"), ("+1 week", "", "2027-01-06T13:45"), ("+2 months", "", "2027-02-28T13:45"), ("+1 year", "", "2027-12-30T13:45"),
        ("18:30", "", "2026-12-30T17:30"), ("8:00", "", "2026-12-31T07:00"), ("8", "", "2026-12-31T07:00"), ("8am", "", "2026-12-31T07:00"), ("8:30 pm", "", "2026-12-30T19:30"), ("8.30 p.m.", "", "2026-12-30T19:30"), ("12am", "", "2026-12-30T23:00"), ("12 pm", "", "2026-12-31T11:00"), ("noon", "", "2026-12-31T11:00"), ("midnight", "", "2026-12-30T23:00"), ("at 18:30", "", "2026-12-30T17:30"),
        ("tomorrow 8", "", "2026-12-31T07:00"), ("tomorrow at 18:30", "", "2026-12-31T17:30"), ("8:00 tomorrow", "", "2026-12-31T07:00"), ("today 16:00", "", "2026-12-30T15:00"), ("tonight 8", "", "2026-12-30T19:00"), ("tonight at 20:00", "", "2026-12-30T19:00"), ("Friday 9:00", "", "2027-01-01T08:00"), ("next monday at 9", "", "2027-01-04T08:00"), ("wednesday 9:00", "", "2027-01-06T08:00"), ("wed 16", "", "2026-12-30T15:00"),
        ("2027-01-02 09:00", "", "2027-01-02T08:00"), ("2027-07-02T09:00:00", "", "2027-07-02T07:00"), ("2027-01-02T09:00:00.000Z", "", "2027-01-02T09:00"), ("2027-01-02T09:00+05:30", "", "2027-01-02T03:30"), ("2028-02-29 8:00", "", "2028-02-29T07:00"), ("2026-12-30 14:45", "", "2026-12-30T13:45"),
        ("8:00", "day", "2026-12-31T07:00"), ("16:00", "every day", "2026-12-30T15:00"), ("8:00", "weekday", "2026-12-31T07:00"), ("8:00", "monday", "2027-01-04T07:00"), ("8:00", "2 mondays", "2027-01-04T07:00"), ("16:00", "wednesdays", "2026-12-30T15:00"), ("8:00", "wednesday", "2027-01-06T07:00"), ("2027-01-02 08:00", "weekday", "2027-01-04T07:00"), ("2027-01-02 08:00", "sunday", "2027-01-03T07:00"),
        ("", "30 minutes", "2026-12-30T14:15"), ("", "2 hours", "2026-12-30T15:45"), ("16:00", "hour", "2026-12-30T15:00"), ("8:00", "other week", "2026-12-31T07:00"),
    ] {
        let f = Folder::new();
        let mut l = open(&f, sweden);
        let a = arrange(&mut l, at, every, now).unwrap_or_else(|e| panic!("{at} {every}: {e}"));
        assert_eq!(&iso(a.next).unwrap()[..16], is, "{at} {every}");
        assert_eq!((l.all(), at_place(Later::open(&f).0, sweden).all()), (vec![a.clone()], vec![a.clone()]));
        assert_eq!(a.clock.is_none(), at.contains("minutes") && !every.contains("day") || at.contains("hour") || at.contains("1h") || at.contains("seconds") || every.contains("minutes") || every.contains("hour"), "{at} {every}");
    }
    let f = Folder::new();
    let mut l = open(&f, sweden);
    for (at, every, why) in [
        ("", "", "say when"), ("", "day", "say when"), ("soon", "", "at is"), ("25:00", "", "at is"), ("8:60", "", "at is"), ("13pm", "", "at is"), ("0 am", "", "at is"), ("+", "", "at is"), ("+10", "", "at is"), ("+minutes", "", "at is"), ("+10 parsecs", "", "at is"), ("+1.5 days", "", "at is"), ("tomorrow", "", "at what time"), ("2027-01-02", "", "at what time"),
        ("2027-02-30 08:00", "", "at is"), ("2027-13-01 08:00", "", "at is"), ("2026-12-29 08:00", "", "gone by"), ("today 8:00", "", "gone by"), ("2037-01-02 08:00", "", "ten years"), ("+11 years", "", "ten years"), ("8:00", "fortnight", "every is"), ("8:00", "0 days", "every is"), ("8:00", "-1 days", "every is"), ("8:00", "1 minute", "5 minutes"), ("8:00", "4 minutes", "5 minutes"), ("8:00", "monday and friday", "every is"), ("every day at 8", "", "at is"), ("+9999999999999999999999 hours", "", "ten years"), ("+NaN hours", "", "at is"), ("å8", "", "at is"), ("2027-å1-02 08:00", "", "at is"),
    ] { let e = arrange(&mut l, at, every, now).unwrap_err(); assert!(e.contains(why), "{at} {every}: {e}"); }
    for j in [obj! { "at": "8" }, obj! { "at": "8", "text": "a", "ask": "b" }, obj! { "at": "8", "text": " " }, obj! { "at": wf_base::arr![1], "text": "a" }, obj! { "at": "8", "text": "å".repeat(1001) }, obj! { "at": "8", "text": "the password is hunter2xY9!" }, Json::Null, obj! { "at": "8", "every": 7, "text": "a" }] { assert!(l.arrange(&j, "", now).is_err(), "{j}"); }
    assert!(!f.has("later.json"));
    // Date.now() + …, as a number.
    assert_eq!(l.arrange(&obj! { "at": now + HOUR, "ask": "x" }, "said so", now).unwrap().next, now + HOUR);
    assert!(l.all()[0].is_work && l.all()[0].said == "said so");
}

#[test]
fn both_nights_the_clock_is_moved() {
    // In 2027 it goes forward on 28 March at two, and back on 31 October at three.
    for (at, from, to, is) in [
        ("08:00", t(2027, 3, 26, 12, 0), t(2027, 3, 29, 12, 0), vec!["2027-03-27T07:00", "2027-03-28T06:00", "2027-03-29T06:00"]),
        ("02:30", t(2027, 3, 26, 12, 0), t(2027, 3, 29, 12, 0), vec!["2027-03-27T01:30", "2027-03-28T01:00", "2027-03-29T00:30"]),
        ("08:00", t(2027, 10, 29, 12, 0), t(2027, 11, 1, 12, 0), vec!["2027-10-30T06:00", "2027-10-31T07:00", "2027-11-01T07:00"]),
        ("02:30", t(2027, 10, 29, 12, 0), t(2027, 11, 1, 12, 0), vec!["2027-10-30T00:30", "2027-10-31T00:30", "2027-11-01T01:30"]),
        ("03:00", t(2027, 3, 26, 12, 0), t(2027, 3, 29, 12, 0), vec!["2027-03-27T02:00", "2027-03-28T01:00", "2027-03-29T01:00"]),
    ] {
        let f = Folder::new();
        let mut l = open(&f, sweden);
        arrange(&mut l, at, "day", from).unwrap();
        assert_eq!(times(&mut l, from, to), is, "{at}");
        assert_eq!(l.all()[0].clock.map(|c| format!("{:02}:{:02}", c.0, c.1)).unwrap(), at);
    }
    // An hour is an hour both nights.
    for from in [t(2027, 3, 27, 23, 10), t(2027, 10, 30, 23, 10)] {
        let f = Folder::new();
        let mut l = open(&f, sweden);
        arrange(&mut l, "", "hour", from).unwrap();
        let is: Vec<String> = (1..=5).map(|h| iso(from + f64::from(h) * HOUR).unwrap()[..16].to_string()).collect();
        assert_eq!(times(&mut l, from, from + 5.0 * HOUR), is);
    }
    // Where it is midnight that is not there.
    let f = Folder::new();
    let mut l = open(&f, odd);
    let from = t(2027, 3, 12, 12, 0);
    arrange(&mut l, "00:00", "day", from).unwrap();
    assert_eq!(times(&mut l, from, t(2027, 3, 15, 12, 0)), ["2027-03-13T05:00", "2027-03-14T05:00", "2027-03-15T04:00"]);
}

#[test]
fn the_31st_and_29_february() {
    for (at, every, to, is) in [
        ("2027-01-31 08:00", "month", t(2027, 6, 30, 12, 0), vec!["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31", "2027-06-30"]),
        ("2027-08-31 08:00", "6 months", t(2029, 3, 1, 0, 0), vec!["2027-08-31", "2028-02-29", "2028-08-31", "2029-02-28"]),
        ("2028-02-29 08:00", "year", t(2032, 3, 1, 0, 0), vec!["2028-02-29", "2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"]),
        ("2027-12-31 08:00", "2 weeks", t(2028, 2, 1, 0, 0), vec!["2027-12-31", "2028-01-14", "2028-01-28"]),
        ("2027-01-01 08:00", "weekday", t(2027, 1, 8, 12, 0), vec!["2027-01-01", "2027-01-04", "2027-01-05", "2027-01-06", "2027-01-07", "2027-01-08"]),
        ("2027-01-01 08:00", "3 weekdays", t(2027, 1, 20, 12, 0), vec!["2027-01-01", "2027-01-06", "2027-01-11", "2027-01-14", "2027-01-19"]),
    ] {
        let f = Folder::new();
        let mut l = open(&f, sweden);
        let now = t(2026, 12, 30, 13, 45);
        arrange(&mut l, at, every, now).unwrap();
        assert_eq!(times(&mut l, now, to).iter().map(|d| d[..10].to_string()).collect::<Vec<_>>(), is, "{at} {every}");
    }
}

#[test]
fn after_a_flight() {
    let now = t(2026, 12, 30, 13, 45);
    let f = Folder::new();
    let mut l = open(&f, sweden);
    for (at, every) in [("08:00", "day"), ("2027-01-02 09:00", ""), ("", "2 hours"), ("+24 hours", "")] { arrange(&mut l, at, every, now).unwrap(); }
    let nexts = |l: &Later| { let mut a = l.all(); a.sort_by(|a, b| a.id.cmp(&b.id)); a.iter().map(|a| iso(a.next).unwrap()[..16].to_string()).collect::<Vec<_>>() };
    assert_eq!(nexts(&l), ["2026-12-31T07:00", "2027-01-02T08:00", "2026-12-30T15:45", "2026-12-31T13:45"]);
    // Eight is eight where they are now. Two hours are two hours.
    assert_eq!(nexts(&open(&f, new_york)), ["2026-12-31T13:00", "2027-01-02T14:00", "2026-12-30T15:45", "2026-12-31T13:45"]);
    assert_eq!(nexts(&open(&f, tokyo)), ["2026-12-30T23:00", "2027-01-02T00:00", "2026-12-30T15:45", "2026-12-31T13:45"]);
    // Done at eight in Sweden, and it is not done again at eight in New York the same day.
    let mut l = open(&f, sweden);
    assert_eq!(l.due(t(2026, 12, 31, 7, 0)).unwrap().len(), 2);
    let mut l = open(&f, new_york);
    assert!(l.due(t(2026, 12, 31, 13, 30)).unwrap().iter().all(|d| d.what.every.as_deref() != Some("day")));
    assert_eq!(l.all().iter().find(|a| a.every.as_deref() == Some("day")).map(|a| iso(a.next).unwrap()[..16].to_string()).unwrap(), "2027-01-01T13:00");
}

#[test]
fn a_clock_that_was_wrong() {
    let now = t(2026, 12, 30, 13, 45);
    let f = Folder::new();
    let mut l = open(&f, sweden);
    arrange(&mut l, "08:00", "day", now).unwrap();
    arrange(&mut l, "", "30 minutes", now).unwrap();
    arrange(&mut l, "2027-03-01 09:00", "week", now).unwrap();
    // The battery on the board is empty: for a minute it is 2031.
    let d = l.due(t(2031, 5, 1, 12, 0)).unwrap();
    assert_eq!(d.len(), 3);
    // Set right, everything comes when it should.
    assert!(l.due(now + MIN).unwrap().is_empty());
    let next = |l: &Later, e: &str| l.all().iter().find(|a| a.every.as_deref() == Some(e)).map(|a| iso(a.next).unwrap()[..16].to_string()).unwrap();
    assert_eq!((next(&l, "day"), next(&l, "30 minutes"), next(&l, "week")), ("2026-12-31T07:00".into(), "2026-12-30T14:16".into(), "2027-03-01T08:00".into()));
    // Set back an hour by hand after it was done: not done again.
    let eight = t(2026, 12, 31, 7, 0);
    assert_eq!(l.due(eight).unwrap().len(), 2);
    for m in 0..60 { assert!(l.due(eight - HOUR + f64::from(m) * MIN + 1.0).unwrap().iter().all(|d| d.what.every.as_deref() != Some("day"))); }
    // "In ten minutes", said while the clock was wrong.
    let f = Folder::new();
    let mut l = open(&f, sweden);
    arrange(&mut l, "+10 minutes", "", t(2031, 5, 1, 12, 0)).unwrap();
    assert!(l.due(now).unwrap().is_empty());
    assert_eq!(l.next(), Some(now + 10.0 * MIN));
    assert_eq!(l.due(now + 10.0 * MIN).unwrap().len(), 1);
}

#[test]
fn a_computer_that_slept_a_week() {
    let now = t(2026, 12, 30, 13, 45);
    let f = Folder::new();
    let mut l = open(&f, sweden);
    for (at, every) in [("08:00", "day"), ("", "5 minutes"), ("+10 minutes", ""), ("2027-01-02 09:00", ""), ("8:00", "monday"), ("2028-01-01 08:00", "year")] { arrange(&mut l, at, every, now).unwrap(); }
    let woke = now + 7.0 * DAY + 2.0 * MIN;
    let due = l.due(woke).unwrap();
    let is: Vec<(String, String)> = due.iter().map(|d| (d.what.text.clone(), iso(d.was_for).unwrap()[..16].to_string())).collect();
    assert_eq!(is, [("+10 minutes", "2026-12-30T13:55"), ("2027-01-02 09:00", "2027-01-02T08:00"), ("8:00 monday", "2027-01-04T07:00"), ("08:00 day", "2027-01-06T07:00"), ("5 minutes", "2027-01-06T13:45")].map(|(a, b)| (a.to_string(), b.to_string())));
    assert!(l.due(woke).unwrap().is_empty() && l.due(woke + MIN).unwrap().is_empty());
    assert_eq!((l.next(), l.all().len()), (Some(now + 7.0 * DAY + 5.0 * MIN), 4));
}

#[test]
fn never_twice_and_never_lost() {
    let now = t(2026, 12, 30, 13, 45);
    let f = Folder::new();
    let mut l = open(&f, sweden);
    arrange(&mut l, "+10 minutes", "", now).unwrap();
    arrange(&mut l, "08:00", "day", now).unwrap();
    let due = l.due(now + 10.0 * MIN).unwrap();
    assert_eq!(due.len(), 1);
    // The program ends here, before it is done. The next one does not do it, and knows of it.
    let mut l = open(&f, sweden);
    assert!(l.due(now + 11.0 * MIN).unwrap().is_empty());
    assert_eq!(l.left(), due);
    l.over(&due[0]).unwrap();
    assert!(l.left().is_empty() && open(&f, sweden).left().is_empty());
    l.over(&due[0]).unwrap();
    // It could not be written down: nothing is given, and it is not asked for again at once.
    let draft = f.join(format!("later.json.{}.tmp", std::process::id()));
    std::fs::create_dir(&draft).unwrap();
    let eight = t(2026, 12, 31, 7, 0);
    assert!(l.due(eight).is_err() && l.left().is_empty());
    assert_eq!(l.next(), Some(eight + MIN));
    std::fs::remove_dir(&draft).unwrap();
    let due = l.due(eight + MIN).unwrap();
    assert_eq!((due.len(), due[0].was_for), (1, eight));
    // Of one that comes again and was never said to be over, both are known.
    l.due(eight + DAY).unwrap();
    assert_eq!(l.left().iter().map(|d| d.was_for).collect::<Vec<_>>(), [eight, eight + DAY]);
}

#[test]
fn taken_away_and_put_back() {
    let now = t(2026, 12, 30, 13, 45);
    let f = Folder::new();
    let mut l = open(&f, sweden);
    let a = l.arrange(&obj! { "at": "8:00", "every": "weekday", "ask": "read the mail" }, "läs min post", now).unwrap();
    // The very same is arranged once.
    assert_eq!(l.arrange(&obj! { "at": "08:00", "every": "weekday", "ask": "read the mail" }, "", now).unwrap().id, a.id);
    assert_eq!(l.take_away(&a.id).unwrap(), Some(a.clone()));
    assert!(l.take_away(&a.id).unwrap().is_none() && l.next().is_none());
    // Its number is not given to another.
    assert_ne!(arrange(&mut l, "9:00", "", now).unwrap().id, a.id);
    l.put_back_at(a.clone(), now).unwrap();
    l.put_back_at(a.clone(), now).unwrap();
    assert_eq!(l.all()[0], a);
    let mut other = open(&f, sweden);
    other.take_away(&a.id).unwrap();
    let mut other = open(&f, sweden);
    other.put_back_at(a.clone(), now).unwrap();
    assert_eq!(other.all()[0], a);
    let mut l = open(&f, sweden);
    for i in l.all().len()..50 { arrange(&mut l, &format!("{}:{:02}", i / 60 + 9, i % 60), "", now).unwrap(); }
    assert!(arrange(&mut l, "23:59", "", now).unwrap_err().contains("50"));
}

#[test]
fn as_0_17_wrote_it() {
    let f = Folder::new();
    f.put("later.json", r#"{ "Arranged": [
      { "Id": 3, "IsWork": true, "Text": "Läs min post", "First": "2026-11-02T08:00:00", "Next": "2026-12-31T08:00:00", "Every": "weekday", "Said": ["läs min post", "varje vardag"], "AskedFor": 7, "Of": null },
      { "Id": 4, "IsWork": false, "Text": "Te", "First": "2026-12-30T15:12:33.1234567", "Next": "2026-12-30T15:12:33.1234567", "Every": null, "Said": [] },
      { "Id": 5, "IsWork": false, "Text": "?", "First": "x", "Next": "2027-01-01T08:00:00", "Every": "blue moon" } ],
      "Untold": [ { "At": "2026-12-29T08:00:00", "Title": "Påminnelse", "Text": "Ring Bo", "Rest": 0, "IsBegun": false } ], "Extra": 1 }"#);
    let (l, tr) = Later::open(&f);
    assert!(tr.len() == 1 && tr[0].starts_with("1 of what"), "{tr:?}");
    let mut l = at_place(l, sweden);
    let all = l.all();
    assert_eq!((all.len(), all[0].text.as_str(), all[0].clock, all[1].clock, all[1].every.as_deref(), all[1].said.as_str()), (2, "Te", None, Some((8, 0)), Some("weekday"), "läs min post\nvarje vardag"));
    let left = l.left();
    assert_eq!((left.len(), left[0].what.text.as_str(), left[0].was_for), (1, "Påminnelse: Ring Bo", t(2026, 12, 29, 7, 0)));
    l.over(&left[0]).unwrap();
    assert!(l.left().is_empty());
    assert_eq!(l.due(t(2026, 12, 31, 7, 0)).unwrap().len(), 2);
    let j = f.json("later.json");
    assert_eq!((j.get("Extra").int(), j.at("Arranged.0.AskedFor").int(), j.at("Arranged.0.Next").text(), j.at("Arranged.1.Every").text(), j.get("Arranged").list().len()), (Some(1), Some(7), "2027-01-01T08:00:00", "blue moon", 2));
    let _: Vec<Due> = l.left();
}

#[test]
fn this_computers_own_clock() {
    let f = Folder::new();
    let (mut l, _) = Later::open(&f);
    let now = wf_base::time::now();
    let a = arrange(&mut l, "8:00", "day", now).unwrap();
    let c = wf_base::time::local(a.next).unwrap();
    assert!((c.hour, c.minute) == (8, 0) && a.next > now && a.next <= now + 26.0 * HOUR);
}
