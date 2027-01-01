//! What needs a real screen: only with WINDFALL_SCREEN_TESTS=1, on a computer nobody is working at, one after the other (--test-threads=1).
//! They touch only windows they have opened themselves. Each says how long it took.
use crate::guard::Guard;
use crate::shell::Menu;
use crate::win::*;
use crate::*;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

struct Rig { guard: Guard, menu: Menu, stop: Stop }
fn rig() -> Option<Rig> {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return None; }
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let _ = windows::Win32::System::Com::CoIncrementMTAUsage(); }
    let menu = Menu::default();
    menu.read_ahead();
    Some(Rig { guard: if std::env::var_os("WF_NOHOOK").is_some() { Guard::join(&format!("test-{}", std::process::id())) } else { Guard::start(&format!("test-{}", std::process::id()), Shortcuts::default(), Box::new(|_| {})) }, menu, stop: Stop::new() })
}
fn ms(t: Instant) -> f64 { (t.elapsed().as_secs_f64() * 10000.0).round() / 10.0 }
fn wait_for(what: &str, most: u64, f: impl Fn() -> bool) { let t = Instant::now(); while !f() { assert!(t.elapsed() < Duration::from_millis(most), "not within {most} ms: {what}"); wf_base::stop::rest(Duration::from_millis(5)); } }

impl Rig {
    fn open(&self, name: &str) -> Option<HWND> {
        let t = Instant::now();
        let is = shell::what_is(&self.menu, name, &[]);
        let asked = ms(t);
        let Some(o) = is.first() else { println!("{name}: nothing is called that"); return None };
        let t = Instant::now();
        let r = open::open(o, &self.menu, &self.guard, &|| false, false, &self.stop);
        let took = ms(t);
        match r { Ok((d, h)) => { println!("open {name}: {took} ms (name {asked} ms, {} things) {:?} {}", is.len(), d.seen, d.what); h } Err(e) => { println!("open {name}: {took} ms, {:?} {e}", e.kind); None } }
    }
    fn close(&self, h: HWND) { let t = Instant::now(); println!("  close: {:?} {} ms", desk::close(h, &self.stop, &|| false).map(|d| d.what), ms(t)); }
}

#[test]
fn opens_places_and_closes() {
    let Some(r) = rig() else { return };
    r.menu.items(Duration::from_secs(60), Duration::from_secs(20));
    let _ = std::fs::write("C:\\try\\words for hands.txt", "one two three");
    for name in std::env::var("WF_OPEN").unwrap_or_else(|_| "notepad;calculator;paint;settings;ms-settings:display;C:\\Windows\\Web;C:\\try\\words for hands.txt;https://example.com;libreoffice calc".into()).split(';') {
        let (was, there) = (front(), all());
        let Some(h) = r.open(name) else {
            // A question of Windows' own ("Open with") lets nothing else in front until it has gone, also not the next test.
            if let Some(q) = front().filter(|q| !all().contains(q)) { println!("  {} asks", class(q)); r.close(q); }
            continue
        };
        if there.contains(&h) { println!("  it was open before, and is not ours"); continue; }
        println!("  {} '{}' class {} usable {} real {} front {}", id_of(h), title(h), class(h), open::is_usable(h), is_real(h), front() == Some(h));
        let t = Instant::now();
        let look = |p: Place| { let t = Instant::now(); let d = desk::place(h, p, &r.stop); println!("  place {p:?}: {:?} {} ms", d.map(|d| (d.seen, d.what)).map_err(|e| e.why), ms(t)); };
        for p in [Place::Left, Place::Max, Place::Min] { look(p); }
        let u = Instant::now();
        println!("  forward: {:?} {} ms", desk::forward(h, &r.guard, &r.stop).map(|d| (d.seen, d.what)).map_err(|e| e.why), ms(u));
        look(Place::At(wf_eyes::Rect::new(100, 60, 800, 600)));
        println!("  all of that {} ms; before it '{:?}' was in front", ms(t), was.map(title));
        let t = Instant::now();
        let again = r.open(name);
        println!("  again: {} ms, the same one: {}", ms(t), again == Some(h));
        r.close(h);
        if is_there(h) && is_visible(h) { wf_base::stop::rest(Duration::from_millis(2500)); println!("  still there, answers {}, class {}, enabled {}", answers(h, Duration::from_millis(100)), class(h), is_enabled(h)); r.close(h); }
    }
}
#[test]
fn a_stop_is_heard_at_once() {
    let Some(r) = rig() else { return };
    r.menu.items(Duration::from_secs(60), Duration::from_secs(20));
    let s = Stop::new();
    let other = s.clone();
    let o = shell::what_is(&r.menu, "wordpad;notepad".split(';').next_back().unwrap_or(""), &[]).into_iter().next().unwrap();
    let before = all();
    let j = std::thread::spawn(move || { wf_base::stop::rest(Duration::from_millis(30)); let t = Instant::now(); other.set(); t });
    let e = open::open(&o, &r.menu, &r.guard, &|| false, false, &s);
    let late = j.join().unwrap().elapsed();
    println!("stopped {:?} after the stop: {:?}", late, e.as_ref().map(|d| d.0.what.clone()).map_err(|e| e.why.clone()));
    assert!(late < Duration::from_millis(25));
    // It may have come all the same. Only one that was not there before is ours to take away.
    let ours = || all().into_iter().find(|h| !before.contains(h) && is_real(*h) && open::is_usable(*h) && exe(program(*h)).is_some_and(|e| e.contains("notepad")));
    if let Some(h) = Stop::new().until(Duration::from_secs(8), ours) { r.close(h); }
}
/// Only looks, for whoever wants to know how some window is made.
#[test]
fn lists_what_is_open() {
    let Some(r) = rig() else { return };
    let _ = &r;
    for h in all().into_iter().filter(|h| is_visible(*h)) { println!("{} '{}' {} style {:x} ex {:x} cloaked {} real {} owner {:?} enabled {} {:?} {} {:?} id {:?}", id_of(h), title(h), class(h), style(h).0, ex_style(h).0, is_cloaked(h), is_real(h), owner(h).map(id_of), is_enabled(h), size(h), exe(program(h)).unwrap_or_default().rsplit('\\').next().unwrap_or(""), outer(h), if is_real(h) { identity(h) } else { None }); }
    println!("in front: {:?}", front().map(|h| (id_of(h), title(h), class(h))));
    if let Ok(t) = std::env::var("WF_CLOSE") { for h in all().into_iter().filter(|h| is_real(*h) && title(*h).contains(&t)) { r.close(h); } }
}
/// What stands where the keyboard is.
fn there_now() -> Option<String> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Accessibility::*;
    unsafe {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        let e = u.GetFocusedElement().ok()?;
        if let Ok(v) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) && let Ok(b) = v.CurrentValue() && !b.is_empty() { return Some(String::from_utf16_lossy(&b)); }
        let t = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        Some(String::from_utf16_lossy(&t.DocumentRange().ok()?.GetText(-1).ok()?))
    }
}
/// WF_IN is a program with what it is started with, WF_TABS how many times Tab is pressed to come to the field.
#[test]
#[allow(clippy::zombie_processes)] // It is closed as a window, and this process ends soon after.
fn which_pace_arrives() {
    let Some(r) = rig() else { return };
    let line = std::env::var("WF_IN").unwrap_or_else(|_| "C:\\Windows\\System32\\notepad.exe|C:\\try\\pace.txt".into());
    let _ = std::fs::write("C:\\try\\pace.txt", "");
    let mut parts = line.split('|');
    let before = all();
    let mut child = std::process::Command::new(parts.next().unwrap()).args(parts).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let t = Instant::now();
    let h = loop { if let Some(h) = all().into_iter().find(|h| !before.contains(h) && is_real(*h) && open::is_usable(*h)) { break h; } assert!(t.elapsed() < Duration::from_secs(40), "no window"); wf_base::stop::rest(Duration::from_millis(50)); };
    wf_base::stop::rest(Duration::from_millis(std::env::var("WF_REST").ok().and_then(|r| r.parse().ok()).unwrap_or(2500)));
    let _ = desk::forward(h, &r.guard, &r.stop);
    println!("in '{}'", title(h));
    let press = |k: &str, n: u32| { let a = input::Real::take(&r.guard, &r.stop).unwrap(); for c in keys::parse(k).unwrap() { a.chord(&c, n).unwrap(); } };
    if let Some(n) = std::env::var("WF_TABS").ok().and_then(|n| n.parse().ok()) { press("tab", n); }
    let text = std::env::var("WF_TEXT").unwrap_or_else(|_| "Hej! This is a longer text, with ÅÄÖ åäö éü ñ, digits 1234567890 and signs (a+b)*c = \"d\" / 100 % & more: it goes on for as long as a letter would. Quick brown foxes jump over the lazy dog; NOBODY minds. 🙂 Done?".into()).repeat(std::env::var("WF_TIMES").ok().and_then(|n| n.parse().ok()).unwrap_or(1));
    let enter = keys::parse("enter").unwrap()[0];
    let plain = |s: &str| s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>();
    let focus = || { let mut g = windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO { cbSize: size_of::<windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO>() as u32, ..Default::default() }; let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetGUIThreadInfo(0, &mut g) }; g.hwndFocus };
    println!("the keyboard is in a {}", class(focus()));
    // The first two are letters that are posted: 100 000 and 20 at once.
    for (at_once, breath_ms, signs) in [(100_001, 0, false), (21, 2, false), (100_000, 0, false), (1, 4, false)] {
        press("ctrl+a", 1); press("delete", 1); wf_base::stop::rest(Duration::from_millis(400));
        for _ in 0..if std::env::var_os("WF_COPY").is_some() { 0 } else { 20 } { if plain(&there_now().unwrap_or_default()).is_empty() { break; } wf_base::stop::rest(Duration::from_millis(500)); press("ctrl+a", 1); press("delete", 1); wf_base::stop::rest(Duration::from_millis(300)); }
        let base = plain(&there_now().unwrap_or_default());
        let t = Instant::now();
        if at_once % 10 == 1 && at_once > 1 { let h = focus(); for (i, u) in text.replace('\n', "\r").encode_utf16().enumerate() { if i % at_once == at_once - 1 { wf_base::stop::rest(Duration::from_millis(breath_ms)); } let _ = post(h, windows::Win32::UI::WindowsAndMessaging::WM_CHAR, u as usize, 1); } }
        else { let a = input::Real::take(&r.guard, &r.stop).unwrap(); if let Err(e) = a.write(&text, &enter, input::Pace { at_once, breath_ms, signs }) { println!("not sent: {e}"); } }
        let sent = ms(t);
        let want = plain(&text);
        let (mut had, mut at) = (String::new(), 0.0);
        let by_copy = std::env::var_os("WF_COPY").is_some();
        if by_copy { loop { wf_base::stop::rest(Duration::from_millis(1500)); clip::set("", &r.stop); press("ctrl+a", 1); press("ctrl+c", 1); wf_base::stop::rest(Duration::from_millis(400)); let now = plain(&clip::text(&r.stop).unwrap_or_default()); if now == had && !now.is_empty() || ms(t) > 9000.0 { break; } had = now; at = ms(t); } }
        while !by_copy && t.elapsed() < Duration::from_millis(25_000) { let now = plain(&there_now().unwrap_or_default()); if now != had { had = now; at = ms(t); }
            if had == want || ms(t) - at > 4000.0 && had.chars().count() > 0 { break; } wf_base::stop::rest(Duration::from_millis(100)); }
        let same = had.chars().zip(want.chars()).take_while(|(a, b)| a == b).count();
        println!("{at_once:>6} at once, {breath_ms} ms, {}: sent in {sent} ms, last change at {at} ms, {} of {} there, the first {same} right{}{}", if at_once % 10 == 1 && at_once > 1 { "posted" } else if signs { "signs" } else { "keys " }, had.chars().count(), want.chars().count(), if had == want { "  ALL RIGHT" } else { "" }, if base.is_empty() { String::new() } else { format!(" (it was not empty before: {})", base.chars().count()) });
        if had != want { println!("     there: {:?}", had.chars().skip(same.saturating_sub(10)).take(60).collect::<String>()); }
    }
    let t = Instant::now();
    press("ctrl+a", 1); press("delete", 1); wf_base::stop::rest(Duration::from_millis(400));
    let t0 = ms(t);
    match clip::borrow(&text, false, &r.stop) { None => println!("the clipboard could not be borrowed"), Some(mut l) => { let b = ms(t) - t0; press("ctrl+v", 1); let f = l.is_fetched(Duration::from_millis(2000), &r.stop); println!("paste: borrowed in {b:.1} ms, fetched {f} after {:.1} ms", ms(t) - t0); let u = Instant::now(); while u.elapsed() < Duration::from_millis(3000) && plain(&there_now().unwrap_or_default()) != plain(&text) { wf_base::stop::rest(Duration::from_millis(10)); } println!("  all right {} after {:.1} ms", plain(&there_now().unwrap_or_default()) == plain(&text), ms(t) - t0); drop(l); println!("  given back after {:.1} ms", ms(t) - t0); } }
    press("ctrl+a", 1); press("delete", 1);
    if line.contains("notepad") { press("ctrl+s", 1); wf_base::stop::rest(Duration::from_millis(500)); }
    r.close(h);
    let _ = child.kill();
}
/// How the things called WF_NAMES are made, in a window whose title has WF_TITLE in it, opened with WF_IN. For whoever must tell two kinds apart.
#[test]
#[allow(clippy::zombie_processes)] // It is closed as a window, and this process ends soon after.
fn what_it_is_made_of() {
    use windows::Win32::System::{Com::*, Variant::VARIANT};
    use windows::Win32::UI::Accessibility::*;
    use windows::core::BSTR;
    let Some(r) = rig() else { return };
    let line = std::env::var("WF_IN").unwrap_or_default();
    let mut parts = line.split('|');
    let before = all();
    let null = std::process::Stdio::null;
    let _child = std::process::Command::new(parts.next().unwrap()).args(parts).stdin(null()).stdout(null()).stderr(null()).spawn().unwrap();
    let t = Instant::now();
    let h = loop { if let Some(h) = all().into_iter().find(|h| !before.contains(h) && is_real(*h) && open::is_usable(*h)) { break h; } assert!(t.elapsed() < Duration::from_secs(40), "no window"); wf_base::stop::rest(Duration::from_millis(50)); };
    wf_base::stop::rest(Duration::from_millis(2500));
    let eyes = wf_eyes::Eyes::open(Default::default());
    for _ in 0..3 { let t = Instant::now(); let s = eyes.scene(id_of(h), Duration::from_secs(5), &r.stop); println!("scene: {} ms, {} things, whole {}", ms(t), s.as_ref().map_or(0, |s| s.controls.len()), s.as_ref().is_ok_and(|s| s.whole)); }
    unsafe {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let _ = desk::forward(h, &r.guard, &r.stop);
        let root = u.ElementFromHandle(h).unwrap();
        let req = u.CreateCacheRequest().unwrap();
        for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId, UIA_FrameworkIdPropertyId] { req.AddProperty(p).unwrap(); }
        for name in std::env::var("WF_NAMES").unwrap_or_default().split(';').filter(|n| !n.is_empty()) {
            for flags in [PropertyConditionFlags_IgnoreCase, PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0)] {
                let c = u.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from(BSTR::from(name)), flags).unwrap();
                let t = Instant::now();
                let v = root.FindAllBuildCache(TreeScope_Descendants, &c, &req);
                println!("find all '{name}' {:?}: {} ms, {}", flags.0, ms(t), v.as_ref().map_or(-1, |v| v.Length().unwrap_or(-1)));
            }
            let c = u.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from(BSTR::from(name)), PropertyConditionFlags_IgnoreCase).unwrap();
            let Ok(v) = root.FindAll(TreeScope_Descendants, &c) else { continue };
            for i in 0..v.Length().unwrap_or(0).min(6) {
                let e = v.GetElement(i).unwrap();
                let word = |p: UIA_PROPERTY_ID| e.GetCurrentPropertyValue(p).map(|v| v.to_string()).unwrap_or_default();
                let on = |p: UIA_PROPERTY_ID| word(p) != "0" && word(p) != "false" && !word(p).is_empty();
                let kids = |w: IUIAutomationTreeWalker| { let mut n = Vec::new(); let mut k = w.GetFirstChildElement(&e); while let Ok(x) = k { n.push(format!("{}:{:?}", x.CurrentControlType().map_or(0, |c| c.0), String::from_utf16_lossy(&x.CurrentName().unwrap_or_default()))); if n.len() > 8 { break; } k = w.GetNextSiblingElement(&x); } n };
                println!("  {} type {} local '{}' class '{}' aria role '{}' props '{}' id '{}' offscreen {} focusable {} value {:?} readonly {:?}", i, word(UIA_ControlTypePropertyId), word(UIA_LocalizedControlTypePropertyId), word(UIA_ClassNamePropertyId), word(UIA_AriaRolePropertyId), word(UIA_AriaPropertiesPropertyId), word(UIA_AutomationIdPropertyId), on(UIA_IsOffscreenPropertyId), on(UIA_IsKeyboardFocusablePropertyId), word(UIA_ValueValuePropertyId), word(UIA_ValueIsReadOnlyPropertyId));
                println!("     patterns: value {} text {} textedit {} range {} legacy role {} state {:x} default '{}' ; raw kids {:?} ; control kids {:?}", on(UIA_IsValuePatternAvailablePropertyId), on(UIA_IsTextPatternAvailablePropertyId), on(UIA_IsTextEditPatternAvailablePropertyId), on(UIA_IsRangeValuePatternAvailablePropertyId), word(UIA_LegacyIAccessibleRolePropertyId), word(UIA_LegacyIAccessibleStatePropertyId).parse::<i64>().unwrap_or(0), word(UIA_LegacyIAccessibleDefaultActionPropertyId), kids(u.RawViewWalker().unwrap()), kids(u.ControlViewWalker().unwrap()));
                if let Ok(t) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) && let Ok(d) = t.DocumentRange() {
                    println!("     text {:?} attr readonly {:?} enclosing same {:?}", String::from_utf16_lossy(&d.GetText(60).unwrap_or_default()), d.GetAttributeValue(UIA_IsReadOnlyAttributeId).map(|v| v.to_string()), d.GetEnclosingElement().and_then(|x| u.CompareElements(&x, &e)).map(|b| b.as_bool()));
                }
            }
        }
    }
    // "Day=2026-12-24;…": set through the control, and what the page says it heard.
    for one in std::env::var("WF_SET").unwrap_or_default().split(';').filter(|n| !n.is_empty()) {
        let (name, v) = one.split_once('=').unwrap();
        let s = eyes.scene(id_of(h), Duration::from_secs(5), &r.stop).unwrap();
        let Some(c) = s.controls.iter().find(|c| c.name == name && c.element.is_some() && (c.can.set_value || c.can.set_number)) else { println!("set {name}: not there"); continue };
        let e = c.element.as_ref().unwrap();
        let t = Instant::now();
        let r1 = tell::tell(e, tell::Order::Value(v.into()), &r.stop);
        let took = ms(t);
        wf_base::stop::rest(Duration::from_millis(300));
        let s = eyes.scene(id_of(h), Duration::from_secs(5), &r.stop).unwrap();
        println!("set {name} to {v}: {r1:?} in {took} ms, now {:?} ; {:?}", tell::text_of(e, 100, &r.stop), s.controls.iter().find(|c| c.name.starts_with("heard")).map(|c| c.name.clone()));
    }
    // The parts of a date and the like, one by one, in three ways.
    for one in std::env::var("WF_PARTS").unwrap_or_default().split(';').filter(|n| !n.is_empty()) {
        let (name, v) = one.split_once('=').unwrap();
        let u: windows::Win32::UI::Accessibility::IUIAutomation = unsafe { windows::Win32::System::Com::CoCreateInstance(&windows::Win32::UI::Accessibility::CUIAutomation8, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER) }.unwrap();
        let named = |n: &str| unsafe { u.ElementFromHandle(h)?.FindFirst(TreeScope_Descendants, &u.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(BSTR::from(n)))?) };
        let whole = named(name).unwrap();
        let v2 = unsafe { whole.FindAll(TreeScope_Descendants, &u.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_SpinnerControlTypeId.0)).unwrap()) }.unwrap();
        for (i, n) in v.split(',').enumerate() {
            let Ok(e) = (unsafe { v2.GetElement(i as i32) }) else { println!("no part {i}"); break };
            let e = wf_eyes::Element(e);
            let ways = [tell::Order::Number(n.parse().unwrap()), tell::Order::Value(n.into())];
            let read = || unsafe { e.0.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId).map(|p| (p.CurrentMinimum().unwrap_or(-1.0), p.CurrentMaximum().unwrap_or(-1.0), p.CurrentValue().unwrap_or(-1.0))) };
            println!("part {i} of {name}: range {:?}", read());
            for w in ways { let t = Instant::now(); let a = tell::tell(&e, w.clone(), &r.stop); wf_base::stop::rest(Duration::from_millis(120)); println!("   {w:?}: {a:?} {} ms, now {:?}, text {:?}", ms(t), read(), tell::text_of(&e, 50, &r.stop)); }
            let t = Instant::now();
            let a = tell::tell(&e, tell::Order::Focus, &r.stop);
            let k = keyboard_in(h);
            if let Some(k) = k { for c in n.encode_utf16() { let _ = post(k, windows::Win32::UI::WindowsAndMessaging::WM_CHAR, c as usize, 1); } }
            wf_base::stop::rest(Duration::from_millis(200));
            println!("   focus {a:?} and letters: {} ms, now {:?}", ms(t), read());
        }
        println!("{name} is {:?}", tell::text_of(&wf_eyes::Element(whole), 100, &r.stop));
    }
    r.close(h);
}

/// What the person does, as far as Windows can tell: input that does not carry our mark.
fn person(all: &[(u32, i32, i32, u16)]) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let v: Vec<INPUT> = all.iter().map(|(flags, x, y, vk)| if *vk > 0 { INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(*vk), dwFlags: KEYBD_EVENT_FLAGS(*flags), ..Default::default() } } } } else { INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: *x, dy: *y, mouseData: if *flags == 0x800 { 120 } else { 0 }, dwFlags: MOUSE_EVENT_FLAGS(*flags), ..Default::default() } } } }).collect();
    assert_eq!(unsafe { SendInput(&v, size_of::<INPUT>() as i32) }, v.len() as u32);
}
fn is_held() -> Vec<u16> { (1..255u16).filter(|k| (unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(*k as i32) }) < 0).collect() }

/// Each thing we do with real keys and the mouse, while a person moves or presses something in the middle of it.
#[test]
fn the_person_always_wins() {
    use std::sync::{Arc, Mutex};
    if rig().is_none() { return }
    let told = Arc::new(Mutex::new(Vec::new()));
    let t2 = told.clone();
    let guard = Guard::start("test-person", Shortcuts { speak: "ctrl+win".into(), write: "ctrl+alt+w".into(), esc_twice_ms: 900, moved_px: 16 }, Box::new(move |h| t2.lock().unwrap().push((h, Instant::now()))));
    let eyes = wf_eyes::Eyes::open(Default::default());
    let hands = Hands::new(eyes.clone(), guard.clone());
    let id = old_window::open();
    let quiet = Stop::new();
    hands.bring_forward(id, &quiet).unwrap();
    let look = Look { window: Some(id), patience: Duration::from_secs(8), ..Look::default() };
    let find = |n: &str| hands.find(&Target::Name(n.into()), &look, &quiet).unwrap();
    let (letter, a, b) = (find("Letter"), find("Press me"), find("Lines"));
    let long = "Dear all of you, this goes on. ".repeat(12);
    const MOVE: u32 = 1; const WHEEL: u32 = 0x800;
    let mut all_over = Vec::new();
    for (what, by) in [("moves the mouse", vec![(MOVE, 30, 0, 0)]), ("presses a key", vec![(0, 0, 0, 0x7Eu16), (2, 0, 0, 0x7E)]), ("turns the wheel", vec![(WHEEL, 0, 0, 0)]), ("presses a button", vec![(0x20, 0, 0, 0), (0x40, 0, 0, 0)]), ("shakes the table", vec![(MOVE, 2, 0, 0), (MOVE, -2, 0, 0)])] {
        for act in ["types", "writes", "drags", "draws", "holds"] {
            let stop = Stop::new();
            let (g, s2, h2) = (guard.clone(), stop.clone(), hands.clone());
            let (l2, a2, b2, long2) = (letter.clone(), a.clone(), b.clone(), long.clone());
            hands.focus(&letter, letter.control.as_ref(), &quiet).unwrap();
            let j = std::thread::spawn(move || {
                let r = match act {
                    "types" => input::Real::take(&g, &s2).and_then(|r| r.write(&long2, &keys::parse("enter").unwrap()[0], input::Pace { at_once: 1, breath_ms: 6, signs: false })).map(|_| ()),
                    "writes" => { let mut r = Ok(()); for _ in 0..40 { r = h2.whose(&s2, h2.at_the_keyboard(&s2, || h2.letters_to(keyboard_in(hwnd(l2.window.id)).unwrap(), "abc ", &s2).and_then(|()| h2.rest(50, &s2)))); if r.is_err() { break; } } r }
                    "drags" => { let _all = g.acting(s2.clone()); let mut r = Ok(()); for _ in 0..12 { r = h2.drag(&a2, &b2, &s2).map(|_| ()); if r.is_err() { break; } } r }
                    "draws" => { let (x, y) = (b2.window.rect.x + 600, b2.window.rect.y + 400); let v: Vec<(i32, i32)> = (0..3000).map(|i| (x + i % 100, y + i / 100)).collect(); h2.draw(&v, &s2).map(|_| ()) }
                    _ => h2.click(&a2, &Click { hold: 3000, with: vec!["ctrl".into(), "shift".into()], ..Default::default() }, &s2).map(|_| ()),
                };
                (r, Instant::now())
            });
            wf_base::stop::rest(Duration::from_millis(450));
            told.lock().unwrap().clear();
            let t = Instant::now();
            person(&by);
            let sent = t.elapsed();
            let heard = quiet.until(Duration::from_millis(300), || stop.is_set().then(|| t.elapsed()));
            let is_table = what == "shakes the table";
            if is_table { stop.set(); }
            let (r, end) = j.join().unwrap();
            let end = end.saturating_duration_since(t);
            let held = is_held();
            println!("{act:<7} and the person {what:<17}: sent in {:>5.1} ms, stop set after {:>5.1} ms, over after {:>5.1} ms, {:?}, held after it {held:?}", sent.as_secs_f64() * 1e3, heard.map_or(-1.0, |h| h.as_secs_f64() * 1e3), end.as_secs_f64() * 1e3, r.as_ref().map_err(|e| (e.kind, e.why.clone())));
            assert_eq!(heard.is_some(), !is_table);
            assert!(held.is_empty() && r.is_err());
            if !is_table {
                all_over.push(end);
                let kind = r.unwrap_err().kind;
                assert_eq!(kind, Snag::TookOver);
                assert!(quiet.until(Duration::from_millis(200), || told.lock().unwrap().iter().any(|(h, _)| *h == Hand::TookOver).then_some(())).is_some());
            }
            let _ = hands.keys(&Keys { keys: "ctrl+z".into(), ..Default::default() }, &quiet);
        }
    }
    all_over.sort();
    println!("from what the person did until we had let go of everything: in the middle {:?}, at the longest {:?}", all_over[all_over.len() / 2], all_over[all_over.len() - 1]);
    // Our own input, a lot of it, and nobody touches anything.
    told.lock().unwrap().clear();
    let r = hands.write(&long, Some(&letter), &Write::default(), &quiet).unwrap();
    for _ in 0..5 { hands.hover(&a, &quiet).unwrap(); hands.click(&b, &Click { real: true, ..Default::default() }, &quiet).unwrap(); hands.scroll(Some(&b), Way::Down, 2.0, &quiet).unwrap(); hands.keys(&Keys { keys: "ctrl+a".into(), ..Default::default() }, &quiet).unwrap(); }
    println!("our own: {} ; told {:?}, stopped {}, idle {:?}", r.what, told.lock().unwrap().iter().map(|h| h.0).collect::<Vec<_>>(), quiet.is_set(), guard.idle());
    assert!(told.lock().unwrap().is_empty() && !quiet.is_set());
    // The keys of theirs.
    let esc = [(0, 0, 0, 0x1Bu16), (2, 0, 0, 0x1B)];
    person(&esc); wf_base::stop::rest(Duration::from_millis(150)); person(&esc); wf_base::stop::rest(Duration::from_millis(100));
    person(&[(0, 0, 0, 0x11), (0, 0, 0, 0x5B)]); wf_base::stop::rest(Duration::from_millis(400)); person(&[(2, 0, 0, 0x5B), (2, 0, 0, 0x11)]); wf_base::stop::rest(Duration::from_millis(200));
    person(&[(0, 0, 0, 0x11), (0, 0, 0, 0x12), (0, 0, 0, 0x57), (2, 0, 0, 0x57), (2, 0, 0, 0x12), (2, 0, 0, 0x11)]); wf_base::stop::rest(Duration::from_millis(200));
    let all: Vec<Hand> = told.lock().unwrap().iter().map(|h| h.0).collect();
    println!("their keys: {all:?}, idle {:?}", guard.idle());
    assert_eq!(all, [Hand::Esc, Hand::Stop, Hand::SpeakDown, Hand::SpeakUp, Hand::Write]);
    let _ = hands.close(id, &quiet);
    assert!(all_over[all_over.len() / 2] < Duration::from_millis(20));
}

/// A worker is a process of its own. Here it is this same test, started once more.
#[test]
fn a_worker_that_dies_leaves_nothing() {
    if rig().is_none() { return }
    let name = "test-worker";
    if std::env::var_os("WF_WORKER").is_some() {
        let g = Guard::join(name);
        let stop = Stop::named(&format!("test-worker-{}", std::process::id()));
        let mut r = input::Real::take(&g, &stop).unwrap();
        r.move_to(300, 300).unwrap();
        r.button_down(Button::Middle).unwrap();
        println!("holds"); use std::io::Write; let _ = std::io::stdout().flush();
        if std::env::var_os("WF_DIES").is_some() { stop.rest(Duration::from_millis(400)); std::process::abort(); }
        let t = Instant::now();
        while stop.rest(Duration::from_millis(100)) && t.elapsed() < Duration::from_secs(5) {}
        drop(r);
        std::process::exit(if stop.is_set() { 7 } else { 1 });
    }
    let guard = Guard::start(name, Shortcuts::default(), Box::new(|_| {}));
    let again = |dies: bool| { let mut c = std::process::Command::new(std::env::current_exe().unwrap()); c.args(["a_worker_that_dies_leaves_nothing", "--nocapture"]).env("WF_WORKER", "1").stdout(std::process::Stdio::piped()); if dies { c.env("WF_DIES", "1"); } c.spawn().unwrap() };
    let holds = || is_held().contains(&4);
    // The person moves: the worker, another process, is stopped. Five times, since a computer that is busy with other things makes one of them late:
    // what is slow in itself is so every time.
    let mut all = Vec::new();
    for _ in 0..5 {
        let mut w = again(false);
        let its = Stop::named(&format!("test-worker-{}", w.id()));
        wait_for("the worker to hold", 10_000, holds);
        wf_base::stop::rest(Duration::from_millis(100));
        let t = Instant::now();
        person(&[(1, 40, 0, 0)]);
        while !its.is_set() && t.elapsed() < Duration::from_secs(3) { std::thread::yield_now(); }
        let heard = t.elapsed();
        while holds() && t.elapsed() < Duration::from_secs(3) { std::thread::yield_now(); }
        all.push((heard, t.elapsed()));
        assert_eq!(w.wait().unwrap().code(), Some(7));
        person(&[(1, -40, 0, 0)]);
        wf_base::stop::rest(Duration::from_millis(150));
    }
    println!("from the person's move until the stop of the worker was set, and until it had let go: {all:?}");
    let late = all.iter().map(|a| a.1).max().unwrap();
    all.sort();
    assert!(all[2].0 < Duration::from_millis(20), "in the middle {:?}", all[2]);
    // It dies with a button held.
    let mut w = again(true);
    wait_for("the worker to hold", 10_000, holds);
    let _ = w.wait();
    let t = Instant::now();
    wait_for("the button to be let go of", 2000, || !holds());
    println!("let go {:?} after the worker died", t.elapsed());
    // And we can act at once.
    let t = Instant::now();
    let stop = Stop::new();
    let r = input::Real::take(&guard, &stop).unwrap();
    println!("the next one acts after {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_millis(500) && late < Duration::from_millis(150));
    drop(r);
}

/// Text with its looks, a picture, files, and a format of some program's own: lent away for a paste and back again.
#[test]
fn the_clipboard_comes_back_whole() {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::{DataExchange::*, Memory::*};
    if rig().is_none() { return }
    let stop = Stop::new();
    let open_it = || assert!(stop.until(Duration::from_secs(2), || unsafe { OpenClipboard(None) }.ok()).is_some());
    let own = unsafe { RegisterClipboardFormatW(windows::core::w!("Some program's own")) };
    let html = unsafe { RegisterClipboardFormatW(windows::core::w!("HTML Format")) };
    let mut picture = vec![0u8; 40 + 4 * 16]; picture[0] = 40; picture[4] = 4; picture[8] = 4; picture[12] = 1; picture[14] = 32; for (i, b) in picture[40..].iter_mut().enumerate() { *b = i as u8; }
    let mut files = vec![20u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]; for u in "C:\\Windows\\win.ini\0\0".encode_utf16() { files.extend(u.to_le_bytes()); }
    let text: Vec<u8> = "What was copied, åäö\0".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let put = |all: &[(u32, &Vec<u8>)]| unsafe {
        open_it(); EmptyClipboard().unwrap();
        for (f, b) in all { let g = GlobalAlloc(GMEM_MOVEABLE, b.len()).unwrap(); let p = GlobalLock(g); std::ptr::copy_nonoverlapping(b.as_ptr(), p.cast(), b.len()); let _ = GlobalUnlock(g); SetClipboardData(*f, Some(HANDLE(g.0))).unwrap(); }
        CloseClipboard().unwrap();
    };
    let read = |f: u32| unsafe { open_it(); let r = GetClipboardData(f).ok().map(|h| { let g = windows::Win32::Foundation::HGLOBAL(h.0); let v = std::slice::from_raw_parts(GlobalLock(g).cast::<u8>(), GlobalSize(g)).to_vec(); let _ = GlobalUnlock(g); v }); CloseClipboard().unwrap(); r };
    for (what, all) in [("text with its looks", vec![(13, &text), (html, &text), (own, &picture)]), ("a picture", vec![(8, &picture)]), ("files", vec![(15, &files)]), ("nothing", vec![])] {
        put(&all);
        let t = Instant::now();
        let mut l = clip::borrow("ours", false, &stop).unwrap();
        let lent = ms(t);
        let seen = read(13).map(|b| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()));
        assert_eq!(seen.as_deref().map(|s| s.trim_end_matches('\0')), Some("ours"));
        assert!(l.is_fetched(Duration::from_millis(100), &stop));
        let t = Instant::now(); drop(l);
        println!("{what}: lent in {lent} ms, back in {} ms", ms(t));
        for (f, b) in &all { let now = read(*f).unwrap_or_default(); assert!(now.len() >= b.len() && now[..b.len()] == b[..], "{what}: format {f} came back as {} bytes of {}", now.len(), b.len()); }
        if what.starts_with("text") { assert_eq!(clip::text(&stop).as_deref(), Some("What was copied, åäö"), "it can still be read by us"); }
        if all.is_empty() { assert_eq!(read(13), None); }
    }
    // Somebody copies while it is lent: that stays.
    put(&[(13, &text)]);
    let l = clip::borrow("ours", false, &stop).unwrap();
    clip::set("copied meanwhile", &stop);
    drop(l);
    assert_eq!(clip::text(&stop).as_deref(), Some("copied meanwhile"));
    // Two at once: the second waits or says no, and nothing is lost.
    put(&[(13, &text)]);
    let (a, b) = (clip::borrow("one", false, &stop), clip::borrow("two", false, &stop));
    assert!(a.is_some() && b.is_none(), "the second does not take what is only lent");
    let j = std::thread::spawn(|| clip::borrow("two", false, &Stop::new()).is_some());
    wf_base::stop::rest(Duration::from_millis(200));
    drop(b); drop(a);
    assert!(j.join().unwrap(), "it waits for its turn");
    assert_eq!(clip::text(&stop).as_deref(), Some("What was copied, åäö"));
}

/// The same test on a desktop of its own, where a request can be done without anybody seeing it, while the person moves the mouse on theirs.
#[test]
fn on_a_desktop_nobody_sees() {
    use windows::Win32::System::{StationsAndDesktops::*, Threading::*};
    use windows::core::{PCWSTR, PWSTR, w};
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { eprintln!("left out: it needs a screen of its own (WINDFALL_SCREEN_TESTS=1)"); return; }
    let file = std::env::temp_dir().join("wf-hidden.txt");
    if std::env::var_os("WF_HIDDEN").is_some() {
        unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        let mut out = String::new();
        let eyes = wf_eyes::Eyes::open(Default::default());
        let guard = Guard::join("test-hidden");
        let hands = Hands::new(eyes, guard);
        let id = old_window::open();
        let stop = Stop::new();
        let look = Look { window: Some(id), patience: Duration::from_secs(5), ..Look::default() };
        let mut one = |what: &str, r: &dyn Fn() -> Result<Done, Trouble>| { let t = Instant::now(); let r = r(); wf_base::stop::rest(Duration::from_millis(100)); out += &format!("{:>7.1} ms {what}: {} ; heard {:?}\n", ms(t) - 100.0, match &r { Ok(d) => format!("{:?} {}", d.seen, d.what), Err(e) => format!("ERROR {:?} {}", e.kind, e.why) }, old_window::heard()); };
        let find = |n: &str| hands.find(&Target::Name(n.into()), &look, &stop);
        one("write Name", &|| hands.write("Åsa", Some(&find("Name")?), &Write::default(), &stop));
        one("write Letter", &|| hands.write("Dear Bo, this is longer than forty signs, so that it would be pasted.", Some(&find("Letter")?), &Write::default(), &stop));
        one("set Colour", &|| hands.set(&find("Colour")?, "Green", &Set::default(), &stop));
        one("set Loudness", &|| hands.set(&find("Loudness")?, "35", &Set::default(), &stop));
        one("tick", &|| hands.set(&find("Remember")?, "on", &Set::default(), &stop));
        one("press", &|| hands.click(&find("Ask me")?, &Click::default(), &stop));
        one("answer", &|| hands.click(&find("Yes")?, &Click::default(), &stop));
        one("menu", &|| hands.click(&find("File > Export")?, &Click::default(), &stop));
        one("keys", &|| hands.keys(&Keys { keys: "ctrl+a".into(), ..Default::default() }, &stop));
        one("the real mouse", &|| hands.click(&find("Ask me")?, &Click { real: true, ..Default::default() }, &stop));
        one("place", &|| hands.place(id, Place::Left, &stop));
        let was_stopped = stop.is_set();
        one("close", &|| hands.close(id, &stop));
        out += &format!("stopped: {was_stopped}\n");
        std::fs::write(&file, out).unwrap();
        std::process::exit(0);
    }
    let _ = std::fs::remove_file(&file);
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let t2 = told.clone();
    let _guard = Guard::start("test-hidden", Shortcuts::default(), Box::new(move |h| t2.lock().unwrap().push(h)));
    let front_was = front();
    unsafe {
        let d = CreateDesktopW(w!("wf-test-hidden"), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
        std::env::set_var("WF_HIDDEN", "1");
        let mut line = wf_base::text::wide(&format!("\"{}\" on_a_desktop_nobody_sees --nocapture", std::env::current_exe().unwrap().display()));
        let mut on = wf_base::text::wide("wf-test-hidden");
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(on.as_mut_ptr()), ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        CreateProcessW(PCWSTR::null(), Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &si, &mut pi).unwrap();
        std::env::remove_var("WF_HIDDEN");
        let mut n = 0;
        while WaitForSingleObject(pi.hProcess, 200).0 != 0 && n < 300 { n += 1; person(&[(1, if n % 2 == 0 { 25 } else { -25 }, 0, 0)]); }
        let _ = CloseDesktop(d);
    }
    println!("{}", std::fs::read_to_string(&file).unwrap_or("it said nothing".into()));
    println!("told of the person {:?}, the same window in front: {}", told.lock().unwrap(), front() == front_was);
    let said = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(said.contains("stopped: false") && said.contains("text 1=Åsa") && said.contains("choice 20=1") && said.contains("closed"));
    assert!(front() == front_was);
}
