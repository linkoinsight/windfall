//! Big jobs, beside the person (docs/PROGRAM.md, section 5). Each is a talk of its own with an assistant that has all its own tools, and with hands on
//! a screen that nobody sees. What is written down of it stands in wf-keep at every step of its life, so that a restart takes it up again.
use crate::app::{App, JOB};
use crate::faces::{button, line, line_with};
use crate::kept;
use crate::flow::{Closed, How, In, Ms, Question, Who, Words as Said};
use crate::talk::{Id, Talk};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use wf_base::json::Json;
use wf_base::{log, text::one_line, time};
use wf_brain::Why;
use wf_keep::{Entry, Job, JobState, Jobs, Went};
use wf_ui::{Card, Face, Sign, TrayItem};
use wf_work::{Shown, ToWorker};

/// Makes the talk for a job in this folder, with its worker on a desktop of its own.
pub type Maker = Box<dyn Fn(Id, &Path) -> Option<Talk>>;

/// Neither needs the person's screen; more than two take the computer away from them.
const AT_ONCE: usize = 2;
const LINE: usize = 5;
/// So much of a plan is for the jobs. The rest is the person's.
const FULL: f64 = 0.8;
const TRIES: u32 = 5;
/// Nobody has said a word about it for so long: it stops, so that it does not eat the plan.
const LONG: Ms = 4 * 3_600_000;
const LOOKS: Ms = 20_000;
const HOUR: f64 = 3_600_000.0;
/// So long a worker has to write down what a job has changed. It says when it has, and it is heard of when it falls: this is for one that hangs.
const WRITES: Ms = 60_000;

struct AtWork {
    id: Id, job: String, talk: Talk,
    /// Since when nobody has said anything about it.
    since: Ms, falls: u32, /** Broken off: taken up again then. */ again: Option<Ms>, /** They know that there is something to look at. */ has_first: bool,
}
/// A job that is over, and whose worker still writes down what it has changed.
struct Writes { id: Id, job: String, talk: Talk, until: Ms, /** They are to be told how it ended. */ tells: bool }
pub struct Desk {
    pub jobs: Jobs, make: Maker, at: Vec<AtWork>, next: Id, looks_at: Ms, /** These may use what is left of the plan: the person has said so. */ let_through: HashSet<String>,
    writes: Vec<Writes>, /** Of these it is looked up beside what they have changed outside of their folders. */ looked_up: HashSet<String>,
    /// What they did on a screen and nobody can take back.
    stays: HashMap<String, Vec<Shown>>,
}

impl Desk {
    pub fn new(jobs: Jobs, make: Maker) -> Desk { Desk { jobs, make, at: Vec::new(), next: 0, looks_at: 0, let_through: HashSet::new(), writes: Vec::new(), looked_up: HashSet::new(), stays: HashMap::new() } }
    pub fn ids(&self) -> Vec<Id> { self.at.iter().map(|w| w.id).collect() }
    /// Something is done for it, or it is not known yet what was.
    pub fn works_at(&self, job: &str) -> bool { self.at.iter().any(|w| w.job == job) || !self.is_written(job) }
    fn is_written(&self, job: &str) -> bool { !self.writes.iter().any(|w| w.job == job) && !self.looked_up.contains(job) }
    /// Those that are worked at: under which names what they change is kept, and their folders.
    pub fn at_work(&self) -> Vec<(Vec<String>, PathBuf)> { self.jobs.all().into_iter().filter(|j| self.works_at(&j.id)).map(|j| (j.kept, j.folder)).collect() }
    /// What was kept of it has been put back.
    pub fn nothing_kept(&mut self, job: &str) { self.stays.remove(job); if let Some(mut j) = self.job(job) { j.kept.clear(); self.put(&j); } }
    /// What it did on a screen and nobody can take back.
    pub fn stays(&self, job: &str) -> Vec<Shown> { self.stays.get(job).cloned().unwrap_or_default() }
    pub fn talk(&mut self, id: Id) -> Option<&mut Talk> { self.at.iter_mut().find(|w| w.id == id).map(|w| &mut w.talk).or_else(|| self.writes.iter_mut().find(|w| w.id == id).map(|w| &mut w.talk)) }
    pub fn job(&self, id: &str) -> Option<Job> { self.jobs.all().into_iter().find(|j| j.id == id) }
    fn job_of(&self, id: Id) -> Option<Job> { self.at.iter().map(|w| (w.id, &w.job)).chain(self.writes.iter().map(|w| (w.id, &w.job))).find(|w| w.0 == id).and_then(|w| self.job(w.1)) }
    /// Windfall ends. What is given back hears when each of the workers has gone.
    pub fn end(&mut self) -> Vec<Receiver<()>> { self.at.iter_mut().map(|w| &mut w.talk).chain(self.writes.iter_mut().map(|w| &mut w.talk)).filter_map(|t| t.hands.end()).collect() }
    /// What is being worked at, for the icon.
    pub fn title(&self) -> Option<String> { self.at.first().and_then(|w| self.job(&w.job)).map(|j| j.title) }
    pub fn tell(&mut self, m: &ToWorker) { for w in &mut self.at { w.talk.hands.send(m); } }
    pub fn due(&self) -> Option<Ms> {
        let rests = self.jobs.all().iter().any(|j| matches!(j.state, JobState::Rests | JobState::Waits));
        self.at.iter().flat_map(|w| [w.talk.flow.due(), w.again]).chain(self.writes.iter().map(|w| Some(w.until))).chain([(rests || !self.at.is_empty()).then_some(self.looks_at)]).flatten().min()
    }
    fn put(&mut self, j: &Job) { if let Err(e) = self.jobs.put(j) { log::note("jobs", e); } }
    /// The one they mean by this name: the one that goes on before one that is over, and the latest of those.
    fn named(&self, title: &str) -> Option<Job> {
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let (all, t) = (self.jobs.all(), plain(title));
        let of = |live: bool| all.iter().rev().find(|j| plain(&j.title) == t && is_live(j) == live).cloned();
        of(true).or_else(|| of(false))
    }
    /// In a few lines for the one who talks with the person. Nothing when there is nothing.
    pub fn about(&self) -> String {
        let now = time::now();
        let mut t = String::new();
        for j in self.jobs.all().iter().filter(|j| is_live(j) || j.ended > now - 24.0 * HOUR) {
            let at = self.at.iter().find(|w| w.job == j.id);
            let how = match j.state { JobState::Works => "goes on", JobState::Waits => "waits for its turn", JobState::Rests => "rests until the plan gives more", JobState::Done => "finished", JobState::Stopped => "stopped", JobState::Failed => "could not go on", JobState::Cut => "broke off" };
            let latest = at.and_then(|w| w.talk.flow.live.as_ref()).and_then(|r| r.doing.clone().or_else(|| r.acts.last().map(|a| a.what.clone()))).unwrap_or_else(|| j.answer.clone());
            t.push_str(&format!("\n- \"{}\" {how}, in {}{}", j.title, j.folder.display(), if latest.trim().is_empty() { String::new() } else { format!(": {}", one_line(&latest, 200)) }));
        }
        if t.is_empty() { t } else { format!("Jobs beside them:{t}") }
    }
}
fn is_live(j: &Job) -> bool { matches!(j.state, JobState::Works | JobState::Waits | JobState::Rests) }

/// The one thing there is to look at, when it is one: what lies in the folder itself and is no note.
fn made(folder: &Path) -> Option<(PathBuf, f64)> {
    let mut all = std::fs::read_dir(folder).ok()?.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let m = e.metadata().ok().filter(|m| m.is_file() && m.len() > 0)?;
        if name.starts_with(['.', '~']) || name == "notes.md" || name.ends_with(".tmp") { return None; }
        let changed = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as f64;
        Some((e.path(), changed))
    });
    let one = all.next()?;
    all.next().is_none().then_some(one)
}

// ---- what is asked of it

/// `job(title, goal)`, `job(title, {stop: true})` and `job()`.
pub fn asked(a: &mut App, with: &Json) -> Result<Json, String> {
    if with.get("list").is_true() { let t = a.desk.about(); return Ok(Json::Str(if t.is_empty() { "there are no jobs".into() } else { t })); }
    let (title, goal) = (with.get("title").text(), with.get("goal").text());
    // The assistant has written the goal. What the person said themselves is told beside it, and only that is their word.
    let theirs = with.get("theirs").str().map(str::to_string);
    let there = a.desk.named(title);
    if with.get("stop").is_true() {
        let Some(j) = there.filter(is_live) else { return Err(format!("no job called \"{}\" goes on. {}", one_line(title, 60), a.desk.about())) };
        halt(a, &j.id, "");
        return Ok(Json::Str("stopped".into()));
    }
    if let Some(mut j) = there {
        if let Some(new) = &theirs {
            let so_far = std::iter::once(&j.goal).chain(&j.said).map(String::as_str).collect::<Vec<_>>().join("\n");
            let t = j.theirs.get_or_insert(so_far);
            if !t.contains(new.as_str()) { t.push('\n'); t.push_str(new); }
        }
        j.said.push(goal.into());
        a.desk.put(&j);
        let now = a.now();
        if let Some(w) = a.desk.at.iter_mut().find(|w| w.job == j.id) {
            w.since = now;
            if let Some(t) = &j.theirs { w.talk.flow.theirs_are(t); }
            let (id, is_told) = (w.id, w.talk.flow.tell(goal));
            if !is_told { a.take(id, In::Do(Said { text: goal.into(), theirs: j.theirs.clone(), who: Who::Job, ..Said::default() })); }
            return Ok(Json::Str("told".into()));
        }
        if !is_live(&j) { j.state = JobState::Waits; a.desk.put(&j); }
        return Ok(Json::Str(begin_next(a, &j.id)));
    }
    let waiting = a.desk.jobs.all().iter().filter(|j| j.state == JobState::Waits).count();
    if waiting >= LINE { return Err(format!("{waiting} jobs wait already, and no more can. Ask the person which to leave out. {}", a.desk.about())); }
    let mut j = a.desk.jobs.begin(title, goal)?;
    if theirs.is_some() { j.theirs = theirs; a.desk.put(&j); }
    Ok(Json::Str(begin_next(a, &j.id)))
}
/// Begins what can be begun, and says how it stands with this one.
fn begin_next(a: &mut App, id: &str) -> String {
    next(a);
    let Some(j) = a.desk.job(id) else { return String::new() };
    let key = match j.state { JobState::Works => "job.begun", JobState::Waits => "job.queued", _ => return "it cannot begin now".into() };
    a.body.show(line(Sign::Time, a.words.say(key, &[("title", &j.title)])));
    match j.state { JobState::Works => format!("begun, in {}", j.folder.display()), _ => "it waits for its turn".into() }
}

/// Which limit is nearly used up, and when it gives more.
fn is_full(a: &App) -> Option<f64> {
    a.limits.iter().filter(|l| l.is_over || l.used >= FULL).map(|l| l.until.unwrap_or(time::now() + HOUR)).filter(|u| *u > time::now()).reduce(f64::max)
}
/// The next in line, while there is room for it. None while something is taken back: it might read, or change, what is on its way.
pub fn next(a: &mut App) {
    loop {
        if a.desk.at.len() >= AT_ONCE || a.me.start.is_none() || a.takes_back() { return; }
        let full = is_full(a).is_some();
        let Some(j) = a.desk.jobs.all().into_iter().find(|j| j.state == JobState::Waits && (!full || a.desk.let_through.contains(&j.id))) else { return };
        if !go(a, j) { return; }
    }
}
fn go(a: &mut App, mut j: Job) -> bool {
    let Some(kin) = a.me.start.as_ref().map(|s| s.kin.clone()) else { return false };
    a.desk.next += 1;
    let id = a.desk.next;
    let _ = std::fs::create_dir_all(j.folder.join("work"));
    let Some(mut t) = (a.desk.make)(id, &j.folder) else {
        (j.state, j.why, j.ended) = (JobState::Failed, "no screen of its own could be made".into(), time::now());
        a.desk.put(&j);
        tell(a, j);
        return true;
    };
    let mut s = a.start_of(kin, Some(&j.folder));
    // A talk belongs to the assistant it was had with.
    let session = j.session.as_deref().and_then(|s| s.split_once(':')).filter(|(k, _)| *k == s.kin.id).map(|(_, s)| s.to_string());
    let is_first = j.ended == 0.0 && j.said.is_empty() && j.latest.is_empty();
    s.session.clone_from(&session);
    t.start = Some(s);
    t.flow.ways.mode.clone_from(&a.me.flow.ways.mode);
    t.hands.send(&a.settings_for_a_worker());
    let mut text = j.goal.clone();
    if !is_first {
        text = format!("Go on with this job. It was begun before and broke off, or the person wants more of it: read NOTES.md and look at what there is in the folder before you do anything.\n\nThe job:\n{}", j.goal);
        for s in &j.said { text.push_str(&format!("\n\nThe person said later:\n{s}")); }
    }
    (j.state, j.why, j.until, j.is_told, j.latest) = (JobState::Works, String::new(), 0.0, false, "begun".into());
    a.desk.put(&j);
    let j_theirs = j.theirs.take();
    a.desk.at.push(AtWork { id, job: j.id, talk: t, since: a.now(), falls: 0, again: None, has_first: false });
    a.take(id, In::Do(Said { text, theirs: j_theirs, who: Who::Job, ..Said::default() }));
    true
}
/// It is not worked at any more. What it is now stands in `j`. `tells`: they hear how it ended, as soon as it is known what it has changed.
fn end(a: &mut App, j: &Job, tells: bool) {
    let was = a.desk.at.iter().position(|w| w.job == j.id).map(|i| a.desk.at.remove(i));
    a.desk.put(j);
    let went = match j.state { JobState::Done => Some(Went::Well), JobState::Stopped => Some(Went::Stopped), JobState::Failed => Some(Went::Badly), _ => None };
    if let Some(went) = went {
        // It stands among what was done, and can be taken back from there.
        let e = Entry { at: j.ended, said: j.title.clone(), answer: j.answer.clone(), went, kept: (!j.kept.is_empty()).then(|| j.kept.join(",")), request: format!("{JOB}{}", j.id), all_ms: (j.ended - j.begun).clamp(0.0, 4e9) as u32, ..Entry::default() };
        if let Err(e) = a.kept.activity.add(e) { log::note("keep", e); }
    }
    match was {
        // It was told that this is over, and says what it has kept: only then is it all there.
        Some(mut w) if w.talk.flow.writes_down(None) => {
            w.talk.end_brain();
            let until = a.now() + WRITES;
            a.desk.writes.push(Writes { id: w.id, job: w.job, talk: w.talk, until, tells });
        }
        // One that rests is gone on with: what it has changed is looked at when it is over.
        _ if went.is_none() => {}
        _ => look_up(a, &j.id, tells),
    }
}
/// The worker has written down what this one has changed, or never will.
fn written(a: &mut App, id: Id) { if let Some(i) = a.desk.writes.iter().position(|w| w.id == id) { let w = a.desk.writes.remove(i); look_up(a, &w.job, w.tells); } }
/// The worker has gone. True when all it still had to do was to write that down.
pub fn has_gone(a: &mut App, id: Id) -> bool { let is = a.desk.writes.iter().any(|w| w.id == id); written(a, id); is }
/// What the job has changed outside of its folder is what can be taken back of it. What it made in there is its work, and stays.
fn look_up(a: &mut App, job: &str, tells: bool) {
    let Some(j) = a.desk.job(job) else { return };
    if j.kept.is_empty() { if tells { tell(a, j); } return; }
    a.desk.looked_up.insert(j.id.clone());
    let (ids, folder) = (j.kept, j.folder);
    a.beside_kept(move |undo| { let out = kept::outside(undo, &ids, &folder).0; (ids, out) }, move |a, (ids, out)| {
        a.desk.looked_up.remove(&j.id);
        let Some(mut j) = a.desk.job(&j.id) else { return };
        // It may have been gone on with meanwhile, and what it keeps now is not among those.
        j.kept.retain(|k| !ids.contains(k) || out.contains(k));
        a.desk.put(&j);
        let request = format!("{JOB}{}", j.id);
        let _ = if j.kept.is_empty() { a.kept.activity.not_kept(&request) } else { a.kept.activity.set_kept(&request, &j.kept.join(",")) };
        if tells && !is_live(&j) { tell(a, j); }
        a.renew_window();
    });
}
/// Something of the person's is kept while it is worked at, or it came to nothing.
pub fn keeping(a: &mut App, id: Id, kept: String, is: bool) {
    let Some(mut j) = a.desk.job_of(id) else { return };
    j.kept.retain(|k| *k != kept);
    if is { j.kept.push(kept); }
    a.desk.put(&j);
}
/// The worker has said what it kept of one request of the job, and what of it stays on the screen.
pub fn kept(a: &mut App, id: Id, kept: Option<String>, changes: u32, stays: Vec<Shown>) {
    if let Some(k) = kept.filter(|_| changes == 0) { keeping(a, id, k, false); }
    if let Some(j) = a.desk.job_of(id).filter(|_| !stays.is_empty()) { a.desk.stays.entry(j.id).or_default().extend(stays); }
    if a.desk.writes.iter().any(|w| w.id == id && !w.talk.flow.writes_down(None)) { written(a, id); }
}

fn rest(a: &mut App, mut j: Job, until: f64) {
    (j.state, j.until) = (JobState::Rests, until);
    // In the middle of something it is stopped as by them, so that its worker says what it has kept until then.
    if let Some(id) = a.desk.at.iter().find(|w| w.job == j.id && w.talk.flow.live.is_some()).map(|w| w.id) { a.take(id, In::Stop); }
    end(a, &j, false);
    let text = a.words.say("job.resting", &[("time", &a.clock(until))]);
    a.body.show(line_with(Sign::Paused, text, button(format!("job:go:{}", j.id), a.say("button.now")), 20.0));
}
/// `why` is one of the texts for a stop that was not theirs.
fn halt(a: &mut App, job: &str, why: &str) {
    let Some(mut j) = a.desk.job(job) else { return };
    (j.state, j.ended, j.is_told) = (JobState::Stopped, time::now(), why.is_empty());
    j.why = why.into();
    if let Some(id) = a.desk.at.iter().find(|w| w.job == job).map(|w| w.id) { a.take(id, In::Stop); }
    end(a, &j, !why.is_empty());
}

// ---- what comes of it

pub fn closed(a: &mut App, id: Id, c: Closed) {
    let now = a.now();
    let Some(mut j) = a.desk.job_of(id) else { return };
    let Some(w) = a.desk.at.iter_mut().find(|w| w.id == id) else { return };
    // What was said meanwhile has begun already.
    if w.talk.flow.live.is_some() { return; }
    match c.how {
        How::Well | How::Unsure => { (j.state, j.answer, j.ended) = (JobState::Done, c.answer, time::now()); end(a, &j, true); }
        How::Stopped | How::TookOver | How::Replaced => {}
        How::NoAssistant(Why::PlanUsedUp) => { let until = is_full(a).unwrap_or(time::now() + HOUR); rest(a, j, until) }
        How::NoAssistant(why @ (Why::SignedOut | Why::NotThere | Why::Refused)) => { (j.state, j.why, j.ended) = (JobState::Failed, format!("{why:?}"), time::now()); end(a, &j, true); }
        how => {
            w.falls += 1;
            if w.falls <= TRIES {
                // The talk may be what is wrong: from the second time on it begins anew and reads its notes.
                if w.falls > 1 { j.session = None; if let Some(s) = &mut w.talk.start { s.session = None; } }
                w.again = Some(now + (20_000 << (w.falls - 1)));
                a.desk.put(&j);
            } else { (j.state, j.why, j.ended) = (JobState::Failed, format!("{how:?}"), time::now()); end(a, &j, true); }
        }
    }
    next(a);
}
/// It can be gone on with under this name.
pub fn ready(a: &mut App, id: Id, session: Option<String>) {
    let Some(mut j) = a.desk.job_of(id) else { return };
    let kin = a.desk.at.iter().find(|w| w.id == id).and_then(|w| w.talk.start.as_ref()).map(|s| s.kin.id.clone()).unwrap_or_default();
    let is = session.map(|s| format!("{kin}:{s}"));
    if is.is_some() && j.session != is { j.session = is; a.desk.put(&j); }
}
/// Nobody was there to say yes. It has gone on without it, and they hear of it when they come.
pub fn unanswered(a: &mut App, id: Id, q: &Question) {
    let title = a.desk.job_of(id).map(|j| j.title).unwrap_or_else(|| a.me.flow.live.as_ref().map(|r| one_line(&r.words.text, 60)).unwrap_or_default());
    let about = if q.asked.what == "ask" { q.asked.with.get("question").text().to_string() } else { q.asked.question().title(|k, v| a.words.say(k, v)) };
    let text = format!("{title}: {about} {}", a.say("later.needs_you"));
    a.tell_later(text);
}
/// How much of the plan is used has changed.
pub fn plan(a: &mut App) {
    let Some(until) = is_full(a) else { return next(a) };
    let working: Vec<String> = a.desk.at.iter().map(|w| w.job.clone()).filter(|j| !a.desk.let_through.contains(j)).collect();
    for id in working { if let Some(j) = a.desk.job(&id) { rest(a, j, until); } }
}

pub fn look(a: &mut App, now: Ms) {
    let due: Vec<Id> = a.desk.at.iter().filter(|w| w.talk.flow.due().is_some_and(|d| d <= now)).map(|w| w.id).collect();
    for id in due { a.take(id, In::Time); }
    let silent: Vec<Id> = a.desk.writes.iter().filter(|w| w.until <= now).map(|w| w.id).collect();
    for id in silent { written(a, id); }
    let again: Vec<Id> = a.desk.at.iter_mut().filter_map(|w| w.again.take_if(|t| *t <= now).map(|_| w.id)).collect();
    for id in again { a.take(id, In::GoOn); }
    if a.desk.looks_at > now { return; }
    a.desk.looks_at = now + LOOKS;
    for mut j in a.desk.jobs.all() { if j.state == JobState::Rests && j.until <= time::now() { j.state = JobState::Waits; a.desk.put(&j); } }
    let long: Vec<String> = a.desk.at.iter().filter(|w| w.since + LONG <= now).map(|w| w.job.clone()).collect();
    for id in long { halt(a, &id, "job.long"); }
    // A first whole version that nothing has written in for a while, while it still goes on.
    let mut first = Vec::new();
    for w in &mut a.desk.at {
        let Some(folder) = a.desk.jobs.all().into_iter().find(|j| j.id == w.job && !w.has_first).map(|j| j.folder) else { continue };
        if made(&folder).is_some_and(|(_, t)| t + LOOKS as f64 <= time::now()) { w.has_first = true; first.push(w.job.clone()); }
    }
    if let Some(id) = first.pop() && a.is_here() { a.body.show(line_with(Sign::Time, a.say("job.first"), button(format!("job:open:{id}"), a.say("button.open")), 30.0)); }
    next(a);
}
/// After a start: what was cut off is taken up again, unless it has lain for a day. Then they are asked.
pub fn take_up(a: &mut App) {
    let now = time::now();
    for mut j in a.desk.jobs.all() {
        if j.state == JobState::Cut {
            let is_fresh = now - j.begun < 24.0 * HOUR;
            (j.state, j.ended) = if is_fresh { (JobState::Waits, 0.0) } else { (JobState::Stopped, now) };
            if j.latest.is_empty() { j.latest = "begun".into(); }
            a.desk.put(&j);
            let (key, b) = if is_fresh { ("job.resumed", "stop") } else { ("job.old", "go") };
            let text = a.words.say(key, &[("title", &j.title)]);
            let what = a.say(if is_fresh { "button.stop" } else { "button.go_on" });
            a.body.show(line_with(Sign::Time, text, button(format!("job:{b}:{}", j.id), what), 20.0));
        }
    }
    next(a);
}

// ---- telling

/// How it ended: when somebody is there, else when they come.
fn tell(a: &mut App, mut j: Job) {
    if !a.is_here() { return; }
    j.is_told = true;
    a.desk.put(&j);
    let id = &j.id;
    let say = |k: &str| a.words.say(k, &[("title", &j.title)]);
    let mut c = Card { seconds: 60.0, ..Card::default() };
    match j.state {
        JobState::Done => {
            (c.title, c.text) = (say("job.done"), j.answer.clone());
            c.buttons.push(button(format!("job:open:{id}"), a.say("button.open")));
        }
        JobState::Stopped => { (c.title, c.text) = (say("job.stopped"), if j.why.is_empty() { String::new() } else { a.say(&j.why) }); c.buttons.push(button(format!("job:go:{id}"), a.say("button.go_on"))); }
        _ => {
            c.title = say("job.failed");
            let m = a.mind();
            let why = match j.why.as_str() { "SignedOut" => Why::SignedOut, "NotThere" => Why::NotThere, "Refused" => Why::Refused, _ => Why::Other };
            if let Face::Line { text, button: b, .. } = crate::faces::trouble(&a.words, why, &m) { c.text = text; c.buttons.extend(b.filter(|b| b.id != "go_on")); }
            c.buttons.push(button(format!("job:go:{id}"), a.say("button.again")));
            c.text.push_str(&format!("\n\n{}", a.say("job.kept")));
        }
    }
    if let Some(b) = c.buttons.first_mut() { b.is_first = true; }
    a.me.news.push(format!("The job \"{}\" has ended ({:?}): {}", j.title, j.state, one_line(&j.answer, 400)));
    if j.kept.is_empty() { return a.body.show(Face::Card(c)); }
    a.beside_kept(move |undo| (kept::outside(undo, &j.kept, &j.folder), j.id), move |a, ((out, files), id)| {
        if files > 0 { c.text.push_str(&format!("{}{}", if c.text.is_empty() { "" } else { "\n\n" }, a.words.say("job.files", &[("n", &files.to_string())]))); }
        if !out.is_empty() { c.buttons.push(button(format!("undo:{JOB}{id}"), a.say("button.undo"))); }
        a.body.show(Face::Card(c));
    });
}
/// Somebody is there again.
pub fn tell_what_is_untold(a: &mut App) {
    let new: Vec<Job> = a.desk.jobs.all().into_iter().filter(|j| !j.is_told && a.desk.is_written(&j.id) && matches!(j.state, JobState::Done | JobState::Failed | JobState::Stopped) && j.ended > time::now() - 7.0 * 24.0 * HOUR).collect();
    for j in new { tell(a, j); }
}
/// Everything that is worked at or waits. True when there was something.
pub fn stop(a: &mut App) -> bool {
    let live: Vec<Job> = a.desk.jobs.all().into_iter().filter(is_live).collect();
    for j in &live { halt(a, &j.id, ""); }
    let Some(j) = live.first() else { return false };
    let mut text = a.words.say("job.stopped", &[("title", &j.title)]);
    if live.len() > 1 { text.push_str(&format!(" {}", a.words.say("job.stopped.rest", &[("n", &(live.len() - 1).to_string())]))); }
    a.body.show(line_with(Sign::Paused, text, button(format!("job:go:{}", j.id), a.say("button.go_on")), 20.0));
    true
}
/// "stop:<id>", "go:<id>", "open:<id>", "drop:<id>".
pub fn pressed(a: &mut App, what: &str) {
    let (what, id) = what.split_once(':').unwrap_or((what, ""));
    let Some(mut j) = a.desk.job(id) else { return };
    match what {
        "open" => { let at = made(&j.folder).map_or(j.folder, |m| m.0); a.body.open(&at.display().to_string()); }
        "stop" | "drop" => { halt(a, id, ""); a.body.show(line_with(Sign::Paused, a.words.say("job.stopped", &[("title", &j.title)]), button(format!("job:go:{id}"), a.say("button.go_on")), 20.0)); next(a); }
        "go" => {
            // Said by them, so also past what is kept for them.
            a.desk.let_through.insert(id.into());
            if j.state != JobState::Works { (j.state, j.ended) = (JobState::Waits, 0.0); if j.latest.is_empty() { j.latest = "begun".into(); } a.desk.put(&j); }
            let text = a.words.say("job.resumed", &[("title", &j.title)]);
            a.body.show(line(Sign::Time, text));
            next(a);
        }
        _ => {}
    }
}
pub fn tray(a: &App) -> Vec<TrayItem> {
    let now = time::now();
    let item = |id: String, key: &str, j: &Job| TrayItem { id, text: a.words.say(key, &[("title", &one_line(&j.title, 40))]), ..TrayItem::default() };
    let mut out = Vec::new();
    for j in a.desk.jobs.all() {
        match j.state {
            JobState::Works => out.push(item(format!("job:stop:{}", j.id), "job.stop", &j)),
            JobState::Rests => { out.push(item(format!("job:go:{}", j.id), "job.start", &j)); out.push(item(format!("job:stop:{}", j.id), "job.stop", &j)); }
            JobState::Waits => out.push(item(format!("job:drop:{}", j.id), "job.drop", &j)),
            JobState::Done if j.ended > now - 24.0 * HOUR => out.push(item(format!("job:open:{}", j.id), "job.open", &j)),
            _ => {}
        }
    }
    out
}
