//! Tried on real windows, which this program opens itself and closes again. Only with WINDFALL_SCREEN_TESTS=1, since they can be seen:
//!   cargo test -p wf-eyes --test screen -- --test-threads=1
//! With WINDFALL_SCREEN_TESTS=hidden they are opened on a desktop of their own, which nobody sees.
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

fn wide(s: &str) -> Vec<u16> { wf_base::text::wide(s) }
const DO: u32 = WM_APP + 1;

// ---- the windows that are looked at

unsafe extern "system" fn window(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let kind = GetWindowLongPtrW(h, GWLP_USERDATA);
        match m {
            WM_DESTROY => { if kind != 9 { PostQuitMessage(0); } return LRESULT(0); }
            // The silent one tells nobody of anything.
            WM_GETOBJECT if kind == 3 => return LRESULT(0),
            WM_PAINT if kind == 3 => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let font = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
                let old = SelectObject(dc, font.into());
                for (x, y, t) in [(20, 20, "File"), (70, 20, "Settings"), (30, 80, "The harbour is closed today"), (40, 160, "Continue"), (180, 160, "Cancel")] { let mut t: Vec<u16> = t.encode_utf16().collect(); let mut r = RECT { left: x, top: y, right: 500, bottom: 300 }; DrawTextW(dc, &mut t, &mut r, DT_NOPREFIX); }
                SelectObject(dc, old);
                let _ = DeleteObject(font.into());
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            // The table asks for each cell when it draws it.
            WM_NOTIFY if (*(lp.0 as *const NMHDR)).code == LVN_GETDISPINFOW => {
                let i = &mut (*(lp.0 as *mut NMLVDISPINFOW)).item;
                if i.mask.contains(LVIF_TEXT) && i.cchTextMax > 20 { let t = wide(&if i.iSubItem == 0 { format!("Row {}", i.iItem + 1) } else { format!("{} kr", i.iItem * 3) }); std::ptr::copy_nonoverlapping(t.as_ptr(), i.pszText.0, t.len()); }
                return LRESULT(0);
            }
            WM_COMMAND => {
                match wp.0 & 0xFFFF {
                    11 => { let n = make(w!("WfTrial"), "Second window", WS_OVERLAPPEDWINDOW | WS_VISIBLE, Rect::new(260, 260, 300, 200), Some(h), 0); SetWindowLongPtrW(n, GWLP_USERDATA, 9); }
                    12 => { let _ = SetWindowTextW(GetDlgItem(Some(h), 20).unwrap_or_default(), w!("All is saved")); }
                    _ => {}
                }
                return LRESULT(0);
            }
            DO => {
                match wp.0 { 1 => std::thread::sleep(Duration::from_millis(lp.0 as u64)), 2 => {
                    SendMessageW(GetDlgItem(Some(h), 30).unwrap_or_default(), LB_SETTOPINDEX, Some(WPARAM(lp.0 as usize)), Some(LPARAM(0)));
                    if let Ok(t) = GetDlgItem(Some(h), 31) { for row in [9999, lp.0] { SendMessageW(t, LVM_ENSUREVISIBLE, Some(WPARAM(row as usize)), Some(LPARAM(0))); } }
                } 3 => { let _ = DestroyWindow(h); } 4 => { let _ = SetForegroundWindow(h); } _ => {} }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, m, wp, lp)
    }
}
unsafe extern "system" fn red(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_PAINT { let mut p = PAINTSTRUCT::default(); let dc = BeginPaint(h, &mut p); let b = CreateSolidBrush(COLORREF(0x0000FF)); FillRect(dc, &p.rcPaint, b); let _ = DeleteObject(b.into()); let _ = EndPaint(h, &p); return LRESULT(0); }
        DefWindowProcW(h, m, wp, lp)
    }
}
fn make(class: PCWSTR, title: &str, style: WINDOW_STYLE, r: Rect, parent: Option<HWND>, id: isize) -> HWND {
    let t = wide(title);
    // Above all others, so that what is looked for at a place is not another program's.
    unsafe { CreateWindowExW(if parent.is_none() { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) }, class, PCWSTR(t.as_ptr()), style, r.x, r.y, r.w, r.h, parent, (id != 0).then_some(HMENU(id as *mut _)), None, None) }.unwrap()
}
/// Not a test: the program that the tests start, when it is told what to show.
#[test]
fn the_program_that_is_looked_at() {
    let Ok(kind) = std::env::var("WF_TRIAL_WINDOW") else { return };
    let title = std::env::var("WF_TRIAL_TITLE").unwrap();
    // Should whoever started it be gone, it goes as well.
    std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(60)); std::process::exit(0); });
    unsafe {
        let me: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: me, lpszClassName: w!("WfTrial"), hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap(), ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(red), hInstance: me, lpszClassName: w!("WfRed"), ..Default::default() });
        let at = Rect::new(120, 90, 560, 420);
        let top = make(w!("WfTrial"), &title, WS_OVERLAPPEDWINDOW, at, None, 0);
        let part = |class: PCWSTR, text: &str, style: u32, r: Rect, id: isize| make(class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), r, Some(top), id);
        match kind.as_str() {
            "form" => {
                part(w!("STATIC"), "Name", 0, Rect::new(10, 12, 70, 20), 0); part(w!("EDIT"), "Anna Svensson", WS_TABSTOP.0 | WS_BORDER.0, Rect::new(90, 10, 200, 22), 1);
                part(w!("STATIC"), "Password", 0, Rect::new(10, 42, 70, 20), 0); part(w!("EDIT"), "hunter2hunter2", WS_BORDER.0 | ES_PASSWORD as u32, Rect::new(90, 40, 200, 22), 2);
                part(w!("STATIC"), "Security code", 0, Rect::new(10, 72, 75, 20), 0); part(w!("EDIT"), "7319", WS_BORDER.0, Rect::new(90, 70, 200, 22), 3);
                part(w!("BUTTON"), "Agree", BS_AUTOCHECKBOX as u32, Rect::new(10, 104, 100, 22), 10);
                part(w!("BUTTON"), "Open", 0, Rect::new(10, 140, 80, 26), 11); part(w!("BUTTON"), "Save", 0, Rect::new(100, 140, 80, 26), 12); part(w!("BUTTON"), "Nothing", 0, Rect::new(190, 140, 80, 26), 13);
                part(w!("STATIC"), "Not saved yet", 0, Rect::new(10, 180, 200, 20), 20);
                part(w!("WfRed"), "Red square", 0, Rect::new(300, 180, 60, 50), 21);
            }
            "list" => {
                let l = part(w!("LISTBOX"), "Rows", WS_VSCROLL.0 | LBS_HASSTRINGS as u32, Rect::new(10, 10, 300, 330), 30);
                SendMessageW(l, WM_SETREDRAW, Some(WPARAM(0)), None);
                SendMessageW(l, LB_INITSTORAGE, Some(WPARAM(10_000)), Some(LPARAM(200_000)));
                for i in 1..=10_000 { let t = wide(&format!("Row {i}")); SendMessageW(l, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize))); }
                SendMessageW(l, WM_SETREDRAW, Some(WPARAM(1)), None);
                part(w!("BUTTON"), "Close", 0, Rect::new(330, 10, 80, 26), 13);
            }
            "table" => {
                let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
                let l = part(w!("SysListView32"), "Stock", LVS_REPORT | LVS_OWNERDATA, Rect::new(10, 10, 300, 330), 31);
                for (i, name) in ["Name", "Price"].iter().enumerate() { let mut t = wide(name); let c = LVCOLUMNW { mask: LVCF_TEXT | LVCF_WIDTH, cx: 130, pszText: PWSTR(t.as_mut_ptr()), ..Default::default() }; SendMessageW(l, LVM_INSERTCOLUMNW, Some(WPARAM(i)), Some(LPARAM(&c as *const _ as isize))); }
                SendMessageW(l, LVM_SETITEMCOUNT, Some(WPARAM(10_000)), None);
                part(w!("BUTTON"), "Close", 0, Rect::new(330, 10, 80, 26), 13);
            }
            "silent" => { SetWindowLongPtrW(top, GWLP_USERDATA, 3); }
            _ => {}
        }
        let _ = ShowWindow(top, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(top);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

// ---- how they are started and told what to do

fn wanted() -> Option<String> { std::env::var("WINDFALL_SCREEN_TESTS").ok().filter(|v| matches!(v.as_str(), "1" | "hidden")) }
struct Program { child: std::process::Child, id: WinId }
impl Drop for Program { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Program {
    fn start(eyes: &Eyes, kind: &str, title: &str) -> Program {
        let title = format!("{title} {}{}", std::process::id(), kind.len());
        let child = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "the_program_that_is_looked_at", "--nocapture"]).env("WF_TRIAL_WINDOW", kind).env("WF_TRIAL_TITLE", &title).stdout(std::process::Stdio::null()).spawn().unwrap();
        let mut p = Program { child, id: 0 };
        p.id = Stop::new().until(Duration::from_secs(30), || eyes.windows().into_iter().find(|w| w.title == title)).expect("its window did not come").id;
        p
    }
    fn hwnd(&self) -> HWND { HWND(self.id as *mut _) }
    fn part(&self, id: i32) -> HWND { unsafe { GetDlgItem(Some(self.hwnd()), id) }.unwrap() }
    fn press(&self, id: i32) { unsafe { PostMessageW(Some(self.part(id)), BM_CLICK, WPARAM(0), LPARAM(0)) }.unwrap(); }
    fn tell(&self, what: usize, with: isize) { unsafe { PostMessageW(Some(self.hwnd()), DO, WPARAM(what), LPARAM(with)) }.unwrap(); }
}
fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }
const LONG: Duration = Duration::from_secs(4);
fn named<'a>(s: &'a Scene, kind: Kind, name: &str) -> &'a Control { s.controls.iter().find(|c| c.kind == kind && c.name == name).unwrap_or_else(|| panic!("no {name} in {}", s.told(3000))) }
/// Whether the tests are to be done here and now. For "hidden" all of them are run once more on a desktop of their own, by the first that asks.
fn is_here() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    match wanted().as_deref() {
        Some("1") => true,
        Some(_) if desktop_name().starts_with("wf-eyes-test") => true,
        Some(_) => { assert!(*THERE.get_or_init(on_a_desktop_of_its_own), "see above"); false }
        None => false,
    }
}
fn desktop_name() -> String {
    let mut b = [0u16; 128];
    let _ = unsafe { GetUserObjectInformationW(HANDLE(GetThreadDesktop(GetCurrentThreadId()).unwrap().0), UOI_NAME, Some(b.as_mut_ptr() as *mut _), size_of_val(&b) as u32, None) };
    wf_base::text::from_wide(&b)
}
fn on_a_desktop_of_its_own() -> bool {
    let name = format!("wf-eyes-test-{}", std::process::id());
    unsafe {
        let desktop = CreateDesktopW(PCWSTR(wide(&name).as_ptr()), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
        let (mut on, mut command) = (wide(&format!("WinSta0\\{name}")), wide(&format!("\"{}\" --test-threads=1 --nocapture", std::env::current_exe().unwrap().display())));
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(on.as_mut_ptr()), ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(command.as_mut_ptr())), None, None, true, PROCESS_CREATION_FLAGS(0), None, None, &si, &mut pi).unwrap();
        let mut code = 1;
        if WaitForSingleObject(pi.hProcess, 120_000) == WAIT_OBJECT_0 { GetExitCodeProcess(pi.hProcess, &mut code).unwrap(); } else { let _ = TerminateProcess(pi.hProcess, 1); }
        for h in [pi.hProcess, pi.hThread] { let _ = CloseHandle(h); }
        let _ = CloseDesktop(desktop);
        code == 0
    }
}

fn eyes() -> Eyes {
    // SAFETY: before there is any other thread that reads it.
    unsafe { std::env::set_var("WF_EYES_TIMES", "1") };
    Eyes::open(Private { titles: vec!["Windfall diary".into()], ..Default::default() })
}
fn read(e: &Eyes, id: WinId) -> Arc<Scene> { e.scene(id, LONG, &Stop::new()).unwrap() }

#[test]
fn a_form_is_read_and_no_secret_gets_out() {
    if !is_here() { return; }
    let e = &eyes();
    let p = Program::start(e, "form", "Order form");
    read(e, p.id);
    let t = Instant::now();
    let s = read(e, p.id);
    println!("a form: {:.1} ms\n{}", ms(t), s.told(4000));
    for (what, t) in e.times() { println!("  {t:7.1} ms  {what}"); }
    assert!(s.whole && ms(t) < 1500.0);
    assert_eq!(named(&s, Kind::Field, "Name").value.as_deref(), Some("Anna Svensson"));
    assert!(named(&s, Kind::Field, "Password").state.is_secret && named(&s, Kind::Field, "Security code").state.is_secret);
    assert_eq!(named(&s, Kind::Tick, "Agree").state.ticked, Some(Tri::No));
    let numbers = |s: &Scene| s.controls.iter().map(|c| (c.n, c.name.clone())).collect::<Vec<_>>();
    assert_eq!(numbers(&s), numbers(&read(e, p.id)));
    assert!(e.known().is_none_or(|k| k.window.id != p.id || k.controls.len() == s.controls.len()));
    // By every way there is out of here.
    let mut all = format!("{s:?} {} {:?} {:?}", s.told(9000), e.text(Of::Window(p.id), 9000, &Stop::new()), e.focus());
    for c in &s.controls { all.push_str(&format!("{:?} {:?}", e.again(c), e.text(Of::Control(c), 900, &Stop::new()))); let (x, y) = c.rect.middle(); all.push_str(&format!("{:?}", e.at(x, y))); }
    assert!(all.contains("Anna Svensson") && !all.contains("hunter2") && !all.contains("7319"), "{all}");
    assert_eq!(e.text(Of::Control(named(&s, Kind::Field, "Security code")), 900, &Stop::new()), Err(Blind::Private));
    // What is where: the red square is red in the picture, and what must not be seen is black.
    for of in [Part::Window(p.id), Part::Screen] {
        let picture = e.picture(Shot { of, longest: None, numbers: false, format: Format::Raw }, &Stop::new()).unwrap();
        let color = |r: Rect| { let (x, y) = r.middle(); let i = ((y - picture.of.y) as usize * picture.h as usize / picture.of.h as usize * picture.w as usize + (x - picture.of.x) as usize * picture.w as usize / picture.of.w as usize) * 4; picture.bytes[i..i + 3].to_vec() };
        if let Ok(d) = std::env::var("WF_TRIAL_PICTURES") { std::fs::write(format!("{d}/trial-{}.png", if of == Part::Screen { "screen" } else { "window" }), e.picture(Shot { of, longest: None, numbers: true, format: Format::Png }, &Stop::new()).unwrap().bytes).unwrap(); }
        assert_eq!(color(named(&s, Kind::Pane, "Red square").rect), [0, 0, 255], "{of:?} {:?} {} x {}", picture.of, picture.w, picture.h);
        assert_eq!(color(named(&s, Kind::Field, "Security code").rect), [0, 0, 0], "{of:?}");
    }
    assert_eq!(e.at(named(&s, Kind::Button, "Save").rect.middle().0, named(&s, Kind::Button, "Save").rect.middle().1).map(|c| (c.n, c.name)), Some((named(&s, Kind::Button, "Save").n, "Save".into())));
}
#[test]
fn ten_thousand_rows_cost_no_more_than_those_in_sight() {
    if !is_here() { return; }
    let e = eyes();
    let mut p = Program::start(&e, "list", "Stock list");
    for (kind, top, first) in ["list", "table"].into_iter().flat_map(|k| [(k, 0, "Row 1"), (k, 5000, "Row 5001"), (k, 9999, "Row 10000")]) {
        if kind == "table" && top == 0 { p = Program::start(&e, kind, "Stock table"); }
        p.tell(2, top);
        std::thread::sleep(Duration::from_millis(120));
        let t = Instant::now();
        let s = read(&e, p.id);
        println!("{kind} from row {top}: {:.1} ms, {} things", ms(t), s.controls.len());
        for (what, t) in e.times() { println!("  {t:7.1} ms  {what}"); }
        let told = s.told(3000);
        if kind == "table" { println!("{told}"); }
        assert!(told.contains(&format!("\"{first}\"")) && told.contains("10000 in all"), "{told}");
        assert!(ms(t) < 2500.0 && s.controls.len() < 200);
        // Where it says a row is, there it is: also in this program, which knows nothing of enlarged screens.
        let row = named(&s, Kind::ListItem, first);
        let (x, y) = row.rect.middle();
        let met = e.at(x, y).unwrap();
        assert_eq!((met.n, &*met.name), (row.n, first));
        // To the point, or beside it: with an enlarged screen Windows counts to and fro.
        let near = |r: Rect| [r.x - row.rect.x, r.y - row.rect.y, r.w - row.rect.w, r.h - row.rect.h].iter().all(|d| d.abs() < 2);
        assert!(near(met.rect), "{:?} {:?}", met.rect, row.rect);
        assert!(e.again(row).is_some_and(|r| r.n == row.n && near(r.rect)));
        assert!(s.controls.iter().any(|c| c.name == "Close"));
    }
}
#[test]
fn one_that_tells_nothing_is_read_in_its_picture() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "silent", "Drawn by hand");
    let s = read(&e, p.id);
    println!("{}", s.told(2000));
    let c = named(&s, Kind::Text, "Continue");
    assert!(c.n > 0 && &*c.made_by == "Picture" && c.window == p.id);
    let a = e.again(c).expect("it is still there");
    assert!((a.rect.x - c.rect.x).abs() < 4 && a.n == c.n);
    let (x, y) = c.rect.middle();
    assert_eq!(e.at(x, y).map(|c| c.name), Some("Continue".into()));
    assert!(e.text(Of::Window(p.id), 900, &Stop::new()).unwrap().contains("The harbour is closed today"));
}
#[test]
fn one_that_is_busy_for_a_while_is_read_after_all() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "table", "Busy table");
    // The last times it stops answering in the middle of being read.
    for (busy, after) in [(600, 0), (2600, 0), (2600, 5), (2600, 12), (2600, 25)] {
        let h = p.id;
        let telling = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(after)); unsafe { PostMessageW(Some(HWND(h as *mut _)), DO, WPARAM(1), LPARAM(busy)) }.unwrap(); });
        if after == 0 { std::thread::sleep(Duration::from_millis(50)); }
        let t = Instant::now();
        let s = e.scene(p.id, Duration::from_secs(8), &Stop::new()).unwrap();
        telling.join().unwrap();
        println!("busy for {busy}: {:.0} ms, whole {}, {} things", ms(t), s.whole, s.controls.len());
        for (what, t) in e.times() { println!("  {t:7.1} ms  {what}"); }
        assert!(s.told(3000).contains("\"Row 1\""), "{}", s.told(3000));
    }
}
#[test]
fn one_that_is_stuck_holds_nobody_up() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "form", "Hanging form");
    read(&e, p.id);
    p.tell(1, 6000);
    std::thread::sleep(Duration::from_millis(50));
    let t = Instant::now();
    let r = e.scene(p.id, Duration::from_millis(700), &Stop::new()).map(|s| s.whole);
    println!("stuck: {r:?} after {:.0} ms", ms(t));
    assert!(ms(t) < 900.0 && r != Ok(true), "{r:?}");
    let t = Instant::now();
    e.windows(); e.front(); e.focus();
    println!("windows and focus beside it: {:.0} ms", ms(t));
    assert!(ms(t) < 1000.0);
    // The stop is heard at once.
    let (stop, s) = (Stop::new(), Stop::new());
    let (other, t) = (stop.clone(), Instant::now());
    std::thread::spawn(move || { s.rest(Duration::from_millis(60)); other.set(); });
    let r = e.scene(p.id, LONG, &stop).map(|s| s.whole);
    println!("stopped: {r:?} after {:.0} ms", ms(t));
    assert!(ms(t) < 160.0, "{r:?}");
}
#[test]
fn what_a_click_does_is_seen_and_nothing_costs_little() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "form", "Clicked form");
    let calm = Duration::from_millis(80);
    let mut last = read(&e, p.id);
    for (id, what) in [(13, "nothing"), (12, "a text"), (13, "nothing"), (10, "a tick"), (11, "a window"), (13, "nothing")] {
        std::thread::sleep(Duration::from_millis(300));
        let w = e.watch(Some(p.id));
        let t = Instant::now();
        if id != 13 { p.press(id); }
        let c = w.settle(calm, Duration::from_millis(1500), &Stop::new());
        println!("{what}: {:.0} ms, first {:?}, calm {:?}, controls {}, picture {:.3} {:?}, opened {:?}, front {:?}", ms(t), c.first, c.calm, c.controls, c.picture, c.place, c.opened.iter().map(|w| &w.title).collect::<Vec<_>>(), c.front.as_ref().map(|f| &f.title));
        assert!(!c.blind);
        match what { "nothing" => assert!(!c.is_any() && ms(t) < 450.0), "a window" => assert!(c.opened.iter().any(|w| w.title == "Second window")), _ => assert!(c.is_any()) }
        if what != "a window" { assert!(ms(t) < 1300.0); }
        let s = read(&e, p.id);
        println!("  {}", s.told_since(&last, 900).replace('\n', " / "));
        if what == "a text" { assert!(s.told_since(&last, 4000).contains("All is saved")); }
        if what == "a tick" { assert!(s.told_since(&last, 4000).contains("(ticked")); }
        last = s;
    }
}
#[test]
fn a_private_window_is_neither_read_nor_seen() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "form", "Windfall diary");
    let w = e.window(p.id).unwrap();
    assert!(w.is_private);
    assert_eq!(e.scene(p.id, LONG, &Stop::new()).map(|_| ()), Err(Blind::Private));
    assert_eq!(e.text(Of::Window(p.id), 900, &Stop::new()), Err(Blind::Private));
    let shot = |of| e.picture(Shot { of, longest: None, numbers: false, format: Format::Raw }, &Stop::new());
    assert_eq!(shot(Part::Window(p.id)).map(|_| ()), Err(Blind::Private));
    let (x, y) = w.rect.middle();
    assert!(e.at(x, y).is_none_or(|c| c.window != p.id));
    let s = shot(Part::Screen).unwrap();
    let i = ((y - s.of.y) as usize * s.w as usize + (x - s.of.x) as usize) * 4;
    assert_eq!(s.bytes[i..i + 3], [0, 0, 0]);
    // Ours are left out as well.
    e.set_own(vec![p.id]);
    assert!(e.windows().iter().all(|w| w.id != p.id));
}
#[test]
fn one_that_is_gone() {
    if !is_here() { return; }
    let e = eyes();
    let p = Program::start(&e, "form", "Closing form");
    let s = read(&e, p.id);
    let w = e.watch(Some(p.id));
    p.tell(3, 0);
    let c = w.settle(Duration::from_millis(80), Duration::from_millis(1500), &Stop::new());
    println!("closed: {:?} {:?}", c.closed, c.first);
    assert_eq!(c.closed.len(), 1);
    assert_eq!(e.scene(p.id, LONG, &Stop::new()).map(|_| ()), Err(Blind::Gone));
    assert!(e.window(p.id).is_none() && e.again(&s.controls[0]).is_none());
    assert_eq!(e.picture(Shot { of: Part::Window(p.id), longest: None, numbers: false, format: Format::Raw }, &Stop::new()).map(|_| ()), Err(Blind::Gone));
}
