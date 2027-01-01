//! Whether a function the assistant wrote may be kept, to run by itself one day when nobody reads it first.
//!
//! It is read with wf-lang and walked once. What is not known to be harmless is refused, never the other way round:
//! - a name is one the function has made itself before that line, one the language has, or one that is allowed, and an allowed one is only called, never handed on;
//! - what is called is called by its name, so that nothing hides what it is;
//! - what is pressed is a name, a gap, or what `find` and the like gave: never a number or a place, which mean something else tomorrow.
//!
//! That is more than is needed for most of what could go wrong, and costs little: the assistant is told how to write it, or does it itself the next time too.
use std::rc::Rc;
use wf_lang::ast::*;
use wf_lang::is_known;

/// What a value can be, as far as it can be seen without running anything.
#[derive(Debug, Clone, Copy, PartialEq)]
enum What { /** A text that is no number of a control in disguise. */ Text, /** A text, and nobody has seen which: it can be said and typed, and not pressed. */ Seen, Texts, Number, /** Something on the screen, or several. */ Found, Fun, /** Yes, no, nothing, or something the function put together itself. */ Plain, Unknown }
use What::*;

type Is<T = What> = Result<T, String>;

/// Names of whatever can turn a text into something that runs, or lead from one thing to everything there is.
const NEVER: [&str; 15] = ["Function", "eval", "global", "globalThis", "window", "self", "root", "process", "require", "import", "module", "exports", "arguments", "this", "super"];
const NEVER_OF: [&str; 14] = ["constructor", "prototype", "__proto__", "__defineGetter__", "__defineSetter__", "__lookupGetter__", "__lookupSetter__", "call", "apply", "bind", "callee", "caller", "eval", "Function"];
/// What these are given is said, written or waited for, and not pressed.
const NOT_PRESSED: [&str; 9] = ["say", "done", "show", "key", "rest", "sleep", "wait", "waitFor", "facts"];
/// These only look, whatever they are asked of.
const SEEKS: [&str; 6] = ["find", "findAll", "has", "exists", "text", "look"];
const OPTIONS: [&str; 24] = ["double", "right", "hold", "keys", "gone", "all", "picture", "in", "into", "kind", "name", "text", "nth", "seconds", "timeout", "times", "amount", "clear", "replace", "enter", "submit", "button", "direction", "exact"];
const NUMBERED: [&str; 6] = ["hold", "nth", "seconds", "timeout", "times", "amount"];
/// What of Math's gives a number, whatever it is given.
const MATHS: [&str; 24] = ["abs", "ceil", "floor", "round", "trunc", "sign", "max", "min", "sqrt", "cbrt", "pow", "hypot", "exp", "log", "log2", "log10", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "random"];
const AREA: [&str; 8] = ["x", "y", "w", "h", "width", "height", "left", "top"];
/// Methods that call what they are given with one after the other of what they have.
const EACH: [&str; 10] = ["map", "filter", "forEach", "find", "findIndex", "findLast", "findLastIndex", "some", "every", "flatMap"];
/// Those that call it with something else, and those that may be given a function and may not.
const CALLS: [&str; 5] = ["reduce", "reduceRight", "then", "catch", "finally"];
const MAY_CALL: [&str; 10] = ["sort", "toSorted", "replace", "replaceAll", "from", "fromAsync", "groupBy", "getOrInsertComputed", "parse", "stringify"];
const PUTS_IN: [&str; 8] = ["push", "unshift", "splice", "fill", "set", "add", "getOrInsert", "getOrInsertComputed"];
/// What may be asked of something that is perhaps not the language's own: to look at it or go through it. A thing on the screen or a workbook can have a
/// `replace`, a `delete` or a `sort` of its own, and that would be another one than the language's.
pub(crate) const ONLY_LOOKS: [&str; 63] = ["at", "concat", "entries", "every", "filter", "find", "findIndex", "findLast", "findLastIndex", "flat", "flatMap", "forEach", "includes", "indexOf", "join", "keys", "lastIndexOf", "map", "reduce", "reduceRight", "slice", "some", "toSorted", "toReversed", "values", "has", "get",
    "then", "catch", "finally", "toString", "toLocaleString", "valueOf", "trim", "trimStart", "trimEnd", "toLowerCase", "toUpperCase", "toLocaleLowerCase", "toLocaleUpperCase", "split", "startsWith", "endsWith", "match", "matchAll", "search", "charAt", "charCodeAt", "substring", "substr", "padStart", "padEnd", "localeCompare", "normalize", "toFixed",
    "getTime", "getDay", "getDate", "getMonth", "getFullYear", "getHours", "getMinutes", "toISOString"];
const LATER: [&str; 4] = ["setTimeout", "setInterval", "setImmediate", "queueMicrotask"];
const LONGEST: usize = 4000;
const DEEPEST: u32 = 120;

/// Whether something of the language's calls what it is given: no, perhaps, perhaps but never the first (`Array.from(all, f)`), or the first of it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Asks { No, Maybe, MaybeLater, First }

struct Walk<'a> { allowed: &'a dyn Fn(&str) -> bool, names: Vec<(Rc<str>, What)>, /** Every name that is used and not made, for the gaps to keep away from. */ free: Vec<Rc<str>>, deep: u32 }

/// Its text without what stands around it, the names of its parameters, and the names it uses that it did not make. `Err` says why it cannot be kept, in a line the assistant understands.
pub(crate) fn read(source: &str, allowed: &dyn Fn(&str) -> bool) -> Result<(String, Vec<String>, Vec<String>), String> {
    let n = source.chars().count();
    if n > LONGEST { return Err(format!("the function is {n} letters, and {LONGEST} is the most")); }
    let all = wf_lang::parse(source).map_err(|e| format!("the function cannot be read: line {}: {}", e.line, e.why))?;
    let mut all = all.iter().filter(|s| !matches!(s.kind, Kind::Empty));
    let f = match (all.next().map(|s| &s.kind), all.next()) { (Some(Kind::Expr(Expr::Func(f)) | Kind::Func(f)), None) => f, _ => return Err("give one function and nothing else, such as x => open(x)".into()) };
    let params: Option<Vec<Rc<str>>> = f.params.iter().map(|(p, d)| match (p, d) { (Pattern::Name(n), None) => Some(n.clone()), _ => None }).collect();
    let (Some(params), None) = (params, &f.rest) else { return Err("its parameters are plain names, one for each gap in the words".into()) };
    for (i, p) in params.iter().enumerate() { if params.iter().take(i).any(|q| q == p) { return Err(format!("two of its parameters are called {p}")); } }
    let mut w = Walk { allowed, names: params.iter().map(|p| (p.clone(), Text)).collect(), free: Vec::new(), deep: 0 };
    w.stmts(&f.body)?;
    Ok((f.source().unwrap_or(source.trim()).to_string(), params.iter().map(|p| p.to_string()).collect(), w.free.iter().map(|p| p.to_string()).collect()))
}

fn text(s: &str) -> What { if s.contains(['[', ']']) { Seen } else { Text } }
/// What it is when it is one of the two.
fn both(a: What, b: What) -> What { match (a, b) { (a, b) if a == b => a, (Text, Found) | (Found, Text) => Found, (Text, Texts) | (Texts, Text) => Texts, (Text | Seen, Text | Seen) => Seen, _ => Unknown } }

fn with(op: Op, a: What, b: What) -> What {
    match op {
        Op::Add => match (a, b) { (Number, Number) => Number, (Text | Number, Text | Number) => Text, (Text | Seen, _) | (_, Text | Seen) => Seen, _ => Unknown },
        Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Pow | Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr | Op::UShr => Number,
        Op::And | Op::Or | Op::Else => if a == Fun || b == Fun { Unknown } else { both(a, b) },
        _ => Plain,
    }
}

impl Walk<'_> {
    fn own(&self, n: &str) -> Option<What> { self.names.iter().rev().find(|(m, _)| **m == *n).map(|(_, w)| *w) }
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Is<T>) -> Is<T> {
        if self.deep >= DEEPEST { return Err("the function has too many brackets inside of each other".into()); }
        self.deep += 1;
        let r = f(self);
        self.deep -= 1;
        r
    }
    /// Each name once: a second one of the same name could be the first with something else in it, for whoever remembers the first.
    fn new_name(&mut self, n: &Rc<str>, what: What) -> Is<()> {
        if self.own(n).is_some() { return Err(format!("the name {n} is made twice: give the second another name")); }
        // A function is there before its line, and what was taken for the one everybody knows was this one.
        if self.free.contains(n) { return Err(format!("the name {n} is used before it is made: give what is made here another name")); }
        self.names.push((n.clone(), what));
        Ok(())
    }
    /// What is made inside is gone after it.
    fn inside<T>(&mut self, f: impl FnOnce(&mut Self) -> Is<T>) -> Is<T> { let n = self.names.len(); let r = self.deeper(f); self.names.truncate(n); r }

    fn make(&mut self, p: &Pattern, what: What) -> Is<()> {
        match p {
            Pattern::Name(n) => self.new_name(n, what)?,
            Pattern::List(all, rest) => {
                let one = match what { Found => Found, Texts => Text, _ => Unknown };
                for (p, d) in all.iter().flatten() { let is = if let Some(d) = d { both(one, self.expr(d)?) } else { one }; self.make(p, is)?; }
                if let Some(r) = rest { self.make(r, if what == Texts || what == Found { what } else { Unknown })?; }
            }
            Pattern::Map(all, rest) => {
                for (k, p, d) in all { self.key(k, 0)?; if let Some(d) = d { self.expr(d)?; } self.make(p, Unknown)?; }
                if let Some(r) = rest { self.new_name(r, Unknown)?; }
            }
            Pattern::Place(_) => return Err("it changes something it did not make: use const and new names".into()),
        }
        Ok(())
    }
    fn may(&self, n: &str, line: Line) -> Is<()> { if NEVER_OF.contains(&n) { Err(format!("line {line}: \"{n}\" cannot be used in something that is kept")) } else { Ok(()) } }

    // ---- statements

    /// One after the other: a name is known only after the line that makes it, so that nothing of the same name is meant by it before.
    fn stmts(&mut self, all: &[Stmt]) -> Is<()> { for s in all { self.stmt(s)?; } Ok(()) }
    fn block(&mut self, b: &Block) -> Is<()> { self.inside(|w| w.stmts(&b.all)) }
    fn decl(&mut self, kind: Decl, all: &[(Pattern, Option<Expr>)]) -> Is<()> {
        // It reaches out of the brackets it stands in.
        if kind == Decl::Var { return Err("use const or let instead of var".into()); }
        for (p, value) in all {
            let is = match value { Some(v) => self.expr(v)?, None => Unknown };
            // What may become something else later is not known to be a function.
            self.make(p, if is == Fun && kind != Decl::Const { Unknown } else { is })?;
        }
        Ok(())
    }
    fn stmt(&mut self, s: &Stmt) -> Is<()> {
        self.deeper(|w| match &s.kind {
            Kind::Expr(e) | Kind::Throw(e) => w.expr(e).map(|_| ()),
            Kind::Decl(kind, all) => w.decl(*kind, all),
            Kind::Func(f) => {
                // It is there outside of the brackets too, in some of what runs JavaScript.
                if is_known(&f.name) || (w.allowed)(&f.name) { return Err(format!("line {}: {} is something here already: give the function another name", s.line, f.name)); }
                w.func(f, &[])?;
                w.new_name(&f.name, Fun)
            }
            Kind::If(c, a, b) => { w.expr(c)?; w.inside(|w| w.stmt(a))?; if let Some(b) = b { w.inside(|w| w.stmt(b))?; } Ok(()) }
            Kind::For(head, body) => w.inside(|w| {
                match &**head {
                    Head::Three(a, b, c, _) => {
                        if let Some(a) = a { w.stmt(a)?; }
                        if let Some(b) = b { w.expr(b)?; }
                        if let Some(c) = c { w.expr(c)?; }
                    }
                    Head::Each(is_of, Some(Decl::Const | Decl::Let), p, over) => { let is = match w.expr(over)? { Texts if *is_of => Text, Found if *is_of => Found, _ => Unknown }; w.make(p, is)?; }
                    Head::Each(..) => return Err(format!("line {}: write for (const one of all)", s.line)),
                }
                w.stmt(body)
            }),
            Kind::While(c, body) => { w.expr(c)?; w.inside(|w| w.stmt(body)) }
            Kind::DoWhile(body, c) => { w.inside(|w| w.stmt(body))?; w.expr(c).map(|_| ()) }
            Kind::Block(b) => w.block(b),
            Kind::Return(e) => { if let Some(e) = e { w.expr(e)?; } Ok(()) }
            Kind::Label(_, s) => w.stmt(s),
            Kind::Try(t) => {
                w.block(&t.body)?;
                if let Some((p, b)) = &t.caught { w.inside(|w| { if let Some(p) = p { w.make(p, Unknown)?; } w.stmts(&b.all) })?; }
                if let Some(b) = &t.last { w.block(b)?; }
                Ok(())
            }
            // One case can be jumped over, with the names it makes.
            Kind::Switch(e, all) => { w.expr(e)?; for c in all { if let Some(e) = &c.when { w.expr(e)?; } w.inside(|w| w.stmts(&c.body))?; } Ok(()) }
            Kind::Break(_) | Kind::Continue(_) | Kind::Empty => Ok(()),
        })
    }
    /// A function of its own inside of it. `given`: what its parameters will be, where that is known.
    fn func(&mut self, f: &Func, given: &[What]) -> Is {
        self.inside(|w| {
            for (i, (p, d)) in f.params.iter().enumerate() { if let Some(d) = d { w.expr(d)?; } w.make(p, if d.is_some() { Unknown } else { given.get(i).copied().unwrap_or(Unknown) })?; }
            if let Some(r) = &f.rest { w.make(r, Unknown)?; }
            w.stmts(&f.body)
        })?;
        Ok(Fun)
    }

    // ---- values

    /// The name of a member, when it stands there as it is.
    fn key<'k>(&mut self, k: &'k Expr, line: Line) -> Is<Option<&'k str>> {
        match k {
            Expr::Str(s) => { self.may(s, line)?; Ok(Some(s)) }
            Expr::Num(_) => Ok(None),
            k => if self.expr(k)? == Number { Ok(None) } else { Err(format!("line {line}: a name in [ ] is reckoned when it runs, and what it will be cannot be seen. Write it with a dot")) },
        }
    }
    fn expr(&mut self, e: &Expr) -> Is { self.deeper(|w| w.value(e)) }
    fn value(&mut self, e: &Expr) -> Is {
        Ok(match e {
            Expr::Undefined | Expr::Null | Expr::Bool(_) | Expr::Regex(_) => Plain,
            Expr::Num(_) => Number,
            Expr::Str(s) => text(s),
            Expr::Template(texts, all) => self.template(texts, all)?,
            Expr::Tagged(f, texts, all, line) => {
                let is_raw = matches!(&**f, Expr::Member(o, k, ..) if matches!(&**o, Expr::Name(n) if &*n.text == "String" && self.own("String").is_none()) && matches!(&**k, Expr::Str(k) if &**k == "raw"));
                if !is_raw { return Err(format!("line {line}: only String.raw may stand before a text in ` `")); }
                self.template(&texts.1, all)?
            }
            Expr::Name(n) => match self.own(&n.text) {
                Some(is) => is,
                None if matches!(&*n.text, "NaN" | "Infinity") => Number,
                None => { self.known(&n.text, n.line)?; return Err(format!("line {}: {} is handed on here without being called; call it where it is needed", n.line, n.text)); }
            },
            Expr::List(all) => {
                let mut is = Vec::new();
                for i in all { match i { Item::One(e) => { let one = self.expr(e)?; is.push(if one == Texts || one == Number { Plain } else { one }); } Item::Spread(e) => is.push(match self.expr(e)? { Texts => Text, Found => Found, _ => Unknown }) } }
                if is.contains(&Fun) { Unknown } else if !is.is_empty() && is.iter().all(|w| *w == Found) { Found } else if !is.is_empty() && is.iter().all(|w| *w == Text) { Texts } else { Plain }
            }
            Expr::Map(all) => { for p in all { match p { Prop::Pair(k, v) => { self.key(k, 0)?; self.expr(v)?; } Prop::Spread(e) => { self.expr(e)?; } } } Plain }
            Expr::Func(f) => self.func(f, &[])?,
            Expr::Unary(op, e, line) => {
                if *op == Un::Delete { return Err(format!("line {line}: delete cannot be used in something that is kept")); }
                let is = self.expr(e)?;
                match op { Un::Neg | Un::Plus | Un::BitNot => Number, Un::Await => is, _ => Plain }
            }
            Expr::Count(_, _, to, line) => { self.changes(to, Number, *line)?; Number }
            Expr::Binary(..) => self.binary(e)?,
            Expr::If(c, a, b) => { self.expr(c)?; let a = self.expr(a)?; let b = self.expr(b)?; if a == Fun || b == Fun { Unknown } else { both(a, b) } }
            Expr::Assign(op, to, v, line) => {
                let is = self.expr(v)?;
                let Target::Expr(to) = &**to else { return Err(format!("line {line}: make new names with const instead")) };
                let is = match (op, to) { (None, _) => is, (Some(op), Expr::Name(n)) => with(*op, self.own(&n.text).unwrap_or(Unknown), is), _ => Unknown };
                self.changes(to, is, *line)?;
                is
            }
            Expr::Member(o, k, _, line) => self.member(o, k, *line)?,
            Expr::Call(f, args, _, line) => self.call(f, args, *line)?,
            Expr::Chain(e) => self.expr(e)?,
            Expr::New(f, args, line) => {
                match &**f { Expr::Name(n) if self.own(&n.text).is_none() && matches!(&*n.text, "Date" | "Map" | "Set" | "Array" | "Error" | "TypeError" | "RangeError") => {} _ => return Err(format!("line {line}: only new Date, Map, Set, Array and Error can be used in something that is kept")) }
                for a in args { let (Item::One(e) | Item::Spread(e)) = a; self.expr(e)?; }
                Plain
            }
            Expr::Seq(all) => { let mut is = Plain; for e in all { is = self.expr(e)?; } is }
        })
    }
    fn template(&mut self, texts: &[Rc<str>], all: &[Expr]) -> Is {
        let mut is = if texts.iter().any(|t| text(t) == Seen) { Seen } else { Text };
        for e in all { if !matches!(self.expr(e)?, Text | Number) { is = Seen; } }
        Ok(is)
    }
    /// a + b + c + … is as deep as it is long, and is walked from its end instead of into itself.
    fn binary(&mut self, e: &Expr) -> Is {
        let (mut e, mut right) = (e, Vec::new());
        while let Expr::Binary(op, a, b, ..) = e { right.push((*op, &**b)); e = a; }
        let mut is = self.expr(e)?;
        for (op, b) in right.into_iter().rev() {
            let b = self.expr(b)?;
            is = with(op, is, b);
        }
        Ok(is)
    }
    /// Something is given another value. Only what the function has made, and no name becomes another sort of thing than it was made as.
    fn changes(&mut self, to: &Expr, is: What, line: Line) -> Is<()> {
        let why = || Err(format!("line {line}: only names the function made itself can be changed, and only to the same sort of thing. Make a new name with const"));
        match to {
            Expr::Name(n) => match self.own(&n.text) { Some(was) if is != Fun && (was == is || was == Unknown) => Ok(()), _ => why() },
            // Only right in something it put together itself: further in may be something that is known to be a list of texts by another name.
            Expr::Member(o, k, ..) => { self.key(k, line)?; match &**o { Expr::Name(n) if self.own(&n.text) == Some(Plain) && is != Fun => Ok(()), _ => why() } }
            _ => why(),
        }
    }
    fn member(&mut self, o: &Expr, k: &Expr, line: Line) -> Is {
        if let Some(space) = self.space(o) { return match self.key(k, line)? { Some(k) if matches!(space, "Math" | "Number") && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') => Ok(Number), _ => Err(format!("line {line}: what {space} has can only be called here")) }; }
        let of = self.expr(o)?;
        Ok(match (self.key(k, line)?, of) { (None, Texts) => Text, (None, Found) => Found, (Some("length" | "size"), Text | Seen | Texts) => Number, _ => Unknown })
    }
    /// `Math`, `JSON` and the like, when that is what stands there.
    fn space<'e>(&self, o: &'e Expr) -> Option<&'e str> { match o { Expr::Name(n) if self.own(&n.text).is_none() && is_known(&n.text) && !NEVER.contains(&&*n.text) && !matches!(&*n.text, "NaN" | "Infinity") => Some(&n.text), _ => None } }
    /// A name it did not make: the language has it, or it is allowed.
    fn known(&mut self, n: &Rc<str>, line: Line) -> Is<()> {
        if NEVER.contains(&&**n) { return Err(format!("line {line}: {n} cannot be used in something that is kept")); }
        if !self.free.contains(n) { self.free.push(n.clone()); }
        if is_known(n) || (self.allowed)(n) { Ok(()) } else { Err(format!("line {line}: {n} is not something that may run by itself when nobody reads it first. Do that yourself each time, and leave it out of what is learned")) }
    }

    fn call(&mut self, f: &Expr, args: &[Item], line: Line) -> Is {
        match f {
            Expr::Name(n) => match self.own(&n.text) {
                Some(Fun) => { for a in args { let (Item::One(e) | Item::Spread(e)) = a; self.expr(e)?; } Ok(Unknown) }
                Some(_) => Err(format!("line {line}: what {} will be when it is called cannot be seen", n.text)),
                None => {
                    self.known(&n.text, line)?;
                    if (self.allowed)(&n.text) { return self.act(&n.text, args, false, line); }
                    if LATER.contains(&&*n.text) { return self.given(args, Asks::First, &[], line).map(|_| Plain); }
                    let is = self.given(args, Asks::No, &[], line)?;
                    Ok(match &*n.text { "String" | "encodeURIComponent" | "encodeURI" if matches!(is.first(), Some(Text | Number)) => Text, "String" | "encodeURIComponent" | "encodeURI" => Seen, "Number" | "parseInt" | "parseFloat" => Number, "Boolean" | "isNaN" | "isFinite" | "print" => Plain, _ => Unknown })
                }
            },
            Expr::Member(o, k, _, _) => {
                let Some(m) = self.key(k, line)? else { return Err(format!("line {line}: what is called has to be called by its name")) };
                let dotted = format!(".{m}");
                if let Some(space) = self.space(o) {
                    if !is_known(&dotted) || CALLS.contains(&m) { return Err(format!("line {line}: {space} has no {m}")); }
                    let is = self.given(args, if ["from", "fromAsync", "groupBy", "parse", "stringify"].contains(&m) { Asks::MaybeLater } else if MAY_CALL.contains(&m) || EACH.contains(&m) || CALLS.contains(&m) { Asks::Maybe } else { Asks::No }, &[], line)?;
                    if m == "assign" && is.first() != Some(&Plain) { return Err(format!("line {line}: only something made here can be changed")); }
                    return Ok(match (space, m) { ("Math", m) if MATHS.contains(&m) => Number, ("Date", "now") | ("Number", "parseInt" | "parseFloat") => Number, ("String", "raw") => Unknown, ("console", _) => Plain, ("Array", "of") if is.iter().all(|w| *w == Text) => Texts, _ => Unknown });
                }
                let of = self.expr(o)?;
                let (is_ours, is_allowed) = (is_known(&dotted), (self.allowed)(m));
                if !is_ours && !is_allowed { return Err(format!("line {line}: .{m}() is not something that may run by itself when nobody reads it first")); }
                let is_theirs = matches!(of, Found | Unknown);
                if is_theirs || !is_ours {
                    let why = || Err(format!("line {line}: what .{m}() is done to cannot be seen before it runs. Find it by its name first, find(\"…\").{m}(), or make a text of it, String(…).{m}()"));
                    // The same word can be a method of a list and something done on the screen: all.find(w => w.title == "x"), w.find("Save").
                    if is_allowed && !(is_ours && matches!(args.first(), Some(Item::One(Expr::Func(_))))) {
                        if !is_theirs || of == Unknown && !SEEKS.contains(&m) { return why(); }
                        let is = self.act(m, args, EACH.contains(&m), line)?;
                        return Ok(if of == Found { is } else { Unknown });
                    }
                    if !ONLY_LOOKS.contains(&m) { return why(); }
                }
                let one = match of { Found => Found, Texts => Text, _ => Unknown };
                let (asks, gives): (Asks, &[What]) = if EACH.contains(&m) { (Asks::First, match one { Found => &[Found, Number], Text => &[Text, Number], _ => &[] }) } else if CALLS.contains(&m) { (Asks::First, &[]) } else if MAY_CALL.contains(&m) { (Asks::Maybe, if m.ends_with("ort") || m == "toSorted" { &[one, one] } else { &[] }) } else { (Asks::No, &[]) };
                let gives = gives.to_vec();
                let is = self.given(args, asks, &gives, line)?;
                // A list of texts stays one, by whatever name it is reached.
                if PUTS_IN.contains(&m) && !(of == Plain || of == Texts && is.iter().all(|w| *w == one)) { return Err(format!("line {line}: .{m}() puts something in a list that is not known to be made here, or not of the same sort")); }
                Ok(match (of, m) {
                    (Text | Seen, "trim" | "trimStart" | "trimEnd" | "toLowerCase" | "toUpperCase" | "toLocaleLowerCase" | "toLocaleUpperCase" | "toString") => of,
                    (Number, "toString" | "toFixed") => Text,
                    (Text | Seen, "replace" | "replaceAll" | "slice" | "substring" | "substr" | "padStart" | "padEnd" | "repeat" | "concat" | "charAt" | "normalize") | (_, "join" | "toLocaleString" | "toISOString" | "toLocaleDateString" | "toLocaleTimeString" | "toDateString" | "toTimeString") if of != Texts || is.iter().any(|w| *w != Text) => Seen,
                    (Texts, "at" | "find" | "findLast" | "pop" | "shift") => Text,
                    (Texts, "join") if is.iter().all(|w| *w == Text) => Text,
                    (Found, "at" | "find" | "findLast") => Found,
                    (Texts, "sort" | "reverse") | (Texts | Found, "filter" | "slice" | "toSorted" | "toReversed") => of,
                    (Text | Seen | Texts, "indexOf" | "lastIndexOf" | "findIndex" | "findLastIndex" | "charCodeAt" | "search") => Number,
                    (_, "includes" | "startsWith" | "endsWith" | "some" | "every" | "test" | "has" | "forEach") => Plain,
                    _ => Unknown,
                })
            }
            // Written and called on the spot.
            Expr::Func(f) => { let mut is = Vec::new(); for a in args { let (Item::One(e) | Item::Spread(e)) = a; is.push(if matches!(a, Item::Spread(_)) { self.expr(e)?; Unknown } else { self.expr(e)? }); } let is: Vec<What> = is.into_iter().map(|w| if w == Fun { Unknown } else { w }).collect(); self.func(f, &is)?; Ok(Unknown) }
            _ => Err(format!("line {line}: what is called has to be called by its name")),
        }
    }
    /// What a function of the language's is given. A function in it stands there itself or has a name of its own; nowhere where one may be called is something that could be one.
    fn given(&mut self, args: &[Item], asks: Asks, gives: &[What], line: Line) -> Is<Vec<What>> {
        let mut all = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let is = match a {
                Item::One(Expr::Func(f)) => self.func(f, gives)?,
                Item::One(e) => self.expr(e)?,
                Item::Spread(e) => { self.expr(e)?; if asks == Asks::No { Plain } else { Unknown } }
            };
            // A thing on the screen can be called too, and what comes of that nobody knows.
            if asks == Asks::First && i == 0 && is != Fun || asks != Asks::No && matches!(is, Unknown | Found) && !(asks == Asks::MaybeLater && i == 0 && matches!(a, Item::One(_))) { return Err(format!("line {line}: what is called there cannot be seen. Write the function where it is used, such as all.filter(one => …)")); }
            all.push(is);
        }
        Ok(all)
    }
    /// Something done or seen on the screen. `may_call`: a list has the same, and calls what it is given.
    fn act(&mut self, f: &str, args: &[Item], may_call: bool, line: Line) -> Is {
        for (i, a) in args.iter().enumerate() {
            let Item::One(e) = a else { return Err(format!("line {line}: write out what {f} is given")) };
            if let Expr::Map(all) = e { if f == "set" && i == 0 { self.fields(all, line)?; } else { self.options(f, all, line)?; } continue; }
            let is = self.expr(e)?;
            let is_fine = match is {
                Text | Texts => true,
                Found => !may_call || i > 0,
                Fun => f == "waitFor",
                Number => i > 0 || NOT_PRESSED.contains(&f),
                Plain => matches!(e, Expr::Undefined | Expr::Null | Expr::Bool(_)),
                // Said, written down or waited for, it is what it is. What is typed is seen by the person, and an address made of what nobody sees is not.
                Seen | Unknown => i == 0 && (NOT_PRESSED.contains(&f) || f == "type" && matches!(args.get(1), None | Some(Item::One(Expr::Map(_))))) || i == 1 && f == "set",
            };
            if !is_fine {
                return Err(match is {
                    Number => format!("line {line}: {f} is given a number, and what has that number or stands at that place is something else tomorrow. Say what it is called"),
                    _ => format!("line {line}: what {f} is given here cannot be seen before it runs, and it may be a place or a number, which are something else tomorrow. Give it a text, a gap of the words, or what find gave"),
                });
            }
        }
        Ok(match f { "look" | "find" | "findAll" | "windows" | "waitFor" | "pointed" | "open" | "focus" => Found, "has" | "exists" => Plain, "text" | "selection" => Seen, _ => Unknown })
    }
    /// set({ "First name": x, Newsletter: true }): what each is called, and what it is to be.
    fn fields(&mut self, all: &[Prop], line: Line) -> Is<()> {
        for p in all {
            let Prop::Pair(Expr::Str(k), v) = p else { return Err(format!("line {line}: write out what is set, each with its name")) };
            if text(k) != Text || self.expr(v)? == Fun { return Err(format!("line {line}: what is set in \"{k}\" cannot be kept: give what it is called, and a text, a number or true or false")); }
        }
        Ok(())
    }
    fn options(&mut self, f: &str, all: &[Prop], line: Line) -> Is<()> {
        for p in all {
            let Prop::Pair(Expr::Str(k), v) = p else { return Err(format!("line {line}: write out what {f} is given, each with its name")) };
            let is_area = f == "place" && AREA.contains(&&**k);
            if !is_area && !OPTIONS.contains(&&**k) { return Err(if AREA.contains(&&**k) { format!("line {line}: {f} is given a place, and something else stands there tomorrow. Say what it is called") } else { format!("line {line}: {f} has no \"{k}\" that can be kept") }); }
            let is = self.expr(v)?;
            if !match is { Text | Texts | Found => !is_area, Number => is_area || NUMBERED.contains(&&**k), Plain => matches!(v, Expr::Bool(_) | Expr::Undefined | Expr::Null), _ => false } { return Err(format!("line {line}: \"{k}\" has to be a name or a text that can be seen here{}", if NUMBERED.contains(&&**k) { ", or a number" } else { "" })); }
        }
        Ok(())
    }
}
