//! What needs a computer that is there for trying: windows, the recycle bin, the registry, files that are only in the cloud. Each does nothing
//! unless WINDFALL_SCREEN_TESTS is 1, and ends only what it began itself.
use crate::trials::Work;
use crate::{Changed, Command, Ran, Why, disk, list, named_in, registry, run, undo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::stop::Stop;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::CloudFilters::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_BASIC_INFO};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
use windows::core::{HRESULT, PCWSTR, w};

fn may() -> bool { let may = std::env::var_os("WINDFALL_SCREEN_TESTS").is_some(); if !may { println!("only with WINDFALL_SCREEN_TESTS=1"); } may }
fn does(line: &str) -> Ran { let t = Instant::now(); let r = run(&Command { line, folder: None, quiet: Duration::from_secs(20), most: Duration::from_secs(40), input: None }, &Stop::new(), &mut |_| {}).unwrap(); println!("{:.0} ms {line}\n  {r:?}", t.elapsed().as_secs_f64() * 1000.0); r }
/// Ended with the test, whatever becomes of it.
struct Mine(u32);
impl Drop for Mine { fn drop(&mut self) { crate::shell::tests::end_it(self.0); } }

#[test]
fn a_program_with_a_window_stays() {
    if !may() { return; }
    crate::shell::tests::alone(|| {
        does("1");
        for line in ["(Start-Process charmap -PassThru).Id", "charmap; (Get-Process charmap | Sort-Object StartTime -Descending)[0].Id"] {
            let t = Instant::now();
            let r = does(line);
            let id: u32 = r.out.trim().parse().unwrap();
            let _mine = Mine(id);
            assert!(r.shows && t.elapsed() < Duration::from_secs(10), "{line}");
            // Also when the PowerShell that began it is long gone.
            does("Start-Sleep 3");
            // A busy computer may take its time to show it, but it must be there and come.
            while crate::shell::tests::is_there(id) && !crate::shell::tests::has_window(id) && t.elapsed() < Duration::from_secs(14) { std::thread::sleep(Duration::from_millis(100)); }
            println!("  its window after {:.1} s", t.elapsed().as_secs_f64());
            assert!(crate::shell::tests::is_there(id), "{line}: it was ended");
            assert!(crate::shell::tests::has_window(id), "{line}: its window is not there");
        }
        // What was open already is not taken for new.
        assert!(!does("'x'").shows);
        // Stopped after it has opened its window: that stays too.
        let (stop, other) = (Stop::new(), Stop::new());
        let (s, o) = (stop.clone(), other.clone());
        let t = std::thread::spawn(move || { o.rest(Duration::from_secs(30)); s.set(); });
        let mut id = 0;
        let line = "$p = Start-Process charmap -PassThru; [void]$p.WaitForInputIdle(); Start-Sleep 1; $p.Id; Start-Sleep 60";
        assert!(run(&Command { line, folder: None, quiet: Duration::from_secs(60), most: Duration::from_secs(60), input: None }, &stop, &mut |s| { id = s.trim().parse().unwrap(); other.set(); }).is_err());
        t.join().unwrap();
        let _mine = Mine(id);
        std::thread::sleep(Duration::from_secs(1));
        assert!(crate::shell::tests::has_window(id));
    });
}
/// Settings is a program that no command starts itself: Windows does it for whoever asks. What somebody else opens is not the command's.
#[test]
fn what_windows_starts_for_it() {
    if !may() { return; }
    crate::shell::tests::alone(|| {
        does("1");
        // The second time what shows it is there already.
        for _ in 0..2 {
            let r = does("Start-Process ms-settings:about; Start-Sleep 6");
            let mine = does("(Get-Process SystemSettings -ErrorAction SilentlyContinue).Id").out;
            let mine: Vec<Mine> = mine.lines().filter_map(|l| l.trim().parse().ok()).map(Mine).collect();
            assert!(r.shows && !mine.is_empty(), "{r:?}");
            drop(mine);
            std::thread::sleep(Duration::from_secs(2));
        }
        let had = crate::shell::tests::titled();
        let r = does("Invoke-Item $env:SystemRoot; Start-Sleep 5");
        let new: Vec<_> = crate::shell::tests::titled().into_iter().filter(|w| !had.contains(w)).collect();
        for w in &new { let _ = unsafe { PostMessageW(Some(HWND(w.0 as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }; }
        assert!(r.shows && new.len() == 1, "{r:?} {new:?}");
        let other = std::process::Command::new("charmap").spawn().map(|c| Mine(c.id())).unwrap();
        let r = does("Start-Sleep 6");
        assert!(!r.shows && crate::shell::tests::is_there(other.0), "{r:?}");
    });
}
/// Somebody looks all the time, while everything is done that could show one.
#[test]
fn never_a_black_window() {
    if !may() { return; }
    static OVER: AtomicBool = AtomicBool::new(false);
    crate::shell::tests::alone(|| {
        let before = crate::shell::tests::all_windows();
        let look = std::thread::spawn(move || { let mut seen = Vec::new(); while !OVER.load(SeqCst) { for w in crate::shell::tests::all_windows() { if !before.contains(&w) && !seen.contains(&w) { seen.push(w); } } wf_base::stop::rest(Duration::from_millis(1)); } seen });
        for line in ["[Environment]::Exit(0)", "cmd /c 'echo x'", "ping -n 2 127.0.0.1", "powershell -NoProfile -Command 1", "Start-Process cmd -ArgumentList '/c exit' -NoNewWindow -Wait", "Start-Process cmd -ArgumentList '/c ping -n 2 127.0.0.1' -WindowStyle Hidden -Wait", "cmd /c 'start /b ping -n 5 127.0.0.1'", "'x' | cmd /c more", "Start-Job { cmd /c echo in it } | Receive-Job -Wait"] { assert!(!does(line).shows, "{line}"); }
        OVER.store(true, SeqCst);
        let seen = look.join().unwrap();
        assert!(seen.is_empty(), "{seen:?}");
    });
}
#[test]
fn to_the_bin_and_back() {
    if !may() { return; }
    let w = Work::new("bin");
    for i in 0..40 { w.file(&format!("many/f{i:02}.txt"), &format!("text {i}")); }
    for n in ["one.txt", "page.htm", "page_files/x.css", "sub/deep/a.txt"] { w.file(n, n); }
    let was = w.state();
    let mut k = w.keep();
    let t = |name: &str, f: &mut dyn FnMut()| { let t = Instant::now(); f(); println!("{name}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0); };
    t("the first", &mut || k.remove(&w.path("one.txt")).unwrap());
    t("the next", &mut || k.remove(&w.path("page.htm")).unwrap());
    assert!(w.path("page_files/x.css").is_file());
    t("a folder", &mut || k.remove(&w.path("sub")).unwrap());
    t("forty, one by one", &mut || for i in 0..40 { k.remove(&w.path(&format!("many/f{i:02}.txt"))).unwrap(); });
    let r = k.end().unwrap();
    // In Windows' own bin, and no copies of ours.
    let noted = w.noted(&r.id);
    println!("{noted}");
    assert!(noted.contains("$Recycle.Bin") || noted.contains("$RECYCLE.BIN"));
    t("all of it back", &mut || w.all_back(&was));
    // Larger than the bin takes, which Windows would delete for good without a word: it is kept all the same. (They only say that they are so large.)
    for n in ["big.bin", "a folder/in it/big.bin", "more/1", "more/2", "more/3"] {
        let p = w.path(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let f = std::fs::File::create(&p).unwrap();
        crate::shell::tests::make_sparse(&f);
        f.set_len(if n.starts_with("more") { 2 << 30 } else { 4 << 40 }).unwrap();
    }
    let sizes = || ["big.bin", "a folder/in it/big.bin", "more/1", "more/2", "more/3"].map(|n| std::fs::metadata(w.path(n)).map_or(0, |m| m.len()));
    let was = sizes();
    let mut k = w.keep();
    for n in ["big.bin", "a folder", "more/1", "more/2", "more/3"] { t(n, &mut || k.remove(&w.path(n)).unwrap()); }
    assert_eq!(sizes(), [0; 5]);
    let r = k.end().unwrap();
    println!("{}{}", w.noted(&r.id), w.short(&w.undo_last()));
    assert_eq!(sizes(), was);
}
#[test]
fn the_registry_and_back() {
    if !may() { return; }
    let w = Work::new("registry");
    let top = format!(r"HKCU\Software\wf-files-test-{}", std::process::id());
    let get = |name: &str| registry(&format!(r"{top}\a"), Some(name)).ok().and_then(|v| v.into_iter().next()).map(|v| v.1);
    let mut k = w.keep();
    k.set_registry(&format!(r"{top}\a"), "one", Some(&Json::from("text"))).unwrap();
    k.set_registry(&format!(r"{top}\a"), "two", Some(&Json::from(7))).unwrap();
    k.set_registry(&format!(r"{top}\a"), "one", Some(&Json::from("other"))).unwrap();
    assert_eq!((get("one"), get("two")), (Some(Json::from("other")), Some(Json::from(7))));
    let first = k.end().unwrap();
    println!("{first:?}");
    let mut k = w.keep();
    k.set_registry(&format!(r"{top}\a"), "one", None).unwrap();
    k.set_registry(&format!(r"{top}\a"), "two", Some(&Json::from(8))).unwrap();
    assert_eq!(get("one"), None);
    let second = k.end().unwrap();
    // What somebody has changed since is left alone.
    let r = undo(&w.undo, &first.id, &Stop::new()).unwrap();
    assert!(r.iter().any(|(_, r)| matches!(r, Err(Why::Newer(_)))), "{r:?}");
    assert_eq!(get("two"), Some(Json::from(8)));
    assert!(undo(&w.undo, &second.id, &Stop::new()).unwrap().iter().all(|(_, r)| r.is_ok()));
    assert_eq!((get("one"), get("two")), (Some(Json::from("other")), Some(Json::from(7))));
    assert!(undo(&w.undo, &first.id, &Stop::new()).unwrap().iter().all(|(_, r)| r.is_ok()));
    assert_eq!((get("one"), get("two")), (None, None));
    assert!(registry(&top, None).is_err(), "the keys that were made for it are gone too");
}

/// A folder of files that are only in the cloud, of a cloud that does not answer: whoever tries to read one gets an error.
struct Cloud(PathBuf);
impl Drop for Cloud { fn drop(&mut self) { let p = disk::unmarked(&self.0); println!("unregistered: {:?}", unsafe { CfUnregisterSyncRoot(PCWSTR(p.as_ptr())) }); } }
impl Cloud {
    fn new(p: &Path, files: &[&str]) -> Cloud {
        std::fs::create_dir_all(p).unwrap();
        let at = disk::unmarked(p);
        let id = [1u8; 4];
        let r = CF_SYNC_REGISTRATION { StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32, ProviderName: w!("wf-files-test"), ProviderVersion: w!("1"), SyncRootIdentity: id.as_ptr().cast(), SyncRootIdentityLength: 4, ..Default::default() };
        let mut o = CF_SYNC_POLICIES { StructSize: size_of::<CF_SYNC_POLICIES>() as u32, ..Default::default() };
        o.Hydration.Primary = CF_HYDRATION_POLICY_FULL;
        o.Population.Primary = CF_POPULATION_POLICY_ALWAYS_FULL;
        unsafe { CfRegisterSyncRoot(PCWSTR(at.as_ptr()), &r, &o, CF_REGISTER_FLAG_NONE) }.unwrap();
        let c = Cloud(p.into());
        let names: Vec<Vec<u16>> = files.iter().map(|f| wf_base::text::wide(f)).collect();
        let t = 133_000_000_000_000_000;
        let mut all: Vec<CF_PLACEHOLDER_CREATE_INFO> = names.iter().map(|n| CF_PLACEHOLDER_CREATE_INFO { RelativeFileName: PCWSTR(n.as_ptr()), FsMetadata: CF_FS_METADATA { BasicInfo: FILE_BASIC_INFO { CreationTime: t, LastAccessTime: t, LastWriteTime: t, ChangeTime: t, FileAttributes: FILE_ATTRIBUTE_NORMAL.0 }, FileSize: 1000 }, FileIdentity: id.as_ptr().cast(), FileIdentityLength: 4, Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC, Result: HRESULT(0), CreateUsn: 0 }).collect();
        unsafe { CfCreatePlaceholders(PCWSTR(at.as_ptr()), &mut all, CF_CREATE_FLAG_NONE, None) }.unwrap();
        c
    }
}
#[test]
fn only_in_the_cloud() {
    if !may() { return; }
    let w = Work::new("cloud");
    let c = Cloud::new(&w.path("cloud"), &["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]);
    let away = |n: &str| disk::at(&w.path(n)).unwrap().unwrap().is_away();
    // So nothing in there is ever held, whatever was asked for: not what is new in it either, which has no mark yet.
    let own = w.file("cloud/own.txt", "was here");
    println!("{:?}", [w.path(""), c.0.clone(), PathBuf::from("C:\\"), w.path("cloud/a.txt")].map(|p| disk::cloud_of(&p)));
    assert_eq!([w.path(""), c.0.clone(), own.clone(), w.path("cloud/not there/x")].map(|p| disk::is_in_cloud(&p)), [false, true, true, true]);
    assert!(std::fs::read(w.path("cloud/a.txt")).is_err(), "this cloud does not answer");
    let l = list(&format!("{}\\*", c.0.display()), false, 100, &Stop::new()).unwrap();
    assert!(l.len() == 6 && l.iter().all(|e| e.only_in_cloud && e.size == 1000 || e.path == own), "{l:?}");
    let was: Vec<_> = l.iter().map(|e| (e.path.clone(), e.size, e.changed)).collect();
    let mut k = w.keep();
    let t = Instant::now();
    k.before(std::slice::from_ref(&c.0));
    println!("held in {:?}", t.elapsed());
    std::fs::rename(w.path("cloud/a.txt"), w.path("cloud/a2.txt")).unwrap();
    std::fs::write(w.path("cloud/new.txt"), "new").unwrap();
    std::fs::write(&own, "changed by somebody").unwrap();
    println!("{:?}", k.seen());
    k.move_to(&w.path("cloud/b.txt"), &w.path("cloud/b2.txt"), false).unwrap();
    k.move_all(&[(w.path("cloud/c.txt"), w.path("cloud/d.txt")), (w.path("cloud/d.txt"), w.path("cloud/c.txt"))], false).unwrap();
    println!("removed: {:?}", k.remove(&w.path("cloud/e.txt")));
    println!("written over: {:?}", k.write(&w.path("cloud/a2.txt"), b"x"));
    for n in ["cloud/b2.txt", "cloud/c.txt", "cloud/d.txt"] { assert!(away(n), "{n} was fetched"); }
    println!("{:?}", k.end());
    println!("{}", w.short(&w.undo_last()));
    let now: Vec<_> = list(&format!("{}\\*", c.0.display()), false, 100, &Stop::new()).unwrap().into_iter().map(|e| (e.path, e.size, e.changed)).collect();
    println!("{now:?}");
    let sorted = |mut v: Vec<(PathBuf, u64, f64)>| { v.sort_by(|a, b| a.0.cmp(&b.0)); v };
    assert_eq!(sorted(was), sorted(now));
    for n in ["a", "b", "c", "d", "e"] { assert!(away(&format!("cloud/{n}.txt")), "{n} was fetched"); }
    // What a command does to them is seen too, and nothing is fetched for it.
    let mut k = w.keep();
    std::fs::remove_file(&own).unwrap();
    let line = "Get-ChildItem | Rename-Item -NewName { 'x ' + $_.Name }";
    k.before(&named_in(line, Some(&c.0)));
    let r = run(&Command { line, folder: Some(&c.0), quiet: Duration::from_secs(20), most: Duration::from_secs(40), input: None }, &Stop::new(), &mut |_| {}).unwrap();
    println!("{r:?} {:?}", k.seen());
    k.end();
    println!("{}", w.short(&w.undo_last()));
    for n in ["a", "b", "c", "d", "e"] { assert!(away(&format!("cloud/{n}.txt")), "{n} was fetched"); }
}

/// A letter of its own for a folder of the test's, as `subst` gives one.
struct Letter(String, PathBuf);
impl Letter {
    fn new(to: &Path) -> Letter { let l = Letter(('H'..='Y').rev().map(|c| format!("{c}:")).find(|l| disk::away(&PathBuf::from(format!("{l}\\"))).is_some()).unwrap(), to.into()); l.put_in(); l }
    fn put_in(&self) { assert!(std::process::Command::new("subst").arg(&self.0).arg(&self.1).status().unwrap().success()); }
    fn take_out(&self) { assert!(std::process::Command::new("subst").args([&self.0, "/d"]).status().unwrap().success()); }
}
impl Drop for Letter { fn drop(&mut self) { let _ = std::process::Command::new("subst").args([&self.0, "/d"]).output(); } }
#[test]
fn a_letter_that_goes_away() {
    if !may() { return; }
    let w = Work::new("letter");
    for (n, t) in [("work/a.txt", "one"), ("work/b.txt", "two")] { w.d.file(&format!("real/{n}"), t); }
    let was = w.state_of(&w.d.path("real"));
    let l = Letter::new(&w.d.path("real"));
    let (root, on) = (PathBuf::from(format!("{}\\", l.0)), |n: &str| PathBuf::from(format!("{}\\work\\{n}", l.0)));
    let mut k = w.keep();
    k.write(&on("a.txt"), b"one more").unwrap();
    k.write(&on("new.txt"), b"new").unwrap();
    k.remove(&on("b.txt")).unwrap();
    // Somebody else is at work there, too, when it is taken out.
    k.before(&[on("")]);
    std::fs::write(on("theirs.txt"), "new").unwrap();
    l.take_out();
    let s = k.seen_all();
    assert!(s.kept.is_empty() && s.is_blind && s.left.contains(&Changed::New(on("theirs.txt"))), "{s:?}");
    let id = k.end().unwrap().id;
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(r.iter().filter(|r| r.1 == Err(Why::Away(root.clone()))).count() == 3, "{}", w.short(&r));
    l.put_in();
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    println!("{}", w.short(&r));
    std::fs::remove_file(on("theirs.txt")).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok() || r.0 == Changed::New(on("theirs.txt"))) && w.state_of(&w.d.path("real")) == was, "{}", crate::trials::differ(&was, &w.state_of(&w.d.path("real"))));
}
