use crate::ast;
use crate::run::{Args, Fault, Machine, Scope};
use crate::table::Table;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wf_base::json::Json;

/// Something of the host's that the script can hold and ask things of, such as a workbook in Excel.
pub trait Object {
    /// What it is called when it is written out.
    fn name(&self) -> String;
    fn get(&self, key: &str) -> Result<Val, Fault>;
    fn set(&self, key: &str, value: Val) -> Result<(), Fault>;
    /// An empty method means that the thing itself is called: `book.Worksheets("Sales")` asks for the member first and then calls it.
    fn call(&self, method: &str, args: Args, m: &Machine) -> Result<Val, Fault>;
    /// The things in it, for `for … of`.
    fn each(&self) -> Result<Vec<Val>, Fault> { Err(Fault::error("TypeError", format!("{} is not a list", self.name()))) }
    /// What the host needs to know its own things by.
    fn as_any(&self) -> &dyn std::any::Any;
}

#[derive(Clone, Default)]
pub enum Val {
    #[default]
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    List(Rc<RefCell<Row>>),
    Map(Rc<RefCell<Table<Rc<str>>>>),
    Set(Rc<RefCell<Table<Val>>>),
    Dict(Rc<RefCell<Table<Val>>>),
    /// Milliseconds since 1970, as in JavaScript.
    Date(Rc<Cell<f64>>),
    Regex(Rc<crate::regex::Regex>),
    Func(Rc<Closure>),
    /// A function of the language itself or of the host, by its name.
    Native(Rc<str>),
    Object(Rc<dyn Object>),
}

pub struct Closure { pub func: Rc<ast::Func>, pub scope: Rc<Scope> }

/// What stands in a list. To be used like the Vec it holds.
#[derive(Default)]
pub struct Row { all: Vec<Val>, pub(crate) more: Option<Box<More>> }
/// What few lists have: names of their own (what a pattern found has an index and groups), how far next() has come, and that nothing may change it.
#[derive(Default, Clone)]
pub(crate) struct More { pub named: Table<Rc<str>>, pub next: usize, pub frozen: bool }
impl Row {
    pub(crate) fn more(&mut self) -> &mut More { self.more.get_or_insert_default() }
    pub(crate) fn is_frozen(&self) -> bool { self.more.as_ref().is_some_and(|m| m.frozen) }
}
impl From<Vec<Val>> for Row { fn from(all: Vec<Val>) -> Row { Row { all, more: None } } }
impl FromIterator<Val> for Row { fn from_iter<I: IntoIterator<Item = Val>>(all: I) -> Row { Vec::from_iter(all).into() } }
/// One after the other is taken out, and what is left when it ends early is let go of like any list.
pub struct Taken(Row, usize);
impl IntoIterator for Row { type Item = Val; type IntoIter = Taken; fn into_iter(self) -> Taken { Taken(self, 0) } }
impl Iterator for Taken { type Item = Val; fn next(&mut self) -> Option<Val> { let v = self.0.all.get_mut(self.1).map(std::mem::take); self.1 += 1; v } fn size_hint(&self) -> (usize, Option<usize>) { let n = self.0.all.len().saturating_sub(self.1); (n, Some(n)) } }
impl From<Row> for Val { fn from(r: Row) -> Val { Val::List(Rc::new(RefCell::new(r))) } }
impl std::ops::Deref for Row { type Target = Vec<Val>; fn deref(&self) -> &Vec<Val> { &self.all } }
impl std::ops::DerefMut for Row { fn deref_mut(&mut self) -> &mut Vec<Val> { &mut self.all } }
impl Drop for Row { fn drop(&mut self) { bury(&mut self.all); } }

/// What was held and is not taken apart yet. Each lets go of some of itself, and says whether anything is left.
struct Yard { graves: RefCell<Vec<Box<dyn FnMut() -> bool>>>, depth: Cell<u32>, gone: Cell<usize>, patient: Cell<bool> }
thread_local! { static YARD: Yard = const { Yard { graves: RefCell::new(Vec::new()), depth: Cell::new(0), gone: Cell::new(0), patient: Cell::new(false) } }; }
/// So many values are let go of at once: a millisecond or less, or some when none of them is in the processor's cache any more.
const AT_ONCE: usize = 4096;
/// Lets go of what was held. A list in a list in a list … let go one inside of the other would use up the stack, and that ends the whole
/// program; and a million things take longer than a stop may wait. What is too deep or too much is laid aside, for dig.
pub(crate) fn bury<T: 'static>(all: &mut Vec<T>) {
    if all.is_empty() { return; }
    let Ok((depth, wait, before)) = YARD.try_with(|y| {
        y.gone.set(y.gone.get() + all.len());
        let wait = y.depth.get() > 60 || (y.patient.get() && y.gone.get() > AT_ONCE);
        if wait { let mut all = std::mem::take(all); y.graves.borrow_mut().push(Box::new(move || { let n = all.len().saturating_sub(1024); YARD.with(|y| y.gone.set(y.gone.get() + all.len() - n)); all.truncate(n); n > 0 })); }
        (y.depth.replace(y.depth.get() + !wait as u32), wait, y.graves.borrow().len())
    }) else { return };
    if wait { return; }
    all.clear();
    let _ = YARD.try_with(|y| y.depth.set(depth));
    // What a stopped script left behind is not what this one is asked for.
    while depth == 0 && YARD.try_with(|y| !y.patient.get() && y.graves.borrow().len() > before).unwrap_or(false) { dig(); }
}
/// What is read one after the other: when it ends early, it is let go of bit by bit.
pub(crate) struct Much<T: 'static>(pub Vec<T>);
impl<T> Much<T> { pub fn all(mut self) -> Vec<T> { std::mem::take(&mut self.0) } }
impl<T> Drop for Much<T> { fn drop(&mut self) { bury(&mut self.0); } }
/// Takes apart some of what was laid aside. False when nothing is left.
pub(crate) fn dig() -> bool {
    YARD.try_with(|y| {
        y.gone.set(0);
        let depth = y.depth.replace(1);
        let mut left = true;
        while left && y.gone.get() < AT_ONCE {
            let next = y.graves.borrow_mut().pop();
            match next { Some(mut g) => if g() { y.graves.borrow_mut().push(g); }, None => left = false }
        }
        y.depth.set(depth);
        y.gone.set(0);
        left
    }).unwrap_or(false)
}
/// While a script runs, what is much is let go of bit by bit. Gives what was set before.
pub(crate) fn patient(yes: bool) -> bool { YARD.try_with(|y| y.patient.replace(yes)).unwrap_or(false) }

/// So many bytes of lists and things are told at most.
const SHOWN: usize = 1 << 20;

/// What JavaScript takes for white space.
pub(crate) fn is_space(c: char) -> bool { (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}' }

/// Without the blanks around it, of which there may be millions; and no more than 65,536 bytes, which is more than any number has.
pub(crate) fn skimmed(s: &str) -> &str {
    const N: usize = 1024;
    let mut t = s;
    while t.len() > N && all_blank(&t.as_bytes()[..N]) { t = &t[N..]; }
    while t.len() > N && all_blank(&t.as_bytes()[t.len() - N..]) { t = &t[..t.len() - N]; }
    first(t, 1 << 16).trim_matches(is_space)
}
/// The same blank over and over: each is what the one before it is.
pub(crate) fn all_blank(b: &[u8]) -> bool { matches!(b.first(), Some(b' ' | 9..=13)) && b[1..] == b[..b.len() - 1] }
/// The first so many bytes of a text, or a few more when a character ends later.
pub(crate) fn first(s: &str, bytes: usize) -> &str { let mut n = bytes.min(s.len()); while !s.is_char_boundary(n) { n += 1; } &s[..n] }
/// A text as a number: all of it, or it is none.
pub(crate) fn to_num(s: &str) -> f64 {
    let t = skimmed(s);
    let b = t.as_bytes();
    match b {
        [] => 0.0,
        [b'0', k @ (b'x' | b'X' | b'b' | b'B' | b'o' | b'O'), rest @ ..] => {
            let r = match k.to_ascii_lowercase() { b'x' => 16, b'b' => 2, _ => 8 };
            if rest.is_empty() { return f64::NAN; }
            rest.iter().try_fold(0.0, |n, c| (*c as char).to_digit(r).map(|d| n * r as f64 + d as f64)).unwrap_or(f64::NAN)
        }
        _ if b.iter().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) => t.parse().unwrap_or(f64::NAN),
        _ => match t { "Infinity" | "+Infinity" => f64::INFINITY, "-Infinity" => f64::NEG_INFINITY, _ => f64::NAN },
    }
}

impl Val {
    pub fn str(s: impl AsRef<str>) -> Val { Val::Str(s.as_ref().into()) }
    pub fn list(v: Vec<Val>) -> Val { Val::List(Rc::new(RefCell::new(v.into()))) }
    pub fn map(v: Vec<(&str, Val)>) -> Val { Val::from(v.into_iter().map(|(k, v)| (k.into(), v)).collect::<Table<Rc<str>>>()) }

    pub fn is_nothing(&self) -> bool { matches!(self, Val::Undefined | Val::Null) }
    pub fn is_true(&self) -> bool {
        match self { Val::Undefined | Val::Null => false, Val::Bool(b) => *b, Val::Num(n) => *n != 0.0 && !n.is_nan(), Val::Str(s) => !s.is_empty(), _ => true }
    }
    pub fn as_str(&self) -> Option<&str> { if let Val::Str(s) = self { Some(s) } else { None } }
    pub fn num(&self) -> f64 {
        match self {
            Val::Num(n) => *n, Val::Bool(b) => *b as u8 as f64, Val::Null => 0.0, Val::Date(d) => d.get(), Val::Str(s) => to_num(s),
            Val::List(l) => { let one = match l.borrow().as_slice() { [] => return 0.0, [one] => one.clone(), _ => return f64::NAN }; match one { Val::Null | Val::Undefined => 0.0, Val::Bool(_) => f64::NAN, v => to_num(&v.to_string()) } }
            _ => f64::NAN,
        }
    }
    /// What new Error makes: a map with a name, a message and a stack.
    pub fn is_error(&self) -> bool { matches!(self, Val::Map(m) if { let m = m.borrow(); m.len() >= 3 && m.by("stack").is_some_and(|v| v.as_str().is_some()) && m.by("message").is_some_and(|v| v.as_str().is_some()) }) }
    /// The value under a key of a map, or undefined.
    pub fn key(&self, key: &str) -> Val { if let Val::Map(m) = self { m.borrow().by(key).cloned().unwrap_or_default() } else { Val::Undefined } }
    pub fn can_be_called(&self) -> bool { matches!(self, Val::Func(_) | Val::Native(_) | Val::Object(_)) }

    pub fn type_of(&self) -> &'static str {
        match self { Val::Undefined => "undefined", Val::Bool(_) => "boolean", Val::Num(_) => "number", Val::Str(_) => "string", Val::Native(n) if matches!(&**n, "Math" | "JSON" | "Intl" | "console" | "performance") => "object", Val::Func(_) | Val::Native(_) => "function", _ => "object" }
    }

    /// ===
    pub fn same(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::Undefined, Val::Undefined) | (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b, (Val::Num(a), Val::Num(b)) => a == b, (Val::Str(a), Val::Str(b)) | (Val::Native(a), Val::Native(b)) => Rc::ptr_eq(a, b) || a == b,
            (Val::List(a), Val::List(b)) => Rc::ptr_eq(a, b), (Val::Map(a), Val::Map(b)) => Rc::ptr_eq(a, b), (Val::Set(a), Val::Set(b)) | (Val::Dict(a), Val::Dict(b)) => Rc::ptr_eq(a, b),
            (Val::Date(a), Val::Date(b)) => Rc::ptr_eq(a, b), (Val::Regex(a), Val::Regex(b)) => Rc::ptr_eq(a, b), (Val::Func(a), Val::Func(b)) => Rc::ptr_eq(a, b),
            (Val::Object(a), Val::Object(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
            _ => false,
        }
    }
    /// The same, and NaN is NaN: for includes, Set and Map.
    pub fn same_key(&self, other: &Val) -> bool { self.same(other) || matches!((self, other), (Val::Num(a), Val::Num(b)) if a.is_nan() && b.is_nan()) }
    /// ==
    pub fn equal(&self, other: &Val) -> bool {
        let plain = |v: &Val| matches!(v, Val::Num(_) | Val::Bool(_) | Val::Str(_));
        match (self, other) {
            (Val::Undefined | Val::Null, Val::Undefined | Val::Null) => true,
            (Val::Undefined | Val::Null, _) | (_, Val::Undefined | Val::Null) => false,
            _ if std::mem::discriminant(self) == std::mem::discriminant(other) => self.same(other),
            (a, b) if plain(a) && plain(b) => a.num() == b.num(),
            // A thing beside a text, a number or a yes or no is taken as its text.
            (a, b) | (b, a) if plain(b) => { let t = a.to_string(); if let Val::Str(s) = b { t == **s } else { to_num(&t) == b.num() } }
            _ => false,
        }
    }

    pub fn from_json(j: &Json) -> Val {
        match j {
            Json::Null => Val::Null, Json::Bool(b) => Val::Bool(*b), Json::Int(i) => Val::Num(*i as f64), Json::Num(n) => Val::Num(*n), Json::Str(s) => Val::str(s),
            Json::List(l) => Val::list(l.iter().map(Val::from_json).collect()),
            Json::Map(m) => m.iter().map(|(k, v)| (k.as_str().into(), Val::from_json(v))).collect::<Table<Rc<str>>>().into(),
        }
    }
    /// None for what JSON leaves out: undefined and functions.
    pub fn to_json(&self) -> Option<Json> { self.json_at(0, &mut 100_000) }
    fn json_at(&self, depth: u32, left: &mut u32) -> Option<Json> {
        // Lists in lists can hold each other, and grow by doubling: what lies very deep is counted.
        if depth > 8 { *left = left.saturating_sub(1); }
        if depth > 60 || *left == 0 { return Some("…".into()); }
        Some(match self {
            Val::Undefined | Val::Func(_) | Val::Native(_) => return None,
            Val::Map(_) if self.is_error() => Json::Str(self.shown()),
            Val::Null => Json::Null, Val::Bool(b) => Json::Bool(*b), Val::Str(s) => Json::Str(s.to_string()),
            Val::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => Json::Int(*n as i64), Val::Num(n) if n.is_finite() => Json::Num(*n), Val::Num(_) => Json::Null,
            Val::List(l) => Json::List(l.borrow().iter().map(|v| v.json_at(depth + 1, left).unwrap_or_default()).collect()),
            Val::Map(m) => Json::Map(m.borrow().iter().filter_map(|(k, v)| Some((k.to_string(), v.json_at(depth + 1, left)?))).collect()),
            Val::Date(d) => wf_base::time::iso(d.get()).map_or(Json::Null, Json::Str),
            Val::Set(_) | Val::Dict(_) | Val::Regex(_) => Json::map(),
            Val::Object(o) => Json::Str(o.name()),
        })
    }

    /// As it is told to the one who wrote the script: texts bare, everything else as JSON, and what JSON has no words for in plain ones.
    pub fn shown(&self) -> String { self.show(&mut || Ok(())).unwrap_or_default() }
    /// The same, and `go` is asked before each thing.
    pub(crate) fn show(&self, go: &mut dyn FnMut() -> Result<(), Fault>) -> Result<String, Fault> {
        Ok(match self {
            Val::Str(s) => s.to_string(), Val::Date(d) => wf_base::time::iso(d.get()).unwrap_or("Invalid Date".into()),
            v if v.is_error() => v.to_string(),
            v => {
                let (mut o, mut left) = (String::new(), 100_000);
                match crate::json::write(v, &mut o, &crate::json::How::Shown, 0, &mut |len, depth| { if depth > 8 { left -= 1; } if left == 0 || len > SHOWN { return Err(Fault::Short); } go() }) { Err(Fault::Stop(s)) => return Err(Fault::Stop(s)), Err(_) => o.push('…'), _ => {} }
                o
            }
        })
    }
}

/// As JavaScript writes a number.
pub fn number(n: f64) -> String {
    if n as i64 as f64 == n && n.abs() < 1e15 { return (n as i64).to_string(); }
    if n.is_nan() { return "NaN".into(); }
    if n.is_infinite() { return if n > 0.0 { "Infinity" } else { "-Infinity" }.into(); }
    let a = n.abs();
    if !(1e-6..1e21).contains(&a) { return with_sign(format!("{n:e}")); }
    let s = format!("{n}");
    // Of two texts that are just as near, both V8 and the rule of banks take the even one.
    if s.len() > 16 && (n * 4_194_304.0).fract() == 0.0 && let Some(low) = format!("{n:.30}").trim_end_matches('0').strip_suffix('5') && low.len() == s.len() && low.ends_with(['0', '2', '4', '6', '8']) && low.parse() == Ok(n) { return low.into(); }
    s
}
/// 1e21 as 1e+21.
pub(crate) fn with_sign(s: String) -> String { if s.contains("e-") { s } else { s.replace('e', "e+") } }

/// Does this, unless the list or object is being written already: one that holds itself is nothing inside of itself.
pub(crate) fn once<L, T>(l: &Rc<L>, f: impl FnOnce() -> T) -> Option<T> {
    thread_local! { static WRITING: RefCell<Vec<*const ()>> = const { RefCell::new(Vec::new()) }; }
    let at = Rc::as_ptr(l).cast();
    let new = WRITING.with(|w| { let new = !w.borrow().contains(&at); if new { w.borrow_mut().push(at); } new });
    new.then(|| { let r = f(); WRITING.with(|w| w.borrow_mut().pop()); r })
}

/// What a value is in a text. `step` is asked before each thing in a list, with how long the text is and how deep the thing lies.
pub(crate) fn write_text(v: &Val, out: &mut String, depth: u32, step: &mut dyn FnMut(usize, u32) -> Result<(), Fault>) -> Result<(), Fault> {
    match v {
        Val::Undefined => out.push_str("undefined"), Val::Null => out.push_str("null"), Val::Bool(b) => out.push_str(if *b { "true" } else { "false" }), Val::Num(n) => out.push_str(&number(*n)), Val::Str(s) => out.push_str(s),
        Val::List(l) => {
            if depth > 9999 || crate::bounds::stack_is_short() { return Err(Fault::error("RangeError", "Maximum call stack size exceeded: too many lists inside of each other")); }
            return once(l, || { for (i, v) in l.borrow().iter().enumerate() { step(out.len(), depth)?; if i > 0 { out.push(','); } if !v.is_nothing() { write_text(v, out, depth + 1, step)?; } } Ok(()) }).unwrap_or(Ok(()));
        }
        Val::Map(_) => if v.is_error() { let (n, m) = (v.key("name").to_string(), v.key("message").to_string()); out.push_str(&n); if !m.is_empty() { out.push_str(": "); out.push_str(&m); } } else { out.push_str("[object Object]") },
        Val::Set(_) => out.push_str("[object Set]"), Val::Dict(_) => out.push_str("[object Map]"),
        Val::Date(d) => out.push_str(&crate::date::text(d.get())),
        Val::Regex(r) => { out.push('/'); out.push_str(&r.source); out.push('/'); out.push_str(&r.flags); }
        Val::Func(c) => out.push_str(&c.func.text), Val::Native(n) => { out.push_str("function "); out.push_str(n); out.push_str("() { [native code] }"); }
        Val::Object(o) => { if let Some(l) = o.as_any().downcast_ref::<crate::methods::Lost>() { return Err(l.fault()); } out.push_str(&o.name()); }
    }
    Ok(())
}

/// As in a text: `"" + value`.
impl std::fmt::Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Val::Str(s) = self { return f.write_str(s); }
        let (mut o, mut left) = (String::new(), 100_000);
        if write_text(self, &mut o, 0, &mut |_, depth| { if depth > 8 { left -= 1; } if left == 0 { Err(Fault::new("")) } else { Ok(()) } }).is_err() { o.push('…'); }
        f.write_str(&o)
    }
}
impl std::fmt::Debug for Val { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.shown()) } }

impl From<bool> for Val { fn from(b: bool) -> Val { Val::Bool(b) } }
impl From<f64> for Val { fn from(n: f64) -> Val { Val::Num(n) } }
impl From<i32> for Val { fn from(n: i32) -> Val { Val::Num(n as f64) } }
impl From<i64> for Val { fn from(n: i64) -> Val { Val::Num(n as f64) } }
impl From<usize> for Val { fn from(n: usize) -> Val { Val::Num(n as f64) } }
impl From<&str> for Val { fn from(s: &str) -> Val { Val::Str(s.into()) } }
impl From<String> for Val { fn from(s: String) -> Val { Val::Str(s.into()) } }
impl From<Vec<Val>> for Val { fn from(v: Vec<Val>) -> Val { Val::list(v) } }
impl From<Table<Rc<str>>> for Val { fn from(t: Table<Rc<str>>) -> Val { Val::Map(Rc::new(RefCell::new(t))) } }
impl<T: Into<Val>> From<Option<T>> for Val { fn from(v: Option<T>) -> Val { v.map_or(Val::Null, Into::into) } }
