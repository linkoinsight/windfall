//! Hearing and speaking, on this computer. No sound leaves it.
//!
//! Both live in a process of their own (`windfall.exe --ear`, [`run`]): the recogniser is other people's young code with unsafe parts, and the app
//! must not fall with it. It is started anew in a moment when it falls, its memory goes back when it is not needed, and since the ear and the mouth
//! are in the same place the ear knows what is being said by ourselves. [`Voice`] is the app's end of it.
//!
//! What was heard is told as words; what they mean is for others. Each language group is a pack that is fetched when it is chosen.
mod ahead;
mod core;
mod device;
mod ear;
mod echo;
#[cfg(any(test, debug_assertions))]
mod room;
#[cfg(test)]
mod trial;
mod engine;
mod exact;
mod inflate;
mod line;
mod mic;
mod mouth;
mod ort;
mod out;
mod packs;
mod phrase;
mod reader;
mod say;
pub mod sound;
mod voice;
use std::path::{Path, PathBuf};
use wf_base::stop::Stop;
pub use ahead::{Ahead, Comes};
pub use voice::Voice;

/// What can be fetched, and what it is for. Of which files it is made, from where and with which sums stands in a table in here, by `id`: helpers that
/// several need (the finder of voices, of languages, an engine) are files of each of them and lie there once.
#[derive(Debug, Clone, Default)]
pub struct Pack { pub id: String, /** "sv", "en" … that it hears or speaks. */ pub languages: Vec<String>, pub what: What, /** What is still to be fetched for it, packed as it comes. */ pub bytes: u64, pub is_here: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum What { #[default] Hears, /** With the large engine: only for what no small file hears. */ HearsExactly, Speaks }
/// The fewest packs for these languages. `folder` is where they lie. A language that nothing can hear is not among them: see [`can_hear`]. Those that hear
/// exactly are near 500 MB each, on the disk and in the memory while somebody speaks: they are only among them where the computer is up to it, or where nothing
/// else hears the language (Maltese).
pub fn packs_for(languages: &[String], speaks: bool, folder: &Path) -> Vec<Pack> { packs::packs_for(languages, speaks, folder) }
/// Nothing but the phrase that wakes, or as one of these was heard. Stricter than what wakes: "open computer" is a request where the phrase is "computer".
pub fn is_phrase(text: &str, phrase: &str, as_heard: &[String]) -> bool { phrase::is_all(text, phrase, as_heard) }
/// With what can be fetched, small or large.
pub fn can_hear(language: &str) -> bool { packs::can_hear(language) }
/// All its files, each checked before it counts as there. Goes on where it stopped.
pub fn get(p: &Pack, folder: &Path, each: &mut dyn FnMut(f32), stop: &Stop) -> Result<(), String> { packs::get(p, folder, each, stop) }
/// How many bytes are missing on the disk before so many can be written into this folder, with some left over for others. None when there is room, or when Windows does not say.
pub fn lacks(folder: &Path, bytes: u64) -> Option<u64> { packs::lacks(folder, bytes) }
/// Throws away what these languages have no use for.
/// `without`: the ids of those that they do not want either.
pub fn tidy(languages: &[String], speaks: bool, folder: &Path) { packs::tidy(languages, speaks, folder) }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ways {
    pub folder: PathBuf, pub languages: Vec<String>,
    /// The phrase that wakes it; None is off. `wake_heard_as` is how the recogniser wrote it when the person tried it out: kept by the app.
    pub wake: Option<String>, pub wake_heard_as: Vec<String>,
    /// The microphone, by its identity in Windows; None is the one Windows uses, also when that changes.
    pub microphone: Option<String>,
    /// Words that count also while we speak ourselves, whatever the filter makes of them: "stop" and its like in these languages.
    pub always: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// The wake phrase was said. What follows it in the same breath is told as in a talk, by itself and without the phrase; nobody has to change
    /// how it listens for that.
    Woken,
    /// Somebody has begun to speak: time to get everything else ready.
    Speaks,
    /// So far. The first `sure` letters (counted as `chars`) will not change.
    SoFar { text: String, sure: usize },
    /// It is quiet, and this is most likely all. Taken back with [`Heard::GoesOn`] when they go on speaking.
    Maybe { text: String, language: String },
    GoesOn,
    /// That was all. An empty text: somebody made a sound, and it was no words.
    Whole { text: String, language: String, /** 0 to 1. */ sure: f32 },
    /// 0 to 1, about thirty times a second while it listens, for what is drawn.
    Level(f32),
    /// Our own voice has begun, or is over. The second is told once for everything that was to be said, also when nothing of it could be.
    WeSpeak(bool),
    Trouble(Ill),
    /// What was wrong is over: a microphone is there again, or may be used again, or the pack has come.
    Well,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ill { NoMicrophone, /** Windows' settings do not let us. */ NotAllowed, /** It gives nothing at all: switched off on the thing itself. */ Mute, NoPack, /** Asked to speak a language that neither our voice nor one of Windows' knows. */ NoVoice, Other }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Listen { #[default] Off, /** Only for the wake phrase. */ Wake, /** For trying out a wake phrase: each thing said is read in the way in which `Ways::wake` is looked for, and told as Whole. Its text is what goes into `wake_heard_as`. */ Phrase, /** Everything said is for us. */ Talk, /** While the keys are held: ends when told, not by silence. Any other way of listening after it means that they were let go: a quarter of a
    second more is heard, then it is told as Whole. */ Held }

/// Identity and name of each microphone.
pub fn microphones() -> Vec<(String, String)> { mic::all() }
/// The process itself, for tests too: `WINDFALL_EAR` names another program to start in its place, `WINDFALL_EAR_IN` a sound file in place of the
/// microphone (in real time, from its beginning each time the microphone is opened, and quiet after its end), `WINDFALL_EAR_OUT` one in place of the
/// speakers (with what was said last). Hears the app on its standard input and tells it on its standard output. Ends with the app.
pub fn run() -> i32 { ear::run() }
