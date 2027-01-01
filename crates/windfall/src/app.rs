//! The one that owns everything (docs/PROGRAM.md). One thread takes one happening at a time from one queue and never waits: what takes time is done
//! beside and comes back as a happening. What is seen, heard and felt goes through [`Body`], so all of it can be tried without a screen.
use crate::body::Body;
use crate::faces::{self, Mind, button, line, line_with};
use crate::flow::{Closed, How, In, Knows, Ms, Out, Question as Asks, Who, Words as Said};
use crate::hands::Hands;
use crate::talk::{FromBrain, Id, Starter, Talk};
use crate::{brief, desk, fetch, kept, panes};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::settings::Settings;
use wf_base::{log, obj, text::one_line, time};
use wf_brain::{Event, Kin, Limit, Start, Thought, Why};
use wf_door::{Asked as FromDoor, Call};
use wf_hands::{Hand, Shortcuts};
use wf_keep::{Activity, Arranged, Back, Due, Entry, Fact, JobState, Later, Memory, Reflex, Reflexes, Went};
use wf_ui::{Card, Did, Face, Looks, Ring, Sign};
use wf_voice::{Heard, Ill, Listen, Ways as Hearing};
use wf_words::{Meant, Words};
use wf_work::{Asked, FromWorker, Left, Piece, Shown, ToWorker};

pub enum Happens {
    Hand(Hand), Heard(Heard), Did(Did),
    Brain(Id, u64, FromBrain), Worker(Id, u64, Option<FromWorker>),
    Call(Call), /** Whoever called has gone. */ Gone(u64),
    /// What was done beside is ready.
    Ready(Box<dyn FnOnce(&mut App) + Send>),
    /// Somebody has started Windfall again.
    Shown,
    Quit,
}
impl Happens { fn name(&self) -> &'static str { match self { Happens::Hand(_) => "hand", Happens::Heard(_) => "heard", Happens::Did(_) => "did", Happens::Brain(..) => "brain", Happens::Worker(..) => "worker", Happens::Call(_) => "call", Happens::Gone(_) => "gone", Happens::Ready(_) => "ready", Happens::Shown => "shown", Happens::Quit => "quit" } } }
pub type Queue = Sender<Happens>;

/// The person's own talk.
pub const ME: Id = 0;
/// A key that is held for so long is held to write what is said.
const HOLD: Ms = 300;
/// Pressed again within this time: they want to write.
const TWICE: Ms = 450;
/// After this long without a word the assistant goes, and gives its memory back.
const RESTS: Ms = 20 * 60_000;
/// Nobody has touched anything for so long: nobody is there.
const AWAY: Duration = Duration::from_secs(300);
/// The hand has to be still for so long before what waited goes on.
const STILL: Duration = Duration::from_millis(1500);
/// The clock of the wall can be set, and stands apart from ours while the computer sleeps: so what is arranged is looked at this often at least.
const LOOKS: Ms = 60_000;
/// What was kept so that it can be taken back is looked through this often, and what is too old goes. So long it can be taken back.
const TIDIES: Ms = 3_600_000;
/// So long Windfall waits for its workers when it ends: nothing of it is seen any more by then.
const LEAVES: Duration = Duration::from_secs(5);
pub const UNDO_FOR: f64 = 3.0 * time::DAY;
/// What the names of jobs begin with where those of requests stand.
pub const JOB: &str = "job:";
/// A question from the door stays for so long: the apps themselves wait ten minutes, when they are told to (wf-door writes that into their settings), and get an answer
/// before that. It only stays for so long when somebody else has something to ask as well, or the app has given up waiting.
const ANSWERS: Ms = 570_000;
const MAKES_WAY: Ms = 60_000;
/// A yes counts from so long after the question is seen.
const READS: Ms = 700;
/// For the assistant that asked, which tells the person.
const NOT_YET: &str = "the person has not answered yet whether this app may use Windfall: they may be away. They can allow it in Windfall's settings, under Apps. Tell them that, and try again when they say so";
/// Between the first word and the question it answers.
const READS_VOICE: Ms = 300;
/// More than this late, and it is not done but told.
const TOO_LATE: f64 = 12.0 * 3_600_000.0;

pub struct Kept { pub memory: Memory, pub reflexes: Reflexes, pub later: Later, pub activity: Activity }
/// Something that can be taken back.
#[derive(Default)]
pub struct Undoable {
    request: String, /** When it was done. Not known of one from before this start. */ at: f64, /** There is something of it to take back. One where there is nothing stands here all the same: "undo" means the last thing, and never the one before it. */ can: bool, id: Option<String>, title: String, reflex: Option<String>, /** Tried once already, and not all of it went. */ was_tried: bool,
    /// The worker has said what was kept.
    is_told: bool,
    /// What was done on the screen and stays, and what was done there and only the worker with this number knows how to take back. Named when they ask for it to be undone.
    lasting: Vec<Shown>, windows: Vec<Shown>, round: u64,
}
impl Undoable { /** What stays as it is on the screen, whatever is taken back. */ fn stays(&self, round: u64) -> Vec<Shown> { let lost = if self.round == round { &[][..] } else { &self.windows }; self.lasting.iter().chain(lost).cloned().collect() } }
/// Something that is being taken back.
struct TakesBack { what: Undoable, /** What its answer comes with. */ n: u64, /** The name of the event that stops it. */ stop: String, /** How often the worker was told to: once more when it fell in the middle. */ sent: u32 }
/// Somebody else's call at the door, until it is answered.
pub struct Caller { answer: Option<wf_door::Answer>, name: String }
/// Another app wants something for the first time: the person is asked once for each app, whatever it wants.
pub struct Wants { answer: wf_door::Answer, from: wf_door::Caller, what: FromDoor, /** It waits no longer. The question stands all the same, and a yes is for the next time. */ is_gone: bool }
/// One and the same to whoever says yes or no: what a program is known by, or that very one that runs.
fn is_same_app(a: &wf_door::Caller, b: &wf_door::Caller) -> bool { if a.mark.is_some() || b.mark.is_some() { a.mark == b.mark } else { (a.pid, a.since, &a.program) == (b.pid, b.since, &b.program) } }
/// What Windfall was started with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Begun { /** Windows has started it, or an update that nobody asked for. */ pub quietly: bool, /** 0.17's updater: they pressed "Update" in that version. */ pub instead_of: Option<String>, /** They had switched the ear off there for the time being. */ pub microphone_off: bool }
impl Begun { pub fn of(args: &[String]) -> Begun { Begun { quietly: args.iter().any(|a| a == "--quietly"), instead_of: args.iter().find_map(|a| a.strip_prefix("--instead-of=")).map(str::to_string), microphone_off: args.iter().any(|a| a == "--microphone-off") } } }
/// Who asks the person something. One question stands on the screen at a time, whoever asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker { Talk(Id, u64), Door(u64) }
impl Asker { /** What its buttons begin with. */ fn name(self) -> String { match self { Asker::Talk(id, n) => format!("q{id}:{n}"), Asker::Door(n) => format!("door:{n}") } } }

/// What the ear is at, and why.
#[derive(Default)]
pub struct Ear {
    /// How it listens now.
    is: Listen,
    /// The talk is open until then: everything said is for us.
    open: Option<Ms>,
    /// So far.
    heard: Option<(String, usize)>,
    /// The talk key went down, and the talk was open already.
    pressed: Option<(Ms, bool)>, last_press: Option<Ms>,
    /// It is held: what is said is written where the keyboard is.
    holds: bool, /** Let go, and the words are still being found. */ writes: bool,
    /// Our own voice is heard.
    we_speak: bool,
    ill: Option<Ill>,
    /// When they began to speak last.
    spoke: Ms,
    /// The language spoken last, for what is said back.
    language: String,
    /// The last request came by voice, so its answers and questions may, too.
    is_used: bool,
    /// The last one that a yes had to be said with.
    number: u32,
    /// It does not listen for its phrase until somebody wants it to again: they had said so to 0.17.
    pub is_off: bool,
}
/// What is written between quotes in what is told of the screen, and names within a line: what somebody who looks at it is likely to say.
pub(crate) fn names_in(t: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut put = |s: &str| { let s = s.trim(); if s.chars().filter(|c| c.is_alphabetic()).count() >= 4 && s.chars().count() <= 40 && s.split_whitespace().count() <= 4 && !s.contains(['\\', '/', '@']) && out.len() < 200 && !out.iter().any(|o| o == s) { out.push(s.into()); } };
    for l in t.lines() {
        let mut quoted = l.split('"').skip(1).step_by(2).peekable();
        if quoted.peek().is_none() { for w in l.split(|c: char| !c.is_alphanumeric() && c != '-').skip(1).filter(|w| w.starts_with(char::is_uppercase)) { put(w); } }
        // "Anna's letter - Word" is three things that can be named.
        for q in quoted { for part in q.replace(['–', '—', '|'], "-").split(" - ") { put(part.trim_start_matches(['*', '●'])); } }
    }
    out
}
/// The person is shown where to press, one thing after the other.
pub struct Guide { ask: u64, talk: Id, rings: Vec<Ring>, at: usize, until: Ms }

pub struct App {
    began: Instant, pub to: Queue, pub settings: Settings, pub words: Words,
    /// The codes of the languages that are spoken.
    pub languages: Vec<String>,
    pub body: Box<dyn Body>, pub home: PathBuf,
    pub me: Talk, pub desk: desk::Desk, pub kept: Kept,
    pub kins: Vec<Kin>, pub limits: Vec<Limit>, /** Those that this assistant offers. */ pub models: Option<(String, Vec<(String, String)>)>,
    pub ear: Ear, pub guide: Option<Guide>, base: Option<Face>, 
    /// Those who ask, the one on the screen first, and since when it has been there.
    asks: VecDeque<Asker>, showing: Option<(Asker, Ms)>, /** Since when the question from the door that stands there keeps somebody waiting for nothing. */ crowded: Option<Ms>,
    /// Apps that nobody can be sure of, and that were allowed: for as long as that program runs (its number, and when it was started).
    let_in: HashSet<(u32, u64, String)>,
    /// Those that asked while nobody was there: they can be let in from the settings.
    pub knocked: Vec<(u64, wf_door::Caller)>,
    /// What was arranged and is being done.
    doing_later: Vec<Due>,
    pub undo: Vec<Undoable>, undoing: Option<TakesBack>, /** So many look into what is kept, beside. */ at_kept: u32, /** The list was cleared while something was taken back: what is kept is told to say nothing of it afterwards. */ forgets: bool, calls: HashMap<u64, Caller>, wants: HashMap<u64, Wants>, numbers: u64,
    /// What was removed or remembered last, for the button beside it.
    pub lately: Lately,
    line_open: bool, lines: Vec<String>,
    /// Since when the person's hand is on it.
    held: bool, looks_at: Ms, is_there: bool,
    /// What happened while nobody was there.
    untold: Vec<(f64, String)>,
    pub window: Option<String>, tray: String, own: Vec<isize>,
    pub seen: panes::Seen, pub fetched: fetch::Fetched,
    /// The worker has answered for the first time: since then this version is known to stand.
    stands: Option<Ms>,
    tidies_at: Ms,
    pub is_over: bool, /** A new version, to be put in place when all of this is closed. */ pub then: Option<(wf_setup::New, PathBuf)>,
}
#[derive(Default)]
pub struct Lately { pub facts: Vec<Fact>, pub kept: Option<(Fact, Option<Fact>)>, pub taken: Option<Arranged>, pub reflex: Option<(Reflex, Option<Reflex>)>, pub removed: Option<Reflex>, pub scripts: Vec<String> }

/// What the flow has to know of words.
/// In a job nothing that is said is for Windfall itself: it was understood before it was handed over.
struct Nothing;
impl Knows for Nothing {
    fn meant(&self, _: &str) -> Option<Meant> { None }
    fn answer(&self, _: &str, _: &Asks) -> Option<wf_words::Answer> { None }
    fn reflex(&self, _: &str) -> Option<wf_keep::Fit> { None }
}
struct Known<'a> { words: &'a Words, languages: &'a [String], reflexes: &'a Reflexes }
impl Knows for Known<'_> {
    fn meant(&self, said: &str) -> Option<Meant> { wf_words::meant(said, self.languages).map(|m| m.0) }
    fn answer(&self, said: &str, q: &Asks) -> Option<wf_words::Answer> { let (yes, no) = faces::answers(self.words, q); wf_words::answer(said, &yes, &no, self.languages) }
    fn reflex(&self, said: &str) -> Option<wf_keep::Fit> { self.reflexes.fits(said) }
}

pub struct Parts { pub settings: Settings, pub to: Queue, pub body: Box<dyn Body>, pub home: PathBuf, pub kept: Kept, pub hands: Hands, pub starter: Starter, pub tell: crate::talk::Tell, pub desk: desk::Desk, /** What the names of requests begin with. */ pub prefix: String }

impl App {
    pub fn new(p: Parts) -> App {
        let work = p.home.join("work");
        let _ = std::fs::create_dir_all(&work);
        let ways = crate::flow::Ways { talk: "t0".into(), mode: String::new(), folder: work.display().to_string(), prefix: format!("{}0-", p.prefix), mark: crate::brief::mark() };
        let mut a = App {
            began: Instant::now(), to: p.to, settings: p.settings, words: Words::of("en"), languages: Vec::new(), body: p.body, home: p.home, me: Talk::new(ME, ways, p.hands, p.starter, p.tell), desk: p.desk, kept: p.kept,
            kins: Vec::new(), limits: Vec::new(), models: None, ear: Ear::default(), guide: None, base: None, asks: VecDeque::new(), showing: None, crowded: None, let_in: HashSet::new(), knocked: Vec::new(), doing_later: Vec::new(), undo: Vec::new(), undoing: None, at_kept: 0, forgets: false, calls: HashMap::new(), wants: HashMap::new(), numbers: 0, lately: Lately::default(),
            line_open: false, lines: Vec::new(), held: false, looks_at: 0, is_there: true, untold: Vec::new(), window: None, tray: String::new(), own: Vec::new(), seen: panes::Seen::default(), fetched: fetch::Fetched::default(), stands: None, tidies_at: TIDIES, is_over: false, then: None,
        };
        a.me.is_ready_kept = true;
        a.read_settings();
        a
    }
    pub fn now(&self) -> Ms { self.began.elapsed().as_millis() as Ms }
    pub fn say(&self, key: &str) -> String { self.words.say(key, &[]) }
    fn with(&self, key: &str, v: &[(&str, &str)]) -> String { self.words.say(key, v) }
    /// Something that takes time: `work` is done beside, `then` here when it is ready.
    pub fn beside<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let to = self.to.clone();
        std::thread::spawn(move || { let t = work(); let _ = to.send(Happens::Ready(Box::new(move |a| then(a, t)))); });
    }

    // ---- the queue

    /// What is begun when everything stands.
    pub fn begin(&mut self, how: &Begun) {
        let quietly = how.quietly;
        self.me.hands.send(&ToWorker::GetReady);
        self.look_through_what_is_kept();
        self.ear.is_off = how.microphone_off;
        fetch::is_updated(self, how);
        fetch::begin(self, quietly);
        let own = self.settings.text("assistantCommand");
        // The first card also offers to let the other AI apps here use Windfall. Later the window looks for them when it is opened.
        let is_first = !self.settings.is("introduced", false);
        self.beside(move || {
            // Both look in many places, and the card waits for the slower one and not for one after the other.
            let apps = is_first.then(|| std::thread::spawn(wf_door::apps));
            (wf_brain::known(own.as_deref()), apps.and_then(|t| t.join().ok()).unwrap_or_default())
        }, move |a, (kins, apps)| {
            a.kins = kins;
            if is_first { a.seen.apps = apps; }
            a.renew_start();
            // Started by Windows, and nobody has asked for anything: it waits until they do.
            if quietly {}
            else if !a.settings.is("introduced", false) { fetch::first_minute(a); }
            // Seen now, and not when something is asked.
            else if a.me.start.is_none() && !fetch::is_telling(a) { let m = a.mind(); a.body.show(faces::trouble(&a.words, Why::NotThere, &m)); }
            desk::take_up(a);
            a.what_was_left();
        });
    }
    pub fn run(mut self, from: &Receiver<Happens>) -> Option<(wf_setup::New, PathBuf)> {
        self.settle();
        while !self.is_over {
            let wait = self.due().map(|d| Duration::from_millis(d.saturating_sub(self.now())));
            let h = match wait { None => from.recv().ok(), Some(w) => match from.recv_timeout(w) { Ok(h) => Some(h), Err(RecvTimeoutError::Timeout) => None, Err(RecvTimeoutError::Disconnected) => break } };
            let (t, name) = (Instant::now(), h.as_ref().map_or("time", Happens::name));
            self.happens(h);
            // Whoever waits for the leaf, the stop or their own hand waits for this.
            if t.elapsed() > Duration::from_millis(5) { log::note("slow", format!("{name}: {} ms", t.elapsed().as_millis())); }
        }
        self.body.end();
        // The workers go with us. Each is given the time to write down what was done until now: cut off in the middle of that, its last change might be one that
        // nobody can take back.
        let until = Instant::now() + LEAVES;
        for gone in self.desk.end().into_iter().chain(self.me.hands.end()) { let _ = gone.recv_timeout(until.saturating_duration_since(Instant::now())); }
        self.then.take()
    }
    pub fn happens(&mut self, h: Option<Happens>) {
        match h {
            None => {}
            Some(Happens::Hand(h)) => self.hand(h),
            Some(Happens::Heard(h)) => self.hear(h),
            Some(Happens::Did(d)) => self.did(d),
            Some(Happens::Brain(id, round, m)) => self.brain(id, round, m),
            Some(Happens::Worker(id, round, m)) => self.worker(id, round, m),
            Some(Happens::Call(c)) => self.call(c),
            Some(Happens::Gone(n)) => { self.calls.remove(&n); self.gave_up(n); self.take(ME, In::NoLonger(n)); }
            Some(Happens::Ready(f)) => f(self),
            Some(Happens::Shown) => self.open_window(""),
            Some(Happens::Quit) => self.is_over = true,
        }
        self.look_at_the_clock();
        self.settle();
    }
    fn due(&self) -> Option<Ms> {
        let ear = [self.ear.open.filter(|t| *t != Ms::MAX && !self.is_busy()), self.ear.pressed.filter(|_| !self.ear.holds).map(|p| p.0 + HOLD)];
        let later = self.kept.later.next().map(|at| self.now() + ((at - time::now()).max(0.0) as Ms).min(LOOKS));
        let rests = self.me.is_awake().then_some(self.me.last + RESTS);
        ear.into_iter().chain([self.door_until(), later, rests, self.me.flow.due(), self.desk.due(), self.guide.as_ref().map(|g| g.until), self.held.then_some(self.looks_at), fetch::due(self), self.stands.filter(|t| *t != Ms::MAX), self.undoing.is_none().then_some(self.tidies_at)]).flatten().min()
    }
    fn look_at_the_clock(&mut self) {
        let now = self.now();
        if let Some((at, _)) = self.ear.pressed && !self.ear.holds && at + HOLD <= now { self.ear.holds = true; self.ear.open = None; }
        if self.ear.open.is_some_and(|t| t <= now) && !self.is_busy() { self.close_talk(); }
        if self.me.flow.due().is_some_and(|d| d <= now) { self.take(ME, In::Time); }
        if self.guide.as_ref().is_some_and(|g| g.until <= now) { self.end_guide(false); }
        if let Some((Asker::Door(n), _)) = self.showing && self.door_until().is_some_and(|t| t <= now) { self.at_the_door(&format!("{n}:later")); }
        // What waits goes on when their hand is still again.
        if self.held && self.looks_at <= now { if self.body.idle() >= STILL { self.held = false; self.take(ME, In::CameBack); } else { self.looks_at = now + 500; } }
        if self.me.is_awake() && self.me.last + RESTS <= now && self.me.flow.is_idle() {
            self.me.last = now;
            // While somebody is there a fresh one stands ready.
            self.me.is_ready_kept = self.body.idle() < AWAY;
            self.take(ME, In::Afresh);
            self.me.is_ready_kept = true;
        }
        // It has stood for a minute: the version before it can go.
        if self.stands.is_some_and(|t| t <= now) { self.stands = Some(Ms::MAX); std::thread::spawn(wf_setup::stays_well); }
        // Not while something is taken back: that is what it would tidy.
        if self.tidies_at <= now && self.undoing.is_none() { self.look_through_what_is_kept(); }
        self.what_is_due();
        desk::look(self, now);
        fetch::look(self, now);
    }

    // ---- the talks

    /// Hands something to a talk and does what comes of it.
    pub fn take(&mut self, id: Id, i: In) {
        let now = self.now();
        let out = if id == ME {
            self.me.about = self.desk.about();
            let known = Known { words: &self.words, languages: &self.languages, reflexes: &self.kept.reflexes };
            self.me.take(now, i, &known)
        } else { match self.desk.talk(id) { Some(t) => t.take(now, i, &Nothing), None => return } };
        for o in out { self.obey(id, o); }
    }
    pub fn talk(&mut self, id: Id) -> Option<&mut Talk> { if id == ME { Some(&mut self.me) } else { self.desk.talk(id) } }
    fn brain(&mut self, id: Id, round: u64, m: FromBrain) {
        let Some(t) = self.talk(id) else { if let FromBrain::Started(Ok(b)) = m { b.end(); } return };
        // What it says itself counts for more than the file with its sign-in, which lies there also when that has run out.
        let is_in = m.is_signed_in().filter(|_| round == t.round());
        let who = is_in.and(t.start.as_ref()).map(|s| s.kin.id.clone());
        if let Some(i) = t.brain_says(round, m) { self.take(id, i); }
        // To their own command Windfall can sign nobody in. Of one that cannot be told without asking nothing is made up here.
        if let Some(k) = self.kins.iter_mut().find(|k| Some(&k.id) == who.as_ref() && k.id != "own" && k.signed_in != is_in && (is_in == Some(false) || k.signed_in.is_some())) {
            k.signed_in = is_in;
            self.renew_window();
        }
    }
    fn worker(&mut self, id: Id, round: u64, m: Option<FromWorker>) {
        if !self.talk(id).is_some_and(|t| t.hands.is_now(round)) { return; }
        match m {
            Some(FromWorker::Ready) => if id == ME { self.is_well(); },
            Some(m) => self.take(id, In::Worker(m)),
            // One that only had to write down what it kept is not followed by another.
            None if desk::has_gone(self, id) => {}
            None => self.take(id, In::WorkerGone),
        }
    }
    fn is_well(&mut self) {
        if self.stands.is_some() { return; }
        self.stands = Some(self.now() + LOOKS);
        std::thread::spawn(wf_setup::is_well);
    }

    fn obey(&mut self, id: Id, o: Out) {
        match o {
            Out::ForApp { ask, asked } => self.for_script(id, ask, &asked),
            Out::Say(t, asked) => if id == ME { self.aloud(&t, asked, asked); },
            Out::Remind => self.body.remind(),
            Out::Point(x, y) => if id == ME { self.body.point(x, y); },
            Out::Meant(m) => self.meant(m),
            Out::Went { reflex, well } => { let _ = self.kept.reflexes.went(&reflex, well, false).inspect_err(|e| log::note("keep", e)); }
            Out::Keeping { request, id: kept } => if id == ME { self.keeping(request, Some(kept)) } else { desk::keeping(self, id, kept, true) },
            Out::Kept { id: kept, changes, lasting, windows, .. } if id != ME => desk::kept(self, id, kept, changes, lasting.into_iter().chain(windows).collect()),
            Out::Kept { request, id: kept, changes, lasting, windows } => {
                let round = self.me.hands.round();
                if let Some(u) = self.undo.iter_mut().chain(self.undoing.as_mut().map(|t| &mut t.what)).find(|u| u.request == request) { (u.can, u.id, u.is_told, u.lasting, u.windows, u.round) = (changes > 0, kept.clone().filter(|_| changes > 0), true, lasting, windows, round); }
                let _ = match kept.filter(|_| changes > 0) { Some(k) => self.kept.activity.set_kept(&request, &k), None => self.kept.activity.not_kept(&request) };
            }
            Out::Undone { n, back, not } => self.undone(n, back.len(), &not),
            Out::NewWorker => if id == ME { self.fell_while_taking_back(); },
            Out::Closed(c) => if id == ME { self.closed(*c); } else { desk::closed(self, id, *c); },
            Out::Unanswered(q) if id != ME || !self.is_here() => desk::unanswered(self, id, &q),
            Out::Told(e) => self.told(id, e),
            Out::Saw(t) if id == ME && self.ear.open.is_some() => { let mut l = names_in(&t); l.extend(self.kept.memory.all().iter().flat_map(|f| names_in(&f.text))); self.body.likely(l); },
            _ => {}
        }
    }
    fn told(&mut self, id: Id, e: Event) {
        match e {
            Event::Plan(l) => { self.limits = l; desk::plan(self); }
            Event::Ready { session, models, .. } => if id != ME { desk::ready(self, id, session); } else if !models.is_empty() { self.models = Some((self.mind().id, models)); },
            _ => {}
        }
    }
    /// A few words that are for Windfall itself.
    fn meant(&mut self, m: Meant) {
        match m {
            Meant::Undo => self.undo_last(),
            Meant::UndoJob => self.undo_job(),
            Meant::Wrong => { if let Some(r) = self.undo.last().and_then(|u| u.reflex.clone()) { let _ = self.kept.reflexes.went(&r, false, true); } self.undo_last(); }
            Meant::Thanks | Meant::Done | Meant::Bye | Meant::No => { self.close_talk(); self.body.put_away(); }
            _ => {}
        }
    }

    /// It is over: the leaf, the voice, the lists.
    fn closed(&mut self, c: Closed) {
        let caller = self.calls.remove(&c.words.call).map(|call| { let name = call.name.clone(); answer_call(call, &c); name });
        if c.words.who == Who::Later && let Some(i) = self.doing_later.iter().position(|d| c.words.text.starts_with(&d.what.text)) && c.how != How::Replaced { let d = self.doing_later.remove(i); self.is_over_with(&d); }
        // What only looked somewhere is nothing that anybody would take back.
        let is_acted = faces::is_acted(&c);
        if is_acted && !self.undo.iter().any(|u| u.request == c.request) { self.keeping(c.request.clone(), None); }
        // Stopped in the middle, the script had no time to say whether something of it can be taken back: what is kept already can.
        if let Some(u) = self.undo.iter_mut().find(|u| u.request == c.request && !u.is_told) { u.can = c.can_undo || u.id.is_some(); }
        // What was dictated is nobody's business, and says itself whether it worked.
        if c.words.who == Who::Person && c.words.script.is_some() {
            if !matches!(c.how, How::Well | How::Unsure) || c.acts.is_empty() { self.body.show(Face::Card(Card { title: self.say("dictate.failed"), text: c.words.text.clone(), ..Card::default() })); }
            return;
        }
        if let Some(u) = self.undo.iter_mut().find(|u| u.request == c.request) { (u.title, u.reflex) = (one_line(&c.words.text, 60), c.reflex.clone()); }
        // Where all of it was done on the screen and stays, no button offers to take it back: that it cannot be is said when they ask for it.
        let is_kept = is_acted && c.can_undo;
        let only_tells = self.me.flow.ways.mode == "dryRun";
        if c.words.who == Who::Later && !self.is_here() { self.tell_later(format!("{}: {}", one_line(&c.words.text, 80), if matches!(c.how, How::Well | How::Unsure) { one_line(&c.answer, 300) } else { self.say("later.failed") })); }
        let face = faces::closed(&self.words, &c, &self.mind(), is_kept, only_tells);
        // Another app that has something to say to them says it under its own name, and only that: what it asked for and got is its own business.
        if let Some(name) = &caller && matches!(c.how, How::Well | How::Unsure) && !c.answer.trim().is_empty() && self.is_here() {
            let title = if name.is_empty() { self.say("settings.apps.other") } else { one_line(name, 40) };
            match &face { Some(Face::Line { text, button, .. }) => self.body.show(Face::Card(Card { title, text: text.clone(), buttons: button.clone().into_iter().collect(), ..Card::default() })), Some(Face::Card(f)) => self.body.show(Face::Card(Card { title, reply: None, ..f.clone() })), _ => {} }
        }
        if c.words.who != Who::Other && !(c.words.who == Who::Later && !self.is_here()) && let Some(f) = face {
            if matches!(c.how, How::Well | How::Unsure) { let t = if c.answer.is_empty() { match &f { Face::Line { text, .. } => text.clone(), _ => String::new() } } else { c.answer.clone() }; self.aloud(&t, true, false); }
            self.body.show(f);
        }
        if !c.scripts.is_empty() { self.lately.scripts.clone_from(&c.scripts); }
        // What another app did stands there, too, under its name; what it only looked at does not.
        if c.how != How::Replaced && (c.words.who != Who::Other || is_acted) {
            let said = match &caller { Some(name) => self.with("settings.history.by", &[("name", &if name.is_empty() { self.say("settings.apps.other") } else { name.clone() })]), None => c.words.text.clone() };
            let went = match c.how { How::Well => Went::Well, How::Unsure => Went::Unsure, How::Stopped | How::TookOver => Went::Stopped, _ => Went::Badly };
            let e = Entry { at: time::now(), said, answer: c.answer.clone(), acts: c.acts.iter().filter_map(|a| faces::done(&self.words, &a.shown)).collect(), went, kept: self.undo.iter().find(|u| u.request == c.request && u.can).and_then(|u| u.id.clone()), request: c.request.clone(), first_ms: c.first_ms.map(|m| m as u32), all_ms: c.all_ms as u32 };
            if let Err(e) = self.kept.activity.add(e) { log::note("keep", e); }
            log::note("request", format!("{:?} first {:?} all {} acts {}", c.how, c.first_ms, c.all_ms, c.acts.len()));
        }
        // An answer that asks something is waited for, and after any other there is time to say what comes next.
        if self.ear.is_used && (self.ear.open.is_some() || c.answer.trim_end().ends_with('?')) { self.open_talk(); }
    }
    /// Who is asked, for a trouble to be told with.
    pub fn mind(&self) -> Mind {
        let id = self.me.start.as_ref().map(|s| s.kin.id.clone()).or_else(|| self.settings.text("assistant")).unwrap_or_default();
        let name = self.kins.iter().find(|k| k.id == id).map_or_else(|| id.clone(), |k| k.name.clone());
        let other = self.kins.iter().find(|k| k.id != id && k.program.is_some() && k.signed_in == Some(true)).map(|k| (k.id.clone(), k.name.clone()));
        let until = self.limits.iter().filter(|l| l.is_over || l.used >= 1.0).filter_map(|l| l.until).reduce(f64::max).map(|t| self.clock(t));
        Mind { id, name, other, until }
    }
    /// A time as it is written here: "14:30", with the date when it is another day.
    pub fn clock(&self, at: f64) -> String {
        let (Some(c), Some(now)) = (time::local(at), time::local(time::now())) else { return String::new() };
        let t = wf_base::place::time(&c, None, false);
        if (c.year, c.month, c.day) == (now.year, now.month, now.day) { t } else { format!("{} {t}", wf_base::place::date(&c, None, None)) }
    }
    /// `asked`: they want to hear this one, whatever they have chosen.
    fn aloud(&mut self, t: &str, is_last: bool, asked: bool) {
        if !asked && !self.settings.is("enableLocalTts", false) { return; }
        let language = wf_words::language_of(t, &self.languages).unwrap_or(self.ear.language.as_str()).to_string();
        for l in wf_words::aloud(t).lines() { self.body.say(l, Some(&language), false); }
        self.body.say("", Some(&language), is_last);
    }

    // ---- what is seen

    /// After everything that happens: the question that stands, what goes on, how the ear listens, the icon.
    fn settle(&mut self) {
        self.questions();
        let f = self.face();
        if self.base.as_ref() != Some(&f) { self.body.show(f.clone()); self.base = Some(f); }
        self.listen();
        self.icon();
        // Ours are never taken for the person's.
        let own = self.body.own_windows();
        if own != self.own { self.own = own; let m = self.settings_for_a_worker(); self.me.hands.send(&m); self.desk.tell(&m); }
    }
    /// Who asks something now, and which of them stands on the screen: the first who asked, and the person's own talk before all that wait. One that
    /// stands there never makes way for another under somebody's finger.
    fn questions(&mut self) {
        let ids: Vec<Id> = std::iter::once(ME).chain(self.desk.ids()).collect();
        let mut now: Vec<Asker> = ids.into_iter().filter_map(|id| self.talk(id).and_then(|t| t.flow.question.as_ref()).map(|q| Asker::Talk(id, q.n))).collect();
        let mut door: Vec<u64> = self.wants.keys().copied().collect();
        door.sort_unstable();
        now.extend(door.into_iter().map(Asker::Door));
        self.asks.retain(|a| now.contains(a));
        for a in now { if !self.asks.contains(&a) { let is_first = matches!(a, Asker::Talk(ME, _)) && !self.asks.is_empty(); if is_first { self.asks.insert(1, a); } else { self.asks.push_back(a); } } }
        let first = self.asks.front().copied();
        let keeps_waiting = matches!(first, Some(Asker::Door(n)) if self.wants.get(&n).is_some_and(|w| w.is_gone || self.asks.iter().any(|a| match a { Asker::Talk(..) => true, Asker::Door(o) => self.wants.get(o).is_some_and(|o| !is_same_app(&o.from, &w.from)) })));
        if !keeps_waiting { self.crowded = None; } else if self.crowded.is_none() { self.crowded = Some(self.now()); }
        if first == self.showing.map(|s| s.0) { return; }
        if keeps_waiting { self.crowded = Some(self.now()); }
        if let Some((was, _)) = self.showing.take() { self.body.withdraw(&format!("{}:no", was.name())); }
        let Some(a) = first else { return };
        let at = self.now();
        let (face, may_say) = match a {
            Asker::Talk(id, n) => {
                let hears = self.ear.is_used && self.ear.ill.is_none();
                let Some(q) = self.talk(id).and_then(|t| t.flow.question.clone()) else { return };
                let number = (hears && q.press).then(|| self.a_number(&q));
                let Some(q) = self.talk(id).and_then(|t| { t.flow.is_shown(n, at, number); t.flow.question.clone() }) else { return };
                let by = if id == ME { self.me.flow.live.as_ref().and_then(|r| self.calls.get(&r.words.call)).map(|c| c.name.clone()) } else { None };
                let mut f = faces::question(&self.words, &a.name(), &q, hears);
                // Whose wish it is, when it is not the person's own.
                if let (Face::Question(f), Some(name)) = (&mut f, by) { let by = self.with("settings.history.by", &[("name", &if name.is_empty() { self.say("settings.apps.other") } else { name })]); f.note = if f.note.is_empty() { by } else { format!("{by}. {}", f.note) }; }
                (f, q.takes(q.number))
            }
            Asker::Door(n) => {
                let Some(w) = self.wants.get(&n) else { return };
                let name = if w.from.name.is_empty() { self.say("settings.apps.other") } else { w.from.name.clone() };
                let mut note = self.say("door.use.note");
                if w.from.signer.is_none() { note = format!("{} {note}", self.say("door.unknown")); }
                (Face::Question(wf_ui::Question { title: self.with("door.use", &[("name", &name)]), about: if w.from.signer.is_none() { vec![w.from.program.clone()] } else { Vec::new() }, is_exact: true, note, yes: button(format!("door:{n}:yes"), self.say("button.allow")), no: button(format!("door:{n}:no"), self.say("button.no")), seconds: (ANSWERS / 1000 + 5) as f32, ..wf_ui::Question::default() }), false)
            }
        };
        self.body.show(face);
        self.showing = Some((a, at));
        if self.ear.is_used && may_say { self.open_talk(); }
    }
    /// For the yes to something serious: not the last one, none that stands in the question, and none that is easily misheard.
    fn a_number(&mut self, q: &Asks) -> u32 {
        use std::hash::{BuildHasher, Hasher};
        let asked = q.asked.with.to_string();
        let there: HashSet<&str> = asked.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).collect();
        let all: Vec<u32> = (21..99).filter(|n| n % 10 != 0 && n % 11 != 0 && *n != self.ear.number && !there.contains(n.to_string().as_str())).collect();
        // Every one of these begins somewhere else.
        let dice = std::collections::hash_map::RandomState::new().build_hasher().finish();
        self.ear.number = all.get((dice % all.len().max(1) as u64) as usize).copied().unwrap_or(47);
        self.ear.number
    }
    /// What was said, when somebody else than the person's own talk asks: a job, or an app at the door. True when it was an answer to that.
    fn answers_another(&mut self, said: &str, sure: Option<f32>) -> bool {
        let Some((a, at)) = self.showing.filter(|s| !matches!(s.0, Asker::Talk(ME, _))) else { return false };
        let (yes, no, q) = match a {
            Asker::Talk(id, _) => { let Some(q) = self.talk(id).and_then(|t| t.flow.question.clone()) else { return false }; if q.asked.what == "ask" { return false; } let (y, n) = faces::answers(&self.words, &q); (y, n, Some(q)) }
            // Who is let in at the door stays there: that is always pressed.
            Asker::Door(_) => (self.say("button.allow"), self.say("button.no"), None),
        };
        let Some(answer) = wf_words::answer(said, &yes, &no, &self.languages) else { return false };
        match (answer.yes, sure) {
            (Some(false), _) => self.button(&format!("{}:no", a.name())),
            // Meant for it, heard well, and with its number where it needs one.
            (Some(true), Some(sure)) if sure >= 0.6 && self.ear.spoke >= at + READS_VOICE && q.is_some_and(|q| q.takes(answer.number)) => self.button(&format!("{}:yes", a.name())),
            (Some(true), Some(_)) => self.body.remind(),
            _ => {}
        }
        true
    }
    fn face(&self) -> Face {
        if self.ear.holds { return Face::Listening { text: self.ear.heard.as_ref().map(|h| h.0.clone()).unwrap_or_default(), sure: self.ear.heard.as_ref().map_or(0, |h| h.1), hint: self.say("dictate.hold") }; }
        if self.ear.writes { return Face::Working { doing: self.say("dictate.writing"), done: Vec::new(), remark: String::new(), whose_turn: String::new() }; }
        if let Some((text, sure)) = self.ear.heard.as_ref().filter(|h| !h.0.trim().is_empty()) { return Face::Listening { text: text.clone(), sure: *sure, hint: String::new() }; }
        if let Some(r) = self.me.flow.live.as_ref().filter(|r| r.is_sure && !(r.words.who == Who::Person && r.words.script.is_some())) {
            let Face::Working { doing, done, remark, whose_turn } = faces::working(&self.words, r, self.now()) else { return Face::Rest };
            let remark = match self.calls.get(&r.words.call) { Some(c) if !c.name.is_empty() => self.with("settings.history.by", &[("name", &c.name)]), _ => remark };
            return Face::Working { doing, done, remark, whose_turn };
        }
        if self.undoing.is_some() { return Face::Working { doing: self.say("undo.working"), done: Vec::new(), remark: String::new(), whose_turn: String::new() }; }
        if self.ear.open.is_some() && !self.line_open { return Face::Listening { text: String::new(), sure: 0, hint: self.with("leaf.listening.hint", &[("keys", &self.keys())]) }; }
        Face::Rest
    }
    pub fn keys(&self) -> String { self.settings.text("hotkey").unwrap_or_else(|| "Ctrl+Space".into()) }
    pub fn phrase(&self) -> String { self.settings.text("wakePhrase").unwrap_or_else(|| "hey windfall".into()) }
    /// Nothing but its name, said while it listens already.
    fn is_called(&self, t: &str) -> bool { wf_voice::is_phrase(t, &self.phrase(), &self.settings.list("wakeHeardAs")) }
    fn icon(&mut self) {
        let (keys, phrase) = (self.keys(), self.phrase());
        let is_open = self.ear.open.is_some();
        let tip = if let Some(t) = self.desk.title() { self.with("job.working", &[("title", &t)]) } else if is_open { self.say("leaf.listening") } else if !self.may_hear() { self.say("tray.tip.off") } else if self.wakes() { self.with("tray.tip", &[("phrase", &phrase), ("keys", &keys)]) } else { self.with("tray.tip.keys", &[("keys", &keys)]) };
        let items = panes::tray(self, is_open);
        // The icon is only touched when something of it is another than before.
        let now = format!("{tip}{items:?}");
        if self.tray != now { self.body.tray(&one_line(&tip, 120), items); self.tray = now; }
    }

    // ---- the ear

    pub fn may_hear(&self) -> bool { self.settings.is("enableVoiceSession", true) }
    pub fn wakes(&self) -> bool { self.may_hear() && !self.ear.is_off && self.settings.is("enableWakeWord", true) }
    /// Somebody is being listened to, or something goes on: the talk does not close under it.
    fn is_busy(&self) -> bool { self.ear.we_speak || self.ear.heard.is_some() || self.me.flow.live.is_some() || self.undoing.is_some() }
    fn listen(&mut self) {
        let is = if self.ear.holds { Listen::Held } else if !self.may_hear() { Listen::Off } else if self.ear.open.is_some() { Listen::Talk } else if panes::tries_phrase(self) { Listen::Phrase } else if self.wakes() { Listen::Wake } else { Listen::Off };
        if is != self.ear.is { self.ear.is = is; self.body.listen(is); }
    }
    pub fn open_talk(&mut self) {
        // From now on somebody is there who wants to know.
        self.fetched.is_quiet = false;
        let s = self.settings.number("endSessionAfterSeconds", 30, 0, 3600) as Ms;
        self.ear.open = Some(if s == 0 { Ms::MAX } else { self.now() + s * 1000 });
        self.me.wake();
    }
    pub fn is_open(&self) -> bool { self.ear.open.is_some() }
    pub fn close_talk(&mut self) { (self.ear.open, self.ear.heard) = (None, None); }
    /// The microphone cannot be used: said once with what helps, and then they may write.
    fn cannot_hear(&mut self) -> bool {
        let Some(ill) = self.ear.ill else { return false };
        let f = match ill {
            Ill::NotAllowed => line_with(Sign::Trouble, self.say("voice.blocked"), button("open:ms-settings:privacy-microphone", self.say("button.settings")), 0.0),
            Ill::NoPack => fetch::is_missed(self),
            Ill::Mute => line_with(Sign::Trouble, self.say("voice.weak"), button("window:talk", self.say("button.settings")), 0.0),
            Ill::NoVoice => return false,
            Ill::NoMicrophone | Ill::Other => { self.body.show(line(Sign::Trouble, self.say("voice.none"))); self.write(); return true; }
        };
        self.body.show(f);
        true
    }
    fn hand(&mut self, h: Hand) {
        match h {
            Hand::SpeakDown => {
                let now = self.now();
                if self.ear.last_press.take().is_some_and(|t| now - t < TWICE) { return self.write(); }
                self.ear.last_press = Some(now);
                self.body.hush();
                let was_open = self.ear.open.is_some();
                self.ear.pressed = Some((self.now(), was_open));
                self.ear.is_off = false;
                if !self.may_hear() { let _ = self.settings.set("enableVoiceSession", true); fetch::voices(self); }
                if self.held { self.held = false; self.take(ME, In::CameBack); }
                self.open_talk();
            }
            Hand::SpeakUp => {
                let Some((_, was_open)) = self.ear.pressed.take() else { return };
                // Held or not: what nobody can hear yet is not waited for.
                if std::mem::take(&mut self.ear.holds) && self.ear.ill != Some(Ill::NoPack) {
                    self.ear.writes = true;
                    self.ear.open = None;
                    if was_open { self.open_talk(); }
                } else if was_open && self.ear.ill != Some(Ill::NoPack) { self.close_talk(); self.body.discard(); } else if self.cannot_hear() { self.close_talk(); }
            }
            Hand::Write => self.write(),
            Hand::Esc => self.escape(),
            Hand::Stop => self.stop(),
            Hand::TookOver => {
                self.held = true;
                self.looks_at = self.now() + STILL.as_millis() as Ms;
                self.take(ME, In::TookOver);
            }
            Hand::Back => { self.is_there = true; self.me.wake(); self.came_back(); }
        }
    }
    fn escape(&mut self) {
        if self.ear.holds || self.ear.writes { (self.ear.holds, self.ear.writes, self.ear.pressed, self.ear.heard) = (false, false, None, None); self.body.discard(); return self.body.show(line(Sign::None, self.say("dictate.nothing"))); }
        if let Some((a, _)) = self.showing { return self.button(&format!("{}:no", a.name())); }
        if self.guide.is_some() { return self.end_guide(false); }
        self.body.hush();
        self.body.put_away();
        if self.me.flow.live.is_none() { self.close_talk(); }
    }
    pub fn stop(&mut self) {
        self.body.hush();
        self.close_talk();
        self.end_guide(false);
        let was = self.me.flow.live.is_some() || self.undoing.is_some();
        self.take(ME, In::Stop);
        if !desk::stop(self) && !was { self.body.show(line(Sign::None, self.say("leaf.stopped"))); }
    }
    /// A line to write in, where they speak otherwise.
    pub fn write(&mut self) {
        self.close_talk();
        self.ear.pressed = None;
        self.body.discard();
        self.body.hush();
        // The line takes the keyboard, so nothing may be typed meanwhile.
        if self.me.flow.live.as_ref().is_some_and(|r| r.is_sure && r.shows.is_some()) { self.take(ME, In::TookOver); }
        self.line_open = true;
        self.me.wake();
        self.me.hands.send(&ToWorker::GetReady);
        self.body.write_line(&self.say("line.hint"), self.lines.clone());
    }
    fn hear(&mut self, h: Heard) {
        match h {
            Heard::Level(v) => self.body.level(v),
            Heard::WeSpeak(yes) => { self.ear.we_speak = yes; if !yes && self.ear.open.is_some() { self.open_talk(); } }
            Heard::Trouble(ill) => { let is_new = self.ear.ill != Some(ill); self.ear.ill = Some(ill); if is_new && self.ear.open.is_some() && self.cannot_hear() { self.close_talk(); } }
            Heard::Well => self.ear.ill = None,
            Heard::Woken => { self.ear.is_used = true; self.body.hush(); self.open_talk(); self.take(ME, In::Speaks); }
            Heard::Speaks => { if panes::tries_phrase(self) { return; } self.ear.spoke = self.now(); self.ear.heard = Some((String::new(), 0)); self.body.hush(); if !self.ear.holds && !self.ear.writes { self.take(ME, In::Speaks); } }
            Heard::SoFar { text, sure } => if !panes::tries_phrase(self) { self.ear.heard = Some((text, sure)) },
            Heard::Maybe { text, language } => {
                if self.ear.holds || self.ear.writes || self.ear.open.is_none() || self.is_called(&text) { return; }
                self.ear.language = language;
                if self.answers_another(&text, None) { return; }
                self.take(ME, In::Maybe(text));
            }
            Heard::GoesOn => self.take(ME, In::GoesOn),
            Heard::Whole { text, language, sure } => {
                let was_heard = self.ear.heard.take().is_some_and(|h| !h.0.trim().is_empty());
                if panes::tries_phrase(self) { return panes::heard_phrase(self, &text); }
                if !language.is_empty() { self.ear.language = language; }
                if self.ear.writes || self.ear.holds { self.ear.writes = false; return self.dictate(&text); }
                if self.ear.open.is_none() { return; }
                // A noise that somebody's voice was looked for in keeps nobody's talk open. Who was heard badly may say it again.
                if was_heard || !text.trim().is_empty() { self.ear.is_used = true; self.open_talk(); }
                self.lately.scripts.truncate(20);
                if self.answers_another(&text, Some(sure)) { return; }
                // Called once more while it listens already: nothing that anybody would have to think about.
                let text = if self.is_called(&text) { String::new() } else { text };
                self.take(ME, In::Whole { text, sure });
            }
        }
    }
    /// What was said is written where the keyboard is. A script like any other, so that it is judged, and stopped by a hand.
    fn dictate(&mut self, t: &str) {
        let t = &crate::dictated::tidy(t, &self.ear.language, &self.languages);
        if t.trim().is_empty() { return self.body.show(line(Sign::None, self.say("dictate.nothing"))); }
        self.take(ME, In::Do(Said { text: t.clone(), who: Who::Person, script: Some(format!("type({})", Json::Str(t.clone()))), ..Said::default() }));
    }

    // ---- what is pressed and written

    fn did(&mut self, d: Did) {
        match d {
            Did::Leaf => { self.body.hush(); if self.ear.open.is_some() { self.close_talk(); self.body.discard(); } else if !self.cannot_hear() { self.ear.is_used = true; self.open_talk(); } }
            Did::Stop => { self.body.hush(); if self.me.flow.live.is_some() || self.undoing.is_some() { self.take(ME, In::Stop); } else { desk::stop(self); } }
            Did::Close => { self.body.hush(); if self.guide.is_some() { self.end_guide(false); } }
            Did::Button(id) => self.button(&id),
            Did::Unanswered(id) if id.starts_with("door:") => self.button(&id.replace(":no", ":later")),
            Did::Unanswered(id) if id.starts_with('q') => self.button(&id.replace(":no", &format!(":{}", wf_work::NOBODY))),
            Did::Yes(id) | Did::No(id) | Did::More(id) | Did::Unanswered(id) => self.button(&id),
            Did::Write => self.write(),
            Did::Wrote(t) => {
                self.line_open = false;
                if t.trim().is_empty() { return; }
                self.ear.is_used = false;
                if !wf_safe::holds_secret(&t) { self.lines.retain(|l| *l != t); self.lines.push(t.clone()); if self.lines.len() > 20 { self.lines.remove(0); } }
                if self.held { self.held = false; self.take(ME, In::CameBack); }
                self.take(ME, In::Do(Said { text: t, ..Said::default() }));
            }
            Did::LineClosed => self.line_open = false,
            Did::Copied => {}
            Did::Link(a) => self.body.open(&a),
            Did::RingDone(i) => self.ring_done(i),
            Did::Moved(x, y) => { let _ = self.settings.set("capsuleAt", Json::List(vec![Json::Num(x as f64), Json::Num(y as f64)])); self.looks(); }
            Did::Tray(id) => self.button(&id),
            Did::TrayPressed => self.open_window(""),
            Did::WindowClosed => { self.window = None; panes::closed(self); }
            Did::Set { row, value } => panes::set(self, &row, value),
            Did::RowButton { row, item, button } => panes::pressed(self, &row, item.as_deref(), &button),
            Did::Languages(_) => {}
        }
    }
    /// "q0:12:yes": a button of a question. False when it is none.
    fn reply(&mut self, id: &str) -> bool {
        let Some((talk, n, what)) = id.strip_prefix('q').and_then(|r| { let mut p = r.splitn(3, ':'); Some((p.next()?.parse::<Id>().ok()?, p.next()?.parse::<u64>().ok()?, p.next()?.to_string())) }) else { return false };
        let Some(reply) = self.talk(talk).and_then(|t| t.flow.question.as_ref()).filter(|q| q.n == n).map(|q| faces::reply_of(q, &what)) else { return true };
        self.take(talk, In::Pressed { question: n, reply });
        true
    }
    pub fn button(&mut self, id: &str) {
        if self.reply(id) { return; }
        let (what, with) = id.split_once(':').unwrap_or((id, ""));
        match what {
            "undo" => self.undo_one(Some(with)),
            "go_on" => { self.held = false; self.take(ME, In::GoOn); }
            "do" => self.take(ME, In::Do(Said { text: with.into(), ..Said::default() })),
            "open" => self.body.open(with),
            "window" => self.open_window(with),
            "connect" => self.open_window("ai"),
            "sign_in" | "sign_in_anew" => panes::sign_in(self, with, what == "sign_in_anew"),
            "use" => { panes::choose(self, with); self.take(ME, In::GoOn); }
            "afresh" => self.afresh(),
            "listen" => { (self.ear.is_used, self.ear.is_off) = (true, false); if self.ear.open.is_some() { self.close_talk(); } else if !self.cannot_hear() { self.open_talk(); } }
            "write" => self.write(),
            "wake" => { let on = !self.wakes(); self.ear.is_off = false; let _ = self.settings.set("enableWakeWord", on); if on && !self.may_hear() { let _ = self.settings.set("enableVoiceSession", true); fetch::voices(self); } self.hearing(); }
            "quit" => self.is_over = true,
            "facts_back" => self.put_facts_back(),
            "reflex_back" => self.put_reflex_back(),
            "later" => self.take_away(with),
            "later_undo" => { let is = matches!(self.kept.later.take_away(with), Ok(Some(_))); self.body.show(line(if is { Sign::Undone } else { Sign::None }, self.say(if is { "undo.done" } else { "undo.nothing" }))); self.renew_window(); }
            "later_back" => if let Some(a) = self.lately.taken.take() { let r = self.kept.later.put_back(a); self.is_back(&[r], "later.back"); self.renew_window(); },
            "snooze" => { let what = obj! { "at": "+10 minutes", "text": with }; let _ = self.kept.later.arrange(&what, "", time::now()); }
            "job" => desk::pressed(self, with),
            "update" => fetch::update(self),
            "door" => self.at_the_door(with),
            "link" => fetch::link(self, with, true),
            "unlink" => fetch::link(self, with, false),
            // Read, and that was all.
            "got_it" => {}
            _ => log::note("app", format!("a button nobody knows: {id}")),
        }
    }
    pub fn afresh(&mut self) {
        self.me.said.clear();
        self.take(ME, In::Afresh);
        self.body.show(line(Sign::Done, self.say("brain.afresh")));
    }
    pub fn open_window(&mut self, pane: &str) {
        self.window = Some(pane.into());
        let all = panes::all(self);
        self.body.window(all, pane);
        panes::look_up(self);
    }
    /// What is in the window has changed.
    pub fn renew_window(&mut self) { if self.window.is_some() { let all = panes::all(self); self.body.window(all, ""); } }

    // ---- what only the app can do for a script

    fn for_script(&mut self, id: Id, ask: u64, a: &Asked) {
        let t = |k: &str| a.with.get(k).text().to_string();
        let language = self.ear.language.clone();
        let only_tells = self.me.flow.ways.mode == "dryRun" && a.what != "show" && !a.with.get("list").is_true();
        let answer: Result<Json, String> = match a.what.as_str() {
            _ if only_tells => Err("nothing was done: the person has set Windfall to do nothing and only tell. Tell them what you would have done".into()),
            "show" if id == ME => return self.guide(id, ask, &a.with),
            // A job knows the person's screen as little as the person knows its own.
            "show" | "job" | "later" | "learn" | "save" if id != ME => Err(format!("{} is not for a job", a.what)),
            "remember" => self.kept.memory.keep(&t("about"), &t("text"), &language).map(|(new, old)| {
                self.say_line(Sign::Done, "memory.kept", &new.text, Some(("facts_back", "button.undo")));
                self.lately = Lately { kept: Some((new, old)), scripts: std::mem::take(&mut self.lately.scripts), ..Lately::default() };
                self.renew_start();
                Json::Bool(true)
            }),
            "forget" => self.kept.memory.forget(&t("text"), &language).map(|gone| {
                if gone.is_empty() { return Json::Bool(false); }
                let told = gone.iter().map(|f| f.text.as_str()).collect::<Vec<_>>().join("; ");
                self.say_line(Sign::Done, "memory.gone", &told, Some(("facts_back", "button.undo")));
                self.lately = Lately { facts: gone, scripts: std::mem::take(&mut self.lately.scripts), ..Lately::default() };
                self.renew_start();
                Json::Bool(true)
            }),
            "later" if a.with.get("list").is_true() => Ok(Json::List(self.kept.later.all().iter().map(|l| obj! { "id": l.id.as_str(), "when": self.when(l), "text": l.text.as_str(), "is_work": l.is_work }).collect())),
            "later" if a.with.has("remove") => { let l = self.kept.later.all().into_iter().find(|l| l.id == t("remove")); match l { Some(l) => { self.take_away(&l.id); Ok(Json::Bool(true)) } None => Err("nothing is arranged under that id: later() gives them".into()) } }
            "later" => self.arrange(id, &a.with),
            "job" => desk::asked(self, &a.with),
            // Words that were not said now are not learned: somebody else may want them to mean something one day.
            "learn" if !fixed_words(&t("words")).iter().all(|w| said_now(&self.me, w)) => Err("the words have to be those the person said, with gaps for what may change".into()),
            "learn" => match self.kept.reflexes.learn(&t("words"), &language, &t("script"), &wf_work::may_be_learned) { Ok(_) => Ok(Json::Bool(true)), Err(e) => { log::note("learn", &e); Err(e) } },
            "save" => self.save(&t("name")),
            other => Err(format!("Windfall has no {other}()")),
        };
        self.take(id, In::AppDid { ask, with: match answer { Ok(v) => v, Err(e) => obj! { "error": e } } });
    }
    fn say_line(&self, sign: Sign, key: &str, x: &str, b: Option<(&str, &str)>) {
        let text = self.with(key, &[("x", &one_line(x, 90))]);
        self.body.show(match b { Some((id, key)) => line_with(sign, text, button(id, self.say(key)), 0.0), None => line(sign, text) });
    }
    /// The last things that went well, under a name of the person's.
    fn save(&mut self, name: &str) -> Result<Json, String> {
        if self.lately.scripts.is_empty() { return Err("nothing has been done yet that could be saved".into()); }
        let script = self.lately.scripts.join("\n");
        let (new, old) = self.kept.reflexes.save(name, &self.ear.language, &script)?;
        let key = if old.is_some() { "routine.replaced" } else { "routine.saved" };
        self.body.show(line_with(Sign::Done, self.with(key, &[("name", name)]), button("reflex_back", self.say("button.undo")), 0.0));
        self.lately.reflex = Some((new, old));
        Ok(Json::Bool(true))
    }
    /// Says what came of putting something back, as it is: also when something newer had its place, or it could not be written.
    fn is_back(&mut self, came: &[Result<Back, String>], well: &str) {
        for e in came.iter().filter_map(|c| c.as_ref().err()) { log::note("keep", e); }
        let beside = came.iter().find_map(|c| if let Ok(Back::Beside(name)) = c { Some(name) } else { None });
        self.body.show(match beside {
            Some(name) => Face::Card(Card { text: self.with("undo.beside.newer", &[("file", name)]), ..Card::default() }),
            None if came.is_empty() => line(Sign::None, self.say("undo.nothing")),
            None if came.iter().any(|c| c.is_err()) => line(Sign::Trouble, self.say("undo.program")),
            None => line(Sign::Undone, self.say(well)),
        });
    }
    fn put_reflex_back(&mut self) {
        let mut came = Vec::new();
        if let Some(r) = self.lately.removed.take() { came.push(self.kept.reflexes.put_back(r)); }
        else if let Some((new, old)) = self.lately.reflex.take() {
            came.push(self.kept.reflexes.remove(&new.id).map(|r| if r.is_some() { Back::Whole } else { Back::There }));
            if let Some(o) = old { came.push(self.kept.reflexes.put_back(o)); }
        }
        self.is_back(&came, "undo.done");
        self.renew_window();
    }
    fn put_facts_back(&mut self) {
        let mut came: Vec<_> = std::mem::take(&mut self.lately.facts).into_iter().map(|f| self.kept.memory.put_back(f)).collect();
        if let Some((new, old)) = self.lately.kept.take() {
            came.push(self.kept.memory.take_away(&new).map(|is| if is { Back::Whole } else { Back::There }));
            if let Some(o) = old { came.push(self.kept.memory.put_back(o)); }
        }
        self.renew_start();
        self.is_back(&came, "undo.done");
        self.renew_window();
    }

    // ---- showing the way

    fn guide(&mut self, talk: Id, ask: u64, with: &Json) {
        let n = |j: &Json, k: &str| j.get(k).num().unwrap_or(0.0) as i32;
        let rings: Vec<Ring> = with.get("rings").list().iter().enumerate().map(|(i, r)| Ring { at: wf_base::shape::Rect::new(n(r, "x"), n(r, "y"), n(r, "w"), n(r, "h")), text: { let t = r.get("text").text(); if t.trim().is_empty() { self.say("guide.press") } else { t.into() } }, is_later: i > 0 }).collect();
        // Nothing to point at any more: they have done it in another way.
        if rings.is_empty() { if self.guide.as_ref().is_some_and(|g| g.talk == talk) { self.end_guide(true); } return self.take(talk, In::AppDid { ask, with: Json::Bool(false) }); }
        self.body.rings(rings.clone());
        self.guide = Some(Guide { ask, talk, rings, at: 0, until: self.now() + 90_000 });
    }
    fn ring_done(&mut self, _i: usize) {
        let until = self.now() + 90_000;
        let Some(g) = &mut self.guide else { return };
        g.at += 1;
        g.until = until;
        if g.at >= g.rings.len() { return self.end_guide(true); }
        let left: Vec<Ring> = g.rings.iter().skip(g.at).enumerate().map(|(i, r)| Ring { is_later: i > 0, ..r.clone() }).collect();
        self.body.rings(left);
    }
    fn end_guide(&mut self, well: bool) {
        let Some(g) = self.guide.take() else { return };
        self.body.rings(Vec::new());
        self.take(g.talk, In::AppDid { ask: g.ask, with: Json::Bool(well) });
    }

    // ---- taking back

    fn keeping(&mut self, request: String, id: Option<String>) {
        self.undo.retain(|u| u.request != request);
        self.undo.push(Undoable { request, at: time::now(), can: id.is_some(), id, ..Undoable::default() });
        if self.undo.len() > 60 { self.undo.remove(0); }
    }
    /// The same as [`App::beside`], with the folder in which everything is kept: nothing is taken back until it is done.
    pub fn beside_kept<T: Send + 'static>(&mut self, work: impl FnOnce(&std::path::Path) -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        self.at_kept += 1;
        let undo = self.home.join("undo");
        self.beside(move || work(&undo), move |a, t| { a.at_kept = a.at_kept.saturating_sub(1); then(a, t) });
    }
    /// Lets go what is too old to be taken back. What was going on when Windfall ended the last time stands in no list yet: it is put there, so that it can be
    /// taken back like the rest.
    fn look_through_what_is_kept(&mut self) {
        self.tidies_at = self.now() + TIDIES;
        let (home, needed, cleared) = (self.home.clone(), self.needed(), self.cleared());
        let ids = |all: Vec<Entry>| all.into_iter().filter_map(|e| e.kept).flat_map(|k| k.split(',').map(str::to_string).collect::<Vec<_>>()).collect::<HashSet<String>>();
        // All of the list, however long it is: what stands there is not put there again.
        self.beside_kept(move |undo| { let all = kept::look_through(undo, &needed, cleared); (all, ids(Activity::open(&home).0.last(usize::MAX))) }, move |a, ((all, is_clear), mut known)| {
            if is_clear { a.is_cleared(cleared); }
            known.extend(ids(a.kept.activity.last(100)));
            known.extend(a.desk.jobs.all().into_iter().flat_map(|j| j.kept));
            known.extend(a.undo.iter().chain(a.undoing.as_ref().map(|t| &t.what)).filter_map(|u| u.id.clone()));
            for k in all.into_iter().rev().filter(|k| !k.changes.is_empty() && !known.contains(&k.id)) {
                let e = Entry { at: k.at, said: k.title, went: Went::Unsure, request: k.id.clone(), kept: Some(k.id), ..Entry::default() };
                if let Err(e) = a.kept.activity.add(e) { log::note("keep", e); }
            }
        });
    }
    /// What is kept and still offered to be taken back: of every job that is not over or ended in the last days, and of what was asked for since the start. Else the
    /// first steps of a big job would go while its last ones stay, and half of it would come back.
    fn needed(&self) -> Vec<String> {
        let from = time::now() - UNDO_FOR;
        let of_jobs = self.desk.jobs.all().into_iter().filter(|j| !matches!(j.state, JobState::Done | JobState::Stopped | JobState::Failed) || j.ended > from).flat_map(|j| j.kept);
        of_jobs.chain(self.undo.iter().filter(|u| u.at > from).filter_map(|u| u.id.clone())).collect()
    }
    /// The last of what the person asked for themselves, as far as it can still be taken back: known from the list, for what was done before this start.
    fn last_kept(&self) -> Option<Entry> {
        let from = time::now() - UNDO_FOR;
        for n in [100, 1000, usize::MAX] {
            let all = self.kept.activity.last(n);
            // Further back than it is kept there is nothing.
            let is_all = all.len() < n || all.last().is_some_and(|e| e.at < from);
            if let Some(e) = all.into_iter().find(|e| !e.request.starts_with(JOB) && e.kept.is_some() && e.went != Went::Undone && e.at > from) { return Some(e); }
            if is_all { return None; }
        }
        None
    }
    fn undo_last(&mut self) {
        // What a request was stopped in stands last in the list as well. After a start, what was done before it is known from the list of what was done.
        if let Some(r) = self.undo.last().map(|u| u.request.clone()) { return self.undo_one(Some(&r)); }
        match self.last_kept() { Some(e) => self.undo_kept(&e.request, e.kept), None => self.body.show(line(Sign::None, self.say("undo.nothing"))) }
    }
    /// "Undo the last job": that one, and never something else for it, neither what they asked for themselves nor a job before it.
    fn undo_job(&mut self) {
        let all = self.desk.jobs.all();
        let is_over = |j: &&wf_keep::Job| matches!(j.state, JobState::Done | JobState::Stopped | JobState::Failed) && j.ended > time::now() - UNDO_FOR;
        let last = all.iter().filter(is_over).max_by(|a, b| a.ended.total_cmp(&b.ended));
        // One that was begun after it is the last one now, and it is not over yet.
        if all.iter().any(|j| matches!(j.state, JobState::Works | JobState::Rests) && last.is_none_or(|l| j.begun > l.ended)) { return self.body.show(line(Sign::None, self.say("undo.busy"))); }
        match last { Some(j) => self.undo_one(Some(&format!("{JOB}{}", j.id))), None => self.body.show(line(Sign::None, self.say("undo.nothing"))) }
    }
    /// What was kept of a request: of a job it stands with the job, of any other in the list of what was done, however long that is.
    fn kept_of(&self, request: &str) -> Option<String> {
        if let Some(j) = request.strip_prefix(JOB).and_then(|j| self.desk.job(j)) { return (!j.kept.is_empty()).then(|| j.kept.join(",")); }
        let find = |n| self.kept.activity.last(n).into_iter().find(|e| e.request == request);
        find(100).or_else(|| find(usize::MAX)).and_then(|e| e.kept)
    }
    /// By the name of its request.
    pub fn undo_one(&mut self, request: Option<&str>) {
        let Some(name) = request else { return self.undo_last() };
        let kept = if self.undo.iter().any(|u| u.request == name) { None } else { self.kept_of(name) };
        self.undo_kept(name, kept);
    }
    /// `kept` is the name of what was kept in files, for a request from before this start of Windfall, or for a job.
    fn undo_kept(&mut self, request: &str, kept: Option<String>) {
        if self.undoing.is_some() { return; }
        let job = request.strip_prefix(JOB);
        // Taken back in the middle of it, what is still being done would stand on what is no longer there.
        if self.me.flow.live.is_some() || job.is_some_and(|j| self.desk.works_at(j)) { return self.body.show(line(Sign::None, self.say("undo.busy"))); }
        let what = match self.undo.iter().position(|u| u.request == request) {
            // What cannot be taken back is said, by its name where that is known, and nothing older is touched for it. Not known yet is what the worker still
            // writes down: that is asked for all the same.
            Some(i) if !self.undo[i].can && (self.undo[i].is_told || !self.me.flow.writes_down(Some(request))) => { let s = self.undo[i].stays(self.me.hands.round()); return self.stays(&s); }
            Some(i) => self.undo.remove(i),
            None => {
                let lasting = job.map(|j| self.desk.stays(j)).unwrap_or_default();
                if kept.is_none() { return if lasting.is_empty() { self.body.show(line(Sign::None, self.say("undo.nothing"))) } else { self.stays(&lasting) }; }
                Undoable { request: request.into(), can: true, id: kept, lasting, ..Undoable::default() }
            }
        };
        self.numbers += 1;
        let (n, stop) = (self.numbers, format!("{}undo-{}", self.me.flow.ways.prefix, self.numbers));
        let ids: Vec<String> = what.id.iter().flat_map(|i| i.split(',')).map(str::to_string).collect();
        self.undoing = Some(TakesBack { what, n, stop: stop.clone(), sent: 0 });
        self.take(ME, In::Undoing(Some(stop)));
        let others = self.desk.at_work();
        if others.is_empty() && self.at_kept == 0 { return self.take_back(); }
        // A job that works on the same files would stand on what is no longer there, too. Which files those are takes a look at the disk.
        self.beside_kept(move |undo| kept::touch(undo, &ids, &others), move |a, is| {
            if a.undoing.as_ref().is_none_or(|t| t.n != n) { return; }
            if !is { return a.take_back(); }
            let Some(t) = a.undoing.take() else { return };
            if !t.what.request.starts_with(JOB) { a.undo.push(t.what); }
            a.body.show(line(Sign::None, a.say("undo.busy")));
            a.goes_on_after_taking_back();
        });
    }
    /// Something is being taken back: until that is over nothing is begun.
    pub fn takes_back(&self) -> bool { self.undoing.is_some() }
    /// The worker is told to take it back.
    fn take_back(&mut self) {
        let Some(t) = &mut self.undoing else { return };
        t.sent += 1;
        let m = ToWorker::Undo { n: t.n, request: t.what.request.clone(), id: t.what.id.clone(), stop: t.stop.clone() };
        self.me.hands.send(&m);
    }
    /// There is a new worker. What the one before it was taking back is taken up by this one, once, unless they have said stop: what is back already stays back.
    fn fell_while_taking_back(&mut self) {
        let Some(t) = self.undoing.as_ref().filter(|t| t.sent > 0) else { return };
        if t.sent == 1 && !self.me.hands.is_stopped(&t.stop) { return self.take_back(); }
        self.undone(t.n, 0, &[Left::new("", "later")]);
    }
    /// It was done on the screen, and there is nothing to take back.
    fn stays(&self, s: &[Shown]) { self.body.show(if faces::on_the_screen(&self.words, s).is_empty() { line(Sign::None, self.say("undo.program")) } else { faces::undone(&self.words, 0, &[], s, None) }); }
    fn undone(&mut self, n: u64, back: usize, not: &[Left]) {
        // Somebody who was given up may still answer.
        if self.undoing.as_ref().is_none_or(|t| t.n != n) { return; }
        let Some(t) = self.undoing.take() else { return };
        // Something stays as it is, and they have to read that first: an update would take it away from under their eyes.
        if !not.is_empty() || !faces::on_the_screen(&self.words, &t.what.stays(self.me.hands.round())).is_empty() { self.fetched.is_wanted = false; }
        self.has_taken_back(t.what, if t.sent > 1 && not.is_empty() { back.max(1) } else { back }, not);
        self.goes_on_after_taking_back();
    }
    /// What waited for it.
    fn goes_on_after_taking_back(&mut self) {
        if std::mem::take(&mut self.forgets) { self.say_no_more_of_it(); }
        if fetch::has_waited(self) { return; }
        self.take(ME, In::Undoing(None));
        desk::next(self);
    }
    fn has_taken_back(&mut self, mut u: Undoable, back: usize, not: &[Left]) {
        // Open in a program, the disk is full, a stick was pulled out: they do something about it and ask for the rest once more. What nobody can do
        // anything about is not tried for ever.
        let again = not.iter().any(|l| matches!(l.why.as_str(), "open" | "away")) || (not.iter().any(Left::may_pass) && (back > 0 || !u.was_tried));
        let stays = u.stays(self.me.hands.round());
        self.body.show(faces::undone(&self.words, back, not, &stays, again.then_some(u.request.as_str())));
        if again {
            u.was_tried = true;
            // Said once is enough.
            (u.lasting, u.windows) = (Vec::new(), Vec::new());
            if !u.request.starts_with(JOB) { self.undo.push(u); }
            return self.renew_window();
        }
        if let Some(j) = u.request.strip_prefix(JOB) { self.desk.nothing_kept(j); }
        if let Some(r) = &u.reflex { let _ = self.kept.reflexes.went(r, false, true); }
        if !u.request.is_empty() { let _ = self.kept.activity.mark(&u.request, Went::Undone); }
        let title = if u.title.is_empty() { "the last thing".to_string() } else { format!("\"{}\"", u.title) };
        let left: Vec<String> = not.iter().map(|l| one_line(&l.what, 120)).chain(faces::on_the_screen(&self.words, &stays)).collect();
        self.me.news.push(format!("The person has undone {title}. Put back: {back}. Left as it is: {}.", if left.is_empty() { "nothing".into() } else { left.join("; ") }));
        self.renew_window();
    }
    /// They have cleared the list: nothing says any more what was done, also not where it is kept for taking back.
    pub fn say_no_more_of_it(&mut self) {
        for u in &mut self.undo { u.title.clear(); }
        if let Some(t) = &mut self.undoing { t.what.title.clear(); self.forgets = true; return; }
        let cleared = self.cleared();
        self.beside_kept(kept::without_titles, move |a, is_clear| if is_clear { a.is_cleared(cleared); });
    }
    /// When they cleared the list, as long as something that was done before that may still say what it was. It stands in the settings, so that it holds after a start.
    fn cleared(&self) -> Option<f64> { self.settings.get("clearedBefore").num() }
    /// Nothing of it says that any more. They may have cleared the list once more since.
    fn is_cleared(&mut self, when: Option<f64>) { if when.is_some() && self.cleared() == when && let Err(e) = self.settings.set("clearedBefore", Json::Null) { log::note("settings", e.to_string()); } }

    // ---- later

    /// "Today 14:30", "Every day 08:00".
    pub fn when(&self, a: &Arranged) -> String {
        let now = time::now();
        let at = self.clock(a.next);
        let plain = || {
            let (c, n, t) = (time::local(a.next), time::local(now), time::local(now + time::DAY));
            let same = |a: &Option<time::Clock>, b: &Option<time::Clock>| matches!((a, b), (Some(a), Some(b)) if (a.year, a.month, a.day) == (b.year, b.month, b.day));
            let clock = c.as_ref().map(|c| wf_base::place::time(c, None, false)).unwrap_or_default();
            if same(&c, &n) { self.with("when.today", &[("time", &clock)]) } else if same(&c, &t) { self.with("when.tomorrow", &[("time", &clock)]) } else { at.clone() }
        };
        let Some(every) = &a.every else { return plain() };
        let mut p = every.split_whitespace();
        let (n, unit) = match (p.next(), p.next()) { (Some(n), Some(u)) => (n.to_string(), u.to_string()), (Some(u), None) => ("1".into(), u.to_string()), _ => return plain() };
        let key = match unit.trim_end_matches('s') { "minute" => "when.minutes", "hour" => "when.hours", "day" => "when.days", "weekday" => { let c = time::local(a.next).map(|c| wf_base::place::time(&c, None, false)).unwrap_or_default(); return self.with("when.weekdays", &[("time", &c)]); } "week" => "when.weeks", "month" => "when.months", "year" => "when.years", _ => return self.with("when.next", &[("x", every), ("time", &plain())]) };
        self.with("when.next", &[("x", &self.with(key, &[("n", &n)])), ("time", &plain())])
    }
    fn arrange(&mut self, id: Id, with: &Json) -> Result<Json, String> {
        // The worker knows what they said and answered on the way, and whether they have read the text and said yes to it.
        let said = with.get("theirs").str().map(str::to_string).or_else(|| self.talk(id).and_then(|t| t.flow.live.as_ref()).map(|r| r.words.theirs().to_string())).unwrap_or_default();
        let now = time::now();
        let a = self.kept.later.arrange(with, &said, now)?;
        let when = self.when(&a);
        // The very same was arranged already: there is nothing new to take back, and undoing it would take away what they had before.
        let is_new = a.made >= now;
        let key = if a.is_work { "later.todo" } else { "later.set" };
        let text = self.with(key, &[("when", &when)]);
        self.body.show(if is_new { line_with(Sign::Time, text, button(format!("later_undo:{}", a.id), self.say("button.undo")), 0.0) } else { line(Sign::Time, text) });
        self.renew_window();
        Ok(Json::Str(format!("arranged: {when}")))
    }
    pub fn take_away(&mut self, id: &str) {
        let Ok(Some(a)) = self.kept.later.take_away(id) else { return };
        self.body.show(line_with(Sign::Done, self.with("later.removed", &[("x", &one_line(&a.text, 60))]), button("later_back", self.say("button.undo")), 0.0));
        self.lately.taken = Some(a);
        self.renew_window();
    }
    fn what_is_due(&mut self) {
        let now = time::now();
        if self.kept.later.next().is_none_or(|n| n > now) { return; }
        let due = match self.kept.later.due(now) { Ok(d) => d, Err(e) => return log::note("later", e) };
        for d in due {
            let is_late = now - d.was_for > 120_000.0;
            let at = if is_late { format!("{} ", self.clock(d.was_for)) } else { String::new() };
            if !d.what.is_work {
                if !is_late { self.body.ring_out(); }
                let text = format!("{at}{}", d.what.text);
                if !self.is_here() { self.untold.push((d.was_for, d.what.text.clone())); }
                self.body.show(Face::Card(Card { title: self.say("later.reminder"), text: text.clone(), buttons: vec![button(format!("snooze:{}", d.what.text), self.say("button.snooze"))], seconds: 60.0, ..Card::default() }));
                self.aloud(&text, true, false);
                self.is_over_with(&d);
            } else if now - d.was_for > TOO_LATE {
                self.not_done(&d, &format!("{at}{}\n\n{}", d.what.text, self.say("later.late")));
            } else { self.doing_later.push(d.clone()); self.take(ME, In::Do(Said { text: d.what.text, theirs: Some(d.what.said), who: Who::Later, ..Said::default() })); }
        }
        self.renew_window();
    }
    fn is_over_with(&mut self, d: &Due) { let _ = self.kept.later.over(d).inspect_err(|e| log::note("later", e)); }
    /// What was arranged and not done: they say whether it is to be done now.
    fn not_done(&mut self, d: &Due, text: &str) {
        self.body.show(Face::Card(Card { text: text.into(), buttons: vec![button(format!("do:{}", d.what.text), self.say("button.now"))], seconds: 60.0, ..Card::default() }));
        self.is_over_with(d);
    }
    /// Windfall ended in the middle of it the last time, and nobody knows how far it came: never done again by itself.
    fn what_was_left(&mut self) {
        for d in self.kept.later.left() {
            let at = self.clock(d.was_for);
            if d.what.is_work { self.not_done(&d, &format!("{at} {}\n\n{}", d.what.text, self.say("later.failed"))); } else { self.untold.push((d.was_for, d.what.text.clone())); self.is_over_with(&d); }
        }
        if self.is_here() { self.came_back(); }
    }
    pub fn is_here(&self) -> bool { self.body.idle() < Duration::from_secs(60) }
    /// Somebody is at the computer again: what came while they were away.
    fn came_back(&mut self) {
        desk::tell_what_is_untold(self);
        let all = std::mem::take(&mut self.untold);
        if all.is_empty() { return; }
        let text = all.iter().map(|(at, t)| format!("- {} {t}", self.clock(*at))).collect::<Vec<_>>().join("\n");
        self.body.show(Face::Card(Card { title: self.say("later.away"), text, seconds: 60.0, ..Card::default() }));
    }
    pub fn tell_later(&mut self, t: String) { self.untold.push((time::now(), t)); }

    // ---- the door

    fn call(&mut self, c: Call) {
        self.numbers += 1;
        let n = self.numbers;
        if c.what == FromDoor::Ping { return c.answer.give(Ok(vec![wf_door::Part::Text(wf_setup::version().into())]), true); }
        self.watch(n, c.stop);
        let w = Wants { answer: c.answer, from: c.from, what: c.what, is_gone: false };
        // Asked before anything of it is done: also what only looks sees the person's screen.
        if self.is_let_in(&w.from) { self.let_in(n, w); } else { self.wants.insert(n, w); }
    }
    fn is_let_in(&self, c: &wf_door::Caller) -> bool { c.ours.is_some() || c.mark.as_ref().is_some_and(|m| self.settings.list("mayUse").contains(m)) || self.let_in.contains(&(c.pid, c.since, c.program.clone())) }
    fn let_in(&mut self, n: u64, w: Wants) {
        match w.what {
            FromDoor::Ping => {}
            FromDoor::Memory => w.answer.give(Ok(vec![wf_door::Part::Text(self.kept.memory.told())]), true),
            FromDoor::Script(s) => {
                self.calls.insert(n, Caller { answer: Some(w.answer), name: w.from.name });
                self.take(ME, In::Do(Said { who: Who::Other, script: Some(s), call: n, ..Said::default() }));
            }
        }
    }

    /// Told when they go away, so that nothing is done for nobody. It ends with the call, since the door sets it then, too.
    fn watch(&self, n: u64, stop: wf_base::stop::Stop) {
        let to = self.to.clone();
        std::thread::spawn(move || { while stop.rest(Duration::from_secs(3600)) {} let _ = to.send(Happens::Gone(n)); });
    }
    fn door_until(&self) -> Option<Ms> { self.showing.filter(|s| matches!(s.0, Asker::Door(_))).map(|s| (s.1 + ANSWERS).min(self.crowded.map_or(Ms::MAX, |t| t + MAKES_WAY))) }
    /// Whoever wanted something has gone away, or has no patience left. Its question stays under the person's eyes for a while: they may have come to answer it.
    fn gave_up(&mut self, n: u64) {
        if self.showing.is_some_and(|s| s.0 == Asker::Door(n)) { if let Some(w) = self.wants.get_mut(&n) { w.is_gone = true; } } else if let Some(w) = self.wants.remove(&n) { self.knock(w.from); }
    }
    /// It can still be let in, from the settings. One of which nothing at all is known cannot: it would be anybody.
    fn knock(&mut self, from: wf_door::Caller) {
        if from.pid == 0 && from.mark.is_none() || self.is_let_in(&from) || self.wants.values().any(|w| is_same_app(&w.from, &from)) { return; }
        self.knocked.retain(|k| !is_same_app(&k.1, &from));
        self.numbers += 1;
        self.knocked.push((self.numbers, from));
        if self.knocked.len() > 8 { self.knocked.remove(0); }
        self.renew_window();
    }
    /// "12:yes": that app may use the computer through us, from now on. "12:later": nobody has answered, and that is no "no".
    fn at_the_door(&mut self, what: &str) {
        let Some((n, answer)) = what.split_once(':').and_then(|(n, y)| Some((n.parse::<u64>().ok()?, y))) else { return };
        // Nobody has read it so quickly: that press was for what stood there before.
        if answer == "yes" && !self.showing.is_some_and(|(a, at)| a == Asker::Door(n) && self.now() >= at + READS) { return; }
        let Some(w) = self.wants.remove(&n) else { return };
        if answer == "yes" { let from = w.from.clone(); if !w.is_gone { self.let_in(n, w); } return self.may_use(&from); }
        // What else it wants already is answered with the same.
        let rest: Vec<u64> = self.wants.iter().filter(|(_, o)| is_same_app(&o.from, &w.from)).map(|(n, _)| *n).collect();
        let (from, is_no) = (w.from.clone(), answer != "later");
        for o in rest.into_iter().filter_map(|n| self.wants.remove(&n)).chain([w]) { o.answer.give(Err(if is_no { "the person said no" } else { NOT_YET }.into()), is_no); }
        if !is_no { self.knock(from); }
    }
    /// Where nobody knows for certain who asks, it is for as long as that program runs; and where nothing is known, for what it asked just now.
    pub fn may_use(&mut self, from: &wf_door::Caller) {
        match &from.mark {
            Some(m) => { let mut l = self.settings.list("mayUse"); if !l.contains(m) { l.push(m.clone()); let _ = self.settings.set("mayUse", Json::List(l.into_iter().map(Json::Str).collect())); } }
            None if from.pid != 0 => { self.let_in.insert((from.pid, from.since, from.program.clone())); }
            None => {}
        }
        self.knocked.retain(|k| !is_same_app(&k.1, from));
        let mut rest: Vec<u64> = self.wants.iter().filter(|(_, o)| self.is_let_in(&o.from)).map(|(n, _)| *n).collect();
        rest.sort_unstable();
        for n in rest { if let Some(w) = self.wants.remove(&n) && !w.is_gone { self.let_in(n, w); } }
        self.renew_window();
    }

    // ---- settings

    /// Everything that hangs on what the person has chosen. After each change.
    pub fn read_settings(&mut self) {
        let own = self.settings.text("language").filter(|l| l != "auto").unwrap_or_else(|| wf_words::of_windows().first().cloned().unwrap_or_else(|| "en".into()));
        self.words = Words::of(&own);
        self.languages = spoken(&chosen_languages(&self.settings), &wf_words::of_windows());
        if self.ear.language.is_empty() || !self.languages.contains(&self.ear.language) { self.ear.language = self.languages.first().cloned().unwrap_or_else(|| "en".into()); }
        self.me.flow.ways.mode = wf_mode(&self.settings);
        self.looks();
        self.hearing();
        self.body.shortcuts(Shortcuts { speak: self.keys(), write: String::new(), esc_twice_ms: self.settings.number("doubleEscWindowMs", 900, 300, 3000) as u32, moved_px: self.settings.number("humanInterruptMouseDeltaPx", 16, 4, 400) as i32 });
        let m = self.settings_for_a_worker();
        self.me.hands.send(&m);
        self.desk.tell(&m);
        self.renew_start();
    }
    pub fn settings_for_a_worker(&self) -> ToWorker {
        let l = |k: &str| Json::List(self.settings.list(k).into_iter().map(Json::Str).collect());
        ToWorker::Settings { private: obj! { "programs": l("privacyExcludeProcesses"), "titles": l("privacyExcludeTitlePatterns"), "fields": l("protectedControlPatterns") }, own: self.body.own_windows(), language: self.words.language().into(), tells: self.tells_facts() }
    }
    /// 0.17 asked whether their assistant may know what computer this is. There is no switch for it any more, and a No still holds.
    fn tells_facts(&self) -> bool { !self.settings.was_broken() && self.settings.is("tellAboutComputer", true) }
    pub fn looks(&self) {
        let s = |k: &str| self.say(k);
        let at = self.settings.get("capsuleAt");
        let place = match at.list() { [x, y] => x.num().zip(y.num()).map(|(x, y)| (x as f32, y as f32)), _ => None };
        self.body.looks(Looks {
            keep_leaf: self.settings.is("keepLeafOnScreen", false), place, in_captures: self.settings.is("showInRecordings", false), is_solid: false, language: self.words.language().into(),
            labels: wf_ui::Labels { stop: s("button.stop"), close: s("button.close"), copy: s("button.copy"), copied: s("button.copied"), write_instead: s("button.type"), send: s("button.send"), find: s("settings.find"), nothing: s("leaf.nothing"), press_keys: s("settings.keys.choose") },
        });
    }
    pub fn hearing(&self) {
        let always = self.words_for_stop();
        self.body.hears(Hearing { folder: self.home.join("models"), languages: self.languages.clone(), wake: (self.wakes() || panes::tries_phrase(self)).then(|| panes::phrase(self)), wake_heard_as: self.settings.list("wakeHeardAs"), microphone: self.settings.text("microphone"), always });
    }
    fn words_for_stop(&self) -> Vec<String> { let mut l: Vec<String> = self.languages.iter().map(|l| Words::of(l).say("button.stop", &[]).to_lowercase()).collect(); l.push("stop".into()); l.sort(); l.dedup(); l }
    /// Who is asked, from what is on this computer and what the person has chosen.
    pub fn renew_start(&mut self) {
        let chosen = self.settings.text("assistant");
        let is_here = |k: &&Kin| k.program.is_some() || k.id == wf_brain::NET || k.id == wf_brain::CHATGPT;
        let of = |id: &str| self.kins.iter().find(|k| k.id == id).filter(is_here);
        let kin = match &chosen {
            Some(id) => of(id),
            // The one that was found first stays for as long as it is here, also when nobody is signed in to it any more: what they say goes to no other
            // company without a word. Only a command of their own goes before it.
            None => of("own").or_else(|| self.me.start.as_ref().and_then(|s| of(&s.kin.id))).or_else(|| wf_brain::best(&self.kins)),
        };
        let start = kin.cloned().map(|kin| self.start_of(kin, None));
        let is_new = match (&start, &self.me.start) { (Some(a), Some(b)) => (&a.kin.id, &a.model, a.thought) != (&b.kin.id, &b.model, b.thought), (a, b) => a.is_some() != b.is_some() };
        self.me.start = start;
        // Another one is asked from now on. What only changed in the rules it hears when it is started next.
        if is_new && self.me.is_awake() { self.take(ME, In::Afresh); } else if is_new && self.is_here() { self.me.wake(); }
    }
    pub fn start_of(&self, kin: Kin, job: Option<&std::path::Path>) -> Start {
        let folder = job.map_or_else(|| self.home.join("work"), Into::into);
        let is_job = job.is_some();
        let english = wf_words::languages().iter().find(|l| l.0 == self.words.language()).map_or("English", |l| l.2);
        Start {
            model: self.settings.text("assistantModel"), thought: match self.settings.text("defaultBrainGear").as_deref() { _ if is_job => Thought::Much, Some("lite") => Thought::Little, Some("pro") => Thought::Much, _ => Thought::Auto },
            rules: brief::rules(&self.kept.memory.told(), english, if self.tells_facts() { wf_work::makers() } else { "" }, job.map(|p| p.display().to_string()).as_deref()) + &if is_job { crate::skills::told(&crate::skills::folders(&kin.id)) } else { String::new() }, tool: brief::tool(), own_tools: is_job, services: is_job,
            address: self.settings.text("assistantAddress"), key: None, session: None, door: vec![wf_setup::program().display().to_string(), "--hands".into()], door_env: Vec::new(), folder, kin,
        }
    }
    /// Looks beside which assistants are on this computer.
    pub fn look_for_kins(&mut self) {
        let own = self.settings.text("assistantCommand");
        self.beside(move || wf_brain::known(own.as_deref()), |a, kins| {
            a.kins = kins;
            a.renew_start();
            a.renew_window();
        });
    }
    /// Why nobody can be asked, before anybody has tried.
    pub fn is_missing(&self) -> Option<Why> { if self.me.start.is_none() { Some(Why::NotThere) } else { self.me.ill.as_ref().map(|i| i.0) } }
}

fn wf_mode(s: &Settings) -> String { if s.was_broken() { return "tieredLive".into(); } match s.text("defaultSafetyMode").map(|t| t.to_lowercase()).as_deref() { Some("fulllive") => "fullLive", Some("dryrun") => "dryRun", _ => "tieredLive" }.into() }
/// In 0.17 it was one word: "english", "swedish", "many" or "automatic". The last two say nothing about which: then it is the languages of Windows.
pub fn chosen_languages(s: &Settings) -> Vec<String> {
    match s.text("speechLanguages").map(|t| t.to_lowercase()).as_deref() { Some("english") => vec!["en".into()], Some("swedish") => vec!["sv".into(), "en".into()], _ => s.list("speechLanguages") }
}
pub fn spoken(chosen: &[String], windows: &[String]) -> Vec<String> {
    let known = |l: &[String]| { let mut out: Vec<String> = Vec::new(); for t in l { if t.len() <= 5 && let Some(c) = wf_words::known(t) && !out.iter().any(|o| o == c) { out.push(c.into()); } } out };
    let l = known(chosen);
    if !l.is_empty() { return l; }
    let l = known(windows);
    if l.is_empty() { vec!["en".into()] } else { l }
}
/// The words of a sentence with gaps that stand fast.
fn fixed_words(words: &str) -> Vec<String> {
    let (mut out, mut depth) = (String::new(), 0);
    for c in words.chars() { match c { '{' => { depth += 1; out.push(' '); } '}' => depth -= 1, c if depth <= 0 => out.push(c), _ => {} } }
    out.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}
/// Whether the person has said this word in what they want now.
fn said_now(t: &Talk, word: &str) -> bool { t.flow.live.as_ref().is_some_and(|r| r.words.text.split(|c: char| !c.is_alphanumeric()).any(|w| w.to_lowercase() == word)) }
fn answer_call(mut c: Caller, closed: &Closed) {
    let Some(a) = c.answer.take() else { return };
    let parts = || closed.parts.iter().map(|p| match p { Piece::Text(t) => wf_door::Part::Text(t.clone()), Piece::Picture(b) => wf_door::Part::Picture(b.clone()) }).collect();
    a.give(match closed.how {
        How::Well | How::Unsure | How::Fell if !closed.parts.is_empty() => Ok(parts()),
        How::Well | How::Unsure => Ok(vec![wf_door::Part::Text(if closed.answer.is_empty() { "done" } else { "done, and told to the person" }.into())]),
        How::Stopped => Err("the person stopped it".into()), How::TookOver | How::Replaced => Err("the person needed the computer themselves. Ask them before you try again".into()),
        _ => Err("it broke off".into()),
    }, false);
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
