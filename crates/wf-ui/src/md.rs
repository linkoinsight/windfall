//! The simple Markdown assistants write, made into what is shown and what is copied. What a link is called and where it goes can come from any web page, so where it goes is
//! always to be seen, and only http and https can be pressed.
use crate::gfx::{Run, Weight};
use crate::kit::*;
use crate::look::Ink;
use wf_base::text::{clean, is_unseen};
use windows::Win32::Globalization::{IdnToAscii, NormalizationKC, NormalizeString};

/// Words with parts that look different, counted as DirectWrite does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rich { pub text: String, pub runs: Vec<Run>, at: u32 }
impl Rich {
    fn push(&mut self, t: &str, how: &Run) {
        let n = t.encode_utf16().count() as u32;
        if n == 0 { return; }
        self.text.push_str(t);
        let r = Run { from: self.at, to: self.at + n, ..how.clone() };
        self.at += n;
        if *how == Run::default() { return; }
        match self.runs.last_mut() { Some(l) if l.to == r.from && Run { from: 0, to: 0, ..l.clone() } == *how => l.to = r.to, _ => self.runs.push(r) }
    }
    /// For another program, which cannot follow a name: "name (address)".
    fn copied(&self) -> String {
        let all: Vec<u16> = self.text.encode_utf16().collect();
        let (mut out, mut at) = (String::new(), 0usize);
        for r in self.runs.iter().filter(|r| r.link.is_some()) {
            let (Some(before), Some(name)) = (all.get(at..r.from as usize), all.get(r.from as usize..r.to as usize)) else { continue };
            let (name, link) = (String::from_utf16_lossy(name), r.link.as_deref().unwrap_or_default());
            out += &String::from_utf16_lossy(before);
            if Site::of(link).is_some_and(|s| s.short() == name) { out += link } else { out += &format!("{name} ({link})") }
            at = r.to as usize;
        }
        out + &String::from_utf16_lossy(all.get(at..).unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block { Words(Rich), Head(u8, Rich), Item { deep: u8, sign: String, done: Option<bool>, words: Rich }, Code(String), Table { wide: usize, cells: Vec<Rich>, /** Columns that stand at the end: numbers, or because it was asked for. */ ends: Vec<bool> }, Quote(Rich), Line }

const MOST: usize = 60_000;

pub fn read(text: &str) -> Vec<Block> {
    let text = clean(&wf_base::text::cut(text, MOST), true);
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut out, mut i): (Vec<Block>, usize) = (Vec::new(), 0);
    let mut is_new = true;
    while let Some(raw) = lines.get(i).copied() {
        i += 1;
        let line = raw.trim();
        if line.is_empty() { is_new = true; continue; }
        let deep = (raw.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>() / 2).min(6) as u8;
        let was_new = std::mem::replace(&mut is_new, false);
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| line.starts_with(f)) {
            let from = i;
            while lines.get(i).is_some_and(|l| !l.trim_start().starts_with(fence)) { i += 1; }
            // What everything in it is moved in by is only where it stands in the list.
            let inside = lines.get(from..i).unwrap_or_default();
            let cut = inside.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0).min(raw.len() - raw.trim_start().len());
            out.push(Block::Code(inside.iter().map(|l| l.get(cut..).unwrap_or(l.trim_start()).replace('\t', "    ")).collect::<Vec<_>>().join("\n")));
            i += 1;
            continue;
        }
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') { out.push(Block::Head(hashes as u8, inline(line[hashes..].trim().trim_end_matches('#').trim_end()))); continue; }
        if line.len() >= 3 && ['-', '*', '_'].iter().any(|c| line.chars().all(|x| x == *c || x == ' ') && line.chars().filter(|x| x == c).count() >= 3) { out.push(Block::Line); continue; }
        if line.contains('|') && lines.get(i).is_some_and(|n| is_rule(n)) {
            let head = cells(line);
            let wide = head.len().clamp(1, 12);
            let mut all: Vec<Rich> = head.iter().take(wide).map(|c| inline(c)).collect();
            let mut ends: Vec<bool> = lines.get(i).map(|l| cells(l)).unwrap_or_default().iter().map(|c| c.len() > 1 && c.ends_with(':') && !c.starts_with(':')).collect();
            ends.resize(wide, false);
            i += 1;
            while let Some(l) = lines.get(i).filter(|l| l.contains('|')) { let mut c = cells(l); c.resize(wide, String::new()); all.extend(c.iter().map(|c| inline(c))); i += 1; }
            for (k, e) in ends.iter_mut().enumerate() { let mut body = all.iter().skip(wide + k).step_by(wide).filter(|c| !c.text.trim().is_empty()).peekable(); *e |= body.peek().is_some() && body.all(|c| is_number(&c.text)); }
            out.push(Block::Table { wide, cells: all, ends });
            continue;
        }
        if let Some(q) = line.strip_prefix('>') { let r = inline(q.trim()); if let (Some(Block::Quote(l)), false) = (out.last_mut(), was_new) { add(l, r); } else { out.push(Block::Quote(r)); } continue; }
        if let Some((sign, rest)) = item(line) {
            let (done, rest) = [("[ ] ", false), ("[x] ", true), ("[X] ", true)].into_iter().find_map(|(m, v)| rest.strip_prefix(m).map(|r| (Some(v), r))).unwrap_or((None, rest));
            out.push(Block::Item { deep, sign, done, words: inline(rest) });
            continue;
        }
        let r = inline(line);
        // A line right below belongs to what is above it, and stays a line of its own as it was written.
        match out.last_mut() { Some(Block::Words(l) | Block::Item { words: l, .. }) if !was_new => add(l, r), _ => out.push(Block::Words(r)) }
    }
    out
}
fn add(l: &mut Rich, r: Rich) {
    l.push("\n", &Run::default());
    let by = l.at;
    l.text.push_str(&r.text);
    l.runs.extend(r.runs.into_iter().map(|x| Run { from: x.from + by, to: x.to + by, ..x }));
    l.at += r.at;
}
fn is_rule(l: &str) -> bool { let l = l.trim(); l.contains('-') && l.contains('|') && l.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ')) }
/// An amount, with its unit or its sign: more figures than letters.
fn is_number(t: &str) -> bool { let (d, l) = t.chars().fold((0, 0), |(d, l), c| (d + c.is_ascii_digit() as u32, l + c.is_alphabetic() as u32)); d > 0 && l <= 3 && l <= d && !t.contains([':', '/']) && t.trim().matches('-').count() < 2 }
fn cells(l: &str) -> Vec<String> {
    let l = l.trim().strip_prefix('|').unwrap_or(l.trim());
    let (mut out, mut now, mut skip) = (Vec::new(), String::new(), false);
    for c in l.chars() { match c { '\\' if !skip => { skip = true; continue; } '|' if !skip => out.push(std::mem::take(&mut now).trim().to_string()), c => { if skip && c != '|' { now.push('\\'); } now.push(c); } } skip = false; }
    if !now.trim().is_empty() { out.push(now.trim().to_string()); }
    out
}
fn item(l: &str) -> Option<(String, &str)> {
    for m in ["- ", "* ", "+ ", "• "] { if let Some(r) = l.strip_prefix(m) { return Some(("•".into(), r.trim_start())); } }
    let n = l.bytes().take_while(|b| b.is_ascii_digit()).count();
    if !(1..=4).contains(&n) { return None; }
    let rest = l[n..].strip_prefix(". ").or_else(|| l[n..].strip_prefix(") "))?;
    Some((format!("{}.", &l[..n]), rest.trim_start()))
}

pub fn inline(t: &str) -> Rich { let mut out = Rich::default(); let c: Vec<char> = t.chars().collect(); part(&c, &Run::default(), &mut out, 0); out }

/// How far on the end of something is looked for, so that a long text of nothing but beginnings is read at once.
const FAR: usize = 2000;
fn part(c: &[char], how: &Run, out: &mut Rich, depth: u8) {
    let (mut i, mut plain) = (0, String::new());
    let has = |i: usize, s: &str| s.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x));
    // Where it ends: a longer run of the same sign ends the inner one first, and a single sign never ends in the middle of two.
    let end = |from: usize, s: &str| {
        let (n, sign, mut k) = (s.len(), s.chars().next()?, from);
        while k < c.len().min(from + FAR) {
            if c[k] != sign { k += 1; continue; }
            let run = c[k..].iter().take_while(|v| **v == sign).count();
            if run >= n && !(n == 1 && run == 2) && k > from && !c[k - 1].is_whitespace() { return Some(k + run - n); }
            k += run;
        }
        None
    };
    macro_rules! flush { () => { if !plain.is_empty() { out.push(&std::mem::take(&mut plain), how); } } }
    while let Some(&x) = c.get(i) {
        let (next, before) = (c.get(i + 1).copied().unwrap_or(' '), if i == 0 { ' ' } else { c[i - 1] });
        if x == '\\' && next.is_ascii_punctuation() && !next.is_alphanumeric() && matches!(next, '*' | '_' | '`' | '[' | ']' | '#' | '~' | '|') { plain.push(next); i += 2; continue; }
        if x == '`' {
            let n = c[i..].iter().take_while(|v| **v == '`').count();
            let tick = "`".repeat(n);
            if let Some(e) = (i + n..c.len().min(i + FAR)).find(|&k| has(k, &tick) && c.get(k + n) != Some(&'`') && k > i + n) {
                let inside: String = c[i + n..e].iter().collect::<String>().trim().to_string();
                flush!();
                // An address and nothing else is an address. A command with one in it is left as it is.
                match Site::of(&inside).filter(|_| !inside.contains(char::is_whitespace)) { Some(s) => link(&s.short(), &s, how, out), None => out.push(&inside, &Run { is_code: true, ..how.clone() }) }
                i = e + n;
                continue;
            }
        }
        if depth < 6 {
            let tried = ["***", "**", "__", "~~", "*", "_"].into_iter().find(|m| has(i, m));
            if let Some(m) = tried {
                let n = m.len();
                let after = c.get(i + n).copied().unwrap_or(' ');
                let is_word = m.starts_with('_') && before.is_alphanumeric();
                if !after.is_whitespace() && !is_word && let Some(e) = end(i + n, m).filter(|&e| !m.starts_with('_') || !c.get(e + n).is_some_and(|v| v.is_alphanumeric())).filter(|&e| m != "*" || !(before.is_alphanumeric() && c.get(e + 1).is_some_and(|v| v.is_alphanumeric()))) {
                    flush!();
                    let mut h = how.clone();
                    match m { "***" => (h.weight, h.is_italic) = (Some(Weight::Half), true), "**" | "__" => h.weight = Some(Weight::Half), "~~" => h.is_struck = true, _ => h.is_italic = true }
                    part(&c[i + n..e], &h, out, depth + 1);
                    i = e + n;
                    continue;
                }
            }
        }
        if (x == '[' || x == '!' && next == '[') && let Some((name, to, e)) = named(c, if x == '!' { i + 1 } else { i }) {
            flush!();
            match Site::of(&to) {
                Some(s) => {
                    let mut inner = Rich::default();
                    part(&name, &Run::default(), &mut inner, 5);
                    let name = clean(&inner.text, false);
                    let shown = if name.is_empty() || is_address(&name) { s.short() } else if sites(&as_seen(&name)).iter().any(|n| !format!(".{}", s.host).to_lowercase().ends_with(&format!(".{}", n.to_lowercase()))) { format!("{name} ({})", s.bare_host()) } else { name };
                    link(&shown, &s, how, out);
                }
                // What cannot be opened in the browser is no link: its name is all there is.
                None => part(&name, how, out, 5),
            }
            i = e;
            continue;
        }
        if x == '<' && (has(i + 1, "http://") || has(i + 1, "https://")) && let Some(e) = (i + 1..c.len().min(i + FAR)).find(|&k| c[k] == '>') && let Some(s) = Site::of(&c[i + 1..e].iter().collect::<String>()) { flush!(); link(&s.short(), &s, how, out); i = e + 1; continue; }
        if (x == 'h' || x == 'H') && !before.is_alphanumeric() && c[i..].iter().take(8).collect::<String>().to_lowercase().starts_with("http") {
            let mut e = i;
            while e < c.len().min(i + FAR) && !c[e].is_whitespace() && !matches!(c[e], '<' | '>' | '"' | '“' | '”' | '‘' | '’' | '«' | '»' | '`' | '|' | '[' | ']') { e += 1; }
            // What ends the sentence is not a part of it.
            while e > i && (matches!(c[e - 1], '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '…') || c[e - 1] == ')' && c[i..e].iter().filter(|v| **v == ')').count() > c[i..e].iter().filter(|v| **v == '(').count()) { e -= 1; }
            if let Some(s) = Site::of(&c[i..e].iter().collect::<String>()) { flush!(); link(&s.short(), &s, how, out); i = e; continue; }
        }
        plain.push(x);
        i += 1;
    }
    flush!();
}
fn link(name: &str, s: &Site, how: &Run, out: &mut Rich) { out.push(name, &Run { link: Some(s.whole.clone()), ink: Some(Ink::Leaf), ..how.clone() }); }

/// [name](address "title"): the name, the address, and where it is over.
fn named(c: &[char], at: usize) -> Option<(Vec<char>, String, usize)> {
    let (mut i, mut deep) = (at + 1, 0);
    let most = c.len().min(at + 600);
    loop { if i >= most { return None; } match c[i] { '[' => deep += 1, ']' if deep == 0 => break, ']' => deep -= 1, '\n' => return None, _ => {} } if deep > 1 { return None; } i += 1; }
    let name = c[at + 1..i].to_vec();
    if name.is_empty() || c.get(i + 1) != Some(&'(') { return None; }
    i += 2;
    let most = c.len().min(i + FAR);
    let start: String = c[i..].iter().take(8).collect::<String>().to_lowercase();
    let is_here = start.starts_with("file:/") || start.chars().next().is_some_and(|v| v.is_ascii_alphabetic()) && matches!(start.get(1..3), Some(":\\" | ":/"));
    let to: String;
    if c.get(i) == Some(&'<') { let e = (i..most).find(|&k| c[k] == '>')?; to = c[i + 1..e].iter().collect(); i = e + 1; }
    else {
        let (from, mut deep) = (i, 0);
        while i < most {
            match c[i] { '(' => deep += 1, ')' if deep == 0 => break, ')' => deep -= 1, '"' | '\n' if is_here => break, v if v.is_whitespace() && !is_here => break, ':' if is_here && i > from + 9 => return None, _ => {} }
            if deep > 1 { return None; }
            i += 1;
        }
        if is_here && c.get(i) == Some(&'"') && !c[i - 1].is_whitespace() { return None; }
        to = c[from..i].iter().collect::<String>().trim().to_string();
    }
    while i < most && c[i] == ' ' { i += 1; }
    if c.get(i) == Some(&'"') { i = (i + 1..most).find(|&k| c[k] == '"')? + 1; while i < most && c[i] == ' ' { i += 1; } }
    (c.get(i) == Some(&')')).then_some((name, to, i + 1))
}

/// An address that may be opened: http or https, with a site, and without a name to sign in with.
pub struct Site { pub whole: String, host: String, path: String, has_query: bool }
impl Site {
    pub fn of(address: &str) -> Option<Site> {
        let a = address.trim();
        let n = ["https://", "http://"].iter().find(|s| a.get(..s.len()).is_some_and(|x| x.eq_ignore_ascii_case(s)))?.len();
        if a.len() > 2000 || a.chars().any(|c| c.is_whitespace() || c.is_control() || is_unseen(c) || matches!(c, '"' | '<' | '>' | '\\')) { return None; }
        let rest = &a[n..];
        let to = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (who, path) = rest.split_at(to);
        let host = who.split_once(':').map_or(who, |(h, p)| if p.bytes().all(|b| b.is_ascii_digit()) { h } else { "" });
        if host.is_empty() || who.contains('@') { return None; }
        // A letter of another alphabet that only looks like the right one is seen when the site is written as the computer reads it.
        let host = if host.is_ascii() { host.to_lowercase() } else { ascii_host(host)? };
        let to = path.find(['?', '#']).unwrap_or(path.len());
        Some(Site { whole: a.to_string(), host, path: path[..to].to_string(), has_query: path[to..].starts_with('?') })
    }
    fn bare_host(&self) -> &str { self.host.strip_prefix("www.").unwrap_or(&self.host) }
    /// "allrecipes.com" says where it goes, and the rest of a long address nothing.
    pub fn short(&self) -> String {
        let whole = format!("{}{}", self.bare_host(), unescaped(self.path.trim_end_matches('/')));
        if !self.has_query && whole.chars().count() <= 40 { whole } else { self.bare_host().to_string() }
    }
}
fn ascii_host(h: &str) -> Option<String> {
    let (w, mut b) = (h.encode_utf16().collect::<Vec<_>>(), [0u16; 256]);
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { IdnToAscii(0, &w, Some(&mut b)) };
    (n > 0).then(|| String::from_utf16_lossy(&b[..(n as usize).min(256)]))
}
fn unescaped(p: &str) -> String {
    let (b, mut out, mut i) = (p.as_bytes(), Vec::new(), 0);
    while i < b.len() { match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(v)) => { out.push(v); i += 3; } (v, _) => { out.push(v); i += 1; } } }
    // Anything that would not be seen as it is stays written out.
    String::from_utf8(out).ok().filter(|s| !s.chars().any(|c| c.is_control() || c.is_whitespace() || is_unseen(c) || matches!(c, '/' | '?' | '#' | '%') && s.matches(c).count() != p.matches(c).count())).unwrap_or_else(|| p.to_string())
}
/// Some signs lie on top of the one before them and are not seen, and some dots are only like one.
fn as_seen(t: &str) -> String {
    let w: Vec<u16> = t.encode_utf16().collect();
    let mut b = vec![0u16; w.len() * 4 + 16];
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { NormalizeString(NormalizationKC, &w, Some(&mut b)) };
    let s = if n > 0 { String::from_utf16_lossy(b.get(..n as usize).unwrap_or_default()) } else { t.to_string() };
    s.chars().filter(|c| !is_unseen(*c) && !matches!(*c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)).collect()
}
/// Names of sites in a text: words with dots between them, the last of nothing but letters.
fn sites(t: &str) -> Vec<String> {
    t.split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '.'))).filter_map(|w| {
        let w = w.trim_matches('.');
        let last = w.rsplit('.').next()?;
        (w.contains('.') && last.chars().count() >= 2 && last.chars().all(char::is_alphabetic) && !w.split('.').any(str::is_empty)).then(|| w.to_string())
    }).collect()
}
fn is_address(t: &str) -> bool { !t.contains(char::is_whitespace) && (t.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://")) || t.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) || t.split_once('/').is_some_and(|(h, _)| sites(h).first().is_some_and(|s| s == h))) }

pub fn has_links(b: &[Block]) -> bool { let any = |r: &Rich| r.runs.iter().any(|r| r.link.is_some()); b.iter().any(|b| match b { Block::Words(r) | Block::Head(_, r) | Block::Quote(r) | Block::Item { words: r, .. } => any(r), Block::Table { cells, .. } => cells.iter().any(any), _ => false }) }

/// As it is put on the clipboard: tables with tabs, so that they land in the cells of a sheet.
pub fn plain(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut last_item = false;
    for b in blocks {
        let is_item = matches!(b, Block::Item { .. });
        if !out.is_empty() { out += if is_item && last_item { "\r\n" } else { "\r\n\r\n" }; }
        last_item = is_item;
        match b {
            Block::Words(r) | Block::Head(_, r) | Block::Quote(r) => out += &r.copied().replace('\n', "\r\n"),
            Block::Item { deep, sign, done, words } => { out += &"  ".repeat(*deep as usize); out += &format!("{} {}{}", sign, match done { Some(true) => "[x] ", Some(false) => "[ ] ", None => "" }, words.copied().replace('\n', "\r\n")); }
            Block::Code(c) => out += &c.replace('\n', "\r\n"),
            Block::Table { wide, cells, .. } => out += &cells.chunks(*wide).map(|r| r.iter().map(Rich::copied).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\r\n"),
            Block::Line => {}
        }
    }
    out
}

fn words(r: &Rich, size: f32, ink: Ink) -> Node { text(r.text.clone(), size, ink).runs(r.runs.clone()) }
pub fn nodes(blocks: &[Block], base: Id, copy: &str, f: f32) -> Vec<Node> {
    blocks.iter().enumerate().map(|(i, b)| {
        let id = sub(base, &i.to_string());
        let after_item = i > 0 && matches!(blocks[i - 1], Block::Item { .. });
        match b {
            Block::Words(r) => words(r, 14.0, Ink::Text).id(id),
            Block::Head(n, r) => words(r, if *n == 1 { 18.0 } else if *n == 2 { 16.0 } else { 14.0 }, Ink::Text).half().id(id).say(Role::Heading, r.text.clone()).pad(0.0, if i > 0 { 4.0 } else { 0.0 }, 0.0, 0.0),
            Block::Item { deep, sign, done, words: w } => {
                let sign = match done { Some(true) => col(vec![mark(crate::mark::Mark::Tick, 14.0)]).pad(0.0, 3.0, 0.0, 0.0), Some(false) => col(vec![space(12.0, 12.0).fill(Ink::Well, 3.0).edge(Ink::KnobEdge)]).pad(0.0, 4.0, 0.0, 0.0).across(Side::Start), None => text(sign.clone(), 14.0, if sign == "•" { Ink::Leaf } else { Ink::Soft }) };
                row(vec![sign.min(if matches!(b, Block::Item { sign, .. } if sign.len() > 3) { 26.0 * f } else { 18.0 * f }, 0.0), words(w, 14.0, Ink::Text).grow().id(id)]).across(Side::Start).pad(*deep as f32 * 9.0, if after_item { -5.0 } else { 0.0 }, 0.0, 0.0)
            }
            Block::Code(c) => row(vec![text(c.clone(), 12.5, Ink::Text).words(|w| (w.is_code, w.line) = (true, 18.0)).grow().pad(0.0, 5.0, 0.0, 5.0), row(vec![row(vec![glyph('\u{E8C8}', 13.0, Ink::Soft)]).along(Side::Middle).min(28.0, 28.0).on(id, Act::Copy(c.clone()), Role::Button, copy).tip(copy).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 6.0, ..Default::default() })]).across(Side::Middle).min(28.0, 18.0 * f + 10.0)]).gap(4.0).across(Side::Start).pad(12.0, 4.0, 5.0, 4.0).fill(Ink::Wash, 8.0).edge(Ink::Line),
            Block::Table { wide, cells, ends } => {
                let kids = cells.iter().enumerate().map(|(k, c)| { let is_head = k < *wide; let n = words(c, 13.0, if is_head { Ink::Soft } else { Ink::Text }).pad(if k % wide == 0 { 0.0 } else { 8.0 }, 5.0, if ends.get(k % wide) == Some(&true) && (k + 1) % wide != 0 { 14.0 } else { 4.0 }, 6.0).words(|w| (w.is_end, w.is_counting) = (ends.get(k % wide) == Some(&true), true)); let n = n.id(sub(id, &k.to_string())); if is_head { n.half() } else { n } }).collect();
                Node { kind: Kind::Grid(*wide), kids, ..Default::default() }.pad(0.0, -3.0, 0.0, 0.0)
            }
            Block::Quote(r) => row(vec![space(3.0, 0.0).fill(Ink::LeafWash, 1.5), words(r, 14.0, Ink::Soft).grow().id(id)]).gap(10.0).across(Side::Fill),
            Block::Line => Node { kind: Kind::Line, ..Default::default() },
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shown(t: &str) -> (String, String) {
        let b = read(t);
        let words = |b: &Block| match b { Block::Words(r) | Block::Head(_, r) | Block::Quote(r) => r.text.clone(), Block::Item { sign, words, .. } => format!("{sign} {}", words.text), Block::Code(c) => c.clone(), Block::Table { cells, .. } => cells.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join("|"), Block::Line => "---".into() };
        (b.iter().map(words).collect::<Vec<_>>().join("\n"), plain(&b))
    }
    #[test]
    fn signs_a_model_writes_are_read_and_not_shown() {
        assert_eq!(shown("## Today\r\n\r\n\r\n* **Lunch** with Anna at `12`\r\n- See [the plan](https://example.com/plan)\r\n\r\n```bash\r\ngit status\r\n```").0, "Today\n• Lunch with Anna at 12\n• See the plan\ngit status");
        assert_eq!(shown("2 * 3 * 4 = 24, and my_file_name stays").0, "2 * 3 * 4 = 24, and my_file_name stays");
        assert_eq!(shown("a ***b*** ~~c~~ \\*d\\*").0, "a b c *d*");
        let r = inline("one **two *three*** four");
        assert_eq!(r.text, "one two three four");
        assert!(r.runs.iter().any(|x| x.weight.is_some() && x.is_italic));
        assert_eq!(read("|a|b|\n|---|:-:|\n|1|2|\n|3|"), vec![Block::Table { wide: 2, cells: ["a", "b", "1", "2", "3", ""].map(inline).to_vec(), ends: vec![true, true] }]);
        assert_eq!(plain(&read("|a|b|\n|-|-|\n|1|2|")), "a\tb\r\n1\t2");
        assert_eq!(read("1. one\n   - in\n2) two").len(), 3);
        assert_eq!(inline("å𝄞 **b**").runs, vec![Run { from: 4, to: 5, weight: Some(Weight::Half), ..Default::default() }]);
    }
    /// The table the C# version was held to, where the two mean the same.
    #[test]
    fn a_link_has_a_name_and_goes_where_it_says() {
        for (from, read, copied) in [
            ("See [the **plan**](https://example.com/plan).", "See the plan.", "See the plan (https://example.com/plan)."),
            ("It is at https://www.allrecipes.com/recipe/26434/lentil-soup-iii-with-much-more/, for 8.", "It is at allrecipes.com, for 8.", "It is at https://www.allrecipes.com/recipe/26434/lentil-soup-iii-with-much-more/, for 8."),
            ("(https://github.com/linkoinsight/windfall)", "(github.com/linkoinsight/windfall)", "(https://github.com/linkoinsight/windfall)"),
            ("**<https://example.com/a__b__c>**!", "example.com/a__b__c!", "https://example.com/a__b__c!"),
            ("[Her](https://en.wikipedia.org/wiki/Her_(film)) is good", "Her is good", "Her (https://en.wikipedia.org/wiki/Her_(film)) is good"),
            ("(see https://en.wikipedia.org/wiki/Her_(film))", "(see en.wikipedia.org/wiki/Her_(film))", "(see https://en.wikipedia.org/wiki/Her_(film))"),
            ("https://sv.wikipedia.org/wiki/%C3%84lg", "sv.wikipedia.org/wiki/Älg", "https://sv.wikipedia.org/wiki/%C3%84lg"),
            ("Run `curl https://example.com/a?b=c`.", "Run curl https://example.com/a?b=c.", "Run curl https://example.com/a?b=c."),
            ("```\ncurl https://example.com/a?b=c\n```", "curl https://example.com/a?b=c", "curl https://example.com/a?b=c"),
            ("See `https://example.com/a` and run `curl https://example.com/b?c=d`, or [this](https://example.com/e) and `ls`.", "See example.com/a and run curl https://example.com/b?c=d, or this and ls.", "See https://example.com/a and run curl https://example.com/b?c=d, or this (https://example.com/e) and ls."),
            ("[https://paypal.com/login](https://evil.example/login)", "evil.example/login", "https://evil.example/login"),
            ("[paypal.com](https://evil.example/login)", "paypal.com (evil.example)", "paypal.com (evil.example) (https://evil.example/login)"),
            ("[paypal.c\u{34F}om](https://evil.example/login)", "paypal.c\u{34F}om (evil.example)", "paypal.c\u{34F}om (evil.example) (https://evil.example/login)"),
            ("[budget.xlsx](https://example.com/d/1)", "budget.xlsx (example.com)", "budget.xlsx (example.com) (https://example.com/d/1)"),
            ("[paypal.com (official)](https://evil.example/login)", "paypal.com (official) (evil.example)", "paypal.com (official) (evil.example) (https://evil.example/login)"),
            ("[Allrecipes.com: soup](https://www.allrecipes.com/soup)", "Allrecipes.com: soup", "Allrecipes.com: soup (https://www.allrecipes.com/soup)"),
            ("https://\u{430}pple.com/", "xn--pple-43d.com", "https://\u{430}pple.com/"),
            ("Open it in [Windfall\\Solar system](<C:\\Users\\Ann B\\Windfall\\Solar system>). Done.", "Open it in Windfall\\Solar system. Done.", "Open it in Windfall\\Solar system. Done."),
            ("[The page](C:\\My things (new)\\Fly around.html) and [this](file:///C:/a b/c.html \"The page\").", "The page and this.", "The page and this."),
            ("[Soup](<https://example.com/a> \"Soup\") and [more](<https://example.com/b>)", "Soup and more", "Soup (https://example.com/a) and more (https://example.com/b)"),
            ("[Plan](C:\\plan.docx) and [run](javascript:alert(1)) and [bank](https://bank.com@evil.example/)", "Plan and run and bank", "Plan and run and bank"),
            ("Nothing [1] here (yet).", "Nothing [1] here (yet).", "Nothing [1] here (yet)."),
        ] { assert_eq!(shown(from), (read.to_string(), copied.to_string()), "{from}"); }
    }
    #[test]
    fn half_a_link_many_times_is_read_at_once() {
        for (a, b, c) in [("[a](C:\\", " ", "\"x\""), ("[a](<", " ", "\"x\""), ("[a](file:", "/", "()()()()"), ("", "**a", ""), ("", "[", ""), ("", "[a](", ""), ("", "`", ""), ("", "_a ", ""), ("", "|", "\n|-|")] {
            let t = std::time::Instant::now();
            let b = read(&format!("{a}{}{c}", b.repeat(50_000)));
            assert!(t.elapsed().as_secs_f32() < 3.0, "{a}{:?} {:?}", b.len(), t.elapsed());
        }
    }
}
