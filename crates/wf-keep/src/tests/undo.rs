//! What "undo" may never do: take away what is newer, or say that it did what it did not.
use super::*;
use crate::later::{Later, at_place};
use crate::{Activity, Back, Entry, Memory, Reflexes, Went};
use wf_base::obj;

fn memory(f: &Folder) -> Memory { let (m, t) = Memory::open(f); assert!(t.is_empty(), "{t:?}"); m }
fn reflexes(f: &Folder) -> Reflexes { let (r, t) = Reflexes::open(f, &svs(&["sv", "en"])); assert!(t.is_empty(), "{t:?}"); r }
fn texts(m: &Memory) -> Vec<String> { m.all().into_iter().map(|f| f.text).collect() }
fn greenwich(_: f64) -> f64 { 0.0 }
fn at(d: i32, h: i32, m: i32) -> f64 { wf_base::time::from_utc(2027.0, 3.0, d.into(), h.into(), m.into(), 0.0, 0.0) }

#[test]
fn a_newer_fact_stays() {
    let f = Folder::new();
    let mut m = memory(&f);
    m.keep("Coffee", "oat milk", "en").unwrap();
    let gone = m.forget("coffee", "en").unwrap();
    let (new, old) = m.keep("coffee", "black", "en").unwrap();
    assert!(old.is_none());
    assert_eq!(m.put_back(gone[0].clone()).unwrap(), Back::Beside("Coffee (earlier)".into()));
    assert!(m.all().contains(&new), "the newer is gone: {:?}", m.all());
    assert!(texts(&m).contains(&"oat milk".to_string()), "the older is nowhere: {:?}", m.all());
    // Each about something of its own: two lines about the same would say one thing and the other to the assistant.
    assert_eq!(m.told().matches("- coffee: ").count() + m.told().matches("- Coffee: ").count(), 1, "{}", m.told());
    assert!(m.told().contains("(earlier)"), "{}", m.told());
    // Twice is once.
    let all = m.all();
    assert_eq!(m.put_back(gone[0].clone()).unwrap(), Back::There);
    assert_eq!((m.all(), memory(&f).all()), (all.clone(), all));
    // What is said about it next takes the place of the newer.
    m.keep("coffee", "none at all", "en").unwrap();
    assert_eq!(texts(&m), ["oat milk", "none at all"]);
}

#[test]
fn undo_twice_of_what_was_kept_twice() {
    // Kept, kept anew, and kept once more; the first change is undone when the last already stands.
    let f = Folder::new();
    let mut m = memory(&f);
    let (a, _) = m.keep("city", "Lund", "en").unwrap();
    let (b, old) = m.keep("city", "Malmö", "en").unwrap();
    assert_eq!(old, Some(a.clone()));
    let (c, _) = m.keep("city", "Ystad", "en").unwrap();
    assert!(!m.take_away(&b).unwrap());
    m.put_back(a).unwrap();
    assert!(m.all().contains(&c), "{:?}", m.all());
    // The same said again by hand is not there twice.
    let f = Folder::new();
    let mut m = memory(&f);
    m.keep("", "I like tea", "en").unwrap();
    let gone = m.forget("like tea", "en").unwrap();
    m.keep("", "I like tea", "en").unwrap();
    m.put_back(gone[0].clone()).unwrap();
    assert_eq!(texts(&m), ["I like tea"]);
}

#[test]
fn a_newer_routine_stays_and_works() {
    let f = Folder::new();
    let mut r = reflexes(&f);
    r.save("morning", "en", "open('Outlook')").unwrap();
    let gone = r.remove("morning").unwrap().unwrap();
    r.save("Morning", "en", "open('Teams')").unwrap();
    assert_eq!(r.put_back(gone.clone()).unwrap(), Back::Beside("morning (earlier)".into()));
    for r in [&r, &reflexes(&f)] {
        assert_eq!(r.fits("morning").map(|f| f.reflex.script).as_deref(), Some("open('Teams')"), "the newer one does not run");
        assert_eq!(r.fits("morning (earlier)").map(|f| f.reflex.script).as_deref(), Some("open('Outlook')"), "{:?}", r.all());
        assert_eq!(r.fits("Morning, earlier!").map(|f| f.reflex.script).as_deref(), Some("open('Outlook')"));
    }
    let all = r.all();
    assert_eq!(r.put_back(gone).unwrap(), Back::There);
    assert_eq!((r.all(), reflexes(&f).all()), (all.clone(), all));
}

#[test]
fn a_routine_that_was_saved_over_stays_when_its_undo_comes_late() {
    let f = Folder::new();
    let mut r = reflexes(&f);
    r.save("news {x}", "en", "open(x)").unwrap();
    let (_, old) = r.save("news {y}", "en", "open('News', y)").unwrap();
    // Nobody took the new one away first.
    r.put_back(old.unwrap()).unwrap();
    assert_eq!(r.fits("news paper").unwrap().reflex.script, "open('News', y)");
    assert_eq!(r.fits("earlier news paper").map(|f| (f.reflex.script, f.with)), Some(("open(x)".into(), vec![("x".to_string(), "paper".to_string())])));
    assert_eq!(reflexes(&f).all().len(), 2);
}

#[test]
fn what_0_17_called_by_its_file_keeps_its_words() {
    let f = Folder::new();
    f.put("macros/morgon-rapport.json", r#"{ "Name": "morgon-rapport", "VoiceTriggers": [], "color": "blue", "steps": [ { "kind": "openOrFocusApp", "appOrTitle": "Outlook" } ], "createdAtUtc": "2026-11-01T10:00:00+00:00" }"#);
    let mut r = reflexes(&f);
    let gone = r.remove("morgon-rapport").unwrap().unwrap();
    r.save("morgon rapport", "sv", "open('Teams')").unwrap();
    r.put_back(gone).unwrap();
    let r = reflexes(&f);
    assert_eq!(r.fits("morgonrapport").unwrap().reflex.script, "open('Teams')");
    let old = r.fits("morgon rapport (earlier)").expect("the old one has lost its words").reflex;
    assert!(old.script.contains("Outlook") && f.json(&format!("macros/{}.json", old.id)).get("color").text() == "blue");
}

#[test]
fn the_same_again_is_not_taken_away_by_undo() {
    let f = Folder::new();
    let mut l = at_place(Later::open(&f).0, greenwich);
    let what = obj! { "at": "08:00", "every": "day", "ask": "read the mail" };
    let first = l.arrange(&what, "", at(1, 12, 0)).unwrap();
    // A month later they say it again, and take back what they said.
    let again = l.arrange(&what, "", at(1, 12, 5)).unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!((first.made, again.made), (at(1, 12, 0), at(1, 12, 0)), "nobody can tell that it was there before");
}

#[test]
fn what_was_away_while_its_time_came() {
    let f = Folder::new();
    let mut l = at_place(Later::open(&f).0, greenwich);
    let (daily, hourly, once) = (l.arrange(&obj! { "at": "08:00", "every": "day", "ask": "read the mail" }, "", at(1, 12, 0)).unwrap(), l.arrange(&obj! { "every": "2 hours", "ask": "look" }, "", at(1, 12, 0)).unwrap(), l.arrange(&obj! { "at": "15:00", "text": "call Bo" }, "", at(1, 12, 0)).unwrap());
    for id in [&daily.id, &hourly.id, &once.id] { l.take_away(id).unwrap(); }
    // Three days later at noon it is back: nothing of what repeats is done now, for then it was not arranged.
    let now = at(4, 12, 30);
    for a in [daily, hourly, once] { l.put_back_at(a, now).unwrap(); }
    let due: Vec<String> = l.due(now).unwrap().into_iter().map(|d| d.what.text).collect();
    assert_eq!(due, ["call Bo"], "what was missed while it was away is done now");
    assert_eq!(l.all().iter().map(|a| a.next).collect::<Vec<_>>(), [at(4, 14, 0), at(5, 8, 0)]);
}

#[test]
fn arranged_anew_while_it_was_away() {
    let f = Folder::new();
    let mut l = at_place(Later::open(&f).0, greenwich);
    let what = obj! { "at": "08:00", "every": "day", "text": "stand up" };
    let a = l.arrange(&what, "", at(1, 12, 0)).unwrap();
    l.take_away(&a.id).unwrap();
    l.arrange(&what, "", at(1, 12, 1)).unwrap();
    assert_eq!(l.put_back_at(a, at(1, 12, 2)).unwrap(), Back::There);
    assert_eq!(l.all().len(), 1, "it would be said twice: {:?}", l.all());
}

#[test]
fn nothing_was_kept_after_all() {
    let f = Folder::new();
    let (mut a, _) = Activity::open(&f);
    a.add(Entry { said: "ver".into(), request: "r1".into(), kept: Some("dead".into()), went: Went::Well, ..Entry::default() }).unwrap();
    a.add(Entry { said: "write".into(), request: "r2".into(), ..Entry::default() }).unwrap();
    a.set_kept("r2", "alive").unwrap();
    a.not_kept("r1").unwrap();
    let all = a.last(9);
    assert_eq!(all.iter().map(|e| e.kept.as_deref()).collect::<Vec<_>>(), [Some("alive"), None]);
}

#[test]
fn one_name_of_several_is_taken_by_now() {
    let f = Folder::new();
    f.put("macros/work.json", obj! { "name": "work", "voiceTriggers": wf_base::arr!["open work", "begin the day"], "steps": wf_base::arr![obj! { "kind": "openOrFocusApp", "appOrTitle": "Outlook" }], "createdAtUtc": "2026-01-01T00:00:00Z" }.pretty());
    let mut r = reflexes(&f);
    let (new, old) = r.save("open work", "en", "open('Notepad')").unwrap();
    // The one they undo has been saved over once more since.
    let (newer, _) = r.save("open work", "en", "open('Paint')").unwrap();
    assert_eq!(new.id, newer.id);
    assert_eq!(r.put_back(old.unwrap()).unwrap(), Back::Beside("open work (earlier)".into()));
    let r = reflexes(&f);
    assert_eq!((r.all().len(), r.fits("open work").unwrap().reflex.script.as_str()), (2, "open('Paint')"));
    for said in ["begin the day", "open work, earlier"] { assert!(r.fits(said).unwrap().reflex.script.contains("Outlook"), "{said}"); }
}

#[test]
fn what_was_only_learned_makes_way_for_what_they_saved() {
    let f = Folder::new();
    let mut r = reflexes(&f);
    r.save("play the news", "en", "open('Radio')").unwrap();
    let gone = r.remove("play-the-news").unwrap().unwrap();
    r.learn("play the news", "en", "() => open('News')", &may).unwrap();
    assert_eq!(r.put_back(gone).unwrap(), Back::Whole);
    assert_eq!((r.fits("play the news").unwrap().reflex.script.as_str(), r.all().len()), ("open('Radio')", 1));
    // The other way about: what was learned never takes a name from what they saved.
    let f = Folder::new();
    let mut r = reflexes(&f);
    r.learn("play the news", "en", "() => open('News')", &may).unwrap();
    let (_, old) = r.save("play the news", "en", "open('Radio')").unwrap();
    assert!(matches!(r.put_back(old.unwrap()).unwrap(), Back::Beside(_)));
    assert_eq!(r.fits("play the news").unwrap().reflex.script, "open('Radio')");
}

#[test]
fn the_folder_is_gone_or_shut() {
    let f = Folder::new();
    let (mut m, mut r) = (memory(&f), reflexes(&f));
    let (a, _) = m.keep("coffee", "oat milk", "en").unwrap();
    m.take_away(&a).unwrap();
    r.save("news", "en", "open('News')").unwrap();
    let gone = r.remove("news").unwrap().unwrap();
    // Something stands where the file is written first: nothing is said to be back, and it can be tried again.
    let drafts = [f.join(format!("memory.json.{}.tmp", std::process::id())), f.join(format!("macros/news.json.{}.tmp", std::process::id()))];
    for d in &drafts { std::fs::create_dir_all(d).unwrap(); }
    assert!(m.put_back(a.clone()).is_err() && m.all().is_empty());
    assert!(r.put_back(gone.clone()).is_err() && r.all().is_empty());
    for d in &drafts { std::fs::remove_dir(d).unwrap(); }
    // The folder itself is gone: it is made again.
    std::fs::remove_dir_all(&f.0).unwrap();
    assert_eq!((m.put_back(a.clone()).unwrap(), r.put_back(gone.clone()).unwrap()), (Back::Whole, Back::Whole));
    assert_eq!((memory(&f).all(), reflexes(&f).all()), (vec![a], vec![gone]));
}

#[test]
fn long_names_and_many_of_them() {
    let f = Folder::new();
    let mut m = memory(&f);
    let about = "å".repeat(60);
    let mut old = Vec::new();
    for i in 0..5 { let (a, _) = m.keep(&about, &format!("text {i}"), "sv").unwrap(); m.take_away(&a).unwrap(); old.push(a); }
    m.keep(&about, "the last", "sv").unwrap();
    let mut names = std::collections::HashSet::new();
    for a in old { let Back::Beside(n) = m.put_back(a).unwrap() else { panic!() }; assert!(n.chars().count() <= 60 && names.insert(n)); }
    assert_eq!((names.len(), m.all().len()), (5, 6));
}
