//! Programs that are not there, told what to do the same way as those that are: through IDispatch, with what Word, Excel and PowerPoint do as
//! Microsoft writes it down. There is no Office where this is built.
use crate::thing::{Origin, Thing};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;
use windows::core::{BOOL, BSTR, GUID, HRESULT, PCWSTR, PWSTR, implement};

/// The record that is going on: its name, and how many steps it has taken in for which document.
type Record = (String, Option<(usize, usize)>);
/// What can be taken back in one go.
#[derive(Clone, Debug)]
pub struct Entry { pub body: Vec<(String, bool)>, pub looks: String, pub tongue: String, pub by: String }
/// All that is a document's own, as a file of it holds it too.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stand { pub body: Vec<(String, bool)>, pub looks: String, pub tongue: String, pub title: String, pub tracks: bool, pub second: Option<String> }
/// How a program can be about its documents.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ways { /** Word's: a record of its own, and Undo. */ pub undo: bool, pub copy_as: bool, pub persist: bool, /** As Excel: the open one takes the name of its copy. */ pub persist_renames: bool, pub xml: bool, pub macros: bool, /** SaveCopyAs says yes and writes nothing. */ pub lies: bool, /** It writes only the first half: the disk is full. */ pub half: bool, pub copy_fails: bool, /** Locked with a password. */ pub locked: bool, /** Milliseconds for a copy. */ pub slow: u64, /** It has no list of documents, as Outlook has none. */ pub bare: bool, /** As PowerPoint: told to quit it says yes, and goes when nobody holds anything of it any more ([`App::goes`]). */ pub lingers: bool }
pub struct Doc { pub full: RefCell<String>, /** Text, and whether it is bold. */ pub body: RefCell<Vec<(String, bool)>>, pub undo: RefCell<Vec<Entry>>, pub redo: RefCell<Vec<Entry>>, pub saved: Cell<bool>, pub is_open: Cell<bool>, /** It has gone through the words: marks of its own come into the text. */ pub is_proofed: Cell<bool>, pub edits: Cell<u32>, /** Undo says no from here on. */ pub no_undo: Cell<bool>,
    /** What its styles look like. */ pub looks: RefCell<String>, /** Styles that came with a step, and stay when it is taken back. */ pub left: RefCell<String>, pub tongue: RefCell<String>,
    // Of these Word's undo knows nothing.
    pub title: RefCell<String>, pub tracks: Cell<bool>, /** A second sheet. */ pub second: RefCell<Option<String>>, /** As it was last saved, wherever that is. */ pub kept: RefCell<Option<Stand>>, /** It is in protected view: no document of its program yet. */ pub is_viewed: Cell<bool>,
    /** So much can the person take back with Ctrl+Z in a program as Excel is said to be: whatever is done from outside empties it, a copy as well. */ pub theirs: Cell<u32>, /** Opened only to be read: somebody else can write to its file. */ pub only_read: Cell<bool>, /** Its program can write no copy of it from here on. */ pub no_copy: Cell<bool>, /** Nor can it be saved: its file may only be read by now. */ pub no_save: Cell<bool>, /** It does not let itself be told whether it is saved. */ pub is_deaf: Cell<bool>, /** It is written as a real .doc or .xls. */ pub is_old: Cell<bool>, /** So many times it says no when it is asked for its whole name, as Word does in the middle of something. */ pub no_full: Cell<u32>, /** Its program does not give it, though it stands on its list. */ pub is_withheld: Cell<bool> }
pub struct App { /** Whether anybody can see it. */ pub visible: Cell<bool>, /** Whether it asks before it throws something away. */ pub alerts: Cell<bool>, pub calculation: Cell<i32>, /** So many are on their way to the printer. */ pub prints: Cell<i32>, pub ways: Ways, pub docs: RefCell<Vec<Rc<Doc>>>, pub record: RefCell<Option<Record>>, pub is_gone: Cell<bool>, pub busy: Cell<u32>, pub calls: RefCell<Vec<String>>, pub pid: Cell<u32>,
    /** What may run by itself in what is opened: 1 all of it, 3 nothing. None, and it has no such setting. */ pub security: Cell<Option<i32>>, /** And how that stood when a document was let out of protected view. */ pub let_out_at: Cell<Option<i32>> }

impl App {
    pub fn new(ways: Ways) -> Rc<App> { Rc::new(App { ways, visible: Cell::new(true), alerts: Cell::new(true), calculation: Cell::new(-4105), prints: Cell::new(0), pid: Cell::new(0), docs: RefCell::default(), record: RefCell::default(), is_gone: Cell::new(false), busy: Cell::new(0), calls: RefCell::default(), security: Cell::new(Some(1)), let_out_at: Cell::new(None) }) }
    pub fn word() -> Rc<App> { App::new(Ways { undo: true, copy_as: true, persist: true, xml: true, ..Ways::default() }) }
    pub fn goes(&self) { self.is_gone.set(true); for d in self.docs.borrow_mut().drain(..) { d.is_open.set(false); } }
    /// Before Word had SaveCopyAs.
    pub fn old_word() -> Rc<App> { App::new(Ways { undo: true, persist: true, xml: true, ..Ways::default() }) }
    pub fn excel() -> Rc<App> { App::new(Ways { copy_as: true, persist: true, persist_renames: true, ..Ways::default() }) }
    /// `full` with its folder when it is a file: then what it holds is there too.
    pub fn open(self: &Rc<App>, full: &str, text: &str) -> Rc<Doc> {
        let d = Rc::new(Doc { full: RefCell::new(full.into()), body: RefCell::new(vec![(text.into(), false)]), undo: RefCell::default(), redo: RefCell::default(), saved: Cell::new(true), is_open: Cell::new(true), is_proofed: Cell::new(false), edits: Cell::new(0), no_undo: Cell::new(false), looks: RefCell::default(), left: RefCell::default(), tongue: RefCell::default(), title: RefCell::default(), tracks: Cell::new(false), second: RefCell::default(), kept: RefCell::default(), is_viewed: Cell::new(false), theirs: Cell::new(0), only_read: Cell::new(false), no_copy: Cell::new(false), no_save: Cell::new(false), is_deaf: Cell::new(false), is_old: Cell::new(false), no_full: Cell::new(0), is_withheld: Cell::new(false) });
        if full.contains("://") { *d.kept.borrow_mut() = Some(d.stand()); }
        if d.is_file() { std::fs::write(full, d.bytes()).unwrap(); }
        self.docs.borrow_mut().insert(0, d.clone());
        d
    }
    /// One that lies on the disk.
    pub fn opens(self: &Rc<App>, full: &str) -> Option<Rc<Doc>> {
        let s = stand_of(std::path::Path::new(full))?;
        let d = self.open("", "");
        *d.full.borrow_mut() = full.into();
        *d.body.borrow_mut() = s.body; *d.looks.borrow_mut() = s.looks; *d.tongue.borrow_mut() = s.tongue; *d.title.borrow_mut() = s.title; d.tracks.set(s.tracks); *d.second.borrow_mut() = s.second;
        Some(d)
    }
    /// A part of it that was reached through another program: a chart's own workbook.
    pub fn reached_through(self: &Rc<App>, o: &App, d: &Rc<Doc>) -> Thing { Thing::new(self.object(What::Range(d.clone())), &Origin { pid: o.pid.get(), ..Origin::default() }) }
    pub fn views(self: &Rc<App>, d: &Rc<Doc>) -> Thing { d.is_viewed.set(true); self.docs.borrow_mut().retain(|x| !Rc::ptr_eq(x, d)); self.at(What::View(d.clone())) }
    pub fn puts_back(&self, d: &Rc<Doc>) -> bool { d.moves(&d.redo, &d.undo) }
    pub fn all(self: &Rc<App>) -> Thing { self.at(What::Docs) }
    pub fn thing(self: &Rc<App>) -> Thing { self.at(What::App) }
    pub fn document(self: &Rc<App>, d: &Rc<Doc>) -> Thing { self.at(What::Doc(d.clone())) }
    pub fn content(self: &Rc<App>, d: &Rc<Doc>) -> Thing { self.at(What::Range(d.clone())) }
    fn at(self: &Rc<App>, what: What) -> Thing { Thing::new(self.object(what), &Origin { pid: self.pid.get(), ..Origin::default() }) }
    fn object(self: &Rc<App>, what: What) -> IDispatch { if self.ways.persist && matches!(what, What::Doc(_)) { Both(Mine { app: self.clone(), what }).into() } else { One(Mine { app: self.clone(), what }).into() } }
    /// Somebody changes it: we, or the person.
    pub fn change(&self, d: &Rc<Doc>, by: &str, f: impl FnOnce(&mut Vec<(String, bool)>)) { self.alter(d, by, || f(&mut d.body.borrow_mut())); }
    pub fn alter(&self, d: &Rc<Doc>, by: &str, f: impl FnOnce()) {
        let before = d.entry(by);
        f();
        d.saved.set(false);
        d.edits.set(d.edits.get() + 1);
        d.redo.borrow_mut().clear();
        if !self.ways.undo { d.undo.borrow_mut().clear(); d.theirs.set(0); return; }
        let me = Rc::as_ptr(d) as usize;
        let mut record = self.record.borrow_mut();
        if let Some((name, of)) = &mut *record {
            match of {
                Some((doc, n)) if *doc == me => { *n += 1; return; }
                // Word ends the record by itself when another document is written in.
                Some(_) => *record = None,
                None => { *of = Some((me, 1)); let by = name.clone(); d.undo.borrow_mut().push(Entry { by, ..before }); return; }
            }
        }
        d.undo.borrow_mut().push(before);
    }
    /// The person, at the keys.
    pub fn types(&self, d: &Rc<Doc>, text: &str) { let n = d.theirs.get(); self.change(d, "Typing", |b| b.push((text.into(), false))); d.theirs.set(n + 1); }
    pub fn makes_bold(&self, d: &Rc<Doc>) { self.change(d, "Bold", |b| b.iter_mut().for_each(|r| r.1 = !r.1)); }
    pub fn colors(&self, d: &Rc<Doc>, c: &str) { self.alter(d, "Style", || *d.looks.borrow_mut() = c.into()); }
    pub fn takes_back(&self, d: &Rc<Doc>) -> bool { d.moves(&d.undo, &d.redo) }
    pub fn saves_as(&self, d: &Rc<Doc>, full: &str) { *d.full.borrow_mut() = full.into(); d.save(); }
    pub fn closes(&self, d: &Rc<Doc>, saves: bool) { if saves { d.save(); } d.is_open.set(false); self.docs.borrow_mut().retain(|x| !Rc::ptr_eq(x, d)); }
}
impl Doc {
    fn entry(&self, by: &str) -> Entry { Entry { body: self.body.borrow().clone(), looks: self.looks.borrow().clone(), tongue: self.tongue.borrow().clone(), by: by.into() } }
    fn moves(&self, from: &RefCell<Vec<Entry>>, to: &RefCell<Vec<Entry>>) -> bool {
        let e = if self.no_undo.get() { None } else { from.borrow_mut().pop() };
        let Some(e) = e else { return false };
        to.borrow_mut().push(self.entry(&e.by));
        (*self.body.borrow_mut(), *self.looks.borrow_mut(), *self.tongue.borrow_mut()) = (e.body, e.looks, e.tongue);
        self.saved.set(false);
        self.edits.set(self.edits.get() + 1);
        true
    }
    pub fn stand(&self) -> Stand { Stand { body: self.body.borrow().clone(), looks: self.looks.borrow().clone(), tongue: self.tongue.borrow().clone(), title: self.title.borrow().clone(), tracks: self.tracks.get(), second: self.second.borrow().clone() } }
    pub fn text(&self) -> String { self.body.borrow().iter().map(|r| r.0.as_str()).collect() }
    pub fn is_file(&self) -> bool { self.full.borrow().get(1..3) == Some(":\\") }
    /// What it writes: a small file that says what it holds, bold and all.
    pub fn bytes(&self) -> Vec<u8> {
        // Only the text of the sheet in front.
        if self.full.borrow().ends_with(".csv") { return self.text().into_bytes(); }
        let mut z = crate::zip::Making::default();
        z.add("word/document.xml", self.body.borrow().iter().map(|r| format!("<r b=\"{}\">{}</r>", r.1, r.0)).collect::<String>().as_bytes());
        z.add("word/styles.xml", format!("<s>{}</s><g>{}</g><l>{}</l>", self.looks.borrow(), self.tongue.borrow(), self.left.borrow()).as_bytes());
        z.add("word/settings.xml", format!("<t>{}</t>", self.tracks.get()).as_bytes());
        if let Some(s) = &*self.second.borrow() { z.add("xl/sheet2.xml", s.as_bytes()); }
        z.add("docProps/core.xml", format!("<cp:coreProperties><dc:title>{}</dc:title><cp:revision>{}</cp:revision></cp:coreProperties>", self.title.borrow(), self.edits.get()).as_bytes());
        // The old kind of file is no zip, but there is one in it: the colours of its theme.
        if self.is_old.get() {
            let mut colours = crate::zip::Making::default();
            colours.add("theme/theme1.xml", b"<a:theme/>");
            return [&[0xD0u8, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1][..], format!("{:?}", self.stand()).as_bytes(), &colours.end()].concat();
        }
        z.end()
    }
    pub fn save(&self) { let at = self.full.borrow().clone(); if self.is_file() { std::fs::write(at, self.bytes()).unwrap(); } else if at.contains("://") { *self.kept.borrow_mut() = Some(self.stand()); } self.saved.set(true); }
    /// All that Word tells of it, but for how often it was changed.
    pub fn xml_now(&self) -> crate::flat::Flat { crate::flat::flat(&self.xml()) }
    fn xml(&self) -> String {
        let n = self.edits.get();
        let tongue = self.tongue.borrow();
        let runs: String = self.body.borrow().iter().map(|(t, b)| {
            let bold = if *b { "<w:b/>" } else { "" };
            if !tongue.is_empty() { return format!("<w:r><w:rPr>{bold}<w:lang w:val=\"{tongue}\"/></w:rPr><w:t>{t}</w:t></w:r>"); }
            // Word cuts a text in pieces as it likes, marks what it cannot spell, and says when it was written.
            if self.is_proofed.get() && t.len() > 1 && t.is_ascii() { format!("<w:r w:rsidR=\"00{n:06X}\"><w:rPr>{bold}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r><w:proofErr w:type=\"spellStart\"/><w:r><w:rPr>{bold}</w:rPr><w:lastRenderedPageBreak/><w:t>{}</w:t></w:r>", &t[..1], &t[1..]) }
            else if *b { format!("<w:r><w:rPr>{bold}</w:rPr><w:t>{t}</w:t></w:r>") } else { format!("<w:r><w:t>{t}</w:t></w:r>") }
        }).collect();
        format!("<?xml version=\"1.0\" standalone=\"yes\"?><pkg:package xmlns:pkg=\"p\"><pkg:part pkg:name=\"/docProps/core.xml\"><pkg:xmlData><cp:coreProperties><dc:title>{title}</dc:title><cp:revision>{n}</cp:revision></cp:coreProperties></pkg:xmlData></pkg:part><pkg:part pkg:name=\"/word/document.xml\"><pkg:xmlData><w:document><w:body><w:p w:rsidR=\"00{n:06X}\"><w:bookmarkStart w:id=\"{n}\" w:name=\"_GoBack\"/><w:bookmarkEnd w:id=\"{n}\"/>{runs}</w:p></w:body></w:document></pkg:xmlData></pkg:part><pkg:part pkg:name=\"/word/settings.xml\"><pkg:xmlData><w:settings><w:zoom w:percent=\"1{n}\"/><w:rsids><w:rsid w:val=\"00{n:06X}\"/></w:rsids>{tracks}</w:settings></pkg:xmlData></pkg:part><pkg:part pkg:name=\"/word/styles.xml\"><pkg:xmlData><w:styles><w:docDefaults/><w:style w:styleId=\"Normal\"><w:color w:val=\"{looks}\"/></w:style>{left}</w:styles></pkg:xmlData></pkg:part></pkg:package>",
            title = self.title.borrow(), tracks = if self.tracks.get() { "<w:trackRevisions/>" } else { "" }, looks = self.looks.borrow(), left = self.left.borrow())
    }
}

thread_local! { static RUNNING: RefCell<Option<Vec<Rc<App>>>> = const { RefCell::new(None) }; }
/// These are the programs that run, for whoever looks for them by their windows.
pub fn run(all: &[&Rc<App>]) { RUNNING.set(Some(all.iter().map(|a| (*a).clone()).collect())); }
pub fn running(pid: u32) -> Option<Vec<Thing>> { RUNNING.with(|r| r.borrow().as_ref().map(|r| r.iter().filter(|a| !a.is_gone.get() && a.pid.get() == pid).map(App::thing).collect())) }
/// Which program a document is really in.
pub fn lives_in(name: &str, seen: u32) -> Option<u32> { RUNNING.with(|r| r.borrow().as_ref()?.iter().rev().max_by_key(|a| a.pid.get() == seen).into_iter().chain(r.borrow().as_ref()?.iter()).find(|a| a.docs.borrow().iter().any(|d| *d.full.borrow() == *name)).map(|a| a.pid.get())) }
/// What a file holds that one of these has written.
pub fn stand_of(p: &std::path::Path) -> Option<Stand> {
    let b = std::fs::read(p).ok()?;
    let Some(z) = crate::zip::Zip::open(crate::zip::Source::Bytes(&b)) else { return p.extension().is_some_and(|e| e == "csv").then(|| Stand { body: vec![(String::from_utf8_lossy(&b).into_owned(), false)], ..Stand::default() }) };
    let part = |n: &str| z.read(n, &wf_base::stop::Stop::new()).map(|b| String::from_utf8_lossy(&b).into_owned());
    let between = |t: &str, a: &str, b: &str| t.split_once(a).and_then(|x| x.1.split_once(b)).map(|x| x.0.to_string()).unwrap_or_default();
    let body = part("word/document.xml")?.split("</r>").filter_map(|r| { let (b, t) = r.strip_prefix("<r b=\"")?.split_once("\">")?; Some((t.to_string(), b == "true")) }).collect();
    Some(Stand { body, looks: between(&part("word/styles.xml")?, "<s>", "</s>"), tongue: between(&part("word/styles.xml")?, "<g>", "</g>"), title: between(&part("docProps/core.xml")?, "<dc:title>", "</dc:title>"), tracks: part("word/settings.xml")?.contains("true"), second: part("xl/sheet2.xml") })
}

#[derive(Clone)]
enum What { App, Doc(Rc<Doc>), Range(Rc<Doc>), Selection, Docs, Record, Bars, Sheets(Rc<Doc>), /** What came from the internet, in a window where it can only be read. */ View(Rc<Doc>) }
#[implement(IDispatch, Agile = false)]
struct One(Mine);
#[implement(IDispatch, IPersistFile, Agile = false)]
struct Both(Mine);
/// Never leaves the thread it was made on: that is what is said of it to COM too.
struct Mine { app: Rc<App>, what: What }
unsafe impl Send for Mine {}
unsafe impl Sync for Mine {}

const NAMES: [&str; 59] = ["ReadOnly", "SourceName", "SourcePath", "Edit", "StyleColor", "Style", "TrackRevisions", "Title", "LanguageID", "Open", "Copy", "DeleteCustomList", "Sheets", "AddSheet", "UndoClear", "Clear", "Application", "Parent", "Name", "FullName", "Path", "Saved", "SaveCopyAs", "Content", "Text", "InsertAfter", "Bold", "Delete", "Undo", "Redo", "WordOpenXML", "HasVBProject", "Save", "Close", "Quit", "UndoRecord", "StartCustomRecord", "EndCustomRecord", "IsRecordingCustomRecord", "ActiveDocument", "Documents", "Selection", "Document", "Count", "Item", "CommandBars", "HasPassword", "DisplayAlerts", "Run", "SaveAs2", "Activate", "Visible", "AutomationSecurity", "Reset", "ReplaceAll", "Add", "Calculate", "Calculation", "BackgroundPrintingStatus"];
fn no(c: HRESULT) -> windows::core::Error { c.into() }
fn id_of(names: *const PCWSTR, n: u32, out: *mut i32, knows: impl Fn(&str) -> bool) -> windows::core::Result<()> {
    if n != 1 { return Err(no(DISP_E_UNKNOWNNAME)); }
    let name = unsafe { (*names).to_string() }.unwrap_or_default();
    let i = NAMES.iter().position(|k| k.eq_ignore_ascii_case(&name)).filter(|i| knows(NAMES[*i])).ok_or_else(|| no(DISP_E_UNKNOWNNAME))?;
    unsafe { *out = i as i32 + 1 };
    Ok(())
}
fn answer(app: &Rc<App>, what: &What, id: i32, how: DISPATCH_FLAGS, p: *const DISPPARAMS, out: *mut VARIANT, why: *mut EXCEPINFO) -> windows::core::Result<()> {
    if app.is_gone.get() { return Err(no(RPC_E_DISCONNECTED)); }
    if app.busy.get() > 0 { app.busy.set(app.busy.get() - 1); return Err(no(RPC_E_CALL_REJECTED)); }
    let args: Vec<VARIANT> = unsafe { let p = &*p; if p.cArgs == 0 { Vec::new() } else { std::slice::from_raw_parts(p.rgvarg, p.cArgs as usize).iter().rev().cloned().collect() } };
    let name = if id == 0 { "Item" } else { NAMES.get(id as usize - 1).ok_or_else(|| no(DISP_E_MEMBERNOTFOUND))? };
    if !what.has(name, &app.ways) { return Err(no(DISP_E_MEMBERNOTFOUND)); }
    app.calls.borrow_mut().push(name.into());
    let is_put = how.0 & (DISPATCH_PROPERTYPUT.0 | DISPATCH_PROPERTYPUTREF.0) != 0;
    match app.does(what, name, &args, is_put) {
        Ok(v) => { if !out.is_null() { unsafe { out.write(v) } } Ok(()) }
        Err(words) => { if !why.is_null() { unsafe { (*why).bstrDescription = std::mem::ManuallyDrop::new(BSTR::from(words)); (*why).scode = 0x800A_1066u32 as i32; } } Err(no(DISP_E_EXCEPTION)) }
    }
}
impl What {
    fn has(&self, n: &str, w: &Ways) -> bool {
        match self {
            What::App if w.bare && ["ActiveDocument", "Documents"].contains(&n) => false,
            What::App => ["Application", "Name", "Quit", "ActiveDocument", "Documents", "Selection", "CommandBars", "DisplayAlerts", "Run", "Visible", "AutomationSecurity", "Calculate", "DeleteCustomList", "Calculation", "BackgroundPrintingStatus"].contains(&n) || w.undo && n == "UndoRecord",
            What::Doc(_) => ["Application", "Parent", "Name", "FullName", "Path", "Saved", "Content", "Save", "Close", "HasVBProject", "HasPassword", "SaveAs2", "Activate", "StyleColor", "TrackRevisions", "Title", "Sheets", "AddSheet", "UndoClear", "ReadOnly"].contains(&n) || w.copy_as && n == "SaveCopyAs" || w.undo && ["Undo", "Redo"].contains(&n) || w.xml && n == "WordOpenXML",
            What::Range(_) => ["Application", "Parent", "Text", "InsertAfter", "Bold", "Delete", "ReplaceAll", "Style", "LanguageID", "Copy", "Clear"].contains(&n),
            What::View(_) => ["Application", "Parent", "Document", "Edit", "Close", "SourceName", "SourcePath"].contains(&n),
            What::Sheets(_) => ["Application", "Parent", "Count"].contains(&n),
            What::Selection => ["Application", "Parent", "Document", "InsertAfter"].contains(&n),
            What::Docs => ["Application", "Parent", "Count", "Item", "Add", "Close", "Open"].contains(&n),
            What::Record => ["Application", "Parent", "StartCustomRecord", "EndCustomRecord", "IsRecordingCustomRecord"].contains(&n),
            What::Bars => ["Application", "Parent", "Reset", "Name"].contains(&n),
        }
    }
}
impl App {
    fn give(self: &Rc<App>, what: What) -> VARIANT { self.object(what).into() }
    fn does(self: &Rc<App>, what: &What, name: &str, args: &[VARIANT], is_put: bool) -> Result<VARIANT, String> {
        let text = |i: usize| args.get(i).and_then(|a| BSTR::try_from(a).ok()).map(|b| crate::com::text(&b)).unwrap_or_default();
        let is = |i: usize| args.get(i).and_then(|a| bool::try_from(a).ok().or_else(|| i32::try_from(a).ok().map(|n| n != 0))).unwrap_or(false);
        let front = || self.docs.borrow().first().cloned();
        let s = |t: &str| VARIANT::from(t);
        if let What::Doc(d) | What::Range(d) | What::Sheets(d) = what && !d.is_open.get() { return Err("Object has been deleted.".into()); }
        if let What::Doc(d) | What::Range(d) = what && d.is_viewed.get() && !["Application", "Parent", "Name", "FullName", "Path", "Saved", "Content", "Text", "HasVBProject", "HasPassword", "ReadOnly"].contains(&name) { return Err("This method or property is not available because this document is in another application's protected view.".into()); }
        Ok(match (what, name) {
            (What::View(d), "Document") => self.give(What::Doc(d.clone())),
            (What::View(d), "SourceName" | "SourcePath") => { let f = d.full.borrow(); let (at, n) = f.rsplit_once('\\').unwrap_or_default(); s(if name == "SourceName" { n } else { at }) }
            (What::View(d), "Edit") => { self.let_out_at.set(self.security.get()); d.is_open.set(false); let full = d.full.borrow().clone(); self.give(What::Doc(self.opens(&full).ok_or("gone")?)) }
            (What::View(d), "Close") => { d.is_open.set(false); VARIANT::default() }
            (_, "Application") => self.give(What::App),
            (What::Range(d) | What::Sheets(d), "Parent") => self.give(What::Doc(d.clone())),
            (_, "Parent") => self.give(What::App),
            (What::Selection, "Document") | (What::App, "ActiveDocument") => self.give(What::Doc(front().ok_or("This command is not available because no document is open.")?)),
            (What::Selection, "InsertAfter") => { let d = front().ok_or("no document")?; self.change(&d, "Typing", |b| b.push((text(0), false))); VARIANT::default() }
            (What::App, "Documents") => self.give(What::Docs), (What::App, "Selection") => self.give(What::Selection), (What::App, "UndoRecord") => self.give(What::Record), (What::App, "CommandBars") => self.give(What::Bars),
            (What::App, "Name") => s("Pretend"), (What::App, "Visible") => { if is_put { self.visible.set(is(0)); } self.visible.get().into() } (What::App, "Calculation") => { if is_put { self.calculation.set(args.first().and_then(|a| f64::try_from(a).ok()).map_or(0, |n| n as i32)); } self.calculation.get().into() } (What::App, "BackgroundPrintingStatus") => self.prints.get().into(), (What::App, "AutomationSecurity") => { let was = self.security.get().ok_or("It has no such setting.")?; if is_put { self.security.set(args.first().and_then(|a| f64::try_from(a).ok()).map(|n| n as i32)); } was.into() } (What::App, "DisplayAlerts") => { if is_put { self.alerts.set(is(0)); } self.alerts.get().into() }
            (What::App, "Run") => { for d in self.docs.borrow().clone() { self.change(&d, "Macro", |b| b.clear()); } VARIANT::default() }
            (What::App, "Quit") if self.ways.lingers => VARIANT::default(),
            (What::App, "Quit") => { self.is_gone.set(true); for d in self.docs.borrow_mut().drain(..) { d.is_open.set(false); } VARIANT::default() }
            (What::Docs, "Count") => (self.docs.borrow().len() as i32).into(),
            (What::Docs, "Item") => { let n = args.first().and_then(|a| i32::try_from(a).ok()).unwrap_or(0) as usize; let d = self.docs.borrow().get(n.wrapping_sub(1)).cloned(); self.give(What::Doc(d.filter(|d| !d.is_withheld.get()).ok_or("The requested member of the collection does not exist.")?)) }
            (What::Docs, "Add") => { let n = self.docs.borrow().len() + 1; let d = self.open(&format!("Document{n}"), ""); self.give(What::Doc(d)) }
            (What::Docs, "Open") => {
                let (name, there) = (text(0), self.docs.borrow().iter().find(|d| *d.full.borrow() == text(0)).cloned());
                // "Revert: true to discard any unsaved changes to the open document and reopen the file."
                match there { Some(d) if !is(1) => return Ok(self.give(What::Doc(d))), Some(d) => self.closes(&d, false), None => {} }
                self.give(What::Doc(self.opens(&name).ok_or("Sorry, we couldn't find your file.")?))
            }
            (What::Docs, "Close") => { for d in self.docs.borrow_mut().drain(..) { d.is_open.set(false); } VARIANT::default() }
            (What::Record, "StartCustomRecord") => { *self.record.borrow_mut() = Some((text(0), None)); VARIANT::default() }
            (What::Record, "EndCustomRecord") => { *self.record.borrow_mut() = None; VARIANT::default() }
            (What::Record, "IsRecordingCustomRecord") => self.record.borrow().is_some().into(),
            (What::Doc(d), "FullName") => { if d.no_full.get() > 0 { d.no_full.set(d.no_full.get() - 1); return Err("This method or property is not available.".into()); } s(&d.full.borrow()) } (What::Doc(d), "Name") => s(d.full.borrow().rsplit(['\\', '/']).next().unwrap_or("")),
            (What::Doc(d), "Path") => s(d.full.borrow().rsplit_once(['\\', '/']).map_or("", |x| x.0)),
            (What::Doc(d), "Saved") => { if is_put && !d.is_deaf.get() { d.saved.set(is(0)); } d.saved.get().into() }
            (What::Doc(d), "SaveCopyAs") => { d.theirs.set(0); std::thread::sleep(std::time::Duration::from_millis(self.ways.slow)); if self.ways.copy_fails || d.no_copy.get() { return Err("PowerPoint can't save this file.".into()); } if !self.ways.lies { let b = d.bytes(); std::fs::write(text(0), &b[..if self.ways.half { b.len() / 2 } else { b.len() }]).map_err(|e| e.to_string())?; } VARIANT::default() }
            (What::Doc(d), "ReadOnly") => d.only_read.get().into(),
            (What::Doc(d), "SaveAs2") => { *d.full.borrow_mut() = text(0); d.save(); VARIANT::default() }
            (What::Doc(d), "Content") => self.give(What::Range(d.clone())), (What::Doc(d), "WordOpenXML") => s(&d.xml()), (What::Doc(_), "HasVBProject") => self.ways.macros.into(), (What::Doc(_), "HasPassword") => self.ways.locked.into(),
            (What::Doc(d), "Save") => { d.theirs.set(0); if d.no_save.get() { return Err("Word cannot complete the save due to a file permission error.".into()); } d.save(); VARIANT::default() }
            (What::Doc(d), "Close") => { self.closes(d, args.is_empty() || is(0)); VARIANT::default() }
            (What::Doc(d), "Undo") => d.moves(&d.undo, &d.redo).into(), (What::Doc(d), "Redo") => d.moves(&d.redo, &d.undo).into(),
            (What::Doc(d), "UndoClear") => { d.undo.borrow_mut().clear(); d.redo.borrow_mut().clear(); VARIANT::default() }
            (What::Doc(d), "StyleColor") => { if is_put { self.colors(d, &text(0)); } s(&d.looks.borrow()) }
            (What::Doc(d), "TrackRevisions") => { if is_put { d.tracks.set(is(0)); d.saved.set(false); } d.tracks.get().into() }
            (What::Doc(d), "Title") => { if is_put { *d.title.borrow_mut() = text(0); d.saved.set(false); } s(&d.title.borrow()) }
            (What::Doc(d), "Sheets") => self.give(What::Sheets(d.clone())), (What::Sheets(d), "Count") => (1 + d.second.borrow().is_some() as i32).into(),
            (What::Doc(d), "AddSheet") => { *d.second.borrow_mut() = Some(text(0)); d.saved.set(false); VARIANT::default() }
            // With a style that was not in it before, which stays there.
            (What::Range(d), "Style") => { if is_put { let n = text(0); self.change(d, "Style", |b| b.iter_mut().for_each(|r| r.1 = !r.1)); let one = format!("<w:style w:styleId=\"{n}\"/>"); if !d.left.borrow().contains(&one) { d.left.borrow_mut().push_str(&one); } } VARIANT::default() }
            (What::Range(d), "LanguageID") => { if is_put { self.alter(d, "Language", || *d.tongue.borrow_mut() = text(0)); } s(&d.tongue.borrow()) }
            (What::Range(d), "Clear") => { self.change(d, "Clear", Vec::clear); VARIANT::default() }
            (What::Range(d), "Copy") => { if let Some(to) = args.first().and_then(|a| IDispatch::try_from(a).ok()) { Thing::new(to, &Origin::default()).set("Text", crate::Any::Text(d.text()))?; } VARIANT::default() }
            (What::Range(d), "Text") => { if is_put { self.change(d, "Text", |b| *b = vec![(text(0), false)]); } s(&d.text()) }
            (What::Range(d), "InsertAfter") => { self.change(d, "InsertAfter", |b| b.push((text(0), false))); VARIANT::default() }
            // Three of its own undo's steps, when no record is going on.
            (What::Range(d), "ReplaceAll") => { for c in ["a", "e", "i"] { self.change(d, "Replace", |b| b.iter_mut().for_each(|r| r.0 = r.0.replace(c, "o"))); } VARIANT::default() }
            (What::Range(d), "Bold") => { if is_put { let on = is(0); self.change(d, "Bold", |b| b.iter_mut().for_each(|r| r.1 = on)); } d.body.borrow().iter().all(|r| r.1).into() }
            (What::Range(d), "Delete") => { self.change(d, "Delete", Vec::clear); VARIANT::default() }
            _ => VARIANT::default(),
        })
    }
}
macro_rules! told { ($($t:ident)*) => { $(impl IDispatch_Impl for $t {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> { Ok(0) }
    fn GetTypeInfo(&self, _: u32, _: u32) -> windows::core::Result<ITypeInfo> { Err(no(E_NOTIMPL)) }
    fn GetIDsOfNames(&self, _: *const GUID, names: *const PCWSTR, n: u32, _: u32, out: *mut i32) -> windows::core::Result<()> { id_of(names, n, out, |k| self.0.what.has(k, &self.0.app.ways)) }
    fn Invoke(&self, id: i32, _: *const GUID, _: u32, how: DISPATCH_FLAGS, p: *const DISPPARAMS, out: *mut VARIANT, why: *mut EXCEPINFO, _: *mut u32) -> windows::core::Result<()> { answer(&self.0.app, &self.0.what, id, how, p, out, why) }
})* } }
told! { One_Impl Both_Impl }
impl IPersist_Impl for Both_Impl { fn GetClassID(&self) -> windows::core::Result<GUID> { Ok(GUID::zeroed()) } }
impl IPersistFile_Impl for Both_Impl {
    fn IsDirty(&self) -> HRESULT { if let What::Doc(d) = &self.0.what && !d.saved.get() { S_OK } else { S_FALSE } }
    fn Load(&self, _: &PCWSTR, _: STGM) -> windows::core::Result<()> { Err(no(E_NOTIMPL)) }
    fn Save(&self, to: &PCWSTR, is_new: BOOL) -> windows::core::Result<()> {
        let What::Doc(d) = &self.0.what else { return Err(no(E_NOTIMPL)) };
        self.0.app.calls.borrow_mut().push("IPersistFile::Save".into());
        let to = unsafe { to.to_string() }.unwrap_or_default();
        std::fs::write(&to, d.bytes()).map_err(|_| no(E_FAIL))?;
        if is_new.as_bool() || self.0.app.ways.persist_renames { *d.full.borrow_mut() = to; d.saved.set(true); }
        Ok(())
    }
    fn SaveCompleted(&self, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
    fn GetCurFile(&self) -> windows::core::Result<PWSTR> { Err(no(E_NOTIMPL)) }
}

/// A folder that is gone when the test is.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new() -> Folder {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("wf-office-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
    pub fn path(&self, name: &str) -> String { self.0.join(name).to_string_lossy().into_owned() }
    pub fn names(&self) -> Vec<String> { let mut n: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect(); n.sort(); n }
}
impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
