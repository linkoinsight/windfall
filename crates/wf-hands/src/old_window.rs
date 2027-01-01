//! A window of our own with one of each of Windows' oldest controls, which writes down what its program is told. For the tests on a screen:
//! that a control shows something new is one thing, that its program has heard of it is another.
use crate::win::hwnd;
use crate::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::Kind;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{COLOR_BTNFACE, HBRUSH};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn hear(s: String) { HEARD.lock().unwrap().push(s); }
pub fn heard() -> Vec<String> { std::mem::take(&mut *HEARD.lock().unwrap()) }
fn text(h: HWND) -> String { let mut b = [0u16; 2000]; let n = unsafe { SendMessageW(h, WM_GETTEXT, Some(WPARAM(b.len())), Some(LPARAM(b.as_mut_ptr() as isize))) }.0; String::from_utf16_lossy(&b[..n as usize]) }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let from = HWND(l.0 as *mut _);
    match m {
        WM_COMMAND if l.0 == 0 => hear(format!("menu {}", w.0 & 0xFFFF)),
        WM_COMMAND => {
            let (id, what) = (w.0 & 0xFFFF, (w.0 >> 16) as u32);
            match (id, what) {
                (1..=3, EN_CHANGE) => hear(format!("text {id}={}", text(from))),
                (10, BN_CLICKED) => hear("button".into()),
                (11, BN_CLICKED) => { hear("question".into()); unsafe { MessageBoxW(Some(h), w!("Take all of it away?"), w!("Old question"), MB_YESNO) }; }
                (12..=14, BN_CLICKED) => hear(format!("tick {id}={}", unsafe { SendMessageW(from, BM_GETCHECK, None, None) }.0)),
                (20 | 21, CBN_SELCHANGE) => hear(format!("choice {id}={}", unsafe { SendMessageW(from, CB_GETCURSEL, None, None) }.0)),
                (21, CBN_EDITCHANGE) => hear(format!("typed {id}={}", text(from))),
                (22, LBN_SELCHANGE) => hear(format!("line {id}={}", unsafe { SendMessageW(from, LB_GETCURSEL, None, None) }.0)),
                _ => {}
            }
        }
        WM_HSCROLL if l.0 != 0 => hear(format!("slider {}={}", unsafe { GetDlgCtrlID(from) }, unsafe { SendMessageW(from, WM_USER, None, None) }.0)),
        WM_NOTIFY => { let n = unsafe { &*(l.0 as *const NMHDR) }; if n.idFrom == 40 && n.code == DTN_DATETIMECHANGE { let d = unsafe { &*(l.0 as *const NMDATETIMECHANGE) }; hear(format!("date {}-{}-{}", d.st.wYear, d.st.wMonth, d.st.wDay)); } }
        WM_CONTEXTMENU => hear("right".into()),
        // For the tests: another keyboard for this thread.
        WM_APP => return LRESULT(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::ActivateKeyboardLayout(windows::Win32::UI::Input::KeyboardAndMouse::HKL(l.0 as *mut _), Default::default()) }.is_ok() as isize),
        WM_CLOSE => { let _ = unsafe { DestroyWindow(h) }; return LRESULT(0); }
        WM_DESTROY => { unsafe { PostQuitMessage(0) }; return LRESULT(0); }
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
/// Its number. It has a thread of its own, as in a program of its own.
pub fn open() -> isize {
    let (tell, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = LoadLibraryW(w!("Msftedit.dll"));
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES | ICC_DATE_CLASSES | ICC_STANDARD_CLASSES });
        let here = HINSTANCE::from(GetModuleHandleW(None).unwrap());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: here, lpszClassName: w!("WfOldWindow"), hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let menu = CreateMenu().unwrap();
        let file = CreatePopupMenu().unwrap();
        let more = CreatePopupMenu().unwrap();
        for (id, t) in [(101, w!("&Open...\tCtrl+O")), (102, w!("&Export"))] { let _ = AppendMenuW(file, MF_STRING, id, t); }
        let _ = AppendMenuW(more, MF_STRING, 103, w!("As &picture"));
        let _ = AppendMenuW(file, MF_POPUP, more.0 as usize, w!("&Send"));
        let _ = AppendMenuW(file, MF_STRING | MF_GRAYED, 104, w!("Print"));
        let _ = AppendMenuW(menu, MF_POPUP, file.0 as usize, w!("&File"));
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WfOldWindow"), w!("Old window"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 40, 760, 640, None, Some(menu), Some(here), None).unwrap();
        let add = |class: PCWSTR, t: &str, style: u32, id: i32, x: i32, y: i32, wide: i32, high: i32| CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(t), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style), x, y, wide, high, Some(h), Some(HMENU(id as usize as *mut _)), Some(here), None).unwrap_or_default();
        let label = |t: &str, y: i32| { add(w!("STATIC"), t, 0, -1, 10, y, 110, 20); };
        label("Name:", 10); add(w!("EDIT"), "", WS_BORDER.0 | ES_AUTOHSCROLL as u32, 1, 130, 8, 200, 22);
        label("Lines:", 40); add(w!("EDIT"), "one", WS_BORDER.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32, 2, 130, 38, 200, 60);
        label("Letter:", 110); let rich = add(w!("RICHEDIT50W"), "", WS_BORDER.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32, 3, 130, 108, 200, 60);
        SendMessageW(rich, WM_USER + 69, None, Some(LPARAM(1)));
        label("Short:", 180); let short = add(w!("EDIT"), "", WS_BORDER.0 | ES_AUTOHSCROLL as u32, 4, 130, 178, 200, 22);
        SendMessageW(short, EM_LIMITTEXT, Some(WPARAM(5)), None);
        add(w!("BUTTON"), "Press me", BS_PUSHBUTTON as u32, 10, 360, 8, 120, 26);
        add(w!("BUTTON"), "Ask me", BS_PUSHBUTTON as u32, 11, 360, 40, 120, 26);
        add(w!("BUTTON"), "Remember", BS_AUTOCHECKBOX as u32, 12, 360, 72, 120, 22);
        add(w!("BUTTON"), "Left side", (BS_AUTORADIOBUTTON) as u32 | WS_GROUP.0, 13, 360, 100, 120, 22);
        add(w!("BUTTON"), "Right side", BS_AUTORADIOBUTTON as u32, 14, 360, 124, 120, 22);
        label("Colour:", 210); let c = add(w!("COMBOBOX"), "", (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL.0, 20, 130, 208, 200, 200);
        label("Font:", 240); let f = add(w!("COMBOBOX"), "", (CBS_DROPDOWN | CBS_HASSTRINGS) as u32 | WS_VSCROLL.0, 21, 130, 238, 200, 200);
        for (h, all) in [(c, ["Red", "Green", "Blue"]), (f, ["Arial", "Arial Black", "Verdana"])] { for t in all { SendMessageW(h, CB_ADDSTRING, None, Some(LPARAM(HSTRING::from(t).as_ptr() as isize))); } }
        label("Rows:", 270); let l = add(w!("LISTBOX"), "", WS_BORDER.0 | WS_VSCROLL.0 | LBS_NOTIFY as u32, 22, 130, 268, 200, 90);
        for n in 1..=300 { SendMessageW(l, LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(format!("Row {n}")).as_ptr() as isize))); }
        for (id, y, turned) in [(30, 370, 0), (31, 410, TBS_REVERSED)] { label(if turned == 0 { "Loudness:" } else { "Speed:" }, y); let t = add(w!("msctls_trackbar32"), "", turned, id, 130, y - 4, 200, 30); SendMessageW(t, TBM_SETRANGE, Some(WPARAM(1)), Some(LPARAM(50 << 16))); SendMessageW(t, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(20))); }
        label("Day:", 450); add(w!("SysDateTimePick32"), "", 0, 40, 130, 446, 200, 24);
        let _ = tell.send(h.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { if !IsDialogMessageW(h, &m).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }
    });
    let h = hear.recv_timeout(Duration::from_secs(10)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    h
}

/// Everything there is to do with the oldest controls: how long it took, what was seen, and what their program heard.
#[test]
fn the_oldest_controls() {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let eyes = wf_eyes::Eyes::open(Default::default());
    let guard = Guard::start(&format!("old-{}", std::process::id()), Shortcuts::default(), Box::new(|_| {}));
    let hands = Hands::new(eyes.clone(), guard.clone());
    let id = open();
    let stop = Stop::new();
    let look = |kind: Option<Kind>| Look { window: Some(id), patience: Duration::from_millis(2500), kind, ..Look::default() };
    let find = |name: &str| hands.find(&Target::Name(name.into()), &look(None), &stop);
    let mut bad = Vec::new();
    let mut check = |what: &str, t: Instant, r: Result<Done, Trouble>, want: Seen, hears: &str| {
        let took = t.elapsed().as_secs_f64() * 1000.0;
        std::thread::sleep(Duration::from_millis(120));
        let h = heard();
        let (seen, said) = match &r { Ok(d) => (Some(d.seen), d.what.clone()), Err(t) => (None, format!("ERROR {:?} {}", t.kind, t.why)) };
        // That nothing was seen of a dead button may be all that can be said when the computer is busy. That something was, never.
        let ok = (seen == Some(want) || want == Seen::Nothing && seen == Some(Seen::Unknown)) && (hears.is_empty() || h.iter().any(|x| x == hears));
        println!("{} {took:>7.1} ms {what}: {seen:?} {said}\n        heard {:?}", if ok { "  " } else { "!!" }, h.iter().rev().take(4).collect::<Vec<_>>());
        if !ok { bad.push(what.to_string()); }
        r.ok()
    };
    let _ = hands.bring_forward(id, &stop);
    if std::env::var_os("WF_READ").is_some() { println!("{}", eyes.scene(id, Duration::from_secs(5), &stop).map(|s| s.told(6000)).unwrap_or_default()); }
    if std::env::var_os("WF_READ").is_some() { let r = crate::win::children(hwnd(id)).into_iter().find(|h| crate::win::class(*h) == "SysDateTimePick32").map(crate::win::outer).unwrap(); println!("the day is at {r:?}: {:?}", eyes.at(r.x + 20, r.y + 10).map(|c| (c.kind, c.name.clone(), c.value.clone(), c.class.clone(), c.can, tell::native(c.element.as_ref().unwrap()).is_some(), tell::parts(c.element.as_ref().unwrap(), &stop).len()))); }
    let long = "Dear Bo,\nit was good to see you, with åäö \"and\" signs: 100 % & more of it than forty letters.";
    let click = |n: &str, once: bool| find(n).and_then(|f| hands.click(&f, &Click { once, ..Default::default() }, &stop));
    let set = |n: &str, v: &str| find(n).and_then(|f| hands.set(&f, v, &Set::default(), &stop));
    let write = |n: &str, v: &str| find(n).and_then(|f| hands.write(v, Some(&f), &Write::default(), &stop));

    let t = Instant::now(); let r = write("Name", "Åsa 🙂"); check("write Name", t, r, Seen::Yes, "text 1=Åsa 🙂");
    let t = Instant::now(); let r = write("Name", " Öberg"); check("write more", t, r, Seen::Yes, "text 1=Åsa 🙂 Öberg");
    let t = Instant::now(); let r = set("Name", "Bo"); let d = check("set Name", t, r, Seen::Yes, "text 1=Bo");
    if let Some(b) = d.and_then(|d| d.before) { let t = Instant::now(); let r = hands.put_back(&b, &stop); check("put Name back", t, r, Seen::Yes, "text 1=Åsa 🙂 Öberg"); }
    let t = Instant::now(); let r = write("Lines", "\ntwo\nthree"); check("write Lines", t, r, Seen::Yes, "text 2=one\r\ntwo\r\nthree");
    let t = Instant::now(); let r = write("Letter", "Short one"); check("write Letter", t, r, Seen::Yes, "");
    let t = Instant::now(); let r = set("Letter", long); check("set Letter", t, r, Seen::Yes, "");
    let t = Instant::now(); let r = write("Short", "abcdefgh"); check("write past the limit", t, r, Seen::Nothing, "");
    let t = Instant::now(); let r = click("Press me", false); check("Press me (nothing shows)", t, r, Seen::Nothing, "button");
    let t = Instant::now(); let r = click("Press me", true); let d = check("Press me, once", t, r, Seen::Nothing, "button"); let _ = d;
    let t = Instant::now(); let r = click("Ask me", true); check("Ask me", t, r, Seen::Yes, "question");
    let t = Instant::now(); let r = click("Yes", true); check("Yes", t, r, Seen::Yes, "");
    let t = Instant::now(); let r = set("Remember", "on"); check("set Remember", t, r, Seen::Yes, "tick 12=1");
    let t = Instant::now(); let r = click("Remember", false); check("click Remember", t, r, Seen::Yes, "tick 12=0");
    let t = Instant::now(); let r = set("Left side", "Right side"); check("the other radio", t, r, Seen::Yes, "tick 14=1");
    let t = Instant::now(); let r = set("Colour", "Green"); let d = check("set Colour", t, r, Seen::Yes, "choice 20=1");
    let t = Instant::now(); let r = set("Colour", "Blue"); let d2 = check("set Colour again", t, r, Seen::Yes, "choice 20=2"); let _ = d;
    if let Some(b) = d2.and_then(|d| d.before) { let t = Instant::now(); let r = hands.put_back(&b, &stop); check("put Colour back", t, r, Seen::Yes, "choice 20=1"); }
    let t = Instant::now(); let r = set("Font", "Verdana"); check("set Font", t, r, Seen::Yes, "choice 21=2");
    let t = Instant::now(); let r = set("Font", "Courier"); check("a Font not in the list", t, r, Seen::Yes, "typed 21=Courier");
    let t = Instant::now(); let r = set("Rows", "Row 250"); check("set Rows", t, r, Seen::Yes, "line 22=249");
    let t = Instant::now(); let r = click("Row 12", false); check("click a far row", t, r, Seen::Yes, "line 22=11");
    let t = Instant::now(); let r = set("Loudness", "35"); check("set Loudness", t, r, Seen::Yes, "slider 30=35");
    let t = Instant::now(); let r = set("Speed", "35"); check("set Speed, which is turned", t, r, Seen::Yes, "slider 31=15");
    let t = Instant::now(); let r = set("Day", "2026-12-24"); check("set Day", t, r, Seen::Yes, "date 2026-12-24");
    let t = Instant::now(); let r = click("File > Export", true); check("File > Export", t, r, Seen::Nothing, "menu 102");
    let t = Instant::now(); let r = click("File > Send > As picture", true); check("File > Send > As picture", t, r, Seen::Nothing, "menu 103");
    let t = Instant::now(); let r = hands.keys(&Keys { keys: "alt+f".into(), ..Default::default() }, &stop); check("alt+f", t, r, Seen::Yes, "");
    let t = Instant::now(); let r = click("Export", true); check("Export in the open menu", t, r, Seen::Yes, "menu 102");
    for name in ["File > Print", "File > Nothing"] { let r = click(name, true); println!("   {name}: {:?}", r.map(|d| d.what).map_err(|t| (t.kind, t.why))); }
    let t = Instant::now(); let r = hands.close(id, &stop); check("close", t, r, Seen::Yes, "");
    let _ = hwnd(id);
    assert!(bad.is_empty(), "not as they should be: {bad:?}");
}

/// Text and shortcuts through the keys of keyboards that have them in other places, and a mouse with its buttons turned round.
#[test]
fn other_keyboards_and_a_turned_mouse() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let eyes = wf_eyes::Eyes::open(Default::default());
    let guard = Guard::start("test-keyboards", Shortcuts::default(), Box::new(|_| {}));
    let hands = Hands::new(eyes, guard.clone());
    let id = open();
    let stop = Stop::new();
    let look = Look { window: Some(id), patience: Duration::from_secs(5), ..Look::default() };
    let find = |n: &str| hands.find(&Target::Name(n.into()), &look, &stop).unwrap();
    let _ = hands.bring_forward(id, &stop);
    let f = find("Lines");
    let edit = f.control.as_ref().and_then(|c| c.element.as_ref()).and_then(tell::native).unwrap();
    let line = "azwqym AZWQYM 1234567890 ^~`´¨'\" ê ñ ß € @ {[]}\\ åäö ÅÄÖ é;:,.-_?!/%&()=+*#<>|";
    let mut bad = Vec::new();
    for (name, code) in [("English", w!("00000409")), ("English international", w!("00020409")), ("Swedish", w!("0000041D")), ("German", w!("00000407")), ("French", w!("0000040C")), ("Russian", w!("00000419")), ("Greek", w!("00000408"))] {
        let l = unsafe { LoadKeyboardLayoutW(code, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) }.unwrap();
        hands.focus(&f, f.control.as_ref(), &stop).unwrap();
        let took = unsafe { SendMessageW(hwnd(id), WM_APP, None, Some(LPARAM(l.0 as isize))) }.0;
        unsafe { SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w!("").0 as isize))) };
        let same = input::layout() == l;
        let t = Instant::now();
        let w = input::Real::take(&guard, &stop).and_then(|a| a.write(line, &keys::parse("enter").unwrap()[0], input::Pace { at_once: 1, breath_ms: 6, signs: false }));
        let took_ms = t.elapsed().as_millis();
        // Whatever is still on its way would be read with the next keyboard.
        let _ = stop.until(Duration::from_secs(5), || (text(edit) == line).then_some(()));
        let there = text(edit);
        // On some of these keyboards the sign lies on another key, and the shortcut is the letter all the same.
        let marked = hands.keys(&Keys { keys: "ctrl+z".into(), ..Default::default() }, &stop).is_ok() && stop.until(Duration::from_secs(2), || (text(edit) != line).then_some(())).is_some();
        let ok = there == line && w.is_ok() && marked;
        println!("{} {name}: taken {took} {same}, {took_ms} ms, ctrl+z heard {marked}, {there}", if ok { "  " } else { "!!" });
        if !ok { bad.push(name); }
        if unsafe { GetKeyboardLayout(0) } != l { let _ = unsafe { UnloadKeyboardLayout(l) }; }
    }
    heard();
    let real = |b: Button| hands.click(&find("Press me"), &Click { button: b, real: true, once: true, ..Default::default() }, &stop);
    let was = unsafe { SwapMouseButton(true) }.as_bool();
    let one = (real(Button::Left).is_ok(), { std::thread::sleep(Duration::from_millis(100)); heard() });
    let two = (real(Button::Right).is_ok(), { std::thread::sleep(Duration::from_millis(100)); heard() });
    let _ = unsafe { SwapMouseButton(was) };
    println!("turned round: left {one:?}, right {two:?}");
    let _ = hands.close(id, &stop);
    assert!(bad.is_empty(), "not as they should be: {bad:?}");
    assert!(one.1.iter().any(|h| h == "button") && two.1 == ["right"], "the buttons of the mouse");
}

/// A window that is not to be looked into is not acted in either, also when it was found before it became so, or by somebody else.
#[test]
fn a_private_window_is_left_alone() {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let stop = Stop::new();
    let open_eyes = wf_eyes::Eyes::open(Default::default());
    let guard = Guard::start("test-private", Shortcuts::default(), Box::new(|_| {}));
    let id = open();
    let look = Look { window: Some(id), patience: Duration::from_secs(5), ..Look::default() };
    let see = Hands::new(open_eyes.clone(), guard.clone());
    let found = ["Press me", "Name", "Remember", "Loudness"].map(|n| see.find(&Target::Name(n.into()), &look, &stop).unwrap());
    // The same window, for one who has been told that it is private.
    let hands = Hands::new(wf_eyes::Eyes::open(wf_eyes::Private { titles: vec!["old window".into()], ..Default::default() }), guard);
    heard();
    let mut done = Vec::new();
    for f in &found { for f in [f.clone(), found_of(f.control.clone().unwrap())] {
        done.extend([hands.click(&f, &Click::default(), &stop), hands.click(&f, &Click { real: true, ..Default::default() }, &stop), hands.write("x", Some(&f), &Write::default(), &stop), hands.set(&f, "on", &Set::default(), &stop), hands.hover(&f, &stop), hands.scroll(Some(&f), Way::Down, 1.0, &stop), hands.drag(&f, &f, &stop)]);
    } }
    done.extend([hands.close(id, &stop), hands.place(id, Place::Left, &stop), hands.bring_forward(id, &stop), hands.keys(&Keys { keys: "a".into(), window: Some(id), ..Default::default() }, &stop)]);
    let through: Vec<String> = done.iter().filter_map(|r| r.as_ref().ok()).map(|d| d.what.clone()).collect();
    let told: Vec<&str> = done.iter().filter_map(|r| r.as_ref().err()).map(|t| t.why.as_str()).collect();
    println!("{} refused, for one: {}", told.len(), told.first().unwrap_or(&""));
    let heard = heard();
    let _ = see.close(id, &stop);
    assert!(through.is_empty() && heard.is_empty(), "done all the same: {through:?}, heard {heard:?}");
    assert!(!told.iter().any(|t| t.contains("Old window")), "its title is told");
}

/// The same button that does nothing, again and again, from everywhere: it may never be said that something came of it.
#[test]
fn a_dead_button_is_never_praised() {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let eyes = wf_eyes::Eyes::open(Default::default());
    let guard = Guard::start("test-dead-button", Shortcuts::default(), Box::new(|_| {}));
    let hands = Hands::new(eyes, guard);
    let id = open();
    let stop = Stop::new();
    let look = Look { window: Some(id), patience: Duration::from_secs(5), ..Look::default() };
    let find = |n: &str| hands.find(&Target::Name(n.into()), &look, &stop).unwrap();
    let _ = hands.bring_forward(id, &stop);
    let mut wrong = Vec::new();
    for n in 0..16 {
        let from = ["Name", "Letter", "Colour", "Press me", "Remember", "Short", "Rows", "Loudness"][n % 8];
        if n % 8 != 3 { let f = find(from); hands.focus(&f, f.control.as_ref(), &stop).unwrap(); }
        if n % 8 == 5 { let _ = hands.write("abcdefgh", Some(&find("Short")), &Write::default(), &stop); }
        heard();
        let (f, t) = (find(if n < 12 { "Press me" } else { "File > Export" }), Instant::now());
        let d = hands.click(&f, &Click { once: n % 2 == 0, ..Default::default() }, &stop).unwrap();
        println!("{} {:>6.0} ms from {from}: {:?} {} ; heard {:?}", if d.seen == Seen::Yes { "!!" } else { "  " }, t.elapsed().as_secs_f64() * 1e3, d.seen, d.what, heard());
        if d.seen == Seen::Yes { wrong.push(from); }
    }
    let _ = hands.close(id, &stop);
    assert!(wrong.is_empty(), "praised after {wrong:?}");
}
/// A program that is still opening empties its field again after it has been written into, as Notepad has done with a new page.
#[test]
fn what_a_program_throws_away_is_written_again() {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let eyes = wf_eyes::Eyes::open(Default::default());
    let guard = Guard::start(&format!("young-{}", std::process::id()), Shortcuts::default(), Box::new(|_| {}));
    let hands = Hands::new(eyes, guard);
    let id = open();
    let stop = Stop::new();
    let _ = hands.bring_forward(id, &stop);
    let field = |name: &str| hands.find(&Target::Name(name.into()), &Look { window: Some(id), patience: Duration::from_millis(2500), ..Look::default() }, &stop).unwrap();
    let holds = |n: i32| text(unsafe { GetDlgItem(Some(hwnd(id)), n) }.unwrap());
    let empties = |n: i32, after: u64, times: u32| { let h = unsafe { GetDlgItem(Some(hwnd(id)), n) }.unwrap().0 as isize; std::thread::spawn(move || for _ in 0..times { std::thread::sleep(Duration::from_millis(after)); unsafe { SendMessageW(HWND(h as *mut _), WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize))) }; }) };
    let write = |name: &str, t: &str| { let f = field(name); let _ = hands.keys(&Keys { keys: "f5".into(), times: 1, window: Some(id) }, &stop); hands.write(t, Some(&f), &Write { clear: true, ..Default::default() }, &stop).unwrap() };
    let _ = field("Name");
    let poem = "The sea keeps no letters,\nit reads them once";
    for (name, n) in [("Name", 1), ("Lines", 2), ("Letter", 3)] {
        let t = if name == "Name" { "Åsa Holm" } else { poem };
        // It stands: told in no more time than was given, and nothing is said.
        assert_eq!(write(name, t).seen, Seen::Yes);
        let from = Instant::now();
        assert!(hands.still_stands(Duration::from_millis(200), &stop).is_none(), "{name}");
        println!("{name}: it stands, {:.0} ms", from.elapsed().as_secs_f64() * 1000.0);
        // Thrown away once.
        write(name, t);
        let gone = empties(n, 100, 1);
        let from = Instant::now();
        let d = hands.still_stands(Duration::from_millis(350), &stop).unwrap_or_else(|| panic!("{name}: not seen to be gone, holds {:?}", holds(n)));
        gone.join().unwrap();
        println!("{name}: {:?} {:.0} ms {}", d.seen, from.elapsed().as_secs_f64() * 1000.0, d.what);
        assert!(d.seen == Seen::Yes && holds(n).replace("\r\n", "\n").replace('\r', "\n") == t, "{name}: {:?}", holds(n));
        assert!(hands.still_stands(Duration::from_millis(100), &stop).is_none(), "only once");
    }
    // Emptied by the assistant itself afterwards: not ours to bring back.
    write("Name", "Bo");
    let _ = hands.set(&field("Name"), "", &Set::default(), &stop);
    assert!(hands.still_stands(Duration::from_millis(60), &stop).is_none() && holds(1).is_empty(), "{:?}", holds(1));
    let _ = hands.close(id, &stop);
}
