use crate::ast::*;
use crate::live::Live;
use crate::methods;
use crate::regex::Regex;
use crate::table::Table;
use crate::value::{Closure, Row, Val, write_text};
use std::cell::{Cell, OnceCell, RefCell};
use std::cmp::Ordering;
use std::rc::{Rc, Weak};

/// The stack a thread that runs scripts needs: enough for six thousand plain calls inside of each other, or half of that through blocks, and not so much that coming back out of a
/// full one takes longer than a stop may wait. Windows takes only what is used of it.
pub const STACK: usize = 16 << 20;

/// Why something did not go on. Small, because every step of a script gives one or a value.
#[derive(Clone)]
#[allow(clippy::box_collection)]
pub enum Fault {
    /// An error the script can catch.
    Thrown(Box<Thrown>),
    /// The script is over, and cannot catch it: the person stopped it, a question was answered with no, it took too long.
    Stop(Box<String>),
    /// ?. met nothing.
    Short,
}
/// What was thrown, and the line it came from (0 when nobody has said it yet).
#[derive(Clone)]
pub struct Thrown { pub value: Val, pub line: Line }
impl Fault {
    pub fn thrown(value: Val, line: Line) -> Fault { Fault::Thrown(Box::new(Thrown { value, line })) }
    pub fn error(name: &str, message: impl AsRef<str>) -> Fault { Fault::thrown(error_value(name, message.as_ref()), 0) }
    /// An error of the host's, with the plain name.
    pub fn new(message: impl AsRef<str>) -> Fault { Fault::error("Error", message) }
    pub fn stop(why: impl Into<String>) -> Fault { Fault::Stop(Box::new(why.into())) }
    pub fn why(&self) -> String { match self { Fault::Thrown(t) => t.value.shown(), Fault::Stop(s) => s.to_string(), Fault::Short => "undefined".into() } }
    pub(crate) fn at(self, line: Line) -> Fault { match self { Fault::Thrown(mut t) if t.line == 0 => { t.line = line; Fault::Thrown(t) } f => f } }
}
impl std::fmt::Debug for Fault { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.why()) } }

pub fn error_value(name: &str, message: &str) -> Val { error_of(name, message.into()) }
pub(crate) fn error_of(name: &str, message: Rc<str>) -> Val { let stack = format!("{name}: {}", crate::value::first(&message, 4096)); Val::map(vec![("name", name.into()), ("message", Val::Str(message)), ("stack", stack.into())]) }

/// What a function of the host's was called with.
pub struct Args { pub all: Vec<Val>, pub line: Line }
impl Args {
    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    pub fn get(&self, i: usize) -> Val { self.all.get(i).cloned().unwrap_or_default() }
    pub fn has(&self, i: usize) -> bool { self.all.get(i).is_some_and(|v| !v.is_nothing()) }
    /// A text, or a number written as one.
    pub fn text(&self, i: usize, what: &str) -> Result<Rc<str>, Fault> {
        match self.get(i) { Val::Str(s) => Ok(s), v @ (Val::Num(_) | Val::Bool(_)) => Ok(v.to_string().into()), v => Err(Fault::error("TypeError", format!("{what} should be a text, and is {}", kind_of(&v)))) }
    }
    pub fn number(&self, i: usize, what: &str) -> Result<f64, Fault> {
        let v = self.get(i);
        let n = if v.is_nothing() { f64::NAN } else { v.num() };
        if n.is_nan() { Err(Fault::error("TypeError", format!("{what} should be a number, and is {}", kind_of(&v)))) } else { Ok(n) }
    }
    /// The map of choices that may stand last: `{ within: "Settings" }`.
    pub fn choices(&self) -> Val { match self.all.last() { Some(m @ Val::Map(_)) if !m.is_error() => m.clone(), _ => Val::Undefined } }
}

pub fn kind_of(v: &Val) -> String {
    match v {
        Val::Undefined | Val::Null | Val::Bool(_) => v.to_string(), Val::Num(n) if n.is_nan() => "NaN".into(), Val::Num(_) => format!("the number {v}"), Val::Str(s) => { let mut o = "the text ".to_string(); crate::json::quote(&wf_base::text::cut(s, 40), &mut o); o }
        Val::List(l) => format!("a list of {}", l.borrow().len()), v @ Val::Map(_) if v.is_error() => format!("the error \"{v}\""),
        Val::Map(m) => { let m = m.borrow(); if m.is_empty() { "an empty object".into() } else { format!("an object with {}{}", m.iter().take(8).map(|(k, _)| k.to_string()).collect::<Vec<_>>().join(", "), if m.len() > 8 { " …" } else { "" }) } }
        Val::Set(_) => "a Set".into(), Val::Dict(_) => "a Map".into(), Val::Date(_) => "a Date".into(), Val::Regex(_) => "a pattern".into(), Val::Func(f) if f.func.name.is_empty() => "a function".into(), Val::Func(f) => format!("the function {}", f.func.name), Val::Native(n) if methods::is_space(n) => n.to_string(), Val::Native(n) => format!("the function {n}"), Val::Object(o) => o.name(),
    }
}

/// Long texts are put together at the end, so that nothing is copied twice and a stop is heard in between.
pub(crate) struct Build { pub now: String, long: Vec<Rc<str>>, len: usize }
impl Build {
    pub fn len(&self) -> usize { self.len + self.now.len() }
    pub fn add(&mut self, s: &Rc<str>) { if s.len() < MUCH { self.now += s; } else { self.len += self.now.len() + s.len(); self.long.push(std::mem::take(&mut self.now).into()); self.long.push(s.clone()); } }
    pub fn done(mut self, m: &Machine) -> Is { if self.long.is_empty() { return m.made(self.now); } m.may_be(self.len())?; self.long.push(self.now.into()); m.glued(&self.long.iter().map(|s| &**s).collect::<Vec<_>>()) }
}

/// The world, as far as a script can reach it.
pub trait Host {
    /// What a name of the host's stands for: a function (`Val::Native`), a value, or one of its objects. None when it has no such name.
    fn global(&self, name: &str) -> Option<Val>;
    fn call(&self, name: &str, args: Args, m: &Machine) -> Result<Val, Fault>;
    /// console.log
    fn print(&self, text: String);
    /// Asked often while a script runs. A fault here ends it: this is how it is stopped.
    fn pulse(&self) -> Result<(), Fault> { Ok(()) }
    /// setTimeout and the like: stands still for so many milliseconds.
    fn rest(&self, ms: f64) -> Result<(), Fault>;
    /// Every name it has, for "did you mean".
    fn names(&self) -> Vec<&str> { Vec::new() }
}

/// Statements and calls, calls inside of each other, bytes in one text, things in one list, and bytes of memory above what the process had when the
/// script began. Of a computer that has little left a script gets half of that at the most.
#[derive(Clone, Copy)]
pub struct Limits { pub steps: u64, pub calls: u32, pub text: usize, pub list: usize, pub memory: usize }
impl Default for Limits { fn default() -> Self { Limits { steps: 200_000_000, calls: 10_000, text: 32 << 20, list: 1 << 21, memory: 1 << 30 } } }

/// So many bytes are copied without listening for a stop.
const MUCH: usize = 1 << 20;

/// `fixed` is const, `old` was made by an earlier script.
pub(crate) struct Var { name: Rc<str>, val: Val, fixed: bool, pub old: bool, /** The last thing done with it was += to a text. */ added: bool, grows: Option<Box<Grown>> }
/// A text that += adds to round after round: it is kept with room at its end, and made a value of only when somebody looks at it.
/// `seen` is what it was then, for a += that is not done yet.
struct Grown { text: String, seen: Rc<OnceCell<Rc<str>>> }
impl Var {
    fn new(name: Rc<str>, val: Val, fixed: bool) -> Var { Var { name, val, fixed, old: false, added: false, grows: None } }
    pub(crate) fn val(&mut self) -> &mut Val {
        self.added = false;
        if let Some(g) = self.grows.take() { let s: Rc<str> = g.text.into(); let _ = g.seen.set(s.clone()); self.val = Val::Str(s); }
        &mut self.val
    }
}
#[derive(Default)]
pub struct Scope { pub(crate) vars: RefCell<Vec<Var>>, up: Option<Rc<Scope>>, /** That of a function or of the whole script: where var belongs. */ own: bool }
impl Drop for Scope { fn drop(&mut self) { crate::value::bury(self.vars.get_mut()); } }

fn same(a: &Rc<str>, b: &Rc<str>) -> bool { Rc::ptr_eq(a, b) || a == b }

impl Scope {
    pub(crate) fn new(up: Option<Rc<Scope>>, own: bool) -> Rc<Scope> { Rc::new(Scope { vars: RefCell::default(), up, own }) }
    pub(crate) fn find<T>(&self, n: &Name, f: impl FnOnce(&mut Var) -> T) -> Option<T> {
        let (up, i) = n.at.get();
        if i != u16::MAX {
            let mut s = Some(self);
            for _ in 0..up { s = s.and_then(|s| s.up.as_deref()); }
            if let Some(s) = s && let Some(v) = s.vars.borrow_mut().get_mut(i as usize).filter(|v| same(&v.name, &n.text)) { return Some(f(v)); }
        }
        let (mut s, mut up) = (self, 0u16);
        loop {
            let mut vars = s.vars.borrow_mut();
            if let Some((i, v)) = vars.iter_mut().enumerate().find(|(_, v)| same(&v.name, &n.text)) { n.at.set((up, i.min(u16::MAX as usize) as u16)); return Some(f(v)); }
            drop(vars);
            s = s.up.as_deref()?;
            up = up.saturating_add(1);
        }
    }
    pub(crate) fn has_here(&self, name: &Rc<str>) -> bool { self.vars.borrow().iter().any(|v| same(&v.name, name)) }
    pub(crate) fn declare(&self, name: &Rc<str>, val: Val, fixed: bool) {
        let mut vars = self.vars.borrow_mut();
        let new = Var::new(name.clone(), val, fixed);
        let was = match vars.iter_mut().find(|v| same(&v.name, name)) { Some(v) => Some(std::mem::replace(v, new)), None => { vars.push(new); None } };
        // What was there may hold this scope itself, and is let go of when nothing is borrowed any more.
        drop(vars);
        drop(was);
    }
    /// What stands under a name here or further out.
    pub(crate) fn value(&self, name: &Rc<str>) -> Val { let mut s = Some(self); while let Some(x) = s { if let Some(v) = x.vars.borrow_mut().iter_mut().find(|v| same(&v.name, name)) { return v.val().clone(); } s = x.up.as_deref(); } Val::Undefined }
    /// Lets go of everything in it.
    fn empty(&self) { let vars = std::mem::take(&mut *self.vars.borrow_mut()); drop(vars); }
    /// The one of the function it belongs to, or of the whole script.
    pub(crate) fn own_one(self: &Rc<Scope>) -> &Rc<Scope> { let mut s = self; while !s.own { match &s.up { Some(u) => s = u, None => break } } s }
}

pub(crate) enum Flow { Go, Break(Option<Rc<str>>), Continue(Option<Rc<str>>), Return(Val) }

/// How a script ended.
#[derive(Debug)]
pub struct Ended {
    /// What the last statement came to, and the name it was put under when it was.
    pub value: Val, pub named: Option<Rc<str>>,
    pub failure: Option<Failure>,
    /// How many statements were run to their end, counted at the top of the script.
    pub ran: usize,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub line: Line, pub why: String,
    /// Ended from outside: nothing the script did wrong.
    pub stopped: bool,
    /// The script from the statement on that was not done, also when it stands inside of a block.
    pub left: String,
    /// The loops that statement stands in, the innermost first: the line, and which round it was, from 1. The rounds before it are done.
    pub rounds: Vec<(Line, usize)>,
}

pub struct Machine {
    pub host: Rc<dyn Host>, pub limits: Limits,
    pub(crate) top: Rc<Scope>, pub(crate) seed: Cell<u64>, pub(crate) depth: Cell<u32>,
    steps: Cell<u64>, next_pulse: Cell<u64>, next_look: Cell<u64>, /** How much may be taken, and how much the process may have then. */ memory: Cell<(usize, usize)>,
    /// The script while it is being read, and how deep in calls it was begun.
    pub(crate) live: RefCell<Option<Live>>, pub(crate) base: Cell<u32>,
    /// Where the statement of the script stands that is being done, and the loops that a fault has come through on its way up.
    pub(crate) here: Cell<u32>, pub(crate) rounds: RefCell<Vec<(Line, usize)>>,
    /// Names that were found with the language, the host or an earlier script.
    pub(crate) used: RefCell<Vec<Rc<str>>>,
    /// Errors of async functions that nobody has looked at.
    pub(crate) lost: RefCell<Vec<Rc<methods::Lost>>>,
    patterns: RefCell<Table<Rc<str>>>, this: Rc<str>, arguments: Rc<str>,
    /// Lists and scopes that were let go of and can be used again, and scopes that functions still hold.
    spare: Cell<String>, lists: RefCell<Vec<Vec<Val>>>, scopes: RefCell<Vec<Rc<Scope>>>, held: RefCell<(Vec<Weak<Scope>>, usize)>,
}

type Is<T = Val> = Result<T, Fault>;
pub(crate) fn type_error<T>(m: impl AsRef<str>) -> Is<T> { Err(Fault::error("TypeError", m)) }
pub(crate) type Body<'a> = &'a mut dyn FnMut(&Rc<Scope>) -> Is<Flow>;

/// Where something is put or taken from, worked out once.
enum Spot<'a> { Name(&'a Name), In(Val, Val) }

/// Functions hold the scope they were made in, and that holds them: they are parted here.
impl Drop for Machine { fn drop(&mut self) { self.top.empty(); for s in std::mem::take(&mut self.held.borrow_mut().0) { if let Some(s) = s.upgrade() { s.empty(); } } while crate::value::dig() {} } }

/// The same function many times, for map, sort and the like. One that only works something out from what it is given keeps its scope from
/// one call to the next.
pub(crate) struct Often<'a> { m: &'a Machine, f: &'a Val, line: Line, plain: Option<(&'a Closure, &'a Expr)>, scope: Cell<Option<Rc<Scope>>> }
impl<'a> Often<'a> {
    pub(crate) fn new(m: &'a Machine, f: &'a Val, line: Line) -> Self {
        let plain = if let Val::Func(c) = f && let [Stmt { kind: Kind::Return(Some(e)), .. }] = &c.func.body[..] && !(c.func.this || c.func.args || c.func.is_async || c.func.rest.is_some()) && c.func.params.iter().all(|p| matches!(p, (Pattern::Name(_), None))) { Some((&**c, e)) } else { None };
        Often { m, f, line, plain, scope: Cell::new(None) }
    }
    pub(crate) fn call<const N: usize>(&self, with: [Val; N]) -> Is {
        let (m, Some((c, e))) = (self.m, self.plain) else { return self.m.call_with(self.f, with, self.line) };
        m.tick()?;
        if m.depth.get() >= m.limits.calls || crate::bounds::stack_is_short() { return Err(too_deep()); }
        let scope = self.scope.take().unwrap_or_else(|| m.scope(&c.scope, true));
        {
            let (mut vars, mut with) = (scope.vars.borrow_mut(), with.into_iter());
            if vars.is_empty() { vars.extend(c.func.params.iter().map(|(p, _)| Var::new(if let Pattern::Name(n) = p { n.clone() } else { "".into() }, Val::Undefined, false))); }
            for v in vars.iter_mut() { (v.val, v.added, v.grows) = (with.next().unwrap_or_default(), false, None); }
        }
        m.depth.set(m.depth.get() + 1);
        let r = m.eval(e, &scope);
        m.depth.set(m.depth.get() - 1);
        // A function that was made in it has it for itself.
        if Rc::strong_count(&scope) == 1 { self.scope.set(Some(scope)); } else { m.done_scope(scope); }
        r
    }
}
impl Drop for Often<'_> { fn drop(&mut self) { if let Some(s) = self.scope.take() { self.m.done_scope(s); } } }

impl Machine {
    pub fn new(host: Rc<dyn Host>, limits: Limits) -> Machine {
        Machine {
            host, limits, top: Scope::new(None, true), steps: Cell::new(0), next_pulse: Cell::new(0), next_look: Cell::new(0), depth: Cell::new(0), seed: Cell::new((wf_base::time::now() as u64) << 7 | 1), live: RefCell::default(), base: Cell::new(0), here: Cell::new(0), rounds: RefCell::default(),
            used: RefCell::default(), lost: RefCell::default(), patterns: RefCell::default(), this: "this".into(), arguments: "arguments".into(), memory: Cell::new((0, usize::MAX)), spare: Cell::default(), lists: RefCell::default(), scopes: RefCell::default(), held: RefCell::default(),
        }
    }

    /// A value under a name for every script to come.
    pub fn put_name(&self, name: &str, v: Val) { self.top.declare(&name.into(), v, false); }

    // ---- the limits

    pub(crate) fn begin(&self) { self.steps.set(0); self.next_pulse.set(0); self.next_look.set(1 << 14); self.look_at_memory(); }
    fn look_at_memory(&self) { let own = self.limits.memory.min(crate::bounds::free()); self.memory.set((own, crate::bounds::memory().saturating_add(own))); }
    #[inline]
    pub(crate) fn tick(&self) -> Is<()> { self.work(128) }
    /// So many bytes were gone through.
    #[inline]
    pub(crate) fn work(&self, bytes: usize) -> Is<()> {
        let n = self.steps.get() + (bytes >> 7) as u64;
        self.steps.set(n);
        if n >= self.next_pulse.get() { self.pulse(n) } else { Ok(()) }
    }
    #[cold]
    fn pulse(&self, n: u64) -> Is<()> {
        self.next_pulse.set(n + 128);
        crate::value::dig();
        self.host.pulse()?;
        if n > self.limits.steps { return Err(Fault::stop("the script went on for too long and was ended: is there a loop that never ends?")); }
        if n >= self.next_look.get() {
            self.next_look.set(n + (1 << 14));
            let (own, most) = self.memory.get();
            if crate::bounds::memory() > most {
                // No step takes more than two kilobytes: what is beyond that another part of the program took meanwhile.
                if n.saturating_mul(2048) > own as u64 { return Err(Fault::stop("the script used too much memory and was ended")); }
                self.look_at_memory();
            }
        }
        Ok(())
    }

    /// Whether a text may be so long.
    pub(crate) fn may_be(&self, len: usize) -> Is<()> { if len > self.limits.text { Err(Fault::stop("a text grew too large")) } else { self.work(len) } }
    /// Counting the characters of a text costs something the first time only.
    pub(crate) fn looks_into(&self, s: &Rc<str>) -> Is<()> { if crate::text::is_known(s) { Ok(()) } else { self.work(s.len()) } }
    /// Whether a list may have so many things in it.
    pub(crate) fn room(&self, len: usize) -> Is<()> { if len > self.limits.list { Err(Fault::stop("a list grew too large")) } else { self.work(len * 24) } }
    /// For a list that grows by one after the other: asked at every 4096th of them.
    pub(crate) fn grown(&self, len: usize) -> Is<()> { if len & 0xFFF != 0 { return Ok(()); } if len > self.limits.list { return self.room(len); } self.work(4096 * 24) }
    /// Puts copies behind a list.
    pub(crate) fn extend(&self, to: &mut Vec<Val>, from: &[Val]) -> Is<()> {
        if to.len() + from.len() > self.limits.list { return self.room(to.len() + from.len()); }
        to.reserve(from.len());
        for part in from.chunks(1 << 14) { self.work(part.len() * 24)?; to.extend_from_slice(part); }
        Ok(())
    }
    pub(crate) fn text(&self, s: String) -> Is { self.may_be(s.len())?; if s.len() < MUCH { Ok(s.into()) } else { self.glued(&[&s]) } }
    /// A part of a text.
    pub(crate) fn piece(&self, s: &str) -> Is { if s.len() < MUCH { Ok(s.into()) } else { self.glued(&[s]) } }
    /// Texts behind each other as one. They are copied bit by bit, so that a stop is heard in between.
    #[cold]
    fn glued(&self, parts: &[&str]) -> Is {
        let mut new = Rc::<[u8]>::new_uninit_slice(parts.iter().map(|p| p.len()).sum());
        let Some(mut room) = Rc::get_mut(&mut new) else { return Err(Fault::stop("a text is held twice")) };
        for part in parts.iter().flat_map(|p| p.as_bytes().chunks(MUCH)) {
            self.work(part.len())?;
            let (to, rest) = room.split_at_mut(part.len());
            to.write_copy_of_slice(part);
            room = rest;
        }
        // SAFETY: the parts fill it to the last byte, and texts behind each other are a text. An `Rc` of bytes and one of a text lie alike.
        Ok(Val::Str(unsafe { Rc::from_raw(Rc::into_raw(new.assume_init()) as *const str) }))
    }
    /// What a value is in a text.
    pub(crate) fn text_of(&self, v: &Val) -> Is<Rc<str>> { if let Val::Str(s) = v { return Ok(s.clone()); } let mut o = String::new(); self.write_text(v, &mut o)?; Ok(o.into()) }
    pub(crate) fn write_text(&self, v: &Val, out: &mut String) -> Is<()> {
        if let Val::Map(m) = v { let f = m.borrow().by("toString").cloned(); if let Some(f @ Val::Func(_)) = f { let r = self.call_on(&f, Some(v), Vec::new(), 0)?; return if matches!(r, Val::Map(_)) { type_error("Cannot convert object to primitive value") } else { self.write_text(&r, out) }; } }
        write_text(v, out, 0, &mut |len, _| { if len > self.limits.text { return Err(Fault::stop("a text grew too large")); } self.tick() })?;
        self.may_be(out.len())
    }
    /// Whether it counts as true. What an async function failed with is told here, and does not count as anything.
    pub(crate) fn truth(&self, v: Val) -> Is<bool> { if let Val::Object(_) = v { methods::awaited(v)?; return Ok(true); } Ok(v.is_true()) }

    /// A text that is put together of others.
    pub(crate) fn build(&self) -> Build { Build { now: self.spare(), long: Vec::new(), len: 0 } }
    /// An empty text to write in, used before; and the value that came of it.
    fn spare(&self) -> String { self.spare.take() }
    fn made(&self, mut s: String) -> Is { if s.len() >= MUCH { return self.text(s); } self.may_be(s.len())?; let v = Val::from(&*s); if s.capacity() < 1 << 16 { s.clear(); self.spare.replace(s); } Ok(v) }
    pub(crate) fn joined(&self, x: &str, y: &str) -> Is { if x.len() + y.len() > self.limits.text { self.may_be(x.len() + y.len())?; } if x.len() + y.len() >= MUCH { return self.glued(&[x, y]); } let mut s = self.spare(); s.reserve(x.len() + y.len()); s += x; s += y; self.made(s) }

    /// An empty list and an empty scope, used before when there are any.
    fn list(&self) -> Vec<Val> { self.lists.borrow_mut().pop().unwrap_or_else(|| Vec::with_capacity(4)) }
    fn done_list(&self, mut l: Vec<Val>) { l.clear(); if l.capacity() <= 64 { let mut all = self.lists.borrow_mut(); if all.len() < 32 { all.push(l); } } }
    fn scope(&self, up: &Rc<Scope>, own: bool) -> Rc<Scope> {
        let s = self.scopes.borrow_mut().pop();
        if let Some(mut s) = s && let Some(x) = Rc::get_mut(&mut s) { (x.up, x.own) = (Some(up.clone()), own); return s; }
        Scope::new(Some(up.clone()), own)
    }
    fn done_scope(&self, mut s: Rc<Scope>) {
        if let Some(x) = Rc::get_mut(&mut s) {
            let vars = x.vars.get_mut();
            vars.clear();
            if vars.capacity() <= 64 { x.up = None; let mut all = self.scopes.borrow_mut(); if all.len() < 64 { all.push(s); } }
            return;
        }
        // Functions made here that only this scope itself still holds would keep it for ever, and it them.
        let own = s.vars.borrow().iter().filter(|v| matches!(&v.val, Val::Func(f) if Rc::ptr_eq(&f.scope, &s) && Rc::strong_count(f) == 1)).count();
        if own + 1 == Rc::strong_count(&s) { s.empty(); return; }
        let mut held = self.held.borrow_mut();
        if held.0.len() >= held.1 { held.0.retain(|s| s.strong_count() > 0); held.1 = held.0.len() * 2 + 100; }
        held.0.push(Rc::downgrade(&s));
    }

    // ---- statements

    /// Functions can be used before the place they stand in.
    pub(crate) fn hoist(&self, body: &[Stmt], scope: &Rc<Scope>) { for s in body { if let Kind::Func(f) = &s.kind { self.make(f, scope); } } }
    pub(crate) fn make(&self, f: &Rc<Func>, scope: &Rc<Scope>) {
        let v = Val::Func(Rc::new(Closure { func: f.clone(), scope: scope.clone() }));
        // One that stands in a block can be used after it too.
        if !scope.own { scope.own_one().declare(&f.name, v.clone(), false); }
        scope.declare(&f.name, v, false);
    }

    pub(crate) fn block(&self, body: &Block, scope: &Rc<Scope>) -> Is<Flow> {
        if !body.own { return self.all(&body.all, scope); }
        let own = self.scope(scope, false);
        if body.funcs { self.hoist(&body.all, &own); }
        let r = self.all(&body.all, &own);
        self.done_scope(own);
        r
    }
    fn all(&self, body: &[Stmt], scope: &Rc<Scope>) -> Is<Flow> {
        for s in body { match self.exec(s, scope, None)? { Flow::Go => {} f => return Ok(f) } }
        Ok(Flow::Go)
    }

    pub(crate) fn exec(&self, s: &Stmt, scope: &Rc<Scope>, label: Option<&Rc<str>>) -> Is<Flow> {
        self.tick()?;
        self.stands(s.at);
        let r = match &s.kind {
            Kind::Expr(e) => self.alone(e, scope).map(|_| Flow::Go),
            Kind::Return(Some(e)) => self.eval(e, scope).map(Flow::Return),
            Kind::If(c, yes, no) => self.test(c, scope).and_then(|c| match (c, no) { (true, _) => self.exec(yes, scope, None), (_, Some(no)) => self.exec(no, scope, None), _ => Ok(Flow::Go) }),
            Kind::Block(b) => self.block(b, scope),
            _ => self.exec_other(s, scope, label),
        };
        if !self.lost.borrow().is_empty() && r.is_ok() && self.depth.get() == self.base.get() { self.look_for_lost(false)?; }
        r.map_err(|f| f.at(s.line))
    }
    /// Keeps where the script is, for telling what is left of it.
    pub(crate) fn stands(&self, at: u32) { if self.depth.get() == self.base.get() { self.here.set(at); } }
    /// An error of an async function that nobody holds any more is one of the script. At the end of the script every one is that nobody looked at.
    pub(crate) fn look_for_lost(&self, at_end: bool) -> Is<()> {
        let mut found = None;
        self.lost.borrow_mut().retain(|l| { if l.seen.get() { return false; } if found.is_none() && (at_end || Rc::strong_count(l) == 1) { found = Some(l.fault()); return false; } true });
        found.map_or(Ok(()), Err)
    }

    fn exec_other(&self, s: &Stmt, scope: &Rc<Scope>, label: Option<&Rc<str>>) -> Is<Flow> {
        match &s.kind {
            Kind::Decl(d, all) => for (p, v) in all {
                let val = match v { Some(e) => self.eval(e, scope)?, None => Val::Undefined };
                // var without a value does not take away what is there.
                if v.is_none() && *d == Decl::Var && let Pattern::Name(n) = p && scope.own_one().has_here(n) { continue; }
                if let (Some(e), true, false) = (v, val.is_nothing(), matches!(p, Pattern::Name(_))) { self.bind(p, val.clone(), scope, Some(*d)).map_err(|f| self.explained(f, e, &val, scope))?; } else { self.bind(p, val, scope, Some(*d))?; }
            },
            Kind::While(c, body) => return self.while_loop(&mut |sc| self.test(c, sc), scope, label, (s.line, s.at), &mut |sc| self.exec(body, sc, None)),
            Kind::DoWhile(body, c) => { let mut first = true; return self.while_loop(&mut |sc| if std::mem::take(&mut first) { Ok(true) } else { self.test(c, sc) }, scope, label, (s.line, s.at), &mut |sc| self.exec(body, sc, None)); }
            Kind::For(h, body) => return self.for_loop(h, scope, label, (s.line, s.at), &mut |sc| self.exec(body, sc, None)),
            Kind::Return(_) => return Ok(Flow::Return(Val::Undefined)),
            Kind::Break(l) => return Ok(Flow::Break(l.clone())),
            Kind::Continue(l) => return Ok(Flow::Continue(l.clone())),
            Kind::Label(l, body) => return Ok(match self.exec(body, scope, Some(l))? { Flow::Break(Some(x)) if x == *l => Flow::Go, f => f }),
            Kind::Throw(e) => return Err(Fault::thrown(methods::awaited(self.eval(e, scope)?)?, s.line)),
            Kind::Try(t) => {
                let mut r = self.block(&t.body, scope);
                if let (Err(Fault::Thrown(e)), Some((p, body))) = (&r, &t.caught) { let e = (**e).clone(); r = self.caught(p.as_ref(), e, scope, &mut |own| self.block(body, own)); }
                // What ends the script from outside does not wait for finally.
                if let (Some(b), false) = (&t.last, matches!(r, Err(Fault::Stop(_)))) {
                    let at = self.here.get();
                    match self.block(b, scope)? { Flow::Go => {} f => return Ok(f) }
                    self.here.set(at);
                }
                return r;
            }
            Kind::Switch(e, cases) => {
                let v = self.eval(e, scope)?;
                let own = self.scope(scope, false);
                let mut from = None;
                for (i, c) in cases.iter().enumerate() { if let Some(w) = &c.when && self.eval(w, &own)?.same(&v) { from = Some(i); break; } }
                let from = from.or_else(|| cases.iter().position(|c| c.when.is_none())).unwrap_or(cases.len());
                let r = self.cases(cases.get(from..).unwrap_or_default(), &own);
                self.done_scope(own);
                return r;
            }
            Kind::Empty | Kind::Func(_) | Kind::Expr(_) | Kind::If(..) | Kind::Block(_) => {}
        }
        Ok(Flow::Go)
    }
    /// From the case that fits to the end, or to a break.
    pub(crate) fn cases(&self, cases: &[Case], own: &Rc<Scope>) -> Is<Flow> {
        for c in cases { self.hoist(&c.body, own); }
        for c in cases { match self.all(&c.body, own)? { Flow::Go => {} Flow::Break(None) => break, f => return Ok(f) } }
        Ok(Flow::Go)
    }
    /// What catch does with an error.
    pub(crate) fn caught(&self, p: Option<&Pattern>, Thrown { value: v, line }: Thrown, scope: &Rc<Scope>, body: Body) -> Is<Flow> {
        self.rounds.borrow_mut().clear();
        let own = self.scope(scope, false);
        if let (Val::Map(m), true) = (&v, v.is_error()) { m.borrow_mut().set("line".into(), Val::from(line as f64)); }
        if let Some(p) = p { self.bind(p, v, &own, Some(Decl::Let))?; }
        let r = body(&own);
        self.done_scope(own);
        r
    }

    /// One round of a loop: None to go on, or how it is left.
    fn round(&self, n: usize, line: Line, scope: &Rc<Scope>, label: Option<&Rc<str>>, body: Body) -> Is<Option<Flow>> {
        match body(scope) {
            Ok(Flow::Go | Flow::Continue(None)) => Ok(None), Ok(Flow::Break(None)) => Ok(Some(Flow::Go)),
            Ok(Flow::Continue(Some(l))) if Some(&l) == label => Ok(None), Ok(Flow::Break(Some(l))) if Some(&l) == label => Ok(Some(Flow::Go)),
            Ok(f) => Ok(Some(f)),
            Err(f) => { if self.depth.get() == self.base.get() { self.rounds.borrow_mut().push((line, n)); } Err(f) }
        }
    }
    pub(crate) fn while_loop(&self, goes_on: &mut dyn FnMut(&Rc<Scope>) -> Is<bool>, scope: &Rc<Scope>, label: Option<&Rc<str>>, (line, at): (Line, u32), body: Body) -> Is<Flow> {
        let mut n = 0;
        while goes_on(scope)? { n += 1; if let Some(f) = self.round(n, line, scope, label, body)? { return Ok(f); } self.stands(at); self.tick()?; }
        Ok(Flow::Go)
    }
    pub(crate) fn for_loop(&self, h: &Head, scope: &Rc<Scope>, label: Option<&Rc<str>>, (line, at): (Line, u32), body: Body) -> Is<Flow> {
        match h {
            Head::Three(first, c, step, keeps) => {
                let mut own = self.scope(scope, false);
                if let Some(f) = first { self.exec(f, &own, None)?; self.stands(at); }
                let own_each = matches!(first, Some(Stmt { kind: Kind::Decl(Decl::Let, _), .. }));
                let mut n = 0;
                loop {
                    if let Some(c) = c && !self.test(c, &own)? { break; }
                    n += 1;
                    if let Some(f) = self.round(n, line, &own, label, body)? { return Ok(f); }
                    self.stands(at);
                    self.tick()?;
                    // Each round has its own names, so that a function made in it keeps them.
                    if own_each && keeps.get() {
                        let next = self.scope(scope, false);
                        next.vars.borrow_mut().extend(own.vars.borrow_mut().iter_mut().map(|v| Var::new(v.name.clone(), v.val().clone(), v.fixed)));
                        self.done_scope(std::mem::replace(&mut own, next));
                    }
                    if let Some(s) = step { self.alone(s, &own)?; }
                }
                self.done_scope(own);
                Ok(Flow::Go)
            }
            Head::Each(of, d, p, list) => {
                let over = methods::awaited(self.eval(list, scope)?)?;
                let ready = match &over {
                    _ if !of => Some(self.keys(&over)?),
                    // These are followed while they change.
                    Val::List(_) | Val::Set(_) | Val::Dict(_) => None,
                    v => Some(self.things(v).map_err(|f| self.explained(f, list, v, scope))?),
                };
                let busy = if let (None, Val::Set(t) | Val::Dict(t)) = (&ready, &over) { t.borrow().busy.update(|n| n + 1); Some(t) } else { None };
                let r = self.each(d, p, scope, label, (line, at), body, &mut |i| match (&ready, &over) {
                    // A key that was taken away meanwhile is passed over.
                    (Some(all), Val::Map(m)) if !of => all.get(i).map(|k| Some(k.clone()).filter(|k| k.as_str().is_some_and(|k| m.borrow().by(k).is_some()))),
                    (Some(all), _) => all.get(i).cloned().map(Some),
                    (_, Val::List(l)) => l.borrow().get(i).cloned().map(Some),
                    (_, Val::Set(t)) => t.borrow().at_place(i).map(|v| v.map(|(k, _)| k.clone())),
                    (_, Val::Dict(t)) => t.borrow().at_place(i).map(|v| v.map(|(k, v)| Val::list(vec![k.clone(), v.clone()]))),
                    _ => None,
                });
                if let Some(t) = busy { t.borrow().busy.update(|n| n.saturating_sub(1)); }
                r
            }
        }
    }
    /// `next` gives what stands at a place: Some(None) for one that is empty.
    fn each(&self, d: &Option<Decl>, p: &Pattern, scope: &Rc<Scope>, label: Option<&Rc<str>>, (line, at): (Line, u32), body: Body, next: &mut dyn FnMut(usize) -> Option<Option<Val>>) -> Is<Flow> {
        let (mut i, mut n) = (0, 0);
        while let Some(v) = next(i) {
            i += 1;
            let Some(v) = v else { continue };
            n += 1;
            let own = self.scope(scope, false);
            self.bind(p, v, if d.is_some() { &own } else { scope }, *d)?;
            let r = self.round(n, line, &own, label, body);
            self.done_scope(own);
            if let Some(f) = r? { return Ok(f); }
            self.stands(at);
            self.tick()?;
        }
        Ok(Flow::Go)
    }

    // ---- names and patterns

    /// Puts a value into a pattern: with new names when it is a declaration, else into what is there.
    pub(crate) fn bind(&self, p: &Pattern, v: Val, scope: &Rc<Scope>, d: Option<Decl>) -> Is<()> {
        let or = |v: Val, e: &Option<Expr>| match e { Some(e) if matches!(v, Val::Undefined) => self.eval(e, scope), _ => Ok(v) };
        match p {
            Pattern::Name(n) => match d { Some(Decl::Var) => scope.own_one().declare(n, v, false), Some(d) => scope.declare(n, v, d == Decl::Const), None => self.assign_name(&Name::new(n.clone(), 0), v, scope)? },
            Pattern::Place(e) => { let s = self.spot(e, scope)?; self.put(&s, v, scope)?; }
            Pattern::List(all, rest) => {
                let items = self.things(&methods::awaited(v)?)?;
                for (i, p) in all.iter().enumerate() { if let Some((p, e)) = p { self.bind(p, or(items.get(i).cloned().unwrap_or_default(), e)?, scope, d)?; } }
                if let Some(r) = rest { self.bind(r, Val::list(items.into_iter().skip(all.len()).collect()), scope, d)?; }
            }
            Pattern::Map(all, rest) => {
                let mut taken: Vec<Rc<str>> = Vec::new();
                if v.is_nothing() { return type_error(match all.first() { Some((Expr::Str(k), ..)) => format!("Cannot destructure property '{k}' of {v}"), _ => format!("Cannot destructure {v}") }); }
                for (k, p, e) in all {
                    let k = self.eval(k, scope)?;
                    self.bind(p, or(self.get(&v, &k)?, e)?, scope, d)?;
                    if rest.is_some() { taken.push(self.text_of(&k)?); }
                }
                if let Some(r) = rest {
                    let mut left: Table<Rc<str>> = Table::default();
                    for k in self.keys(&v)? { let k = self.text_of(&k)?; if !taken.contains(&k) { left.set(k.clone(), self.get_named(&v, &k)?); } }
                    self.bind(&Pattern::Name(r.clone()), left.into(), scope, d)?;
                }
            }
        }
        Ok(())
    }

    fn assign_name(&self, n: &Name, mut v: Val, scope: &Rc<Scope>) -> Is<()> {
        // What was there goes into v, and is let go of when nothing is borrowed any more.
        match scope.find(n, |x| if x.fixed { false } else { std::mem::swap(x.val(), &mut v); x.old = false; true }) {
            Some(true) => Ok(()),
            Some(false) => type_error(format!("Assignment to constant variable '{}'.", n.text)),
            // A name nobody declared is a new one for the whole script, as it is outside of strict mode.
            None => { self.top.declare(&n.text, v, false); Ok(()) }
        }
    }

    /// What a name stands for. One that is not there may still be written: a function may stand below its use.
    fn name(&self, n: &Name, scope: &Rc<Scope>) -> Is<Option<Val>> {
        if let Some((v, old)) = scope.find(n, |v| (v.val().clone(), v.old)) { if old { self.uses(&n.text); } return Ok(Some(v)); }
        if let Some(v) = methods::name(&n.text).or_else(|| self.host.global(&n.text)) { self.uses(&n.text); return Ok(Some(v)); }
        if n.text == self.this { return Ok(Some(Val::Undefined)); }
        self.await_name(&n.text)
    }
    fn uses(&self, n: &Rc<str>) { let mut all = self.used.borrow_mut(); if all.len() < 1000 && !all.iter().any(|x| Rc::ptr_eq(x, n)) { all.push(n.clone()); } }

    fn unknown(&self, n: &str, scope: &Scope) -> Fault {
        let mut names: Vec<Rc<str>> = Vec::new();
        let mut s = Some(scope);
        while let Some(x) = s { names.extend(x.vars.borrow().iter().map(|v| v.name.clone())); s = x.up.as_deref(); }
        names.extend(self.host.names().into_iter().map(Rc::from));
        names.extend(methods::names().map(Rc::from));
        Fault::error("ReferenceError", format!("{n} is not defined{}", match n {
            "document" | "window" => ": this is no web page".into(), "require" | "module" | "process" => ": nothing can be imported, everything there is stands ready".into(), "True" | "False" => format!(": write {}", n.to_lowercase()), "None" | "nil" => ": write null".into(),
            _ => methods::nearest(n, names.iter().map(|n| &**n)).map_or(String::new(), |x| format!(". Did you mean {x}?")),
        }))
    }

    // ---- expressions

    pub(crate) fn eval(&self, e: &Expr, scope: &Rc<Scope>) -> Is {
        match e {
            Expr::Num(n) => Ok(Val::Num(*n)), Expr::Str(s) => Ok(Val::Str(s.clone())),
            Expr::Name(n) => match self.name(n, scope)? { Some(v) => Ok(v), None => Err(self.unknown(&n.text, scope).at(n.line)) },
            _ if crate::bounds::stack_is_short() => Err(too_deep()),
            Expr::Binary(op, a, b, line, other) => {
                if !other.get() { if let (Some(x), Some(y)) = (self.quick(a, scope), self.quick(b, scope)) && let Some(v) = of_numbers(*op, x, y) { return Ok(v); } other.set(true); }
                self.eval_binary(*op, a, b, scope).map_err(|f| f.at(*line))
            }
            Expr::Member(of, k, maybe, line) => {
                // What stands in an object that has a name is read where it is.
                if let (Expr::Name(n), Expr::Str(k)) = (&**of, &**k) && let Some(Some(v)) = scope.find(n, |v| if let (Val::Map(m), false) = (&v.val, v.old) { m.borrow().get(k).cloned() } else { None }) { return Ok(v); }
                let o = self.eval(of, scope)?;
                if *maybe && o.is_nothing() { return Err(Fault::Short); }
                let r = if let Expr::Str(k) = &**k { self.get_named(&o, k) } else { self.get(&o, &self.eval(k, scope)?) };
                r.map_err(|f| self.explained(f, of, &o, scope).at(*line))
            }
            Expr::Call(f, args, maybe, line) => self.called(f, args, *maybe, scope, *line).map_err(|f| f.at(*line)),
            Expr::Assign(op, to, v, line) => self.assign(*op, to, v, scope).map_err(|f| f.at(*line)),
            Expr::If(c, yes, no) => if self.test(c, scope)? { self.eval(yes, scope) } else { self.eval(no, scope) },
            _ => self.eval_other(e, scope),
        }
    }

    /// What numbers come to, without making values of them. None when something else is among them: nothing was done then that could be
    /// done twice.
    fn quick(&self, e: &Expr, scope: &Rc<Scope>) -> Option<f64> {
        match e {
            Expr::Num(n) => Some(*n),
            Expr::Name(n) => scope.find(n, |v| if let (Val::Num(x), false) = (&v.val, v.old) { Some(*x) } else { None })?,
            Expr::Binary(op, a, b, _, other) if !other.get() && !crate::bounds::stack_is_short() => {
                let n = if let (Some(x), Some(y)) = (self.quick(a, scope), self.quick(b, scope)) { reckon(*op, x, y) } else { None };
                if n.is_none() { other.set(true); }
                n
            }
            Expr::Member(o, k, ..) if let Expr::Name(o) = &**o => {
                let at = if let Expr::Str(_) = **k { None } else { Some(self.quick(k, scope)?) };
                scope.find(o, |v| match (&v.val, &**k, at) {
                    (_, _, _) if v.old => None,
                    (Val::List(l), _, Some(n)) => { let i = n as usize; if let (true, Some(Val::Num(x))) = (i as f64 == n, l.borrow().get(i)) { Some(*x) } else { None } }
                    (Val::List(l), Expr::Str(k), _) if &**k == "length" => Some(l.borrow().len() as f64),
                    (Val::Map(m), Expr::Str(k), _) => if let Some(Val::Num(x)) = m.borrow().get(k) { Some(*x) } else { None },
                    _ => None,
                })?
            }
            _ => None,
        }
    }
    /// Whether something is true.
    pub(crate) fn test(&self, e: &Expr, scope: &Rc<Scope>) -> Is<bool> { self.truth(self.eval(e, scope)?) }

    /// An expression that stands alone: nobody asks for its value.
    fn alone(&self, e: &Expr, scope: &Rc<Scope>) -> Is<()> {
        if let Expr::Assign(op @ (None | Some(Op::Add)), to, e, line) = e && let Target::Expr(Expr::Name(n)) = &**to {
            if op.is_none() { let v = self.eval(e, scope)?; if !matches!(v, Val::Object(_)) { return self.assign_name(n, v, scope).map_err(|f| f.at(*line)); } self.assign_name(n, v.clone(), scope)?; return methods::awaited(v).map(|_| ()); }
            if self.add_to(n, e, scope).map_err(|f| f.at(*line))? { return Ok(()); }
        }
        let v = self.eval(e, scope)?;
        if let Val::Object(_) = v { methods::awaited(v)?; }
        Ok(())
    }
    /// A text under a name, with more at its end. False when no text stands there, and nothing was done.
    fn add_to(&self, n: &Name, e: &Expr, scope: &Rc<Scope>) -> Is<bool> {
        let of = |v: &mut Var| match (&v.grows, &v.val) { _ if v.fixed || v.old => None, (Some(g), _) => Some((Err(g.seen.clone()), g.text.len())), (_, Val::Str(s)) => Some((Ok(s.clone()), s.len())), _ => None };
        let Some((was, len)) = scope.find(n, of).flatten() else { return Ok(false) };
        let x = self.eval(e, scope)?;
        let x = if has_value(&x) { self.text_of(&Val::Num(self.number(&x)?))? } else { self.text_of(&x)? };
        self.work(x.len())?;
        if len + x.len() > self.limits.text { return self.may_be(len + x.len()).map(|_| true); }
        let old = scope.find(n, |v| match (&was, &mut v.grows, &v.val) {
            (Err(a), Some(g), _) if Rc::ptr_eq(a, &g.seen) => if g.text.len() == len { g.text += &x; None } else { Some(g.text[..len].into()) },
            (Ok(s), None, Val::Str(now)) if v.added && Rc::ptr_eq(s, now) => {
                let mut text = String::with_capacity((len + x.len()) * 2);
                text += s;
                text += &x;
                (v.val, v.grows) = (Val::Undefined, Some(Box::new(Grown { text, seen: Rc::default() })));
                None
            }
            (Ok(s), ..) => Some(s.clone()),
            (Err(a), ..) => a.get().and_then(|s| s.get(..len)).map(Rc::from),
        }).flatten();
        if let Some(s) = old { let v = self.joined(&s, &x)?; self.assign_name(n, v, scope)?; scope.find(n, |v| v.added = true); }
        Ok(true)
    }

    fn eval_binary(&self, op: Op, a: &Expr, b: &Expr, scope: &Rc<Scope>) -> Is {
        let x = self.eval(a, scope)?;
        match op { Op::And => return if self.truth(x.clone())? { self.eval(b, scope) } else { Ok(x) }, Op::Or => return if self.truth(x.clone())? { Ok(x) } else { self.eval(b, scope) }, Op::Else => return if x.is_nothing() { self.eval(b, scope) } else { Ok(x) }, _ => {} }
        let y = self.eval(b, scope)?;
        self.binary(op, &x, &y)
    }

    fn eval_other(&self, e: &Expr, scope: &Rc<Scope>) -> Is {
        Ok(match e {
            Expr::Undefined => Val::Undefined, Expr::Null => Val::Null, Expr::Bool(b) => Val::Bool(*b),
            Expr::Template(texts, all) => {
                let mut out = self.build();
                for (i, t) in texts.iter().enumerate() {
                    out.now += t;
                    let Some(e) = all.get(i) else { break };
                    match self.eval(e, scope)? { Val::Str(s) => out.add(&s), v => self.write_text(&v, &mut out.now)? }
                    self.may_be(out.len())?;
                }
                out.done(self)?
            }
            Expr::Tagged(f, texts, all, line) => {
                let (on, f) = if let Expr::Member(o, k, ..) = &**f && let Expr::Str(k) = &**k { (Some(self.eval(o, scope)?), Val::Str(k.clone())) } else { (None, self.eval(f, scope)?) };
                let list = |t: &[Rc<str>]| -> Vec<Val> { t.iter().cloned().map(Val::Str).collect() };
                let mut row = Row::from(list(&texts.0));
                row.more().named.set("raw".into(), Val::list(list(&texts.1)));
                let mut args = vec![Val::List(Rc::new(RefCell::new(row)))];
                for e in all { args.push(self.eval(e, scope)?); }
                if let (Some(on), Val::Str(k)) = (on, &f) { self.method(&on, k, args, *line) } else { self.call(&f, args, *line) }.map_err(|f| f.at(*line))?
            }
            Expr::Regex(p) => { let r = match p.made.get() { Some(r) => r, None => { let r = Regex::new(&p.source, &p.flags).map_err(|e| Fault::error("SyntaxError", e))?; p.made.get_or_init(|| Rc::new(r)) } }; Val::Regex(Rc::new(r.again())) }
            Expr::List(items) => { let mut all = Row::default(); all.reserve_exact(items.len()); self.spread_to(items, scope, &mut all)?; all.into() }
            Expr::Map(props) => {
                self.work(props.len() << 7)?;
                let mut m = Table::with_room(props.len());
                for p in props {
                    match p {
                        Prop::Pair(Expr::Str(k), v) => { let v = self.eval(v, scope)?; m.set(k.clone(), v); }
                        Prop::Pair(k, v) => { let k = self.eval(k, scope)?; let k = self.text_of(&k)?; m.set(k, self.eval(v, scope)?); }
                        Prop::Spread(e) => {
                            let v = methods::awaited(self.eval(e, scope)?)?;
                            match &v {
                                Val::Map(x) => { let x = x.borrow(); self.room(x.len())?; let error = v.is_error(); for (k, v) in x.iter() { self.tick()?; if !error || !crate::json::is_of_error(k) { m.set(k.clone(), v.clone()); } } }
                                Val::List(_) | Val::Str(_) => for (i, v) in self.things(&v)?.into_iter().enumerate() { self.tick()?; m.set(i.to_string().into(), v); },
                                _ => {}
                            }
                        }
                    }
                }
                m.into()
            }
            Expr::Func(f) => {
                let own = if f.knows_itself { Scope::new(Some(scope.clone()), false) } else { scope.clone() };
                let v = Val::Func(Rc::new(Closure { func: f.clone(), scope: own.clone() }));
                if f.knows_itself { own.declare(&f.name, v.clone(), false); self.held.borrow_mut().0.push(Rc::downgrade(&own)); }
                v
            }
            Expr::Unary(op, of, line) => match op {
                Un::TypeOf => { if let Expr::Name(n) = &**of { return Ok(self.name(n, scope)?.map_or("undefined", |v| v.type_of()).into()); } self.eval(of, scope)?.type_of().into() }
                Un::Delete => return self.delete(of, scope).map_err(|f| f.at(*line)),
                Un::Await => return methods::awaited(self.eval(of, scope)?),
                Un::Void => { self.eval(of, scope)?; Val::Undefined }
                Un::Not => Val::Bool(!self.test(of, scope)?),
                Un::Neg => Val::Num(-self.number(&self.eval(of, scope)?)?), Un::Plus => Val::Num(self.number(&self.eval(of, scope)?)?), Un::BitNot => Val::Num(!int(self.number(&self.eval(of, scope)?)?) as f64),
            },
            Expr::Count(step, old, to, line) => {
                let quick = if let Expr::Name(n) = &**to { scope.find(n, |v| match &mut v.val { Val::Num(x) if !v.fixed && !v.old => { let was = *x; *x += step; Some(was) } _ => None }).flatten() } else { None };
                let count = || -> Is<f64> { let s = self.spot(to, scope)?; let was = self.number(&self.take(&s, scope)?)?; self.put(&s, Val::Num(was + step), scope)?; Ok(was) };
                let was = match quick { Some(n) => n, None => count().map_err(|f| f.at(*line))? };
                Val::Num(if *old { was } else { was + step })
            }
            Expr::Chain(e) => match self.eval(e, scope) { Err(Fault::Short) => Val::Undefined, r => r? },
            Expr::New(of, args, line) => {
                let what = self.eval(of, scope)?;
                let args = self.spread(args, scope, Vec::with_capacity(args.len()))?;
                match &what {
                    Val::Native(n) => methods::make(self, n, Args { all: args, line: *line }),
                    Val::Func(f) if !f.func.arrow => { let this = Val::map(vec![]); self.call_on(&what, Some(&this), args, *line).map(|r| if r.type_of() == "object" && !r.is_nothing() { r } else { this }) }
                    _ => type_error(format!("{} cannot be made with new", kind_of(&what))),
                }.map_err(|f| f.at(*line))?
            }
            Expr::Seq(all) => { let mut last = Val::Undefined; for e in all { last = self.eval(e, scope)?; } last }
            Expr::Num(_) | Expr::Str(_) | Expr::Name(_) | Expr::Binary(..) | Expr::Member(..) | Expr::Call(..) | Expr::Assign(..) | Expr::If(..) => Val::Undefined,
        })
    }

    fn delete(&self, of: &Expr, scope: &Rc<Scope>) -> Is {
        let of = if let Expr::Chain(e) = of { e } else { of };
        let Expr::Member(o, k, maybe, _) = of else { return Ok(true.into()) };
        let o = match self.eval(o, scope) { Err(Fault::Short) => return Ok(true.into()), r => r? };
        if *maybe && o.is_nothing() { return Ok(true.into()); }
        let k = self.eval(k, scope)?;
        match &o {
            Val::List(l) if l.borrow().is_frozen() => return Ok(false.into()),
            Val::Map(m) if m.borrow().frozen => return Ok(false.into()),
            Val::Map(m) => { m.borrow_mut().remove(&self.text_of(&k)?); }
            Val::List(l) => { let k = self.text_of(&k)?; let mut l = l.borrow_mut(); match crate::table::whole(&k) { Some(i) => if let Some(x) = l.get_mut(i as usize) { *x = Val::Undefined; }, None => if let Some(m) = &mut l.more { m.named.remove(&k); } } }
            Val::Undefined | Val::Null => return type_error(format!("Cannot convert {o} to object")),
            _ => return type_error(format!("nothing can be deleted from {}", kind_of(&o))),
        }
        Ok(true.into())
    }

    fn spot<'a>(&self, e: &'a Expr, scope: &Rc<Scope>) -> Is<Spot<'a>> {
        match e { Expr::Name(n) => Ok(Spot::Name(n)), Expr::Member(o, k, ..) => { let o = self.eval(o, scope)?; Ok(Spot::In(o, self.eval(k, scope)?)) } _ => type_error("nothing can be put in there") }
    }
    fn take(&self, s: &Spot, scope: &Rc<Scope>) -> Is { match s { Spot::Name(n) => match self.name(n, scope)? { Some(v) => Ok(v), None => Err(self.unknown(&n.text, scope).at(n.line)) }, Spot::In(o, k) => self.get(o, k) } }
    fn put(&self, s: &Spot, v: Val, scope: &Rc<Scope>) -> Is<()> { match s { Spot::Name(n) => self.assign_name(n, v, scope), Spot::In(o, k) => self.set(o, k, v) } }

    fn assign(&self, op: Option<Op>, to: &Target, v: &Expr, scope: &Rc<Scope>) -> Is {
        let t = match to { Target::Pattern(p) => { let v = self.eval(v, scope)?; self.bind(p, v.clone(), scope, None)?; return Ok(v); } Target::Expr(t) => t };
        let s = self.spot(t, scope)?;
        let v = match op {
            None => self.eval(v, scope)?,
            Some(op) => {
                let was = self.take(&s, scope)?;
                match op { Op::And => { if !self.truth(was.clone())? { return Ok(was); } self.eval(v, scope)? } Op::Or => { if self.truth(was.clone())? { return Ok(was); } self.eval(v, scope)? } Op::Else => { if !was.is_nothing() { return Ok(was); } self.eval(v, scope)? } op => { let v = self.eval(v, scope)?; self.binary(op, &was, &v)? } }
            }
        };
        self.put(&s, v.clone(), scope).map_err(|f| if let (Expr::Member(of, ..), Spot::In(o, _)) = (t, &s) { self.explained(f, of, o, scope) } else { f })?;
        Ok(v)
    }

    fn called(&self, f: &Expr, args: &[Item], maybe: bool, scope: &Rc<Scope>, line: Line) -> Is {
        let Expr::Member(of, k, maybe_member, _) = f else {
            let of = f;
            let f = self.eval(f, scope)?;
            if maybe && f.is_nothing() { return Err(Fault::Short); }
            if let (false, Expr::Name(n)) = (f.can_be_called(), of) { return type_error(format!("{} is not a function: it is {}", n.text, kind_of(&f))); }
            if let Val::Func(c) = &f { let mut args = self.spread(args, scope, self.list())?; let r = self.run_function(c, None, &mut args); self.done_list(args); return r; }
            let args = self.spread(args, scope, Vec::with_capacity(args.len()))?;
            return self.call(&f, args, line);
        };
        let key = match &**k { Expr::Str(s) => Some(s), _ => None };
        // Everything is waited for where it stands, so .catch belongs to what comes before it.
        if let Some(k) = key && matches!(&**k, "then" | "catch" | "finally") { return self.after(self.eval(of, scope), k, args, scope, line); }
        let o = self.eval(of, scope)?;
        if o.is_nothing() && *maybe_member { return Err(Fault::Short); }
        let name = match key { Some(k) => k.clone(), None => { let k = self.eval(k, scope)?; self.text_of(&k)? } };
        if o.is_nothing() { return Err(self.explained(Fault::error("TypeError", format!("Cannot read properties of {o} (reading '{name}')")), of, &o, scope)); }
        if let Val::Map(m) = &o { let f = m.borrow().get(&name).cloned(); if let Some(Val::Func(c)) = f { let mut args = self.spread(args, scope, self.list())?; let r = self.run_function(&c, Some(&o), &mut args); self.done_list(args); return r; } }
        if maybe && !methods::can(&o, &name) { return Err(Fault::Short); }
        if let (Val::Native(n), [Item::One(Expr::List(all))]) = (&o, args) && &**n == "Promise" && matches!(&*name, "allSettled" | "any" | "race") { return self.settled(&name, all, scope); }
        // What was read is a list of its own here only until the call: its things are handed over.
        let args = self.spread(args, scope, Vec::with_capacity(args.len()))?;
        self.method(&o, &name, args, line)
    }

    /// .then, .catch and .finally of what something came to.
    fn after(&self, r: Is, what: &Rc<str>, args: &[Item], scope: &Rc<Scope>, line: Line) -> Is {
        let r = r.and_then(methods::awaited);
        if matches!(r, Err(Fault::Stop(_) | Fault::Short)) { return r; }
        if let Ok(o @ Val::Map(m)) = &r && m.borrow().get(what).is_some_and(Val::can_be_called) { let args = self.spread(args, scope, Vec::new())?; return self.method(o, what, args, line); }
        let mut h = self.spread(args, scope, Vec::new())?.into_iter();
        let (first, second) = (h.next().unwrap_or_default(), h.next().unwrap_or_default());
        let come = |r: Is| r.and_then(methods::awaited);
        let caught = |f: &Val, v: Val| { self.rounds.borrow_mut().clear(); come(self.call(f, vec![v], line)) };
        match (&**what, r) {
            ("then", Ok(v)) if first.can_be_called() => come(self.call(&first, vec![v], line)),
            ("then", Err(Fault::Thrown(t))) if second.can_be_called() => caught(&second, t.value),
            ("catch", Err(Fault::Thrown(t))) if first.can_be_called() => caught(&first, t.value),
            ("finally", r) => { if first.can_be_called() { come(self.call(&first, Vec::new(), line))?; } r }
            (_, r) => r,
        }
    }
    /// Promise.allSettled([…]) and its like, with everything in it done one after the other. The first that is there ends a race.
    fn settled(&self, how: &str, all: &[Item], scope: &Rc<Scope>) -> Is {
        let mut out = Vec::new();
        for i in all {
            let here = match i { Item::One(e) => vec![self.eval(e, scope)], Item::Spread(e) => { let v = self.eval(e, scope)?; self.things(&v)?.into_iter().map(Ok).collect() } };
            for r in here {
                let r = r.and_then(methods::awaited);
                if how == "race" || (how == "any" && r.is_ok()) || matches!(r, Err(Fault::Stop(_))) { return r; }
                out.push(methods::record(r));
            }
        }
        self.rounds.borrow_mut().clear();
        if how == "allSettled" { Ok(out.into()) } else { Err(Fault::error("AggregateError", "All promises were rejected")) }
    }

    /// Calls what stands under a name in a value, or what every value of its kind can do.
    pub fn method(&self, o: &Val, name: &Rc<str>, args: Vec<Val>, line: Line) -> Is {
        if crate::bounds::stack_is_short() { return Err(too_deep()); }
        self.anew();
        match o {
            Val::Map(m) => { let f = m.borrow().get(name).cloned(); if let Some(f) = f { if !f.can_be_called() { return type_error(format!("{name} is not a function: it is {}", kind_of(&f))); } return self.call_on(&f, Some(o), args, line); } }
            Val::Object(x) => return x.call(name, Args { all: args, line }, self),
            _ => {}
        }
        match methods::method(self, o, name, Args { all: args, line })? { Some(v) => Ok(v), None => type_error(format!("{} has no method '{name}'{}", kind_of(o), methods::near(o, name))) }
    }

    pub fn call(&self, f: &Val, args: Vec<Val>, line: Line) -> Is { self.anew(); self.call_on(f, None, args, line) }
    /// What the host asks for when no script runs has the limits of one.
    fn anew(&self) { if self.depth.get() == 0 && self.live.borrow().is_none() { self.begin(); } }
    pub(crate) fn call_on(&self, f: &Val, this: Option<&Val>, mut args: Vec<Val>, line: Line) -> Is {
        match f {
            Val::Func(c) => { let r = self.run_function(c, this, &mut args); self.done_list(args); r }
            Val::Native(n) => { let args = Args { all: args, line }; if methods::is_known(n) { self.tick()?; methods::native(self, n, this, args) } else { self.host.call(n, args, self) } }
            Val::Object(o) => o.call("", Args { all: args, line }, self),
            v => type_error(format!("{} is not a function", kind_of(v))),
        }
    }
    pub(crate) fn call_with<const N: usize>(&self, f: &Val, with: [Val; N], line: Line) -> Is { let mut args = self.list(); args.extend(with); self.call_on(f, None, args, line) }

    fn run_function(&self, c: &Closure, this: Option<&Val>, args: &mut Vec<Val>) -> Is {
        self.tick()?;
        if self.depth.get() >= self.limits.calls || crate::bounds::stack_is_short() { return Err(too_deep()); }
        self.depth.set(self.depth.get() + 1);
        let scope = self.scope(&c.scope, true);
        let r = self.function_body(&c.func, this, args, &scope);
        self.done_scope(scope);
        self.depth.set(self.depth.get() - 1);
        // What an async function fails with is found by the one who waits for it.
        if c.func.is_async && let Err(Fault::Thrown(t)) = r { return Ok(self.lose(*t)); }
        r
    }
    /// An error that is kept until somebody looks at it.
    pub(crate) fn lose(&self, error: Thrown) -> Val { let l = Rc::new(methods::Lost { error, seen: Cell::new(false) }); self.lost.borrow_mut().push(l.clone()); Val::Object(l) }

    fn function_body(&self, f: &Func, this: Option<&Val>, args: &mut Vec<Val>, scope: &Rc<Scope>) -> Is {
        if f.this { scope.declare(&self.this, this.cloned().unwrap_or_default(), false); }
        if f.args { scope.declare(&self.arguments, Val::list(args.clone()), false); }
        let mut given = args.drain(..);
        for (p, or) in &f.params {
            let v = given.next().unwrap_or_default();
            let v = match or { Some(e) if matches!(v, Val::Undefined) => self.eval(e, scope)?, _ => v };
            if let Pattern::Name(n) = p { scope.vars.borrow_mut().push(Var::new(n.clone(), v, false)); } else { self.bind(p, v, scope, Some(Decl::Let))?; }
        }
        if let Some(r) = &f.rest { self.bind(r, Val::list(given.collect()), scope, Some(Decl::Let))?; }
        if let [Stmt { kind: Kind::Return(Some(e)), .. }] = &f.body[..] { return self.eval(e, scope); }
        for v in &f.vars { if !scope.has_here(v) { scope.declare(v, Val::Undefined, false); } }
        if f.funcs { self.hoist(&f.body, scope); }
        match self.all(&f.body, scope)? { Flow::Return(v) => Ok(v), Flow::Go => Ok(Val::Undefined), _ => Err(Fault::error("SyntaxError", "break and continue belong in a loop")) }
    }

    fn spread(&self, items: &[Item], scope: &Rc<Scope>, mut all: Vec<Val>) -> Is<Vec<Val>> { self.spread_to(items, scope, &mut all).map(|_| all) }
    fn spread_to(&self, items: &[Item], scope: &Rc<Scope>, all: &mut Vec<Val>) -> Is<()> {
        for i in items { self.tick()?; match i { Item::One(e) => all.push(self.eval(e, scope)?), Item::Spread(e) => { let v = self.eval(e, scope)?; if let Val::List(l) = &v { self.extend(all, &l.borrow())?; } else { all.extend(self.things(&v).map_err(|f| self.explained(f, e, &v, scope))?); if all.len() > self.limits.list { self.room(all.len())?; } } } } }
        Ok(())
    }

    /// The things in a value, one after the other.
    pub fn items(&self, v: &Val) -> Is<Vec<Val>> { self.things(v).map(|mut r| std::mem::take(&mut *r)) }
    pub(crate) fn things(&self, v: &Val) -> Is<Row> {
        let mut all = Row::default();
        match v {
            Val::List(l) => self.extend(&mut all, &l.borrow())?,
            Val::Str(s) if crate::text::length(s) > self.limits.list => self.room(usize::MAX)?,
            Val::Str(s) => for c in s.chars() { all.push(crate::text::letter(c)); self.grown(all.len())?; },
            Val::Set(s) => for (k, _) in s.borrow().iter() { all.push(k.clone()); self.grown(all.len())?; },
            Val::Dict(d) => for (k, v) in d.borrow().iter() { all.push(Val::list(vec![k.clone(), v.clone()])); self.tick()?; },
            Val::Object(o) => { all = o.each()?.into(); self.room(all.len())?; }
            v => return type_error(format!("{} is not iterable{}", kind_of(v), if matches!(v, Val::Map(_)) { ": use Object.entries, Object.keys or Object.values" } else { "" })),
        }
        Ok(all)
    }
    pub(crate) fn keys(&self, v: &Val) -> Is<Row> {
        let n = match v {
            Val::Map(m) => { let error = v.is_error(); let mut all = Row::default(); for (k, _) in m.borrow().iter() { if !error || !crate::json::is_of_error(k) { all.push(Val::Str(k.clone())); self.grown(all.len())?; } } return Ok(all); }
            Val::List(l) => l.borrow().len(), Val::Str(s) => crate::text::length(s),
            Val::Undefined | Val::Null => return type_error(format!("Cannot convert {v} to object")), _ => 0,
        };
        self.room(n)?;
        let mut all = Row::default();
        for i in 0..n { all.push(Val::from(i.to_string())); self.grown(all.len())?; }
        if let Val::List(l) = v && let Some(m) = &l.borrow().more { all.extend(m.named.iter().map(|(k, _)| Val::Str(k.clone()))); }
        Ok(all)
    }

    /// What stands under a key of a value.
    pub fn get(&self, o: &Val, k: &Val) -> Is {
        match (o, k) {
            (Val::List(l), Val::Num(n)) if *n as usize as f64 == *n => Ok(l.borrow().get(*n as usize).cloned().unwrap_or_default()),
            (Val::Str(s), Val::Num(n)) => { self.looks_into(s)?; Ok(if *n as usize as f64 == *n { crate::text::char_at(s, *n as usize).map_or(Val::Undefined, crate::text::letter) } else { Val::Undefined }) }
            (_, Val::Str(k)) => self.get_named(o, k),
            (Val::Undefined | Val::Null, k) => type_error(format!("Cannot read properties of {o} (reading '{k}')")),
            (_, k) => { let k = self.text_of(k)?; self.get_named(o, &k) }
        }
    }
    fn get_named(&self, o: &Val, key: &Rc<str>) -> Is {
        match o {
            Val::Map(m) if let Some(v) = m.borrow().get(key) => Ok(v.clone()),
            Val::Map(_) if !o.is_error() => Ok(Val::Undefined),
            Val::List(l) if &**key == "length" => Ok(Val::from(l.borrow().len())),
            Val::Str(s) if &**key == "length" => { self.looks_into(s)?; Ok(Val::from(crate::text::length(s))) }
            Val::Undefined | Val::Null => type_error(format!("Cannot read properties of {o} (reading '{key}')")),
            Val::Object(o) => o.get(key),
            Val::List(_) | Val::Str(_) if let Some(n) = crate::table::whole(key) => self.get(o, &Val::Num(n as f64)),
            Val::List(l) if let Some(v) = l.borrow().more.as_ref().and_then(|m| m.named.get(key).cloned()) => Ok(v),
            v => Ok(methods::field(v, key)),
        }
    }

    pub fn set(&self, o: &Val, k: &Val, v: Val) -> Is<()> {
        match o {
            // As outside of strict mode: nothing comes of it.
            Val::List(l) if l.borrow().is_frozen() => {}
            Val::Map(m) if m.borrow().frozen => {}
            Val::List(l) => {
                let is_length = k.as_str() == Some("length");
                let n = if is_length { self.number(&v)? } else if let Val::Num(n) = k { *n } else { self.text_of(k).map(|k| crate::table::whole(&k).map_or(f64::NAN, |n| n as f64))? };
                if n as usize as f64 != n { if is_length { return Err(Fault::error("RangeError", "Invalid array length")); } let k = self.text_of(k)?; l.borrow_mut().more().named.set(k, v); return Ok(()); }
                let (n, have) = (if n > 1e15 { usize::MAX } else { n as usize }, l.borrow().len());
                if n >= self.limits.list { return Err(Fault::error("RangeError", "Invalid array length")); }
                if n > have { self.room(n - have)?; }
                let mut l = l.borrow_mut();
                if is_length { let old = if n < have { l.split_off(n) } else { l.resize(n, Val::Undefined); Vec::new() }; drop(l); drop(old); }
                else if let Some(x) = l.get_mut(n) { let old = std::mem::replace(x, v); drop(l); drop(old); }
                else { l.resize(n, Val::Undefined); l.push(v); }
            }
            Val::Map(m) => {
                let key = if let Val::Str(k) = k { k.clone() } else { self.text_of(k)? };
                let mut m = m.borrow_mut();
                if m.len() >= self.limits.list { return Err(Fault::stop("an object grew too large")); }
                let old = m.get_mut(&key).map(std::mem::take);
                m.set(key, v);
                drop(m);
                drop(old);
            }
            Val::Object(o) => o.set(&self.text_of(k)?, v)?,
            Val::Regex(r) if k.as_str() == Some("lastIndex") => r.last.set(v.num().max(0.0) as usize),
            Val::Undefined | Val::Null => return type_error(format!("Cannot set properties of {o} (setting '{k}')")),
            // As in JavaScript outside of strict mode: nothing comes of it.
            Val::Num(_) | Val::Bool(_) | Val::Str(_) => {}
            v => return type_error(format!("nothing can be put into {}{}", kind_of(v), match v { Val::Dict(_) => " like this: use .set(name, value)", Val::Set(_) => " like this: use .add(value)", _ => "" })),
        }
        Ok(())
    }

    /// A pattern made from a text.
    pub(crate) fn pattern(&self, p: &str, f: &str) -> Is<Regex> {
        if p.len() > crate::text::PART || f.len() > 60 { return Err(Fault::error("SyntaxError", "Invalid regular expression: it is longer than 65,536 characters")); }
        let key: Rc<str> = format!("{f}/{p}").into();
        if let Some(Val::Regex(r)) = self.patterns.borrow().get(&key) { return Ok(r.again()); }
        self.work(p.len() * 64)?;
        let r = Rc::new(Regex::new(p, f).map_err(|e| Fault::error("SyntaxError", e))?);
        let mut all = self.patterns.borrow_mut();
        if all.len() > 200 { all.clear(); }
        all.set(key, Val::Regex(r.clone()));
        Ok(r.again())
    }

    /// A value as a number, as + before it makes one.
    /// A long text costs something every time a number is made of it.
    pub(crate) fn weighs(&self, v: &Val) -> Is<()> { if let Val::Str(s) = v && s.len() > 4096 { self.work(s.len()) } else { Ok(()) } }
    pub(crate) fn number(&self, v: &Val) -> Is<f64> {
        Ok(match v { Val::Num(n) => *n, Val::Str(s) if s.len() > 4096 => { self.work(s.len())?; crate::value::to_num(crate::text::trimmed(self, s, true, true)?) } Val::Object(_) => { methods::awaited(v.clone())?; f64::NAN } Val::Map(m) if m.borrow().by("valueOf").is_some_and(Val::can_be_called) => self.method(v, &"valueOf".into(), Vec::new(), 0)?.num(), v => v.num() })
    }

    pub(crate) fn binary(&self, op: Op, a: &Val, b: &Val) -> Is {
        if let (Val::Num(x), Val::Num(y)) = (a, b) && let Some(v) = of_numbers(op, *x, *y) { return Ok(v); }
        if let (Val::Str(x), Val::Str(y)) = (a, b) && let Some(is) = match op { Op::Lt => Some(Ordering::is_lt as fn(Ordering) -> bool), Op::Le => Some(Ordering::is_le as _), Op::Gt => Some(Ordering::is_gt as _), Op::Ge => Some(Ordering::is_ge as _), _ => None } { self.work(x.len().min(y.len()))?; return Ok(is(crate::text::by_units(x, y)).into()); }
        self.weighs(a)?;
        self.weighs(b)?;
        // Things are compared and added as the texts they are.
        let is_thing = |v: &Val| !matches!(v, Val::Undefined | Val::Null | Val::Bool(_) | Val::Num(_) | Val::Str(_));
        let plain = |v: &Val| if has_value(v) { self.number(v).map(Val::Num) } else if is_thing(v) { self.text_of(v).map(Val::Str) } else { Ok(v.clone()) };
        let order = |f: fn(Ordering) -> bool| -> Is<Val> {
            let plain = |v: &Val| if let Val::Date(d) = v { Ok(Val::Num(d.get())) } else { plain(v) };
            Ok(match (plain(a)?, plain(b)?) { (x @ Val::Str(_), y @ Val::Str(_)) => return self.binary(op, &x, &y), (x, y) => x.num().partial_cmp(&y.num()).is_some_and(f) }.into())
        };
        Ok(match op {
            Op::Add => match (a, b) {
                (Val::Str(x), Val::Str(y)) => self.joined(x, y)?,
                _ => match (plain(a)?, plain(b)?) { (Val::Str(x), y) => self.joined(&x, &self.text_of(&y)?)?, (x, Val::Str(y)) => self.joined(&self.text_of(&x)?, &y)?, (x, y) => Val::Num(x.num() + y.num()) },
            },
            Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Pow | Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr | Op::UShr => return self.binary(op, &Val::Num(self.number(a)?), &Val::Num(self.number(b)?)),
            Op::Eq => a.equal(b).into(), Op::Ne => (!a.equal(b)).into(), Op::Same => a.same(b).into(), Op::NotSame => (!a.same(b)).into(),
            Op::Lt => order(Ordering::is_lt)?, Op::Le => order(Ordering::is_le)?, Op::Gt => order(Ordering::is_gt)?, Op::Ge => order(Ordering::is_ge)?,
            Op::In => match b {
                Val::Map(m) => m.borrow().has(&self.text_of(a)?).into(), Val::List(l) => { let k = self.text_of(a)?; let l = l.borrow(); (methods::can(b, &k) || crate::table::whole(&k).is_some_and(|n| (n as usize) < l.len()) || l.more.as_ref().is_some_and(|m| m.named.has(&k))).into() }
                Val::Object(o) => (!o.get(&self.text_of(a)?)?.is_nothing()).into(), Val::Set(_) | Val::Dict(_) => return type_error(format!("{} is asked with .has, not with in", kind_of(b))), _ => { let short = |v: &Val| self.text_of(v).map(|s| wf_base::text::cut(&s, 100)); return type_error(format!("Cannot use 'in' operator to search for '{}' in {}", short(a)?, short(b)?)); }
            },
            Op::InstanceOf => {
                let n = match b { Val::Native(n) => &**n, Val::Func(_) => return Ok(false.into()), _ => return type_error("the right side of instanceof should be a kind, like Date or Error") };
                match (n, a) { ("Array", Val::List(_)) | ("Date", Val::Date(_)) | ("Map", Val::Dict(_)) | ("Set", Val::Set(_)) | ("RegExp", Val::Regex(_)) | ("Function", Val::Func(_) | Val::Native(_)) => true, ("Object", v) => is_thing(v), ("Error", v) => v.is_error(), (n, v) => v.is_error() && v.key("name").as_str() == Some(n) }.into()
            }
            Op::And | Op::Or | Op::Else => Val::Undefined,
        })
    }
}

fn too_deep() -> Fault { Fault::error("RangeError", "Maximum call stack size exceeded: too many calls inside of each other") }
fn has_value(v: &Val) -> bool { matches!(v, Val::Map(m) if m.borrow().by("valueOf").is_some_and(Val::can_be_called)) }

/// Two numbers that make a third.
fn reckon(op: Op, x: f64, y: f64) -> Option<f64> {
    Some(match op {
        Op::Add => x + y, Op::Sub => x - y, Op::Mul => x * y, Op::Div => x / y, Op::Rem => rem(x, y), Op::Pow => crate::numbers::pow(x, y),
        Op::BitAnd => (int(x) & int(y)) as f64, Op::BitOr => (int(x) | int(y)) as f64, Op::BitXor => (int(x) ^ int(y)) as f64,
        Op::Shl => int(x).wrapping_shl(int(y) as u32) as f64, Op::Shr => int(x).wrapping_shr(int(y) as u32) as f64, Op::UShr => (int(x) as u32).wrapping_shr(int(y) as u32) as f64,
        _ => return None,
    })
}
fn of_numbers(op: Op, x: f64, y: f64) -> Option<Val> {
    Some(Val::Bool(match op { Op::Lt => x < y, Op::Le => x <= y, Op::Gt => x > y, Op::Ge => x >= y, Op::Same | Op::Eq => x == y, Op::NotSame | Op::Ne => x != y, _ => return reckon(op, x, y).map(Val::Num) }))
}

/// A number as 32 bits, as the bit operators want it.
pub(crate) fn int(n: f64) -> i32 { if n.abs() < 2_147_483_648.0 { n as i32 } else if n.is_finite() { n.trunc().rem_euclid(4_294_967_296.0) as u32 as i32 } else { 0 } }
fn rem(x: f64, y: f64) -> f64 { let (a, b) = (x as u64, y as u64); if b > 0 && a < 1 << 53 && a as f64 == x && b as f64 == y && x.is_sign_positive() { (a % b) as f64 } else { x % y } }
