//! With the real Office, on a desktop of our own that nobody sees. Runs only with WINDFALL_OFFICE_TESTS=1, and never beside a program of
//! Office that is open already.
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_office::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::core::HSTRING;

fn runs(exe: &str) -> bool {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more { found |= wf_base::text::from_wide(&e.szExeFile).eq_ignore_ascii_case(exe); more = Process32NextW(s, &mut e).is_ok(); }
        let _ = CloseHandle(s);
        found
    }
}
/// On a thread of its own with a desktop of its own. One at a time.
///
/// Every test that starts anything has to go through here, also one that shows nothing: COM keeps the desktop of the first one that a process
/// starts, and puts all later ones there too, whatever desktop their thread is on.
fn hidden(exe: &str, f: impl FnOnce() + Send + 'static) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    if std::env::var_os("WINDFALL_OFFICE_TESTS").is_none() { eprintln!("left out: WINDFALL_OFFICE_TESTS is not set"); return; }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // One that a test before this one had needs a moment to go.
    let from = Instant::now();
    while runs(exe) { if from.elapsed() > Duration::from_secs(15) { eprintln!("left out: {exe} is open here"); return; } std::thread::sleep(Duration::from_millis(200)); }
    let r = std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        unsafe {
            let d = CreateDesktopW(&HSTRING::from(format!("wfOffice{}", std::process::id())), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None).unwrap();
            SetThreadDesktop(d).unwrap();
        }
        f()
    }).unwrap().join();
    if let Err(e) = r { std::panic::resume_unwind(e); }
}
/// Its window is on the desktop of this test and nowhere else. Asked before anything is shown: nothing may appear before the person.
fn is_here(app: &Thing) {
    extern "system" fn collect(h: HWND, all: LPARAM) -> windows::core::BOOL { unsafe { (*(all.0 as *mut Vec<isize>)).push(h.0 as isize); } true.into() }
    let Any::Num(w) = app.get("Hwnd").unwrap() else { panic!() };
    let mut all = Vec::<isize>::new();
    unsafe { let d = GetThreadDesktop(windows::Win32::System::Threading::GetCurrentThreadId()).unwrap(); let _ = EnumDesktopWindows(Some(d), Some(collect), LPARAM(&raw mut all as isize)); }
    assert!(all.contains(&(w as isize)), "it is on another desktop, and would be seen there");
}
fn folder() -> PathBuf { let p = std::env::var_os("WF_OFFICE_FOLDER").map_or_else(|| std::env::temp_dir().join("wf-office-tests"), PathBuf::from); std::fs::create_dir_all(&p).unwrap(); p }
fn t(s: &str) -> Any { Any::Text(s.into()) }
fn n(x: f64) -> Any { Any::Num(x) }
fn thing(a: Any) -> Thing { if let Any::Thing(t) = a { t } else { panic!("not a thing: {a:?}") } }
fn ms(from: Instant) -> f64 { from.elapsed().as_secs_f64() * 1000.0 }

#[test]
fn excel() {
    hidden("EXCEL.EXE", || {
        let stop = Stop::new();
        under(&stop, || {
            let at = Instant::now();
            let x = own("Excel.Application").unwrap();
            eprintln!("own Excel {:.0} ms: {x:?}", ms(at));
            let at = Instant::now();
            let wb = thing(x.get("workbooks").and_then(|w| thing(w).call("add", vec![], vec![])).unwrap());
            eprintln!("Workbooks.Add {:.1} ms: {wb:?}", ms(at));
            let sheet = thing(x.get("ActiveSheet").unwrap());
            // One cell, by a name in any letters.
            let a1 = thing(sheet.call("RANGE", vec![t("A1")], vec![]).unwrap());
            a1.set("value", n(5.0)).unwrap();
            assert!(matches!(a1.get("VALUE2").unwrap(), Any::Num(5.0)), "{:?}", a1.get("Value2"));
            assert!(matches!(a1.value().unwrap(), Any::Num(5.0)));
            eprintln!("{a1:?}");
            // A date comes back as the one that was given.
            let day = wf_base::time::from_local(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0);
            a1.set("Value", Any::Date(day)).unwrap();
            assert!(matches!(a1.get("Value").unwrap(), Any::Date(d) if d == day), "{:?}", a1.get("Value"));
            // A table to one cell takes the room it needs.
            let rows: Vec<Vec<Any>> = (0..1000).map(|r| (0..10).map(|c| if c == 0 { t(&format!("Row {r}")) } else { n((r * c) as f64) }).collect()).collect();
            let at = Instant::now();
            a1.set("Value2", Any::Table(rows)).unwrap();
            eprintln!("10,000 cells written {:.1} ms", ms(at));
            let used = thing(sheet.get("UsedRange").unwrap());
            for _ in 0..3 { let at = Instant::now(); let Any::Table(back) = used.get("Value2").unwrap() else { panic!() }; eprintln!("10,000 cells read {:.1} ms", ms(at)); assert_eq!((back.len(), back[999].len()), (1000, 10)); assert!(matches!(back[999][9], Any::Num(8991.0))); }
            // Constants, by the program, by its lists, by name in an argument.
            assert!(matches!(x.get("xlUp").unwrap(), Any::Num(-4162.0)) && matches!(x.get("msoTrue").unwrap(), Any::Num(-1.0)));
            assert!(matches!(thing(x.get("XlDirection").unwrap()).get("xlDown").unwrap(), Any::Num(-4121.0)));
            let end = thing(a1.call("End", vec![t("xlDown")], vec![]).unwrap());
            assert!(matches!(end.get("Row").unwrap(), Any::Num(1000.0)));
            assert!(matches!(thing(a1.call("End", vec![t("down")], vec![]).unwrap()).get("Row").unwrap(), Any::Num(1000.0)));
            // Where the library only says "anything", the name counts when the text does not do.
            a1.set("HorizontalAlignment", t("xlCenter")).unwrap();
            assert!(matches!(a1.get("HorizontalAlignment").unwrap(), Any::Num(-4108.0)));
            // Arguments by name.
            used.call("Sort", vec![], vec![("Key1".into(), Any::Thing(thing(sheet.call("Range", vec![t("B1")], vec![]).unwrap()))), ("order1".into(), t("xlDescending")), ("Header".into(), t("xlNo"))]).unwrap();
            assert!(matches!(a1.value().unwrap(), Any::Text(s) if s == "Row 999"));
            // Lists: by number, by name, one after the other.
            let sheets = thing(wb.get("Worksheets").unwrap());
            let name = if let Any::Text(s) = sheet.get("Name").unwrap() { s } else { panic!() };
            assert!(matches!(thing(sheets.get("1").unwrap()).get("Name").unwrap(), Any::Text(s) if s == name));
            assert!(matches!(thing(sheets.get(&name).unwrap()).get("Index").unwrap(), Any::Num(1.0)));
            assert!(matches!(thing(wb.call("Worksheets", vec![t(&name)], vec![]).unwrap()).get("Index").unwrap(), Any::Num(1.0)));
            assert_eq!(sheets.each().unwrap().len(), 1);
            let at = Instant::now();
            assert_eq!(thing(sheet.call("Range", vec![t("A1:J100")], vec![]).unwrap()).each().unwrap().len(), 1000);
            eprintln!("1,000 cells one after the other {:.1} ms", ms(at));
            // Faults that say how to go on.
            for e in [sheet.get("Rnage"), sheet.get("Range"), sheet.call("Range", vec![t("nonsense!!")], vec![]), wb.call("Range", vec![t("A1")], vec![]), sheets.get("0"), a1.call("End", vec![t("sideways")], vec![]), used.call("Sort", vec![], vec![("Key".into(), n(1.0))])] { eprintln!("  {}", e.unwrap_err()); }
            eprintln!("  {}", x.set("Version", n(1.0)).unwrap_err());
            eprintln!("  {}", a1.set("Horizontalalignment", t("nowhere")).unwrap_err());
            for q in ["sort", "sort range by column", "export pdf", "remove duplicates", "add a chart", "freeze top row", "bold text"] { let at = Instant::now(); let f = x.find(q, 3); eprintln!("find {q} ({:.1} ms)", ms(at)); for l in f { eprintln!("    {}", wf_base::text::cut(&l, 230)); } }
            for (what, name, is) in [(&sheet, "Name", true), (&sheet, "Range", true), (&sheet, "Delete", false), (&sheet, "PrintOut", false), (&a1, "Find", true), (&a1, "Select", false), (&wb, "SaveAs", false), (&x, "xlUp", true), (&x, "Quit", false), (&x, "GetOpenFilename", false), (&x, "Run", false), (&x, "Intersect", true), (&sheets, "Sheet1", true), (&x, "Nothing", false)] { assert_eq!(what.is_read(name), is, "{name}"); }
            // Kept before the first change.
            assert!(Changes::new(&folder().join("kept")).keep(&sheet, "Delete", false, &[]).is_all());
            let mut times: Vec<f64> = (0..300).map(|i| { let at = Instant::now(); let c = thing(sheet.call("Range", vec![t("C3")], vec![]).unwrap()); c.set("Value2", n(i as f64)).unwrap(); ms(at) }).collect();
            times.sort_by(f64::total_cmp);
            eprintln!("Range(x).Value2 = y: {:.3} ms in the middle", times[150]);
            // While it runs, the running one is found: the very one, by its table and by its window.
            is_here(&x);
            x.set("Visible", Any::Bool(true)).unwrap();
            for _ in 0..3 { let at = Instant::now(); let (same, new) = Thing::open("Excel.Application").unwrap(); let v = same.get("Name").unwrap(); eprintln!("attach and first answer {:.2} ms: {v:?}, new {new}", ms(at)); assert!(!new); }
            let Any::Num(w) = x.get("Hwnd").unwrap() else { panic!() };
            for _ in 0..3 { let at = Instant::now(); let app = Thing::of_window(w as isize).unwrap(); eprintln!("by its window {:.2} ms: {app:?}", ms(at)); }
        });
        let at = Instant::now();
        while runs("EXCEL.EXE") { assert!(at.elapsed() < Duration::from_secs(12), "it did not go"); std::thread::sleep(Duration::from_millis(50)); }
        eprintln!("gone after {:.0} ms", ms(at));
    });
}

/// One that was started for a question and never shown goes when it is let go of, and a file that is opened has its macros switched off for
/// that long only.
#[test]
fn given_and_marked() {
    hidden("EXCEL.EXE", || {
        let stop = Stop::new();
        under(&stop, || {
            let (x, new) = Thing::open("Excel.Application").unwrap();
            assert!(new);
            is_here(&x);
            let marked = folder().join("marked.xlsx");
            std::fs::write(&marked, workbook(&[("One".into(), vec![vec!["A".into()], vec![wf_base::json::Json::Int(7)]])]).unwrap()).unwrap();
            std::fs::write(folder().join("marked.xlsx:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
            x.set("DisplayAlerts", Any::Bool(false)).unwrap();
            x.set("AutomationSecurity", n(1.0)).unwrap();
            let books = thing(x.get("Workbooks").unwrap());
            let at = Instant::now();
            let wb = thing(books.call("Open", vec![t(&marked.to_string_lossy().replace('\\', "/"))], vec![]).unwrap());
            eprintln!("a marked file opened {:.0} ms: {wb:?}", ms(at));
            assert!(matches!(x.get("AutomationSecurity").unwrap(), Any::Num(1.0)), "{:?}", x.get("AutomationSecurity"));
            assert!(matches!(thing(thing(wb.get("ActiveSheet").unwrap()).call("Range", vec![t("A2")], vec![]).unwrap()).value().unwrap(), Any::Num(7.0)));
            // Not there, and a name without a folder: the words of the program, and the setting stands as before.
            eprintln!("  {}\n  {}", books.call("Open", vec![t("C:/no such folder/a.xlsx")], vec![]).unwrap_err(), books.call("Open", vec![t("no such.xlsx")], vec![]).unwrap_err());
            assert!(matches!(x.get("AutomationSecurity").unwrap(), Any::Num(1.0)));
            wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
            // In Protected View, and let out of it: the setting is put there for that moment, and stands as before.
            match thing(x.get("ProtectedViewWindows").unwrap()).call("Open", vec![t(&marked.to_string_lossy())], vec![]).map(thing) {
                Ok(view) => {
                    let wb = thing(view.call("Edit", vec![], vec![]).unwrap());
                    eprintln!("let out of Protected View: {wb:?}");
                    assert!(matches!(x.get("AutomationSecurity").unwrap(), Any::Num(1.0)));
                    assert!(matches!(thing(thing(wb.get("ActiveSheet").unwrap()).call("Range", vec![t("A2")], vec![]).unwrap()).value().unwrap(), Any::Num(7.0)));
                    wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
                }
                Err(e) => eprintln!("no Protected View here: {e}"),
            }
        });
        let at = Instant::now();
        let_go(&Left::default());
        while runs("EXCEL.EXE") { assert!(at.elapsed() < Duration::from_secs(12), "it did not go"); std::thread::sleep(Duration::from_millis(50)); }
        eprintln!("gone after {:.0} ms", ms(at));
    });
}

#[test]
fn speed() {
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        let wb = thing(x.get("Workbooks").and_then(|w| thing(w).call("Add", vec![], vec![])).unwrap());
        is_here(&x);
        x.set("Visible", Any::Bool(true)).unwrap();
        let sheet = thing(wb.get("ActiveSheet").unwrap());
        let one = || {
            let cell = thing(sheet.call("Range", vec![t("C3")], vec![]).unwrap());
            let time = |what: &str, f: &dyn Fn()| { let mut all: Vec<f64> = (0..400).map(|_| { let at = Instant::now(); f(); ms(at) }).collect(); all.sort_by(f64::total_cmp); eprintln!("  {what}: {:.3} ms in the middle, best {:.3}", all[200], all[0]); };
            time("read", &|| { cell.get("Value2").unwrap(); });
            time("write", &|| { cell.set("Value2", n(1.0)).unwrap(); });
            time("range", &|| { sheet.call("Range", vec![t("C3")], vec![]).unwrap(); });
            time("active sheet and its name (kind asked)", &|| { thing(x.get("ActiveSheet").unwrap()).get("Name").unwrap(); });
        };
        eprintln!("without a stop"); one();
        eprintln!("under a stop"); under(&Stop::new(), one);
        let at = Instant::now(); for _ in 0..100 { under(&Stop::new(), || ()); } eprintln!("under itself {:.3} ms", ms(at) / 100.0);
        for _ in 0..4 { let at = Instant::now(); let (a, _) = Thing::open("Excel.Application").unwrap(); a.get("Name").unwrap(); eprintln!("attach {:.2}", ms(at)); }
    });
    std::thread::sleep(Duration::from_secs(6));
}

#[test]
fn word() {
    hidden("WINWORD.EXE", || {
        let folder = folder();
        let at = Instant::now();
        let w = own("word").unwrap();
        eprintln!("own Word {:.0} ms: {w:?}", ms(at));
        let doc = thing(thing(w.get("Documents").unwrap()).call("Add", vec![], vec![]).unwrap());
        let content = thing(doc.get("Content").unwrap());
        content.set("Text", t("Before.")).unwrap();
        let text = || if let Any::Text(s) = thing(doc.get("Content").unwrap()).get("Text").unwrap() { s } else { panic!() };
        // What two scripts do is taken back whole, and not when somebody has written on.
        let _ = std::fs::remove_dir_all(folder.join("kept"));
        let mut c = Changes::new(&folder.join("kept"));
        under(&Stop::new(), || {
            for i in 0..20 { let r = thing(doc.get("Content").unwrap()); assert!(c.keep(&r, "InsertAfter", false, &[]).is_all()); c.step(&r, "InsertAfter", false, &[], || r.call("InsertAfter", vec![t(&format!("\rLine {i}"))], vec![])).unwrap(); if i == 9 { c.settle(); } }
            assert_eq!(c.end().len(), 1);
        });
        assert!(text().contains("Line 19"));
        is_here(&thing(w.get("ActiveWindow").unwrap()));
        w.set("Visible", Any::Bool(true)).unwrap();
        content.call("InsertAfter", vec![t(" theirs")], vec![]).unwrap();
        let after = text();
        let u = undo(&folder.join("kept"), &folder, &Stop::new());
        eprintln!("{u:?}");
        assert!(matches!(&u[..], [(_, Undone::Beside(p, Why::Newer))] if p.is_file()));
        assert_eq!(text(), after);
        let _ = std::fs::remove_dir_all(folder.join("kept"));
        let mut c = Changes::new(&folder.join("kept"));
        under(&Stop::new(), || { for i in 0..3 { let r = thing(doc.get("Content").unwrap()); c.step(&r, "InsertAfter", false, &[], || r.call("InsertAfter", vec![t(&format!("\rMore {i}"))], vec![])).unwrap(); } c.end(); });
        let u = undo(&folder.join("kept"), &folder, &Stop::new());
        assert!(matches!(&u[..], [(_, Undone::Whole)]), "{u:?}");
        assert_eq!(text(), after);
        content.set("Text", t("Before.")).unwrap();
        let paragraphs = thing(doc.get("Paragraphs").unwrap());
        let first = thing(paragraphs.each().unwrap().remove(0));
        first.set("Alignment", t("center")).unwrap();
        assert!(matches!(first.get("Alignment").unwrap(), Any::Num(1.0)));
        let font = thing(thing(first.get("Range").unwrap()).get("Font").unwrap());
        font.set("Bold", Any::Bool(true)).unwrap();
        font.set("Size", n(10.5)).unwrap();
        assert!(matches!(font.get("Size").unwrap(), Any::Num(10.5)));
        eprintln!("{first:?} {font:?} {doc:?} {:?}", w.get("AutomationSecurity"));
        let pdf = folder.join("word.pdf");
        let docx = folder.join("word.docx");
        for f in [&pdf, &docx] { let _ = std::fs::remove_file(f); }
        doc.call("SaveAs2", vec![t(&docx.to_string_lossy())], vec![]).unwrap();
        doc.call("ExportAsFixedFormat", vec![t(&pdf.to_string_lossy()), t("wdExportFormatPDF")], vec![]).unwrap();
        assert!(pdf.is_file() && docx.is_file());
        for q in ["page number footer", "replace text", "insert table", "heading style", "export pdf", "margins"] { let at = Instant::now(); let f = w.find(q, 4); eprintln!("find {q} ({:.1} ms)", ms(at)); for l in f { eprintln!("    {}", wf_base::text::cut(&l, 200)); } }
        for e in [doc.get("Contents"), w.get("Dokuments"), doc.call("SaveAs", vec![t("Z:\\nowhere\\x.docx")], vec![])] { eprintln!("  {}", e.unwrap_err()); }
    });
}

#[test]
fn powerpoint() {
    hidden("POWERPNT.EXE", || {
        let at = Instant::now();
        let p = own("PowerPoint.Application").unwrap();
        eprintln!("own PowerPoint {:.0} ms: {p:?}", ms(at));
        let deck = thing(thing(p.get("Presentations").unwrap()).call("Add", vec![], vec![("WithWindow".into(), Any::Bool(false))]).unwrap());
        let slide = thing(thing(deck.get("Slides").unwrap()).call("Add", vec![n(1.0), t("ppLayoutText")], vec![]).unwrap());
        let shapes = thing(slide.get("Shapes").unwrap());
        let title = thing(shapes.get("1").unwrap());
        thing(thing(title.get("TextFrame").unwrap()).get("TextRange").unwrap()).set("Text", t("Hello åäö")).unwrap();
        assert_eq!(shapes.each().unwrap().len(), 2);
        eprintln!("{title:?} {slide:?}");
        assert!(Changes::new(&folder().join("kept")).keep(&title, "Delete", false, &[]).is_all());
        let pptx = folder().join("deck.pptx");
        let _ = std::fs::remove_file(&pptx);
        deck.call("SaveAs", vec![t(&pptx.to_string_lossy())], vec![]).unwrap();
        for q in ["add picture to slide", "add table", "slide transition", "notes"] { for l in p.find(q, 3) { eprintln!("    {}", wf_base::text::cut(&l, 200)); } }
    });
}

/// A program that stands still with a question, one that is being written in, and a stop in the middle of both.
#[test]
fn standing_still() {
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        let wb = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap());
        let sheet = thing(wb.get("ActiveSheet").unwrap());
        let cell = thing(sheet.call("Range", vec![t("A1")], vec![]).unwrap());
        cell.set("Value2", n(1.0)).unwrap();
        is_here(&x);
        x.set("Visible", Any::Bool(true)).unwrap();
        x.set("DisplayAlerts", Any::Bool(true)).unwrap();
        // Nobody can answer here: the line fails by itself, with the question in it.
        let at = Instant::now();
        let seen = std::thread::spawn(move || { while at.elapsed() < Duration::from_secs(6) { if let Some(q) = asks() { return (ms(at), q); } std::thread::sleep(Duration::from_millis(20)); } (0.0, String::new()) });
        let e = under(&Stop::new(), || wb.call("Close", vec![], vec![])).unwrap_err();
        eprintln!("after {:.0} ms: {e}", ms(at));
        let (when, q) = seen.join().unwrap();
        eprintln!("asked at {when:.0} ms: {q}");
        assert!(e.contains('[') && q.contains('['));
        // While the box is open: a stop is heard at once.
        for _ in 0..3 {
            let stop = Stop::new();
            let (s, set) = (stop.clone(), std::sync::Arc::new(std::sync::Mutex::new(Instant::now())));
            let when = set.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(400)); *when.lock().unwrap() = Instant::now(); s.set(); });
            let r = under(&stop, || wb.call("Close", vec![], vec![]));
            let took = ms(*set.lock().unwrap());
            eprintln!("free {took:.1} ms after the stop: {:?}", r.as_ref().map(|_| ()));
            assert!(r.is_err() && took < 40.0);
        }
    });
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        let wb = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap());
        is_here(&x);
        x.set("Visible", Any::Bool(true)).unwrap();
        let cell = thing(thing(wb.get("ActiveSheet").unwrap()).call("Range", vec![t("A1")], vec![]).unwrap());
        // Somebody writes in a cell: F2 to the sheet itself.
        let Any::Num(w) = x.get("Hwnd").unwrap() else { panic!() };
        use windows::Win32::UI::WindowsAndMessaging::*;
        extern "system" fn find(h: HWND, to: LPARAM) -> windows::core::BOOL { let mut b = [0u16; 32]; let k = unsafe { GetClassNameW(h, &mut b) }; if String::from_utf16_lossy(&b[..k as usize]) == "EXCEL7" { unsafe { *(to.0 as *mut HWND) = h }; return false.into(); } true.into() }
        let mut pane = HWND::default();
        let _ = unsafe { EnumChildWindows(Some(HWND(w as isize as _)), Some(find), LPARAM(&raw mut pane as isize)) };
        // An Office that is not signed in asks for that as soon as it is shown.
        extern "system" fn boxes(h: HWND, _: LPARAM) -> windows::core::BOOL { let mut b = [0u16; 32]; let k = unsafe { GetClassNameW(h, &mut b) }; if String::from_utf16_lossy(&b[..k as usize]) == "NUIDialog" { let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }; } true.into() }
        for _ in 0..12 { std::thread::sleep(Duration::from_millis(250)); let _ = unsafe { EnumWindows(Some(boxes), LPARAM(0)) }; }
        let _ = unsafe { PostMessageW(Some(pane), WM_KEYDOWN, WPARAM(0x71), LPARAM(1)) };
        std::thread::sleep(Duration::from_millis(500));
        let stop = Stop::new();
        let s = stop.clone();
        let (at, h) = (Instant::now(), std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(1500)); let q = asks(); let at = Instant::now(); s.set(); (at, q) }));
        let r = under(&stop, || cell.set("Value2", n(2.0)));
        let end = Instant::now();
        eprintln!("written in, set gave {r:?} after {:.0} ms", ms(at));
        let (when, q) = h.join().unwrap();
        if r.is_err() { eprintln!("free {:.1} ms after the stop; it said: {q:?}", end.saturating_duration_since(when).as_secs_f64() * 1000.0); }
        // Written to the end: it goes on.
        let p = pane.0 as isize;
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(600)); let _ = unsafe { PostMessageW(Some(HWND(p as _)), WM_KEYDOWN, WPARAM(0x1B), LPARAM(1)) }; });
        let at = Instant::now();
        let r = under(&Stop::new(), || cell.set("Value2", n(3.0)));
        eprintln!("after Escape: {r:?} after {:.0} ms", ms(at));
    });
}

/// Parts that live in our own process: on a thread of their own, so that a stop is heard there as well.
#[test]
fn parts_of_windows() {
    hidden("no such program.exe", || {
        let at = Instant::now();
        let (d, new) = Thing::open("Scripting.Dictionary").unwrap();
        eprintln!("a part of Windows {:.1} ms", ms(at));
        assert!(new && at.elapsed() < Duration::from_secs(5));
        d.call("Add", vec![t("a"), n(1.0)], vec![]).unwrap();
        d.set("b", n(2.0)).unwrap();
        assert!(matches!(d.get("Count").unwrap(), Any::Num(2.0)) && matches!(d.get("b").unwrap(), Any::Num(2.0)), "{:?}", d.get("b"));
        eprintln!("{d:?} {:?} {}", d.each(), d.get("Conut").unwrap_err());
        assert!(matches!(d.get("Count").unwrap(), Any::Num(2.0)));
        assert!(d.is_read("Exists") && d.is_read("Items") && !d.is_read("RemoveAll"));
        let (sh, _) = Thing::open("WScript.Shell").unwrap();
        let stop = Stop::new();
        let s = stop.clone();
        let h = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(500)); let at = Instant::now(); s.set(); at });
        let r = under(&stop, || sh.call("Run", vec![t("ping -n 6 127.0.0.1"), n(0.0), Any::Bool(true)], vec![]));
        let end = Instant::now();
        eprintln!("free {:.1} ms after the stop: {r:?}", (end - h.join().unwrap()).as_secs_f64() * 1000.0);
        assert!(r.is_err());
        let e = Thing::open("Exel.Application").unwrap_err();
        eprintln!("{e}");
        assert!(e.contains("Excel.Application"));
        eprintln!("{}", Thing::open("Nothing of the kind").unwrap_err());
    });
}

// ---- files that the real Office wrote, read without it

/// The reader process of the tests, built beside them.
fn reader() -> bool { let here = std::env::current_exe().unwrap(); let p = here.ancestors().map(|a| a.join("examples/reader.exe")).find(|p| p.exists()); p.map(reader_is).is_some() }
/// Read, with how long it took, and everything in it that should be there.
fn has(f: &std::path::Path, all: &[&str]) {
    let at = Instant::now();
    let r = text_of(f, 2_000_000, &Stop::new());
    let took = ms(at);
    let t = r.unwrap_or_else(|e| panic!("{}: {e}", f.display()));
    eprintln!("{:<28} {took:>7.1} ms {:>8} letters of {} KB", f.file_name().unwrap().to_string_lossy(), t.chars().count(), std::fs::metadata(f).unwrap().len() / 1024);
    for w in all { assert!(t.contains(w), "{}: {w:?} is not in it:\n{}", f.display(), t.chars().take(3000).collect::<String>()); }
}
fn save(doc: &Thing, how: &str, f: &std::path::Path, format: Any) { let _ = std::fs::remove_file(f); doc.call(how, vec![t(&f.to_string_lossy()), format], vec![]).unwrap(); }

#[test]
fn files_of_word() {
    hidden("WINWORD.EXE", || {
        assert!(reader());
        let folder = folder();
        let w = own("word").unwrap();
        let doc = thing(thing(w.get("Documents").unwrap()).call("Add", vec![], vec![]).unwrap());
        let content = thing(doc.get("Content").unwrap());
        let words = "The quick brown fox jumps over the lazy dog while räksmörgås är gott på en måndag. ";
        let mut all = String::from("The first heading\r");
        for i in 0..600 { all += &format!("Paragraph {i}. {}\r", words.repeat(6)); }
        content.set("Text", t(&all)).unwrap();
        let first = thing(thing(doc.get("Paragraphs").unwrap()).call("Item", vec![n(1.0)], vec![]).unwrap());
        first.set("Style", t("Heading 1")).or_else(|_| first.set("Style", n(-2.0))).unwrap();
        let end = || { let r = thing(doc.call("Range", vec![], vec![]).unwrap()); r.call("Collapse", vec![n(0.0)], vec![]).unwrap(); r };
        let table = thing(thing(doc.get("Tables").unwrap()).call("Add", vec![Any::Thing(end()), n(2.0), n(3.0)], vec![]).unwrap());
        for (r, c, v) in [(1.0, 1.0, "Vara"), (1.0, 2.0, "Antal"), (1.0, 3.0, "Pris"), (2.0, 1.0, "Äpplen"), (2.0, 2.0, "12"), (2.0, 3.0, "4,50 €")] { thing(thing(table.call("Cell", vec![n(r), n(c)], vec![]).unwrap()).get("Range").unwrap()).set("Text", t(v)).unwrap(); }
        let two = thing(thing(thing(doc.get("Paragraphs").unwrap()).call("Item", vec![n(2.0)], vec![]).unwrap()).get("Range").unwrap());
        thing(doc.get("Footnotes").unwrap()).call("Add", vec![Any::Thing(two.clone())], vec![("Text".into(), t("Said below."))]).unwrap();
        thing(doc.get("Comments").unwrap()).call("Add", vec![Any::Thing(two), t("Is this so?")], vec![]).unwrap();
        let section = thing(thing(doc.get("Sections").unwrap()).call("Item", vec![n(1.0)], vec![]).unwrap());
        thing(thing(thing(section.get("Headers").unwrap()).call("Item", vec![n(1.0)], vec![]).unwrap()).get("Range").unwrap()).set("Text", t("On every page")).unwrap();
        let pages = doc.call("ComputeStatistics", vec![t("wdStatisticPages")], vec![]).unwrap();
        eprintln!("{pages:?} pages");
        let f = |n: &str| folder.join(n);
        let common = ["The first heading", "Paragraph 0. The quick brown fox", "Paragraph 599.", "räksmörgås är gott", "Äpplen", "4,50 €"];
        for (name, format) in [("w.docx", "wdFormatXMLDocument"), ("w.doc", "wdFormatDocument97"), ("w.rtf", "wdFormatRTF"), ("w.odt", "wdFormatOpenDocumentText"), ("w.htm", "wdFormatFilteredHTML"), ("w.mht", "wdFormatWebArchive"), ("w.txt", "wdFormatText"), ("w.pdf", "wdFormatPDF")] {
            save(&doc, "SaveAs2", &f(name), t(format));
        }
        doc.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        for name in ["w.docx", "w.odt"] { has(&f(name), &common); has(&f(name), &["# The first heading\n", "Vara\tAntal\tPris\nÄpplen\t12\t4,50 €", "Said below.", "Is this so?", "On every page"][..if name == "w.docx" { 5 } else { 4 }]); }
        for name in ["w.rtf", "w.htm", "w.mht", "w.txt", "w.pdf", "w.doc", "w.doc"] { has(&f(name), &common); }
        for name in ["w.rtf", "w.htm"] { has(&f(name), &["Vara\tAntal\tPris\nÄpplen\t12\t4,50 €"]); }
    });
}

#[test]
fn files_of_excel() {
    hidden("EXCEL.EXE", || {
        assert!(reader());
        let folder = folder();
        let x = own("excel").unwrap();
        let wb = thing(x.get("workbooks").and_then(|w| thing(w).call("add", vec![], vec![])).unwrap());
        let sheet = thing(x.get("ActiveSheet").unwrap());
        sheet.set("Name", t("Första")).unwrap();
        let cell = |a: &str| thing(sheet.call("Range", vec![t(a)], vec![]).unwrap());
        let day = wf_base::time::from_local(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0);
        cell("A1").set("Value", Any::Table(vec![vec![t("Vara"), t("Pris"), t("Dag"), t("Tid"), t("Finns")], vec![t("Äpplen; röda, \"fina\""), n(4.5), Any::Date(day), Any::Date(day + 33_300_000.0), Any::Bool(true)], vec![t("007"), n(1200.0), Any::Date(day + 86_400_000.0), Any::Nothing, Any::Bool(false)]])).unwrap();
        cell("A3").set("NumberFormat", t("@")).unwrap();
        cell("A3").set("Value", t("007")).unwrap();
        cell("D2").set("NumberFormat", t("yyyy-mm-dd hh:mm")).unwrap();
        cell("B4").set("Formula", t("=SUM(B2:B3)")).unwrap();
        cell("C4").set("Formula", t("=1/0")).unwrap();
        cell("D4").set("Value", n(1.25)).unwrap(); cell("D4").set("NumberFormat", t("[h]:mm:ss")).unwrap();
        cell("E4").set("Value", n(0.25)).unwrap(); cell("E4").set("NumberFormat", t("0%")).unwrap();
        let more = thing(thing(x.get("Worksheets").unwrap()).call("Add", vec![], vec![("After".into(), Any::Thing(sheet.clone()))]).unwrap());
        more.set("Name", t("Second & last")).unwrap();
        thing(more.call("Range", vec![t("C5")], vec![]).unwrap()).set("Value", t("far")).unwrap();
        sheet.call("Activate", vec![], vec![]).unwrap();
        let f = |n: &str| folder.join(n);
        x.set("DisplayAlerts", Any::Bool(false)).unwrap();
        for (name, format) in [("x.xlsx", "xlOpenXMLWorkbook"), ("x.xls", "xlExcel8"), ("x.xlsb", "xlExcel12"), ("x.ods", "xlOpenDocumentSpreadsheet"), ("x.htm", "xlHtml"), ("x.csv", "xlCSVUTF8"), ("xm.txt", "xlUnicodeText")] { save(&wb, "SaveAs", &f(name), t(format)); }
        wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        let rows = |name: &str, sheet: Option<&str>| { let (names, rows) = table_of(&f(name), sheet, &Stop::new()).unwrap_or_else(|e| panic!("{name}: {e}")); (names, rows.into_iter().map(|r| wf_base::json::Json::List(r).to_string()).collect::<Vec<_>>()) };
        let want = [r#"["Vara","Pris","Dag","Tid","Finns"]"#, r#"["Äpplen; röda, \"fina\"",4.5,"2026-12-30","2026-12-30T09:15:00",true]"#, r#"["007",1200,"2026-12-31",null,false]"#, r##"[null,1204.5,"#DIV/0!","30:00:00",0.25]"##];
        for name in ["x.xlsx", "x.ods"] {
            let (names, all) = rows(name, None);
            assert_eq!(names[0], "Första"); assert!(names[1].starts_with("Second"));
            assert_eq!(all[..3], want[..3], "{name}");
            eprintln!("{name}: {}", all[3]);
            assert_eq!(rows(name, Some(&names[1].to_uppercase())).1, ["[]", "[]", "[]", "[]", r#"[null,null,"far"]"#]);
        }
        assert_eq!(rows("x.xlsx", None).1, want);
        for name in ["x.csv", "xm.txt"] { eprintln!("{name}: {:?}", rows(name, None)); }
        for name in ["x.xlsx", "x.ods", "x.xls", "x.xlsb", "x.csv"] { has(&f(name), &["Vara", "Äpplen; röda", "1200"]); }
        for name in ["x.xls", "x.xlsb"] { let (names, all) = rows(name, None); assert_eq!((names, all), (vec!["Första".to_string(), "Second & last".to_string()], want.map(String::from).to_vec()), "{name}"); assert_eq!(rows(name, Some("second & LAST")).1[4], r#"[null,null,"far"]"#); }
    });
}

#[test]
fn files_of_powerpoint() {
    hidden("POWERPNT.EXE", || {
        assert!(reader());
        let folder = folder();
        let p = own("powerpoint").unwrap();
        let show = thing(thing(p.get("Presentations").unwrap()).call("Add", vec![Any::Bool(false)], vec![]).unwrap());
        let slides = thing(show.get("Slides").unwrap());
        for i in 1..=2 {
            let s = thing(slides.call("Add", vec![n(i as f64), t("ppLayoutText")], vec![]).unwrap());
            let shapes = thing(s.get("Shapes").unwrap());
            for (k, words) in [(1.0, format!("Rubrik {i}")), (2.0, "En punkt\rEn till å ä ö".to_string())] { thing(thing(thing(shapes.call("Item", vec![n(k)], vec![]).unwrap()).get("TextFrame").unwrap()).get("TextRange").unwrap()).set("Text", t(&words)).unwrap(); }
            let notes = thing(thing(thing(s.get("NotesPage").unwrap()).get("Shapes").unwrap()).get("Placeholders").unwrap());
            thing(thing(thing(notes.call("Item", vec![n(2.0)], vec![]).unwrap()).get("TextFrame").unwrap()).get("TextRange").unwrap()).set("Text", t(&format!("Sagt till {i}"))).unwrap();
        }
        let f = |n: &str| folder.join(n);
        for (name, format) in [("p.pptx", "ppSaveAsOpenXMLPresentation"), ("p.ppt", "ppSaveAsPresentation"), ("p.odp", "ppSaveAsOpenDocumentPresentation"), ("p.pdf", "ppSaveAsPDF")] { save(&show, "SaveAs", &f(name), t(format)); }
        show.call("Close", vec![], vec![]).unwrap();
        has(&f("p.pptx"), &["## Slide 1\nRubrik 1\nEn punkt\nEn till å ä ö\nNotes: Sagt till 1", "## Slide 2\nRubrik 2"]);
        has(&f("p.odp"), &["## Slide 1\nRubrik 1", "En till å ä ö", "Notes: Sagt till 2"]);
        has(&f("p.pdf"), &["[Page 2]\nRubrik 2", "En till å ä ö"]);
        has(&f("p.ppt"), &["Rubrik 1", "En till å ä ö"]);
    });
}

fn rows(t: &str) -> Vec<Vec<wf_base::json::Json>> { wf_base::json::Json::parse(t).unwrap().list().iter().map(|r| r.list().to_vec()).collect() }
/// Opened the strict way: a file with a fault in it is an error then, and not mended in silence.
fn opened(x: &Thing, f: &std::path::Path) -> Result<Thing, String> { thing(x.get("Workbooks").unwrap()).call("Open", vec![t(&f.to_string_lossy())], vec![("CorruptLoad".into(), t("xlNormalLoad"))]).map(thing) }

#[test]
fn workbooks_of_ours() {
    hidden("EXCEL.EXE", || {
        let folder = folder();
        let x = own("excel").unwrap();
        x.set("DisplayAlerts", Any::Bool(false)).unwrap();
        let f = |n: &str| folder.join(n);
        // A fault is told: else the rest of this would say nothing.
        let bad = String::from_utf8_lossy(&workbook(&[("a".into(), rows("[[1]]"))]).unwrap()).len();
        assert!(bad > 500);
        let all = "SUM(A2:A3) AVERAGE(A2:A3) COUNTBLANK(A2:A3) IFS(A2>1,2,TRUE,3) IFERROR(A2,1) IFNA(A2,1) ROUND(1.5,0) MOD(5,3) VLOOKUP(1,A2:B3,2) XLOOKUP(1,A2:A3,B2:B3) INDEX(A2:B3,1,1) MATCH(1,A2:A3,0) XMATCH(1,A2:A3) SUMIFS(A2:A3,B2:B3,1) MAXIFS(A2:A3,B2:B3,1) SUBTOTAL(9,A2:A3) TODAY() PI() RANDBETWEEN(1,2) DATE(2026,1,2) DATEDIF(1,2,\"d\") DAYS(2,1) EOMONTH(1,2) ISOWEEKNUM(1) NETWORKDAYS(1,2) NETWORKDAYS.INTL(1,2) WORKDAY.INTL(1,2) TEXT(1,\"0.0\") TEXTJOIN(\",\",TRUE,A2:A3) CONCAT(A2:A3) SWITCH(1,1,2,3) CHOOSE(1,2) ROW() ADDRESS(1,1) OFFSET(A1,1,1) TRANSPOSE(A2) PMT(0.1,3,100) IRR(A2:A3) LOG10(10) CEILING(1.5,1) CEILING.MATH(1.5) TRUNC(1.5) HYPERLINK(\"https://example.com\",\"x\") STDEV.S(A2:A3) PERCENTILE.INC(A2:A3,0.5) RANK.EQ(1,A2:A3) NORM.DIST(1,2,3,TRUE) ERROR.TYPE(A2) XOR(TRUE) NUMBERVALUE(\"1\") UNICHAR(65) AGGREGATE(9,4,A2:A3) SUMPRODUCT(A2:A3,B2:B3) F.DIST(1,2,3,TRUE) CEILING.PRECISE(1.5) ISO.CEILING(1.5) NA() FORMULATEXT(A1) ISFORMULA(A1) RRI(1,2,3) BASE(7,2) DECIMAL(\"11\",2) ARABIC(\"IV\") COMBINA(4,3) SHEET() SHEETS() NOPE(1) SUM(Other!A1,'Other'!A:A) A1&\"å\"";
        let formulas: Vec<Vec<wf_base::json::Json>> = all.split_inclusive(") ").map(|f| vec![wf_base::json::Json::from(format!("={}", f.trim()))]).collect();
        let b = workbook(&[("First".into(), rows(r#"[["Name","Price","Day","At","Long"],["Äpplen <&>",4.5,"2026-12-30","2026-12-30T09:15:00","26:30:00"],["Two\nlines",3,"1900-01-01","1999-12-31T23:59:59","09:05:00"],["All","=SUM(B2:B3)","=cmd|' /c calc'!A1","_x0041_",null]]"#)), ("Other".into(), rows("[[1,2]]")), ("Formulas".into(), formulas.clone())]).unwrap();
        std::fs::write(f("ours.xlsx"), &b).unwrap();
        let wb = opened(&x, &f("ours.xlsx")).unwrap();
        let sheet = |wb: &Thing, n: &str| thing(wb.call("Worksheets", vec![t(n)], vec![]).unwrap());
        let one = sheet(&wb, "First");
        let cell = |s: &Thing, a: &str| thing(s.call("Range", vec![t(a)], vec![]).unwrap());
        let of = |s: &Thing, a: &str, p: &str| cell(s, a).get(p).unwrap();
        let day = |y, m, d, h, min, s| wf_base::time::from_local(y, m, d, h, min, s, 0.0);
        eprintln!("{:?} {:?} {:?} {:?}", of(&one, "C2", "Text"), of(&one, "D2", "Text"), of(&one, "E2", "Text"), of(&one, "E3", "Text"));
        assert!(matches!(of(&one, "C2", "Value"), Any::Date(d) if d == day(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0)) && matches!(of(&one, "D3", "Value"), Any::Date(d) if d == day(1999.0, 12.0, 31.0, 23.0, 59.0, 59.0)));
        assert!(matches!(of(&one, "E2", "Text"), Any::Text(s) if s == "26:30:00") && matches!(of(&one, "B4", "Value"), Any::Num(7.5)) && matches!(of(&one, "C4", "HasFormula"), Any::Bool(false)) && matches!(of(&one, "D4", "Value"), Any::Text(s) if s == "_x0041_"));
        assert!(matches!(thing(of(&one, "A1", "Font")).get("Bold"), Ok(Any::Bool(true))) && matches!(thing(of(&one, "A2", "Font")).get("Bold"), Ok(Any::Bool(false))));
        let window = thing(x.get("ActiveWindow").unwrap());
        assert!(matches!(window.get("FreezePanes"), Ok(Any::Bool(true))) && matches!(window.get("SplitRow"), Ok(Any::Num(1.0))));
        let third = sheet(&wb, "Formulas");
        let mut odd = Vec::new();
        for (i, g) in formulas.iter().enumerate() { let a = format!("A{}", i + 1); let (h, v) = (of(&third, &a, "Formula"), of(&third, &a, "Text")); if !matches!(&h, Any::Text(h) if h == g[0].text()) || matches!(&v, Any::Text(v) if v.contains("#NAM")) { odd.push(format!("{} -> {h:?} {v:?}", g[0].text())); } }
        eprintln!("formulas that Excel sees otherwise: {odd:#?}");
        assert!(odd.iter().all(|o| o.starts_with("=NOPE") || o.starts_with("=SUM(Other!A1,'")), "{odd:#?}");
        wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();

        // One of Excel's own with much in it, and rows put into it.
        let wb = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap());
        let s = thing(x.get("ActiveSheet").unwrap());
        s.set("Name", t("Sales & more")).unwrap();
        cell(&s, "A1").set("Value", Any::Table(vec![vec![t("Day"), t("Sum"), t("Who")], vec![Any::Date(day(2026.0, 1.0, 1.0, 0.0, 0.0, 0.0)), n(10.0), t("A")], vec![Any::Date(day(2026.0, 1.0, 2.0, 0.0, 0.0, 0.0)), n(20.0), t("B")]])).unwrap();
        cell(&s, "B2:B3").set("NumberFormat", t("#,##0.00")).unwrap();
        thing(thing(s.get("ListObjects").unwrap()).call("Add", vec![n(1.0), Any::Thing(cell(&s, "A1:C3")), Any::Nothing, n(1.0)], vec![]).unwrap()).set("Name", t("Sales")).unwrap();
        cell(&s, "F1").set("Formula", t("=SUM(Sales[Sum])")).unwrap();
        thing(cell(&s, "F1").call("AddComment", vec![t("A note")], vec![]).unwrap());
        cell(&s, "A5:C5").call("Interior", vec![], vec![]).map(thing).unwrap().set("Color", n(255.0)).unwrap();
        thing(thing(s.get("Shapes").unwrap()).call("AddChart2", vec![], vec![]).unwrap());
        x.call("Calculate", vec![], vec![]).unwrap();
        save(&wb, "SaveAs", &f("theirs.xlsx"), t("xlOpenXMLWorkbook"));
        wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        let old = std::fs::read(f("theirs.xlsx")).unwrap();
        // A sum stands beside the table, in the row of the head: the last row with something in it is still the table's.
        let new = workbook_with(&old, "sales & more", &rows(r#"[["2026-01-03",30.5,"C"],["2026-01-04T10:00:00","=B4*2",null],["later",5,"D"]]"#), true).unwrap();
        let new = workbook_with(&new, "Added", &rows(r#"[["Head","Day"],[1,"2026-01-03"]]"#), false).unwrap();
        std::fs::write(f("added.xlsx"), &new).unwrap();
        let wb = opened(&x, &f("added.xlsx")).unwrap();
        let s = sheet(&wb, "Sales & more");
        x.call("Calculate", vec![], vec![]).unwrap();
        let list = thing(thing(s.get("ListObjects").unwrap()).call("Item", vec![t("Sales")], vec![]).unwrap());
        let area = thing(list.get("Range").unwrap()).get("Address").unwrap();
        assert!(["A4", "A5", "B4"].iter().all(|c| matches!(of(&s, c, "Text"), Any::Text(t) if !t.contains('#'))), "there is no room for it");
        eprintln!("{area:?} {:?} {:?} {:?} {:?}", of(&s, "A4", "Text"), of(&s, "B4", "Text"), of(&s, "A5", "Text"), of(&s, "F1", "Value"));
        assert!(matches!(area, Any::Text(a) if a == "$A$1:$C$6"));
        assert!(matches!(of(&s, "F1", "Value"), Any::Num(v) if v == 126.5) && matches!(of(&s, "A4", "Value"), Any::Date(d) if d == day(2026.0, 1.0, 3.0, 0.0, 0.0, 0.0)));
        assert!(matches!(thing(of(&s, "B5", "Interior")).get("Color"), Ok(Any::Num(255.0))) && matches!(thing(s.get("Shapes").unwrap()).get("Count"), Ok(Any::Num(2.0))) && matches!(thing(of(&s, "F1", "Comment")).call("Text", vec![], vec![]), Ok(Any::Text(c)) if c.contains("A note")));
        assert!(matches!(of(&sheet(&wb, "Added"), "B2", "Value"), Any::Date(_)) && matches!(thing(of(&sheet(&wb, "Added"), "A1", "Font")).get("Bold"), Ok(Any::Bool(true))));
        wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        // And one with a fault is told of.
        let mut z = workbook(&[("a".into(), rows("[[1]]"))]).unwrap();
        let at = z.len() / 2; z.truncate(at);
        std::fs::write(f("broken.xlsx"), &z).unwrap();
        if f("fault.xlsx").exists() { eprintln!("a formula with a fault: {:?}", opened(&x, &f("fault.xlsx")).err()); }
        eprintln!("broken: {:?}", opened(&x, &f("broken.xlsx")).err());
    });
}

// ---- the way back, with the real ones

/// One request to a program, as wf-work makes them.
struct Request { at: PathBuf, c: Changes, stop: Stop }
impl Request {
    fn new(at: &std::path::Path, name: &str) -> Request { let at = at.join(name); std::fs::create_dir_all(&at).unwrap(); Request { c: Changes::new(&at), at, stop: Stop::new() } }
    /// In its folder nobody can write.
    fn shut(at: &std::path::Path, name: &str) -> Request { let r = Request::new(at, name); assert!(std::process::Command::new("icacls").arg(&r.at).args(["/deny", "*S-1-1-0:(OI)(CI)(WD,AD)"]).output().unwrap().status.success()); assert!(std::fs::write(r.at.join("a"), "a").is_err()); r }
    fn call(&mut self, t: &Thing, member: &str, args: Vec<Any>) -> Kept { let c = &mut self.c; under(&self.stop, || { let k = c.keep(t, member, false, &args); c.step(t, member, false, &args, || t.call(member, args.clone(), vec![])).unwrap(); k }) }
    fn set(&mut self, t: &Thing, member: &str, v: Any) -> Kept { let c = &mut self.c; under(&self.stop, || { let k = c.keep(t, member, true, &[]); c.step(t, member, true, &[], || t.set(member, v)).unwrap(); k }) }
    fn settle(&mut self) { let c = &mut self.c; under(&self.stop, || c.settle()); }
    /// What came of undoing it.
    fn undone(self) -> Vec<Undone> { let (c, home) = (self.c, self.at.join("Documents")); std::fs::create_dir_all(&home).unwrap(); under(&self.stop, || c.end()); undo(&self.at, &home, &Stop::new()).into_iter().map(|u| u.1).collect() }
}
fn own_folder(name: &str) -> PathBuf { let f = folder().join(format!("{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&f); std::fs::create_dir_all(&f).unwrap(); f }

/// Word that nobody sees, with the document behind another one: in its place, also when we have saved it on the way.
#[test]
fn word_and_the_way_back() {
    hidden("WINWORD.EXE", || {
        let w = own("Word.Application").unwrap();
        let f = own_folder("way-back-word");
        let docs = thing(w.get("Documents").unwrap());
        let doc = thing(docs.call("Add", vec![], vec![]).unwrap());
        let text = |d: &Thing| { let Any::Text(t) = thing(d.get("Content").unwrap()).get("Text").unwrap() else { panic!() }; t };
        thing(doc.get("Content").unwrap()).set("Text", t("Dear Anna, this is a leter with a fault in it.")).unwrap();
        doc.call("SaveAs2", vec![t(&f.join("Letter.docx").to_string_lossy())], vec![]).unwrap();
        let before = text(&doc);
        let other = thing(docs.call("Add", vec![], vec![]).unwrap());
        thing(other.get("Content").unwrap()).set("Text", t("Another one, in front.")).unwrap();
        for seen in [false, true] {
            if seen { is_here(&other_window(&w)); w.set("Visible", Any::Bool(true)).unwrap(); }
            // Saved by us on the way, with a pause for what Word does by itself afterwards.
            let mut r = Request::new(&f, &format!("one-{seen}"));
            let content = || thing(doc.get("Content").unwrap());
            assert_eq!(r.call(&content(), "InsertAfter", vec![t(" One more leter.")]), Kept::All);
            r.call(&doc, "Save", vec![]);
            r.settle();
            std::thread::sleep(Duration::from_secs(4));
            r.call(&content(), "InsertAfter", vec![t(" And two.")]);
            r.set(&thing(content().get("Font").unwrap()), "Bold", Any::Bool(true));
            r.call(&doc, "Save", vec![]);
            std::thread::sleep(Duration::from_millis(500));
            let at = Instant::now();
            let u = r.undone();
            eprintln!("Word, seen {seen}: {u:?} in {:.0} ms", ms(at));
            assert_eq!((u, text(&doc)), (vec![Undone::Whole], before.clone()));
            assert_eq!(text(&other), "Another one, in front.\r");
            // A style that is new to it, and a footer with a field in it that Word works out by itself.
            let mut r = Request::new(&f, &format!("two-{seen}"));
            r.set(&thing(thing(doc.get("Paragraphs").unwrap()).call("Item", vec![n(1.0)], vec![]).unwrap()), "Style", n(-2.0));
            r.settle();
            std::thread::sleep(Duration::from_secs(3));
            assert_eq!(r.undone(), [Undone::Whole], "seen {seen}");
            // They have given it a title since: theirs, though it is in no undo of Word's. Set as they would, past us.
            let mut r = Request::new(&f, &format!("three-{seen}"));
            r.call(&content(), "InsertAfter", vec![t(" Three.")]);
            r.settle();
            thing(thing(doc.get("BuiltInDocumentProperties").unwrap()).call("Item", vec![t("Title")], vec![]).unwrap()).set("Value", t(&format!("Theirs {seen}"))).unwrap();
            let left = text(&doc);
            let u = r.undone();
            assert!(matches!(&u[..], [Undone::Beside(p, Why::Newer)] if p.is_file()) && text(&doc) == left, "{u:?}");
            under(&Stop::new(), || { let _ = doc.call("Undo", vec![n(1.0)], vec![]); });
            doc.call("Save", vec![], vec![]).unwrap();
        }
        // Closed with what we have saved in it: the file is put back.
        let mut r = Request::new(&f, "four");
        let at_first = std::fs::read(f.join("Letter.docx")).unwrap();
        r.call(&thing(doc.get("Content").unwrap()), "InsertAfter", vec![t(" Four.")]);
        r.call(&doc, "Save", vec![]);
        r.call(&doc, "Close", vec![Any::Bool(false)]);
        assert_eq!(r.undone(), [Undone::Whole]);
        assert!(text_of(&f.join("Letter.docx"), 1000, &Stop::new()).unwrap().contains("Dear Anna") && !text_of(&f.join("Letter.docx"), 1000, &Stop::new()).unwrap().contains("Four"));
        eprintln!("its file: {} bytes, and it was {}", std::fs::metadata(f.join("Letter.docx")).unwrap().len(), at_first.len());
        other.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        let _ = std::fs::remove_dir_all(&f);
    });
}
/// What has the window of Word: the program itself knows none.
fn other_window(w: &Thing) -> Thing { thing(w.get("ActiveWindow").unwrap()) }
/// Excel and PowerPoint that nobody sees are found, and what they have open is not taken for a file that some stranger holds: it is said that there is no undo
/// there. And Excel's own Ctrl+Z is still there when the person is asked.
#[test]
fn excel_and_the_way_back() {
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        let f = own_folder("way-back-excel");
        let wb = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap());
        let sheet = thing(wb.get("ActiveSheet").unwrap());
        let cell = |a: &str| thing(sheet.call("Range", vec![t(a)], vec![]).unwrap());
        cell("A1").set("Value2", n(1.0)).unwrap();
        wb.call("SaveAs", vec![t(&f.join("Budget.xlsx").to_string_lossy())], vec![]).unwrap();
        let mut r = Request::new(&f, "one");
        assert_eq!(r.set(&cell("A1"), "Value2", n(2.0)), Kept::All);
        let u = r.undone();
        assert!(matches!(&u[..], [Undone::Beside(p, Why::NoWay)] if p.parent() == Some(&f)), "{u:?}");
        assert!(matches!(cell("A1").get("Value2").unwrap(), Any::Num(2.0)));
        wb.call("Save", vec![], vec![]).unwrap();
        // The person makes a cell bold, and is asked about something.
        is_here(&x);
        x.set("Visible", Any::Bool(true)).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let bars = thing(x.get("CommandBars").unwrap());
        let list = || matches!(thing(bars.call("FindControl", vec![], vec![("Id".into(), n(128.0))]).unwrap()).get("Enabled").unwrap(), Any::Bool(true));
        for saves in [false, true] {
            cell("C3").call("Select", vec![], vec![]).unwrap();
            bars.call("ExecuteMso", vec![t("Bold")], vec![]).unwrap();
            std::thread::sleep(Duration::from_millis(700));
            // As Ctrl+S: that leaves the list as it is, and COM's Save does not.
            if saves { bars.call("ExecuteMso", vec![t("FileSave")], vec![]).unwrap(); std::thread::sleep(Duration::from_secs(1)); }
            let had = list();
            let mut r = Request::new(&f, &format!("asked-{saves}"));
            let c = &mut r.c;
            let (one, at) = (cell("A1"), Instant::now());
            let k = under(&r.stop, || c.can_keep(&one, "Value2", true, &[]));
            let asked = ms(at);
            assert!(k == Kept::All && std::fs::read_dir(&r.at).unwrap().count() == 0);
            assert_eq!(list(), had, "saved {saves}: Ctrl+Z was there when they were asked");
            let at = Instant::now();
            let k = under(&r.stop, || c.keep(&one, "Value2", true, &[]));
            let copied = ms(at);
            assert!(k == Kept::All);
            let mut each: Vec<f64> = (0..15).map(|_| { let at = Instant::now(); under(&r.stop, || c.step(&one, "Value2", true, &[], || ())); ms(at) }).collect();
            each.sort_by(f64::total_cmp);
            eprintln!("Excel, saved {saves}: whether it can be kept {asked:.1} ms, the copy {copied:.1} ms, what a step costs besides {:.1} ms; Ctrl+Z before {had}, after the copy {}", each[7], list());
        }
        // Closed with ours saved in it.
        wb.call("Save", vec![], vec![]).unwrap();
        let mut r = Request::new(&f, "two");
        r.set(&cell("A1"), "Value2", n(3.0));
        r.call(&wb, "Save", vec![]);
        r.settle();
        r.set(&cell("A1"), "Value2", n(4.0));
        r.call(&wb, "Close", vec![Any::Bool(true)]);
        assert_eq!(r.undone(), [Undone::Whole]);
        assert_eq!(rows(&wf_base::json::Json::List(table_of(&f.join("Budget.xlsx"), None, &Stop::new()).unwrap().1.into_iter().map(wf_base::json::Json::List).collect()).pretty())[0][0].int(), Some(2));
        let _ = std::fs::remove_dir_all(&f);
    });
}
#[test]
fn powerpoint_and_the_way_back() {
    hidden("POWERPNT.EXE", || {
        let x = own("PowerPoint.Application").unwrap();
        let f = own_folder("way-back-powerpoint");
        for saved in [true, false] {
            // Without a window: nobody sees it, and no window of its answers either.
            let show = thing(thing(x.get("Presentations").unwrap()).call("Add", vec![Any::Bool(false)], vec![]).unwrap());
            let slides = thing(show.get("Slides").unwrap());
            slides.call("Add", vec![n(1.0), n(1.0)], vec![]).unwrap();
            if saved { show.call("SaveAs", vec![t(&f.join("Show.pptx").to_string_lossy())], vec![]).unwrap(); }
            let mut r = Request::new(&f, &format!("one-{saved}"));
            assert_eq!(r.call(&slides, "Add", vec![n(2.0), n(1.0)]), Kept::All);
            let u = r.undone();
            assert!(matches!(&u[..], [Undone::Beside(p, Why::NoWay)] if p.extension().is_some_and(|e| e == "pptx")), "saved {saved}: {u:?}");
            show.set("Saved", Any::Bool(true)).unwrap();
            show.call("Close", vec![], vec![]).unwrap();
        }
        let _ = std::fs::remove_dir_all(&f);
    });
}
/// One sheet of a workbook that Excel has made gets other rows: Excel opens it without a word, and all else in it is as it was.
#[test]
fn one_sheet_for_another() {
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        let f = own_folder("one-sheet");
        let sheet = |wb: &Thing, name: &str| thing(thing(wb.get("Worksheets").unwrap()).call("Item", vec![t(name)], vec![]).unwrap());
        let cell = |s: &Thing, a: &str| thing(s.call("Range", vec![t(a)], vec![]).unwrap());
        let wb = thing(thing(x.get("Workbooks").unwrap()).call("Add", vec![], vec![]).unwrap());
        let jan = thing(wb.get("ActiveSheet").unwrap());
        jan.set("Name", t("Jan")).unwrap();
        for (a, v) in [("A1", t("Day")), ("B1", t("Sum")), ("A2", Any::Date(1767225600000.0)), ("B2", n(1.5)), ("A3", Any::Date(1767312000000.0)), ("B3", n(2.0))] { cell(&jan, a).set("Value", v).unwrap(); }
        for a in ["C2", "C3", "D9"] { cell(&jan, a).set("Formula", t("=B2*2")).unwrap(); }
        cell(&jan, "F1:G2").call("Merge", vec![], vec![]).unwrap();
        thing(jan.get("Hyperlinks").unwrap()).call("Add", vec![Any::Thing(cell(&jan, "H1")), t("https://example.com/")], vec![]).unwrap();
        cell(&jan, "B3").call("AddComment", vec![t("A note")], vec![]).unwrap();
        thing(thing(jan.get("Shapes").unwrap()).call("AddChart2", vec![], vec![]).unwrap());
        let sums = thing(thing(wb.get("Worksheets").unwrap()).call("Add", vec![], vec![]).unwrap());
        sums.set("Name", t("Sums")).unwrap();
        cell(&sums, "A1").set("Formula", t("=SUM(Jan!B:B)")).unwrap();
        for (name, format, macros) in [("Theirs.xlsx", 51.0, false), ("Theirs.xlsm", 52.0, true)] {
            save(&wb, "SaveAs", &f.join(name), n(format));
            let at = f.join(name);
            let rows = rows(r#"[["Day","Sum"],["2026-02-01",10],["2026-02-02",20],["2026-02-03","=B2+B3"]]"#);
            // The whole of it only when that is said, and never with macros.
            assert!(workbook_at(&at, &Sheets::Rows(rows.clone()), false, false).unwrap_err().contains("\"Jan\""));
            assert_eq!(workbook_at(&at, &Sheets::Rows(rows.clone()), false, true).is_err(), macros);
            let new = workbook_at(&at, &Sheets::One("Jan".into(), rows), false, true).unwrap();
            let to = f.join(format!("New {name}"));
            std::fs::write(&to, new).unwrap();
            let one = opened(&x, &to).unwrap();
            let (jan, sums) = (sheet(&one, "Jan"), sheet(&one, "Sums"));
            assert!(matches!(cell(&sums, "A1").get("Value").unwrap(), Any::Num(v) if v == 60.0), "{:?}", cell(&sums, "A1").get("Value"));
            assert!(matches!(cell(&jan, "A2").get("Value").unwrap(), Any::Date(_)) && matches!(cell(&jan, "A4").get("Value").unwrap(), Any::Date(_)));
            assert!(matches!(cell(&jan, "C3").get("Formula").unwrap(), Any::Text(t) if t.is_empty()) && matches!(cell(&jan, "F1").get("MergeCells").unwrap(), Any::Bool(false)));
            assert!(matches!(thing(jan.get("Hyperlinks").unwrap()).get("Count").unwrap(), Any::Num(0.0)) && matches!(thing(jan.get("ChartObjects").unwrap()).get("Count").unwrap(), Any::Num(1.0)));
            assert!(matches!(thing(cell(&jan, "B3").get("Comment").unwrap()).call("Text", vec![], vec![]).unwrap(), Any::Text(c) if c.contains("A note")));
            one.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        }
        wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        let _ = std::fs::remove_dir_all(&f);
    });
}

// ---- broken into: what a document really holds after every undo, whatever is said of it

/// What came of each, and what was wrong.
#[derive(Default)]
struct Tally { n: usize, undone: usize, beside: usize, not: usize, faults: Vec<String> }
/// How a document stands: all that can be seen of it, and what is written there by the person.
type Look<'a> = &'a dyn Fn(&Thing) -> String;
impl Tally {
    /// `before`: how it stood before our first step. `left`: how the person has left it, when it is open still. `file`: its file, and what it holds is looked at
    /// by opening it. `mine`: every word they have written, which must be in the document, its file or what lies beside it.
    #[allow(clippy::too_many_arguments)]
    fn judge(&mut self, name: &str, u: &[Undone], before: &str, open: Option<(&Thing, &str)>, file: Option<&std::path::Path>, mine: &[&str], look: Look, by_file: &dyn Fn(&std::path::Path) -> String) {
        self.n += 1;
        let mut wrong = |w: String| self.faults.push(format!("{name}: {w}\n    {u:?}"));
        let now = open.map(|(d, _)| look(d));
        let in_file = if now.is_none() { file.filter(|f| f.is_file()).map(by_file) } else { None };
        let mut all = vec![now.clone().unwrap_or_default(), in_file.clone().unwrap_or_default()];
        match u {
            [Undone::Whole | Undone::There] => {
                self.undone += 1;
                let is = now.as_ref().or(in_file.as_ref());
                if is.map(String::as_str) != Some(before) { wrong(format!("said to be undone, and it is not as it was.\n    was {before}\n    is  {is:?}")); }
            }
            [Undone::Beside(p, _)] => {
                self.beside += 1;
                let lies = by_file(p);
                if lies != before { wrong(format!("what lies beside it is not how it was.\n    was   {before}\n    there {lies}")); }
                if let (Some(now), Some((_, left))) = (&now, open) && now != left { wrong(format!("beside it, and yet it was touched.\n    left {left}\n    is   {now}")); }
                all.push(lies);
            }
            [Undone::Not(w)] => { self.not += 1; if let (Some(now), Some((_, left))) = (&now, open) && now != left { wrong(format!("not done, and yet it was touched: {w}")); } }
            _ => wrong("one thing was done, and this came of it".into()),
        }
        for m in mine { if !all.iter().any(|a| a.contains(m)) { wrong(format!("their words are gone: {m}")); } }
        eprintln!("  {name}: {}", match u { [Undone::Beside(p, w)] => format!("beside ({w:?}) {}", p.file_name().unwrap_or_default().to_string_lossy()), [o] => format!("{o:?}"), o => format!("{o:?}") });
    }
    fn end(self, program: &str) {
        eprintln!("{program}: {} undos: {} undone, {} (earlier) beside, {} not; {} faults", self.n, self.undone, self.beside, self.not, self.faults.len());
        assert!(self.faults.is_empty(), "{}", self.faults.iter().map(|f| format!("\n{f}")).collect::<String>());
    }
}
fn words(a: Result<Any, String>) -> String { match a { Ok(Any::Text(t)) => t, Ok(Any::Num(n)) => n.to_string(), Ok(Any::Bool(b)) => b.to_string(), Ok(Any::Nothing) => String::new(), o => format!("{o:?}") } }
fn part(t: &Thing, way: &str) -> Thing { way.split('.').fold(t.clone(), |t, n| match n.split_once('#') { Some((n, i)) => { let list = thing(t.get(n).unwrap()); let i = i.parse().map_or_else(|_| self::t(i), self::n); thing(list.call("Item", vec![i], vec![]).unwrap()) } None => thing(t.get(n).unwrap()) }) }
fn count(t: &Thing, way: &str) -> String { words(part(t, way).get("Count")) }

#[test]
fn word_is_broken_into() {
    hidden("WINWORD.EXE", || {
        let w = own("Word.Application").unwrap();
        w.set("DisplayAlerts", n(0.0)).unwrap();
        let f = own_folder("broken-word");
        let docs = thing(w.get("Documents").unwrap());
        let look = |d: &Thing| {
            let styles: Vec<String> = part(d, "Paragraphs").each().unwrap().into_iter().map(|p| { let p = thing(p); format!("{}{}", words(part(&p, "Style").get("NameLocal")), words(part(&p, "Range.Font").get("Bold"))) }).collect();
            format!("{:?} {styles:?} tables {} header {:?} notes {} comments {} fields {} tracked {} margin {} parts {} marks {}", words(part(d, "Content").get("Text")), count(d, "Tables"), words(part(d, "Sections#1.Headers#1.Range").get("Text")), count(d, "Footnotes"), count(d, "Comments"), count(d, "Fields"), count(d, "Revisions"), words(part(d, "PageSetup").get("LeftMargin")), count(d, "CustomXMLParts"), count(d, "Bookmarks"))
        };
        let by_file = |p: &std::path::Path| { let d = thing(docs.call("Open", vec![t(&p.to_string_lossy()), Any::Bool(false), Any::Bool(true), Any::Bool(false), t("pw")], vec![]).unwrap()); let l = look(&d); d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); l };
        let mut all = Tally::default();
        // One of three paragraphs and a table, saved as what its name says.
        let make = |name: &str| {
            let d = thing(docs.call("Add", vec![], vec![]).unwrap());
            part(&d, "Content").set("Text", t("Dear Anna.\rThe second one, a leter.\rThe third.")).unwrap();
            if let Some(e) = name.rsplit_once('.') { d.call("SaveAs2", vec![t(&f.join(name).to_string_lossy()), n(match e.1 { "doc" => 0.0, "docm" => 13.0, "rtf" => 6.0, _ => 12.0 })], vec![]).unwrap(); }
            d
        };
        let types = |d: &Thing, s: &str| { part(d, "Content").call("InsertAfter", vec![t(s)], vec![]).unwrap(); };
        // What we do, in a document that is there still and that nobody has touched since: with its own undo, in its place.
        type Act<'a> = (&'a str, &'a dyn Fn(&mut Request, &Thing));
        let acts: [Act; 16] = [
            ("words", &|r, d| { r.call(&part(d, "Content"), "InsertAfter", vec![t(" Ours.")]); }),
            ("two steps", &|r, d| { r.call(&part(d, "Content"), "InsertAfter", vec![t(" Ours.")]); r.set(&part(d, "Content.Font"), "Bold", Any::Bool(true)); }),
            ("two scripts", &|r, d| { r.call(&part(d, "Content"), "InsertAfter", vec![t(" Ours.")]); r.settle(); std::thread::sleep(Duration::from_millis(2500)); r.call(&part(d, "Paragraphs#1.Range"), "Delete", vec![]); }),
            ("all of it", &|r, d| { r.set(&part(d, "Content"), "Text", t("Ours alone.")); }),
            ("heading", &|r, d| { r.set(&part(d, "Paragraphs#1"), "Style", n(-2.0)); }),
            ("a style more", &|r, d| { r.call(&part(d, "Styles"), "Add", vec![t("Ours"), n(1.0)]); }),
            ("a table", &|r, d| { let at = part(d, "Paragraphs#3.Range"); r.call(&part(d, "Tables"), "Add", vec![Any::Thing(at), n(2.0), n(2.0)]); let cell = thing(part(d, "Tables#1").call("Cell", vec![n(1.0), n(2.0)], vec![]).unwrap()); r.set(&part(&cell, "Range"), "Text", t("In a cell")); }),
            ("a header", &|r, d| { r.set(&part(d, "Sections#1.Headers#1.Range"), "Text", t("Ours on top")); }),
            ("a footnote", &|r, d| { r.call(&part(d, "Footnotes"), "Add", vec![Any::Thing(part(d, "Paragraphs#1.Range")), Any::Nothing, t("Ours below")]); }),
            ("a comment", &|r, d| { r.call(&part(d, "Comments"), "Add", vec![Any::Thing(part(d, "Paragraphs#1.Range")), t("Ours aside")]); }),
            ("replace", &|r, d| { r.call(&part(d, "Content.Find"), "Execute", vec![t("leter"), Any::Nothing, Any::Nothing, Any::Nothing, Any::Nothing, Any::Nothing, Any::Nothing, Any::Nothing, Any::Nothing, t("letter"), n(2.0)]); }),
            ("tracked", &|r, d| { r.set(d, "TrackRevisions", Any::Bool(true)); r.call(&part(d, "Content"), "InsertAfter", vec![t(" Ours.")]); }),
            ("margin", &|r, d| { r.set(&part(d, "PageSetup"), "LeftMargin", n(99.0)); }),
            ("custom part", &|r, d| { r.call(&part(d, "CustomXMLParts"), "Add", vec![t("<a xmlns='urn:ours'/>")]); }),
            ("bookmark", &|r, d| { r.call(&part(d, "Bookmarks"), "Add", vec![t("ours"), Any::Thing(part(d, "Paragraphs#2.Range"))]); }),
            ("saved", &|r, d| { r.call(&part(d, "Content"), "InsertAfter", vec![t(" Ours.")]); r.call(d, "Save", vec![]); }),
        ];
        for (i, (name, act)) in acts.iter().enumerate() {
            let d = make(&format!("A{i}.docx"));
            // Theirs, not saved yet.
            types(&d, " MINE1.");
            let before = look(&d);
            let mut r = Request::new(&f, &format!("a{i}"));
            act(&mut r, &d);
            r.settle();
            let left = look(&d);
            let u = r.undone();
            all.judge(name, &u, &before, Some((&d, &left)), None, &["MINE1"], &look, &by_file);
            // They have written in it since, after a while.
            let d2 = make(&format!("B{i}.docx"));
            types(&d2, " MINE1.");
            let before = look(&d2);
            let mut r = Request::new(&f, &format!("b{i}"));
            act(&mut r, &d2);
            r.settle();
            if i % 4 == 0 { std::thread::sleep(Duration::from_millis(2200)); }
            types(&d2, " MINE2.");
            let left = look(&d2);
            let u = r.undone();
            all.judge(&format!("{name}, then theirs"), &u, &before, Some((&d2, &left)), None, &["MINE1", "MINE2"], &look, &by_file);
            for d in [d, d2] { d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
        }
        // Closed again, by us or by them, saved or not, in every kind of file.
        for name in ["C.docx", "C.docm", "C.doc", "C.rtf", ""] { for how in ["ours saves and closes", "ours closes", "ours saves, they close", "they save and close", "they write, save and close", "they close without saving", "told to say it is saved, they close"] {
            let d = make(name);
            types(&d, " MINE1.");
            let before = look(&d);
            let file = (!name.is_empty()).then(|| f.join(name));
            if file.is_none() && how.contains("save") { continue; }
            let mut r = Request::new(&f, &format!("c-{name}-{how}"));
            r.call(&part(&d, "Content"), "InsertAfter", vec![t(" Ours.")]);
            let mut mine = vec!["MINE1"];
            match how {
                "ours saves and closes" => { r.call(&d, "Close", vec![Any::Bool(true)]); }
                "ours closes" => { r.call(&d, "Close", vec![Any::Bool(false)]); }
                "ours saves, they close" => { r.call(&d, "Save", vec![]); r.settle(); d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
                "they save and close" => { r.settle(); d.call("Close", vec![Any::Bool(true)], vec![]).unwrap(); }
                "they write, save and close" => { r.settle(); types(&d, " MINE2."); mine.push("MINE2"); d.call("Close", vec![Any::Bool(true)], vec![]).unwrap(); }
                "they close without saving" => { r.settle(); d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
                // Nobody would be asked now, but that it says again how it is.
                _ => { r.set(&d, "Saved", Any::Bool(true)); r.settle(); assert_eq!(words(d.get("Saved")), "false", "{name}"); d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
            }
            let u = r.undone();
            all.judge(&format!("{} {how}", if name.is_empty() { "never saved," } else { name }), &u, &before, None, file.as_deref(), &mine, &look, &by_file);
            if let Some(f) = file { let _ = std::fs::remove_file(f); }
        } }
        // Only to be read; locked with a password; and a file that cannot be written to by the time of the undo.
        for how in ["only to be read", "password", "may not be written any more"] {
            let at = f.join(format!("D {how}.docx"));
            let d = make("");
            if how == "password" { d.call("SaveAs2", vec![t(&at.to_string_lossy()), n(12.0), Any::Nothing, t("pw")], vec![]).unwrap(); } else { d.call("SaveAs2", vec![t(&at.to_string_lossy()), n(12.0)], vec![]).unwrap(); }
            let d = if how == "only to be read" { d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); thing(docs.call("Open", vec![t(&at.to_string_lossy()), Any::Bool(false), Any::Bool(true)], vec![]).unwrap()) } else { d };
            types(&d, " MINE1.");
            let before = look(&d);
            let mut r = Request::new(&f, &format!("d-{how}"));
            r.call(&part(&d, "Content"), "InsertAfter", vec![t(" Ours.")]);
            if how != "only to be read" { r.call(&d, "Save", vec![]); }
            r.settle();
            let may = |is: bool| { let mut p = std::fs::metadata(&at).unwrap().permissions(); p.set_readonly(is); std::fs::set_permissions(&at, p).unwrap(); };
            if how.starts_with("may not") { may(true); }
            let left = look(&d);
            let u = r.undone();
            all.judge(how, &u, &before, Some((&d, &left)), None, &["MINE1"], &look, &by_file);
            // As its file is, or it says that it is not saved.
            if how != "only to be read" && words(d.get("Saved")) == "true" { let now = look(&d); d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); if by_file(&at) != now { all.faults.push(format!("{how}: it says it is saved, and is not")); } } else { d.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
            may(false);
        }
        // Two requests one after the other: the last one first, and the first one while the second still stands in it.
        for in_order in [true, false] {
            let d = make(&format!("E{in_order}.docx"));
            types(&d, " MINE1.");
            let first = look(&d);
            let mut one = Request::new(&f, &format!("e1-{in_order}"));
            one.call(&part(&d, "Content"), "InsertAfter", vec![t(" Ours one.")]);
            one.settle();
            let second = look(&d);
            let mut two = Request::new(&f, &format!("e2-{in_order}"));
            two.set(&part(&d, "Content.Font"), "Bold", Any::Bool(true));
            two.settle();
            let left = look(&d);
            if in_order {
                let u = two.undone();
                all.judge("the second of two", &u, &second, Some((&d, &left)), None, &["MINE1"], &look, &by_file);
                let u = one.undone();
                all.judge("and then the first", &u, &first, Some((&d, &second)), None, &["MINE1"], &look, &by_file);
            } else { let u = one.undone(); all.judge("the first of two alone", &u, &first, Some((&d, &left)), None, &["MINE1"], &look, &by_file); }
            d.call("Close", vec![Any::Bool(false)], vec![]).unwrap();
        }
        all.end("Word");
        let _ = std::fs::remove_dir_all(&f);
    });
}
/// An Office that is not signed in asks for that whenever it likes: closed on this desktop, until this is let go of.
struct SignIn(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl SignIn {
    fn closed() -> SignIn {
        use windows::Win32::UI::WindowsAndMessaging::*;
        extern "system" fn boxes(h: HWND, _: LPARAM) -> windows::core::BOOL { let mut b = [0u16; 32]; let k = unsafe { GetClassNameW(h, &mut b) }; if String::from_utf16_lossy(&b[..k as usize]) == "NUIDialog" { let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }; } true.into() }
        let is_over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (over, at) = (is_over.clone(), unsafe { GetThreadDesktop(windows::Win32::System::Threading::GetCurrentThreadId()).unwrap() }.0 as isize);
        std::thread::spawn(move || while !over.load(std::sync::atomic::Ordering::Relaxed) { let _ = unsafe { EnumDesktopWindows(Some(HDESK(at as _)), Some(boxes), LPARAM(0)) }; std::thread::sleep(Duration::from_millis(50)); });
        SignIn(is_over)
    }
}
impl Drop for SignIn { fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); } }
/// Every formula of every sheet, its charts, joined cells and notes, the names, and whether there are macros in it.
fn look_of_a_workbook(wb: &Thing) -> String {
    let sheets: Vec<String> = part(wb, "Worksheets").each().unwrap().into_iter().map(|s| { let s = thing(s); let used = part(&s, "UsedRange"); let all = match used.get("Formula") { Ok(Any::Table(r)) => format!("{:?}", r.into_iter().map(|r| r.into_iter().map(|c| words(Ok(c))).collect::<Vec<_>>()).collect::<Vec<_>>()), o => format!("{:?}", words(o)) }; format!("{} {} {all} charts {} notes {} bold {} seen {}", if count(wb, "Worksheets") == "1" { String::new() } else { words(s.get("Name")) }, words(used.get("Address")), count(&s, "ChartObjects"), count(&s, "Comments"), words(part(&used, "Font").get("Bold")), words(s.get("Visible"))) }).collect();
    format!("{sheets:?} names {} macros {} title {:?}", count(wb, "Names"), words(wb.get("HasVBProject")), words(wb.get("Title")))
}
#[test]
fn excel_is_broken_into() {
    hidden("EXCEL.EXE", || {
        let x = own("Excel.Application").unwrap();
        x.set("DisplayAlerts", Any::Bool(false)).unwrap();
        let _sign_in = SignIn::closed();
        // Macros of others are looked at and never run.
        x.set("AutomationSecurity", n(3.0)).unwrap();
        let f = own_folder("broken-excel");
        let books = thing(x.get("Workbooks").unwrap());
        let look = |wb: &Thing| look_of_a_workbook(wb);
        let by_file = |p: &std::path::Path| { let wb = thing(books.call("Open", vec![t(&p.to_string_lossy()), n(0.0), Any::Bool(true), Any::Nothing, t("pw")], vec![]).unwrap()); let l = look(&wb); wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); l };
        // A .csv has one, and Excel calls it after its file.
        let cell = |wb: &Thing, sheet: &str, a: &str| thing(part(wb, &if count(wb, "Worksheets") == "1" { "Worksheets#1".into() } else { format!("Worksheets#{sheet}") }).call("Range", vec![t(a)], vec![]).unwrap());
        let set = |wb: &Thing, sheet: &str, a: &str, v: Any| cell(wb, sheet, a).set("Formula", v).unwrap();
        // The macros of an add-in that comes with Office.
        let macros = f.join("macros.xlsm");
        let addin = std::path::Path::new(r"C:\Program Files\Microsoft Office\root\Office16\Library\EUROTOOL.XLAM");
        if addin.is_file() { std::fs::copy(addin, f.join("addin.xlam")).unwrap(); let wb = thing(books.call("Open", vec![t(&f.join("addin.xlam").to_string_lossy())], vec![]).unwrap()); wb.set("IsAddin", Any::Bool(false)).unwrap(); wb.call("SaveAs", vec![t(&macros.to_string_lossy()), n(52.0)], vec![]).unwrap(); wb.call("Close", vec![Any::Bool(false)], vec![]).unwrap(); }
        let has_macros = addin.is_file();
        // Two sheets that reckon with each other, a hidden one, a chart, a name and a note.
        let make = |name: &str| {
            if name.ends_with("xlsm") && macros.is_file() { std::fs::copy(&macros, f.join(name)).unwrap(); let wb = thing(books.call("Open", vec![t(&f.join(name).to_string_lossy())], vec![]).unwrap()); let s = thing(part(&wb, "Worksheets").call("Add", vec![], vec![]).unwrap()); s.set("Name", t("Jan")).unwrap(); let s = thing(part(&wb, "Worksheets").call("Add", vec![], vec![]).unwrap()); s.set("Name", t("Sums")).unwrap(); set(&wb, "Jan", "A1", n(1.0)); set(&wb, "Sums", "A1", t("=SUM(Jan!A:A)")); wb.call("Save", vec![], vec![]).unwrap(); assert_eq!(words(wb.get("HasVBProject")), "true"); return wb; }
            let wb = thing(books.call("Add", vec![n(-4167.0)], vec![]).unwrap());
            part(&wb, "Worksheets#1").set("Name", t("Jan")).unwrap();
            set(&wb, "Jan", "A1", n(1.0)); set(&wb, "Jan", "A2", n(2.0));
            // That one holds no formulas.
            if !name.ends_with("csv") {
                set(&wb, "Jan", "B1", t("=A1*2"));
                for s in ["Sums", "Hidden"] { let s2 = thing(part(&wb, "Worksheets").call("Add", vec![], vec![]).unwrap()); s2.set("Name", t(s)).unwrap(); }
                set(&wb, "Sums", "A1", t("=SUM(Jan!A:A)")); set(&wb, "Hidden", "C3", t("out of sight")); part(&wb, "Worksheets#Hidden").set("Visible", n(0.0)).unwrap();
                part(&wb, "Names").call("Add", vec![t("rate"), t("=Jan!$A$1")], vec![]).unwrap();
                part(&wb, "Worksheets#Jan.Shapes").call("AddChart2", vec![], vec![]).unwrap();
                cell(&wb, "Jan", "A2").call("AddComment", vec![t("A note")], vec![]).unwrap();
            }
            if let Some(e) = name.rsplit_once('.') { wb.call("SaveAs", vec![t(&f.join(name).to_string_lossy()), n(match e.1 { "xls" => 56.0, "xlsb" => 50.0, "xlsm" => 52.0, "csv" => 6.0, _ => 51.0 })], vec![]).unwrap(); }
            wb
        };
        let close = |wb: &Thing, saves: bool| { wb.call("Close", vec![Any::Bool(saves)], vec![]).unwrap(); };
        let mut all = Tally::default();
        type Act<'a> = (&'a str, &'a dyn Fn(&mut Request, &Thing));
        let acts: [Act; 9] = [
            ("a cell", &|r, w| { r.set(&cell(w, "Jan", "A1"), "Value2", n(50.0)); }),
            ("two scripts", &|r, w| { r.set(&cell(w, "Jan", "A1"), "Value2", n(50.0)); r.settle(); std::thread::sleep(Duration::from_millis(2300)); r.set(&cell(w, "Sums", "B7"), "Formula", t("=Jan!A1+1")); }),
            ("a sheet deleted", &|r, w| { r.call(&part(w, "Worksheets#Sums"), "Delete", vec![]); }),
            ("a sheet more", &|r, w| { r.call(&part(w, "Worksheets"), "Add", vec![]); }),
            ("a column deleted", &|r, w| { r.call(&part(&cell(w, "Jan", "A1"), "EntireColumn"), "Delete", vec![]); }),
            ("cleared", &|r, w| { r.call(&part(w, "Worksheets#Jan.Cells"), "Clear", vec![]); }),
            ("a chart deleted", &|r, w| { r.call(&part(w, "Worksheets#Jan.ChartObjects#1"), "Delete", vec![]); }),
            ("a title", &|r, w| { r.set(w, "Title", t("Ours")); }),
            ("saved", &|r, w| { r.set(&cell(w, "Jan", "A1"), "Value2", n(50.0)); r.call(w, "Save", vec![]); }),
        ];
        for (i, (name, act)) in acts.iter().enumerate() { for theirs in [false, true] {
            let wb = make(&format!("A{i}{theirs}.xlsx"));
            set(&wb, "Jan", "D1", t("MINE1"));
            let before = look(&wb);
            let mut r = Request::new(&f, &format!("a{i}{theirs}"));
            act(&mut r, &wb);
            r.settle();
            let mut mine = vec!["MINE1"];
            // Cleared, deleted or moved by us before they have written again.
            if theirs { std::thread::sleep(Duration::from_millis(if i % 3 == 0 { 2200 } else { 50 })); set(&wb, "Jan", "E9", t("MINE2")); mine.push("MINE2"); }
            let left = look(&wb);
            let u = r.undone();
            all.judge(&format!("{name}{}", if theirs { ", then theirs" } else { "" }), &u, &before, Some((&wb, &left)), None, &mine, &look, &by_file);
            close(&wb, false);
        } }
        for name in ["C.xlsx", "C.xlsm", "C.xlsb", "C.xls", "C.csv", ""] { for how in ["ours saves and closes", "ours closes", "ours saves, they close", "they write, save and close", "they close without saving", "they write while the script runs, and ours saves and closes", "told to say it is saved, they close", "nothing of theirs before, ours saves and closes"] {
            if name.is_empty() && how.contains("save") && !how.contains("without") && !how.contains("told") { continue; }
            let wb = make(name);
            let mut mine = Vec::new();
            if !how.starts_with("nothing") { set(&wb, "Jan", "D1", t("MINE1")); mine.push("MINE1"); }
            let before = look(&wb);
            let file = (!name.is_empty()).then(|| f.join(name));
            let mut r = Request::new(&f, &format!("c-{name}-{how}"));
            r.set(&cell(&wb, "Jan", "A1"), "Value2", n(50.0));
            let mut in_copies = false;
            match how {
                "ours saves and closes" | "nothing of theirs before, ours saves and closes" => { r.call(&wb, "Close", vec![Any::Bool(true)]); }
                "ours closes" => { r.call(&wb, "Close", vec![Any::Bool(false)]); }
                "ours saves, they close" => { r.call(&wb, "Save", vec![]); r.settle(); close(&wb, false); }
                "they write, save and close" => { r.settle(); set(&wb, "Jan", "E9", t("MINE2")); mine.push("MINE2"); close(&wb, true); }
                "they close without saving" => { r.settle(); close(&wb, false); }
                "they write while the script runs, and ours saves and closes" => { set(&wb, "Jan", "E9", t("MINE2")); in_copies = true; r.call(&wb, "Close", vec![Any::Bool(true)]); }
                _ => { r.set(&wb, "Saved", Any::Bool(true)); r.settle(); assert_eq!(words(wb.get("Saved")), "false", "{name}"); close(&wb, false); }
            }
            let place = r.at.clone();
            let u = r.undone();
            all.judge(&format!("{} {how}", if name.is_empty() { "never saved," } else { name }), &u, &before, None, file.as_deref(), &mine, &look, &by_file);
            // Excel gives no word of what they write between two lines of a script: then it is among our copies.
            if in_copies && u == [Undone::Whole] { let left = std::fs::read_dir(&place).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("left ")); if !left.is_some_and(|p| by_file(&p).contains("MINE2")) { all.faults.push(format!("{name}, {how}: their words are nowhere")); } }
            if let Some(f) = file { let _ = std::fs::remove_file(f); }
        } }
        // One sheet of one with macros is written by us: they are in it still. All of it is written over never.
        if has_macros {
            close(&make("M.xlsm"), true);
            let at = f.join("M.xlsm");
            assert!(workbook_at(&at, &Sheets::Rows(rows(r#"[["a"]]"#)), false, true).is_err());
            let new = workbook_at(&at, &Sheets::One("Jan".into(), rows(r#"[[40],[2]]"#)), false, true).unwrap();
            std::fs::write(&at, new).unwrap();
            let l = by_file(&at);
            assert!(l.contains("macros true") && l.contains("[[\\\"40") && l.contains("=SUM(Jan!A:A)"), "{l}");
        }
        // Only to be read; locked; put into another workbook that is open; and all of Excel quit with their work in it.
        let at = f.join("D.xlsx");
        close(&make("D.xlsx"), true);
        for closes in [false, true] {
            let wb = thing(books.call("Open", vec![t(&at.to_string_lossy()), n(0.0), Any::Bool(true)], vec![]).unwrap());
            set(&wb, "Jan", "D1", t("MINE1"));
            let before = look(&wb);
            let mut r = Request::new(&f, &format!("d-{closes}"));
            r.set(&cell(&wb, "Jan", "A1"), "Value2", n(50.0));
            if closes { r.call(&wb, "Close", vec![Any::Bool(false)]); }
            r.settle();
            let left = if closes { String::new() } else { look(&wb) };
            let u = r.undone();
            all.judge(&format!("only to be read, closes {closes}"), &u, &before, (!closes).then_some((&wb, left.as_str())), Some(&at), &["MINE1"], &look, &by_file);
            if !closes { close(&wb, false); }
        }
        let wb = make("");
        let at = f.join("Locked.xlsx");
        wb.call("SaveAs", vec![t(&at.to_string_lossy()), n(51.0), t("pw")], vec![]).unwrap();
        set(&wb, "Jan", "D1", t("MINE1"));
        let before = look(&wb);
        let mut r = Request::new(&f, "locked");
        r.set(&cell(&wb, "Jan", "A1"), "Value2", n(50.0));
        r.call(&wb, "Close", vec![Any::Bool(true)]);
        all.judge("locked, ours saves and closes", &r.undone(), &before, None, Some(&at), &["MINE1"], &look, &by_file);
        let (from, to) = (make("From.xlsx"), make("To.xlsx"));
        set(&to, "Jan", "D1", t("MINE1"));
        let (one, two) = (look(&from), look(&to));
        let mut r = Request::new(&f, "over");
        r.call(&cell(&from, "Jan", "A1:B2"), "Copy", vec![Any::Thing(cell(&to, "Jan", "A1:B2"))]);
        r.settle();
        let left = look(&to);
        let u: Vec<Undone> = r.undone();
        let of = |name: &str| u.iter().filter(|u| matches!(u, Undone::Beside(p, _) if p.file_name().unwrap().to_string_lossy().starts_with(name))).cloned().collect::<Vec<_>>();
        all.judge("copied over into another one", &of("To"), &two, Some((&to, &left)), None, &["MINE1"], &look, &by_file);
        assert_eq!(look(&from), one);
        for wb in [from, to] { close(&wb, false); }
        // A second request after a first one that has only told it to say it is saved.
        let wb = make("F.xlsx");
        set(&wb, "Jan", "D1", t("MINE1"));
        let mut r = Request::new(&f, "f1");
        r.set(&wb, "Saved", Any::Bool(true));
        under(&r.stop, || r.c.end());
        let before = look(&wb);
        let mut r = Request::new(&f, "f2");
        r.set(&cell(&wb, "Jan", "A1"), "Value2", n(50.0));
        r.call(&wb, "Close", vec![Any::Bool(true)]);
        all.judge("said to be saved in the request before", &r.undone(), &before, None, Some(&f.join("F.xlsx")), &["MINE1"], &look, &by_file);
        // Nothing can be written where the copies lie: they are asked, nothing is offered afterwards, and theirs stays as it is.
        let wb = make("G.xlsx");
        set(&wb, "Jan", "D1", t("MINE1"));
        let mut r = Request::shut(&f, "shut");
        assert!(matches!(r.set(&cell(&wb, "Jan", "A1"), "Value2", n(50.0)), Kept::Not(_)));
        let left = look(&wb);
        let shut_off = under(&r.stop, || r.c.end());
        assert!(undo(&r.at, &f, &Stop::new()).is_empty() && look(&wb) == left && left.contains("MINE1"));
        close(&wb, false);
        let wb = make("");
        set(&wb, "Jan", "D1", t("MINE1"));
        let before = look(&wb);
        let mut r = Request::new(&f, "quit");
        r.call(&x, "Quit", vec![]);
        drop(wb);
        r.settle();
        let u = r.undone();
        let at = match &u[..] { [Undone::Beside(p, _)] => p.clone(), o => panic!("{o:?}") };
        // Read by us: that Excel is on its way out.
        let there = table_of(&at, Some("Jan"), &Stop::new()).unwrap();
        assert!(format!("{there:?}").contains("MINE1") && before.contains("MINE1"), "{there:?}");
        all.n += 1; all.beside += 1;
        assert!(shut_off.is_empty(), "nothing is offered that cannot be done: {shut_off:?}");
        all.end("Excel");
        let _ = std::fs::remove_dir_all(&f);
    });
}
#[test]
fn powerpoint_is_broken_into() {
    hidden("POWERPNT.EXE", || {
        let x = own("PowerPoint.Application").unwrap();
        let f = own_folder("broken-powerpoint");
        let shows = thing(x.get("Presentations").unwrap());
        let look = |s: &Thing| { let all: Vec<String> = part(s, "Slides").each().unwrap().into_iter().map(|s| { let s = thing(s); let shapes: Vec<String> = part(&s, "Shapes").each().unwrap().into_iter().map(|h| { let h = thing(h); format!("{:?} at {}", if words(h.get("HasTextFrame")) != "0" { words(part(&h, "TextFrame.TextRange").get("Text")) } else { String::new() }, words(h.get("Left"))) }).collect(); format!("{shapes:?}") }).collect(); format!("{all:?} title {:?}", words(part(s, "BuiltInDocumentProperties#Title").get("Value"))) };
        let by_file = |p: &std::path::Path| { let s = thing(shows.call("Open", vec![t(&p.to_string_lossy()), n(-1.0), n(0.0), n(0.0)], vec![]).unwrap()); let l = look(&s); s.call("Close", vec![], vec![]).unwrap(); l };
        let write = |s: &Thing, slide: usize, words: &str| { part(s, &format!("Slides#{slide}.Shapes#1.TextFrame.TextRange")).call("InsertAfter", vec![t(words)], vec![]).unwrap(); };
        let make = |name: &str| {
            let s = thing(shows.call("Add", vec![n(0.0)], vec![]).unwrap());
            for i in 1..=3 { part(&s, "Slides").call("Add", vec![n(i as f64), n(2.0)], vec![]).unwrap(); write(&s, i, &format!("Slide {i}")); }
            if let Some(e) = name.rsplit_once('.') { s.call("SaveAs", vec![t(&f.join(name).to_string_lossy()), n(match e.1 { "ppt" => 1.0, "pptm" => 25.0, _ => 24.0 })], vec![]).unwrap(); }
            s
        };
        let close = |s: &Thing, saves: bool| { if saves { s.call("Save", vec![], vec![]).unwrap(); } else { s.set("Saved", n(-1.0)).unwrap(); } s.call("Close", vec![], vec![]).unwrap(); };
        let mut all = Tally::default();
        type Act<'a> = (&'a str, &'a dyn Fn(&mut Request, &Thing));
        let acts: [Act; 5] = [
            ("words", &|r, s| { r.set(&part(s, "Slides#1.Shapes#1.TextFrame.TextRange"), "Text", t("Ours")); }),
            ("a slide deleted", &|r, s| { r.call(&part(s, "Slides#2"), "Delete", vec![]); }),
            ("a slide more", &|r, s| { r.call(&part(s, "Slides"), "Add", vec![n(1.0), n(1.0)]); }),
            ("moved", &|r, s| { r.set(&part(s, "Slides#1.Shapes#1"), "Left", n(7.0)); r.settle(); r.set(&part(s, "Slides#1.Shapes#2"), "Left", n(9.0)); }),
            ("saved", &|r, s| { r.set(&part(s, "Slides#1.Shapes#1"), "Left", n(7.0)); r.call(s, "Save", vec![]); }),
        ];
        for (i, (name, act)) in acts.iter().enumerate() { for theirs in [false, true] {
            let s = make(&format!("A{i}{theirs}.pptx"));
            write(&s, 3, " MINE1");
            let before = look(&s);
            let mut r = Request::new(&f, &format!("a{i}{theirs}"));
            act(&mut r, &s);
            r.settle();
            let mut mine = vec!["MINE1"];
            if theirs { std::thread::sleep(Duration::from_millis(if i % 2 == 0 { 2200 } else { 50 })); write(&s, 2, " MINE2"); mine.push("MINE2"); }
            let left = look(&s);
            let u = r.undone();
            all.judge(&format!("{name}{}", if theirs { ", then theirs" } else { "" }), &u, &before, Some((&s, &left)), None, &mine, &look, &by_file);
            close(&s, false);
        } }
        for name in ["C.pptx", "C.pptm", "C.ppt", ""] { for how in ["ours saves and closes", "ours closes", "ours saves, they close", "they write, save and close", "they close without saving"] {
            if name.is_empty() && how.contains("save") && !how.contains("without") { continue; }
            let s = make(name);
            write(&s, 3, " MINE1");
            let mut mine = vec!["MINE1"];
            let before = look(&s);
            let file = (!name.is_empty()).then(|| f.join(name));
            let mut r = Request::new(&f, &format!("c-{name}-{how}"));
            r.call(&part(&s, "Slides#2"), "Delete", vec![]);
            match how {
                "ours saves and closes" => { r.call(&s, "Save", vec![]); r.call(&s, "Close", vec![]); }
                "ours closes" => { r.set(&s, "Saved", n(-1.0)); r.call(&s, "Close", vec![]); }
                "ours saves, they close" => { r.call(&s, "Save", vec![]); r.settle(); close(&s, false); }
                "they write, save and close" => { r.settle(); write(&s, 1, " MINE2"); mine.push("MINE2"); close(&s, true); }
                _ => { r.settle(); close(&s, false); }
            }
            let u = r.undone();
            all.judge(&format!("{} {how}", if name.is_empty() { "never saved," } else { name }), &u, &before, None, file.as_deref(), &mine, &look, &by_file);
            if let Some(f) = file { let _ = std::fs::remove_file(f); }
        } }
        // Opened only to be read.
        close(&make("D.pptx"), true);
        let s = thing(shows.call("Open", vec![t(&f.join("D.pptx").to_string_lossy()), n(-1.0), n(0.0), n(0.0)], vec![]).unwrap());
        let before = look(&s);
        let mut r = Request::new(&f, "d");
        r.call(&part(&s, "Slides#2"), "Delete", vec![]);
        r.settle();
        let left = look(&s);
        all.judge("only to be read", &r.undone(), &before, Some((&s, &left)), None, &[], &look, &by_file);
        close(&s, false);
        // All of PowerPoint, with their work in it: it does not ask whether to save.
        let s = make("");
        write(&s, 3, " MINE1");
        let mut r = Request::new(&f, "quit");
        assert_eq!(r.call(&x, "Quit", vec![]), Kept::Nowhere, "it is asked about as before");
        drop(s);
        r.settle();
        let u = r.undone();
        let is_there = matches!(&u[..], [Undone::Beside(p, _)] if text_of(p, 100_000, &Stop::new()).unwrap().contains("MINE1"));
        all.n += 1; all.beside += is_there as usize;
        if !is_there { all.faults.push(format!("PowerPoint was quit, and their words are gone: {u:?}")); }
        all.end("PowerPoint");
        let _ = std::fs::remove_dir_all(&f);
    });
}
