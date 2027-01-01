use super::*;
use crate::{Back, Fact, Memory};

#[test]
fn told_and_forgotten() {
    let f = Folder::new();
    let (mut m, t) = Memory::open(&f);
    assert!(t.is_empty() && m.all().is_empty() && m.told().is_empty() && f.names().is_empty());
    let (a, old) = m.keep("Anna's address", " Storgatan 1,\n Lund ", "en").unwrap();
    assert_eq!((a.about.as_str(), a.text.as_str(), old), ("Anna's address", "Storgatan 1, Lund", None));
    m.keep("", "I like tea", "en").unwrap();
    // The same thing, called a little otherwise.
    let (b, old) = m.keep("annas ADDRESS!", "Kungsgatan 2, Lund", "en").unwrap();
    assert_eq!((old.clone(), m.all().len(), m.all()[1].clone()), (Some(a.clone()), 2, b.clone()));
    // Undone: the old one is there again, once, and where it was.
    assert!(m.take_away(&b).unwrap());
    assert_eq!(m.put_back(a.clone()).unwrap(), Back::Whole);
    assert_eq!(m.all()[0], a);
    assert_eq!(m.all().len(), 2);
    // The very same text again is one.
    assert!(m.keep("", "I like tea", "en").unwrap().1.is_some());
    assert_eq!(m.all().len(), 2);
    assert!(m.told().starts_with("- Anna's address: Storgatan 1, Lund (20"), "{}", m.told());
    // Whole words only, and all of them.
    for (w, n) in [("te", 0), ("a", 0), ("like te", 0), ("ann", 0), ("tea and", 0), ("like TEA!", 1)] { assert_eq!(m.forget(w, "en").unwrap().len(), n, "{w}"); }
    assert_eq!(Memory::open(&f).0.all(), std::slice::from_ref(&a));
    assert!(m.take_away(&a).unwrap() && !m.take_away(&a).unwrap() && m.all().is_empty());
    assert_eq!((m.put_back(a.clone()).unwrap(), m.put_back(a.clone()).unwrap()), (Back::Whole, Back::There));
    assert_eq!(m.all(), [a]);
}

#[test]
fn what_is_not_kept() {
    let f = Folder::new();
    let (mut m, _) = Memory::open(&f);
    for (about, text, why) in [("", "", "nothing"), ("a", " \n", "nothing"), ("a", &"å".repeat(201), "201 letters"), (&"å".repeat(61), "a", "61 letters"), ("password", "hunter2xY9!", "never written"), ("card", "4111 1111 1111 1111", "never written")] { let e = m.keep(about, text, "sv").unwrap_err(); assert!(e.contains(why), "{e}"); }
    assert!(!f.has("memory.json"));
    m.keep(&"å".repeat(60), &"å".repeat(200), "sv").unwrap();
    // The oldest makes room, and is given back.
    for i in 0..50 { m.keep(&format!("thing number{i}"), &format!("text number{i}"), "sv").unwrap(); }
    assert_eq!(m.all().len(), 50);
    let (new, old) = m.keep("one more", "of them", "sv").unwrap();
    assert_eq!((m.all().len(), old.clone().unwrap().about.as_str()), (50, "thing number0"));
    m.take_away(&new).unwrap();
    m.put_back(old.unwrap()).unwrap();
    assert_eq!((m.all().len(), m.all()[0].about.as_str()), (50, "thing number0"));
    let e = m.forget("thing", "sv").unwrap_err();
    assert!(e.contains("50 things") && e.contains("thing number7"), "{e}");
}

#[test]
fn as_0_17_and_a_newer_one_wrote_it() {
    let f = Folder::new();
    let all: Vec<Json> = (0..60).map(|i| wf_base::obj! { "Key": format!("key{i}"), "Value": format!("value{i}"), "UpdatedAtUtc": format!("2026-11-01T10:{i:02}:00.1234567+00:00"), "color": i }).collect();
    f.put("memory.json", wf_base::obj! { "SiteShortcuts": wf_base::obj! { "key3": "value3", "My blog": "https://example.com" }, "Facts": Json::List(all), "version": 9 }.pretty());
    let (mut m, t) = Memory::open(&f);
    // More than are kept here are not cut down: the shortcut that is no fact is the oldest.
    assert!(t.is_empty() && m.all().len() == 61 && m.all()[0] == Fact { about: "My blog".into(), text: "https://example.com".into(), at: 0.0 });
    let (new, old) = m.keep("KEY3", "new", "en").unwrap();
    let j = f.json("memory.json");
    assert_eq!((m.all().len(), j.get("version").int(), j.get("Facts").list().len(), j.at("Facts.4.color").int(), j.get("SiteShortcuts").entries().len()), (61, Some(9), 60, Some(5), 1));
    m.take_away(&new).unwrap();
    m.put_back(old.unwrap()).unwrap();
    let j = f.json("memory.json");
    assert_eq!((j.at("Facts.3.color").int(), j.at("SiteShortcuts.key3").text(), j.get("Facts").list().len()), (Some(3), "value3", 60));
    let gone = m.forget("my blog", "en").unwrap();
    assert!(!f.text("memory.json").contains("example.com"));
    m.put_back(gone[0].clone()).unwrap();
    assert_eq!(f.json("memory.json").at("SiteShortcuts.My blog").text(), "https://example.com");
}
