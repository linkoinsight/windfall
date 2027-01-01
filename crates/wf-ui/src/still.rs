//! Pictures of every face without a screen: drawn by the processor into a file, so that they can be looked at and compared. `WF_STILLS=<folder>` keeps them.
use crate::cover::{Clock, Cover};
use crate::face::{self, Show, Writing};
use crate::gfx::*;
use crate::kit::*;
use crate::look::*;
use crate::*;
use std::cell::RefCell;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

#[allow(dead_code)]
mod made { use crate::*; include!("../examples/made/up.rs"); }
pub fn sheet(g: &Gfx, name: &str, w: f32, h: f32, scale: f32, draw: impl FnOnce(&ID2D1DeviceContext)) {
    let _: Result<()> = (|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let size = D2D_SIZE_U { width: (w * scale) as u32, height: (h * scale) as u32 };
        let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        let to = g.dc.CreateBitmap(size, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() })?;
        let back = g.dc.CreateBitmap(size, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() })?;
        g.dc.SetTarget(&to);
        g.dc.BeginDraw();
        g.dc.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: 0.0, m32: 0.0 });
        g.dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        draw(&g.dc);
        g.dc.EndDraw(None, None).unwrap();
        g.dc.SetTarget(None);
        g.next_turn();
        let Some(folder) = std::env::var_os("WF_STILLS") else { return Ok(()) };
        back.CopyFromBitmap(None, &to, None)?;
        let m = back.Map(D2D1_MAP_OPTIONS_READ)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&windows::core::HSTRING::from(std::path::Path::new(&folder).join(format!("{name}.png")).to_string_lossy().as_ref()), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(size.width, size.height)?;
        let mut kind = GUID_WICPixelFormat32bppBGR;
        frame.SetPixelFormat(&mut kind)?;
        let source = wic.CreateBitmapFromMemory(size.width, size.height, &GUID_WICPixelFormat32bppBGR, m.pitch, std::slice::from_raw_parts(m.bits, (m.pitch * size.height) as usize))?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        e.Commit()?;
        back.Unmap()
    })();
}

/// Something behind the glass: a sky as on Windows' own wall.
fn sky(p: &Pen, r: R, dark: bool) { let (a, b) = if dark { (0xFF1B2A3A, 0xFF35506B) } else { (0xFF9DBFD6, 0xFFD5E3EC) }; p.slope(r, 0.0, Rgba(a), Rgba(b)); }

pub fn capsule(p: &Pen, x: f32, y: f32, n: &Node, s: &face::Shape, kit: &Kit) {
    let r = R::new(x, y, s.w, s.h);
    let radius = s.radius;
    for i in 0..14 { let d = 14.0 - i as f32; p.fill(R::new(r.x - d, r.y - d + 6.0, r.w + 2.0 * d, r.h + 2.0 * d), radius + d, Rgba(if p.look.is_dark { 0x07000000 } else { 0x03000000 })); }
    p.fill(r, radius, p.look.of(Ink::Glass).mix(p.look.of(Ink::Menu), 0.6));
    if s.is_serious { p.slope(R::new(r.x, r.y, r.w, 90.0), radius, p.look.of(Ink::GraveWash), Rgba(p.look.of(Ink::GraveWash).0 & 0xFF_FFFF)); }
    p.rounded(r, radius, || p.shifted(x, y, || {
        kit.draw(n, p);
        if let Some(m) = s.sign { mark::draw(p, m, R::new(s.sign_at.0, s.sign_at.1, s.sign_size, s.sign_size)); }
    }));
    p.edge(r, radius, 1.0, p.look.of(if s.is_serious { Ink::GraveRim } else { Ink::Rim }));
}

struct Typed(&'static str);
impl Fields for Typed {
    fn height(&self, _: Id, _: f32) -> f32 { 20.0 }
    fn draw(&self, _: Id, p: &Pen, at: R) { if let Some(s) = p.g.set(&Words { text: self.0.into(), size: 14.0, line: 20.0, most: 1, ..Default::default() }, at.w, p.look) { p.text(&s, at.x, at.y, p.look.of(Ink::Text)); } }
}

pub fn faces() -> Vec<(&'static str, Vec<Face>, f64, Option<&'static str>)> {
    let s = |t: &str| t.to_string();
    let b = |id: &str, t: &str, first: bool| Button { id: s(id), text: s(t), is_first: first };
    vec![
        ("rest", vec![Face::Rest], 0.0, None),
        ("behind", vec![Face::Rest], 0.0, None),
        ("listening", vec![Face::Listening { text: s(""), sure: 0, hint: s("Listening") }], 0.0, None),
        ("hearing", vec![Face::Listening { text: s("open the letter to the landlord and change"), sure: 31, hint: s("") }], 0.0, None),
        ("hearing-long", vec![Face::Listening { text: s("open the letter to the landlord and change the date to the first of March and then send it to"), sure: 80, hint: s("") }], 0.0, None),
        ("working", vec![Face::Working { doing: s("Opening the letter to the landlord"), done: vec![], remark: s(""), whose_turn: s("") }], 0.0, None),
        ("working-more", vec![Face::Working { doing: s("Changing the date"), done: vec![Step { text: s("Opened Documents"), sign: Sign::Done }, Step { text: s("Found “Letter to the landlord”"), sign: Sign::Done }], remark: s("There are two letters with that name. I take the one from last week."), whose_turn: s("Working in the background. Keep using your computer.") }], 0.0, None),
        ("done", vec![Face::Line { sign: Sign::Done, text: s("Opened Paint"), button: None, seconds: 0.0 }], 0.0, None),
        ("unsure", vec![Face::Line { sign: Sign::Unsure, text: s("Pressed “Save”, but I could not see it happen"), button: None, seconds: 0.0 }], 0.0, None),
        ("trouble", vec![Face::Line { sign: Sign::Trouble, text: s("Windfall cannot hear you. Windows is not letting apps use the microphone."), button: Some(b("on", "Turn it on", true)), seconds: 0.0 }], 0.0, None),
        ("undone", vec![Face::Line { sign: Sign::Undone, text: s("Put back: 3 files"), button: None, seconds: 0.0 }], 0.0, None),
        ("stopped", vec![Face::Line { sign: Sign::Paused, text: s("Stopped"), button: Some(b("go", "Resume", false)), seconds: f32::INFINITY }], 0.0, None),
        ("answer", vec![Face::Card(Card { title: s("What is on this week?"), text: s("You have **three things** this week:\n\n- **Tuesday 10:00** Dentist, Storgatan 4\n- **Wednesday 13:30** Meeting about the [autumn plan](https://example.com/plan)\n- **Friday** The rent is due, 8 450 kr\n\nThe dentist and the *school meeting* are on the same day, so you may want to move one."), buttons: vec![b("move", "Move the meeting", false)], ..Default::default() })], 0.0, None),
        ("answer-table", vec![Face::Card(Card { title: s("How much did we spend in autumn?"), text: s("## Spent by month\n\n| Month | Food | Travel | In all |\n|---|---|---|---|\n| September | 4 210 | 890 | 5 100 |\n| October | 3 980 | 2 340 | 6 320 |\n| November | 4 455 | 410 | 4 865 |\n\nOctober was the highest because of the train tickets. To see it yourself:\n\n```\n=SUM(B2:B31)\n```\n\n1. Open the sheet *Budget*\n2. Press the last cell"), reply: Some(s("Reply")), ..Default::default() })], 0.0, Some("")),
        ("answer-and-done", vec![Face::Card(Card { title: s("Capital of Peru"), text: s("The capital of Peru is **Lima**, with about 10 million people."), ..Default::default() }), Face::Line { sign: Sign::Done, text: s("Volume up"), button: None, seconds: 0.0 }], 0.0, None),
        ("question", vec![Face::Question(Question { title: s("Send this e-mail?"), about: vec![s("anna.berg@example.com"), s("Rent for January"), s("Hi Anna, the rent for January is paid. All the best")], note: s("It is sent at once, and cannot be called back."), yes: b("y", "Send it", false), no: b("n", "Cancel", false), hint: s("Say “Yes, 47”"), is_serious: true, ..Default::default() })], 2.0, None),
        ("question-mild", vec![Face::Question(Question { title: s("Delete 3 files?"), about: vec![s("Old budget.xlsx"), s("Notes from March.docx"), s("IMG_2041.jpg")], note: s("They go to the Recycle Bin, and you can have them back."), yes: b("y", "Delete them", false), no: b("n", "Cancel", false), hint: s("Say “yes” or “no”"), more: vec![b("all", "Yes to all", false)], ..Default::default() })], 2.0, None),
        ("question-dead", vec![Face::Question(Question { title: s("Run this command?"), about: vec![s("Remove-Item C:\\Temp\\* -Recurse -Force\u{202E}txt.exe")], note: s("It removes files for good."), yes: b("y", "Run it", false), no: b("n", "Cancel", false), is_exact: true, is_serious: true, ..Default::default() })], 0.1, None),
        ("writing", vec![Face::Rest], 0.0, Some("Turn on night light at 21")),
    ]
}

/// Whatever somebody writes or sends: signs in any order, letters of any size, places outside of the text. The released program ends on a panic, so there is to be none.
#[test]
fn nonsense_does_no_harm() {
    const PIECES: [&str; 44] = ["**", "*", "_", "__", "`", "```", "```rust\n", "[", "]", "](", "](https://example.com/a_b)", "(", ")", "|", "\n", "\n\n", "\r\n", "- ", "  - ", "1. ", "99999999999999999999. ", "#", "## ", "\u{202E}", "å", "你好", "👩‍👩‍👧", "\t", "\\", "<b>", ">", "~~", "---", "|---|:-:|\n", " ", "a", "word", "https://example.com/x?y=*z*", "http://user@evil.example", "e\u{301}", "\0", "\u{FEFF}", "&amp;", "!["];
    let mut n = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |most: usize| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; (n % most.max(1) as u64) as usize };
    let g = Gfx::new(true).unwrap();
    let labels = made::labels();
    let mut b = crate::board::Board::new(1.25);
    for i in 0..60_000 {
        let t: String = (0..next(40)).map(|_| PIECES[next(PIECES.len())]).collect();
        let blocks = crate::md::read(&t);
        let _ = (crate::md::plain(&blocks), crate::md::has_links(&blocks), face::as_written(&t));
        if i % 60 != 0 { continue; }
        let mut look = Look::plain(true);
        (look.text, look.is_rtl) = ([1.0, 1.5, 2.25][next(3)], next(2) == 0);
        let f = match next(4) {
            0 => Face::Listening { text: t.clone(), sure: next(90), hint: t.clone() },
            1 => Face::Card(Card { title: t.clone(), text: t.clone(), buttons: vec![Button { id: t.clone(), text: t.clone(), is_first: true }], reply: (next(2) == 0).then(|| t.clone()), ..Default::default() }),
            2 => Face::Question(Question { title: t.clone(), about: vec![t.clone(); next(4)], note: t.clone(), hint: t.clone(), yes: Button { id: "y".into(), text: t.clone(), is_first: false }, is_exact: next(2) == 0, ..Default::default() }),
            _ => Face::Working { doing: t.clone(), done: vec![Step { text: t.clone(), sign: Sign::Trouble }; next(5)], remark: t.clone(), whose_turn: t.clone() },
        };
        let mut c = Cover::default();
        c.show(f, 0.0);
        let show = Show { cover: &c, labels: &labels, now: next(3) as Clock, writing: None, keep_leaf: true, behind: "", picture: None, copied: false, reminds: false };
        if let Some((mut n, mut s)) = face::build(&show, &g, &look) { face::fit(&mut n, &mut s, 300.0 + next(400) as f32, &b.kit(&g, &look)); b.take(n, &g, &look); assert!(s.w > 0.0 && s.h > 0.0 && s.w <= 640.0, "{s:?} of {t:?}"); }
    }
}

/// An answer of twenty pages, and two hundred lines of what was done: laid out while somebody waits.
#[test]
fn much_of_it_is_still_quick() {
    let g = Gfx::new(true).unwrap();
    let look = Look::plain(true);
    let labels = made::labels();
    let long = (0..400).map(|i| format!("- **Line {i}** with some words, a [link](https://example.com/{i}) and more words than there is room for in one line of it")).collect::<Vec<_>>().join("\n");
    let mut c = Cover::default();
    let t = std::time::Instant::now();
    c.show(Face::Card(Card { title: "Long".into(), text: long, ..Default::default() }), 0.0);
    let mut b = crate::board::Board::new(1.5);
    let read = t.elapsed();
    let mut times = Vec::new();
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let show = Show { cover: &c, labels: &labels, now: 1.0, writing: None, keep_leaf: true, behind: "", picture: None, copied: false, reminds: false };
        let (mut n, mut s) = face::build(&show, &g, &look).unwrap();
        face::fit(&mut n, &mut s, 620.0, &b.kit(&g, &look));
        b.take(n, &g, &look);
        times.push(t.elapsed());
    }
    let items = (0..200).map(|i| Item { id: i.to_string(), title: format!("Opened number {i}"), note: format!("“open number {i}”"), when: format!("{:02}:{:02}", i / 60, i % 60), sign: Sign::Done, more: "All of it".into(), buttons: vec![Button { id: "undo".into(), text: "Undo".into(), is_first: false }] }).collect();
    let s = pages::State { panes: vec![Pane { id: "a".into(), title: "Activity".into(), rows: vec![Row { id: "all".into(), title: "Today".into(), control: Control::Items(items), ..Default::default() }], ..Default::default() }], open: "a".into(), ..Default::default() };
    let names = pages::Names { least: "Minimize".into(), most: "Maximize".into(), back: "Restore".into(), close: "Close".into() };
    let mut w = crate::board::Board::new(1.5);
    let mut page = Vec::new();
    for _ in 0..3 { let t = std::time::Instant::now(); let mut n = pages::window(&s, &labels, &names, &look, 940.0, 700.0); w.kit(&g, &look).lay(&mut n, 0.0, 0.0, 940.0, Some(700.0)); w.take(n, &g, &look); page.push(t.elapsed()); }
    println!("NUMBER read {read:?}, laid out {times:?}, a page of 200 {page:?}");
    assert!(times[1].as_millis() < 100 && page[1].as_millis() < 100, "{times:?} {page:?}");
}

/// The first of Windows' own sets of contrast colours.
fn contrast(i: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> Rgba { use windows::Win32::Graphics::Gdi::*; Rgba(match i { COLOR_WINDOW => 0xFF202020, COLOR_HIGHLIGHT => 0xFF8EE3F0, COLOR_HIGHLIGHTTEXT => 0xFF263B50, _ => 0xFFFFFFFF }) }
#[test]
fn every_face() {
    let g = Gfx::new(true).unwrap();
    for (theme, dark, text, rtl) in [("light", false, 1.0, false), ("dark", true, 1.0, false), ("large", false, 2.25, false), ("mirrored", true, 1.0, true), ("contrast", true, 1.0, false)] {
        let mut look = Look::plain(dark);
        (look.text, look.is_rtl) = (text, rtl);
        if theme == "contrast" { look.contrast(contrast); }
        g.forget();
        let labels = made::labels();
        let all: Vec<_> = faces().into_iter().map(|(name, shown, at, typed)| {
            let mut c = Cover::default();
            for f in shown { c.show(f, 0.0); }
            c.seen(true, 0.0);
            let writing = typed.map(|t| Writing { hint: "Reply", is_empty: t.is_empty() });
            let show = Show { cover: &c, labels: &labels, now: at as Clock, writing, keep_leaf: true, behind: if name == "behind" { "Reading" } else { "" }, picture: None, copied: false, reminds: name == "question" };
            let (mut n, mut s) = face::build(&show, &g, &look).unwrap();
            let (moves, scrolls) = (Moves::default(), RefCell::default());
            let typed = Typed(typed.filter(|t| !t.is_empty()).unwrap_or("Reply"));
            let kit = Kit { g: &g, look: &look, scale: 1.5, fields: &typed, moves: &moves, scrolls: &scrolls, hands: Hands::default() };
            face::fit(&mut n, &mut s, 620.0, &kit);
            assert!(s.w <= 600.0 && s.h <= 620.5, "{name} {theme}: {s:?}");
            (name, n, s)
        }).collect();
        // Two columns, each as they come.
        let (mut ys, wide) = ([30.0f32; 2], if text > 1.0 { 650.0 } else { 500.0 });
        let places: Vec<(f32, f32)> = all.iter().map(|(_, _, s)| { let i = (ys[1] < ys[0]) as usize; let at = (30.0 + wide * i as f32, ys[i]); ys[i] += s.h + 34.0; at }).collect();
        let h = ys[0].max(ys[1]) + 10.0;
        sheet(&g, &format!("faces-{theme}"), wide * 2.0 + 20.0, h, 1.5, |dc| {
            let p = Pen { g: &g, dc, look: &look };
            sky(&p, R::new(0.0, 0.0, wide * 2.0 + 20.0, h), dark);
            let (moves, scrolls) = (Moves::default(), RefCell::default());
            for ((name, n, s), (x, y)) in all.iter().zip(places) {
                let typed = Typed(if *name == "writing" { "Turn on night light at 21" } else { "Reply" });
                let kit = Kit { g: &g, look: &look, scale: 1.5, fields: &typed, moves: &moves, scrolls: &scrolls, hands: Hands::default() };
                capsule(&p, x, y, n, s, &kit);
            }
        });
    }
    let _ = Vector2::default();
}

#[test]
fn the_window_and_the_installer() {
    let g = Gfx::new(true).unwrap();
    let names = crate::pages::Names { least: "Minimize".into(), most: "Maximize".into(), back: "Restore".into(), close: "Close".into() };
    let labels = made::labels();
    for (name, look) in [("light", Look::plain(false)), ("dark", Look::plain(true)), ("large", Look { text: 2.0, ..Look::plain(false) })] {
        let fields = Typed("");
        let (moves, scrolls) = (Moves::default(), RefCell::default());
        let mut s = crate::pages::State { panes: made::panes(), open: "general".into(), is_active: true, ..Default::default() };
        s.folds.insert(sub(sub(id("item"), "x"), "2"));
        sheet(&g, &format!("window-{name}"), 1900.0, 1420.0, 1.0, |dc| {
            let p = Pen { g: &g, dc, look: &look };
            p.fill(R::new(0.0, 0.0, 1900.0, 1420.0), 0.0, Rgba(0xFF808890));
            let kit = Kit { g: &g, look: &look, scale: 1.0, fields: &fields, moves: &moves, scrolls: &scrolls, hands: Hands::default() };
            for (i, (open, find)) in [("general", ""), ("activity", ""), ("general", "win")].into_iter().enumerate() {
                (s.open, s.find) = (open.into(), find.into());
                let at = R::new(if i % 2 == 0 { 0.0 } else { 960.0 }, if i < 2 { 0.0 } else { 710.0 }, 940.0, 700.0);
                let mut n = crate::pages::window(&s, &labels, &names, &look, at.w, at.h);
                p.fill(at, 8.0, look.of(Ink::Ground));
                p.shifted(at.x, at.y, || { kit.lay(&mut n, 0.0, 0.0, at.w, Some(at.h)); kit.draw(&n, &p); });
                assert!(n.kids[1].at.bottom() <= at.h + 1.0, "{name} {i}: {:?}", n.kids[1].at);
            }
        });
        sheet(&g, &format!("setup-{name}"), 1720.0, 740.0, 1.0, |dc| {
            let p = Pen { g: &g, dc, look: &look };
            p.fill(R::new(0.0, 0.0, 1720.0, 740.0), 0.0, Rgba(0xFF808890));
            let kit = Kit { g: &g, look: &look, scale: 1.0, fields: &fields, moves: &moves, scrolls: &scrolls, hands: Hands::default() };
            for (i, s) in [made::setup(None, None), made::setup(Some(0.35), None), made::setup(None, Some("The internet went away. What has been fetched is kept, so it goes on from there."))].iter().enumerate() {
                let at = R::new(i as f32 * 575.0, 0.0, 560.0, 656.0);
                let mut n = crate::pages::setup(s, &labels, &names, "", &kit, at.w, at.h);
                p.fill(at, 8.0, look.of(Ink::Ground));
                p.shifted(at.x, at.y, || { kit.lay(&mut n, 0.0, 0.0, at.w, Some(at.h)); let page = scrolls.borrow().get(&id("page")).copied().unwrap_or_default(); assert!(name == "large" || page.most < 0.5, "{name} {i}: {page:?}"); kit.draw(&n, &p); });
            }
        });
    }
}
