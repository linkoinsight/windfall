//! What was done: audit.jsonl, a line for each. Ours have no `eventType`, and 0.17 goes past them.
use crate::Trouble;
use crate::disk::{at_of, name, unsaid};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use wf_base::json::Json;
use wf_base::text::cut;
use wf_base::{files, obj, time};

/// One thing that was asked for and what came of it, for the list the person sees. On this computer only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry { pub at: f64, pub said: String, pub answer: String, pub acts: Vec<String>, pub went: Went, /** Of what was kept, for "undo". */ pub kept: Option<String>, pub request: String, /** From the last word to the first act and to the end, in ms. */ pub first_ms: Option<u32>, pub all_ms: u32 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Went { #[default] Well, Unsure, Badly, Stopped, Undone }
const WENT: [(Went, &str); 5] = [(Went::Well, "well"), (Went::Unsure, "unsure"), (Went::Badly, "badly"), (Went::Stopped, "stopped"), (Went::Undone, "undone")];
fn word(w: Went) -> &'static str { WENT.iter().find(|(x, _)| *x == w).map_or("unsure", |(_, n)| n) }
fn went(n: &str) -> Option<Went> { WENT.iter().find(|(_, x)| *x == n).map(|(w, _)| *w) }

/// Halved when it is longer.
const MOST: u64 = 4_000_000;
const PIECE: u64 = 64 * 1024;
/// Letters in one text of it.
const LONG: usize = 2000;

/// Only ever written at its end: what is marked later is a line of its own about the same request, and both are read together.
pub struct Activity { path: PathBuf, most: u64, /** It could not be halved at this length: not tried again at once. */ tried: u64 }
impl Activity {
    pub fn open(folder: &Path) -> (Activity, Vec<Trouble>) {
        let a = Activity { path: folder.join("audit.jsonl"), most: MOST, tried: 0 };
        let t = match std::fs::File::open(&a.path) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => vec![format!("audit.jsonl cannot be read now: {e}")], _ => Vec::new() };
        (a, t)
    }
    pub fn add(&mut self, e: Entry) -> Result<(), Trouble> {
        let short = |t: &str| cut(&unsaid(t), LONG);
        self.write(&obj! { "timestampUtc": time::iso(if e.at > 0.0 { e.at } else { time::now() }), "request": e.request.as_str(), "said": short(&e.said), "answer": short(&e.answer), "acts": Json::List(e.acts.iter().take(200).map(|a| short(a).into()).collect()), "went": word(e.went), "allMs": i64::from(e.all_ms) }
            .with_some("firstMs", e.first_ms.map(i64::from)).with_some("kept", e.kept))
    }
    fn write(&mut self, line: &Json) -> Result<(), Trouble> {
        let wrong = |e: std::io::Error| format!("audit.jsonl could not be written: {e}");
        if let Some(p) = self.path.parent() { std::fs::create_dir_all(p).map_err(wrong)?; }
        let mut f = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&self.path).map_err(wrong)?;
        let long = f.metadata().map_err(wrong)?.len();
        let mut out = String::new();
        // A line that was cut when the program ended stays a line of its own.
        if long > 0 { let mut last = [0u8]; f.seek(SeekFrom::Start(long - 1)).and_then(|_| f.read_exact(&mut last)).map_err(wrong)?; if last != *b"\n" { out.push('\n'); } }
        out.push_str(&line.to_string());
        out.push('\n');
        f.write_all(out.as_bytes()).map_err(wrong)?;
        drop(f);
        let long = long + out.len() as u64;
        if long > self.most && long > self.tried { self.tried = if self.halve().is_ok() { 0 } else { long + self.most / 20 }; }
        Ok(())
    }
    fn halve(&self) -> std::io::Result<()> {
        let all = std::fs::read(&self.path)?;
        let half = all.get(all.len() / 2..).unwrap_or(&[]);
        let from = half.iter().position(|b| *b == b'\n').map_or(half.len(), |i| i + 1);
        files::write(&self.path, half.get(from..).unwrap_or(&[]))
    }
    /// Newest first. Read from its end, and never further than is needed.
    pub fn last(&self, most: usize) -> Vec<Entry> {
        let (mut all, mut marks) = (Vec::new(), HashMap::<String, (Option<Went>, Option<String>)>::new());
        let Ok(mut f) = std::fs::File::open(&self.path) else { return all };
        let Ok(mut at) = f.seek(SeekFrom::End(0)) else { return all };
        let mut rest: Vec<u8> = Vec::new();
        while all.len() < most && (at > 0 || !rest.is_empty()) {
            // `rest` begins in the middle of a line, or where the file does.
            let n = at.min(PIECE);
            at -= n;
            let mut piece = vec![0u8; n as usize];
            if f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut piece)).is_err() { return all; }
            piece.append(&mut rest);
            let whole = if at == 0 { 0 } else { match piece.iter().position(|b| *b == b'\n') { Some(i) => i + 1, None => { rest = piece; continue; } } };
            for line in piece.get(whole..).unwrap_or(&[]).split(|b| *b == b'\n').rev() {
                if all.len() >= most { break; }
                if let Some(e) = read(line, &mut marks) { all.push(e); }
            }
            piece.truncate(whole);
            rest = piece;
        }
        all
    }
    pub fn mark(&mut self, request: &str, w: Went) -> Result<(), Trouble> { self.write(&obj! { "timestampUtc": time::iso(time::now()), "request": request, "mark": word(w) }) }
    /// What was kept for "undo" is known a moment after the request was closed.
    pub fn set_kept(&mut self, request: &str, kept: &str) -> Result<(), Trouble> { self.write(&obj! { "timestampUtc": time::iso(time::now()), "request": request, "mark": "", "kept": kept }) }
    /// Something was watched over and nothing came of it, or what was kept is gone: there is nothing to undo, whatever was said before.
    pub fn not_kept(&mut self, request: &str) -> Result<(), Trouble> { self.set_kept(request, "") }
    pub fn clear(&mut self) -> Result<(), Trouble> { self.tried = 0; match std::fs::remove_file(&self.path) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{} could not be removed: {e}", name(&self.path))), _ => Ok(()) } }
}

/// An entry of its own, or a mark that is kept for the entry it is about: that one stands before it, and is met after it from the end.
fn read(line: &[u8], marks: &mut HashMap<String, (Option<Went>, Option<String>)>) -> Option<Entry> {
    let text = String::from_utf8_lossy(line);
    let text = text.trim().trim_start_matches('\u{feff}');
    if text.is_empty() { return None; }
    let j = Json::parse(text).ok()?;
    let at = at_of(j.get("timestampUtc"));
    if j.has("eventType") { return old(&j, at); }
    let request = j.get("request").text().to_string();
    if let Some(m) = j.get("mark").str() {
        if !request.is_empty() { let k = marks.entry(request).or_default(); k.0 = k.0.or(went(m)); if k.1.is_none() { k.1 = j.get("kept").str().map(str::to_string); } }
        return None;
    }
    if !j.has("said") { return None; }
    let ms = |n: &str| j.get(n).int().and_then(|n| u32::try_from(n).ok());
    // A job that was gone on with stands here once for each time it ended, always under its one name: what is marked is about all of them. The name of anything else
    // may come again one day, and then only the latest is meant.
    let marked = if request.is_empty() { None } else if request.starts_with("job:") { marks.get(&request).cloned() } else { marks.remove(&request) }.unwrap_or_default();
    Some(Entry { at, said: j.get("said").text().into(), answer: j.get("answer").text().into(), acts: j.get("acts").list().iter().filter_map(Json::str).map(str::to_string).collect(),
        went: marked.0.or_else(|| went(j.get("went").text())).unwrap_or(Went::Unsure), kept: marked.1.or_else(|| j.get("kept").str().map(str::to_string)).filter(|k| !k.is_empty()), request, first_ms: ms("firstMs"), all_ms: ms("allMs").unwrap_or(0) })
}
/// A line of 0.17's, when it is one a person wants to read.
fn old(j: &Json, at: f64) -> Option<Entry> {
    let (kind, summary) = (j.get("eventType").text(), j.get("summary").text().trim());
    if summary.is_empty() || j.get("mode").text().eq_ignore_ascii_case("dryRun") { return None; }
    let w = match kind {
        "voice_tier1_fastpath" | "routine_run" | "routine_saved" | "routine_updated" | "assistant_answered" | "action_executed" => if j.get("succeeded").bool() == Some(false) { Went::Badly } else { Went::Well },
        "action_unconfirmed" => Went::Unsure,
        "assistant_failed" | "action_failed" | "action_refused" | "action_blocked" => Went::Badly,
        "assistant_stopped" | "confirmation_denied" | "emergency_stop" | "human_interrupt" => Went::Stopped,
        _ => return None,
    };
    let (said, answer) = if kind == "voice_tier1_fastpath" { summary.split_once(" -> ").unwrap_or((summary, "")) } else { ("", summary) };
    Some(Entry { at, said: said.into(), answer: answer.into(), went: w, ..Entry::default() })
}
