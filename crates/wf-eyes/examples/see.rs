//! Says what Windfall sees of a window and how long each part took, and saves a picture of it:
//!
//!   see [part of a title, or a program] [--rounds 3] [--most 6000] [--all] [--at x,y] [--picture C:/path.jpg] [--watch 2000]
//!   see … --hidden "command" [--wait 3000]    starts that program on a desktop nobody sees, looks at it there, and ends it
//!
//! For measuring. It changes nothing on the computer.
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::*;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }

/// Runs `command` and then this program again, both on a desktop of their own. All of it ends when we do.
fn hidden(command: &str, wait: u64, args: &[String]) {
    use windows::Win32::System::{JobObjects::*, StationsAndDesktops::*, Threading::*};
    use windows::core::{PCWSTR, PWSTR};
    let name = format!("wf-eyes-{}", std::process::id());
    let start = |command: &str, flags: PROCESS_CREATION_FLAGS, job: windows::Win32::Foundation::HANDLE| unsafe {
        let mut on = wf_base::text::wide(&format!("WinSta0\\{name}"));
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(on.as_mut_ptr()), ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        let mut c = wf_base::text::wide(command);
        CreateProcessW(None, Some(PWSTR(c.as_mut_ptr())), None, None, true, flags | CREATE_SUSPENDED, None, None, &si, &mut pi).expect("not started");
        AssignProcessToJobObject(job, pi.hProcess).expect("not in the job");
        ResumeThread(pi.hThread);
        pi.hProcess
    };
    unsafe {
        let wide = wf_base::text::wide(&name);
        let _desktop = CreateDesktopW(PCWSTR(wide.as_ptr()), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).expect("no desktop");
        let job = CreateJobObjectW(None, None).expect("no job");
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &l as *const _ as *const _, size_of_val(&l) as u32).expect("no limit");
        start(command, CREATE_NO_WINDOW, job);
        std::thread::sleep(Duration::from_millis(wait));
        let me = std::env::current_exe().expect("no path");
        let all: Vec<String> = std::iter::once(me.display().to_string()).chain(args.iter().cloned()).map(|a| format!("\"{a}\"")).collect();
        let me = start(&all.join(" "), PROCESS_CREATION_FLAGS(0), job);
        WaitForSingleObject(me, 90_000);
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, has_value: bool| -> Option<String> { let i = args.iter().position(|a| a == name)?; args.remove(i); if has_value { (i < args.len()).then(|| args.remove(i)) } else { Some(String::new()) } };
    let wait = take("--wait", true).and_then(|w| w.parse().ok()).unwrap_or(3000);
    if let Some(c) = take("--hidden", true) { return hidden(&c, wait, &args); }
    let rounds: usize = take("--rounds", true).and_then(|w| w.parse().ok()).unwrap_or(3);
    let most: usize = take("--most", true).and_then(|w| w.parse().ok()).unwrap_or(6000);
    let all = take("--all", false).is_some();
    let point = take("--at", true).and_then(|p| { let (x, y) = p.split_once(',')?; Some((x.parse().ok()?, y.parse().ok()?)) });
    let picture = take("--picture", true);
    let screen = take("--screen", false).is_some();
    let hold: Option<u64> = take("--hold", true).and_then(|w| w.parse().ok());
    let watch: Option<u64> = take("--watch", true).and_then(|w| w.parse().ok());
    let text = take("--text", false).is_some();
    let before = take("--before", false).is_some();
    let ocr = take("--words", false).is_some();
    let quiet = take("--quiet", false).is_some();
    let raw = take("--raw", false).is_some();
    let want = args.first().cloned().unwrap_or_default().to_lowercase();
    // SAFETY: nothing else runs yet.
    unsafe { std::env::set_var("WF_EYES_TIMES", "1"); if raw { std::env::set_var("WF_EYES_RAW", "1"); } }

    let t = Instant::now();
    let eyes = Eyes::open(Private::default());
    println!("eyes open: {:.1} ms", ms(t));
    let t = Instant::now();
    let windows = eyes.windows();
    println!("{} windows: {:.1} ms", windows.len(), ms(t));
    let t = Instant::now();
    let front = eyes.front();
    println!("the front one: {:.2} ms, shut out: {:?}", ms(t), eyes.shut_out());
    // Private ones are only counted.
    for w in windows.iter().filter(|w| !quiet && !w.is_private) { println!("  {:?} ({}, {}) {} {:?} {:?}{}{}", w.title, w.app, w.app_name, w.class, w.rect, w.size, if w.is_front { " FRONT" } else { "" }, if w.is_stuck { " STUCK" } else { "" }); }
    let Some(w) = (if want.is_empty() { front } else { windows.into_iter().find(|w| w.title.to_lowercase().contains(&want) || w.app == want) }) else { println!("no such window"); return };
    let stop = Stop::new();
    // What is told by other ways than a reading, before there was one: of a private page nothing may be.
    if before { println!("before any reading: focus {:?}, in the middle {:?}, marked {:?}, text {:?}", eyes.focus().map(|f| (f.name, f.value)), eyes.at(w.rect.middle().0, w.rect.middle().1).map(|f| (f.name, f.value)), eyes.marked_text(50), eyes.text(Of::Window(w.id), 50, &stop)); }
    let mut last: Option<std::sync::Arc<Scene>> = None;
    let mut took = Vec::new();
    for round in 0..rounds {
        let t = Instant::now();
        match eyes.scene(w.id, Duration::from_millis(5000), &stop) {
            Ok(s) => {
                took.push(ms(t));
                println!("\nreading {}: {:.1} ms, {} controls, whole: {}", round + 1, ms(t), s.controls.len(), s.whole);
                for (what, t) in eyes.times() { println!("  {t:7.1} ms  {what}"); }
                if let Some(b) = &last { let (t, since) = (Instant::now(), s.told_since(b, most)); println!("  since the last one ({:.2} ms): {}", ms(t), wf_base::text::cut(&since.replace('\n', " / "), 600)); let same = s.controls.iter().filter(|c| c.n > 0 && b.by_number(c.n).is_some()).count(); println!("  {same} of {} numbers are the same", s.controls.iter().filter(|c| c.n > 0).count()); }
                last = Some(s);
            }
            Err(e) => { println!("\nreading {}: {:?} after {:.1} ms", round + 1, e, ms(t)); for (what, t) in eyes.times() { println!("  {t:7.1} ms  {what}"); } }
        }
    }
    let Some(s) = last else { return };
    let t = Instant::now();
    let told = s.told(most);
    println!("\ntold in {:.2} ms, {} letters:\n{told}\n", ms(t), told.chars().count());
    if all { for (i, c) in s.controls.iter().enumerate() { println!("{i:4} <{:>4} [{}] {:?} {:?} {:?} {:?} {:?} {} {} {}", c.parent.map_or(-1, |p| p as i64), c.n, c.kind, wf_base::text::cut(&c.name, 60), c.value.as_ref().map(|v| wf_base::text::one_line(v, 40)), c.rect, c.state, c.class, c.auto_id, c.made_by); } }
    let t = Instant::now();
    let f = eyes.focus();
    println!("focus: {:.1} ms, {:?}", ms(t), f.map(|f| (f.kind, f.name, f.class)));
    if let Some(c) = s.controls.iter().find(|c| c.n > 0 && !c.state.is_out_of_sight) {
        let t = Instant::now();
        let a = eyes.again(c);
        println!("again [{}] {:?}: {:.1} ms, {:?}", c.n, c.name, ms(t), a.map(|a| (a.kind, a.name, a.can)));
        let (x, y) = point.unwrap_or(c.rect.middle());
        let t = Instant::now();
        let a = eyes.at(x, y);
        println!("at {x},{y}: {:.1} ms, {:?}", ms(t), a.map(|a| (a.n, a.kind, a.name)));
    }
    if text {
        let t = Instant::now();
        let all = eyes.text(Of::Window(w.id), 200_000, &stop);
        println!("text: {:.1} ms, {:?}", ms(t), all.map(|a| (a.chars().count(), wf_base::text::cut(&a, 1500))));
        for c in s.controls.iter().filter(|c| !c.state.is_out_of_sight && matches!(c.kind, Kind::Field | Kind::Document | Kind::List | Kind::Table)).take(6) { let t = Instant::now(); let a = eyes.text(Of::Control(c), 2000, &stop); println!("text of [{}] {:?} {:?}: {:.1} ms, {:?}", c.n, c.kind, c.name, ms(t), a.map(|a| (a.chars().count(), wf_base::text::cut(&a, 200)))); }
        let t = Instant::now();
        let m = eyes.marked_text(2000);
        println!("marked: {:.1} ms, {:?}", ms(t), m);
    }
    if ocr {
        for format in [Format::Raw, Format::Jpeg(80)] {
            match eyes.picture(Shot { of: Part::Window(w.id), longest: None, numbers: false, format }, &stop) {
                Ok(p) => { let t = Instant::now(); let v = eyes.words_in(&p, &stop); println!("words in it, {format:?}: {:.1} ms, {}: {}", ms(t), v.len(), v.iter().take(80).map(|c| format!("[{}] {:?} {},{}", c.n, c.name, c.rect.x, c.rect.y)).collect::<Vec<_>>().join(" ")); }
                Err(e) => println!("no picture: {e:?}"),
            }
        }
    }
    let t = Instant::now();
    println!("known: {:?} in {:.2} ms", eyes.known().map(|k| k.controls.len()), ms(t));
    let t = Instant::now();
    let watching = eyes.watch(Some(w.id));
    println!("watching: {:.1} ms", ms(t));
    let t = Instant::now();
    let c = watching.settle(Duration::from_millis(80), Duration::from_millis(watch.unwrap_or(1000)), &stop);
    println!("settled after {:.0} ms: any {}, first {:?}, calm {:?}, controls {}, focus {}, picture {:.2} {:?}, blind {}, opened {}", ms(t), c.is_any(), c.first, c.calm, c.controls, c.focus_moved, c.picture, c.place, c.blind, c.opened.len());
    let Some(path) = picture else { return };
    for round in 0..4 {
        let t = Instant::now();
        let shot = Shot { of: if screen { Part::Screen } else { Part::Window(w.id) }, longest: Some(1280), numbers: round == 3, format: Format::Jpeg(75) };
        match eyes.picture(shot, &stop) {
            Ok(p) => { println!("picture: {:.1} ms, {} x {} of {:?}, {} bytes", ms(t), p.w, p.h, p.of, p.bytes.len()); if round == 0 || round == 3 { let _ = std::fs::write(path.replace(".jpg", &format!("-{round}.jpg")), &p.bytes); } }
            Err(e) => println!("picture: {e:?} after {:.1} ms", ms(t)),
        }
        for (what, t) in eyes.times() { println!("  {t:7.1} ms  {what}"); }
        if let Some(h) = hold { std::thread::sleep(Duration::from_millis(h)); }
    }
}
