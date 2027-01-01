//! What only a real screen can tell: that presses land where they should and nowhere else, that the keyboard comes and goes back, that pictures of the screen leave us out, and what it costs.
//! Moves the mouse and types, so it does nothing without WINDFALL_SCREEN_TESTS=1, and touches only windows it opened itself. One after another: `--test-threads=1`.
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wf_base::shape::Rect;
use wf_ui::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, w};

#[allow(dead_code)]
mod made { use wf_ui::*; include!("../examples/made/up.rs"); }
#[allow(dead_code)]
#[path = "../examples/screen/mod.rs"]
mod screen;
use made::{b, labels, t};
use screen::*;

/// One of us on the screen, a calm ground behind it, and all it has said.
struct Try { ui: Ui, paper: Paper, said: Arc<Mutex<Vec<Did>>> }
impl Try {
    /// None where nothing may be shown.
    fn new(l: Looks) -> Option<Try> {
        std::env::var_os("WINDFALL_SCREEN_TESTS")?;
        unsafe { let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let said: Arc<Mutex<Vec<Did>>> = Default::default();
        let to = said.clone();
        move_to(5, 700);
        let ui = Ui::start(Looks { labels: labels(), language: t("en-US"), ..l }, Box::new(move |d| to.lock().unwrap().push(d)));
        let paper = Paper::new(theme().0);
        until(3.0, || ui.own_windows().len() >= 3);
        wait(0.3);
        Some(Try { ui, paper, said })
    }
    fn plain() -> Option<Try> { Try::new(Looks::default()) }
    fn all(&self) -> Vec<Did> { self.said.lock().unwrap().clone() }
    fn hears(&self, d: Did) { assert!(until(2.0, || self.all().contains(&d)), "{d:?} was not told, but {:?}", self.all()); }
    fn forget(&self) { self.said.lock().unwrap().clear(); }
    /// The window under the hand of the leaf.
    fn touch(&self) -> HWND { HWND(self.ui.own_windows()[2] as _) }
    /// The window with the settings: the only one that can be large.
    fn window(&self) -> Option<HWND> { self.ui.own_windows().into_iter().map(|h| HWND(h as _)).find(|h| unsafe { IsWindowVisible(*h).as_bool() && GetWindowLongW(*h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 }) }
    /// Found as a screen reader finds it: by its name, in any of our windows.
    fn part(&self, name: &str) -> Option<IUIAutomationElement> {
        let a: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let is = unsafe { a.CreatePropertyCondition(UIA_NamePropertyId, &BSTR::from(name).into()) }.unwrap();
        self.ui.own_windows().into_iter().rev().map(|h| HWND(h as _)).filter(|h| unsafe { IsWindowVisible(*h).as_bool() }).find_map(|h| unsafe {
            let all = a.ElementFromHandle(h).ok()?.FindAll(TreeScope_Descendants, &is).ok()?;
            let all: Vec<IUIAutomationElement> = (0..all.Length().ok()?).filter_map(|i| all.GetElement(i).ok()).collect();
            // What can be used goes before the words beside it.
            all.iter().find(|e| e.CurrentControlType().is_ok_and(|t| t != UIA_TextControlTypeId)).or(all.first()).cloned()
        })
    }
    fn find(&self, name: &str) -> IUIAutomationElement { let mut got = None; until(2.0, || { got = self.part(name); got.is_some() }); got.unwrap_or_else(|| panic!("there is no “{name}”, but {:?}", self.names())) }
    /// Everything a screen reader finds.
    fn names(&self) -> Vec<String> {
        let a: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let mut out = Vec::new();
        for h in self.ui.own_windows() { let h = HWND(h as _); unsafe { if IsWindowVisible(h).as_bool() && let Ok(all) = a.ElementFromHandle(h).and_then(|e| e.FindAll(TreeScope_Subtree, &a.CreateTrueCondition()?)) { for i in 0..all.Length().unwrap_or(0) { if let Ok(e) = all.GetElement(i) { out.push(format!("{:?} {:?}", e.CurrentLocalizedControlType().unwrap_or_default(), e.CurrentName().unwrap_or_default())); } } } } }
        out
    }
    fn middle(&self, name: &str) -> (i32, i32) { let r = unsafe { self.find(name).CurrentBoundingRectangle() }.unwrap(); ((r.left + r.right) / 2, (r.top + r.bottom) / 2) }
    fn press(&self, name: &str) { let (x, y) = self.middle(name); click(x, y); }
}
impl Drop for Try { fn drop(&mut self) { self.ui.end(); } }

fn wait(s: f32) { std::thread::sleep(Duration::from_secs_f32(s)); }
fn until(most: f32, mut ok: impl FnMut() -> bool) -> bool { let t = Instant::now(); while t.elapsed().as_secs_f32() < most { if ok() { return true; } wait(0.02); } ok() }
fn send(i: &[INPUT]) { unsafe { SendInput(i, size_of::<INPUT>() as i32) }; }
fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT { INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data as u32, ..Default::default() } } } }
fn move_to(x: i32, y: i32) { let _ = unsafe { SetCursorPos(x, y) }; send(&[mouse(MOUSEEVENTF_MOVE, 0)]); wait(0.05); }
fn click(x: i32, y: i32) { move_to(x, y); send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)]); wait(0.04); send(&[mouse(MOUSEEVENTF_LEFTUP, 0)]); wait(0.05); }
fn key(k: VIRTUAL_KEY, up: bool) -> INPUT { INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } } }
fn keys(all: &[VIRTUAL_KEY]) { let mut v: Vec<INPUT> = all.iter().map(|k| key(*k, false)).collect(); v.extend(all.iter().rev().map(|k| key(*k, true))); send(&v); wait(0.06); }
fn typed(text: &str) { for c in text.encode_utf16() { let k = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: c, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, ..Default::default() } } }; send(&[k(false), k(true)]); } wait(0.1); }
fn reached() -> u32 { REACHED.load(Ordering::SeqCst) }
fn front() -> HWND { unsafe { GetForegroundWindow() } }
fn who(h: HWND) -> (String, String) { let (mut a, mut b) = ([0u16; 80], [0u16; 80]); let (n, m) = unsafe { (GetClassNameW(h, &mut a), GetWindowTextW(h, &mut b)) }; (String::from_utf16_lossy(&a[..n.max(0) as usize]), String::from_utf16_lossy(&b[..m.max(0) as usize])) }
fn rect(h: HWND) -> Rect { let mut r = RECT::default(); let _ = unsafe { GetWindowRect(h, &mut r) }; Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) }
/// Processor time of all of this program, in seconds.
fn cpu() -> f64 { use windows::Win32::System::Threading::*; let mut f = [FILETIME::default(); 4]; let [a, b, c, d] = &mut f; let _ = unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) }; [f[2], f[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum() }

#[test]
fn a_press_on_a_question_goes_nowhere_else() {
    let Some(s) = Try::plain() else { return };
    let was = reached();
    s.ui.show(Face::Question(made::mild()));
    let (x, y) = s.middle("Delete them");
    // Dead at first: the press is not an answer, and nobody else gets it either.
    s.ui.show(Face::Question(Question { title: t("Delete 4 files?"), ..made::mild() }));
    wait(0.12);
    click(x, y);
    wait(0.2);
    assert!(s.all().is_empty(), "{:?}", s.all());
    wait(0.7);
    // Whoever hears of the mouse first is told whose it is.
    assert!(s.ui.press(x, y, true) && s.ui.press(x, y, false));
    s.hears(Did::Yes(t("mild-yes")));
    assert!(!s.ui.press(5, 500, true) && !s.ui.press(5, 500, false));
    s.forget();
    s.ui.show(Face::Question(made::serious()));
    wait(1.0);
    s.press("Cancel");
    s.hears(Did::No(t("serious-no")));
    assert_eq!(reached(), was);
}
#[test]
fn an_answer_comes_back_after_a_question() {
    let Some(s) = Try::plain() else { return };
    s.ui.show(Face::Card(Card { title: t("What is on this week?"), text: t(made::WEEK), ..Default::default() }));
    wait(0.4);
    let was = rect(s.touch());
    s.ui.show(Face::Question(made::exact()));
    wait(1.0);
    assert!(s.part("Run it").is_some() && s.part("What is on this week?").is_none());
    s.press("Run it");
    s.hears(Did::Yes(t("exact-yes")));
    wait(0.4);
    assert_eq!(rect(s.touch()), was);
    s.find("What is on this week?");
}
#[test]
fn it_makes_way_for_our_own_presses() {
    let Some(s) = Try::plain() else { return };
    s.ui.show(Face::Line { sign: Sign::Paused, text: t("Stopped"), button: None, seconds: f32::INFINITY });
    wait(0.4);
    let (at, was) = (rect(s.touch()), reached());
    let (x, y) = at.middle();
    let began = Instant::now();
    assert!(s.ui.make_way(Rect::new(x - 2, y - 2, 4, 4)));
    println!("made way after {:?}", began.elapsed());
    click(x, y);
    assert_eq!(reached(), was + 1, "the press did not get through");
    assert!(until(3.0, || unsafe { IsWindowVisible(s.touch()).as_bool() }), "it did not come back");
    // Somewhere else there is nothing to make way for, and a question stays where it is.
    assert!(s.ui.make_way(Rect::new(5, 500, 4, 4)));
    s.ui.show(Face::Question(made::mild()));
    wait(0.5);
    let (x, y) = rect(s.touch()).middle();
    assert!(!s.ui.make_way(Rect::new(x, y, 4, 4)));
}
#[test]
fn it_never_takes_the_keyboard_and_gives_back_what_it_was_lent() {
    let Some(s) = Try::plain() else { return };
    assert_eq!(front(), s.paper.hwnd());
    for (name, f) in made::faces() { s.ui.show(f); wait(0.06); assert_eq!(front(), s.paper.hwnd(), "{name} took the keyboard"); for q in ["mild-yes", "serious-yes", "exact-yes"] { s.ui.withdraw(q); } }
    s.ui.show(Face::Rest);
    s.forget();
    s.ui.write_line("What should be done?", vec![t("open paint")]);
    assert!(until(1.0, || front() == s.touch()), "the line did not get the keyboard");
    typed("turn on the lamp å 你");
    keys(&[VK_RETURN]);
    s.hears(Did::Wrote(t("turn on the lamp å 你")));
    assert!(until(1.0, || front() == s.paper.hwnd()), "the keyboard was not given back");
    // The one before it, with the arrow; and Escape writes nothing.
    s.ui.write_line("What should be done?", vec![t("open paint")]);
    assert!(until(1.0, || front() == s.touch()));
    keys(&[VK_UP]);
    s.find("What should be done?");
    keys(&[VK_RETURN]);
    s.hears(Did::Wrote(t("open paint")));
    s.ui.write_line("What should be done?", vec![]);
    assert!(until(1.0, || front() == s.touch()));
    typed("no");
    keys(&[VK_ESCAPE]);
    s.hears(Did::LineClosed);
    assert!(until(1.0, || front() == s.paper.hwnd()));
}
#[test]
fn a_reply_that_was_begun_waits_under_a_question() {
    let Some(s) = Try::plain() else { return };
    s.ui.show(Face::Card(Card { title: t("Capital of Peru"), text: t("Lima."), reply: Some(t("Reply")), seconds: 60.0, ..Default::default() }));
    s.press("Reply");
    assert!(until(1.0, || front() == s.touch()), "the reply did not get the keyboard");
    typed("half a ");
    s.ui.show(Face::Question(made::mild()));
    wait(0.9);
    // There is nothing to write in, so this goes nowhere, and Enter is no answer.
    typed("xyz");
    keys(&[VK_RETURN]);
    assert!(s.all().is_empty(), "{:?}", s.all());
    // The question is answered in writing, and what was begun is not taken for the answer.
    s.ui.write_line("Say yes or no", vec![]);
    wait(0.3);
    typed("no");
    keys(&[VK_RETURN]);
    s.hears(Did::Wrote(t("no")));
    s.ui.withdraw("mild-yes");
    wait(0.4);
    s.press("Reply");
    assert!(until(1.0, || front() == s.touch()));
    typed("thought");
    keys(&[VK_RETURN]);
    s.hears(Did::Wrote(t("half a thought")));
    assert!(until(1.0, || front() == s.paper.hwnd()), "the keyboard was not given back");
}
#[test]
fn a_long_answer_is_read_to_its_end_with_the_wheel() {
    let Some(s) = Try::plain() else { return };
    let text = (0..60).map(|i| format!("- Line number {i}")).collect::<Vec<_>>().join("\n");
    s.ui.show(Face::Card(Card { title: t("A long one"), text, ..Default::default() }));
    wait(0.5);
    let at = rect(s.touch());
    assert!(at.h < 640, "{at:?}");
    let last = || s.part("Line number 59").is_some_and(|e| unsafe { e.CurrentIsOffscreen().is_ok_and(|o| !o.as_bool()) });
    assert!(!last(), "it is seen before anybody scrolled");
    let (x, y) = at.middle();
    move_to(x, y);
    for _ in 0..40 { send(&[mouse(MOUSEEVENTF_WHEEL, -120)]); wait(0.02); }
    assert!(until(2.0, last), "the end is not reached: {:?}", s.names());
    assert_eq!(front(), s.paper.hwnd());
}
#[test]
fn it_is_dragged_and_stays_inside_of_the_screen() {
    let Some(s) = Try::new(Looks { keep_leaf: true, ..Default::default() }) else { return };
    wait(0.4);
    let (x, y) = rect(s.touch()).middle();
    click(x, y);
    s.hears(Did::Leaf);
    s.forget();
    move_to(x, y);
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)]);
    for i in 1..=12 { move_to(x + i * 80, y + i * 60); }
    send(&[mouse(MOUSEEVENTF_LEFTUP, 0)]);
    assert!(until(1.0, || s.all().iter().any(|d| matches!(d, Did::Moved(..)))), "{:?}", s.all());
    assert!(!s.all().contains(&Did::Leaf), "a drag is not a press");
    wait(0.3);
    let mut r = RECT::default();
    let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as _), Default::default()) };
    let at = rect(s.touch());
    assert!(at.x >= r.left && at.y >= r.top && at.right() <= r.right && at.bottom() <= r.bottom, "{at:?} in {r:?}");
    s.ui.show(Face::Card(Card { title: t("How much did we spend in autumn?"), text: t(made::SPENT), ..Default::default() }));
    wait(0.5);
    let at = rect(s.touch());
    assert!(at.h > 200 && at.x >= r.left && at.y >= r.top && at.right() <= r.right && at.bottom() <= r.bottom, "{at:?} in {r:?}");
}
#[test]
fn pictures_of_the_screen_leave_it_out() {
    let Some(s) = Try::plain() else { return };
    let (x, y) = (size().0 / 2, 29);
    let was = pixel(x + 100, y);
    let show = || { s.ui.show(Face::Card(Card { title: t("What is on this week?"), text: t(made::WEEK), ..Default::default() })); wait(0.6); };
    show();
    assert_eq!(pixel(x + 100, y), was, "it was in the picture");
    s.ui.looks(Looks { in_captures: true, labels: labels(), ..Default::default() });
    wait(0.4);
    assert_ne!(pixel(x + 100, y), was, "it was not in the picture, though it was asked for");
}
#[test]
fn everything_in_the_window_can_be_used() {
    let Some(s) = Try::plain() else { return };
    s.ui.window(made::panes(), "general");
    assert!(until(4.0, || s.window().is_some_and(|w| front() == w)), "the window did not come to the front, but {:?}", who(front()));
    wait(0.4);
    // By a screen reader.
    let toggle: IUIAutomationTogglePattern = unsafe { s.find("Read answers aloud").GetCurrentPatternAs(UIA_TogglePatternId) }.unwrap();
    assert_eq!(unsafe { toggle.CurrentToggleState() }.unwrap(), ToggleState_On);
    unsafe { toggle.Toggle() }.unwrap();
    s.hears(Did::Set { row: t("aloud"), value: Value::On(false) });
    assert!(until(1.0, || unsafe { toggle.CurrentToggleState() }.unwrap() == ToggleState_Off));
    // By the mouse.
    s.press("Start with Windows");
    s.hears(Did::Set { row: t("start"), value: Value::On(false) });
    // A list opens over the window, and what is chosen is told.
    s.press("Ask me first");
    s.press("Do nothing, just tell");
    s.hears(Did::Set { row: t("ask"), value: Value::Chosen(t("never")) });
    // Keys: told when they are waited for, then what was pressed.
    s.press("Shortcut");
    s.hears(Did::Set { row: t("keys"), value: Value::Keys(t("")) });
    keys(&[VK_CONTROL, VK_SHIFT, VK_F9]);
    s.hears(Did::Set { row: t("keys"), value: Value::Keys(t("Ctrl+Shift+F9")) });
    // A text counts when they are done with it.
    s.press("Wake phrase");
    keys(&[VK_CONTROL, VK_A]);
    typed("good leaf");
    assert!(!s.all().iter().any(|d| matches!(d, Did::Set { value: Value::Text(_), .. })));
    keys(&[VK_RETURN]);
    s.hears(Did::Set { row: t("wake"), value: Value::Text(t("good leaf")) });
    // Searched, wherever it is.
    keys(&[VK_CONTROL, VK_F]);
    typed("night");
    s.find("Night light at 21");
    assert!(s.part("Wake phrase").is_none());
    keys(&[VK_ESCAPE]);
    s.find("Wake phrase");
    // Only the keyboard: round to another pane and into it.
    s.press("Activity");
    s.find("Moved 12 files to Letters");
    s.press("Undo");
    s.hears(Did::RowButton { row: t("today"), item: Some(t("2")), button: t("undo") });
    // One row anew, and nothing else moves.
    let at = s.middle("Yesterday");
    s.ui.row("activity", Row { id: t("today"), title: t("Today"), control: made::panes()[1].rows[0].control.clone(), ..Default::default() });
    wait(0.2);
    assert_eq!(s.middle("Yesterday"), at);
    // The button in the corner, where every window has it.
    let r = rect(s.window().unwrap());
    click(r.right() - 24, r.y + 20);
    s.hears(Did::WindowClosed);
    assert!(until(1.0, || s.window().is_none()));
}
#[test]
fn the_installer_tells_what_is_ticked() {
    let Some(s) = Try::plain() else { return };
    s.ui.setup(made::setup(None, None));
    assert!(until(4.0, || s.window().is_some_and(|w| front() == w)));
    wait(0.4);
    s.press("Danish");
    s.hears(Did::Languages(vec![t("sv"), t("en"), t("da")]));
    s.press("Find another language");
    typed("norsk");
    s.press("Norwegian");
    s.hears(Did::Languages(vec![t("sv"), t("en"), t("da"), t("no")]));
    s.press("Install");
    s.hears(Did::Button(t("install")));
    s.ui.setup(made::setup(Some(0.5), None));
    s.find("Fetching the languages, 41 of 118 MB");
}
#[test]
fn a_ring_is_done_when_somebody_presses_there() {
    let Some(s) = Try::plain() else { return };
    s.ui.rings(vec![Ring { at: Rect::new(300, 400, 100, 30), text: t("Press here"), is_later: false }]);
    wait(0.4);
    let was = reached();
    // The mouse goes through it: the thing itself gets the press.
    click(350, 415);
    assert_eq!(reached(), was + 1);
    assert!(!s.ui.press(350, 415, true));
    s.hears(Did::RingDone(0));
}
#[test]
fn it_costs_nothing_when_still_and_is_there_at_once() {
    let Some(s) = Try::new(Looks { in_captures: true, ..Default::default() }) else { return };
    wait(1.5);
    let (x, y) = (size().0 / 2, 29);
    let mut all = Vec::new();
    for _ in 0..12 {
        let was = pixel(x, y);
        s.ui.show(Face::Listening { text: t(""), sure: 0, hint: t("Listening") });
        all.push(seen(x, y, was, Duration::from_millis(500)).map_or(999.0, |d| d.as_secs_f32() * 1000.0));
        wait(0.3);
        s.ui.show(Face::Rest);
        wait(0.4);
    }
    all.sort_by(f32::total_cmp);
    println!("NUMBER listening face seen after, ms: fastest {:.0}, middle {:.0}, slowest {:.0}", all[0], all[6], all[11]);
    // How evenly it grows: where its lower edge is, asked for as often as the screen answers.
    s.ui.show(Face::Listening { text: t(""), sure: 0, hint: t("Listening") });
    wait(0.5);
    let steps = unsafe {
        let from = GetDC(None);
        let dc = CreateCompatibleDC(Some(from));
        let map = CreateCompatibleBitmap(from, 1, 300);
        let old = SelectObject(dc, map.into());
        let inside = GetPixel(from, x + 60, 14);
        s.ui.show(Face::Card(Card { title: t("What is on this week?"), text: t(made::WEEK), seconds: 60.0, ..Default::default() }));
        let (began, mut all) = (Instant::now(), Vec::<(f32, i32)>::new());
        while began.elapsed() < Duration::from_millis(450) {
            let _ = BitBlt(dc, 0, 0, 1, 300, Some(from), x + 200, 0, SRCCOPY);
            let near = |c: COLORREF| (0..3).all(|i| ((c.0 >> (8 * i) & 255) as i32 - (inside.0 >> (8 * i) & 255) as i32).abs() < 10);
            let edge = (0..300).rev().find(|y| near(GetPixel(dc, 0, *y))).unwrap_or(0);
            if all.last().is_none_or(|l| l.1 != edge) { all.push((began.elapsed().as_secs_f32() * 1000.0, edge)); }
        }
        SelectObject(dc, old);
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, from);
        all
    };
    let gaps: Vec<f32> = steps.windows(2).skip(1).map(|w| w[1].0 - w[0].0).collect();
    println!("NUMBER it grew in {} steps, the longest wait between two {:.0} ms: {:?}", steps.len(), gaps.iter().copied().fold(0.0, f32::max), steps.iter().map(|s| (s.0 as i32, s.1)).collect::<Vec<_>>());
    for (name, f) in [("nothing", Face::Rest), ("an answer", Face::Card(Card { title: t("A"), text: t(made::WEEK), seconds: 60.0, ..Default::default() }))] {
        s.ui.show(f);
        wait(1.0);
        let c = cpu();
        wait(4.0);
        println!("NUMBER processor time with {name} shown: {:.1} ms in 4 s", (cpu() - c) * 1000.0);
    }
    use windows::Win32::System::ProcessStatus::*;
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let _ = unsafe { GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut m as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32) };
    println!("NUMBER private {:.1} MB, in memory {:.1} MB", m.PrivateUsage as f64 / 1048576.0, m.WorkingSetSize as f64 / 1048576.0);
    let began = Instant::now();
    s.ui.end();
    println!("NUMBER ended after {:?}", began.elapsed());
    assert!(all[6] < 200.0, "{all:?}");
}
#[test]
fn colours_are_followed_at_once() {
    let Some(s) = Try::new(Looks { in_captures: true, ..Default::default() }) else { return };
    let old = theme();
    s.ui.show(Face::Card(Card { title: t("What is on this week?"), text: t(made::WEEK), buttons: vec![b("x", "Move it", false)], seconds: 60.0, ..Default::default() }));
    wait(0.6);
    let (x, y) = (size().0 / 2 + 150, 29);
    let bright = |c: COLORREF| (c.0 & 255) + (c.0 >> 8 & 255) + (c.0 >> 16 & 255);
    set_theme((false, false));
    wait(0.5);
    let light = bright(pixel(x, y));
    set_theme((true, true));
    let ok = until(1.5, || bright(pixel(x, y)) + 200 < light);
    set_theme(old);
    assert!(ok, "still {light} and {}", bright(pixel(x, y)));
}
