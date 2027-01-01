//! What was kept so that it can be taken back, as the app looks at it: which of it lies outside of a job's folder, whether two of them are about the same
//! files, and what it says of what was asked for. All of it reads many folders, so it is done beside and never on the app's own thread.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_files::Changed::{Gone, Moved, New, Other, Screen, Value};

/// So long a worker that has ended may take to let go of what it was writing.
const LETS_GO: Duration = Duration::from_secs(15);

/// One at a time: what is tidied away or written anew is not read meanwhile.
static ONE: Mutex<()> = Mutex::new(());
pub fn alone() -> MutexGuard<'static, ()> { ONE.lock().unwrap_or_else(PoisonError::into_inner) }

/// Lets go what is too old and what nobody can point to any more (`needed`: what is still offered to be taken back), and gives what there is. `cleared`: when they
/// cleared the list, and some of it could not be had then. What was done before that has no name from now on, and is asked for once more; true when nothing is left of it.
pub fn look_through(undo: &Path, needed: &[String], cleared: Option<f64>) -> (Vec<wf_files::Kept>, bool) {
    let _one = alone();
    wf_files::tidy_but(undo, needed);
    let mut all = wf_files::kept(undo);
    let Some(cleared) = cleared else { return (all, true) };
    for k in all.iter_mut().filter(|k| k.at <= cleared) { k.title.clear(); }
    (all, wf_files::clear_titles(undo))
}

/// It is still being written by somebody.
fn is_held(place: &Path) -> bool { std::fs::OpenOptions::new().append(true).open(place.join("notes.jsonl")).is_err_and(|e| e.raw_os_error() == Some(32)) }

/// Those of these in which something outside of this folder was changed, and how many files that were.
pub fn outside(undo: &Path, ids: &[String], folder: &Path) -> (Vec<String>, usize) {
    let since = Instant::now();
    while ids.iter().any(|id| is_held(&undo.join(id))) && since.elapsed() < LETS_GO { std::thread::sleep(Duration::from_millis(100)); }
    let _one = alone();
    let all = wf_files::kept(undo);
    let mut files = HashSet::new();
    let is_out = |p: &Path| p.is_absolute() && !wf_files::is_within(p, folder);
    let out = ids.iter().filter(|id| {
        let place = undo.join(id);
        // Nobody can look into it: what cannot be known is not left out.
        if is_held(&place) { return true; }
        let mut is = false;
        for c in all.iter().find(|k| k.id == **id).into_iter().flat_map(|k| &k.changes) {
            match c {
                New(p) | Other(p) | Gone(p) => if is_out(p) { files.insert(plain(p)); is = true; },
                Moved(a, b) => if is_out(a) || is_out(b) { files.insert(plain(if is_out(b) { b } else { a })); is = true; },
                Value(_) => is = true,
                Screen(_) => {}
            }
        }
        // Documents that were changed while they were open in another program.
        for d in wf_base::files::read_json(&place.join("office.json")).ok().flatten().unwrap_or(Json::Null).get("Documents").list().iter().filter(|d| d.get("Changed").is_true() && matches!(d.get("End"), Json::Null)) {
            let p = PathBuf::from(d.get("Full").text());
            // One that was never saved has no place yet, and is theirs as well.
            if is_out(&p) { files.insert(plain(&p)); is = true; } else if !p.is_absolute() { is = true; }
        }
        is
    }).cloned().collect();
    (out, files.len())
}
fn plain(p: &Path) -> String { p.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase() }

/// Every place on a disk that is noted there.
fn places(undo: &Path, id: &str) -> HashSet<String> {
    let place = undo.join(id);
    let own = plain(&place);
    let mut out = HashSet::new();
    fn walk(j: &Json, own: &str, out: &mut HashSet<String>) {
        match j {
            Json::Str(s) => { let b = s.as_bytes(); if b.len() > 3 && (b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' || s.starts_with(r"\\")) { let p = plain(Path::new(s)); if !p.starts_with(own) { out.insert(p); } } }
            Json::List(l) => for j in l { walk(j, own, out); },
            // What was watched is not what was changed: that may be a whole disk.
            Json::Map(m) => for (k, j) in m { if k != "Watch" { walk(j, own, out); } },
            _ => {}
        }
    }
    for e in std::fs::read_dir(&place).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".json") && !name.ends_with(".jsonl") { continue; }
        let Ok(b) = std::fs::read(e.path()) else { continue };
        let t = String::from_utf8_lossy(&b);
        // One that is still going on is a line for each, and the last may be half of one.
        match Json::parse(&t) { Ok(j) => walk(&j, &own, &mut out), Err(_) => for l in t.lines() { if let Ok(j) = Json::parse(l) { walk(&j, &own, &mut out); } } }
    }
    out
}
/// Whether what was done under these names is about files that somebody else works on: `others` are the names of what is kept for them, and their folders.
pub fn touch(undo: &Path, ids: &[String], others: &[(Vec<String>, PathBuf)]) -> bool {
    let _one = alone();
    let ours: HashSet<String> = ids.iter().flat_map(|id| places(undo, id)).collect();
    if ours.is_empty() { return false; }
    let theirs: HashSet<String> = others.iter().flat_map(|(ids, folder)| ids.iter().flat_map(|id| places(undo, id)).chain([plain(folder)]).collect::<Vec<_>>()).collect();
    // A folder is about all that lies in it.
    let is_in = |a: &HashSet<String>, b: &HashSet<String>| a.iter().any(|p| Path::new(p).ancestors().any(|x| b.contains(x.to_string_lossy().trim_end_matches('\\'))));
    is_in(&ours, &theirs) || is_in(&theirs, &ours)
}

/// They have cleared the list of what was done: what is kept for taking back stays, and says no more what it was that they asked for. False when some of it could
/// not be had just now: it is being undone, or waits for a disk that is not there.
pub fn without_titles(undo: &Path) -> bool { let _one = alone(); wf_files::clear_titles(undo) }
