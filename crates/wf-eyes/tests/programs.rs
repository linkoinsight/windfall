//! The eyes on programs made in other ways: Windows Forms, WPF, a browser, and what comes with Windows. Only with WINDFALL_SCREEN_TESTS=1, and meant
//! for a test computer: they start programs, and end them again.
//!   WF_PACE="winforms 100;wpf 500;edge 1500;app settings;exe C:\Program Files\...\a.exe;open Notes" … how_long_it_takes --nocapture    says how long each reading and question takes
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::*;

fn is_here() -> bool { std::env::var("WINDFALL_SCREEN_TESTS").is_ok_and(|v| v == "1") }
fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }
const LONG: Duration = Duration::from_secs(8);

struct Program { child: Option<std::process::Child>, /** Somebody else has it open. */ is_theirs: bool, id: WinId, folder: PathBuf, eyes: Eyes, title: String }
impl Drop for Program {
    fn drop(&mut self) {
        // Whatever it has started ends with it. What Windows keeps running itself is asked to close.
        if self.is_theirs { return; }
        if let Some(c) = &mut self.child { let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &c.id().to_string()]).output(); let _ = c.wait(); }
        else if self.id != 0 { use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*}; let _ = unsafe { PostMessageW(Some(HWND(self.id as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }; }
        for _ in 0..10 { if self.folder.as_os_str().is_empty() || std::fs::remove_dir_all(&self.folder).is_ok() { break; } std::thread::sleep(Duration::from_millis(200)); }
    }
}
impl Program {
    fn folder() -> PathBuf {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let f = std::env::temp_dir().join(format!("wf-eyes-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&f).unwrap();
        f
    }
    fn wait(mut self, is_it: impl Fn(&Window) -> bool) -> Program {
        self.id = Stop::new().until(Duration::from_secs(60), || self.eyes.windows().into_iter().find(|w| is_it(w))).unwrap_or_else(|| panic!("the window of {} did not come", self.title)).id;
        self
    }
    fn script(eyes: &Eyes, text: &str, title: &str, many: usize) -> Program {
        let (folder, title) = (Program::folder(), format!("{title} {}", std::process::id()));
        let file = folder.join("it.ps1");
        std::fs::write(&file, text).unwrap();
        let child = std::process::Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-STA", "-WindowStyle", "Hidden", "-File"]).arg(&file).args([&title, &many.to_string()]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let t = title.clone();
        Program { child: Some(child), is_theirs: false, id: 0, folder, eyes: eyes.clone(), title }.wait(|w| w.title == t)
    }
    /// A page of ours in a browser that has never been started before.
    fn page(eyes: &Eyes, address: &str, title: &str, folder: PathBuf) -> Program {
        let edge = ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"].into_iter().find(|p| std::path::Path::new(p).exists()).expect("no Edge");
        let child = std::process::Command::new(edge).arg(format!("--user-data-dir={}", folder.join("profile").display())).args(["--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-position=10,10", "--window-size=1220,740", "--new-window", address]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let t = title.to_string();
        Program { child: Some(child), is_theirs: false, id: 0, folder, eyes: eyes.clone(), title: title.into() }.wait(|w| w.title.starts_with(&t) && w.app == "msedge")
    }
    /// Has the program of ours do that, and comes back when it has.
    fn tell(&self, what: &str) {
        let (new, file) = (self.folder.join("do.new"), self.folder.join("do.txt"));
        std::fs::write(&new, what).unwrap();
        std::fs::rename(&new, &file).unwrap();
        assert!(within(Duration::from_secs(5), || (!file.exists()).then_some(())).is_some(), "it did not hear");
        std::thread::sleep(Duration::from_millis(150));
    }
    fn html(eyes: &Eyes, many: usize) -> Program {
        let (folder, title) = (Program::folder(), format!("Order page {many}"));
        let file = folder.join("page.html");
        let boxes: String = (0..many.div_ceil(6)).map(|n| format!("<fieldset><legend>Box {n}</legend><label for=f{n}>Name {n}</label><input id=f{n} value='value {n}' size=5><label><input type=checkbox {}>Tick {n}</label><button>Go {n}</button><select aria-label='Choice {n}'><option>Red<option>Blue</select></fieldset>", if n % 2 == 0 { "checked" } else { "" })).collect();
        std::fs::write(&file, format!("<!doctype html><meta charset=utf-8><title>{title}</title><style>body{{font:9px sans-serif;margin:4px}}fieldset{{display:inline-block;width:270px;margin:1px;padding:0 2px}}input,button,select{{font:9px sans-serif}}#rows{{float:left;width:150px;height:200px;overflow:auto}}</style><div id=rows role=list aria-label=Rows>{}</div><div>{boxes}</div>", (1..=200).map(|i| format!("<div role=listitem>Row {i}</div>")).collect::<String>())).unwrap();
        Program::page(eyes, &format!("file:///{}", file.display().to_string().replace('\\', "/")), &title, folder)
    }
    /// One that comes with Windows. One that is open already is somebody's, and left alone.
    fn app(eyes: &Eyes, what: &str) -> Program {
        let (start, is): (&str, fn(&Window) -> bool) = match what {
            "settings" => ("ms-settings:display", |w| w.app == "systemsettings"),
            "explorer" => ("C:\\Windows", |w| w.app == "explorer" && w.class == "CabinetWClass"),
            "calculator" => ("calc.exe", |w| w.app.starts_with("calc") || w.class == "ApplicationFrameWindow" && w.app != "systemsettings"),
            "notepad" => ("notepad.exe", |w| w.app == "notepad"),
            "paint" => ("mspaint.exe", |w| w.app == "mspaint"),
            _ => panic!("what is {what}?"),
        };
        let old: Vec<WinId> = eyes.windows().iter().map(|w| w.id).collect();
        std::process::Command::new("cmd").args(["/c", "start", "", start]).spawn().unwrap().wait().unwrap();
        Program { child: None, is_theirs: false, id: 0, folder: PathBuf::new(), eyes: eyes.clone(), title: what.into() }.wait(|w| is(w) && !old.contains(&w.id))
    }
    /// Any other, by where it lies on that computer.
    fn exe(eyes: &Eyes, line: &str) -> Program {
        let old: Vec<WinId> = eyes.windows().iter().map(|w| w.id).collect();
        let (path, more) = line.split_once(".exe ").map_or((line.to_string(), Vec::new()), |(p, m)| (format!("{p}.exe"), m.split(' ').map(String::from).collect()));
        let child = std::process::Command::new(&path).args(more).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        Program { child: Some(child), is_theirs: false, id: 0, folder: PathBuf::new(), eyes: eyes.clone(), title: line.into() }.wait(|w| !old.contains(&w.id) && w.rect.w > 200)
    }
    /// One that is open already, by a part of its title. It is only read.
    fn open(eyes: &Eyes, title: &str) -> Program { Program { child: None, is_theirs: true, id: 0, folder: PathBuf::new(), eyes: eyes.clone(), title: title.into() }.wait(|w| w.title.contains(title)) }
    fn start(eyes: &Eyes, what: &str) -> Program {
        let (kind, of) = what.trim().split_once(' ').unwrap_or((what.trim(), "100"));
        let many = || of.parse().unwrap();
        match kind { "winforms" => Program::script(eyes, include_str!("programs/winforms.ps1"), "Forms", many()), "wpf" => Program::script(eyes, include_str!("programs/wpf.ps1"), "Wpf", many()), "edge" => Program::html(eyes, many()), "app" => Program::app(eyes, of), "exe" => Program::exe(eyes, of), "open" => Program::open(eyes, of), _ => panic!("what is {what}?") }
    }
}
fn eyes() -> Eyes {
    // SAFETY: before there is any other thread that reads it.
    unsafe { std::env::set_var("WF_EYES_TIMES", "1") };
    Eyes::open(Private::default())
}
fn read(e: &Eyes, id: WinId) -> Arc<Scene> { e.scene(id, LONG, &Stop::new()).unwrap() }
fn is_slow(s: &Scene) -> bool { s.took > Duration::from_millis(1500) }
/// Until it says the same twice.
/// One of ours that is still being put together does not answer for some seconds, and says so.
fn read_calm(e: &Eyes, id: WinId) -> Arc<Scene> { let mut last = within(Duration::from_secs(25), || e.scene(id, LONG, &Stop::new()).ok()).expect("it does not answer"); for _ in 0..20 { std::thread::sleep(Duration::from_millis(300)); let new = read(e, id); if new.controls.len() == last.controls.len() && new.whole { return new; } last = new; } last }

/// How long it took each time: how many times, the one in the middle, the least and the most.
fn line(of: &str, what: &str, mut v: Vec<f64>) {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { return; }
    println!("T|{of}|{what}|{}|{:.1}|{:.1}|{:.1}", v.len(), v[v.len() / 2], v[0], v[v.len() - 1]);
}
fn times(n: usize, mut f: impl FnMut()) -> Vec<f64> { (0..n).map(|_| { let t = Instant::now(); f(); ms(t) }).collect() }

#[test]
fn how_long_it_takes() {
    let Ok(all) = std::env::var("WF_PACE") else { return };
    if !is_here() { return; }
    // WF_PACE_SHORT=1 only reads, to see what is told.
    let (e, is_short) = (eyes(), std::env::var_os("WF_PACE_SHORT").is_some());
    for what in all.split(';').filter(|w| !w.trim().is_empty()) {
        let what = what.trim();
        let t = Instant::now();
        let p = Program::start(&e, what);
        println!("{what}: its window came after {:.0} ms", ms(t));
        let t = Instant::now();
        let first = read(&e, p.id);
        line(what, "the first reading", vec![ms(t)]);
        println!("  {} controls, whole {}", first.controls.len(), first.whole);
        read_calm(&e, p.id);
        std::thread::sleep(Duration::from_millis(1500));
        let mut parts: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
        // A slow one is not asked so often.
        let rounds = if is_short { 3 } else if is_slow(&first) { 5 } else { 15 };
        let v = (0..rounds).map(|_| {
            let t = Instant::now();
            read(&e, p.id);
            let took = ms(t);
            for (k, t) in e.times() { if ["made of it", "with the keyboard found"].contains(&&*k) || k.starts_with("read, ") || k.starts_with("more of") { parts.entry(k).or_default().push(t); } }
            std::thread::sleep(Duration::from_millis(60));
            took
        }).collect();
        line(what, "a reading", v);
        for (k, v) in parts { line(what, &format!("  of it: {k}"), v); }
        let s = read(&e, p.id);
        for (k, t) in e.times() { println!("    {t:7.1} ms  {k}"); }
        if let Ok(d) = std::env::var("WF_PACE_TOLD") { let _ = std::fs::create_dir_all(&d); let _ = std::fs::write(format!("{d}/{}.txt", what.rsplit(['\\', '/']).next().unwrap_or(what).replace(' ', "-")), s.told(200_000).split('\n').skip(1).map(|l| l.chars().filter(|c| !c.is_control()).collect::<String>() + "\n").collect::<String>()); }
        println!("  {} controls, whole {}", s.controls.len(), s.whole);
        if is_short { continue; }
        for kind in [Kind::Button, Kind::ListItem, Kind::Field] {
            if let Some(c) = s.controls.iter().filter(|c| c.kind == kind && c.n > 0 && !c.state.is_out_of_sight).nth(1) {
                line(what, &format!("again, a {}", kind.name()), times(15, || { e.again(c); }));
                let (x, y) = c.rect.middle();
                line(what, &format!("at, a {}", kind.name()), times(10, || { e.at(x, y); }));
            }
        }
        line(what, "focus", times(15, || { e.focus(); }));
        line(what, "watch, begun", times(15, || { let _w = e.watch(Some(p.id)); }));
        line(what, "watch, so far", (0..15).map(|_| { let w = e.watch(Some(p.id)); let t = Instant::now(); w.so_far(); ms(t) }).collect());
        // One that nobody has watched just before: other eyes, that have read nothing.
        line(what, "watch, begun anew", (0..5).map(|_| { let e = eyes(); e.windows(); let t = Instant::now(); let _w = e.watch(Some(p.id)); ms(t) }).collect());
        line(what, "watch, nothing came", (0..5).map(|_| { std::thread::sleep(Duration::from_millis(400)); let w = e.watch(Some(p.id)); let t = Instant::now(); w.settle(Duration::from_millis(35), Duration::from_millis(1500), &Stop::new()); ms(t) }).collect());
        line(what, "text of the window", times(rounds.min(5), || { let _ = e.text(Of::Window(p.id), 200_000, &Stop::new()); }));
    }
}

// ---- whether it is true

fn control<'a>(s: &'a Scene, kind: Kind, name: &str) -> &'a Control { s.controls.iter().find(|c| c.kind == kind && c.name == name).unwrap_or_else(|| panic!("no {name} in {}", s.told(3000))) }
fn within<T>(most: Duration, f: impl FnMut() -> Option<T>) -> Option<T> { Stop::new().until(most, f) }
/// Pages of ours, some of which take their time: what lies at each address, and how long it waits before the first of it and before the rest.
fn serve(pages: &'static [(&'static str, u64, &'static str, u64, &'static str)]) -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    std::thread::spawn(move || for s in l.incoming().flatten() {
        std::thread::spawn(move || {
            let (mut s, mut b) = (s, [0u8; 4096]);
            let n = s.read(&mut b).unwrap_or(0);
            let asked = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or("/").to_string();
            let Some((_, first, one, then, rest)) = pages.iter().find(|p| p.0 == asked) else { let _ = write!(s, "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n"); return };
            std::thread::sleep(Duration::from_millis(*first));
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html>{one}{}", " ".repeat(4000)).and_then(|_| s.flush());
            std::thread::sleep(Duration::from_millis(*then));
            let _ = write!(s, "{rest}");
        });
    });
    at
}

#[test]
fn a_page_is_not_its_browser() {
    if !is_here() { return; }
    let e = eyes();
    let at = serve(&[
        ("/", 0, "<title>Orders today</title><nav><a href=/x>Start</a></nav><main><section><h1>First of all</h1><p>One line</p></section><section><h2>Second part</h2><ul><li>Pears<li>Apples</ul></section></main><footer>At the very end</footer><script>setTimeout(()=>location='/late',6000)</script>", 0, ""),
        ("/late", 300, "<title>Your receipt</title><h1>Thank you</h1>", 3500, "<div role=group aria-label='Your codes'><label>Password <input type=password value=hunter2hunter2></label><label>PIN code <input value=hunter3></label><p>Security code: <input value=hunter4></p><p>Keep them well</p></div><p>The receipt has the number 4711</p>"),
    ]);
    let folder = Program::folder();
    let p = Program::page(&e, &format!("{at}/"), "Orders today", folder);
    let t = Instant::now();
    let s = read(&e, p.id);
    println!("  the first reading: {:.0} ms, {} in the page of {}", ms(t), s.in_page().map_or(0, <[Control]>::len), s.controls.len());
    let page = s.page.clone().unwrap();
    assert!(page.is_there && page.title == "Orders today" && page.address.as_deref() == Some(&*format!("{at}/")) && s.address == page.address, "{page:?}");
    let own = s.in_page().unwrap();
    assert!(own.iter().any(|c| c.name == "Pears") && own.iter().any(|c| c.kind == Kind::Link && c.name == "Start"), "{own:?}");
    assert!(!own.iter().any(|c| c.kind == Kind::Tab || c.name.contains("Address")) && s.controls.iter().any(|c| c.kind == Kind::Tab), "{own:?}");
    let text = e.text(Of::Window(p.id), 9000, &Stop::new()).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    assert!(["Start", "First of all", "One line", "Second part", "Pears", "Apples", "At the very end"].iter().map(|w| lines.iter().position(|l| l.contains(w)).unwrap_or(usize::MAX)).collect::<Vec<_>>().is_sorted() && lines.len() <= 9, "{text}");
    // From the one to the next: the window has its new title long before anything of the page can be read.
    within(Duration::from_secs(12), || e.window(p.id).filter(|w| w.title.contains("Your receipt"))).expect("the next page did not come");
    // It has much to do just then, and may not answer at all in so short a time.
    let s = within(Duration::from_secs(3), || e.scene(p.id, Duration::from_millis(500), &Stop::new()).ok()).expect("it does not answer");
    assert!(s.awaits_page() && s.in_page().is_none() && !s.whole, "{}", s.told(2000));
    let t = Instant::now();
    let text = e.text(Of::Window(p.id), 9000, &Stop::new());
    println!("  the text of one on its way: {:.0} ms, {text:?}", ms(t));
    if let Ok(text) = &text { assert!(!text.contains("hunter") && !text.contains("\u{2022}") && text.contains("Thank you") && !text.contains("Your receipt") && !text.contains("Refresh"), "{text}"); }
    let s = within(Duration::from_secs(10), || Some(read(&e, p.id)).filter(|s| !s.awaits_page())).expect("the page did not come");
    assert!(s.whole && s.in_page().unwrap().iter().any(|c| c.name.contains("4711")), "{}", s.told(2000));
    // It has a secret in it, so its text is put together from its parts.
    let text = e.text(Of::Window(p.id), 9000, &Stop::new()).unwrap();
    assert!(text.contains("Thank you") && text.contains("4711") && !text.contains("hunter") && !text.contains("\u{2022}") && !text.contains("Refresh") && !text.contains("Your receipt"), "{text}");
    // Neither does a part of it that is asked for by itself say what only its label tells is a secret.
    let codes = control(&s, Kind::Group, "Your codes");
    let text = e.text(Of::Control(codes), 9000, &Stop::new()).unwrap();
    println!("  the text of a part: {text:?}");
    assert!(text.contains("Keep them well") && !text.contains("hunter"), "{text}");
    for c in s.in_page().unwrap().iter().filter(|c| c.kind == Kind::Field) {
        let now = e.again(c).unwrap();
        // Nor does the thing itself, which goes on with whoever has it.
        for c in [c, &now] { let held = c.element.as_ref().and_then(|e| unsafe { e.of().GetCachedPropertyValue(windows::Win32::UI::Accessibility::UIA_ValueValuePropertyId) }.ok()).map(|v| v.to_string()).unwrap_or_default(); assert!(!held.contains("hunter"), "{} still has it", c.name); }
        let (x, y) = c.rect.middle();
        let met = e.at(x, y);
        assert!(met.as_ref().is_none_or(|m| m.value.is_none()), "{met:?}");
        assert!(c.state.is_secret && now.state.is_secret && c.value.is_none() && now.value.is_none() && e.text(Of::Control(&now), 9000, &Stop::new()).is_err(), "{c:?} {now:?}");
    }
}
/// Two pages called the same come one after the other in the same window, and nobody may see the second. No window reading knows of it yet.
#[test]
fn a_private_page_called_as_the_one_before_it_is_not_told() {
    if !is_here() { return; }
    let at = serve(&[
        ("/", 0, "<title>Sign in</title><p>Welcome</p><input value=first><script>setTimeout(()=>location=location.href.replace('127.0.0.1','localhost')+'bank',8000)</script>", 0, ""),
        ("/bank", 0, "<title>Sign in</title><p>Balance</p><input autofocus value='5120 kr'><p>Owing 77 kr</p>", 0, ""),
    ]);
    let (open, e) = (eyes(), Eyes::open(Private { titles: vec!["localhost".into()], ..Private::default() }));
    let p = Program::page(&open, &format!("{at}/"), "Sign in", Program::folder());
    within(Duration::from_secs(6), || e.scene(p.id, LONG, &Stop::new()).ok().filter(|s| s.whole && s.controls.iter().any(|c| c.value.as_deref() == Some("first")))).expect("the first page may be seen");
    let c = within(Duration::from_secs(20), || read(&open, p.id).controls.iter().find(|c| c.value.as_deref() == Some("5120 kr")).cloned()).expect("the second page did not come");
    let (x, y) = c.rect.middle();
    let (focus, met, marked) = (e.focus(), e.at(x, y), e.marked_text(500));
    let text = e.text(Of::Control(&c), 500, &Stop::new());
    println!("  the keyboard {focus:?}\n  there {met:?}\n  marked {marked:?}\n  its text {text:?}");
    assert!(focus.is_none() && met.is_none() && marked.is_none(), "{focus:?} {met:?} {marked:?}");
    assert_eq!(text, Err(Blind::Private));
    assert!(e.window(p.id).is_some_and(|w| w.is_private) && e.scene(p.id, LONG, &Stop::new()).err() == Some(Blind::Private), "it is known from now on");
}
#[test]
fn a_page_with_nothing_in_it_is_there_in_the_end() {
    if !is_here() { return; }
    let e = eyes();
    let at = serve(&[("/", 0, "<title>Nothing here</title>", 0, "")]);
    let folder = Program::folder();
    let p = Program::page(&e, &format!("{at}/"), "Nothing here", folder);
    let t = Instant::now();
    let s = within(Duration::from_secs(12), || Some(read(&e, p.id)).filter(|s| s.whole)).expect("it is waited for without end");
    println!("  known to have nothing in it after {:.0} ms", ms(t));
    assert!(!s.awaits_page(), "{:?}", s.page);
    let t = Instant::now();
    let text = e.text(Of::Window(p.id), 9000, &Stop::new());
    println!("  its text: {:.0} ms, {text:?}", ms(t));
    assert_eq!(text.ok().as_deref(), Some(""));
}

#[test]
fn what_can_be_scrolled_is_known_with_what_lies_in_it() {
    if !is_here() { return; }
    let e = eyes();
    for what in ["winforms 500", "wpf 500", "edge 500"] {
        let p = Program::start(&e, what);
        let s = read_calm(&e, p.id);
        for r in &s.scrollers { println!("  {what}: {:?} {:?} {:?} number {} holds {} to {} of {}, down {} across {}", r.control.kind, r.control.name, r.control.rect, r.control.n, r.from, r.to, s.controls.len(), r.down, r.across); }
        let at = |kind, name: &str| s.controls.iter().position(|c| c.kind == kind && c.name == name).unwrap_or_else(|| panic!("no {name} in {}", s.told(3000)));
        let (button, row) = (at(Kind::Button, "Go 3"), s.controls.iter().position(|c| matches!(c.kind, Kind::ListItem | Kind::Text) && (c.name.starts_with("Row 2") || c.name.starts_with("Customer 2"))).unwrap());
        let of = |i: usize| s.scrollers_of(i).next().map(|r| (r.control.rect, r.down)).unwrap_or_else(|| panic!("nothing holds {:?}: {:?}", s.controls[i], s.scrollers));
        let (page, list) = (of(button), of(row));
        assert!(page.1 && list.1 && page.0.w > 700 && list.0.w < 250 && page.0 != list.0, "{what}: {page:?} {list:?}");
        assert_eq!(s.main_scroller().map(|m| m.control.rect), Some(page.0), "{what}");
        let (x, y) = s.controls[row].rect.middle();
        assert_eq!(s.scrollers_at(x, y).next().map(|m| m.control.rect), Some(list.0), "{what}");
        let menu = s.controls.iter().position(|c| c.name == "File" || c.kind == Kind::Tab).unwrap();
        assert!(s.scrollers_of(menu).next().is_none(), "{what}: the menu does not scroll");
        assert!(s.scrollers.iter().all(|r| r.from <= r.to && r.to <= s.controls.len() && r.control.element.is_some() && (r.control.n == 0 || s.by_number(r.control.n).is_some())));
    }
}

#[test]
fn a_number_stays_with_its_control() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "winforms 60");
    p.tell("foreach ($n in 1, 2, 3) { $q = New-Object Windows.Forms.TextBox; $q.Name = \"q$n\"; $q.Text = \"answer $n\"; $q.SetBounds(4, 210 + 24 * $n, 100, 20); $all.Controls.Add($q) }");
    let s = read_calm(&e, p.id);
    let field = |s: &Scene, value: &str| s.controls.iter().find(|c| c.kind == Kind::Field && c.value.as_deref() == Some(value)).unwrap_or_else(|| panic!("no {value} in {}", s.told(3000))).clone();
    let (b, two) = (control(&s, Kind::Button, "Go 2").clone(), field(&s, "answer 2"));
    // Beside them stands a list, of whose rows Windows cannot say which is which. These have windows of their own.
    p.tell("$all.Controls | ? { $_.Text -eq 'Box 2' } | % { $_.Controls } | ? { $_.Text -eq 'Go 2' } | % { $_.Text = 'Something else' }; $all.Controls.RemoveByKey('q1')");
    let s = read(&e, p.id);
    assert_eq!(control(&s, Kind::Button, "Something else").n, b.n);
    assert_eq!(e.again(&b).map(|c| c.name), Some("Something else".into()));
    assert_eq!((field(&s, "answer 2").n, field(&s, "answer 3").n != two.n), (two.n, true), "the one before it is gone, and it is still the same");
}

#[test]
fn a_line_is_called_what_stands_on_it_now() {
    if !is_here() { return; }
    use windows::Win32::UI::Accessibility::*;
    let e = eyes();
    let p = Program::start(&e, "wpf 60");
    let s = read_calm(&e, p.id);
    let line = s.controls.iter().find(|c| c.kind == Kind::ListItem && c.name.starts_with("Customer 3,")).unwrap_or_else(|| panic!("{}", s.told(3000))).clone();
    assert_eq!(e.again(&line).map(|c| (c.n, c.name)), Some((line.n, line.name.clone())), "as long as nothing has happened it is the same");
    let list = control(&s, Kind::List, "Orders");
    // The program uses the same line for another order once it is scrolled.
    let scroll: IUIAutomationScrollPattern = unsafe { list.element.as_ref().unwrap().of().GetCurrentPatternAs(UIA_ScrollPatternId) }.unwrap();
    for far in [50.0, 100.0] {
        unsafe { scroll.SetScrollPercent(-1.0, far) }.unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let now = read(&e, p.id);
        let old: Vec<Control> = s.controls.iter().filter(|c| c.kind == Kind::ListItem && !c.state.is_out_of_sight).cloned().collect();
        let mut same = 0;
        for o in &old { if let Some(n) = e.again(o) { assert_ne!(n.name, o.name, "scrolled to {far}, and it still says {}", n.name); assert!(now.controls.iter().any(|c| c.name == n.name) || n.state.is_out_of_sight || n.name.is_empty(), "{} is nowhere in {}", n.name, now.told(3000)); same += 1; } }
        println!("  scrolled to {far}: {same} of {} lines are another one's now, the others are gone", old.len());
    }
}
#[test]
fn a_line_on_a_page_is_called_what_stands_on_it_now() {
    if !is_here() { return; }
    let e = eyes();
    let at = serve(&[("/", 0, "<title>Fruit to buy</title><ul><li>Pears 12<li>Apples 3<li><b>Nuts</b> <i>7</i></ul><p id=p>not yet</p><script>setTimeout(()=>{ const l=document.querySelectorAll('li'); l[0].firstChild.data='Pears 1'; l[1].firstChild.data='Plums 5'; l[2].firstChild.firstChild.data='Seeds'; document.getElementById('p').textContent='changed now' },5000)</script>", 0, "")]);
    let p = Program::page(&e, &format!("{at}/"), "Fruit to buy", Program::folder());
    let s = read(&e, p.id);
    let lines: Vec<Control> = s.controls.iter().filter(|c| c.kind == Kind::ListItem && ["Pears 12", "Apples 3", "Nuts 7"].contains(&&*c.name)).cloned().collect();
    assert_eq!(lines.len(), 3, "{}", s.told(3000));
    for l in &lines { assert_eq!(e.again(l).map(|c| (c.n, c.name)), Some((l.n, l.name.clone()))); }
    within(Duration::from_secs(12), || read(&e, p.id).controls.iter().any(|c| c.name == "changed now").then_some(())).expect("it did not change");
    let now: Vec<_> = lines.iter().map(|l| e.again(l).map(|c| (c.n == l.n, c.name))).collect();
    assert_eq!(now, ["Pears 1", "Plums 5", "Seeds 7"].map(|n| Some((false, n.to_string()))));
}

/// While it still puts itself together its window tells of its buttons only, and Windows already has the one with the text in it.
#[test]
fn a_program_that_has_just_begun_is_not_told_without_its_text() {
    if !is_here() { return; }
    let e = eyes();
    for round in 0..3 {
        let p = Program::app(&e, "notepad");
        let first = read(&e, p.id);
        let has_text = |s: &Scene| s.controls.iter().any(|c| matches!(c.kind, Kind::Field | Kind::Document) && c.rect.w > 200 && c.rect.h > 100);
        println!("  {round}: {} controls, whole {}, its text {}, {:.0} ms", first.controls.len(), first.whole, has_text(&first), first.took.as_secs_f64() * 1000.0);
        for (k, t) in e.times() { println!("    {t:7.1} ms  {k}"); }
        assert!(has_text(&first) || !first.whole, "{}", first.told(3000));
    }
}

/// The reading is broken off again and again in the middle of the box, before it is known whether that can be scrolled.
#[test]
fn a_box_with_more_in_it_than_is_read_at_once_is_known_to_scroll() {
    if !is_here() { return; }
    let e = eyes();
    let folder = Program::folder();
    let file = folder.join("page.html");
    std::fs::write(&file, format!("<!doctype html><title>Many buttons</title><style>button{{font:9px sans-serif;width:44px;height:16px;margin:1px;padding:0}}</style><button>Before</button><div style='width:1000px;height:500px;overflow:auto'>{}</div><button>Behind</button>", (0..900).map(|n| format!("<button>B{n}</button>")).collect::<String>())).unwrap();
    let p = Program::page(&e, &format!("file:///{}", file.display().to_string().replace('\\', "/")), "Many buttons", folder);
    let s = read_calm(&e, p.id);
    let i = s.controls.iter().position(|c| c.name == "B150").unwrap_or_else(|| panic!("{}", s.told(3000)));
    let b = s.scrollers_of(i).next().unwrap_or_else(|| panic!("nothing that holds it can be scrolled: {:?}", s.scrollers));
    assert!(b.down && b.to - b.from > 200 && s.controls[b.from..b.to].iter().all(|c| c.name.starts_with('B') && c.name.len() < 5), "{b:?}");
    let (x, y) = s.controls[i].rect.middle();
    assert!(s.scrollers_at(x, y).next().is_some_and(|b| b.from <= i && i < b.to));
}

/// No program at hand refuses to be read from inside, so it is made to look as if this one did.
#[test]
fn one_that_is_read_from_the_outside_is_told_the_same() {
    if !is_here() { return; }
    let e = eyes();
    for what in ["winforms 400", "app notepad"] {
        let p = Program::start(&e, what);
        let used = |s: &Scene| { let mut v: Vec<String> = s.controls.iter().filter(|c| c.n > 0 && !c.state.is_out_of_sight && !matches!(c.kind, Kind::Pane | Kind::Other)).map(|c| format!("{} {} {:?} {:?}", c.kind.name(), c.name, c.value, c.rect)).collect(); v.sort(); v };
        let inside = read_calm(&e, p.id);
        // SAFETY: these tests run one after the other, and nobody else reads it now.
        unsafe { std::env::set_var("WF_EYES_REFUSE", "1") };
        let outside = read(&e, p.id);
        unsafe { std::env::remove_var("WF_EYES_REFUSE") };
        println!("  {what}: {} from inside in {:?}, {} from outside in {:?}", inside.controls.len(), inside.took, outside.controls.len(), outside.took);
        let (a, b) = (used(&inside), used(&outside));
        assert!(a == b && outside.whole, "only inside: {:?}\nonly outside: {:?}", a.iter().filter(|x| !b.contains(x)).take(8).collect::<Vec<_>>(), b.iter().filter(|x| !a.contains(x)).take(8).collect::<Vec<_>>());
    }
}
