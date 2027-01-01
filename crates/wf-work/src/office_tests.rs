//! What a request leaves behind in the real Excel, Word and PowerPoint, on a desktop of our own that nobody sees. Runs only with WINDFALL_OFFICE_TESTS=1, and
//! never beside one of them that is open already.
use crate::line::{FromWorker, Given};
use crate::pretend::{Trial, trial};
use crate::worker::tests::Works;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::child::{Child, How};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_office::{Any, Thing, Undone, under};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, HSTRING};

pub fn is_on() -> bool { let is = std::env::var_os("WINDFALL_OFFICE_TESTS").is_some(); if !is { eprintln!("left out: WINDFALL_OFFICE_TESTS is not set"); } is }
/// The numbers of its processes.
fn pids_of(exe: &str) -> Vec<u32> {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut found, mut more) = (Vec::new(), Process32FirstW(s, &mut e).is_ok());
        while more { if wf_base::text::from_wide(&e.szExeFile).eq_ignore_ascii_case(exe) { found.push(e.th32ProcessID); } more = Process32NextW(s, &mut e).is_ok(); }
        let _ = CloseHandle(s);
        found
    }
}
pub fn runs(exe: &str) -> bool { !pids_of(exe).is_empty() }
/// Those of its processes that have windows on the desktop of this test. `seen`: one of them is shown there.
pub fn here(exe: &str, seen: bool) -> Vec<u32> {
    extern "system" fn collect(h: HWND, all: LPARAM) -> BOOL { unsafe { (*(all.0 as *mut Vec<HWND>)).push(h); } true.into() }
    let mut all = Vec::<HWND>::new();
    unsafe { let d = GetThreadDesktop(GetCurrentThreadId()).unwrap(); let _ = EnumDesktopWindows(Some(d), Some(collect), LPARAM(&raw mut all as isize)); }
    pids_of(exe).into_iter().filter(|pid| all.iter().any(|h| { let mut p = 0; unsafe { GetWindowThreadProcessId(*h, Some(&mut p)) }; p == *pid && (!seen || unsafe { IsWindowVisible(*h) }.as_bool()) })).collect()
}
/// Asked before anything of it is shown: nothing may appear before the person.
pub fn is_here(exe: &str) { assert!(runs(exe) && here(exe, false) == pids_of(exe), "{exe} is on another desktop, and would be seen there"); }
/// What a test that failed has left on its own desktop: nobody else can end it.
pub fn sweep(exe: &str) { for p in here(exe, false) { eprintln!("{exe} {p} was left here by this test"); unsafe { if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, p) { let _ = TerminateProcess(h, 1); let _ = CloseHandle(h); } } } }
/// This thread is on a desktop of our own from here on.
pub fn aside() { unsafe { let d = CreateDesktopW(&HSTRING::from(format!("wfWork{}", std::process::id())), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None).unwrap(); SetThreadDesktop(d).unwrap(); } }
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// One at a time, and none when the person has one of these open.
pub fn alone(all: &[&str]) -> Option<std::sync::MutexGuard<'static, ()>> {
    if !is_on() { return None; }
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let from = Instant::now();
    while let Some(exe) = all.iter().find(|e| runs(e)) { if from.elapsed() > Duration::from_secs(15) { eprintln!("left out: {exe} is open here"); return None; } std::thread::sleep(Duration::from_millis(200)); }
    Some(one)
}
pub fn hidden(all: &'static [&'static str], f: impl FnOnce() + Send + 'static) {
    let Some(_one) = alone(all) else { return };
    let r = std::thread::Builder::new().stack_size(16 << 20).spawn(|| { aside(); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)); if r.is_err() { all.iter().for_each(|e| sweep(e)); } r }).unwrap().join();
    if let Ok(Err(e)) | Err(e) = r { std::panic::resume_unwind(e); }
}
/// How long it took until it was gone.
pub fn gone(exe: &str, most: u64) -> Duration { let at = Instant::now(); while runs(exe) { assert!(at.elapsed() < Duration::from_secs(most), "{exe} did not go"); std::thread::sleep(Duration::from_millis(50)); } at.elapsed() }
/// It is still there after so long.
fn stays(exe: &str) { std::thread::sleep(Duration::from_secs(7)); assert!(runs(exe), "{exe} went"); }
fn yes() -> Json { Json::Str("yes".into()) }
fn of(t: &Trial, request: &str, who: &str) -> Given { Given { request: request.into(), who: who.into(), ..t.given("make me a sheet") } }
pub fn as_text(p: &Path) -> String { format!("{:?}", p.display().to_string()) }
/// Nobody else has it open: it can be written over, moved and taken away.
fn is_free(p: &Path) -> bool { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(p).is_ok() }
pub fn is(t: &Thing, name: &str) -> bool { match t.get(name).unwrap() { Any::Bool(b) => b, Any::Num(n) => n != 0.0, a => panic!("{name}: {a:?}") } }
pub fn thing(a: Any) -> Thing { if let Any::Thing(t) = a { t } else { panic!("not a thing: {a:?}") } }
/// The test's own one goes, with all that is in it.
pub fn ends(t: Thing, exe: &str) { let _ = t.set("DisplayAlerts", Any::Bool(false)); let _ = t.call("Quit", vec![], vec![]); drop(t); gone(exe, 20); }

const EXCEL: &str = "EXCEL.EXE";
const MADE: [(&str, &str, &str, &str); 3] = [
    (EXCEL, "Excel.Application", "sums.xlsx", "const d = app.Workbooks.Add(); d.ActiveSheet.Range('A1').Value2 = 5;"),
    ("WINWORD.EXE", "Word.Application", "letter.docx", "const d = app.Documents.Add(); d.Content.InsertAfter('Dear Anna');"),
    ("POWERPNT.EXE", "PowerPoint.Application", "show.pptx", "const d = app.Presentations.Add(0); d.Slides.Add(1, 1).Shapes(1).TextFrame.TextRange.Text = 'Spring';"),
];

/// Started for a request, a file written in it, and the request is over: the file is free at once, and the program goes, also while the script's names still
/// hold on to it. The next request has one of its own, and what it finds under the old names says how to go on.
#[test]
fn what_a_request_has_begun_goes_with_it() {
    for (exe, program, name, made) in MADE {
        hidden(Box::leak(Box::new([exe])), move || {
            let t = trial(&format!("goes-{program}"), yes());
            let file = t.folder.join("work").join(name);
            let r = t.run("make it", &format!("const app = com('{program}'); {made} d.SaveAs({}); d.Name", as_text(&file)));
            assert!(r.text().contains(name) && runs(exe), "{}", r.text());
            let at = Instant::now();
            t.world.close("r1");
            let (took, free) = (at.elapsed(), is_free(&file));
            assert!(free, "{name} is still held {took:?} after the end");
            // And the next one begins while the old one is on its way out.
            let r = t.run_with(of(&t, "r2", "person"), "app.Name");
            assert!(r.text().contains("starts it anew"), "{}", r.text());
            let r = t.run_with(of(&t, "r2", "person"), &format!("const b = com('{program}'); b.Visible"));
            assert!(r.text().contains("started") && !r.text().contains("starts it anew") && r.text().contains("result:"), "{}", r.text());
            t.world.close("r2");
            eprintln!("{program}: free after {took:?}, gone after {:?}", gone(exe, 20));
            assert!(is_free(&file) && std::fs::metadata(&file).unwrap().len() > 1000);
        });
    }
}

/// Made and neither saved nor shown: it is the person's from then on, before their eyes, and asks again before it throws it away.
#[test]
fn what_was_not_saved_is_shown() {
    for (exe, program, _, made) in MADE {
        hidden(Box::leak(Box::new([exe])), move || {
            let t = trial(&format!("shown-{program}"), yes());
            let r = t.run("make it", &format!("const app = com('{program}'); app.DisplayAlerts = {}; {made} 'made'", if program.starts_with("Power") { "1" } else { "false" }));
            assert!(r.text().contains("made"), "{}", r.text());
            is_here(exe);
            t.world.close("r1");
            stays(exe);
            let x = Thing::open(program).unwrap().0;
            let alerts = x.get("DisplayAlerts").unwrap();
            assert!(is(&x, "Visible") && matches!(alerts, Any::Bool(true) | Any::Num(-1.0 | 2.0)), "{alerts:?}");
            let all = thing(x.get(if exe == EXCEL { "Workbooks" } else if program.starts_with("Word") { "Documents" } else { "Presentations" }).unwrap());
            let d = thing(all.get("1").unwrap());
            assert!(matches!(all.get("Count"), Ok(Any::Num(1.0))) && !is(&d, "Saved"));
            assert!(matches!(thing(d.get("Windows").unwrap()).get("Count"), Ok(Any::Num(1.0..))), "nobody can see it");
            // The next request finds it as the person's.
            let n = t.run_with(of(&t, "r2", "person"), &format!("const b = com('{program}'); b.Visible"));
            assert!(!n.text().contains("started"), "{}", n.text());
            t.world.close("r2");
            assert!(runs(exe));
            d.set("Saved", if exe == EXCEL { Any::Bool(true) } else { Any::Num(-1.0) }).unwrap();
            // The names of the scripts hold on to it as well.
            drop((d, all, t));
            ends(x, exe);
        });
    }
}

/// Made and saved, and then written in once more: what came last is in no file, and is shown like what never was in one.
#[test]
fn what_came_after_it_was_saved_is_shown() {
    for (exe, program, name, made) in MADE {
        hidden(Box::leak(Box::new([exe])), move || {
            let t = trial(&format!("after-{program}"), yes());
            let last = ["d.ActiveSheet.Range('A2').Value2 = 6;", "d.Content.InsertAfter(' LAST WORDS');", "d.Slides(1).Shapes(1).TextFrame.TextRange.Text = 'LAST WORDS';"][MADE.iter().position(|m| m.0 == exe).unwrap()];
            let r = t.run("make it", &format!("const app = com('{program}'); {made} d.SaveAs({}); {last} 'made'", as_text(&t.folder.join("work").join(name))));
            assert!(r.text().contains("made"), "{}", r.text());
            is_here(exe);
            t.world.close("r1");
            stays(exe);
            assert!(!here(exe, true).is_empty(), "nobody can see it");
            let x = Thing::open(program).unwrap().0;
            let d = thing(thing(x.get(if exe == EXCEL { "Workbooks" } else if program.starts_with("Word") { "Documents" } else { "Presentations" }).unwrap()).get("1").unwrap());
            assert!(!is(&d, "Saved"));
            d.set("Saved", if exe == EXCEL { Any::Bool(true) } else { Any::Num(-1.0) }).unwrap();
            drop((d, t));
            ends(x, exe);
        });
    }
}

/// Opened by the person a moment ago, and it does not stand on Windows' list yet when a big job asks for it: PowerPoint is one for everybody, and this one is theirs.
#[test]
fn what_the_person_has_just_opened_is_not_ours() {
    const SHOW: &str = "POWERPNT.EXE";
    hidden(&[SHOW], || {
        let first = trial("just", yes());
        let file = first.folder.join("work").join("show.pptx");
        first.run("make it", &format!("const app = com('PowerPoint.Application'); {} d.SaveAs({});", MADE[2].3, as_text(&file)));
        first.world.close("r1");
        gone(SHOW, 20);
        let program = wf_files::registry("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\powerpnt.exe", Some("(default)")).unwrap().remove(0).1.text().to_string();
        let desk = format!("WinSta0\\wfWork{}", std::process::id());
        for wait in [1000, 3000] {
            let t = trial(&format!("just-{wait}"), yes());
            let _theirs = Child::start(&How { desktop: Some(&desk), ..How::new(Path::new(&program), &[file.display().to_string()], &t.folder) }).unwrap();
            std::thread::sleep(Duration::from_millis(wait));
            let r = t.run_with(of(&t, "r2", "job"), "const app = com('PowerPoint.Application'); app.Name");
            eprintln!("after {wait} ms: {}", r.text());
            // A second one that only hands over to the first may be there for a moment.
            let from = Instant::now();
            while here(SHOW, false) != pids_of(SHOW) && from.elapsed() < Duration::from_secs(15) { std::thread::sleep(Duration::from_millis(100)); }
            is_here(SHOW);
            // What they write in it meanwhile.
            let x = Thing::open("PowerPoint.Application").unwrap().0;
            let all = thing(x.get("Presentations").unwrap());
            let from = Instant::now();
            let d = loop {
                if let Ok(Any::Thing(d)) = all.call("Item", vec![Any::Text("show.pptx".into())], vec![]) { break d; }
                assert!(from.elapsed() < Duration::from_secs(30), "their file is not open, but {:?}", all.get("Count"));
                std::thread::sleep(Duration::from_millis(100));
            };
            d.set("Saved", Any::Num(0.0)).unwrap();
            t.world.close("r2");
            wf_office::end_all();
            stays(SHOW);
            assert!(!r.text().contains("started") && !is(&d, "Saved"), "{}", r.text());
            d.set("Saved", Any::Num(-1.0)).unwrap();
            drop((d, all, t));
            ends(x, SHOW);
        }
    });
}

/// Stopped while it was at something, and something is in it that is in no file: it is shown as soon as it answers again.
#[test]
fn what_was_not_saved_is_shown_when_it_answers_again() {
    hidden(&[EXCEL], || {
        let t = trial("later", yes());
        let name = format!("wf-work-later-{}", std::process::id());
        let stop = Stop::named(&name);
        let person = std::thread::spawn(move || { let from = Instant::now(); while !runs(EXCEL) && from.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(20)); } std::thread::sleep(Duration::from_secs(5)); stop.set(); });
        t.run_with(Given { stop: name, ..of(&t, "r1", "person") }, &format!("const app = com('Excel.Application'); {} app.Wait(app.Evaluate('NOW()+12/86400'));", MADE[0].3));
        person.join().unwrap();
        is_here(EXCEL);
        t.world.close("r1");
        let at = Instant::now();
        while here(EXCEL, true).is_empty() { assert!(at.elapsed() < Duration::from_secs(40), "it is not shown"); std::thread::sleep(Duration::from_millis(100)); }
        eprintln!("shown after {:?}", at.elapsed());
        std::thread::sleep(Duration::from_secs(1));
        let (x, is_new) = Thing::open("Excel.Application").unwrap();
        assert!(!is_new);
        let d = thing(thing(x.get("Workbooks").unwrap()).get("1").unwrap());
        assert!(!is(&d, "Saved"));
        d.set("Saved", Any::Bool(true)).unwrap();
        drop((d, t));
        ends(x, EXCEL);
    });
}

/// Only looked into, and it was worked out anew when it was opened: nobody is shown a file for that.
#[test]
fn what_was_only_read_goes_unseen() {
    hidden(&[EXCEL], || {
        let t = trial("read", yes());
        let file = t.folder.join("work").join("today.xlsx");
        let r = t.run("make it", &format!("const a = com('Excel.Application'); const d = a.Workbooks.Add(); d.ActiveSheet.Range('A1').Formula = '=NOW()+RAND()'; d.SaveAs({}); d.Close(false); 'made'", as_text(&file)));
        assert!(r.text().contains("made"), "{}", r.text());
        t.world.close("r1");
        let r = t.run_with(of(&t, "r2", "person"), &format!("const b = com('Excel.Application').Workbooks.Open({}); [b.ActiveSheet.Range('A1').Value2 > 40000, b.Saved]", as_text(&file)));
        assert!(r.text().contains("true"), "{}", r.text());
        eprintln!("{}", r.text());
        t.world.close("r2");
        assert!(is_free(&file));
        gone(EXCEL, 20);
    });
}

/// Stopped in the middle, between two calls and inside of one that lasts.
#[test]
fn a_stop_in_the_middle_leaves_nothing_behind() {
    hidden(&[EXCEL], || {
        for (n, last) in ["while (true) { d.ActiveSheet.Range('A1').Value2; }", "app.Wait(app.Evaluate('NOW()+12/86400'));"].into_iter().enumerate() {
            let t = trial(&format!("stop-{n}"), yes());
            let file = t.folder.join("work").join("sums.xlsx");
            let (name, request) = (format!("wf-work-stop-{}-{n}", std::process::id()), format!("r{n}"));
            let stop = Stop::named(&name);
            let f = file.clone();
            let person = std::thread::spawn(move || { let from = Instant::now(); while !f.exists() && from.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(20)); } std::thread::sleep(Duration::from_millis(1500)); stop.set(); Instant::now() });
            let r = t.run_with(Given { stop: name, ..of(&t, &request, "person") }, &format!("const app = com('Excel.Application'); {} d.SaveAs({}); {last}", MADE[0].3, as_text(&file)));
            let heard = person.join().unwrap().elapsed();
            assert!(r.trouble.is_some() || r.text().contains("stopped"), "{}", r.text());
            let at = Instant::now();
            t.world.close(&request);
            let took = at.elapsed();
            assert!(took < Duration::from_secs(4), "the next request waited {took:?}");
            eprintln!("{last} heard after {heard:?}, over after {took:?}, gone after {:?}", gone(EXCEL, 40));
            assert!(is_free(&file));
        }
    });
}

/// A big job is made of several requests on a desktop that nobody sees: nothing of it goes between them, what it has not saved is kept and named, and it all goes
/// with the worker.
#[test]
fn a_job_keeps_what_it_has_begun_until_it_ends() {
    hidden(&[EXCEL], || {
        let t = trial("job", yes());
        let r = t.run_with(of(&t, "r1", "job"), &format!("const app = com('Excel.Application'); {} 'made'", MADE[0].3));
        assert!(r.text().contains("made"), "{}", r.text());
        t.world.close("r1");
        let id = t.heard.borrow().iter().find_map(|m| if let FromWorker::Kept { id, changes: 1.., .. } = m { id.clone() } else { None }).expect("what is not saved is told of");
        let r = t.run_with(of(&t, "r2", "job"), "d.ActiveSheet.Range('A1').Value2 + 1");
        assert!(r.text().contains('6'), "{}", r.text());
        t.world.close("r2");
        assert!(runs(EXCEL));
        let at = Instant::now();
        wf_office::end_all();
        eprintln!("a job's Excel is gone after {:?} and {:?}", at.elapsed(), gone(EXCEL, 3));
        // It was never in a file: taking the request back lays it where they find it. In a folder of this test, for theirs is not ours to write in.
        let home = t.folder.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let back = wf_office::undo(&t.folder.join("undo").join(id), &home, &Stop::new());
        let [(_, Undone::Beside(p, _))] = &back[..] else { panic!("{back:?}") };
        assert!(p.starts_with(&home) && wf_office::table_of(p, None, &Stop::new()).unwrap().1.iter().flatten().any(|c| c.num() == Some(5.0)), "{p:?}");
    });
}

/// An Excel that is the person's, as far as anybody can tell: ours, seen, and not begun by a request.
fn theirs(f: impl FnOnce(&Thing, &dyn Fn(&str) -> Thing)) {
    let x = wf_office::own("Excel.Application").unwrap();
    let folder = std::env::temp_dir().join(format!("wf-work-theirs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    under(&Stop::new(), || {
        let add = |name: &str| { let b = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap()); thing(thing(b.get("ActiveSheet").unwrap()).call("Range", vec![Any::Text("A1".into())], vec![]).unwrap()).set("Value2", Any::Num(1.0)).unwrap(); b.call("SaveAs", vec![Any::Text(folder.join(name).display().to_string())], vec![]).unwrap(); b };
        let first = add("first.xlsx");
        is_here(EXCEL);
        x.set("Visible", Any::Bool(true)).unwrap();
        for s in ["DisplayAlerts", "ScreenUpdating", "EnableEvents", "Interactive"] { x.set(s, Any::Bool(true)).unwrap(); }
        x.set("Calculation", Any::Num(-4105.0)).unwrap();
        // How formulas are worked out is a change in it.
        first.call("Save", vec![], vec![]).unwrap();
        drop(first);
        f(&x, &add);
        let _ = x.set("DisplayAlerts", Any::Bool(false));
    });
    drop(x);
    gone(EXCEL, 20);
    let _ = std::fs::remove_dir_all(&folder);
}
const SWITCHES: [&str; 5] = ["DisplayAlerts", "ScreenUpdating", "EnableEvents", "Interactive", "Visible"];

/// What a script turns off in the person's own program is on again when it is over: also when it broke, and when it was stopped. How it works out its formulas
/// stays as it was told, when the script came to its end.
#[test]
fn switches_of_the_persons_own_go_back() {
    hidden(&[EXCEL], || theirs(|x, _| {
        let t = trial("switches", yes());
        let off = "const app = com('Excel.Application'); app.DisplayAlerts = false; app.Workbooks(1).Application.ScreenUpdating = false; app.EnableEvents = false; app.DisplayAlerts = false; app.Interactive = false; app.Visible = false;";
        let (auto, manual) = (-4105.0, -4135.0);
        let calc = |is: f64| assert!(matches!(x.get("Calculation"), Ok(Any::Num(n)) if n == is), "{:?}", x.get("Calculation"));
        let all_on = |how: &str| for s in SWITCHES { assert!(is(x, s), "{s} stays off {how}"); };
        let r = t.run("sort it", &format!("{off} app.Calculation = {manual}; [app.Visible, app.DisplayAlerts].join()"));
        assert!(r.text().contains("false,false"), "{}", r.text());
        all_on("after a script");
        calc(manual);
        let r = t.run("sort it", &format!("{off} app.Calculation = {auto}; throw new Error('broke')"));
        assert!(r.text().contains("broke"), "{}", r.text());
        all_on("after an error");
        calc(manual);
        let name = format!("wf-work-switch-{}", std::process::id());
        let stop = Stop::named(&name);
        let person = std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(3)); stop.set(); });
        let r = t.run_with(Given { stop: name, ..of(&t, "r1", "person") }, &format!("{off} app.Calculation = {auto}; while (true) {{ app.Name; }}"));
        person.join().unwrap();
        all_on(&format!("after a stop: {}", r.text()));
        calc(manual);
        // done() in the middle is an end like any other.
        t.run_with(of(&t, "r2", "person"), &format!("{off} app.Calculation = {auto}; done('That is it.')"));
        all_on("after done()");
        calc(auto);
        t.world.close("r2");
        all_on("when the request is over");
        assert!(runs(EXCEL));
    }));
}

/// Quitting the person's own with work in it: one question with the names of what would be lost. With nothing to lose there is none, and none for one of ours.
#[test]
fn quitting_the_persons_own_is_asked_about_once() {
    hidden(&[EXCEL], || theirs(|x, add| {
        let quit = "com('Excel.Application').Quit(); 'quit'";
        let questions = |t: &Trial| t.heard.borrow_mut().drain(..).filter_map(|m| if let FromWorker::Ask { asked, .. } = m { Some(format!("{:?}", asked.with)) } else { None }).collect::<Vec<_>>();
        let write = |b: &Thing| thing(thing(b.get("ActiveSheet").unwrap()).call("Range", vec![Any::Text("A1".into())], vec![]).unwrap()).set("Value2", Any::Num(2.0)).unwrap();
        let no = trial("quit-no", Json::Str("no".into()));
        for n in ["second.xlsx", "third.xlsx"] { write(&add(n)); }
        no.run("tidy up", quit);
        let q = questions(&no);
        assert!(q.len() == 1 && q[0].contains("why.unsaved") && q[0].contains("second.xlsx") && q[0].contains("third.xlsx") && !q[0].contains("first.xlsx"), "{q:?}");
        assert!(matches!(thing(x.get("Workbooks").unwrap()).get("Count"), Ok(Any::Num(3.0))));
        no.world.close("r1");
        // Ten of them, more than are copied: one question still, with as many names as are read in one.
        for n in 4..11 { write(&add(&format!("no {n}.xlsx"))); }
        no.run_with(of(&no, "r2", "person"), quit);
        let q = questions(&no);
        assert!(q.len() == 1 && q[0].matches(".xlsx").count() == 5 && q[0].contains("…") && !q[0].contains("first.xlsx"), "{q:?}");
        no.world.close("r2");
        for b in thing(x.get("Workbooks").unwrap()).each().unwrap() { thing(b).call("Save", vec![], vec![]).unwrap(); }
        let t = trial("quit-saved", yes());
        let r = t.run("close Excel", quit);
        assert!(r.text().contains("quit") && questions(&t).is_empty(), "{} {:?}", r.text(), t.asked());
        t.world.close("r1");
    }));
    // One of ours, with something unsaved in it.
    hidden(&[EXCEL], || {
        let t = trial("quit-ours", yes());
        let r = t.run("add it up", &format!("const app = com('Excel.Application'); app.DisplayAlerts = false; {} app.Quit(); 'quit'", MADE[0].3));
        assert!(r.text().contains("quit") && t.asked().is_empty(), "{} {:?}", r.text(), t.asked());
        t.world.close("r1");
        gone(EXCEL, 20);
    });
}

pub const WORD: &str = "WINWORD.EXE";
/// Word is at this for a long time, and hears nobody meanwhile.
const LONG: &str = "d.Content.InsertAfter('one\\ttwo\\tthree\\r'.repeat(9000)); write('begun.txt', 'x'); d.Content.ConvertToTable(1);";
/// The app waits for a second and a half until a script that was stopped is over, and then ends the worker, and nobody would be left to see to Word. What is in no file is
/// shown as soon as Word answers again, however long that takes.
#[test]
fn a_stop_in_a_long_call_is_over_in_time_and_loses_nothing() {
    hidden(&[WORD], || {
        let w = Works::new("long");
        let file = as_text(&w.folder.join("work").join("letter.docx"));
        let (over, next) = w.is_stopped(format!("const app = com('Word.Application'); const d = app.Documents.Add(); d.Content.InsertAfter('Dear Anna'); d.SaveAs({file}); {LONG}"));
        let at = Instant::now();
        is_here(WORD);
        let was_seen = !here(WORD, true).is_empty();
        while here(WORD, true).is_empty() { assert!(runs(WORD) && at.elapsed() < Duration::from_secs(150), "{over:?} {next:?}: it is not shown after {:?}, there: {}", at.elapsed(), runs(WORD)); std::thread::sleep(Duration::from_millis(100)); }
        eprintln!("shown {:?} after that", at.elapsed());
        // Until it has been seen to, which ends after five seconds at the latest, it is nobody's to work in.
        std::thread::sleep(Duration::from_secs(6));
        let (x, is_new) = Thing::open("Word.Application").unwrap();
        let d = thing(thing(x.get("Documents").unwrap()).get("1").unwrap());
        assert!(!is_new && !is(&d, "Saved"));
        d.set("Saved", Any::Bool(true)).unwrap();
        drop(d);
        w.ends();
        ends(x, WORD);
        assert!(!was_seen && over < Duration::from_millis(1500) && next < Duration::from_secs(3), "over after {over:?}, the next after {next:?}");
    });
}
/// The same in the person's own Word: what the script had turned off is on again when it answers, and no other script has to come for that.
#[test]
fn switches_go_back_when_it_answers_again() {
    hidden(&[WORD], || {
        let x = wf_office::own("Word.Application").unwrap();
        let doc = thing(thing(x.get("Documents").unwrap()).call("Add", vec![], vec![]).unwrap());
        is_here(WORD);
        x.set("Visible", Any::Bool(true)).unwrap();
        x.set("DisplayAlerts", Any::Num(-1.0)).unwrap();
        let w = Works::new("switch");
        let (over, next) = w.is_stopped(format!("const app = com('Word.Application'); const d = app.ActiveDocument; app.DisplayAlerts = 0; app.ScreenUpdating = false; {LONG}"));
        let at = Instant::now();
        let is_on = || matches!(x.get("DisplayAlerts"), Ok(Any::Num(-1.0))) && matches!(x.get("ScreenUpdating"), Ok(Any::Bool(true)));
        while !is_on() { assert!(at.elapsed() < Duration::from_secs(150), "{over:?} {next:?}: {:?} {:?}", x.get("DisplayAlerts"), x.get("ScreenUpdating")); std::thread::sleep(Duration::from_millis(200)); }
        eprintln!("on again {:?} after that; Word's own list still takes down one step: {:?}", at.elapsed(), thing(x.get("UndoRecord").unwrap()).get("IsRecordingCustomRecord"));
        w.ends();
        let _ = doc.set("Saved", Any::Bool(true));
        drop((doc, x));
        gone(WORD, 30);
        assert!(over < Duration::from_millis(1500) && next < Duration::from_secs(3), "over after {over:?}, the next after {next:?}");
    });
}
