//! Every part of wf-setup by its name, and a stand-in for the program that an update or an installation has to deal with.
//!
//! It touches the real places only on a test PC, which it knows by the file C:\try\test-pc. Everywhere else WF_SETUP_PLACES has to name a folder: the program's folder, the
//! data, the Start menu and the registry are then below that one.
//!   here | program | installed | install [only] | update <file> <version> | remove [all] | with-windows [on|off] | look <address> <channel> | fetch <version> <address> <file> | stays-well | left | times
//! Without a word of these it is "the program": only one, went back, is well, and it ends when it is asked to or after WF_LIFE ms.
//! What it says it is stands at its very end: "WFTAIL version=0.18.1 does=hangs" (dead: before it has looked whether to go back; dies: right after that; soon: after it was well; hangs; wrong: is not well; well17: is 0.17; old: is 0.17 as it really is, which hears no
//! event that says "end", and goes when its window is told that Windows closes down).
#![windows_subsystem = "windows"]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_setup::*;

fn tail(file: &Path) -> (String, String) {
    let b = std::fs::read(file).unwrap_or_default();
    let end = String::from_utf8_lossy(&b[b.len().saturating_sub(120)..]).into_owned();
    let of = |k: &str| end.rsplit_once("WFTAIL ").and_then(|(_, t)| t.split_whitespace().find_map(|w| w.strip_prefix(k).map(str::to_string)));
    (of("version=").unwrap_or_else(|| version().into()), of("does=").unwrap_or_default())
}
fn places() -> (Places, PathBuf) {
    let me = std::env::current_exe().unwrap();
    let (version, _) = tail(&me);
    if let Some(d) = std::env::var_os("WF_SETUP_PLACES").map(PathBuf::from) {
        std::fs::create_dir_all(&d).unwrap();
        let mark: String = d.file_name().unwrap().to_string_lossy().chars().filter(char::is_ascii_alphanumeric).collect();
        let patience = Duration::from_millis(std::env::var("WF_PATIENCE").ok().and_then(|v| v.parse().ok()).unwrap_or(15_000));
        let (local, key) = (d.join("local"), std::env::var("WF_KEY").unwrap_or_default());
        let registry = Registry::in_file(&d.join("hive.dat")).unwrap();
        let old = Places::old_home(&me, &registry, &mark).unwrap_or_else(|| local.join("Windfall.Desktop"));
        return (Places { program: local.join("Programs").join("Windfall"), old, data: d.join("data"), shell: Some(d.join("shell")), registry, mark, me, version, key, patience }, d.join("life.log"));
    }
    if !Path::new(r"C:\try\test-pc").is_file() { std::process::exit(77); }
    (Places { version, ..Places::real() }, r"C:\try\life.log".into())
}
fn life(log: &Path, what: &str) { if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(log) { let _ = writeln!(f, "{what}"); } }

/// 0.17: it holds the one name, waits for "show yourself", and leaves when its window hears what Windows says to all when it closes down.
fn old(log: &Path, its: &str, mark: &str) {
    use wf_base::text::wide;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};
    unsafe extern "system" fn hears(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m { WM_QUERYENDSESSION => LRESULT(1), WM_ENDSESSION if w.0 != 0 => { unsafe { PostQuitMessage(7) }; LRESULT(0) } _ => unsafe { DefWindowProcW(h, m, w, l) } }
    }
    let name = |n: &str| wide(&format!("Local\\{n}{mark}"));
    unsafe {
        let _one = CreateMutexW(None, false, PCWSTR(name("WindfallDesktopDaemon").as_ptr())).unwrap();
        if GetLastError() == ERROR_ALREADY_EXISTS { return life(log, &format!("{its} other")); }
        let _show = CreateEventW(None, false, false, PCWSTR(name("WindfallShow").as_ptr())).unwrap();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hears), lpszClassName: w!("WfSetupOld"), ..Default::default() });
        CreateWindowExW(Default::default(), w!("WfSetupOld"), w!(""), Default::default(), 0, 0, 0, 0, None, None, None, None).unwrap();
        SetTimer(None, 0, std::env::var("WF_LIFE").ok().and_then(|v| v.parse().ok()).unwrap_or(1500), None);
        life(log, &format!("{its} is well"));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { if m.message == WM_TIMER && m.hwnd.is_invalid() { break; } DispatchMessageW(&m); }
        life(log, &format!("{its} left{}", if m.message == WM_QUIT { ", told to" } else { "" }));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| args.get(i).map_or("", String::as_str);
    let mut out = std::io::stdout();
    macro_rules! say { ($($t:tt)*) => { { let _ = writeln!(out, $($t)*); } } }
    let (its, does) = tail(&std::env::current_exe().unwrap());
    if word(0) == "--are-you-well" { if does == "wrong" { std::process::exit(5); } say!("{its}"); return; }
    if let Some(code) = called(&args) { std::process::exit(code); }
    let (p, log) = places();
    if does == "old" { return old(&log, &its, &p.mark); }
    match word(0) {
        "here" => say!("{:?}", p.here()),
        "program" => say!("{}", program().display()),
        "installed" => say!("{:?}", p.installed()),
        "install" => {
            let mut last = 0.0;
            match p.install(&mut |f| { assert!(f >= last); last = f; }) {
                Ok(to) => { say!("installed {} ({last})", to.display()); if word(1) != "only" { say!("{:?}", start_after_me(&to, &["--quietly"])); } }
                Err(e) => { say!("not installed: {e}"); std::process::exit(1); }
            }
        }
        "update" => {
            let new = PathBuf::from(word(1));
            let b = std::fs::read(&new).unwrap_or_default();
            let n = New { version: word(2).into(), channel: "stable".into(), from: "https://x".into(), bytes: b.len() as u64, sum: wf_base::hash::hex(&wf_base::hash::sha256(&b)) };
            let Start::First(only) = p.only_one(true) else { say!("another one runs"); std::process::exit(4) };
            // The clock that says "a minute has gone" does not know that another one takes over.
            let late = p.clone();
            std::thread::spawn(move || loop { std::thread::sleep(Duration::from_millis(30)); late.is_well(); late.stays_well(); late.left(); });
            let t = Instant::now();
            let r = p.put_in_place(only, &n, &new, &["--quietly"]);
            say!("{r:?} after {} ms", t.elapsed().as_millis());
        }
        "remove" => { let r = p.remove(word(1) == "all"); p.is_well(); p.stays_well(); p.left(); say!("{r:?}"); if word(1) == "slow" || word(2) == "slow" { std::thread::sleep(Duration::from_millis(1500)); } }
        "with-windows" => say!("{:?}", match word(1) { "" => Ok(p.with_windows()), w => p.set_with_windows(w == "on") }),
        "look" => say!("{:?}", p.look_for_new(word(1), word(2), &Stop::new())),
        "fetch" => {
            let b = std::fs::read(word(3)).unwrap_or_default();
            let n = New { version: word(1).into(), channel: "stable".into(), from: word(2).into(), bytes: b.len() as u64, sum: wf_base::hash::hex(&wf_base::hash::sha256(&b)) };
            say!("{:?}", p.fetch_any(&n, &Stop::new()));
        }
        "stays-well" => p.stays_well(),
        "left" => p.left(),
        "times" => {
            let mut all = Vec::new();
            for _ in 0..50 {
                let p = if std::env::var_os("WF_SETUP_PLACES").is_some() { p.clone() } else { Places { version: its.clone(), ..Places::real() } };
                let t = Instant::now();
                let h = p.here();
                let a = t.elapsed();
                let Start::First(only) = p.only_one(true) else { say!("another one runs"); return };
                let b = t.elapsed();
                let w = p.went_back();
                let c = t.elapsed();
                all.push((c, a, b - a, c - b, h, w));
                drop(only);
                // Else it would count, and go back.
                p.left();
            }
            say!("the first {:?}", all[0]);
            all.sort_by_key(|a| a.0);
            say!("the middle {:?}\nthe worst {:?}", all[25], all[49]);
            let t = Instant::now();
            p.is_well();
            say!("is_well {:?}", t.elapsed());
        }
        _ => {
            let only = match p.only_one(true) { Start::First(o) => o, Start::Other => return life(&log, &format!("{its} other")), Start::Stuck => return life(&log, &format!("{its} cannot")) };
            // As `main` does it when 0.17's updater has put us in 0.17's place: move, and go on from there.
            if p.here() == Here::OldPlace && does != "well17" {
                let to = if p.installed().is_some_and(|v| !is_newer(&p.version, &v)) { Ok(p.now()) } else { let to = p.install(&mut |_| ()); life(&log, &format!("{its} moves itself: {to:?}")); to };
                if let Ok(to) = to { let _ = start_after_me(&to, &args.iter().map(String::as_str).collect::<Vec<_>>()); }
                drop(only);
                return;
            }
            if does == "dead" { life(&log, &format!("{its} is dead")); std::process::exit(3); }
            if p.went_back() { life(&log, &format!("{its} went back")); return; }
            if does == "dies" { life(&log, &format!("{its} dies")); std::process::exit(3); }
            life(&log, &format!("{its} runs from {:?} {}", p.here(), args.join(" ")));
            if does == "hangs" { std::thread::sleep(Duration::from_secs(60)); return; }
            let end = Stop::new();
            let e = end.clone();
            only.when_to_end(Box::new(move || e.set()));
            p.is_well();
            life(&log, &format!("{its} is well"));
            if does == "soon" { std::process::exit(3); }
            end.rest(Duration::from_millis(std::env::var("WF_LIFE").ok().and_then(|v| v.parse().ok()).unwrap_or(1500)));
            p.left();
            life(&log, &format!("{its} left{}", if end.is_set() { ", asked to" } else { "" }));
        }
    }
}
