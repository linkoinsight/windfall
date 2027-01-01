//! The program is ended at every step, and afterwards something has to start. Everything lies in a folder of its own, the registry too (a hive in a file), and nothing has a window.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use wf_setup::Registry;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

struct World { d: PathBuf, mark: String }
impl World {
    fn new(name: &str) -> World {
        // As a person may be called.
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("Åsa & Öst 日本 100%").join(format!("{name}{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("macros")).unwrap();
        for f in ["menu", "desktop", "pinned"] { std::fs::create_dir_all(d.join("shell").join(f)).unwrap(); }
        for (f, t) in [("config.json", "{\"hotkey\":\"Alt+F9\"}"), ("memory.json", "{\"facts\":[]}"), ("later.json", "{}"), ("macros/a.json", "{}"), ("windfall.log", "x"), ("audit.jsonl", "x")] { std::fs::write(d.join("data").join(f), t).unwrap(); }
        World { mark: d.file_name().unwrap().to_string_lossy().into_owned(), d }
    }
    /// The stand-in under this name, being this version and doing that.
    fn made(&self, at: &str, version: &str, does: &str) -> PathBuf {
        let from = Path::new(env!("CARGO_TARGET_TMPDIR")).with_file_name(if cfg!(debug_assertions) { "debug" } else { "release" }).join("examples").join("setup.exe");
        let to = self.d.join(at);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let mut b = std::fs::read(&from).expect("cargo builds the examples with the tests");
        write!(b, "\nWFTAIL version={version} does={does}\n").unwrap();
        std::fs::write(&to, b).unwrap();
        to
    }
    fn command(&self, file: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut c = Command::new(file);
        c.args(args).env("WF_SETUP_PLACES", &self.d).env("WF_LIFE", "400").env("WF_PATIENCE", "2500").env_remove("WF_END_AT").envs(env.iter().copied()).current_dir(&self.d).stdin(Stdio::null());
        c
    }
    fn run(&self, file: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
        let Output { status, stdout, stderr } = self.command(file, args, env).output().unwrap();
        let e = String::from_utf8_lossy(&stderr).into_owned();
        (status.code().unwrap_or(-1), String::from_utf8_lossy(&stdout).into_owned() + if e.contains("panicked") { &e } else { "" })
    }
    fn local(&self, name: &str) -> PathBuf { self.d.join("local").join(name) }
    fn ours(&self, name: &str) -> PathBuf { self.local("Programs").join("Windfall").join(name) }
    fn now(&self) -> PathBuf { self.ours("Windfall.exe") }
    fn life(&self) -> Vec<String> { std::fs::read_to_string(self.d.join("life.log")).unwrap_or_default().lines().map(str::to_string).collect() }
    fn forget(&self) { let _ = std::fs::remove_file(self.d.join("life.log")); }
    /// Until a line like that stands there.
    fn lived(&self, what: &str) -> bool { let t = Instant::now(); while t.elapsed() < Duration::from_secs(40) { if self.life().iter().any(|l| l.contains(what)) { return true; } std::thread::sleep(Duration::from_millis(20)); } false }
    /// Until nobody runs: the file can be opened for writing.
    fn quiet(&self) { let t = Instant::now(); while t.elapsed() < Duration::from_secs(20) { let free = [self.now(), self.local(r"Windfall.Desktop\current\Windfall.exe")].iter().all(|f| !f.exists() || std::fs::File::options().write(true).open(f).is_ok()); if free { return; } std::thread::sleep(Duration::from_millis(30)); } panic!("somebody still runs: {:?}", self.life()); }
    fn registry(&self) -> Registry { Registry::in_file(&self.d.join("hive.dat")).unwrap() }
    fn version(&self) -> String { let (code, said) = self.run(&self.now(), &["--are-you-well"], &[]); assert_eq!(code, 0, "what stands there does not start"); said.trim().into() }
    fn install(&self, version: &str) {
        let f = self.made("Downloads/Windfall.exe", version, "well");
        let (code, said) = self.run(&f, &["install", "only"], &[]);
        assert_eq!(code, 0, "{said}");
    }
    fn note(&self) -> String { std::fs::read_to_string(self.ours("setup.json")).unwrap_or_default() }
    fn names(&self) -> Vec<String> { let mut n: Vec<String> = std::fs::read_dir(self.ours("")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default(); n.sort(); n }
    fn data_is_whole(&self) { assert_eq!(["config.json", "memory.json", "later.json", "macros/a.json"].map(|f| std::fs::read_to_string(self.d.join("data").join(f)).unwrap_or_default()), ["{\"hotkey\":\"Alt+F9\"}", "{\"facts\":[]}", "{}", "{}"]); }
}
impl Drop for World { fn drop(&mut self) { if !std::thread::panicking() { for _ in 0..40 { if std::fs::remove_dir_all(&self.d).is_ok() || !self.d.exists() { return; } std::thread::sleep(Duration::from_millis(50)); } } } }

#[test]
fn an_update_goes_in_and_the_old_one_goes_when_it_has_stood() {
    let w = World::new("goesin");
    w.install("0.18.0");
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "well");
    let (code, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    assert!(code == 0 && said.starts_with("Ok(())"), "{said}");
    assert!(w.lived("0.18.1 left") && w.lived("0.18.1 runs from Installed --quietly"), "{:?}", w.life());
    w.quiet();
    assert_eq!((w.version(), w.names()), ("0.18.1".into(), vec!["Windfall.before.exe".into(), "Windfall.exe".into(), "setup.json".into()]));
    assert_eq!(w.registry().text(&format!("{UNINSTALL}\\Windfall{}", w.mark), "DisplayVersion").as_deref(), Some("0.18.1"));
    assert_eq!(w.run(&w.now(), &["stays-well"], &[]).0, 0);
    assert_eq!(w.names(), ["Windfall.exe"]);
    // What other apps start is the new one too.
    assert_eq!(std::fs::read(w.d.join("data/tools/Windfall.Mcp.exe")).unwrap(), std::fs::read(w.now()).unwrap());
}

#[test]
fn ended_at_any_step_of_an_update_something_starts() {
    for (at, does, stands, then) in [
        ("noted", "well", "0.18.0", "0.18.0 left"), ("kept", "well", "0.18.0", "0.18.0 left"), ("in place", "well", "0.18.1", "0.18.1 left"), ("started", "well", "0.18.1", "0.18.1 left"),
        ("marked", "dies", "0.18.1", ""), ("kept*2", "dies", "0.18.1", ""), ("in place*2", "dies", "0.18.0", "0.18.0 left"),
    ] {
        let w = World::new(&format!("step{}", at.replace([' ', '*'], "")));
        w.install("0.18.0");
        let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", does);
        let (code, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[("WF_END_AT", at)]);
        assert_eq!(code, 99, "{at}: {said}");
        w.quiet();
        assert_eq!(w.version(), stands, "{at}");
        w.forget();
        // The person starts it, as often as it takes.
        if then.is_empty() {
            for _ in 0..3 { w.run(&w.now(), &[], &[]); w.quiet(); }
            assert!(w.lived("0.18.0 left"), "{at}: {:?}", w.life());
            assert!(w.note().contains("0.18.1"), "it is not forgotten that it was bad");
        } else { w.run(&w.now(), &[], &[]); assert!(w.lived(then), "{at}: {:?}", w.life()); }
        w.quiet();
        // And afterwards all of it is tidy, and a new version goes in.
        w.run(&w.now(), &["stays-well"], &[]);
        let left: Vec<String> = w.names().into_iter().filter(|n| n != "setup.json" && n != "Windfall.new.exe").collect();
        assert_eq!(left, ["Windfall.exe"], "{at}");
        let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.2", "well");
        let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.2"], &[]);
        assert!(said.starts_with("Ok(())") && w.lived("0.18.2 left"), "{at}: {said} {:?}", w.life());
        w.quiet();
        assert_eq!(w.version(), "0.18.2");
    }
}

#[test]
fn one_that_does_not_stand_is_taken_back_at_once() {
    for (does, why) in [("dies", "ended at once"), ("dead", "ended at once"), ("hangs", "never said")] {
        let is_slow = does == "hangs";
        let w = World::new(does);
        w.install("0.18.0");
        let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", does);
        let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
        assert!(said.contains(why), "{said}");
        assert!(w.lived("0.18.0 left"), "{:?}", w.life());
        w.quiet();
        assert_eq!(w.version(), "0.18.0");
        assert!(w.note().contains("\"bad\"") != is_slow && !w.note().contains("before"), "{}", w.note());
        // Too slow once may be the computer; twice is the program.
        if is_slow {
            let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", does);
            w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
            w.quiet();
            assert!(w.version() == "0.18.0" && w.note().contains("\"bad\""), "{}", w.note());
        }
    }
    // No program at all, or one that a virus scanner has taken away in the moment it was put there.
    let w = World::new("none");
    w.install("0.18.0");
    let new = w.ours("Windfall.new.exe");
    std::fs::write(&new, b"this is not a program").unwrap();
    let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    assert!(said.contains("could not be started") && w.lived("0.18.0 left") && w.note().contains("0.18.1"), "{said} {:?}", w.life());
    w.quiet();
    assert_eq!(w.version(), "0.18.0");
    // Something else lies there than what was fetched: nothing is changed, and the old one runs again.
    let w = World::new("other");
    w.install("0.18.0");
    let (_, said) = w.run(&w.now(), &["update", "nothing.exe", "0.18.1"], &[]);
    assert!(said.contains("Err(") && w.lived("0.18.0 left"), "{said}");
}

#[test]
fn one_that_falls_over_soon_goes_back_at_the_third_start() {
    let w = World::new("soon");
    w.install("0.18.0");
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "soon");
    let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    assert!(said.starts_with("Ok(())"), "{said}");
    w.quiet();
    // The first start was the one the update made.
    w.run(&w.now(), &["--quietly"], &[]);
    assert!(!w.life().iter().any(|l| l.contains("went back")));
    w.run(&w.now(), &["--quietly"], &[]);
    assert!(w.lived("0.18.1 went back") && w.lived("0.18.0 left"), "{:?}", w.life());
    w.quiet();
    assert_eq!(w.version(), "0.18.0");
    assert!(w.note().contains("0.18.1"));
    // One that ends because it was asked to does not count.
    let w = World::new("asked");
    w.install("0.18.0");
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "well");
    w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    w.quiet();
    for _ in 0..4 { w.run(&w.now(), &[], &[]); w.quiet(); }
    assert!(w.version() == "0.18.1" && !w.life().iter().any(|l| l.contains("went back")));
    // The one before is broken: the one there is goes on.
    let w = World::new("broken");
    w.install("0.18.0");
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "soon");
    w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    w.quiet();
    std::fs::write(w.ours("Windfall.before.exe"), b"half of it").unwrap();
    for _ in 0..4 { w.run(&w.now(), &[], &[]); w.quiet(); }
    assert_eq!(w.version(), "0.18.1");
}

#[test]
fn somebody_holds_the_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = World::new("held");
    w.install("0.18.0");
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "well");
    // For a second, as a virus scanner does.
    let held = std::fs::File::options().read(true).share_mode(1).open(&new).unwrap();
    let other = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(900)); drop(held); });
    let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    other.join().unwrap();
    assert!(said.starts_with("Ok(())"), "{said}");
    w.quiet();
    w.run(&w.now(), &["stays-well"], &[]);
    // And for good: the old one goes on.
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.2", "well");
    let held = std::fs::File::options().read(true).share_mode(1).open(&new).unwrap();
    w.forget();
    let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.2"], &[]);
    assert!(said.contains("could not be put in its place") && w.lived("0.18.1 left"), "{said} {:?}", w.life());
    drop(held);
    w.quiet();
    assert_eq!(w.version(), "0.18.1");
}

/// 0.17 as Velopack puts it, and running.
fn with_old(w: &World, runs: bool) -> PathBuf {
    let old = w.made(r"local/Windfall.Desktop/current/Windfall.exe", "0.17.0", "well17");
    for f in ["Update.exe", "current/sq.version", "current/a.dll", "packages/x.nupkg"] { let p = w.local("Windfall.Desktop").join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b"x").unwrap(); }
    let (r, k) = (w.registry(), format!("{UNINSTALL}\\Windfall.Desktop{}", w.mark));
    r.set_text(&k, "DisplayName", "Windfall").unwrap();
    r.set_text(RUN, &format!("Windfall{}", w.mark), &format!("\"{}\" --quietly", old.display())).unwrap();
    // Its tools, as they lie there: many files, and what tells them where Windfall is.
    for f in ["Windfall.Mcp.exe", "Windfall.Mcp.dll", "coreclr.dll", "windfall.txt"] { let p = w.d.join("data/tools").join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, old.to_string_lossy().as_bytes()).unwrap(); }
    if runs { let mut c = w.command(&old, &["--quietly"], &[("WF_LIFE", "90000")]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(); std::thread::spawn(move || c.wait()); assert!(w.lived("0.17.0 is well")); }
    old
}
fn is_ours_alone(w: &World, version: &str) {
    let (r, name) = (w.registry(), format!("Windfall{}", w.mark));
    assert_eq!(w.version(), version);
    assert!(!w.local("Windfall.Desktop").exists(), "0.17 is still there");
    assert_eq!(r.text(&format!("{UNINSTALL}\\Windfall.Desktop{}", w.mark), "DisplayName"), None);
    let k = format!("{UNINSTALL}\\{name}");
    assert_eq!((r.text(&k, "DisplayVersion").as_deref(), r.text(&k, "UninstallString")), (Some(version), Some(format!("\"{}\" --uninstall", w.now().display()))));
    assert_eq!(r.text(RUN, &name), Some(format!("\"{}\" --quietly", w.now().display())));
    assert!(w.d.join("shell/menu").join(format!("{name}.lnk")).is_file());
    assert_eq!(std::fs::read(w.d.join("data/tools/Windfall.Mcp.exe")).unwrap(), std::fs::read(w.now()).unwrap());
    let left: Vec<_> = std::fs::read_dir(w.d.join("data/tools")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n != "Windfall.Mcp.exe" && n != "windfall.txt").collect();
    assert!(left.is_empty(), "{left:?}");
    w.data_is_whole();
}

#[test]
fn it_takes_over_from_the_one_before_wherever_it_is_broken_off() {
    for at in ["", "copied", "ended", "kept", "in place", "tools", "shortcut", "entry", "starts"] {
        let w = World::new(&format!("over{}", at.replace(' ', "")));
        let old = with_old(&w, true);
        let f = w.made("Downloads/Windfall.exe", "0.18.0", "well");
        let (code, said) = w.run(&f, &["install"], &[("WF_END_AT", at)]);
        // There is none of ours before, so nothing is kept.
        if at.is_empty() || at == "kept" { assert!(code == 0 && said.contains("installed"), "{said}"); assert!(w.life().iter().any(|l| l == "0.17.0 left, asked to"), "{:?}", w.life()); } else {
            assert_eq!(code, 99, "{at}: {said}");
            // One of them is there and starts.
            let stands = [w.now(), old.clone()].into_iter().filter(|f| f.exists()).map(|f| w.run(&f, &["--are-you-well"], &[])).collect::<Vec<_>>();
            assert!(!stands.is_empty() && stands.iter().all(|(c, _)| *c == 0), "{at}");
            if w.now().exists() { w.run(&w.now(), &[], &[]); } else { w.run(&f, &["install"], &[]); }
        }
        assert!(w.lived("0.18.0 left"), "{at}: {:?}", w.life());
        w.quiet();
        is_ours_alone(&w, "0.18.0");
    }
}

#[test]
fn from_the_place_of_the_one_before_it_moves_itself() {
    let w = World::new("moves");
    let old = with_old(&w, false);
    // Its updater has put the new one there and starts it.
    let f = w.made(r"local/Windfall.Desktop/current/Windfall.exe", "0.18.0", "well");
    assert_eq!((f.clone(), w.run(&f, &["here"], &[]).1.trim()), (old, "OldPlace"));
    assert_eq!(w.run(&f, &["--veloapp-updated", "0.18.0"], &[]), (0, String::new()));
    // Twice at once: the updater, and the person who presses the shortcut.
    // On a busy computer the first has gone from there before the second is started: that is the same to them.
    let mut both = [Some(w.command(&f, &["--quietly"], &[]).spawn().unwrap()), w.command(&f, &[], &[]).spawn().ok()];
    for b in both.iter_mut().flatten() { b.wait().unwrap(); }
    assert!(w.lived("0.18.0 left"), "{:?}", w.life());
    assert_eq!(w.life().iter().filter(|l| l.contains("moves itself: Ok(")).count(), 1, "{:?}", w.life());
    w.quiet();
    is_ours_alone(&w, "0.18.0");
    // One that comes to it when the other has moved already does not do it once more: it only starts the one that stands there, and what is left of 0.17 goes.
    w.forget();
    with_old(&w, false);
    let f = w.made(r"local/Windfall.Desktop/current/Windfall.exe", "0.18.0", "well");
    w.run(&f, &["--quietly"], &[]);
    assert!(w.lived("0.18.0 runs from Installed --quietly") && w.lived("0.18.0 left") && !w.life().iter().any(|l| l.contains("moves itself")), "{:?}", w.life());
    w.quiet();
    is_ours_alone(&w, "0.18.0");
}

/// 0.17 as somebody has only unpacked it, or built it: nothing in the registry knows of it.
fn loose(w: &World, knows: bool) -> std::process::Child {
    let f = w.made("unpacked/Windfall.exe", "0.17.1", "old");
    if knows { std::fs::write(w.d.join("unpacked/Windfall.Core.dll"), b"x").unwrap(); }
    let c = w.command(&f, &[], &[("WF_LIFE", "90000")]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    assert!(w.lived("0.17.1 is well"));
    c
}

#[test]
fn one_before_that_runs_from_any_folder_makes_way() {
    // It is closed when ours is installed. What lies in that folder is the person's.
    let w = World::new("unpacked");
    let mut its = loose(&w, true);
    let f = w.made("Downloads/Windfall.exe", "0.18.0", "well");
    let (code, said) = w.run(&f, &["install"], &[]);
    assert!(code == 0, "{said}");
    assert!(w.lived("0.18.0 left"), "{:?}", w.life());
    its.wait().unwrap();
    assert!(w.life().iter().any(|l| l == "0.17.1 left, told to"), "it was asked and not cut off: {:?}", w.life());
    assert!(w.d.join("unpacked/Windfall.exe").exists() && w.d.join("unpacked/Windfall.Core.dll").exists());
    w.quiet();
    // And when ours, which has long been installed, is started while that one runs.
    w.forget();
    let mut its = loose(&w, true);
    w.run(&w.now(), &["--quietly"], &[]);
    assert!(w.lived("0.18.0 is well"), "{:?}", w.life());
    its.wait().unwrap();
    w.quiet();
}

#[test]
fn one_before_that_cannot_be_closed_is_told_of() {
    let w = World::new("stuck");
    // As one that runs as administrator: nobody finds out who it is, and it holds the name all the same.
    let mut its = loose(&w, false);
    let f = w.made("Downloads/Windfall.exe", "0.18.0", "well");
    let (code, said) = w.run(&f, &["install"], &[]);
    assert!(code == 1 && said.contains("another Windfall"), "{said}");
    assert!(!w.now().exists() && w.registry().text(&format!("{UNINSTALL}\\Windfall{}", w.mark), "DisplayVersion").is_none(), "nothing has been changed");
    its.kill().unwrap();
    its.wait().unwrap();
    w.install("0.18.0");
    w.forget();
    let mut its = loose(&w, false);
    w.run(&w.now(), &[], &[]);
    assert!(w.life().iter().any(|l| l == "0.18.0 cannot"), "{:?}", w.life());
    its.kill().unwrap();
    its.wait().unwrap();
}

#[test]
fn one_before_in_a_folder_of_the_persons_choice_goes_and_what_is_theirs_stays() {
    let w = World::new("chosen");
    let at = w.d.join("Tools of mine");
    let old = w.made("Tools of mine/current/Windfall.exe", "0.17.0", "old");
    for f in ["Update.exe", "Windfall.exe", "current/Windfall.Core.dll", "packages/x.nupkg", "mine.txt", "current.txt", "photos/1.jpg"] { let p = at.join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b"x").unwrap(); }
    // A program of theirs in the same folder, which runs, and a shortcut to it.
    let other = w.made("Tools of mine/other.exe", "1.0.0", "well");
    let mut theirs = w.command(&other, &["--quietly"], &[("WF_SETUP_PLACES", w.d.join("other").to_str().unwrap()), ("WF_LIFE", "900000")]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let (r, k) = (w.registry(), format!("{UNINSTALL}\\Windfall.Desktop{}", w.mark));
    r.set_text(&k, "DisplayName", "Windfall").unwrap();
    r.set_text(&k, "InstallLocation", &at.to_string_lossy()).unwrap();
    r.set_text(RUN, &format!("Windfall{}", w.mark), &format!("\"{}\" --quietly", old.display())).unwrap();
    let mut its = w.command(&old, &["--quietly"], &[("WF_LIFE", "90000")]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    assert!(w.lived("0.17.0 is well"));
    let f = w.made("Downloads/Windfall.exe", "0.18.0", "well");
    let (code, said) = w.run(&f, &["install"], &[]);
    assert!(code == 0 && w.lived("0.18.0 left"), "{said} {:?}", w.life());
    its.wait().unwrap();
    assert!(w.life().iter().any(|l| l == "0.17.0 left, told to"), "{:?}", w.life());
    let mut left: Vec<_> = std::fs::read_dir(&at).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["current.txt", "mine.txt", "other.exe", "photos"]);
    assert_eq!((r.text(&k, "DisplayName"), theirs.try_wait().unwrap().is_none()), (None, true), "the person's own program goes on");
    theirs.kill().unwrap();
    theirs.wait().unwrap();
    w.quiet();
}

/// The folder they chose for 0.17 is the very one that ours goes to.
#[test]
fn one_before_that_lies_where_ours_goes_leaves_only_ours() {
    let w = World::new("sameplace");
    let old = w.made("local/Programs/Windfall/current/Windfall.exe", "0.17.0", "well17");
    for f in ["Update.exe", "Windfall.exe", "current/Windfall.Core.dll", "packages/x.nupkg"] { let p = w.ours(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b"x").unwrap(); }
    let (r, k) = (w.registry(), format!("{UNINSTALL}\\Windfall.Desktop{}", w.mark));
    r.set_text(&k, "DisplayName", "Windfall").unwrap();
    r.set_text(&k, "InstallLocation", &w.ours("").to_string_lossy()).unwrap();
    // Its updater has put ours in its place and starts it.
    w.made("local/Programs/Windfall/current/Windfall.exe", "0.18.0", "well");
    assert_eq!(w.run(&old, &["here"], &[]).1.trim(), "OldPlace");
    w.run(&old, &["--quietly"], &[]);
    assert!(w.lived("0.18.0 left"), "{:?}", w.life());
    w.quiet();
    w.run(&w.now(), &["stays-well"], &[]);
    assert_eq!((w.version(), r.text(&k, "DisplayName")), ("0.18.0".into(), None));
    let left = w.names();
    assert!(left.iter().any(|n| n == "Windfall.exe") && !left.iter().any(|n| ["current", "packages", "Update.exe"].contains(&n.as_str())), "{left:?}");
}

/// An app has 0.17's tool open so that not even its name can be had. It reads in windfall.txt what it has to start.
#[test]
fn a_tool_that_cannot_be_replaced_finds_the_new_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = World::new("told");
    with_old(&w, false);
    let tools = w.d.join("data/tools");
    let held = std::fs::File::options().read(true).share_mode(1).open(tools.join("Windfall.Mcp.exe")).unwrap();
    w.install("0.18.0");
    assert_ne!(std::fs::read(tools.join("Windfall.Mcp.exe")).unwrap(), std::fs::read(w.now()).unwrap());
    assert_eq!(std::fs::read_to_string(tools.join("windfall.txt")).unwrap(), w.now().to_string_lossy());
    drop(held);
}

#[test]
fn what_only_the_one_before_used_goes_when_ours_has_stood() {
    let w = World::new("leftover");
    with_old(&w, false);
    let d = w.d.join("data");
    let put = |f: &str| { let p = d.join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b"x").unwrap(); };
    let its = ["adapters/claude-agent-acp@0.119.2/node_modules/a/b.js", "adapters/codex-acp@2.16.1.new/x", "node/node-v26.15.1-win-x64/node.exe", "node/node-v26.15.1-win-x64.zip", "node/node-v26.15.1-win-x64.new/x", "task-timings.jsonl"];
    let theirs = ["adapters/my-own/x", "node/notes.txt"];
    for f in its.iter().chain(&theirs) { put(f); }
    w.install("0.18.0");
    assert!(its.iter().all(|f| d.join(f).exists()), "not before it has stood");
    w.run(&w.now(), &["stays-well"], &[]);
    assert!(its.iter().all(|f| !d.join(f.split('/').take(2).collect::<Vec<_>>().join("/")).exists()), "it is still there");
    assert!(theirs.iter().all(|f| d.join(f).exists()), "what somebody has put there stays");
    // Where nothing else lies in them the folders go as well, and one that the person has chosen themselves stays.
    for f in theirs { std::fs::remove_file(d.join(f)).unwrap(); }
    std::fs::remove_dir(d.join("adapters/my-own")).unwrap();
    for f in its { put(f); }
    // In whatever capitals they have written it.
    std::fs::write(d.join("config.json"), wf_base::json::Json::map().with("AssistantCommand", format!("\"{}\" x.js", d.join("node/node-v26.15.1-win-x64/node.exe").display().to_string().to_uppercase())).to_string()).unwrap();
    w.run(&w.now(), &["stays-well"], &[]);
    assert_eq!((d.join("adapters").exists(), d.join("node/node-v26.15.1-win-x64/node.exe").exists()), (false, true));
}

#[test]
fn who_had_it_switched_off_keeps_it_off() {
    let w = World::new("off");
    with_old(&w, false);
    let (r, name) = (w.registry(), format!("Windfall{}", w.mark));
    r.remove(RUN, &name).unwrap();
    w.install("0.18.0");
    assert_eq!((r.text(RUN, &name), w.run(&w.now(), &["with-windows"], &[]).1.trim()), (None, "Ok(Off)"));
    assert_eq!(w.run(&w.now(), &["with-windows", "on"], &[]).1.trim(), "Ok(On)");
    // In Windows' own settings, only the person can switch it on again, also after it was off here for a while.
    r.set_bytes(APPROVED, &name, &[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
    assert_eq!(["", "off", "on"].map(|o| w.run(&w.now(), &["with-windows", o], &[]).1.trim().to_string()), ["Ok(OffInWindows)", "Ok(Off)", "Ok(OffInWindows)"]);
    r.set_bytes(APPROVED, &name, &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    assert_eq!(w.run(&w.now(), &["with-windows"], &[]).1.trim(), "Ok(On)");
}

#[test]
fn a_tool_that_runs_in_another_app_is_replaced_and_goes_later() {
    let w = World::new("tool");
    w.install("0.18.0");
    let tool = w.d.join("data/tools/Windfall.Mcp.exe");
    let mut app = w.command(&tool, &["--quietly"], &[("WF_LIFE", "60000")]).stdout(Stdio::null()).spawn().unwrap();
    assert!(w.lived("0.18.0 runs"));
    std::fs::write(w.d.join("data/tools/its.dll"), b"x").unwrap();
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "well");
    // It holds the mutex too, being the same stand-in: so what is well is called by itself.
    std::fs::rename(&new, w.now()).unwrap();
    w.run(&w.now(), &["stays-well"], &[]);
    assert_eq!(std::fs::read(&tool).unwrap(), std::fs::read(w.now()).unwrap());
    assert!(app.try_wait().unwrap().is_none(), "it goes on running");
    assert!(w.d.join("data/tools/its.dll").exists(), "what it may still want stays");
    app.kill().unwrap();
    app.wait().unwrap();
    w.run(&w.now(), &["stays-well"], &[]);
    let left: Vec<_> = std::fs::read_dir(w.d.join("data/tools")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left, ["Windfall.Mcp.exe"]);
}

#[test]
fn it_goes_away_whole_also_while_it_runs() {
    for (i, (all, slow)) in [(false, false), (true, false), (false, true), (true, false), (true, false), (true, false)].into_iter().enumerate() {
        let w = World::new(&format!("away{i}"));
        w.install("0.18.0");
        std::fs::create_dir_all(w.d.join("data/models/sv")).unwrap();
        let mut runs = w.command(&w.now(), &[], &[("WF_LIFE", "60000")]).stdout(Stdio::null()).spawn().unwrap();
        assert!(w.lived("0.18.0 is well"));
        let (code, said) = w.run(&w.now(), &["remove", if all { "all" } else { "some" }, if slow { "slow" } else { "" }], &[]);
        assert!(code == 0 && said.starts_with("Ok(())"), "{said}");
        runs.wait().unwrap();
        assert!(w.life().iter().any(|l| l == "0.18.0 left, asked to"), "{:?}", w.life());
        let t = Instant::now();
        let left = || std::fs::read_dir(w.local("Programs")).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>();
        while !left().is_empty() && t.elapsed() < Duration::from_secs(40) { std::thread::sleep(Duration::from_millis(20)); }
        assert!(left().is_empty(), "{:?}", left());
        eprintln!("all gone {:?} after its end", t.elapsed()); // what `cargo test -- --nocapture` shows
        let (r, name) = (w.registry(), format!("Windfall{}", w.mark));
        assert_eq!((r.text(RUN, &name), r.text(&format!("{UNINSTALL}\\{name}"), "DisplayName")), (None, None));
        assert_eq!(std::fs::read_dir(w.d.join("shell/menu")).unwrap().count(), 0);
        if all { assert!(!w.d.join("data").exists()); } else {
            w.data_is_whole();
            let mut left: Vec<_> = std::fs::read_dir(w.d.join("data")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            left.sort();
            assert_eq!(left, ["config.json", "later.json", "macros", "memory.json"]);
        }
    }
}

/// Somebody on this computer who gives these files. "/half" breaks off in the middle the first time and goes on where it was asked to; "/more" never ends.
fn gives(whole: Vec<u8>, other: Vec<u8>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (at, asked) = (format!("http://{}", l.local_addr().unwrap()), std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
    let a = asked.clone();
    std::thread::spawn(move || for s in l.incoming().flatten() {
        let mut r = BufReader::new(s);
        let mut head = String::new();
        while r.read_line(&mut head).is_ok_and(|n| n > 2) {}
        let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
        let from = head.lines().find_map(|l| l.to_lowercase().strip_prefix("range: bytes=").and_then(|v| v.trim_end_matches('-').parse::<usize>().ok()));
        a.lock().unwrap().push(format!("{path} {}", from.map_or("all".into(), |f| f.to_string())));
        let mut s = r.into_inner();
        let b = if path == "/other" { &other } else { &whole };
        let _ = match (path.as_str(), from) {
            ("/half", None) => write!(s, "HTTP/1.1 200 OK\r\nETag: \"1\"\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).and_then(|()| s.write_all(&b[..b.len() / 2])),
            ("/half", Some(f)) => write!(s, "HTTP/1.1 206 Partial Content\r\nETag: \"1\"\r\nContent-Range: bytes {f}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len() - 1, b.len(), b.len() - f).and_then(|()| s.write_all(&b[f..])),
            ("/more", _) => write!(s, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").and_then(|()| { for _ in 0..500 { s.write_all(&[7u8; 65536])?; } Ok(()) }),
            _ => write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).and_then(|()| s.write_all(b)),
        };
    });
    (at, asked)
}

#[test]
fn what_is_fetched_is_whole_and_starts() {
    let w = World::new("fetched");
    w.install("0.18.0");
    let good = w.made("web/good.exe", "0.18.1", "well");
    let wrong = w.made("web/wrong.exe", "0.18.2", "wrong");
    let b = std::fs::read(&good).unwrap();
    let (at, asked) = gives(b.clone(), b.iter().map(|x| x ^ 1).collect());
    let next = w.ours("Windfall.new.exe");
    let fetch = |version: &str, path: &str, file: &Path| w.run(&w.now(), &["fetch", version, &format!("{at}{path}"), file.to_str().unwrap()], &[]).1;
    // The right length and something else in it; and one that does not stop.
    for path in ["/other", "/more"] { let said = fetch("0.18.1", path, &good); assert!(said.starts_with("Err(") && !next.exists(), "{path}: {said}"); }
    assert!(!w.note().contains("bad"), "what the net did is not its fault");
    let left: u64 = std::fs::read_dir(w.ours("")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".new.")).map(|e| e.metadata().unwrap().len()).sum();
    assert!(left <= b.len() as u64, "{left} bytes stay of what was too much");
    // Broken off, and gone on with where it was.
    let first = fetch("0.18.1", "/half", &good);
    let said = if first.starts_with("Ok(") { first } else { fetch("0.18.1", "/half", &good) };
    assert!(said.starts_with("Ok(") && std::fs::read(&next).unwrap() == b, "{said}");
    assert!(asked.lock().unwrap().iter().any(|a| a.starts_with("/half ") && !a.ends_with("all")), "{:?}", asked.lock().unwrap());
    // It is there: nobody is asked again.
    let n = asked.lock().unwrap().len();
    assert!(fetch("0.18.1", "/whole", &good).starts_with("Ok(") && asked.lock().unwrap().len() == n);
    // Whole, but it does not start here, or is another than was said.
    std::fs::remove_file(&next).unwrap();
    let (at, _) = gives(std::fs::read(&wrong).unwrap(), Vec::new());
    let said = w.run(&w.now(), &["fetch", "0.18.2", &format!("{at}/whole"), wrong.to_str().unwrap()], &[]).1;
    assert!(said.contains("not well") && !next.exists() && w.note().contains("0.18.2"), "{said} {}", w.note());
    w.quiet();
    assert_eq!(w.version(), "0.18.0");
}

#[test]
fn where_nothing_can_be_written_the_old_one_goes_on() {
    let w = World::new("full");
    w.install("0.18.0");
    // As a full disk does: the note cannot be written.
    std::fs::create_dir(w.ours("setup.json")).unwrap();
    std::fs::write(w.ours("setup.json").join("x"), b"x").unwrap();
    let new = w.made("local/Programs/Windfall/Windfall.new.exe", "0.18.1", "well");
    let (_, said) = w.run(&w.now(), &["update", new.to_str().unwrap(), "0.18.1"], &[]);
    assert!(said.contains("could not be noted") && w.lived("0.18.0 left"), "{said} {:?}", w.life());
    w.quiet();
    assert_eq!(w.version(), "0.18.0");
}

#[test]
fn an_installation_that_fails_half_way_is_as_if_it_had_not_been() {
    // Over 0.17 that runs, over ours, and where there was nothing. Each time the shortcut cannot be made, which is after the program was put in its place.
    for before in ["0.17.0", "0.18.0", ""] {
        let w = World::new(&format!("half{}", before.replace('.', "")));
        let old = if before == "0.17.0" { Some(with_old(&w, true)) } else { None };
        if before == "0.18.0" { w.install(before); }
        let (r, name) = (w.registry(), format!("Windfall{}", w.mark));
        let what = |r: &Registry| (r.text(RUN, &name), r.text(&format!("{UNINSTALL}\\{name}"), "DisplayVersion"), r.text(&format!("{UNINSTALL}\\Windfall.Desktop{}", w.mark), "DisplayName"));
        let was = what(&r);
        let menu = w.d.join("shell/menu");
        std::fs::remove_dir_all(&menu).unwrap();
        std::fs::write(&menu, b"in the way").unwrap();
        let f = w.made("Downloads/Windfall.exe", "0.18.1", "well");
        assert_eq!(w.run(&f, &["installed"], &[]).1.trim(), if before == "0.18.0" { "Some(\"0.18.0\")" } else { "None" });
        let (code, said) = w.run(&f, &["install"], &[]);
        assert!(code == 1 && said.contains("no shortcut could be made"), "{said}");
        assert_eq!(what(&r), was, "{before}");
        match before {
            "0.17.0" => { let old = old.unwrap(); assert!(old.exists() && !w.now().exists()); let (t, runs) = (Instant::now(), || w.life().iter().filter(|l| l.starts_with("0.17.0 runs")).count()); while runs() < 2 && t.elapsed() < Duration::from_secs(40) { std::thread::sleep(Duration::from_millis(20)); } assert_eq!(runs(), 2, "it runs again: {:?}", w.life()); let _ = w.run(&f, &["remove", "some"], &[]); }
            "0.18.0" => { w.quiet(); assert_eq!(w.version(), "0.18.0"); }
            _ => { assert!(!w.local("Programs").join("Windfall").exists()); }
        }
    }
}
