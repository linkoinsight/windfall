//! What a PDF is made of: numbered objects, found through a list at its end, or by looking for them when that list is broken.
//! Everything in it may be wrong or meant to harm, so nothing is followed twice, and there is an end to what is unpacked.
use crate::zip::{self, inflate_zlib};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use wf_base::stop::Stop;
use windows::Win32::Security::Cryptography::*;

/// So much is unpacked of one file, all parts together.
const MOST: usize = 1 << 30;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Obj { #[default] Nil, Yes(bool), Num(f64), Text(Rc<[u8]>), Name(Rc<str>), List(Rc<Vec<Obj>>), Map(Rc<Vec<(Rc<str>, Obj)>>), /** What it says of itself, and where its bytes are. */ Stream(Rc<Vec<(Rc<str>, Obj)>>, usize), Ref(u32) }
impl Obj {
    pub fn num(&self) -> Option<f64> { if let Obj::Num(n) = self { Some(*n) } else { None } }
    pub fn int(&self) -> Option<usize> { self.num().filter(|n| *n >= 0.0 && *n < 1e15).map(|n| n as usize) }
    pub fn name(&self) -> &str { if let Obj::Name(n) = self { n } else { "" } }
    pub fn list(&self) -> &[Obj] { if let Obj::List(l) = self { l } else { &[] } }
    pub fn bytes(&self) -> &[u8] { if let Obj::Text(t) = self { t } else { &[] } }
    pub fn raw(&self, key: &str) -> &Obj { match self { Obj::Map(m) | Obj::Stream(m, _) => m.iter().find(|e| &*e.0 == key).map_or(&Obj::Nil, |e| &e.1), _ => &Obj::Nil } }
    pub fn is_nil(&self) -> bool { *self == Obj::Nil }
}

pub enum Token<'a> { Obj(Obj), Word(&'a [u8]), End }
pub struct Lex<'a> { pub b: &'a [u8], pub i: usize }
fn is_blank(c: u8) -> bool { matches!(c, 0 | 9 | 10 | 12 | 13 | 32) }
fn is_mark(c: u8) -> bool { matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }
pub fn hex(b: &[u8]) -> Vec<u8> {
    let mut d = b.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len() / 2);
    while let Some(a) = d.next() { out.push(a << 4 | d.next().unwrap_or(0)); }
    out
}
impl<'a> Lex<'a> {
    pub fn blanks(&mut self) { while let Some(&c) = self.b.get(self.i) { if is_blank(c) { self.i += 1; } else if c == b'%' { while self.b.get(self.i).is_some_and(|c| !matches!(c, 10 | 13)) { self.i += 1; } } else { break; } } }
    pub fn next(&mut self) -> Token<'a> { self.at(0) }
    pub fn obj(&mut self) -> Obj { if let Token::Obj(o) = self.next() { o } else { Obj::Nil } }
    pub fn word(&mut self, w: &[u8]) -> bool { let was = self.i; if matches!(self.next(), Token::Word(x) if x == w) { return true; } self.i = was; false }
    fn at(&mut self, deep: u32) -> Token<'a> {
        self.blanks();
        let b = self.b;
        let Some(&c) = b.get(self.i) else { return Token::End };
        let from = self.i;
        self.i += 1;
        match c {
            b'/' => {
                while b.get(self.i).is_some_and(|c| !is_blank(*c) && !is_mark(*c)) { self.i += 1; }
                let n = &b[from + 1..self.i];
                Token::Obj(Obj::Name(if n.contains(&b'#') { let mut o = Vec::new(); let mut k = 0; while let Some(&c) = n.get(k) { if c == b'#' && n.len() > k + 2 { o.extend(hex(&n[k + 1..k + 3])); k += 3; } else { o.push(c); k += 1; } } String::from_utf8_lossy(&o).into() } else { String::from_utf8_lossy(n).into() }))
            }
            b'(' => {
                let (mut out, mut open) = (Vec::new(), 1);
                while let Some(&c) = b.get(self.i) {
                    self.i += 1;
                    match c {
                        b'(' => open += 1,
                        b')' => { open -= 1; if open == 0 { break; } }
                        b'\\' => {
                            let Some(&e) = b.get(self.i) else { break };
                            self.i += 1;
                            match e {
                                b'n' => out.push(10), b'r' => out.push(13), b't' => out.push(9), b'b' => out.push(8), b'f' => out.push(12),
                                b'\r' => if b.get(self.i) == Some(&10) { self.i += 1; }, b'\n' => {}
                                b'0'..=b'7' => { let mut v = (e - b'0') as u32; for _ in 0..2 { match b.get(self.i) { Some(d @ b'0'..=b'7') => { v = v * 8 + (d - b'0') as u32; self.i += 1; } _ => break } } out.push(v as u8); }
                                e => out.push(e),
                            }
                            continue;
                        }
                        _ => {}
                    }
                    out.push(c);
                }
                Token::Obj(Obj::Text(out.into()))
            }
            b'<' if b.get(self.i) == Some(&b'<') => {
                self.i += 1;
                let all = self.until(b'>', deep);
                let mut all = all.into_iter();
                let mut m = Vec::new();
                while let Some(k) = all.next() { if let Obj::Name(k) = k { m.push((k, all.next().unwrap_or_default())); } }
                Token::Obj(Obj::Map(m.into()))
            }
            b'<' => { while b.get(self.i).is_some_and(|c| *c != b'>') { self.i += 1; } self.i = (self.i + 1).min(b.len()); Token::Obj(Obj::Text(hex(&b[from..self.i]).into())) }
            b'[' => Token::Obj(Obj::List(self.until(b']', deep).into())),
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                while b.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'.' | b'-')) { self.i += 1; }
                let (mut v, mut part, mut minus) = (0f64, 0f64, false);
                for c in &b[from..self.i] { match c { b'-' => minus = true, b'.' => if part == 0.0 { part = 1.0; }, b'0'..=b'9' => { v = v * 10.0 + (c - b'0') as f64; part *= 10.0; } _ => {} } }
                if part > 1.0 { v /= part; }
                Token::Obj(Obj::Num(if minus { -v } else { v }))
            }
            c if is_mark(c) => { if c == b'>' && b.get(self.i) == Some(&b'>') { self.i += 1; } Token::Word(&b[from..from + 1]) }
            _ => {
                while b.get(self.i).is_some_and(|c| !is_blank(*c) && !is_mark(*c)) { self.i += 1; }
                match &b[from..self.i] { b"true" => Token::Obj(Obj::Yes(true)), b"false" => Token::Obj(Obj::Yes(false)), b"null" => Token::Obj(Obj::Nil), w => Token::Word(w) }
            }
        }
    }
    fn until(&mut self, end: u8, deep: u32) -> Vec<Obj> {
        let mut all = Vec::new();
        if deep > 80 { self.i = self.b.len(); return all; }
        loop {
            match self.at(deep + 1) {
                Token::End => break,
                Token::Obj(o) => all.push(o),
                Token::Word(b"R") => { all.pop(); let n = all.pop().and_then(|n| n.int()).unwrap_or(0); all.push(Obj::Ref(n as u32)); }
                Token::Word(w) if w[0] == end => break,
                // The end of what is around it: this one was never closed.
                Token::Word(b"endobj" | b"stream" | b"endstream") => { self.i -= 6; break; }
                Token::Word(_) => {}
            }
        }
        all
    }
}

#[derive(Clone, Copy)]
enum Place { Gone, At(usize), /** In a stream of many, at that place in it. */ In(u32) }
type Many = Rc<(Vec<u8>, Vec<(u32, usize)>)>;
enum Lock { Rc4, Aes, Aes256, Open }

pub struct Pdf<'a> {
    b: &'a [u8], pub stop: &'a Stop,
    places: RefCell<HashMap<u32, Place>>, known: RefCell<HashMap<u32, Obj>>, many: RefCell<HashMap<u32, Many>>, asked: RefCell<HashSet<u32>>,
    end: RefCell<Obj>, searched: Cell<bool>, spent: Cell<usize>, key: Option<(Lock, Vec<u8>)>,
}
fn find(b: &[u8], w: &[u8], from: usize) -> Option<usize> { let first = *w.first()?; let mut i = from; loop { i += b.get(i..)?.iter().position(|c| *c == first)?; if b[i..].starts_with(w) { return Some(i); } i += 1; } }

impl<'a> Pdf<'a> {
    pub fn open(b: &'a [u8], stop: &'a Stop) -> Result<Pdf<'a>, String> {
        let from = find(&b[..b.len().min(2048)], b"%PDF-", 0).ok_or("It is not a PDF.")?;
        let b = &b[from..];
        let mut p = Pdf { b, stop, places: Default::default(), known: Default::default(), many: Default::default(), asked: Default::default(), end: Default::default(), searched: Cell::new(false), spent: Cell::new(0), key: None };
        let tail = b.len().saturating_sub(2048);
        let at = (tail..b.len()).rev().find(|i| b[*i..].starts_with(b"startxref")).and_then(|i| Lex { b, i: i + 9 }.obj().int());
        if let Some(at) = at { p.lists(at); }
        if !matches!(p.key(&p.end(), "Root"), Obj::Map(_)) { p.search(); }
        let lock = p.key(&p.end(), "Encrypt");
        if !lock.is_nil() { p.key = Some(p.unlock(&lock).ok_or("It is locked with a password.")?); p.known.borrow_mut().clear(); p.many.borrow_mut().clear(); }
        Ok(p)
    }
    /// The lists of where everything is, from the newest to the oldest.
    fn lists(&self, at: usize) {
        let (mut todo, mut seen) = (vec![at], HashSet::new());
        while let Some(at) = todo.pop() {
            if at >= self.b.len() || !seen.insert(at) || seen.len() > 2000 { continue; }
            let mut l = Lex { b: self.b, i: at };
            let end = if l.word(b"xref") {
                loop {
                    let was = l.i;
                    let (Some(from), Some(n)) = (l.obj().int(), l.obj().int()) else { l.i = was; break };
                    for k in 0..n.min(self.b.len() / 10) {
                        let (Some(at), Some(_)) = (l.obj().int(), l.obj().int()) else { break };
                        let Token::Word(w) = l.next() else { break };
                        self.places.borrow_mut().entry((from + k) as u32).or_insert(if w == b"n" && at > 0 { Place::At(at) } else { Place::Gone });
                    }
                }
                if !l.word(b"trailer") { continue; }
                l.obj()
            } else {
                let Some((_, o)) = self.object(at) else { continue };
                let data = self.data(&o, None);
                let w: Vec<usize> = o.raw("W").list().iter().map(|w| w.int().unwrap_or(0).min(8)).collect();
                let &[a, b, c] = &w[..] else { continue };
                let size = a + b + c;
                if size == 0 { continue; }
                let index: Vec<usize> = o.raw("Index").list().iter().filter_map(Obj::int).collect();
                let index = if index.len() < 2 { vec![0, usize::MAX] } else { index };
                let mut rows = data.chunks_exact(size);
                let number = |r: &[u8]| r.iter().fold(0usize, |n, c| n << 8 | *c as usize);
                for two in index.as_chunks::<2>().0 {
                    for k in 0..two[1] {
                        let Some(r) = rows.next() else { break };
                        let x = number(&r[a..a + b]);
                        self.places.borrow_mut().entry(two[0].wrapping_add(k) as u32).or_insert(match if a == 0 { 1 } else { number(&r[..a]) } { 1 => Place::At(x), 2 => Place::In(x as u32), _ => Place::Gone });
                    }
                }
                o
            };
            for k in ["Prev", "XRefStm"] { if let Some(at) = end.raw(k).int() { todo.push(at); } }
            self.merge(&end);
        }
    }
    fn end(&self) -> Obj { self.end.borrow().clone() }
    /// The newest word counts.
    fn merge(&self, o: &Obj) {
        let (Obj::Map(m) | Obj::Stream(m, _)) = o else { return };
        let mut end = self.end.borrow_mut();
        let mut all = if let Obj::Map(m) = &*end { m.to_vec() } else { Vec::new() };
        for (k, v) in m.iter().filter(|(k, _)| matches!(&**k, "Root" | "Encrypt" | "ID")) { if !all.iter().any(|a| a.0 == *k) { all.push((k.clone(), v.clone())); } }
        *end = Obj::Map(all.into());
    }
    /// The list was broken: everything that looks like the beginning of an object is one, and the last of the same number counts.
    fn search(&self) {
        if self.searched.replace(true) { return; }
        let b = self.b;
        let (mut places, mut streams) = (HashMap::new(), Vec::new());
        let mut i = 0;
        let mut root = None;
        *self.end.borrow_mut() = Obj::Nil;
        let mut ends = Vec::new();
        while let Some(at) = find(b, b"obj", i) {
            i = at + 3;
            if at >= 3 && b[at - 3..].starts_with(b"end") { continue; }
            if places.len() % 512 == 0 && self.stop.is_set() { return; }
            // Backwards over "12 0 ".
            let back = |mut e: usize, f: fn(u8) -> bool| { while e > 0 && f(b[e - 1]) { e -= 1; } e };
            let a = back(at, is_blank); let g = back(a, |c| c.is_ascii_digit()); let s = back(g, is_blank); let n = back(s, |c| c.is_ascii_digit());
            if g == a || n == s || s == g || s - n > 9 { continue; }
            let Some(id) = Lex { b, i: n }.obj().int() else { continue };
            places.insert(id as u32, Place::At(n));
            let head = &b[at..b.len().min(at + 400)];
            let head = &head[..find(head, b"stream", 0).unwrap_or(head.len())];
            if find(head, b"/ObjStm", 0).is_some() { streams.push(id as u32); }
            if find(head, b"/Catalog", 0).is_some() { root = Some(id as u32); }
            if find(head, b"/XRef", 0).is_some() { ends.push(n); }
        }
        let mut i = 0;
        while let Some(at) = find(b, b"trailer", i) { i = at + 7; ends.push(i); }
        self.places.replace(places);
        self.known.borrow_mut().clear();
        for at in ends.into_iter().rev().take(200) { let o = self.object(at).map_or_else(|| Lex { b, i: at }.obj(), |o| o.1); self.merge(&o); }
        for s in streams { if let Some(m) = self.many(s) { let mut p = self.places.borrow_mut(); for (id, _) in &m.1 { p.entry(*id).or_insert(Place::In(s)); } } }
        if root.is_none() { let ids: Vec<u32> = self.places.borrow().iter().filter(|p| matches!(p.1, Place::In(_))).map(|p| *p.0).collect(); root = ids.into_iter().take(200_000).find(|id| self.get(*id).raw("Type").name() == "Catalog"); }
        let has = matches!(self.key(&self.end(), "Root"), Obj::Map(_));
        if let Some(r) = root && !has { self.end.replace(Obj::Nil); self.merge(&Obj::Map(vec![("Root".into(), Obj::Ref(r))].into())); }
    }
    /// `12 0 obj` and what follows.
    fn object(&self, at: usize) -> Option<(u32, Obj)> {
        let mut l = Lex { b: self.b, i: at };
        let id = l.obj().int()?;
        l.obj().int()?;
        if !l.word(b"obj") { return None; }
        let mut o = l.obj();
        if let Obj::Num(n) = o { let was = l.i; if l.obj().int().is_some() && l.word(b"R") { o = Obj::Ref(n as u32); } else { l.i = was; } }
        if let Obj::Map(m) = &o && l.word(b"stream") {
            match self.b.get(l.i) { Some(13) => l.i += if self.b.get(l.i + 1) == Some(&10) { 2 } else { 1 }, Some(10) => l.i += 1, _ => {} }
            o = Obj::Stream(m.clone(), l.i);
        }
        Some((id as u32, o))
    }
    fn many(&self, id: u32) -> Option<Many> {
        if let Some(m) = self.many.borrow().get(&id) { return Some(m.clone()); }
        let o = self.get(id);
        let first = self.key(&o, "First").int()?;
        let data = self.data(&o, Some(id));
        let mut l = Lex { b: &data, i: 0 };
        let mut at = Vec::new();
        for _ in 0..self.key(&o, "N").int()?.min(data.len()) { let (Some(n), Some(off)) = (l.obj().int(), l.obj().int()) else { break }; at.push((n as u32, first.saturating_add(off))); }
        let m = Rc::new((data, at));
        self.many.borrow_mut().insert(id, m.clone());
        Some(m)
    }
    pub fn get(&self, id: u32) -> Obj {
        if let Some(o) = self.known.borrow().get(&id) { return o.clone(); }
        // Asked for while it is being looked for: it leads to itself.
        // And one in another, in another, … is no PDF anybody has made.
        { let mut asked = self.asked.borrow_mut(); if asked.len() > 100 || !asked.insert(id) { return Obj::Nil; } }
        let place = self.places.borrow().get(&id).copied();
        let o = match place {
            Some(Place::At(at)) => match self.object(at) {
                Some((n, o)) if n == id => o,
                _ => { self.search(); let place = self.places.borrow().get(&id).copied(); match place { Some(Place::At(at)) => self.object(at).filter(|o| o.0 == id).map(|o| o.1).unwrap_or_default(), Some(Place::In(s)) => self.inside(s, id), _ => Obj::Nil } }
            },
            Some(Place::In(s)) => self.inside(s, id),
            _ => Obj::Nil,
        };
        self.asked.borrow_mut().remove(&id);
        self.known.borrow_mut().insert(id, o.clone());
        o
    }
    fn inside(&self, s: u32, id: u32) -> Obj { self.many(s).and_then(|m| { let at = m.1.iter().find(|e| e.0 == id)?.1; (at < m.0.len()).then(|| Lex { b: &m.0, i: at }.obj()) }).unwrap_or_default() }
    /// What it is, when it only says where that stands.
    pub fn of(&self, o: &Obj) -> Obj { let mut o = o.clone(); for _ in 0..16 { match o { Obj::Ref(id) => o = self.get(id), o => return o } } Obj::Nil }
    pub fn key(&self, o: &Obj, k: &str) -> Obj { self.of(o.raw(k)) }

    /// The bytes of a stream as they are meant. `id` is the object it stands in, None for what is never locked.
    pub fn data(&self, o: &Obj, id: Option<u32>) -> Vec<u8> {
        let Obj::Stream(_, at) = o else { return Vec::new() };
        let rest = self.b.get(*at..).unwrap_or_default();
        let ends = |n: usize| { let mut l = Lex { b: rest, i: n }; l.word(b"endstream") || l.word(b"endobj") };
        let len = self.key(o, "Length").int().filter(|n| *n <= rest.len() && ends(*n)).unwrap_or_else(|| { let mut n = find(rest, b"endstream", 0).unwrap_or(rest.len()); if n > 0 && rest[n - 1] == 10 { n -= 1; } if n > 0 && rest[n - 1] == 13 { n -= 1; } n });
        let mut b: Vec<u8> = rest[..len].to_vec();
        let (filters, rules) = (self.key(o, "Filter"), self.key(o, "DecodeParms"));
        let one = [filters.clone()];
        let filters: Vec<Obj> = if let Obj::List(l) = &filters { l.iter().map(|f| self.of(f)).collect() } else if filters.is_nil() { Vec::new() } else { one.to_vec() };
        if let (Some(id), Some((lock, key))) = (id, &self.key) && o.raw("Type").name() != "XRef" && filters.first().map(Obj::name) != Some("Crypt") { b = decrypted(lock, key, id, b); }
        for (i, f) in filters.iter().take(8).enumerate() {
            let rule = if let Obj::List(l) = &rules { self.of(l.get(i).unwrap_or(&Obj::Nil)) } else if i == 0 { rules.clone() } else { Obj::Nil };
            let left = MOST.saturating_sub(self.spent.get()).min(zip::MOST);
            b = match f.name() {
                "FlateDecode" | "Fl" => self.predicted(inflate_zlib(&b, left, self.stop), &rule),
                "LZWDecode" | "LZW" => self.predicted(lzw(&b, self.key(&rule, "EarlyChange").int() != Some(0), left), &rule),
                "ASCIIHexDecode" | "AHx" => hex(b.split(|c| *c == b'>').next().unwrap_or_default()),
                "ASCII85Decode" | "A85" => base85(&b), "RunLengthDecode" | "RL" => runs(&b, left), "Crypt" => b,
                // Pictures.
                _ => return Vec::new(),
            };
            self.spent.set(self.spent.get().saturating_add(b.len()));
        }
        b
    }
    /// Each row is written as what differs from the row above it or the letter before.
    fn predicted(&self, b: Vec<u8>, rule: &Obj) -> Vec<u8> {
        let how = self.key(rule, "Predictor").int().unwrap_or(1);
        if how < 2 { return b; }
        let n = |k: &str, d: usize| self.key(rule, k).int().unwrap_or(d).clamp(1, 1 << 20);
        let (colors, bits) = (n("Colors", 1).min(64), n("BitsPerComponent", 8).min(32));
        let (each, row) = ((colors * bits).div_ceil(8), (colors * bits * n("Columns", 1)).div_ceil(8).min(b.len().max(1)));
        if how == 2 { let mut b = b; if bits == 8 { for r in b.chunks_mut(row) { for i in each..r.len() { r[i] = r[i].wrapping_add(r[i - each]); } } } return b; }
        let mut out: Vec<u8> = Vec::with_capacity(b.len());
        let mut above = vec![0u8; row];
        for r in b.chunks(row + 1) {
            let mut now = vec![0u8; row];
            for (i, x) in r[1..].iter().enumerate() {
                let (left, up, corner) = (if i >= each { now[i - each] } else { 0 }, above[i], if i >= each { above[i - each] } else { 0 });
                now[i] = x.wrapping_add(match r[0] { 1 => left, 2 => up, 3 => ((left as u16 + up as u16) / 2) as u8, 4 => { let p = left as i32 + up as i32 - corner as i32; let (a, b, c) = ((p - left as i32).abs(), (p - up as i32).abs(), (p - corner as i32).abs()); if a <= b && a <= c { left } else if b <= c { up } else { corner } } _ => 0 });
            }
            out.extend_from_slice(&now[..r.len() - 1]);
            above = now;
        }
        out
    }

    /// All pages with what they take over from those above them.
    pub fn pages(&self) -> Vec<Obj> {
        let mut out = self.leaves();
        if out.is_empty() && !self.searched.get() { self.search(); out = self.leaves(); }
        if out.is_empty() {
            // The tree is gone. The pages themselves may be there.
            let mut ids: Vec<u32> = self.places.borrow().keys().copied().collect();
            ids.sort_unstable();
            out = ids.into_iter().map(|id| self.get(id)).filter(|o| o.raw("Type").name() == "Page").take(20_000).collect();
        }
        out
    }
    fn leaves(&self) -> Vec<Obj> {
        let root = self.key(&self.end(), "Root");
        let (mut out, mut seen, mut todo) = (Vec::new(), HashSet::new(), vec![(root.raw("Pages").clone(), Vec::<(Rc<str>, Obj)>::new())]);
        while let Some((o, above)) = todo.pop() {
            if let Obj::Ref(id) = o && !seen.insert(id) { continue; }
            let Obj::Map(m) = self.of(&o) else { continue };
            let kids = self.of(m.iter().find(|e| &*e.0 == "Kids").map_or(&Obj::Nil, |e| &e.1));
            let mut has: Vec<(Rc<str>, Obj)> = m.iter().filter(|e| matches!(&*e.0, "Resources" | "MediaBox" | "CropBox" | "Rotate")).cloned().collect();
            for a in above { if !has.iter().any(|h| h.0 == a.0) { has.push(a); } }
            if let Obj::List(k) = &kids { if todo.len() > 200_000 { break; } todo.extend(k.iter().rev().map(|k| (k.clone(), has.clone()))); continue; }
            has.extend(m.iter().filter(|e| matches!(&*e.0, "Contents" | "Annots")).cloned());
            out.push(Obj::Map(has.into()));
            if out.len() > 100_000 { break; }
        }
        out
    }

    /// Most that are locked are so only against changes, and open without a password.
    fn unlock(&self, lock: &Obj) -> Option<(Lock, Vec<u8>)> {
        if !matches!(self.key(lock, "Filter").name(), "Standard" | "") { return None; }
        let n = |k: &str| self.key(lock, k).num().unwrap_or(0.0);
        let (v, r) = (n("V") as i32, n("R") as i32);
        let (o, u) = (self.key(lock, "O"), self.key(lock, "U"));
        let way = if v >= 4 { let f = self.key(&self.key(lock, "CF"), self.key(lock, "StmF").name()); match self.key(&f, "CFM").name() { "V2" => Lock::Rc4, "AESV2" => Lock::Aes, "AESV3" => Lock::Aes256, _ => Lock::Open } } else { Lock::Rc4 };
        if r >= 5 {
            let u = u.bytes();
            let (check, salt) = (u.get(32..40)?, u.get(40..48)?);
            if hardened(check, r)?.get(..32) != u.get(..32) { return None; }
            return Some((way, aes(&hardened(salt, r)?, &[0; 16], self.key(lock, "UE").bytes().get(..32)?, false)?));
        }
        const PAD: [u8; 32] = [0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A];
        let id = self.key(&self.end(), "ID").list().first().map(|i| self.of(i)).unwrap_or_default();
        let len = if v == 1 { 5 } else { (n("Length") as usize / 8).clamp(5, 16).max(if v >= 4 { 16 } else { 5 }) };
        let mut all = [&PAD, o.bytes().get(..32)?, &(n("P") as i64 as i32).to_le_bytes()[..], id.bytes()].concat();
        if r >= 4 && self.key(lock, "EncryptMetadata") == Obj::Yes(false) { all.extend([0xFF; 4]); }
        let mut key = md5(&all)?;
        if r >= 3 { for _ in 0..50 { key = md5(&key[..len])?; } }
        key.truncate(len);
        let right = if r == 2 { rc4(&key, &PAD) } else { let mut x = rc4(&key, &md5(&[&PAD, id.bytes()].concat())?); for i in 1..20u8 { x = rc4(&key.iter().map(|k| k ^ i).collect::<Vec<_>>(), &x); } x };
        (u.bytes().get(..right.len()) == Some(&right[..])).then_some((way, key))
    }
}

fn decrypted(lock: &Lock, key: &[u8], id: u32, b: Vec<u8>) -> Vec<u8> {
    let own = |salt: &[u8]| { let mut k = md5(&[key, &id.to_le_bytes()[..3], &[0, 0], salt].concat()).unwrap_or_default(); k.truncate((key.len() + 5).min(16)); k };
    let chained = |k: &[u8], b: &[u8]| {
        let (Some(iv), Some(rest)) = (b.get(..16), b.get(16..)) else { return Vec::new() };
        let mut out = aes(k, iv, &rest[..rest.len() / 16 * 16], false).unwrap_or_default();
        if let Some(n) = out.last().copied().filter(|n| (1..=16).contains(n)) { out.truncate(out.len().saturating_sub(n as usize)); }
        out
    };
    match lock { Lock::Open => b, Lock::Rc4 => rc4(&own(b""), &b), Lock::Aes => chained(&own(b"sAlT"), &b), Lock::Aes256 => chained(key, &b) }
}
fn rc4(key: &[u8], b: &[u8]) -> Vec<u8> {
    if key.is_empty() { return b.to_vec(); }
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 { j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]); s.swap(i, j as usize); }
    let (mut i, mut j) = (0u8, 0u8);
    b.iter().map(|c| { i = i.wrapping_add(1); j = j.wrapping_add(s[i as usize]); s.swap(i as usize, j as usize); c ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize] }).collect()
}
fn hashed(how: BCRYPT_ALG_HANDLE, len: usize, b: &[u8]) -> Option<Vec<u8>> { let mut out = vec![0; len]; unsafe { BCryptHash(how, None, b, &mut out) }.is_ok().then_some(out) }
fn md5(b: &[u8]) -> Option<Vec<u8>> { hashed(BCRYPT_MD5_ALG_HANDLE, 16, b) }
fn aes(key: &[u8], iv: &[u8], b: &[u8], pack: bool) -> Option<Vec<u8>> {
    let (mut k, mut iv, mut out, mut n) = (BCRYPT_KEY_HANDLE::default(), iv.to_vec(), vec![0; b.len()], 0);
    unsafe {
        BCryptGenerateSymmetricKey(BCRYPT_AES_CBC_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let r = if pack { BCryptEncrypt(k, Some(b), None, Some(&mut iv), Some(&mut out), &mut n, BCRYPT_FLAGS(0)) } else { BCryptDecrypt(k, Some(b), None, Some(&mut iv), Some(&mut out), &mut n, BCRYPT_FLAGS(0)) };
        let _ = BCryptDestroyKey(k);
        r.ok().ok()?;
    }
    Some(out)
}
/// The empty password with a grain of salt, made slow to guess in the newest kind.
fn hardened(salt: &[u8], r: i32) -> Option<Vec<u8>> {
    let mut k = hashed(BCRYPT_SHA256_ALG_HANDLE, 32, salt)?;
    if r < 6 { return Some(k); }
    for i in 0..1000 {
        let e = aes(k.get(..16)?, k.get(16..32)?, &k.repeat(64), true)?;
        k = match e[..16].iter().map(|c| *c as u32).sum::<u32>() % 3 { 0 => hashed(BCRYPT_SHA256_ALG_HANDLE, 32, &e), 1 => hashed(BCRYPT_SHA384_ALG_HANDLE, 48, &e), _ => hashed(BCRYPT_SHA512_ALG_HANDLE, 64, &e) }?;
        if i >= 63 && *e.last()? as i32 <= i - 32 { break; }
    }
    k.truncate(32);
    Some(k)
}

fn lzw(b: &[u8], early: bool, most: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // Each word is a piece of what has been written already.
    let mut words: Vec<(usize, usize)> = Vec::new();
    let (mut hold, mut n, mut width, mut last) = (0u32, 0u32, 9, None::<(usize, usize)>);
    for c in b {
        hold = hold << 8 | *c as u32; n += 8;
        if n < width { continue; }
        n -= width;
        let code = (hold >> n) as usize & ((1 << width) - 1);
        hold &= (1 << n) - 1;
        match code {
            256 => { words.clear(); width = 9; last = None; continue; }
            257 => break,
            _ => {}
        }
        let at = out.len();
        if code < 256 { out.push(code as u8); }
        else if let Some(&(from, len)) = words.get(code - 258) { out.extend_from_within(from..from + len); }
        else if let Some((from, len)) = last { out.extend_from_within(from..from + len); let f = out[at]; out.push(f); }
        else { break; }
        if let Some((from, len)) = last && words.len() < 4096 - 258 { words.push((from, len + 1)); }
        last = Some((at, out.len() - at));
        width = match words.len() + 258 + early as usize + 1 { 0..=512 => 9, 513..=1024 => 10, 1025..=2048 => 11, _ => 12 };
        if out.len() > most { break; }
    }
    out
}
fn base85(b: &[u8]) -> Vec<u8> {
    let (mut out, mut v, mut n) = (Vec::with_capacity(b.len()), 0u32, 0);
    for c in b.strip_prefix(b"<~").unwrap_or(b) {
        match c { b'!'..=b'u' => { v = v.wrapping_mul(85).wrapping_add((c - b'!') as u32); n += 1; if n == 5 { out.extend(v.to_be_bytes()); (v, n) = (0, 0); } } b'z' if n == 0 => out.extend([0; 4]), b'~' => break, _ => {} }
    }
    if n > 1 { for _ in n..5 { v = v.wrapping_mul(85).wrapping_add(84); } out.extend(&v.to_be_bytes()[..n - 1]); }
    out
}
fn runs(b: &[u8], most: usize) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 0);
    while let Some(&n) = b.get(i) {
        let n = n as usize;
        if n == 128 || out.len() > most { break; }
        if n < 128 { out.extend_from_slice(b.get(i + 1..(i + 2 + n).min(b.len())).unwrap_or_default()); i += n + 2; } else { if let Some(c) = b.get(i + 1) { out.extend(std::iter::repeat_n(*c, 257 - n)); } i += 2; }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ways_of_packing() {
        assert_eq!(base85(b"<~87cURD]i,\"Ebo80~>"), b"Hello World!");
        assert_eq!(lzw(&[0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01], true, 1000), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        assert_eq!(runs(&[2, 1, 2, 3, 254, 7, 128, 9], 1000), [1, 2, 3, 7, 7, 7]);
        assert_eq!(rc4(b"Key", b"Plaintext"), hex(b"BBF316E8D940AF0AD3"));
        assert_eq!(md5(b"abc").unwrap(), hex(b"900150983cd24fb0d6963f7d28e17f72"));
        for i in 0..40 { let b: Vec<u8> = (0..i).map(|k| (k * 77 + i) as u8).collect(); lzw(&b, true, 1000); base85(&b); runs(&b, 1000); }
    }
    #[test]
    fn one_in_the_other_without_an_end() {
        // Every object stands in a stream of many that stands in the next.
        const N: u32 = 200_000;
        let mut rows = vec![0; 5];
        for k in 1..N { rows.push(2); rows.extend((k + 1).to_be_bytes()); }
        let head = b"%PDF-1.5\n";
        let b = [&head[..], format!("{N} 0 obj <</Type/XRef/W[1 4 0]/Root 1 0 R/Index[0 {N}]/Length {}>> stream\n", rows.len()).as_bytes(), &rows, format!("\nendstream endobj startxref {}\n", head.len()).as_bytes()].concat();
        let s = Stop::new();
        assert!(Pdf::open(&b, &s).unwrap().pages().is_empty());
    }
    #[test]
    fn words_of_it() {
        let mut l = Lex { b: b"<< /A#20b [1 -2.5 (a\\(b\\101(c)) <4142> 3 0 R] /T true % no\n/N null >> Tj .5 --3", i: 0 };
        let o = l.obj();
        assert_eq!(o.raw("A b").list(), [Obj::Num(1.0), Obj::Num(-2.5), Obj::Text(b"a(bA(c)"[..].into()), Obj::Text(b"AB"[..].into()), Obj::Ref(3)]);
        assert_eq!((o.raw("T"), o.raw("N"), l.word(b"Tj"), l.obj(), l.obj()), (&Obj::Yes(true), &Obj::Nil, true, Obj::Num(0.5), Obj::Num(-3.0)));
        for b in [&b"<<"[..], b"[", b"(", b"(\\", b"<", b"/", b"/#", b">>", b"<</A", b"[1 0 R", b"R", b"[R]", b"[endobj", b"%", b"-", b"."] { let mut l = Lex { b, i: 0 }; while !matches!(l.next(), Token::End) {} }
        let deep = b"[".repeat(1_000_000);
        Lex { b: &deep, i: 0 }.next();
    }
}
