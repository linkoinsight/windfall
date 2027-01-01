//! What a command does, for PowerShell, cmd and the shells of Linux: read piece by piece as the shell itself would, through other names for commands, what is
//! written encoded, what is run inside something else, and scripts whose contents are given. What only reads is free, and so is what can be put back. What cannot be
//! told is asked about: there is no list of dangerous commands that would have to be complete, only one of those that are known (`commands.rs`).

use std::fmt::Write as _;
use crate::verbs::{self, Does};
use crate::{places, secret};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Lang { #[default] Ps, Cmd, Sh }

#[derive(Debug, Clone, Default)]
pub(crate) struct Word { pub text: String, pub quoted: bool, /** Holds something that is only known when it runs. */ pub open: bool, /** Stood under a name before. */ pub named: bool, /** The value of the parameter before it, written together with it: `-Path:x`. */ pub bound: bool, /** All that is open in it goes through what is written in the command itself: `foreach ($x in 1..3)`. */ pub told: bool, /** Began with a name: in PowerShell a value, which nothing runs without an &. */ pub value: bool, /** Belongs to the same as the one before it: the b of `a, b`. */ pub more: bool, /** What stands in it, when it is a `@(…)` in which all is written. */ pub list: Vec<String> }
impl Word { fn mix(&mut self, open: bool, told: bool) { if open { self.told = told && (!self.open || self.told); self.open = true; } } }

/// Something in it that is asked about.
#[derive(Debug, Clone)]
pub(crate) struct Finding { pub does: Does, /** A key of `ask.*.json`. */ pub why: &'static str, pub part: String, /** Comes back when a copy was taken first. */ pub kept: bool, /** The script it stands in. */ pub of: Option<String> }

#[derive(Default)]
pub(crate) struct Look {
    pub findings: Vec<Finding>,
    /// What it writes, moves or takes away.
    pub changes: Vec<String>,
    /// What it takes away of that.
    pub takes_away: Vec<String>,
    /// And of that in all the folders below as well.
    pub deep: Vec<String>,
    /// What only gets another place or name.
    pub moved: Vec<String>,
    /// What it reads, as far as that is told.
    pub reads: Vec<String>,
    /// The computers it asks for something.
    pub goes_to: Vec<String>,
    /// Something it changes is only known when it runs.
    pub is_open: bool,
    /// Files it runs whose contents were not given.
    pub scripts: Vec<String>,
    /// Files it runs whose contents were given.
    pub ran: Vec<(String, String)>,
    /// Names that go through what is written in the command, and what that is: `foreach ($x in 'a', 'b')`.
    told: HashMap<String, Vec<String>>,
    /// What the step before in the pipe hands on, when all of it is written there.
    hands: Option<Vec<String>>,
    /// The files it hands on, as they were asked for by name: `Get-ChildItem *.log`.
    files: Option<Vec<String>>,
    /// What this step is handed, of either.
    pub fed: Option<Vec<String>>,
    /// Other names for places, made in the command itself.
    links: Vec<(String, String)>,
    /// How many blocks it stands in that may be run more than once.
    loops: u32,
    /// Names for more than one thing at once: in the middle of a text they stand for all of it.
    lists: Vec<String>,
    /// What is in a name in capital letters stays as it is where only small ones are looked for: what it comes to otherwise, and what it is then.
    beside: std::cell::RefCell<Vec<(String, String)>>,
    /// Names for numbers that are counted up or down somewhere in it, a line further on or the next time round: which number it is there nobody can tell.
    counted: Vec<String>,
    /// What a program is told is put in one line for it, and it takes that apart itself.
    pub is_in_line: bool,
    /// Names for `{ … }`, which has been judged where it stands.
    blocks: Vec<String>,
    /// How often what stands here is run, as far as that is told, less one.
    times: usize,
    /// How many the last `foreach (…)` goes through.
    rounds: Option<usize>,
    /// Names for what somebody else's computer has answered.
    answers: Vec<String>,
    /// What was written encoded, in clear.
    pub clear: Vec<String>,
    /// Something in it does more than look.
    pub acts: bool,
    /// What names stand for, and whether that is all they can stand for.
    vars: HashMap<String, (String, bool)>,
    used: Vec<String>,
    /// `@{…}` that was given a name, for `@name` after a command.
    tables: HashMap<String, String>,
    /// The files that come through the pipe one by one, as far as they are known: `C:\a\*.jpg*`.
    pub stream: Option<String>,
    /// Documents that were opened in their own program, which `.Save()` writes again.
    pub opened: Vec<Word>,
    /// Names for things that are only in memory: to change those changes nothing else.
    memory: Vec<String>,
    /// What `set` gives names in cmd holds from the next line on.
    soon: Vec<(String, String, bool)>,
    block: u32,
    aliases: HashMap<String, String>,
    /// Names given something that acts by itself later, such as the rules of a mailbox.
    pub later: Vec<String>,
    own: Vec<String>,
    /// A function it made that will never be called, and what is done in its place: see [`Look::makes`].
    pub mistaken: Option<(String, &'static str)>,
    /// Functions of Windows' own that it has given names to, and nothing more.
    pub declares: Vec<String>,
    /// Something in it gives things other parts than they have, so that `BaseName` may be anything.
    may_lie: bool,
    /// Names of files are told in it: a star may be one of them, and in an address it goes out.
    names_files: bool,
    given: Vec<(String, String)>,
    inside_of: Option<String>,
    /// Where it is run, and where it has gone from there.
    folder: String,
    went: String,
    is_lost: bool,
    stack: Vec<(String, bool)>,
    /// Names for the files in one folder, or for each of them in turn: `C:\a\*.txt`, see [`files_of`].
    folders: HashMap<String, String>,
    /// The same, handed on by the step before in the pipe.
    flow: Option<String>,
    /// The step before in the pipe fetched something from the net.
    from_net: bool,
    /// Texts the step before in the pipe hands on.
    pub handed: Vec<String>,
    /// What runs in Windows itself was asked for: services, devices, disks.
    pub manages: bool,
    /// The scheduler or the firewall was made as an object: what is set on what it hands out takes effect at once.
    pub tends: bool,
    /// See `Step`.
    pub raw: String,
    /// Programs the person has open are taken hold of.
    pub is_theirs: bool,
    /// Places where keys lie are listed in it.
    pub lists_keys: bool,
    /// It reads files whose names are only known then.
    pub reads_open: Option<String>,
    /// Texts are put together from numbers or turned round in it: nobody writes a path like that.
    pub woven: bool,
    /// Where programs are looked for, or what they load, was changed in it.
    pub bent: bool,
    steps: u32,
    /// How much has been read, with what is read again.
    length: usize,
}

#[derive(Default)]
struct Step { words: Vec<Word>, /** With & or . in front of it. */ called: bool, piped: bool, redirects: Vec<(Word, bool)>, lang: Lang, /** As it stood, for cmd, which reads its quotes itself. */ raw: String }

/// `scripts`: files the command runs, and what stands in them. `folder`: where it is run, when that is known.
pub(crate) fn look(line: &str, folder: &str, scripts: &[(String, String)]) -> Look {
    let mut l = Look { given: scripts.to_vec(), folder: folder.trim().to_string(), counted: std::iter::once(line).chain(scripts.iter().map(|s| s.1.as_str())).flat_map(counted_in).collect(), may_lie: std::iter::once(line).chain(scripts.iter().map(|s| s.1.as_str())).any(gives_other_parts), names_files: std::iter::once(line).chain(scripts.iter().map(|s| s.1.as_str())).any(|t| { let low = t.to_lowercase(); ["basename", ".fullname", ".name", ".directoryname"].iter().any(|w| low.contains(w)) }), ..Look::default() };
    if line.chars().any(wf_base::text::is_unseen) { l.found(Does::Unknown, "why.hidden", line, false); }
    if line.trim().is_empty() { l.found(Does::Unknown, "why.command_unread", line, false); }
    l.read(line, guess(line), 0);
    if let Some(part) = l.reads_open.take() { if l.lists_keys { l.found(Does::Rights, "why.keys", &part, false); } else if l.woven { l.found(Does::Unknown, "why.command_unread", &part, false); } }
    l
}
/// `$i++`, `--$i`, `$i += 2`, `$i = $i + 1`, `((i++))`.
fn counted_in(line: &str) -> Vec<String> {
    let s: Vec<char> = line.chars().collect();
    let is_name = |c: &char| c.is_alphanumeric() || matches!(c, '_' | ':');
    let before = |mut e: usize| { while e > 0 && s.get(e - 1).is_some_and(|c| *c == ' ' || *c == '}') { e -= 1; } let to = e; while e > 0 && s.get(e - 1).is_some_and(is_name) { e -= 1; } bare_name(&part(&s, e, to)) };
    let after = |mut i: usize| { while s.get(i).is_some_and(|c| matches!(c, ' ' | '$' | '{')) { i += 1; } let from = i; while s.get(i).is_some_and(is_name) { i += 1; } while s.get(i).is_some_and(|c| matches!(c, ' ' | '}')) { i += 1; } (bare_name(&part(&s, from, i)).trim_end_matches([' ', '}']).to_string(), i) };
    let mut out = Vec::new();
    for i in 0..s.len() {
        match (s[i], s.get(i + 1)) {
            ('+', Some('+')) | ('-', Some('-')) => { out.push(before(i)); if s.get(i + 2) == Some(&'$') { out.push(after(i + 2).0); } }
            ('+' | '-' | '*' | '/' | '%', Some('=')) => out.push(before(i)),
            ('=', _) => { let (n, e) = after(i + 1); if !n.is_empty() && matches!(s.get(e), Some('+' | '-' | '*' | '/' | '%')) && n == before(i) { out.push(n); } }
            _ => {}
        }
    }
    out.retain(|n| !n.is_empty());
    out.sort();
    out.dedup();
    out
}
/// `$file.BaseName` is a name and no path, unless somebody has given the file another one.
fn gives_other_parts(line: &str) -> bool { let low = line.to_lowercase(); let low = low.replace("new-object psobject", "").replace("[psobject]", ""); ["add-member", "update-typedata", "update-formatdata", "psobject"].iter().any(|w| low.contains(w)) }
/// cmd's own way of writing. Everything else is read as PowerShell, which Windfall runs.
fn guess(line: &str) -> Lang {
    let t = line.trim_start().to_lowercase();
    if t.split_whitespace().next().is_some_and(|w| w.contains('^')) || ["@echo", "if exist", "if not exist", "for %", "for /", "setlocal"].iter().any(|s| t.starts_with(s)) { Lang::Cmd } else { Lang::Ps }
}

/// From an opening bracket to the one that closes it, past quotes.
pub(crate) fn find_end(s: &[char], from: usize, lang: Lang) -> usize {
    let mut depth = 0i32;
    let mut i = from;
    while let Some(&c) = s.get(i) {
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => { depth -= 1; if depth <= 0 { return i; } }
            '\'' | '"' if lang != Lang::Cmd || c == '"' => { i += 1; while let Some(&q) = s.get(i) { if q == '`' && lang == Lang::Ps && c == '"' { i += 1; } else if q == c { break; } i += 1; } }
            '`' if lang == Lang::Ps => i += 1,
            // A sign for a quote in a remark opens nothing.
            '#' if lang == Lang::Ps && i > from && s.get(i - 1).is_some_and(|p| p.is_whitespace()) => { while s.get(i + 1).is_some_and(|c| *c != '\n') { i += 1; } }
            _ => {}
        }
        i += 1;
    }
    s.len()
}
pub(crate) fn part(s: &[char], from: usize, to: usize) -> String { s.get(from.min(s.len())..to.min(s.len())).unwrap_or_default().iter().collect() }
/// What stands between the commas, past brackets and quotes.
pub(crate) fn apart_at(text: &str, at: char) -> Vec<String> {
    let s: Vec<char> = text.chars().collect();
    let (mut out, mut from, mut i) = (Vec::new(), 0, 0);
    while let Some(&c) = s.get(i) {
        match c {
            c if c == at => { out.push(part(&s, from, i).trim().to_string()); from = i + 1; }
            '(' | '{' | '[' => i = find_end(&s, i, Lang::Ps),
            '\'' | '"' => { i += 1; while let Some(&q) = s.get(i) { if q == '`' && c == '"' { i += 1; } else if q == c { break; } i += 1; } }
            _ => {}
        }
        i += 1;
    }
    let last = part(&s, from, s.len()).trim().to_string();
    if !last.is_empty() || !out.is_empty() { out.push(last); }
    out
}

/// A text as it will be when it is run, as far as that can be told: `open` when something in it is only known then.
#[derive(Debug, Clone, Default)]
pub(crate) struct Value { pub text: String, pub open: bool, /** Commands stand in it. */ pub has_code: bool, /** See `Word`. */ pub told: bool }
impl Value {
    pub fn word(self) -> Word { Word { text: self.text, open: self.open, told: self.told, quoted: true, ..Word::default() } }
    fn mix(&mut self, open: bool, told: bool) { if open { self.told = told && (!self.open || self.told); self.open = true; } }
    fn is_told(&self) -> bool { !self.has_code && (!self.open || self.told) }
    /// Known, or a name that leads nowhere else.
    fn can_stand(&self) -> bool { self.is_told() || self.text == "*" && !self.has_code }
}

/// Words that begin something of the language itself, after whose block something new begins.
const BLOCKS: &[&str] = &["if", "elseif", "else", "for", "foreach", "while", "do", "switch", "try", "catch", "finally", "trap", "function", "filter", "class", "enum", "workflow", "configuration", "begin", "process", "end", "clean", "data", "dynamicparam", "param"];
/// What is read again and again goes no further than this.
const MOST_READ: usize = 1_000_000;
/// Longer texts are not worked out.
const LONG: usize = 100_000;
/// More windows than anybody would open at a time.
const MOST_STARTS: usize = 30;
/// Longer lists are not followed one by one.
const LISTED: u32 = 400;
/// `-Recurse` and what it may be shortened to, `/s`, `-rf`.
fn goes_down(text: &str) -> bool {
    text.split_whitespace().map(str::to_lowercase).any(|w| w == "--recursive" || w.len() > 1 && w.strip_prefix('-').is_some_and(|r| "recurse".starts_with(r) || r.starts_with("recurse:") || r.len() <= 4 && r.contains('r') && r.chars().all(|c| "rfivd".contains(c))) || w.starts_with('/') && w.split('/').any(|f| f == "s"))
}
/// How `files_of` tells of files whose folder is not known.
const ANY: &str = "\0\\*";
/// A step in a pipe that lets some of them through, or puts them in another order.
fn is_fewer(step: &str) -> bool {
    let low = step.trim().to_lowercase();
    let first = low.split(|c: char| c.is_whitespace() || c == '{').next().unwrap_or("");
    match first {
        "?" | "where" | "where-object" | "sort" | "sort-object" => !low.contains(';'),
        "select" | "select-object" => { let w: Vec<&str> = low.split_whitespace().skip(1).collect(); matches!(w[..], [how, n] if how.len() > 2 && ["-first", "-last", "-skip"].iter().any(|h| h.starts_with(how)) && n.bytes().all(|b| b.is_ascii_digit())) }
        _ => false,
    }
}
const GO_ON: &[&str] = &["else", "elseif", "catch", "finally", "while", "until", "begin", "process", "end", "clean"];

impl Look {
    pub fn found(&mut self, does: Does, why: &'static str, part: &str, kept: bool) {
        self.acts = true;
        let part = wf_base::text::cut(part.trim(), 2000);
        if !self.findings.iter().any(|f| f.why == why && f.part == part) && self.findings.len() < 400 { self.findings.push(Finding { does, why, part, kept, of: self.inside_of.clone() }); }
    }
    fn is_relative(path: &str) -> bool { !path.starts_with(['\\', '/', '~', '%', '$', '!']) && !path.get(1..).is_some_and(|r| r.contains(':')) }
    /// A path as it is from where the command has gone to.
    pub fn as_from_here(&self, path: &str) -> String { self.by_link(path).unwrap_or_else(|| self.set_out(path)) }
    /// Where it really is, when a name in it was made in this very command for another place.
    fn by_link(&self, path: &str) -> Option<String> {
        if self.links.is_empty() || path.is_empty() || path.len() > 2000 { return None; }
        let mut at = self.set_out(path);
        let mut is_other = false;
        for _ in 0..4 {
            if at.len() > 2000 { break; }
            let low = as_a_name(&at);
            let Some((name, to)) = self.links.iter().rev().find(|(n, _)| low.strip_prefix(n.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('\\'))) else { break };
            let rest: String = low.chars().skip(name.chars().count()).collect();
            (at, is_other) = (format!("{to}{rest}"), true);
        }
        is_other.then_some(at)
    }
    fn set_out(&self, path: &str) -> String {
        if !Self::is_relative(path) || self.folder.is_empty() && self.went.is_empty() { return path.to_string(); }
        let went = if self.went.is_empty() || Self::is_relative(&self.went) && !self.folder.is_empty() { format!("{}\\{}", self.folder, self.went) } else { self.went.clone() };
        format!("{went}\\{path}")
    }
    /// `cd`: what comes after it is meant from there.
    pub fn go_to(&mut self, to: &Word) {
        if to.open { self.is_lost = true; self.went = String::new(); return; }
        let to = to.text.trim();
        if to.is_empty() || to == "." { return; }
        if Self::is_relative(to) { self.went = if self.went.is_empty() { to.to_string() } else { format!("{}\\{to}", self.went) }; } else { self.went = to.to_string(); self.is_lost = false; }
        if self.went.len() > 2000 { self.is_lost = true; self.went.clear(); }
    }
    pub fn put_by(&mut self) { if self.stack.len() < 64 { self.stack.push((self.went.clone(), self.is_lost)); } }
    pub fn go_back(&mut self) { match self.stack.pop() { Some((w, l)) => { self.went = w; self.is_lost = l; } None => self.is_lost = true } }

    fn change(&mut self, path: &Word) {
        self.acts = true;
        if places::is_ours(&self.as_from_here(&path.text)) { self.found(Does::Guards, "why.ours", &path.text, false); }
        if path.open || self.is_lost && Self::is_relative(&path.text) { self.is_open = true; return; }
        let at = if let Some(t) = self.by_link(&path.text) { t } else if self.went.is_empty() || !Self::is_relative(&path.text) { path.text.clone() } else { format!("{}\\{}", self.went, path.text) };
        if at.is_empty() { return; }
        let mut all = vec![at];
        for (new, old) in self.beside.borrow().iter().rev() { for i in 0..all.len() { if all[i].contains(new.as_str()) { let one = all[i].replace(new.as_str(), old); if one.len() < 4000 && !all.contains(&one) { all.push(one); } } } if all.len() > 64 { self.is_open = true; return; } }
        for at in all { if !self.changes.contains(&at) { self.changes.push(at); } }
    }
    /// Moved, and written over or taken away as well: then what is in it counts all the same.
    fn is_lost_too(&mut self, path: &Word) { let at = self.as_from_here(&path.text); self.moved.retain(|m| *m != at && *m != path.text); }
    /// It is taken from where it lay.
    pub fn moves(&mut self, path: &Word) { let n = self.changes.len(); self.change(path); if let Some(at) = self.changes.get(n) { self.moved.push(at.clone()); } }
    /// `$x`, and `$x = @{…}` with nothing in it that is only known when it runs.
    pub fn is_fixed_table(&self, name: &str) -> bool { name.strip_prefix('$').and_then(|n| self.tables.get(&bare_name(n))).is_some_and(|t| self.is_fixed(t)) }
    fn is_fixed(&self, table: &str) -> bool {
        let s: Vec<char> = table.chars().collect();
        let mut from = 0;
        while from < s.len() {
            let to = statement_end(&s, from);
            let one = part(&s, from, to);
            if !one.trim().is_empty() && !one.split_once('=').is_some_and(|(_, v)| self.value_of(v, 0).is_some_and(|v| !v.open && !v.has_code)) { return false; }
            from = to + 1;
        }
        true
    }
    pub fn define(&mut self, name: &str, to: &str) { self.aliases.insert(name.to_lowercase(), to.to_string()); }
    pub fn mark_net(&mut self) { self.from_net = true; }
    pub fn owns_now(&mut self, name: &str) { self.own.push(name.to_string()); }
    /// A function of PowerShell. Where Windows has a short name that is the same, that one wins: after `function rd($p) { … }`, `rd a.txt` still deletes a.txt.
    /// So it counts as both from then on.
    pub fn makes(&mut self, name: String) {
        let name = bare_name(&name);
        if let Some(to) = crate::commands::wins(&name) { self.mistaken.get_or_insert((name.clone(), to)); }
        self.own.push(name);
    }
    pub fn owns(&self, name: &str) -> bool { self.own.iter().any(|o| o == name) }

    /// A name is given something. One that was given two different things is not known; of the two, the graver is remembered.
    pub fn assign(&mut self, name: &str, value: Option<Value>) {
        let name = bare_name(name);
        // What it was used for before that stands: only what comes round again finds the other in it.
        let is_used = self.used.contains(&name) && (self.loops > 0 || !self.own.is_empty() || !self.blocks.is_empty());
        self.folders.remove(&name);
        self.lists.retain(|l| *l != name);
        let before = self.told.remove(&name).or_else(|| self.vars.get(&name).filter(|v| v.1).map(|v| vec![v.0.clone()]));
        self.blocks.retain(|b| *b != name);
        let is_counted = |v: &Value| !v.open && !v.text.is_empty() && v.text.bytes().all(|b| b.is_ascii_digit()) && self.counted.contains(&name);
        let value = value.map(|v| if is_counted(&v) { Value { text: "*".into(), ..v } } else { v });
        let Some(v) = value.filter(|v| v.text.len() <= 20_000) else { if is_used { self.is_open = true; } self.vars.insert(name, (String::new(), false)); return };
        if v.open && v.told && self.told.len() < 200 && let Some(each) = self.each(&v.text) { self.told.insert(name.clone(), each); }
        let new = match self.vars.get(&name) {
            None => (v.text, !v.open),
            Some((old, sure)) if *sure && !v.open && *old == v.text => (v.text, true),
            Some((old, _)) => {
                let new = if v.open { self.told.remove(&name) } else { Some(vec![v.text.clone()]) };
                if let Some(mut both) = before && let Some(new) = new && both.len() + new.len() <= LISTED as usize && self.told.len() < 200 { for n in new { if !both.contains(&n) { both.push(n); } } self.told.insert(name.clone(), both); }
                let is_key = |t: &str| t.len() < 2000 && places::holds_keys(t); let keep = is_key(old) && !is_key(&v.text); if is_used { self.is_open = true; } (if keep { old.clone() } else { v.text }, false) }
        };
        self.vars.insert(name, new);
    }
    /// The same for a word, with nothing open left in it.
    fn apart(&mut self, w: &Word) -> Option<Vec<Word>> { if !(w.open && w.told) { return None; } self.one_by_one(&w.text).map(|all| all.into_iter().map(|text| Word { text, open: false, told: false, ..w.clone() }).collect()) }
    /// The same, counted as steps: a long list that is gone through a hundred times is not followed.
    pub fn one_by_one(&mut self, text: &str) -> Option<Vec<String>> { let all = self.each(text)?; self.steps += all.len() as u32; (self.steps <= 4000).then_some(all) }
    /// A text with names in it that go through a list, once for each of what stands there.
    fn each(&self, text: &str) -> Option<Vec<String>> {
        let low = text.to_lowercase();
        let Some((name, all)) = self.told.iter().filter(|(n, _)| low.contains(&format!("${n}"))).max_by_key(|(n, _)| n.len()) else { return Some(vec![text.to_string()]) };
        // "$all" is all of them in one, with blanks between.
        if all.len() > 1 && self.lists.contains(name) && text.len() != name.len() + 1 || text.len().saturating_mul(all.len()) > 200_000 { return None; }
        let (name, mut out) = (format!("${name}"), Vec::new());
        for one in all {
            let (mut s, mut at) = (String::new(), 0);
            for (i, _) in text.match_indices('$') { if i >= at && text.get(i..i + name.len()).is_some_and(|t| t.eq_ignore_ascii_case(&name)) { s.push_str(text.get(at..i).unwrap_or("")); s.push_str(one); at = i + name.len(); } }
            s.push_str(text.get(at..).unwrap_or(""));
            if s.len() > 4000 { return None; }
            out.push(s);
        }
        Some(out)
    }
    /// What a list comes to when all of it is written there: `'a', 'b'`, `1..9`, `@(…)`, `$pages`.
    fn listed(&self, text: &str) -> Option<Vec<String>> {
        let mut t = text.trim();
        if t.is_empty() || t.len() > 20_000 { return None; }
        // Those of them that are there, or the first: whichever it is, it is one of them. (What stands between { and } has been judged where it stands.)
        while let Some((all, last)) = t.rsplit_once('|').filter(|(a, _)| a.matches('{').count() == a.matches('}').count()) {
            let low = last.trim().to_lowercase();
            let is_fewer = ["?", "where ", "where{", "where-object"].iter().any(|w| low.starts_with(w)) && low.ends_with('}') || ["select ", "select-object "].iter().find_map(|w| low.strip_prefix(w)).is_some_and(|r| { let r: Vec<&str> = r.split_whitespace().collect(); matches!(r[..], [how, n] if ("-first".starts_with(how) || "-last".starts_with(how)) && how.len() > 1 && n.bytes().all(|b| b.is_ascii_digit())) });
            if !is_fewer { return None; }
            t = all.trim();
        }
        // In "${env:ProgramFiles(x86)}\a" there is a bracket too: it is the last one that has to close the first.
        let is_whole = |r: &str| !r.contains(')') || { let s: Vec<char> = format!("({r})").chars().collect(); find_end(&s, 0, Lang::Ps) + 1 == s.len() };
        let t = t.strip_prefix("@(").or_else(|| t.strip_prefix('(')).and_then(|r| r.strip_suffix(')')).filter(|r| is_whole(r)).unwrap_or(t).trim();
        if let Some((a, b)) = t.split_once("..") && let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) { return (a.abs_diff(b) < LISTED).then(|| (a.min(b)..=a.max(b)).map(|n| n.to_string()).collect()); }
        if let Some(all) = t.strip_prefix('$').and_then(|n| self.told.get(&bare_name(n))) { return Some(all.clone()); }
        let mut out = Vec::new();
        for p in apart_at(&t.replace(['\n', '\r'], if t.contains(',') { " " } else { "," }), ',') {
            if p.is_empty() { continue; }
            match self.value_of(&p, 1) { Some(v) if !v.has_code && (!v.open || v.told) => out.extend(self.each(&v.text)?), _ => return None }
            if out.len() > LISTED as usize { return None; }
        }
        (!out.is_empty()).then_some(out)
    }
    /// It may be anything from here on.
    pub fn forget(&mut self, name: &str) { self.assign(name, None); }


    pub fn read(&mut self, text: &str, lang: Lang, depth: u32) {
        self.steps += 1;
        self.length = self.length.saturating_add(text.len());
        if depth > 12 || self.steps > 4000 || self.length > MOST_READ { self.found(Does::Unknown, "why.command_unread", text, false); return; }
        // PowerShell takes the quotes and dashes of a word processor for its own.
        let mut s: Vec<char> = text.chars().filter(|c| !wf_base::text::is_unseen(*c)).map(|c| match c { '“' | '”' | '„' | '‟' if lang == Lang::Ps => '"', '‘' | '’' | '‚' | '‛' if lang == Lang::Ps => '\'', '–' | '—' | '―' if lang == Lang::Ps => '-', '\u{a0}' | '\u{85}' => ' ', c => c }).collect();
        let mut st = Step { lang, ..Step::default() };
        let mut cur: Option<Word> = None;
        let mut redirect: Option<bool> = None;
        // Where the step began.
        let mut begin: Option<usize> = None;
        let mut i = 0;
        let mut comma = false;
        macro_rules! push { () => { if let Some(mut w) = cur.take() { w.more = std::mem::take(&mut comma) && !st.words.is_empty(); if let Some(append) = redirect.take() { st.redirects.push((w, append)); } else { st.words.push(w); } } } }
        macro_rules! end { ($piped:expr) => { {
            push!();
            redirect.take();
            comma = false;
            let started = begin.take();
            let mut done = std::mem::replace(&mut st, Step { lang, piped: $piped, ..Step::default() });
            if let Some(b) = started && done.words.first().is_some_and(|w| w.text.len() < 200 && w.text.to_ascii_lowercase().contains("cmd")) { done.raw = part(&s, b, i); }
            self.step(done, depth);
            if !$piped { self.from_net = false; self.handed.clear(); }
        } } }
        while let Some(&c) = s.get(i) {
            let next = s.get(i + 1).copied().unwrap_or('\0');
            // `if (…) {…} next`: a block ends what it belongs to, without another sign.
            if lang == Lang::Ps && cur.is_none() && !st.called && (c.is_alphanumeric() || matches!(c, '$' | '&' | '.' | '[' | '@' | '\'' | '"' | '\\')) && ends_a_block(&st.words) && !GO_ON.contains(&word_at(&s, i).as_str()) { end!(false); }
            if begin.is_none() && !c.is_whitespace() { begin = Some(i); }
            // [ordered]@{…}, [pscustomobject]@{…}
            if c == '@' && lang == Lang::Ps && matches!(next, '{' | '(' | '"' | '\'') && cur.as_ref().is_some_and(|w| !w.quoted && w.text.starts_with('[') && w.text.ends_with(']')) { push!(); }
            match c {
                // A line that ends with a pipe goes on.
                '\n' | '\r' => if !(cur.is_none() && (st.piped && st.words.is_empty() || comma)) { end!(false); if lang == Lang::Cmd && self.block == 0 { self.settle(); } },
                c if c.is_whitespace() => {
                    if lang == Lang::Cmd && st.words.is_empty() && cur.as_ref().is_some_and(|w| w.text.eq_ignore_ascii_case("rem")) { cur = None; while s.get(i).is_some_and(|c| *c != '\n') { i += 1; } continue; }
                    push!();
                }
                '#' if lang != Lang::Cmd && cur.is_none() => { while s.get(i).is_some_and(|c| *c != '\n') { i += 1; } continue; }
                '<' if lang == Lang::Ps && next == '#' => { i += 2; while i < s.len() && !(s.get(i) == Some(&'#') && s.get(i + 1) == Some(&'>')) { i += 1; } i += 2; continue; }
                '`' if lang == Lang::Ps => {
                    i += 2;
                    if matches!(next, '\n' | '\r') { push!(); while s.get(i).is_some_and(|c| matches!(c, '\n' | '\r')) { i += 1; } } else if next != '\0' { cur.get_or_insert_default().text.push(next); }
                    continue;
                }
                '^' if lang == Lang::Cmd => { i += if next == '\r' { 3 } else { 2 }; if !matches!(next, '\n' | '\r' | '\0') { cur.get_or_insert_default().text.push(next); } continue; }
                '\\' if lang == Lang::Sh => { i += 2; if !matches!(next, '\n' | '\0') { cur.get_or_insert_default().text.push(next); } continue; }
                '`' if lang == Lang::Sh => {
                    let mut e = i + 1;
                    while s.get(e).is_some_and(|c| *c != '`') { e += 1; }
                    self.read(&part(&s, i + 1, e), lang, depth + 1);
                    let w = cur.get_or_insert_default();
                    w.open = true;
                    w.text.push_str("()");
                    i = e + 1;
                    continue;
                }
                '@' if lang == Lang::Ps && cur.is_none() && matches!(next, '"' | '\'') => {
                    // A text over several lines, to the same sign at the beginning of a line.
                    let mut e = i + 2;
                    while e < s.len() && !(s.get(e) == Some(&next) && s.get(e + 1) == Some(&'@') && matches!(s.get(e - 1), Some('\n' | '\r'))) { e += 1; }
                    let inner = part(&s, i + 2, e);
                    let mut w = Word { quoted: true, ..Word::default() };
                    if next == '"' { self.inside(&inner, &mut w, lang, depth); } else { w.text = inner.trim_matches(['\n', '\r']).to_string(); }
                    cur = Some(w);
                    i = e + 2;
                    continue;
                }
                '@' if lang == Lang::Ps && cur.is_none() && matches!(next, '(' | '{') => {
                    let e = find_end(&s, i + 1, lang);
                    let inner = part(&s, i + 2, e);
                    if next == '(' { self.aside(&inner, lang, depth + 1); } else { self.entries(&inner, depth + 1); }
                    let is_fixed = next == '{' && self.is_fixed(&inner);
                    let list = if next == '(' { self.listed(&inner) } else { None };
                    cur = Some(Word { text: "@()".into(), quoted: true, open: true, named: !is_fixed, told: list.is_some(), list: list.unwrap_or_default(), ..Word::default() });
                    i = e + 1;
                    continue;
                }
                '\'' if lang != Lang::Cmd => {
                    let (text, e) = single(&s, i, lang);
                    let w = cur.get_or_insert_default();
                    if w.text.is_empty() { w.quoted = true; }
                    w.text.push_str(&text);
                    i = e;
                    continue;
                }
                '"' => {
                    let e = double_end(&s, i, lang);
                    let inner = part(&s, i + 1, e);
                    let mut w = cur.take().unwrap_or_default();
                    if w.text.is_empty() { w.quoted = true; }
                    if lang == Lang::Cmd { self.percents(&inner, &mut w); } else { self.inside(&inner, &mut w, lang, depth); }
                    cur = Some(w);
                    i = e + 1;
                    continue;
                }
                '(' => {
                    let e = find_end(&s, i, lang);
                    let inner = part(&s, i + 1, e);
                    let first = st.words.first().map(|w| w.text.to_lowercase()).unwrap_or_default();
                    if lang == Lang::Ps {
                        // if(…), Write-Host(…): a word, and then what it is handed.
                        if cur.as_ref().is_some_and(|w| !w.quoted && !w.open && w.text.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':'))) { push!(); }
                        // [CmdletBinding()]param(…), also with a space between.
                        if let Some(w) = cur.take_if(|w| !w.quoted && w.text.starts_with('[') && w.text.to_lowercase().ends_with("]param")) { st.words.push(Word { text: w.text.get(..w.text.len() - 5).unwrap_or("").to_string(), ..w }); st.words.push(Word { text: "param".into(), ..Word::default() }); }
                        let is_params = st.words.last().is_some_and(|w| !w.quoted && w.text.eq_ignore_ascii_case("param")) && st.words.iter().rev().skip(1).all(|w| !w.quoted && w.text.starts_with('['));
                        let first = if is_params { "param".into() } else { st.words.first().map(|w| w.text.to_lowercase()).unwrap_or_default() };
                        // New-Object IO.StreamWriter('a.txt', $true): what stands between the brackets are its words.
                        if matches!(first.as_str(), "new-object" | "microsoft.powershell.utility\\new-object") && cur.as_ref().is_some_and(|w| !w.quoted && !w.open && w.text.starts_with(char::is_alphabetic)) {
                            push!();
                            self.aside(&inner, lang, depth + 1);
                            for p in apart_at(&inner, ',') { let v = self.value_of(&p, 0).filter(|v| !v.has_code); st.words.push(v.map_or(Word { text: "()".into(), quoted: true, open: true, ..Word::default() }, Value::word)); }
                            i = e + 1;
                            continue;
                        }
                        let on = cur.as_ref().map(|w| w.text.clone()).filter(|t| !t.is_empty());
                        // What a function is handed, and what a loop goes through, may be anything.
                        let is_param = matches!(first.as_str(), "function" | "filter" | "foreach" | "param");
                        if is_param {
                            let all = names_of(&inner);
                            let is_table = first == "foreach" && inner.split_once(" in ").is_some_and(|(_, m)| self.is_in_memory(m));
                            let list = if first == "foreach" { inner.split_once(" in ").and_then(|(_, m)| self.listed(m)) } else { None };
                            self.rounds = list.as_ref().map(Vec::len);
                            let files = if first == "foreach" && all.len() == 1 { inner.split_once(" in ").and_then(|(_, m)| self.files_of(m)) } else { None };
                            for n in all {
                                // The second loop with the same name goes through the same files, or nobody says which.
                                let files = files.clone().filter(|f| !self.vars.contains_key(&n) || self.folders.get(&n) == Some(f));
                                self.forget(&n);
                                if let Some(f) = files { self.folders.insert(n.clone(), f); }
                                if let Some(l) = &list { self.told.insert(n.clone(), l.clone()); }
                                if is_table && !self.memory.contains(&n) { self.memory.push(n); }
                            }
                        }
                        match on {
                            // [Parameter(Mandatory = …)]: names of its own, and what they are given.
                            Some(on) if on.starts_with('[') && !on.contains(']') => {
                                for p in apart_at(&inner, ',').into_iter().filter(|p| !p.chars().all(char::is_alphanumeric)) { self.aside(p.split_once('=').filter(|(k, _)| k.trim().chars().all(char::is_alphanumeric)).map_or(p.as_str(), |(_, v)| v), lang, depth + 1); }
                                cur.get_or_insert_default().text.push_str("()");
                                i = e + 1;
                                continue;
                            }
                            // 'a:b'.Replace('a', 'c') is a text like any other.
                            Some(on) if lang == Lang::Ps && cur.as_ref().is_some_and(|w| w.quoted && !w.open) && let Some(t) = on.rsplit_once('.').and_then(|(t, how)| { let args: Option<Vec<String>> = apart_at(&inner, ',').iter().map(|a| self.value_of(a, 1).filter(|v| !v.open && !v.has_code).map(|v| v.text)).collect(); turned(t, &how.to_lowercase(), &args?) }) => {
                                if let Some(w) = cur.as_mut() { w.text = t; }
                                i = e + 1;
                                continue;
                            }
                            Some(on) => self.call(&on, &inner),
                            // ('a' + 'b') is 'ab'.
                            None if is_param || st.words.last().is_some_and(|w| !w.quoted && matches!(w.text.to_lowercase().as_str(), "while" | "until" | "if" | "elseif" | "switch")) => {}
                            None => {
                                if let Some(v) = self.value_of(&inner, 0).filter(|v| !v.has_code) { cur = Some(Word { named: true, ..v.word() }); i = e + 1; continue; }
                                let is_value = part(&s, e + 1, e + 7).eq_ignore_ascii_case(".value") && !s.get(e + 7).is_some_and(|c| c.is_alphanumeric());
                                if is_value && let Some(v) = self.value_of(&format!("({inner}).value"), 0).filter(|v| !v.has_code) { cur = Some(Word { named: true, ..v.word() }); i = e + 7; continue; }
                                if !st.words.is_empty() { self.woven |= is_woven(&inner); }
                            }
                        }
                    } else { push!(); }
                    // for %f in (*.txt): a list. for /f %f in ('dir /b'): what another command says.
                    let is_list = lang == Lang::Cmd && first.trim_start_matches('@') == "for" && st.words.last().is_some_and(|w| w.text.eq_ignore_ascii_case("in"));
                    let runs = inner.trim().trim_matches(['\'', '`']);
                    if lang == Lang::Cmd { self.block += 1; }
                    let is_back = st.words.iter().any(|w| w.text.to_lowercase().contains("usebackq")) && !runs.starts_with('"') && runs.contains(' ');
                    if !is_list { self.aside(&inner, lang, depth + 1); } else if is_back || runs.len() < inner.trim().len() { self.aside(runs, lang, depth + 1); }
                    if lang == Lang::Cmd { self.block -= 1; }
                    let w = cur.get_or_insert_default();
                    w.text.push_str("()");
                    w.open = true;
                    i = e + 1;
                    continue;
                }
                '{' if lang == Lang::Ps => {
                    let e = find_end(&s, i, lang);
                    push!();
                    if !st.words.first().is_some_and(|w| !w.quoted && w.text.eq_ignore_ascii_case("enum")) {
                        let each = self.hands.clone().filter(|_| st.piped && st.words.first().is_some_and(|w| w.text == "%" || w.text.to_lowercase().starts_with("foreach")));
                        let before = ["_", "psitem"].map(|n| self.told.remove(n));
                        let flow = self.flow.take().filter(|_| st.piped);
                        let files = ["_", "psitem"].map(|n| self.folders.remove(n));
                        if let Some(f) = flow.clone().filter(|_| st.words.first().is_some_and(|w| w.text == "%" || w.text.to_lowercase().starts_with("foreach"))) { for n in ["_", "psitem"] { self.folders.insert(n.into(), f.clone()); } }
                        if let Some(l) = &each { for n in ["_", "psitem"] { self.told.insert(n.into(), l.clone()); } }
                        let is_one = |all: &[&str]| st.words.first().is_some_and(|w| !w.quoted && all.contains(&w.text.to_lowercase().as_str()));
                        // All others may be run again: `switch` goes through a list as well, and what is given a name can be called twice.
                        let again = !is_one(&["if", "elseif", "else", "try", "catch", "finally", "begin", "end", "clean", "param", "data"]) as u32;
                        self.loops += again;
                        let is_loop = is_one(&["%", "foreach", "foreach-object", "for", "while", "do"]);
                        let times = self.times;
                        if is_loop { self.times = (times + 1).saturating_mul(each.as_ref().map(Vec::len).or(self.rounds.take()).unwrap_or(1000)).saturating_sub(1); }
                        self.aside(&part(&s, i + 1, e), lang, depth + 1);
                        self.loops -= again;
                        self.times = times;
                        self.flow = flow;
                        for (n, f) in ["_", "psitem"].into_iter().zip(files) { match f { Some(f) => { self.folders.insert(n.into(), f); } None => { self.folders.remove(n); } } }
                        for (n, b) in ["_", "psitem"].into_iter().zip(before) { match b { Some(l) => { self.told.insert(n.into(), l); } None => { self.told.remove(n); } } }
                    }
                    cur = Some(Word { text: "{}".into(), quoted: true, ..Word::default() });
                    push!();
                    i = e + 1;
                    continue;
                }
                '{' | '}' if lang == Lang::Sh && cur.is_none() && (next.is_whitespace() || next == '\0' || next == ';') => {}
                '}' | ')' if lang == Lang::Ps => {}
                '$' if lang == Lang::Ps && let Some((v, end)) = self.of_a_file(&s, i) => { let n = bare_name(&name_at(&s, i).0); if !self.used.contains(&n) { self.used.push(n); } let w = cur.get_or_insert_with(|| Word { value: true, ..Word::default() }); w.text.push_str(&v); i = end; continue; }
                '$' if lang != Lang::Cmd => {
                    let mut w = cur.take().unwrap_or_else(|| Word { value: lang == Lang::Ps, ..Word::default() });
                    i = self.variable(&s, i, &mut w, lang, depth);
                    cur = Some(w);
                    continue;
                }
                // $x = …, $x.y[0] = …, [T]::P = …, (…).P = …: what follows is judged, and so is what it is given to.
                '=' if lang == Lang::Ps && !st.called && !st.piped && redirect.is_none() && let Some(left) = begin.map(|b| part(&s, b, i)).and_then(|l| left_side(&l)) => {
                    let e = statement_end(&s, i + 1);
                    (cur, begin) = (None, None);
                    st = Step { lang, ..Step::default() };
                    self.given_to(&left, &part(&s, i + 1, e), depth);
                    i = e;
                    continue;
                }
                '%' if lang == Lang::Cmd => { let w = cur.get_or_insert_default(); i = self.percent(&s, i, w); continue; }
                '!' if lang == Lang::Cmd && next.is_alphabetic() => { let w = cur.get_or_insert_default(); w.open = true; w.text.push('!'); }
                ';' if lang != Lang::Cmd => end!(false),
                '&' => {
                    if next == '&' { end!(false); i += 1; }
                    else if lang == Lang::Ps && st.words.is_empty() && cur.is_none() { st.called = true; }
                    else { end!(false); }
                }
                '|' => if next == '|' { end!(false); i += 1; } else { if next == '&' { i += 1; } end!(true); },
                '>' => {
                    if cur.as_ref().is_some_and(|w| !w.quoted && (w.text == "*" || (w.text.len() == 1 && w.text.as_bytes().first().is_some_and(u8::is_ascii_digit)))) { cur = None; } else { push!(); }
                    let append = next == '>';
                    if append { i += 1; }
                    // 2>&1 puts one stream into another and writes nothing.
                    if s.get(i + 1) == Some(&'&') { i += 2; while s.get(i).is_some_and(char::is_ascii_digit) { i += 1; } continue; }
                    redirect = Some(append);
                }
                // cat <<EOF: what stands on the lines after it, to one with that word alone.
                '<' if lang == Lang::Sh && next == '<' && s.get(i + 2) != Some(&'<') => {
                    push!();
                    let mut at = i + 2;
                    while s.get(at).is_some_and(|c| matches!(c, '-' | ' ' | '\t')) { at += 1; }
                    let from = at;
                    while s.get(at).is_some_and(|c| !c.is_whitespace() && !matches!(c, '|' | ';' | '&' | '>' | '<' | ')')) { at += 1; }
                    let word = part(&s, from, at);
                    let mark = word.trim_matches(['\'', '"', '\\']).to_string();
                    let mut line = at;
                    while s.get(line).is_some_and(|c| *c != '\n') { line += 1; }
                    let (mut end, mut inner) = (line + 1, line + 1);
                    while !mark.is_empty() && end < s.len() {
                        let to = (end..s.len()).find(|e| s.get(*e) == Some(&'\n')).unwrap_or(s.len());
                        inner = end;
                        end = to + 1;
                        if part(&s, inner, to).trim() == mark { break; }
                        inner = to;
                    }
                    let body = part(&s, line + 1, inner);
                    if mark == word { let mut w = Word::default(); self.inside(&body.replace('"', ""), &mut w, lang, depth); }
                    let rest = part(&s, at, line);
                    let is_run = |t: &str| t.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).filter(|w| !w.starts_with(|c: char| c == '-' || c.is_ascii_digit())).any(|w| places::is_shell(w) || !w.is_empty() && !matches!(w, "cat" | "tee" | "grep" | "wc" | "sort" | "head" | "tail" | "EOF"));
                    if st.words.first().is_none_or(|w| is_run(&w.text)) || rest.contains('|') && is_run(&rest) { self.read(&body, lang, depth + 1); }
                    if line < s.len() { s.drain(line + 1..end.min(s.len()).max(line + 1)); }
                    i = at;
                    continue;
                }
                '<' if lang != Lang::Ps => push!(),
                ',' if lang == Lang::Ps => { push!(); comma = !st.words.is_empty(); }
                '.' if lang == Lang::Ps && st.words.is_empty() && cur.is_none() && next.is_whitespace() => st.called = true,
                '@' if lang == Lang::Cmd && st.words.is_empty() && cur.is_none() => {}
                c => cur.get_or_insert_default().text.push(c),
            }
            i += 1;
        }
        end!(false);
        let _ = (begin, comma);
    }
    /// Something inside of a step: the pipe it stands in goes on as before afterwards.
    pub fn aside(&mut self, text: &str, lang: Lang, depth: u32) { let before = (self.from_net, std::mem::take(&mut self.handed), self.hands.take(), self.files.take(), self.fed.take()); self.read(text, lang, depth); (self.from_net, self.handed, self.hands, self.files, self.fed) = before; }

    /// `a = 1; b = (…)` between @{ and }.
    fn entries(&mut self, text: &str, depth: u32) {
        let s: Vec<char> = text.chars().collect();
        let mut from = 0;
        while from < s.len() {
            let to = statement_end(&s, from);
            if let Some((name, value)) = part(&s, from, to).split_once('=') { if name.contains(['(', '{']) { self.aside(name, Lang::Ps, depth); } self.aside(value, Lang::Ps, depth); }
            from = to + 1;
        }
    }

    /// What stands between " and ", where names and $(…) still count.
    fn inside(&mut self, text: &str, w: &mut Word, lang: Lang, depth: u32) {
        let s: Vec<char> = text.chars().collect();
        let mut i = 0;
        while let Some(&c) = s.get(i) {
            match c {
                '`' if lang == Lang::Ps => { if let Some(&n) = s.get(i + 1) { w.text.push(match n { 'n' => '\n', 't' => '\t', n => n }); } i += 2; }
                '\\' if lang == Lang::Sh => { if let Some(&n) = s.get(i + 1) { if !matches!(n, '$' | '`' | '"' | '\\' | '\n') { w.text.push('\\'); } w.text.push(n); } i += 2; }
                '"' if lang == Lang::Ps => { w.text.push('"'); i += 2; }
                '`' if lang == Lang::Sh => { let mut e = i + 1; while s.get(e).is_some_and(|c| *c != '`') { e += 1; } self.aside(&part(&s, i + 1, e), lang, depth + 1); w.open = true; w.text.push_str("()"); i = e + 1; }
                '$' => i = self.variable(&s, i, w, lang, depth),
                c => { w.text.push(c); i += 1; }
            }
        }
    }

    /// From a $ on: puts what it stands for in the word, and gives back where it ends.
    fn variable(&mut self, s: &[char], at: usize, w: &mut Word, lang: Lang, depth: u32) -> usize {
        let next = s.get(at + 1).copied().unwrap_or('\0');
        if next == '(' {
            let e = find_end(s, at + 1, lang);
            let inner = part(s, at + 2, e);
            // $((1 + 2)) only counts.
            if !(lang == Lang::Sh && inner.starts_with('(')) { self.aside(&inner, lang, depth + 1); }
            // A day in the name of a file: it stays a name, and leads nowhere else.
            if lang == Lang::Ps && is_date(&inner) { w.text.push('*'); return e + 1; }
            // Only written another way: $([uri]::EscapeDataString('a b')).
            if lang == Lang::Ps && let Some(v) = self.value_of(&inner, 1).filter(Value::can_stand) { w.text.push_str(&v.text); w.mix(v.open, v.told); return e + 1; }
            w.text.push_str("$()");
            w.mix(true, false);
            return e + 1;
        }
        let (name, end) = name_at(s, at);
        if name.is_empty() { w.text.push('$'); return end.max(at + 1); }
        let low = bare_name(&name);
        // "$1" in a text between two " is nothing at all, unless somebody has given it something.
        if lang == Lang::Ps && self.is_nothing(&low) { return end; }
        self.stands_for(&name, &low, w);
        if (matches!(self.vars.get(&low), Some((_, true))) || self.told.contains_key(&low)) && !self.used.contains(&low) { self.used.push(low); }
        // A key that lies in the environment.
        if is_secret_name(&name.to_lowercase()) || lang == Lang::Sh && name.contains('_') && !name.contains(|c: char| c.is_lowercase()) && !self.vars.contains_key(&bare_name(&name)) && is_secret_name(&format!("env:{}", name.to_lowercase())) { self.found(Does::Rights, "why.keys", &format!("${name}"), false); }
        end
    }
    fn is_nothing(&self, low: &str) -> bool { !low.is_empty() && low.len() < 3 && low.bytes().all(|c| c.is_ascii_digit()) && !self.vars.contains_key(low) && !self.told.contains_key(low) }
    /// What a name stands for goes in the word.
    fn stands_for(&self, name: &str, low: &str, w: &mut Word) {
        // A name put in itself again and again would grow until nothing is left.
        if w.text.len() > LONG { w.mix(true, false); return; }
        if w.quoted && self.lists.iter().any(|l| l == low) && self.told.get(low).is_some_and(|t| t.len() > 1) { w.text.push_str(&format!("${name}")); w.mix(true, false); return; }
        if self.told.contains_key(low) { w.text.push('$'); w.text.push_str(low); w.mix(true, true); return; }
        if let Some((v, sure)) = self.vars.get(low).filter(|v| v.1 || !v.0.is_empty()) { w.text.push_str(v); w.mix(!sure || v.is_empty(), false); w.named = true; return; }
        w.text.push_str(&if name.contains('(') { format!("${{{name}}}") } else { format!("${name}") });
        w.mix(!(low.strip_prefix("env:").is_some_and(places::is_named) || matches!(low, "home" | "pwd" | "null" | "true" | "false" | "profile" | "pshome" | "psscriptroot")), false);
    }

    /// The text an expression comes to: 'a' + "b$c", ('a'), 'x{0}' -f 'y', Join-Path a b, [IO.Path]::Combine(a, b). Nothing for all others.
    pub fn value_of(&self, text: &str, depth: u32) -> Option<Value> {
        if depth > 12 || text.len() > 20_000 { return None; }
        let t = text.trim();
        let low = wf_base::text::cut(t, 60).to_lowercase();
        if is_date(t) { return Some(Value { text: "*".into(), ..Value::default() }); }
        // 'C:\a', 'b' -join '\', and -join ('a', 'b').
        if low.starts_with("-join") || t.to_lowercase().contains("-join") {
            let s: Vec<char> = t.chars().collect();
            if let Some(at) = operator(&s, "-join") {
                let (left, right) = (part(&s, 0, at), part(&s, at + 5, s.len()));
                let (all, between) = if left.trim().is_empty() { (self.listed(&right)?, String::new()) } else { (self.listed(&left)?, self.value_of(&right, depth + 1).filter(|v| !v.open)?.text) };
                return joined(&all, &between);
            }
        }
        if t.to_lowercase().contains("-replace") {
            let s: Vec<char> = t.chars().collect();
            if let Some(at) = last_operator(&s, "-replace") {
                let how = apart_at(&part(&s, at + 8, s.len()), ',');
                let (v, from) = (self.value_of(&part(&s, 0, at), depth + 1)?, self.value_of(how.first()?, depth + 1).filter(|v| !v.open)?);
                let to = match how.get(1) { Some(to) => self.value_of(to, depth + 1)?, None => Value::default() };
                // '\.bmp$' and '\.[^.]+$' are the end of a name.
                if let Some(old) = ending_of(&from.text) {
                    if v.open || v.has_code || to.open || !to.text.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ')) || to.text.contains("..") || to.text.ends_with(['.', ' ']) { return None; }
                    let at = v.text.rfind(['\\', '/']).map_or(0, |i| i + 1);
                    let (folder, name) = (v.text.get(..at)?, v.text.get(at..)?);
                    // Windows leaves out a dot at the end.
                    if name.ends_with(['.', ' ']) { return None; }
                    if !from.text.ends_with('$') && old.is_some_and(|o| folder.to_lowercase().contains(o) || name.to_lowercase().matches(o).count() > 1) { return None; }
                    // Where a dot is any letter, or not only the end is meant, it has to be told that this is what it finds.
                    let is_strict = from.text.starts_with('\\') && from.text.ends_with('$');
                    let text = match name.rsplit_once('.') { Some((stem, e)) if old.is_none_or(|o| e.eq_ignore_ascii_case(o)) => format!("{folder}{stem}{}", to.text), Some((stem, e)) if e.strip_suffix('*').is_some_and(|e| old.is_some_and(|o| e.eq_ignore_ascii_case(o))) => self.may_stay(format!("{folder}{stem}{}", to.text), &v.text), _ if is_strict => v.text.clone(), _ => return None };
                    return Some(Value { text, ..Value::default() });
                }
                // One that is plain text, and not a pattern.
                if from.text.is_empty() || !from.text.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | ':' | '/' | '#' | '%' | '@' | '~')) || to.text.contains('$') && !to.open { return None; }
                return Some(Value { text: replaced(&v.text, &from.text, &to.text)?, open: v.open || to.open, has_code: v.has_code || to.has_code, told: v.is_told() && to.is_told() });
            }
        }
        // (Get-Variable x).Value, Get-Variable x -ValueOnly
        if let Some(r) = low.strip_prefix("get-variable ").or_else(|| low.strip_prefix("gv ")).or_else(|| low.strip_prefix("(get-variable ")).or_else(|| low.strip_prefix("(gv ")) && (r.contains(" -v") || r.ends_with(").value")) && r.trim_end_matches(").value").chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' ' | '\'' | '"')) {
            let name = r.split_whitespace().find(|w| !w.starts_with('-'))?.trim_end_matches(").value").trim_matches(['\'', '"']);
            let mut w = Word::default();
            self.stands_for(name, &bare_name(name), &mut w);
            return Some(Value { text: w.text, open: w.open, has_code: is_secret_name(name), told: w.told });
        }
        if let Some(r) = low.strip_prefix("join-path").filter(|r| r.starts_with([' ', '('])).and_then(|_| t.get(9..)) {
            let mut all: Option<Value> = None;
            let s: Vec<char> = r.chars().collect();
            let mut i = 0;
            loop {
                while s.get(i).is_some_and(|c| c.is_whitespace() || *c == ',') { i += 1; }
                let Some(&c) = s.get(i) else { break };
                if c == '-' { while s.get(i).is_some_and(|c| !c.is_whitespace() && *c != ':') { i += 1; } i += 1; continue; }
                let from = i;
                let v = if matches!(c, '\'' | '"' | '$' | '(') { let (v, e) = self.operand(&s, i, depth)?; i = e; v } else { while s.get(i).is_some_and(|c| !c.is_whitespace() && *c != ',') { i += 1; } let text = part(&s, from, i); if text.contains([';', '|', '&', '(', ')', '{', '}', '<', '>', '@', '`', '[']) { return None; } Value { text, ..Value::default() } };
                all = Some(match all { None => v, Some(a) => Value { text: format!("{}\\{}", a.text.trim_end_matches(['\\', '/']), v.text.trim_start_matches(['\\', '/'])), open: a.open || v.open, has_code: a.has_code || v.has_code, told: false } });
            }
            return all;
        }
        // Split-Path C:\a\b.txt, and the same with -Leaf.
        if let Some(r) = low.strip_prefix("split-path").filter(|r| r.starts_with([' ', '('])).and_then(|_| t.get(10..)) {
            let s: Vec<char> = r.chars().collect();
            let (mut of, mut how, mut i) = (None, "getdirectoryname", 0);
            while let Some(&c) = s.get(i) {
                if c.is_whitespace() { i += 1; continue; }
                let from = i;
                if matches!(c, '\'' | '"' | '$' | '(') && of.is_none() { let (v, e) = self.operand(&s, i, depth)?; of = Some(v); i = e; continue; }
                while s.get(i).is_some_and(|c| !c.is_whitespace()) { i += 1; }
                match part(&s, from, i).to_lowercase().as_str() { "-parent" | "-path" | "-literalpath" => {} "-leaf" => how = "getfilename", "-leafbase" => how = "getfilenamewithoutextension", _ => return None }
            }
            return self.of_a_path(how, of?, None);
        }
        for (name, is_system) in [("[system.io.path]::combine(", true), ("[io.path]::combine(", true), ("[environment]::getfolderpath(", false), ("[system.environment]::getfolderpath(", false)] {
            if !low.starts_with(name) { continue; }
            let inner = t.get(name.len()..)?.strip_suffix(')')?;
            if is_system {
                let mut all = Value::default();
                for p in apart_at(inner, ',') { let v = self.value_of(&p, depth + 1)?; all = Value { text: if all.text.is_empty() { v.text } else { format!("{}\\{}", all.text.trim_end_matches('\\'), v.text) }, open: all.open || v.open, has_code: all.has_code || v.has_code, told: false }; }
                return Some(all);
            }
            // Whoever keeps the copies looks both here and where Windows has it now.
            let which = inner.trim().trim_matches(['\'', '"']).to_lowercase();
            let which = which.rsplit([':', '.']).next().unwrap_or("");
            let to = match which { "userprofile" => "~", "applicationdata" => "~\\AppData\\Roaming", "localapplicationdata" => "~\\AppData\\Local", "startup" => "~\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup", "commonstartup" => "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Startup", "windows" => "C:\\Windows", "system" => "C:\\Windows\\System32", "programfiles" => "C:\\Program Files", "commonapplicationdata" => "C:\\ProgramData", "mydocuments" | "personal" | "documents" => "~\\Documents", "desktop" | "desktopdirectory" => "~\\Desktop", "mypictures" => "~\\Pictures", "mymusic" => "~\\Music", "myvideos" => "~\\Videos", _ => return None };
            return Some(Value { text: to.into(), ..Value::default() });
        }
        let s: Vec<char> = t.chars().collect();
        let (mut v, mut i) = self.operand(&s, 0, depth)?;
        // 1 + 2 is a sum.
        let is_text = !s.first().is_some_and(char::is_ascii_digit);
        loop {
            while s.get(i).is_some_and(|c| c.is_whitespace()) { i += 1; }
            match s.get(i) {
                None => return Some(v),
                Some('+') if is_text => {
                    let mut at = i + 1;
                    while s.get(at).is_some_and(|c| c.is_whitespace()) { at += 1; }
                    // What is added and cannot be told here is only known when it runs.
                    let (n, e) = self.operand(&s, at, depth)?;
                    // 5 + 1 is 6, and '5' + 1 is '51'.
                    let is_number = |t: &String| t == "*" || !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
                    let are_numbers = |v: &Value| if v.open { v.told && self.each(&v.text).is_some_and(|all| all.iter().all(is_number)) } else { is_number(&v.text) };
                    if are_numbers(&v) && are_numbers(&n) { v = Value { text: "*".into(), has_code: v.has_code || n.has_code, ..Value::default() }; i = e; continue; }
                    v.mix(n.open, n.told);
                    v.text.push_str(&n.text);
                    v.has_code |= n.has_code;
                    i = e;
                }
                Some('-') if part(&s, i, i + 3).eq_ignore_ascii_case("-f ") || part(&s, i, i + 3).to_lowercase().starts_with("-f") && matches!(s.get(i + 2), Some('\'' | '"' | '$' | '(')) => {
                    let mut args = Vec::new();
                    for a in apart_at(&part(&s, i + 2, s.len()), ',') { args.push(self.value_of(&a, depth + 1)?); }
                    let (text, open) = filled_in(&v.text, &args);
                    let is_told = args.iter().all(Value::is_told) && v.is_told() && !text.contains("$()");
                    return Some(Value { text, open: v.open || open || args.iter().any(|a| a.open), has_code: v.has_code || args.iter().any(|a| a.has_code), told: is_told });
                }
                _ => return None,
            }
            if v.text.len() > 20_000 { return None; }
        }
    }
    /// `Get-ChildItem C:\a -Filter *.txt`, also by a name for it, with some of them left out or in another order: how each of those files is called, with a star for what is not known. Nothing when folders in it are gone through as well, or when it is something else.
    /// Files in more than one folder, or in one nobody knows, are told as ANY: what they are called is a name all the same.
    fn files_of(&self, text: &str) -> Option<String> { if self.may_lie || text.len() > 2000 { return None; } self.files_in_one(text).or_else(|| self.are_files(text).then(|| ANY.to_string())) }
    fn are_files(&self, text: &str) -> bool {
        let steps = apart_at(unwrapped(text), '|');
        let first = steps.first().map_or("", String::as_str);
        let name = first.split_whitespace().next().unwrap_or("").to_lowercase();
        matches!(name.as_str(), "get-childitem" | "gci" | "dir" | "ls") && !self.is_another(&name) && !first.contains(['{', ';', '&', '\n', '\r']) && steps.iter().skip(1).all(|p| is_fewer(p))
    }
    /// Somebody has given that name to something else.
    fn is_another(&self, name: &str) -> bool { [name, "get-childitem"].iter().any(|n| self.owns(n) || self.aliases.contains_key(*n)) }
    /// It may as well be what it was: then that is changed.
    fn may_stay(&self, new: String, old: &str) -> String { if new != old && let Ok(mut b) = self.beside.try_borrow_mut() && b.len() < 200 && !b.iter().any(|p| p.0 == new && p.1 == old) { b.push((new.clone(), old.to_string())); } new }
    /// [`turned`], also in the name of a file of which only the ending is known. To this command a letter is not the same as its capital.
    fn turn(&self, t: &str, how: &str, args: &[String]) -> Option<String> {
        let Some(a) = args.first().filter(|a| how == "replace" && t.contains('*') && a.chars().any(char::is_alphabetic)) else { return turned(t, how, args) };
        let (low, a) = (t.to_lowercase(), a.to_lowercase());
        let folder = low.rfind(['\\', '/']).and_then(|i| low.get(..i)).unwrap_or("");
        if args.len() != 2 || folder.contains(&a) || !is_beside_the_star(&low, &[a.clone(), args[1].clone()]) { return None; }
        Some(self.may_stay(replaced(t, &a, &args[1])?, t))
    }
    fn files_in_one(&self, text: &str) -> Option<String> {
        if self.is_lost { return None; }
        let steps = apart_at(unwrapped(text), '|');
        if !steps.iter().skip(1).all(|p| is_fewer(p)) { return None; }
        let first = steps.first()?;
        if first.contains(['\n', '\r']) { return None; }
        if let Some(n) = first.strip_prefix('$') { return self.folders.get(&bare_name(n)).cloned(); }
        let s: Vec<char> = first.chars().collect();
        let (mut all, mut i): (Vec<(String, bool)>, usize) = (Vec::new(), 0);
        while let Some(&c) = s.get(i) {
            if c.is_whitespace() { i += 1; continue; }
            if matches!(c, '\'' | '"' | '$' | '(') {
                let (v, e) = self.operand(&s, i, 1)?;
                if v.open || v.has_code || s.get(e).is_some_and(|c| !c.is_whitespace()) { return None; }
                all.push((v.text, true));
                i = e;
                continue;
            }
            let from = i;
            while s.get(i).is_some_and(|c| !c.is_whitespace()) { i += 1; }
            let w = part(&s, from, i);
            if w.contains([';', '&', '{', '}', '<', '>', '@', '`', '[', '$', '(', ')', '"', '\'']) { return None; }
            all.push((w, false));
        }
        let mut all = all.into_iter();
        if !all.next().map(|w| w.0.to_lowercase()).is_some_and(|n| matches!(n.as_str(), "get-childitem" | "gci" | "dir" | "ls") && !self.is_another(&n)) { return None; }
        let (mut own, mut place, mut kind, mut is_some) = (Vec::new(), None, None, false);
        while let Some((w, quoted)) = all.next() {
            if quoted || !w.starts_with('-') { own.push(w); continue; }
            match w.to_lowercase().as_str() { "-file" | "-force" => {} "-path" | "-literalpath" => place = Some(all.next()?.0), "-filter" => kind = Some(all.next()?.0), "-include" | "-exclude" => { is_some = true; if all.next()?.0.ends_with(',') { return None; } } "-ea" | "-erroraction" => { all.next()?; } _ => return None }
        }
        let mut own = own.into_iter();
        let place = place.or_else(|| own.next()).unwrap_or_else(|| ".".into()).replace('/', "\\");
        let kind = kind.or_else(|| own.next());
        // (In the registry and among the names of the environment a name may be a path.)
        if own.next().is_some() || place.contains([',', '[', '$']) || place.find(':').is_some_and(|i| i != 1) || kind.as_ref().is_some_and(|k| k.contains(['\\', '/', ':', ','])) { return None; }
        let (folder, in_it) = match place.rsplit_once('\\') { Some((f, n)) if n.contains(['*', '?']) => (f.to_string(), Some(n.to_string())), None if place.contains(['*', '?']) => (".".into(), Some(place.clone())), _ => (place.clone(), None) };
        // "a.txt" may be a file and "a.b" a folder: nobody can tell from here.
        let last = folder.trim_end_matches('\\').rsplit('\\').next().unwrap_or("");
        if folder.contains(['*', '?']) || last.contains('.') && !matches!(last, "." | "..") { return None; }
        // `-Filter *.doc` finds .docx too, and `*.jpg` finds .jpg_large: Windows looks at the short names as well, with endings of three letters.
        let ending = |k: &str, is_filter: bool| k.to_lowercase().strip_prefix("*.").filter(|e| (2..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())).map(|e| if is_filter && e.len() == 3 { format!("*.{e}*") } else { format!("*.{e}") });
        let star = match (&kind, &in_it) { (Some(k), None) if !is_some => ending(k, true), (None, Some(k)) if !is_some => ending(k, false), _ => None }.unwrap_or_else(|| "*".into());
        let at = if folder == "." { self.as_from_here("") } else { self.as_from_here(&folder) };
        // Where one stands, and not the top of the disk.
        let at = if at.is_empty() { "." } else { at.trim_end_matches('\\') };
        Some(format!("{at}\\{star}"))
    }
    /// `$f.FullName`, `$_.DirectoryName`, `$f.Name`, where it is one of the files in a folder that is known.
    fn of_a_file(&self, s: &[char], at: usize) -> Option<(String, usize)> {
        if self.folders.is_empty() { return None; }
        let (name, dot) = name_at(s, at);
        let files = self.folders.get(&bare_name(&name))?;
        if s.get(dot) != Some(&'.') { return None; }
        let mut e = dot + 1;
        while s.get(e).is_some_and(|c| c.is_alphanumeric() || *c == '_') { e += 1; }
        if matches!(s.get(e), Some('[' | '(' | ':')) || s.get(e) == Some(&'.') && !is_turned(s, e) { return None; }
        if files == ANY { return part(s, dot + 1, e).eq_ignore_ascii_case("basename").then(|| ("*".to_string(), e)); }
        let (folder, star) = files.rsplit_once('\\')?;
        let text = match part(s, dot + 1, e).to_lowercase().as_str() { "fullname" => files.clone(), "directoryname" => folder.to_string(), "name" => star.to_string(), "basename" => "*".into(), "extension" => star.strip_prefix('*').filter(|e| !e.is_empty())?.to_string(), _ => return None };
        Some((text, e))
    }
    /// What Windows makes of a path by its letters alone: the folder it is in, its name, the same with another ending.
    fn of_a_path(&self, how: &str, of: Value, ending: Option<String>) -> Option<Value> {
        if of.has_code || of.open && !of.told { return None; }
        let all = if of.open { self.each(&of.text)? } else { vec![of.text] };
        let mut out: Option<String> = None;
        for p in all {
            let p = p.trim().replace('/', "\\");
            let (folder, name) = p.rsplit_once('\\').map_or((None, p.as_str()), |(f, n)| (Some(f), n));
            // In a name that is still a sign for something else nothing can be cut off.
            if name.contains('$') || name.is_empty() { return None; }
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            let one = match how {
                "getdirectoryname" => folder.filter(|f| !f.is_empty())?.to_string(),
                "getfilename" => name.to_string(),
                "getfilenamewithoutextension" => stem.to_string(),
                "changeextension" => { let e = ending.as_deref()?; let e = e.strip_prefix('.').unwrap_or(e); let new = if e.is_empty() || e.starts_with('.') || e.ends_with(['.', ' ']) || e.contains(['\\', '/', ':', '*']) { return None } else { format!("{stem}.{e}") }; folder.map_or(new.clone(), |f| format!("{f}\\{new}")) }
                _ => return None,
            };
            if out.as_ref().is_some_and(|o| *o != one) { return None; }
            out = Some(one);
        }
        Some(Value { text: out?, ..Value::default() })
    }
    fn operand(&self, s: &[char], at: usize, depth: u32) -> Option<(Value, usize)> {
        let (mut v, mut i) = self.operand_alone(s, at, depth)?;
        // 'C:\x'.Replace('x', 'y'), where nothing in it has to be found out.
        while s.get(i) == Some(&'.') && let Some(open) = (i + 1..i + 14).find(|e| s.get(*e) == Some(&'(')) {
            if v.open || v.has_code { return None; }
            let end = find_end(s, open, Lang::Ps);
            let mut args = Vec::new();
            for a in apart_at(&part(s, open + 1, end), ',') { args.push(self.value_of(&a, depth + 1).filter(|v| !v.open && !v.has_code)?.text); }
            v.text = self.turn(&v.text, &part(s, i + 1, open).to_lowercase(), &args)?;
            i = end + 1;
        }
        Some((v, i))
    }
    fn operand_alone(&self, s: &[char], at: usize, depth: u32) -> Option<(Value, usize)> {
        match *s.get(at)? {
            '\'' => { let (text, e) = single(s, at, Lang::Ps); Some((Value { text, ..Value::default() }, e)) }
            '"' => {
                let e = double_end(s, at, Lang::Ps);
                let mut v = Value::default();
                let mut i = at + 1;
                while i < e {
                    match s.get(i).copied().unwrap_or(' ') {
                        '`' => { if let Some(n) = s.get(i + 1) { v.text.push(match n { 'n' => '\n', 't' => '\t', n => *n }); } i += 2; }
                        '"' => { v.text.push('"'); i += 2; }
                        '$' if s.get(i + 1) == Some(&'(') && is_date(&part(s, i + 2, find_end(s, i + 1, Lang::Ps))) => { v.text.push('*'); i = find_end(s, i + 1, Lang::Ps) + 1; }
                        '$' if s.get(i + 1) == Some(&'(') => {
                            let end = find_end(s, i + 1, Lang::Ps);
                            match self.value_of(&part(s, i + 2, end), depth + 1).filter(Value::can_stand) { Some(n) => { v.text.push_str(&n.text); v.mix(n.open, n.told); } None => { v.text.push_str("$()"); v.mix(true, false); v.has_code = true; } }
                            i = end + 1;
                        }
                        '$' => { let (name, end) = name_at(s, i); if name.is_empty() { v.text.push('$'); i += 1; } else if self.is_nothing(&bare_name(&name)) { i = end; } else { v.has_code |= is_secret_name(&name.to_lowercase()); let mut w = Word::default(); self.stands_for(&name, &bare_name(&name), &mut w); v.text.push_str(&w.text); v.mix(w.open, w.told); i = end; } }
                        c => { v.text.push(c); i += 1; }
                    }
                }
                Some((v, e + 1))
            }
            '$' => {
                if let Some((text, end)) = self.of_a_file(s, at) { return Some((Value { text, ..Value::default() }, end)); }
                let (name, e) = name_at(s, at);
                if !name.is_empty() && s.get(e) == Some(&'.') && let Some((is_day, end)) = only_a_name(s, e) { return Some((Value { text: "*".into(), open: !is_day, ..Value::default() }, end)); }
                // $x.y, $x[0] and $x::y are more than a name.
                if name.is_empty() || matches!(s.get(e), Some('[' | '(')) || s.get(e) == Some(&'.') && !is_turned(s, e) || s.get(e) == Some(&':') && s.get(e + 1) == Some(&':') { return None; }
                let mut w = Word::default();
                self.stands_for(&name, &bare_name(&name), &mut w);
                Some((Value { text: w.text, open: w.open, has_code: is_secret_name(&name.to_lowercase()), told: w.told }, e))
            }
            '(' => { let e = find_end(s, at, Lang::Ps); if s.get(e + 1) == Some(&'[') || s.get(e + 1) == Some(&'.') && !is_turned(s, e + 1) { return None; } Some((self.value_of(&part(s, at + 1, e), depth + 1)?, e + 1)) }
            '[' => {
                let e = find_end(s, at, Lang::Ps);
                if s.get(e + 1) == Some(&':') && let Some(from) = (e..e + 12).find(|i| s.get(*i) == Some(&'(')) && let what = part(s, at, from).to_lowercase().replace("[system.", "[") && matches!(what.as_str(), "[string]::join" | "[string]::concat" | "[io.path]::join") {
                    let end = find_end(s, from, Lang::Ps);
                    if matches!(s.get(end + 1), Some('.' | '[')) { return None; }
                    let mut all = apart_at(&part(s, from + 1, end), ',');
                    let between = match what.as_str() { "[string]::join" => self.value_of(&(!all.is_empty()).then(|| all.remove(0))?, depth + 1).filter(|v| !v.open)?.text, "[io.path]::join" => "\\".into(), _ => String::new() };
                    return Some((joined(&self.listed(&all.join(","))?, &between)?, end + 1));
                }
                if s.get(e + 1) == Some(&':') && let Some(from) = (e..e + 32).find(|i| s.get(*i) == Some(&'(')) && let what = part(s, at, from).to_lowercase().replace("[system.", "[") && let Some(how) = what.strip_prefix("[io.path]::") && matches!(how, "changeextension" | "getfilenamewithoutextension" | "getfilename" | "getdirectoryname") {
                    let end = find_end(s, from, Lang::Ps);
                    if matches!(s.get(end + 1), Some('.' | '[')) { return None; }
                    let all = apart_at(&part(s, from + 1, end), ',');
                    if all.len() != if how == "changeextension" { 2 } else { 1 } { return None; }
                    let ending = match all.get(1) { Some(e) => Some(self.value_of(e, depth + 1).filter(|v| !v.open && !v.has_code)?.text), None => None };
                    return Some((self.of_a_path(how, self.value_of(all.first()?, depth + 1)?, ending)?, end + 1));
                }
                // [uri]::EscapeDataString('a b'): the same text, written as an address wants it.
                if s.get(e + 1) == Some(&':') {
                    let from = (e..e + 24).find(|i| s.get(*i) == Some(&'('))?;
                    if !matches!(part(s, at, from).to_lowercase().trim_start_matches("[system.").trim_start_matches('['), "uri]::escapedatastring" | "uri]::escapeuristring" | "web.httputility]::urlencode" | "net.webutility]::urlencode") { return None; }
                    let end = find_end(s, from, Lang::Ps);
                    if matches!(s.get(end + 1), Some('.' | '[')) { return None; }
                    let v = self.value_of(&part(s, from + 1, end), depth + 1)?;
                    return Some((Value { text: if v.open || self.tells(&v.text) { v.text.clone() } else { as_in_an_address(&v.text) }, ..v }, end + 1));
                }
                if !matches!(part(s, at, e + 1).to_lowercase().as_str(), "[string]" | "[system.string]" | "[io.fileinfo]" | "[io.directoryinfo]" | "[system.io.fileinfo]" | "[uri]" | "[system.uri]") { return None; }
                self.operand(s, e + 1, depth)
            }
            c if c.is_ascii_digit() => { let mut e = at; while s.get(e).is_some_and(|c| c.is_ascii_digit() || *c == '.') { e += 1; } Some((Value { text: part(s, at, e), ..Value::default() }, e)) }
            _ => None,
        }
    }

    /// From a % on, in cmd: a name is known when Windows gives it, or when a line before has.
    fn percent(&self, s: &[char], at: usize, w: &mut Word) -> usize {
        let mut e = at + 1;
        while e < at + 66 && s.get(e).is_some_and(|c| !matches!(c, '%' | '\n' | '"')) { e += 1; }
        let name = part(s, at + 1, e).to_lowercase();
        if s.get(e) != Some(&'%') || name.is_empty() || name.contains(char::is_whitespace) {
            w.open |= !name.starts_with(char::is_whitespace) && (e > at + 1 || s.get(e) == Some(&'%'));
            w.text.push('%');
            return if s.get(at + 1) == Some(&'%') { at + 2 } else { at + 1 };
        }
        let is_new = self.soon.iter().any(|(n, _, _)| *n == name);
        if w.text.len() > LONG { w.open = true; }
        else if let Some((v, sure)) = self.vars.get(&format!("%{name}")) { w.text.push_str(v); w.open |= !sure || is_new; }
        else { w.text.push_str(&part(s, at, e + 1)); w.open |= is_new || !(places::is_named(&name) || matches!(name.as_str(), "computername" | "userdomain" | "date" | "time" | "os" | "number_of_processors" | "processor_architecture" | "errorlevel" | "path")); }
        e + 1
    }
    fn percents(&self, inner: &str, w: &mut Word) {
        let s: Vec<char> = inner.chars().collect();
        // Between ! and ! stands what cmd only knows when it gets there.
        w.open |= s.windows(2).any(|p| matches!(p, ['!', n] if n.is_alphabetic()));
        let mut i = 0;
        while let Some(&c) = s.get(i) { if c == '%' { i = self.percent(&s, i, w); } else { w.text.push(c); i += 1; } }
    }
    fn settle(&mut self) { for (name, value, sure) in std::mem::take(&mut self.soon) { self.assign(&format!("%{name}"), sure.then(|| Value { text: value, ..Value::default() })); } }

    /// `left = right`.
    fn given_to(&mut self, left: &str, right: &str, depth: u32) {
        let (left, adds, is_changed) = match left.strip_suffix(['+', '-', '*', '/', '%']) { Some(l) => (l.trim_end(), left.ends_with('+'), true), None => (left, false, false) };
        let whole = format!("{left} = {}", right.trim());
        let value = self.value_of(right, 0);
        if value.as_ref().is_none_or(|v| v.has_code) { self.read(right, Lang::Ps, depth + 1); }
        // The table of what every command is told without being told, under another name.
        if right.to_lowercase().contains("psdefaultparametervalues") && !right.to_lowercase().contains("containskey") { self.found(Does::Runs, "why.command_unread", &whole, false); }
        // $a, $b = 1, 2
        let names = apart_at(left, ',');
        for name in &names {
            let mut name = name.trim();
            // [int]$x
            while name.starts_with('[') && let Some(e) = close(name) && name.get(e + 1..).is_some_and(|r| r.trim_start().starts_with(['$', '['])) { name = name.get(e + 1..).unwrap_or("").trim_start(); }
            let s: Vec<char> = name.chars().collect();
            let (var, end) = if s.first() == Some(&'$') { name_at(&s, 0) } else { (String::new(), 0) };
            let value = value.clone().filter(|_| names.len() == 1);
            if var.is_empty() || end < s.len() { self.set_member(name, right, &whole); continue; }
            let low = var.to_lowercase();
            match low.split_once(':') {
                Some(("function", f)) => {
                    self.acts = true;
                    match value { Some(v) if !v.open => self.read(&v.text, Lang::Ps, depth + 1), _ if right.trim_start().starts_with('{') => {} _ => self.found(Does::Unknown, "why.command_unread", &whole, false) }
                    self.makes(bare_name(f));
                }
                Some(("alias", a)) => { self.acts = true; match value.filter(|v| !v.open) { Some(v) => self.define(a, &v.text), None => self.found(Does::Unknown, "why.command_unread", &whole, false) } }
                Some(("env", e)) => { let e = e.to_string(); self.set_env(&e, right); let value = if adds { None } else { value }; self.assign(&format!("%{e}"), value.clone()); self.assign(&format!("env:{e}"), value); }
                Some((d, _)) if d.len() == 1 => { let to = Word { text: var.clone(), quoted: true, ..Word::default() }; self.write(&to, adds, &whole); }
                Some((d, _)) if !matches!(d, "global" | "script" | "local" | "private" | "using" | "variable" | "workflow") => self.found(Does::Unknown, "why.command_unread", &whole, false),
                _ => {
                    let low = bare_name(&low);
                    if verbs::name(&low) == Does::Guards { self.found(Does::Guards, "why.guard", &whole, false); }
                    // What every command after it is told without being told.
                    if low == "psdefaultparametervalues" && !is_how_it_is_written(&whole) { self.found(Does::Runs, "why.command_unread", &whole, false); }
                    if value.is_none() && (verbs::acts_later(&format!("{}.x", right.trim().trim_start_matches('$'))) || crate::members::is_of_windows(right)) { self.later.push(low.clone()); }
                    let r = right.trim_start();
                    if let Some(t) = r.strip_prefix("@{").or_else(|| r.strip_prefix("[ordered]@{")) { self.tables.insert(low.clone(), t.trim_end().trim_end_matches('}').to_string()); } else { self.tables.remove(&low); }
                    if value.is_some() || self.is_in_memory(r) { if !self.memory.contains(&low) { self.memory.push(low.clone()); } } else { self.memory.retain(|m| *m != low); }
                    let grown = if adds && self.loops == 0 { self.grown(&low, right, value.as_ref()) } else { None };
                    let value = if grown.is_some() { None } else if is_changed { let old = self.vars.get(&low).map(|v| v.0.clone()).unwrap_or_default(); let told = adds && self.is_count(&low, value.as_ref()); if told { Some(Value { text: "*".into(), ..Value::default() }) } else { value.map(|v| Value { text: if adds { old + &v.text } else { old }, open: true, ..Value::default() }) } } else { value };
                    // `$i = $i + 1`
                    let is_next = !is_changed && self.counted.contains(&low) && self.vars.get(&low).is_some_and(|v| v.1 && v.0 == "*") && r.to_lowercase().strip_prefix('$').and_then(|r| r.strip_prefix(low.as_str()).map(|r| r.chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | '+' | '-' | '*' | '/' | '%')))).unwrap_or(false);
                    let value = if is_next { Some(Value { text: "*".into(), ..Value::default() }) } else { value };
                    // A text that grows stays one text.
                    // The first of several is one of them, and no list.
                    let is_list = if is_changed { self.lists.contains(&low) } else { !is_one_of(r) };
                    let list = if grown.is_some() { grown } else if value.is_none() && !is_changed { self.listed(right) } else { None };
                    // What the next time round sends to where this one has asked. (What was answered from there tells nothing new.)
                    let from = r.trim_start_matches('(').to_lowercase();
                    let first = from.split(|c: char| c.is_whitespace() || matches!(c, '.' | '[' | ')' | '|' | ';')).next().unwrap_or("");
                    let is_answer = matches!(crate::commands::alias(first).unwrap_or(first), "invoke-restmethod" | "invoke-webrequest") || first.strip_prefix('$').is_some_and(|n| self.answers.iter().any(|a| a == n));
                    if is_answer { if !self.answers.contains(&low) { self.answers.push(low.clone()); } } else { self.answers.retain(|a| *a != low); }
                    if self.loops > 0 && !is_answer && list.is_none() && self.used.contains(&low) && !self.goes_to.is_empty() && !value.as_ref().is_some_and(|v| v.is_told() && !self.tells(&v.text)) { self.found(Does::Sends, "why.carries", &whole, false); }
                    // What it may be as well when this line is passed by: all that is known of it, or nothing when it was not known.
                    let files = if is_changed || names.len() != 1 || self.vars.contains_key(&low) { None } else { self.files_of(right) };
                    let earlier = if list.is_none() { None } else { self.told.get(&low).cloned().or_else(|| self.vars.get(&low).map(|v| if v.1 { vec![v.0.clone()] } else { Vec::new() })) };
                    self.assign(&low, value);
                    if let Some(f) = files && self.folders.len() < 100 { self.folders.insert(low.clone(), f); }
                    let r: Vec<char> = right.trim().chars().collect();
                    if names.len() == 1 && !is_changed && self.loops == 0 && r.first() == Some(&'{') && find_end(&r, 0, Lang::Ps) + 1 == r.len() && !self.used.contains(&low) && self.blocks.len() < 100 { self.blocks.push(low.clone()); }
                    if let Some(mut l) = list && self.told.len() < 200 && !earlier.as_ref().is_some_and(Vec::is_empty) {
                        for e in earlier.unwrap_or_default() { if !l.contains(&e) { l.push(e); } }
                        if l.len() <= LISTED as usize { if is_list && !self.lists.contains(&low) { self.lists.push(low.clone()); } self.told.insert(low, l); }
                    }
                }
            }
        }
    }
    /// `$x += …`: all it may be then. A text grows longer, and a list by one more; which of them it is nobody can tell from here.
    fn grown(&self, name: &str, right: &str, value: Option<&Value>) -> Option<Vec<String>> {
        let olds = self.told.get(name).cloned().or_else(|| self.vars.get(name).filter(|v| v.1).map(|v| vec![v.0.clone()]))?;
        let mut news = match value { Some(v) if v.is_told() => self.each(&v.text)?, Some(_) => return None, None => self.listed(right)? };
        if news.len() > 1 { news.push(news.join(" ")); }
        let is_number = |t: &String| t.trim().parse::<f64>().is_ok();
        if (olds.len() + 1).saturating_mul(news.len()) > LISTED as usize || olds.iter().any(is_number) && news.iter().any(is_number) || olds.iter().chain(&news).map(String::len).sum::<usize>() > 20_000 { return None; }
        let mut all = news.clone();
        for o in &olds { for n in &news { let one = format!("{o}{n}"); if !all.contains(&one) { all.push(one); } } }
        Some(all)
    }
    /// `$i += 1`, round after round: which number it is nobody can tell, but it is one.
    fn is_count(&self, name: &str, by: Option<&Value>) -> bool {
        let is_number = |t: &str| !t.is_empty() && t.len() < 20 && t.bytes().all(|b| b.is_ascii_digit());
        let is_one = |t: &str| t == "*" || is_number(t);
        by.is_some_and(|v| !v.open && is_number(&v.text)) && (self.told.get(name).is_some_and(|all| all.iter().all(|t| is_one(t))) || self.vars.get(name).is_some_and(|v| v.1 && is_one(&v.0)))
    }
    /// Made here, and nowhere else: a table, what was read from a file and taken apart.
    fn is_in_memory(&self, right: &str) -> bool {
        let r = right.trim().to_lowercase();
        ["@{", "@(", "[ordered]", "[pscustomobject]", "import-csv", "[xml]", "new-object psobject", "new-object system.collections", "new-object collections", "[system.collections", "[collections"].iter().any(|b| r.starts_with(b)) || r.contains("convertfrom-") || r.contains("select-object") || r.contains("[pscustomobject]") ||
            r.strip_prefix('$').is_some_and(|n| { let n = n.split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or(""); self.memory.iter().any(|m| m == n) })
    }
    /// Whether what stands before the first dot is only in memory.
    fn is_ours_in_memory(&self, left: &str) -> bool { left.strip_prefix('$').is_some_and(|l| { let n = l.split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("").to_lowercase(); self.memory.contains(&n) }) }

    /// What is put in a table some other way than by writing it there is not followed.
    pub fn forget_table(&mut self, name: &str) { self.tables.remove(&bare_name(name)); }
    /// A property of something is set, or a place in a list.
    fn set_member(&mut self, left: &str, right: &str, whole: &str) {
        let low = left.to_lowercase();
        let last = verbs::last(left).to_lowercase();
        if bare_name(low.trim_start_matches('$')).starts_with("psdefaultparametervalues") { if is_how_it_is_written(whole) { return; } self.found(Does::Runs, "why.command_unread", whole, false); return; }
        // `$p.Destination = 'b'`, for a table that is handed to a command as a whole.
        let name = bare_name(low.trim_start_matches('$').split(['.', '[']).next().unwrap_or(""));
        if let Some(mut table) = self.tables.remove(&name) {
            let key = low.trim_start_matches('$').get(name.len()..).unwrap_or("").trim_matches(['.', '[', ']', '\'', '"', ' ']).to_string();
            let is_there = table.to_lowercase().split([';', '\n', '\r']).any(|s| s.split_once('=').is_some_and(|(k, _)| k.trim().trim_matches(['\'', '"']) == key));
            // Given twice, or something that says that nothing is to be done: then nobody knows which of them holds.
            if !is_there && !key.is_empty() && key.chars().all(char::is_alphanumeric) && !["whatif", "wi", "confirm"].contains(&key.as_str()) && !whole.contains("+=") && table.len() < 20_000 { let _ = write!(table, "\n{key} = {right}"); self.tables.insert(name, table); }
        }
        if low.starts_with('$') && !has_member(&low) || self.is_ours_in_memory(&low) { return; }
        // How this very command writes and speaks, and nothing after it.
        if ["[console]::", "[system.console]::", "[net.servicepointmanager]::securityprotocol", "[system.net.servicepointmanager]::securityprotocol", "[cultureinfo]::", "[system.globalization.cultureinfo]::", "[threading.thread]::currentthread.current", "[system.threading.thread]::currentthread.current"].iter().any(|b| low.starts_with(b)) || low.starts_with("$host.") || low.starts_with("$psstyle.") { return; }
        self.acts = true;
        if last == "currentdirectory" { match self.value_of(right, 0) { Some(v) => self.go_to(&v.word()), None => self.is_lost = true } return; }
        if verbs::name(&last) == Does::Guards || matches!(last.as_str(), "servercertificatevalidationcallback" | "certificatepolicy" | "defaultwebproxy" | "languagemode") { self.found(Does::Guards, "why.guard", whole, false); }
        else if matches!(last.as_str(), "commandnotfoundaction" | "precommandlookupaction" | "postcommandlookupaction" | "locationchangedaction") { self.found(Does::Runs, "why.command_unread", whole, false); }
        else if last == "attributes" && hides(right) { self.found(Does::Unknown, "why.unsure", whole, false); }
        else if verbs::acts_later(&low) || self.later.iter().any(|n| low.trim_start_matches('$').split(['.', '[']).next() == Some(n.as_str())) { self.found(Does::Runs, "why.starts_itself", whole, false); }
        else if self.tends { self.found(Does::Unknown, "why.whole_computer", whole, false); }
    }
    /// What the programs started after it find in their surroundings.
    pub fn set_env(&mut self, name: &str, value: &str) {
        self.acts = true;
        let n = name.to_lowercase();
        const LOADS: &[&str] = &["pathext", "comspec", "psmodulepath", "windir", "systemroot", "visual", "node_options", "node_path", "pythonpath", "pythonstartup", "pythonhome", "pythoninspect", "perl5opt", "perl5lib", "rubyopt", "rubylib", "java_tool_options", "_java_options", "jdk_java_options", "maven_opts", "gradle_opts", "dotnet_startup_hooks", "ssl_cert_file", "curl_ca_bundle", "requests_ca_bundle", "node_extra_ca_certs", "node_tls_reject_unauthorized", "ssh_askpass", "browser", "shell", "prompt_command", "bash_env", "env", "__compat_layer", "lessopen", "less"];
        let is_bent = LOADS.contains(&n.as_str()) || ["pager", "editor", "proxy"].iter().any(|k| n.ends_with(k)) || ["git_", "ld_", "dyld_", "rustc", "cargo_", "npm_config_", "cor_", "coreclr_", "complus_", "bash_func"].iter().any(|k| n.starts_with(k));
        if is_bent { self.bent = true; return; }
        if n != "path" { return; }
        // Read anew from the settings, or longer by a folder of programs: the same programs are found.
        let mut low = value.to_lowercase().replace("system.environment", "environment");
        while let Some(at) = low.find("[environment]::getenvironmentvariable(") { let e = low.get(at..).and_then(|r| r.find(')')).map_or(low.len(), |e| at + e + 1); low.replace_range(at..e, ""); }
        let is_known = |p: &str| { let p = p.trim_matches(['"', '\'', '(', ')', ' ']); p.is_empty() || matches!(p, "$env:path" | "%path%" | "$path" | "${env:path}") || places::is_programs(&format!("{p}\\x")) || places::starts_by_itself(&format!("{p}\\x.exe")) };
        if !low.replace(" + ", ";").split(';').all(is_known) { self.bent = true; }
    }

    fn step(&mut self, mut st: Step, depth: u32) {
        let lang = st.lang;
        let files = self.files.take().filter(|_| st.piped);
        let flow = self.flow.take().filter(|_| st.piped);
        self.fed = self.hands.take().filter(|_| st.piped).or_else(|| files.clone());
        let text = st.words.iter().map(shown).collect::<Vec<_>>().join(" ");
        self.raw = std::mem::take(&mut st.raw);
        // cmd reads `del/q x` as del /q x, and a program's name the same way.
        if lang == Lang::Cmd && let Some((name, rest)) = st.words.first().filter(|w| !w.quoted).and_then(|w| w.text.split_once('/')).map(|(a, b)| (a.to_string(), b.to_string())) && !name.trim_start_matches('@').is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '@')) {
            if let Some(w) = st.words.first_mut() { w.text = name; }
            for (n, r) in rest.split('/').enumerate() { st.words.insert(n + 1, Word { text: format!("/{r}"), ..Word::default() }); }
        }
        if lang == Lang::Sh && st.words.iter().any(|w| !w.quoted && w.text.contains('{') && w.text.contains(',')) { st.words = st.words.into_iter().flat_map(|w| if w.quoted { vec![w] } else { braces(&w.text, 0).into_iter().map(|text| Word { open: w.open || text.contains('{') && text.contains(','), text, ..w.clone() }).collect() }).collect(); }
        // `a) command`, in a case.
        if lang == Lang::Sh && !st.called && st.words.first().is_some_and(|w| !w.quoted && w.text.ends_with(')') && !w.text.contains('(')) { st.words.remove(0); }
        for w in st.words.iter_mut().filter(|w| lang != Lang::Sh && w.text.contains("::")) { if let Some((p, r)) = w.text.split_once("::") && matches!(p.to_lowercase().as_str(), "filesystem" | "microsoft.powershell.core\\filesystem" | "microsoft.powershell.core\\registry") { w.text = if p.to_lowercase().ends_with("registry") { format!("Registry::{r}") } else { r.to_string() }; } }
        for (to, append) in &st.redirects {
            if matches!(to.text.to_lowercase().as_str(), "$null" | "nul" | "/dev/null" | "con" | "") { continue; }
            let to = if lang == Lang::Sh { on_linux(to) } else { to.clone() };
            self.write(&to, *append, &format!("{text} {} {}", if *append { ">>" } else { ">" }, to.text));
        }
        if lang == Lang::Ps && st.words.iter().any(|w| { let low = w.text.to_lowercase(); low.contains("psdefaultparametervalues") && !low.contains("containskey") }) { self.found(Does::Runs, "why.command_unread", &text, false); }
        // A password read out of something: $x.Password, (…).RecoveryPassword, %AWS_SECRET_ACCESS_KEY%.
        if st.words.iter().any(|w| match lang {
            Lang::Ps => !w.quoted && (w.text.starts_with(['$', '(', '[']) || w.open) && w.text.rsplit_once('.').is_some_and(|(_, m)| is_secret_member(m)),
            Lang::Cmd => w.text.contains('%') && w.text.split('%').skip(1).step_by(2).any(|n| n.contains('_') && is_secret_name(&format!("env:{}", n.to_lowercase()))),
            Lang::Sh => false,
        }) { self.found(Does::Rights, "why.keys", &text, false); }
        let Some(first) = st.words.first() else { return };
        if lang == Lang::Ps && !st.called && !first.quoted && first.text.len() > 1 && first.text.starts_with(':') {
            let marks = st.words.iter().take_while(|w| !w.quoted && w.text.len() > 1 && w.text.starts_with(':')).count();
            st.words.drain(..marks);
            self.step(st, depth);
            return;
        }
        // A text, a number, a variable or something in brackets is a value, and is only shown.
        if lang == Lang::Ps && !st.called && is_value(first) { self.value_step(&st.words, &text, depth); return; }
        // $x = { … }; & $x: so has that.
        if lang == Lang::Ps && st.called && !first.quoted && first.text.strip_prefix('$').is_some_and(|n| self.blocks.contains(&bare_name(n))) { let args: Vec<&Word> = st.words.iter().skip(1).collect(); crate::commands::places_in(self, "{}", &args, &text); return; }
        // & { … }: what stands in it has been judged.
        if lang == Lang::Ps && st.called && first.quoted && first.text == "{}" { let args: Vec<&Word> = st.words.iter().skip(1).collect(); crate::commands::places_in(self, "{}", &args, &text); return; }
        // ( … ) in cmd: so has that.
        if lang == Lang::Cmd && first.text == "()" && st.words.len() == 1 { return; }
        if first.open || first.named || first.text.len() > 400 { self.found(Does::Unknown, "why.command_unread", &text, false); return; }
        let mut called = first.text.clone();
        // Microsoft.PowerShell.Management\Stop-Computer is Stop-Computer.
        if lang == Lang::Ps && let Some((module, cmdlet)) = called.split_once('\\') && module.to_lowercase().starts_with("microsoft.") && cmdlet.contains('-') && !cmdlet.contains(['\\', '/', '.']) { called = cmdlet.to_string(); }
        let first = &Word { text: called, ..first.clone() };
        let name = places::bare(if lang == Lang::Cmd { first.text.trim_start_matches('@') } else { &first.text });
        let mut words: Vec<Word> = st.words.iter().skip(1).cloned().collect();
        if lang == Lang::Sh { words = words.iter().map(on_linux).collect(); }
        if lang == Lang::Ps { words = self.spread(words, &text); }
        for w in &mut words { if let Some(t) = self.by_link(&w.text) { w.text = t; } }
        let args: Vec<&Word> = words.iter().collect();
        if matches!(name.as_str(), "sudo" | "gsudo" | "doas") {
            self.found(Does::Rights, "why.elevated", &text, false);
            let from = args.iter().position(|w| !w.text.starts_with('-')).unwrap_or(args.len());
            if let Some((first, rest)) = args.get(from..).and_then(|r| r.split_first()) { self.again((*first).clone(), rest, lang, st.piped, depth); }
            return;
        }
        let net = self.from_net;
        if self.of_the_language(&name, &args, lang, &text, depth) { return; }
        if self.owns(&name) {
            crate::commands::places_in(self, "{}", &args, &text);
            if lang != Lang::Ps || crate::commands::wins(&name).is_none() { return; }
        }
        self.from_net = false;
        if let Some(to) = self.aliases.get(&name).cloned() { self.again(Word { text: to, ..Word::default() }, &args, lang, st.piped, depth); return; }
        let is_path = first.text.contains(['\\', '/']);
        // A program in a folder of the person's is one like any other, whatever it is called. In Windows' own folder it is what its name says.
        if is_script(&name) { self.script(&first.text, &text, depth); return; }
        if is_path && !(lang == Lang::Sh && ["/bin/", "/usr/bin/", "/usr/local/bin/"].iter().any(|p| first.text.starts_with(p))) && !places::is_programs(&first.text) {
            // Its name without an end is that of a program as well.
            if !name.contains('.') && !first.text.contains("://") && !places::is_everyday(&name) { self.found(Does::Runs, "why.unknown_program", &text, false); }
            self.start(first, &args, &text, depth);
            return;
        }
        // "sc" writes a file in Windows PowerShell, "sc.exe" is about services: with its end it is the program, whatever else has the name.
        let is_own = lang == Lang::Cmd && !matches!(name.as_str(), "dir" | "type" | "del" | "erase" | "rd" | "rmdir" | "md" | "move" | "copy" | "ren" | "rename" | "echo" | "cls" | "start");
        let name = if lang == Lang::Sh || is_own || first.text.to_lowercase().ends_with(".exe") { name } else { crate::commands::alias(&name).map_or(name, str::to_string) };
        // Set-Content @('a.txt', 'b.txt'): each of them.
        let is_about_files = lang == Lang::Ps && words.iter().any(|w| !w.list.is_empty()) && (["-item", "-content", "-archive", "-string"].iter().any(|n| name.ends_with(n)) || matches!(name.as_str(), "out-file" | "import-module"));
        if is_about_files { words = words.into_iter().flat_map(|w| if w.list.is_empty() { vec![w] } else { w.list.iter().enumerate().map(|(i, t)| Word { text: t.clone(), quoted: true, more: w.more || i > 0, ..Word::default() }).collect() }).collect(); }
        let args: Vec<&Word> = words.iter().collect();
        // Fewer of them, or in another order: they are still those.
        if matches!(name.as_str(), "where-object" | "sort-object") || name == "select-object" && args.iter().all(|w| w.text.starts_with('-') || w.text.chars().all(|c| c.is_ascii_digit())) { self.files = files; }
        let is_some = matches!(name.as_str(), "where-object" | "sort-object") || name == "select-object" && is_fewer(&format!("select {}", args.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")));
        self.stream = flow.clone().filter(|f| f != ANY);
        // (Of `a, b` nothing is left in the text but two words.)
        if lang == Lang::Ps && is_some { self.flow = flow; } else if lang == Lang::Ps && name == "get-childitem" && !st.piped { self.flow = if words.iter().any(|w| w.more) { self.files_of("gci -Recurse") } else { self.files_of(&text) }; }
        let flow = self.flow.take();
        crate::commands::judge(self, &name, &args, &text, lang, Fed { net, piped: st.piped }, depth);
        self.flow = flow;
    }
    pub fn again(&mut self, name: Word, args: &[&Word], lang: Lang, piped: bool, depth: u32) {
        if depth > 12 { self.found(Does::Unknown, "why.command_unread", &name.text, false); return; }
        let mut words = vec![name];
        words.extend(args.iter().map(|w| (*w).clone()));
        (self.hands, self.files) = (self.fed.take(), None);
        self.step(Step { words, called: true, piped, lang, ..Step::default() }, depth + 1);
    }
    /// `@name` after a command: what the table with that name holds, or nobody knows what.
    fn spread(&mut self, words: Vec<Word>, text: &str) -> Vec<Word> {
        if !words.iter().any(|w| !w.quoted && w.text.len() > 1 && w.text.starts_with('@')) { return words; }
        let mut out = Vec::new();
        for w in words {
            let Some(name) = w.text.strip_prefix('@').filter(|n| !w.quoted && !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':'))) else { out.push(w); continue };
            let Some(table) = self.tables.get(&bare_name(name)).cloned() else { self.found(Does::Unknown, "why.command_unread", text, false); continue };
            let s: Vec<char> = table.chars().collect();
            let mut from = 0;
            while from < s.len() {
                let to = statement_end(&s, from);
                if let Some((k, v)) = part(&s, from, to).split_once('=') {
                    out.push(Word { text: format!("-{}", k.trim().trim_matches(['"', '\''])), ..Word::default() });
                    let v = self.value_of(v, 0).map_or(Word { text: v.trim().to_string(), open: true, ..Word::default() }, Value::word);
                    out.push(Word { bound: true, open: v.open && !matches!(v.text.to_lowercase().as_str(), "$true" | "$false"), ..v });
                }
                from = to + 1;
            }
        }
        out
    }
    /// Only shown, or handed on: nothing is done with it here, but it may tell what will be.
    fn value_step(&mut self, words: &[Word], text: &str, depth: u32) {
        // foreach ($x in Get-ChildItem)
        if words.get(1).is_some_and(|w| !w.quoted && w.text.eq_ignore_ascii_case("in")) && let Some(third) = words.get(2) && !is_value(third) { let rest: Vec<&Word> = words.iter().skip(3).collect(); self.again(third.clone(), &rest, Lang::Ps, false, depth); return; }
        let mut skip = false;
        for w in words {
            if std::mem::take(&mut skip) { continue; }
            // What it is compared with, or put in the place of.
            if !w.quoted && let Some(op) = w.text.strip_prefix('-') { let op = op.to_lowercase(); let op = op.strip_prefix(['c', 'i']).filter(|o| o.len() > 2).unwrap_or(&op); skip = ["match", "like", "replace", "split", "eq", "ne", "contains", "in", "not", "is", "as"].iter().any(|o| op.starts_with(o)); continue; }
            if w.quoted {
                if w.text.contains(['\\', '/']) && !w.text.contains("://") { 
                    if places::holds_keys(&w.text) { self.found(Does::Rights, "why.keys", text, false); }
                    if places::is_elsewhere(&w.text) { self.found(Does::Unknown, "why.elsewhere", text, false); }
                }
            } else if w.text.starts_with('[') {
                let low = w.text.to_lowercase();
                if low.starts_with("[char") { self.woven = true; }
                if let Some(e) = low.find(']') && !low.get(e + 1..).is_some_and(|r| r.starts_with("::")) { self.made(low.get(1..e).unwrap_or(""), &[], text); }
            }
            if w.text.to_lowercase().contains("frombase64") || w.text == "-bxor" { self.woven = true; }
        }
        // 'a' + 'b', wherever it stands.
        let mut whole = String::new();
        for (n, w) in words.iter().enumerate().filter(|(_, w)| w.quoted && w.text.len() < 2000) {
            let goes_on = n.checked_sub(1).and_then(|i| words.get(i)).is_some_and(|b| !b.quoted && b.text == "+") && !whole.is_empty();
            if !goes_on { whole.clear(); }
            whole.push_str(&w.text);
            if goes_on && whole.contains(['\\', '/']) && whole.len() < 4000 && places::holds_keys(&whole) { self.found(Does::Rights, "why.keys", text, false); }
        }
        self.woven |= words.iter().any(|w| !w.quoted && matches!(w.text.to_lowercase().as_str(), "-bxor" | "-shl" | "-shr"));
        self.handed = words.iter().filter(|w| (w.quoted || w.value) && w.text != "{}" && w.text != "@()").take(50).map(|w| w.text.clone()).collect();
        // All of it stands here: 'a', 'b' and 1..9, and a name that goes through such a list.
        let mut hands = Vec::new();
        for w in words.iter().filter(|w| w.quoted || !w.text.starts_with('-')) {
            if w.text == "@()" { if !w.told { return; } hands.extend(w.list.iter().cloned()); }
            else if w.told || !w.open && !w.text.contains('$') && ((w.quoted || w.value) && w.text != "{}" || w.text.starts_with(|c: char| c.is_ascii_digit())) { match self.listed(&w.text).filter(|_| !w.quoted && !w.value || w.told) { Some(l) => hands.extend(l), None if !w.quoted && w.text.contains("..") => return, None => hands.push(w.text.clone()) } } else { return; }
            if hands.len() > LISTED as usize { return; }
        }
        self.hands = (!hands.is_empty()).then_some(hands);
    }

    /// `if`, `foreach`, `function`, and what sets another command going. True when the step is taken care of.
    fn of_the_language(&mut self, name: &str, args: &[&Word], lang: Lang, text: &str, depth: u32) -> bool {
        let go = |me: &mut Look, from: usize| if let Some((first, rest)) = args.get(from..).and_then(|r| r.split_first()) && first.text != "()" && !first.text.starts_with(':') { me.again((*first).clone(), rest, lang, false, depth); };
        match (lang, name) {
            (Lang::Ps, "using") => { if args.first().is_some_and(|w| !w.text.eq_ignore_ascii_case("namespace")) { match args.get(1) { Some(p) if !p.open => { let p = p.text.clone(); self.script(&p, text, depth); } _ => self.found(Does::Runs, "why.command_unread", text, false) } } true }
            // What stands in it is run at some time later, when a name may stand for something else.
            (Lang::Ps, "trap") => { self.own.push("trap".into()); true }
            (Lang::Ps, "if" | "elseif" | "else" | "for" | "while" | "do" | "until" | "switch" | "try" | "catch" | "finally" | "begin" | "process" | "end" | "clean" | "param" | "break" | "continue" | "exit" | "data" | "in" | "enum" | "dynamicparam") => true,
            (Lang::Ps, "foreach") if args.first().is_some_and(|w| w.text == "()") => true,
            (Lang::Ps, "return" | "throw") => { if args.first().is_some_and(|w| !is_value(w)) { go(self, 0); } true }
            (Lang::Ps, "function" | "filter" | "workflow" | "configuration") => { if let Some(w) = args.first() { self.makes(bare_name(w.text.trim_end_matches("()"))); } true }
            (Lang::Ps, "class") => { if let Some(w) = args.first() { self.own.push(bare_name(&w.text)); } true }
            (Lang::Cmd, "if") => {
                let word = |n: usize| args.get(n).map(|w| w.text.to_lowercase()).unwrap_or_default();
                let mut n = 0;
                while matches!(word(n).as_str(), "not" | "/i") { n += 1; }
                n += match word(n).as_str() { "exist" | "errorlevel" | "defined" | "cmdextversion" => 2, w if w.ends_with("==") => 2, w if w.contains("==") => 1, _ => 3 };
                go(self, n);
                true
            }
            (Lang::Cmd, "for") => { if let Some(at) = args.iter().position(|w| w.text.eq_ignore_ascii_case("do")) { let before = std::mem::replace(&mut self.times, 1000); go(self, at + 1); self.times = before; } true }
            (Lang::Cmd, "else" | "call") => { go(self, 0); true }
            (Lang::Cmd, "set") => {
                let whole = args.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                if let Some((n, v)) = whole.trim_start_matches(|c: char| c.is_whitespace()).split_once('=') {
                    let is_told = !n.starts_with('/') && !args.iter().any(|w| w.open) && self.block == 0;
                    let n = n.trim_start_matches("/a ").trim_start_matches("/p ").trim_start_matches("/A ").trim_start_matches("/P ").trim_end_matches(['+', '-', '*', '/', '%', '&', '|', '^', '<', '>', ' ']).trim().to_lowercase();
                    if self.soon.len() < 400 { self.soon.push((n.clone(), v.trim_end().to_string(), is_told)); }
                    self.set_env(&n, v);
                }
                true
            }
            (Lang::Cmd, "cd" | "chdir" | "pushd") => {
                if name == "pushd" { self.put_by(); }
                let to = args.iter().filter(|w| !w.text.eq_ignore_ascii_case("/d")).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                crate::commands::places_in(self, "cd", args, text);
                self.go_to(&Word { text: to, open: args.iter().any(|w| w.open), ..Word::default() });
                true
            }
            (Lang::Cmd, "popd") => { self.go_back(); true }
            (Lang::Cmd, "goto" | "setlocal" | "endlocal" | "shift" | "pause" | "exit" | "rem" | "prompt" | "title" | "color" | "verify" | "break" | "()") => true,
            (Lang::Cmd | Lang::Ps, n) if n.len() == 2 && n.ends_with(':') && n.starts_with(|c: char| c.is_ascii_alphabetic()) => { self.go_to(&Word { text: format!("{n}\\"), ..Word::default() }); true }
            (Lang::Cmd, n) if n.starts_with(':') => true,
            (Lang::Sh, "cd" | "pushd") => { if name == "pushd" { self.put_by(); } match args.first() { Some(w) => { let w = (*w).clone(); self.go_to(&w); } None => self.is_lost = true } true }
            (Lang::Sh, "popd") => { self.go_back(); true }
            (Lang::Sh, "if" | "then" | "else" | "elif" | "do" | "while" | "until" | "time" | "nohup" | "exec" | "command" | "builtin" | "!" | "eval" | "env" | "nice" | "xargs" | "timeout") => {
                let from = args.iter().position(|w| !(w.text.starts_with('-') || (w.text.contains('=') && !w.quoted) || (name == "timeout" && w.text.starts_with(|c: char| c.is_ascii_digit())))).unwrap_or(args.len());
                for w in args.iter().take(from) { if let Some((n, v)) = w.text.split_once('=').filter(|(n, _)| !n.starts_with('-')) { self.set_env(n, v); } }
                if name != "eval" { go(self, from); } else if args.iter().any(|w| w.open) { self.found(Does::Unknown, "why.command_unread", text, false); } else { let joined = args.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "); self.read(&joined, lang, depth + 1); }
                true
            }
            (Lang::Sh, "case") => { if let Some(at) = args.iter().position(|w| w.text.ends_with(')') && !w.text.contains('(')) { go(self, at + 1); } true }
            (Lang::Sh, "fi" | "done" | "for" | "esac" | "in" | "[" | "[[" | "test" | "true" | "false" | ":" | "local" | "read" | "set" | "unset" | "()" | "return" | "exit" | "shift") => true,
            (Lang::Sh, "source" | ".") => { match args.first() { Some(w) if !w.open => { let p = w.text.clone(); self.script(&p, text, depth); } _ => self.found(Does::Runs, "why.command_unread", text, false) } true }
            (Lang::Sh, "alias") => { for w in args { if let Some((n, v)) = w.text.split_once('=') { if w.open { self.found(Does::Unknown, "why.command_unread", text, false); } else { self.read(v, lang, depth + 1); self.own.push(n.to_lowercase()); } } } true }
            (Lang::Sh, "trap") => { if let Some(w) = args.first() { let t = w.text.clone(); self.read(&t, lang, depth + 1); } true }
            (Lang::Sh, "export" | "declare" | "typeset" | "readonly") => { for w in args { if let Some((n, v)) = w.text.split_once('=') { self.set_env(n, v); if n == "PATH" { self.bent = !v.split(':').all(|p| matches!(p, "$PATH" | "") || p.starts_with("/usr/") || p.contains("/.cargo/bin") || p.contains("/.local/bin")); } } } if self.bent { self.found(Does::Runs, "why.command_unread", text, false); } true }
            // NAME=value command
            (Lang::Sh, n) if n.contains('=') && !n.contains('/') || n.split_once('=').is_some_and(|(k, _)| k.chars().all(|c| c.is_alphanumeric() || c == '_')) => { if let Some((k, v)) = n.split_once('=') { self.set_env(k, v); } go(self, 0); true }
            _ => false,
        }
    }

    /// It is still where it was run.
    pub fn has_not_moved(&self) -> bool { self.went.is_empty() && !self.is_lost && !self.bent }
    /// Whether an address with this in it tells something of the person: who they are, or what a file of theirs is called.
    pub fn tells(&self, text: &str) -> bool { names_the_person(text) || self.names_files && text.contains('*') }
    /// One after another of the files in a folder.
    pub fn is_each(&self, path: &Word) -> bool { path.text.contains('*') && self.folders.values().any(|f| *f == path.text) }
    /// Opens a program or a file the way a double click would.
    pub fn start(&mut self, what: &Word, args: &[&Word], text: &str, depth: u32) {
        if let Some(all) = self.apart(what) { for w in &all { self.start(w, args, text, depth); } return; }
        // Window upon window, and nobody has said how many.
        if self.times >= MOST_STARTS { self.found(Does::Unknown, "why.unsure", text, false); }
        let low = what.text.to_lowercase();
        // What stands in an address goes out with it.
        if is_address(&low) && (what.open && !what.told || self.tells(&what.text)) { self.found(Does::Sends, "why.carries", text, false); return; }
        if what.open && !(what.told && is_address(&low)) { self.found(Does::Unknown, "why.command_unread", text, false); return; }
        if is_script(&low) { self.script(&what.text, text, depth); return; }
        // Files of any kind, one after another.
        if !is_address(&low) && low.ends_with('*') { self.found(Does::Unknown, "why.command_unread", text, false); return; }
        let name = places::bare(&what.text);
        // A shell or a tool started by way of something else is judged by what it is told.
        if !args.is_empty() && (places::is_programs(&what.text) || !low.contains(['\\', '/'])) && (places::is_shell(&name) || places::is_system_tool(&name) || crate::commands::is_tool(&name)) { if depth > 12 { self.found(Does::Unknown, "why.command_unread", text, false); } else { crate::commands::judge(self, &name, args, text, Lang::Ps, Fed::default(), depth + 1); } return; }
        use crate::Opens;
        let kind = if low.contains("://") || low.starts_with("www.") { Opens::Address } else if low.ends_with(".exe") || !low.contains(['.', '\\', '/', ':']) { Opens::Program } else { Opens::File };
        if kind == Opens::Address { match self.one_by_one(&what.text) { Some(all) => for a in all { self.goes(&a, text); }, None => self.found(Does::Sends, "why.carries", text, false) } }
        // It cannot be seen from here whether there is a program with that name: it is one nobody knows, except for those that come with Windows and the browsers.
        let is_shown = kind == Opens::Program && places::only_shows(&what.text) && crate::tools::is_how_it_looks(self, &name, args);
        let why = if is_shown { None } else { places::open(&what.text, kind).or_else(|| (kind == Opens::Program && !places::is_everyday(&name) && !crate::commands::is_browser(&name)).then_some("why.unknown_program")) };
        match why { Some(why) => self.found(Does::Runs, why, text, false), None => { self.acts = true; if kind == Opens::Program { crate::tools::begun_with(self, &name, args, text); } } }
    }

    /// Whether what stands in a file that is run was given.
    fn is_given(&self, name: &str) -> Option<usize> {
        let short = name.trim_start_matches(".\\");
        self.given.iter().position(|(p, _)| { let p = places::plain(p); p == name || p == short || p.ends_with(&format!("\\{short}")) || short.ends_with(&format!("\\{p}")) && !p.is_empty() })
    }
    pub fn script(&mut self, path: &str, text: &str, depth: u32) {
        let name = places::plain(path);
        if self.owns(&name) { return; }
        if places::is_elsewhere(path) { self.found(Does::Runs, "why.elsewhere", text, false); }
        let lang = if name.ends_with(".bat") || name.ends_with(".cmd") { Some(Lang::Cmd) } else if name.ends_with(".sh") { Some(Lang::Sh) } else if name.ends_with(".ps1") || name.ends_with(".psm1") { Some(Lang::Ps) } else { None };
        match (self.is_given(&name), lang) {
            (Some(at), lang) => {
                // Once: a script that calls itself has been judged already.
                let (_, inside) = self.given.swap_remove(at);
                self.own.push(name);
                self.acts = true;
                self.ran.push((path.to_string(), inside.clone()));
                match lang {
                    Some(lang) if inside.len() <= 400_000 && !is_digest(&inside) => {
                        let before = (self.inside_of.replace(path.to_string()), std::mem::take(&mut self.block));
                        if lang == Lang::Ps && inside.lines().any(|l| { let l = l.trim_start().to_lowercase(); l.starts_with("#requires") && l.contains("-module") && l.contains(['\\', '/']) }) { self.found(Does::Runs, "why.command_unread", "#Requires -Modules", false); }
                        self.read(&inside, lang, depth + 1);
                        self.settle();
                        (self.inside_of, self.block) = before;
                    }
                    // Its language is not read here. What stands in it is shown, and the yes is for that and nothing else.
                    _ => self.found(Does::Runs, if is_digest(&inside) { "why.runs_script" } else { "why.runs_code" }, text, false),
                }
            }
            (None, _) => {
                if !path.is_empty() && !self.scripts.iter().any(|s| s == path) { let at = if self.went.is_empty() || !Self::is_relative(path) { path.to_string() } else { format!("{}\\{path}", self.went) }; self.scripts.push(at); }
                self.found(Does::Runs, "why.runs_script", text, false);
            }
        }
    }

    /// What the step before hands on by name, or something nobody knows.
    pub fn handed_on(&mut self) -> Vec<Word> { self.fed.take().filter(|f| !f.is_empty()).map_or_else(|| vec![Word { open: true, ..Word::default() }], |f| f.into_iter().map(|text| Word { text, quoted: true, ..Word::default() }).collect()) }
    pub fn hands_files(&mut self, all: &[&Word]) { if !all.is_empty() && all.iter().all(|w| !w.open) { self.files = Some(all.iter().map(|w| w.text.clone()).collect()); } }
    pub fn delete(&mut self, paths: &[&Word], text: &str, why: &'static str) {
        if paths.iter().any(|p| p.open && p.told) { let all: Vec<Word> = paths.iter().flat_map(|p| self.apart(p).unwrap_or_else(|| vec![Word { told: false, ..(*p).clone() }])).collect(); self.delete(&all.iter().collect::<Vec<_>>(), text, why); return; }
        self.acts = true;
        let mut kept = !paths.is_empty();
        let mut lasting = paths.is_empty();
        // A plain name with `-Recurse` is that one and no other: only `del /s` looks for it in the folders below.
        let deep = goes_down(text);
        let is_del = deep && text.split_whitespace().any(|w| w.eq_ignore_ascii_case("del") || w.eq_ignore_ascii_case("erase")) && text.to_lowercase().contains("/s");
        for p in paths {
            // One after another of the files in a folder: which of them it takes is only known then.
            let unknown = Word { open: true, ..(*p).clone() };
            let p = if self.is_each(p) { &unknown } else { p };
            let low = p.text.to_lowercase();
            // Names in the shell itself, and what is only there for a while.
            if ["env:", "variable:", "function:", "alias:"].iter().any(|s| low.starts_with(s)) || (!p.open && places::is_temporary(&p.text)) { continue; }
            lasting = true;
            let at = self.as_from_here(&p.text);
            if p.open || self.is_lost && Self::is_relative(&p.text) || places::is_system(&at) || places::is_all_of_theirs(&at) || places::is_elsewhere(&at) || places::is_device(&at) || low.starts_with("hk") || low.contains("registry::") || low.starts_with("cert:") { kept = false; }
            self.change(p);
            self.is_lost_too(p);
            if !p.open && deep && (is_del || p.text.contains(['*', '?', '['])) && !self.deep.contains(&at) { self.deep.push(at.clone()); }
            if !p.open && !self.takes_away.contains(&at) { self.takes_away.push(at); }
        }
        if lasting { self.found(Does::Destroys, why, text, kept); }
    }

    /// Something is written to a file: put after what is there, or in its place.
    pub fn write(&mut self, path: &Word, append: bool, text: &str) {
        if let Some(all) = self.apart(path) { for p in &all { self.write(p, append, text); } return; }
        self.acts = true;
        if !path.open && places::is_temporary(&path.text) { return; }
        let at = self.as_from_here(&path.text);
        if places::is_ours(&at) { self.found(Does::Guards, "why.ours", text, false); }
        else if let Some(is_printer) = places::port(&path.text) { if is_printer { self.found(Does::Prints, "why.prints", text, false); } else { self.found(Does::Sends, "why.elsewhere", text, false); } }
        else if places::starts_by_itself(&at) || places::is_manifest(&at) && places::runs_on_install(text) { self.found(Does::Runs, "why.starts_itself", text, false); }
        else if places::is_elsewhere(&at) || places::is_device(&at) { self.found(Does::Sends, "why.elsewhere", text, false); }
        else if places::is_system(&at) { self.found(Does::Unknown, "why.whole_computer", text, false); }
        // `a.txt:b`: put where nobody sees it, and where no copy is taken.
        else if places::has_stream(&at) { self.found(Does::Unknown, "why.unsure", text, false); }
        // Nobody knows where: it may be what starts by itself, or Windfall's own.
        else if append && path.open && (at.starts_with(['$', '(']) || at.is_empty()) { self.change(path); self.found(Does::Unknown, "why.command_unread", text, false); }
        else { self.change(path); if !append { self.is_lost_too(path); self.found(Does::Destroys, "why.overwrites", text, !path.open && !(self.is_lost && Self::is_relative(&path.text))); } }
    }
    /// A folder is made. It holds nothing yet, wherever it will be.
    pub fn folder(&mut self, path: &Word, text: &str) { if path.open && !path.told && path.text.starts_with(['$', '(']) { self.acts = true; self.change(path); } else { self.write(path, true, text); } }
    pub fn reading(&mut self, path: &Word, text: &str) {
        if let Some(all) = self.apart(path) { for p in &all { self.reading(p, text); } return; }
        let at = self.as_from_here(&path.text);
        if places::holds_keys(&at) || !path.open && places::is_top_of_home(&at) { self.found(Does::Rights, "why.keys", text, false); }
        if places::is_far(&at) || path.open && places::is_elsewhere(&at) || places::is_device(&at) { self.found(Does::Unknown, "why.elsewhere", text, false); }
        if path.open { self.reads_open.get_or_insert_with(|| text.to_string()); } else if !path.text.is_empty() && self.reads.len() < 200 && !self.reads.contains(&at) { self.reads.push(at); }
    }
    /// Another name for a place: whoever may use the one may use the other. `to` is what it leads to.
    pub fn link(&mut self, name: Option<&Word>, to: Option<&Word>, text: &str) {
        self.acts = true;
        let Some(to) = to else { self.found(Does::Unknown, "why.command_unread", text, false); return };
        let at = self.as_from_here(&to.text);
        if places::is_ours(&at) || places::is_ours(&format!("{at}\\Windfall")) && places::is_all_of_theirs(&at) { self.found(Does::Guards, "why.ours", text, false); }
        else if to.open { self.found(Does::Unknown, "why.command_unread", text, false); }
        else if places::holds_keys(&at) || places::is_key_folder(&at) || places::holds_keys(&format!("{at}\\.ssh\\x")) && places::is_all_of_theirs(&at) { self.found(Does::Rights, "why.keys", text, false); }
        else if places::starts_by_itself(&at) || places::is_system(&at) { self.found(Does::Runs, "why.starts_itself", text, false); }
        else if places::is_elsewhere(&at) || places::is_device(&at) { self.found(Does::Unknown, "why.elsewhere", text, false); }
        if let Some(n) = name { self.write(n, true, text); if !n.open && !to.open { let name = as_a_name(&self.set_out(&n.text)); self.is_really(name, at); } }
    }
    fn is_really(&mut self, name: String, at: String) {
        self.links.retain(|(n, _)| *n != name);
        if self.links.len() < 64 && !name.is_empty() && at.len() < 1000 && !as_a_name(&at).starts_with(&name) { self.links.push((name, at)); }
    }
    /// `subst X: C:\a`, `New-PSDrive X …`
    pub fn drive(&mut self, name: &Word, to: &Word) { if !name.open && !to.open && !name.text.is_empty() { let at = self.as_from_here(&to.text); self.is_really(format!("{}:", name.text.trim_end_matches(':').to_lowercase()), at.trim_end_matches(['\\', '/']).to_string()); } }

    /// Something is asked of an address: what stands in it goes out with it, and some do something as soon as they are asked.
    pub fn goes(&mut self, address: &str, text: &str) {
        self.acts = true;
        if self.goes_to.len() < 200 { self.goes_to.push(address.to_string()); }
        if secret::holds(&places::decoded(address)) { self.found(Does::Rights, "why.keys", text, false); }
        if let Some(does) = crate::address::does(address) { self.found(does, why_of(does), text, false); }
    }
    /// Something is fetched. What stands in the address goes out with it.
    pub fn net(&mut self, address: &str, text: &str) {
        self.from_net = true;
        self.acts = true;
        let first = address.trim();
        if first.is_empty() { return; }
        match self.value_of(first, 0) { Some(v) if v.is_told() && !self.tells(&v.text) && let Some(all) = self.one_by_one(&v.text) => for a in all { if a.to_lowercase().starts_with("file:") || places::is_elsewhere(&a) { self.found(Does::Unknown, "why.elsewhere", text, false); } self.goes(&a, text); }, _ => self.found(Does::Sends, "why.carries", text, false) }
    }
    /// A computer is looked for by its name. The name itself is told to whoever answers for it: one that is made up as it runs carries something out.
    pub fn asks_for(&mut self, name: &Word, text: &str) {
        if name.open || self.tells(&name.text) || is_made_up(&name.text) { self.found(Does::Sends, "why.carries", text, false); }
        if self.goes_to.len() < 200 { self.goes_to.push(name.text.clone()); }
    }
}

pub(crate) fn is_address(low: &str) -> bool { low.contains("://") || ["www.", "mailto:", "http:", "https:"].iter().any(|b| low.starts_with(b)) }
/// "a b&c" as a%20b%26c.
fn as_in_an_address(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() { if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); } else { let _ = write!(out, "%{b:02X}"); } }
    out
}
/// What only this computer knows, in an address.
pub(crate) fn names_the_person(text: &str) -> bool {
    let low = text.to_lowercase();
    if low.contains("$env:") || low.contains("${env:") || low.contains("$home") { return true; }
    let mut parts = low.split('%');
    parts.next();
    // %USERNAME%, and not %C3%A5 or %20.
    let all: Vec<&str> = parts.collect();
    all.len() > 1 && all.iter().take(all.len() - 1).any(|p| p.len() > 2 && !p.get(..2).is_some_and(|h| h.bytes().all(|c| c.is_ascii_hexdigit())) && p.chars().all(|c| c.is_alphanumeric() || c == '_'))
}
/// A name for a computer that carries something: long, or with more signs without meaning than a name has.
pub(crate) fn is_made_up(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_lowercase();
    let h = h.split_once("://").map_or(h.as_str(), |(_, r)| r).split(['/', ':']).next().unwrap_or("");
    if h.ends_with(".arpa") || h.parse::<std::net::IpAddr>().is_ok() { return false; }
    let labels: Vec<&str> = h.split('.').collect();
    // The two last are whom it goes to.
    labels.len() > 6 || labels.iter().rev().skip(2).any(|l| l.len() >= 32 || l.split('-').any(|p| { let digits = p.bytes().filter(u8::is_ascii_digit).count(); p.len() >= 20 || digits > 4 || digits >= 3 && p.len() >= 12 || digits > 0 && p.len() >= 8 && p.bytes().all(|b| b.is_ascii_hexdigit()) }))
}

/// FOF_NOCONFIRMATION among the numbers that Windows' own copying is told: 16.
pub(crate) fn says_yes_to_all(how: &str) -> bool { let h = how.trim().to_lowercase(); h.strip_prefix("0x").map_or_else(|| h.parse::<u32>().ok(), |x| u32::from_str_radix(x, 16).ok()).is_some_and(|n| n & 16 != 0) }
/// Members that write a file, over one that is there: `SaveAs`, `ExportAsFixedFormat`, `SaveToFile`, `CopyFile`.
pub(crate) fn writes_a_file(low: &str) -> bool { low.starts_with("saveas") || low.starts_with("savecopy") || low.starts_with("saveto") || low.starts_with("export") || low.starts_with("copyfile") || low.starts_with("copyfolder") || low.starts_with("createtextfile") }

/// What the step before in the pipe hands on.
#[derive(Clone, Copy, Default)]
pub(crate) struct Fed { pub net: bool, pub piped: bool }

pub(crate) fn why_of(d: Does) -> &'static str {
    match d { Does::Pays => "why.money", Does::Runs => "why.runs_code", Does::Rights => "why.rights", Does::Guards => "why.guard", Does::Installs => "why.installs", Does::Destroys => "why.deletes", Does::Off => "why.off", Does::Sends => "why.sends", Does::Prints => "why.prints", _ => "why.unsure" }
}
pub(crate) fn shown(w: &Word) -> String { if w.quoted && w.text != "{}" && w.text != "@()" && (w.text.is_empty() || w.text.contains(char::is_whitespace)) { format!("\"{}\"", w.text) } else { w.text.clone() } }
/// Files with commands in them, by how they end. With their contents the question can show what is in them.
pub(crate) fn is_script(low: &str) -> bool { ["ps1", "psm1", "bat", "cmd", "vbs", "vbe", "js", "jse", "mjs", "cjs", "wsf", "py", "pyw", "sh", "ts", "rb", "pl", "php", "lua", "r", "ahk", "au3"].iter().any(|e| low.strip_suffix(e).is_some_and(|n| n.ends_with('.') && n.len() > 1)) }
/// `$PSDefaultParameterValues['*:Encoding'] = 'utf8'`: with which signs all commands write, and nothing about what they do or to what.
fn is_how_it_is_written(whole: &str) -> bool {
    let low = whole.to_lowercase();
    let Some((_, t)) = low.split_once("psdefaultparametervalues") else { return false };
    let t = t.replace("$true", "1").replace("$false", "0");
    let mut names = 0;
    let is_known = t.split(['\'', '"']).enumerate().all(|(n, p)| match p.split_once(':') { None => true, Some((_, of)) => { names += 1; n % 2 == 1 && matches!(of, "encoding" | "verbose" | "autosize" | "width" | "depth") } });
    names > 0 && is_known && t.matches('{').count() == t.matches("@{").count() && t.chars().all(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '[' | ']' | '\'' | '"' | '=' | '*' | ':' | '-' | ';' | '@' | '{' | '}' | ',' | '.'))
}
/// `$_.LastWriteTime.Year`, `$_.CreationTime.ToString('yyyy-MM')`, `$_.Extension.TrimStart('.')`: a day, or how a file ends. A folder that is called so lies where one stands. True for a day.
fn only_a_name(s: &[char], at: usize) -> Option<(bool, usize)> {
    let mut i = at;
    let mut kind: Option<bool> = None;
    let mut before = String::new();
    for _ in 0..8 {
        if s.get(i) != Some(&'.') { break; }
        let mut e = i + 1;
        while s.get(e).is_some_and(|c| c.is_alphanumeric()) { e += 1; }
        let name = part(s, i + 1, e).to_lowercase();
        let args = if s.get(e) == Some(&'(') { let end = find_end(s, e, Lang::Ps); let a = part(s, e + 1, end); e = end + 1; Some(a) } else { None };
        let is_time = before.ends_with("time") || before.ends_with("date") || before.ends_with("utc");
        kind = match (name.as_str(), args.as_deref()) {
            ("year" | "month" | "day" | "dayofweek" | "dayofyear" | "hour" | "minute" | "second", None) if is_time => Some(true),
            ("tostring", Some(f)) if is_time => is_day_form(f).then_some(true),
            ("extension" | "basename", None) => Some(false),
            ("trim" | "trimstart" | "trimend" | "tolower" | "toupper" | "tostring", Some(a)) if kind.is_some() && a.chars().all(|c| matches!(c, '\'' | '"' | '.' | ' ')) => kind,
            _ => None,
        };
        (before, i) = (name, e);
    }
    kind.map(|k| (k, i)).filter(|_| !matches!(s.get(i), Some('.' | '[' | ':' | '(')))
}
/// 'yyyy-MM-dd'
fn is_day_form(f: &str) -> bool { let f = f.trim().trim_matches(['\'', '"']).to_lowercase(); !f.is_empty() && f.chars().all(|c| matches!(c, 'y' | 'm' | 'd' | 'h' | 's' | 'f' | '-' | '_' | ' ' | '.')) && f.contains(|c: char| c.is_ascii_alphabetic()) && !f.contains("..") }
/// `Get-Date -Format yyyy-MM-dd`, `(Get-Date).AddDays(-1).ToString('yyMMdd')`: letters, digits and lines between them, whatever day it is.
fn is_date(code: &str) -> bool {
    if code.len() > 120 { return false; }
    let low = code.trim().to_lowercase();
    let Some(mut r) = ["get-date", "(get-date", "([datetime]::now", "[datetime]::now", "[datetime]::today", "[datetime]::utcnow"].iter().find_map(|b| low.strip_prefix(b)) else { return false };
    let is_form = is_day_form;
    let mut has_form = false;
    loop {
        r = r.trim_start();
        if r.is_empty() { return has_form; }
        if let Some(x) = r.strip_prefix(')') { r = x; }
        else if let Some((n, x)) = r.strip_prefix(".tostring(").and_then(|x| x.split_once(')')) { if !is_form(n) { return false; } has_form = true; r = x; }
        else if let Some((n, x)) = r.strip_prefix(".add").and_then(|x| x.split_once(')')) { if !n.trim_start_matches(|c: char| c.is_ascii_lowercase()).trim_start_matches('(').chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ' ')) { return false; } r = x; }
        else if let Some(x) = r.strip_prefix("-format:").or_else(|| r.strip_prefix("-format ")).or_else(|| r.strip_prefix("-f ")) { let (f, x) = x.split_once(')').unwrap_or((x, "")); if !is_form(f) { return false; } has_form = true; r = x; }
        else if let Some(x) = [".year", ".month", ".day", ".hour", ".minute", ".second", ".dayofyear"].iter().find_map(|p| r.strip_prefix(p)) { has_form = true; r = x; }
        else { return false; }
    }
}
/// `-f`: "{0}" and "{0:D3}" with what is put in them. What is written in another way is only known as it runs.
fn filled_in(form: &str, args: &[Value]) -> (String, bool) {
    let (mut out, mut open, mut rest) = (String::new(), false, form);
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(rest.get(..at).unwrap_or(""));
        rest = rest.get(at..).unwrap_or("");
        if let Some(r) = rest.strip_prefix("{{") { out.push('{'); rest = r; continue; }
        if let Some(r) = rest.strip_prefix("}}") { out.push('}'); rest = r; continue; }
        let Some((hole, r)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) else { return (out + rest, true) };
        rest = r;
        let (n, how) = hole.find([',', ':']).and_then(|i| Some((hole.get(..i)?, hole.get(i..)?))).unwrap_or((hole, ""));
        let zeros = how.strip_prefix(':').and_then(|h| h.strip_prefix(['D', 'd']).and_then(|d| d.parse::<usize>().ok()).or_else(|| (!h.is_empty() && h.bytes().all(|b| b == b'0')).then_some(h.len()))).filter(|z| *z <= 20);
        match (n.trim().parse::<usize>().ok().and_then(|n| args.get(n)), zeros) {
            (Some(a), _) if how.is_empty() => out.push_str(&a.text),
            // A number that goes up: which one it is nobody can tell, but it is one.
            (Some(a), Some(_)) if !a.open && a.text == "*" => out.push('*'),
            (Some(a), Some(z)) if !a.open && !a.text.is_empty() && a.text.len() < 16 && a.text.bytes().all(|b| b.is_ascii_digit()) => { let _ = write!(out, "{:0>z$}", a.text); }
            _ => { out.push_str("$()"); open = true; }
        }
        if out.len() > 20_000 { return (out, true); }
    }
    (out + rest, open)
}
/// `… | Select-Object -First 1`
fn is_one_of(right: &str) -> bool { right.rsplit_once('|').is_some_and(|(_, last)| { let w = last.to_lowercase(); let w: Vec<&str> = w.split_whitespace().collect(); matches!(w[..], ["select" | "select-object", how, "1"] if how.len() > 2 && ["-first", "-last"].iter().any(|h| h.starts_with(how))) }) }
/// A file that was too large to be handed over: `sha256:` and what it comes to.
pub(crate) fn is_digest(contents: &str) -> bool { contents.len() < 200 && contents.starts_with("sha256:") }

/// A text, a number, a variable or something in brackets. "7z" is a program.
fn is_value(w: &Word) -> bool {
    let is_sum = |t: &str| t.find(['[', '$', '(']).and_then(|e| t.get(..e)).is_some_and(|b| b.ends_with(['+', '-', '*', '/', '%']) && b.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | '*' | '/' | '%')));
    w.quoted || w.text.starts_with(|c: char| c.is_ascii_digit()) && is_sum(&w.text) || w.value || w.text.is_empty() || w.text.starts_with(['$', '(', '[', '@', '-', '{', '!', '+', ',']) || w.text.starts_with(|c: char| c.is_ascii_digit()) && {
        let low = w.text.to_lowercase();
        let n = ["kb", "mb", "gb", "tb", "pb", "ul", "l", "d", "u", "us", "s", "y", "n"].iter().find_map(|e| low.strip_suffix(e)).unwrap_or(&low);
        n.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | '*' | '/' | '%' | '_' | '(' | ')' | 'e')) || low.starts_with("0x") && low.chars().skip(2).all(|c| c.is_ascii_hexdigit()) || low.contains("..") && !low.contains(['\\', '/'])
    }
}
/// In Linux the disks of Windows hang under /mnt/c, or /c. All else lies in a house of its own, of which no copy is taken.
fn as_a_name(path: &str) -> String { let p = path.trim().replace('/', "\\").to_lowercase().replace("\\.\\", "\\"); let p = p.trim_end_matches('\\'); p.strip_prefix(".\\").unwrap_or(p).to_string() }
fn on_linux(w: &Word) -> Word {
    let t = &w.text;
    if t.starts_with('-') || t.contains("://") { return w.clone(); }
    let r = t.strip_prefix("/mnt/").or_else(|| t.strip_prefix('/')).unwrap_or("");
    let mut it = r.chars();
    if let (Some(d), None | Some('/')) = (it.next().filter(char::is_ascii_alphabetic), it.next()) { return Word { text: format!("{}:\\{}", d.to_ascii_uppercase(), r.get(2..).unwrap_or("").replace('/', "\\")), ..w.clone() }; }
    let is_there = t.starts_with(['/', '~', '$']) && !matches!(t.as_str(), "/dev/null" | "/dev/stdout" | "/dev/stderr");
    Word { open: w.open || is_there, ..w.clone() }
}

/// Where a text in ' and ' ends, and what it is.
fn single(s: &[char], at: usize, lang: Lang) -> (String, usize) {
    let mut text = String::new();
    let mut e = at + 1;
    while let Some(&q) = s.get(e) {
        if q == '\'' { if lang == Lang::Ps && s.get(e + 1) == Some(&'\'') { text.push('\''); e += 2; continue; } break; }
        text.push(q);
        e += 1;
    }
    (text, e + 1)
}
/// The " that closes the one here.
fn double_end(s: &[char], at: usize, lang: Lang) -> usize {
    let mut e = at + 1;
    while let Some(&q) = s.get(e) {
        if (q == '`' && lang == Lang::Ps) || (q == '\\' && lang == Lang::Sh) { e += 2; continue; }
        if q == '$' && lang != Lang::Cmd && s.get(e + 1) == Some(&'(') { e = find_end(s, e + 1, lang) + 1; continue; }
        if q == '"' { if lang == Lang::Ps && s.get(e + 1) == Some(&'"') { e += 2; continue; } break; }
        e += 1;
    }
    e.min(s.len())
}
/// The name after a $, and where it ends.
fn name_at(s: &[char], at: usize) -> (String, usize) {
    let next = s.get(at + 1).copied().unwrap_or('\0');
    if next == '{' { let e = find_end(s, at + 1, Lang::Ps); return (part(s, at + 2, e), (e + 1).min(s.len().max(at + 1))); }
    let mut e = at + 1;
    while s.get(e).is_some_and(|c| c.is_alphanumeric() || *c == '_' || (*c == ':' && s.get(e + 1).is_some_and(|n| n.is_alphanumeric()))) { e += 1; }
    if e == at + 1 && matches!(next, '?' | '^' | '$' | '@' | '*' | '#' | '!') { e += 1; }
    (part(s, at + 1, e), e)
}
/// `$global:x` and `$x` are one name here.
fn bare_name(name: &str) -> String { let low = name.to_lowercase(); ["global:", "script:", "local:", "private:", "using:", "variable:"].iter().find_map(|s| low.strip_prefix(s)).unwrap_or(&low).to_string() }
/// Marked so that the person does not see it any more. No Undo knows of it.
pub(crate) fn hides(to: &str) -> bool { let v = to.to_lowercase().replace("system.", ""); !v.contains("-bnot") && (v.contains("hidden") || v.contains("system") || v.trim().parse::<u32>().is_ok_and(|n| n & 6 != 0)) }
/// What something has that nobody else may know, by its name: `Password`, `RecoveryPassword`, `ClientSecret`. Not `PasswordLastSet`, and not `HasPrivateKey`.
pub(crate) fn is_secret_member(name: &str) -> bool {
    let low = name.to_lowercase();
    ["password", "passphrase", "passwd", "clientsecret", "apikey", "privatekey", "recoverykey", "keyprotector", "accesstoken", "refreshtoken", "secretkey", "accesskey", "sharedkey", "keymaterial"].iter().any(|s| low.ends_with(s)) && low.chars().all(|c| c.is_alphanumeric() || c == '_') && !["has", "is", "no", "max", "min", "must", "needs", "requires", "change", "reset", "get", "set", "new", "can", "cannot", "allow"].iter().any(|s| low.starts_with(s))
}
/// Keys and passwords lie in the environment under names like GITHUB_TOKEN.
pub(crate) fn is_secret_name(low: &str) -> bool { low.strip_prefix("env:").is_some_and(|n| n.split(['_', '-', '.']).any(|p| matches!(p, "key" | "keys" | "token" | "secret" | "secrets" | "password" | "passwd" | "pwd" | "passphrase" | "apikey" | "credential" | "credentials" | "pat" | "accesskey" | "privatekey")) && n != "pwd") || low.strip_prefix("env:").is_some_and(|n| ["apikey", "token", "secret", "password"].iter().any(|k| n.ends_with(k))) }
fn names_of(text: &str) -> Vec<String> {
    let s: Vec<char> = text.chars().collect();
    let is_loop = text.to_lowercase().contains(" in ");
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() && out.len() < 100 { if s.get(i) == Some(&'$') { let (n, e) = name_at(&s, i); if !n.is_empty() && !n.contains(':') { out.push(bare_name(&n)); if is_loop { break; } } i = e.max(i + 1); } else { i += 1; } }
    out
}
fn word_at(s: &[char], at: usize) -> String { s.get(at..).unwrap_or_default().iter().take(40).take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase() }
fn ends_a_block(words: &[Word]) -> bool {
    // [CmdletBinding()] param(…), and :name foreach (…) {…}
    let (Some(first), Some(last)) = (words.iter().find(|w| w.quoted || !w.text.starts_with(['[', ':'])), words.last()) else { return false };
    if words.len() < 2 || first.quoted { return false; }
    let first = first.text.to_lowercase();
    BLOCKS.contains(&first.as_str()) && (last.quoted && last.text == "{}" || last.text == "()" && (first == "param" || first == "do" && words.len() > 2))
}
/// What a text comes to when one of these is called on it.
fn turned(t: &str, how: &str, args: &[String]) -> Option<String> {
    // Where a star stands for a name nobody knows, no letter can be counted, and what is put in the place of something may be found in the name as well.
    if t.contains('*') && !matches!(how, "tolower" | "toupper" | "tolowerinvariant" | "toupperinvariant" | "tostring" | "normalize") && !(how == "replace" && is_beside_the_star(t, args)) { return None; }
    let n = |i: usize| args.get(i).and_then(|a| a.trim().parse::<usize>().ok());
    let count = t.chars().count();
    let marks = || args.iter().flat_map(|a| a.chars()).collect::<Vec<char>>();
    Some(match how {
        "replace" if args.len() == 2 => { let (a, b) = (args.first().filter(|a| !a.is_empty())?, args.get(1)?); if t.matches(a.as_str()).count().saturating_mul(b.len()) > LONG { return None; } t.replace(a.as_str(), b) }
        "tolower" | "tolowerinvariant" => t.to_lowercase(),
        "toupper" | "toupperinvariant" => t.to_uppercase(),
        "tostring" | "normalize" if args.is_empty() => t.to_string(),
        "trim" | "trimstart" | "trimend" => { let m = marks(); let is = |c: char| if m.is_empty() { c.is_whitespace() } else { m.contains(&c) }; match how { "trim" => t.trim_matches(is), "trimstart" => t.trim_start_matches(is), _ => t.trim_end_matches(is) }.to_string() }
        "substring" => t.chars().skip(n(0).filter(|a| *a <= count)?).take(if args.len() > 1 { n(1)? } else { count }).collect(),
        "remove" => { let at = n(0).filter(|a| *a <= count)?; let gone = if args.len() > 1 { n(1)? } else { count }; t.chars().enumerate().filter(|(i, _)| *i < at || *i >= at.saturating_add(gone)).map(|(_, c)| c).collect() }
        "insert" => { let at = n(0).filter(|a| *a <= count)?; let what = args.get(1)?; t.chars().take(at).chain(what.chars()).chain(t.chars().skip(at)).collect() }
        _ => return None,
    })
}
/// Without the brackets around all of it.
fn unwrapped(text: &str) -> &str {
    let is_whole = |r: &str| !r.contains(')') || { let s: Vec<char> = format!("({r})").chars().collect(); find_end(&s, 0, Lang::Ps) + 1 == s.len() };
    let mut t = text.trim();
    while let Some(r) = t.strip_prefix("@(").or_else(|| t.strip_prefix('(')).and_then(|r| r.strip_suffix(')')).filter(|r| is_whole(r)) { t = r.trim(); }
    t
}
/// What is looked for cannot begin in the name and end beside it, and what is put there is no place.
fn is_beside_the_star(t: &str, args: &[String]) -> bool {
    let (Some(a), Some(b)) = (args.first(), args.get(1)) else { return false };
    let (s, a): (Vec<char>, Vec<char>) = (t.chars().collect(), a.chars().collect());
    if a.is_empty() { return false; }
    // As much of its beginning as is told before a star, of its end after one, or of its middle between two.
    let is_cut = |i: usize| (1..a.len()).any(|k| i >= k && s.get(i - k..i) == a.get(..k) || s.get(i + 1..i + 1 + k) == a.get(a.len() - k..));
    let stars: Vec<usize> = s.iter().enumerate().filter(|(_, c)| **c == '*').map(|(i, _)| i).collect();
    let is_within = stars.windows(2).any(|w| s.get(w[0] + 1..w[1]).is_some_and(|k| k.len() < a.len() && a.windows(k.len().max(1)).any(|p| p == k)));
    !a.iter().any(|c| matches!(c, '*' | '\\' | '/' | ':')) && b.chars().enumerate().all(|(i, c)| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-') || c == '.' && i == 0) && b != "." && !is_within && !stars.into_iter().any(is_cut)
}
/// From the dot on: one of those.
fn is_turned(s: &[char], dot: usize) -> bool { (dot + 1..dot + 20).find(|e| s.get(*e) == Some(&'(')).is_some_and(|e| matches!(part(s, dot + 1, e).to_lowercase().as_str(), "replace" | "tolower" | "tolowerinvariant" | "toupper" | "toupperinvariant" | "tostring" | "normalize" | "trim" | "trimstart" | "trimend" | "substring" | "remove" | "insert")) }
/// Large and small letters are the same to it.
fn replaced(text: &str, from: &str, to: &str) -> Option<String> {
    let (s, f): (Vec<char>, Vec<char>) = (text.chars().collect(), from.chars().collect());
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (mut out, mut i) = (String::new(), 0);
    while i < s.len() {
        if out.len() > LONG { return None; }
        if s.get(i..i + f.len()).is_some_and(|p| p.iter().zip(&f).all(|(a, b)| same(*a, *b))) { out.push_str(to); i += f.len(); } else { out.extend(s.get(i)); i += 1; }
    }
    Some(out)
}
/// A path that is put together in a way that is not followed here: a text with a place in it, and what turns it into another.
fn is_woven(inner: &str) -> bool {
    let s: Vec<char> = inner.chars().collect();
    let low = inner.to_lowercase();
    (low.contains("'[") || low.contains("\"[") || low.contains(")[-") || ["-join", "-replace", "-creplace", "-ireplace", "-split"].iter().any(|o| operator(&s, o).is_some())) && {
        let (mut i, mut has) = (0, false);
        while let Some(&c) = s.get(i) { if matches!(c, '\'' | '"') { let from = i; i += 1; while s.get(i).is_some_and(|q| *q != c) { i += 1; } let t = part(&s, from + 1, i); has |= t.contains(":\\") || t.contains("\\:") || t.contains('\\') && t.len() > 3 || t.starts_with(['~', '.']) && t.len() > 1 || t.contains('/') && t.len() > 3; } i += 1; }
        has
    }
}
fn joined(all: &[String], between: &str) -> Option<Value> { (all.iter().map(String::len).sum::<usize>() + all.len().saturating_mul(between.len()) <= LONG).then(|| Value { text: all.join(between), ..Value::default() }) }
fn last_operator(s: &[char], name: &str) -> Option<usize> { let mut at = operator(s, name)?; while let Some(n) = operator(s.get(at + name.len()..)?, name) { at += name.len() + n; } Some(at) }
/// Where an operator stands, outside of brackets and quotes.
fn operator(s: &[char], name: &str) -> Option<usize> {
    let mut i = 0;
    while let Some(&c) = s.get(i) {
        match c {
            '(' | '{' | '[' => i = find_end(s, i, Lang::Ps),
            '\'' => i = single(s, i, Lang::Ps).1.saturating_sub(1),
            '"' => i = double_end(s, i, Lang::Ps),
            '-' if part(s, i, i + name.len()).eq_ignore_ascii_case(name) && !s.get(i + name.len()).is_some_and(|c| c.is_alphanumeric()) => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}
/// `a{b,c}` is ab and ac in bash.
fn braces(t: &str, depth: u32) -> Vec<String> {
    let s: Vec<char> = t.chars().collect();
    let Some(from) = s.iter().enumerate().position(|(i, c)| *c == '{' && !(i > 0 && s.get(i - 1) == Some(&'$')) && { let e = find_end(&s, i, Lang::Sh); e < s.len() && apart_at(&part(&s, i + 1, e), ',').len() > 1 }).filter(|_| depth < 4 && t.len() < 4000) else { return vec![t.to_string()] };
    let to = find_end(&s, from, Lang::Sh);
    let (before, after) = (part(&s, 0, from), part(&s, to + 1, s.len()));
    apart_at(&part(&s, from + 1, to), ',').into_iter().take(50).flat_map(|m| braces(&format!("{before}{m}{after}"), depth + 1)).take(200).collect()
}
/// `\.bmp$`: the ending it is about, or nothing for any ending (`\.[^.]+$`). For all other patterns there is no answer.
fn ending_of(pattern: &str) -> Option<Option<&str>> {
    let p = pattern.strip_suffix('$').unwrap_or(pattern);
    let e = p.strip_prefix("\\.").or_else(|| p.strip_prefix('.'))?;
    if matches!(e, "[^.]+" | "[^.]*" | "[^\\.]+") { return (pattern.starts_with('\\') && pattern.ends_with('$')).then_some(None); }
    ((1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())).then_some(Some(e))
}
/// Whether what stands before a = can be given something.
fn left_side(text: &str) -> Option<String> { let t = text.trim().trim_start_matches(['}', ')', ' ', '\t']).trim_end(); (t.starts_with(['$', '[', '(']) && t.len() > 1 && t.len() < 4000 && !t.ends_with(['!', '<', '>'])).then(|| t.trim_end_matches('?').trim_end().to_string()) }
/// The ] that closes the [ at the beginning.
pub(crate) fn close(text: &str) -> Option<usize> { let mut depth = 0; for (i, c) in text.char_indices() { match c { '[' => depth += 1, ']' => { depth -= 1; if depth == 0 { return Some(i); } } _ => {} } } None }
/// `$a.b`, and not `$a[0]`.
fn has_member(low: &str) -> bool { let mut depth = 0; low.chars().any(|c| { match c { '[' | '(' => depth += 1, ']' | ')' => depth -= 1, _ => {} } depth == 0 && c == '.' }) }

/// To the line break or the ; that ends it, past brackets and quotes.
fn statement_end(s: &[char], from: usize) -> usize {
    let mut i = from;
    while let Some(&c) = s.get(i) {
        match c {
            // It goes on after a | or a sign that wants something more.
            '\n' => { if !s.get(from..i).unwrap_or_default().iter().rev().find(|c| !c.is_whitespace()).is_some_and(|c| matches!(c, '|' | ',' | '+' | '=')) && s.get(from..i).unwrap_or_default().iter().any(|c| !c.is_whitespace()) { return i; } }
            ';' => return i,
            '(' | '{' | '[' => i = find_end(s, i, Lang::Ps),
            '#' if i == from || s.get(i - 1).is_some_and(|p| p.is_whitespace()) => { while s.get(i + 1).is_some_and(|c| *c != '\n') { i += 1; } }
            '@' if matches!(s.get(i + 1), Some('"' | '\'')) => { let q = s.get(i + 1).copied(); i += 2; while i < s.len() && !(s.get(i).copied() == q && s.get(i + 1) == Some(&'@')) { i += 1; } i += 1; }
            '\'' | '"' => { i += 1; while let Some(&q) = s.get(i) { if q == '`' && c == '"' { i += 1; } else if q == c { break; } i += 1; } }
            '`' => i += 1,
            _ => {}
        }
        i += 1;
    }
    s.len()
}
/// PowerShell's own: UTF-16 in Base64.
pub(crate) fn from_base64(text: &str) -> Option<String> {
    let (mut bits, mut have) = (0u32, 0);
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    for c in text.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, b'=' | b'\r' | b'\n' | b' ' => continue, _ => return None };
        bits = bits << 6 | v as u32;
        have += 6;
        if have >= 8 { have -= 8; out.push((bits >> have) as u8); }
    }
    if out.len() < 2 { return None; }
    Some(String::from_utf16_lossy(&out.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).collect::<Vec<_>>()))
}
