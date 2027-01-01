//! A small JSON of our own. The order of the keys is kept, numbers are whole when they are written so,
//! and [`PartialString`] reads one text field of an object while the object is still being written.
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

static NOTHING: Json = Json::Null;

impl Json {
    pub fn map() -> Json { Json::Map(Vec::new()) }

    /// The value with that key, or null. Never panics, so that answers from outside can be walked freely.
    pub fn get(&self, key: &str) -> &Json {
        match self { Json::Map(m) => m.iter().find(|(k, _)| k == key).map_or(&NOTHING, |(_, v)| v), _ => &NOTHING }
    }
    /// Walks "a.b.0.c". A number is a place in a list.
    pub fn at(&self, path: &str) -> &Json {
        path.split('.').fold(self, |j, p| match j { Json::List(l) => p.parse::<usize>().ok().and_then(|i| l.get(i)).unwrap_or(&NOTHING), _ => j.get(p) })
    }
    pub fn has(&self, key: &str) -> bool { matches!(self, Json::Map(m) if m.iter().any(|(k, _)| k == key)) }
    pub fn is_null(&self) -> bool { matches!(self, Json::Null) }
    pub fn str(&self) -> Option<&str> { if let Json::Str(s) = self { Some(s) } else { None } }
    /// The text, or "" when it is something else.
    pub fn text(&self) -> &str { self.str().unwrap_or("") }
    pub fn bool(&self) -> Option<bool> { if let Json::Bool(b) = self { Some(*b) } else { None } }
    pub fn is_true(&self) -> bool { self.bool() == Some(true) }
    pub fn int(&self) -> Option<i64> {
        match self { Json::Int(i) => Some(*i), Json::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => Some(*n as i64), _ => None }
    }
    pub fn num(&self) -> Option<f64> { match self { Json::Int(i) => Some(*i as f64), Json::Num(n) => Some(*n), _ => None } }
    pub fn list(&self) -> &[Json] { if let Json::List(l) = self { l } else { &[] } }
    pub fn entries(&self) -> &[(String, Json)] { if let Json::Map(m) = self { m } else { &[] } }

    /// Sets a key, in its old place when it is there already. A value that is no map becomes one.
    pub fn set(&mut self, key: &str, value: impl Into<Json>) -> &mut Json {
        if !matches!(self, Json::Map(_)) { *self = Json::map(); }
        let Json::Map(m) = self else { unreachable!() };
        let value = value.into();
        match m.iter_mut().find(|(k, _)| k == key) { Some((_, v)) => *v = value, None => m.push((key.into(), value)) }
        self
    }
    pub fn with(mut self, key: &str, value: impl Into<Json>) -> Json { self.set(key, value); self }
    /// Like [`Json::with`], and nothing at all when there is no value.
    pub fn with_some(self, key: &str, value: Option<impl Into<Json>>) -> Json { match value { Some(v) => self.with(key, v), None => self } }
    pub fn remove(&mut self, key: &str) -> Option<Json> {
        let Json::Map(m) = self else { return None };
        m.iter().position(|(k, _)| k == key).map(|i| m.remove(i).1)
    }

    pub fn parse(text: &str) -> Result<Json, JsonError> {
        let mut p = Parser { b: text.as_bytes(), s: text, i: 0, depth: 0 };
        p.space();
        let v = p.value()?;
        p.space();
        if p.i < p.b.len() { return Err(p.wrong("more after the end")); }
        Ok(v)
    }

    /// As people write settings by hand: with remarks (// and /* */) and a comma too many.
    pub fn parse_loose(text: &str) -> Result<Json, JsonError> {
        let (b, mut out, mut i, mut from) = (text.as_bytes(), Vec::with_capacity(text.len()), 0, 0);
        while i < b.len() {
            match b[i] {
                b'"' => { i += 1; while i < b.len() && b[i] != b'"' { i += 1 + (b[i] == b'\\') as usize; } i = (i + 1).min(b.len()); }
                b'/' if matches!(b.get(i + 1), Some(b'/' | b'*')) => {
                    out.extend_from_slice(&b[from..i]);
                    let end = if b[i + 1] == b'/' { "\n" } else { "*/" };
                    i = text[i + 2..].find(end).map_or(b.len(), |n| i + 2 + n + end.len() - (end == "\n") as usize);
                    from = i;
                }
                b']' | b'}' => {
                    out.extend_from_slice(&b[from..i]);
                    while out.last().is_some_and(u8::is_ascii_whitespace) { out.pop(); }
                    if out.last() == Some(&b',') { out.pop(); }
                    from = i;
                    i += 1;
                }
                _ => i += 1,
            }
        }
        out.extend_from_slice(&b[from..]);
        Json::parse(&String::from_utf8_lossy(&out))
    }

    /// With line breaks and two spaces for each level, for files that people open.
    pub fn pretty(&self) -> String { let mut out = String::new(); self.write(&mut out, Some(0)); out }

    fn write(&self, out: &mut String, level: Option<usize>) {
        let line = |out: &mut String, l: usize| { out.push('\n'); for _ in 0..l { out.push_str("  "); } };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => { let _ = write!(out, "{i}"); }
            Json::Num(n) if !n.is_finite() => out.push_str("null"),
            Json::Num(n) if (1e-6..1e21).contains(&n.abs()) || *n == 0.0 => { let _ = write!(out, "{}", if *n == 0.0 { 0.0 } else { *n }); }
            Json::Num(n) => { let _ = write!(out, "{n:e}"); }
            Json::Str(s) => write_str(out, s),
            Json::List(l) => {
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    if let Some(n) = level { line(out, n + 1); }
                    v.write(out, level.map(|n| n + 1));
                }
                if let (Some(n), false) = (level, l.is_empty()) { line(out, n); }
                out.push(']');
            }
            Json::Map(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    if let Some(n) = level { line(out, n + 1); }
                    write_str(out, k);
                    out.push_str(if level.is_some() { ": " } else { ":" });
                    v.write(out, level.map(|n| n + 1));
                }
                if let (Some(n), false) = (level, m.is_empty()) { line(out, n); }
                out.push('}');
            }
        }
    }
}

/// One line, as it goes over a pipe.
impl std::fmt::Display for Json {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { let mut out = String::new(); self.write(&mut out, None); f.write_str(&out) }
}

pub fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            // U+2028 and 2029 end a line for some readers of one message a line.
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '\u{7f}' => { let _ = write!(out, "\\u{:04x}", c as u32); }
            c => out.push(c),
        }
    }
    out.push('"');
}

macro_rules! from { ($($t:ty => $f:expr),* $(,)?) => { $(impl From<$t> for Json { fn from(v: $t) -> Json { #[allow(clippy::redundant_closure_call)] ($f)(v) } })* } }
from! {
    bool => Json::Bool, i64 => Json::Int, i32 => |v| Json::Int(v as i64), u32 => |v| Json::Int(v as i64), u64 => |v| Json::Int(v as i64), usize => |v| Json::Int(v as i64),
    f64 => Json::Num, String => Json::Str, &String => |v: &String| Json::Str(v.clone()), &str => |v: &str| Json::Str(v.into()), Vec<Json> => Json::List,
}
impl<T: Into<Json>> From<Option<T>> for Json { fn from(v: Option<T>) -> Json { v.map_or(Json::Null, Into::into) } }
impl<T: Into<Json> + Clone> From<&[T]> for Json { fn from(v: &[T]) -> Json { Json::List(v.iter().cloned().map(Into::into).collect()) } }

/// `obj! { "a": 1, "b": "two" }`
#[macro_export]
macro_rules! obj { ($($k:literal : $v:expr),* $(,)?) => { $crate::json::Json::Map(vec![$(($k.to_string(), $crate::json::Json::from($v))),*]) } }
/// `arr![1, "two"]`
#[macro_export]
macro_rules! arr { ($($v:expr),* $(,)?) => { $crate::json::Json::List(vec![$($crate::json::Json::from($v)),*]) } }

#[derive(Debug, Clone, PartialEq)]
pub struct JsonError { pub at: usize, pub why: &'static str }
impl std::fmt::Display for JsonError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{} at byte {}", self.why, self.at) } }
impl std::error::Error for JsonError {}

struct Parser<'a> { b: &'a [u8], s: &'a str, i: usize, depth: u32 }

impl Parser<'_> {
    fn wrong(&self, why: &'static str) -> JsonError { JsonError { at: self.i, why } }
    fn space(&mut self) { while matches!(self.b.get(self.i), Some(b' ' | b'\t' | b'\r' | b'\n')) { self.i += 1; } }
    fn word(&mut self, w: &str, v: Json) -> Result<Json, JsonError> { if self.b[self.i..].starts_with(w.as_bytes()) { self.i += w.len(); Ok(v) } else { Err(self.wrong("not a value")) } }

    fn value(&mut self) -> Result<Json, JsonError> {
        match self.b.get(self.i) {
            Some(b'n') => self.word("null", Json::Null),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'"') => self.string().map(Json::Str),
            Some(b'[') => {
                self.deeper()?;
                let mut l = Vec::new();
                if !self.ends(b']') { loop { self.space(); l.push(self.value()?); if self.next_or(b']')? { break; } } }
                self.depth -= 1;
                Ok(Json::List(l))
            }
            Some(b'{') => {
                self.deeper()?;
                let mut m: Vec<(String, Json)> = Vec::new();
                if !self.ends(b'}') {
                    loop {
                        self.space();
                        if self.b.get(self.i) != Some(&b'"') { return Err(self.wrong("a key was expected")); }
                        let k = self.string()?;
                        self.space();
                        if self.b.get(self.i) != Some(&b':') { return Err(self.wrong("a colon was expected")); }
                        self.i += 1;
                        self.space();
                        let v = self.value()?;
                        // The last one counts, as in every browser.
                        match m.iter_mut().take(200).find(|(have, _)| *have == k) { Some((_, old)) => *old = v, None => m.push((k, v)) }
                        if self.next_or(b'}')? { break; }
                    }
                }
                self.depth -= 1;
                Ok(Json::Map(m))
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.wrong("not a value")),
            None => Err(self.wrong("ended too early")),
        }
    }

    fn deeper(&mut self) -> Result<(), JsonError> { self.i += 1; self.depth += 1; if self.depth > 200 { Err(self.wrong("too deep")) } else { Ok(()) } }
    fn ends(&mut self, close: u8) -> bool { self.space(); if self.b.get(self.i) == Some(&close) { self.i += 1; true } else { false } }
    /// True at the end, false when another one comes.
    fn next_or(&mut self, close: u8) -> Result<bool, JsonError> {
        self.space();
        match self.b.get(self.i) { Some(b',') => { self.i += 1; Ok(false) } Some(c) if *c == close => { self.i += 1; Ok(true) } Some(_) => Err(self.wrong("a comma was expected")), None => Err(self.wrong("ended too early")) }
    }

    fn number(&mut self) -> Result<Json, JsonError> {
        let from = self.i;
        while matches!(self.b.get(self.i), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) { self.i += 1; }
        let t = &self.s[from..self.i];
        if !t.contains(['.', 'e', 'E']) && let Ok(i) = t.parse::<i64>() { return Ok(Json::Int(i)); }
        t.parse::<f64>().map(Json::Num).map_err(|_| JsonError { at: from, why: "not a number" })
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let from = self.i;
            while !matches!(self.b.get(self.i), None | Some(b'"' | b'\\')) { self.i += 1; }
            out.push_str(&self.s[from..self.i]);
            match self.b.get(self.i) {
                None => return Err(self.wrong("a text without an end")),
                Some(b'"') => { self.i += 1; return Ok(out); }
                _ => match escape(&self.b[self.i..]) {
                    Escape::Is(c, n) => { out.push(c); self.i += n; }
                    Escape::More => return Err(self.wrong("a text without an end")),
                    Escape::Wrong => return Err(self.wrong("not an escape")),
                },
            }
        }
    }
}

enum Escape { Is(char, usize), More, Wrong }

/// What begins with a backslash: the character and how many bytes it took.
fn escape(b: &[u8]) -> Escape {
    let hex = |at: usize| -> Option<Result<u32, ()>> { b.get(at..at + 4).map(|h| std::str::from_utf8(h).ok().and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or(())) };
    let c = match b.get(1) {
        None => return Escape::More,
        Some(b'n') => '\n', Some(b't') => '\t', Some(b'r') => '\r', Some(b'b') => '\u{8}', Some(b'f') => '\u{c}',
        Some(b'"') => '"', Some(b'\\') => '\\', Some(b'/') => '/',
        Some(b'u') => {
            let Some(first) = hex(2) else { return Escape::More };
            let Ok(first) = first else { return Escape::Wrong };
            if !(0xD800..0xE000).contains(&first) { return Escape::Is(char::from_u32(first).unwrap_or('\u{fffd}'), 6); }
            if first >= 0xDC00 { return Escape::Is('\u{fffd}', 6); }
            // The first half of a pair. Without its second half it is nothing.
            match (b.get(6), b.get(7)) { (None, _) | (Some(b'\\'), None) => return Escape::More, (Some(b'\\'), Some(b'u')) => {} _ => return Escape::Is('\u{fffd}', 6) }
            return match hex(8) {
                None => Escape::More,
                Some(Ok(second)) if (0xDC00..0xE000).contains(&second) => Escape::Is(char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)).unwrap_or('\u{fffd}'), 12),
                _ => Escape::Is('\u{fffd}', 6),
            };
        }
        _ => return Escape::Wrong,
    };
    Escape::Is(c, 2)
}

/// Reads one text field at the top of an object while the object comes in pieces, so that what stands in it can be used before the
/// one who writes it has finished. Everything else in the object is passed over.
pub struct PartialString { key: String, raw: Vec<u8>, i: usize, state: At, depth: u32, last: String, out: String }

#[derive(PartialEq, Clone, Copy)]
enum At { Outside, InKeyOrValue, InWanted, Done }

impl PartialString {
    pub fn new(key: &str) -> Self { Self { key: key.into(), raw: Vec::new(), i: 0, state: At::Outside, depth: 0, last: String::new(), out: String::new() } }
    /// All of the field that has come so far.
    pub fn so_far(&self) -> &str { &self.out }
    pub fn is_done(&self) -> bool { self.state == At::Done }

    /// Takes the next piece and gives what it added to the field.
    pub fn push(&mut self, piece: &str) -> &str {
        let before = self.out.len();
        self.raw.extend_from_slice(piece.as_bytes());
        while self.i < self.raw.len() && self.state != At::Done {
            let c = self.raw[self.i];
            match self.state {
                At::Outside => {
                    self.i += 1;
                    match c {
                        b'{' | b'[' => { self.depth += 1; self.last.clear(); }
                        b'}' | b']' => { self.depth = self.depth.saturating_sub(1); self.last.clear(); }
                        b',' => self.last.clear(),
                        b'"' if self.depth == 1 && self.last == format!("{}\u{0}", self.key) => self.state = At::InWanted,
                        b'"' => { self.last.clear(); self.state = At::InKeyOrValue; }
                        b':' => self.last.push('\u{0}'),
                        _ => {}
                    }
                }
                At::InKeyOrValue | At::InWanted => {
                    let wanted = self.state == At::InWanted;
                    match c {
                        b'"' => { self.i += 1; self.state = if wanted { At::Done } else { At::Outside }; }
                        b'\\' => match escape(&self.raw[self.i..]) {
                            Escape::Is(ch, n) => { if wanted { self.out.push(ch) } else { self.last.push(ch) } self.i += n; }
                            Escape::More => break,
                            Escape::Wrong => self.i += 2,
                        },
                        _ => {
                            let n = match c { 0..0x80 => 1, 0xC0..0xE0 => 2, 0xE0..0xF0 => 3, _ => 4 };
                            let Some(ch) = self.raw.get(self.i..self.i + n) else { break };
                            let ch = std::str::from_utf8(ch).unwrap_or("\u{fffd}");
                            if wanted { self.out.push_str(ch) } else { self.last.push_str(ch) }
                            self.i += n;
                        }
                    }
                }
                At::Done => {}
            }
        }
        &self.out[before..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let j = obj! { "a": 1, "b": -2.5, "text": "å \"quoted\" \\ \n 😀", "list": arr![true, Json::Null, "x"], "empty": Json::map() };
        assert_eq!(Json::parse(&j.to_string()).unwrap(), j);
        assert_eq!(Json::parse(&j.pretty()).unwrap(), j);
    }

    #[test]
    fn order_and_paths_hold() {
        let j = Json::parse(r#" {"z":[{"k":7}],"a":{"b":"c"}} "#).unwrap();
        assert_eq!((j.at("z.0.k").int(), j.at("a.b").text(), j.at("z.4.k").is_null()), (Some(7), "c", true));
        assert_eq!(j.to_string(), r#"{"z":[{"k":7}],"a":{"b":"c"}}"#);
    }

    #[test]
    fn escapes_and_pairs() {
        assert_eq!(Json::parse(r#""\ud83d\ude00\u00e5\/\t""#).unwrap().text(), "😀å/\t");
        assert_eq!(Json::parse(r#""\ud83dx""#).unwrap().text(), "\u{fffd}x");
    }

    #[test]
    fn what_is_wrong_is_told_and_never_panics() {
        for t in ["", "{", "[1,", "{\"a\"}", "tru", "\"\\u12", "1 2", "{\"a\":1,}", "-", "\"\\x\"", "[1 2]"] { assert!(Json::parse(t).is_err(), "{t}"); }
        assert!(Json::parse(&"[".repeat(5000)).is_err());
    }

    #[test]
    fn whole_numbers_stay_whole() {
        assert_eq!(Json::parse("9007199254740993").unwrap().to_string(), "9007199254740993");
        assert_eq!(Json::parse("1e3").unwrap().int(), Some(1000));
        assert_eq!(Json::parse("99999999999999999999").unwrap().num(), Some(1e20));
    }

    #[test]
    fn a_field_is_read_while_it_is_written_wherever_it_is_cut() {
        let whole = r#"{"why":"a \"script\": no","n":[1,{"script":"inner"}],"script":"open(\"Pain\u0074\")\nclick(\"Spar\u00e5 😀 \ud83d\ude00\")","x":1}"#;
        let want = Json::parse(whole).unwrap().get("script").text().to_string();
        for size in 1..12 {
            let mut p = PartialString::new("script");
            let mut got = String::new();
            let chars: Vec<char> = whole.chars().collect();
            for piece in chars.chunks(size) { got.push_str(p.push(&piece.iter().collect::<String>())); }
            assert_eq!((got.as_str(), p.is_done()), (want.as_str(), true), "pieces of {size}");
        }
    }
}
