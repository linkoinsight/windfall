//! What needs a screen: only with WINDFALL_SCREEN_TESTS=1, on a computer where nobody works. It touches only the window it opens itself.
mod site;
use site::{Site, scratch};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_web::{Asks, Look, Web};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetForegroundWindow, GetWindowTextW, IsWindowVisible, PostMessageW, WM_CLOSE};
use windows::core::BOOL;

/// On a computer where it is laid down which folder a browser has, WINDFALL_WEB_PROFILE says that one.
fn profile() -> std::path::PathBuf { std::env::var_os("WINDFALL_WEB_PROFILE").map_or_else(|| scratch("shown"), Into::into) }
/// They have one screen, and one profile.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn title(w: HWND) -> String { let mut b = [0u16; 300]; let n = unsafe { GetWindowTextW(w, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
/// Windows that can be seen and whose title begins so.
fn windows_called(name: &str) -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, to: LPARAM) -> BOOL { unsafe { if IsWindowVisible(w).as_bool() { (*(to.0 as *mut Vec<HWND>)).push(w); } } true.into() }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.retain(|w| title(*w).starts_with(name));
    all
}

#[test]
fn the_person_signs_in_in_a_window() {
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { println!("not without a screen of its own"); return; }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (s, stop) = (Site::start(), Stop::new());
    let web = Web::new(&profile());
    // Never signed in to before.
    let at = format!("http://door{:x}.localhost:{}/door", std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis()), s.port);
    let p = web.open(&at, &stop).unwrap();
    let t = p.look(&stop).unwrap();
    assert_eq!(t.asks, Some(Asks::SignIn), "{}", t.told(2000));
    assert!(windows_called("A door of wf-web").is_empty() && windows_called("Inside").is_empty(), "the hidden one can be seen");

    // Another page, and somebody who does something with it meanwhile.
    let other = web.open(&s.at("basic.html"), &stop).unwrap();
    let began = Instant::now();
    let shown = { let (p, stop) = (p.clone(), stop.clone()); std::thread::spawn(move || p.show(&stop)) };
    let wait = |name: &str| Stop::new().until(Duration::from_secs(40), || windows_called(name).first().copied()).unwrap_or_else(|| panic!("no window {name}"));
    wait("A door of wf-web");
    println!("the window was there after {:?}", began.elapsed());
    site::SOMEBODY.store(true, std::sync::atomic::Ordering::Relaxed);
    let e = other.look(&stop).unwrap_err();
    assert!(e.contains("Wait until they have closed"), "{e}");
    let w = wait("Inside");
    println!("it is in front: {}, called {}", unsafe { GetForegroundWindow() } == w, title(w));
    // For whoever takes a picture of it.
    if std::env::var_os("WINDFALL_SHOW_SLOWLY").is_some() { std::thread::sleep(Duration::from_secs(12)); }
    unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    let closed = Instant::now();
    assert_eq!(shown.join().unwrap(), Ok(true));
    println!("back after {:?}", closed.elapsed());
    let t = p.look(&stop).unwrap();
    assert!(t.asks.is_none() && t.told(2000).contains("Welcome back") && p.find("Order", &Look::default(), &stop).is_ok(), "{}", t.told(2000));
    assert!(other.look(&stop).unwrap().told(5000).contains("Basket"));
    web.end();
    assert!(windows_called("Inside").is_empty());
}

#[test]
fn a_stop_leaves_the_window_to_the_person_and_the_end_closes_it() {
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { return; }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (s, stop) = (Site::start(), Stop::new());
    let web = Web::new(&profile());
    let p = web.open(&s.at("late.html"), &stop).unwrap();
    let title_of = p.look(&stop).unwrap().title;
    let shown = { let (p, stop) = (p.clone(), stop.clone()); std::thread::spawn(move || p.show(&stop)) };
    assert!(Stop::new().until(Duration::from_secs(40), || (!windows_called(&title_of).is_empty()).then_some(())).is_some(), "no window {title_of}");
    let t = Instant::now();
    stop.set();
    assert!(shown.join().unwrap().is_err());
    println!("the stop was heard after {:?}", t.elapsed());
    drop((p, web));
    assert!(Stop::new().until(Duration::from_secs(5), || windows_called(&title_of).is_empty().then_some(())).is_some(), "the window is still there");
}
