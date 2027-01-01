//! Every face, the window and the installer with made-up content, one after another, and a picture of each in the folder `uishots`.
//! It shows windows and, with `dark` or `light`, changes Windows' colours while it runs: only for a test PC, with WINDFALL_SCREEN_TESTS=1.
//!   show [part of a name …] [dark|light] [contrast] [text=200] [scale=2] [hidden] [seconds for each]
//! With `hidden` it is left out of pictures as it is for people, so what is taken here is what others would get.
use std::time::{Duration, Instant};
use wf_ui::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

mod made { use wf_ui::*; include!("made/up.rs"); }
mod screen;
use made::{b, labels, t};
use screen::*;

fn main() {
    // Nothing is shown: only how much it does while there is nothing to do.
    if std::env::args().nth(1).as_deref() == Some("quiet") { let ui = Ui::start(Looks { labels: labels(), ..Default::default() }, Box::new(|d| println!("did {d:?}"))); std::thread::sleep(Duration::from_millis(1500)); ui.end(); println!("over"); return; }
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { println!("only with WINDFALL_SCREEN_TESTS=1"); return; }
    unsafe { let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let each = a.iter().find_map(|v| v.parse::<f32>().ok()).unwrap_or(0.4);
    let dark = a.iter().find_map(|v| match v.as_str() { "dark" => Some(true), "light" => Some(false), _ => None });
    let names: Vec<&String> = a.iter().filter(|v| v.parse::<f32>().is_err() && !matches!(v.as_str(), "dark" | "light" | "all" | "contrast" | "hidden") && !v.contains('=')).collect();
    let wants = |n: &str| names.is_empty() || names.iter().any(|w| n.contains(w.as_str()));
    let old = dark.map(|d| (theme(), d));
    if let Some((_, d)) = old { set_theme((d, d)); }
    let number = |k: &str| a.iter().find_map(|v| v.strip_prefix(k)?.strip_prefix('=')?.parse::<i32>().ok());
    let contrast = a.iter().any(|v| v == "contrast");
    let old_text = number("text").map(|t| set_text(t as u32));
    let old_scale = number("scale").and_then(set_scale);
    if contrast { set_contrast(true); }
    let is_dark = theme().0;
    let paper = Paper::new(is_dark);
    for _ in 0..600 { paper.lift(); if paper.is_seen() { break; } std::thread::sleep(Duration::from_millis(100)); }
    let began = Instant::now();
    let is_hidden = a.iter().any(|v| v == "hidden");
    let looks = Looks { in_captures: !is_hidden, labels: labels(), language: t("en-US"), ..Default::default() };
    let ui = Ui::start(looks.clone(), Box::new(|d| println!("did {d:?}")));
    println!("start came back after {:?}, dark {is_dark}, screen {:?}", began.elapsed(), size());
    std::thread::sleep(Duration::from_millis(1500));
    let wait = |s: f32| std::thread::sleep(Duration::from_secs_f32(s));
    let mode = if contrast { "contrast".to_string() } else { format!("{}{}{}", if is_dark { "dark" } else { "light" }, number("text").map(|t| format!("-text{t}")).unwrap_or_default(), number("scale").map(|t| format!("-scale{t}")).unwrap_or_default()) };
    let shot = |name: &str| photo(&format!("{name}-{mode}{}", if is_hidden { "-hidden" } else { "" }), None);
    let ground = pixel(size().0 / 2, 29);
    // Each picture by itself: what was said before is taken away, and what it leaves is waited for.
    let clear = || { paper.lift(); ui.show(Face::Rest); ui.show(Face::Card(Card::default())); ui.show(made::line(Sign::None, "", None)); let t = Instant::now(); while pixel(size().0 / 2, 29) != ground && t.elapsed().as_secs() < 2 { wait(0.02); } println!("gone after {:?}", t.elapsed()); wait(0.1); };
    let mut n = 0;
    for (name, f) in made::faces() {
        if !wants(name) { continue; }
        n += 1;
        let is_question = if let Face::Question(q) = &f { Some(q.yes.id.clone()) } else { None };
        let before = pixel(size().0 / 2, 29);
        ui.show(f);
        let seen = seen(size().0 / 2, 29, before, Duration::from_millis(400));
        println!("{name}: seen after {seen:?}");
        if name == "listening" { for i in 0..20 { ui.level((i as f32 / 3.0).sin().abs()); wait(0.05); } }
        wait(if is_question.is_some() { 1.0 } else { 0.6 });
        shot(&format!("{n:02}-{name}"));
        wait(each);
        if let Some(q) = is_question { ui.withdraw(&q); }
        clear();
    }
    if wants("rest") { ui.looks(Looks { keep_leaf: true, ..looks.clone() }); wait(0.6); shot("20-rest"); ui.behind("Reading twelve files"); wait(0.6); shot("21-behind"); wait(each); if wants("remind") { ui.show(Face::Question(made::serious())); wait(0.9); ui.remind(); wait(0.3); shot("23-remind"); ui.withdraw("serious-yes"); wait(0.4); } ui.behind(""); ui.looks(looks.clone()); wait(0.3); }
    if wants("write") { ui.write_line("What should be done?", vec![t("open paint")]); wait(0.8); shot("22-write"); wait(each); ui.close_line(); wait(0.3); }
    if wants("guide") {
        let (w, h) = size();
        ui.rings(vec![Ring { at: wf_base::shape::Rect::new(w / 3, h / 2, 120, 34), text: t("Press here first"), is_later: false }, Ring { at: wf_base::shape::Rect::new(w * 2 / 3, h * 2 / 3, 40, 40), text: t("Then here"), is_later: true }]);
        wait(0.4);
        ui.point(w / 3 + 60, h / 2 + 17);
        wait(0.35);
        shot("23-guide");
        wait(0.6);
        ui.point(w * 2 / 3 + 20, h * 2 / 3 + 20);
        for i in 0..5 { wait(0.07); shot(&format!("24-glide-{i}")); }
        wait(each + 2.0);
        ui.rings(vec![]);
    }
    if wants("tray") {
        ui.tray("Windfall", made::tray());
        wait(1.0);
        shot("25-tray");
        let main = ui.own_windows().first().copied().unwrap_or(0);
        let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_APP + 4, WPARAM(0), LPARAM(WM_CONTEXTMENU as isize)) };
        wait(0.8);
        shot("26-menu");
        wait(each);
    }
    if wants("window") {
        for (i, p) in made::panes().iter().enumerate() { ui.window(made::panes(), &p.id); wait(if i == 0 { 1.2 } else { 0.5 }); shot(&format!("3{i}-window-{}", p.id)); wait(each); }
        ui.close_window();
        wait(0.4);
    }
    for (i, (name, s)) in made::setups().into_iter().enumerate() { if wants(name) { ui.setup(s); wait(if i == 0 { 1.2 } else { 0.6 }); shot(&format!("4{i}-{name}")); wait(each); } }
    if wants("trouble-looks") { ui.show(Face::Card(Card { title: t("Buttons"), text: t("Two of them."), buttons: vec![b("x", "One", true), b("y", "Two", false)], ..Default::default() })); wait(1.0); }
    ui.end();
    drop(paper);
    if contrast { set_contrast(false); }
    if let Some(s) = old_scale { set_scale(s); }
    if let Some(t) = old_text { set_text(t); }
    if let Some((o, _)) = old { set_theme(o); }
    println!("over");
}
