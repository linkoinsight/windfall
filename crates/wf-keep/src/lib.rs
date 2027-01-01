//! What is kept from one day to the next: what the person has told, what has been learned, what is arranged for later, jobs, and what was done.
//! The files are those of 0.17 in the data folder; what an older or newer version wrote there and nobody here knows is left as it is.
//!
//! Rules for all of it: written to a second file first and then moved into place; a file that cannot be read is put aside under another name
//! before anything is written, and that is told ([`Trouble`]); what looks like a password, a code or a card number is never written.
//! Nothing here shows anything, waits for anything or starts a thread. Every change says whether it was written.
mod activity;
mod disk;
mod jobs;
mod later;
mod learn;
mod memory;
mod reflexes;
mod small;
mod steps;
mod words;

pub use activity::{Activity, Entry, Went};
pub use jobs::{Job, JobState, Jobs};
pub use later::{Arranged, Due, Later};
pub use memory::{Fact, Memory};
pub use reflexes::{Fit, Reflex, Reflexes};
pub use steps::script_of;

/// It could not be read or written, in one line for the log. The app tells the person in their words. Every `open` gives what there is and what
/// went wrong with the rest: one broken file among many routines is put aside and the others are there.
pub type Trouble = String;

/// What came of putting something back. Nothing that is newer ever makes way for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back { /** As it was, where it was. */ Whole, /** Something newer has its place and keeps it: the old one is kept beside it, by this name, "coffee (earlier)". */ Beside(String), /** It stands there already, or the very same does: nothing was done. */ There }
/// The name of what has to stand beside something newer, the first that is free.
pub(crate) fn earlier(name: &str, most: usize, is_first: bool, is_taken: impl Fn(&str) -> bool) -> String {
    let named = |n: u32| { let mark = if n < 2 { "(earlier)".to_string() } else { format!("(earlier {n})") }; let name: String = name.chars().take(most.saturating_sub(mark.len() + 1)).collect(); if is_first { format!("{mark} {}", name.trim()) } else { format!("{} {mark}", name.trim()) } };
    (1..10_000).map(named).find(|n| !is_taken(n)).unwrap_or_else(|| named(1))
}

#[cfg(test)]
mod tests;
