use super::*;
use crate::{Back, Reflexes};
use wf_base::{arr, obj};

fn open(f: &Folder) -> Reflexes { let (r, t) = Reflexes::open(f, &svs(&["sv", "en"])); assert!(t.is_empty(), "{t:?}"); r }
const OLD: &str = r#"{ "Name": "morgon-rapport", "description": "d", "scope": "global", "VoiceTriggers": [], "color": "blue",
  "parameters": [ { "name": "who", "description": "To whom?", "defaultValue": "Anna" }, { "name": "file name" } ],
  "steps": [ { "kind": "openOrFocusApp", "appOrTitle": "Outlook", "later": 7 }, { "Kind": "TypeText", "text": "Hej {{who}}, {{file name}}" } ],
  "createdAtUtc": "2026-11-01T10:00:00+00:00" }"#;

#[test]
fn a_routine_of_0_17() {
    let f = Folder::new();
    f.put("macros\\morgon-rapport.json", OLD);
    f.put("macros\\two.json", r#"{"voiceTriggers":["kaffe","Dags för {{who}}"],"parameters":[{"name":"who","defaultValue":"te"}],"steps":[{"kind":"openUrl","url":"https://example.com/{{WHO}}"}]}"#);
    f.put("macros\\empty.json", r#"{"voiceTriggers":["x"],"steps":[]}"#);
    let mut r = open(&f);
    let all = r.all();
    assert_eq!(all.len(), 2);
    let a = all.iter().find(|a| a.id == "morgon-rapport").unwrap();
    assert_eq!((a.words.clone(), a.is_saved, a.on_trial, a.language.clone(), a.gaps.len(), a.made), (svs(&["morgon rapport"]), true, false, None, 0, 1793527200000.0));
    assert_eq!(a.script, "const who = \"Anna\";\nconst file_name = ask(\"file name\");\nopen(\"Outlook\");\ntype(\"Hej \" + who + \", \" + file_name);");
    for said in ["Morgonrapport", "kör morgon rapport", "run morgonrapport!", "öppna MORGONRAPPORT", "Kan du köra morgon rapport"] { assert_eq!(r.fits(said).is_some(), !said.contains("köra"), "{said}"); }
    // A gap in some of its words, and what it is when they leave it out.
    let f2 = r.fits("dags för kakor").unwrap();
    assert_eq!((f2.with, f2.reflex.script.as_str()), (vec![("who".to_string(), "kakor".to_string())], "open(\"https://example.com/\" + who);"));
    assert_eq!(r.fits("Kaffe").unwrap().with, [("who".to_string(), "te".to_string())]);
    // It runs, and 0.17 can still run it; nothing in it is lost.
    r.went("morgon-rapport", false, true).unwrap();
    let j = f.json("macros\\morgon-rapport.json");
    assert_eq!((j.at("steps.0.later").int(), j.get("color").text(), j.get("failedInARow").int(), j.has("script")), (Some(7), "blue", Some(1), false));
    assert_eq!(open(&f).all().len(), 2);
    // Saved anew by the same name, and undone.
    let (new, old) = r.save("Morgonrapport", "sv", "open(\"Teams\")").unwrap();
    assert_eq!((new.id.as_str(), old.as_ref().unwrap().id.as_str(), r.all().len()), ("morgon-rapport", "morgon-rapport", 2));
    assert!(!f.json("macros\\morgon-rapport.json").has("steps"));
    assert_eq!(r.fits("kör morgon rapport").unwrap().reflex.script, "open(\"Teams\")");
    r.remove(&new.id).unwrap();
    assert_eq!(r.put_back(old.unwrap()).unwrap(), Back::Whole);
    assert_eq!(f.json("macros\\morgon-rapport.json").at("steps.0.later").int(), Some(7));
    assert!(open(&f).fits("morgonrapport").unwrap().reflex.script.contains("Outlook"));
}

#[test]
fn a_step_nobody_knows_does_nothing_by_half() {
    let f = Folder::new();
    f.put("macros\\new.json", r#"{"steps":[{"kind":"openOrFocusApp","appOrTitle":"Paint"},{"kind":"teleport"}]}"#);
    f.put("macros\\cut.json", &OLD[..200]);
    f.put("macros\\fine.json", r#"{"steps":[{"kind":"keyCombo","keys":"ctrl+s"}]}"#);
    let (r, t) = Reflexes::open(&f, &svs(&["sv"]));
    assert!(t.len() == 2 && t.iter().any(|t| t.contains("teleport")) && t.iter().any(|t| t.contains("cut.json.unreadable")), "{t:?}");
    assert_eq!(r.all().len(), 2);
    let s = r.fits("new").unwrap().reflex.script;
    assert!(s.starts_with("throw new Error(") && wf_lang::parse(&s).is_ok() && f.text("macros\\cut.json.unreadable").len() == OLD[..200].len(), "{s}");
}

#[test]
fn learned_proven_and_gone() {
    let f = Folder::new();
    let mut r = open(&f);
    let learn = |r: &mut Reflexes, w: &str, s: &str| r.learn(w, "en", s, &may);
    let a = learn(&mut r, "Open {app}", "app => open(app)").unwrap();
    assert_eq!((a.id.as_str(), a.words[0].as_str(), a.on_trial, a.gaps[0].as_str()), ("open-app", "Open {app}", true, "app"));
    // On trial it is offered, and says so.
    assert!(r.fits("open Paint").unwrap().reflex.on_trial);
    // Another takes its place, and the same again proves it.
    let b = learn(&mut r, "please open {x}", "x => { open(x); }").unwrap();
    assert_eq!((b.id.as_str(), b.on_trial, b.words[0].as_str(), r.all().len()), ("open-app", true, "please open {x}", 1));
    assert!(!learn(&mut r, "open {x}", "x => {  open(x); }").unwrap().on_trial);
    assert!(learn(&mut r, "open {x}", "x => click(x)").unwrap_err().contains("proven"));
    assert_eq!(open(&f).all(), r.all());
    // Once wrong is not gone, twice is, and well in between counts anew.
    for (well, left) in [(false, 1), (true, 1), (false, 1), (false, 0)] { r.went("open-app", well, false).unwrap(); assert_eq!((r.all().len(), open(&f).all().len()), (left, left)); }
    // Taken back by the person: at once.
    let c = learn(&mut r, "play the news", "() => open(\"News\")").unwrap();
    r.went(&c.id, true, false).unwrap();
    assert!(!r.all()[0].on_trial);
    r.went(&c.id, true, true).unwrap();
    assert!(r.all().is_empty() && !f.has("macros\\play-the-news.json"));
    r.went("nothing", true, true).unwrap();
    // What the person saved stays whatever happens, and is not learned over.
    r.save("news", "en", "open(\"News\")").unwrap();
    for _ in 0..5 { r.went("news", false, true).unwrap(); }
    assert_eq!((r.all()[0].failed_in_a_row, open(&f).all()[0].failed_in_a_row), (5, 5));
    assert!(learn(&mut r, "news", "() => open(\"Other\")").unwrap_err().contains("saved something"));
    let gone = r.remove("news").unwrap().unwrap();
    assert!(r.remove("news").unwrap().is_none() && r.fits("news").is_none());
    r.put_back(gone.clone()).unwrap();
    assert_eq!(open(&f).all(), [gone]);
}

#[test]
fn saved_by_the_person() {
    let f = Folder::new();
    let mut r = open(&f);
    r.learn("skicka {what}", "sv", "x => type(x)", &may).unwrap();
    let (a, old) = r.save("Skicka {file name}", "sv", "run(\"send\", file_name)").unwrap();
    assert_eq!((a.gaps.clone(), old.map(|o| o.is_saved), r.all().len(), a.is_saved, a.on_trial), (svs(&["file_name"]), Some(false), 1, true, false));
    assert_eq!(r.fits("skicka Rapport 2026.xlsx").unwrap().with, [("file_name".to_string(), "Rapport 2026.xlsx".to_string())]);
    for (n, s, why) in [("", "open(1)", "name"), ("{x}", "open(x)", "fit too much"), ("wash {x} {y}", "open(x, y)", "between two gaps"), ("wash {x}", "open(1)", "does not use x"), ("go", "open(", "cannot be read"), ("go", " ", "nothing to do"), ("go {x", "open(x)", "a gap is written"), ("mail", "type(\"4111 1111 1111 1111\")", "never written")] { let e = r.save(n, "sv", s).unwrap_err(); assert!(e.contains(why), "{n}: {e}"); }
    // Names Windows keeps for itself, signs, and two that would be the same file.
    for n in ["CON", "nul", "a/b\\c: d?", "a b c d", "...x", "日本語の報告", "å".repeat(110).as_str()] { r.save(n, "sv", &format!("open({:?})", n)).unwrap(); }
    let again = open(&f);
    assert_eq!(again.all().len(), r.all().len());
    for n in ["con", "NUL", "日本語の報告", "...x"] { assert!(again.fits(n).is_some(), "{n}"); }
}

#[test]
fn one_of_its_names_is_taken() {
    let f = Folder::new();
    f.put("macros/open-work.json", obj! { "name": "open-work", "voiceTriggers": wf_base::arr!["open work", "begin the day"], "steps": wf_base::arr![obj! { "kind": "openOrFocusApp", "appOrTitle": "Outlook" }], "createdAtUtc": "2026-01-01T00:00:00Z", "color": "red" }.pretty());
    let before = f.text("macros/open-work.json");
    let mut r = open(&f);
    let (new, old) = r.save("open work", "en", "open('Notepad')").unwrap();
    // The other name still does what it did, also after the program was started again.
    for r in [&r, &open(&f)] {
        assert_eq!(r.fits("open work").unwrap().reflex.script, "open('Notepad')");
        assert_eq!(r.fits("begin the day").unwrap().reflex.script, old.as_ref().unwrap().script);
    }
    assert_ne!(new.id, old.as_ref().unwrap().id);
    assert_eq!(f.json("macros/open-work.json").get("color").text(), "red");
    r.remove(&new.id).unwrap();
    assert_eq!(r.put_back(old.clone().unwrap()).unwrap(), Back::Whole);
    assert_eq!((r.all(), Json::parse(&f.text("macros/open-work.json")), r.fits("open work").unwrap().reflex.script), (vec![old.clone().unwrap()], Json::parse(&before), old.unwrap().script));
    // Two that have the name: nobody guesses which of them is to go.
    f.put("macros/b.json", before);
    let mut r = open(&f);
    assert!(r.save("open work", "en", "open('Notepad')").unwrap_err().contains("two have that name") && r.all().len() == 2);
}

#[test]
fn two_hundred_are_learned_and_no_more() {
    let f = Folder::new();
    let mut r = open(&f);
    for i in 0..200 { r.learn(&format!("wash number{i}"), "en", "() => key(\"a\")", &may).unwrap(); }
    r.save("mine", "en", "key(\"b\")").unwrap();
    r.went("wash-number0", true, false).unwrap();
    r.learn("wash another", "en", "() => key(\"a\")", &may).unwrap();
    let all = r.all();
    assert!(all.len() == 201 && all.iter().any(|a| a.id == "wash-number0") && !all.iter().any(|a| a.id == "wash-number1"));
    for a in &all { r.went(&a.id, true, false).unwrap(); }
    assert!(r.learn("wash the last", "en", "() => key(\"a\")", &may).unwrap_err().contains("200"));
    assert_eq!(open(&f).all().len(), 201);
}

#[test]
fn counting_is_not_written_each_time() {
    let f = Folder::new();
    let mut r = open(&f);
    let a = r.learn("play the news", "en", "() => open(\"News\")", &may).unwrap();
    r.went(&a.id, true, false).unwrap();
    let was = f.text("macros\\play-the-news.json");
    for _ in 0..10 { r.went(&a.id, true, false).unwrap(); }
    assert_eq!((f.text("macros\\play-the-news.json"), r.all()[0].went_well), (was, 11));
    // The file 0.17 finds has no steps, and it leaves such a file alone.
    let j = f.json("macros\\play-the-news.json");
    assert!(!j.has("steps") && j.get("voiceTriggers") == &arr!["play the news"] && j.get("saved") == &Json::Bool(false));
    let _ = obj! {};
}
