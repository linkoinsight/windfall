use super::*;
use crate::disk::Disk;
use crate::{Activity, Entry, Jobs, Later, Memory, Reflexes};
use std::path::PathBuf;
use wf_base::obj;
use std::os::windows::fs::OpenOptionsExt;

const MEMORY: &str = r#"{
  "siteShortcuts": { "min blogg": "https://example.com/åäö" },
  "facts": [
    { "key": "syster", "value": "Min syster heter Eva", "updatedAtUtc": "2026-12-01T10:00:00+00:00", "shade": "blue" },
    { "key": "", "value": "Jag gillar \"te\" ] } och kaffe", "updatedAtUtc": "2026-12-02T10:00:00+00:00" }
  ],
  "fromTomorrow": { "deep": [1, 2.5, null, true] }
}
"#;
/// Any of the files put aside holds exactly this.
fn is_aside(f: &Folder, name: &str, bytes: &[u8]) -> bool { f.names().iter().any(|n| n.starts_with(&format!("{name}.unreadable")) && std::fs::read(f.join(n)).unwrap() == bytes) }

#[test]
fn a_file_cut_anywhere_loses_nothing_that_was_whole() {
    let whole = MEMORY.as_bytes();
    let first = MEMORY.find("\"shade\": \"blue\" }").unwrap() + 17;
    let second = MEMORY.find("och kaffe").unwrap() + "och kaffe\", \"updatedAtUtc\": \"2026-12-02T10:00:00+00:00\" }".len();
    for n in 0..whole.len() {
        let f = Folder::new();
        f.put("memory.json", &whole[..n]);
        let (mut m, t) = Memory::open(&f);
        // The last line may be missing its end and still be all there.
        if wf_base::json::Json::parse_loose(&String::from_utf8_lossy(&whole[..n])).is_ok() { assert!(t.is_empty()); continue; }
        assert_eq!(t.len(), 1, "{n}: {t:?}");
        assert!(is_aside(&f, "memory.json", &whole[..n]), "{n}: {:?}", f.names());
        let texts: Vec<String> = m.all().into_iter().map(|x| x.text).collect();
        assert_eq!(texts.iter().any(|t| t == "Min syster heter Eva"), n >= first, "{n} {texts:?}");
        assert_eq!(texts.iter().any(|t| t.contains("te\" ] }")), n >= second, "{n} {texts:?}");
        m.keep("", "Something new", "sv").unwrap();
        let (again, t) = Memory::open(&f);
        assert!(t.is_empty() && again.all().len() == texts.len() + 1, "{n}: {t:?}");
        if n >= first { assert!(f.text("memory.json").contains("shade")); }
    }
}

#[test]
fn broken_in_other_ways() {
    let zero = vec![0u8; 4096];
    let ansi: Vec<u8> = MEMORY.chars().map(|c| c as u32 as u8).collect();
    for (bytes, is_left) in [(b"".as_slice(), 0), (&zero, 0), (b"hello", 0), (b"[1, 2]", 0), (b"{\"facts\": 5}", 0), (b"{\"facts\": {\"a\": 1}}", 0), (b"null", 0), (&ansi, 3)] {
        let f = Folder::new();
        f.put("memory.json", bytes);
        let (mut m, t) = Memory::open(&f);
        assert_eq!((t.len(), m.all().len()), (1, is_left), "{t:?}");
        m.keep("a", "Something new", "en").unwrap();
        assert!(is_aside(&f, "memory.json", bytes), "{:?}", f.names());
        assert_eq!(Memory::open(&f).0.all().len(), is_left + 1);
    }
    // UTF-16, remarks and a comma too many are read, and nothing is put aside.
    for text in ["\u{feff}".to_string() + MEMORY, MEMORY.replace("\"facts\": [", "// mine\n \"facts\": [").replace("\n  ],", ",\n  ],")] {
        for wide in [false, true] {
            let f = Folder::new();
            if wide { f.put("memory.json", ["\u{feff}", text.trim_start_matches('\u{feff}')].concat().encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>()); } else { f.put("memory.json", &text); }
            let (m, t) = Memory::open(&f);
            assert!(t.is_empty() && m.all().len() == 3 && m.all()[0].text.ends_with("åäö"), "{t:?}");
        }
    }
    // One is put aside each time, and none over another.
    let f = Folder::new();
    for i in 1..5 { f.put("memory.json", format!("broken {i}")); Memory::open(&f); for j in 1..=i { assert!(is_aside(&f, "memory.json", format!("broken {j}").as_bytes())); } }
}

#[test]
fn everything_is_opened_whatever_stands_there() {
    let rubbish: [&[u8]; 9] = [b"", b"{", b"\0\0\0\0", b"[]", b"7", b"{\"Arranged\":[{\"Id\":{}}],\"steps\":[7],\"state\":\"x\",\"waiting\":9}", b"{\"Arranged\":[null,3,{\"Next\":\"2026-13-45T99:99:99\"}],\"steps\":[{\"kind\":[]}],\"voiceTriggers\":[1,{}],\"title\":\"a\"}", &[0xff, 0xfe, 0x00], b"{\"facts\":[1,\"a\",{\"key\":5,\"value\":6},{\"value\":\"\"}],\"voiceTriggers\":[\"{\"],\"script\":\"((\",\"gaps\":[1]}"];
    for r in rubbish {
        let f = Folder::new();
        for n in ["memory.json", "later.json", "job.json", "job.line.json", "job-x.json", "audit.jsonl", "macros\\a.json"] { f.put(n, r); }
        let l = svs(&["sv"]);
        let (m, a, j, r, h) = (Memory::open(&f).0, Later::open(&f).0, Jobs::open(&f, &f.join("work")).0, Reflexes::open(&f, &l).0, Activity::open(&f).0);
        let _ = (m.all(), m.told(), a.all(), a.next(), a.left(), j.all(), r.all(), r.fits("open a"), h.last(10));
        let (mut m, mut a, mut j, mut r, mut h) = (m, a, j, r, h);
        m.keep("a", "b", "sv").unwrap();
        let now = wf_base::time::now();
        a.arrange(&wf_base::obj! { "at": "+10 minutes", "text": "x" }, "", now).unwrap();
        a.due(now + 1e9).unwrap();
        j.begin("t", "g").unwrap();
        r.save("något", "sv", "open(\"x\")").unwrap();
        h.add(Entry { said: "x".into(), ..Entry::default() }).unwrap();
        assert_eq!(h.last(1).len(), 1);
    }
}

#[test]
fn a_file_somebody_else_holds() {
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    let path = f.join("memory.json");
    // Others may read it and not take its place: a backup.
    let (mut m, _) = Memory::open(&f);
    let hold = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    let t = std::time::Instant::now();
    let why = m.keep("a", "b", "sv").unwrap_err();
    assert!(why.contains("memory.json could not be written"), "{why}");
    assert!(t.elapsed().as_millis() < 3000);
    // As it was, here and there, and nothing left lying about.
    assert_eq!((m.all().len(), f.text("memory.json").as_str(), f.names().len()), (3, MEMORY, 1));
    drop(hold);
    m.keep("a", "b", "sv").unwrap();
    assert_eq!(Memory::open(&f).0.all().len(), 4);
    // Nobody may read it either: it is there, and is not taken for empty.
    let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let (mut m, t) = Memory::open(&f);
    assert!(t.len() == 1 && t[0].contains("cannot be read now") && m.all().is_empty());
    assert!(m.keep("c", "d", "sv").is_err() && m.forget("syster", "sv").is_err());
    drop(hold);
    m.keep("c", "d", "sv").unwrap();
    assert_eq!((m.all().len(), f.names().len()), (5, 1));
    // The same for what is arranged: it says when to look again, and finds it then.
    let (mut l, _) = Later::open(&f);
    let now = wf_base::time::now();
    l.arrange(&wf_base::obj! { "at": "+5 minutes", "text": "tea" }, "", now).unwrap();
    let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.join("later.json")).unwrap();
    let (mut l, t) = Later::open(&f);
    assert!(t.len() == 1 && l.all().is_empty() && l.next().is_some_and(|n| n <= now + 120_000.0) && l.due(now + 1e6).is_err());
    drop(hold);
    assert_eq!(l.due(now + 1e6).unwrap().len(), 1);
}

#[test]
fn a_disk_that_takes_nothing() {
    // The second file cannot be made: full, or not allowed. What was there stays, here and on the disk.
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    std::fs::create_dir(f.join(format!("memory.json.{}.tmp", std::process::id()))).unwrap();
    let (mut m, t) = Memory::open(&f);
    assert!(t.is_empty() && m.keep("a", "b", "sv").is_err() && m.forget("syster", "sv").is_err());
    assert_eq!((m.all().len(), f.text("memory.json").as_str()), (3, MEMORY));
    // Broken, and nothing can be written: it is put aside all the same, or left where it is.
    let f = Folder::new();
    f.put("later.json", "{\"Arranged\":[{\"Id\":1,\"Text\":\"tea\",\"Next\":\"2030-01-01T08:00:00\"},{\"Id\"");
    std::fs::create_dir(f.join(format!("later.json.{}.tmp", std::process::id()))).unwrap();
    let (l, t) = Later::open(&f);
    assert!(t.len() == 1 && l.all().len() == 1 && f.names().iter().any(|n| n == "later.json.unreadable") && f.has("later.json"), "{t:?} {:?}", f.names());
}

#[test]
fn a_folder_nobody_may_write_in() {
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    let acl = |how: &[&str]| std::process::Command::new("icacls").arg(&f.0).args(how).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    if !acl(&["/deny", "*S-1-1-0:(WD,AD,DC)"]) { eprintln!("skipped: icacls did not do it"); return; }
    let r = std::panic::catch_unwind(|| {
        let (mut m, t) = Memory::open(&f);
        assert!(t.is_empty() && m.all().len() == 3);
        let why = m.keep("a", "b", "sv").unwrap_err();
        assert!(why.contains("could not be written") && m.all().len() == 3, "{why}");
        let (mut l, t) = Later::open(&f);
        assert!(t.is_empty() && l.arrange(&wf_base::obj! { "at": "+5 minutes", "text": "tea" }, "", 1.8e12).is_err() && l.all().is_empty());
        assert!(Reflexes::open(&f, &svs(&["en"])).0.save("work", "en", "open(\"x\")").is_err());
        assert!(Jobs::open(&f, &f.join("w")).0.begin("a", "b").is_err());
        assert!(Activity::open(&f).0.add(Entry::default()).is_err());
    });
    assert!(acl(&["/remove:d", "*S-1-1-0"]));
    r.unwrap();
    assert_eq!(f.text("memory.json"), MEMORY);
}

#[test]
fn a_file_changed_by_somebody_else_meanwhile() {
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    let (mut a, _) = Memory::open(&f);
    let (mut b, _) = Memory::open(&f);
    a.keep("one", "First", "en").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    b.keep("two", "Second", "en").unwrap();
    let all: Vec<String> = Memory::open(&f).0.all().into_iter().map(|f| f.about).collect();
    assert!(all.contains(&"one".to_string()) && all.contains(&"two".to_string()), "{all:?}");
    // Gone while it runs: what is known is written again.
    std::fs::remove_file(f.join("memory.json")).unwrap();
    b.keep("three", "Third", "en").unwrap();
    assert_eq!(Memory::open(&f).0.all().len(), 6);
}

#[test]
fn drafts_of_a_program_that_ended_are_swept_up() {
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    for n in ["memory.json.4711.tmp", "later.json.12.tmp", "mine.tmp", "a.json.x.tmp"] { f.put(n, "half"); }
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 86_400);
    for n in ["memory.json.4711.tmp", "mine.tmp", "a.json.x.tmp"] { std::fs::File::options().write(true).open(f.join(n)).unwrap().set_modified(old).unwrap(); }
    Memory::open(&f);
    assert_eq!(f.names(), ["a.json.x.tmp", "later.json.12.tmp", "memory.json", "mine.tmp"]);
}

#[test]
fn numbers_and_order_stay_as_they_were() {
    let f = Folder::new();
    f.put("x.json", r#"{"z": 1, "a": 1.50, "big": 9007199254740993, "n": null, "l": [], "m": {}, "t": "å\u0001\"\\/"}"#);
    let (mut d, _) = Disk::open(f.join("x.json"), true, |_| true);
    d.change(|j| { j.set("new", 1); Ok(()) }).unwrap();
    assert_eq!(f.json("x.json").to_string(), r#"{"z":1,"a":1.5,"big":9007199254740993,"n":null,"l":[],"m":{},"t":"å\u0001\"\\/","new":1}"#);
}

/// On a small disk of its own, which it fills: WF_KEEP_FULL is a folder there. Not run without it.
#[test]
fn a_disk_that_is_really_full() {
    use std::io::Write;
    let Some(place) = std::env::var_os("WF_KEEP_FULL").map(PathBuf::from) else { return };
    let f = Folder(place.join(format!("full-{}", std::process::id())));
    std::fs::create_dir_all(&f.0).unwrap();
    let (mut m, mut l, mut r, mut j, mut a) = (Memory::open(&f).0, Later::open(&f).0, Reflexes::open(&f, &svs(&["en"])).0, Jobs::open(&f, &f.join("work")).0, Activity::open(&f).0);
    let now = wf_base::time::now();
    let long = |i: usize| format!("{i} {}", "something that is rather long ".repeat(6));
    for i in 0..45 { m.keep(&format!("thing {i}"), &long(i), "en").unwrap(); l.arrange(&obj! { "at": "8:00", "every": "day", "text": long(i) }, "", now).unwrap(); }
    r.save("begin the day", "en", &format!("say({:?})", long(1).repeat(20))).unwrap();
    let mut job = j.begin("a job", &long(1).repeat(20)).unwrap();
    a.add(crate::Entry { said: "one".into(), request: "r".into(), ..Default::default() }).unwrap();

    let mut fill = std::fs::File::create(f.join("filler")).unwrap();
    for piece in [1 << 20, 1 << 16, 4096, 512, 1] { let b = vec![7u8; piece]; for _ in 0..200_000 { if fill.write_all(&b).is_err() { break; } } let _ = fill.sync_all(); }
    // Every place that is left goes too.
    for i in 0..5000 { if std::fs::write(f.join(format!("filler-{i}")), vec![7u8; 5000]).is_err() { break; } }
    let mut refused = Vec::new();
    for i in 0..6 {
        let was = m.all();
        match m.keep(&format!("new {i}"), &long(i), "en") { Ok(_) => assert_ne!(m.all(), was), Err(e) => { refused.push(e); assert_eq!(m.all(), was); } }
        assert_eq!(Memory::open(&f).0.all(), m.all());
        let was = l.all();
        if let Err(e) = l.arrange(&obj! { "at": "9:00", "text": long(i) }, "", now) { refused.push(e); assert_eq!(l.all(), was); }
        // What cannot be written down is not done, so that it is not done twice.
        if let Err(e) = l.due(now + 3.0 * wf_base::time::DAY) { refused.push(e); assert_eq!(l.all(), was); }
        assert_eq!(Later::open(&f).0.all(), l.all());
        if let Err(e) = r.save("begin the day", "en", &format!("say({:?})", long(i).repeat(40))) { refused.push(e); }
        assert_eq!(Reflexes::open(&f, &svs(&["en"])).0.all(), r.all());
        job.latest = long(i).repeat(30);
        if let Err(e) = j.put(&job) { refused.push(e); }
        assert_eq!(Jobs::open(&f, &f.join("work")).0.all().len(), 1);
        if let Err(e) = a.add(crate::Entry { said: long(i).repeat(10), request: format!("r{i}"), ..Default::default() }) { refused.push(e); }
        assert!(a.last(100).iter().any(|e| e.said == "one"));
    }
    println!("{} refused: {}\n{:?}", refused.len(), refused.first().map_or("", String::as_str), f.names().iter().filter(|n| !n.starts_with("filler")).collect::<Vec<_>>());
    assert!(refused.len() > 6, "{refused:?}");
    drop(fill);
    for n in f.names().iter().filter(|n| n.starts_with("filler")) { std::fs::remove_file(f.join(n)).unwrap(); }
    m.keep("room", "again", "en").unwrap();
    j.put(&job).unwrap();
    a.add(crate::Entry { said: "two".into(), ..Default::default() }).unwrap();
    assert!(m.all().iter().any(|x| x.about == "room") && a.last(1)[0].said == "two" && Jobs::open(&f, &f.join("work")).0.all()[0].latest == job.latest);
}

#[test]
fn a_writing_that_fails_in_the_middle() {
    // The second file can be made and nothing can be put in it, which is how a disk that is full begins.
    let f = Folder::new();
    f.put("memory.json", MEMORY);
    let draft = f.join(format!("memory.json.{}.tmp", std::process::id()));
    let hold = std::fs::File::create(&draft).unwrap();
    hold.lock().unwrap();
    let (mut m, t) = Memory::open(&f);
    let why = m.keep("a", "b", "sv").unwrap_err();
    assert!(t.is_empty() && why.contains("could not be written"), "{why}");
    assert_eq!((m.all().len(), f.text("memory.json").as_str()), (3, MEMORY));
    drop(hold);
    m.keep("a", "b", "sv").unwrap();
    assert_eq!((m.all().len(), Memory::open(&f).0.all().len(), f.names()), (4, 4, svs(&["memory.json"])));
}

/// What the next test starts as a program of its own, and ends wherever it is.
#[test]
fn works_until_it_is_ended() {
    use std::io::Write;
    let Some(folder) = std::env::var_os("WF_KEEP_ENDED").map(PathBuf::from) else { return };
    let (mut m, mut l, mut a) = (Memory::open(&folder).0, Later::open(&folder).0, Activity::open(&folder).0);
    let log = |name: &str, what: &str| { let mut f = std::fs::OpenOptions::new().append(true).create(true).open(folder.join(name)).unwrap(); f.write_all(format!("{what}\n").as_bytes()).unwrap(); };
    for d in l.left() { log("left.txt", &d.what.text); l.over(&d).unwrap(); }
    let first = m.all().iter().filter_map(|f| f.text.parse::<u64>().ok()).max().unwrap_or(0) + 1;
    for i in first..first + 100_000 {
        m.keep("count", &i.to_string(), "en").unwrap();
        let now = wf_base::time::now();
        l.arrange(&obj! { "at": "+1 seconds", "text": format!("n{i}") }, "", now).unwrap();
        log("arranged.txt", &format!("n{i}"));
        for d in l.due(now + 5000.0).unwrap() { log("done.txt", &d.what.text); l.over(&d).unwrap(); }
        a.add(Entry { said: format!("n{i}"), request: format!("n{i}"), ..Entry::default() }).unwrap();
    }
}

#[test]
fn a_program_that_is_ended_anywhere() {
    let f = Folder::new();
    let (mut most, times) = (0u64, 25);
    for i in 0..times {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "tests::disk::works_until_it_is_ended", "--nocapture"]).env("WF_KEEP_ENDED", &f.0).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150 + i * 13 % 97));
        assert!(child.try_wait().unwrap().is_none(), "it ended by itself");
        child.kill().unwrap();
        child.wait().unwrap();
        let (m, t) = Memory::open(&f);
        let (_, u) = Later::open(&f);
        assert!(t.is_empty() && u.is_empty(), "{t:?} {u:?}");
        let n = m.all().first().map_or(0, |f| f.text.parse::<u64>().unwrap());
        assert!(n >= most && m.all().len() <= 1);
        most = n;
        assert!(Activity::open(&f).0.last(1000).len() as u64 + times >= most.min(1000));
    }
    let l = Later::open(&f).0;
    let lines = |n: &str| f.text(n).lines().map(str::to_string).collect::<Vec<_>>();
    let (arranged, done, mut left) = (lines("arranged.txt"), lines("done.txt"), lines("left.txt"));
    left.extend(l.left().into_iter().map(|d| d.what.text));
    // Each was done once, or is known to have been begun, or is still to come: none twice and none nowhere.
    let mut once = done.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), done.len());
    for a in &arranged { assert!(done.contains(a) || left.contains(a) || l.all().iter().any(|x| x.text == *a), "{a} is nowhere"); }
    println!("ended {times} times after {most} rounds: {} done, {} left in the middle", done.len(), left.len());
    assert!(most > times, "{most}");
}
