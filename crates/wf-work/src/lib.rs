//! The world a script lives in, and the worker process it runs in.
//!
//! The app starts `windfall.exe --work` and keeps it warm. It hands over a script piece by piece and is told of every act the moment it is
//! done, so that it knows what was done even when this process should end in the middle. Nothing that asks another program something runs in
//! the app itself. Started on a hidden desktop, the same worker does its work beside the person.
//!
//! Everything a script does goes through [`World`]: found, judged, asked about, found again, done, kept so that it can be taken back, told.
mod facts;
mod line;
mod names;
mod out;
mod paths;
mod place;
#[cfg(test)]
mod office_tests;
#[cfg(test)]
mod pretend;
mod screen;
mod told;
mod things;
mod worker;
mod world;

pub use line::{Asked, FromWorker, Given, Left, Look, Piece, Shown, ToWorker};
pub use names::{ABOUT, RULES, may_be_learned};

pub use worker::{Links, work};
pub use out::unexplained;
pub use facts::makers;

/// The reply to a question whose time ran out. It counts as a no, and the assistant hears what it was: "you said no" to somebody who was not there is untrue.
/// Nobody can say or write it: "nobody" itself can be somebody's answer.
pub const NOBODY: &str = "\u{1}nobody";
pub const NOT_ANSWERED: &str = "nobody answered this in time, so it was not done. The person did not say no: they may be away. Do not do it in another way either. Do the rest, if there is any, and tell them that this still waits for their yes";
