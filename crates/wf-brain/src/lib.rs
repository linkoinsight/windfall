//! The assistants: the person's own, as they have installed and signed in to it, spoken to in its own tongue. Nothing stands in between.
//!
//! Whatever an assistant is called and however it talks, what comes out of here is [`Event`] and what goes in is [`Message`]. The one tool it
//! is given is a script; where the assistant shows the script while it is being written, the pieces are told as they come, so that the first
//! line is done before the last is thought of.
//!
//! A turn begins with [`Brain::send`] and ends with exactly one of [`Event::Over`], [`Event::Failed`] and [`Event::Gone`]; what is sent while it
//! goes on belongs to it, or begins the next when it came too late. After [`Event::Gone`] nothing more comes, and nothing more is heard: start
//! another one. Nothing here waits: every call comes back at once, except [`start`], [`get`] and [`sign_in`].
mod acp;
mod chatgpt;
mod child;
mod claude;
mod codex;
mod door;
#[cfg(test)]
mod kept;
mod kinds;
pub mod mcp;
mod pieces;
pub use pieces::fresh_name;
mod responses;
mod rpc;
mod talk;

use std::path::PathBuf;
use std::sync::Arc;
use wf_base::json::Json;

/// An assistant there is, or could be.
#[derive(Debug, Clone, Default)]
pub struct Kin {
    /// "claude", "codex", "antigravity", "copilot" … as in 0.17's `config.json` (`assistant`).
    pub id: String, pub name: String, pub maker: String,
    /// The person's own copy of it. None when it is not on this computer. `args` is what it is started with to be spoken to.
    pub program: Option<PathBuf>, pub args: Vec<String>, pub version: Option<String>,
    /// None when it cannot be told without asking it.
    pub signed_in: Option<bool>,
    /// We can fetch it for them (winget).
    pub can_get: bool,
    /// Windfall is already one of its own tools (linked by the person): then it would have two sets of hands. Those are kept out where the
    /// assistant lets us, and otherwise keep out themselves ([`mcp::is_in_hand`]).
    pub has_us: bool,
    /// It shows a script while writing it, takes pictures, says how much of the plan is used, can be told something in the middle.
    pub writes_openly: bool, pub sees: bool, pub tells_use: bool, pub can_be_steered: bool,
}
/// All that are known, those on this computer first, and before them the one the person has named by a command of their own (id "own").
/// Quick: only looks where they lie.
pub fn known(own_command: Option<&str>) -> Vec<Kin> { kinds::known(own_command) }
/// The one to use when nobody has chosen.
pub fn best(all: &[Kin]) -> Option<&Kin> { kinds::best(all) }
/// Fetches it from its maker, by Windows' own installer. `each` is told in steps from 0 to 1. Takes minutes: not on the thread of a window.
/// [`Why::Offline`] when it was the net that failed; for anything else there is no getting it this way.
pub fn get(id: &str, each: &mut dyn FnMut(f32), stop: &wf_base::stop::Stop) -> Result<(), (Why, String)> { kinds::get(id, each, stop) }
/// The `id` of one that is spoken to over the net ([`Start::address`], [`Start::key`]) and is no program: a model on the person's own computer, or one they
/// have a key for.
pub const NET: &str = "net";
/// The `id` of ChatGPT asked straight away, paid by the person's own plan. Nothing has to be installed for it: [`sign_in`] opens their browser.
pub const CHATGPT: &str = "chatgpt";
pub fn over_net(name: &str) -> Kin { Kin { id: NET.into(), name: name.into(), writes_openly: true, sees: true, ..Kin::default() } }
/// Lets go of a sign-in that is ours to keep ([`CHATGPT`]). All others keep their own.
pub fn sign_out(k: &Kin, stop: &wf_base::stop::Stop) -> Result<(), String> { kinds::sign_out(k, stop) }
/// Opens its own sign-in, in a window of its own or in the browser, and waits until it is done or stopped.
pub fn sign_in(k: &Kin, stop: &wf_base::stop::Stop) -> Result<(), String> { kinds::sign_in(k, stop) }

#[derive(Debug, Clone, Default)]
pub struct Start {
    pub kin: Kin,
    /// None is the quickest that is good enough for work on a screen; what that is stands in one place, with how it was measured.
    pub model: Option<String>, pub thought: Thought,
    /// Where it works. Never a folder of the person's own unless a job was given one.
    pub folder: PathBuf,
    /// Who it is and how it works: added to what it knows itself, or in place of it where that makes it quicker.
    pub rules: String,
    pub tool: Tool,
    /// It has its own tools too (files, commands, the web): for a big job. Else only ours, and what the person has connected in it.
    pub own_tools: bool,
    /// What the person has connected in the assistant's own account (mail, calendar …) can be used. Costs time at the start, so it is off for quick work.
    pub services: bool,
    /// For one that is spoken to over the net ([`NET`]): where ("localhost:11434" is enough; without one it is OpenAI), and the key, if it needs one.
    /// The key is never written to the log or told in an error, and never sent where others could read it.
    pub address: Option<String>, pub key: Option<String>,
    /// Goes on with a talk from before.
    pub session: Option<String>,
    /// How an assistant that cannot be given a tool in the talk itself reaches it: a command to start, with its arguments. What is started that
    /// way does nothing but call [`through_the_door`] and end with the code it gives.
    pub door: Vec<String>,
    /// For that command's own environment and nothing else: never on a command line, never where the assistant or a shell of its reads it.
    pub door_env: Vec<(String, String)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Thought { /** As the job needs. */ #[default] Auto, None, Little, Much }
/// `script` is the name of the one text it takes.
#[derive(Debug, Clone, Default)]
pub struct Tool { pub name: String, pub about: String, pub schema: Json, pub script: String }

#[derive(Debug, Clone, Default)]
pub struct Message { pub text: String, /** JPEG or PNG. */ pub pictures: Vec<Vec<u8>>, pub thought: Option<Thought> }
#[derive(Debug, Clone)]
pub enum Part { Text(String), Picture(Vec<u8>) }

#[derive(Debug, Clone)]
pub enum Event {
    /// It is awake, and can be given up and gone on with under this name.
    /// `models` are those that can be chosen, as they are written in [`Start::model`] and as they are called; empty when it does not say.
    Ready { session: Option<String>, model: Option<String>, models: Vec<(String, String)> },
    Thinks,
    /// More of what it says.
    Says(String),
    /// More of a script: `piece` is the script itself, already taken out of the JSON it comes in.
    Script { id: String, piece: String },
    /// That was all of it. An assistant that does not write openly tells only this. Has to be answered with [`Brain::answer`], also when it
    /// came to nothing: the assistant waits for it. `whole` is what the pieces are together.
    ScriptEnd { id: String, whole: String },
    /// A script that was begun, or is waiting for its answer, comes to nothing (a limit, a stop, a fault of its own). No answer is taken any more:
    /// what was done of it is told with the next message.
    ScriptLost { id: String },
    /// Something it does with its own tools, and what came of it. `kind` is "read", "write", "delete", "move", "run", "web", "service" (mail, calendar …) or "other".
    Step { id: String, kind: String, title: String, state: StepState },
    /// It wants to do something of its own and asks first: [`Brain::allow`]. It waits as long as the person needs. `doubted`: it is not sure itself.
    May { id: String, kind: String, title: String, shown: Vec<(String, String)>, doubted: bool },
    /// The turn is over. `by_us` when it was stopped; ended by the last answer it is not.
    Over { cost: Cost, by_us: bool },
    /// The turn is over and came to nothing, or not to all. The talk goes on, unless [`Event::Gone`] follows.
    Failed(Why, String),
    /// How much of the plan is used.
    Plan(Vec<Limit>),
    /// It has ended, whether it was asked to or not.
    Gone,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState { Begun, Done, Failed }
#[derive(Debug, Clone, Default)]
pub struct Cost { pub read: u64, pub read_again: u64, pub written: u64, pub dollars: Option<f64>, pub first_word_ms: Option<u32>, pub rounds: u32 }
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limit { /** "five_hour", "week" … */ pub kind: String, /** 0 to 1. */ pub used: f64, /** Milliseconds since 1970. */ pub until: Option<f64>, pub is_over: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why { NotThere, SignedOut, PlanUsedUp, TooLong, Offline, Refused, Busy, Other }

/// One talk with one assistant. May be used from any thread; events come on a thread of its own, in order.
pub trait Brain: Send + Sync {
    /// Also before it is ready, and in the middle of a turn: then it hears it there and then where it can be steered, and else as soon as it can.
    /// An error is told at once when nobody is there to hear it; what goes wrong later comes as [`Event::Failed`] or [`Event::Gone`].
    fn send(&self, m: Message) -> Result<(), Why>;
    /// The answer to a script that is whole. With `last` the turn is ended there and nothing more is said: no closing round.
    /// [`Why::Busy`] when the script is still being written, [`Why::Other`] when nobody waits for that answer any more.
    fn answer(&self, id: &str, parts: Vec<Part>, last: bool) -> Result<(), Why>;
    fn allow(&self, id: &str, yes: bool, why: &str) -> Result<(), Why>;
    /// Ends the turn, not the talk. [`Event::Over`] comes at once, whatever the assistant does.
    fn stop(&self);
    /// For what comes next. None is the quickest one again, where that can be told in the middle of a talk.
    fn set(&self, model: Option<&str>, thought: Thought);
    /// Forgets what was said, and is ready again: another [`Event::Ready`]. What is sent meanwhile waits.
    fn afresh(&self);
    /// Ends the program and everything it started.
    fn end(&self);
}
/// Starts it, or finds out why not. It is ready when [`Event::Ready`] comes; a message may be sent before that. Windows looks a large program
/// through before it starts it for the first time, and that is waited for here (three seconds for Codex): not on the thread of a window.
pub fn start(s: Start, tell: Box<dyn Fn(Event) + Send + Sync>) -> Result<Arc<dyn Brain>, (Why, String)> {
    if s.kin.id == NET || s.kin.id == CHATGPT {
        let (tongue, line, place) = responses::start(&s)?;
        return Ok(Arc::new(talk::Talk(talk::over_net(tongue, line, place, tell)?)));
    }
    let program = s.kin.program.clone().ok_or_else(|| (Why::NotThere, format!("{} is not on this computer.", s.kin.name)))?;
    let name = s.kin.name.clone();
    let tell = Box::new(move |e| tell(match e { Event::Failed(why, t) => Event::Failed(why, pieces::plainly(&name, why, t)), e => e }));
    let start = |(child, tongue)| talk::with_child(&s.kin.id, child, tongue, tell);
    let core = match s.kin.id.as_str() {
        "claude" => start(claude::start(&s, &program)?)?,
        "codex" => start(codex::start(&s, &program)?)?,
        _ => {
            let address = door::Address::new();
            let core = start(acp::start(&s, &program, address.text())?)?;
            if let Err(e) = address.open(&core) { core.end(); return Err((Why::Other, format!("There is no way in for {}: {e}", s.kin.name))); }
            core
        }
    };
    Ok(Arc::new(talk::Talk(core)))
}
/// All that a program does which an assistant has started as [`Start::door`]: passes on what is said between the two. Gives the code to end with.
pub fn through_the_door() -> i32 { door::through() }
