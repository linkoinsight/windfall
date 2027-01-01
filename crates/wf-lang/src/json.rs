//! JSON straight from values and into them, as JSON.stringify and JSON.parse have it, and the way a value is told to the model.
use crate::run::Fault;
use crate::table::Table;
use crate::value::{Val, once, write_text};
use std::fmt::Write as _;
use std::rc::Rc;

type Is<T = ()> = Result<T, Fault>;
type Step<'a> = &'a mut dyn FnMut(usize, u32) -> Is;

pub enum How<'a> {
    /// JSON.stringify, with what stands before each line once for every level, or "" for one line, and whether every toJSON was asked already. If
    /// not, the first one that is met ends it with Fault::Short: scripts are not called while a list is being gone through.
    Strict(&'a str, bool),
    /// As it is told: undefined, NaN, sets, dates and patterns as what they are.
    Shown,
}

/// False when there is nothing to write: JSON leaves out undefined and functions. `step` is asked before each thing.
pub fn write(v: &Val, out: &mut String, how: &How, depth: u32, step: Step) -> Is<bool> {
    step(out.len(), depth)?;
    let shown = matches!(how, How::Shown);
    if depth > if shown { 60 } else { 600 } { if shown { out.push('…'); return Ok(true); } return Err(Fault::error("RangeError", "Maximum call stack size exceeded: too much inside of each other for JSON")); }
    let done = match v {
        Val::List(l) => once(l, || put(v, out, how, depth, step)),
        Val::Map(m) => once(m, || put(v, out, how, depth, step)),
        Val::Set(s) | Val::Dict(s) => once(s, || put(v, out, how, depth, step)),
        _ => return put(v, out, how, depth, step),
    };
    match done {
        Some(r) => r,
        None if shown => { out.push('…'); Ok(true) }
        None => Err(Fault::error("TypeError", "Converting circular structure to JSON")),
    }
}
fn put(v: &Val, out: &mut String, how: &How, depth: u32, step: Step) -> Is<bool> {
    let shown = matches!(how, How::Shown);
    let by = if let How::Strict(by, _) = how { *by } else { "" };
    let line = |out: &mut String, n: u32| if !by.is_empty() { out.push('\n'); for _ in 0..n { out.push_str(by); } };
    match v {
        Val::Undefined | Val::Func(_) | Val::Native(_) if !shown => return Ok(false),
        Val::Func(f) => { let _ = write!(out, "[function {}]", f.func.name); }
        Val::Native(n) => { let _ = write!(out, "[function {n}]"); }
        Val::Str(s) if s.len() < PART => quote(s, out),
        Val::Str(s) => {
            let mut left = &**s;
            // Growing bit by bit would copy all of it again and again.
            out.reserve(s.len() + s.len() / 8 + 2);
            out.push('"');
            while !left.is_empty() {
                let mut n = PART.min(left.len());
                while !left.is_char_boundary(n) { n += 1; }
                let (part, rest) = left.split_at(n);
                escape(part, out);
                step(out.len(), depth)?;
                left = rest;
            }
            out.push('"');
        }
        Val::Num(n) if !n.is_finite() && !shown => out.push_str("null"),
        Val::List(l) => {
            let l = l.borrow();
            out.push('[');
            for (i, v) in l.iter().enumerate() { if i > 0 { out.push(','); } line(out, depth + 1); if !write(v, out, how, depth + 1, step)? { out.push_str("null"); } }
            if !l.is_empty() { line(out, depth); }
            out.push(']');
        }
        Val::Map(_) if matches!(how, How::Strict(_, false)) && v.key("toJSON").can_be_called() => return Err(Fault::Short),
        Val::Map(_) if shown && v.is_error() => quote(&v.to_string(), out),
        Val::Map(m) => {
            let (error, mut any) = (v.is_error(), false);
            out.push('{');
            for (k, v) in m.borrow().iter() {
                if error && is_of_error(k) { continue; }
                let before = out.len();
                if any { out.push(','); }
                line(out, depth + 1);
                quote(k, out);
                out.push(':');
                if !by.is_empty() { out.push(' '); }
                if write(v, out, how, depth + 1, step)? { any = true; } else { out.truncate(before); }
            }
            if any { line(out, depth); }
            out.push('}');
        }
        Val::Date(d) => match wf_base::time::iso(d.get()) { Some(t) => quote(&t, out), None => out.push_str(if shown { "Invalid Date" } else { "null" }) },
        Val::Set(s) if shown => { out.push_str("Set ["); for (i, (k, _)) in s.borrow().iter().enumerate() { if i > 0 { out.push(','); } write(k, out, how, depth + 1, step)?; } out.push(']'); }
        Val::Dict(s) if shown => { out.push_str("Map {"); for (i, (k, v)) in s.borrow().iter().enumerate() { if i > 0 { out.push(','); } write(k, out, how, depth + 1, step)?; out.push(':'); write(v, out, how, depth + 1, step)?; } out.push('}'); }
        Val::Set(_) | Val::Dict(_) | Val::Regex(_) if !shown => out.push_str("{}"),
        Val::Object(o) if !shown => quote(&o.name(), out),
        v => write_text(v, out, depth, step)?,
    }
    Ok(true)
}

/// What an error has that nobody sees who goes through it.
pub fn is_of_error(key: &str) -> bool { matches!(key, "name" | "message" | "stack" | "cause" | "line") }

/// Of a long text so much is written or read between two steps.
const PART: usize = 1 << 13;
pub fn quote(s: &str, out: &mut String) { out.push('"'); escape(s, out); out.push('"'); }
fn escape(s: &str, out: &mut String) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let to = match b { b'"' => "\\\"", b'\\' => "\\\\", b'\n' => "\\n", b'\r' => "\\r", b'\t' => "\\t", 8 => "\\b", 12 => "\\f", 0..0x20 => "", _ => continue };
        out.push_str(&s[from..i]);
        if to.is_empty() { let _ = write!(out, "\\u{b:04x}"); } else { out.push_str(to); }
        from = i + 1;
    }
    out.push_str(&s[from..]);
}

pub struct Reader<'a> { s: &'a str, i: usize, names: Table<Rc<str>>, step: Step<'a> }

impl<'a> Reader<'a> {
    pub fn read(s: &'a str, step: Step<'a>) -> Is<Val> {
        let mut r = Reader { s, i: 0, names: Table::default(), step };
        let v = r.value(0)?;
        if r.next()?.is_some() { return r.wrong("more stands after the end"); }
        Ok(v)
    }
    fn wrong<T>(&self, why: &str) -> Is<T> {
        let near: String = self.s[self.i.min(self.s.len())..].chars().take(20).collect();
        Err(Fault::error("SyntaxError", if near.is_empty() { format!("{why}: the JSON ends too early") } else { format!("{why} in JSON at position {}: {near}", self.i) }))
    }
    /// The next byte that is no space, not taken.
    fn next(&mut self) -> Is<Option<u8>> { let b = self.s.as_bytes(); while matches!(b.get(self.i), Some(b' ' | b'\t' | b'\r' | b'\n')) { self.i += 1; if self.i & (PART - 1) == 0 { (self.step)(0, 0)?; } } Ok(b.get(self.i).copied()) }
    fn word(&mut self, w: &str, v: Val) -> Is<Val> { if self.s.as_bytes()[self.i..].starts_with(w.as_bytes()) { self.i += w.len(); Ok(v) } else { self.wrong("not a value") } }

    fn value(&mut self, depth: u32) -> Is<Val> {
        (self.step)(0, depth)?;
        if depth > 600 { return self.wrong("too much inside of each other"); }
        match self.next()? {
            Some(b'"') => Ok(self.text()?.into()),
            Some(b'[') => {
                self.i += 1;
                let mut all = Vec::new();
                if self.next()? == Some(b']') { self.i += 1; return Ok(all.into()); }
                loop {
                    all.push(self.value(depth + 1)?);
                    match self.next()? { Some(b',') => self.i += 1, Some(b']') => { self.i += 1; return Ok(all.into()); } _ => return self.wrong("a comma or ] was expected") }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut all: Table<Rc<str>> = Table::default();
                if self.next()? == Some(b'}') { self.i += 1; return Ok(all.into()); }
                loop {
                    if self.next()? != Some(b'"') { return self.wrong("a name in \" was expected"); }
                    let k = self.text()?;
                    let k = if k.len() <= 40 && self.names.len() < 1000 { self.names.one(&k) } else { k.into() };
                    if self.next()? != Some(b':') { return self.wrong("a : was expected"); }
                    self.i += 1;
                    let v = self.value(depth + 1)?;
                    all.set(k, v);
                    match self.next()? { Some(b',') => self.i += 1, Some(b'}') => { self.i += 1; return Ok(all.into()); } _ => return self.wrong("a comma or } was expected") }
                }
            }
            Some(b't') => self.word("true", true.into()), Some(b'f') => self.word("false", false.into()), Some(b'n') => self.word("null", Val::Null),
            Some(b'-' | b'0'..=b'9') => {
                // No number is as long as that, and a stop is not heard here.
                let b = &self.s.as_bytes()[..self.s.len().min(self.i + 65_536)];
                let (from, mut i) = (self.i, self.i + (b[self.i] == b'-') as usize);
                let digits = |i: &mut usize| { let was = *i; while b.get(*i).is_some_and(u8::is_ascii_digit) { *i += 1; } *i > was };
                let zero = b.get(i) == Some(&b'0');
                let was = i;
                let mut ok = digits(&mut i) && !(zero && i > was + 1);
                if b.get(i) == Some(&b'.') { i += 1; ok &= digits(&mut i); }
                if matches!(b.get(i), Some(b'e' | b'E')) { i += 1; if matches!(b.get(i), Some(b'-' | b'+')) { i += 1; } ok &= digits(&mut i); }
                match self.s[from..i].parse() { Ok(n) if ok => { self.i = i; Ok(Val::Num(n)) } _ => self.wrong("not a number") }
            }
            _ => self.wrong("not a value"),
        }
    }

    fn text(&mut self) -> Is<String> {
        let b = self.s.as_bytes();
        self.i += 1;
        let mut out = String::new();
        let mut next = self.i + PART;
        loop {
            if self.i >= next { next = self.i + PART; (self.step)(0, 0)?; }
            let from = self.i;
            while !matches!(b.get(self.i), None | Some(b'"' | b'\\' | 0..0x20)) { self.i += 1; if self.i & (PART - 1) == 0 { (self.step)(0, 0)?; } }
            out.push_str(&self.s[from..self.i]);
            match b.get(self.i) {
                Some(b'"') => { self.i += 1; return Ok(out); }
                Some(b'\\') => {
                    let c = b.get(self.i + 1).copied().unwrap_or(0);
                    self.i += 2;
                    match c {
                        b'n' => out.push('\n'), b't' => out.push('\t'), b'r' => out.push('\r'), b'b' => out.push('\u{8}'), b'f' => out.push('\u{c}'), b'"' | b'\\' | b'/' => out.push(c as char),
                        b'u' => {
                            let hex = |at: usize| b.get(at..at + 4).and_then(|h| h.iter().try_fold(0, |n, c| (*c as char).to_digit(16).map(|d| n * 16 + d)));
                            let Some(first) = hex(self.i) else { self.i -= 2; return self.wrong("\\u needs four digits") };
                            self.i += 4;
                            let mut code = first;
                            if (0xD800..0xDC00).contains(&first) && b.get(self.i..self.i + 2) == Some(b"\\u") && let Some(second) = hex(self.i + 2).filter(|s| (0xDC00..0xE000).contains(s)) { code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00); self.i += 6; }
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => { self.i -= 2; return self.wrong("\\ stands before something that has no meaning"); }
                    }
                }
                None => return self.wrong("a text without its last quote"),
                Some(_) => return self.wrong("a line break or the like inside of a text"),
            }
        }
    }
}
