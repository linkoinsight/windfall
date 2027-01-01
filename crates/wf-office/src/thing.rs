//! One wrapper round every object of every program. Nothing in it is about Excel, or about any other.
use crate::busy::{self, patient, talk_to};
use crate::com::{self, Is, No, invoke, left_out, number_of, ready};
use crate::start::{self, Holder};
use crate::types::{self, Id, Kind, Lib, Member, Ty};
use crate::Any;
use std::cell::OnceCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use wf_base::text;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Variant::*;
use windows::core::{HRESULT, Interface};

/// What a thing brings from the one it came out of: which program it is in, who holds that program, what kind it was said to be.
#[derive(Clone, Default)]
pub struct Origin { pub holder: Option<Rc<Holder>>, pub pid: u32, pub near: Option<Id>, pub kind: Option<Arc<Kind>> }

/// Something in another program: Excel itself, a workbook, a cell. Lives on the thread that made it.
#[derive(Clone)]
pub struct Thing(Rc<Inner>);
// The object goes first, and who holds the program after it.
struct Inner { what: What, real: OnceCell<Option<Arc<Kind>>>, from: Origin }
/// Kept in here to be let go of without waiting for a program that does not answer.
struct Held(Option<IDispatch>);
impl Drop for Held { fn drop(&mut self) { if let Some(d) = self.0.take() { busy::release(|| drop(d)); } } }
enum What { Object(Held), /** The numbers that go by names: Excel.XlDirection. */ Choice(Arc<types::Enum>) }

impl std::fmt::Debug for Thing { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.name()) } }

/// What a name came to.
enum Found { Member(Arc<Member>), /** The object knows it, its library does not. */ Number(i32), Nothing }

const GONE: &str = "the program is gone, it was closed or it broke down. com(…) starts it anew.";
const VALUE: i32 = 0;
const GET: DISPATCH_FLAGS = DISPATCH_PROPERTYGET;
const BOTH: DISPATCH_FLAGS = DISPATCH_FLAGS(DISPATCH_PROPERTYGET.0 | DISPATCH_METHOD.0);

impl Thing {
    pub(crate) fn new(d: IDispatch, from: &Origin) -> Thing { Thing(Rc::new(Inner { what: What::Object(Held(Some(d))), real: OnceCell::new(), from: from.clone() })) }
    pub(crate) fn raw(&self) -> Option<&IDispatch> { if let What::Object(d) = &self.0.what { d.0.as_ref() } else { None } }
    fn object(&self) -> Result<&IDispatch, String> {
        // It was told to go when its request was over. What a name from then still does in it would go along.
        if start::is_going(self.0.from.pid) { return Err(GONE.into()); }
        talk_to(self.0.from.pid);
        self.raw().ok_or_else(|| format!("{} is a list of numbers with names", self.name()))
    }

    /// "Excel.Application": the one that is running, else a new one. The second says whether it was started now.
    pub fn open(program: &str) -> Result<(Thing, bool), String> { start::open(program) }
    /// The program behind a window, by asking the window itself: the only way to get the very one that is in front when several run.
    pub fn of_window(window: isize) -> Option<Thing> { start::of_window(window) }

    /// What the object itself says it is.
    fn real(&self) -> Option<Arc<Kind>> { self.0.real.get_or_init(|| { let d = self.raw()?; talk_to(self.0.from.pid); types::kind_of(d, self.0.from.near) }).clone() }
    pub(crate) fn kind(&self) -> Option<Arc<Kind>> { self.0.from.kind.clone().or_else(|| self.real()) }
    fn lib(&self) -> Option<Arc<Lib>> { self.kind().map(|k| k.lib).or(self.0.from.near).map(Lib::get) }
    fn origin(&self, gives: Option<&Ty>) -> Origin {
        let kind = if let Some(Ty::Kind(lib, id, _)) = gives { Lib::get(*lib).kind(id) } else { None };
        Origin { near: self.0.from.kind.as_ref().map(|k| k.lib).or_else(|| self.0.real.get().and_then(|k| k.as_ref().map(|k| k.lib))).or(self.0.from.near), kind, ..self.0.from.clone() }
    }

    fn look_up(&self, name: &str) -> Result<Found, String> {
        if let Some(m) = self.0.from.kind.as_ref().and_then(|k| k.member(name)) { return Ok(Found::Member(m.clone())); }
        if let Some(m) = self.real().and_then(|k| k.member(name).cloned()) { return Ok(Found::Member(m)); }
        match number_of(self.object()?, &[name]) {
            Ok(n) => Ok(n.first().map_or(Found::Nothing, |n| Found::Number(*n))),
            Err(e) if e.is(DISP_E_UNKNOWNNAME) || e.is(DISP_E_MEMBERNOTFOUND) || e.is(TYPE_E_ELEMENTNOTFOUND) || e.is(E_INVALIDARG) || e.is(E_NOTIMPL) || e.is(DISP_E_UNKNOWNINTERFACE) => Ok(Found::Nothing),
            Err(e) => Err(self.said(name, None, e)),
        }
    }

    fn kind_name(&self) -> String { match &self.0.what { What::Choice(e) => e.name.to_string(), What::Object(_) => self.kind().map_or_else(|| "It".into(), |k| k.name.to_string()) } }
    /// "Workbook "Budget.xlsx"", "Range $A$1:$C$9".
    pub fn name(&self) -> String {
        let kind = self.kind_name();
        let Some(k) = self.kind() else { return if kind == "It" { "an object".into() } else { kind } };
        for n in ["Name", "Address"] {
            let Some(m) = k.member(n).filter(|m| m.gets && m.params.iter().all(|p| p.optional) && matches!(m.gives, Some(Ty::Text | Ty::Any))) else { continue };
            let said = busy::once(|| self.object().ok().and_then(|d| invoke(d, m.id, GET, vec![], &[]).ok()).and_then(|v| com::from(&v, &Origin::default()).ok()));
            if let Some(Any::Text(t)) = said { return if n == "Name" { format!("{kind} \"{}\"", text::one_line(&t, 80)) } else { format!("{kind} {}", text::one_line(&t, 60)) }; }
        }
        kind
    }

    /// Why it did not work, in one line: the program's own words, and how the member is used.
    fn said(&self, name: &str, m: Option<&Member>, no: No) -> String {
        if no.is(E_ABORT) && no.words == busy::STOPPED { return no.words; }
        let kind = self.kind_name();
        if is_gone(no.code) { return format!("{kind}.{name}: {GONE}"); }
        let words = if no.words.is_empty() { format!("the program says no, and does not say why ({:#010X})", no.code.0) } else { no.words.trim_end_matches('.').to_string() };
        let arg = no.arg.map(|i| match m.and_then(|m| m.params.get(i)) { Some(p) if !p.name.is_empty() => format!(" (it is about {})", p.name), _ => format!(" (it is about argument {})", i + 1) }).unwrap_or_default();
        let how = m.filter(|m| !m.params.is_empty() && !busy::is_busy(no.code) && !no.is(RPC_E_CALL_CANCELED)).map(|m| format!(" It is used so: {}", m.told(&kind))).unwrap_or_default();
        text::one_line(&format!("{kind}.{name}: {words}{arg}.{how}"), 900)
    }
    fn unknown(&self, name: &str) -> String {
        let kind = self.kind_name();
        let near = self.kind().map(|k| types::nearest(&Lib::get(k.lib), &k, name)).unwrap_or_default();
        text::one_line(&if near.is_empty() { format!("{kind} has no {name}") } else { format!("{kind} has no {name}. Near it: {}", near.join("; ")) }, 900)
    }

    /// A text given where a choice is wanted is the choice of that name: "xlUp", or only "up" when just one ends so.
    fn chosen(&self, v: Any, ty: Option<&Ty>) -> Result<Any, String> {
        let (Any::Text(t), Some(Ty::Enum(lib, name))) = (&v, ty) else { return Ok(v) };
        let Some(e) = Lib::get(*lib).choice(name) else { return Ok(v) };
        choose(&e, t).map(Any::Num).ok_or_else(|| format!("{t} is not a {}: {}", e.name, listed(&e)))
    }

    /// A property, or a method without arguments when it is one. Errors carry the program's own words, and the nearest name when there is none.
    /// A name with no letters is a place in it (`[1]`), a constant of its library is its number, and a list gives the one that is called so.
    pub fn get(&self, name: &str) -> Result<Any, String> {
        let name = name.trim();
        if let What::Choice(e) = &self.0.what { return choose(e, name).map(Any::Num).ok_or_else(|| format!("{} has no {name}: {}", e.name, listed(e))); }
        if name.is_empty() { return self.value(); }
        if let Ok(n) = name.parse::<i32>() { return self.item(vec![Any::Num(n as f64)]); }
        match self.look_up(name)? {
            Found::Member(m) => {
                if let Some(p) = m.params.iter().find(|p| !p.optional) { return Err(format!("{}.{name} needs {}: {}", self.kind_name(), if p.name.is_empty() { "arguments" } else { &p.name }, m.told(&self.kind_name()))); }
                let _safe = if self.lets_loose(name) { self.guarded([], true)? } else { None };
                self.ask(&m.name, Some(&m), m.id, if m.gets { GET } else { BOTH }, vec![], &[])
            }
            Found::Number(n) => { let _safe = if self.lets_loose(name) { self.guarded([], true)? } else { None }; self.ask(name, None, n, BOTH, vec![], &[]) }
            Found::Nothing => {
                if let Some(lib) = self.lib() {
                    if let Some((_, n)) = lib.constant(name) { return Ok(Any::Num(n)); }
                    if let Some(e) = lib.choice(name) { return Ok(Any::Thing(Thing(Rc::new(Inner { what: What::Choice(e), real: OnceCell::new(), from: self.0.from.clone() })))); }
                }
                if self.kind().is_some_and(|k| k.is_list()) && let Ok(v) = self.item(vec![Any::Text(name.into())]) { return Ok(v); }
                Err(self.unknown(name))
            }
        }
    }

    /// What it stands for when it is used as a value: the content of a cell.
    pub fn value(&self) -> Result<Any, String> { let m = self.kind().and_then(|k| k.by_id(VALUE).cloned()); self.ask("value", m.as_deref(), VALUE, BOTH, vec![], &[]) }

    /// The one with this number or name, from 1.
    fn item(&self, args: Vec<Any>) -> Result<Any, String> {
        let k = self.kind();
        // Some lists make what is asked for when they do not have it: those can be asked first.
        if let (Some(e), [one]) = (k.as_ref().and_then(|k| k.member("Exists")).filter(|m| m.params.len() == 1), &args[..]) && let Ok(Any::Bool(false)) = self.ask("Exists", Some(e), e.id, BOTH, given(&args), &[]) { return Err(format!("{} has no {one:?}", self.kind_name())); }
        let m = k.as_ref().and_then(|k| k.item().cloned());
        let first = args.first().and_then(|a| if let Any::Num(n) = a { Some(*n) } else { None });
        let given: Vec<VARIANT> = args.iter().map(com::to).collect();
        let (id, how) = m.as_ref().map_or((VALUE, BOTH), |m| (m.id, if m.gets && !m.does { GET } else { BOTH }));
        let r = self.ask("Item", m.as_deref(), id, how, given, &[]);
        if first == Some(0.0) { return r.map_err(|e| format!("{} It counts from 1.", e.trim_end())); }
        r
    }

    fn ask(&self, name: &str, m: Option<&Member>, id: i32, how: DISPATCH_FLAGS, args: Vec<VARIANT>, named: &[i32]) -> Result<Any, String> {
        let d = self.object()?;
        let v = invoke(d, id, how, args, named).map_err(|e| self.said(name, m, e))?;
        com::from(&v, &self.origin(m.and_then(|m| m.gives.as_ref()))).map_err(|e| self.said(name, m, e))
    }

    pub fn set(&self, name: &str, value: Any) -> Result<(), String> {
        let name = name.trim();
        let place = name.parse::<i32>().ok().map(|n| Any::Num(n as f64));
        let found = if place.is_some() { Found::Nothing } else { self.look_up(name)? };
        let d = self.object()?;
        let put = |id: i32, m: Option<&Member>, mut args: Vec<VARIANT>, value: &Any| -> Is<()> {
            args.push(com::to(value));
            let object = matches!(value, Any::Thing(_));
            // An object is set by reference where that is how it is done, and by its value where it is not.
            let how = if m.is_some_and(|m| m.refs && (object || !m.puts)) || m.is_none() && object { [DISPATCH_PROPERTYPUTREF, DISPATCH_PROPERTYPUT] } else { [DISPATCH_PROPERTYPUT, DISPATCH_PROPERTYPUTREF] };
            let r = invoke(d, id, how[0], args.clone(), &[DISPID_PROPERTYPUT]);
            match r { Err(e) if e.is(DISP_E_MEMBERNOTFOUND) && object => invoke(d, id, how[1], args, &[DISPID_PROPERTYPUT]), r => r }.map(|_| ())
        };
        match found {
            Found::Member(m) => {
                if !m.puts && !m.refs { return Err(format!("{}.{} cannot be set: {}", self.kind_name(), m.name, m.told(&self.kind_name()))); }
                let value = self.chosen(value, m.gives.as_ref())?;
                let _safe = if is_file(&m.name) { self.guarded([(&value, true)], false)? } else { None };
                if let Any::Table(rows) = &value && let Some(all) = self.as_large_as(rows)? { return all.set(name, value); }
                match put(m.id, Some(&m), vec![], &value) {
                    Err(e) => match self.meant(&[&value]).pop().flatten() { Some(v) if put(m.id, Some(&m), vec![], &v).is_ok() => Ok(()), _ => Err(self.said(&m.name, Some(&m), e)) },
                    Ok(()) => Ok(()),
                }
            }
            Found::Number(n) => put(n, None, vec![], &value).map_err(|e| self.said(name, None, e)),
            Found::Nothing => {
                let item = self.kind().filter(|k| k.is_list() || place.is_some()).and_then(|k| k.item().cloned()).filter(|m| m.puts || m.refs);
                match item { Some(m) => put(m.id, Some(&m), vec![com::to(&place.unwrap_or_else(|| Any::Text(name.into())))], &value).map_err(|e| self.said("Item", Some(&m), e)), None => Err(self.unknown(name)) }
            }
        }
    }

    /// A table given to one single cell is meant for as many as it has: without this only its corner would be written, and nobody told.
    fn as_large_as(&self, rows: &[Vec<Any>]) -> Result<Option<Thing>, String> {
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        if rows.len() * wide < 2 || !self.kind().is_some_and(|k| k.member("Resize").is_some_and(|m| m.params.len() == 2) && k.member("Count").is_some()) { return Ok(None); }
        if !matches!(self.get("Count"), Ok(Any::Num(1.0))) { return Ok(None); }
        match self.call("Resize", vec![Any::Num(rows.len() as f64), Any::Num(wide as f64)], vec![])? { Any::Thing(t) => Ok(Some(t)), _ => Ok(None) }
    }

    /// Texts that are the names of numbers in the library, letter for letter: for where the library does not say that a choice is wanted. And
    /// paths written with the other stroke.
    fn meant(&self, all: &[&Any]) -> Vec<Option<Any>> {
        let lib = self.lib();
        let one = |v: &Any| if let Any::Text(t) = v && t.len() > 3 && t.bytes().all(|b| b.is_ascii_alphanumeric()) { lib.as_ref()?.constant(t).filter(|(n, _)| n == t).map(|(_, x)| Any::Num(x)) } else { turned(v) };
        all.iter().map(|v| one(v)).collect()
    }

    /// A method, or a property that takes arguments. `named` are given by name: `{Key1: cell, Header: "xlYes"}`.
    pub fn call(&self, name: &str, args: Vec<Any>, named: Vec<(String, Any)>) -> Result<Any, String> {
        let name = name.trim();
        if name.is_empty() { return if args.is_empty() { self.value() } else { self.item(args) }; }
        if self.raw().is_none() { return Err(format!("{} is a list of numbers with names: {}", self.kind_name(), if let What::Choice(e) = &self.0.what { listed(e) } else { String::new() })); }
        match self.look_up(name)? {
            Found::Nothing => Err(self.unknown(name)),
            Found::Number(n) if named.is_empty() => { let _safe = self.guarded(args.iter().map(|a| (a, is_file(name))), self.lets_loose(name))?; self.ask(name, None, n, BOTH, given(&args), &[]) }
            Found::Number(_) => {
                let names: Vec<&str> = std::iter::once(name).chain(named.iter().map(|n| n.0.as_str())).collect();
                let ids = number_of(self.object()?, &names).map_err(|e| self.said(name, None, e))?;
                let _safe = self.guarded(args.iter().map(|a| (a, is_file(name))).chain(named.iter().map(|n| (&n.1, is_file(&n.0)))), self.lets_loose(name))?;
                let mut all = given(&args);
                all.extend(named.iter().map(|n| com::to(&n.1)));
                let (first, rest) = ids.split_first().ok_or("no such name")?;
                self.ask(name, None, *first, BOTH, all, rest)
            }
            // Workbooks("Budget.xlsx"): the property gives a list, and the arguments are for that.
            Found::Member(m) if m.params.is_empty() && !m.does && !args.is_empty() => match self.ask(&m.name, Some(&m), m.id, GET, vec![], &[])? {
                Any::Thing(t) => t.item(args),
                _ => Err(format!("{}.{} takes no arguments: {}", self.kind_name(), m.name, m.told(&self.kind_name()))),
            },
            Found::Member(m) => {
                let mut all = args;
                for (n, v) in named {
                    let Some(i) = m.params.iter().position(|p| p.name.eq_ignore_ascii_case(&n)) else { return Err(format!("{}.{} has no argument {n}: {}", self.kind_name(), m.name, m.told(&self.kind_name()))) };
                    if all.len() <= i { all.resize(i + 1, Any::Nothing); }
                    if let Some(at) = all.get_mut(i) { if !matches!(at, Any::Nothing) { return Err(format!("{}.{}: {n} is given twice", self.kind_name(), m.name)); } *at = v; }
                }
                while matches!(all.last(), Some(Any::Nothing)) { all.pop(); }
                for (i, v) in all.iter_mut().enumerate() {
                    let p = m.params.get(i);
                    // C:/a/b: a file is called so by us, but not by every program.
                    if let Some(s) = turned(v) && p.is_some_and(|p| is_file(&p.name)) { *v = s; }
                    *v = self.chosen(std::mem::take(v), p.map(|p| &p.ty))?;
                }
                if let Some(p) = m.params.iter().enumerate().find(|(i, p)| !p.optional && all.get(*i).is_none_or(|v| matches!(v, Any::Nothing))).map(|(_, p)| p) { return Err(format!("{}.{} needs {}: {}", self.kind_name(), m.name, if p.name.is_empty() { "more arguments" } else { &p.name }, m.told(&self.kind_name()))); }
                let how = match (m.gets, m.does) { (true, false) => GET, (false, true) => DISPATCH_METHOD, _ => BOTH };
                let _safe = self.guarded(all.iter().enumerate().map(|(i, a)| (a, m.params.get(i).is_some_and(|p| is_file(&p.name)))), self.lets_loose(&m.name))?;
                let r = self.ask(&m.name, Some(&m), m.id, how, given(&all), &[]);
                if r.is_err() && !busy::is_stopped() {
                    let meant = self.meant(&all.iter().collect::<Vec<_>>());
                    if meant.iter().any(Option::is_some) { let again: Vec<Any> = all.into_iter().zip(meant).map(|(v, m)| m.unwrap_or(v)).collect(); if let Ok(v) = self.ask(&m.name, Some(&m), m.id, how, given(&again), &[]) { return Ok(v); } }
                }
                r
            }
        }
    }

    /// Everything in it, in its order.
    pub fn each(&self) -> Result<Vec<Any>, String> {
        const MOST: f64 = 100_000.0;
        if let What::Choice(e) = &self.0.what { return Ok(e.values.iter().map(|v| Any::Num(v.1)).collect()); }
        let k = self.kind();
        let count = k.as_ref().and_then(|k| k.member("CountLarge").or_else(|| k.member("Count")).filter(|m| m.params.is_empty()).cloned()).and_then(|m| self.ask(&m.name, Some(&m), m.id, BOTH, vec![], &[]).ok()).and_then(|v| if let Any::Num(n) = v { Some(n) } else { None });
        if count.is_some_and(|n| n > MOST) { return Err(format!("{} has {} things in it: too many to go through one by one. Take the values as a table in one go.", self.name(), count.unwrap_or(0.0))); }
        let origin = self.origin(k.as_ref().and_then(|k| k.item()).and_then(|m| m.gives.as_ref()));
        let mut out = Vec::new();
        let d = self.object()?;
        match invoke(d, DISPID_NEWENUM, BOTH, vec![], &[]) {
            Ok(v) => {
                let list = patient(|| windows::core::IUnknown::try_from(&v).or_else(|_| IDispatch::try_from(&v)?.cast()).and_then(|u| u.cast::<IEnumVARIANT>())).map_err(|e| self.said("each", None, e))?;
                loop {
                    let (mut some, mut n) = (vec![VARIANT::default(); 64], 0u32);
                    patient(|| unsafe { list.Next(&mut some, &mut n) }.ok()).map_err(|e| self.said("each", None, e))?;
                    for v in some.iter().take(n as usize) { out.push(com::from(v, &origin).map_err(|e| self.said("each", None, e))?); }
                    // Fewer than asked for is not the end, whatever is said about it: Excel gives its cells one at a time, each as if it were the last.
                    if n == 0 { break; }
                    if out.len() as f64 > MOST { return Err(format!("{} does not come to an end: more than {MOST} things in it", self.name())); }
                }
            }
            Err(e) if e.is(E_ABORT) || is_gone(e.code) => return Err(self.said("each", None, e)),
            Err(_) => {
                let Some(n) = count.filter(|_| k.as_ref().is_some_and(|k| k.item().is_some())) else { return Err(format!("{} is not a list", self.name())) };
                for i in 1..=n as i64 { out.push(self.item(vec![Any::Num(i as f64)])?); }
            }
        }
        Ok(out)
    }

    /// Members that fit these words, with their arguments, for a model that does not know the name.
    pub fn find(&self, words: &str, most: usize) -> Vec<String> {
        if let What::Choice(e) = &self.0.what { return e.values.iter().filter(|v| words.trim().is_empty() || v.0.to_lowercase().contains(&words.trim().to_lowercase())).take(most).map(|v| format!("{} = {}", v.0, v.1)).collect(); }
        let k = self.kind();
        let Some(lib) = self.lib() else { return Vec::new() };
        types::find(&lib, k.as_deref(), words, most)
    }

    /// Whether a member only reads, by what its type library says and by its name: for whoever judges it. In doubt it does not.
    pub fn is_read(&self, name: &str) -> bool {
        let name = name.trim();
        if self.raw().is_none() || name.is_empty() || name.parse::<i32>().is_ok() { return true; }
        match self.look_up(name) {
            Ok(Found::Member(m)) => m.only_reads(),
            Ok(Found::Nothing) => self.lib().is_some_and(|l| l.constant(name).is_some() || l.choice(name).is_some()) || self.kind().is_some_and(|k| k.is_list() && k.item().is_some_and(|m| m.only_reads())),
            Ok(Found::Number(_)) | Err(_) => false,
        }
    }

    /// The property of this name, asked for as a property and as nothing else: by the rules of COM no method is run for that. Only where the program does not
    /// tell what its members are, as LibreOffice does not; None when it says no.
    pub fn only_looked_at(&self, name: &str) -> Option<Any> {
        let name = name.trim();
        let Ok(Found::Number(n)) = self.look_up(name) else { return None };
        if self.lets_loose(name) { return None; }
        com::from(&invoke(self.object().ok()?, n, GET, vec![], &[]).ok()?, &self.origin(None)).ok()
    }

    /// The program it is part of.
    pub(crate) fn program(&self) -> Option<Thing> { match self.get("Application") { Ok(Any::Thing(t)) => Some(t), _ => None } }

    /// COM opens files past Protected View, with the macros on. So while anything is called that is given a file or an address, the program's
    /// own setting for that stands at "ask as you always do", and at "no macros" for what came from the internet.
    /// A name without its folder counts as foreign: nobody can see from here which file the program will take for it. So does what stands in Protected
    /// View and is let out of it (`is_loose`): it stands there because nobody trusts it, and is given to us without its name.
    fn guarded<'a>(&self, args: impl IntoIterator<Item = (&'a Any, /* it is the name of a file */ bool)>, is_loose: bool) -> Result<Option<Safe>, String> {
        let (mut want, mut foreign) = if is_loose { (3.0f64, Some("This document")) } else { (0.0, None) };
        for (a, is_name) in args {
            let Any::Text(t) = a else { continue };
            let t = t.trim();
            if is_path(t) { if is_from_internet(Path::new(t)) { foreign = Some(t); } want = want.max(if foreign.is_some() { 3.0 } else { 2.0 }); } else if is_address(t) || is_name && !t.is_empty() { want = 3.0; }
        }
        if want == 0.0 { return Ok(None); }
        let app = self.program();
        match app.as_ref().map(|a| (a, a.get("AutomationSecurity"))) {
            Some((app, Ok(Any::Num(was)))) => {
                if was >= want { return Ok(None); }
                app.set("AutomationSecurity", Any::Num(want)).map_err(|e| format!("Not opened, since its macros could not be switched off first: {e}"))?;
                Ok(Some(Safe(app.clone(), was)))
            }
            _ => match foreign {
                Some(f) => Err(format!("{} came from the internet, and this program cannot be told to leave what it can do switched off. read(path) gives its text; open(path) opens it as the person would.", Path::new(f).file_name().unwrap_or_default().to_string_lossy())),
                None => Ok(None),
            },
        }
    }

    /// Whether this lets a document out of Protected View, to be edited and with what it can do by itself: `ProtectedViewWindow.Edit`.
    fn lets_loose(&self, name: &str) -> bool { name.eq_ignore_ascii_case("Edit") && (self.kind().is_some_and(|k| k.name.trim_start_matches('_') == "ProtectedViewWindow") || self.has("SourcePath")) }

    // For what this crate itself has to know of it: errors come with their number.
    fn known(&self, name: &str) -> Option<Arc<Member>> { self.0.from.kind.as_ref().and_then(|k| k.member(name).cloned()).or_else(|| self.real().and_then(|k| k.member(name).cloned())) }
    pub(crate) fn has(&self, name: &str) -> bool { matches!(self.look_up(name), Ok(Found::Member(_) | Found::Number(_))) }
    /// Whether its library says that a method takes an argument of this name.
    pub(crate) fn takes(&self, name: &str, arg: &str) -> bool { self.known(name).is_some_and(|m| m.params.iter().any(|p| p.name.eq_ignore_ascii_case(arg))) }
    pub(crate) fn ask_for(&self, name: &str) -> Is<Any> {
        let d = self.object().map_err(|e| No::new(E_UNEXPECTED, e))?;
        let m = self.known(name);
        let id = match &m { Some(m) => m.id, None => number_of(d, &[name])?.first().copied().ok_or_else(|| No::new(DISP_E_UNKNOWNNAME, name))? };
        com::from(&invoke(d, id, if m.as_ref().is_some_and(|m| m.gets) { GET } else { BOTH }, vec![], &[])?, &self.origin(m.as_ref().and_then(|m| m.gives.as_ref())))
    }
    /// The very same object.
    pub(crate) fn is(&self, o: &Thing) -> bool {
        let id = |t: &Thing| t.raw().and_then(|d| patient(|| d.cast::<windows::core::IUnknown>()).ok());
        matches!((id(self), id(o)), (Some(a), Some(b)) if a.as_raw() == b.as_raw())
    }

    pub(crate) fn pid(&self) -> u32 { self.0.from.pid }
}

/// The program's setting for macros, put back as it was.
struct Safe(Thing, f64);
impl Drop for Safe { fn drop(&mut self) { let _ = self.0.set("AutomationSecurity", Any::Num(self.1)); } }

fn given(args: &[Any]) -> Vec<VARIANT> { args.iter().map(|a| if matches!(a, Any::Nothing) { left_out() } else { com::to(a) }).collect() }

pub fn is_gone(c: HRESULT) -> bool { [RPC_E_DISCONNECTED, RPC_E_SERVER_DIED, RPC_E_SERVER_DIED_DNE, RPC_E_CONNECTION_TERMINATED, CO_E_OBJNOTCONNECTED, HRESULT::from_components(1, 7, 1722), HRESULT::from_components(1, 7, 1726), HRESULT::from_components(1, 7, 1727)].contains(&c) }

fn listed(e: &types::Enum) -> String { let n = e.values.len(); format!("{}{}", e.values.iter().take(24).map(|v| v.0.as_str()).collect::<Vec<_>>().join(", "), if n > 24 { format!(" … ({n} of them)") } else { String::new() }) }

fn choose(e: &types::Enum, t: &str) -> Option<f64> {
    if let Some(v) = e.values.iter().find(|v| v.0.eq_ignore_ascii_case(t)) { return Some(v.1); }
    if let Ok(n) = t.parse::<f64>() { return e.values.iter().find(|v| v.1 == n).map(|v| v.1); }
    let want = types::words_in(t).concat();
    if want.is_empty() { return None; }
    let rest = |n: &str, from: usize| types::words_in(n).get(from..).unwrap_or_default().concat();
    let whole: Vec<f64> = e.values.iter().filter(|v| rest(&v.0, 1) == want).map(|v| v.1).collect();
    if let [one] = whole[..] { return Some(one); }
    let end: Vec<f64> = e.values.iter().filter(|v| { let n = types::words_in(&v.0).len(); (2..n).any(|i| rest(&v.0, i) == want) }).map(|v| v.1).collect();
    if let [one] = end[..] { Some(one) } else { None }
}

pub fn is_address(t: &str) -> bool { t.split_once("://").is_some_and(|(s, _)| (2..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())) && !t.starts_with("file:///") }
pub fn is_path(t: &str) -> bool { let b = t.as_bytes(); t.len() < 2000 && !t.contains('\n') && (b.len() > 3 && b[1] == b':' && matches!(b[2], b'\\' | b'/') || t.starts_with("\\\\") || t.starts_with("file:///")) }
/// Whether something called so names a file: `Filename`, `OpenText`, `AttachedTemplate`.
fn is_file(name: &str) -> bool { let n = name.to_lowercase(); ["file", "path", "open", "template"].iter().any(|w| n.contains(w)) }
/// `C:/a/b.txt` as `C:\a\b.txt`.
fn turned(v: &Any) -> Option<Any> { if let Any::Text(t) = v && t.as_bytes().get(1) == Some(&b':') && t.contains('/') && is_path(t) { Some(Any::Text(t.replace('/', "\\"))) } else { None } }
/// Whether Windows has marked it as come from outside: the browser, a mail program and an unpacker all do. One whose disk does not answer counts so too.
pub fn is_from_internet(p: &Path) -> bool {
    let mut mark = p.as_os_str().to_owned();
    if let Some(rest) = p.to_str().and_then(|t| t.strip_prefix("file:///")) { mark = rest.into(); }
    mark.push(":Zone.Identifier");
    let look = move || std::fs::read(mark).is_ok_and(|b| wf_base::files::text_of(&b).lines().filter_map(|l| l.trim().strip_prefix("ZoneId=")).any(|z| z.trim().parse::<u32>().is_ok_and(|z| z >= 3)));
    crate::files::apart(&busy::stop().unwrap_or_default(), move |_| Ok(look())).unwrap_or(true)
}

impl Member {
    /// By the library: a property that is asked for reads. A method does, unless its name says that it only looks and it gives something back.
    pub fn only_reads(&self) -> bool {
        const LOOKS: &[&str] = &["get", "is", "has", "can", "count", "find", "item", "items", "exists", "exist", "contains", "read", "lookup", "query", "enum", "list", "intersect", "union", "compare", "index", "keys", "to", "next", "previous", "range", "offset", "ancestor", "test"];
        const DOES: &[&str] = &["set", "open", "save", "delete", "remove", "add", "create", "insert", "replace", "clear", "run", "execute", "exec", "send", "print", "write", "close", "quit", "move", "copy", "cut", "paste", "select", "activate", "show", "start", "stop", "kill", "terminate", "install", "import", "export", "update", "refresh", "make", "new", "dialog", "download", "upload", "lock", "unlock", "undo", "redo", "invoke", "shell", "command", "macro", "reset", "change", "put", "apply", "goto", "input"];
        let words = types::words_in(&self.name);
        let first = words.first().map_or("", String::as_str);
        if self.gets && !self.does { return !(words.len() == 1 && DOES.contains(&first)); }
        !matches!(self.gives, None | Some(Ty::Nothing)) && (LOOKS.contains(&first) || words.last().is_some_and(|w| w == "exists")) && !words.iter().any(|w| DOES.contains(&w.as_str()))
    }
}

/// Wakes COM for whoever asks for a thing first.
pub fn class_of(program: &str) -> Result<(windows::core::GUID, String), String> { ready(); start::class(program) }
