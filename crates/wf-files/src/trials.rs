//! Whole requests, done and undone. What there was must be there again, to the last byte and the last time stamp. All of it happens in a folder of
//! the test's own; no test ever hands a folder of the person's to something that changes files, not even to see it refused.
use crate::tests::Folder;
use crate::{Bare, Changed, Keep, Why, clear_titles, disk, kept, notes, paths, tidy, tidy_but, undo};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::json::Json;
use wf_base::stop::Stop;

pub(crate) struct Work { pub d: Folder, pub undo: PathBuf }
impl Work {
    pub fn new(name: &str) -> Work { let d = Folder::new(name); let undo = d.path("undo"); std::fs::create_dir(d.path("work")).unwrap(); std::fs::create_dir(&undo).unwrap(); Work { d, undo } }
    pub fn file(&self, name: &str, text: &str) -> PathBuf { self.d.file(&format!("work/{name}"), text) }
    /// With "@" before it on the other disk.
    pub fn path(&self, name: &str) -> PathBuf { if let Some(n) = name.strip_prefix('@') { self.d.path(&format!("other disk/{n}")) } else if name.is_empty() { self.d.path("work") } else { self.d.path(&format!("work/{name}")) } }
    pub fn keep(&self) -> Keep { Keep::begin(&self.undo, "a trial", &Stop::new()) }
    /// All there is, with what is in it and when that was written.
    pub fn state(&self) -> BTreeMap<String, String> { let mut all = self.state_of(&self.path("")); let other = self.d.path("other disk"); if other.is_dir() { all.extend(self.state_of(&other).into_iter().map(|(k, v)| (format!("@{k}"), v))); } all }
    pub fn state_of(&self, top: &Path) -> BTreeMap<String, String> {
        let text = |p: &Path| std::fs::read(disk::raw(p)).map(|b| if b.len() < 60 { String::from_utf8_lossy(&b).into_owned() } else { wf_base::hash::hex(&wf_base::hash::sha256(&b)) }).unwrap_or_else(|e| e.to_string());
        disk::all_in(top, 1 << 20, &Stop::new()).unwrap().unwrap().into_iter().map(|i| (i.path.strip_prefix(top).unwrap().to_string_lossy().into_owned(), if i.is_link { "link".into() } else if i.is_folder { "folder".into() } else { format!("{} {}", disk::at(&i.path).unwrap().unwrap().written, text(&i.path)) })).collect()
    }
    /// What stands in the record, in short.
    pub fn noted(&self, id: &str) -> String {
        let r = notes::record(&self.undo, id).unwrap();
        let top = self.path("");
        let n = |p: &Path| p.strip_prefix(&top).or(p.strip_prefix(&self.undo)).unwrap_or(p).to_string_lossy().into_owned();
        r.notes.iter().map(|x| format!("{} {:?} {} | {} {}{:x} {}\n", x.step, x.kind, n(&x.path), n(&x.now), if x.is_folder { "folder " } else { "" }, x.key.id, x.kept.as_deref().map(n).unwrap_or_default())).collect()
    }
    /// As if it had been done so many days earlier.
    pub fn older(&self, id: &str, days: f64) { let (j, at) = (self.undo.join(id).join("undo.json"), notes::record(&self.undo, id).unwrap().at); std::fs::write(&j, std::fs::read_to_string(&j).unwrap().replacen(&wf_base::time::iso(at).unwrap(), &wf_base::time::iso(at - days * wf_base::time::DAY).unwrap(), 1)).unwrap(); }
    /// As if the program had ended at this moment: what stands in the notes up to now is all there is.
    pub fn broken_off(&self, k: Keep) -> String {
        let (id, aside) = (k.id(), self.d.path("aside"));
        std::fs::create_dir(&aside).unwrap();
        for e in std::fs::read_dir(self.undo.join(&id)).unwrap().flatten().filter(|e| e.file_name() != "going") { let p = aside.join(e.file_name()); std::fs::copy(e.path(), &p).unwrap(); std::fs::File::options().write(true).open(p).unwrap().set_modified(e.metadata().unwrap().modified().unwrap()).unwrap(); }
        drop(k);
        disk::delete_all(&self.undo.join(&id)).unwrap();
        std::fs::rename(&aside, self.undo.join(&id)).unwrap();
        id
    }
    pub fn short(&self, r: &[(Changed, Result<(), Why>)]) -> String { r.iter().map(|(c, r)| format!("{} {r:?}\n", told(std::slice::from_ref(c)).into_iter().next().unwrap_or_default())).collect() }
    pub fn undo_last(&self) -> Vec<(Changed, Result<(), Why>)> { let id = kept(&self.undo).first().expect("something is kept").id.clone(); undo(&self.undo, &id, &Stop::new()).unwrap() }
    pub fn all_back(&self, was: &BTreeMap<String, String>) { let r = self.undo_last(); assert!(r.iter().all(|(_, r)| r.is_ok()), "{r:?}"); let now = self.state(); assert!(*was == now, "{}{r:#?}", differ(was, &now)); assert!(kept(&self.undo).is_empty()); }
}
pub(crate) fn differ(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> String { a.iter().filter(|(k, v)| b.get(*k) != Some(v)).map(|(k, v)| format!("- {k}: {v}\n")).chain(b.iter().filter(|(k, v)| a.get(*k) != Some(v)).map(|(k, v)| format!("+ {k}: {v}\n"))).collect() }
fn told(k: &[Changed]) -> BTreeSet<String> {
    let n = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    k.iter().map(|c| match c { Changed::New(a) => format!("new {}", n(a)), Changed::Other(a) => format!("other {}", n(a)), Changed::Moved(a, b) => format!("moved {} {}", n(a), n(b)), Changed::Gone(a) => format!("gone {}", n(a)), Changed::Value(s) | Changed::Screen(s) => s.clone() }).collect()
}
fn texts(l: &[&str]) -> BTreeSet<String> { l.iter().map(|s| s.to_string()).collect() }
fn hold(p: &Path) -> std::fs::File { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).share_mode(1).open(p).unwrap() }

#[test]
fn everything_by_hand_and_back() {
    let w = Work::new("hand");
    for (n, t) in [("a.txt", "one"), ("b.txt", "two"), ("sub/c.txt", "three"), ("sub/d.txt", "four"), ("e.txt", "five")] { w.file(n, t); }
    let was = w.state();
    let mut k = w.keep();
    k.write(&w.path("a.txt"), b"one more").unwrap();
    k.write(&w.path("a.txt"), b"one more time").unwrap();
    k.write(&w.path("x/y/new.txt"), b"new").unwrap();
    k.write(&w.path("x/y/new.txt"), b"newer").unwrap();
    assert_eq!(k.move_to(&w.path("b.txt"), &w.path("sub"), false).unwrap(), w.path("sub/b.txt"));
    k.move_to(&w.path("sub/b.txt"), &w.path("x/b2.txt"), false).unwrap();
    assert!(k.move_to(&w.path("sub/c.txt"), &w.path("sub/d.txt"), false).unwrap_err().contains("already something called"));
    k.move_to(&w.path("sub/c.txt"), &w.path("sub/d.txt"), true).unwrap();
    k.copy(&w.path("sub"), &w.path("sub copy"), false).unwrap();
    k.remove(&w.path("e.txt")).unwrap();
    k.folder(&w.path("empty/one")).unwrap();
    let r = k.end().unwrap();
    println!("{:?}", told(&r.changes));
    assert!(told(&r.changes).is_superset(&texts(&["gone e.txt", "moved b.txt b2.txt", "moved c.txt d.txt", "new empty", "new sub copy", "new x", "other a.txt"])));
    assert_eq!(std::fs::read(w.path("a.txt")).unwrap(), b"one more time");
    assert_eq!(std::fs::read(w.path("sub/d.txt")).unwrap(), b"three");
    w.all_back(&was);
}
#[test]
fn nothing_done_is_nothing_kept() {
    let w = Work::new("nothing");
    let a = w.file("a.txt", "one");
    assert!(w.keep().end().is_none());
    let mut k = w.keep();
    k.write(&a, b"one").unwrap();
    k.before(&[w.path("")]);
    std::fs::read(&a).unwrap();
    std::fs::write(w.path("t"), "for a moment").unwrap();
    std::fs::remove_file(w.path("t")).unwrap();
    assert!(k.seen().is_empty());
    assert!(k.remove(&w.path("nothing.txt")).is_err());
    assert!(k.end().is_none());
    assert_eq!((std::fs::read_dir(&w.undo).unwrap().count(), std::fs::read(&a).unwrap()), (0, b"one".to_vec()));
}
#[test]
fn what_others_do() {
    use std::fs::*;
    let w = Work::new("others");
    for i in 0..30 { w.file(&format!("f{i:02}.txt"), &format!("text {i}")); }
    let big: String = "0123456789abcdef".repeat(80_000);
    for n in ["big 1", "big 2", "big 3", "sub/in it", "sub/deep/er", "old/1", "old/2", "one/1", "three/1", "three/3"] { w.file(n, if n.starts_with("big") { &big } else { n }); }
    let was = w.state();
    let mut k = w.keep();
    // As somebody may write it.
    k.before(&[PathBuf::from(format!("{}/", w.path("").display().to_string().replace('\\', "/")))]);
    write(w.path("f00.txt"), "other").unwrap();
    { use std::io::Write; OpenOptions::new().append(true).open(w.path("f01.txt")).unwrap().write_all(b" and more").unwrap(); }
    rename(w.path("f02.txt"), w.path("g02.txt")).unwrap();
    rename(w.path("f03.txt"), w.path("sub/f03.txt")).unwrap();
    write(w.path("sub/f03.txt"), "moved, then written in").unwrap();
    remove_file(w.path("f04.txt")).unwrap();
    // As many programs save.
    write(w.path("t.tmp"), "saved").unwrap();
    rename(w.path("t.tmp"), w.path("f05.txt")).unwrap();
    rename(w.path("f06.txt"), w.path("f07.txt")).unwrap();
    remove_file(w.path("f08.txt")).unwrap();
    write(w.path("f08.txt"), "made anew").unwrap();
    write(w.path("big 1"), "small now").unwrap();
    remove_file(w.path("big 2")).unwrap();
    rename(w.path("big 3"), w.path("big 4")).unwrap();
    rename(w.path("sub"), w.path("sub 2")).unwrap();
    write(w.path("sub 2/in it"), "changed in there").unwrap();
    create_dir_all(w.path("n/m")).unwrap();
    write(w.path("n/m/x"), "x").unwrap();
    rename(w.path("f09.txt"), w.path("n/m/f09.txt")).unwrap();
    // New in an old folder, which then goes into a new one; and what was in it goes by where it was before that.
    write(w.path("one/new"), "new").unwrap();
    create_dir(w.path("two")).unwrap();
    rename(w.path("one"), w.path("two/one")).unwrap();
    rename(w.path("three"), w.path("one")).unwrap();
    remove_dir_all(w.path("old")).unwrap();
    println!("{:#?}", told(&k.seen()));
    let r = k.end().unwrap();
    assert!(r.left.is_empty() && !r.is_blind, "{r:?}");
    w.all_back(&was);
}
/// As it will be used: what the line names is held, the line is run, what it did is noticed and taken back.
#[test]
fn what_commands_do() {
    let w = Work::new("commands");
    for i in 0..40 { w.file(&format!("f{i:02}.txt"), &format!("text {i}")); }
    for n in ["sub/a", "sub/deep/b", "gone/1", "gone/2/3", "it's [one].txt"] { w.file(n, n); }
    let was = w.state();
    let folder = w.path("");
    let mut k = w.keep();
    let mut go = |line: &str, want: &[&str]| {
        k.before(&crate::named_in(line, Some(&folder)));
        let c = crate::Command { line, folder: Some(&folder), quiet: Duration::from_secs(60), most: Duration::from_secs(120), input: None };
        let r = crate::shell::tests::alone(|| crate::run(&c, &Stop::new(), &mut |_| {})).unwrap();
        assert_eq!((r.code, r.late), (0, false), "{line}: {}", r.out);
        assert_eq!(told(&k.seen()), texts(want), "{line}: {}", r.out);
    };
    go("Set-Content f00.txt 'other'; Add-Content f01.txt 'more'; 'x' > new.txt", &["other f00.txt", "other f01.txt", "new new.txt"]);
    go("Get-ChildItem f1*.txt | Rename-Item -NewName { $_.Name -replace '^f', 'g' }", &["moved f10.txt g10.txt", "moved f11.txt g11.txt", "moved f12.txt g12.txt", "moved f13.txt g13.txt", "moved f14.txt g14.txt", "moved f15.txt g15.txt", "moved f16.txt g16.txt", "moved f17.txt g17.txt", "moved f18.txt g18.txt", "moved f19.txt g19.txt"]);
    go("Remove-Item gone -Recurse -Force; del f02.txt", &["gone gone", "gone f02.txt"]);
    go("cmd /c 'move f03.txt sub >nul & ren f04.txt h04.txt & copy /y f05.txt f06.txt >nul & del f07.txt'", &["moved f03.txt f03.txt", "moved f04.txt h04.txt", "other f06.txt", "gone f07.txt"]);
    go("Move-Item sub 'sub 2'; Set-Content 'sub 2/a' 'z'; Remove-Item -LiteralPath \"it's [one].txt\"", &["moved sub sub 2", "other a", "gone it's [one].txt"]);
    go("Compress-Archive g1*.txt pack.zip; Remove-Item g1*.txt; Expand-Archive pack.zip out; mkdir empty | Out-Null", &["new pack.zip", "new out", "new empty", "gone g10.txt", "gone g11.txt", "gone g12.txt", "gone g13.txt", "gone g14.txt", "gone g15.txt", "gone g16.txt", "gone g17.txt", "gone g18.txt", "gone g19.txt"]);
    let r = k.end().unwrap();
    assert!(r.left.is_empty() && !r.is_blind, "{r:?}");
    w.all_back(&was);
}
/// Those that are too large to be read ahead have a second name: gone or replaced they come back. Written in they do not, and that is told.
#[test]
fn large_ones() {
    use std::io::Write;
    let w = Work::new("large");
    let large = "0123456789abcdef".repeat(9 << 16);
    for n in ["gone", "sub/gone too", "replaced", "written in", "elsewhere", "untouched"] { w.file(n, &large); }
    for n in ["middle gone", "middle written in"] { w.file(n, &large[..400_000]); }
    std::fs::set_permissions(w.path("untouched"), { let mut p = std::fs::metadata(w.path("untouched")).unwrap().permissions(); p.set_readonly(true); p }).unwrap();
    let was = w.state();
    let mut k = w.keep();
    k.before(&[w.path("")]);
    std::fs::remove_file(w.path("gone")).unwrap();
    std::fs::remove_dir_all(w.path("sub")).unwrap();
    std::fs::rename(w.file("new", "new"), w.path("replaced")).unwrap();
    for n in ["written in", "middle written in"] { std::fs::OpenOptions::new().append(true).open(w.path(n)).unwrap().write_all(b"more").unwrap(); }
    std::fs::rename(w.path("elsewhere"), w.path("elsewhere 2")).unwrap();
    std::fs::remove_file(w.path("middle gone")).unwrap();
    k.seen();
    // The next command finds them as they were found before.
    k.before(&[w.path("")]);
    std::fs::rename(w.path("elsewhere 2"), w.path("elsewhere 3")).unwrap();
    std::fs::remove_file(w.path("elsewhere 3")).unwrap();
    k.seen();
    let r = k.end().unwrap();
    let is_held = crate::watch::holds();
    assert_eq!(told(&r.left), if is_held { texts(&[]) } else { texts(&["other written in"]) });
    assert_eq!(disk::at(&w.path("untouched")).unwrap().unwrap().links, 1, "nothing of ours is left on it");
    w.undo_last();
    let now = w.state();
    let not: Vec<&str> = was.iter().filter(|(k, v)| now.get(*k) != Some(v)).map(|(k, _)| k.as_str()).collect();
    assert_eq!((not, now.len()), (if is_held { vec![] } else { vec!["written in"] }, was.len()));
    assert!(disk::at(&w.path("untouched")).unwrap().unwrap().is_read_only());
    std::fs::set_permissions(w.path("untouched"), { let mut p = std::fs::metadata(w.path("untouched")).unwrap().permissions(); #[allow(clippy::permissions_set_readonly_false)] p.set_readonly(false); p }).unwrap();
}
/// Somebody is quicker than we are: what was not had in time is told, and nothing is ever put back that was not there before.
#[test]
fn quicker_than_we() {
    let w = Work::new("quicker");
    for i in 0..1500 { w.file(&format!("f{i:04}.txt"), "before"); }
    for round in 0..4 {
        let stop = Stop::new();
        let mut k = Keep::begin(&w.undo, "a trial", &stop);
        // A stop ends the wait and not what was begun.
        let t = std::thread::spawn({ let stop = stop.clone(); move || { std::thread::sleep(Duration::from_millis(3 + round * 6)); stop.set(); } });
        k.before(&[w.path("")]);
        for text in ["once", "and twice"] { for i in (0..1500).rev() { std::fs::write(w.path(&format!("f{i:04}.txt")), text).unwrap(); } }
        t.join().unwrap();
        // Stopped before a single one was read, and Windows had no time to tell of any: then that is what is said.
        let is_blind = k.seen_all().is_blind;
        let Some(r) = k.end() else { assert!(is_blind); for i in 0..1500 { std::fs::write(w.path(&format!("f{i:04}.txt")), "before").unwrap(); } continue };
        let of = |p: &Path| std::fs::read_to_string(p).unwrap();
        w.undo_last();
        let left: BTreeSet<PathBuf> = r.left.iter().map(|c| if let Changed::Other(p) = c { p.clone() } else { panic!("{c:?}") }).collect();
        let wrong: Vec<String> = (0..1500).map(|i| w.path(&format!("f{i:04}.txt"))).filter(|p| of(p) != if left.contains(p) { "and twice" } else { "before" }).map(|p| format!("{} {}", p.display(), of(&p))).collect();
        println!("{} were not had in time", left.len());
        assert!(wrong.is_empty() && left.len() == r.left.len() && r.more_left == 0 || r.left.len() == 1000, "{} {:?}", wrong.len(), &wrong[..wrong.len().min(5)]);
        for p in &left { std::fs::write(p, "before").unwrap(); }
        if r.left.len() == 1000 { for i in 0..1500 { std::fs::write(w.path(&format!("f{i:04}.txt")), "before").unwrap(); } }
    }
}
/// Whoever writes in a file while it is being taken hold of waits for a moment, and is never told that somebody has it.
#[test]
fn nobody_is_turned_away() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = Work::new("away");
    let files: Vec<PathBuf> = (0..3).map(|i| w.file(&format!("f{i:02}.txt"), "x")).collect();
    let is_over = std::sync::atomic::AtomicBool::new(false);
    let (tries, bad) = std::thread::scope(|s| {
        // As the commands of PowerShell and most programs open a file to write in it: others may read it.
        let writer = s.spawn(|| {
            let (mut n, mut bad) = (0u32, Vec::new());
            while !is_over.load(std::sync::atomic::Ordering::SeqCst) { for f in &files { n += 1; if let Err(e) = std::fs::OpenOptions::new().write(true).share_mode(1).open(f) { bad.push(disk::code(&e)); } } }
            (n, bad)
        });
        for _ in 0..number("WF_RUNS", 300) { let mut k = w.keep(); k.before(&[w.path("")]); drop(k); }
        is_over.store(true, std::sync::atomic::Ordering::SeqCst);
        writer.join().unwrap()
    });
    println!("{} of {tries} were turned away: {:?}", bad.len(), &bad[..bad.len().min(5)]);
    assert!(bad.is_empty());
}
/// What is held must never be why a folder cannot get another name.
#[test]
fn folders_get_another_name_at_once() {
    let w = Work::new("another");
    let runs: usize = std::env::var("WF_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
    let (mut bad, mut slowest, mut all, mut plain) = (Vec::new(), Duration::ZERO, Vec::new(), Duration::ZERO);
    for run in 0..runs {
        let n = [1, 2, 3, 5, 12, 60, 400][run % 7];
        for i in 0..n { w.file(&format!("from {run}/{}/f{i}.txt", if i % 3 == 0 { "." } else { "deep/er" }), "x"); }
        let mut k = w.keep();
        let (from, to) = (w.path(&format!("from {run}")), w.path(&format!("to {run}")));
        // As a line names them.
        k.before(&[from.clone(), w.path("")]);
        // Asked once, as most programs do. That of Rust asks again in another way.
        let t = std::time::Instant::now();
        if let Err(e) = disk::rename(&from, &to) { bad.push((run, n, e.to_string(), t.elapsed())); std::fs::rename(&from, &to).ok(); }
        slowest = slowest.max(t.elapsed());
        all.push((n, t.elapsed().as_millis()));
        w.file("plain/x/y.txt", "x");
        let t = std::time::Instant::now();
        std::fs::rename(w.path("plain"), w.path("plain 2")).unwrap();
        plain = plain.max(t.elapsed());
        disk::delete_all(&w.path("plain 2")).unwrap();
        let _ = k.seen();
        drop(k);
        disk::delete_all(&w.path(&format!("to {run}"))).unwrap();
    }
    println!("{} of {runs} did not go: {bad:?}; the slowest {slowest:?}, unwatched {plain:?}; files and ms: {all:?}", bad.len());
    assert!(bad.is_empty());
}
/// The same more than once, one right after the other, and with the request's own work between: none is refused, and none is left without its guard.
#[test]
fn folders_are_moved_on_at_once() {
    let w = Work::new("moved on");
    let (runs, mut bad) = (number("WF_RUNS", 40), Vec::new());
    for run in 0..runs {
        disk::delete_all(&w.path("")).unwrap();
        std::fs::create_dir(w.path("")).unwrap();
        for i in 0..[1, 2, 5, 12][run as usize % 4] { w.file(&format!("old/f{i}"), "x"); }
        let was = w.state();
        let mut k = w.keep();
        k.before(&[w.path("")]);
        let mut go = |a: &str, b: &str| if let Err(e) = disk::rename(&w.path(a), &w.path(b)) { bad.push(format!("{run} {a}: {e}")); disk::patiently(&Stop::new(), || disk::rename(&w.path(a), &w.path(b))).unwrap(); };
        std::fs::create_dir(w.path("n")).unwrap();
        go("old", "n/e");
        w.file("n/a", "a");
        if run % 2 == 0 { k.write(&w.path("elsewhere"), b"x").unwrap(); }
        go("n/e", "out");
        go("n", "m");
        go("out", "m/e");
        std::fs::write(w.path("m/e/f0"), "somewhere else by now").unwrap();
        go("m", "last");
        k.end().unwrap();
        w.all_back(&was);
    }
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn what_is_newer_stays() {
    let w = Work::new("newer");
    let (a, b, c) = (w.file("a.txt", "one"), w.file("b.txt", "two"), w.file("c.txt", "three"));
    let mut k = w.keep();
    k.write(&a, b"by the request").unwrap();
    k.write(&w.path("new.txt"), b"by the request").unwrap();
    k.folder(&w.path("folder")).unwrap();
    k.move_to(&b, &w.path("b2.txt"), false).unwrap();
    k.remove(&c).unwrap();
    k.end().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    for (p, t) in [(a.clone(), "by the person"), (w.path("new.txt"), "by the person"), (w.path("folder/mine"), "by the person"), (b, "something else"), (c, "something else")] { std::fs::write(p, t).unwrap(); }
    let was = w.state();
    let r = w.undo_last();
    let why = |n: &str| r.iter().find(|(c, _)| matches!(c, Changed::Other(p) | Changed::New(p) | Changed::Gone(p) | Changed::Moved(p, _) if p.file_name().unwrap() == n)).unwrap().1.clone().unwrap_err();
    assert!(matches!(why("a.txt"), Why::Beside(_)) && why("new.txt") == Why::Newer(None) && why("folder") == Why::Newer(None) && why("b.txt") == Why::Taken && why("c.txt") == Why::Taken, "{r:?}");
    if let Why::Beside(p) = why("a.txt") { assert_eq!(std::fs::read(p).unwrap(), b"one"); }
    // Nothing else is there but that one.
    let mut now = w.state();
    assert!(now.remove("a (earlier).txt").is_some());
    assert_eq!(was, now);
}
#[test]
fn many_names_at_once() {
    let w = Work::new("names");
    for i in 0..40 { w.file(&format!("Bild {i}.jpg"), &format!("picture {i}")); }
    w.file("Case.txt", "c");
    let was = w.state();
    // Each gets the name of the next, the last that of the first; one changes only its capitals.
    let mut pairs: Vec<(PathBuf, PathBuf)> = (0..40).map(|i| (w.path(&format!("Bild {i}.jpg")), w.path(&format!("Bild {}.jpg", (i + 1) % 40)))).collect();
    pairs.push((w.path("Case.txt"), w.path("case.txt")));
    let mut k = w.keep();
    let mut wrong = pairs.clone();
    wrong[7].0 = w.path("missing one");
    let e = k.move_all(&wrong, false).unwrap_err();
    assert!(e.contains("missing one"), "{e}");
    wrong[7] = (w.path("Bild 7.jpg"), w.path("Bild 3.jpg"));
    assert!(k.move_all(&wrong, false).unwrap_err().contains("two would be called"));
    assert_eq!(was, w.state());
    k.move_all(&pairs, false).unwrap();
    let now = w.state();
    assert!((0..40).all(|i| now[&format!("Bild {}.jpg", (i + 1) % 40)].ends_with(&format!("picture {i}"))) && now.contains_key("case.txt") && now.len() == 41);
    // One that is held by a program: then none is moved.
    let held = hold(&w.path("Bild 30.jpg"));
    let e = k.move_all(&pairs[..40], false).unwrap_err();
    assert!(e.contains("Nothing was moved") && e.contains("Bild 30"), "{e}");
    assert_eq!(now, w.state());
    drop(held);
    assert_eq!(k.end().unwrap().changes.len(), 41);
    w.all_back(&was);
}
#[test]
fn read_only_links_and_long_names() {
    let w = Work::new("odd");
    let (ro, a) = (w.file("ro.txt", "fixed"), w.file("a.txt", "one"));
    std::fs::hard_link(&a, w.path("a again.txt")).unwrap();
    disk::mark(&ro, 1).unwrap();
    w.d.file("outside/precious.txt", "p");
    w.file("folder/x", "x");
    w.d.junction("work/folder/link", &w.d.path("outside"));
    let mut deep = w.path("deep");
    for _ in 0..8 { deep = deep.join("a folder with a rather long name, forty letters"); }
    let was = w.state();
    let mut k = w.keep();
    assert!(k.write(&ro, b"x").unwrap_err().contains("read-only"));
    k.write(&a, b"both names").unwrap();
    assert_eq!(std::fs::read(w.path("a again.txt")).unwrap(), b"both names");
    k.write(&deep.join("x.txt"), b"deep").unwrap();
    k.move_to(&ro, &w.path("ro 2.txt"), false).unwrap();
    k.copy(&w.path("folder"), &w.path("folder 2"), false).unwrap();
    assert!(disk::at(&w.path("folder 2/link")).unwrap().unwrap().is_link);
    k.remove(&w.path("folder 2")).unwrap();
    k.remove(&w.path("folder")).unwrap();
    assert!(w.d.path("outside/precious.txt").exists());
    assert!(k.write(&w.undo.join("x"), b"x").is_err());
    assert!(k.move_to(&w.path("deep"), &w.path("deep/er"), false).is_err() && k.copy(&a, &a, true).is_err());
    k.end().unwrap();
    w.all_back(&was);
    assert_eq!(std::fs::read(w.path("a again.txt")).unwrap(), b"one");
    disk::mark(&ro, 0x80).unwrap();
}
/// Only asked, for the answer is all that stands between a wrong script and these.
#[test]
fn what_is_never_taken_as_a_whole() {
    let home = paths::home();
    for p in [PathBuf::from(r"C:\"), home.clone(), home.parent().unwrap().into(), std::env::var_os("SystemRoot").unwrap().into()].into_iter().chain(crate::own_folders()) { assert!(paths::is_whole_place(&p), "{}", p.display()); }
    for p in [home.join("some folder of theirs"), PathBuf::from(r"C:\some folder"), std::env::temp_dir().join("x")] { assert!(!paths::is_whole_place(&p), "{}", p.display()); }
}
/// The same place goes by several names. Only folders of the test's own, and only asked.
#[test]
fn a_main_folder_by_its_other_names() {
    let w = Work::new("names of one");
    w.file("some place with a long name/of theirs/x", "x");
    let main = [w.path("some place with a long name/of theirs")];
    w.d.junction("work/over", &w.path("some place with a long name"));
    let short = { use std::os::windows::ffi::OsStringExt; let (from, mut b) = (disk::wide(&main[0]), [0u16; 512]); let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(windows::core::PCWSTR(from.as_ptr()), Some(&mut b)) } as usize; PathBuf::from(std::ffi::OsString::from_wide(&b[..n])) };
    for p in [main[0].clone(), w.path("SOME PLACE with a long name"), w.path(""), w.path("over/of theirs"), disk::raw(&main[0]), short] { println!("{}", p.display()); assert!(paths::is_one_of(&p, &main), "{}", p.display()); }
    // The link itself is only a link.
    for p in [w.path("over"), w.path("some place with a long name/of theirs/x"), w.undo.clone(), w.path("nothing")] { assert!(!paths::is_one_of(&p, &main), "{}", p.display()); }
}
#[test]
fn a_record_of_0_17() {
    let w = Work::new("old");
    let (a, m, n) = (w.file("a.txt", "new contents"), w.file("moved.txt", "m"), w.file("made.txt", "made"));
    let id = "0123456789abcdef0123456789abcdef";
    let place = w.undo.join(id);
    std::fs::create_dir(&place).unwrap();
    std::fs::write(place.join("0"), "old contents").unwrap();
    std::fs::write(place.join("1"), "was deleted").unwrap();
    let text = |p: &Path| Json::from(p.to_string_lossy().into_owned()).to_string();
    let change = |kind: i32, path: &str, now: &Path, print: Option<String>, kept: Option<&str>| {
        let i = disk::at(now).unwrap().unwrap_or_default();
        format!(r#"{{"Kind":{kind},"Path":{},"Now":{},"Key":{{"Drive":{},"Id":{}}},"Size":{},"Written":{},"Print":{},"Kept":{}}}"#, text(&w.path(path)), text(now), i.key.drive, i.key.id, i.size, i.written, print.map_or("null".into(), |p| format!("\"{p}\"")), kept.map_or("null".into(), |k| text(&place.join(k))))
    };
    let i = disk::at(&n).unwrap().unwrap();
    let print = disk::print(&n, [(n.as_path(), false, i.size, i.written)].into_iter());
    let all = [change(0, "gone folder", &w.path("gone folder"), None, None), change(1, "before.txt", &m, None, None), change(2, "made.txt", &n, Some(print), None), change(3, "a.txt", &a, None, Some("0")), change(4, "gone.txt", &w.path("gone.txt"), None, Some("1"))].join(",");
    std::fs::write(place.join("undo.json"), format!(r#"{{"Title":"Sort it","At":"{}","Folder":{},"Changes":[{all}],"Left":2,"IsBlind":false}}"#, wf_base::time::iso(wf_base::time::now()).unwrap(), text(&place))).unwrap();
    let k = kept(&w.undo);
    assert_eq!((k[0].title.as_str(), k[0].more_left, told(&k[0].changes)), ("Sort it", 2, texts(&["gone gone folder", "gone gone.txt", "moved before.txt moved.txt", "new made.txt", "other a.txt"])));
    let r = undo(&w.undo, id, &Stop::new()).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok()), "{r:?}");
    let s = w.state();
    assert!(s["gone folder"] == "folder" && s["before.txt"].ends_with(" m") && s["a.txt"].ends_with("old contents") && s["gone.txt"].ends_with("was deleted") && s.len() == 4, "{s:?}");
}
/// A command has moved a file to another disk that was too large to be copied beforehand: here it is gone and there it is new, and that one is all there is of it.
#[test]
fn what_may_be_the_only_one_is_not_taken_away() {
    let w = Work::new("only");
    for is_gone in [true, false] {
        let (from, to, other, own) = (w.path("Holiday.mp4"), w.path("Backup/Holiday.mp4"), w.file("list.txt", "before"), w.path("report.txt"));
        std::fs::create_dir_all(w.path("Backup")).unwrap();
        let mut k = w.keep();
        k.write(&other, b"after").unwrap();
        k.write(&own, b"written by Windfall").unwrap();
        // Copied first, and the other thrown away in a later step.
        std::fs::write(&to, "the whole film").unwrap();
        k.note(Changed::New(to.clone()));
        if is_gone { k.note(Changed::Gone(from)); }
        // Made after that, so it is nothing of what went.
        let later = w.path("later.txt");
        std::fs::write(&later, "made later").unwrap();
        k.note(Changed::New(later.clone()));
        k.end().unwrap();
        let r = w.undo_last();
        assert!(std::fs::read_to_string(&other).unwrap() == "before" && !own.exists() && !later.exists(), "{r:?}");
        assert_eq!(to.exists(), is_gone, "{r:?}");
        if is_gone { assert!(r.iter().any(|(c, r)| matches!((c, r), (Changed::New(p), Err(Why::Only)) if *p == to)) && r.iter().any(|x| x.1 == Err(Why::NoCopy)), "{r:?}"); assert!(kept(&w.undo).is_empty()); std::fs::remove_file(&to).unwrap(); }
    }
}
/// The same with real commands and a file of 9 MB that lies on another disk than the copies, so that it can have none (WF_OTHER_DISK, a folder there).
#[test]
fn a_large_file_that_a_command_moves_from_another_disk_is_never_lost() {
    let Some(other) = std::env::var_os("WF_OTHER_DISK").map(PathBuf::from) else { return };
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    for (i, (script, is_replaced)) in [("Move-Item '{f}' '{t}'", false), ("Copy-Item '{f}' '{t}'; Remove-Item '{f}'", false), ("Move-Item '{f}' '{t}'; Set-Content '{f}' 'smaller'", true), ("Move-Item '{f}' '{o}'\nMove-Item '{o}' '{t}'", false)].into_iter().enumerate() {
        let w = Work::new("other-disk");
        let there = other.join(format!("wf {} {i}", std::process::id()));
        std::fs::create_dir_all(&there).unwrap();
        let (from, to, small) = (there.join("Holiday.mp4"), w.path("Holiday.mp4"), w.file("note.txt", "small"));
        std::fs::write(&from, vec![7u8; 9 << 20]).unwrap();
        let mut k = w.keep();
        k.before(&[w.path(""), there.clone()]);
        // In two commands: what the first made is thrown away by the second, and what that made is all there is now.
        let line = script.replace("{f}", &from.to_string_lossy()).replace("{t}", &to.to_string_lossy()).replace("{o}", &there.join("once more.mp4").to_string_lossy()) + &format!("; Set-Content '{}' 'changed'", small.display());
        let mut s = None;
        for line in line.lines() {
            if s.is_some() { k.before(&[w.path(""), there.clone()]); }
            let r = crate::run(&crate::Command { line, folder: None, quiet: Duration::from_secs(60), most: Duration::from_secs(60), input: None }, &Stop::new(), &mut |_| {}).unwrap();
            assert_eq!(r.code, 0, "{r:?}");
            s = Some(k.seen_all());
        }
        assert!(from.exists() == is_replaced && size(&to) == 9 << 20);
        let id = k.end().unwrap().id;
        println!("{i}: {s:?}\n{:?}", notes::record(&w.undo, &id).unwrap().lost_at);
        let r = w.undo_last();
        assert!(size(&to) == 9 << 20 && r.iter().any(|(c, r)| matches!((c, r), (Changed::New(p), Err(Why::Only)) if *p == to)), "{i}: {s:?}\n{r:?}");
        assert_eq!(std::fs::read_to_string(&small).unwrap(), "small");
        std::fs::remove_dir_all(&there).unwrap();
    }
}
/// Not all was seen on a disk without a bin: what is new there is taken away, and lies with the copies for its three days however much comes after it.
#[test]
fn what_is_taken_away_unseen_stays_three_days() {
    let w = Work::new("unseen");
    let new = w.path("@photos/a.jpg");
    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    std::fs::write(&new, "theirs").unwrap();
    let mut k = w.keep();
    k.note(Changed::New(new.clone()));
    let id = k.end().unwrap().id;
    let j = w.undo.join(&id).join("undo.json");
    std::fs::write(&j, std::fs::read_to_string(&j).unwrap().replace("\"IsBlind\": false", "\"IsBlind\": true")).unwrap();
    assert!(notes::record(&w.undo, &id).unwrap().is_blind);
    let r = w.undo_last();
    let lies = || std::fs::read_dir(w.undo.join(&id)).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(notes::THEIRS_IS)).map(|e| std::fs::read_to_string(e.path()).unwrap()).collect::<Vec<_>>()).unwrap_or_default();
    assert!(r.iter().all(|x| x.1.is_ok()) && !new.exists() && lies() == ["theirs"], "{r:?} {:?}", lies());
    for i in 0..102 { let mut k = w.keep(); k.write(&w.path(&format!("{i}")), b"x").unwrap(); k.end().unwrap(); }
    tidy(&w.undo);
    assert_eq!(lies(), ["theirs"]);
    // The days count from when it was undone.
    w.older(&id, 4.0);
    tidy(&w.undo);
    assert_eq!(lies(), ["theirs"]);
    let t = notes::record(&w.undo, &id).unwrap().tried.unwrap();
    let iso = |t| wf_base::time::iso(t).unwrap();
    std::fs::write(&j, std::fs::read_to_string(&j).unwrap().replace(&iso(t), &iso(t - 4.0 * 86_400_000.0))).unwrap();
    tidy(&w.undo);
    assert!(lies().is_empty());
}
/// What came of a file that came of a lost one may be all there is now; and what the request made itself and threw away again is no loss.
#[test]
fn what_came_of_a_lost_one_stays_too() {
    let w = Work::new("came of");
    let mut k = w.keep();
    for (gone, made, at) in [(Some("film.mp4"), "film (1).mp4", 2), (None, "film.mkv", 2)] {
        let p = w.path(made);
        std::fs::write(&p, "the film").unwrap();
        k.note(Changed::New(p));
        if let Some(g) = gone { k.note(Changed::Gone(w.path(g))); }
        assert_eq!(k.lost_at(), at);
    }
    // As if the program had ended there: the notes know it too.
    let id = w.broken_off(k);
    assert_eq!(notes::record(&w.undo, &id).unwrap().lost_at, 2);
}
/// "Invoice #42.pdf" is a name, and no piece of a file that holds many.
#[test]
fn a_copy_may_have_any_name() {
    let w = Work::new("number sign");
    for name in ["Invoice #42.pdf", "C# notes.docx", "a#1+x.txt"] {
        let of = w.file(name, "before");
        let mut k = w.keep();
        let copy = k.place().unwrap().join(format!("1798771772000-0 {name}"));
        std::fs::copy(&of, &copy).unwrap();
        k.copied(&of, &copy).unwrap();
        std::fs::write(&of, "after that").unwrap();
        k.end().unwrap();
        let r = w.undo_last();
        assert!(r.iter().all(|x| x.1.is_ok()) && std::fs::read_to_string(&of).unwrap() == "before", "{name}: {r:?}");
    }
}
/// What was thrown away on a disk without a bin lies only with the copies, and stays there for its three days however much comes after it.
#[test]
fn what_no_bin_would_take_goes_by_its_days_alone() {
    let w = Work::new("no bin");
    let old = w.file("old.txt", "theirs");
    let mut k = w.keep();
    k.remove(&old).unwrap();
    let id = k.end().unwrap().id;
    // As it is noted where there is none.
    let at = w.undo.join(&id).join("7");
    let j = w.undo.join(&id).join("undo.json");
    let n = notes::record(&w.undo, &id).unwrap().notes[0].now.clone();
    std::fs::copy(&n, &at).unwrap();
    std::fs::write(&j, std::fs::read_to_string(&j).unwrap().replace(&n.to_string_lossy().replace('\\', "\\\\"), &at.to_string_lossy().replace('\\', "\\\\"))).unwrap();
    assert_eq!(notes::record(&w.undo, &id).unwrap().notes[0].now, at);
    for i in 0..102 { let mut k = w.keep(); k.write(&w.path(&format!("{i}")), b"x").unwrap(); k.end().unwrap(); }
    tidy(&w.undo);
    assert!(at.exists() && kept(&w.undo).iter().any(|k| k.id == id));
    w.older(&id, 4.0);
    tidy(&w.undo);
    assert!(!at.exists());
}
#[test]
fn a_hundred_requests_and_three_days() {
    let w = Work::new("tidy");
    for i in 0..103 { let mut k = w.keep(); k.write(&w.path(&format!("{i}")), b"x").unwrap(); k.end().unwrap(); std::thread::sleep(Duration::from_millis(3)); }
    assert_eq!(kept(&w.undo).len(), 103);
    let mut open = w.keep();
    open.write(&w.path("open"), b"x").unwrap();
    tidy(&w.undo);
    let k = kept(&w.undo);
    assert_eq!((k.len(), k[0].changes.clone()), (100, vec![Changed::New(w.path("102"))]));
    for r in &k[..3] { w.older(&r.id, 4.0); }
    // The first is somebody's who still points to it; the undoing of the second was begun and could not be ended.
    let held = hold(&w.path("101"));
    let r = undo(&w.undo, &k[1].id, &Stop::new()).unwrap();
    assert!(matches!(&r[..], [(_, Err(Why::Busy(_)))]), "{r:?}");
    drop(held);
    tidy_but(&w.undo, std::slice::from_ref(&k[0].id));
    let there = |id: &str| kept(&w.undo).iter().any(|r| r.id == id);
    assert_eq!([there(&k[0].id), there(&k[1].id), there(&k[2].id), there(&k[3].id)], [true, true, false, true]);
    // They take no room from the others: 97 of the last days are left, and these two.
    assert_eq!(kept(&w.undo).len(), 99);
    tidy(&w.undo);
    assert_eq!([there(&k[0].id), there(&k[1].id)], [false, true]);
    assert!(undo(&w.undo, &k[1].id, &Stop::new()).unwrap().iter().all(|r| r.1.is_ok()) && !w.path("101").exists());
    // Its files are back, and a document of the same request is not: it can be tried again still.
    let note = w.undo.join(&k[1].id).join("office.json");
    std::fs::write(&note, r#"{"Documents": [{"Name": "a", "Changed": true}]}"#).unwrap();
    tidy(&w.undo);
    assert!(note.exists());
    std::fs::write(&note, r#"{"Documents": [{"Name": "a", "Changed": true, "End": {"Back": true}}]}"#).unwrap();
    tidy(&w.undo);
    assert!(!w.undo.join(&k[1].id).exists());
    assert_eq!(open.end().unwrap().changes.len(), 1);
}
#[test]
fn undone_in_two_goes() {
    let w = Work::new("goes");
    let (a, b) = (w.file("a.txt", "one"), w.file("b.txt", "two"));
    let was = w.state();
    let mut k = w.keep();
    k.write(&a, b"x").unwrap();
    k.write(&b, b"y").unwrap();
    let id = k.end().unwrap().id;
    let s = Stop::new();
    s.set();
    assert!(undo(&w.undo, &id, &s).unwrap().iter().all(|r| r.1 == Err(Why::Stopped)));
    let held = hold(&a);
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(matches!(r.iter().find(|r| r.0 == Changed::Other(a.clone())).unwrap().1, Err(Why::Busy(_))) && r.iter().any(|r| r.0 == Changed::Other(b.clone()) && r.1.is_ok()), "{r:?}");
    drop(held);
    w.all_back(&was);
    assert!(notes::record(&w.undo, "../x").is_err() && undo(&w.undo, "nothing", &Stop::new()).is_err());
}

/// One like the other in size and time took its place, and what has the name of the first now goes only in the round after.
#[test]
fn over_one_that_looks_the_same() {
    let w = Work::new("same");
    let (a, b) = (w.file("a", "first"), w.file("sub/a", "other"));
    let time = std::fs::metadata(&a).unwrap().modified().unwrap();
    std::fs::File::options().write(true).open(&b).unwrap().set_modified(time).unwrap();
    let was = w.state();
    let mut k = w.keep();
    k.before(&[w.path("")]);
    std::fs::rename(&a, &b).unwrap();
    std::fs::create_dir(&a).unwrap();
    let r = { k.seen(); k.end().unwrap() };
    assert!(r.left.is_empty(), "{r:?}");
    w.all_back(&was);
    // The same by the request itself: a copy of the same file in the place of a copy.
    let mut k = w.keep();
    k.copy(&w.path("sub"), &w.path("two"), false).unwrap();
    k.copy(&b, &w.path("two"), true).unwrap();
    k.copy(&b, &w.path("sub/b"), false).unwrap();
    k.move_to(&w.path("sub/b"), &b, true).unwrap();
    k.end().unwrap();
    w.all_back(&was);
}

/// First by the request, then along with a folder, then gone by other hands: the first copy is enough for all of it.
#[test]
fn ours_under_another_name() {
    let w = Work::new("ours");
    for n in ["a/1", "a/2", "b/c", "gone/1"] { w.file(n, n); }
    let was = w.state();
    let mut k = w.keep();
    k.write(&w.path("a/1"), b"changed").unwrap();
    k.folder(&w.path("a/new")).unwrap();
    k.move_to(&w.path("a"), &w.path("b/a"), false).unwrap();
    k.before(&[w.path("")]);
    std::fs::write(w.path("b/a/new/x"), "x").unwrap();
    std::fs::remove_file(w.path("b/a/1")).unwrap();
    k.seen();
    k.before(&[w.path("")]);
    std::fs::rename(w.path("b"), w.path("d")).unwrap();
    std::fs::write(w.path("d/a/new/y"), "y").unwrap();
    std::fs::remove_file(w.path("d/a/new/x")).unwrap();
    std::fs::write(w.path("d/a/2"), "by others").unwrap();
    k.seen();
    k.write(&w.path("d/c"), b"by the request").unwrap();
    k.before(&[w.path("")]);
    // Moved and written in at once, and then written in by the request.
    std::fs::rename(w.path("d/c"), w.path("c2")).unwrap();
    std::fs::write(w.path("c2"), "by others").unwrap();
    k.write(&w.path("c2"), b"by the request again").unwrap();
    std::fs::rename(w.path("c2"), w.path("d/c")).unwrap();
    // New in the place of one that is gone, and moved away.
    std::fs::remove_dir_all(w.path("gone")).unwrap();
    std::fs::create_dir(w.path("gone")).unwrap();
    std::fs::rename(w.path("gone"), w.path("d/a/new/gone")).unwrap();
    std::fs::rename(w.path("d"), w.path("e")).unwrap();
    for n in ["e/c", "e/a/2"] { std::fs::write(w.path(n), "once more").unwrap(); }
    std::fs::remove_file(w.path("e/c")).unwrap();
    k.seen();
    let r = k.end().unwrap();
    assert!(r.left.is_empty() && !r.is_blind, "{r:?}");
    w.all_back(&was);
}

/// Each waits for the other to come back or to go away.
#[test]
fn folders_that_change_places_with_what_is_in_them() {
    use std::fs::*;
    for how in 0..9 {
        let w = Work::new(&format!("places{how}"));
        for n in ["a/1", "a/b/2", "a/b/c/3", "d/b/2", "d/b/c/4"] { w.file(n, n); }
        let was = w.state();
        let mut k = w.keep();
        k.before(&[w.path("")]);
        match how {
            0 => { rename(w.path("a"), w.path("x")).unwrap(); rename(w.path("x/b"), w.path("a")).unwrap(); }
            1 => { rename(w.path("a/b"), w.path("x")).unwrap(); remove_dir_all(w.path("a")).unwrap(); rename(w.path("x"), w.path("a")).unwrap(); }
            // The same names in the one that takes its place.
            2 => { remove_dir_all(w.path("a")).unwrap(); rename(w.path("d"), w.path("a")).unwrap(); }
            3 => { remove_dir_all(w.path("a")).unwrap(); rename(w.path("d"), w.path("a")).unwrap(); write(w.path("a/1"), "new").unwrap(); }
            // Moved and written in, and then gone.
            5 => { rename(w.path("a/1"), w.path("d/1")).unwrap(); write(w.path("d/1"), "new").unwrap(); k.seen(); k.before(&[w.path("")]); remove_file(w.path("d/1")).unwrap(); }
            // In a new one that has its name.
            6 => { create_dir_all(w.path("x/y")).unwrap(); rename(w.path("a"), w.path("x/a")).unwrap(); rename(w.path("x"), w.path("a")).unwrap(); }
            7 => { create_dir_all(w.path("x/y")).unwrap(); rename(w.path("a/b"), w.path("x/b")).unwrap(); remove_dir_all(w.path("a")).unwrap(); rename(w.path("x"), w.path("a")).unwrap(); }
            4 => { rename(w.path("a"), w.path("x")).unwrap(); remove_file(w.path("x/1")).unwrap(); write(w.path("x/1"), "new").unwrap(); rename(w.path("x"), w.path("d/a")).unwrap(); }
            _ => { rename(w.path("a"), w.path("x")).unwrap(); rename(w.path("x/b/c"), w.path("a")).unwrap(); rename(w.path("x/b"), w.path("a/c")).unwrap(); rename(w.path("x"), w.path("a/c/b")).unwrap(); }
        }
        k.seen();
        let r = k.end().unwrap();
        assert!(r.left.is_empty() && !r.is_blind, "{r:?}");
        w.all_back(&was);
    }
}

/// What stepped aside for it has its name back when somebody has put something in there since, so that it cannot be done.
#[test]
fn aside_for_nothing() {
    let w = Work::new("aside");
    w.file("a/1", "a/1");
    let mut k = w.keep();
    k.before(&[w.path("")]);
    std::fs::create_dir(w.path("x")).unwrap();
    std::fs::rename(w.path("a"), w.path("x/a")).unwrap();
    std::fs::rename(w.path("x"), w.path("a")).unwrap();
    k.seen();
    let r = k.end().unwrap();
    w.file("a/theirs", "newer");
    let now = w.state();
    let u = undo(&w.undo, &r.id, &Stop::new()).unwrap();
    assert!(u.iter().all(|(_, r)| r.is_err()) && w.state() == now, "{}\n{}", w.short(&u), differ(&now, &w.state()));
    // When that is out of the way it goes.
    std::fs::remove_file(w.path("a/theirs")).unwrap();
    undo(&w.undo, &r.id, &Stop::new()).unwrap();
    assert_eq!(std::fs::read(w.path("a/1")).unwrap(), b"a/1");
}

/// Copied there, and only then away from here.
#[test]
fn from_one_disk_to_another() {
    let w = Work::new("two disks");
    for (n, t) in [("a.txt", "one"), ("b.txt", "two"), ("c.txt", "three"), ("sub/d.txt", "four"), ("sub/deep/e.txt", "five"), ("1", "1"), ("2", "2")] { w.file(n, t); }
    std::fs::write(w.path("sub/big"), "0123456789abcdef".repeat(400_000)).unwrap();
    std::fs::create_dir_all(w.path("@old/deep")).unwrap();
    for n in ["@b.txt", "@x.txt", "@y.txt", "@old/1", "@old/deep/2", "@1", "@2"] { std::fs::write(w.path(n), n).unwrap(); }
    w.d.junction("work/sub/leads out", &w.path("@old"));
    disk::mark(&w.path("a.txt"), 0x1).unwrap();
    disk::mark(&w.path("sub/d.txt"), 0x3).unwrap();
    let was = w.state();
    let mut k = w.keep();
    k.move_to(&w.path("a.txt"), &w.path("@"), false).unwrap();
    assert!(k.move_to(&w.path("b.txt"), &w.path("@b.txt"), false).unwrap_err().contains("already something called"));
    k.move_to(&w.path("b.txt"), &w.path("@b.txt"), true).unwrap();
    k.move_to(&w.path("sub"), &w.path("@sub 2"), false).unwrap();
    k.copy(&w.path("@sub 2"), &w.path("back again"), false).unwrap();
    k.write(&w.path("@x.txt"), b"by the request").unwrap();
    k.write(&w.path("@x.txt"), b"by the request, and again").unwrap();
    k.remove(&w.path("@y.txt")).unwrap();
    k.remove(&w.path("@old")).unwrap();
    // Each to where the other is, over two disks.
    k.move_all(&[(w.path("1"), w.path("@2")), (w.path("@2"), w.path("2")), (w.path("2"), w.path("@1")), (w.path("@1"), w.path("1"))], false).unwrap();
    let read = |n: &str| std::fs::read_to_string(w.path(n)).unwrap();
    assert_eq!(["@a.txt", "@b.txt", "@sub 2/deep/e.txt", "back again/d.txt", "1", "2", "@1", "@2"].map(read), ["one", "two", "five", "four", "@1", "@2", "2", "1"]);
    assert_eq!([disk::at(&w.path("@a.txt")), disk::at(&w.path("@sub 2/d.txt"))].map(|f| f.unwrap().unwrap().attributes & 3), [1, 3]);
    assert!(!w.path("sub").exists() && !w.path("@old").exists() && disk::at(&w.path("@sub 2/leads out")).unwrap().unwrap().is_link);
    assert!(!w.state().keys().any(|k| k.contains('~')), "{:?}", w.state());
    let r = k.end().unwrap();
    println!("{}", w.noted(&r.id));
    w.all_back(&was);
    assert_eq!(disk::at(&w.path("sub/d.txt")).unwrap().unwrap().attributes & 3, 3);
}
/// Somebody works in it while it is copied to another disk: that must not go with the original.
#[test]
fn written_in_while_it_is_copied() {
    let w = Work::new("while");
    for i in 0..300 { w.file(&format!("a/{i:03}.txt"), "x"); }
    std::fs::create_dir(w.path("@")).unwrap();
    let has = |up: &Path| std::fs::read_dir(up).is_ok_and(|r| r.flatten().any(|e| std::fs::read_dir(e.path()).is_ok_and(|r| r.count() > 1)));
    // Not before the first of them has been copied, and long before the last.
    let write_when = |up: PathBuf, file: PathBuf| std::thread::spawn(move || { while !has(&up) { std::thread::yield_now(); } std::fs::write(file, "newer").unwrap(); });
    let mut k = w.keep();
    let t = write_when(w.path("@"), w.path("a/000.txt"));
    let e = k.move_to(&w.path("a"), &w.path("@a"), false).unwrap_err();
    t.join().unwrap();
    assert!(e.contains("somebody else changed"), "{e}");
    assert_eq!((std::fs::read(w.path("a/000.txt")).unwrap(), std::fs::read_dir(w.path("@")).unwrap().count(), std::fs::read_dir(w.path("")).unwrap().count()), (b"newer".to_vec(), 0, 1));
    // With nobody there it goes, and then the same when it is taken away for good, and when it is put back.
    k.move_to(&w.path("a"), &w.path("@a"), false).unwrap();
    let place = k.place().unwrap();
    let t = write_when(place, w.path("@a/000.txt"));
    let e = k.remove(&w.path("@a")).unwrap_err();
    t.join().unwrap();
    assert!(e.contains("somebody else changed"), "{e}");
    assert_eq!((std::fs::read(w.path("@a/000.txt")).unwrap(), std::fs::read_dir(w.path("@a")).unwrap().count()), (b"newer".to_vec(), 300));
    let was = w.state();
    k.remove(&w.path("@a")).unwrap();
    k.end().unwrap();
    let r = w.undo_last();
    assert!(r.iter().all(|(_, r)| r.is_ok()), "{r:?}");
    assert_eq!(w.state().into_iter().filter(|(k, _)| k.ends_with(".txt")).map(|(k, v)| (format!("@{k}"), v)).collect::<BTreeMap<_, _>>(), was.into_iter().filter(|(k, _)| k.ends_with(".txt")).collect());
}

/// There is a copy, but somebody wrote in it after that was made.
#[test]
fn only_what_there_is_a_copy_of_is_replaced() {
    let w = Work::new("known");
    let (p, new) = (w.file("a.txt", "one"), w.file("new", "by the request"));
    let f = disk::at(&p).unwrap().unwrap();
    std::fs::write(&p, "newer").unwrap();
    let e = disk::replace_known(&p, &new, &w.path("out"), &f, &Stop::new()).unwrap_err();
    assert_eq!((disk::code(&e), std::fs::read(&p).unwrap(), w.path("out").exists()), (1006, b"newer".to_vec(), false));
    assert_eq!(disk::code(&disk::to_write(&p, &f).unwrap_err()), 1006);
    disk::replace_known(&p, &new, &w.path("out"), &disk::at(&p).unwrap().unwrap(), &Stop::new()).unwrap();
    assert_eq!((std::fs::read(&p).unwrap(), std::fs::read_dir(w.path("")).unwrap().count()), (b"by the request".to_vec(), 1));
}

/// A folder made by one command, and by a later one emptied, changed, moved out of or taken away: it goes all the same, and what was there before
/// in its place comes back as it was.
#[test]
fn made_first_and_then_changed_by_others() {
    use std::fs::*;
    type Do = fn(&Work);
    let made: [Do; 2] = [|w| { create_dir_all(w.path("n/e")).unwrap(); write(w.path("n/a"), "a").unwrap(); write(w.path("n/b"), "b").unwrap(); }, |w| { create_dir(w.path("n")).unwrap(); rename(w.path("old"), w.path("n/e")).unwrap(); write(w.path("n/a"), "a").unwrap(); write(w.path("n/b"), "b").unwrap(); }];
    let then: [(&str, Do); 8] = [
        ("all gone", |w| remove_dir_all(w.path("n")).unwrap()),
        ("one gone", |w| remove_file(w.path("n/a")).unwrap()),
        ("one gone, a folder out", |w| { remove_file(w.path("n/a")).unwrap(); rename(w.path("n/e"), w.path("out")).unwrap(); }),
        ("one gone, a file out", |w| { remove_file(w.path("n/a")).unwrap(); rename(w.path("n/b"), w.path("out")).unwrap(); }),
        ("one gone, another new", |w| { remove_file(w.path("n/a")).unwrap(); write(w.path("n/c"), "c").unwrap(); }),
        ("one gone, called otherwise", |w| { remove_file(w.path("n/a")).unwrap(); rename(w.path("n"), w.path("m")).unwrap(); }),
        ("one gone, one written in", |w| { remove_file(w.path("n/a")).unwrap(); write(w.path("n/b"), "more").unwrap(); }),
        ("one gone, one of before in", |w| { remove_file(w.path("n/a")).unwrap(); rename(w.path("x"), w.path("n/x")).unwrap(); }),
    ];
    let mut bad = Vec::new();
    for (i, m) in made.iter().enumerate() { for (name, t) in &then { for between in 0..4 {
        let w = Work::new("first");
        w.file("old/1", "1");
        w.file("x", "x");
        let was = w.state();
        let mut k = w.keep();
        k.before(&[w.path("")]);
        m(&w);
        // The request does something itself in between, in there or elsewhere, and the watching goes on or begins anew.
        if between < 2 { k.seen(); } else { k.write(&w.path("elsewhere"), b"by the request").unwrap(); }
        if between % 2 == 1 { k.write(&w.path("n/b"), b"by the request").unwrap(); k.write(&w.path("n/d"), b"by the request").unwrap(); }
        if between < 2 { k.before(&[w.path("")]); }
        t(&w);
        k.seen();
        let r = k.end().unwrap();
        let noted = w.noted(&r.id);
        let r = undo(&w.undo, &r.id, &Stop::new()).unwrap();
        if was != w.state() { bad.push(format!("{i} {name} {between}: {}\n{}\n{noted}", differ(&was, &w.state()), w.short(&r))); }
    } } }
    assert!(bad.is_empty(), "{} are not right\n{}", bad.len(), bad.join("\n"));
}

/// A folder that was made and taken away, and then another one gets its name, with the same names in it.
#[test]
fn another_by_the_name_of_a_new_one() {
    for by_others in [false, true] {
        let w = Work::new("namesake");
        std::fs::create_dir_all(w.path("a/n/x")).unwrap();
        std::fs::create_dir(w.path("c")).unwrap();
        let was = w.state();
        let mut k = w.keep();
        k.write(&w.path("c/n/x"), b"by the request").unwrap();
        k.remove(&w.path("c")).unwrap();
        if by_others { k.before(&[w.path("")]); std::fs::rename(w.path("a"), w.path("c")).unwrap(); k.seen(); } else { k.move_to(&w.path("a"), &w.path("c"), false).unwrap(); }
        k.end().unwrap();
        let r = w.undo_last();
        assert!(was == w.state() && r.iter().all(|(_, r)| r.is_ok()), "{by_others}: {}\n{}", differ(&was, &w.state()), w.short(&r));
    }
}
/// It was there when the request took it away again, and somebody has written in it before that is undone: it stays lying there, and that is told.
#[test]
fn what_stays_is_told_though_it_came_to_nothing() {
    let w = Work::new("stays");
    std::fs::create_dir(w.path("c")).unwrap();
    let mut k = w.keep();
    k.write(&w.path("c/n/x"), b"by the request").unwrap();
    k.remove(&w.path("c")).unwrap();
    let r = k.end().unwrap();
    // In the recycle bin, or where the copies are.
    let lies = notes::record(&w.undo, &r.id).unwrap().notes.into_iter().find(|n| n.kind == notes::Kind::Back).unwrap().now;
    std::fs::write(lies.join("n/x"), "by somebody, later").unwrap();
    let r = w.undo_last();
    assert_eq!(r.iter().filter(|(_, r)| r.is_err()).map(|(c, r)| (c.clone(), r.clone())).collect::<Vec<_>>(), [(Changed::New(w.path("c/n")), Err(Why::Newer(None)))]);
    assert_eq!(std::fs::read_to_string(w.path("c/n/x")).unwrap(), "by somebody, later");
}

/// Numbers that look like chance and are the same each time.
pub(crate) struct Dice(pub u64);
impl Dice { pub fn next(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n.max(1) as u64) as usize } }
/// Something that may be there or not, in a small world where everything soon stands in the way of everything else, and "a" is "A" to Windows.
fn some(d: &mut Dice) -> String { (0..=d.next(3)).map(|_| ["a", "b", "c", "d", "E", "A", "e"][d.next(7)]).collect::<Vec<_>>().join("/") }
/// The same on one of two disks, when there are two.
pub(crate) fn some_of(w: &Work, d: &mut Dice) -> PathBuf { let n = some(d); w.path(&if w.d.path("other disk").is_dir() && d.next(2) == 0 { format!("@{n}") } else { n }) }
fn world(w: &Work, d: &mut Dice) {
    for _ in 0..12 { let p = some_of(w, d); if d.next(4) == 0 { let _ = std::fs::create_dir_all(&p); } else { let _ = std::fs::create_dir_all(p.parent().unwrap()); let _ = std::fs::write(&p, "x".repeat(d.next(50))); } }
}
fn by_keep(k: &mut Keep, w: &Work, d: &mut Dice) {
    let (a, b) = (some_of(w, d), some_of(w, d));
    let what = d.next(7);
    let r = match what { 0 | 1 => k.write(&a, "y".repeat(d.next(60)).as_bytes()), 2 | 3 => k.move_to(&a, &b, d.next(2) == 0).map(|_| ()), 4 => k.copy(&a, &b, d.next(2) == 0).map(|_| ()), 5 => k.remove(&a), _ => k.folder(&a) };
    if std::env::var_os("WF_SHOW").is_some() { eprintln!("own {} {} {} {r:?}", ["write", "write", "move", "move", "copy", "remove", "folder"][what], a.display(), b.display()); }
}
/// In the test's own folder only: `Work::path` leads nowhere else.
fn by_others(w: &Work, d: &mut Dice) {
    let (a, b) = (some_of(w, d), some_of(w, d));
    let what = d.next(8);
    // From one disk to the other they copy.
    if (2..=4).contains(&what) && disk::is_other(&a) != disk::is_other(&b) { if a.is_file() && std::fs::copy(&a, &b).is_ok() { let _ = std::fs::remove_file(&a); } return; }
    let r = match what { 0 | 1 => std::fs::write(&a, "z".repeat(d.next(70))), 2..=4 => std::fs::rename(&a, &b), 5 => std::fs::copy(&a, &b).map(|_| ()), 6 => if a.is_dir() { std::fs::remove_dir_all(&a) } else { std::fs::remove_file(&a) }, _ => std::fs::create_dir_all(&a) };
    if std::env::var_os("WF_SHOW").is_some() { eprintln!("others {} {} {} {r:?}", ["write", "write", "rename", "rename", "rename", "copy", "remove", "folder"][what], a.display(), b.display()); }
}
pub(crate) fn number(name: &str, else_: u64) -> u64 { std::env::var(name).ok().and_then(|r| r.parse().ok()).unwrap_or(else_) }
#[test]
fn whatever_is_done_comes_back() { by_chance("chance", false); }
#[test]
fn whatever_is_done_on_two_disks_comes_back() { by_chance("chances", true); }
fn by_chance(name: &str, are_two: bool) {
    let first = number("WF_FIRST", 1);
    let until = std::time::Instant::now() + Duration::from_secs(number("WF_SECONDS", 3600));
    for seed in first..first + number("WF_RUNS", 60) {
        if std::time::Instant::now() > until { println!("up to {seed}"); break; }
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let w = Work::new(name);
        if are_two { std::fs::create_dir(w.path("@")).unwrap(); }
        world(&w, &mut d);
        let was = w.state();
        let mut k = w.keep();
        for _ in 0..1 + d.next(4) {
            if d.next(2) == 0 { for _ in 0..1 + d.next(6) { by_keep(&mut k, &w, &mut d); } continue; }
            k.before(&if are_two { vec![w.path(""), w.path("@")] } else { vec![w.path("")] });
            for _ in 0..1 + d.next(10) { by_others(&w, &mut d); if d.next(5) == 0 { by_keep(&mut k, &w, &mut d); } }
            k.seen();
        }
        let changed = w.state();
        let Some(r) = k.end() else { assert!(was == changed, "{seed}: {}", differ(&was, &changed)); continue };
        assert!(r.left.is_empty() && !r.is_blind, "{seed}: {r:?}\n{}", w.noted(&r.id));
        let noted = w.noted(&r.id);
        let r = undo(&w.undo, &r.id, &Stop::new()).unwrap();
        let now = w.state();
        assert!(was == now, "{seed}: {}\n{}\n{noted}\n{was:?}\n{changed:?}", differ(&was, &now), w.short(&r));
    }
}
/// Broken off, and then somebody goes on working there before it is undone.
#[test]
fn what_is_done_after_the_end_is_theirs() {
    if let Some(dir) = std::env::var_os("WF_TRIAL").map(PathBuf::from) {
        assert!(disk::is_in(&dir, &disk::plain(&std::env::temp_dir().canonicalize().unwrap())) && dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wf-files-after-")));
        let w = std::mem::ManuallyDrop::new(Work { undo: dir.join("undo"), d: Folder(dir) });
        let mut k = std::mem::ManuallyDrop::new(w.keep());
        k.write(&w.path("own"), b"by the request").unwrap();
        k.before(&[w.path("")]);
        for n in ["a", "b"] { std::fs::write(w.path(n), "by the command").unwrap(); }
        std::fs::remove_file(w.path("c")).unwrap();
        std::fs::rename(w.path("d"), w.path("other")).unwrap();
        for n in ["new", "new too"] { std::fs::create_dir(w.path(n)).unwrap(); std::fs::write(w.path(&format!("{n}/x")), "by the command").unwrap(); }
        std::thread::sleep(Duration::from_millis(100));
        println!("ready");
        std::thread::sleep(Duration::from_secs(20));
        return;
    }
    use std::io::Read;
    let w = Work::new("after");
    for n in ["a", "b", "c", "d", "e", "f", "g", "own"] { std::fs::write(w.path(n), format!("before {n}")).unwrap(); }
    let mut c = std::process::Command::new(std::env::current_exe().unwrap()).args(["what_is_done_after_the_end_is_theirs", "--nocapture", "--test-threads", "1"]).env("WF_TRIAL", &w.d.0).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let (mut out, mut seen) = (c.stdout.take().unwrap(), String::new());
    while !seen.contains("ready") { let mut b = [0u8; 64]; let n = out.read(&mut b).unwrap(); assert!(n > 0, "{seen}"); seen.push_str(&String::from_utf8_lossy(&b[..n])); }
    c.kill().unwrap();
    c.wait().unwrap();
    std::thread::sleep(Duration::from_millis(2500));
    // Of these the request has touched the first two and the last.
    for n in ["a", "e", "new/x"] { std::fs::write(w.path(n), "by the person, later").unwrap(); }
    std::fs::rename(w.path("f"), w.path("called by the person")).unwrap();
    let k = kept(&w.undo).remove(0);
    let told = |n: &str| k.changes.iter().any(|c| matches!(c, Changed::Other(p) | Changed::Gone(p) | Changed::New(p) | Changed::Moved(p, _) if *p == w.path(n)));
    for (n, is) in [("a", true), ("b", true), ("c", true), ("d", true), ("e", false), ("f", false), ("g", false), ("own", true), ("new", true), ("new too", true)] { assert_eq!(told(n), is, "{n}: {:?}", k.changes); }
    let mut r: Vec<_> = undo(&w.undo, &k.id, &Stop::new()).unwrap().into_iter().filter(|(_, r)| r.is_err()).collect();
    r.sort_by_key(|(c, _)| format!("{c:?}"));
    assert!(matches!(&r[..], [(Changed::New(n), Err(Why::Newer(_))), (Changed::Other(a), Err(Why::Beside(_)))] if *n == w.path("new") && *a == w.path("a")), "{r:?}");
    for (n, is) in [("a", "by the person, later"), ("b", "before b"), ("c", "before c"), ("d", "before d"), ("e", "by the person, later"), ("called by the person", "before f"), ("g", "before g"), ("own", "before own"), ("new/x", "by the person, later")] { assert_eq!(std::fs::read_to_string(w.path(n)).ok().as_deref(), Some(is), "{n}"); }
    assert!(!w.path("new too").exists());
}
#[test]
fn ended_in_the_middle() {
    if let Some(dir) = std::env::var_os("WF_TRIAL").map(PathBuf::from) {
        // The one that is ended. It works in the folder of the test that started it and nowhere else.
        assert!(disk::is_in(&dir, &disk::plain(&std::env::temp_dir().canonicalize().unwrap())) && dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wf-files-ended-")));
        let w = std::mem::ManuallyDrop::new(Work { undo: dir.join("undo"), d: Folder(dir) });
        let mut d = Dice(number("WF_SEED", 1));
        let mut k = std::mem::ManuallyDrop::new(w.keep());
        println!("ready");
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < until { if d.next(3) == 0 { k.before(&if w.path("@").is_dir() { vec![w.path(""), w.path("@")] } else { vec![w.path("")] }); for _ in 0..d.next(10) { by_others(&w, &mut d); if d.next(6) == 0 { by_keep(&mut k, &w, &mut d); } } k.seen(); } else { by_keep(&mut k, &w, &mut d); } }
        return;
    }
    let (first, runs, mut off) = (number("WF_FIRST", 1), number("WF_RUNS", 12), 0);
    let until = std::time::Instant::now() + Duration::from_secs(number("WF_SECONDS", 3600));
    for seed in first..first + runs {
        if std::time::Instant::now() > until { println!("up to {seed}, off {off}"); break; }
        use std::io::Read;
        let mut d = Dice(seed * 7919 + 13);
        let w = Work::new("ended");
        if seed % 2 == 0 { std::fs::create_dir(w.path("@")).unwrap(); }
        world(&w, &mut d);
        let was = w.state();
        let mut c = std::process::Command::new(std::env::current_exe().unwrap()).args(["ended_in_the_middle", "--nocapture", "--test-threads", "1"]).env("WF_TRIAL", &w.d.0).env("WF_SEED", (seed * 31 + 7).to_string()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut out = c.stdout.take().unwrap();
        let mut seen = String::new();
        while !seen.contains("ready") { let mut b = [0u8; 64]; let n = out.read(&mut b).unwrap(); assert!(n > 0, "{seen}"); seen.push_str(&String::from_utf8_lossy(&b[..n])); }
        std::thread::sleep(Duration::from_millis(5 + d.next(120) as u64));
        c.kill().unwrap();
        c.wait().unwrap();
        let changed = w.state();
        let line = std::fs::read_dir(&w.undo).unwrap().flatten().next().map(|e| std::fs::read_to_string(e.path().join("notes.jsonl")).unwrap_or_default()).unwrap_or_default();
        let line = line.lines().rev().take(6).collect::<Vec<_>>().join("\n");
        let Some(k) = kept(&w.undo).into_iter().next() else {
            // Ended before a word of it was told: then it may be called otherwise, but is there.
            let now = w.state();
            if was != now { off += 1; }
            assert!(was.values().all(|v| now.values().any(|n| n == v)), "{seed}: {}", differ(&was, &now));
            continue
        };
        let noted = w.noted(&k.id);
        let r = undo(&w.undo, &k.id, &Stop::new()).unwrap();
        let now = w.state();
        if was == now { continue; }
        // The last thing that somebody else did may not have been told before the end came. Then a name may be wrong, but nothing is lost.
        let with_copies = w.state_of(&w.d.0);
        let have: Vec<&String> = with_copies.values().collect();
        let is_told = |k: &str| r.iter().any(|(c, r)| r.is_err() && matches!(c, Changed::Gone(p) | Changed::Other(p) if disk::is_in(&w.path(k), p)));
        let lost: Vec<_> = was.iter().filter(|(k, v)| !have.contains(v) && !is_told(k)).collect();
        println!("{seed}: not all in its place\n{}", differ(&was, &now));
        off += 1;
        assert!(lost.is_empty() && !now.keys().any(|k| k.contains('~')), "{seed}: {}\n{}\n{noted}\n{was:?}\n{changed:?}\n{line}", differ(&was, &now), w.short(&r));
    }
    // Measured: 8 of 620.
    assert!(off * 10 <= runs + 10, "{off} of {runs}");
}
#[test]
fn the_largest_come_first_when_that_is_asked() {
    let d = std::env::temp_dir().join(format!("wf-by-{}", std::process::id()));
    std::fs::create_dir_all(d.join("in")).unwrap();
    for (n, size) in [("b.txt", 10), ("a.txt", 3000), ("in/c.txt", 200)] { std::fs::write(d.join(n), vec![b'x'; size]).unwrap(); }
    let names = |by: crate::By, most: usize| crate::list_by(&format!("{}\\*.txt", d.display()), true, by, most, &Stop::new()).unwrap().iter().map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert_eq!((names(crate::By::Large, 9), names(crate::By::Large, 1), names(crate::By::Name, 9)), (vec!["a.txt".to_string(), "c.txt".into(), "b.txt".into()], vec!["a.txt".to_string()], vec!["a.txt".to_string(), "b.txt".into(), "c.txt".into()]));
    std::fs::remove_dir_all(&d).unwrap();
}
/// As long, and with the same time: only what is in it tells.
#[test]
fn written_over_in_the_same_moment() {
    let w = Work::new("same-moment");
    let p = w.file("config.ini", "mode=on ");
    let mut k = w.keep();
    k.write(&p, b"mode=off").unwrap();
    let when = std::fs::metadata(&p).unwrap().modified().unwrap();
    std::fs::write(&p, "mode=ask").unwrap();
    std::fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    k.end();
    std::fs::write(w.path("config (earlier).ini"), "theirs").unwrap();
    // It is over after the first time, and gives the same when it is asked for again.
    let id = kept(&w.undo).first().unwrap().id.clone();
    for _ in 0..2 {
        let r = undo(&w.undo, &id, &Stop::new()).unwrap();
        assert!(matches!(&r[..], [(_, Err(Why::Beside(b)))] if disk::same(b, &w.path("config (earlier 2).ini"))), "{r:?}");
        assert_eq!((std::fs::read(&p).unwrap(), std::fs::read(w.path("config (earlier 2).ini")).unwrap(), std::fs::read(w.path("config (earlier).ini")).unwrap()), (b"mode=ask".to_vec(), b"mode=on ".to_vec(), b"theirs".to_vec()));
    }
    assert!(!w.path("config (earlier 3).ini").exists());
}

/// What is made whole beside its place first: new, over something, and into a folder that is there. All of it or nothing, and back as it was.
#[test]
fn made_beside_and_laid_in_place() {
    let w = Work::new("made");
    for (n, t) in [("there/a.txt", "one"), ("there/sub/b.txt", "two"), ("old.zip", "old")] { w.file(n, t); }
    let was = w.state();
    let mut k = w.keep();
    let two = |p: &Path, _: &Stop| -> Result<(), String> { for (n, t) in [("a.txt", "A"), ("sub/c.txt", "C"), ("new/d.txt", "D")] { let f = p.join(n); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap(); } Ok(()) };
    let one = |p: &Path, _: &Stop| std::fs::write(p, "zip").map_err(|e| e.to_string());
    assert!(k.made(&w.path("there"), false, two).unwrap_err().contains("a.txt is there already"));
    assert!(k.made(&w.path("old.zip"), false, one).unwrap_err().contains("already something called"));
    assert!(k.made(&w.path("there"), true, one).unwrap_err().contains("is a folder"));
    assert_eq!(k.made(&w.path("x/y.zip"), false, |p, _| { std::fs::write(p, "half").unwrap(); Err("no room".into()) }).unwrap_err(), "no room");
    assert!(w.state() == was || differ(&was, &w.state()).trim() == "+ x: folder", "{}", differ(&was, &w.state()));
    k.made(&w.path("there"), true, two).unwrap();
    k.made(&w.path("old.zip"), true, one).unwrap();
    k.made(&w.path("whole"), false, two).unwrap();
    k.made(&w.path("z/new.zip"), false, one).unwrap();
    let now = w.state();
    for (n, t) in [("there\\a.txt", "A"), ("there\\sub\\b.txt", "two"), ("there\\sub\\c.txt", "C"), ("there\\new\\d.txt", "D"), ("old.zip", "zip"), ("whole\\new\\d.txt", "D"), ("z\\new.zip", "zip")] { assert!(now.get(n).is_some_and(|s| s.contains(t)), "{n}: {:?}", now.get(n)); }
    assert!(!now.keys().any(|n| n.contains('~')), "{now:?}");
    k.end().unwrap();
    w.all_back(&was);
}

/// What it is that says it: something else that is as long, written at the same time.
fn write_as_if(p: &Path, text: &str) { let f = std::fs::File::options().write(true).open(p).unwrap(); let at = f.metadata().unwrap().modified().unwrap(); std::os::windows::fs::FileExt::seek_write(&f, text.as_bytes(), 0).unwrap(); f.set_modified(at).unwrap(); }

#[test]
fn a_stick_in_somebodys_pocket_is_waited_for() {
    let w = Work::new("stick");
    let (stick, pocket) = (w.d.path("stick"), w.d.path("pocket"));
    for (n, t) in [("a.txt", "one"), ("b.txt", "two"), ("c.txt", "three"), ("sub/d.txt", "four")] { w.d.file(&format!("stick/{n}"), t); }
    let was = (w.state(), w.state_of(&stick));
    let on = |n: &str| stick.join(n.replace('/', "\\"));
    let mut k = w.keep();
    k.write(&on("a.txt"), b"one more").unwrap();
    k.write(&on("new.txt"), b"new").unwrap();
    k.write(&w.path("own.txt"), b"new here").unwrap();
    k.move_to(&on("b.txt"), &on("sub/b2.txt"), false).unwrap();
    k.move_to(&on("sub/d.txt"), &w.path("d.txt"), false).unwrap();
    k.remove(&on("c.txt")).unwrap();
    k.folder(&on("made/of")).unwrap();
    let id = k.end().unwrap().id;
    let left = w.state_of(&stick);
    std::fs::rename(&stick, &pocket).unwrap();
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    // What lies here goes back, and of the others none is said to be gone or to be as it was.
    assert!(r.iter().all(|(c, r)| if *c == Changed::New(w.path("own.txt")) { r.is_ok() } else { *r == Err(Why::Away(stick.clone())) }) && r.len() == 7, "{}", w.short(&r));
    assert!(!stick.exists() && !w.path("own.txt").exists() && w.path("d.txt").exists() && w.state_of(&pocket) == left);
    assert!(kept(&w.undo).iter().any(|k| k.id == id && k.changes.len() == 6));
    // A folder that is not there on a disk that is there is only that.
    assert!(disk::at(&w.path("not/there")).unwrap().is_none() && disk::at(&on("a.txt")).is_err());
    std::fs::rename(&pocket, &stick).unwrap();
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok()) && (w.state(), w.state_of(&stick)) == was, "{}{}", w.short(&r), differ(&was.1, &w.state_of(&stick)));
    assert!(kept(&w.undo).is_empty());
}
/// A letter goes to whichever stick is put in next.
#[test]
fn another_stick_by_the_same_letter_is_not_it() {
    let w = Work::new("another-stick");
    let on = |n: &str| w.d.path("stick").join(n);
    let a = w.d.file("stick/a.txt", "one");
    let mut k = w.keep();
    k.write(&a, b"one more").unwrap();
    k.write(&on("new.txt"), b"new").unwrap();
    let id = k.end().unwrap().id;
    let (j, drive) = (w.undo.join(&id).join("undo.json"), disk::at(&a).unwrap().unwrap().key.drive);
    let text = std::fs::read_to_string(&j).unwrap();
    let as_another = text.replace(&format!("\"Drive\": {drive}"), &format!("\"Drive\": {}", drive ^ 2));
    assert_ne!(text, as_another);
    std::fs::write(&j, as_another).unwrap();
    let was = w.state_of(&w.d.path("stick"));
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(r.len() == 2 && r.iter().all(|r| r.1 == Err(Why::Away(w.d.path("stick")))) && was == w.state_of(&w.d.path("stick")), "{}", w.short(&r));
}
/// Broken off on its way from one disk to the other it has only the number that it had on the first: that does not make the second one another disk.
#[test]
fn on_its_way_to_another_disk() {
    let w = Work::new("on-its-way");
    let (a, b) = (w.d.file("stick/a.txt", "one"), w.d.path("other disk/stick/a.txt"));
    std::fs::create_dir_all(b.parent().unwrap()).unwrap();
    let (key, there) = (disk::at(&a).unwrap().unwrap().key, disk::at(b.parent().unwrap()).unwrap().unwrap().key);
    assert_ne!(key.drive, there.drive);
    let mut n = notes::Note::new(notes::Kind::Back, &a, &b, 1);
    n.key = key;
    let away = |n: &notes::Note, p: &Path| crate::back::Disks::of([n].into_iter(), &w.undo).away(p, None);
    assert_eq!([away(&n, &a), away(&n, &b)], [None, None]);
    // When it has arrived it is known which disk that was.
    n.was = Some(notes::Was { key, size: 3, written: 1 });
    n.key.drive ^= 6;
    assert_eq!([away(&n, &a), away(&n, &b)], [None, Some(b.parent().unwrap().into())]);
    // Where the notes lie themselves it is never another one: a folder there may lead to another disk.
    let (mut c, own) = (notes::Note::new(notes::Kind::New, &w.path("c"), &w.path("c"), 1), w.path("c"));
    c.key.drive = key.drive ^ 6;
    assert_eq!(away(&c, &own), None);
}
#[test]
fn what_was_broken_off_waits_for_its_stick() {
    let w = Work::new("broken-stick");
    let (stick, pocket) = (w.d.path("stick"), w.d.path("pocket"));
    let a = w.d.file("stick/a.txt", "one");
    let b = w.file("b.txt", "two");
    let was = (w.state(), w.state_of(&stick));
    let mut k = w.keep();
    k.write(&a, b"one more").unwrap();
    k.write(&b, b"two more").unwrap();
    k.write(&stick.join("new.txt"), b"new").unwrap();
    let id = w.broken_off(k);
    let j = w.undo.join(&id).join("notes.jsonl");
    // The last one was about to get its name: nobody has written down that it did.
    let text = std::fs::read_to_string(&j).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let last = lines.iter().rposition(|l| l.contains("Unsure")).unwrap();
    assert!(lines[last].contains("new.txt"));
    std::fs::write(&j, lines[..=last].join("\n") + "\n").unwrap();
    let (text, changed) = (std::fs::read(&j).unwrap(), (w.state(), w.state_of(&stick)));
    std::fs::rename(&stick, &pocket).unwrap();
    let k = kept(&w.undo);
    assert!(k.len() == 1 && k[0].id == id && k[0].changes.len() >= 2, "{k:?}");
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(!r.is_empty() && r.iter().all(|r| r.1 == Err(Why::Away(stick.clone()))), "{}", w.short(&r));
    tidy(&w.undo);
    assert!(!clear_titles(&w.undo));
    assert!(std::fs::read(&j).unwrap() == text && !w.undo.join(&id).join("undo.json").exists() && (w.state(), w.state_of(&pocket)) == changed);
    std::fs::rename(&pocket, &stick).unwrap();
    assert_eq!(told(&kept(&w.undo)[0].changes), texts(&["other a.txt", "other b.txt", "new new.txt"]));
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok()) && (w.state(), w.state_of(&stick)) == was, "{}", w.short(&r));
}
/// Somebody else had a copy taken and was at work on the file when the stick was taken out, and then the request came to its end.
#[test]
fn ended_while_its_stick_was_away() {
    let w = Work::new("end-stick");
    let (stick, pocket) = (w.d.path("stick"), w.d.path("pocket"));
    let a = w.d.file("stick/a.txt", "one");
    let was = w.state_of(&stick);
    let mut k = w.keep();
    let copy = k.place().unwrap().join("own");
    std::fs::copy(&a, &copy).unwrap();
    k.copied(&a, &copy).unwrap();
    std::fs::write(&a, "one more").unwrap();
    std::fs::rename(&stick, &pocket).unwrap();
    let r = k.end().unwrap();
    assert_eq!(r.changes, [Changed::Other(a.clone())]);
    assert!(kept(&w.undo).len() == 1 && undo(&w.undo, &r.id, &Stop::new()).unwrap().iter().all(|r| r.1 == Err(Why::Away(stick.clone()))));
    std::fs::rename(&pocket, &stick).unwrap();
    let r = undo(&w.undo, &r.id, &Stop::new()).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok()) && w.state_of(&stick) == was, "{}{}", w.short(&r), differ(&was, &w.state_of(&stick)));
}
/// As long as it was, and written at the same time, as far as the clock of files tells: only what is in it says that it is somebody's later work.
#[test]
fn what_looks_the_same_and_is_not_stays() {
    let w = Work::new("looks");
    let long = |c: &str| c.repeat(300_000);
    let from = w.file("from.txt", &long("x"));
    let huge = w.path("huge.bin");
    std::fs::File::create(&huge).unwrap().set_len((64 << 20) + 5).unwrap();
    // One after the other is changed by somebody after the request.
    for name in ["written.txt", "over.txt", "copy.txt", "huge copy.bin", "noted.txt", "open.txt", "moved in/lone.txt"] {
        w.file("over.txt", "aaaa");
        w.file("open.txt", "aaaa");
        let mut k = w.keep();
        k.write(&w.path("written.txt"), b"bbbb").unwrap();
        k.write(&w.path("over.txt"), b"bbbb").unwrap();
        k.copy(&from, &w.path("copy.txt"), false).unwrap();
        k.copy(&huge, &w.path("huge copy.bin"), false).unwrap();
        let copy = k.place().unwrap().join("own");
        std::fs::copy(w.path("open.txt"), &copy).unwrap();
        k.copied(&w.path("open.txt"), &copy).unwrap();
        std::fs::write(w.path("open.txt"), "bbbb").unwrap();
        std::fs::write(w.path("noted.txt"), "bbbb").unwrap();
        k.note(Changed::New(w.path("noted.txt")));
        std::fs::create_dir_all(w.path("moved in")).unwrap();
        k.write(&w.path("moved in/lone.txt"), b"bbbb").unwrap();
        let id = k.end().unwrap().id;
        let p = w.path(name);
        write_as_if(&p, "MINE");
        let theirs = std::fs::read(&p).unwrap();
        let held = hold_whole(&p);
        // Nobody can read it at this moment: then it is not said to be theirs, nor is it touched.
        let r = undo(&w.undo, &id, &Stop::new()).unwrap();
        let of = |r: &[(Changed, Result<(), Why>)]| r.iter().find(|(c, _)| matches!(c, Changed::New(x) | Changed::Other(x) if *x == p)).unwrap().1.clone();
        assert!(matches!(of(&r), Err(Why::Busy(_))), "{name}: {}", w.short(&r));
        drop(held);
        let r = undo(&w.undo, &id, &Stop::new()).unwrap();
        assert!(matches!(of(&r), Err(Why::Newer(_) | Why::Beside(_))) && std::fs::read(&p).unwrap() == theirs, "{name}: {}", w.short(&r));
        assert!(r.iter().all(|(c, r)| r.is_ok() || matches!(c, Changed::New(x) | Changed::Other(x) if *x == p)), "{name}: {}", w.short(&r));
        for n in ["written.txt", "copy.txt", "huge copy.bin", "noted.txt", "moved in/lone.txt"] { assert_eq!(w.path(n).exists(), n == name, "{n}"); let _ = std::fs::remove_file(w.path(n)); }
        for e in std::fs::read_dir(w.path("")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("(earlier)")) { assert_eq!(std::fs::read(e.path()).unwrap(), b"aaaa"); std::fs::remove_file(e.path()).unwrap(); }
    }
}
fn hold_whole(p: &Path) -> std::fs::File { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap() }
/// A whole folder is known by its names, sizes and times. The clock of a stick goes on every two seconds, so there it takes what is in the files too.
#[test]
fn written_twice_in_the_same_moment_on_a_stick() {
    let w = Work::new("coarse");
    let on = |n: &str| w.d.path("stick").join(n.replace('/', "\\"));
    std::fs::create_dir(w.d.path("stick")).unwrap();
    for is_theirs in [true, false] {
        let mut k = w.keep();
        for n in ["made/a.txt", "made/of/b.txt"] { k.write(&on(n), b"bbbb").unwrap(); }
        let r = k.end().unwrap();
        assert_eq!(r.changes, [Changed::New(on("made"))]);
        if is_theirs { write_as_if(&on("made/of/b.txt"), "MINE"); }
        let r = undo(&w.undo, &r.id, &Stop::new()).unwrap();
        assert!(if is_theirs { r[0].1 == Err(Why::Newer(None)) && std::fs::read(on("made/of/b.txt")).unwrap() == b"MINE" } else { r[0].1.is_ok() && !on("made").exists() }, "{}", w.short(&r));
        let _ = disk::delete_all(&on("made"));
    }
}
#[test]
fn as_long_as_windows_counts() {
    let w = Work::new("long");
    let name = |n: usize| "å".repeat(n);
    assert_eq!(disk::long(&PathBuf::from(format!("C:\\{}", name(100)))), 103);
    assert_eq!(paths::whole_path(&format!("C:\\{}", name(255))).unwrap().as_os_str().len(), 3 + 510);
    assert!(paths::whole_path(&format!("C:\\x\\{}\\y.txt", name(256))).unwrap_err().contains("too long"));
    let was = w.state();
    let mut k = w.keep();
    assert!(k.write(&w.path(&format!("{}.txt", name(252))), b"x").unwrap_err().contains("too long"));
    k.write(&w.path(&format!("{}.txt", name(251))), b"x").unwrap();
    k.end().unwrap();
    w.all_back(&was);
}
#[test]
fn the_words_go_and_the_way_back_stays() {
    let w = Work::new("titles");
    let a = w.file("a.txt", "one");
    let was = w.state();
    let mut k = w.keep();
    k.write(&a, b"two").unwrap();
    let id = k.end().unwrap().id;
    assert_eq!(kept(&w.undo)[0].title, "a trial");
    let held = notes::hold_for_undo(&w.undo.join(&id)).unwrap();
    assert!(!clear_titles(&w.undo) && kept(&w.undo)[0].title == "a trial");
    notes::let_go(&w.undo.join(&id), held);
    assert!(clear_titles(&w.undo) && kept(&w.undo)[0].title.is_empty() && !std::fs::read_to_string(w.undo.join(&id).join("undo.json")).unwrap().contains("a trial"));
    w.all_back(&was);
}

// --- with somebody else at work: these look on, and run on a computer that is there for trying

fn is_env(p: &Path) -> bool { p.extension().is_some_and(|e| e == "env") }
#[test]
fn stood_for_or_asked_about() {
    let w = Work::new("stands");
    for (n, t) in [("small.txt", "one"), ("sub/x.txt", "two"), ("sub/deep/y.txt", "three"), ("keys/k.env", "secret"), ("large/big.bin", ""), ("large/note.txt", "four"), ("way/z.txt", "five")] { w.file(n, t); }
    std::fs::write(w.path("one.bin"), vec![7u8; 1 << 20]).unwrap();
    std::fs::write(w.path("large/big.bin"), vec![7u8; (8 << 20) + 1]).unwrap();
    std::fs::create_dir(w.d.path("elsewhere")).unwrap();
    w.d.junction("work/way/on", &w.d.path("elsewhere"));
    std::fs::write(w.path("way/on/far.txt"), "x").unwrap();
    std::fs::create_dir(w.path("shut")).unwrap();
    let shut = hold_whole(&w.file("shut/s.txt", "x"));
    let mut k = w.keep();
    k.spare(is_env);
    let not = |k: &Keep, n: &str| k.not_kept(&[w.path(n)]).first().map(|n| (n.which.strip_prefix(w.path("")).unwrap().to_string_lossy().replace('\\', "/"), n.why));
    let is = |n: &str, why: Bare| Some((n.to_string(), why));
    // Nobody looks yet.
    assert_eq!([not(&k, "small.txt"), not(&k, "not there.txt")], [is("small.txt", Bare::Unread), is("not there.txt", Bare::Unread)]);
    k.before(&[w.path("small.txt"), w.path("one.bin"), w.path("large/big.bin"), w.path("")]);
    for n in ["small.txt", "one.bin", "not there.txt", "not/there/either.txt", "sub", "sub/x.txt", "large/note.txt", "large/*.txt", "*.txt", "sub/*", "sub/*.t?t", "way/z.txt", "one.b*"] { let want = if n == "*.txt" { is("shut/s.txt", Bare::Unread) } else { None }; assert_eq!(not(&k, n), want, "{n}"); }
    for (n, which, why) in [("large/big.bin", "large/big.bin", Bare::Large), ("large", "large/big.bin", Bare::Large), ("large/*", "large/big.bin", Bare::Large), ("b*.bin", "large/big.bin", Bare::Large), ("la*", "large/big.bin", Bare::Large), ("keys/k.env", "keys/k.env", Bare::Spared), ("keys", "keys/k.env", Bare::Spared), ("shut/s.txt", "shut/s.txt", Bare::Unread), ("way", "way/on", Bare::Unread), ("way/on", "way/on", Bare::Unread), ("way/on/far.txt", "way/on/far.txt", Bare::Unread)] { assert_eq!(not(&k, n), is(which, why), "{n}"); }
    // With a pattern in the middle everything from there on counts.
    assert!(not(&k, "").is_some() && not(&k, "larg?/*.txt").is_some());
    // Several at once: only those that have to be asked about come back, each by the name it was given.
    let r = k.not_kept(&[w.path("small.txt"), w.path("large"), w.path("one.bin")]);
    assert!(r.len() == 1 && r[0].named == w.path("large") && r[0].which == w.path("large/big.bin"), "{r:?}");
    // Nobody looks there.
    assert_eq!(k.not_kept(&[w.d.path("elsewhere/new.txt")])[0].why, Bare::Unread);
    drop(shut);
    k.look_away();
    assert!(k.end().is_none());
}
/// The person goes on working while the question stands there. That is theirs, and is what the command finds and what comes back.
#[test]
fn what_they_do_while_the_question_stands_is_theirs() {
    let w = Work::new("question");
    for (n, t) in [("a.txt", "one"), ("b.txt", "two"), ("c.txt", "three"), ("e.txt", "aaaa")] { w.file(n, t); }
    let mut k = w.keep();
    k.before(&[w.path("")]);
    assert!(k.not_kept(&[w.path("a.txt")]).is_empty());
    write_as_if(&w.path("e.txt"), "MINE");
    std::fs::write(w.path("a.txt"), "one by hand").unwrap();
    std::fs::write(w.path("d.txt"), "new by hand").unwrap();
    std::fs::rename(w.path("c.txt"), w.path("c2.txt")).unwrap();
    k.forget();
    assert!(k.not_kept(&[w.path("a.txt"), w.path("d.txt"), w.path("c2.txt"), w.path("")]).is_empty(), "{:?}", k.not_kept(&[w.path("a.txt"), w.path("d.txt"), w.path("c2.txt"), w.path("")]));
    let was = w.state();
    for n in ["a.txt", "d.txt", "c2.txt", "e.txt"] { std::fs::write(w.path(n), "by the command").unwrap(); }
    std::fs::remove_file(w.path("b.txt")).unwrap();
    let s = k.seen_all();
    assert_eq!((told(&s.kept), s.left.len(), s.is_blind), (texts(&["other a.txt", "other d.txt", "other c2.txt", "other e.txt", "gone b.txt"]), 0, false));
    k.end().unwrap();
    w.all_back(&was);
    // And when the answer was no, nothing of it is the request's.
    let mut k = w.keep();
    k.before(&[w.path("")]);
    std::fs::write(w.path("a.txt"), "again by hand").unwrap();
    k.look_away();
    assert!(k.end().is_none() && kept(&w.undo).is_empty());
    let id = { let mut k = w.keep(); k.before(&[w.path("")]); std::fs::write(w.path("a.txt"), "and again").unwrap(); k.look_away(); std::thread::sleep(Duration::from_millis(20)); w.broken_off(k) };
    assert!(kept(&w.undo).iter().all(|k| k.id != id));
}
#[test]
fn seen_and_told_apart() {
    let w = Work::new("apart");
    for (n, t) in [("a.txt", "one"), ("k.env", "secret"), ("k2.env", "secret too")] { w.file(n, t); }
    std::fs::write(w.path("big.bin"), vec![7u8; (8 << 20) + 1]).unwrap();
    let mut k = w.keep();
    k.spare(is_env);
    k.before(&[w.path("k.env"), w.path("")]);
    // No copy of what holds keys lies anywhere, nor has it got a second name.
    let is_copied = || std::fs::read_dir(&w.undo).unwrap().flatten().flat_map(|e| std::fs::read_dir(e.path()).unwrap().flatten()).any(|e| std::fs::read(e.path()).is_ok_and(|b| b.windows(6).any(|x| x == b"secret")));
    assert!(!is_copied() && disk::at(&w.path("k.env")).unwrap().unwrap().links == 1);
    std::fs::write(w.path("a.txt"), "two").unwrap();
    std::fs::write(w.path("new.txt"), "new").unwrap();
    std::fs::write(w.path("k.env"), "another secret").unwrap();
    std::fs::remove_file(w.path("k2.env")).unwrap();
    std::fs::File::options().write(true).open(w.path("big.bin")).unwrap().set_len(3).unwrap();
    let s = k.seen_all();
    assert_eq!((told(&s.kept), told(&s.left), s.is_blind), (texts(&["other a.txt", "new new.txt"]), texts(&["other k.env", "gone k2.env", "other big.bin"]), false));
    assert!(!is_copied());
    // What the request writes itself is kept all the same.
    k.write(&w.path("k.env"), b"a third secret").unwrap();
    assert!(is_copied());
    let r = k.end().unwrap();
    assert!(!r.is_blind && r.left.len() + r.more_left == 3, "{r:?}");
}
#[test]
fn made_by_a_command_and_changed_since() {
    let w = Work::new("since");
    for name in ["new.txt", "old.txt"] {
        w.file("old.txt", "aaaa");
        let mut k = w.keep();
        k.before(&[w.path("")]);
        for n in ["new.txt", "old.txt"] { std::fs::write(w.path(n), "bbbb").unwrap(); }
        assert_eq!(told(&k.seen_all().kept), texts(&["new new.txt", "other old.txt"]));
        let id = k.end().unwrap().id;
        write_as_if(&w.path(name), "MINE");
        let r = undo(&w.undo, &id, &Stop::new()).unwrap();
        assert!(std::fs::read(w.path(name)).unwrap() == b"MINE" && r.iter().filter(|r| r.1.is_err()).count() == 1, "{}", w.short(&r));
        let _ = std::fs::remove_file(w.path("new.txt"));
    }
}
/// Whatever is done to what was stood for, it comes back. What was not is only asked about, and nobody promises anything.
#[test]
fn what_is_stood_for_comes_back_whatever_is_done() {
    let (first, until) = (number("WF_FIRST", 1), std::time::Instant::now() + Duration::from_secs(number("WF_SECONDS", 3600)));
    let (mut stood, mut asked) = (0, 0);
    for seed in first..first + number("WF_RUNS", 12) {
        if std::time::Instant::now() > until { break; }
        let mut d = Dice(seed * 7919 + 17);
        let w = Work::new("whatever");
        let names: Vec<String> = (0..12).map(|i| format!("{}f{i}.txt", ["", "a/", "a/b/", "c/"][d.next(4)])).collect();
        for n in &names { let long = [0, 5, 3000, 200_000, 300_000, 2 << 20, (8 << 20) + 1][d.next(7)]; w.file(n, ""); std::fs::write(w.path(n), vec![b'a' + d.next(20) as u8; long]).unwrap(); }
        for n in ["a", "a/b", "c"] { std::fs::create_dir_all(w.path(n)).unwrap(); }
        let was = w.state();
        let mut k = w.keep();
        k.before(&[w.path("")]);
        let all: Vec<PathBuf> = names.iter().map(|n| w.path(n)).chain(["a", "a/b", "c"].map(|n| w.path(n))).collect();
        let not: Vec<PathBuf> = k.not_kept(&all).into_iter().map(|n| n.named).collect();
        let (to, no): (Vec<&PathBuf>, Vec<&PathBuf>) = all.iter().partition(|p| !not.contains(p));
        (stood, asked) = (stood + to.len(), asked + no.len());
        for p in to {
            if !p.exists() { continue; }
            if p.is_dir() { match d.next(3) { 0 => { let _ = std::fs::remove_dir_all(p); } 1 => { let _ = std::fs::rename(p, w.path(&format!("moved{}", d.next(1000)))); } _ => {} } continue; }
            match d.next(7) {
                0 => std::fs::remove_file(p).unwrap(),
                1 => std::fs::write(p, "over").unwrap(),
                2 => write_as_if(p, "o"),
                3 => std::fs::rename(p, p.with_extension("other")).unwrap(),
                4 => { std::fs::write(p.with_extension("tmp"), "laid in its place").unwrap(); std::fs::rename(p.with_extension("tmp"), p).unwrap(); }
                5 => { std::fs::File::options().write(true).open(p).unwrap().set_len(1).unwrap(); std::fs::rename(p, w.path(&format!("gone{}", d.next(1000)))).unwrap(); }
                _ => { std::fs::copy(p, p.with_extension("copy")).unwrap(); std::fs::remove_file(p).unwrap(); }
            }
        }
        let s = k.seen_all();
        if k.end().is_none() { assert!(was == w.state()); continue; }
        let r = w.undo_last();
        let now = w.state();
        assert!(s.left.is_empty() && was == now, "{seed}: {}\n{:?}\n{}", differ(&was, &now), s.left, w.short(&r));
    }
    println!("stood for {stood}, asked about {asked}");
    assert!(stood > asked);
}
