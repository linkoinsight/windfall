//! What every value can do, and what the language has of its own: as in JavaScript, so that nobody has to learn it.
use crate::ast::Line;
use crate::json::{self, How, Reader};
use crate::run::{Args, Fault, Machine, Often, Thrown, error_of, kind_of, type_error};
use crate::table::Table;
use crate::text::{self, place_in};
use crate::value::{Object, Row, Val, once};
use crate::{date, intl, numbers};
use std::fmt::Write as _;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wf_base::{place, time};

type Is<T = Val> = Result<T, Fault>;

/// The language's own things with functions in them, and which.
const SPACES: [(&str, &str); 14] = [
    ("Math", numbers::IN_MATH), ("JSON", "parse stringify"), ("Object", "keys values entries assign fromEntries freeze isFrozen seal isSealed is hasOwn groupBy create getOwnPropertyNames"), ("Array", "isArray from of fromAsync"), ("String", "fromCharCode fromCodePoint raw"),
    ("Number", "isInteger isSafeInteger isFinite isNaN parseInt parseFloat"), ("Date", "now parse UTC"), ("Promise", "all allSettled race any resolve reject withResolvers"), ("console", "log info warn error debug table time timeEnd group groupEnd assert dir count trace"), ("performance", "now"),
    ("Intl", "NumberFormat DateTimeFormat Collator"), ("Map", "groupBy"), ("RegExp", "escape"), ("Error", "captureStackTrace isError"),
];
const FREE: &str = "Function Set WeakMap WeakSet Boolean TypeError RangeError SyntaxError ReferenceError EvalError URIError AggregateError parseInt parseFloat isNaN isFinite encodeURIComponent decodeURIComponent encodeURI decodeURI escape unescape structuredClone btoa atob setTimeout setImmediate queueMicrotask clearTimeout clearInterval setInterval print";
fn has(all: &str, n: &str) -> bool { all.split(' ').any(|x| x == n) }

/// Whether it is one of the language's own things, and not just a function.
pub fn is_space(n: &str) -> bool { SPACES.iter().any(|(s, _)| *s == n) }
/// Whether a function is the language's and not the host's.
pub fn is_known(n: &str) -> bool { let n = n.split_once('.').map_or(n, |(s, _)| s); SPACES.iter().any(|(s, _)| *s == n) || has(FREE, n) }
/// The same for a name as it stands in a script, and for what a value can do, with a dot before it.
pub fn is_ours(n: &str) -> bool {
    match n.strip_prefix('.') {
        Some(m) => !m.is_empty() && ([text::CAN, OF_LIST, OF_SET, OF_DICT, numbers::CAN, date::CAN, "exec test then catch finally"].iter().any(|all| has(all, m)) || SPACES.iter().any(|(_, all)| has(all, m))),
        None => !n.contains('.') && (is_known(n) || matches!(n, "NaN" | "Infinity" | "undefined")),
    }
}
pub fn name(n: &Rc<str>) -> Option<Val> { match &**n { "NaN" => Some(f64::NAN.into()), "Infinity" => Some(f64::INFINITY.into()), x if !x.contains('.') && is_known(x) => Some(Val::Native(n.clone())), _ => None } }
pub fn names() -> impl Iterator<Item = &'static str> { SPACES.iter().map(|(s, _)| *s).chain(FREE.split(' ')) }

/// The one that is meant, when one of them is nearly the same.
pub fn nearest<'a>(n: &str, all: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let low = n.to_lowercase();
    let most = (n.chars().count() / 3).clamp(1, 3);
    // What begins the same way is meant too, when three letters or more are there: rand for random.
    all.take(3000).filter(|x| x.len().abs_diff(n.len()) <= 6).map(|x| { let x_low = x.to_lowercase(); (if low.len() > 2 && x_low.starts_with(&low) { 1 } else { wf_base::text::distance(&x_low, &low) }, x) }).filter(|(d, _)| *d <= most).min_by_key(|(d, x)| (*d, x.len())).map(|(_, x)| x)
}
/// The nearest thing the value can do, for one who wrote a name that is not there.
pub fn near(v: &Val, name: &str) -> String {
    let all = can_do(v);
    // What other languages call it.
    let meant = match (v, name) {
        (Val::Str(_), "length") | (Val::List(_), "length") | (Val::Set(_) | Val::Dict(_), "size") => return format!(": {name} is no function, write it without ()"),
        (Val::Native(n), _) if !is_known(n) => return format!(". Call it: {n}(…)"),
        (Val::Func(_), "prototype") => return ". Functions have none here: put what a thing can do into the thing itself".into(),
        (Val::Func(f), _) => return if f.func.name.is_empty() { ". Call it with ()".into() } else { format!(". Call it: {}(…)", f.func.name) },
        (Val::List(_), "sum") => "reduce((a, b) => a + b, 0)", (Val::List(_), "max" | "min") => return format!(". Write Math.{name}(...list)"), (Val::List(_), "unique" | "uniq" | "distinct") => return ". Write [...new Set(list)]".into(), (Val::List(_), "groupBy") => return ". Write Object.groupBy(list, f)".into(), (Val::List(_), "extend" | "addAll") => "push(...more)", (Val::List(_), "skip") => "slice", (Val::List(_), "sorted" | "orderBy" | "sortBy") => "toSorted((a, b) => …)", (Val::List(_), "isEmpty") => "length",
        (Val::Date(_), "format" | "strftime" | "toFormat") => "toLocaleDateString, or toISOString().slice(0, 10)",
        (Val::Str(_), "toFixed" | "toPrecision") => return ": Number(…) makes a number of it".into(),
        (Val::Num(_) | Val::Bool(_), _) if has(text::CAN, name) => return ": String(…) makes a text of it".into(),
        (Val::Str(_), _) if !has(text::CAN, name) && has(OF_LIST, name) => return ": a text is no list. split(…) makes one".into(),
        (Val::Str(_) | Val::List(_), "contains" | "has" | "include") => "includes", (Val::List(_), "append" | "add") => "push", (Val::Str(_), "append" | "add") => "concat", (Val::Str(_) | Val::List(_), "len" | "size" | "count") => "length", (Val::Set(_) | Val::Dict(_), "len" | "length" | "count") => "size",
        (Val::Str(_), "strip") => "trim", (Val::Str(_), "lower") => "toLowerCase", (Val::Str(_), "upper") => "toUpperCase", (Val::List(_), "remove" | "removeAt" | "insert" | "delete") => "splice", (Val::List(_), "each") => "forEach", (Val::List(_), "where") => "filter", (Val::List(_), "select") => "map", (Val::List(_), "any") => "some", (Val::List(_), "all") => "every",
        (Val::List(_), "last") => "at(-1)", (Val::List(_), "first") => "at(0)", (Val::Set(_), "push" | "append") => "add", (Val::Dict(_), "put" | "add") => "set",
        (Val::Map(_), "get") => return ". Write x[name], or x.name".into(), (Val::Map(_), "items") => return ". Write Object.entries(x)".into(), (Val::Map(_), "has" | "hasKey" | "containsKey") => return ". Write name in x".into(),
        (Val::Map(m), _) => { let m = m.borrow(); return if let Some(n) = nearest(name, m.iter().filter(|(_, v)| v.can_be_called()).map(|(k, _)| &**k)) { format!(". Did you mean {n}?") } else if has(OF_LIST, name) { ": it is an object and no list. Object.entries, Object.keys and Object.values make one".into() } else { String::new() }; }
        _ => match nearest(name, all.split(' ')) { Some(n) => n, None => return String::new() },
    };
    format!(". Did you mean {meant}?")
}
fn can_do(v: &Val) -> &'static str {
    match v { Val::Str(_) => text::CAN, Val::List(_) => OF_LIST, Val::Num(_) => numbers::CAN, Val::Set(_) => OF_SET, Val::Dict(_) => OF_DICT, Val::Date(_) => date::CAN, Val::Regex(_) => "test exec toString", Val::Native(n) => SPACES.iter().find(|(s, _)| **s == **n).map_or("call apply bind", |(_, all)| all), Val::Func(_) => "call apply bind", _ => "toString" }
}
/// Whether a value has something under a name that can be called, for what stands before ?.(
pub fn can(v: &Val, name: &str) -> bool { match v { Val::Map(m) => m.borrow().by(name).is_some_and(|v| !v.is_nothing()), Val::Object(_) => true, v => has(can_do(v), name) } }

fn pair(k: Val, v: Val) -> Val { Val::list(vec![k, v]) }
/// A list that can also be asked for one after the other with next().
pub fn iterator(all: impl Into<Row>) -> Val { let mut r = all.into(); r.more(); r.into() }

// ---- errors that wait for somebody to look at them

/// What an async function failed with. Whoever waits for it or uses it meets the error there.
pub struct Lost { pub error: Thrown, pub seen: Cell<bool> }
impl Lost { pub fn fault(&self) -> Fault { self.seen.set(true); Fault::Thrown(Box::new(self.error.clone())) } }
impl Object for Lost {
    fn name(&self) -> String { format!("a promise that failed: {}", self.error.value) }
    fn get(&self, _: &str) -> Is { Err(self.fault()) }
    fn set(&self, _: &str, _: Val) -> Is<()> { Err(self.fault()) }
    fn call(&self, _: &str, _: Args, _: &Machine) -> Is { Err(self.fault()) }
    fn each(&self) -> Is<Vec<Val>> { Err(self.fault()) }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
/// What something came to: everything is waited for where it stands, so only what failed is anything else than it is.
pub fn awaited(v: Val) -> Is { if let Val::Object(o) = &v && let Some(l) = o.as_any().downcast_ref::<Lost>() { return Err(l.fault()); } Ok(v) }
/// Of several that failed only the first is told: the others are not lost, but nobody asks for them.
fn looked_at(all: Row) -> Row { for v in all.iter() { if let Val::Object(o) = v && let Some(l) = o.as_any().downcast_ref::<Lost>() { l.seen.set(true); } } all }
/// What Promise.allSettled tells of each.
pub fn record(r: Is) -> Val { match r { Ok(v) => Val::map(vec![("status", "fulfilled".into()), ("value", v)]), Err(f) => Val::map(vec![("status", "rejected".into()), ("reason", if let Fault::Thrown(t) = f { t.value } else { Val::Undefined })]) } }

/// A function with what it is called on and its first arguments, from bind.
struct Bound { f: Val, this: Val, with: Vec<Val> }
impl Object for Bound {
    fn name(&self) -> String { format!("{} (bound)", kind_of(&self.f)) }
    fn get(&self, _: &str) -> Is { Ok(Val::Undefined) }
    fn set(&self, _: &str, _: Val) -> Is<()> { type_error("nothing can be put into a function") }
    fn call(&self, method: &str, a: Args, m: &Machine) -> Is { let mut all = self.with.clone(); match method { "call" => all.extend(a.all.into_iter().skip(1)), "apply" => all.extend(m.things(&a.get(1))?), _ => all.extend(a.all) } m.call_on(&self.f, Some(&self.this), all, a.line) }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
/// resolve and reject of a new Promise: the first that comes counts.
struct Kept { came: Rc<RefCell<Option<Result<Val, Val>>>>, ok: bool }
impl Object for Kept {
    fn name(&self) -> String { if self.ok { "resolve" } else { "reject" }.into() }
    fn get(&self, _: &str) -> Is { Ok(Val::Undefined) }
    fn set(&self, _: &str, _: Val) -> Is<()> { type_error("nothing can be put into a function") }
    fn call(&self, _: &str, a: Args, _: &Machine) -> Is { let v = a.get(0); self.came.borrow_mut().get_or_insert(if self.ok { Ok(v) } else { Err(v) }); Ok(Val::Undefined) }
    fn as_any(&self) -> &dyn std::any::Any { self }
}

// ---- what a value can do

/// What stands under a name in a value that is neither a list, a map nor a text.
pub fn field(v: &Val, k: &str) -> Val {
    match (v, k) {
        (Val::Set(s) | Val::Dict(s), "size") => s.borrow().len().into(),
        (Val::Regex(r), _) => match k { "source" => Val::Str(r.source.clone()), "flags" => Val::Str(r.flags.clone()), "global" => r.all.into(), "ignoreCase" => r.flags.contains('i').into(), "multiline" => r.flags.contains('m').into(), "sticky" => r.sticky.into(), "lastIndex" => r.last.get().into(), _ => lent(v, k) },
        (Val::Func(f), "name") => Val::Str(f.func.name.clone()), (Val::Func(f), "length") => f.func.params.iter().take_while(|(_, or)| or.is_none()).count().into(), (Val::Native(n), "name") => n.rsplit('.').next().unwrap_or(n).into(),
        (v, "constructor") if !v.is_nothing() => Val::Native(class_of(v)),
        // Array.prototype.slice and the like, for .call.
        (Val::Native(n), "prototype") if is_space(n) || matches!(&**n, "Set" | "Boolean" | "Function") => Val::Native(format!("{n}.prototype").into()),
        (Val::Native(n), k) if n.ends_with(".prototype") => Val::Native(format!("{n}.{k}").into()),
        (Val::Native(n), k) => match (&**n, k) {
            ("Math", "PI") => std::f64::consts::PI.into(), ("Math", "E") => std::f64::consts::E.into(), ("Math", "LN2") => std::f64::consts::LN_2.into(), ("Math", "LN10") => std::f64::consts::LN_10.into(), ("Math", "LOG2E") => std::f64::consts::LOG2_E.into(), ("Math", "LOG10E") => std::f64::consts::LOG10_E.into(), ("Math", "SQRT2") => std::f64::consts::SQRT_2.into(), ("Math", "SQRT1_2") => std::f64::consts::FRAC_1_SQRT_2.into(),
            ("Number", "MAX_SAFE_INTEGER") => 9_007_199_254_740_991.0.into(), ("Number", "MIN_SAFE_INTEGER") => (-9_007_199_254_740_991.0).into(), ("Number", "MAX_VALUE") => f64::MAX.into(), ("Number", "MIN_VALUE") => 5e-324.into(), ("Number", "EPSILON") => f64::EPSILON.into(),
            ("Number", "POSITIVE_INFINITY") => f64::INFINITY.into(), ("Number", "NEGATIVE_INFINITY") => f64::NEG_INFINITY.into(), ("Number", "NaN") => f64::NAN.into(),
            (n, k) => if SPACES.iter().any(|(s, all)| *s == n && has(all, k)) { Val::Native(format!("{n}.{k}").into()) } else { lent(v, k) },
        },
        _ => lent(v, k),
    }
}
/// What a value can do, looked at without calling it: typeof x.map === "function", or list.push.bind(list).
fn lent(v: &Val, k: &str) -> Val { if has(can_do(v), k) { Val::Native(format!("{}.prototype.{k}", class_of(v)).into()) } else { Val::Undefined } }
/// Array.prototype.map and the like, on what stands before it or is given with it.
pub fn on_another(m: &Machine, n: &str, on: Val, args: Vec<Val>, line: Line) -> Is<Option<Val>> {
    let Some((of, what)) = n.split_once(".prototype.") else { return Ok(None) };
    if (of, what) == ("Object", "toString") { return Ok(Some(format!("[object {}]", if on.is_error() { "Error".into() } else { class_of(&on) }).into())); }
    if on.is_nothing() { return type_error(format!("{n} called on null or undefined: call it on the thing itself, like x.{what}(…)")); }
    let on = if of == "Array" && !matches!(on, Val::List(_)) { m.things(&on)?.into() } else { on };
    m.method(&on, &what.into(), args, line).map(Some)
}

/// What its kind is called.
fn class_of(v: &Val) -> Rc<str> {
    match v {
        Val::Map(_) if v.is_error() => return v.key("name").as_str().unwrap_or("Error").into(),
        Val::Undefined => "Undefined", Val::Null => "Null", Val::Bool(_) => "Boolean", Val::Num(_) => "Number", Val::Str(_) => "String", Val::List(_) => "Array", Val::Set(_) => "Set", Val::Dict(_) => "Map", Val::Date(_) => "Date", Val::Regex(_) => "RegExp", Val::Func(_) | Val::Native(_) => "Function", _ => "Object",
    }.into()
}

pub fn method(m: &Machine, v: &Val, name: &str, a: Args) -> Is<Option<Val>> {
    if name == "hasOwnProperty" { return inside(m, "Object", "hasOwn", Args { all: vec![v.clone(), a.get(0)], line: a.line }); }
    let done = match v {
        Val::Str(s) => text::method(m, s, name, &a)?, Val::List(l) => of_list(m, v, l, name, &a)?, Val::Num(n) => numbers::method(m, *n, name, &a)?,
        Val::Date(d) => date::method(m, d, name, &a)?, Val::Regex(r) => text::of_pattern(m, r, name, &a)?,
        Val::Set(s) => of_set(m, v, s, name, &a)?, Val::Dict(d) => of_dict(m, v, d, name, &a)?,
        Val::Func(_) | Val::Native(_) => match name {
            "call" => { let (this, line) = (a.get(0), a.line); Some(m.call_on(v, Some(&this), a.all.into_iter().skip(1).collect(), line)?) }
            "apply" => Some(m.call_on(v, Some(&a.get(0)), if a.has(1) { m.items(&a.get(1))? } else { Vec::new() }, a.line)?),
            "bind" => Some(Val::Object(Rc::new(Bound { f: v.clone(), this: a.get(0), with: a.all.into_iter().skip(1).collect() }))),
            "toString" => Some(m.text_of(v)?.to_string().into()),
            _ => return if let Val::Native(n) = v { inside(m, n, name, a) } else { Ok(None) },
        },
        _ => None,
    };
    Ok(match (name, done) {
        (_, Some(v)) => Some(v),
        ("toString" | "toLocaleString", _) if !v.is_nothing() => { let mut o = String::new(); crate::value::write_text(v, &mut o, 0, &mut |_, _| m.tick())?; Some(o.into()) }
        ("valueOf", _) => Some(v.clone()),
        _ => None,
    })
}

/// Sorted by halves. The order may be nonsense and the script may fail in the middle: neither does harm.
fn sort(m: &Machine, all: Row, comes: &mut dyn FnMut(&Val, &Val) -> Is<bool>) -> Is<Row> {
    if all.len() <= 8 {
        let mut all = all;
        for i in 1..all.len() { let mut j = i; while j > 0 && comes(&all[j], &all[j - 1])? { all.swap(j, j - 1); j -= 1; } }
        return Ok(all);
    }
    m.work(all.len() * 48)?;
    let mut left = all;
    let half = left.len() / 2;
    let right = Row::from(left.split_off(half));
    let (left, right) = (sort(m, left, comes)?, sort(m, right, comes)?);
    let mut out = Row::default();
    out.reserve_exact(left.len() + right.len());
    let (mut l, mut r) = (left.into_iter(), right.into_iter());
    let (mut x, mut y) = (l.next(), r.next());
    while let (Some(a), Some(b)) = (&x, &y) { m.tick()?; let next = if comes(b, a)? { std::mem::replace(&mut y, r.next()) } else { std::mem::replace(&mut x, l.next()) }; out.extend(next); }
    out.extend(x.into_iter().chain(l).chain(y).chain(r));
    Ok(out)
}

fn flat(m: &Machine, all: &[Val], depth: f64, deep: u32, out: &mut Vec<Val>) -> Is<()> {
    if out.len() > m.limits.list { return m.room(out.len()); }
    for v in all { m.tick()?; match v { Val::List(l) if depth >= 1.0 => { if deep > 9999 || crate::bounds::stack_is_short() { return Err(Fault::error("RangeError", "Maximum call stack size exceeded: too many lists inside of each other")); } let mut c = Row::default(); m.extend(&mut c, &l.borrow())?; flat(m, &c, depth - 1.0, deep + 1, out)?; } v => out.push(v.clone()) } }
    Ok(())
}

const OF_LIST: &str = "at concat copyWithin drop entries every fill filter find findIndex findLast findLastIndex flat flatMap forEach includes indexOf join keys lastIndexOf length map next pop push reduce reduceRight reverse shift slice some sort splice take toArray toReversed toSorted toSpliced toString unshift values with";

type List = Rc<RefCell<Row>>;
fn of_list(m: &Machine, v: &Val, l: &List, name: &str, a: &Args) -> Is<Option<Val>> {
    let f = a.get(0);
    if l.borrow().is_frozen() && matches!(name, "push" | "pop" | "shift" | "unshift" | "splice" | "sort" | "reverse" | "fill" | "copyWithin") { return type_error(format!("Cannot use {name}: the list is frozen")); }
    let at = |i: usize| l.borrow().get(i).cloned();
    let len = l.borrow().len();
    if matches!(name, "map" | "filter" | "forEach" | "some" | "every" | "find" | "findIndex" | "findLast" | "findLastIndex" | "flatMap" | "reduce" | "reduceRight") {
        if !f.can_be_called() { return type_error(format!("{} is not a function", kind_of(&f))); }
        // One that takes only the thing itself is not given more.
        let few = if let Val::Func(c) = &f { !c.func.args && c.func.rest.is_none() && c.func.params.len() <= 1 } else { false };
        let often = Often::new(m, &f, a.line);
        let call = |x: Val, i: usize| if few { often.call([x]) } else { often.call([x, i.into(), v.clone()]) };
        let holds = |x: Val, i: usize| call(x, i).and_then(|v| m.truth(v));
        m.room(len)?;
        return Ok(Some(match name {
            "map" => { let mut out = Row::default(); out.reserve_exact(len); for i in 0..len { m.tick()?; out.push(call(at(i).unwrap_or_default(), i)?); } out.into() }
            "flatMap" => { let mut out = Row::default(); for i in 0..len { m.tick()?; match awaited(call(at(i).unwrap_or_default(), i)?)? { Val::List(l) => m.extend(&mut out, &l.borrow())?, v => out.push(v) } } out.into() }
            "filter" => { let mut out = Row::default(); for i in 0..len { m.tick()?; let Some(x) = at(i) else { break }; if holds(x.clone(), i)? { out.push(x); } } out.into() }
            "forEach" => { for i in 0..len { m.tick()?; let Some(x) = at(i) else { break }; call(x, i)?; } Val::Undefined }
            "some" | "every" => { let some = name == "some"; for i in 0..len { m.tick()?; let Some(x) = at(i) else { break }; if holds(x, i)? == some { return Ok(Some(some.into())); } } (!some).into() }
            "reduce" | "reduceRight" => {
                let place = |n: usize| if name == "reduce" { n } else { len - 1 - n };
                let (mut n, mut so_far) = if a.len() > 1 { (0, a.get(1)) } else if len > 0 { (1, at(place(0)).unwrap_or_default()) } else { return type_error("Reduce of empty array with no initial value") };
                while n < len { m.tick()?; let i = place(n); so_far = often.call([so_far, at(i).unwrap_or_default(), i.into(), v.clone()])?; n += 1; }
                so_far
            }
            _ => {
                let last = name.starts_with("findLast");
                for n in 0..len { m.tick()?; let i = if last { len - 1 - n } else { n }; let x = at(i).unwrap_or_default(); if holds(x.clone(), i)? { return Ok(Some(if name.ends_with("Index") { i.into() } else { x })); } }
                if name.ends_with("Index") { Val::Num(-1.0) } else { Val::Undefined }
            }
        }));
    }
    let from = |i: usize, or: usize| place_in(m, &a.get(i), len, or);
    let copy = || -> Is<Row> { let mut c = Row::default(); m.extend(&mut c, &l.borrow())?; Ok(c) };
    Ok(Some(match name {
        "push" => { let mut l = l.borrow_mut(); m.extend(&mut l, &a.all)?; l.len().into() }
        "at" => { let n = text::whole(m.number(&f)?); let n = if n < 0.0 { n + len as f64 } else { n }; if n < 0.0 { Val::Undefined } else { at(n as usize).unwrap_or_default() } }
        "pop" => { let x = l.borrow_mut().pop(); x.unwrap_or_default() }
        "shift" => { if len == 0 { return Ok(Some(Val::Undefined)); } m.work(len)?; l.borrow_mut().remove(0) }
        "unshift" => { m.room(len + a.len())?; let mut l = l.borrow_mut(); l.splice(0..0, a.all.iter().cloned()); l.len().into() }
        "concat" => { let mut out = copy()?; for x in &a.all { match x { Val::List(x) => m.extend(&mut out, &x.borrow())?, x => out.push(awaited(x.clone())?) } } out.into() }
        "slice" => { let (x, y) = (from(0, 0)?, from(1, len)?); let mut c = Row::default(); if x < y { m.extend(&mut c, &l.borrow()[x..y])?; } c.into() }
        "splice" | "toSpliced" => {
            let from = from(0, 0)?;
            let n = match a.len() { 0 => 0, 1 => len - from, _ => text::whole(m.number(&a.get(1))?).clamp(0.0, (len - from) as f64) as usize };
            m.room(len + a.len())?;
            let new = a.all.iter().skip(2).cloned();
            if name == "splice" { let out: Vec<Val> = l.borrow_mut().splice(from..from + n, new).collect(); out.into() } else { let mut c = copy()?; c.splice(from..from + n, new); c.into() }
        }
        "join" => {
            let by = if matches!(f, Val::Undefined) { ",".into() } else { m.text_of(&f)? };
            let mut out = m.build();
            once(l, || -> Is<()> { for i in 0..len { let was = out.len(); let Some(x) = at(i) else { break }; if i > 0 { out.add(&by); } match &x { Val::Str(s) => out.add(s), x if x.is_nothing() => {} x => m.write_text(x, &mut out.now)? } if out.len() > m.limits.text { m.may_be(out.len())?; } m.work(128 + out.len() - was)?; } Ok(()) }).unwrap_or(Ok(()))?;
            out.done(m)?
        }
        "includes" => { m.room(len)?; l.borrow().iter().skip(from(1, 0)?).any(|x| x.same_key(&f)).into() }
        "indexOf" => { m.room(len)?; let from = from(1, 0)?; l.borrow().iter().skip(from).position(|x| x.same(&f)).map_or(Val::Num(-1.0), |i| (i + from).into()) }
        "lastIndexOf" => { m.room(len)?; let to = if a.len() < 2 { len } else { let n = text::whole(m.number(&a.get(1))?); (if n < 0.0 { n + len as f64 + 1.0 } else { n + 1.0 }).clamp(0.0, len as f64) as usize }; l.borrow()[..to].iter().rposition(|x| x.same(&f)).map_or(Val::Num(-1.0), Val::from) }
        "reverse" => { l.borrow_mut().reverse(); v.clone() }
        "toReversed" => { let mut c = copy()?; c.reverse(); c.into() }
        "sort" | "toSorted" => {
            let (mut all, mut none) = (copy()?, 0);
            all.retain(|v| { let is = !matches!(v, Val::Undefined); none += !is as usize; is });
            if matches!(f, Val::Undefined) {
                let texts = all.iter().map(|v| m.tick().and_then(|_| m.text_of(v)).map(Val::Str)).collect::<Is<Row>>()?;
                let text = |v: &Val| texts.get(v.num() as usize).and_then(Val::as_str).unwrap_or("");
                all = sort(m, (0..all.len()).map(Val::from).collect(), &mut |x, y| Ok(text::by_units(text(x), text(y)).is_lt()))?.iter().filter_map(|i| m.tick().map(|_| all.get(i.num() as usize).cloned()).transpose()).collect::<Is<Row>>()?;
            } else {
                if !f.can_be_called() { return type_error(format!("The comparison function should be a function or undefined, and is {}", kind_of(&f))); }
                let often = Often::new(m, &f, a.line);
                all = sort(m, all, &mut |x, y| Ok(m.number(&often.call([x.clone(), y.clone()])?)? < 0.0))?;
            }
            all.extend(std::iter::repeat_n(Val::Undefined, none));
            if name == "sort" { let was = Row::from(std::mem::replace(&mut **l.borrow_mut(), std::mem::take(&mut *all))); drop(was); v.clone() } else { all.into() }
        }
        "flat" => { let mut out = Row::default(); flat(m, &copy()?, if matches!(f, Val::Undefined) { 1.0 } else { m.number(&f)? }, 0, &mut out)?; out.into() }
        "fill" => { let (x, y) = (from(1, 0)?, from(2, len)?); for i in x..y { m.tick()?; let was = l.borrow_mut().get_mut(i).map(|v| std::mem::replace(v, f.clone())); drop(was); } v.clone() }
        "with" => { let n = text::whole(m.number(&f)?); let i = if n < 0.0 { n + len as f64 } else { n }; let mut c = copy()?; match c.get_mut(if i < 0.0 { usize::MAX } else { i as usize }) { Some(x) => *x = a.get(1), None => return Err(Fault::error("RangeError", format!("Invalid index : {n}"))) } c.into() }
        "copyWithin" => { let (to, x, y) = (from(0, 0)?, from(1, 0)?, from(2, len)?); let c = copy()?; for (i, v) in c.get(x..y).unwrap_or_default().iter().enumerate().take(len - to) { if let Some(o) = l.borrow_mut().get_mut(to + i) { *o = v.clone(); } } v.clone() }
        "keys" => { m.room(len)?; iterator((0..len).map(Val::from).collect::<Row>()) }
        "values" => iterator(copy()?),
        "entries" => iterator(copy()?.into_iter().enumerate().map(|(i, x)| m.tick().map(|_| pair(i.into(), x))).collect::<Is<Row>>()?),
        "toArray" => copy()?.into(),
        "take" => { let n = m.number(&f)?.max(0.0) as usize; let mut c = copy()?; c.truncate(n); iterator(c) }
        "drop" => { let n = m.number(&f)?.max(0.0) as usize; iterator(copy()?.into_iter().skip(n).collect::<Row>()) }
        "next" if l.borrow().more.is_some() => {
            let mut l = l.borrow_mut();
            let n = l.more().next;
            l.more().next += 1;
            let v = l.get(n).cloned();
            let done = v.is_none().into();
            Val::map(vec![("value", v.unwrap_or_default()), ("done", done)])
        }
        "toLocaleString" => {
            let mut out = Row::default();
            once(l, || -> Is<()> { for x in copy()? { m.tick()?; out.push(if x.is_nothing() { "".into() } else { m.method(&x, &name.into(), a.all.clone(), a.line)? }); } Ok(()) }).unwrap_or(Ok(()))?;
            return of_list(m, v, &Rc::new(RefCell::new(out)), "join", &Args { all: Vec::new(), line: a.line });
        }
        _ => return Ok(None),
    }))
}

const OF_SET: &str = "add clear delete difference entries forEach has intersection isDisjointFrom isSubsetOf isSupersetOf keys symmetricDifference union values size";
const OF_DICT: &str = "clear delete entries forEach get getOrInsert getOrInsertComputed has keys set values size";

type Rows = Rc<RefCell<Table<Val>>>;
fn table_of(m: &Machine, all: impl IntoIterator<Item = Val>) -> Is<Table<Val>> { let mut t = Table::default(); for v in all { m.tick()?; t.set(v, Val::Undefined); } Ok(t) }
fn set_of(m: &Machine, all: impl IntoIterator<Item = Val>) -> Is { Ok(Val::Set(Rc::new(RefCell::new(table_of(m, all)?)))) }
fn dict_of(t: Table<Val>) -> Val { Val::Dict(Rc::new(RefCell::new(t))) }
/// forEach over something that may change meanwhile.
fn each(m: &Machine, v: &Val, t: &Rows, f: &Val, line: Line) -> Is {
    if !f.can_be_called() { return type_error(format!("{} is not a function", kind_of(f))); }
    t.borrow().busy.update(|n| n + 1);
    let mut i = 0;
    let r = loop {
        let Some(at) = t.borrow().at_place(i).map(|x| x.map(|(k, v)| (k.clone(), v.clone()))) else { break Ok(Val::Undefined) };
        i += 1;
        if let Some((k, x)) = at && let Err(f) = m.tick().and_then(|_| m.call_with(f, [if let Val::Set(_) = v { k.clone() } else { x }, k, v.clone()], line)) { break Err(f); }
    };
    t.borrow().busy.update(|n| n.saturating_sub(1));
    r
}

fn of_set(m: &Machine, v: &Val, s: &Rows, name: &str, a: &Args) -> Is<Option<Val>> {
    let k = a.get(0);
    let mine = || m.things(v);
    let theirs = || -> Is<Table<Val>> { Ok(if let Val::Dict(d) = &k { m.room(d.borrow().len())?; d.borrow().clone() } else { table_of(m, m.things(&k)?)? }) };
    Ok(Some(match name {
        "has" => s.borrow().has(&k).into(), "add" => { if s.borrow().len() >= m.limits.list { return Err(Fault::stop("a Set grew too large")); } s.borrow_mut().set(k, Val::Undefined); v.clone() }
        "delete" => s.borrow_mut().remove(&k).into(), "clear" => { s.borrow_mut().clear(); Val::Undefined }
        "values" | "keys" => iterator(mine()?), "entries" => iterator(mine()?.into_iter().map(|x| m.tick().map(|_| pair(x.clone(), x))).collect::<Is<Row>>()?),
        "forEach" => each(m, v, s, &k, a.line)?,
        "union" => { let t = theirs()?; set_of(m, mine()?.into_iter().chain(t.iter().map(|(k, _)| k.clone())))? }
        // Whoever is the smaller says the order, as it is written down.
        "intersection" => { let t = theirs()?; let mine = mine()?; if mine.len() <= t.len() { set_of(m, mine.into_iter().filter(|x| t.has(x)))? } else { let s = s.borrow(); set_of(m, t.iter().map(|(k, _)| k.clone()).filter(|x| s.has(x)))? } }
        "difference" => { let t = theirs()?; set_of(m, mine()?.into_iter().filter(|x| !t.has(x)))? }
        "symmetricDifference" => { let t = theirs()?; let s = s.borrow(); set_of(m, mine()?.into_iter().filter(|x| !t.has(x)).chain(t.iter().map(|(x, _)| x.clone()).filter(|x| !s.has(x))))? }
        "isSubsetOf" => { let t = theirs()?; mine()?.iter().all(|x| t.has(x)).into() } "isSupersetOf" => { let (t, s) = (theirs()?, s.borrow()); t.iter().all(|(x, _)| s.has(x)).into() } "isDisjointFrom" => { let t = theirs()?; (!mine()?.iter().any(|x| t.has(x))).into() }
        _ => return Ok(None),
    }))
}

fn of_dict(m: &Machine, v: &Val, d: &Rows, name: &str, a: &Args) -> Is<Option<Val>> {
    let k = a.get(0);
    let put = |k: Val, x: Val| -> Is<()> { if d.borrow().len() >= m.limits.list { return Err(Fault::stop("a Map grew too large")); } let was = d.borrow_mut().get_mut(&k).map(std::mem::take); d.borrow_mut().set(k, x); drop(was); Ok(()) };
    Ok(Some(match name {
        "get" => d.borrow().get(&k).cloned().unwrap_or_default(), "has" => d.borrow().has(&k).into(),
        "set" => { put(k, a.get(1))?; v.clone() }
        "getOrInsert" | "getOrInsertComputed" => { if let Some(x) = d.borrow().get(&k) { return Ok(Some(x.clone())); } let x = if name == "getOrInsert" { a.get(1) } else { m.call_with(&a.get(1), [k.clone()], a.line)? }; put(k, x.clone())?; x }
        "delete" => d.borrow_mut().remove(&k).into(), "clear" => { d.borrow_mut().clear(); Val::Undefined }
        "keys" | "values" => { let mut all = Row::default(); for (k, x) in d.borrow().iter() { all.push(if name == "keys" { k.clone() } else { x.clone() }); m.grown(all.len())?; } iterator(all) } "entries" => iterator(m.things(v)?),
        "forEach" => each(m, v, d, &k, a.line)?,
        _ => return Ok(None),
    }))
}

// ---- functions of the language

/// What was put together byte by byte.
fn from_bytes(m: &Machine, b: Vec<u8>) -> Is {
    let (mut out, mut rest) = (String::with_capacity(b.len()), &b[..]);
    while !rest.is_empty() {
        let mut n = text::PART.min(rest.len());
        while n < rest.len() && n > 1 && rest[n] & 0xC0 == 0x80 { n -= 1; }
        m.work(n)?;
        out += std::str::from_utf8(&rest[..n]).map_err(|_| Fault::error("URIError", "URI malformed"))?;
        rest = &rest[n..];
    }
    m.text(out)
}
fn encode(m: &Machine, s: &str, keep: &str) -> Is {
    let mut o = Vec::with_capacity(s.len());
    text::in_parts(m, s, |p| { for b in p.bytes() { if b.is_ascii_alphanumeric() || keep.as_bytes().contains(&b) { o.push(b); } else { o.extend([b'%', b"0123456789ABCDEF"[b as usize >> 4], b"0123456789ABCDEF"[b as usize & 15]]); } } })?;
    from_bytes(m, o)
}
fn decode(m: &Machine, s: &str, keep: &str) -> Is {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    let bad = || Fault::error("URIError", "URI malformed");
    let mut look = 0;
    while i < b.len() {
        if i >= look { look = i + text::PART; m.work(text::PART)?; }
        if b[i] != b'%' { out.push(b[i]); i += 1; continue; }
        let v = s.get(i + 1..i + 3).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit())).and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or_else(bad)?;
        if keep.as_bytes().contains(&v) { out.extend_from_slice(&b[i..i + 3]); } else { out.push(v); }
        i += 3;
    }
    from_bytes(m, out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// Each character is one byte; a text with others is taken as the bytes of its UTF-8.
fn to_base64(m: &Machine, s: &str) -> Is {
    let mut b = Vec::with_capacity(s.len());
    let mut one = true;
    if !s.is_ascii() { text::in_parts(m, s, |p| for c in p.chars() { match u8::try_from(c as u32) { Ok(c) if one => b.push(c), _ => one = false } })?; }
    let b = if one && !s.is_ascii() { &b } else { s.as_bytes() };
    let mut o = Vec::with_capacity(b.len().div_ceil(3) * 4);
    for part in b.chunks(3 << 14) {
        m.work(part.len())?;
        for c in part.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; o.extend([0, 1, 2, 3].map(|i| if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] } else { b'=' })); }
    }
    from_bytes(m, o)
}
fn from_base64(m: &Machine, s: &str) -> Is {
    let (mut n, mut bits, mut wrong, mut out) = (0u32, 0, false, String::with_capacity(s.len()));
    text::in_parts(m, s, |p| for c in p.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => { wrong = true; 0 } }; n = n << 6 | v as u32; bits += 6; if bits >= 8 { bits -= 8; out.push((n >> bits) as u8 as char); } })?;
    if wrong { return Err(Fault::error("InvalidCharacterError", "The string to be decoded is not correctly encoded.")); }
    m.text(out)
}

fn copy(m: &Machine, v: &Val, depth: u32) -> Is {
    m.tick()?;
    if depth > 200 || crate::bounds::stack_is_short() { return Err(Fault::error("RangeError", "too much inside of each other")); }
    let all = |t: &Rows| -> Is<Table<Val>> { t.borrow().iter().map(|(k, v)| Ok((copy(m, k, depth + 1)?, copy(m, v, depth + 1)?))).collect() };
    Ok(match v {
        Val::List(l) => l.borrow().iter().map(|v| copy(m, v, depth + 1)).collect::<Is<Row>>()?.into(),
        Val::Map(o) => o.borrow().iter().map(|(k, v)| Ok((k.clone(), copy(m, v, depth + 1)?))).collect::<Is<Table<Rc<str>>>>()?.into(),
        Val::Set(s) => Val::Set(Rc::new(RefCell::new(all(s)?))), Val::Dict(s) => dict_of(all(s)?), Val::Date(d) => Val::Date(Rc::new(Cell::new(d.get()))),
        Val::Func(_) | Val::Native(_) => return Err(Fault::error("DataCloneError", format!("{} could not be cloned", kind_of(v)))),
        v => v.clone(),
    })
}

/// With JSON.stringify's second argument: only those names, or whatever a function makes of each. And what toJSON makes of a thing.
fn picked(m: &Machine, k: Val, v: Val, by: &Val, line: Line, depth: u32) -> Is {
    if depth > 200 || crate::bounds::stack_is_short() { return type_error("Converting circular structure to JSON"); }
    m.tick()?;
    let own = v.key("toJSON");
    let v = if own.can_be_called() { m.call_on(&own, Some(&v), vec![k.clone()], line)? } else { v };
    let v = if by.can_be_called() { let v = if let Val::Date(d) = &v { time::iso(d.get()).into() } else { v }; m.call_with(by, [k, v], line)? } else { v };
    Ok(match &v {
        Val::List(_) => m.things(&v)?.into_iter().enumerate().map(|(i, x)| picked(m, i.to_string().into(), x, by, line, depth + 1)).collect::<Is<Row>>()?.into(),
        Val::Map(o) => {
            let keys = if let Val::List(names) = by { names.borrow().to_vec().into() } else { m.keys(&v)? };
            let mut t: Table<Rc<str>> = Table::default();
            for k in keys { let k = m.text_of(&k)?; let x = o.borrow().get(&k).cloned(); if let Some(x) = x { t.set(k.clone(), picked(m, Val::Str(k), x, by, line, depth + 1)?); } }
            t.into()
        }
        _ => v,
    })
}
/// JSON.parse's second argument: what a function makes of each, from the inside out.
fn revived(m: &Machine, k: Val, v: Val, by: &Val, line: Line) -> Is {
    if crate::bounds::stack_is_short() { return Err(Fault::error("RangeError", "too much inside of each other")); }
    m.tick()?;
    if let Val::List(_) | Val::Map(_) = &v {
        for k in m.keys(&v)? {
            let x = revived(m, k.clone(), m.get(&v, &k)?, by, line)?;
            if let (Val::Undefined, Val::Map(o), Val::Str(k)) = (&x, &v, &k) { o.borrow_mut().remove(k); } else { m.set(&v, &k, x)?; }
        }
    }
    m.call_with(by, [k, v], line)
}

fn grouped(m: &Machine, a: &Args) -> Is<Table<Val>> {
    let mut t: Table<Val> = Table::default();
    for (i, x) in m.things(&a.get(0))?.into_iter().enumerate() {
        m.tick()?;
        let k = m.call_with(&a.get(1), [x.clone(), i.into()], a.line)?;
        if let Some(Val::List(l)) = t.get(&k) { l.borrow_mut().push(x); } else { t.set(k, Val::list(vec![x])); }
    }
    Ok(t)
}
fn entries(m: &Machine, v: &Val, to: &mut dyn FnMut(Val, Val) -> Is<()>) -> Is<()> { for k in m.keys(v)? { m.tick()?; let x = m.get(v, &k)?; to(k, x)?; } Ok(()) }

pub fn native(m: &Machine, name: &str, this: Option<&Val>, mut a: Args) -> Is {
    if name.contains(".prototype.") && let Some(v) = on_another(m, name, this.cloned().unwrap_or_default(), std::mem::take(&mut a.all), a.line)? { return Ok(v); }
    if let Some((space, f)) = name.split_once('.') { return inside(m, space, f, a)?.map_or_else(|| type_error(format!("{name} is not a function")), Ok); }
    let x = a.get(0);
    m.weighs(&x)?;
    let text = || m.text_of(&x);
    Ok(match name {
        "String" => if a.is_empty() { "".into() } else { Val::Str(text()?) }, "Number" => if a.is_empty() { 0.into() } else { m.number(&x)?.into() }, "Boolean" => m.truth(x)?.into(),
        "Object" => if x.is_nothing() { Val::map(vec![]) } else { x },
        "Date" => date::text(time::now()).into(),
        "parseInt" => numbers::parse_int(text::trimmed(m, &text()?, true, false)?, m.number(&a.get(1))?).into(), "parseFloat" => numbers::parse_float(text::trimmed(m, &text()?, true, false)?).into(),
        "isNaN" => m.number(&x)?.is_nan().into(), "isFinite" => m.number(&x)?.is_finite().into(),
        "encodeURIComponent" => encode(m, &text()?, "-_.!~*'()")?, "encodeURI" => encode(m, &text()?, "-_.!~*'();/?:@&=+$,#")?, "decodeURIComponent" => decode(m, &text()?, "")?, "decodeURI" => decode(m, &text()?, ";/?:@&=+$,#")?,
        "escape" => { let (s, mut o) = (text()?, String::new()); text::in_parts(m, &s, |p| for c in p.encode_utf16() { let b = (c < 128).then_some(c as u8 as char).filter(|c| c.is_ascii_alphanumeric() || "@*_+-./".contains(*c)); let _ = match b { Some(c) => write!(o, "{c}"), None if c < 256 => write!(o, "%{c:02X}"), None => write!(o, "%u{c:04X}") }; })?; m.text(o)? }
        "unescape" => {
            let (s, mut o) = (text()?, Vec::new());
            m.work(s.len())?;
            let mut rest = &*s;
            while let Some(c) = rest.chars().next() {
                let code = |from: usize, to: usize| rest.get(from..to).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u16::from_str_radix(h, 16).ok()).map(|n| (n, to));
                let found = if rest.starts_with("%u") { code(2, 6) } else if c == '%' { code(1, 3) } else { None };
                match found { Some((n, to)) => { o.push(n); rest = &rest[to..]; } None => { o.extend_from_slice(c.encode_utf16(&mut [0; 2])); rest = &rest[c.len_utf8()..]; } }
            }
            m.text(String::from_utf16_lossy(&o))?
        }
        "btoa" => to_base64(m, &text()?)?, "atob" => from_base64(m, &text()?)?,
        "structuredClone" => copy(m, &x, 0)?,
        "print" => return inside(m, "console", "log", a).map(Option::unwrap_or_default),
        // What is to be done later is done now, after that time.
        "setTimeout" | "setImmediate" | "queueMicrotask" => { if name == "setTimeout" { m.host.rest(m.number(&a.get(1))?.max(0.0))?; } if x.can_be_called() { awaited(m.call(&x, a.all.into_iter().skip(2).collect(), a.line)?)?; } Val::Num(1.0) }
        "setInterval" => return type_error("setInterval would never end here: use a loop that waits"),
        "clearTimeout" | "clearInterval" => Val::Undefined,
        "Map" | "Set" | "Promise" | "WeakMap" | "WeakSet" => return type_error(format!("Constructor {name} requires 'new'")),
        "Math" | "JSON" | "Intl" | "console" | "performance" => return type_error(format!("{name} is not a function: it has {}", can_do(&Val::from(name).as_native()).replace(' ', ", "))),
        n => return make(m, n, a),
    })
}
impl Val { fn as_native(&self) -> Val { if let Val::Str(s) = self { Val::Native(s.clone()) } else { Val::Undefined } } }

/// The functions that stand in something of the language: Math.floor, Object.keys.
fn inside(m: &Machine, space: &str, name: &str, a: Args) -> Is<Option<Val>> {
    m.tick()?;
    let x = a.get(0);
    let text = || m.text_of(&x);
    Ok(Some(match (space, name) {
        ("Math", _) => return numbers::math(m, name, &a),
        ("JSON", "parse") => {
            let t = match &x { Val::Str(s) => s.clone(), Val::List(_) | Val::Map(_) => return Err(Fault::error("SyntaxError", format!("{} is not JSON but what comes out of it: use it as it is", kind_of(&x)))), Val::Undefined => return Err(Fault::error("SyntaxError", "undefined is not valid JSON")), v => m.text_of(v)? };
            m.may_be(t.len())?;
            let v = Reader::read(t.trim_start_matches('\u{feff}'), &mut |_, _| m.tick())?;
            if a.get(1).can_be_called() { revived(m, "".into(), v, &a.get(1), a.line)? } else { v }
        }
        ("JSON", "stringify") => {
            let by = a.get(1);
            let own = by.can_be_called() || matches!(by, Val::List(_));
            let v = if own { picked(m, "".into(), x, &by, a.line, 0)? } else { awaited(x)? };
            let line: String = match a.get(2) { Val::Num(n) => " ".repeat(n.clamp(0.0, 10.0) as usize), Val::Str(s) => s.chars().take(10).collect(), _ => String::new() };
            let mut o = String::new();
            let mut put = |v: &Val, asked: bool| { o.clear(); json::write(v, &mut o, &How::Strict(&line, asked), 0, &mut |len, _| { if len > m.limits.text { return Err(Fault::stop("a text grew too large")); } m.tick() }) };
            if match put(&v, own) { Err(Fault::Short) => put(&picked(m, "".into(), v, &Val::Undefined, a.line, 0)?, true), r => r }? { m.text(o)? } else { Val::Undefined }
        }
        ("Object", "keys" | "getOwnPropertyNames") => m.keys(&x)?.into(),
        ("Object", "values" | "entries") => { let mut all = Row::default(); entries(m, &x, &mut |k, v| { all.push(if name == "values" { v } else { pair(k, v) }); Ok(()) })?; all.into() }
        ("Object", "assign") => { if x.is_nothing() { return type_error("Cannot convert undefined or null to object"); } for from in a.all.iter().skip(1) { if !from.is_nothing() { entries(m, from, &mut |k, v| m.set(&x, &k, v))?; } } x }
        ("Object", "fromEntries") => { let mut t: Table<Rc<str>> = Table::default(); for p in m.things(&x)? { m.tick()?; t.set(m.text_of(&m.get(&p, &0.into())?)?, m.get(&p, &1.into())?); } t.into() }
        ("Object", "freeze") => { match &x { Val::Map(m) => m.borrow_mut().frozen = true, Val::List(l) => l.borrow_mut().more().frozen = true, _ => {} } x } ("Object", "seal") => x, ("Object", "isFrozen" | "isSealed") => match &x { Val::Map(m) => m.borrow().frozen, Val::List(l) => l.borrow().is_frozen(), x => matches!(x, Val::Undefined | Val::Null | Val::Bool(_) | Val::Num(_) | Val::Str(_)) }.into(), ("Object", "is") => { let y = a.get(1); (x.same_key(&y) && !matches!((&x, &y), (Val::Num(a), Val::Num(b)) if a.is_sign_negative() != b.is_sign_negative() && !a.is_nan())).into() }
        ("Object", "create") => Val::map(vec![]),
        ("Object", "hasOwn") => { let k = m.text_of(&a.get(1))?; if let Val::Map(o) = &x { return Ok(Some(o.borrow().has(&k).into())); } m.keys(&x)?.iter().any(|x| x.as_str() == Some(&k)).into() }
        ("Object", "groupBy") => { let mut t: Table<Rc<str>> = Table::default(); for (k, v) in grouped(m, &a)?.iter() { t.set(m.text_of(k)?, v.clone()); } t.into() }
        ("Map", "groupBy") => dict_of(grouped(m, &a)?),
        ("Array", "isArray") => matches!(x, Val::List(_)).into(), ("Array", "of") => a.all.into(),
        ("Array", "from" | "fromAsync") => {
            let all = match &x { Val::Map(_) => { let n = m.number(&x.key("length"))?; let n = if n > 0.0 { n as usize } else { 0 }; if n > m.limits.list { return Err(Fault::error("RangeError", "Invalid array length")); } if let Val::Map(o) = &x && o.borrow().len() == 1 { empty(m, n)? } else { (0..n).map(|i| m.tick().and_then(|_| m.get(&x, &i.into()))).collect::<Is<Row>>()? } } Val::Num(_) | Val::Bool(_) | Val::Func(_) | Val::Date(_) | Val::Regex(_) => Row::default(), v => m.things(v)? };
            let f = a.get(1);
            if matches!(f, Val::Undefined) { all.into() } else if !f.can_be_called() { return type_error(format!("{} is not a function", kind_of(&f))); } else { let often = Often::new(m, &f, a.line); let mut out = Row::default(); out.reserve_exact(all.len()); for (i, v) in all.into_iter().enumerate() { m.tick()?; out.push(often.call([v, i.into()])?); } out.into() }
        }
        ("String", "fromCharCode" | "fromCodePoint") => {
            let units = a.all.iter().map(|v| m.number(v).map(|n| crate::run::int(n) as u32)).collect::<Is<Vec<_>>>()?;
            if units.iter().any(|u| (0xD800..0xE000).contains(u)) { String::from_utf16_lossy(&units.iter().map(|u| *u as u16).collect::<Vec<_>>()) } else { units.iter().map(|u| char::from_u32(*u).unwrap_or('\u{fffd}')).collect::<String>() }.into()
        }
        ("String", "raw") => { let mut o = String::new(); let raw = m.get(&x, &"raw".into())?;
            for (i, t) in m.things(&raw)?.iter().enumerate() { if i > 0 && let Some(v) = a.all.get(i) { m.write_text(v, &mut o)?; } m.write_text(t, &mut o)?; } o.into() }
        ("Number", "isInteger") => matches!(x, Val::Num(n) if n.is_finite() && n.fract() == 0.0).into(), ("Number", "isSafeInteger") => matches!(x, Val::Num(n) if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0).into(), ("Number", "isFinite") => matches!(x, Val::Num(n) if n.is_finite()).into(), ("Number", "isNaN") => matches!(x, Val::Num(n) if n.is_nan()).into(),
        ("Number", "parseInt" | "parseFloat") => return native(m, name, None, a).map(Some),
        ("Date" | "performance", "now") => time::now().into(), ("Date", "parse") => date::parse(&text()?).into(), ("Date", "UTC") => date::from_parts(m, &a, time::from_utc)?.into(),
        ("console", "table") => { match &x { Val::List(_) | Val::Set(_) | Val::Dict(_) => for r in m.things(&x)? { tell(m, "", &[r])?; }, _ => tell(m, "", &[x])? } Val::Undefined }
        ("console", "assert") => { if !m.truth(x)? { tell(m, if a.len() > 1 { "Assertion failed:" } else { "Assertion failed" }, a.all.get(1..).unwrap_or_default())?; } Val::Undefined }
        ("console", "time" | "timeEnd" | "groupEnd" | "count" | "trace") => Val::Undefined,
        ("console", _) if has(can_do(&Val::from(space).as_native()), name) => { let mut all = a.all; for v in &mut all { *v = awaited(std::mem::take(v))?; } tell(m, "", &all)?; Val::Undefined }
        // Everything is waited for where it stands, so a promise is what it came to.
        ("Promise", "all") => looked_at(m.things(&x)?).into_iter().map(|v| m.tick().and_then(|_| awaited(v))).collect::<Is<Row>>()?.into(),
        ("Promise", "allSettled") => m.things(&x)?.into_iter().map(|v| m.tick().map(|_| record(awaited(v)))).collect::<Is<Row>>()?.into(),
        ("Promise", "race") => awaited(looked_at(m.things(&x)?).into_iter().next().unwrap_or_default())?,
        ("Promise", "any") => { for v in m.things(&x)? { if let Ok(v) = awaited(v) { return Ok(Some(v)); } } return Err(Fault::error("AggregateError", "All promises were rejected")); }
        ("Promise", "resolve") => x, ("Promise", "reject") => m.lose(Thrown { value: x, line: a.line }),
        ("RegExp", "escape") => { let mut o = String::new(); text::in_parts(m, &text()?, |p| for c in p.chars() { if "\\^$.*+?()[]{}|/".contains(c) { o.push('\\'); } o.push(c); })?; m.text(o)? }
        ("Intl", _) => return make(m, &format!("Intl.{name}"), a).map(Some),
        ("Error", "captureStackTrace") => Val::Undefined, ("Error", "isError") => x.is_error().into(),
        _ => return Ok(None),
    }))
}
/// Writes values out for whoever wrote the script.
fn tell(m: &Machine, before: &str, all: &[Val]) -> Is<()> {
    let mut o = String::from(before);
    for (i, v) in all.iter().enumerate() { if i > 0 || !o.is_empty() { o.push(' '); } m.tick()?; if let Val::Str(s) = v && s.len() > 1 << 20 { o += crate::value::first(s, 1 << 20); o.push('…'); } else { o += &v.show(&mut || m.tick())?; } m.may_be(o.len())?; }
    m.host.print(o);
    Ok(())
}

/// A pattern from a text as it would stand between / and /.
fn slashed(p: &Rc<str>) -> Rc<str> {
    if p.len() > text::PART { return p.clone(); }
    let (mut o, mut class, mut skip) = (String::with_capacity(p.len()), false, false);
    for c in p.chars() {
        match c { _ if skip => skip = false, '\\' => skip = true, '[' => class = true, ']' => class = false, '/' if !class => o.push('\\'), _ => {} }
        if c == '\n' { o += "\\n"; } else { o.push(c); }
    }
    o.into()
}

/// A list with nothing in its places.
fn empty(m: &Machine, n: usize) -> Is<Row> { let mut all = Row::default(); all.reserve_exact(n); while all.len() < n { let more = (n - all.len()).min(1 << 14); m.work(more * 24)?; let n = all.len() + more; all.resize(n, Val::Undefined); } Ok(all) }

/// new …
pub fn make(m: &Machine, name: &str, a: Args) -> Is {
    let x = a.get(0);
    Ok(match name {
        "Date" => Val::Date(Rc::new(Cell::new(date::make(m, &a)?))),
        "Set" | "WeakSet" => if x.is_nothing() { set_of(m, [])? } else { set_of(m, m.things(&x)?)? },
        "Map" | "WeakMap" => { let mut t = Table::default(); if !x.is_nothing() { for p in m.things(&x)? { m.tick()?; if !matches!(p, Val::List(_) | Val::Map(_)) { return type_error(format!("Iterator value {p} is not an entry object")); } t.set(m.get(&p, &0.into())?, m.get(&p, &1.into())?); } } dict_of(t) }
        "Array" => match (&x, a.len()) { (Val::Num(n), 1) => { if *n < 0.0 || n.fract() != 0.0 || *n > m.limits.list as f64 { return Err(Fault::error("RangeError", "Invalid array length")); } empty(m, *n as usize)?.into() } _ => a.all.into() },
        "Object" | "String" | "Number" | "Boolean" => return native(m, name, None, a),
        "RegExp" => {
            let (p, f) = match &x { Val::Regex(r) => (r.source.clone(), r.flags.clone()), Val::Undefined => ("(?:)".into(), "".into()), v => (slashed(&m.text_of(v)?), "".into()) };
            Val::Regex(Rc::new(m.pattern(if p.is_empty() { "(?:)" } else { &p }, &if matches!(a.get(1), Val::Undefined) { f } else { m.text_of(&a.get(1))? })?))
        }
        "Error" | "TypeError" | "RangeError" | "SyntaxError" | "ReferenceError" | "EvalError" | "URIError" | "AggregateError" => {
            let at = (name == "AggregateError") as usize;
            let e = error_of(name, if matches!(a.get(at), Val::Undefined) { "".into() } else { m.text_of(&a.get(at))? });
            if let Val::Map(t) = &e { if at == 1 { t.borrow_mut().set("errors".into(), m.things(&x)?.into()); } if let Val::Map(o) = a.get(at + 1) && let Some(c) = o.borrow().by("cause") { t.borrow_mut().set("cause".into(), c.clone()); } }
            e
        }
        "Promise" => {
            // The function is run at once, and what it resolves with is the value.
            let came = Rc::new(RefCell::new(None));
            let one = |ok| Val::Object(Rc::new(Kept { came: came.clone(), ok }));
            let r = m.call(&x, vec![one(true), one(false)], a.line).and_then(awaited);
            let came = came.borrow_mut().take();
            match (came, r) { (Some(Ok(v)), _) => v, (Some(Err(value)), _) => m.lose(Thrown { value, line: a.line }), (None, Err(Fault::Thrown(t))) => m.lose(*t), (None, r) => { r?; Val::Undefined } }
        }
        "Intl.NumberFormat" | "Intl.DateTimeFormat" | "Intl.Collator" => Val::Object(Rc::new(Format { kind: name[5..].into(), at: intl::place_of(&x)?, how: a.get(1) })),
        n => return type_error(format!("{n} is not a constructor")),
    })
}

struct Format { kind: String, at: Option<String>, how: Val }
impl Object for Format {
    fn name(&self) -> String { format!("Intl.{}", self.kind) }
    fn get(&self, k: &str) -> Is { Ok(if matches!(k, "format" | "compare") { Val::Object(Rc::new(Format { kind: self.kind.clone(), at: self.at.clone(), how: self.how.clone() })) } else { Val::Undefined }) }
    fn set(&self, _: &str, _: Val) -> Is<()> { type_error("a format cannot be changed") }
    fn call(&self, method: &str, a: Args, m: &Machine) -> Is {
        let x = a.get(0);
        Ok(match (method, &*self.kind) {
            // Its format and compare are often handed over as functions.
            ("format" | "", "NumberFormat") => intl::number(m.number(&x)?, self.at.as_deref(), &self.how)?.into(),
            ("format" | "", "DateTimeFormat") => intl::date(if matches!(x, Val::Undefined) { time::now() } else { m.number(&x)? }, self.at.as_deref(), &self.how, intl::Usual::DayOrAny)?.ok_or_else(|| Fault::error("RangeError", "Invalid time value"))?.into(),
            ("compare" | "", _) => (intl::compare(&m.text_of(&x)?, &m.text_of(&a.get(1))?, self.at.as_deref(), &self.how) as i32).into(),
            ("resolvedOptions", _) => Val::map(vec![("locale", self.at.clone().unwrap_or_else(place::own).into()), ("timeZone", self.how.key("timeZone").as_str().map(str::to_string).or_else(intl::zone).unwrap_or("UTC".into()).into())]),
            (n, _) => return type_error(format!("{} has no method '{n}'", self.name())),
        })
    }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
