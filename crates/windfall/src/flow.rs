//! The life of one request, from the first word to its end (docs/PROGRAM.md, section 2). Happenings go in, orders come out: nothing in here looks
//! at a clock, a screen, an assistant or a worker, so every order in which things can happen is tried in the tests.
//!
//! Two things live side by side and are kept apart: the **request** (what the person wants) and the assistant's **turn** (whether it is still busy
//! with something). A new request may stand there while the turn of the one before it is still ending; it is sent when that has ended.
use std::collections::VecDeque;
use wf_base::json::Json;
use wf_brain::{Event, Part, StepState, Why};
use wf_keep::Fit;
use wf_words::{Answer, Meant};
use wf_work::{Asked, FromWorker, Given, Left, Look, Piece, Shown, ToWorker};

/// Milliseconds, from any beginning.
pub type Ms = u64;

/// How long the assistant has to end a turn it was told to end, and a worker to end a script.
/// Enough to read twenty articles on one site, and too few for a letter or a list.
const MAY_GO_OUT: usize = 1200;
const ENDS: Ms = 1500;
/// How long a worker with nothing else to do has to say what is on the screen.
const SEES: Ms = 3000;
/// Everything a script can call has an end of its own, the longest a command (ten minutes). A worker that is silent for longer hangs.
const HANGS: Ms = 900_000;
/// Nobody answers a question for so long: then it is no.
const ANSWERS: Ms = 60_000;
/// Not a sign from the assistant for so long, with nothing of ours that it waits for: it hangs.
const SILENT: Ms = 90_000;
/// Falls of the assistant or the worker in one request before the person is told.
const FALLS: u8 = 2;
/// A yes is for a question that has been there for so long: what was on its way already when it came up is for something else.
const READ_PRESS: Ms = 600;
const READ_VOICE: Ms = 300;
/// A yes that was heard counts from here.
const SURE: f32 = 0.6;
/// So long has a worker to leave off taking something back when the person says stop, and so long when nobody says anything: a hundred thousand files on a
/// slow stick take their time.
const LEAVES_OFF: Ms = 10_000;
const TAKES_BACK: Ms = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Who { #[default] Person, Job, Later, /** Another program at the door: its script is run as it is, and no assistant is asked. */ Other }
impl Who { fn name(self) -> &'static str { match self { Who::Person => "person", Who::Job => "job", Who::Later => "later", Who::Other => "app" } } }

/// Said to an assistant that wants to change something outside of its job's folder with a tool of its own, or to run what nobody can be sure about: ours
/// reads what a command runs before it judges it, and keeps a copy of what is changed, so that the person need not be asked.
const WITH_OURS: &str = "Not done: your own tools are for what stays inside the folder of this job and is harmless for certain. Do this with a script (run, write, move, remove and so on): what those change is kept and can be taken back.";
/// What kind of step this is, whatever the assistant calls it: "bash" is a command as "run" is. One that is only called "other", or belongs to a service,
/// goes by the name of the tool ("MultiEdit", "mcp__files__move_file").
fn own_kind(act: &wf_safe::Act) -> &'static str {
    let wf_safe::Act::OwnStep { kind, title, .. } = act else { return "" };
    let tool = title.rsplit("__").next().unwrap_or(title).trim();
    match wf_safe::own_kind(kind) { "own.other" if !tool.contains(char::is_whitespace) => wf_safe::own_kind(tool), k => k }
}
/// Whether a step with the assistant's own tools changes something outside of this folder, or may do so.
fn leaves(folder: &std::path::Path, act: &wf_safe::Act) -> bool {
    let wf_safe::Act::OwnStep { title, shown, .. } = act else { return false };
    let of = |names: &[&str]| shown.iter().filter(|(n, _)| names.iter().any(|x| n.eq_ignore_ascii_case(x))).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    // Git's own way to write "C:\\x".
    let windows = |t: &str| { let b = t.as_bytes(); let mut out = String::with_capacity(t.len()); let mut at = 0; for i in 0..b.len() { if b[i] == b'/' && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) && b.get(i + 2) == Some(&b'/') && (i == 0 || b" '\"=(;&|>".contains(&b[i - 1])) { out.push_str(&t[at..i]); out.push(char::from(b[i + 1])); out.push(':'); at = i + 2; } } out.push_str(&t[at..]); out };
    // A program outside is no exception: it may be what is written over, and ours runs one just as well.
    let is_out = |line: &str| wf_files::named_in(&windows(line), Some(folder)).iter().any(|p| !wf_files::is_within(p, folder));
    let is_path_out = |p: &str| is_out(&format!("\"{}\"", p.replace('"', "")));
    match own_kind(act) {
        "own.execute" => {
            let line = of(&["command", "cmd", "script", "code"]).first().map_or_else(|| title.clone(), |l| l.to_string());
            let f = wf_safe::command(&line, &[]);
            !f.is_read && if f.is_sure && !f.changes.is_empty() { f.changes.iter().any(|c| is_path_out(c)) } else { is_out(&line) }
        }
        "own.edit" | "own.delete" | "own.move" => {
            let named = of(&["path", "file", "file_path", "filepath", "filename", "file_name", "abs_path", "absolute_path", "relative_path", "relative_workspace_path", "notebook_path", "target", "target_file", "target_path", "from", "source", "src", "old_path", "to", "destination", "new_path", "newpath", "dest", "dst", "grantRoot"]);
            if named.is_empty() { is_out(title) || of(&["changes", "fileChanges"]).iter().any(|t| is_out(t)) } else { named.into_iter().any(is_path_out) }
        }
        _ => false,
    }
}

/// Something to be done.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Words { pub text: String, /** What of it is the person's own word, when that is not all of it: the goal of a job and what is done another day were written by the assistant. */ pub theirs: Option<String>, pub who: Who, /** For [`Who::Other`]. */ pub script: Option<String>, /** Who is waiting for the answer: given back in [`Out::Closed`]. */ pub call: u64 }

impl Words { pub fn theirs(&self) -> &str { self.theirs.as_deref().unwrap_or(&self.text) } }

#[derive(Debug, Clone)]
pub enum In {
    Speaks, Maybe(String), GoesOn, Whole { text: String, sure: f32 },
    /// Written, arranged for now, or from the door.
    Do(Words),
    /// The one who waited for it has gone.
    NoLonger(u64),
    Stop, /** What was said until now is behind them: the next words begin a new talk. */ Afresh, TookOver, /** The person's hand has let go again: what waits may go on. */ CameBack, GoOn,
    /// Something is being taken back, under this name of the event that stops it; None when that is over. Until then nothing is begun and nobody loses
    /// patience with the worker: cut off in the middle, some of it would be back and some not. What is said meanwhile waits.
    Undoing(Option<String>),
    /// What was pressed on the leaf, with the number the question had.
    Pressed { question: u64, reply: Json },
    /// The app has done what a script asked it to do.
    AppDid { ask: u64, with: Json },
    Brain(Event),
    Worker(FromWorker),
    WorkerGone,
    /// Nothing else has happened, and something is due.
    Time,
}

/// What the assistant is told, for the app to put into words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Brief {
    pub said: String, pub who: Who,
    /// What the window in front holds, and a picture of it.
    pub screen: String, pub picture: Option<Vec<u8>>,
    /// A script that was right for these words before: it may be answered with kept().
    pub kept: Option<String>,
    /// What was done before it broke off, or by a script that stopped: never to be done again.
    pub done: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How { Well, /** Done, and something in it could not be seen. */ Unsure, Stopped, TookOver, /** Another request took its place before it did anything. */ Replaced, NoAssistant(Why), Fell }
#[derive(Debug, Clone, PartialEq)]
pub struct Closed { pub request: String, pub words: Words, pub how: How, pub answer: String, pub acts: Vec<Act>, pub parts: Vec<Piece>, /** The scripts that went well, for "save that as …". */ pub scripts: Vec<String>, /** Something of it can be taken back. */ pub can_undo: bool, pub reflex: Option<String>, pub first_ms: Option<Ms>, pub all_ms: Ms }
#[derive(Debug, Clone, PartialEq)]
pub struct Act { pub what: String, pub seen: Seen, /** For the person; as it stands in `on` when `act` is empty. */ pub shown: Shown }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen { Yes, Nothing, Unknown }

#[derive(Debug, Clone)]
pub enum Out {
    Send(Brief), Answer { id: String, parts: Vec<Piece>, last: bool }, Allow { id: String, yes: bool, /** What it is told instead of "the person said no". */ why: String },
    /// The turn has to end; [`Event::Over`] tells when it has.
    EndTurn,
    /// The assistant hangs or has gone: a new one, told what was said last.
    NewBrain,
    Work(ToWorker),
    /// Sets the event that stops everything done for this request.
    StopWork(String),
    /// The worker hangs or has gone: a new one, with its settings.
    NewWorker,
    /// Only the app can do it: "remember", "later", "job", "learn", "show" … Comes back as [`In::AppDid`].
    ForApp { ask: u64, asked: Asked },
    Say(String, /** Also when answers are not read to them. */ bool), Point(i32, i32),
    /// That was a yes, and not enough of one.
    Remind,
    /// A few words that mean something to Windfall itself, and nothing is in their way.
    Meant(Meant),
    /// A reflex was used, and went well or not.
    Went { reflex: String, well: bool },
    Keeping { request: String, id: String }, Kept { request: String, id: Option<String>, changes: u32, lasting: Vec<Shown>, windows: Vec<Shown> }, Undone { n: u64, back: Vec<String>, not: Vec<Left> },
    Closed(Box<Closed>),
    /// Nobody answered in time.
    Unanswered(Question),
    Told(Event),
    /// What is on the screen while they speak: the names there are likely to be said.
    Saw(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Question { pub n: u64, pub from: From, pub asked: Asked, /** A press is needed, or a yes with this number, which stands on the card: whoever says it can see the card, and a film cannot. */ pub press: bool, pub number: Option<u32>, since: Ms, until: Ms }
impl Question {
    /// Whether a yes with this number is enough.
    pub fn takes(&self, number: Option<u32>) -> bool { !self.press || (self.number.is_some() && self.number == number) }
}
#[cfg(test)]
impl Question { pub fn pretend(asked: Asked) -> Question { Question { n: 1, from: From::Brain(String::new()), press: false, number: None, asked, since: 0, until: 0 } } }
#[derive(Debug, Clone, PartialEq)]
pub enum From { /** The number of the worker's own question. */ Script { script: u64, ask: u64 }, /** The assistant, about a tool of its own. */ Brain(String) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn { None, Open, Ending { until: Ms } }

struct Script {
    n: u64,
    /// The assistant's name for it. None: a reflex, or one from the door.
    id: Option<String>,
    text: String,
    /// The worker has begun it; the assistant has written its end; it has been answered.
    begun: bool, ended: bool, answered: bool,
    /// What came of it, and whether done() was in it; whether nothing went wrong.
    over: Option<(Vec<Piece>, bool)>, well: bool,
    /// The worker fell in it: what is still written of it goes nowhere.
    lost: bool,
    /// The reflex it is.
    reflex: Option<String>,
}
impl Script { fn new(n: u64, id: Option<String>) -> Script { Script { n, id, text: String::new(), begun: false, ended: false, answered: false, over: None, well: false, lost: false, reflex: None } } }

pub struct Request {
    pub id: String, pub words: Words,
    /// They have finished speaking, and it is these words.
    pub is_sure: bool,
    see: Option<u64>, /** What it is told from. */ since: String, seen: Option<(u64, String, Option<Vec<u8>>)>, sent: bool,
    /// A proven reflex that waits for the end of the sentence, or runs.
    reflex: Option<Fit>, /** One on trial, shown to the assistant. */ offered: Option<Fit>, /** And used by it. */ used: Option<String>,
    scripts: Vec<Script>,
    pub acts: Vec<Act>, pub doing: Option<String>, /** What the leaf shows of it: also what only looks and waits. */ pub shows: Option<Shown>,
    /// What was shown last and when it was done, and when it last had their screen: between two steps a second apart nothing is to jump.
    pub was: Option<(Shown, Ms)>, pub hands: Option<Ms>,
    /// The answer that is on the leaf already; true when something in it could not be seen.
    pub told: Option<(String, bool)>,
    /// What the assistant says in words, and what a script said meanwhile.
    pub says: String, pub remark: String,
    more: Vec<String>, done_before: String, falls: u8,
    /// The assistant's turn for it is over; something of it broke off, so that it has to be taken up again.
    is_said: bool, broke_off: bool,
    /// Things the assistant wants to do with tools of its own, held until the sentence is over; and whether the person said no to one.
    mays: Vec<(String, wf_safe::Act)>, refused: bool,
    /// Those that the person is asked about.
    own: Vec<(String, wf_safe::Act)>,
    /// How many letters that nobody can explain went to a site in the addresses the assistant asked for by itself.
    went_out: Vec<(String, usize)>,
    /// The gate for those tools, with what the person has said and what they answered. The worker has one of its own for the scripts.
    gate: wf_safe::Judge,
    /// Something of it can be taken back, as the worker said last.
    can_undo: bool,
    /// The worker that is there now has begun a script of it.
    is_there: bool,
    /// How many acts there were when the message began that is being carried out now.
    acts_before: usize,
    begun: Ms, first: Option<Ms>,
}

/// What was stopped in the middle, for "go on".
struct Broke { words: Words, done: String, scripts: Vec<u64> }

/// What is known outside of here about words.
pub trait Knows {
    fn meant(&self, said: &str) -> Option<Meant>;
    /// What was said to this question; asked before [`Knows::meant`]. One that is neither yes nor no is half an answer: the question stays.
    fn answer(&self, said: &str, q: &Question) -> Option<Answer>;
    fn reflex(&self, said: &str) -> Option<Fit>;
}

/// What stays the same for all requests of one talk or job.
#[derive(Debug, Clone, Default)]
pub struct Ways { pub talk: String, pub mode: String, pub folder: String, /** What the names of requests begin with: they are names of events in Windows, too. */ pub prefix: String,
    /// What the person's words begin with when they come in the middle of the work, with the answer to a script: other answers are texts from anywhere,
    /// and nothing in them can know it. New with every talk.
    pub mark: String }

pub struct Flow {
    pub ways: Ways,
    turn: Turn, pub live: Option<Request>, pub question: Option<Question>, behind: VecDeque<Question>,
    waiting: VecDeque<Words>, broke: Option<Broke>,
    /// Scripts the worker has and has not finished, and until when they have to be over once they were stopped.
    running: Vec<u64>, stopped: Vec<u64>, work_until: Option<Ms>,
    /// What the app does for a script: our number, the script, and the worker's own number.
    for_app: Vec<(u64, u64, u64)>,
    /// The person has taken over: what waits goes on waiting.
    is_held: bool,
    /// See [`In::Undoing`]. Until when the worker has to give a sign, and whether they have said "go on" meanwhile.
    undoing: Option<String>, undo_until: Ms, goes_on: bool,
    /// Requests that the worker still has to write down what was kept of, or say that it was nothing.
    writes: Vec<String>,
    /// The last answer was a question itself: then a bare yes or no is for the assistant.
    has_asked: bool,
    requests: u64, numbers: u64,
    /// As [`Given::since`].
    known: String, /** Told, and no sign yet that it was heard. */ may_know: Option<String>, /** The last of these that stays when a turn is cut. */ known_first: String, /** What came with the words of this turn, and whether a message of it was answered. */ known_turn: String, was_answered: bool,
    /// When the assistant gave a sign last, and the worker.
    sign: Ms, work_sign: Ms, now: Ms,
    /// When they began the sentence they are saying.
    spoke: Ms, out: Vec<Out>,
}

fn same(a: &str, b: &str) -> bool { let w = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>(); w(a) == w(b) }
fn text(p: impl Into<String>) -> Vec<Piece> { vec![Piece::Text(p.into())] }
fn is_kept(t: &str) -> bool { matches!(t.trim().trim_end_matches(';').trim_end(), "kept()") }
/// The assistant's own words for what it does with a tool of its own.
fn as_is(title: &str) -> Shown { Shown { act: String::new(), on: title.into(), more: 0 } }
fn may_be_kept(t: &str) -> bool { "kept()".starts_with(t.trim()) || is_kept(t) }

impl Flow {
    pub fn new(ways: Ways) -> Flow { Flow { ways, turn: Turn::None, live: None, question: None, behind: VecDeque::new(), waiting: VecDeque::new(), broke: None, running: Vec::new(), stopped: Vec::new(), work_until: None, for_app: Vec::new(), is_held: false, undoing: None, undo_until: 0, goes_on: false, writes: Vec::new(), has_asked: false, requests: 0, numbers: 0, known: String::new(), may_know: None, known_first: String::new(), known_turn: String::new(), was_answered: false, sign: 0, work_sign: 0, now: 0, spoke: 0, out: Vec::new() } }

    /// When [`In::Time`] is wanted, if nothing happens before.
    pub fn due(&self) -> Option<Ms> {
        let turn = match self.turn { Turn::Ending { until } => Some(until), Turn::Open if self.waits_for_it() => Some(self.sign + SILENT), _ => None };
        let looks = self.live.as_ref().and_then(|r| r.looks_until(self.now));
        [turn, looks, self.work_until, self.sees_until(), self.undoing.as_ref().map(|_| self.undo_until), self.question.as_ref().map(|q| q.until).filter(|u| *u != Ms::MAX)].into_iter().flatten().min()
    }
    pub fn is_idle(&self) -> bool { self.live.is_none() && self.waiting.is_empty() }
    /// The worker has not said yet what was kept of this request; None: of any.
    pub fn writes_down(&self, request: Option<&str>) -> bool { request.map_or(!self.writes.is_empty(), |r| self.writes.iter().any(|w| w == r)) }
    /// What the person has said about what goes on, all of it: only that counts as their word in what is told next.
    pub fn theirs_are(&mut self, t: &str) { if let Some(r) = &mut self.live { r.words.theirs = Some(t.into()); } }
    /// More about what goes on, from somebody who is not asked anything: it goes with the next answer, or begins the next request. False when nothing goes on.
    pub fn tell(&mut self, more: &str) -> bool { match &mut self.live { Some(r) if r.is_for_them() => { r.more.push(more.into()); true } _ => false } }
    /// The question with this number is on the screen from now on: only from here its time runs, and only from here a yes counts.
    /// `number` goes with the yes to one that needs a press, where somebody listens.
    pub fn is_shown(&mut self, n: u64, now: Ms, number: Option<u32>) { if let Some(q) = self.question.as_mut().filter(|q| q.n == n && q.since == Ms::MAX) { (q.since, q.number) = (now, number.filter(|_| q.press)); if !q.asked.with.get("waits").is_true() { q.until = now + ANSWERS; } } }
    /// Could "go on" mean something?
    pub fn can_go_on(&self) -> bool { self.live.is_none() && self.broke.is_some() }

    pub fn take(&mut self, now: Ms, i: In, k: &dyn Knows) -> Vec<Out> {
        self.now = now;
        match i {
            In::Speaks => { self.spoke = now; if self.running.is_empty() { self.work(ToWorker::GetReady) } }
            In::Maybe(t) => self.maybe(t, k),
            In::GoesOn => if self.live.as_ref().is_some_and(|r| !r.is_sure) { self.drop_live(How::Replaced) },
            In::Whole { text, sure } => self.whole(Words { text, ..Words::default() }, sure, k),
            // Written is the same as said, and as sure as a press.
            In::Do(w) if w.who == Who::Person && w.script.is_none() => { self.spoke = now.saturating_sub(READ_PRESS - READ_VOICE); self.whole(w, 1.0, k); }
            In::Do(w) => self.asked_for(w, k),
            In::NoLonger(call) => { self.waiting.retain(|w| w.call != call); if self.live.as_ref().is_some_and(|r| r.words.call == call) { self.drop_live(How::Stopped); } }
            In::Stop => self.stop(),
            In::Afresh => { self.drop_live(How::Stopped); (self.broke, self.has_asked) = (None, false); self.new_brain(); }
            In::TookOver => { self.is_held = true; self.drop_live(How::TookOver); }
            In::CameBack => self.is_held = false,
            In::GoOn if self.undoing.is_some() => self.goes_on = true,
            In::GoOn => self.goes_on(k),
            In::Undoing(Some(stop)) => (self.undoing, self.undo_until) = (Some(stop), now + TAKES_BACK),
            In::Undoing(None) => { self.undoing = None; (self.sign, self.work_sign) = (now, now); if std::mem::take(&mut self.goes_on) { self.goes_on(k); } }
            In::Pressed { question, reply } => if self.question.as_ref().is_some_and(|q| q.n == question && (now >= q.since.saturating_add(READ_PRESS) || matches!(reply.text(), "no" | wf_work::NOBODY))) { self.reply(reply) },
            In::AppDid { ask, with } => if let Some(i) = self.for_app.iter().position(|a| a.0 == ask) { let n = self.for_app.remove(i).2; self.work_sign = now; self.work(ToWorker::Answer { n, with }); },
            In::Brain(e) => self.brain(e, k),
            In::Worker(m) => self.worker(m, k),
            In::WorkerGone => self.worker_gone(k),
            In::Time => {}
        }
        self.look_at_the_clock(k);
        self.go_on(k);
        std::mem::take(&mut self.out)
    }

    fn stop(&mut self) {
        // Whoever waits at the door hears that it was stopped, too. What was arranged for now is still wanted.
        let (later, others): (VecDeque<Words>, VecDeque<Words>) = std::mem::take(&mut self.waiting).into_iter().partition(|w| w.who == Who::Later);
        self.waiting = later;
        for w in others { self.out.push(Out::Closed(Box::new(Closed { request: String::new(), words: w, how: How::Stopped, answer: String::new(), acts: Vec::new(), parts: Vec::new(), scripts: Vec::new(), can_undo: false, reflex: None, first_ms: None, all_ms: 0 }))); }
        self.drop_live(How::Stopped);
        // What is back by then stays back, and the rest may go another time.
        if let Some(name) = &self.undoing { self.out.push(Out::StopWork(name.clone())); self.undo_until = self.undo_until.min(self.now + LEAVES_OFF); }
    }
    fn goes_on(&mut self, k: &dyn Knows) { self.is_held = false; if self.live.is_none() && let Some(b) = self.broke.take() { self.begin(b.words, true, b.done, k); } }
    fn work(&mut self, m: ToWorker) { self.out.push(Out::Work(m)) }
    fn number(&mut self) -> u64 { self.numbers += 1; self.numbers }

    // ---- what is said

    fn maybe(&mut self, t: String, k: &dyn Knows) {
        let meant = k.meant(&t);
        if meant == Some(Meant::Stop) { return self.stop(); }
        match self.answered(&t, k) { Some(Answer { yes: Some(false), .. }) => return self.reply(Json::Str("no".into())), Some(_) => return, None => {} }
        match meant {
            // Understood when the sentence is over, and never sent to the assistant before.
            Some(Meant::Undo | Meant::UndoJob | Meant::Bye | Meant::Wrong | Meant::Thanks | Meant::Done) => return,
            Some(Meant::No) if !self.has_asked => return,
            _ => {}
        }
        // Only with empty hands: while something goes on, what is said waits for its end.
        if self.undoing.is_some() { return; }
        match &self.live { None => {} Some(r) if !r.is_sure => self.drop_live(How::Replaced), Some(_) => return }
        self.begin(Words { text: t, ..Words::default() }, false, String::new(), k);
    }

    /// What these words say to a question about leave. An open one takes any words, so nothing is an answer to it here.
    fn answered(&self, t: &str, k: &dyn Knows) -> Option<Answer> { self.question.as_ref().filter(|q| q.asked.what != "ask").and_then(|q| k.answer(t, q)) }

    fn whole(&mut self, w: Words, sure: f32, k: &dyn Knows) {
        let t = w.text.clone();
        let is_early = self.live.as_ref().is_some_and(|r| !r.is_sure);
        if t.trim().is_empty() { if is_early { self.drop_live(How::Replaced); } return; }
        let meant = k.meant(&t);
        if meant == Some(Meant::Stop) { return self.stop(); }
        let answer = self.answered(&t, k);
        let is_open = self.question.as_ref().is_some_and(|q| q.asked.what == "ask");
        if answer.is_none() {
            match meant {
                Some(m @ Meant::Undo) => { self.drop_live(How::Stopped); return self.out.push(Out::Meant(m)); }
                // That is about something else than what they are waiting for here.
                Some(m @ Meant::UndoJob) => { if is_early { self.drop_live(How::Replaced); } return self.out.push(Out::Meant(m)); }
                Some(m @ Meant::Wrong) if !is_open => { self.drop_live(How::Stopped); return self.out.push(Out::Meant(m)); }
                // The talk is over, and not what goes on: they may well say goodbye and go while it works. A question they leave behind is offered again.
                Some(m @ Meant::Bye) => { if is_early { self.drop_live(How::Replaced); } return self.out.push(Out::Meant(m)); }
                Some(m @ (Meant::Thanks | Meant::Done)) if !is_open => { if is_early { self.drop_live(How::Replaced); } return self.out.push(Out::Meant(m)); }
                // "No!" to what it is doing, or to nothing at all.
                Some(m @ Meant::No) if self.question.is_none() && !self.has_asked => { if is_early { self.drop_live(How::Replaced); } if self.live.is_some() { return self.drop_live(How::Stopped); } return self.out.push(Out::Meant(m)); }
                _ => {}
            }
        }
        if let Some(q) = &self.question {
            let is_for_it = self.spoke >= q.since.saturating_add(READ_VOICE);
            if q.asked.what == "ask" && is_for_it { return self.reply(Json::Str(t)); }
            let is_theirs = self.live.as_ref().is_some_and(|r| r.is_for_them());
            return match answer {
                Some(Answer { yes: Some(false), .. }) => self.reply(Json::Str("no".into())),
                Some(Answer { yes: Some(true), number }) if is_for_it && sure >= SURE && q.takes(number) => self.reply(Json::Str("yes".into())),
                // Begun before the question was there, heard badly, half an answer, or without the number: it goes on standing there, and makes itself seen.
                Some(a) => if a.yes == Some(true) && is_for_it { self.out.push(Out::Remind) },
                None if is_open && matches!(meant, Some(Meant::Yes | Meant::No | Meant::Thanks | Meant::Done)) => {}
                // It was not they who wanted what is asked about: what they say goes before it.
                None if !is_theirs => self.asked_for(w, k),
                None if !is_for_it => if let Some(r) = &mut self.live { r.hears(t); },
                // Anything else is no, and what they want instead.
                _ => { if let Some(r) = &mut self.live { r.hears(t); } self.reply(Json::Str("no".into())) }
            };
        }
        if is_early && self.live.as_ref().is_some_and(|r| same(&r.words.text, &t)) { return self.now_sure(); }
        if is_early { self.drop_live(How::Replaced); }
        self.asked_for(w, k);
    }

    /// Something that is known to be wanted.
    fn asked_for(&mut self, w: Words, k: &dyn Knows) {
        if w.who == Who::Person { self.is_held = false; }
        match &mut self.live {
            None if self.undoing.is_some() || w.who != Who::Person && self.is_held => self.waiting.push_back(w),
            None => self.begin(w, true, String::new(), k),
            // What is dictated is a script of its own, and never words for the assistant.
            Some(_) if w.who != Who::Person || w.script.is_some() => self.waiting.push_back(w),
            Some(r) if !r.is_sure => { self.drop_live(How::Replaced); self.begin(w, true, String::new(), k); }
            // With the next answer, or as the next request. Never in the middle of a turn, although some assistants would hear it there: nobody could say
            // whether it was heard in this turn or begins one that we know nothing of.
            Some(r) if r.is_for_them() => r.hears(w.text),
            // The person goes before what another program or the clock wants. That is begun again afterwards, told what was done of it.
            Some(r) => {
                let (again, done) = (r.words.clone(), r.what_was_done());
                self.drop_live(How::Replaced);
                if again.who == Who::Later { self.waiting.push_front(Words { text: if done.is_empty() { again.text } else { format!("{}\n({done})", again.text) }, ..again }); }
                self.begin(w, true, String::new(), k);
            }
        }
    }

    fn begin(&mut self, words: Words, is_sure: bool, done_before: String, k: &dyn Knows) {
        self.requests += 1;
        if is_sure { self.has_asked = false; }
        let id = format!("{}{}", self.ways.prefix, self.requests);
        let fit = if words.who == Who::Person && done_before.is_empty() { k.reflex(&words.text) } else { None };
        let (offered, reflex) = match fit { Some(f) if f.reflex.on_trial => (Some(f), None), f => (None, f) };
        let is_script = words.script.is_some();
        let gate = wf_safe::Judge::new(wf_safe::Mode::of(Some(&self.ways.mode), None), match words.who { Who::Person => wf_safe::Who::Person, Who::Job => wf_safe::Who::Job, Who::Later => wf_safe::Who::Later, Who::Other => wf_safe::Who::OtherApp }, words.theirs());
        self.live = Some(Request { id, words, is_sure, see: None, since: String::new(), seen: None, sent: false, reflex, offered, used: None, scripts: Vec::new(), acts: Vec::new(), doing: None, shows: None, was: None, hands: None, told: None, says: String::new(), remark: String::new(), more: Vec::new(), done_before, falls: 0, is_said: false, broke_off: false, mays: Vec::new(), refused: false, own: Vec::new(), went_out: Vec::new(), gate, can_undo: false, is_there: false, acts_before: 0, begun: self.now, first: None });
        if is_script { let s = self.live.as_ref().and_then(|r| r.words.script.clone()).unwrap_or_default(); self.run_whole(None, &s, None, Vec::new()); }
        else if self.live.as_ref().is_some_and(|r| r.reflex.is_some()) { if is_sure { self.run_reflex(); } }
        else { self.see(); }
    }
    fn now_sure(&mut self) {
        let Some(r) = &mut self.live else { return };
        r.is_sure = true;
        (self.is_held, self.has_asked) = (false, false);
        let (request, waits) = (r.id.clone(), r.reflex.is_some());
        for (id, act) in std::mem::take(&mut r.mays) { self.may(id, act); }
        self.work(ToWorker::Sure { request });
        if self.question.is_none() { self.next_question(); }
        if waits { self.run_reflex(); }
    }
    fn see(&mut self) {
        let n = self.number();
        self.work_sign = self.now;
        if let Some(r) = &mut self.live { (r.see, r.seen, r.since) = (Some(n), None, self.known.clone()); }
        self.work(ToWorker::See { n, look: Look { since: self.known.clone(), most: 9000, picture_under: 6 } });
    }

    // ---- the end of it

    /// The live request ends here, whatever it was doing. What still comes of it is thrown away.
    fn drop_live(&mut self, how: How) {
        let Some(mut r) = self.live.take() else { return };
        self.no_questions();
        for (id, _) in std::mem::take(&mut r.mays) { self.out.push(Out::Allow { id, yes: false, why: String::new() }); }
        for s in &mut r.scripts {
            if s.begun && !s.ended { self.out.push(Out::Work(ToWorker::Lost { id: s.n })); }
            if let (Some(id), true, false) = (&s.id, s.ended, s.answered) { self.out.push(Out::Answer { id: id.clone(), parts: text("cancelled: the person said something else"), last: false }); s.answered = true; }
        }
        self.stop_work(&r);
        self.end_turn();
        if r.is_sure && matches!(how, How::Stopped | How::TookOver) { self.broke = r.broken(); }
        self.closed(r, how, String::new(), Vec::new());
    }
    /// It is done, and the person has their answer.
    fn close(&mut self, how: How, answer: String, parts: Vec<Piece>, k: &dyn Knows) {
        let Some(r) = self.live.take() else { return };
        self.no_questions();
        // One that broke off while it was written may still have lines to run: nothing is done after the answer.
        self.stop_work(&r);
        self.broke = None;
        let (more, who) = (r.more.join("\n"), r.words.who);
        // What a job is told was written by the assistant that the person talks with. What they say themselves while something goes on is theirs as it stands.
        let theirs = (who == Who::Job).then(|| r.words.theirs().to_string());
        self.has_asked = r.words.who == Who::Person && answer.trim_end().ends_with(['?', '？', ';', '\u{37e}']);
        self.closed(r, how, answer, parts);
        if !more.is_empty() { self.begin(Words { text: more, theirs, who, ..Words::default() }, true, String::new(), k); }
    }
    /// Nobody can answer any more what this request asked.
    fn no_questions(&mut self) {
        for q in self.question.take().into_iter().chain(std::mem::take(&mut self.behind)) { if let From::Brain(id) = q.from { self.out.push(Out::Allow { id, yes: false, why: String::new() }); } }
        self.for_app.clear();
    }
    fn stop_work(&mut self, r: &Request) {
        let runs: Vec<u64> = r.scripts.iter().map(|s| s.n).filter(|n| self.running.contains(n)).collect();
        if runs.is_empty() { return; }
        self.out.push(Out::StopWork(r.id.clone()));
        self.stopped.extend(runs);
        self.work_until.get_or_insert(self.now + ENDS);
    }
    /// The turn was cut: whether the assistant keeps what it was told in the middle of it is not certain.
    fn cut(&mut self) { self.may_know = None; self.known.clone_from(&self.known_first); }
    fn end_turn(&mut self) { self.cut(); if self.turn == Turn::Open { self.out.push(Out::EndTurn); self.turn = Turn::Ending { until: self.now + ENDS }; } }
    fn closed(&mut self, r: Request, how: How, answer: String, parts: Vec<Piece>) {
        // Of one that this worker never began it has nothing to say.
        if r.is_there { self.writes.push(r.id.clone()); self.work(ToWorker::Close { request: r.id.clone() }); }
        let scripts = r.scripts.iter().filter(|s| s.well).map(|s| s.text.clone()).collect();
        self.out.push(Out::Closed(Box::new(Closed { request: r.id, words: r.words, how, answer, acts: r.acts, parts, scripts, can_undo: r.can_undo, reflex: r.reflex.map(|f| f.reflex.id).or(r.used), first_ms: r.first.map(|f| f - r.begun), all_ms: self.now - r.begun })));
    }

    /// What can go on now: words that waited for the turn before them, and requests that waited for the one before them.
    fn go_on(&mut self, k: &dyn Knows) {
        self.settle(k);
        if self.live.is_none() && !self.is_held && self.undoing.is_none() && let Some(w) = self.waiting.pop_front() { self.begin(w, true, String::new(), k); }
        let Some(r) = &mut self.live else { return };
        if r.sent || r.seen.is_none() || self.turn != Turn::None { return; }
        let Some((n, screen, picture)) = r.seen.take() else { return };
        (r.sent, r.see) = (true, None);
        let brief = Brief { said: r.words.text.clone(), who: r.words.who, screen, picture, kept: r.offered.as_ref().map(|f| f.reflex.script.clone()), done: std::mem::take(&mut r.done_before) };
        self.known_turn = if n == 0 { String::new() } else { format!("s{n}") };
        self.may_know = Some(self.known_turn.clone());
        self.was_answered = false;
        (self.turn, self.sign) = (Turn::Open, self.now);
        self.out.push(Out::Send(brief));
    }

    /// Until when the worker has to give a sign.
    fn sees_until(&self) -> Option<Ms> {
        // The person is asked something: that takes as long as it takes.
        if self.question.is_some() || !self.for_app.is_empty() { return None; }
        if !self.running.is_empty() { return Some(self.work_sign + HANGS); }
        self.live.as_ref().filter(|r| r.see.is_some() && r.seen.is_none()).map(|_| self.work_sign + SEES)
    }
    /// The assistant is the one that has to move.
    fn waits_for_it(&self) -> bool { self.question.is_none() && self.live.as_ref().is_none_or(|r| !r.scripts.iter().any(|s| s.ended && self.running.contains(&s.n))) }
    fn look_at_the_clock(&mut self, k: &dyn Knows) {
        if matches!(self.turn, Turn::Ending { until } if until <= self.now) { self.new_brain(); }
        if self.turn == Turn::Open && self.waits_for_it() && self.sign + SILENT <= self.now { self.brain_gone(); }
        if self.work_until.is_some_and(|u| u <= self.now) || self.sees_until().is_some_and(|u| u <= self.now) || self.undoing.is_some() && self.undo_until <= self.now { self.worker_gone(k); }
        if self.question.as_ref().is_some_and(|q| q.until <= self.now) { if let Some(q) = self.question.clone() { self.out.push(Out::Unanswered(q)); } self.reply(Json::Str(wf_work::NOBODY.into())); }
    }

    // ---- questions

    fn ask(&mut self, from: From, asked: Asked) {
        let n = self.number();
        // There may be another one on the screen, of a job or from the door: see [`Flow::is_shown`].
        let q = Question { n, from, press: asked.with.get("press").is_true(), number: None, asked, since: Ms::MAX, until: Ms::MAX };
        // Nobody is asked anything in the middle of their sentence.
        if self.question.is_none() && self.live.as_ref().is_some_and(|r| r.is_sure) { self.question = Some(q); } else { self.behind.push_back(q); }
    }
    fn next_question(&mut self) { self.question = self.behind.pop_front(); }
    fn reply(&mut self, a: Json) {
        let Some(q) = self.question.take() else { return };
        self.work_sign = self.now;
        self.next_question();
        self.sign = self.now;
        match q.from {
            // An open question that nobody wants to answer has no answer; one that asks for leave is not done, and nobody said no to it.
            From::Script { ask, .. } => { let a = if q.asked.what == "ask" && a.text() == wf_work::NOBODY { Json::Null } else { a }; self.work(ToWorker::Answer { n: ask, with: a }) }
            From::Brain(id) => {
                let (yes, all) = (matches!(a.text(), "yes" | "all"), a.text() == "all");
                let Some(r) = &mut self.live else { return };
                // What it announced before is not what came of it.
                r.says.clear();
                r.refused |= !yes;
                r.gate.answered(&q.asked.question(), if all { wf_safe::Reply::All } else if yes { wf_safe::Reply::Yes } else { wf_safe::Reply::No });
                // Judged once more, so that this yes is used up: the same thing a second time is asked about again.
                if yes && let Some((_, act)) = r.own.iter().find(|(i, _)| *i == id) { let _ = r.gate.judge(act); }
                r.own.retain(|(i, _)| *i != id);
                self.out.push(Out::Allow { id, yes, why: if a.text() == wf_work::NOBODY { wf_work::NOT_ANSWERED.into() } else { String::new() } });
                if all || !yes { self.answered_as_well(); }
            }
        }
    }

    // ---- scripts

    fn given(&self, r: &Request, names: Vec<(String, Json)>, who: &str) -> Given {
        Given { talk: self.ways.talk.clone(), request: r.id.clone(), said: r.words.theirs().into(), title: r.words.text.clone(), who: who.into(), mode: self.ways.mode.clone(), looking: !r.is_sure, stop: r.id.clone(), folder: self.ways.folder.clone(), names, since: self.known.clone() }
    }
    fn start(&mut self, n: u64, names: Vec<(String, Json)>) {
        let Some(r) = &self.live else { return };
        let who = if r.scripts.iter().any(|s| s.n == n && s.reflex.is_some()) { "reflex" } else { r.words.who.name() };
        let given = self.given(r, names, who);
        if self.running.is_empty() { self.work_sign = self.now; }
        self.running.push(n);
        if let Some(r) = &mut self.live { r.is_there = true; }
        self.work(ToWorker::Begin { id: n, given });
    }
    /// One that is there as a whole.
    fn run_whole(&mut self, id: Option<String>, script: &str, reflex: Option<String>, names: Vec<(String, Json)>) {
        let n = self.number();
        let mut s = Script::new(n, id);
        (s.text, s.begun, s.ended, s.reflex) = (script.into(), true, true, reflex);
        if let Some(r) = &mut self.live { r.scripts.push(s); }
        self.start(n, names);
        self.work(ToWorker::Piece { id: n, text: script.into() });
        self.work(ToWorker::End { id: n });
    }
    fn run_reflex(&mut self) {
        let Some(f) = self.live.as_ref().and_then(|r| r.reflex.clone()) else { return };
        self.run_whole(None, &f.reflex.script, Some(f.reflex.id), f.with.into_iter().map(|(k, v)| (k, Json::Str(v))).collect());
    }

    // ---- the assistant

    fn brain(&mut self, e: Event, k: &dyn Knows) {
        self.sign = self.now;
        // These are no part of a turn.
        if matches!(e, Event::Ready { .. } | Event::Plan(_)) { return self.out.push(Out::Told(e)); }
        if matches!(e, Event::Gone) { return self.brain_gone(); }
        // After a whole message with an answer to it, the words before it are part of the talk, whatever becomes of the turn.
        if self.was_answered && matches!(e, Event::Thinks | Event::Says(_) | Event::Step { .. } | Event::May { .. } | Event::Over { .. }) { self.known_first.clone_from(&self.known_turn); }
        if self.turn != Turn::Open || self.live.as_ref().is_none_or(|r| !r.sent) {
            match e {
                Event::ScriptEnd { id, .. } => self.out.push(Out::Answer { id, parts: text("cancelled: the person said something else"), last: false }),
                Event::May { id, .. } => self.out.push(Out::Allow { id, yes: false, why: String::new() }),
                Event::Over { .. } | Event::Failed(..) => { self.turn = Turn::None; self.cut(); }
                _ => {}
            }
            return;
        }
        if !matches!(e, Event::Failed(..)) && let Some(k) = self.may_know.take() { self.known = k; }
        let Some(r) = &mut self.live else { return };
        match e {
            Event::Says(t) => r.says.push_str(&t),
            Event::Script { id, piece } => {
                let i = r.script(id, &mut self.numbers);
                let holds = r.offered.is_some();
                let s = &mut r.scripts[i];
                s.text.push_str(&piece);
                if s.lost || s.over.is_some() || holds && !s.begun && may_be_kept(&s.text) { return; }
                let (n, first, so_far) = (s.n, !s.begun, s.text.clone());
                s.begun = true;
                if first { self.start(n, Vec::new()); self.work(ToWorker::Piece { id: n, text: so_far }); } else { self.work(ToWorker::Piece { id: n, text: piece }); }
            }
            Event::ScriptEnd { id, whole } => {
                let i = r.script(id, &mut self.numbers);
                let s = &mut r.scripts[i];
                s.ended = true;
                let n = s.n;
                if !s.begun && !s.lost {
                    s.begun = true;
                    // What was offered is right: it runs as it was kept, with what stood in the gaps.
                    let kept = if is_kept(&whole) { r.offered.take() } else { None };
                    let names = match kept { Some(f) => { r.used = Some(f.reflex.id.clone()); s.reflex = Some(f.reflex.id); s.text = f.reflex.script; f.with.into_iter().map(|(k, v)| (k, Json::Str(v))).collect() } None => { s.text = whole; Vec::new() } };
                    let t = s.text.clone();
                    self.start(n, names);
                    self.work(ToWorker::Piece { id: n, text: t });
                }
                if self.running.contains(&n) { self.work(ToWorker::End { id: n }); }
                self.answer(n, k);
            }
            Event::ScriptLost { id } => if let Some(s) = r.scripts.iter_mut().find(|s| s.id.as_ref() == Some(&id)) {
                (s.ended, s.answered) = (true, true);
                let n = s.n;
                r.broke_off = true;
                if self.running.contains(&n) { self.work(ToWorker::Lost { id: n }); }
            },
            Event::Step { title, state, .. } => match state { StepState::Begun => { r.says.clear(); (r.shows, r.doing) = (Some(as_is(&title)), Some(title)); } StepState::Done | StepState::Failed => { let seen = if state == StepState::Done { r.first.get_or_insert(self.now); Seen::Yes } else { Seen::Nothing }; (r.doing, r.shows) = (None, None); r.acts.push(Act { shown: as_is(&title), what: title, seen }); } },
            // The assistant's own tools are judged like everything else, and nothing is done before the sentence is over.
            Event::May { id, kind, title, shown, doubted } => { let act = r.own_act(kind, title, shown, doubted); if r.is_sure { self.may(id, act) } else { r.mays.push((id, act)) } }
            Event::Over { .. } => { r.is_said = true; self.turn = Turn::None; self.known_first.clone_from(&self.known); self.no_more_of_it(); }
            Event::Failed(why, _) => {
                r.falls += 1;
                let falls = r.falls;
                self.turn = Turn::None;
                self.cut();
                self.no_more_of_it();
                // Once more where that can help. A plan that is used up or a sign-in that is missing is for the person.
                if falls < FALLS && matches!(why, Why::Busy | Why::Offline | Why::Other | Why::TooLong) { if why == Why::TooLong { self.new_brain(); } if let Some(r) = &mut self.live { (r.is_said, r.broke_off) = (true, true); r.falls -= 1; } } else { self.fell(How::NoAssistant(why)); }
            }
            Event::Thinks | Event::Ready { .. } | Event::Plan(_) | Event::Gone => {}
        }
    }

    /// It wants to do something with a tool of its own.
    fn may(&mut self, id: String, act: wf_safe::Act) {
        let Some(r) = &mut self.live else { return };
        let is_job = r.words.who == Who::Job;
        let is_command = own_kind(&act) == "own.execute";
        let verdict = if is_job && leaves(std::path::Path::new(&self.ways.folder), &act) { None } else { Some(r.gate.judge(&act)).filter(|v| !(is_job && is_command && matches!(v, wf_safe::Verdict::Ask(_)))) };
        let Some(verdict) = verdict else { r.says.clear(); return self.out.push(Out::Allow { id, yes: false, why: WITH_OURS.into() }); };
        match verdict {
            wf_safe::Verdict::Go => self.out.push(Out::Allow { id, yes: true, why: String::new() }),
            // What it announced before is not what came of it.
            wf_safe::Verdict::Never(why) => { r.says.clear(); r.refused = true; self.out.push(Out::Allow { id, yes: false, why }); }
            wf_safe::Verdict::Ask(q) => { r.own.push((id.clone(), act)); self.ask(From::Brain(id), Asked::gate(&q, None)) }
        }
    }
    /// After "yes to all" and after a no: those that wait behind it, and that this was an answer to as well.
    fn answered_as_well(&mut self) {
        let Some(r) = &mut self.live else { return };
        for q in std::mem::take(&mut self.behind) {
            let verdict = match &q.from { From::Brain(id) => r.own.iter().find(|(i, _)| i == id).map(|(_, act)| (id.clone(), r.gate.judge(act))), From::Script { .. } => None };
            match verdict {
                Some((id, wf_safe::Verdict::Go)) => { r.own.retain(|(i, _)| *i != id); self.out.push(Out::Allow { id, yes: true, why: String::new() }); }
                Some((id, wf_safe::Verdict::Never(why))) => { r.own.retain(|(i, _)| *i != id); self.out.push(Out::Allow { id, yes: false, why }); }
                _ => self.behind.push_back(q),
            }
        }
    }

    /// The assistant has said all it had to say: what is it now? Looked at after everything that happens.
    fn settle(&mut self, k: &dyn Knows) {
        let running = &self.running;
        // What still runs is waited for, so that it is known what was done; and so is the end of the sentence.
        let Some(r) = self.live.as_mut().filter(|r| r.is_said && r.is_sure && !r.scripts.iter().any(|s| running.contains(&s.n))) else { return };
        r.is_said = false;
        if let Some((t, unsure)) = r.told.take() { return self.close(if unsure { How::Unsure } else { How::Well }, t, Vec::new(), k); }
        if !std::mem::take(&mut r.broke_off) {
            if !r.says.trim().is_empty() { let t = std::mem::take(&mut r.says); return self.close(How::Well, t, Vec::new(), k); }
            // They said no, and it left it at that.
            if r.refused { return self.close(How::Stopped, String::new(), Vec::new(), k); }
        }
        r.falls += 1;
        if r.falls >= FALLS { self.fell(How::Fell) } else { self.again() }
    }
    /// The same words once more, with what was done of them.
    fn again(&mut self) {
        let Some(r) = &mut self.live else { return };
        r.done_before = r.what_was_done();
        (r.sent, r.doing, r.shows, r.told) = (false, None, None, None);
        r.says.clear();
        for s in &mut r.scripts { (s.ended, s.answered) = (true, true); }
        self.see();
    }
    fn new_brain(&mut self) {
        self.turn = Turn::None;
        self.known_first.clear();
        self.was_answered = false;
        self.cut();
        self.out.push(Out::NewBrain);
        // What waits to be sent tells only what is new since something the new one never heard of.
        if self.live.as_ref().is_some_and(|r| !r.sent && r.see.is_some() && !r.since.is_empty()) { self.see(); }
    }
    /// The assistant writes no more of its scripts, waits for none, and what it asked is asked by nobody.
    fn no_more_of_it(&mut self) {
        let Some(r) = &mut self.live else { return };
        let open: Vec<u64> = r.scripts.iter().filter(|s| self.running.contains(&s.n) && !s.ended).map(|s| s.n).collect();
        r.broke_off |= !open.is_empty();
        for s in &mut r.scripts { (s.ended, s.answered) = (true, true); }
        r.mays.clear();
        for id in open { self.work(ToWorker::Lost { id }); }
        self.behind.retain(|q| !matches!(q.from, From::Brain(_)));
        if self.question.as_ref().is_some_and(|q| matches!(q.from, From::Brain(_))) { self.next_question(); }
    }
    fn brain_gone(&mut self) {
        let was_open = self.turn == Turn::Open;
        self.new_brain();
        let Some(r) = self.live.as_mut().filter(|r| was_open && r.sent) else { return };
        (r.is_said, r.broke_off) = (true, true);
        self.no_more_of_it();
    }
    /// It cannot be done now, and the person is told. "Go on" takes it up again.
    fn fell(&mut self, how: How) {
        let Some(r) = self.live.take() else { return };
        self.no_questions();
        self.stop_work(&r);
        self.end_turn();
        // In the middle of a sentence nobody is told, and half of it is nothing to go on with: it is tried again when it has been said.
        let how = if r.is_sure { self.broke = r.broken(); how } else { How::Replaced };
        self.closed(r, how, String::new(), Vec::new());
    }

    // ---- the worker

    fn worker(&mut self, m: FromWorker, k: &dyn Knows) {
        self.work_sign = self.now;
        match m {
            FromWorker::Ready => {}
            FromWorker::Seen { n, text, picture, .. } => if let Some(r) = self.live.as_mut().filter(|r| r.see == Some(n)) { if r.words.text.is_empty() { self.out.push(Out::Saw(text.clone())); } r.seen = Some((n, text, picture)); },
            // What only looks has no name for the assistant: nothing of it can be left half done.
            FromWorker::Doing { id, what, shown } => { let now = self.now; if let Some(r) = self.of(id) { if crate::faces::is_on_screen(&shown) { r.hands = Some(now); } r.shows = Some(shown); if !what.is_empty() { r.doing = Some(what); } } }
            FromWorker::Did { id, what, seen, shown } => {
                let act = Act { what, shown, seen: match seen.as_str() { "yes" => Seen::Yes, "nothing" => Seen::Nothing, _ => Seen::Unknown } };
                let now = self.now;
                if let Some(r) = self.of(id) { if crate::faces::is_on_screen(&act.shown) { r.hands = Some(now); } r.was = r.shows.take().map(|s| (s, now)); r.doing = None; r.first.get_or_insert(now); r.acts.push(act); }
                // Done in the moment it was stopped: that is told, too, when it goes on.
                else if let Some(b) = self.broke.as_mut().filter(|b| b.scripts.contains(&id)) { b.done.push_str(&format!("\n- {}", act.what)); }
            }
            FromWorker::Late { id, what } => if let Some(a) = self.of(id).and_then(|r| r.acts.last_mut()).filter(|a| a.seen == Seen::Unknown) { (a.seen, a.what) = (Seen::Yes, what); },
            FromWorker::Say { id, text, aloud } => if let Some(r) = self.of(id) { r.remark = text.clone(); self.out.push(Out::Say(text, aloud)); },
            // Another script of the same message may have come to nothing, and the worker looks at one at a time.
            FromWorker::Done { id, text, unsure } => if let Some(r) = self.of(id) {
                let these = r.acts.get(r.acts_before..).unwrap_or_default();
                if these.iter().all(|a| a.seen != Seen::Nothing) { r.told = Some((text, unsure || these.iter().any(|a| a.seen == Seen::Unknown))); }
            },
            FromWorker::Point { x, y } => self.out.push(Out::Point(x, y)),
            FromWorker::Ask { id, n, asked } => if self.of(id).is_some() { if matches!(asked.what.as_str(), "gate" | "ask") { self.ask(From::Script { script: id, ask: n }, asked) } else { let ask = self.number(); self.for_app.push((ask, id, n)); self.out.push(Out::ForApp { ask, asked }) } },
            FromWorker::Keeping { request, id } => self.out.push(Out::Keeping { request, id }),
            FromWorker::Kept { request, id, changes, lasting, windows } => { self.writes.retain(|w| *w != request); self.out.push(Out::Kept { request, id, changes, lasting, windows }) }
            FromWorker::Undone { n, back, not } => self.out.push(Out::Undone { n, back, not }),
            FromWorker::Over { id, parts, finished, trouble, undo, .. } => { if let Some(r) = self.of(id) { r.can_undo |= undo; } self.over(id, parts, finished, trouble, k) }
        }
    }
    /// The live request, when this script is one of its.
    fn of(&mut self, script: u64) -> Option<&mut Request> { self.live.as_mut().filter(|r| r.scripts.iter().any(|s| s.n == script)) }

    fn over(&mut self, n: u64, parts: Vec<Piece>, finished: bool, trouble: Option<String>, k: &dyn Knows) {
        self.running.retain(|r| *r != n);
        self.stopped.retain(|r| *r != n);
        self.for_app.retain(|a| a.1 != n);
        if self.stopped.is_empty() { self.work_until = None; }
        self.sign = self.now;
        self.behind.retain(|q| !matches!(q.from, From::Script { script, .. } if script == n));
        if self.question.as_ref().is_some_and(|q| matches!(q.from, From::Script { script, .. } if script == n)) { self.next_question(); }
        let Some(r) = self.of(n) else { return };
        (r.doing, r.shows) = (None, None);
        let Some(s) = r.scripts.iter_mut().find(|s| s.n == n) else { return };
        (s.over, s.well) = (Some((parts.clone(), finished)), trouble.is_none());
        let (reflex, asks) = (s.reflex.clone(), s.id.is_some());
        s.answered |= !asks;
        if let Some(reflex) = reflex { self.out.push(Out::Went { reflex, well: trouble.is_none() }); }
        if asks { return self.answer(n, k); }
        let Some(r) = &mut self.live else { return };
        if r.words.script.is_some() { let how = if trouble.is_none() { How::Well } else { How::Fell }; let (answer, _) = r.told.take().filter(|_| r.words.who == Who::Other).unwrap_or_default(); return self.close(how, answer, parts, k); }
        // A reflex.
        if trouble.is_none() {
            // Without a word of its own the app tells the last thing it did, in the person's language.
            let (answer, unsure) = r.told.take().unwrap_or_else(|| (String::new(), r.acts.iter().any(|a| a.seen != Seen::Yes)));
            return self.close(if unsure { How::Unsure } else { How::Well }, answer, Vec::new(), k);
        }
        // The assistant takes it from there.
        r.reflex = None;
        r.with_more();
        r.done_before = parts.iter().filter_map(|p| if let Piece::Text(t) = p { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n");
        self.see();
    }

    /// The assistant is told what came of a script, once that is known and it has written its end.
    fn answer(&mut self, n: u64, k: &dyn Knows) {
        let Some(r) = &mut self.live else { return };
        let others = r.scripts.iter().any(|s| s.n != n && !s.answered);
        let Some(s) = r.scripts.iter_mut().find(|s| s.n == n) else { return };
        if s.answered { return; }
        let (Some(id), true, Some((parts, finished))) = (s.id.clone(), s.ended, s.over.clone()) else { return };
        let tells_the_screen = !s.lost;
        s.answered = true;
        self.sign = self.now;
        self.was_answered = true;
        if finished && r.told.is_some() && r.more.is_empty() && !others && r.is_sure {
            // That was all: the turn is ended there, without another round, and the person has their answer already. Whether the assistant keeps what
            // came of it is not certain, so it does not count as told.
            self.out.push(Out::Answer { id, parts, last: true });
            let (answer, unsure) = r.told.take().unwrap_or_default();
            self.turn = Turn::Ending { until: self.now + ENDS };
            self.cut();
            return self.close(if unsure { How::Unsure } else { How::Well }, answer, Vec::new(), k);
        }
        if tells_the_screen { self.may_know = Some(format!("o{n}")); }
        // It goes on from there: what it says at the end is the answer.
        r.told = None;
        r.says.clear();
        let mut parts = parts;
        for m in std::mem::take(&mut r.more) { parts.push(Piece::Text(format!("{}: {m}", self.ways.mark))); }
        self.out.push(Out::Answer { id, parts, last: false });
    }

    fn worker_gone(&mut self, k: &dyn Knows) {
        let fell = std::mem::take(&mut self.running);
        self.stopped.clear();
        self.for_app.clear();
        self.work_until = None;
        self.writes.clear();
        (self.sign, self.work_sign, self.undo_until) = (self.now, self.now, self.now + TAKES_BACK);
        if let Some(r) = &mut self.live { r.is_there = false; }
        self.out.push(Out::NewWorker);
        // What it asked is asked by nobody any more, and a number of the new one must never meet an answer to the old.
        self.behind.retain(|q| !matches!(q.from, From::Script { .. }));
        if self.question.as_ref().is_some_and(|q| matches!(q.from, From::Script { .. })) { self.next_question(); }
        let Some(r) = &mut self.live else { return };
        if r.see.is_some() && r.seen.is_none() {
            r.falls += 1;
            // It hangs each time it looks: then the assistant has to do without, and may look for itself.
            if r.falls >= FALLS { r.falls = 0; r.seen = Some((0, "the screen could not be read".into(), None)); } else { self.see(); }
        }
        let Some(r) = &mut self.live else { return };
        if !r.scripts.iter().any(|s| fell.contains(&s.n)) { return; }
        r.falls += 1;
        let done = r.what_was_done();
        (r.doing, r.shows) = (None, None);
        let (gives_up, own) = (r.falls >= FALLS, r.words.script.is_some());
        if gives_up || own { for s in &mut r.scripts { if let (Some(id), true, false) = (&s.id, s.ended, s.answered) { self.out.push(Out::Answer { id: id.clone(), parts: text("it broke off"), last: false }); s.answered = true; } } return self.fell(How::Fell); }
        let lost: Vec<String> = r.scripts.iter().filter(|s| fell.contains(&s.n)).filter_map(|s| s.reflex.clone()).collect();
        self.out.extend(lost.into_iter().map(|reflex| Out::Went { reflex, well: false }));
        let Some(r) = &mut self.live else { return };
        if r.reflex.take().is_some() { r.done_before = done; r.with_more(); return self.see(); }
        let said = format!("the program that runs scripts broke off and was started again; names from before are gone. {done}");
        let mut waits = Vec::new();
        for s in r.scripts.iter_mut().filter(|s| fell.contains(&s.n)) { s.lost = true; s.over = Some((text(said.clone()), false)); waits.push(s.n); }
        for n in waits { self.answer(n, k); }
    }

    // ---- for the leaf

    #[cfg(test)]
    pub fn is_ending(&self) -> bool { matches!(self.turn, Turn::Ending { .. }) }
}

impl Request {
    /// It works with what the person sees, or did so a moment ago.
    pub fn has_screen(&self, at: Ms) -> bool { self.shows.as_ref().is_some_and(crate::faces::is_on_screen) || self.hands.is_some_and(|h| at < h + crate::faces::KEEPS_HANDS) }
    /// When it looks different by itself, if nothing happens before.
    fn looks_until(&self, at: Ms) -> Option<Ms> {
        let step = self.was.as_ref().filter(|_| self.shows.is_none()).map(|w| w.1 + crate::faces::KEEPS_STEP);
        let hands = self.hands.filter(|_| !self.shows.as_ref().is_some_and(crate::faces::is_on_screen)).map(|h| h + crate::faces::KEEPS_HANDS);
        [step, hands].into_iter().flatten().filter(|t| *t > at).min()
    }
    /// Where the assistant's script of this name stands, or a new one.
    fn script(&mut self, id: String, numbers: &mut u64) -> usize {
        if let Some(i) = self.scripts.iter().position(|s| s.id.as_ref() == Some(&id)) { return i; }
        // All before it have been answered: a new message.
        if self.scripts.iter().all(|s| s.answered) { self.acts_before = self.acts.len(); }
        *numbers += 1;
        self.scripts.push(Script::new(*numbers, Some(id)));
        self.scripts.len() - 1
    }
    /// What a step of the assistant's own is for the gate. A page it asks for is judged by its address: what was read can leave in one, a little at a time as well.
    fn own_act(&mut self, kind: String, title: String, shown: Vec<(String, String)>, doubted: bool) -> wf_safe::Act {
        let address = shown.iter().find(|(n, _)| n.eq_ignore_ascii_case("url")).map(|(_, v)| v.trim().to_string()).filter(|a| kind == "web" && !a.is_empty());
        let Some(address) = address else { return wf_safe::Act::OwnStep { kind, title, shown, doubted } };
        let site = { let low = address.to_lowercase(); let h = low.split_once("://").map_or(low.as_str(), |x| x.1).split(['/', '?', '#']).next().unwrap_or("").to_string(); let l: Vec<&str> = h.rsplit('.').take(2).collect(); l.into_iter().rev().collect::<Vec<_>>().join(".") };
        if !self.went_out.iter().any(|w| w.0 == site) { self.went_out.push((site.clone(), 0)); }
        let n = wf_work::unexplained(&address, self.words.theirs());
        let so_far = self.went_out.iter_mut().find(|w| w.0 == site).map_or(0, |w| { w.1 += n; w.1 });
        let carries = so_far > MAY_GO_OUT;
        // Asked about once: then it is counted from the beginning.
        if carries { self.went_out.retain(|w| w.0 != site); }
        wf_safe::Act::Request { method: "GET".into(), address, body: String::new(), carries }
    }
    /// The person says something more to it.
    fn hears(&mut self, t: String) { self.gate.also_said(&t); self.more.push(t); }
    /// What was said meanwhile belongs to what is asked for, when that is told only now.
    fn with_more(&mut self) { for m in std::mem::take(&mut self.more) { self.words.text.push_str(&format!("\n{m}")); } }
    /// The person is talking with the assistant about it.
    fn is_for_them(&self) -> bool { matches!(self.words.who, Who::Person | Who::Job) }
    /// None for another program's script: that one has been told, and would begin again from its first line.
    fn broken(&self) -> Option<Broke> {
        if self.words.script.is_some() { return None; }
        let mut words = Words { call: 0, ..self.words.clone() };
        for m in &self.more { words.text.push_str(&format!("\n{m}")); }
        Some(Broke { words, done: self.what_was_done(), scripts: self.scripts.iter().map(|s| s.n).collect() })
    }
    /// For the one who takes it up again: what was done, and what was in the middle of being done.
    pub fn what_was_done(&self) -> String {
        let mut t = self.done_before.clone();
        if !self.acts.is_empty() {
            if !t.is_empty() { t.push('\n'); }
            t.push_str("done already, do not do it again:");
            for a in &self.acts { t.push_str(&format!("\n- {}{}", a.what, match a.seen { Seen::Yes => "", Seen::Nothing => " [nothing was seen to come of it]", Seen::Unknown => " [not known whether it worked]" })); }
        }
        if let Some(d) = &self.doing { t.push_str(&format!("{}this was in the middle of being done when it broke off, so look whether it happened before you do it again: {d}", if t.is_empty() { "" } else { "\n" })); }
        t
    }
}

/// What the assistant is given for what came of a script.
pub fn parts(p: Vec<Piece>) -> Vec<Part> { p.into_iter().map(|p| match p { Piece::Text(t) => Part::Text(t), Piece::Picture(b) => Part::Picture(b) }).collect() }

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
