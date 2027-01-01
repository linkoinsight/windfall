//! XML as documents use it, read once from the front. What a document says of itself is never followed: no entities of its own, nothing
//! from outside, so nothing can grow or be fetched.
use std::borrow::Cow;

#[derive(Debug, Clone, Copy)]
pub struct Tag<'a> { /** Without what stands before the colon. */ pub name: &'a str, inside: &'a str }
#[derive(Debug, Clone, Copy)]
pub enum Piece<'a> { Open(Tag<'a>), Close(&'a str), Text(&'a str), /** As it stands, without anything to replace in it. */ Plain(&'a str) }

fn local(n: &str) -> &str { n.rsplit_once(':').map_or(n, |(_, l)| l) }
impl<'a> Tag<'a> {
    /// Each name with its value, as it stands.
    pub fn each(&self) -> impl Iterator<Item = (&'a str, &'a str)> + use<'a> {
        let mut rest = self.inside;
        std::iter::from_fn(move || {
            let (name, r) = rest.split_once('=')?;
            let r = r.trim_start();
            let q = r.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, r) = r[1..].split_once(q)?;
            rest = r;
            Some((name.trim(), value))
        })
    }
    pub fn raw(&self, name: &str) -> Option<&'a str> { self.each().find(|(n, _)| local(n) == name).map(|(_, v)| v) }
    pub fn get(&self, name: &str) -> Option<Cow<'a, str>> { self.raw(name).map(plain) }
    /// A setting that is on when it stands there and does not say no.
    pub fn is_on(&self) -> bool { !matches!(self.raw("val"), Some("0" | "false" | "none" | "off")) }
}

pub struct Xml<'a> { rest: &'a str, close: Option<&'a str> }
impl<'a> Xml<'a> {
    pub fn new(text: &'a str) -> Xml<'a> { Xml { rest: text, close: None } }
    /// Past the end of the one that was just opened, with all that is in it.
    pub fn past(&mut self, name: &str) { let mut deep = 1; while deep > 0 && let Some(p) = self.next() { match p { Piece::Open(t) if t.name == name => deep += 1, Piece::Close(n) if n == name => deep -= 1, _ => {} } } }
    /// All text up to the end of the one that was just opened.
    pub fn text(&mut self, name: &str) -> String {
        let (mut out, mut deep) = (String::new(), 1);
        while deep > 0 && let Some(p) = self.next() { match p { Piece::Open(t) if t.name == name => deep += 1, Piece::Close(n) if n == name => deep -= 1, Piece::Text(t) => out += &plain(t), Piece::Plain(t) => out += t, _ => {} } }
        out
    }
    /// How much is left: for looking at a stop now and then, and for knowing where in the text it stands.
    pub fn left(&self) -> usize { self.rest.len() }
}
impl<'a> Iterator for Xml<'a> {
    type Item = Piece<'a>;
    fn next(&mut self) -> Option<Piece<'a>> {
        if let Some(n) = self.close.take() { return Some(Piece::Close(n)); }
        loop {
            if self.rest.is_empty() { return None; }
            let Some(at) = self.rest.find('<') else { return Some(Piece::Text(std::mem::take(&mut self.rest))) };
            if at > 0 { let (t, r) = self.rest.split_at(at); self.rest = r; return Some(Piece::Text(t)); }
            let r = &self.rest[1..];
            if let Some(r) = r.strip_prefix("!--") { self.rest = r.split_once("-->").map_or("", |x| x.1); continue; }
            if let Some(r) = r.strip_prefix("![CDATA[") { let (t, r) = r.split_once("]]>").unwrap_or((r, "")); self.rest = r; return Some(Piece::Plain(t)); }
            if let Some(r) = r.strip_prefix('?') { self.rest = r.split_once("?>").map_or("", |x| x.1); continue; }
            if r.starts_with('!') {
                // What it says of its own rules, with brackets inside of brackets.
                let mut deep = 0;
                let end = r.bytes().position(|c| { match c { b'[' => deep += 1, b']' => deep -= 1, _ => {} } c == b'>' && deep <= 0 });
                self.rest = end.map_or("", |e| &r[e + 1..]);
                continue;
            }
            // A > may stand inside of a value.
            let mut quote = 0u8;
            let Some(end) = r.bytes().position(|c| { if quote != 0 { if c == quote { quote = 0; } false } else { if matches!(c, b'"' | b'\'') { quote = c; } c == b'>' } }) else { self.rest = ""; return None };
            let (tag, after) = (&r[..end], &r[end + 1..]);
            self.rest = after;
            if let Some(n) = tag.strip_prefix('/') { return Some(Piece::Close(local(n.trim()))); }
            let (tag, empty) = match tag.strip_suffix('/') { Some(t) => (t, true), None => (tag, false) };
            let (name, inside) = tag.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((tag, ""));
            let name = local(name);
            if empty { self.close = Some(name); }
            return Some(Piece::Open(Tag { name, inside }));
        }
    }
}

/// With &amp; and its like as the signs they stand for. One that nobody knows stays as it is.
pub fn plain(t: &str) -> Cow<'_, str> { replaced(t, sign) }
pub fn replaced<'a>(t: &'a str, known: impl Fn(&str) -> Option<char>) -> Cow<'a, str> {
    if !t.contains('&') { return Cow::Borrowed(t); }
    let (mut out, mut rest) = (String::with_capacity(t.len()), t);
    while let Some((before, after)) = rest.split_once('&') {
        out += before;
        let one = after.char_indices().take(12).find(|(_, c)| *c == ';').and_then(|(end, _)| Some((known(&after[..end])?, end)));
        match one { Some((c, end)) => { out.push(c); rest = &after[end + 1..]; } None => { out.push('&'); rest = after; } }
    }
    out += rest;
    Cow::Owned(out)
}
pub fn sign(name: &str) -> Option<char> {
    if let Some(n) = name.strip_prefix('#') { let n = match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16), None => n.parse() }.ok()?; return char::from_u32(n).filter(|c| *c != '\0'); }
    Some(match name { "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'', _ => return None })
}

/// For writing: the signs XML keeps for itself, and none of those it does not allow at all.
pub fn safe(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 8);
    for c in t.chars() { match c { '&' => out += "&amp;", '<' => out += "&lt;", '>' => out += "&gt;", '"' => out += "&quot;", '\t' | '\n' => out.push(c), c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {} c => out.push(c) } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_from_the_front() {
        let x = "<?xml version='1.0'?><!DOCTYPE a [<!ENTITY b \"boom\"><!ENTITY c '&b;&b;'>]><w:a w:x=\"1 &gt; 0\" y='a>b'><!-- <no> --><b/>t&amp;&#229;&c;<![CDATA[<raw>]]></w:a>";
        let all: Vec<String> = Xml::new(x).map(|p| match p { Piece::Open(t) => format!("<{} {:?}{:?}", t.name, t.get("x"), t.raw("y")), Piece::Close(n) => format!("/{n}"), Piece::Text(t) => plain(t).into(), Piece::Plain(t) => t.into() }).collect();
        assert_eq!(all, ["<a Some(\"1 > 0\")Some(\"a>b\")", "<b NoneNone", "/b", "t&å&c;", "<raw>", "/a"]);
        let mut x = Xml::new("<a><b><b>1</b>2</b>3</a>");
        x.next(); x.next();
        assert_eq!((x.text("b"), x.text("a")), ("12".into(), "3".into()));
    }
    #[test]
    fn broken_ones_come_to_an_end() {
        let whole = "<a x=\"1\"><b>å&amp;</b><!-- c --><![CDATA[d]]><!DOCTYPE [x]></a>";
        for i in whole.char_indices().map(|c| c.0) { assert!(Xml::new(&whole[..i]).count() < 20); assert!(Xml::new(&whole[i..]).count() < 20); }
        for t in ["<", "<<<<", "<>", "</>", "<a", "<a b=", "<a b='", "<a b='å", "&", "&;", "&#;", "&#x110000;", "<!", "<![", "<?", "<a b=å>"] { for p in Xml::new(t) { if let Piece::Open(t) = p { let _ = (t.each().count(), t.get("b")); } } let _ = plain(t); }
        assert_eq!(safe("a<b>&\u{1}\"å"), "a&lt;b&gt;&amp;&quot;å");
    }
}
