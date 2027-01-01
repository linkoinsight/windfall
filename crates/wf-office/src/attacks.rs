//! What can go wrong between a change in a document and its undo, against programs that are not there (see `pretend`).
use crate::keep::{Again, Changes, Document, Kept, Undone, Why, undo};
use crate::pretend::*;
use crate::thing::Thing;
use crate::{Any, under};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;

/// One request and its undo.
struct Try { f: Folder, stop: Stop, c: Option<Changes> }
impl Try {
    fn new() -> Try { let f = Folder::new(); std::fs::create_dir_all(f.0.join("Documents")).unwrap(); let c = Some(Changes::new(&f.0.join("place"))); Try { f, stop: Stop::new(), c } }
    fn path(&self, n: &str) -> String { self.f.path(n) }
    fn place(&self) -> PathBuf { self.f.0.join("place") }
    fn home(&self) -> PathBuf { self.f.0.join("Documents") }
    /// As wf-work does it. Whether it was said to be kept.
    fn call(&mut self, t: &Thing, member: &str, args: Vec<Any>) -> bool {
        let c = self.c.as_mut().unwrap();
        under(&self.stop, || { let kept = c.keep(t, member, false, &args).is_all(); let _ = c.step(t, member, false, &args, || t.call(member, args.clone(), vec![])); kept })
    }
    fn set(&mut self, t: &Thing, member: &str, v: Any) -> bool {
        let c = self.c.as_mut().unwrap();
        under(&self.stop, || { let kept = c.keep(t, member, true, &[]).is_all(); let _ = c.step(t, member, true, &[], || t.set(member, v)); kept })
    }
    fn settle(&mut self) { let c = self.c.as_mut().unwrap(); under(&self.stop, || c.settle()); }
    /// The names of what there is to take back.
    fn end(&mut self) -> Vec<String> { let c = self.c.take().unwrap(); under(&self.stop, || c.end()).into_iter().map(|d| d.name).collect() }
    fn undo(&self) -> Vec<Undone> { undo(&self.place(), &self.home(), &Stop::new()).into_iter().map(|x| x.1).collect() }
    fn copies(&self) -> usize { std::fs::read_dir(self.place()).map_or(0, |d| d.flatten().filter(|e| e.file_name() != "office.json").count()) }
}
fn t(s: &str) -> Any { Any::Text(s.into()) }
fn letter(x: &Try, app: &Rc<App>) -> Rc<Doc> { let d = app.open(&x.path("Letter.docx"), "Dear Anna. "); run(&[app]); d }
/// What a file holds, as the pretend ones write it.
fn holds(p: &std::path::Path) -> String { let b = std::fs::read(p).unwrap_or_default(); let z = crate::zip::Zip::open(crate::zip::Source::Bytes(&b)); z.and_then(|z| z.read("word/document.xml", &Stop::new())).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() }
fn beside(u: &[Undone]) -> (PathBuf, Why) { match u { [Undone::Beside(p, w)] => (p.clone(), *w), o => panic!("{o:?}") } }

// ---- what is said to be kept is kept

#[test]
fn word_is_kept_twice_over() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "How are you? ");
    assert!(x.call(&app.content(&d), "ReplaceAll", vec![]));
    assert_eq!(d.undo.borrow().len(), 2, "one step with Ctrl+Z, and the person's before it: {:?}", d.undo.borrow());
    assert_eq!(d.undo.borrow()[1].by, "Windfall");
    assert!(app.record.borrow().is_none(), "the record is closed");
    x.settle();
    assert!(x.c.as_ref().unwrap().has_changed());
    assert_eq!(x.end(), ["Letter.docx"]);
    assert_eq!(x.copies(), 1);
    assert_eq!(x.undo(), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. How are you? ");
    // Again: nothing is left to do, and nothing of the person's goes.
    assert_eq!(x.undo(), [Undone::There]);
    assert_eq!(d.text(), "Dear Anna. How are you? ");
    assert_eq!(x.f.names(), ["Letter.docx"]);
}
#[test]
fn in_the_cloud_never_saved_and_an_old_word() {
    for (app, name) in [(App::word(), "https://example.sharepoint.com/sites/a/Letter.docx"), (App::word(), "Document1"), (App::old_word(), "https://example.sharepoint.com/a/Letter.docx"), (App::old_word(), "Document1"), (App::excel(), "https://example.sharepoint.com/a/Budget.xlsx"), (App::excel(), "Book1")] {
        let mut x = Try::new();
        let d = app.open(name, "Dear Anna. ");
        d.saved.set(false);
        run(&[&app]);
        assert!(x.call(&app.content(&d), "InsertAfter", vec![t("Bye.")]), "{name}");
        assert_eq!(*d.full.borrow(), name, "it goes by its own name still");
        assert!(!d.saved.get());
        assert_eq!(x.copies(), 1, "{name}");
        assert_eq!(x.end().len(), 1);
        app.closes(&d, false);
        let (p, why) = beside(&x.undo());
        assert_eq!((p.parent(), why), (Some(&*x.home()), Why::Closed), "{name}");
        assert!(holds(&p).contains("Dear Anna.") && !holds(&p).contains("Bye"), "{name}: {}", holds(&p));
    }
}
#[test]
fn excel_is_never_asked_in_the_way_that_renames_it() {
    // SaveCopyAs fails or lies: then its other way must not be tried either.
    for w in [Ways { copy_fails: true, ..App::excel().ways }, Ways { lies: true, ..App::excel().ways }, Ways { half: true, ..App::excel().ways }] {
        let mut x = Try::new();
        let app = App::new(w);
        let d = app.open(&x.path("Budget.xlsx"), "1");
        d.saved.set(false);
        assert!(!x.call(&app.content(&d), "InsertAfter", vec![t("2")]), "{w:?}");
        assert_eq!(*d.full.borrow(), x.path("Budget.xlsx"));
        assert!(!app.calls.borrow().contains(&"IPersistFile::Save".to_string()));
        assert_eq!(x.end(), Vec::<String>::new(), "and nothing is offered");
        assert!(matches!(&x.undo()[..], [Undone::Not(h)] if h.again == Again::Never), "and whoever asks all the same hears that it stays");
    }
    // One of an unknown make that has only the way that renames: it is not said to be kept.
    let mut x = Try::new();
    let app = App::new(Ways { persist: true, persist_renames: true, ..Ways::default() });
    let d = app.open("Drawing1", "1");
    assert!(!x.call(&app.content(&d), "InsertAfter", vec![t("2")]));
    assert_eq!(*d.full.borrow(), "Drawing1");
}
#[test]
fn its_own_file_when_nothing_else_goes() {
    let mut x = Try::new();
    let app = App::new(Ways { copy_fails: true, copy_as: true, ..Ways::default() });
    let d = app.open(&x.path("Show.pptx"), "one");
    assert!(x.call(&app.content(&d), "InsertAfter", vec![t("two")]), "it was saved, so its file is a copy of it");
    let mut y = Try::new();
    d.saved.set(false);
    assert!(!y.call(&app.content(&d), "InsertAfter", vec![t("three")]), "and here it was not");
}
#[test]
fn as_one_text_only_without_macros_or_password() {
    for (macros, locked, is) in [(false, false, true), (true, false, false), (false, true, false)] {
        let mut x = Try::new();
        let app = App::new(Ways { undo: true, xml: true, macros, locked, ..Ways::default() });
        let d = app.open("Document1", "Dear");
        d.saved.set(false);
        assert_eq!(x.call(&app.content(&d), "Delete", vec![]), is);
    }
}
#[test]
fn what_is_in_no_document_is_not_kept() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    let Ok(Any::Thing(bars)) = under(&x.stop, || app.thing().get("CommandBars")) else { panic!() };
    assert!(!x.call(&bars, "Reset", vec![]), "the bars of the program are in no document");
    assert!(!x.set(&app.thing(), "DisplayAlerts", Any::Bool(false)));
    assert_eq!(d.text(), "Dear Anna. ");
    assert!(x.end().is_empty(), "nothing was changed, so nothing is offered");
    assert_eq!(x.copies(), 0);
}
#[test]
fn a_new_one_has_nothing_to_go_back_to() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        let old = letter(&x, &app);
        let Ok(Any::Thing(all)) = under(&x.stop, || app.thing().get("Documents")) else { panic!() };
        assert!(x.call(&all, "Add", vec![]));
        let new = app.docs.borrow()[0].clone();
        assert!(!Rc::ptr_eq(&old, &new));
        assert!(x.call(&app.content(&new), "InsertAfter", vec![t("made by us")]));
        assert_eq!(x.copies(), 0);
        x.settle();
        // The next script finds the person's words in it.
        app.types(&new, " and by them");
        assert!(x.call(&app.content(&new), "Delete", vec![]));
        assert_eq!(x.end().len(), 1);
        if app.ways.undo { assert_eq!(x.undo(), [Undone::Whole]); assert_eq!(new.text(), "made by us and by them"); } else { assert!(holds(&beside(&x.undo()).0).contains("and by them")); }
        assert_eq!(old.text(), "Dear Anna. ");
    }
}
#[test]
fn the_program_itself_and_all_that_it_has_open() {
    let mut x = Try::new();
    let app = App::word();
    let (a, b) = (app.open(&x.path("a.docx"), "one"), app.open(&x.path("b.docx"), "two"));
    run(&[&app]);
    // What a macro does besides is in no copy, and that is said; both documents are there all the same.
    assert!(!x.call(&app.thing(), "Run", vec![t("Wipe")]));
    assert_eq!(x.copies(), 2);
    assert_eq!((a.text(), b.text()), (String::new(), String::new()));
    assert_eq!(x.end().len(), 2);
    assert_eq!(x.undo(), [Undone::Whole, Undone::Whole]);
    assert_eq!((a.text().as_str(), b.text().as_str()), ("one", "two"));
    // More than are kept: that is said.
    let mut x = Try::new();
    for i in 0..9 { app.open(&x.path(&format!("{i}.docx")), "x"); }
    assert!(!x.call(&app.thing(), "Run", vec![t("Wipe")]));
}
/// Large ones: the person does not wait for ever, and it is not said that all are kept.
#[test]
fn large_ones_and_the_program_itself() {
    let mut x = Try::new();
    let app = App::new(Ways { slow: 1100, ..App::excel().ways });
    for i in 0..6 { let d = app.open(&x.path(&format!("{i}.xlsx")), "x"); app.types(&d, "y"); }
    let from = Instant::now();
    let c = x.c.as_mut().unwrap();
    assert!(!under(&x.stop, || c.keep(&app.thing(), "Calculate", false, &[]).is_all()));
    assert!(from.elapsed() < Duration::from_millis(4600), "{:?}", from.elapsed());
    // How many go into the time depends on what else the computer does.
    assert!((2..=3).contains(&x.copies()), "{}", x.copies());
    // Those that are as their files are cost no more than those: Excel makes no copy of them.
    let mut x = Try::new();
    app.docs.borrow_mut().clear();
    for i in 0..6 { app.open(&x.path(&format!("{i}.xlsx")), "x"); }
    let c = x.c.as_mut().unwrap();
    under(&x.stop, || c.keep(&app.thing(), "Calculate", false, &[]));
    assert_eq!(x.copies(), 6);
}
#[test]
fn closing_without_saving_loses_nothing() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "Not saved yet. ");
    assert!(x.call(&app.document(&d), "Close", vec![Any::Bool(false)]));
    assert_eq!(x.end(), ["Letter.docx"]);
    let (p, why) = beside(&x.undo());
    assert_eq!((p, why), (x.f.0.join("Letter (earlier).docx"), Why::Closed));
    assert!(holds(&x.f.0.join("Letter (earlier).docx")).contains("Not saved yet"));
    // And when all of it was saved, closing it has changed nothing.
    let mut x = Try::new();
    let d = letter(&x, &app);
    assert!(x.call(&app.document(&d), "Close", vec![Any::Bool(false)]));
    assert!(x.end().is_empty());
}
#[test]
fn quitting_with_work_in_it() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "Not saved yet. ");
    assert!(x.call(&app.thing(), "Quit", vec![]));
    assert_eq!(x.end(), ["Letter.docx"]);
    assert!(holds(&beside(&x.undo()).0).contains("Not saved yet"));
}
#[test]
fn a_change_that_was_none() {
    for app in [App::word(), App::excel()] {
        for is_saved in [true, false] {
            let mut x = Try::new();
            let d = letter(&x, &app);
            if !is_saved { app.types(&d, "a"); }
            x.call(&app.document(&d), "Activate", vec![]);
            x.settle();
            assert!(!x.c.as_ref().unwrap().has_changed());
            assert!(x.end().is_empty(), "{is_saved}");
            assert_eq!(x.copies(), 0);
        }
    }
}

/// "Do not ask whether to save": it says that it is saved, and is not. Set by our script, or by a macro that it runs.
#[test]
fn a_program_that_is_told_to_say_it_is_saved() {
    for app in [App::word(), App::excel()] {
        for by_macro in [false, true] {
            let mut x = Try::new();
            let d = letter(&x, &app);
            if by_macro {
                let (c, content) = (x.c.as_mut().unwrap(), app.content(&d));
                under(&x.stop, || c.step(&app.thing(), "Run", false, &[], || { content.call("Delete", vec![], vec![]).unwrap(); d.saved.set(true); }));
            } else {
                x.call(&app.content(&d), "Delete", vec![]);
                x.set(&app.document(&d), "Saved", Any::Bool(true));
            }
            assert_eq!(x.end(), ["Letter.docx"], "it was changed, whatever it says");
            match &x.undo()[..] { [Undone::Whole] => assert_eq!(d.text(), "Dear Anna. "), u => { let (p, why) = beside(u); assert_eq!(why, Why::NoWay); assert!(holds(&p).contains("Anna")); } }
        }
    }
}

// ---- the person's own work

#[test]
fn what_they_wrote_since_stays() {
    for app in [App::word(), App::excel()] {
        for bold in [false, true] {
            let mut x = Try::new();
            let d = letter(&x, &app);
            x.call(&app.content(&d), "Delete", vec![]);
            x.end();
            if bold { app.types(&d, "a"); app.makes_bold(&d); } else { app.types(&d, "My own words."); }
            let (now, steps) = (d.body.borrow().clone(), d.undo.borrow().len());
            let (p, why) = beside(&x.undo());
            assert_eq!((&*d.body.borrow(), d.undo.borrow().len()), (&now, steps), "not a letter of it is touched");
            assert_eq!(why, if app.ways.undo { Why::Newer } else { Why::NoWay });
            assert_eq!(p, x.f.0.join("Letter (earlier).docx"));
            assert!(holds(&p).contains("Dear Anna."));
            // Again gives the same one, not another.
            assert_eq!(beside(&x.undo()).0, p);
            assert_eq!(x.f.names(), ["Letter (earlier).docx", "Letter.docx"]);
        }
    }
}
/// Only its looks were changed: the text says nothing about that.
#[test]
fn bold_alone_is_a_change() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "InsertAfter", vec![t("Bye.")]);
    x.end();
    app.makes_bold(&d);
    let now = d.body.borrow().clone();
    assert_eq!(beside(&x.undo()).1, Why::Newer);
    assert_eq!(*d.body.borrow(), now);
}
#[test]
fn words_between_two_of_our_steps() {
    // In the middle of a script, and between two of them.
    for settles in [false, true] {
        let mut x = Try::new();
        let app = App::word();
        let d = letter(&x, &app);
        x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
        if settles { x.settle(); }
        app.types(&d, "MINE. ");
        x.call(&app.content(&d), "InsertAfter", vec![t("Two. ")]);
        assert_eq!(x.end().len(), 1);
        assert_eq!(beside(&x.undo()).1, Why::Newer);
        assert_eq!(d.text(), "Dear Anna. One. MINE. Two. ");
    }
    // Bold between two scripts.
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
    x.settle();
    app.makes_bold(&d);
    x.call(&app.content(&d), "InsertAfter", vec![t("Two. ")]);
    x.end();
    let now = d.body.borrow().clone();
    assert_eq!(beside(&x.undo()).1, Why::Newer);
    assert_eq!(*d.body.borrow(), now);
}
/// It was asked about, and they wrote on while the question stood.
#[test]
fn words_between_the_question_and_the_change() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        let d = letter(&x, &app);
        let c = x.c.as_mut().unwrap();
        assert!(under(&x.stop, || c.keep(&app.content(&d), "Delete", false, &[]).is_all()));
        app.types(&d, "MINE. ");
        under(&x.stop, || c.step(&app.content(&d), "Delete", false, &[], || app.content(&d).call("Delete", vec![], vec![]))).unwrap();
        x.end();
        assert_eq!(x.copies(), 1);
        match &x.undo()[..] { [Undone::Whole] => assert_eq!(d.text(), "Dear Anna. MINE. "), u => assert!(holds(&beside(u).0).contains("MINE")) }
    }
}
#[test]
fn they_took_it_back_themselves() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "MINE. ");
    x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
    x.end();
    under(&Stop::new(), || app.document(&d).call("Undo", vec![], vec![])).unwrap();
    assert_eq!(d.text(), "Dear Anna. MINE. ");
    assert_eq!(x.undo(), [Undone::There]);
    assert_eq!(d.text(), "Dear Anna. MINE. ");
}
#[test]
fn what_word_does_by_itself_is_not_their_work() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
    x.call(&app.document(&d), "Activate", vec![]);
    x.call(&app.content(&d), "InsertAfter", vec![t("Two. ")]);
    x.end();
    d.is_proofed.set(true);
    d.edits.set(99);
    assert_eq!(x.undo(), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. ");
}
#[test]
fn undo_that_does_not_get_there_leaves_it_as_it_was() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "MINE. ");
    for i in 0..3 { x.call(&app.content(&d), "InsertAfter", vec![t(&format!("{i}. "))]); }
    x.end();
    // Word has let go of the oldest of our steps.
    let now = d.body.borrow().clone();
    d.undo.borrow_mut().drain(..3);
    assert_eq!(beside(&x.undo()).1, Why::NoWay);
    assert_eq!(*d.body.borrow(), now);
    // Or does not take anything back at all.
    let mut x = Try::new();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    d.no_undo.set(true);
    assert_eq!(beside(&x.undo()).1, Why::NoWay);
    assert_eq!(d.text(), "");
}

// ---- when it is closed

#[test]
fn closed_with_our_change_in_it() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        let d = letter(&x, &app);
        x.call(&app.content(&d), "Delete", vec![]);
        x.call(&app.document(&d), "Save", vec![]);
        x.end();
        app.closes(&d, false);
        assert!(!holds(&x.f.0.join("Letter.docx")).contains("Anna"));
        // The program is gone, and we were started anew: only what is on the disk is known.
        app.is_gone.set(true);
        assert_eq!(x.undo(), [Undone::Whole]);
        assert!(holds(&x.f.0.join("Letter.docx")).contains("Dear Anna."));
        assert_eq!(x.undo(), [Undone::There]);
        assert_eq!(x.f.names(), ["Letter.docx"], "nothing is left behind");
    }
}
#[test]
fn closed_and_worked_on() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.call(&app.document(&d), "Save", vec![]);
    x.end();
    app.types(&d, "MINE. ");
    app.closes(&d, true);
    assert_eq!(beside(&x.undo()), (x.f.0.join("Letter (earlier).docx"), Why::Newer));
    assert!(holds(&x.f.0.join("Letter.docx")).contains("MINE"));
    assert!(holds(&x.f.0.join("Letter (earlier).docx")).contains("Anna"));
    // Of the same size and with the same time, and still not what we left.
    let mut x = Try::new();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "InsertAfter", vec![t("aaaa")]);
    x.call(&app.document(&d), "Save", vec![]);
    x.end();
    let p = x.f.0.join("Letter.docx");
    let when = std::fs::metadata(&p).unwrap().modified().unwrap();
    d.body.borrow_mut()[1].0 = "MINE".into();
    d.save();
    app.closes(&d, false);
    std::fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    assert_eq!(beside(&x.undo()).1, Why::Newer);
    assert!(holds(&p).contains("MINE"));
}
#[test]
fn closed_without_our_change() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        let d = letter(&x, &app);
        x.call(&app.content(&d), "Delete", vec![]);
        x.end();
        app.closes(&d, false);
        assert_eq!(x.undo(), [Undone::There], "they did not save it: all is as it was");
        assert_eq!(x.f.names(), ["Letter.docx"]);
        // Opened again it is as it was too.
        let mut x = Try::new();
        let d = letter(&x, &app);
        x.call(&app.content(&d), "Delete", vec![]);
        x.end();
        app.closes(&d, false);
        letter(&x, &app);
        assert_eq!(x.undo(), [Undone::There]);
        // But what had not been saved before we came would be lost.
        let mut x = Try::new();
        let d = letter(&x, &app);
        app.types(&d, "MINE. ");
        x.call(&app.content(&d), "Delete", vec![]);
        x.end();
        app.closes(&d, false);
        assert!(holds(&beside(&x.undo()).0).contains("MINE"));
    }
}
#[test]
fn saved_by_our_step_is_saved_again() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.call(&app.document(&d), "Save", vec![]);
    x.end();
    assert_eq!(x.undo(), [Undone::Whole]);
    assert!(holds(&x.f.0.join("Letter.docx")).contains("Dear Anna."), "on the disk as well");
    // Not saved by us: then it is not saved for them either.
    let mut x = Try::new();
    let d = letter(&x, &app);
    app.types(&d, "MINE. ");
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    assert_eq!(x.undo(), [Undone::Whole]);
    assert!(!d.saved.get() && !holds(&x.f.0.join("Letter.docx")).contains("MINE"));
}
#[test]
fn saved_under_another_name() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    let to = x.path("Other.docx");
    x.call(&app.document(&d), "SaveAs2", vec![t(&to)]);
    x.call(&app.content(&d), "InsertAfter", vec![t("new")]);
    assert_eq!(x.end(), ["Letter.docx"], "it is one document still");
    assert!(holds(&x.f.0.join("Letter.docx")).contains("Anna"));
    assert_eq!(x.undo(), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. ");
}

// ---- when the world is in the way

fn changed_and_closed(x: &mut Try, app: &Rc<App>) { let d = letter(x, app); x.set(&app.content(&d), "Text", t("ours")); x.call(&app.document(&d), "Save", vec![]); x.end(); app.closes(&d, false); }
#[test]
fn another_program_has_the_file_open() {
    let mut x = Try::new();
    let app = App::word();
    changed_and_closed(&mut x, &app);
    let p = x.f.0.join("Letter.docx");
    // As Word itself holds one: others may read it.
    let held = std::fs::OpenOptions::new().read(true).write(true).share_mode(1).open(&p).unwrap();
    assert_eq!(beside(&x.undo()), (x.f.0.join("Letter (earlier).docx"), Why::Held));
    drop(held);
    assert!(!holds(&p).contains("Anna"));
    // As before on the disk, but open somewhere we do not get to: nobody can say that nothing has happened to it.
    let mut x = Try::new();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    run(&[]);
    let _held = std::fs::OpenOptions::new().read(true).write(true).share_mode(1).open(x.f.0.join("Letter.docx")).unwrap();
    assert_eq!(beside(&x.undo()).1, Why::Held);
}
#[test]
fn it_may_not_be_written_to() {
    let mut x = Try::new();
    let app = App::word();
    changed_and_closed(&mut x, &app);
    let p = x.f.0.join("Letter.docx");
    let mut may = std::fs::metadata(&p).unwrap().permissions();
    may.set_readonly(true);
    std::fs::set_permissions(&p, may.clone()).unwrap();
    let u = x.undo();
    let now = holds(&p);
    #[allow(clippy::permissions_set_readonly_false)]
    may.set_readonly(false);
    let _ = std::fs::set_permissions(&p, may);
    assert_eq!(beside(&u).1, Why::Held);
    assert!(!now.is_empty() && !now.contains("Anna"));
    assert_eq!(x.f.names(), ["Letter (earlier).docx", "Letter.docx"], "nothing is left lying");
}
#[test]
fn the_file_the_folder_or_the_drive_is_gone() {
    let app = App::word();
    let mut x = Try::new();
    changed_and_closed(&mut x, &app);
    std::fs::remove_file(x.f.0.join("Letter.docx")).unwrap();
    assert_eq!(beside(&x.undo()), (x.f.0.join("Letter (earlier).docx"), Why::Gone));
    // The folder, and a drive that is not there: a letter that no drive has.
    for to in ["Folder".to_string(), free_drive()] {
        let mut x = Try::new();
        std::fs::create_dir_all(x.f.0.join("In")).unwrap();
        let d = app.open(&x.path("In\\Letter.docx"), "Dear Anna. ");
        run(&[&app]);
        x.call(&app.content(&d), "Delete", vec![]);
        x.call(&app.document(&d), "Save", vec![]);
        x.end();
        app.closes(&d, false);
        if to == "Folder" { std::fs::remove_dir_all(x.f.0.join("In")).unwrap(); } else {
            let n = x.place().join("office.json");
            let j = std::fs::read_to_string(&n).unwrap().replace(&x.path("In\\Letter.docx").replace('\\', "\\\\"), &format!("{to}:\\\\In\\\\Letter.docx"));
            std::fs::write(&n, j).unwrap();
        }
        let from = Instant::now();
        assert_eq!(beside(&x.undo()), (x.home().join("Letter (earlier).docx"), Why::Gone));
        assert!(from.elapsed() < Duration::from_secs(3));
        assert!(!x.f.0.join("In").exists() || to != "Folder", "it is not made anew");
    }
}
fn free_drive() -> String { ('D'..='Z').rev().find(|l| !std::path::Path::new(&format!("{l}:\\")).exists()).unwrap().to_string() }
#[test]
fn the_name_is_taken_by_something_new() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    app.types(&d, "MINE.");
    std::fs::write(x.f.0.join("Letter (earlier).docx"), "theirs").unwrap();
    std::fs::create_dir_all(x.f.0.join("Letter (earlier 2).docx")).unwrap();
    assert_eq!(beside(&x.undo()).0, x.f.0.join("Letter (earlier 3).docx"));
    assert_eq!(std::fs::read(x.f.0.join("Letter (earlier).docx")).unwrap(), b"theirs");
    // They have thrown it away, and want it after all.
    std::fs::remove_file(x.f.0.join("Letter (earlier 3).docx")).unwrap();
    assert_eq!(beside(&x.undo()).0, x.f.0.join("Letter (earlier 3).docx"));
    assert!(x.f.0.join("Letter (earlier 3).docx").is_file());
}
#[test]
fn nowhere_to_lay_it_is_said() {
    let mut x = Try::new();
    let app = App::word();
    let d = app.open("Document1", "Dear");
    d.saved.set(false);
    run(&[&app]);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    app.closes(&d, false);
    std::fs::remove_dir_all(x.home()).unwrap();
    assert!(matches!(&x.undo()[..], [Undone::Not(why)] if why.contains("place") && why.again == Again::Later && x.undo()[0].may_pass()), "{:?}", x.undo());
    std::fs::create_dir_all(x.home()).unwrap();
    assert_eq!(beside(&x.undo()).1, Why::Closed, "and it can be tried again");
}
#[test]
fn busy_and_stopped() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.busy.set(3);
    assert!(x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]), "it is waited for");
    x.end();
    let stop = Stop::new();
    stop.set();
    assert!(matches!(&undo(&x.place(), &x.home(), &stop)[..], [(_, Undone::Not(why))] if why.again == Again::Later), "nothing has to be closed for it");
    assert_eq!(d.text(), "Dear Anna. One. ");
    app.busy.set(u32::MAX);
    let (stop, from) = (Stop::new(), Instant::now());
    let s = stop.clone();
    let h = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(200)); s.set(); Instant::now() });
    assert!(matches!(&undo(&x.place(), &x.home(), &stop)[..], [(_, Undone::Not(_))]));
    let after = h.join().unwrap().elapsed();
    eprintln!("stopped after {after:?}");
    // 20 ms, and room for the other tests that run beside. Unheard it would go on for 15 s.
    assert!(after < Duration::from_secs(2), "{:?}", from.elapsed());
    app.busy.set(0);
    assert_eq!(x.undo(), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. ");
}
#[test]
fn a_stop_in_the_middle_of_a_step() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    let (c, content) = (x.c.as_mut().unwrap(), app.content(&d));
    let stop = x.stop.clone();
    under(&x.stop, || c.step(&content, "InsertAfter", false, &[], || { content.call("InsertAfter", vec![t("One. ")], vec![]).unwrap(); stop.set(); assert!(content.call("InsertAfter", vec![t("Two. ")], vec![]).is_err()); }));
    assert!(app.record.borrow().is_none(), "the record is closed all the same");
    assert_eq!(x.end(), ["Letter.docx"]);
    assert_eq!(x.undo(), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. ");
}
/// Two requests one after the other: the last one first.
#[test]
fn two_requests() {
    let app = App::word();
    let mut x = Try::new();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
    x.end();
    let second = x.f.0.join("place2");
    x.c = Some(Changes::new(&second));
    x.call(&app.content(&d), "ReplaceAll", vec![]);
    x.end();
    let take = |p: &std::path::Path| undo(p, &x.home(), &Stop::new()).into_iter().map(|u| u.1).collect::<Vec<_>>();
    // The first one alone would take the second with it.
    let now = d.text();
    assert_eq!(beside(&take(&x.place())).1, Why::Newer);
    assert_eq!(d.text(), now);
    assert_eq!(take(&second), [Undone::Whole]);
    assert_eq!(d.text(), "Dear Anna. One. ");
}
/// Windfall itself ends in the middle: nothing is settled, and the notes are all there is.
#[test]
fn we_are_gone_in_the_middle() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    std::mem::forget(x.c.take());
    assert_eq!(beside(&x.undo()).1, Why::Newer, "how our step has left it is not known");
    assert!(holds(&x.f.0.join("Letter (earlier).docx")).contains("Anna"));
    assert_eq!(d.text(), "");
}
#[test]
fn notes_that_are_broken() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    let at = x.place().join("office.json");
    let good = std::fs::read_to_string(&at).unwrap();
    let mut n = 5u64;
    let mut next = |most: usize| { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (n >> 33) as usize % most };
    for _ in 0..150 {
        let mut b = good.clone().into_bytes();
        for _ in 0..1 + next(4) { let i = next(b.len()); match next(3) { 0 => b.truncate(i.max(1)), 1 => b[i] = next(256) as u8, _ => { b.remove(i); } } if b.len() < 2 { break; } }
        std::fs::write(&at, b).unwrap();
        x.undo();
        d.body.replace(vec![(String::new(), false)]);
    }
    // One that speaks of a copy somewhere else is not followed there.
    std::fs::write(x.f.0.join("secret.docx"), "theirs").unwrap();
    let copy = std::fs::read_dir(x.place()).unwrap().flatten().find(|e| e.file_name() != "office.json").unwrap().file_name().to_string_lossy().into_owned();
    std::fs::write(&at, good.replace(&copy, "..\\\\secret.docx")).unwrap();
    app.types(&d, "a");
    assert!(x.undo().iter().all(|u| !matches!(u, Undone::Beside(..) | Undone::Whole)));
}
/// What came from the internet is still marked so, and its copy too.
#[test]
fn the_mark_of_the_internet() {
    let mut x = Try::new();
    let app = App::excel();
    let d = letter(&x, &app);
    let mark = "[ZoneTransfer]\r\nZoneId=3\r\n";
    std::fs::write(x.path("Letter.docx:Zone.Identifier"), mark).unwrap();
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    beside(&x.undo());
    assert_eq!(std::fs::read_to_string(x.path("Letter (earlier).docx:Zone.Identifier")).unwrap(), mark);
}

// ---- anything in any order

/// Whatever we and the person do: no word of theirs is ever gone from both the document and what is laid beside it.
#[test]
fn any_order() {
    let rounds: u64 = std::env::var("WF_KEEP_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(1);
    let (mut whole, mut there, mut laid, mut none) = (0, 0, 0, 0);
    for seed in 0..150 * rounds {
        let mut n = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x55;
        let mut next = |most: usize| { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (n >> 33) as usize % most };
        let mut x = Try::new();
        let app = if next(3) == 0 { App::excel() } else { App::word() };
        let name = if next(4) == 0 { "Document1".to_string() } else { x.path("Letter.docx") };
        let d = app.open(&name, "start ");
        run(&[&app]);
        // Now and then the person keeps their hands off it.
        let quiet = next(2) == 0;
        let mut said: Vec<String> = Vec::new();
        let word = |said: &mut Vec<String>| { let w = format!("w{}q ", said.len()); said.push(w.clone()); w };
        if next(2) == 0 { let w = word(&mut said); app.types(&d, &w); }
        for _ in 0..1 + next(6) {
            match next(if quiet { 7 } else { 8 }) {
                0..3 => { x.call(&app.content(&d), "InsertAfter", vec![t("ours ")]); }
                3 => { x.set(&app.content(&d), "Bold", Any::Bool(next(2) == 0)); }
                4 => { x.call(&app.document(&d), "Save", vec![]); }
                5 => { x.call(&app.document(&d), "Activate", vec![]); }
                6 => x.settle(),
                _ => { let w = word(&mut said); app.types(&d, &w); }
            }
        }
        let offered = x.end();
        if !quiet && next(2) == 0 { let w = word(&mut said); app.types(&d, &w); }
        if !quiet && next(3) == 0 { app.makes_bold(&d); }
        if next(4) == 0 { app.closes(&d, true); if next(2) == 0 { app.is_gone.set(true); } }
        for _ in 0..2 {
            let u = x.undo();
            assert_eq!(u.len(), offered.len());
            match u.first() { Some(Undone::Whole) => whole += 1, Some(Undone::There) => there += 1, Some(Undone::Beside(p, _)) => { laid += 1; assert!(!holds(p).contains("ours"), "{seed}"); } Some(o) => panic!("{o:?}"), None => none += 1 }
            let now = if d.is_open.get() || !d.is_file() { d.text() } else { holds(&x.f.0.join("Letter.docx")) };
            for w in &said { assert!(now.contains(w.as_str()), "{seed}: {w} is gone, {u:?}"); }
            if matches!(u.first(), Some(Undone::Whole)) { assert!(!now.contains("ours"), "{seed}: {now}"); }
        }
    }
    eprintln!("any order: {whole} whole, {there} there, {laid} beside, {none} nothing to take back");
    assert!(whole > 10 && there > 10 && laid > 10);
}

// ---- what they have saved, set and undone themselves stays theirs

/// What was in the file when they saved it is not written over, also when we have gone on after that and the program says "saved" as it did before.
#[test]
fn saved_by_them_between_two_of_our_steps() {
    for (make, name) in [(App::excel as fn() -> Rc<App>, "Budget.xlsx"), (App::word, "Letter.docx"), (App::old_word, "Letter.docx")] { for settles in [false, true] { for more in ["nothing", "a step", "a step and save"] { for theirs in ["typed", "bold"] {
        let what = format!("{name}, {settles}, {more}, {theirs}");
        let mut x = Try::new();
        let app = make();
        let d = app.open(&x.path(name), "Before. ");
        run(&[&app]);
        x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
        if settles { x.settle(); }
        if theirs == "bold" { app.makes_bold(&d); } else { app.types(&d, "MINE. "); }
        d.save();
        if more != "nothing" { x.call(&app.content(&d), "InsertAfter", vec![t("Two. ")]); }
        if more == "a step and save" { x.call(&app.document(&d), "Save", vec![]); }
        assert_eq!(x.end().len(), 1, "{what}");
        app.closes(&d, false);
        let left = std::fs::read(x.path(name)).unwrap();
        let (p, why) = beside(&x.undo());
        assert_eq!(std::fs::read(x.path(name)).unwrap(), left, "{what}: theirs was written over");
        assert!(why == Why::Newer && stand_of(&p).unwrap().body == [("Before. ".to_string(), false)], "{what}: {why:?}");
    } } } }
}
/// What we have saved ourselves, as often as we like, is not taken for theirs.
#[test]
fn saved_by_us_between_our_steps() {
    for (make, name) in [(App::excel as fn() -> Rc<App>, "Budget.xlsx"), (App::word, "Letter.docx"), (App::old_word, "Letter.docx")] { for settles in [false, true] { for closes in [false, true] {
        let mut x = Try::new();
        let app = make();
        let d = app.open(&x.path(name), "Before. ");
        run(&[&app]);
        for w in ["One. ", "Two. ", "Three. "] {
            x.call(&app.content(&d), "InsertAfter", vec![t(w)]);
            if settles { x.settle(); }
            x.call(&app.document(&d), "Save", vec![]);
            if settles { x.settle(); }
        }
        x.end();
        if closes { app.closes(&d, false); }
        let u = x.undo();
        if !closes && !app.ways.undo { assert_eq!(beside(&u).1, Why::NoWay); continue; }
        assert_eq!(u, [Undone::Whole], "{name}, {settles}, {closes}");
        assert_eq!(stand_of(x.path(name).as_ref()).unwrap().body, [("Before. ".to_string(), false)]);
    } } }
}
/// "Undone" is only said when all of it is as it was. What they have set since is theirs, whatever it is, and the way back is laid beside it.
#[test]
fn whatever_they_set_since() {
    for theirs in ["title", "tracking", "a style", "looks", "language", "bold", "nothing"] { for when in ["after it all", "between two scripts"] {
        let mut x = Try::new();
        let app = App::word();
        let d = letter(&x, &app);
        let b = d.stand();
        x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
        x.settle();
        let set = || match theirs { "title" => *d.title.borrow_mut() = "MINE".into(), "tracking" => d.tracks.set(true), "a style" => d.left.borrow_mut().push_str("<w:style w:styleId=\"MINE\"/>"), "looks" => app.colors(&d, "blue"), "language" => *d.tongue.borrow_mut() = "fi-FI".into(), "bold" => app.makes_bold(&d), _ => {} };
        if when != "after it all" { set(); }
        x.call(&app.content(&d), "InsertAfter", vec![t("Two. ")]);
        x.end();
        if when == "after it all" { set(); }
        let left = d.stand();
        let u = x.undo();
        if theirs == "nothing" { assert_eq!((u, d.stand()), (vec![Undone::Whole], b)); continue; }
        let (p, why) = beside(&u);
        assert!(why == Why::Newer && d.stand() == left && stand_of(&p) == Some(b), "{theirs}, {when}: {:?}", d.stand());
    } }
}
/// No more is taken back than we have put there ourselves, not even to look: what lies before it on the list is theirs.
#[test]
fn never_more_than_our_own() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    for w in ["A. ", "B. ", "C. ", "D. "] { app.types(&d, w); }
    x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]);
    for _ in 0..4 { x.call(&app.document(&d), "Activate", vec![]); }
    x.end();
    // Word has forgotten our step, as it does when it runs short of room.
    d.undo.borrow_mut().pop();
    app.calls.borrow_mut().clear();
    let left = d.stand();
    beside(&x.undo());
    assert_eq!((d.stand(), app.calls.borrow().iter().filter(|c| *c == "Undo").count(), app.calls.borrow().iter().filter(|c| *c == "Redo").count()), (left, 1, 1));
}

// ---- before the person is asked, and after

fn can(x: &mut Try, t: &Thing, member: &str) -> Kept { let c = x.c.as_mut().unwrap(); under(&x.stop, || c.can_keep(t, member, false, &[])) }
fn kept(x: &mut Try, t: &Thing, member: &str) -> Kept { let c = x.c.as_mut().unwrap(); under(&x.stop, || c.keep(t, member, false, &[])) }
fn asked(app: &App, what: &str) -> usize { app.calls.borrow().iter().filter(|c| *c == what).count() }
/// Whether a copy can be had is found out without one, and without a word to Excel that could empty the person's Ctrl+Z.
#[test]
fn the_question_costs_nothing() {
    for (name, is_saved) in [("Budget.xlsx", true), ("Budget.xlsx", false), ("Book1", false), ("https://example.sharepoint.com/a/Budget.xlsx", true), ("https://example.sharepoint.com/a/Budget.xlsx", false)] {
        let what = format!("{name}, {is_saved}");
        let mut x = Try::new();
        let app = App::excel();
        let d = app.open(&if name.starts_with("Budget") { x.path(name) } else { name.to_string() }, "1 ");
        run(&[&app]);
        app.types(&d, "2 ");
        app.types(&d, "3 ");
        // Excel empties it when it is told to save; when they save it themselves it stays.
        if is_saved { d.save(); }
        assert_eq!(can(&mut x, &app.content(&d), "Delete"), Kept::All, "{what}");
        assert_eq!((d.theirs.get(), d.saved.get(), asked(&app, "SaveCopyAs"), x.place().exists()), (2, is_saved, 0, false), "{what}: before their yes");
        assert_eq!(kept(&mut x, &app.content(&d), "Delete"), Kept::All, "{what}");
        assert_eq!(x.copies(), 1);
        // As its file is, the file is copied; else it goes only by Excel.
        let is_on_disk = is_saved && name.starts_with("Budget");
        assert_eq!((d.theirs.get(), asked(&app, "SaveCopyAs")), if is_on_disk { (2, 0) } else { (0, 1) }, "{what}: after it");
        let b = d.stand();
        x.call(&app.content(&d), "Delete", vec![]);
        x.end();
        assert_eq!(stand_of(&beside(&x.undo()).0), Some(b), "{what}");
    }
}
/// What cannot be kept is said before the question, and what turns out so after it as well: then nothing was changed yet.
#[test]
fn no_copy_after_all() {
    let mut x = Try::new();
    let app = App::new(Ways { copy_fails: true, ..App::excel().ways });
    let d = app.open(&x.path("Budget.xlsx"), "1 ");
    run(&[&app]);
    app.types(&d, "2 ");
    let not = Kept::Not(vec![Document { name: "Budget.xlsx".into(), file: Some(x.f.0.join("Budget.xlsx")), address: None }]);
    assert_eq!(can(&mut x, &app.content(&d), "Delete"), Kept::All, "nothing tells that its disk is full");
    assert_eq!(kept(&mut x, &app.content(&d), "Delete"), not);
    assert_eq!(kept(&mut x, &app.content(&d), "Delete"), not, "and again");
    // No way at all, and it is not as its file is.
    let mut x = Try::new();
    let app = App::new(Ways::default());
    let d = app.open(&x.path("Drawing.vsdx"), "1 ");
    assert_eq!(can(&mut x, &app.content(&d), "Delete"), Kept::All, "its file is a copy of it");
    app.types(&d, "2 ");
    assert!(matches!(can(&mut x, &app.content(&d), "Delete"), Kept::Not(all) if matches!(&all[..], [one] if one.name == "Drawing.vsdx" && one.file.is_some())));
    // In the cloud it is said where.
    let d = app.open("https://example.sharepoint.com/a/Drawing.vsdx", "1 ");
    d.saved.set(false);
    assert!(matches!(can(&mut x, &app.content(&d), "Delete"), Kept::Not(all) if matches!(&all[..], [one] if one.file.is_none() && one.address.as_deref() == Some("https://example.sharepoint.com/a/Drawing.vsdx"))));
}
/// Its file is not what it holds: it is locked, was written by somebody else since, or a script has told the document to say that it is saved.
#[test]
fn its_file_is_not_believed() {
    let app = App::excel();
    // An .xls lets nobody else read it while it is open.
    let mut x = Try::new();
    let d = app.open(&x.path("Budget.xls"), "1 ");
    run(&[&app]);
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(x.path("Budget.xls")).unwrap();
    assert_eq!((can(&mut x, &app.content(&d), "Delete"), kept(&mut x, &app.content(&d), "Delete"), asked(&app, "SaveCopyAs")), (Kept::All, Kept::All, 1));
    drop(held);
    // Opened only to be read, and somebody else has saved it since.
    let mut x = Try::new();
    let app = App::excel();
    let d = app.open(&x.path("Budget.xlsx"), "1 ");
    run(&[&app]);
    d.only_read.set(true);
    let b = d.stand();
    std::fs::write(x.path("Budget.xlsx"), b"somebody else's").unwrap();
    assert_eq!((can(&mut x, &app.content(&d), "Delete"), kept(&mut x, &app.content(&d), "Delete"), asked(&app, "SaveCopyAs")), (Kept::All, Kept::All, 1));
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    assert_eq!(stand_of(&beside(&x.undo()).0), Some(b));
    // It says that it is saved since a macro has told it to, and the next request comes.
    let mut x = Try::new();
    let app = App::excel();
    let d = app.open(&x.path("Budget.xlsx"), "1 ");
    run(&[&app]);
    let (c, content) = (x.c.as_mut().unwrap(), app.content(&d));
    under(&x.stop, || c.step(&app.thing(), "Run", false, &[], || { content.call("InsertAfter", vec![t("OURS ")], vec![]).unwrap(); d.saved.set(true); }));
    x.end();
    assert!(d.saved.get(), "a macro has done both in one go, and Excel gives no word of that");
    let b = d.stand();
    x.c = Some(Changes::new(&x.f.0.join("next")));
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    let u: Vec<Undone> = undo(&x.f.0.join("next"), &x.home(), &Stop::new()).into_iter().map(|u| u.1).collect();
    assert_eq!(stand_of(&beside(&u).0), Some(b), "the copy lacks what was never saved");
}
/// Notes from before this was told apart: what was unsure then is not put over anything now.
#[test]
fn unsure_in_an_older_note() {
    let mut x = Try::new();
    changed_and_closed(&mut x, &App::word());
    let n = x.place().join("office.json");
    let j = std::fs::read_to_string(&n).unwrap();
    assert!(j.contains("\"Torn\": false"), "{j}");
    std::fs::write(&n, j.replace("\"Torn\": false", "\"Torn\": false, \"Unsure\": true, \"Sure\": 1")).unwrap();
    beside(&x.undo());
}
/// The question stood open for long: the copy is taken anew, and where that fails it is said, and the old one never comes in the place of the file.
#[test]
fn kept_anew_after_a_long_question() {
    for fails in [false, true] {
        let mut x = Try::new();
        let app = App::excel();
        let d = app.open(&x.path("Budget.xlsx"), "1 ");
        run(&[&app]);
        app.types(&d, "2 ");
        assert_eq!(kept(&mut x, &app.content(&d), "Delete"), Kept::All);
        app.types(&d, "MINE ");
        let b = d.stand();
        std::thread::sleep(Duration::from_millis(2100));
        if fails { d.no_copy.set(true); }
        assert_eq!(kept(&mut x, &app.content(&d), "Delete").is_all(), !fails);
        assert_eq!(x.copies(), 1);
        // They were asked again, and want it all the same.
        let c = x.c.as_mut().unwrap();
        under(&x.stop, || { let _ = c.step(&app.content(&d), "Delete", false, &[], || app.content(&d).call("Delete", vec![], vec![])); let _ = c.step(&app.document(&d), "Close", false, &[], || app.document(&d).call("Close", vec![Any::Bool(true)], vec![])); });
        x.end();
        let left = std::fs::read(x.path("Budget.xlsx")).unwrap();
        let u = x.undo();
        if fails { beside(&u); assert_eq!(std::fs::read(x.path("Budget.xlsx")).unwrap(), left, "without what they wrote it is not put in its place"); } else { assert_eq!((u, stand_of(x.path("Budget.xlsx").as_ref())), (vec![Undone::Whole], Some(b))); }
    }
}

// ---- where it is laid, and what is said

/// However long the way there and its name are, counted as Windows does: it lies there, and under a name that its program can open wherever its own could.
#[test]
fn beside_it_far_down() {
    // The whole of the document's own path, and its name: letters, and signs that count twice.
    for (most, name) in [(259, "Letter.docx".to_string()), (240, "Letter.docx".into()), (244, "Letter.docx".into()), (300, "Letter.docx".into()), (259, format!("{}.docx", "Dear Anna and all of you ".repeat(4))), (200, "Budget.xlsx".to_string()), (218, "Budget.xlsx".into()), (240, "Budget.xlsx".into()), (247, "Budget.xlsx".into()), (258, "Budget.xlsx".into()), (259, "Budget.xlsx".into()), (262, "Budget.xlsx".into()), (400, "Budget.xlsx".into()),
        (218, format!("{}.xlsx", "Budget for the year ".repeat(4))), (258, format!("{}.xlsx", "Budget for the year ".repeat(5))), (400, format!("{}.xlsx", "x".repeat(250))), (400, format!("{}.xlsx", "\u{1F4C8}".repeat(120))), (258, format!("{}.xlsx", "\u{1F4C8}".repeat(40)))] {
        let mut x = Try::new();
        let (app, limit) = if name.ends_with("docx") { (App::word(), 259) } else { (App::excel(), 218) };
        let units = |s: &str| s.encode_utf16().count();
        let mut dir = x.f.0.to_string_lossy().into_owned();
        while units(&dir) + 1 + units(&name) < most { let left = most - units(&dir) - 1 - units(&name); if left < 2 { break; } let n = (left - 1).min(60); let n = if left - 1 - n == 1 { n - 1 } else { n }; dir.push('\\'); dir.push_str(&"d".repeat(n)); }
        std::fs::create_dir_all(&dir).unwrap();
        let full = format!("{dir}\\{name}");
        let d = app.open(&full, "1 ");
        run(&[&app]);
        let b = d.stand();
        x.call(&app.content(&d), "Delete", vec![]);
        x.end();
        if limit == 259 { app.types(&d, "MINE"); }
        // Something else lies there under that name.
        let (p, _) = beside(&x.undo());
        assert_eq!(stand_of(&p).as_ref(), Some(&b));
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        let (q, _) = beside(&x.undo());
        assert_eq!(stand_of(&q), Some(b));
        for p in [&p, &q] {
            let (t, home) = (p.to_string_lossy(), x.home());
            let longest = units(&dir) + units("\\ (earlier 999).xlsx") + units(&name).min(13) - 5;
            // Where nothing that lies beside it could be opened, and the document itself could, it is among their documents.
            assert_eq!(p.parent(), Some(if units(&full) <= limit && longest > limit { &*home } else { dir.as_ref() }), "{most}, {name}, {}", units(&dir));
            assert!(!t.starts_with(r"\\?") && t.contains(" (earlier") && t.get(t.len() - 5..) == name.get(name.len() - 5..), "{t}");
            assert!(units(&full) > limit || units(&t) <= limit, "{} was {}, and beside it {}", name, units(&full), units(&t));
        }
        app.closes(&d, false);
    }
}
/// The document was opened by the long way of writing its path: what we say has the usual one.
#[test]
fn beside_it_as_a_person_writes_it() {
    let mut x = Try::new();
    let app = App::excel();
    let d = app.open(&x.path("Budget.xlsx"), "1 ");
    *d.full.borrow_mut() = format!(r"\\?\{}", x.path("Budget.xlsx"));
    run(&[&app]);
    x.call(&app.content(&d), "Delete", vec![]);
    x.end();
    assert_eq!(beside(&x.undo()).0, x.f.0.join("Budget (earlier).xlsx"));
}
/// Let out of Protected View its macros stay switched off, and the program's own setting stands as it stood afterwards.
#[test]
fn let_out_of_protected_view() {
    for (at, by_name) in [(1, false), (1, true), (2, false), (3, true)] {
        let mut x = Try::new();
        let app = App::excel();
        let d = app.open(&x.path("Budget.xlsm"), "1 ");
        run(&[&app]);
        app.security.set(Some(at));
        let view = app.views(&d);
        // Written with or without its brackets.
        if by_name { under(&x.stop, || view.get("Edit").unwrap()); } else { assert!(x.call(&view, "Edit", vec![])); }
        assert_eq!((app.let_out_at.get(), app.security.get()), (Some(3), Some(at)));
    }
    // One that cannot be told so is not asked to.
    for by_name in [false, true] {
        let x = Try::new();
        let app = App::excel();
        let d = app.open(&x.path("Budget.xlsm"), "1 ");
        run(&[&app]);
        app.security.set(None);
        let view = app.views(&d);
        let r = under(&x.stop, || if by_name { view.get("Edit") } else { view.call("Edit", vec![], vec![]) });
        assert!(r.is_err_and(|e| e.contains("came from the internet")) && asked(&app, "Edit") == 0);
    }
}
/// Whether it helps to try again: not when the copy is gone, and with a box that is closed first when the program is busy with one.
#[test]
fn whether_to_try_again() {
    let changed = |app: &Rc<App>| { let mut x = Try::new(); let d = letter(&x, app); x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]); x.end(); (x, d) };
    let app = App::excel();
    let (x, _d) = changed(&app);
    for f in std::fs::read_dir(x.place()).unwrap().flatten().filter(|f| f.file_name() != "office.json") { std::fs::remove_file(f.path()).unwrap(); }
    let u = x.undo();
    assert!(matches!(&u[..], [Undone::Not(why)] if why.again == Again::Never && why.contains("Letter.docx") && why.to_string() == **why) && !u[0].may_pass(), "{u:?}");
    let app = App::word();
    let (x, d) = changed(&app);
    app.busy.set(u32::MAX);
    let u = crate::busy::once(|| x.undo());
    assert!(matches!(&u[..], [Undone::Not(why)] if why.again == Again::WhenFree) && u[0].may_pass(), "{u:?}");
    app.busy.set(0);
    assert_eq!((x.undo(), d.text()), (vec![Undone::Whole], "Dear Anna. ".to_string()));
}

#[test]
fn quick() {
    let mut x = Try::new();
    let app = App::word();
    let d = app.open(&x.path("Long.docx"), &"Some words in a line. ".repeat(50_000));
    run(&[&app]);
    let near = x.path("Short.docx");
    let (c, content) = (x.c.as_mut().unwrap(), app.content(&d));
    let at = Instant::now();
    under(&x.stop, || c.keep(&content, "InsertAfter", false, &[]));
    let first = at.elapsed();
    let mut each: Vec<Duration> = (0..60).map(|_| { let at = Instant::now(); under(&x.stop, || c.step(&content, "InsertAfter", false, &[], || ())); at.elapsed() }).collect();

    each.sort();
    let short = app.open(&near, "Some words. ");
    let content = app.content(&short);
    let mut small: Vec<Duration> = (0..60).map(|_| { let at = Instant::now(); under(&x.stop, || c.step(&content, "InsertAfter", false, &[], || ())); at.elapsed() }).collect();
    small.sort();
    let xml = "<w:r w:rsidR=\"00\"><w:rPr><w:b/><w:lang w:val=\"x\"/></w:rPr><w:t>Some words in a line. </w:t></w:r>".repeat(12_000);
    let doc = format!("<pkg:part pkg:name=\"/word/document.xml\">{xml}</pkg:part>");
    let at = Instant::now();
    let f = crate::flat::flat(&doc);
    eprintln!("1.1 MB of text: kept in {first:?}, a step {:?} in the middle, {:?} at most; a short one {:?}; {} kB of XML looked through in {:?}, {}", each[30], each[59], small[30], doc.len() >> 10, at.elapsed(), f.body.len());
    let at = Instant::now();
    under(&x.stop, || c.settle());
    eprintln!("settled in {:?}", at.elapsed());
    let mut undone: Vec<Duration> = (0..30).map(|_| { let mut x = Try::new(); let app = App::word(); let d = letter(&x, &app); for _ in 0..5 { x.call(&app.content(&d), "InsertAfter", vec![t("One. ")]); } x.end(); let at = Instant::now(); assert_eq!(x.undo(), [Undone::Whole]); at.elapsed() }).collect();
    undone.sort();
    eprintln!("five steps in a short one taken back in {:?} in the middle, {:?} at most", undone[15], undone[29]);
}

// ---- by somebody who has not built it

/// A request before this one has told it to say that it is saved, and their words are in no file.
fn said_saved(x: &mut Try, app: &Rc<App>, d: &Rc<Doc>, writes: bool) {
    app.types(d, "MINE ");
    if writes { x.call(&app.content(d), "InsertAfter", vec![t("ours ")]); }
    x.set(&app.document(d), "Saved", Any::Bool(true));
    assert!(d.saved.get());
    x.end();
    assert!(!d.saved.get(), "they are asked again when they close it");
    x.c = Some(Changes::new(&x.f.0.join("next")));
}
fn next(x: &Try) -> Vec<Undone> { undo(&x.f.0.join("next"), &x.home(), &Stop::new()).into_iter().map(|u| u.1).collect() }
#[test]
fn said_to_be_saved_and_then_closed() {
    let mut faults = Vec::new();
    for (kind, make) in [("word", App::word as fn() -> Rc<App>), ("old word", App::old_word), ("excel", App::excel)] { for writes in [false, true] { for saves in [false, true] { for then_they in [false, true] {
        let mut x = Try::new();
        let app = make();
        let d = app.open(&x.path("Letter.docx"), "Dear Anna. ");
        run(&[&app]);
        said_saved(&mut x, &app, &d, writes);
        let b = d.stand();
        x.call(&app.content(&d), "InsertAfter", vec![t("ours again ")]);
        // By our script, or by them: they are not asked whether to save it.
        if then_they { x.set(&app.document(&d), "Saved", Any::Bool(true)); x.settle(); app.closes(&d, saves); } else { x.call(&app.document(&d), "Close", vec![Any::Bool(saves)]); }
        let offered = x.end();
        let u = next(&x);
        let is_there = |p: &std::path::Path| stand_of(p) == Some(b.clone());
        let is = offered.len() == 1 && match &u[..] { [Undone::Whole | Undone::There] => is_there(x.path("Letter.docx").as_ref()), [Undone::Beside(p, _)] => is_there(p), _ => false };
        if !is { faults.push(format!("\n{kind}, wrote {writes}, saves {saves}, by them {then_they}: offered {offered:?}, {u:?}, the file {:?}", stand_of(x.path("Letter.docx").as_ref()).map(|s| s.body))); }
    } } } }
    assert!(faults.is_empty(), "{}", faults.concat());
}
/// It was told to say that it is saved and nothing else: when they close it nobody would ask them, and what they had not saved would be in no file. So it says
/// how it is again after the script. A document whose program does not let itself be told so is kept.
#[test]
fn said_to_be_saved_and_nothing_else() {
    let mut faults = Vec::new();
    for (kind, make) in [("word", App::word as fn() -> Rc<App>), ("excel", App::excel)] {
        let mut x = Try::new();
        let app = make();
        let d = letter(&x, &app);
        app.types(&d, "MINE ");
        let b = d.stand();
        x.set(&app.document(&d), "Saved", Any::Bool(true));
        x.settle();
        if d.saved.get() || d.stand() != b || !x.end().is_empty() || !x.undo().is_empty() { faults.push(format!("\n{kind}: it says that it is saved")); }
        // It lies all the same: every one after this has a copy with their words.
        let mut x = Try::new();
        let app = make();
        let d = letter(&x, &app);
        app.types(&d, "MINE ");
        d.is_deaf.set(true);
        x.set(&app.document(&d), "Saved", Any::Bool(true));
        d.saved.set(true);
        x.settle();
        app.closes(&d, false);
        let offered = x.end();
        let u = x.undo();
        if !matches!(&u[..], [Undone::Beside(p, _)] if stand_of(p) == Some(b.clone())) { faults.push(format!("\n{kind}: offered {offered:?}, {u:?}")); }
    }
    assert!(faults.is_empty(), "{}", faults.concat());
}
/// PowerPoint says yes to Quit and is there for as long as we hold anything of it, with all as it was. Then it goes, asks nobody, and what was not saved
/// is gone.
#[test]
fn one_that_quits_when_it_is_let_go_of() {
    let mut faults = Vec::new();
    for (kind, ways) in [("word", App::word().ways), ("powerpoint", App::excel().ways)] { for name in ["Letter.docx", "Document1"] { for is_saved in [false, true] {
        let mut x = Try::new();
        let app = App::new(Ways { lingers: true, ..ways });
        let d = app.open(&if name.contains('.') { x.path(name) } else { name.to_string() }, "Dear Anna. ");
        run(&[&app]);
        if is_saved && !name.contains('.') { continue; }
        if !is_saved { app.types(&d, "MINE "); }
        let b = d.stand();
        x.call(&app.thing(), "Quit", vec![]);
        let offered = x.end();
        app.goes();
        let u = x.undo();
        let is = if is_saved { offered.is_empty() && u.is_empty() } else { offered.len() == 1 && matches!(&u[..], [Undone::Beside(p, _)] if stand_of(p) == Some(b.clone())) };
        if !is { faults.push(format!("\n{kind} {name}, saved {is_saved}: offered {offered:?}, {u:?}")); }
    } } }
    assert!(faults.is_empty(), "{}", faults.concat());
}
/// One that is as its file is has its copy from there: Word takes many times as long to write one, and that would be before the first step of every request.
#[test]
fn a_saved_one_is_copied_from_its_file() {
    let mut x = Try::new();
    let app = App::new(Ways { copy_fails: true, ..App::word().ways });
    let d = letter(&x, &app);
    assert!(x.call(&app.content(&d), "InsertAfter", vec![t("ours")]));
    assert!(!app.calls.borrow().iter().any(|c| c == "IPersistFile::Save"), "{:?}", app.calls.borrow());
    x.call(&app.document(&d), "Close", vec![Any::Bool(true)]);
    x.end();
    assert_eq!(x.undo(), [Undone::Whole]);
}
/// One that has said no to SaveCopyAs and has given its copy the other way is not asked for the first again: that takes time before every request.
#[test]
fn no_is_no() {
    let app = App::new(Ways { copy_fails: true, ..App::word().ways });
    app.pid.set(u32::MAX - 7);
    let asked = || app.calls.borrow().iter().filter(|c| *c == "SaveCopyAs").count();
    for i in 0..3 {
        let mut x = Try::new();
        let d = letter(&x, &app);
        app.types(&d, "MINE ");
        let b = d.stand();
        assert!(x.call(&app.document(&d), "Close", vec![Any::Bool(false)]));
        assert_eq!(asked(), 1, "request {i}");
        x.end();
        assert_eq!(stand_of(&beside(&x.undo()).0), Some(b));
    }
}
/// Word 16 knows SaveCopyAs and says no to it, whatever it is given. Its other way gives a copy of the same kind, with its macros in it.
#[test]
fn word_that_says_no_to_a_copy() {
    let mut faults = Vec::new();
    for (name, macros, locked) in [("Letter.docx", false, false), ("Letter.docm", true, false), ("Letter.docx", false, true), ("Document1", false, false)] {
        let mut x = Try::new();
        let app = App::new(Ways { copy_fails: true, macros, locked, ..App::word().ways });
        let d = app.open(&if name.contains('.') { x.path(name) } else { name.to_string() }, "Dear Anna. ");
        run(&[&app]);
        app.types(&d, "MINE ");
        let b = d.stand();
        let is_kept = x.call(&app.content(&d), "Delete", vec![]);
        assert_eq!(*d.full.borrow(), if name.contains('.') { x.path(name) } else { name.to_string() }, "it goes by its own name still");
        x.end();
        app.types(&d, "since ");
        let u = x.undo();
        let ending = if name.ends_with("docm") { "docm" } else { "docx" };
        if !is_kept || !matches!(&u[..], [Undone::Beside(p, _)] if p.extension().is_some_and(|e| e == ending) && stand_of(p) == Some(b.clone())) { faults.push(format!("\n{name}, macros {macros}, locked {locked}: kept {is_kept}, {u:?}")); }
    }
    assert!(faults.is_empty(), "{}", faults.concat());
}
/// Nothing but a style, a list or another part of ours came into it, and its own undo cannot take that out: it is not said that all is as it was.
#[test]
fn a_part_of_ours_that_stays() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    app.types(&d, "MINE ");
    let b = d.stand();
    let c = x.c.as_mut().unwrap();
    under(&x.stop, || c.step(&app.document(&d), "AddSheet", false, &[], || { d.left.borrow_mut().push_str("<w:style w:styleId=\"Ours\"/>"); d.saved.set(false); }));
    assert_eq!(x.end(), ["Letter.docx"]);
    let left = d.xml_now();
    let (p, _) = beside(&x.undo());
    assert_eq!(stand_of(&p), Some(b.clone()));
    assert!(d.stand() == b && d.xml_now() == left && d.undo.borrow().len() == 1, "theirs is as they left it: {:?}", d.undo.borrow());
}
/// Ours was saved, and by now the file cannot be written to: it is not said to be undone as long as ours stands in the file.
#[test]
fn undone_and_not_saved() {
    let mut x = Try::new();
    let app = App::word();
    let d = letter(&x, &app);
    let b = d.stand();
    x.call(&app.content(&d), "InsertAfter", vec![t("ours ")]);
    x.call(&app.document(&d), "Save", vec![]);
    x.end();
    d.no_save.set(true);
    let left = d.stand();
    let (p, why) = beside(&x.undo());
    assert_eq!((stand_of(&p), why), (Some(b), Why::Held));
    assert_eq!((d.stand(), stand_of(x.path("Letter.docx").as_ref()), d.saved.get()), (left.clone(), Some(left), true), "all of it is left as it was found");
}
/// They have said yes to a change of which there is no copy. When they ask for all of it to be undone, that one is not passed over.
#[test]
fn changed_without_a_copy_is_told() {
    for others in [false, true] {
        let mut x = Try::new();
        let app = App::new(Ways { copy_fails: true, ..App::excel().ways });
        let d = app.open(&x.path("Budget.xlsx"), "1 ");
        let word = App::word();
        let l = word.open(&x.path("Letter.docx"), "Dear Anna. ");
        run(&[&app, &word]);
        app.types(&d, "MINE ");
        if others { assert!(x.call(&word.content(&l), "InsertAfter", vec![t("ours")])); }
        assert!(!x.call(&app.content(&d), "Delete", vec![]));
        assert_eq!(x.end().len(), others as usize, "for that one there is nothing to offer");
        let u = x.undo();
        assert!(u.iter().any(|u| matches!(u, Undone::Not(h) if h.again == Again::Never && h.contains("Budget.xlsx"))), "{u:?}");
        assert_eq!(u.contains(&Undone::Whole), others, "{u:?}");
    }
}
/// The folder of the copies cannot be written to: nothing can be noted, and what [`undo`] will know nothing of is not offered.
#[test]
fn copies_that_can_lie_nowhere() {
    let mut faults = Vec::new();
    for (kind, make) in [("word", App::word as fn() -> Rc<App>), ("excel", App::excel)] {
        let mut x = Try::new();
        let app = make();
        let d = letter(&x, &app);
        app.types(&d, "MINE ");
        std::fs::write(x.f.0.join("next"), "no folder").unwrap();
        x.c = Some(Changes::new(&x.f.0.join("next")));
        assert!(!x.call(&app.content(&d), "InsertAfter", vec![t("ours")]), "{kind}: the person is asked first");
        let offered = x.end();
        let u = next(&x);
        if offered.len() != u.len() { faults.push(format!("\n{kind}: offered {offered:?}, and then {u:?}")); }
    }
    assert!(faults.is_empty(), "{}", faults.concat());
}
/// What it all lies in cannot be read: that is not the same as nothing having been changed.
#[test]
fn notes_that_cannot_be_read() {
    let mut x = Try::new();
    changed_and_closed(&mut x, &App::word());
    let n = x.place().join("office.json");
    let good = std::fs::read(&n).unwrap();
    std::fs::write(&n, &good[..good.len() / 2]).unwrap();
    let u = x.undo();
    assert!(matches!(&u[..], [Undone::Not(h)] if h.again == Again::Never), "{u:?}");
    std::fs::write(&n, &good).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&n).unwrap();
    let u = x.undo();
    assert!(matches!(&u[..], [Undone::Not(h)] if h.again == Again::Later), "{u:?}");
    drop(held);
    assert_eq!(x.undo(), [Undone::Whole]);
}
/// Excel gives no word of what a person writes between two lines of a script. When the file is put back, what stood in it is not thrown away.
#[test]
fn what_stood_in_the_file_is_kept() {
    let mut x = Try::new();
    let app = App::excel();
    let d = app.open(&x.path("Budget.xlsx"), "1 ");
    run(&[&app]);
    x.call(&app.content(&d), "InsertAfter", vec![t("ours ")]);
    app.types(&d, "MINE ");
    x.call(&app.document(&d), "Close", vec![Any::Bool(true)]);
    x.end();
    let left = std::fs::read(x.path("Budget.xlsx")).unwrap();
    assert_eq!(x.undo(), [Undone::Whole]);
    assert!(std::fs::read_dir(x.place()).unwrap().flatten().any(|f| std::fs::read(f.path()).unwrap() == left), "their words are nowhere any more");
    assert_eq!(x.f.names(), ["Budget.xlsx"]);
}
/// A .doc and an .xls have a zip in them that holds the colours of the theme, and it is always the same: nothing is known of the file by that.
#[test]
fn an_old_file_with_a_zip_in_it() {
    let mut faults = Vec::new();
    for (make, name) in [(App::word as fn() -> Rc<App>, "Letter.doc"), (App::excel, "Budget.xls")] { for how in ["saves and closes", "closes", "saves", "they save", "they write", "they close"] {
        let mut x = Try::new();
        let app = make();
        let d = app.open(&x.path(name), "Dear Anna. ");
        d.is_old.set(true);
        d.save();
        run(&[&app]);
        app.types(&d, "MINE ");
        let b = d.bytes();
        x.call(&app.content(&d), "InsertAfter", vec![t("ours ")]);
        match how {
            "saves and closes" => { x.call(&app.document(&d), "Close", vec![Any::Bool(true)]); }
            "closes" => { x.call(&app.document(&d), "Close", vec![Any::Bool(false)]); }
            "saves" => { x.call(&app.document(&d), "Save", vec![]); x.settle(); app.closes(&d, false); }
            "they save" => { x.settle(); app.closes(&d, true); }
            "they write" => { x.settle(); app.types(&d, "MINE too "); app.closes(&d, true); }
            _ => { x.settle(); app.closes(&d, false); }
        }
        let left = std::fs::read(x.path(name)).unwrap();
        let offered = x.end();
        let u = x.undo();
        let file = std::fs::read(x.path(name)).unwrap();
        let is = match &u[..] { [Undone::Whole] => how.starts_with("saves") && file == b, [Undone::Beside(p, _)] => file == left && std::fs::read(p).unwrap() == b, _ => false };
        if offered.len() != 1 || !is { faults.push(format!("\n{name}, {how}: offered {offered:?}, {u:?}")); }
    } }
    assert!(faults.is_empty(), "{}", faults.concat());
}

// ---- what a request leaves behind in a program that it began, and in one of the person's

/// No process has a number that cannot be divided by four: what is told to go is told on the spot.
const NOBODYS: u32 = 4_000_001;
fn begun(app: &Rc<App>) { app.pid.set(NOBODYS); app.visible.set(false); crate::start::begin(app.thing()); }
fn lets_go(x: &mut Try) { x.settle(); let left = x.c.as_ref().unwrap().left(); crate::let_go(&left); }
#[test]
fn what_nobody_has_seen_goes_when_the_request_is_over() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        begun(&app);
        let (a, b) = (app.open(&x.path("a.docx"), "one"), app.open(&x.path("b.docx"), "two"));
        run(&[&app]);
        // Worked out anew when it was opened: it says that it is not saved, and nobody has done anything to it.
        b.saved.set(false);
        assert!(x.call(&app.content(&a), "InsertAfter", vec![t(" more")]) && x.call(&app.document(&a), "Save", vec![]));
        lets_go(&mut x);
        assert!(app.is_gone.get() && !app.visible.get() && !a.is_open.get() && !b.is_open.get());
        assert!(crate::start::begun().is_empty());
        assert!(holds(&x.f.0.join("a.docx")).contains("more") && holds(&x.f.0.join("b.docx")).contains("two"));
        assert_eq!(x.end(), ["a.docx"]);
    }
}
#[test]
fn what_would_be_missed_is_shown_and_is_theirs() {
    for (name, steps) in [("Book1", false), ("sums.xlsx", true)] {
        let mut x = Try::new();
        let app = App::excel();
        begun(&app);
        let (other, d) = (app.open(&x.path("read.xlsx"), "theirs"), app.open(&if steps { x.path(name) } else { name.into() }, "1"));
        run(&[&app]);
        if steps { assert!(x.call(&app.content(&d), "InsertAfter", vec![t("2")])); } else { d.saved.set(false); }
        lets_go(&mut x);
        assert!(!app.is_gone.get() && app.visible.get() && d.is_open.get() && !d.saved.get(), "{name}");
        assert!(!other.is_open.get(), "what is as its file is stands in nobody's way");
        // From here on it is theirs.
        assert!(crate::start::begun().is_empty() && crate::at_stake(&app.thing()).len() == 1);
    }
    // A macro was told to run where there was more than could be looked at: in doubt it is shown.
    let app = App::excel();
    begun(&app);
    let x = Try::new();
    let d = app.open(&x.path("a.xlsx"), "1");
    d.saved.set(false);
    let mut c = Changes::new(&x.place());
    under(&x.stop, || { let _ = d.is_open.replace(false); c.step(&app.thing(), "Run", false, &[], || ()); d.is_open.set(true); });
    crate::let_go(&c.left());
    assert!(app.visible.get() && d.is_open.get());
}
/// Made, saved, and written in once more: what came last is in no file, and nobody would hear of it.
#[test]
fn what_came_after_it_was_saved_is_missed() {
    for (app, is_all) in [(App::word(), false), (App::excel(), false), (App::word(), true), (App::excel(), true)] {
        let mut x = Try::new();
        let d = makes(&mut x, &app, "letter.docx");
        if is_all { x.call(&app.document(&d), "Save", vec![]); }
        lets_go(&mut x);
        assert_eq!((app.is_gone.get(), app.visible.get(), d.is_open.get()), (is_all, !is_all, !is_all));
        assert!(!is_all || holds(&x.f.0.join("letter.docx")).contains("LAST WORDS"));
    }
    // Where nobody would ever see it a copy of it is kept.
    let (mut x, app) = (Try::new(), App::excel());
    makes(&mut x, &app, "sums.xlsx");
    x.settle();
    under(&x.stop, || x.c.as_mut().unwrap().keep_left());
    assert_eq!(x.end(), ["sums.xlsx"]);
    app.goes();
    run(&[]);
    assert!(holds(&beside(&x.undo()).0).contains("LAST WORDS"));
}
/// A new one in a program that was begun for the request, saved there in the middle.
fn makes(x: &mut Try, app: &Rc<App>, name: &str) -> Rc<Doc> {
    begun(app);
    run(&[app]);
    let Ok(Any::Thing(all)) = under(&x.stop, || app.thing().get("Documents")) else { panic!() };
    x.call(&all, "Add", vec![]);
    let d = app.docs.borrow()[0].clone();
    x.call(&app.content(&d), "InsertAfter", vec![t("Dear Anna")]);
    x.call(&app.document(&d), "SaveAs2", vec![t(&x.path(name))]);
    x.call(&app.content(&d), "InsertAfter", vec![t(" LAST WORDS")]);
    d
}
/// In the middle of something it does not say its whole name, and what it is called without its folder is no other document.
#[test]
fn a_name_that_is_refused_is_no_new_name() {
    for (app, is_busy) in [(App::word(), false), (App::excel(), false), (App::word(), true)] {
        let mut x = Try::new();
        begun(&app);
        let d = app.open(&x.path("letter.docx"), "Dear Anna");
        run(&[&app]);
        x.call(&app.content(&d), "InsertAfter", vec![t(" LAST WORDS")]);
        if is_busy { app.busy.set(3); } else { d.no_full.set(1); }
        x.settle();
        d.no_full.set(0);
        let left = x.c.as_ref().unwrap().left();
        crate::let_go(&left);
        assert!(app.visible.get() && d.is_open.get() && !d.saved.get(), "{left:?}");
        assert_eq!(x.end(), ["letter.docx"]);
        let notes = wf_base::files::read_json(&x.place().join("office.json")).unwrap().unwrap();
        assert!(notes.get("Documents").list().iter().all(|d| d.get("Full").text() == x.path("letter.docx")), "{notes}");
    }
}
/// Stopped while it is at something: nothing is known of what was done, and so it counts as changed. All of that is over soon, for the app waits no longer.
#[test]
fn what_does_not_answer_after_a_stop_counts_as_changed() {
    for app in [App::word(), App::excel()] {
        let mut x = Try::new();
        let d = app.open(&x.path("letter.docx"), "Dear Anna");
        run(&[&app]);
        let content = app.content(&d);
        let at = Instant::now();
        let (stop, c) = (x.stop.clone(), x.c.as_mut().unwrap());
        under(&stop, || { c.keep(&content, "InsertAfter", false, &[]); c.step(&content, "InsertAfter", false, &[], || { app.change(&d, "InsertAfter", |b| b.push((" LAST WORDS".into(), false))); stop.set(); app.busy.set(u32::MAX); }); c.settle(); });
        assert!(at.elapsed() < Duration::from_millis(1000), "{:?}", at.elapsed());
        // The request is over, and it is at it still: the next one cannot wait for that.
        let at = Instant::now();
        x.c.as_mut().unwrap().settle();
        let left = x.c.as_ref().unwrap().left();
        x.stop = Stop::new();
        assert_eq!(x.end(), ["letter.docx"]);
        assert!(at.elapsed() < Duration::from_millis(2500), "{:?}", at.elapsed());
        app.busy.set(0);
        begun(&app);
        crate::let_go(&left);
        assert!(app.visible.get() && d.is_open.get(), "{left:?}");
        // It lies beside it as it was, whatever became of it.
        d.save();
        app.closes(&d, false);
        assert!(!holds(&beside(&x.undo()).0).contains("LAST"));
    }
}
/// While messages come in for it, as they do when this thread waits for another program.
fn soon(is: impl Fn() -> bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let from = Instant::now();
    while !is() && from.elapsed() < Duration::from_secs(6) { let mut m = MSG::default(); unsafe { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } } std::thread::sleep(Duration::from_millis(5)); }
    is()
}
#[test]
fn what_the_script_has_shown_stays_as_it_is() {
    let app = App::excel();
    begun(&app);
    let x = Try::new();
    let d = app.open(&x.path("a.xlsx"), "1");
    app.visible.set(true);
    crate::let_go(&crate::Left::default());
    assert!(!app.is_gone.get() && d.is_open.get() && crate::start::begun().is_empty());
}
/// On a desktop that nobody sees: what is not saved is copied as it is now, once, and comes to where they find it.
#[test]
fn what_would_be_missed_of_a_job_is_kept() {
    let mut x = Try::new();
    let app = App::excel();
    begun(&app);
    run(&[&app]);
    let Ok(Any::Thing(all)) = under(&x.stop, || app.thing().get("Documents")) else { panic!() };
    assert!(x.call(&all, "Add", vec![]));
    let new = app.docs.borrow()[0].clone();
    assert!(x.call(&app.content(&new), "InsertAfter", vec![t("first")]));
    x.settle();
    // The next script of the same request.
    assert!(x.call(&app.content(&new), "InsertAfter", vec![t(" and last")]));
    let (read, file) = (app.open(&x.path("read.xlsx"), "theirs"), app.open(&x.path("sums.xlsx"), "1"));
    read.saved.set(false);
    assert!(x.call(&app.content(&file), "InsertAfter", vec![t("2")]));
    x.settle();
    under(&x.stop, || x.c.as_mut().unwrap().keep_left());
    assert!(new.is_open.get() && !app.is_gone.get(), "the next request of the job goes on with it");
    assert_eq!(x.end(), ["sums.xlsx", "sums.xlsx", "Document1"]);
    app.goes();
    run(&[]);
    let lie: Vec<String> = x.undo().iter().filter_map(|u| if let Undone::Beside(p, _) = u { Some(holds(p)) } else { None }).collect();
    assert!(lie.len() == 2 && lie.iter().any(|l| l.contains("first") && l.contains("and last")) && lie.iter().any(|l| l.contains('1') && l.contains('2')), "{lie:?}");
    assert_eq!(std::fs::read_dir(x.home()).unwrap().count(), 2, "both where they find them, and nothing over their file");
    // Nothing unsaved, and there is nothing to note.
    let mut x = Try::new();
    under(&x.stop, || x.c.as_mut().unwrap().keep_left());
    assert!(x.end().is_empty() && x.copies() == 0);
}
#[test]
fn switches_go_back_to_where_they_stood() {
    let app = App::excel();
    app.pid.set(NOBODYS + 2);
    let on = || (app.alerts.get(), app.visible.get(), app.calculation.get());
    let mut s = crate::Switches::default();
    let stop = Stop::new();
    let set = |s: &mut crate::Switches, n: &str, v: Any| under(&Stop::new(), || { s.note(&app.thing(), n); app.thing().set(n, v).unwrap(); });
    for _ in 0..2 { set(&mut s, "displayalerts", Any::Bool(false)); }
    set(&mut s, "Visible", Any::Bool(false));
    set(&mut s, "Calculation", Any::Num(-4135.0));
    assert_eq!(on(), (false, false, -4135));
    stop.set();
    // Also after they have said stop.
    under(&stop, || s.put_back(false, false));
    assert_eq!(on(), (true, true, -4105));
    set(&mut s, "Calculation", Any::Num(-4135.0));
    set(&mut s, "DisplayAlerts", Any::Bool(false));
    s.put_back(true, false);
    assert_eq!(on(), (true, true, -4135), "how it works out stays as it was told");
    // It takes no orders just now: nobody waits for that, and it is told as soon as it does.
    set(&mut s, "DisplayAlerts", Any::Bool(false));
    set(&mut s, "Visible", Any::Bool(false));
    app.busy.set(u32::MAX);
    let at = Instant::now();
    s.put_back(true, false);
    assert!(at.elapsed() < Duration::from_millis(600), "{:?}", at.elapsed());
    app.busy.set(0);
    assert!(!app.alerts.get() && !app.visible.get());
    assert!(soon(|| app.alerts.get() && app.visible.get()));
    // The next script has turned it once more before that: as the person had it, it stands when that one is over, and not in the middle of it.
    set(&mut s, "DisplayAlerts", Any::Bool(false));
    app.busy.set(u32::MAX);
    s.put_back(true, false);
    app.busy.set(0);
    let mut next = crate::Switches::default();
    set(&mut next, "DisplayAlerts", Any::Bool(false));
    assert!(!soon(|| app.alerts.get()));
    next.put_back(true, false);
    assert!(app.alerts.get());
    // One that we began: for as long as the request goes on it stays as it was told, and whether it is seen is what the script wanted.
    begun(&app);
    set(&mut s, "DisplayAlerts", Any::Bool(false));
    set(&mut s, "Visible", Any::Bool(true));
    s.put_back(true, false);
    assert_eq!(on(), (false, true, -4135));
    s.put_back(false, true);
    assert_eq!(on(), (true, true, -4135));
    crate::let_go(&crate::Left::default());
}
#[test]
fn what_quitting_would_lose() {
    let mut x = Try::new();
    let app = App::excel();
    app.pid.set(NOBODYS + 4);
    run(&[&app]);
    let all: Vec<Rc<Doc>> = (0..10).map(|i| app.open(&x.path(&format!("{i}.xlsx")), "x")).collect();
    let stake = || under(&Stop::new(), || crate::at_stake(&app.thing())).into_iter().map(|d| d.name).collect::<Vec<_>>();
    assert_eq!(stake(), Vec::<String>::new());
    let kept = |x: &mut Try, member: &str| { let c = x.c.as_mut().unwrap(); under(&x.stop, || (c.can_keep(&app.thing(), member, false, &[]), c.keep(&app.thing(), member, false, &[]))) };
    // Ten of them, all as their files are: nothing is lost, and nobody has to hear of it.
    assert_eq!(kept(&mut x, "Quit"), (Kept::All, Kept::All));
    // The first that was opened stands last in the list, and is more than are copied.
    for i in [0, 9] { all[i].saved.set(false); }
    assert_eq!(stake(), ["9.xlsx", "0.xlsx"]);
    let mut x = Try::new();
    for k in [kept(&mut x, "Quit").0, kept(&mut x, "quit").1] { let Kept::Not(n) = k else { panic!("{k:?}") }; assert_eq!(n.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["0.xlsx"]); }
    // To do something else with the program is no reason to name them.
    assert_eq!(kept(&mut x, "Calculate").0, Kept::Nowhere);
    // One of its documents cannot be looked at, or nobody knows where it has them: it cannot be told, and they are asked. With a list and nothing on it there is nothing to lose.
    for d in &all { d.saved.set(true); }
    assert!(stake().is_empty());
    all[3].is_withheld.set(true);
    assert_eq!(stake(), ["Pretend"]);
    let of = |a: &Rc<App>| under(&Stop::new(), || crate::at_stake(&a.thing())).into_iter().map(|d| d.name).collect::<Vec<_>>();
    assert_eq!((of(&App::new(Ways { bare: true, ..Ways::default() })), of(&App::word())), (vec!["Pretend".to_string()], vec![]));
    // A window of a folder is Windows' own, and nothing can be lost in it.
    let shell = crate::busy::pid_of(unsafe { windows::Win32::UI::WindowsAndMessaging::GetShellWindow() });
    if shell != 0 { app.pid.set(shell); assert!(stake().is_empty()); }
    // In one that was begun for the request there is nothing of theirs.
    app.pid.set(NOBODYS + 4);
    crate::start::begin(app.thing());
    assert!(stake().is_empty());
}
