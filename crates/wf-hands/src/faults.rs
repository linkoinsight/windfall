//! Faults, each made to happen on purpose in a window of our own or of a small program of ours. Only on a screen of their own, like the others.
use crate::win::hwnd;
use crate::*;
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::{Kind, Rect};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn hear(s: impl Into<String>) { HEARD.lock().unwrap().push(s.into()); }
fn heard() -> Vec<String> { std::thread::sleep(Duration::from_millis(60)); std::mem::take(&mut *HEARD.lock().unwrap()) }
type Then = std::sync::Arc<dyn Fn(HWND) + Send + Sync>;
/// What a button does, a window does at WM_CLOSE (0), and what is drawn in one (1), by the number of its window.
static DOES: Mutex<Vec<(isize, Then)>> = Mutex::new(Vec::new());
fn does(h: isize) -> Option<Then> { DOES.lock().unwrap().iter().rev().find(|d| d.0 == h).map(|d| d.1.clone()) }
const RUN: u32 = WM_APP + 1;
fn text(h: isize) -> String { let mut b = [0u16; 2000]; let n = unsafe { SendMessageW(hwnd(h), WM_GETTEXT, Some(WPARAM(b.len())), Some(LPARAM(b.as_mut_ptr() as isize))) }.0; String::from_utf16_lossy(&b[..n as usize]) }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // SAFETY: only `Own::on` sends this, and waits until it is done.
        RUN => { (unsafe { &mut *(l.0 as *mut Box<dyn FnMut(HWND)>) })(h); return LRESULT(1); }
        WM_COMMAND if l.0 != 0 && (w.0 >> 16) as u32 == BN_CLICKED => { let b = l.0; hear(format!("{} pressed", text(b))); if let Some(f) = does(b) { f(h); } }
        WM_COMMAND if l.0 != 0 && (w.0 >> 16) as u32 == LBN_SELCHANGE => hear(format!("line {}", unsafe { SendMessageW(HWND(l.0 as *mut _), LB_GETCURSEL, None, None) }.0)),
        WM_LBUTTONDOWN => hear(format!("the bare window {}", win::title(h))),
        WM_CLOSE => { if let Some(f) = does(h.0 as isize) { f(h); } else { let _ = unsafe { DestroyWindow(h) }; } return LRESULT(0); }
        WM_PAINT if does(-(h.0 as isize)).is_some() => { let mut p = PAINTSTRUCT::default(); unsafe { BeginPaint(h, &mut p) }; does(-(h.0 as isize)).unwrap()(HWND(p.hdc.0)); let _ = unsafe { EndPaint(h, &p) }; return LRESULT(0); }
        WM_DESTROY if unsafe { GetWindow(h, GW_OWNER) }.is_err() => { unsafe { PostQuitMessage(0) }; return LRESULT(0); }
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
/// A window of our own with what a test puts in it, on a thread of its own.
struct Own(isize);
impl Drop for Own { fn drop(&mut self) { let h = self.0; DOES.lock().unwrap().retain(|d| d.0 != h && d.0 != -h); unsafe { let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)); } for _ in 0..100 { if !win::is_there(hwnd(h)) { break; } std::thread::sleep(Duration::from_millis(10)); } heard(); } }
impl Own {
    fn new(title: &str, ex: WINDOW_EX_STYLE, at: (i32, i32, i32, i32)) -> Own {
        let (tell, hear) = std::sync::mpsc::channel();
        let title = title.to_string();
        std::thread::spawn(move || {
            let h = make(&title, ex, WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN, at, None);
            let _ = tell.send(h.0 as isize);
            let mut m = MSG::default();
            while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 { let _ = unsafe { TranslateMessage(&m) }; unsafe { DispatchMessageW(&m) }; }
        });
        let h = hear.recv_timeout(Duration::from_secs(10)).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        Own(h)
    }
    /// On the thread of the window.
    fn on<T>(&self, f: impl FnOnce(HWND) -> T) -> T {
        let (mut f, mut out) = (Some(f), None);
        let mut run: Box<dyn FnMut(HWND)> = Box::new(|h| out = Some(f.take().unwrap()(h)));
        unsafe { SendMessageW(hwnd(self.0), RUN, None, Some(LPARAM(&raw mut run as isize))) };
        drop(run);
        out.unwrap()
    }
    fn add(&self, class: &str, t: &str, style: u32, at: (i32, i32, i32, i32)) -> isize { self.on(|h| add(h, class, t, style, at)) }
    fn button(&self, t: &str, at: (i32, i32, i32, i32)) -> isize { self.add("BUTTON", t, BS_PUSHBUTTON as u32, at) }
    fn field(&self, label: &str, t: &str, y: i32) -> isize { self.add("STATIC", label, 0, (10, y + 2, 80, 20)); self.add("EDIT", t, WS_BORDER.0 | ES_AUTOHSCROLL as u32, (100, y, 220, 22)) }
}
fn add(h: HWND, class: &str, t: &str, style: u32, at: (i32, i32, i32, i32)) -> isize { unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), &HSTRING::from(class), &HSTRING::from(t), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style), at.0, at.1, at.2, at.3, Some(h), None, None, None) }.unwrap().0 as isize }
fn make(title: &str, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, at: (i32, i32, i32, i32), owner: Option<HWND>) -> HWND {
    unsafe {
        let here = HINSTANCE::from(GetModuleHandleW(None).unwrap());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: here, lpszClassName: w!("WfFaultWindow"), hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        CreateWindowExW(ex, w!("WfFaultWindow"), &HSTRING::from(title), style, at.0, at.1, at.2, at.3, owner, None, Some(here), None).unwrap()
    }
}
fn when(h: isize, f: impl Fn(HWND) + Send + Sync + 'static) { DOES.lock().unwrap().push((h, std::sync::Arc::new(f))); }

struct Rig { hands: Hands, eyes: Eyes, stop: Stop }
fn rig(name: &str) -> Option<Rig> {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return None; }
    let _ = unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let eyes = Eyes::open(Default::default());
    let guard = Guard::start(&format!("faults-{name}-{}", std::process::id()), Shortcuts::default(), Box::new(|_| {}));
    Some(Rig { hands: Hands::new(eyes.clone(), guard), eyes, stop: Stop::new() })
}
fn ms(t: Instant) -> f64 { (t.elapsed().as_secs_f64() * 10000.0).round() / 10.0 }
impl Rig {
    fn find_in(&self, w: isize, n: &str) -> Result<Found, Trouble> { self.hands.find(&Target::Name(n.into()), &Look { window: Some(w), patience: Duration::from_secs(5), ..Look::default() }, &self.stop) }
    fn find(&self, w: isize, n: &str) -> Found { self.find_in(w, n).unwrap() }
    fn click(&self, f: &Found, how: Click) -> Result<Done, Trouble> { let t = Instant::now(); let r = self.hands.click(f, &how, &self.stop); println!("   {:>7.1} ms click: {}", ms(t), told(&r)); r }
    fn write(&self, t: &str, f: Option<&Found>, clear: bool) -> Result<Done, Trouble> { let at = Instant::now(); let r = self.hands.write(t, f, &Write { clear, enter: false }, &self.stop); println!("   {:>7.1} ms write: {}", ms(at), told(&r)); r }
    fn forward(&self, w: isize) { let _ = self.hands.bring_forward(w, &self.stop); std::thread::sleep(Duration::from_millis(80)); }
}
fn told(r: &Result<Done, Trouble>) -> String { match r { Ok(d) => format!("{:?} {}", d.seen, d.what), Err(t) => format!("ERROR {:?} {}", t.kind, t.why) } }

/// A small program in PowerShell from the examples, and what it writes down of what was pressed in it.
struct Small { child: std::process::Child, log: std::path::PathBuf, w: isize }
impl Drop for Small { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Small {
    fn open(r: &Rig, name: &str, script: &str, title: &str) -> Small {
        let here = std::env::temp_dir().join(format!("wf hands {}", std::process::id()));
        std::fs::create_dir_all(&here).unwrap();
        let (file, log) = (here.join(format!("{name}.ps1")), here.join(format!("{name}.log")));
        std::fs::write(&file, format!("\u{feff}{script}")).unwrap();
        std::fs::write(&log, "").unwrap();
        let child = std::process::Command::new("powershell.exe").args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(&file).arg(&log).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let w = Stop::new().until(Duration::from_secs(30), || r.eyes.windows().into_iter().find(|w| w.title == title && w.pid == child.id())).expect(title).id;
        std::thread::sleep(Duration::from_millis(800));
        Small { child, log, w }
    }
    fn heard(&self) -> Vec<String> { std::thread::sleep(Duration::from_millis(120)); let t = std::fs::read_to_string(&self.log).unwrap_or_default(); let _ = std::fs::write(&self.log, ""); t.lines().map(String::from).collect() }
}
const FORMS: &str = include_str!("../examples/winforms.ps1");
const WPF: &str = include_str!("../examples/wpf.ps1");

/// Nothing is to be seen of these buttons, and all of them do something. What is pressed twice may be paid twice.
#[test]
fn a_quiet_button_is_pressed_once() {
    let Some(r) = rig("quiet") else { return };
    let mut bad = Vec::new();
    let mut check = |what: &str, took: Instant, d: Result<Done, Trouble>, heard: Vec<String>| {
        let took = ms(took);
        println!("{} {took:>7.1} ms {what}: {}; heard {heard:?}", if heard.len() == 1 { "  " } else { "!!" }, told(&d));
        // Pressed for certain, and nothing to be seen: that is not known, and it did not fail either.
        if heard.len() != 1 || !d.is_ok_and(|d| d.seen == Seen::Unknown) { bad.push(what.to_string()); }
    };
    for (name, script, title, button) in [("forms", FORMS, "Forms form", "Quiet"), ("wpf", WPF, "Wpf form", "Nothing")] {
        let p = Small::open(&r, name, script, title);
        for n in 0..4 { let f = r.find(p.w, button); p.heard(); let t = Instant::now(); let d = r.hands.click(&f, &Click::default(), &r.stop); check(&format!("{name} {n}"), t, d, p.heard()); }
    }
    let own = Own::new("Quiet one", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Quiet", (20, 20, 120, 28));
    for n in 0..4 { let f = r.find(own.0, "Quiet"); heard(); let t = Instant::now(); let d = r.hands.click(&f, &Click::default(), &r.stop); check(&format!("own {n}"), t, d, heard()); }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Every kind that is there to be pressed, with nothing to be seen of it, and one whose work takes two seconds: its program hears each press once.
#[test]
fn whatever_is_pressed_is_pressed_once() {
    const KINDS: &str = r#"param($log)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
function hear($t) { [IO.File]::AppendAllText($log, "$t`n") }
$w = New-Object Windows.Forms.Form -Property @{ Text = 'Forms kinds'; Width = 500; Height = 420; StartPosition = 'Manual'; Location = '60,40' }
$y = 40
foreach ($f in 'Standard', 'Flat', 'System') { $b = New-Object Windows.Forms.Button -Property @{ Text = "Pay $f"; FlatStyle = $f; Left = 10; Top = $y; Width = 200; Height = 28 }; $b.Add_Click({ hear $this.Text }); $w.Controls.Add($b); $y += 36 }
$l = New-Object Windows.Forms.LinkLabel -Property @{ Text = 'Pay by link'; Left = 10; Top = $y; Width = 200; Height = 24; LinkBehavior = 'NeverUnderline' }; $l.Add_LinkClicked({ hear 'Pay by link' }); $w.Controls.Add($l); $y += 36
$s = New-Object Windows.Forms.Button -Property @{ Text = 'Pay slowly'; Left = 10; Top = $y; Width = 200; Height = 28 }; $s.Add_Click({ hear 'Pay slowly'; Start-Sleep -Milliseconds 2000 }); $w.Controls.Add($s)
$t = New-Object Windows.Forms.ToolStrip
$a = New-Object Windows.Forms.ToolStripButton 'Pay above'; $a.Add_Click({ hear 'Pay above' }); [void]$t.Items.Add($a)
$c = New-Object Windows.Forms.ToolStripLabel 'Pay as a word'; $c.IsLink = $true; $c.Add_Click({ hear 'Pay as a word' }); [void]$t.Items.Add($c)
$w.Controls.Add($t)
[void]$w.ShowDialog()
"#;
    let Some(r) = rig("kinds") else { return };
    let many: usize = std::env::var("WF_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(4);
    let mut bad = Vec::new();
    let mut check = |what: &str, w: isize, slow: bool, hears: &dyn Fn() -> Vec<String>| {
        let (mut times, mut last) = (Vec::new(), String::new());
        for _ in 0..if slow { many.min(3) } else { many } {
            let f = r.find(w, what);
            hears();
            let d = r.hands.click(&f, &Click::default(), &r.stop);
            // A second press would have to wait until the first has done its work.
            if slow { std::thread::sleep(Duration::from_millis(2500)); }
            last = format!("{:?} made by {}: {}", f.control.as_ref().map(|c| c.kind), f.control.as_ref().map_or("", |c| &c.made_by), told(&d));
            times.push(hears().len());
        }
        println!("   {what}: heard {times:?}; {last}");
        if times.iter().any(|n| *n != 1) { bad.push(what.to_string()); }
    };
    let p = Small::open(&r, "kinds", KINDS, "Forms kinds");
    for what in ["Pay Standard", "Pay Flat", "Pay System", "Pay by link", "Pay above", "Pay as a word", "Pay slowly"] { check(what, p.w, what == "Pay slowly", &|| p.heard()); }
    let own = Own::new("Own kinds", WINDOW_EX_STYLE(0), (60, 40, 500, 400));
    for (n, (t, style)) in [("Pay", BS_PUSHBUTTON), ("Pay by Enter", BS_DEFPUSHBUTTON), ("Pay as drawn", BS_OWNERDRAW), ("Pay at length", 0xE), ("Pay in parts", 0xC), ("Pay late", BS_PUSHBUTTON)].into_iter().enumerate() {
        let b = own.add("BUTTON", t, style as u32, (20, 20 + n as i32 * 50, 200, 40));
        if t == "Pay late" { when(b, |_| std::thread::sleep(Duration::from_secs(2))); }
        check(t, own.0, t == "Pay late", &heard);
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// What the program draws by itself meanwhile, as a clock does, is no proof that a press did something.
#[test]
fn what_is_drawn_beside_is_no_proof() {
    let Some(r) = rig("beside") else { return };
    let own = Own::new("With a clock", WINDOW_EX_STYLE(0), (60, 40, 600, 400));
    own.button("Dead", (20, 20, 120, 28));
    own.field("Name", "Bo", 60);
    static TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    when(-own.0, |dc| { let n = TICK.load(std::sync::atomic::Ordering::Relaxed); unsafe { let b = CreateSolidBrush(COLORREF(if n % 2 == 0 { 0x2020C0 } else { 0x20C020 })); FillRect(HDC(dc.0), &RECT { left: 400, top: 200, right: 560, bottom: 320 }, b); let _ = DeleteObject(b.into()); } });
    r.forward(own.0);
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (o, h) = (over.clone(), own.0);
    let j = std::thread::spawn(move || while !o.load(std::sync::atomic::Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(170)); TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed); let _ = unsafe { InvalidateRect(Some(hwnd(h)), Some(&RECT { left: 400, top: 200, right: 560, bottom: 320 }), false) }; });
    let mut praised = 0;
    for n in 0..8 {
        if n % 2 == 0 { let f = r.find(own.0, "Name"); let _ = r.hands.focus(&f, f.control.as_ref(), &r.stop); }
        let f = r.find(own.0, "Dead");
        std::thread::sleep(Duration::from_millis(40 * n));
        if r.click(&f, Click { once: true, ..Default::default() }).unwrap().seen == Seen::Yes { praised += 1; }
    }
    over.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = j.join();
    assert_eq!(praised, 0, "said to have worked, because a clock ticked");
}

/// A field that takes no more keeps what it held. That the same words stand there already does not mean that they were written.
#[test]
fn the_same_words_again_are_not_there_for_that() {
    let Some(r) = rig("same") else { return };
    let own = Own::new("Full field", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let h = own.field("Name", "same", 20);
    unsafe { SendMessageW(hwnd(h), EM_SETLIMITTEXT, Some(WPARAM(4)), None) };
    r.forward(own.0);
    let d = r.write("same", Some(&r.find(own.0, "Name")), false).unwrap();
    assert!(d.seen == Seen::Nothing && text(h) == "same", "{} {:?}", d.what, text(h));
    // Replaced by itself it is as it should be.
    let d = r.write("same", Some(&r.find(own.0, "Name")), true).unwrap();
    assert!(d.seen == Seen::Yes && text(h) == "same", "{}", d.what);
}

/// A window of the same program, or a dialog of the same window, lies over the button: the mouse would press what is in that.
#[test]
fn nothing_is_pressed_through_another_window() {
    let Some(r) = rig("through") else { return };
    let own = Own::new("Under it", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Mine", (20, 20, 120, 28));
    r.forward(own.0);
    let f = r.find(own.0, "Mine");
    let real = Click { real: true, ..Default::default() };
    assert!(r.click(&f, real.clone()).is_ok());
    assert_eq!(heard(), ["Mine pressed"]);
    let mut through = Vec::new();
    // First one that belongs to the window, then one that only comes from the same program.
    for owned in [true, false] {
        let over = own.on(|h| { let d = make("Over it", WS_EX_TOPMOST, WS_POPUPWINDOW | WS_CAPTION | WS_VISIBLE, (70, 60, 300, 120), owned.then_some(h)); add(d, "BUTTON", "Theirs", BS_PUSHBUTTON as u32, (0, 0, 290, 90)); d.0 as isize });
        std::thread::sleep(Duration::from_millis(100));
        let d = r.click(&f, real.clone());
        let h = heard();
        println!("   owned {owned}: heard {h:?}");
        if d.is_ok() || !h.is_empty() { through.push(owned); }
        own.on(|_| if owned { let _ = unsafe { DestroyWindow(hwnd(over)) }; } else { let _ = unsafe { ShowWindow(hwnd(over), SW_HIDE) }; });
        std::thread::sleep(Duration::from_millis(100));
        r.forward(own.0);
    }
    assert!(through.is_empty(), "pressed through one that is owned: {through:?}");
    // A tip of its own does not take the click.
    assert!(r.click(&f, real).is_ok() && heard() == ["Mine pressed"]);
}

/// Something is put over the button between the last look and the click, while the person still holds a key.
#[test]
fn what_comes_in_between_is_not_pressed() {
    let Some(r) = rig("between") else { return };
    let own = Own::new("Late window", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Mine", (20, 20, 120, 28));
    own.field("Name", "", 80);
    r.forward(own.0);
    let hold = |up: bool| { let k = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LCONTROL, wScan: 0x1D, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } }; unsafe { SendInput(&[k], size_of::<INPUT>() as i32) }; };
    let mut wrong = Vec::new();
    for act in ["click", "keys", "hover", "scroll"] {
        let f = r.find(own.0, "Mine");
        let w = own.0;
        hold(false);
        std::thread::sleep(Duration::from_millis(60));
        let j = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            let other = Own::new("In between", WS_EX_TOPMOST, (60, 40, 500, 300));
            other.button("Theirs", (0, 0, 480, 250));
            unsafe { let _ = SetForegroundWindow(hwnd(other.0)); }
            std::thread::sleep(Duration::from_millis(150));
            let k = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LCONTROL, wScan: 0x1D, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } };
            unsafe { SendInput(&[k], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(1200));
            let front = win::front() == Some(hwnd(other.0));
            (other, front)
        });
        let t = Instant::now();
        let d = match act {
            "click" => r.hands.click(&f, &Click { real: true, ..Default::default() }, &r.stop),
            "keys" => r.hands.keys(&Keys { keys: "space".into(), times: 1, window: Some(w) }, &r.stop),
            "hover" => r.hands.hover(&f, &r.stop),
            _ => r.hands.scroll(Some(&Found { control: None, ..f.clone() }), Way::Down, 3.0, &r.stop),
        };
        let took = ms(t);
        let (other, front) = j.join().unwrap();
        let h = heard();
        println!("   {took:>7.1} ms {act}: {}; the other in front {front}; heard {h:?}", told(&d));
        if d.is_ok() || !h.is_empty() { wrong.push(act); }
        drop(other);
        hold(true);
        r.forward(own.0);
    }
    assert!(wrong.is_empty(), "went to another window: {wrong:?}");
}

/// A list or menu that has closed since is not there to be pressed: what lies behind it would be.
#[test]
fn what_has_closed_is_not_pressed_through() {
    let Some(r) = rig("closed") else { return };
    let own = Own::new("With a popup", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Behind", (0, 0, 480, 200));
    r.forward(own.0);
    let over = own.on(|h| { let d = make("", WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, WS_POPUP | WS_BORDER | WS_VISIBLE, (100, 100, 200, 100), Some(h)); add(d, "BUTTON", "Line", BS_PUSHBUTTON as u32, (0, 0, 190, 90)); d.0 as isize });
    std::thread::sleep(Duration::from_millis(100));
    let line = r.eyes.at(150, 150).filter(|c| c.name == "Line").expect("the line of the popup");
    let f = Found { at: line.rect.middle(), window: r.eyes.window(own.0).unwrap(), control: Some(line), around: String::new() };
    let mut wrong = Vec::new();
    for real in [false, true] {
        own.on(|_| { let _ = unsafe { ShowWindow(hwnd(over), SW_SHOWNOACTIVATE) }; });
        std::thread::sleep(Duration::from_millis(80));
        let there = r.click(&f, Click { real, ..Default::default() });
        println!("   while it is there: heard {:?}", heard());
        assert!(there.is_ok());
        own.on(|_| { let _ = unsafe { ShowWindow(hwnd(over), SW_HIDE) }; });
        std::thread::sleep(Duration::from_millis(80));
        let d = r.click(&f, Click { real, ..Default::default() });
        let h = heard();
        println!("   when it has gone, real {real}: heard {h:?}");
        if d.is_ok_and(|d| d.seen == Seen::Yes) || !h.is_empty() { wrong.push(real); }
    }
    own.on(|_| { let _ = unsafe { DestroyWindow(hwnd(over)) }; });
    assert!(wrong.is_empty(), "pressed when it had gone, real: {wrong:?}");
}

/// What has no place is not pressed at the corner of the screen.
#[test]
fn what_has_no_place_is_not_pressed() {
    let Some(r) = rig("no-place") else { return };
    let own = Own::new("At the corner", WINDOW_EX_STYLE(0), (-8, -31, 500, 300));
    let id = own.0;
    own.button("Mine", (20, 20, 120, 28));
    r.forward(own.0);
    let mine = r.find(id, "Mine");
    let mut nowhere = crate::pick::tests::control(Kind::Button, "Nowhere", (0, 0, 0, 0), None);
    nowhere.window = id;
    let f = Found { at: (0, 0), control: Some(nowhere), window: mine.window.clone(), around: String::new() };
    let d = [r.click(&f, Click { real: true, ..Default::default() }), r.click(&f, Click::default()), r.hands.hover(&f, &r.stop), r.hands.drag(&mine, &f, &r.stop), r.hands.drag(&f, &mine, &r.stop)];
    for d in &d { println!("   {}", told(d)); }
    let h = heard();
    assert!(d.iter().all(|d| d.is_err()) && h.is_empty(), "{h:?}");
}

/// A window that has put a question takes nothing until it is answered, whatever is told to the button behind it.
#[test]
fn a_window_that_asks_is_not_pressed_behind_its_question() {
    let Some(r) = rig("asks") else { return };
    let own = Own::new("Asks first", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Mine", (20, 20, 120, 28));
    r.forward(own.0);
    let f = r.find(own.0, "Mine");
    let q = own.on(|h| { let d = make("Really?", WS_EX_DLGMODALFRAME, WS_POPUPWINDOW | WS_CAPTION | WS_VISIBLE, (300, 200, 300, 160), Some(h)); add(d, "BUTTON", "Yes", BS_PUSHBUTTON as u32, (20, 20, 90, 28)); let _ = unsafe { EnableWindow(h, false) }; d.0 as isize });
    std::thread::sleep(Duration::from_millis(100));
    let d = [r.click(&f, Click::default()), r.click(&f, Click { real: true, ..Default::default() })];
    let h = heard();
    own.on(|w| unsafe { let _ = EnableWindow(w, true); let _ = DestroyWindow(hwnd(q)); });
    assert!(d.iter().all(|d| d.is_err()) && h.is_empty(), "{h:?}");
}

/// Written from right to left: the window counts its places from the other side.
#[test]
fn a_window_from_right_to_left() {
    let Some(r) = rig("rtl") else { return };
    let own = Own::new("Right to left", WS_EX_LAYOUTRTL, (60, 40, 500, 300));
    let l = own.add("LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | LBS_NOTIFY as u32, (10, 10, 150, 90));
    for n in 1..=20 { unsafe { SendMessageW(hwnd(l), LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(format!("Row {n}")).as_ptr() as isize))) }; }
    own.add("LISTBOX", "", WS_BORDER.0 | LBS_NOTIFY as u32, (300, 10, 150, 90));
    let (label, h) = (own.add("STATIC", "Name", 0, (10, 122, 80, 20)), own.add("EDIT", "", WS_BORDER.0, (100, 120, 220, 22)));
    let inner = own.on(|h| unsafe { let p = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WfFaultWindow"), w!(""), WS_CHILD | WS_VISIBLE, 10, 160, 400, 60, Some(h), None, None, None).unwrap(); add(p, "BUTTON", "Mine", BS_PUSHBUTTON as u32, (20, 10, 120, 28)) });
    r.forward(own.0);
    for (name, line) in [("Row 3", "line 2"), ("Row 18", "line 17")] {
        let d = r.click(&r.find(own.0, name), Click::default()).unwrap();
        let was = heard();
        println!("   {} {was:?}", d.what);
        assert_eq!(was, [line]);
    }
    // The label stands to the right of its field here.
    let (x, y) = win::outer(hwnd(label)).middle();
    let c = r.eyes.at(x, y).unwrap();
    println!("   {:?} '{}' at {:?}, the field at {:?}", c.kind, c.name, c.rect, win::outer(hwnd(h)));
    let set = r.hands.set(&Found { at: (x, y), window: r.eyes.window(own.0).unwrap(), control: Some(c), around: String::new() }, "Bo", &Set::default(), &r.stop);
    println!("   {} {:?}", told(&set), text(h));
    assert_eq!(text(h), "Bo");
    // Every place in it is met by the way it is asked for: a window in a window too.
    for of in [l, h, inner] {
        let r = win::outer(hwnd(of));
        for (x, y) in [(r.x + 4, r.y + 4), r.middle(), (r.right() - 5, r.bottom() - 5)] {
            let (got, cx, cy) = win::inner_at(hwnd(own.0), x, y);
            let mut p = [POINT { x, y }];
            unsafe { MapWindowPoints(None, Some(hwnd(of)), &mut p) };
            assert_eq!((got.0 as isize, cx, cy), (of, p[0].x, p[0].y), "({x}, {y}) in {r:?}");
        }
    }
    let d = r.click(&r.find(own.0, "Mine"), Click { real: true, ..Default::default() });
    assert!(d.is_ok() && heard() == ["Mine pressed"]);
}

/// One that asks inside its own window says so soon, and what it asks. One that saves for a while and closes is not taken for one that asks.
#[test]
fn closing_what_asks_inside_itself() {
    let Some(r) = rig("close") else { return };
    let fill = |own: &Own| for n in 0..36 { own.add("STATIC", &format!("word {n}"), 0, (10 + 110 * (n % 6), 10 + 22 * (n / 6), 100, 18)); };
    let own = Own::new("Asks inside", WINDOW_EX_STYLE(0), (60, 40, 700, 400));
    fill(&own);
    let sheet = own.on(|h| unsafe { let p = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WfFaultWindow"), w!(""), WS_CHILD, 100, 180, 420, 120, Some(h), None, None, None).unwrap(); add(p, "STATIC", "Save what you have written?", 0, (10, 10, 300, 20)); for (n, t) in ["Save it", "Throw it away", "Stay here"].iter().enumerate() { add(p, "BUTTON", t, BS_PUSHBUTTON as u32, (10 + 130 * n as i32, 60, 120, 28)); } p.0 as isize });
    when(own.0, move |_| { let _ = unsafe { ShowWindow(hwnd(sheet), SW_SHOW) }; });
    r.forward(own.0);
    let _ = r.eyes.scene(own.0, Duration::from_secs(3), &r.stop);
    let t = Instant::now();
    let d = r.hands.close(own.0, &r.stop).unwrap();
    let took = ms(t);
    println!("   {took} ms asks: {:?} {}", d.seen, d.what);
    drop(own);
    let own = Own::new("Saves first", WINDOW_EX_STYLE(0), (60, 40, 700, 400));
    fill(&own);
    let s = own.add("STATIC", "ready", 0, (10, 200, 200, 20));
    when(own.0, move |h| { let h = h.0 as isize; std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(1200)); DOES.lock().unwrap().retain(|d| d.0 != h); unsafe { let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)); } }); unsafe { let _ = SetWindowTextW(hwnd(s), w!("saving")); } });
    r.forward(own.0);
    let t = Instant::now();
    let slow = r.hands.close(own.0, &r.stop).unwrap();
    println!("   {} ms saves: {:?} {}", ms(t), slow.seen, slow.what);
    assert!(slow.seen == Seen::Yes, "one that saves first");
    assert!(d.seen == Seen::Nothing && d.what.contains("Save what you have written") && d.what.contains("Throw it away"), "{}", d.what);
    assert!(took < 700.0, "{took} ms");
}

/// The wheel is not needed for what can be told how far down it is to be, and nobody's pointer moves for it.
#[test]
fn a_list_is_scrolled_without_the_mouse() {
    let Some(r) = rig("scroll") else { return };
    let p = Small::open(&r, "wpf", WPF, "Wpf form");
    r.forward(p.w);
    let one = r.find(p.w, "Row 5");
    let s = r.eyes.scene(p.w, Duration::from_secs(3), &r.stop).unwrap();
    let list = s.controls.iter().filter(|c| c.kind == Kind::List).max_by_key(|c| c.rect.h).unwrap().clone();
    let rows = Found { at: list.rect.middle(), window: s.window.clone(), control: Some(list), around: String::new() };
    let mut wrong = Vec::new();
    for (what, at) in [("the list", Some(&rows)), ("a line in it", Some(&one)), ("a place in it", Some(&Found { control: None, at: rows.at, ..rows.clone() })), ("the window", None)] {
        let _ = unsafe { SetCursorPos(700, 700) };
        let watch = input::pointer();
        let t = Instant::now();
        let d = r.hands.scroll(at, Way::Down, 3.0, &r.stop);
        println!("   {:>7.1} ms {what}: {}", ms(t), told(&d));
        if input::pointer() != watch || !d.is_ok_and(|d| d.what.contains('%')) { wrong.push(what); }
    }
    assert!(wrong.is_empty(), "with the wheel, or not at all: {wrong:?}");
}

/// A line kept ready outside of its list is brought into view, and is not pressed where something else stands.
#[test]
fn what_is_told_out_of_sight_is_shown_first() {
    let Some(r) = rig("ready") else { return };
    let p = Small::open(&r, "forms", FORMS, "Forms form");
    r.forward(p.w);
    let mut wrong = Vec::new();
    for n in [1, 5, 60, 2, 300, 13] {
        let name = format!("Row {n}");
        let t = Instant::now();
        let d = r.find_in(p.w, &name).and_then(|f| r.hands.click(&f, &Click::default(), &r.stop));
        println!("   {:>7.1} ms {name}: {}", ms(t), told(&d));
        let ok = r.stop.until(Duration::from_millis(1500), || r.eyes.scene(p.w, Duration::from_secs(2), &r.stop).ok()?.controls.iter().any(|c| c.name.contains(&format!("row={name};"))).then_some(())).is_some();
        if !ok { println!("   the program holds {:?}", r.eyes.scene(p.w, Duration::from_secs(2), &r.stop).ok().and_then(|s| s.controls.iter().find(|c| c.name.contains("row=")).map(|c| c.name.clone()))); }
        if !ok || !d.is_ok_and(|d| d.seen == Seen::Yes) { wrong.push(n); }
    }
    let mut number = |v: &str, what: &str| {
        let t = Instant::now();
        let d = r.find_in(p.w, "Amount").and_then(|f| r.hands.set(&f, v, &Set::default(), &r.stop));
        let took = ms(t);
        // Found again it says so.
        let now = r.find_in(p.w, "Amount").ok().and_then(|f| f.control).and_then(|c| c.value);
        println!("   found again it says {now:?}");
        println!("   {took:>7.1} ms Amount {what}: {}", told(&d));
        let ok = r.stop.until(Duration::from_millis(1500), || r.eyes.scene(p.w, Duration::from_secs(2), &r.stop).ok()?.controls.iter().any(|c| c.name.contains(&format!("amount={v};"))).then_some(())).is_some();
        if !ok || now.as_deref() != Some(v) || took > 2000.0 || !d.is_ok_and(|d| d.seen == Seen::Yes) { wrong.push(v.parse().unwrap_or(0)); }
    };
    number("35", "in front");
    // Its field is its own, whatever lies over it on the screen.
    let over = Own::new("Over it", WS_EX_TOPMOST | WS_EX_NOACTIVATE, (20, 20, 900, 700));
    number("36", "under another window");
    drop(over);
    assert!(wrong.is_empty(), "not as it was asked: {wrong:?}");
}

/// What is read right after the last of many presses is what the program came to rest at.
#[test]
fn a_calculator_is_read_when_it_has_come_to_rest() {
    let Some(r) = rig("calculator") else { return };
    let o = r.hands.what_is("calculator").into_iter().next().expect("a calculator");
    let there: Vec<WinId> = r.eyes.windows().iter().map(|w| w.id).collect();
    let w = r.hands.open(&o, &r.stop).unwrap().1.unwrap().id;
    let mut wrong = Vec::new();
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    for round in 0..rounds {
        let _ = r.hands.keys(&Keys { keys: "esc".into(), times: 1, window: Some(w) }, &r.stop);
        let t = Instant::now();
        for b in ["One", "Two", "Eight", "Multiply by", "Four", "Six", "Equals"] { let f = r.find(w, b); let d = r.hands.click(&f, &Click::default(), &r.stop).unwrap(); if d.seen != Seen::Yes { println!("   {b}: {:?} {}", d.seen, d.what); } }
        let took = ms(t);
        // As it is told after the last act: what is known, when nothing is heard to have changed since.
        let known = r.eyes.known().filter(|s| s.window.id == w);
        let is_known = known.is_some();
        let s = known.unwrap_or_else(|| r.eyes.scene(w, Duration::from_secs(2), &r.stop).unwrap());
        let now = s.controls.iter().find(|c| c.auto_id.as_ref() == "CalculatorResults" || c.name.starts_with("Display is")).map(|c| c.name.clone()).unwrap_or_default();
        println!("   round {round}: {took} ms, {now}, from what was known {is_known}");
        if !now.replace(|c: char| !c.is_ascii_digit(), "").ends_with("5888") { wrong.push(now); }
    }
    if !there.contains(&w) { let _ = r.hands.close(w, &r.stop); }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// What had the keyboard when it was asked whether something may be written is what is written into, or nothing is.
#[test]
fn what_was_looked_at_is_what_is_written_into() {
    let Some(r) = rig("judged") else { return };
    let own = Own::new("Two fields", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let (a, b) = (own.field("First", "", 20), own.field("Second", "", 60));
    let other = Own::new("Beside it", WINDOW_EX_STYLE(0), (600, 40, 400, 300));
    let c = other.field("Third", "", 20);
    let to = |w: &Own, h: isize| w.on(|_| { let _ = unsafe { SetFocus(Some(hwnd(h))) }; });
    let judged = || Judged { window: own.0, control: r.eyes.focus().map(Box::new) };
    for (enter, text_in) in [(false, "abc"), (true, "a longer text that does not go in letter by letter")] {
        r.forward(own.0);
        to(&own, a);
        let j = judged();
        assert!(j.control.as_ref().is_some_and(|c| c.name.starts_with("First")), "{:?}", j.control.map(|c| c.name));
        let how = Write { clear: false, enter };
        let d = r.hands.write_here(text_in, &j, &how, &r.stop);
        println!("   {}", told(&d));
        assert!(d.is_ok() && text(a) == text_in, "{:?}", text(a));
        to(&own, b);
        let d = r.hands.write_here(text_in, &j, &how, &r.stop);
        println!("   another field: {}", told(&d));
        assert!(d.is_err() && text(b).is_empty(), "{:?}", text(b));
        r.forward(other.0);
        to(&other, c);
        let d = r.hands.write_here(text_in, &j, &how, &r.stop);
        println!("   another window: {}", told(&d));
        assert!(d.is_err() && text(c).is_empty(), "{:?}", text(c));
        // The window had not said what has the keyboard. It is written, but Enter is not pressed in what nobody has looked at.
        r.forward(own.0);
        to(&own, b);
        let d = r.hands.write_here(text_in, &Judged { window: own.0, control: None }, &how, &r.stop);
        println!("   nothing was told: {}", told(&d));
        assert!(d.is_err() == enter && text(b) == if enter { "" } else { text_in }, "{:?}", text(b));
        for h in [a, b] { unsafe { SendMessageW(hwnd(h), WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) }; }
    }
}

/// A window that has only just come up hands the keyboard from one of its fields to another. All of the text goes into the last of them.
#[test]
fn what_is_written_at_once_lands_where_the_keyboard_comes_to_rest() {
    let Some(r) = rig("lands") else { return };
    let own = Own::new("Comes up", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let (a, b) = (own.field("First", "", 20), own.field("Second", "", 60));
    let new = own.button("New", (20, 120, 100, 28));
    // The first gets it, and the program goes on with its work before the second does.
    when(new, move |_| unsafe { let _ = SetFocus(Some(hwnd(a))); std::thread::sleep(Duration::from_millis(60)); let _ = SetFocus(Some(hwnd(b))); });
    let mut wrong = 0;
    for n in 0..10 {
        r.forward(own.0);
        let f = r.find(own.0, "New");
        // Told by itself, so that nothing is waited for before the writing begins.
        r.hands.may_open(std::sync::Arc::new(r.eyes.watch(Some(own.0))), Instant::now());
        let _ = f;
        unsafe { let _ = PostMessageW(Some(hwnd(new)), BM_CLICK, WPARAM(0), LPARAM(0)); }
        std::thread::sleep(Duration::from_millis(3 * n));
        let t = Instant::now();
        let d = r.hands.write("Hello you", None, &Write::default(), &r.stop);
        println!("   {:>6.1} ms {}; {:?} {:?}", ms(t), told(&d), text(a), text(b));
        if text(b) != "Hello you" || !text(a).is_empty() { wrong += 1; }
        for h in [a, b] { unsafe { SendMessageW(hwnd(h), WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) }; }
        heard();
    }
    assert_eq!(wrong, 0);
}

/// Looked at once more, for free where nothing has moved; also a field that goes back to what it held at first; and never written into again when
/// the person has gone on to another window.
#[test]
fn what_was_written_is_looked_at_once_more_and_costs_nothing_when_it_is_quiet() {
    let Some(r) = rig("stands") else { return };
    let own = Own::new("Puts it back", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let a = own.field("Title", "Untitled", 20);
    let other = Own::new("Elsewhere", WINDOW_EX_STYLE(0), (600, 40, 400, 300));
    let f5 = || r.hands.keys(&Keys { keys: "f5".into(), times: 1, window: Some(own.0) }, &r.stop).unwrap();
    let back = |after: u64| std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(after)); unsafe { SendMessageW(hwnd(a), WM_SETTEXT, None, Some(LPARAM(w!("Untitled").as_ptr() as isize))) }; });
    r.forward(own.0);
    for _ in 0..5 {
        f5();
        std::thread::sleep(Duration::from_millis(500));
        assert!(r.write("Report", Some(&r.find(own.0, "Title")), true).unwrap().seen == Seen::Yes);
        let t = Instant::now();
        let d = r.hands.still_stands(Duration::from_millis(350), &r.stop);
        let quiet = ms(t);
        println!("   quiet: {quiet} ms, {:?}", d.map(|d| d.what));
        assert!(quiet < 40.0 && text(a) == "Report", "{quiet} ms");
    }
    for _ in 0..5 {
        back(0).join().unwrap();
        f5();
        assert!(r.write("Report", Some(&r.find(own.0, "Title")), true).unwrap().seen == Seen::Yes);
        let j = back(120);
        let t = Instant::now();
        let d = r.hands.still_stands(Duration::from_millis(350), &r.stop);
        println!("   put back: {} ms, {:?}; {:?}", ms(t), d.as_ref().map(|d| &d.what), text(a));
        j.join().unwrap();
        assert!(d.is_some_and(|d| d.seen == Seen::Yes) && text(a) == "Report", "{:?}", text(a));
    }
    back(0).join().unwrap();
    f5();
    r.write("Report", Some(&r.find(own.0, "Title")), true).unwrap();
    r.forward(other.0);
    back(1).join().unwrap();
    let d = r.hands.still_stands(Duration::from_millis(350), &r.stop);
    assert!(d.is_none_or(|d| d.seen != Seen::Yes) && text(a) == "Untitled" && win::front() == Some(hwnd(other.0)), "{:?}", text(a));
}

/// What can be told does its work where it is. Whoever is in front stays there, also when that is a window that nothing may be put before.
#[test]
fn what_can_be_told_need_not_come_forward() {
    let Some(r) = rig("behind") else { return };
    let own = Own::new("Works behind", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Mine", (20, 20, 120, 28));
    let a = own.field("Name", "", 60);
    let l = own.add("LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | LBS_NOTIFY as u32, (20, 100, 150, 90));
    for n in 1..=40 { unsafe { SendMessageW(hwnd(l), LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(format!("Row {n}")).as_ptr() as isize))) }; }
    // Another program's window may have been in front, and this one is made behind that.
    r.forward(own.0);
    let other = Own::new("In front", WINDOW_EX_STYLE(0), (600, 40, 400, 300));
    r.forward(other.0);
    let mut wrong = Vec::new();
    let mut check = |what: &str, d: Result<Done, Trouble>, ok: bool| { println!("   {what}: {}", told(&d)); if !ok || d.is_err() || win::front() != Some(hwnd(other.0)) { wrong.push(what.to_string()); } };
    let d = r.click(&r.find(own.0, "Mine"), Click::default());
    check("a button", d, heard() == ["Mine pressed"]);
    let d = r.write("Hello you", Some(&r.find(own.0, "Name")), true);
    check("a field", d, text(a) == "Hello you");
    let d = r.click(&r.find(own.0, "Row 30"), Click::default());
    check("a line", d, heard() == ["line 29"]);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A dialog that belongs to a window and leaves it usable, as a "Find" does, is not that window: keys are meant for the one that was named.
#[test]
fn the_window_that_was_named_comes_in_front_of_its_own_dialog() {
    let Some(r) = rig("dialog") else { return };
    let own = Own::new("Has a dialog", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let d = own.on(|h| { let d = make("Find", WINDOW_EX_STYLE(0), WS_POPUPWINDOW | WS_CAPTION | WS_VISIBLE, (300, 200, 300, 120), Some(h)); let e = add(d, "EDIT", "", WS_BORDER.0, (10, 10, 200, 22)); let _ = unsafe { SetFocus(Some(hwnd(e))) }; (d.0 as isize, e) });
    let mut wrong = 0;
    for _ in 0..5 {
        r.forward(d.0);
        let was = win::front() == Some(hwnd(d.0));
        let t = Instant::now();
        let k = r.hands.keys(&Keys { keys: "x".into(), times: 1, window: Some(own.0) }, &r.stop);
        std::thread::sleep(Duration::from_millis(40));
        println!("   {:>6.1} ms the dialog was in front {was}: {}; in front now {:?}, in the dialog {:?}", ms(t), told(&k), win::front().map(win::title), text(d.1));
        if !was || k.is_err() || win::front() != Some(hwnd(own.0)) || !text(d.1).is_empty() { wrong += 1; }
        unsafe { SendMessageW(hwnd(d.1), WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) };
    }
    own.on(|_| { let _ = unsafe { DestroyWindow(hwnd(d.0)) }; });
    assert_eq!(wrong, 0);
}

/// One that runs as administrator is in front: a window of ours comes before it all the same, or it is said why not, and nothing else moves.
#[test]
fn before_one_that_runs_as_administrator() {
    let Some(r) = rig("above") else { return };
    let own = Own::new("Below it", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    own.button("Mine", (20, 20, 120, 28));
    let above = |r: &Rig| r.eyes.windows().into_iter().find(|w| w.is_out_of_reach);
    let there = above(&r).map(|w| w.id);
    if there.is_none() { let _ = std::process::Command::new("cmd").args(["/c", "start", "", "taskmgr.exe"]).status(); }
    let Some(w) = r.stop.until(Duration::from_secs(15), || above(&r)) else { println!("   no window of a higher kind here"); return };
    std::thread::sleep(Duration::from_millis(1500));
    println!("   '{}' ({}) in front {}", w.title, w.app, win::front() == Some(hwnd(w.id)));
    let d = r.click(&r.find(own.0, "Mine"), Click::default());
    println!("   told behind it: heard {:?}", heard());
    // One that is as large as the screen comes back as it was, and so does the question of a window.
    let mut wrong = Vec::new();
    for n in 0..9 {
        if n == 3 { unsafe { let _ = ShowWindow(hwnd(own.0), SW_SHOWMAXIMIZED); } }
        if n == 6 { unsafe { let _ = ShowWindow(hwnd(own.0), SW_SHOWNOACTIVATE); } own.on(|h| { let _ = make("Really?", WS_EX_DLGMODALFRAME, WS_POPUPWINDOW | WS_CAPTION | WS_VISIBLE, (300, 200, 300, 160), Some(h)); let _ = unsafe { EnableWindow(h, false) }; }); }
        // As a person does it: the Task Manager started once more comes in front. It is waited for, or it does so after the act when it was there already.
        let _ = std::process::Command::new("cmd").args(["/c", "start", "/wait", "", "taskmgr.exe"]).status();
        let was = r.stop.until(Duration::from_secs(4), || (win::front() == Some(hwnd(w.id))).then_some(())).is_some();
        std::thread::sleep(Duration::from_millis(300));
        let stood = (win::outer(hwnd(own.0)), win::size(hwnd(own.0)));
        let others: Vec<_> = r.eyes.windows().into_iter().filter(|o| o.id != own.0 && o.owner != Some(own.0)).map(|w| (w.id, w.size, w.rect)).collect();
        let t = Instant::now();
        let f = r.hands.bring_forward(own.0, &r.stop);
        let took = ms(t);
        // Whoever is told that it is in front reads it right away.
        let is_whole = win::outer(hwnd(own.0)) == stood.0;
        std::thread::sleep(Duration::from_millis(400));
        let (stands, front) = ((win::outer(hwnd(own.0)), win::size(hwnd(own.0))), win::front().map(win::title).unwrap_or_default());
        let mut after: Vec<_> = r.eyes.windows().into_iter().filter(|o| o.id != own.0 && o.owner != Some(own.0)).map(|w| (w.id, w.size, w.rect)).collect();
        let is_same = { let mut o = others; let by = |w: &(isize, Size, Rect)| w.0; o.sort_by_key(by); after.sort_by_key(by); o == after };
        println!("   {n} {took:>6.1} ms, it was in front {was}: {}; in front now '{front}', stands where it stood {}, the others too {is_same}", told(&f), stood == stands);
        if !was || f.is_err() || !is_whole || stood != stands || !is_same || front != if n < 6 { "Below it" } else { "Really?" } { wrong.push(n); }
    }
    own.on(|h| { let _ = unsafe { EnableWindow(h, true) }; });
    // A page of a program that is open already does not come in front by itself there, and is not waited for.
    for (n, page) in ["ms-settings:about", "ms-settings:display", "ms-settings:about"].into_iter().enumerate() {
        let _ = std::process::Command::new("cmd").args(["/c", "start", "/wait", "", "taskmgr.exe"]).status();
        let was = r.stop.until(Duration::from_secs(4), || (win::front() == Some(hwnd(w.id))).then_some(())).is_some();
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        let f = r.hands.open(&Openable::Uri(page.into()), &r.stop);
        let (took, front) = (ms(t), win::front().map(win::title).unwrap_or_default());
        println!("   {took:>6.1} ms {page}, it was in front {was}: {}; in front now '{front}'", told(&f.map(|f| f.0)));
        // The first one may have to be started.
        if front != "Settings" || n > 0 && took > 2500.0 { wrong.push(20 + n); }
    }
    if there.is_none() { end(w.id); }
    assert!(d.is_ok() && wrong.is_empty(), "{wrong:?}");
}
/// It comes back as large as it was; one that cannot be put away is left alone; and so is the size of one that does not let itself be put away.
#[test]
fn a_window_that_is_not_put_away_keeps_its_size() {
    unsafe extern "system" fn stays(code: i32, w: WPARAM, l: LPARAM) -> LRESULT { if code == HCBT_MINMAX as i32 && l.0 as i32 & 0xffff == SW_SHOWMINNOACTIVE.0 { return LRESULT(1); } unsafe { CallNextHookEx(None, code, w, l) } }
    let Some(r) = rig("size") else { return };
    let own = Own::new("As large as the screen", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let h = hwnd(own.0);
    let _ = unsafe { ShowWindow(h, SW_SHOWMAXIMIZED) };
    std::thread::sleep(Duration::from_millis(300));
    let mut wrong = Vec::new();
    let mut check = |what: &str, want: bool| {
        let t = Instant::now();
        let came = desk::come_back(h, &r.stop);
        let took = ms(t);
        std::thread::sleep(Duration::from_millis(500));
        println!("   {took:>6.1} ms {what}: put away and back {came}, {:?} now", win::size(h));
        if came != want || win::size(h) != Size::Maximised { wrong.push(what.to_string()); }
    };
    check("an ordinary one", true);
    let style = win::style(h).0 as i32;
    own.on(|h| unsafe { SetWindowLongW(h, GWL_STYLE, style & !(WS_MINIMIZEBOX.0 as i32)) });
    check("without the button for it", false);
    own.on(|h| unsafe { SetWindowLongW(h, GWL_STYLE, style) });
    let hook = own.on(|_| unsafe { SetWindowsHookExW(WH_CBT, Some(stays), None, windows::Win32::System::Threading::GetCurrentThreadId()) }.unwrap().0 as isize);
    check("one that does not let itself be put away", false);
    let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook as *mut _)) };
    assert!(wrong.is_empty(), "{wrong:?}");
}
/// What a test has started and nobody else can end.
fn end(h: isize) {
    use windows::Win32::UI::Accessibility::*;
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        let u: windows::core::Result<IUIAutomation> = windows::Win32::System::Com::CoCreateInstance(&CUIAutomation8, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER);
        let _ = u.and_then(|u| u.ElementFromHandle(hwnd(h))).and_then(|e| e.GetCurrentPatternAs::<IUIAutomationWindowPattern>(UIA_WindowPatternId)).and_then(|p| p.Close());
    }
}

/// A window that shows another computer gets a text from the clipboard: whoever carries it there may see it, it is there at once, and what the
/// person had copied is not back before the other computer has fetched it.
#[test]
fn what_is_pasted_into_another_computer_is_there_when_it_asks() {
    let Some(r) = rig("far") else { return };
    static CAME: Mutex<Vec<(String, bool, bool)>> = Mutex::new(Vec::new());
    unsafe extern "system" fn far(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_KEYDOWN && w.0 == 0x56 && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 {
            let is_marked = |n: windows::core::PCWSTR| unsafe { windows::Win32::System::DataExchange::IsClipboardFormatAvailable(windows::Win32::System::DataExchange::RegisterClipboardFormatW(n)) }.is_ok();
            let marks = (is_marked(w!("ExcludeClipboardContentFromMonitorProcessing")), is_marked(w!("CanIncludeInClipboardHistory")));
            // The way there and back again.
            std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(250)); CAME.lock().unwrap().push((clip::text(&Stop::new()).unwrap_or_default(), marks.0, marks.1)); });
            return LRESULT(0);
        }
        unsafe { proc(h, m, w, l) }
    }
    let own = Own::new("Beside", WINDOW_EX_STYLE(0), (60, 400, 300, 200));
    let w = own.on(|_| unsafe {
        let here = HINSTANCE::from(GetModuleHandleW(None).unwrap());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(far), hInstance: here, lpszClassName: w!("TscShellContainerClass"), hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _), ..Default::default() });
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("TscShellContainerClass"), w!("Another computer"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 40, 500, 300, None, None, Some(here), None).unwrap().0 as isize
    });
    assert!(clip::set("what the person copied", &r.stop));
    r.forward(w);
    let text = "a longer text, with åäö and \"signs\", that goes to the other computer in one go";
    for _ in 0..3 {
        let d = r.write(text, None, false);
        let back = clip::text(&r.stop);
        let came = std::mem::take(&mut *CAME.lock().unwrap());
        println!("   {}; it got {came:?}; on the clipboard now {back:?}", told(&d));
        assert!(d.is_ok_and(|d| d.seen == Seen::Unknown) && came == [(text.to_string(), false, true)] && back.as_deref() == Some("what the person copied"));
    }
    own.on(|_| { let _ = unsafe { DestroyWindow(hwnd(w)) }; });
}

/// Somebody is in the middle of a word with an input method when we write: it is ended, and what we write stands whole beside it.
#[test]
fn a_half_written_word_is_ended_first() {
    use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
    let Some(r) = rig("word") else { return };
    let mut bad = Vec::new();
    // Korean, the one that makes its letters without a word list. Where Windows has no such input method, nothing is half written.
    let korean = unsafe { LoadKeyboardLayoutW(w!("00000412"), KLF_ACTIVATE) }.unwrap();
    let mut through = |what: &str, w: isize, field: &str, shows: &dyn Fn() -> Option<String>| {
        for (n, (text, clear, named)) in [("Hello you", false, false), ("Hello you", false, true), ("Hello you", true, true), ("A text that is long enough to be pasted and not sent letter by letter.", false, false)].into_iter().enumerate() {
            let f = r.find(w, field);
            let _ = r.hands.write("", Some(&f), &Write { clear: true, enter: false }, &r.stop);
            if let Err(e) = r.hands.click(&f, &Click::default(), &r.stop) { println!("   {what}: {e:?}"); }
            std::thread::sleep(Duration::from_millis(150));
            let Some(at) = win::keyboard_in(hwnd(w)) else { bad.push(format!("{what}: nothing has the keyboard")); return true };
            unsafe { let _ = PostMessageW(Some(at), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(korean.0 as isize)); }
            std::thread::sleep(Duration::from_millis(400));
            let at = win::keyboard_in(hwnd(w)).unwrap();
            let ime = |what: usize, l: isize| win::ask(unsafe { ImmGetDefaultIMEWnd(at) }, 0x283, what, l);
            ime(6, 1); ime(2, 1); std::thread::sleep(Duration::from_millis(150));
            for k in ["n", "i", "h", "o"] { let _ = r.hands.keys(&Keys { keys: k.into(), times: 1, window: Some(w) }, &r.stop); }
            std::thread::sleep(Duration::from_millis(300));
            let half = shows();
            let f = r.find(w, field);
            let d = r.write(text, named.then_some(&f), clear);
            let at_once = (ime(5, 0), ime(1, 0));
            std::thread::sleep(Duration::from_millis(300));
            let now = shows();
            println!("   {what} {n}: half written {half:?}, then {now:?}; open {at_once:?}, a moment later {:?}", (ime(5, 0), ime(1, 0)));
            if half.as_deref().is_none_or(|h| h.trim().is_ascii()) { println!("   {what}: no Korean input method here, or it is not listened to"); return false; }
            let want = if clear { text.to_string() } else { format!("{}{text}", half.unwrap().trim_end()) };
            if now.as_deref().map(str::trim_end) != Some(&want) || !d.is_ok_and(|d| d.seen == Seen::Yes) || ime(5, 0) != Some(1) || ime(1, 0) != Some(1) { bad.push(format!("{what} {n}")); }
        }
        true
    };
    let own = Own::new("Half a word", WINDOW_EX_STYLE(0), (60, 40, 500, 300));
    let a = own.field("Name", "", 20);
    if !through("an old field", own.0, "Name", &|| Some(text(a))) { return; }
    let page = std::env::temp_dir().join("half a word.html");
    std::fs::write(&page, "<title>Half a page</title><p><label>Name <input id=a></label><p><label>Letter <textarea></textarea></label>").unwrap();
    for (what, line, title, field) in [("a page", format!("start msedge --new-window \"file:///{}\"", page.display().to_string().replace('\\', "/").replace(' ', "%20")), "Half a page", "Name"), ("Notepad", "start notepad".into(), "Notepad", "Text editor")] {
        let before: Vec<isize> = r.eyes.windows().into_iter().map(|w| w.id).collect();
        let _ = std::process::Command::new("cmd").arg("/c").raw_arg(&line).status();
        let Some(w) = Stop::new().until(Duration::from_secs(20), || r.eyes.windows().into_iter().find(|w| w.title.contains(title) && !before.contains(&w.id))) else { println!("   {what} did not come"); continue };
        std::thread::sleep(Duration::from_millis(1500));
        // It may be long in coming up, and answers nobody until then.
        let _ = Stop::new().until(Duration::from_secs(20), || r.find_in(w.id, field).ok());
        let shows = || r.find_in(w.id, field).ok().and_then(|f| f.control).and_then(|c| r.hands.whole_value(&c, &r.stop));
        through(what, w.id, field, &shows);
        let _ = unsafe { PostMessageW(Some(hwnd(w.id)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Of a date that changes in a page nothing is told. What was read before it changed is not true any longer, however quiet it is.
#[test]
fn what_was_set_is_what_is_read_afterwards() {
    let Some(r) = rig("read afterwards") else { return };
    let page = std::env::temp_dir().join("set and read.html");
    std::fs::write(&page, "<title>Set and read</title><p><label>Day <input type=date></label><p><label>Hour <input type=time></label><p><label>Name <input></label>").unwrap();
    let _ = std::process::Command::new("cmd").arg("/c").raw_arg(format!("start msedge --new-window \"file:///{}\"", page.display().to_string().replace('\\', "/").replace(' ', "%20"))).status();
    let Some(w) = Stop::new().until(Duration::from_secs(20), || r.eyes.windows().into_iter().find(|w| w.title.contains("Set and read"))) else { println!("   the page did not come"); return };
    let _ = Stop::new().until(Duration::from_secs(20), || r.find_in(w.id, "Day").ok());
    let mut bad = Vec::new();
    for n in 0..5 {
        for (name, value) in [("Day", format!("2026-12-1{n}")), ("Hour", format!("21:0{n}")), ("Name", format!("Bo {n}"))] {
            let f = r.find(w.id, name);
            let d = r.hands.set(&f, &value, &Set::default(), &r.stop);
            // As long as somebody takes to think of the next.
            std::thread::sleep(Duration::from_millis(400));
            // An hour has no text of its own there, only its parts.
            let same = |c: &Control| c.value.as_deref() == Some(value.as_str()) || c.value.is_none() && c.element.as_ref().is_some_and(|e| crate::tell::parts(e, &r.stop).iter().filter_map(|p| crate::tell::number(&p.e, &r.stop)).any(|v| v == n as f64));
            let known = r.hands.known().and_then(|s| s.controls.iter().find(|c| c.name == name).map(same));
            let found = r.find_in(w.id, name).ok().and_then(|f| f.control);
            println!("   {name}: {:?}, still known and right {known:?}, found again {:?}", d.as_ref().map(|d| (d.seen, &d.what)).map_err(|e| &e.why), found.as_ref().map(|c| &c.value));
            // And so is what it was before, which is what undoes it.
            if name == "Day" && n > 0 && !d.as_ref().is_ok_and(|d| matches!(&d.before, Some(Before::Control { value, .. }) if *value == format!("2026-12-1{}", n - 1))) { bad.push(format!("{name} {n} before: {:?}", d.as_ref().map(|d| d.before.is_some()).map_err(|e| &e.why))); }
            if !d.is_ok_and(|d| d.seen == Seen::Yes) || known == Some(false) || !found.is_some_and(|c| same(&c)) { bad.push(format!("{name} {n}")); }
        }
    }
    let _ = unsafe { PostMessageW(Some(hwnd(w.id)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    assert!(bad.is_empty(), "{bad:?}");
}
