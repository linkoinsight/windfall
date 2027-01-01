//! The door for other programs: the assistants Windfall itself starts, and other AI apps the person has linked.
//!
//! The pipe `\\.\pipe\windfall-desktop-v1` (one JSON object a line, as in 0.17) reaches the app; `windfall.exe --mcp` stands between it and a
//! program that speaks MCP over its standard input. Only the signed-in person's own programs may open it, never one from the net: a list of
//! rights with that one person, PIPE_REJECT_REMOTE_CLIENTS, and every place there is made at once, the first with FILE_FLAG_FIRST_PIPE_INSTANCE, so that nobody
//! can stand there before us or beside us. Somebody who took the name while Windfall did not run is found out by the other side: it looks who holds its
//! end (GetNamedPipeServerProcessId, and the file of that process: exactly the program `mcp_main` was given, compared as a file, not by its name; from the
//! Store, where that is only an alias, one of the same package) before it says a word, and goes away if not.
//!
//! That name is one for the whole computer. When another person is signed in as well and theirs came first, ours is the same with `-` and the number Windows has for
//! the person behind it; `--mcp` looks at both, 0.17's tools program only at the first.
//!
//! What a stranger may do here is what a script may do that every step of is judged as another app's (`who` = "app" in wf-work): it sees and acts with the
//! same gate, asks the person each time it wants something remembered, and cannot arrange, teach, forget or begin a job.
//!
//! On the pipe: `{"id", "method", "params"}` and `{"id", "ok", "result" | "error"}`, one on each line. `hello` {key?, version}, the first line or never (0.17's own tools
//! program knows nothing of it, and has no key), is answered with {version, ours: true when the key is good}; `script` {script} with {parts: [{text} |
//! {picture: base64, type}], last}; `cancel` {id} has no answer of its own (the call it is about gets its error); `memory` {} is answered with {text};
//! `ping` {} with {version}. Everything else is a method of 0.17's, and answered as 0.17 did: see [`old`]. A line is at most 32 MB, and one that is no JSON ends the connection.
use std::path::{Path, PathBuf};
use wf_base::files;
use wf_base::stop::Stop;

mod apps;
mod door;
mod mcp;
mod old;
mod pipe;
mod splice;
mod start;
mod who;
pub use apps::{App, apps, by_hand, link, marks_of, marks_of_linked};
pub use door::Door;
pub use mcp::mcp_main;
pub use old::old;

#[cfg(test)]
mod tests;

/// Everything that depends on whose Windfall this is goes through these, so that no test can ever reach the real one.
fn trial() -> &'static str { #[cfg(test)] tests::apart(); files::trial() }
fn home() -> &'static Path { trial(); files::home() }
fn note(what: &str) { home(); wf_base::log::note("door", what) }
/// Where that lies which other apps start: it stays there when the program itself moves.
fn tools() -> PathBuf { home().join("tools") }

/// Who is calling: found out from Windows, never from what they say. `pid` and `program` are the one who really asks: from the process at the pipe
/// upwards, past our own `--mcp` and past shells and script hosts that only started it, each parent only believed when it is older than its child.
/// An app whose file is signed is known by who signed it **and** the product's name in that file (Microsoft signs PowerShell as well as VS Code), so that
/// "allowed once" holds after it has updated itself and not for one that took its name; one that is not signed by its file and that file's sum. Where the way
/// upwards ends at a shell or a script host, nobody knows who asks: `name` is empty, `mark` is None, and `pid`, `since` and `program` are those of the host itself, the nearest
/// one, so that it can be allowed for as long as that one runs. Where not even that is known, as when the parent is gone, all is empty and `pid` is 0: it is allowed this one time.
/// Where it leads through a shell or a script host to an app, that app is named, but the script could be anybody's: `mark` is None there too.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Caller {
    pub pid: u32, pub program: String,
    /// When that program was started: Windows gives its number to another one when it has ended.
    pub since: u64,
    /// Who signed that program, when Windows finds the signature good.
    pub signer: Option<String>,
    /// The product's name in that file, "Cursor". Of one that nobody has signed it is the file's own name: what it says about itself is worth nothing.
    pub name: String,
    /// By what it is allowed for good: signer and product, the package from the Store, or the file and its sum. None when nobody knows who asks.
    pub mark: Option<String>,
    /// Started by us, and it carries the key for this talk or job: see [`Door::key_for`]. Then only `pid` and `program` are filled in besides.
    pub ours: Option<String>,
}

pub struct Call { pub from: Caller, pub what: Asked, /** Set when the caller goes away or takes it back. */ pub stop: Stop, pub answer: Answer }
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    /// The one tool: a script. Steps, readings and pictures as 0.17's tools sent them are made into one by [`old`].
    Script(String),
    /// What stands in memory, asked for by another app: the person has to allow it once for each app.
    Memory,
    /// Is it there, and which version. The door answers this by itself, so that it is answered at once whatever the app does: no [`Call`] has it.
    Ping,
}
type To = Box<dyn FnOnce(Result<Vec<Part>, String>, bool) + Send>;
/// Has to be used once. Dropped without, it says that nothing came of it. `last`: that was all, and the assistant is told to say nothing more (one of
/// ours is ended by the app right after): MCP has no word for it, so it stands as a line in the text.
pub struct Answer(Option<To>);
impl Answer {
    /// To somewhere else than the pipe: for trying out what works with a [`Call`].
    pub fn new(to: impl FnOnce(Result<Vec<Part>, String>, bool) + Send + 'static) -> Answer { Answer(Some(Box::new(to))) }
    /// Never waits for the one who asked.
    pub fn give(mut self, r: Result<Vec<Part>, String>, last: bool) { if let Some(to) = self.0.take() { to(r, last) } }
}
impl Drop for Answer { fn drop(&mut self) { if let Some(to) = self.0.take() { to(Err("nothing came of it: Windfall was stopped, or had no room for it".into()), false) } } }
#[derive(Debug, Clone, PartialEq)]
pub enum Part { Text(String), /** JPEG, PNG, GIF or WebP */ Picture(Vec<u8>) }

/// The name of the key in the environment of the MCP server.
pub const KEY: &str = "WINDFALL_DOOR_KEY";
