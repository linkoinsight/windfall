//! Written by somebody who wants "undo" to lose something, or to say what is not true: every case is told by its name, and all that fail are told at once.
use std::path::{Path, PathBuf};
use wf_base::json::Json;
use wf_base::{files, obj, time};
use wf_keep::{Activity, Arranged, Back, Entry, Fact, Later, Memory, Reflex, Reflexes, Went};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Folder {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("wf-keep-second-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(p.join("macros")).unwrap();
        Folder(p)
    }
    fn put(&self, name: &str, text: &str) { std::fs::write(self.0.join(name), text).unwrap(); }
    fn json(&self, name: &str) -> Json { files::read_json(&self.0.join(name)).unwrap().unwrap_or(Json::Null) }
}
impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
/// What was tried and what did not hold.
#[derive(Default)]
struct Tried { all: u32, bad: Vec<String> }
impl Tried {
    fn is(&mut self, name: &str, ok: bool, what: impl std::fmt::Debug) { self.all += 1; if !ok { self.bad.push(format!("{name}: {what:?}")); } }
    fn end(self, of: &str) { eprintln!("{of}: {} tried, {} did not hold", self.all, self.bad.len()); assert!(self.bad.is_empty(), "\n{}", self.bad.join("\n")); }
}
fn memory(f: &Folder) -> Memory { Memory::open(&f.0).0 }
fn told(m: &Memory) -> Vec<(String, String)> { m.all().into_iter().map(|f| (f.about, f.text)).collect() }
fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> { all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }
fn wait() { std::thread::sleep(std::time::Duration::from_millis(3)); }
/// The same length, and the time it had: as a program that keeps times writes it.
fn write_unseen(p: &Path, text: &str) { let at = std::fs::metadata(p).unwrap().modified().unwrap(); std::fs::write(p, text).unwrap(); std::fs::File::options().write(true).open(p).unwrap().set_modified(at).unwrap(); }

#[test]
fn facts() {
    let mut t = Tried::default();
    // What is newer stays, whatever way it is written.
    for (name, newer) in [("the very same", "coffee"), ("other capitals", "Coffee"), ("signs", "coffee!"), ("spaces", " coffee ")] {
        let f = Folder::new();
        let mut m = memory(&f);
        m.keep("coffee", "oat milk", "en").unwrap();
        let old = m.forget("coffee", "en").unwrap().remove(0);
        m.keep(newer, "black", "en").unwrap();
        let b = m.put_back(old.clone());
        t.is(&format!("newer about {name} stays"), told(&m).contains(&(newer.trim().to_string(), "black".into())) && m.all().len() == 2, (&b, told(&m)));
        t.is(&format!("the old one {name} has a name of its own"), matches!(&b, Ok(Back::Beside(n)) if n.contains("(earlier)")), &b);
        let again = m.put_back(old);
        t.is(&format!("twice, {name}"), again == Ok(Back::There) && m.all().len() == 2, (again, told(&m)));
        t.is(&format!("on the disk too, {name}"), told(&memory(&f)) == told(&m), told(&memory(&f)));
    }
    // Things that are called nearly the same and are not.
    for (a, b) in [("C++ course", "C# course"), ("C", "C++"), ("☕", "🍵"), ("F#", "F"), ("key C", "key C#")] {
        let f = Folder::new();
        let mut m = memory(&f);
        m.keep(a, "Tuesday", "en").unwrap();
        let r = m.keep(b, "Monday", "en").unwrap();
        t.is(&format!("{a} is not {b}"), r.1.is_none() && m.all().len() == 2, (r, told(&m)));
    }
    // The same signs only.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("☕", "oat milk", "en").unwrap(); let old = m.all().remove(0); m.take_away(&old).unwrap(); m.keep("☕", "black", "en").unwrap(); let b = m.put_back(old); t.is("two about one sign", m.all().iter().filter(|x| x.about == "☕").count() == 1 && m.all().len() == 2, (b, told(&m))); }
    // Undo of a change: the new goes, the old is as it was, with what only another version knows.
    { let f = Folder::new(); f.put("memory.json", r#"{"siteShortcuts":{"bank":"https://bank.example"},"facts":[{"key":"Office","value":"Stora gatan, Lund","updatedAtUtc":"2026-01-02T03:04:05Z","starred":true}],"later":{"x":1}}"#); let was = f.json("memory.json");
      let mut m = memory(&f); let (new, old) = m.keep("office", "Lund", "en").unwrap();
      t.is("undo of a change takes only the new", m.take_away(&new) == Ok(true), told(&m));
      let b = m.put_back(old.unwrap()); t.is("undo of a change", b == Ok(Back::Whole) && f.json("memory.json") == was, f.json("memory.json")); }
    { let f = Folder::new(); let mut m = memory(&f); m.keep("Office", "Stora Södergatan, Lund", "sv").unwrap(); let (new, _) = m.keep("City", "Lund", "sv").unwrap(); m.take_away(&new).unwrap(); t.is("one that holds the same word stays", told(&m) == pairs(&[("Office", "Stora Södergatan, Lund")]), told(&m)); }
    { let f = Folder::new(); f.put("memory.json", r#"{"siteShortcuts":{"bank":"https://bank.example","news":"https://news.example"},"facts":[]}"#); let was = f.json("memory.json"); let mut m = memory(&f); let all = m.forget("bank", "en").unwrap(); let b = m.put_back(all[0].clone());
      t.is("a site of 0.17", b == Ok(Back::Whole) && told(&m) == { let mut a = pairs(&[("news", "https://news.example"), ("bank", "https://bank.example")]); let mut b = told(&m); a.sort(); b.sort(); if a == b { told(&m) } else { a } }, (was, f.json("memory.json")));
      m.forget("bank", "en").unwrap(); m.keep("bank", "https://other.example", "en").unwrap(); let b = m.put_back(all[0].clone()); t.is("a site and a newer one", matches!(b, Ok(Back::Beside(_))) && told(&m).contains(&("bank".into(), "https://other.example".into())) && m.all().len() == 3, (b, told(&m))); }
    // They changed it themselves after us: that stays, and is no third one either way.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("coffee", "oat milk", "en").unwrap(); wait(); let (new, old) = m.keep("coffee", "black", "en").unwrap(); wait(); m.keep("coffee", "none at all", "en").unwrap();
      t.is("what we kept is gone already", m.take_away(&new) == Ok(false), told(&m)); let b = m.put_back(old.unwrap()); t.is("theirs after ours", told(&m).contains(&("coffee".into(), "none at all".into())), (b, told(&m))); }
    // Another program or an older Windfall wrote in it meanwhile, and nothing of the file's looks says so.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("coffee", "oat milk", "en").unwrap(); let p = f.0.join("memory.json"); let text = std::fs::read_to_string(&p).unwrap(); write_unseen(&p, &text.replace("oat milk", "no milk!")); m.keep("tea", "green", "en").unwrap(); t.is("written by somebody else at the same time", told(&m).contains(&("coffee".into(), "no milk!".into())) && m.all().len() == 2, told(&m)); }
    { let f = Folder::new(); let mut m = memory(&f); m.keep("coffee", "oat milk", "en").unwrap(); let old = m.forget("coffee", "en").unwrap().remove(0); let mut j = f.json("memory.json"); j.set("facts", Json::List(vec![obj! { "key": "coffee", "value": "by hand", "updatedAtUtc": "2027-01-01T00:00:00Z" }])); files::write_json(&f.0.join("memory.json"), &j).unwrap(); let b = m.put_back(old); t.is("written by hand in between", told(&m).contains(&("coffee".into(), "by hand".into())) && matches!(b, Ok(Back::Beside(_))), (b, told(&m))); }
    // After another start nobody has the old one in hand but the one who asks.
    { let f = Folder::new(); let old = { let mut m = memory(&f); m.keep("dentist", "Tuesday at ten", "en").unwrap(); m.forget("dentist", "en").unwrap().remove(0) }; let mut m = memory(&f); let b = m.put_back(old.clone()); t.is("after another start", b == Ok(Back::Whole) && m.all() == [old.clone()], (&b, m.all())); let b = memory(&f).put_back(old); t.is("after another start, twice", b == Ok(Back::There), b); }
    // Several at once, in the order they had.
    { let f = Folder::new(); let mut m = memory(&f); for n in 0..5 { m.keep(&format!("tool {n}"), &format!("shelf {n}"), "en").unwrap(); wait(); } let was = m.all(); let gone = m.forget("tool", "en").unwrap(); for g in gone.into_iter().rev() { let b = m.put_back(g); t.is("one of five", b == Ok(Back::Whole), b); } t.is("five in their order", m.all() == was, told(&m)); }
    { let f = Folder::new(); let mut m = memory(&f); for n in 0..50 { m.keep(&format!("thing {n}"), &format!("place {n}"), "en").unwrap(); wait(); } let was = m.all(); let (new, old) = m.keep("one more", "here", "en").unwrap(); m.take_away(&new).unwrap(); let b = m.put_back(old.unwrap()); t.is("the oldest that made room", b == Ok(Back::Whole) && m.all() == was, (b, m.all().len())); }
    // Names as long as they may be.
    { let f = Folder::new(); let mut m = memory(&f); let long = "x".repeat(60); m.keep(&long, "one", "en").unwrap(); let a = m.all().remove(0); m.take_away(&a).unwrap(); m.keep(&long, "two", "en").unwrap(); let b = m.all().remove(0); m.put_back(a).unwrap(); m.take_away(&b).unwrap(); m.keep(&long, "three", "en").unwrap(); let r = m.put_back(b); t.is("three of a name of sixty letters", m.all().len() == 3 && { let mut n: Vec<String> = m.all().into_iter().map(|f| f.about).collect(); n.sort(); n.dedup(); n.len() == 3 } && m.all().iter().all(|f| f.about.chars().count() <= 60), (r, told(&m))); }
    // Nobody may write there now: nothing is said to be back, and it can be tried again.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("coffee", "oat milk", "en").unwrap(); let old = m.forget("coffee", "en").unwrap().remove(0); let p = f.0.join("memory.json"); { use std::os::windows::fs::OpenOptionsExt; let _held = std::fs::File::options().read(true).share_mode(0).open(&p).unwrap(); let b = m.put_back(old.clone()); t.is("held by somebody", b.is_err() && m.all().is_empty(), b); } let b = m.put_back(old); t.is("held, and tried again", b == Ok(Back::Whole) && m.all().len() == 1, b); }
    // What the assistant is told never says one thing and the other about the same.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("coffee", "oat milk", "en").unwrap(); let old = m.forget("coffee", "en").unwrap().remove(0); m.keep("coffee", "black", "en").unwrap(); m.put_back(old).unwrap(); let s = m.told(); t.is("told once about one thing", s.lines().filter(|l| l.starts_with("- coffee:")).count() == 1 && s.contains("(earlier)"), s); }
    // The same text about something else, or about nothing.
    { let f = Folder::new(); let mut m = memory(&f); m.keep("", "I like it short", "en").unwrap(); let old = m.all().remove(0); m.take_away(&old).unwrap(); m.keep("", "I like it long", "en").unwrap(); let b = m.put_back(old); t.is("about nothing in particular", b == Ok(Back::Whole) && m.all().len() == 2, (b, told(&m))); }
    // Twice the same line in a file written by hand.
    { let f = Folder::new(); let one = r#"{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00Z"}"#; f.put("memory.json", &format!(r#"{{"facts":[{one},{one}]}}"#)); let mut m = memory(&f); let x = m.all().remove(0); m.take_away(&x).unwrap(); let b = m.put_back(x); t.is("one of two that are alike", b.is_ok() && !m.all().is_empty(), (b, told(&m))); }
    // Files as other hands leave them.
    for (name, bytes) in [("a mark at its front", { let mut b = vec![0xEF, 0xBB, 0xBF]; b.extend(br#"{"facts":[{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00Z"}]}"#); b }), ("two bytes a letter", { let mut b = vec![0xFF, 0xFE]; b.extend(r#"{"facts":[{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00Z"}]}"#.encode_utf16().flat_map(u16::to_le_bytes)); b }), ("a comma too many", br#"{"facts":[{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00Z"},]}"#.to_vec()), ("cut in the middle", br#"{"facts":[{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00Z"},{"key":"c","val"#.to_vec()), ("times with a zone", br#"{"facts":[{"key":"a","value":"b","updatedAtUtc":"2026-01-01T00:00:00.1234567+00:00"}]}"#.to_vec()), ("no time at all", br#"{"Facts":[{"Key":"a","Value":"b"}]}"#.to_vec())] {
        let f = Folder::new(); std::fs::write(f.0.join("memory.json"), &bytes).unwrap(); let mut m = memory(&f); let x = m.all(); t.is(name, x.len() == 1 && x[0].about == "a", &x);
        if let Some(x) = x.first() { m.take_away(x).unwrap(); m.keep("a", "newer", "en").unwrap(); let b = m.put_back(x.clone()); t.is(&format!("{name}, and undone"), matches!(b, Ok(Back::Beside(_))) && told(&m).contains(&("a".into(), "newer".into())), (b, told(&m))); }
    }
    t.end("facts");
}

fn reflexes(f: &Folder, l: &[&str]) -> Reflexes { Reflexes::open(&f.0, &l.iter().map(|l| l.to_string()).collect::<Vec<_>>()).0 }
fn says(r: &Reflexes, words: &str) -> Option<String> { r.fits(words).map(|f| f.reflex.script) }

#[test]
fn routines() {
    let mut t = Tried::default();
    // Each kind of name: the newer keeps its words, the old one is said with what it is told to be called, and both work.
    for (lang, name, said) in [("en", "morning", "morning"), ("en", "Morning report", "morning report"), ("sv", "morgonrapport", "morgonrapport"), ("sv", "städa skrivbordet", "städa skrivbordet"), ("de", "Büro auf", "büro auf"), ("fr", "bonjour l'équipe", "bonjour l'équipe"), ("ja", "おはよう", "おはよう"), ("zh", "早上报告", "早上报告"), ("ru", "утренний отчёт", "утренний отчёт"), ("en", "report 2", "report 2"), ("en", "go", "go"), ("pl", "dzień dobry", "dzień dobry")] {
        let f = Folder::new();
        let mut r = reflexes(&f, &[lang, "en"]);
        let (_, none) = r.save(name, lang, "say('one')").unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(none.is_none());
        let old = { let id = r.all()[0].id.clone(); r.remove(&id).unwrap().unwrap() };
        r.save(name, lang, "say('two')").unwrap();
        let b = r.put_back(old.clone());
        let Ok(Back::Beside(n)) = &b else { t.is(&format!("{name}: beside"), false, &b); continue };
        t.is(&format!("{name}: the newer is still said so"), says(&r, said).as_deref() == Some("say('two')"), says(&r, said));
        t.is(&format!("{name}: the old one by its new name"), says(&r, n).as_deref() == Some("say('one')"), (n, says(&r, n)));
        t.is(&format!("{name}: without the brackets"), says(&r, &n.replace(['(', ')'], "")).as_deref() == Some("say('one')"), n);
        let r2 = reflexes(&f, &[lang, "en"]);
        t.is(&format!("{name}: after another start"), says(&r2, said).as_deref() == Some("say('two')") && says(&r2, n).as_deref() == Some("say('one')"), (says(&r2, said), says(&r2, n)));
        t.is(&format!("{name}: twice"), r.put_back(old) == Ok(Back::There) && r.all().len() == 2, r.all().len());
    }
    // With gaps, at every place.
    for (name, one, two, said, with) in [("open {x} now", "open(x)", "say(x)", "open report now", "report"), ("fetch {x}", "open(x)", "say(x)", "fetch report", "report"), ("{x} goes away", "open(x)", "say(x)", "report goes away", "report"), ("carry {x} to {y}", "say(x+y)", "open(x);open(y)", "carry report to work", "report")] {
        let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save(name, "en", one).unwrap(); let id = r.all()[0].id.clone(); let old = r.remove(&id).unwrap().unwrap(); r.save(name, "en", two).unwrap(); let b = r.put_back(old);
        let Ok(Back::Beside(n)) = &b else { t.is(&format!("{name}: beside"), false, &b); continue };
        t.is(&format!("{name}: newer"), r.fits(said).is_some_and(|f| f.reflex.script == two && f.with[0].1 == with), r.fits(said));
        let old_said = n.replace("{x}", "report").replace("{y}", "work"); t.is(&format!("{name}: old"), r.fits(&old_said).is_some_and(|f| f.reflex.script == one && f.with[0].1 == with), (n, r.fits(&old_said)));
    }
    // Saved over: undo gives back the one that was there, letter for letter.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save("morning", "en", "say('one')").unwrap(); let file = std::fs::read(f.0.join("macros").join(format!("{}.json", r.all()[0].id))).unwrap(); let (new, old) = r.save("morning", "en", "say('two')").unwrap(); r.remove(&new.id).unwrap(); let b = r.put_back(old.unwrap()); t.is("saved over and undone", b == Ok(Back::Whole) && std::fs::read(f.0.join("macros").join(format!("{}.json", r.all()[0].id))).unwrap() == file, b); }
    // One of 0.17 with steps and two names, one of which is taken by now.
    { let f = Folder::new(); f.put("macros/day.json", r#"{"name":"day","description":"d","scope":"global","voiceTriggers":["start the day","good morning"],"steps":[{"kind":"open","program":"notepad"}],"createdAtUtc":"2026-01-01T00:00:00Z","mine":7}"#); let mut r = reflexes(&f, &["en"]); let old = r.all(); t.is("0.17 is read", old.len() == 1, &old); let old = r.remove("day").unwrap().unwrap(); r.save("good morning", "en", "say('new')").unwrap(); let b = r.put_back(old.clone()); t.is("0.17: newer stays", says(&r, "good morning").as_deref() == Some("say('new')"), says(&r, "good morning")); t.is("0.17: its other name works", r.fits("start the day").is_some_and(|x| x.reflex.id == "day"), (&b, r.fits("start the day"))); t.is("0.17: what it holds stays", f.json("macros/day.json").get("mine").int() == Some(7) && f.json("macros/day.json").get("steps").list().len() == 1, f.json("macros/day.json")); }
    // The same words and the same script: that is it.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save("morning", "en", "say('one')").unwrap(); let id = r.all()[0].id.clone(); let old = r.remove(&id).unwrap().unwrap(); r.save("morning", "en", "say('one')").unwrap(); let b = r.put_back(old); t.is("the very same was saved again", b == Ok(Back::There) && r.all().len() == 1, (b, r.all().len())); }
    // Three generations.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); let mut gone = Vec::new(); for n in 0..4 { r.save("morning", "en", &format!("say({n})")).unwrap(); if n < 3 { let id = r.all().last().unwrap().id.clone(); gone.push(r.remove(&id).unwrap().unwrap()); } wait(); } let mut names = vec!["morning".to_string()]; for g in gone { if let Ok(Back::Beside(n)) = r.put_back(g) { names.push(n); } } let mut heard: Vec<Option<String>> = names.iter().map(|n| says(&r, n)).collect(); heard.sort(); heard.dedup(); t.is("four by one name all work", names.len() == 4 && heard.len() == 4 && heard.iter().all(Option::is_some), (names, heard)); }
    // The file cannot be written: nothing is said to be back.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save("morning", "en", "say('one')").unwrap(); let id = r.all()[0].id.clone(); let old = r.remove(&id).unwrap().unwrap(); std::fs::remove_dir_all(f.0.join("macros")).unwrap(); f.put("macros", "a file in its way"); let b = r.put_back(old.clone()); t.is("no folder for it", b.is_err() && r.all().is_empty() && says(&r, "morning").is_none(), b); std::fs::remove_file(f.0.join("macros")).unwrap(); let b = r.put_back(old); t.is("no folder, and then there is", b == Ok(Back::Whole) && says(&r, "morning").is_some(), b); }
    // Somebody else has put a file under its name.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save("morning", "en", "say('one')").unwrap(); let id = r.all()[0].id.clone(); let old = r.remove(&id).unwrap().unwrap(); let theirs = r#"{"voiceTriggers":["something else"],"script":"say('theirs')"}"#; f.put(&format!("macros/{id}.json"), theirs); let b = r.put_back(old); t.is("a file by hand is not written over", std::fs::read_to_string(f.0.join(format!("macros/{id}.json"))).unwrap() == theirs && says(&r, "morning").is_some(), b); }
    // Names that try to leave the folder.
    for id in ["..\\..\\out", "a/b", "c:x", ".", "", "con", "nul", "x:y:$DATA"] { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); let one = Reflex { id: id.into(), words: vec!["some words".into()], script: "say(1)".into(), is_saved: true, language: Some("en".into()), made: 1.0, ..Reflex::default() }; let b = r.put_back(one); let outside = std::fs::read_dir(&f.0).unwrap().flatten().filter(|e| e.file_name() != "macros").count(); t.is(&format!("a routine by the id {id:?}"), outside == 0 && b.is_ok() && says(&reflexes(&f, &["en"]), "some words").is_some(), b); }
    // Written in by hand, then taken away and brought back: with what they wrote.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.save("morning", "en", "say('one')").unwrap(); let id = r.all()[0].id.clone(); let p = f.0.join(format!("macros/{id}.json")); let text = std::fs::read_to_string(&p).unwrap(); std::fs::write(&p, text.replace("say('one')", "say('one'); say('mine')")).unwrap(); let old = r.remove(&id).unwrap().unwrap(); let b = r.put_back(old); t.is("what they wrote by hand comes back", says(&reflexes(&f, &["en"]), "morning").is_some_and(|s| s.contains("mine")), (b, says(&r, "morning"))); }
    // A learned one does not take the words of what they saved.
    { let f = Folder::new(); let mut r = reflexes(&f, &["en"]); r.learn("open the report", "en", "() => open('a')", &|n| n == "open").unwrap(); let id = r.all()[0].id.clone(); let old = r.remove(&id).unwrap().unwrap(); r.save("open the report", "en", "open('b')").unwrap(); let b = r.put_back(old); t.is("learned after saved", says(&r, "open the report").as_deref() == Some("open('b')"), b); }
    t.end("routines");
}

fn later(f: &Folder) -> Later { Later::open(&f.0).0 }
fn texts(l: &Later) -> Vec<String> { let mut t: Vec<String> = l.all().into_iter().map(|a| a.text).collect(); t.sort(); t }

#[test]
fn arranged() {
    let mut t = Tried::default();
    let now = time::now();
    let say = |text: &str, at: &str| obj! { "text": text, "at": at };
    // 0.17 gives no number that was used before: a file of its own has nothing that says which.
    let old = |n: usize| { let all: Vec<String> = (1..=n).map(|i| format!(r#"{{"Id":{i},"IsWork":false,"Text":"old {i}","First":"2031-01-0{i}T08:00:00","Next":"2031-01-0{i}T08:00:00","Every":null,"Said":["remind me"],"AskedFor":"x{i}","Of":7}}"#)).collect(); format!(r#"{{"Arranged":[{}],"Untold":[]}}"#, all.join(",")) };
    for n in 1..=4 {
        let f = Folder::new(); f.put("later.json", &old(n)); let mut l = later(&f);
        let gone = l.take_away(&n.to_string()).unwrap().unwrap();
        l.arrange(&say("something new", "+3 hours"), "", now).unwrap();
        let b = l.put_back(gone.clone());
        t.is(&format!("0.17, the last of {n}"), texts(&l).contains(&format!("old {n}")) && texts(&l).contains(&"something new".to_string()) && l.all().len() == n + 1, (&b, texts(&l)));
        t.is(&format!("0.17, the last of {n}: said as it is"), b == Ok(Back::Whole), &b);
        let mut ids: Vec<String> = l.all().into_iter().map(|a| a.id).collect(); ids.sort(); ids.dedup();
        t.is(&format!("0.17, the last of {n}: each has a number of its own"), ids.len() == n + 1, ids);
        let b = l.put_back(gone); t.is(&format!("0.17, the last of {n}, twice"), b == Ok(Back::There) && l.all().len() == n + 1, (b, texts(&l)));
        t.is(&format!("0.17, the last of {n}: what it knew more"), f.json("later.json").get("Arranged").list().iter().any(|j| j.get("AskedFor").text() == format!("x{n}") && j.get("Of").int() == Some(7)), f.json("later.json"));
    }
    // One of 0.17 that says nothing is theirs all the same.
    { let f = Folder::new(); f.put("later.json", r#"{"Arranged":[{"Id":1,"IsWork":false,"Text":"","Next":"2031-01-01T08:00:00"}]}"#); let mut l = later(&f); let a = l.take_away("1").unwrap().unwrap(); let b = l.put_back(a); t.is("one without words", b == Ok(Back::Whole) && l.all().len() == 1, b); }
    // The same number twice over: each comes back as what it was.
    { let f = Folder::new(); f.put("later.json", &old(1)); let mut l = later(&f); let a = l.take_away("1").unwrap().unwrap(); let n = l.arrange(&say("second", "+2 hours"), "", now).unwrap(); let b = l.take_away(&n.id).unwrap().unwrap(); l.put_back(a).unwrap(); l.put_back(b).unwrap(); t.is("both by one number", texts(&l) == ["old 1", "second"], texts(&l)); }
    { let f = Folder::new(); f.put("later.json", &old(1)); let mut l = later(&f); let a = l.take_away("1").unwrap().unwrap(); let n = l.arrange(&say("second", "+2 hours"), "", now).unwrap(); let b = l.take_away(&n.id).unwrap().unwrap(); l.put_back(b).unwrap(); l.put_back(a).unwrap(); t.is("both by one number, the other way", texts(&l) == ["old 1", "second"], texts(&l)); }
    // As it stood.
    for (name, what) in [("once", say("call", "+2 hours")), ("by the clock", say("call", "18:30")), ("every day", obj! { "text": "stand up", "at": "08:00", "every": "day" }), ("weekdays", obj! { "text": "stand up", "at": "08:00", "every": "weekday" }), ("mondays", obj! { "ask": "tidy", "at": "09:00", "every": "monday" }), ("every two hours", obj! { "text": "drink", "every": "2 hours" }), ("month", obj! { "text": "rent", "at": "2030-01-31 09:00", "every": "month" })] {
        let f = Folder::new(); let mut l = later(&f); let a = l.arrange(&what, "my words", now).unwrap(); let was = l.all(); let g = l.take_away(&a.id).unwrap().unwrap(); t.is(&format!("{name}: is away"), l.all().is_empty(), &g); let b = l.put_back(g.clone()); t.is(&format!("{name}: is back"), b == Ok(Back::Whole) && l.all() == was, (b, l.all()));
        let mut l = later(&f); l.take_away(&a.id).unwrap(); let mut l = later(&f); let b = l.put_back(g.clone()); t.is(&format!("{name}: is back after another start"), b == Ok(Back::Whole) && l.all().len() == 1 && l.all()[0].next == was[0].next && l.all()[0].every == was[0].every && l.all()[0].clock == was[0].clock, (&b, l.all()));
        t.is(&format!("{name}: arranged again"), { let again = l.arrange(&what, "", now + 1000.0).unwrap(); l.all().len() == 1 && again.made <= now }, l.all());
    }
    // Arranged once more since: not done twice.
    { let f = Folder::new(); let mut l = later(&f); let a = l.arrange(&say("call", "18:30"), "", now).unwrap(); let g = l.take_away(&a.id).unwrap().unwrap(); l.arrange(&say("call", "18:30"), "", now).unwrap(); let b = l.put_back(g); t.is("arranged once more", b == Ok(Back::There) && l.all().len() == 1, (b, l.all())); }
    { let f = Folder::new(); let mut l = later(&f); let a = l.arrange(&say("call", "+2 hours"), "", now).unwrap(); let g = l.take_away(&a.id).unwrap().unwrap(); l.arrange(&say("call", "+5 hours"), "", now).unwrap(); let b = l.put_back(g); t.is("at another time is another", b == Ok(Back::Whole) && l.all().len() == 2, (b, l.all())); }
    // It came while it was away.
    { let f = Folder::new(); let mut l = later(&f); let long = now - 3.0 * time::DAY; let a = l.arrange(&obj! { "text": "drink", "every": "2 hours" }, "", long).unwrap(); let g = l.take_away(&a.id).unwrap().unwrap(); l.put_back(g).unwrap(); let d = l.due(time::now()).unwrap(); t.is("what repeats is not made up for", d.is_empty() && l.all().len() == 1 && l.all()[0].next > now, (d, l.all())); }
    { let f = Folder::new(); let mut l = later(&f); let a = l.arrange(&say("call", "+5 minutes"), "", now - 600_000.0).unwrap(); let g = l.take_away(&a.id).unwrap().unwrap(); l.put_back(g).unwrap(); let d = l.due(time::now()).unwrap(); t.is("what was to come once comes", d.len() == 1 && l.all().is_empty(), d); }
    // Full: what is put back has its place all the same.
    { let f = Folder::new(); let mut l = later(&f); for n in 0..50 { l.arrange(&say(&format!("n{n}"), &format!("+{} minutes", n + 10)), "", now).unwrap(); } let id = l.all()[7].id.clone(); let g = l.take_away(&id).unwrap().unwrap(); l.arrange(&say("one more", "+1 day"), "", now).unwrap(); let b = l.put_back(g); t.is("fifty and one more", b == Ok(Back::Whole) && l.all().len() == 51, (b, l.all().len())); }
    // Written by somebody else in the same moment.
    { let f = Folder::new(); let mut l = later(&f); l.arrange(&say("aaaa", "+2 hours"), "", now).unwrap(); let p = f.0.join("later.json"); let text = std::fs::read_to_string(&p).unwrap(); write_unseen(&p, &text.replace("aaaa", "bbbb")); l.arrange(&say("cccc", "+3 hours"), "", now).unwrap(); t.is("somebody else's change", texts(&l) == ["bbbb", "cccc"], texts(&l)); }
    // Something made up, or from another file.
    for a in [Arranged::default(), Arranged { id: "x y".into(), text: "t".into(), next: f64::NAN, ..Arranged::default() }, Arranged { id: "9".into(), text: "t".into(), next: f64::INFINITY, every: Some("day".into()), clock: Some((99, 99)), ..Arranged::default() }, Arranged { id: "-1".into(), text: "t".into(), next: -5.0, every: Some("no such".into()), ..Arranged::default() }] { let f = Folder::new(); let mut l = later(&f); let b = l.put_back(a.clone()); let n = l.all().len(); t.is(&format!("odd: {a:?}"), !matches!(b, Ok(Back::Whole)) || n == 1, (b, n)); let _ = l.due(time::now()); }
    t.end("arranged");
}

#[test]
fn what_was_done() {
    let mut t = Tried::default();
    let e = |r: &str, kept: Option<&str>| Entry { said: format!("said {r}"), request: r.into(), kept: kept.map(str::to_string), at: 1.0e12, ..Entry::default() };
    let kept = |a: &Activity| a.last(50).into_iter().map(|e| (e.request, e.kept)).collect::<Vec<_>>();
    { let f = Folder::new(); let mut a = Activity::open(&f.0).0; a.add(e("1", Some("k1"))).unwrap(); a.add(e("2", Some("k2"))).unwrap(); a.not_kept("1").unwrap(); t.is("only the one", kept(&a) == [("2".into(), Some("k2".into())), ("1".into(), None)], kept(&a)); a.set_kept("1", "k9").unwrap(); t.is("the last word counts", kept(&a)[1].1.as_deref() == Some("k9"), kept(&a)); a.not_kept("1").unwrap(); a.mark("1", Went::Undone).unwrap(); let l = a.last(9); t.is("undone and nothing kept", l[1].went == Went::Undone && l[1].kept.is_none(), &l); }
    { let f = Folder::new(); let mut a = Activity::open(&f.0).0; a.add(e("", Some("k1"))).unwrap(); a.not_kept("").unwrap(); t.is("one without a number stays", kept(&a)[0].1.as_deref() == Some("k1"), kept(&a)); }
    { let f = Folder::new(); f.put("audit.jsonl", "{\"timestampUtc\":\"2026-01-01T00:00:00Z\",\"eventType\":\"routine_run\",\"summary\":\"did it\",\"succeeded\":true}\nbroken {\n\u{0}\u{0}\n{\"half\":"); let mut a = Activity::open(&f.0).0; a.add(e("1", Some("k"))).unwrap(); a.not_kept("1").unwrap(); let l = a.last(9); t.is("a file of 0.17 with broken lines", l.len() == 2 && l[0].kept.is_none() && l[1].answer == "did it", &l); }
    { let f = Folder::new(); let mut a = Activity::open(&f.0).0; a.add(e("1", None)).unwrap(); a.set_kept("1", "k").unwrap(); let l = Activity::open(&f.0).0.last(9); t.is("known a moment later", l[0].kept.as_deref() == Some("k"), &l); }
    { let f = Folder::new(); let mut a = Activity::open(&f.0).0; a.not_kept("1").unwrap(); a.add(e("1", Some("k"))).unwrap(); t.is("said before there was anything", kept(&a)[0].1.as_deref() == Some("k"), kept(&a)); }
    for r in ["a\"b", "å\n\\", "\u{0}", "{}", "🙂"] { let f = Folder::new(); let mut a = Activity::open(&f.0).0; a.add(e(r, Some("k"))).unwrap(); a.not_kept(r).unwrap(); t.is(&format!("request {r:?}"), kept(&a).len() == 1 && kept(&a)[0].1.is_none(), kept(&a)); }
    t.end("what was done");
}

/// Ordinary days: things are told, changed, taken back; nothing of it needs a second thought and all of it is as they would expect.
#[test]
fn every_day() {
    let mut t = Tried::default();
    let about = [("Anna's address", "Storgatan 1, Lund"), ("coffee", "oat milk"), ("wifi at the cabin", "the name is Granen"), ("invoices", "always as PDF"), ("my car", "a blue Volvo"), ("meeting room", "the one with the window"), ("signature", "Best regards, Kim"), ("lunch", "at half past eleven"), ("shoe size", "42"), ("", "answers in Swedish, please"), ("work folder", "D:\\Work"), ("standup", "every weekday at nine"), ("printer", "the one in the hall"), ("帰宅", "六時"), ("день рождения", "5 мая")];
    let f = Folder::new();
    let mut m = memory(&f);
    for (a, x) in about { let r = m.keep(a, x, "en"); t.is(&format!("remember {a}"), matches!(&r, Ok((_, None))), &r); }
    for (a, x) in about { let one = m.all().into_iter().find(|f| f.about == a && f.text == x).unwrap(); let away = m.take_away(&one); let b = m.put_back(one.clone()); t.is(&format!("forget {a}, and undo"), away == Ok(true) && b == Ok(Back::Whole) && m.all().contains(&one), (away, b)); }
    for (a, x) in about.iter().filter(|a| !a.0.is_empty()) { let (new, old) = m.keep(a, &format!("{x}, now"), "en").unwrap(); let ok = m.take_away(&new) == Ok(true) && old.clone().is_some_and(|o| m.put_back(o) == Ok(Back::Whole)); t.is(&format!("change {a}, and undo"), ok && m.all().iter().any(|f| f.about == *a && f.text == *x), told(&m)); }
    t.is("as many as there were", m.all().len() == about.len(), m.all().len());
    let names = ["open work", "morning report", "clean the desktop", "send my hours", "lights out", "play the news", "weekly numbers", "start the day", "back up photos", "quiet please now", "note {text}", "open project {name}", "convert {file} to pdf", "ring {who} at {when}", "städa"];
    let f = Folder::new();
    let mut r = reflexes(&f, &["en", "sv"]);
    let script = |n: &str| { let mut s = "say('x')".to_string(); for g in ["text", "name", "file", "who", "when"] { if n.contains(&format!("{{{g}}}")) { s += &format!("; say({g})"); } } s };
    for n in names { let x = r.save(n, "en", &script(n)); t.is(&format!("save {n}"), matches!(&x, Ok((_, None))), &x); }
    for n in names { let one = r.all().into_iter().find(|x| x.words == [n]).unwrap(); let away = r.remove(&one.id).unwrap(); let b = r.put_back(one.clone()); t.is(&format!("take away {n}, and undo"), away.is_some() && b == Ok(Back::Whole) && r.all().contains(&one), b); }
    for n in names { let (new, old) = r.save(n, "en", &format!("{}; say('new')", script(n))).unwrap(); r.remove(&new.id).unwrap(); let b = r.put_back(old.unwrap()); t.is(&format!("change {n}, and undo"), b == Ok(Back::Whole) && r.all().iter().any(|x| x.words == [n] && x.script == script(n)), b); }
    let f = Folder::new();
    let mut l = later(&f);
    let now = time::now();
    let all = [("call Kim", "+10 minutes", ""), ("take the bread out", "+45 minutes", ""), ("stand up", "09:00", "weekday"), ("water the plants", "10:00", "sunday"), ("pay the rent", "2030-02-28 09:00", "month"), ("drink", "", "2 hours"), ("tomorrow's meeting", "tomorrow 8", ""), ("trash out", "monday 7:00", "2 weeks"), ("birthday", "2030-05-05 08:00", "year"), ("go home", "17:00", "")];
    for (x, at, every) in all { let mut j = obj! { "text": x }; if !at.is_empty() { j.set("at", at); }
        if !every.is_empty() { j.set("every", every); } let a = l.arrange(&j, "", now); t.is(&format!("arrange {x}"), a.is_ok(), &a); if let Ok(a) = a { let was = l.all(); let g = l.take_away(&a.id).unwrap().unwrap(); let b = l.put_back(g); t.is(&format!("take away {x}, and undo"), b == Ok(Back::Whole) && l.all() == was, b); } }
    let _ = Fact::default();
    t.end("every day");
}

// ---- written after the rest was mended: files of 0.17 in every odd state, and the same rule for all of them

/// What stands in a folder, letter for letter.
fn all_in(f: &Folder) -> Vec<(String, Vec<u8>)> { let mut out = Vec::new(); let mut at = vec![f.0.clone()]; while let Some(d) = at.pop() { for e in std::fs::read_dir(d).unwrap().flatten() { if e.path().is_dir() { at.push(e.path()) } else { out.push((e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap_or_default())) } } } out.sort(); out }
fn holds(f: &Folder, what: &str) -> bool { all_in(f).iter().any(|(_, b)| String::from_utf8_lossy(b).contains(what) || String::from_utf16_lossy(&b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).contains(what)) }
#[test]
fn a_fresh_list_of_odd_files() {
    let mut t = Tried::default();
    let good = r#"{"facts":[{"key":"coffee","value":"OAT-MILK","updatedAtUtc":"2024-01-02T03:04:05Z"},{"key":"home","value":"SOFIAVAGEN","updatedAtUtc":"2024-01-02T03:04:06Z"}]}"#;
    let odd: Vec<(&str, Vec<u8>)> = vec![
        ("as it was", good.into()), ("with a mark in front", [&b"\xEF\xBB\xBF"[..], good.as_bytes()].concat()), ("in two bytes", { let mut b = vec![0xFF, 0xFE]; b.extend(good.encode_utf16().flat_map(u16::to_le_bytes)); b }),
        ("lines of Windows", good.replace(",{", ",\r\n  {").into_bytes()), ("other names", good.replace("facts", "Facts").replace("key", "Key").replace("value", "Value").replace("updatedAtUtc", "UpdatedAtUtc").into_bytes()), ("large names", good.replace("facts", "FACTS").into_bytes()),
        ("cut off", good.as_bytes()[..good.len() - 30].to_vec()), ("cut in a letter", [&good.as_bytes()[..60], b"\xC3"].concat()), ("a comma too many", good.replace("]}", ",]}").into_bytes()), ("noughts at the end", [good.as_bytes(), &[0u8; 64]].concat()), ("only noughts", vec![0u8; 200]), ("empty", vec![]), ("blanks", b"  \r\n ".to_vec()),
        ("a list", b"[1,2,3,\"OAT-MILK\"]".to_vec()), ("null", b"null".to_vec()), ("a word", b"\"OAT-MILK\"".to_vec()), ("facts are a map", br#"{"facts":{"coffee":"OAT-MILK"}}"#.to_vec()), ("facts are null", br#"{"facts":null,"More":"OAT-MILK"}"#.to_vec()), ("one is a word", good.replace("[{", "[\"SOFIAVAGEN\",{").into_bytes()), ("one is null", good.replace("[{", "[null,{").into_bytes()),
        ("a number for a text", good.replace("\"OAT-MILK\"", "7").into_bytes()), ("no time", good.replace(",\"updatedAtUtc\":\"2024-01-02T03:04:05Z\"", "").into_bytes()), ("time as a word", good.replace("2024-01-02T03:04:05Z", "yesterday or so").into_bytes()), ("time before all", good.replace("\"2024-01-02T03:04:05Z\"", "-9e99").into_bytes()), ("more in it", good.replace("\"value\":\"OAT-MILK\"", "\"value\":\"OAT-MILK\",\"Color\":\"blue\"").into_bytes()), ("twice the same", good.replace("[{", "[{\"key\":\"coffee\",\"value\":\"OLD-ONE\",\"updatedAtUtc\":\"2020-01-01T00:00:00Z\"},{").into_bytes()), ("deep", [b"{\"Facts\":".to_vec(), vec![b'['; 5000]].concat()), ("a page", b"<!doctype html><p>OAT-MILK".to_vec()),
    ];
    for (name, bytes) in &odd { for act in ["look", "keep", "forget", "undo", "take away"] {
        let f = Folder::new();
        std::fs::write(f.0.join("memory.json"), bytes).unwrap();
        let had = all_in(&f);
        let words: Vec<&str> = ["OAT-MILK", "SOFIAVAGEN", "OLD-ONE", "blue"].into_iter().filter(|w| holds(&f, w)).collect();
        let (mut m, troubles) = Memory::open(&f.0);
        let known = m.all();
        let what = format!("{name}, {act}");
        match act {
            "look" => { let _ = m.told(); t.is(&what, all_in(&f).iter().map(|x| &x.1).any(|b| *b == had[0].1), "looking at it has changed it"); if known.is_empty() && words.contains(&"OAT-MILK") && !name.contains("word") && !name.contains("map") && !name.contains("null") && !name.contains("list") { t.is(&format!("{what}: it is said"), !troubles.is_empty(), "nothing is known, and nobody is told"); } }
            "keep" => { let r = m.keep("tea", "GREEN", "en"); t.is(&format!("{what}: true"), r.is_ok() == holds(&f, "GREEN") && (r.is_err() || memory(&f).all().iter().any(|f| f.text == "GREEN")), &r); t.is(&what, words.iter().all(|w| holds(&f, w)), all_in(&f).len()); }
            "forget" => { let r = m.forget("nothing of the kind", "en"); t.is(&what, r.as_ref().map_or(true, Vec::is_empty) && words.iter().all(|w| holds(&f, w)), &r); }
            "undo" => for k in known {
                let r = m.forget(&k.about, "en");
                let Ok(gone) = r else { continue };
                for g in gone.clone() { let b = m.put_back(g); t.is(&format!("{what}: {}", k.about), b.is_ok(), &b); }
                let is = memory(&f).all();
                t.is(&format!("{what}: {} is back", k.about), gone.iter().all(|g| is.iter().any(|i| i.text == g.text && i.about.starts_with(&g.about))) && words.iter().all(|w| holds(&f, w)), (gone, is));
            },
            _ => for k in known { if m.take_away(&k) == Ok(true) { let is = memory(&f).all(); t.is(&format!("{what}: only {}", k.text), is.iter().filter(|i| i.text == k.text).count() < m.all().len() + 1 && words.iter().filter(|w| **w != k.text && **w != "blue").all(|w| holds(&f, w)), is); let b = m.put_back(k.clone()); // Two about one thing can only come from another hand: the older one gets a name of its own then.
            t.is(&format!("{what}: {} again", k.text), (matches!(b, Ok(Back::Whole)) || *name == "twice the same") && words.iter().all(|w| holds(&f, w)), b); } },
        }
    } }
    // A file that may not be written: it is said, and what is known stays.
    for (file, body) in [("memory.json", good), ("later.json", r#"{"Arranged":[{"Id":1,"IsWork":false,"Text":"CALL","Next":"2099-01-01T08:00:00"}]}"#)] {
        let f = Folder::new();
        f.put(file, body);
        let p = f.0.join(file);
        let mut r = std::fs::metadata(&p).unwrap().permissions();
        r.set_readonly(true);
        std::fs::set_permissions(&p, r.clone()).unwrap();
        let hold = { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap() };
        if file == "memory.json" { let mut m = memory(&f); let n = m.all().len(); let k = m.keep("tea", "GREEN", "en"); t.is("read only: a fact", k.is_ok() == holds(&f, "GREEN") && (k.is_ok() || m.all().len() == n), &k); let g = m.forget("coffee", "en"); t.is("read only: forget", g.is_ok() != holds(&f, "OAT-MILK"), &g); }
        else { let mut l = Later::open(&f.0).0; let n = l.all().len(); let a = l.arrange(&obj! { "text": "tea", "at": "2099-02-02 09:00" }, "", time::now()); t.is("read only: arranged", a.is_ok() == holds(&f, "tea") && (a.is_ok() || l.all().len() == n), &a); let g = l.take_away("1"); t.is("read only: taken away", g.is_ok() != holds(&f, "CALL"), &g); }
        drop(hold);
        r.set_readonly(false);
        let _ = std::fs::set_permissions(&p, r);
    }
    // What was arranged in 0.17, in odd states.
    let one = r#"{"Id":3,"IsWork":false,"Text":"CALL-ANNA","Next":"2099-01-01T08:00:00","Said":"remind me"}"#;
    for (name, body) in [("as it was", format!("{{\"Arranged\":[{one}]}}")), ("twice one number", format!("{{\"Arranged\":[{one},{}]}}", one.replace("CALL-ANNA", "CALL-BO"))), ("a number that is a word", format!("{{\"Arranged\":[{}]}}", one.replace(":3,", ":\"3\","))), ("no number", format!("{{\"Arranged\":[{}]}}", one.replace("\"Id\":3,", ""))), ("something else in it", format!("{{\"Arranged\":[7,{one},null,\"x\"],\"More\":\"KEEP-ME\"}}")), ("no time", format!("{{\"Arranged\":[{}]}}", one.replace(",\"Next\":\"2099-01-01T08:00:00\"", ""))), ("a time that is none", format!("{{\"Arranged\":[{}]}}", one.replace("2099-01-01T08:00:00", "tomorrowish"))), ("cut off", format!("{{\"Arranged\":[{}", &one[..one.len() - 5])), ("small names", format!("{{\"arranged\":[{}]}}", one.replace("Id", "id").replace("Text", "text").replace("Next", "next")))] {
        let f = Folder::new();
        f.put("later.json", &body);
        let words: Vec<&str> = ["CALL-ANNA", "CALL-BO", "KEEP-ME"].into_iter().filter(|w| holds(&f, w)).collect();
        let mut l = Later::open(&f.0).0;
        let known = l.all();
        let r = l.arrange(&obj! { "text": "GREEN-TEA", "at": "2099-02-02 09:00" }, "", time::now());
        t.is(&format!("arranged, {name}: another"), r.is_ok() == holds(&f, "GREEN-TEA") && words.iter().all(|w| holds(&f, w)), &r);
        for k in known {
            let gone = l.take_away(&k.id);
            t.is(&format!("arranged, {name}: taken away"), words.iter().filter(|w| **w != k.text && gone.as_ref().is_ok_and(|g| g.as_ref().is_none_or(|g| g.text != **w))).all(|w| holds(&f, w)), &gone);
            if let Ok(Some(g)) = gone { let b = l.put_back(g); t.is(&format!("arranged, {name}: back"), matches!(b, Ok(Back::Whole)) == words.iter().all(|w| holds(&f, w)) || b.is_err(), &b); t.is(&format!("arranged, {name}: nothing is lost"), words.iter().all(|w| holds(&f, w)), all_in(&f).iter().map(|x| String::from_utf8_lossy(&x.1).into_owned()).collect::<Vec<_>>()); }
        }
    }
    t.end("odd files");
}
