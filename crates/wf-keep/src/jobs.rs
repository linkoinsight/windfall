//! Jobs: a file for each, job-*.json, and those of 0.17 in job.json and job.line.json.
use crate::Trouble;
use crate::disk::{Disk, at_of, by_time, of, put, sweep, unsaid};
use std::path::{Path, PathBuf};
use wf_base::json::Json;
use wf_base::text::one_line;
use wf_base::{files, time};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JobState { #[default] Waits, Works, /** Until this limit gives more, or somebody says go on. */ Rests, Done, Stopped, Failed, /** The program ended in the middle. */ Cut }
/// As 0.17 numbers them, and one of ours.
const STATES: [JobState; 7] = [JobState::Works, JobState::Done, JobState::Stopped, JobState::Failed, JobState::Cut, JobState::Waits, JobState::Rests];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Job { pub id: String, pub title: String, pub goal: String, /** What the person themselves said, since the goal was written by the assistant: only this counts as their word when it is judged what may be done. */ pub theirs: Option<String>, pub folder: PathBuf, pub state: JobState, pub said: Vec<String>, pub begun: f64, pub ended: f64, pub latest: String, pub answer: String, pub why: String, pub session: Option<String>, pub until: f64, /** The person has seen how it ended. */ pub is_told: bool, /** The names of what was kept while it was worked at, for "undo". */ pub kept: Vec<String> }

struct One { job: Job, /** Its own file, once there has been something to write. */ disk: Option<Disk> }
pub struct Jobs { folder: PathBuf, work: PathBuf, /** What 0.17 wrote: the last one, and those that waited. */ old: Vec<Disk>, all: Vec<One> }

const TITLE: usize = 60;

fn is_map(j: &Json) -> bool { matches!(j, Json::Map(_)) }
fn job(j: &Json) -> Option<Job> {
    let text = |n: &str| of(j, n).text().to_string();
    let (title, goal) = (text("title"), text("goal"));
    if title.trim().is_empty() && goal.trim().is_empty() { return None; }
    let begun = [at_of(of(j, "begun")), at_of(of(j, "queuedAt"))].into_iter().find(|t| *t > 0.0).unwrap_or(0.0);
    let state = match of(j, "state") {
        Json::Str(s) => match s.to_ascii_lowercase().as_str() { "waiting" => JobState::Waits, "done" => JobState::Done, "stopped" => JobState::Stopped, "failed" => JobState::Failed, _ => JobState::Cut },
        s => s.int().and_then(|i| STATES.get(usize::try_from(i).ok()?)).copied().unwrap_or(JobState::Cut),
    };
    // Whoever worked at it is not there any more.
    let state = if state == JobState::Works { JobState::Cut } else { state };
    let id = Some(text("id")).filter(|i| !i.trim().is_empty()).unwrap_or_else(|| format!("{}", begun as u64));
    Some(Job { id, title: if title.trim().is_empty() { one_line(&goal, TITLE) } else { title }, goal, theirs: of(j, "theirs").str().map(str::to_string), folder: text("folder").into(), state, said: of(j, "said").list().iter().filter_map(Json::str).map(str::to_string).collect(), begun, ended: at_of(of(j, "ended")),
        latest: text("latest"), answer: text("answer"), why: text("why"), session: of(j, "session").str().filter(|s| !s.is_empty()).map(str::to_string), until: at_of(of(j, "until")), is_told: of(j, "isTold").is_true(), kept: of(j, "kept").list().iter().filter_map(Json::str).map(str::to_string).collect() })
}
fn write(doc: &mut Json, j: &Job) {
    let when = |t: f64| (t > 0.0).then(|| time::iso(t)).flatten();
    for (n, t) in [("title", &j.title), ("goal", &j.goal), ("latest", &j.latest), ("answer", &j.answer), ("why", &j.why)] { put(doc, n, unsaid(t)); }
    put(doc, "id", j.id.as_str());
    put(doc, "folder", j.folder.to_string_lossy().into_owned());
    put(doc, "begun", when(j.begun));
    put(doc, "ended", when(j.ended));
    put(doc, "until", when(j.until));
    put(doc, "state", STATES.iter().position(|s| *s == j.state).unwrap_or(4) as i64);
    put(doc, "said", Json::List(j.said.iter().map(|s| unsaid(s).into()).collect()));
    put(doc, "session", j.session.as_deref());
    put(doc, "theirs", j.theirs.as_deref().map(unsaid));
    put(doc, "isTold", j.is_told);
    put(doc, "kept", Json::List(j.kept.iter().map(|k| k.as_str().into()).collect()));
}
/// Where 0.17 has those that wait, and the one before the last.
const PLACES: [&str; 2] = ["waiting", "before"];
/// One, or a list of them.
fn at_place<'a>(doc: &'a Json, n: &str) -> &'a [Json] { match of(doc, n) { m @ Json::Map(_) => std::slice::from_ref(m), l => l.list() } }
/// All that may be a job in a file of 0.17's: the file itself, and what stands at those places.
fn in_old(doc: &Json) -> impl Iterator<Item = &Json> { std::iter::once(doc).chain(PLACES.iter().flat_map(move |n| at_place(doc, n))) }
fn is_it(j: &Json, id: &str) -> bool { job(j).is_some_and(|j| j.id == id) }

impl Jobs {
    /// One that worked when the program ended is `Cut`. `work` is where their folders are made: `%USERPROFILE%\Windfall`, and below `WINDFALL_HOME` in a trial.
    pub fn open(folder: &Path, work: &Path) -> (Jobs, Vec<Trouble>) {
        sweep(folder);
        let mut jobs = Jobs { folder: folder.into(), work: work.into(), old: Vec::new(), all: Vec::new() };
        let mut troubles = Vec::new();
        let paths: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| { let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default(); n.starts_with("job-") && n.ends_with(".json") }).collect();
        for p in paths {
            let (d, t) = Disk::open(p, true, is_map);
            troubles.extend(t);
            if let Some(j) = job(d.doc()) && !jobs.all.iter().any(|o| o.job.id == j.id) { jobs.all.push(One { job: j, disk: Some(d) }); }
        }
        for n in ["job.json", "job.line.json"] {
            let (d, t) = Disk::open(folder.join(n), true, is_map);
            troubles.extend(t);
            for j in in_old(d.doc()).filter_map(job) { if !jobs.all.iter().any(|o| o.job.id == j.id) { jobs.all.push(One { job: j, disk: None }); } }
            jobs.old.push(d);
        }
        jobs.all = by_time(jobs.all, |o| o.job.begun);
        (jobs, troubles)
    }
    /// The oldest first.
    pub fn all(&self) -> Vec<Job> { self.all.iter().map(|o| o.job.clone()).collect() }
    /// With a folder of its own, with a name that is not taken. It waits until somebody begins to work at it.
    pub fn begin(&mut self, title: &str, goal: &str) -> Result<Job, String> {
        if goal.trim().is_empty() { return Err("a job needs a goal: what is to be there when it is done".into()); }
        let title = one_line(&unsaid(if title.trim().is_empty() { goal } else { title }), TITLE);
        let name = files::name_for(&title, TITLE);
        std::fs::create_dir_all(&self.work).map_err(|e| format!("the folder for jobs could not be made: {e}"))?;
        let mut n = 1;
        let folder = loop {
            let at = self.work.join(if n == 1 { name.clone() } else { format!("{name} {n}") });
            // Made and not only looked for: two that ask at the same time get one each.
            match std::fs::create_dir(&at) { Ok(()) => break at, Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 10_000 => n += 1, Err(e) => return Err(format!("a folder for the job could not be made: {e}")) }
        };
        let now = time::now();
        let id = (now as u64..).map(|n| format!("{n:x}")).find(|id| !self.all.iter().any(|o| o.job.id == *id)).unwrap_or_default();
        let j = Job { id, title, goal: goal.into(), folder: folder.clone(), begun: now, ..Job::default() };
        // Only an empty folder goes this way.
        self.put(&j).inspect_err(|_| { let _ = std::fs::remove_dir(&folder); })?;
        Ok(j)
    }
    pub fn put(&mut self, j: &Job) -> Result<(), Trouble> {
        if j.id.is_empty() { return Err("a job without an id cannot be kept".into()); }
        let path = self.folder.join(format!("job-{}.json", files::name_for(&j.id, 80)));
        let i = self.all.iter().position(|o| o.job.id == j.id).unwrap_or_else(|| { self.all.push(One { job: j.clone(), disk: None }); self.all.len() - 1 });
        let Some(one) = self.all.get_mut(i) else { return Ok(()) };
        if one.disk.is_none() {
            let (mut d, t) = Disk::open(path, true, is_map);
            if let Some(t) = t { return Err(t); }
            // What only 0.17 knows of it comes along.
            if let Some(m) = self.old.iter().flat_map(|o| in_old(o.doc())).find(|m| is_it(m, &j.id)) {
                let mut m = m.clone();
                for n in PLACES { m.remove(n); }
                write(&mut m, j);
                d.change(|doc| { *doc = m; Ok(()) })?;
            }
            one.disk = Some(d);
        }
        // What is known here is the job as it is, whether or not it could be written.
        one.job = j.clone();
        match &mut one.disk { Some(d) => d.change(|doc| { write(doc, j); Ok(()) }), None => Ok(()) }
    }
    /// Only what is known of it goes. What it made stays in its folder.
    pub fn forget(&mut self, id: &str) -> Result<(), Trouble> {
        let Some(i) = self.all.iter().position(|o| o.job.id == id) else { return Ok(()) };
        for d in &mut self.old {
            if is_it(d.doc(), id) && !in_old(d.doc()).any(|j| !is_it(j, id)) { remove(d.path())?; continue; }
            d.change(|doc| {
                for n in PLACES {
                    if !at_place(doc, n).iter().any(|j| is_it(j, id)) { continue; }
                    let left = match of(doc, n) { Json::List(l) => Json::List(l.iter().filter(|j| !is_it(j, id)).cloned().collect()), _ => Json::Null };
                    put(doc, n, left);
                }
                // It is the file itself, and others stand in it that are not forgotten.
                if is_it(doc, id) { for n in ["title", "goal"] { put(doc, n, Json::Null); } }
                Ok(())
            })?;
        }
        if let Some(d) = self.all.get(i).and_then(|o| o.disk.as_ref()) { remove(d.path())?; }
        self.all.remove(i);
        Ok(())
    }
}
fn remove(p: &Path) -> Result<(), Trouble> { match std::fs::remove_file(p) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{} could not be removed: {e}", crate::disk::name(p))), _ => Ok(()) } }
