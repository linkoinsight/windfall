//! The language the assistant uses to work: the part of JavaScript that every model writes without thinking, run by an interpreter of
//! our own. What is new is how it runs:
//!
//! - **While it is being written.** [`Machine::run_while`] does each statement as soon as it is whole, also inside of a block that is still
//!   open, so the first thing is done on the screen while the model is still writing the fifth.
//! - **Everything that touches the world goes through one [`Host`]**, which judges, asks, waits and does. There is no other way out:
//!   no files, no network, no processes that the host does not give.
//! - **It can always be stopped**, between any two operations, and it can stand still for as long as somebody thinks about a question.
pub mod ast;
mod bounds;
mod date;
mod intl;
mod json;
mod lex;
mod live;
mod methods;
mod numbers;
mod parse;
pub mod regex;
mod run;
mod table;
mod text;
mod value;
mod why;

pub use lex::Wrong;
pub use parse::parse;
pub use run::{Args, Ended, Failure, Fault, Host, Limits, Machine, STACK, Thrown, kind_of};
pub use value::{Object, Val};

/// Whether the language itself has this name, so that no host has to give it: `Math`, `parseInt`; with a dot before it, whether one of its
/// values can do that: `.trim`.
pub fn is_known(name: &str) -> bool { methods::is_ours(name) }
