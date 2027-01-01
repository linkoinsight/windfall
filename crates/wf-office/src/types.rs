//! What a program can do, in its own words: its type library, loaded into our process. Read there it takes 24 ms for all of Excel; asked
//! across processes it took 5.6 seconds.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use crate::com::text as text_of;
use wf_base::text;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Variant::*;
use windows::core::{BSTR, GUID};

/// What a value is, as the library says it.
#[derive(Debug, Clone, PartialEq)]
pub enum Ty { Nothing, Any, Text, Num, Bool, Date, Thing, /** Of which library, and its number and name there. */ Kind(Id, GUID, Arc<str>), Enum(Id, Arc<str>), List }
impl Ty {
    fn word(&self) -> &str { match self { Ty::Nothing => "", Ty::Any => "any", Ty::Text => "string", Ty::Num => "number", Ty::Bool => "boolean", Ty::Date => "Date", Ty::Thing => "object", Ty::Kind(_, _, n) | Ty::Enum(_, n) => n, Ty::List => "any[]" } }
}
#[derive(Debug, Clone)]
pub struct Param { pub name: String, pub ty: Ty, pub optional: bool }
/// Everything that goes by one name on one kind of thing.
#[derive(Debug, Clone, Default)]
pub struct Member { pub name: String, pub id: i32, pub gets: bool, pub puts: bool, pub refs: bool, pub does: bool, pub hidden: bool, pub params: Vec<Param>, pub gives: Option<Ty>, pub about: String }
#[derive(Debug, Default)]
pub struct Kind { pub name: Arc<str>, pub id: GUID, pub lib: Id, pub members: Vec<Arc<Member>>, by: HashMap<String, usize> }
#[derive(Debug)]
pub struct Enum { pub name: Arc<str>, pub values: Vec<(String, f64)> }

pub type Id = (GUID, u16, u16);
pub struct Lib { pub id: Id, kinds: Mutex<HashMap<GUID, Option<Arc<Kind>>>>, all: OnceLock<All>, index: OnceLock<Index> }
/// The whole of it, read once by a thread of its own as soon as the library is met.
#[derive(Default)]
pub struct All { pub kinds: Vec<Arc<Kind>>, pub enums: Vec<Arc<Enum>>, /** Other libraries its members speak of. */ others: Vec<Id>, constants: HashMap<String, (u32, u32)> }

static LIBS: Mutex<Vec<Arc<Lib>>> = Mutex::new(Vec::new());
thread_local! { static OPEN: RefCell<Vec<(Id, Option<ITypeLib>)>> = const { RefCell::new(Vec::new()) }; }

impl Lib {
    pub fn get(id: Id) -> Arc<Lib> {
        let mut all = LIBS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = all.iter().find(|l| l.id == id) { return l.clone(); }
        let lib = Arc::new(Lib { id, kinds: Mutex::default(), all: OnceLock::new(), index: OnceLock::new() });
        all.push(lib.clone());
        let l = lib.clone();
        let _ = std::thread::Builder::new().name("office-types".into()).spawn(move || { let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }; l.index(); OPEN.with(|o| o.borrow_mut().clear()); unsafe { CoUninitialize() }; });
        lib
    }
    fn open(&self) -> Option<ITypeLib> {
        OPEN.with(|o| {
            if let Some((_, l)) = o.borrow().iter().find(|(i, _)| *i == self.id) { return l.clone(); }
            let l = unsafe { LoadRegTypeLib(&self.id.0, self.id.1, self.id.2, 0) }.ok();
            o.borrow_mut().push((self.id, l.clone()));
            l
        })
    }
    pub fn all(&self) -> &All { self.all.get_or_init(|| self.open().map(|l| read_all(&l, self)).unwrap_or_default()) }
    fn index(&self) -> &Index { self.index.get_or_init(|| Index::of(self.all())) }
    /// One kind by its number, without waiting for the whole.
    pub fn kind(&self, id: &GUID) -> Option<Arc<Kind>> {
        if let Some(k) = self.kinds.lock().unwrap_or_else(|e| e.into_inner()).get(id) { return k.clone(); }
        let k = self.open().and_then(|l| unsafe { l.GetTypeInfoOfGuid(id) }.ok()).and_then(|t| read_kind(&t, self.id)).map(Arc::new);
        self.kinds.lock().unwrap_or_else(|e| e.into_inner()).entry(*id).or_insert(k).clone()
    }
    fn own_constant(&self, name: &str) -> Option<(String, f64)> { let a = self.all(); let (e, v) = a.constants.get(name)?; a.enums.get(*e as usize)?.values.get(*v as usize).cloned() }
    /// A number that has a name here or in a library this one speaks of: xlUp, msoTrue. The name comes back as it is written there.
    pub fn constant(&self, name: &str) -> Option<(String, f64)> { let low = name.to_lowercase(); self.own_constant(&low).or_else(|| self.all().others.iter().find_map(|o| Lib::get(*o).own_constant(&low))) }
    pub fn choice(&self, name: &str) -> Option<Arc<Enum>> { self.all().enums.iter().find(|e| e.name.eq_ignore_ascii_case(name)).cloned() }
}

/// The kind of a thing, by asking it. Two short questions to its program when its library is known already.
pub fn kind_of(d: &IDispatch, near: Option<Id>) -> Option<Arc<Kind>> {
    use crate::busy::patient;
    let info = patient(|| unsafe { d.GetTypeInfo(0, crate::com::LANGUAGE) }).ok()?;
    let id = patient(|| unsafe { let a = info.GetTypeAttr()?; let g = (*a).guid; info.ReleaseTypeAttr(a); Ok(g) }).ok()?;
    if let Some(k) = near.and_then(|n| Lib::get(n).kind(&id)) { return Some(k); }
    let lib = patient(|| unsafe {
        let (mut l, mut n) = (None, 0);
        info.GetContainingTypeLib(&mut l, &mut n)?;
        let l: ITypeLib = l.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let a = l.GetLibAttr()?;
        let id = ((*a).guid, (*a).wMajorVerNum, (*a).wMinorVerNum);
        l.ReleaseTLibAttr(a);
        Ok(id)
    }).ok()?;
    Lib::get(lib).kind(&id)
}

struct Attr<'a>(&'a ITypeInfo, *mut TYPEATTR);
impl<'a> Attr<'a> { fn of(t: &'a ITypeInfo) -> Option<Attr<'a>> { unsafe { t.GetTypeAttr() }.ok().filter(|a| !a.is_null()).map(|a| Attr(t, a)) } }
impl std::ops::Deref for Attr<'_> { type Target = TYPEATTR; fn deref(&self) -> &TYPEATTR { unsafe { &*self.1 } } }
impl Drop for Attr<'_> { fn drop(&mut self) { unsafe { self.0.ReleaseTypeAttr(self.1) }; } }

fn told(t: &ITypeInfo, id: i32) -> (String, String) {
    let (mut name, mut about, mut n) = (BSTR::new(), BSTR::new(), 0);
    let _ = unsafe { t.GetDocumentation(id, Some(&mut name), Some(&mut about), &mut n, None) };
    (text_of(&name), text_of(&about))
}
/// _Workbook is Workbook to everybody who uses it.
fn plain(name: String) -> Arc<str> { name.trim_start_matches('_').into() }

/// What a type stands for. `seen` spares asking for the same one hundreds of times.
fn ty(d: &TYPEDESC, t: &ITypeInfo, seen: &mut HashMap<u32, Ty>, deep: u32) -> Ty {
    match d.vt {
        VT_USERDEFINED => {
            let at = unsafe { d.Anonymous.hreftype };
            if let Some(t) = seen.get(&at) { return t.clone(); }
            let r = unsafe { t.GetRefTypeInfo(at) }.ok().map_or(Ty::Any, |r| named(&r, deep));
            seen.insert(at, r.clone());
            r
        }
        VT_PTR => { let p = unsafe { d.Anonymous.lptdesc }; if p.is_null() || deep > 6 { Ty::Any } else { ty(unsafe { &*p }, t, seen, deep + 1) } }
        VT_SAFEARRAY | VT_CARRAY => Ty::List,
        VT_BSTR | VT_LPSTR | VT_LPWSTR => Ty::Text, VT_BOOL => Ty::Bool, VT_DATE => Ty::Date, VT_VOID | VT_HRESULT => Ty::Nothing, VT_DISPATCH | VT_UNKNOWN => Ty::Thing,
        VT_I1 | VT_I2 | VT_I4 | VT_I8 | VT_INT | VT_UI1 | VT_UI2 | VT_UI4 | VT_UI8 | VT_UINT | VT_R4 | VT_R8 | VT_CY | VT_DECIMAL => Ty::Num,
        _ => Ty::Any,
    }
}
fn named(r: &ITypeInfo, deep: u32) -> Ty {
    let Some(a) = Attr::of(r) else { return Ty::Any };
    match a.typekind {
        TKIND_ENUM => Ty::Enum(home(r), plain(told(r, -1).0)),
        TKIND_ALIAS if deep < 6 => ty(&a.tdescAlias, r, &mut HashMap::new(), deep + 1),
        TKIND_COCLASS => {
            let one = (0..a.cImplTypes as u32).find(|i| unsafe { r.GetImplTypeFlags(*i) }.is_ok_and(|f| f.0 & (IMPLTYPEFLAG_FDEFAULT.0 | IMPLTYPEFLAG_FSOURCE.0) == IMPLTYPEFLAG_FDEFAULT.0));
            one.and_then(|i| unsafe { r.GetRefTypeInfo(r.GetRefTypeOfImplType(i).ok()?).ok() }).map_or(Ty::Thing, |d| named(&d, deep + 1))
        }
        TKIND_DISPATCH | TKIND_INTERFACE => Ty::Kind(home(r), a.guid, plain(told(r, -1).0)),
        _ => Ty::Any,
    }
}

/// The library a type is written in.
fn home(t: &ITypeInfo) -> Id {
    let (mut l, mut n) = (None, 0);
    let _ = unsafe { t.GetContainingTypeLib(&mut l, &mut n) };
    l.and_then(|l: ITypeLib| unsafe { let a = l.GetLibAttr().ok()?; let id = ((*a).guid, (*a).wMajorVerNum, (*a).wMinorVerNum); l.ReleaseTLibAttr(a); Some(id) }).unwrap_or_default()
}

fn read_kind(t: &ITypeInfo, lib: Id) -> Option<Kind> {
    // The side of it that is called by name.
    let other;
    let mut a = Attr::of(t)?;
    let t = if a.typekind == TKIND_INTERFACE { other = unsafe { t.GetRefTypeInfo(t.GetRefTypeOfImplType(u32::MAX).ok()?) }.ok()?; a = Attr::of(&other)?; &other } else { t };
    if a.typekind != TKIND_DISPATCH { return None; }
    let mut k = Kind { name: plain(told(t, -1).0), id: a.guid, lib, ..Default::default() };
    let mut seen = HashMap::new();
    let mut names: Vec<BSTR> = vec![BSTR::new(); 64];
    for i in 0..a.cFuncs as u32 {
        let Ok(f) = (unsafe { t.GetFuncDesc(i) }) else { continue };
        // SAFETY: the description is the library's until it is given back below, with as many parameters as it says.
        let (d, params) = unsafe { let d = &*f; (d, if d.lprgelemdescParam.is_null() || d.cParams <= 0 { &[][..] } else { std::slice::from_raw_parts(d.lprgelemdescParam, d.cParams as usize) }) };
        if d.wFuncFlags.0 & FUNCFLAG_FRESTRICTED.0 == 0 || d.memid == DISPID_NEWENUM {
            let mut n = 0;
            if unsafe { t.GetNames(d.memid, &mut names, &mut n) }.is_ok() && n > 0 {
                let name = text_of(&std::mem::take(&mut names[0]));
                let puts = d.invkind == INVOKE_PROPERTYPUT || d.invkind == INVOKE_PROPERTYPUTREF;
                let first_optional = if d.cParamsOpt > 0 { params.len().saturating_sub(d.cParamsOpt as usize) } else { usize::MAX };
                let took: Vec<Param> = params.iter().enumerate().filter_map(|(j, p)| {
                    let flags = unsafe { p.Anonymous.paramdesc.wParamFlags.0 };
                    // The last one of a property that is being set is its value, and has no name.
                    if flags & (PARAMFLAG_FLCID.0 | PARAMFLAG_FRETVAL.0) != 0 || puts && j + 1 == params.len() { return None; }
                    Some(Param { name: names.get(j + 1).filter(|_| j + 1 < n as usize).map(text_of).unwrap_or_default(), ty: ty(&p.tdesc, t, &mut seen, 0), optional: flags & (PARAMFLAG_FOPT.0 | PARAMFLAG_FHASDEFAULT.0) != 0 || j >= first_optional || d.cParamsOpt == -1 && j + 1 == params.len() })
                }).collect();
                let gives = if puts { params.last().map(|p| ty(&p.tdesc, t, &mut seen, 0)) } else { Some(ty(&d.elemdescFunc.tdesc, t, &mut seen, 0)) };
                let at = *k.by.entry(name.to_lowercase()).or_insert(k.members.len());
                if at == k.members.len() { k.members.push(Arc::new(Member { name, id: d.memid, hidden: d.wFuncFlags.0 & (FUNCFLAG_FHIDDEN.0 | FUNCFLAG_FRESTRICTED.0) != 0, about: told(t, d.memid).1, ..Default::default() })); }
                if let Some(m) = k.members.get_mut(at).and_then(Arc::get_mut) {
                    m.gets |= d.invkind == INVOKE_PROPERTYGET; m.puts |= d.invkind == INVOKE_PROPERTYPUT; m.refs |= d.invkind == INVOKE_PROPERTYPUTREF; m.does |= d.invkind == INVOKE_FUNC;
                    if !puts || m.gives.is_none() { m.params = took; m.gives = gives; }
                }
            }
        }
        unsafe { t.ReleaseFuncDesc(f) };
    }
    // Properties that are written down as fields.
    for i in 0..a.cVars as u32 {
        let Ok(v) = (unsafe { t.GetVarDesc(i) }) else { continue };
        let d = unsafe { &*v };
        if d.varkind == VAR_DISPATCH {
            let (name, about) = told(t, d.memid);
            let next = k.members.len();
            if !name.is_empty() && *k.by.entry(name.to_lowercase()).or_insert(next) == next {
                let puts = d.wVarFlags.0 & VARFLAG_FREADONLY.0 == 0;
                k.members.push(Arc::new(Member { name, id: d.memid, gets: true, puts, hidden: d.wVarFlags.0 & VARFLAG_FHIDDEN.0 != 0, gives: Some(ty(&d.elemdescVar.tdesc, t, &mut seen, 0)), about, ..Default::default() }));
            }
        }
        unsafe { t.ReleaseVarDesc(v) };
    }
    Some(k)
}

fn read_enum(t: &ITypeInfo, a: &TYPEATTR) -> Enum {
    let mut e = Enum { name: plain(told(t, -1).0), values: Vec::with_capacity(a.cVars as usize) };
    for i in 0..a.cVars as u32 {
        let Ok(v) = (unsafe { t.GetVarDesc(i) }) else { continue };
        let d = unsafe { &*v };
        let mut names = [BSTR::new()];
        let mut n = 0;
        if d.varkind == VAR_CONST && unsafe { t.GetNames(d.memid, &mut names, &mut n) }.is_ok() {
            let p = unsafe { d.Anonymous.lpvarValue };
            if !p.is_null() && let Ok(crate::Any::Num(x)) = crate::com::from(unsafe { &*p }, &Default::default()) { e.values.push((text_of(&names[0]), x)); }
        }
        unsafe { t.ReleaseVarDesc(v) };
    }
    e
}

fn read_all(l: &ITypeLib, lib: &Lib) -> All {
    let mut all = All::default();
    for i in 0..unsafe { l.GetTypeInfoCount() } {
        let Ok(t) = (unsafe { l.GetTypeInfo(i) }) else { continue };
        let Some(a) = Attr::of(&t) else { continue };
        match a.typekind {
            // Constants stand in modules as well.
            TKIND_ENUM | TKIND_MODULE => {
                let e = read_enum(&t, &a);
                for (n, (name, _)) in e.values.iter().enumerate() { all.constants.entry(name.to_lowercase()).or_insert((all.enums.len() as u32, n as u32)); }
                if !e.values.is_empty() { all.enums.push(Arc::new(e)); }
            }
            TKIND_DISPATCH => if let Some(k) = lib.kind(&a.guid) {
                for t in k.members.iter().flat_map(|m| m.params.iter().map(|p| &p.ty).chain(&m.gives)) { if let Ty::Kind(o, ..) | Ty::Enum(o, _) = t && *o != lib.id && *o != Id::default() && !all.others.contains(o) { all.others.push(*o); } }
                all.kinds.push(k);
            },
            _ => {}
        }
    }
    all
}

impl Kind {
    pub fn member(&self, name: &str) -> Option<&Arc<Member>> { self.by.get(&name.to_lowercase()).and_then(|i| self.members.get(*i)) }
    pub fn by_id(&self, id: i32) -> Option<&Arc<Member>> { self.members.iter().find(|m| m.id == id) }
    /// What stands behind the brackets: Item, or whatever it is called here.
    pub fn item(&self) -> Option<&Arc<Member>> { self.member("Item").filter(|m| !m.params.is_empty()).or_else(|| self.by_id(0).filter(|m| !m.params.is_empty())) }
    /// A thing that holds others by number or name, and is not a thing with a name for one of its own values.
    pub fn is_list(&self) -> bool { self.item().is_some() && (self.by_id(DISPID_NEWENUM).is_some() || self.member("Count").is_some()) }
}

impl Enum {
    /// Office has its own yes and no, with three more that nobody uses.
    fn is_yes_or_no(&self) -> bool { let has = |end: &str, x: f64| self.values.iter().any(|v| v.1 == x && v.0.ends_with(end)); has("True", -1.0) && has("False", 0.0) }
}

impl Member {
    /// As TypeScript would write it. What may be given for a short choice stands there itself.
    pub fn told(&self, kind: &str) -> String {
        let of = |t: &Ty| -> String {
            match t { Ty::Enum(l, n) => match Lib::get(*l).choice(n) { Some(e) if e.is_yes_or_no() => "boolean".into(), Some(e) if (1..=5).contains(&e.values.len()) => e.values.iter().map(|v| v.0.as_str()).collect::<Vec<_>>().join(" | "), _ => n.to_string() }, t => t.word().into() }
        };
        let mut s = format!("{kind}.{}", self.name);
        if self.does || !self.params.is_empty() {
            let all: Vec<String> = self.params.iter().enumerate().map(|(i, p)| { let t = of(&p.ty); format!("{}{}{}", if p.name.is_empty() { format!("arg{}", i + 1) } else { p.name.clone() }, if p.optional { "?" } else { "" }, if t == "any" { String::new() } else { format!(": {t}") }) }).collect();
            s += &format!("({})", all.join(", "));
        }
        match self.gives.as_ref().map(of) { Some(t) if !t.is_empty() => s += &format!(": {t}"), _ => {} }
        if self.gets && !self.puts && !self.refs && !self.does && self.params.is_empty() && !matches!(self.gives, Some(Ty::Kind(..) | Ty::Thing)) { s += " (read only)"; }
        s
    }
}

/// The words a name is made of: ExportAsFixedFormat is export, as, fixed, format.
pub fn words_in(name: &str) -> Vec<String> {
    let c: Vec<char> = name.chars().collect();
    let (mut all, mut one) = (Vec::new(), String::new());
    for (i, &x) in c.iter().enumerate() {
        let starts = x.is_uppercase() && (i > 0 && !c[i - 1].is_uppercase() || c.get(i + 1).is_some_and(|n| n.is_lowercase()));
        if (starts || !x.is_alphanumeric()) && !one.is_empty() { all.push(std::mem::take(&mut one)); }
        if x.is_alphanumeric() { one.extend(x.to_lowercase()); }
    }
    if !one.is_empty() { all.push(one); }
    all
}

/// Words that mean the same to whoever asks. English, as the names are.
const SAME: &[&[&str]] = &[&["delete", "remove", "clear", "erase"], &["color", "colour"], &["picture", "image", "photo"], &["make", "create", "add", "new", "insert"], &["row", "rows"], &["column", "columns"], &["duplicate", "duplicates", "double", "doubles"], &["save", "export", "write"], &["change", "set", "replace"], &["size", "resize", "width", "height"], &["chart", "graph", "diagram"], &["search", "find", "look"], &["order", "sort"], &["pdf", "fixed"], &["print", "printout"], &["mail", "message", "email"], &["begin", "start"], &["bold", "font"]];
const EMPTY: &[&str] = &["a", "an", "the", "of", "in", "to", "for", "with", "by", "and", "or", "how", "is", "on", "at", "from", "as", "all"];

fn fits(want: &str, has: &str) -> i32 {
    if want == has { return 10; }
    let (w, h) = (want.trim_end_matches('s'), has.trim_end_matches('s'));
    if w == h { return 9; }
    let stem = |s: &str| s.trim_end_matches("ing").trim_end_matches("ed").trim_end_matches('e').to_string();
    if w.len() > 3 && h.len() > 3 && stem(w) == stem(h) { return 8; }
    if w.len() > 2 && h.starts_with(w) || h.len() > 3 && w.starts_with(h) { return 6; }
    if SAME.iter().any(|g| g.contains(&want) && g.contains(&has)) { return 5; }
    if w.len() > 3 && h.contains(w) { 3 } else { 0 }
}

/// Every member by the words it is made of, each word once: a question then looks at some three thousand words and not at all names.
#[derive(Default)]
struct Index { words: Vec<String>, members: Vec<Entry> }
struct Entry { kind: u32, member: u32, name: Box<[u32]>, of: Box<[u32]>, /** Its arguments, and what a choice among them can be: only there does "pdf" stand in Excel. */ more: Box<[u32]>, about: Box<[u32]> }
impl Index {
    fn of(all: &All) -> Index {
        let (mut ix, mut by) = (Index::default(), HashMap::<String, u32>::new());
        let mut mark = |words: &mut Vec<String>, w: Vec<String>| -> Vec<u32> { w.into_iter().map(|w| *by.entry(w).or_insert_with_key(|w| { words.push(w.clone()); words.len() as u32 - 1 })).collect() };
        let choices: HashMap<&str, Vec<u32>> = all.enums.iter().map(|e| { let mut w: Vec<u32> = mark(&mut ix.words, words_in(&e.name).into_iter().chain(e.values.iter().flat_map(|v| words_in(&v.0).into_iter().skip(1))).collect()); w.sort_unstable(); w.dedup(); (&*e.name, w) }).collect();
        for (n, k) in all.kinds.iter().enumerate() {
            // What a program tells others about is not something to ask it for.
            if k.name.ends_with("Events") { continue; }
            let of: Box<[u32]> = mark(&mut ix.words, words_in(&k.name)).into();
            for (i, m) in k.members.iter().enumerate().filter(|(_, m)| !m.hidden) {
                let mut more = Vec::new();
                for p in &m.params { more.extend(mark(&mut ix.words, words_in(&p.name))); if let Ty::Enum(_, e) = &p.ty { more.extend(choices.get(&**e).into_iter().flatten()); } }
                ix.members.push(Entry { kind: n as u32, member: i as u32, name: mark(&mut ix.words, words_in(&m.name)).into(), of: of.clone(), more: more.into(), about: if m.about.is_empty() { Box::default() } else { mark(&mut ix.words, text::words(&m.about)).into() } });
            }
        }
        ix
    }
}

/// Members of a library that fit these words, the best first. `here` is the kind of the thing that was asked.
pub fn find(lib: &Lib, here: Option<&Kind>, words: &str, most: usize) -> Vec<String> {
    let mut want: Vec<String> = text::words(&words_in(words).join(" ")).into_iter().filter(|w| !EMPTY.contains(&w.as_str())).collect();
    want.dedup();
    want.truncate(12);
    if want.is_empty() { return here.map(|k| k.members.iter().filter(|m| !m.hidden).take(most).map(|m| m.told(&k.name)).collect()).unwrap_or_default(); }
    if let Some(e) = lib.choice(words.trim()) { return e.values.iter().take(most.max(60)).map(|v| format!("{}.{} = {}", e.name, v.0, v.1)).collect(); }
    let (all, ix) = (lib.all(), lib.index());
    let fit: Vec<Vec<u8>> = want.iter().map(|w| ix.words.iter().map(|h| fits(w, h) as u8).collect()).collect();
    let best = |f: &[u8], of: &[u32]| of.iter().map(|i| f.get(*i as usize).copied().unwrap_or(0)).max().unwrap_or(0) as f32 / 10.0;
    // A word that stands in few names says more than one that stands in many.
    let weight: Vec<f32> = fit.iter().map(|f| { let n = ix.members.iter().filter(|m| best(f, &m.name) >= 0.8).count(); let n = if n == 0 { ix.members.iter().filter(|m| best(f, &m.more) >= 0.8).count() } else { n }; if n == 0 { 0.6 } else { (1.0 + ix.members.len() as f32 / n as f32).ln() } }).collect();
    let sum: f32 = weight.iter().sum();
    let mut found: Vec<(f32, &Entry)> = ix.members.iter().filter_map(|m| {
        let (mut got, mut named) = (0.0, 0.0);
        for (f, w) in fit.iter().zip(&weight) {
            let name = best(f, &m.name);
            got += w * name.max(best(f, &m.of) * 0.55).max(best(f, &m.about) * 0.6).max(best(f, &m.more) * 0.4);
            if name >= 0.5 { named += 1.0; }
        }
        if got <= 0.0 { return None; }
        let own = here.is_some_and(|h| all.kinds.get(m.kind as usize).is_some_and(|k| k.id == h.id));
        Some((got / sum + named / m.name.len().max(1) as f32 * 0.15 - m.of.len() as f32 * 0.012 + if own { 0.07 } else { 0.0 }, m))
    }).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let floor = found.first().map_or(0.0, |f| f.0 * 0.45);
    let (mut out, mut names): (Vec<String>, Vec<&str>) = Default::default();
    for (score, e) in found {
        if out.len() >= most || score < floor { break; }
        let Some((k, m)) = all.kinds.get(e.kind as usize).and_then(|k| Some((k, k.members.get(e.member as usize)?))) else { continue };
        // The same name on twenty kinds says it twice.
        if names.iter().filter(|n| **n == m.name).count() >= 2 { continue; }
        names.push(&m.name);
        out.push(m.told(&k.name));
    }
    out
}

/// For a name that is not there: the nearest ones of this kind, and else where in the library it is.
pub fn nearest(lib: &Lib, k: &Kind, name: &str) -> Vec<String> {
    let low = name.to_lowercase();
    let mut near: Vec<(usize, &Arc<Member>)> = k.members.iter().filter(|m| !m.hidden).filter_map(|m| {
        let has = m.name.to_lowercase();
        let d = text::distance(&low, &has);
        let by = if d <= (low.chars().count() / 3).max(1) { d } else if low.len() > 3 && (has.contains(&low) || has.len() > 3 && low.contains(&has)) { 4 + has.len().abs_diff(low.len()) } else { return None };
        Some((by, m))
    }).collect();
    near.sort_by_key(|(d, m)| (*d, m.name.len()));
    let mut out: Vec<String> = near.iter().take(3).map(|(_, m)| m.told(&k.name)).collect();
    if near.first().is_none_or(|(d, _)| *d > 1) { out.extend(lib.all().kinds.iter().filter(|o| o.id != k.id).filter_map(|o| o.member(name).filter(|m| !m.hidden).map(|m| m.told(&o.name))).take(3)); }
    if out.is_empty() { out = find(lib, Some(k), name, 3); }
    out
}
