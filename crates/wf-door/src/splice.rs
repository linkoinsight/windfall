//! One entry written into somebody's settings or taken out of them, and every other byte left where it is: remarks, order, line ends, commas too many.
use std::ops::Range;
use wf_base::json::write_str;

/// Why nothing was changed.
pub type No = &'static str;
const BROKEN: No = "it cannot be read as it stands";

// ---- JSON as people write it

struct Member { key: String, at: usize, value: Range<usize> }
/// `end` is where the closing bracket stands.
struct Object { end: usize, all: Vec<Member> }

fn byte(t: &str, i: usize) -> u8 { t.as_bytes().get(i).copied().unwrap_or(0) }
/// Past spaces and remarks.
fn space(t: &str, mut i: usize) -> usize {
    loop {
        i += t.get(i..).map_or(0, |r| r.len() - r.trim_start_matches([' ', '\t', '\r', '\n']).len());
        let rest = t.get(i..).unwrap_or("");
        if rest.starts_with("//") { i += rest.find('\n').unwrap_or(rest.len()); } else if rest.starts_with("/*") { i += rest.find("*/").map_or(rest.len(), |n| n + 2); } else { return i; }
    }
}
fn string(t: &str, i: usize) -> Option<usize> {
    if byte(t, i) != b'"' { return None; }
    let mut i = i + 1;
    loop { match t.as_bytes().get(i)? { b'"' => return Some(i + 1), b'\\' => i += 2, _ => i += 1 } }
}
/// Where what begins at `i` ends.
fn value(t: &str, mut i: usize) -> Option<usize> {
    match byte(t, i) {
        b'"' => string(t, i),
        b'{' | b'[' => {
            let mut open = vec![byte(t, i)];
            i += 1;
            while let Some(&o) = open.last() {
                i = space(t, i);
                match t.as_bytes().get(i)? {
                    b'"' => { i = string(t, i)?; continue; }
                    c @ (b'{' | b'[') => open.push(*c),
                    c @ (b'}' | b']') => { if (o == b'{') != (*c == b'}') { return None; } open.pop(); }
                    _ => {}
                }
                i += 1;
            }
            Some(i)
        }
        _ => { let n = t.get(i..)?.find(|c: char| c.is_whitespace() || ",]}/".contains(c))?; (n > 0).then_some(i + n) }
    }
}
/// The object whose bracket stands at `at`.
fn object(t: &str, at: usize) -> Result<Object, No> {
    if byte(t, at) != b'{' { return Err("what stands there is no list of names and values"); }
    let (mut all, mut i) = (Vec::<Member>::new(), space(t, at + 1));
    while byte(t, i) != b'}' {
        let end = string(t, i).ok_or(BROKEN)?;
        let key = wf_base::json::Json::parse(t.get(i..end).unwrap_or("")).map_err(|_| BROKEN)?.text().to_string();
        let colon = space(t, end);
        if byte(t, colon) != b':' { return Err(BROKEN); }
        let from = space(t, colon + 1);
        let to = value(t, from).ok_or(BROKEN)?;
        if all.iter().any(|m| m.key == key) { return Err("one name stands there twice"); }
        all.push(Member { key, at: i, value: from..to });
        i = space(t, to);
        match byte(t, i) { b',' => i = space(t, i + 1), b'}' => {} _ => return Err(BROKEN) }
    }
    Ok(Object { end: i, all })
}
/// The spaces its line begins with, when nothing else stands before it there.
fn indent(t: &str, at: usize) -> Option<&str> { let line = t.get(..at)?; let line = line.get(line.rfind('\n')? + 1..)?; line.trim_matches([' ', '\t']).is_empty().then_some(line) }
fn begins(t: &str, at: usize) -> &str { let line = t.get(..at).unwrap_or(""); let line = line.get(line.rfind('\n').map_or(0, |n| n + 1)..).unwrap_or(""); line.get(..line.len() - line.trim_start_matches([' ', '\t']).len()).unwrap_or("") }
fn quoted(s: &str) -> String { let mut o = String::new(); write_str(&mut o, s); o }
fn put_in(t: &str, r: Range<usize>, new: &str) -> String { [t.get(..r.start).unwrap_or(""), new, t.get(r.end..).unwrap_or("")].concat() }

/// How the file is written: its line ends, and one step inwards.
struct Hand { line: &'static str, step: String }
fn hand(t: &str) -> Hand {
    let step = object(t, space(t, 0)).ok().and_then(|o| indent(t, o.all.first()?.at)).filter(|s| !s.is_empty()).unwrap_or("  ");
    Hand { line: if t.contains("\r\n") { "\r\n" } else { "\n" }, step: step.into() }
}

/// A value for `key` in the object at `at`: in the place of the one there, or behind all others.
fn put(t: &str, at: usize, key: &str, new: &dyn Fn(&str) -> String, h: &Hand) -> Result<String, No> {
    let o = object(t, at)?;
    if let Some(m) = o.all.iter().find(|m| m.key == key) { return Ok(put_in(t, m.value.clone(), &new(begins(t, m.at)))); }
    let Some(last) = o.all.last() else {
        let (outer, line) = (begins(t, at), h.line);
        let inner = format!("{outer}{}", h.step);
        let text = format!("{line}{inner}{}: {}{line}{outer}", quoted(key), new(&inner));
        // What is between the brackets, a remark perhaps, stays before it.
        let kept = t.get(at + 1..o.end).unwrap_or("").trim_end();
        return Ok(put_in(t, at + 1..o.end, &format!("{kept}{text}")));
    };
    // Behind everything that stands before the bracket: a remark on the last one belongs to that one.
    let end = t.get(..o.end).map_or(o.end, |b| b.trim_end().len());
    let has_comma = byte(t, space(t, last.value.end)) == b',';
    let (between, text) = match indent(t, last.at) {
        Some(i) => (format!("{}{i}", h.line), new(i)),
        // Not behind a remark on the same line: it would be a part of it.
        None if t.get(last.value.end..end).is_some_and(|b| b.contains("//")) => { let i = format!("{}{}", begins(t, at), h.step); (format!("{}{i}", h.line), new(&i)) }
        None => (" ".into(), new(begins(t, last.at))),
    };
    let new = format!("{between}{}: {text}{}", quoted(key), if has_comma { "," } else { "" });
    let t = put_in(t, end..end, &new);
    Ok(if has_comma { t } else { put_in(&t, last.value.end..last.value.end, ",") })
}
fn take(t: &str, at: usize, key: &str) -> Result<String, No> {
    let o = object(t, at)?;
    let Some(i) = o.all.iter().position(|m| m.key == key) else { return Ok(t.into()) };
    let Some(m) = o.all.get(i) else { return Err(BROKEN) };
    let after = space(t, m.value.end);
    let has_comma = byte(t, after) == b',';
    let mut end = if has_comma { after + 1 } else { m.value.end };
    let before = t.get(..m.at).unwrap_or("");
    let mut from = m.at;
    // Whole lines go whole.
    let rest = t.get(end..).unwrap_or("");
    let line = rest.find('\n').unwrap_or(rest.len());
    if indent(t, m.at).is_some() && rest.get(..line).unwrap_or("").trim().is_empty() { from = before.trim_end_matches([' ', '\t']).trim_end_matches('\n').trim_end_matches('\r').len(); end += line; if t.get(..end).is_some_and(|b| b.ends_with('\r')) { end -= 1; } } else if !has_comma { from = before.trim_end().len(); }
    let mut new = put_in(t, from..end, "");
    // The one before it is the last now, and had a comma for it.
    if !has_comma && let Some(p) = i.checked_sub(1).and_then(|p| o.all.get(p)) { let c = space(t, p.value.end); if byte(t, c) == b',' { new = put_in(&new, c..c + 1, ""); } }
    if o.all.len() == 1 && let Ok(o) = object(&new, at) && new.get(at + 1..o.end).is_some_and(|b| b.trim().is_empty()) { new = put_in(&new, at + 1..o.end, ""); }
    Ok(new)
}

/// What is wanted in an entry: a name and its value as JSON. Only a name says that it has to go. `true` is for what is only written where nothing stands yet.
pub type Field<'a> = (&'a str, Option<String>, bool);

fn walk(t: &str, path: &[&str]) -> Result<Option<usize>, No> {
    let mut at = space(t, 0);
    for key in path { match object(t, at)?.all.iter().find(|m| m.key == *key) { Some(m) => at = m.value.start, None => return Ok(None) } }
    Ok(Some(at))
}
pub fn json_put(t: &str, path: &[&str], fields: &[Field]) -> Result<String, No> {
    let mut t = if t.trim().is_empty() { "{}\n".to_string() } else { t.to_string() };
    let h = hand(&t);
    if byte(&t, space(&t, object(&t, space(&t, 0))?.end + 1)) != 0 { return Err(BROKEN); }
    // The way there, and then the entry itself, each made when it is missing.
    for n in 1..=path.len() {
        if walk(&t, path.get(..n).unwrap_or(&[]))?.is_some() { continue; }
        let (Some(up), Some(key)) = (walk(&t, path.get(..n - 1).unwrap_or(&[]))?, path.get(n - 1)) else { return Err(BROKEN) };
        t = put(&t, up, key, &|_| "{}".into(), &h)?;
    }
    for (key, new, only_new) in fields {
        let at = walk(&t, path)?.ok_or(BROKEN)?;
        match new { None => t = take(&t, at, key)?, Some(v) if !only_new || !object(&t, at)?.all.iter().any(|m| m.key == *key) => t = put(&t, at, key, &|_| v.clone(), &h)?, _ => {} }
    }
    Ok(t)
}
pub fn json_take(t: &str, path: &[&str]) -> Result<String, No> {
    let Some((key, up)) = path.split_last() else { return Ok(t.into()) };
    match walk(t, up)? { Some(at) => take(t, at, key), None => Ok(t.into()) }
}

// ---- TOML: only as much of it as is needed to find where a table begins and ends

struct Table { path: Vec<String>, lines: Range<usize> }

fn keys(s: &str) -> Vec<String> {
    let (mut all, mut one, mut open) = (Vec::new(), String::new(), None::<char>);
    for c in s.chars() { match open { Some(q) if c == q => open = None, Some(_) => one.push(c), None => match c { '"' | '\'' => open = Some(c), '.' => all.push(std::mem::take(&mut one)), c if c.is_whitespace() => {} c => one.push(c) } } }
    all.push(one);
    all
}
/// Goes on with what a line leaves open: a text of several lines, or a list.
fn left_open(line: &str, open: &mut Option<&'static str>, depth: &mut i32) {
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(q) = *open {
            match rest.find(q) { Some(n) if q == "\"\"\"" && rest.get(..n).is_some_and(|b| (b.len() - b.trim_end_matches('\\').len()) % 2 == 1) => rest = rest.get(n + 1..).unwrap_or(""), Some(n) => { *open = None; rest = rest.get(n + 3..).unwrap_or("").trim_start_matches(q.chars().next().unwrap_or('"')); } None => return }
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        let after = rest.get(c.len_utf8()..).unwrap_or("");
        match c {
            '#' => return,
            '"' | '\'' => {
                let three = if c == '"' { "\"\"\"" } else { "'''" };
                if rest.starts_with(three) { *open = Some(three); rest = rest.get(3..).unwrap_or(""); continue; }
                let (mut end, mut escaped) = (after.len(), false);
                for (i, d) in after.char_indices() { if escaped { escaped = false; } else if d == '\\' && c == '"' { escaped = true; } else if d == c { end = i + 1; break; } }
                rest = after.get(end..).unwrap_or("");
                continue;
            }
            '[' | '{' => *depth += 1,
            ']' | '}' => *depth -= 1,
            _ => {}
        }
        rest = after;
    }
}
/// The lines with their ends, and what tables they are. The first is what stands before any.
fn tables(t: &str) -> (Vec<&str>, Vec<Table>) {
    let lines: Vec<&str> = t.split_inclusive('\n').collect();
    let mut all = vec![Table { path: Vec::new(), lines: 0..0 }];
    let (mut open, mut depth) = (None, 0);
    for (i, l) in lines.iter().enumerate() {
        let s = l.trim();
        if open.is_none() && depth <= 0 && s.starts_with('[') {
            depth = 0;
            let name = s.trim_start_matches('[');
            let end = { let mut q = None; name.char_indices().find(|(_, c)| { match q { Some(o) => { if *c == o { q = None; } false } None => { if *c == '"' || *c == '\'' { q = Some(*c); } *c == ']' } } }).map_or(name.len(), |(i, _)| i) };
            if let Some(b) = all.last_mut() { b.lines.end = i; }
            all.push(Table { path: keys(name.get(..end).unwrap_or("")), lines: i..i });
        } else { left_open(l, &mut open, &mut depth); }
    }
    if let Some(b) = all.last_mut() { b.lines.end = lines.len(); }
    (lines, all)
}
/// The name before "=" on that line.
fn name_of(l: &str) -> Option<Vec<String>> { let l = l.trim_start(); if l.starts_with(['#', '[']) { return None; } let mut q = None; let end = l.char_indices().find(|(_, c)| match q { Some(o) => { if *c == o { q = None; } false } None => { if *c == '"' || *c == '\'' { q = Some(*c); } *c == '=' } })?.0; Some(keys(l.get(..end)?)) }

fn is_at(t: &Table, path: &[&str]) -> bool { t.path.len() >= path.len() && t.path.iter().zip(path).all(|(a, b)| a == b) }
/// Somebody can have written the entry in another way than as a table of its own. That is theirs to change.
fn other_way(lines: &[&str], all: &[Table], path: &[&str]) -> bool {
    all.iter().filter(|t| t.path.len() < path.len() && is_at_start(t, path)).any(|t| lines.get(t.lines.clone()).unwrap_or_default().iter().filter_map(|l| name_of(l)).any(|n| { let full: Vec<&str> = t.path.iter().chain(&n).map(String::as_str).collect(); full.iter().zip(path).all(|(a, b)| a == b) }))
}
fn is_at_start(t: &Table, path: &[&str]) -> bool { t.path.iter().zip(path).all(|(a, b)| a == b) }

pub fn toml_text(s: &str) -> String { if s.contains(['\'', '\n', '\r', '\t']) { quoted(s) } else { format!("'{s}'") } }
/// What `key` is in the table with that path: its line, and what stands behind the "=".
fn toml_line<'a>(lines: &[&'a str], t: &Table, key: &str) -> Option<(usize, &'a str)> { t.lines.clone().skip(1).find_map(|i| { let l = lines.get(i)?; (name_of(l)? == [key]).then(|| l.split_once('=').map(|(_, v)| (i, v.trim())))? }) }
/// A text or a word there, as far as this has to understand it.
pub fn toml_get(t: &str, path: &[&str], key: &str) -> Option<String> {
    let (lines, all) = tables(t);
    let v = toml_line(&lines, all.iter().find(|t| t.path == path)?, key)?.1;
    match v.chars().next()? {
        '\'' => v.get(1..)?.split_once('\'').map(|(a, _)| a.into()),
        '"' => { let end = string(v, 0)?; wf_base::json::Json::parse(v.get(..end)?).ok()?.str().map(String::from) }
        _ => Some(v.split(['#', ' ', '\t']).next().unwrap_or("").into()),
    }
}
pub fn toml_has(t: &str, path: &[&str]) -> bool { tables(t).1.iter().any(|t| t.path == path) }

pub fn toml_put(t: &str, path: &[&str], fields: &[Field]) -> Result<String, No> {
    let line = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let (lines, all) = tables(t);
    if other_way(&lines, &all, path) { return Err("it stands there in another way than as a table of its own"); }
    let mut new: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    if let Some(l) = new.last_mut() && !l.ends_with('\n') { l.push_str(line); }
    let mut its = all.iter().filter(|t| t.path == path);
    let Some(at) = its.next() else {
        if !new.is_empty() { new.push(line.into()); }
        new.push(format!("[{}]{line}", path.join(".")));
        for (k, v, _) in fields { if let Some(v) = v { new.push(format!("{k} = {v}{line}")); } }
        return Ok(new.concat());
    };
    if its.next().is_some() { return Err("one name stands there twice"); }
    // From behind, so that the numbers of the lines before stay what they are.
    let mut add = Vec::new();
    let mut change = Vec::new();
    for (k, v, only_new) in fields {
        match (toml_line(&lines, at, k), v) {
            // A list can go on over several lines. Ours is the only one there, and it is empty.
            (Some((i, old)), Some(v)) if !only_new => { if old.starts_with('[') && !old.contains(']') { return Err("its arguments are written in a way that is not known here"); } change.push((i, Some(format!("{k} = {v}{line}")))); }
            (Some((i, _)), None) => change.push((i, None)),
            (None, Some(v)) => add.push(format!("{k} = {v}{line}")),
            _ => {}
        }
    }
    for (i, l) in change { if let Some(at) = new.get_mut(i) { *at = l.unwrap_or_default(); } }
    let behind = at.lines.start + 1;
    new.splice(behind..behind, add);
    Ok(new.concat())
}
pub fn toml_take(t: &str, path: &[&str]) -> Result<String, No> {
    let (lines, all) = tables(t);
    if other_way(&lines, &all, path) { return Err("it stands there in another way than as a table of its own"); }
    let mut keep = vec![true; lines.len()];
    for (i, t) in all.iter().enumerate().filter(|(_, t)| is_at(t, path)) {
        // Remarks and empty lines before the next table are about that one.
        let mut end = t.lines.end;
        if all.get(i + 1).is_some_and(|n| !is_at(n, path)) { while end > t.lines.start + 1 && lines.get(end - 1).is_some_and(|l| { let l = l.trim(); l.is_empty() || l.starts_with('#') }) { end -= 1; } }
        for i in t.lines.start..end { if let Some(k) = keep.get_mut(i) { *k = false; } }
        // The empty line it was set apart with.
        if end == lines.len() && let Some(b) = t.lines.start.checked_sub(1) && lines.get(b).is_some_and(|l| l.trim().is_empty()) && let Some(k) = keep.get_mut(b) { *k = false; }
    }
    Ok(lines.iter().zip(keep).filter(|(_, k)| *k).map(|(l, _)| *l).collect())
}
