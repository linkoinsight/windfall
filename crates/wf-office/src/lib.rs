//! What is inside of files, and programs that can be told directly what to do.
// Dense lines as in wf-base: two ifs may stand in one, and an if in an arm of a match.
#![allow(clippy::possible_missing_else, clippy::collapsible_match)]
use std::path::Path;
use wf_base::json::Json;
use wf_base::stop::Stop;

mod biff;
mod book;
mod busy;
mod com;
mod docs;
mod files;
mod flat;
mod html;
mod keep;
mod mail;
mod old;
mod pack;
mod page;
mod pdf;
mod sheet;
mod reader;
mod rtf;
mod start;
mod switch;
mod sys;
mod text;
mod thing;
mod types;
mod xml;
mod zip;
#[cfg(test)]
mod attacks;
#[cfg(test)]
mod second;
#[cfg(test)]
mod pretend;

pub use busy::{asks, under};
pub use keep::{Again, Changes, Document, Hindrance, Kept, Left, Undone, Why, at_stake, undo};
pub use pack::{Contents, Parcel, contents, gather, zip};
pub use start::{end_all, let_go, own};
pub use switch::Switches;
pub use thing::Thing;

/// What goes to and comes from a program.
#[derive(Debug, Clone, Default)]
pub enum Any { #[default] Nothing, Bool(bool), Num(f64), Text(String), /** Milliseconds since 1970. */ Date(f64), Thing(Thing), /** Rows of cells, as Excel gives a range; one row for a plain list. */ Table(Vec<Vec<Any>>) }

/// The side that runs in the helper process: `windfall.exe --reader`.
pub fn reader_main() -> i32 { reader::main() }
/// Another program than this one is the reader: for tests, whose own program is not Windfall.
#[doc(hidden)]
pub fn reader_is(program: std::path::PathBuf) { reader::started_with(program); }

/// The text of a file: Word, Excel, PowerPoint, PDF, mail, web pages, OpenDocument, and everything else Windows or a program on it can read.
pub fn text_of(path: &Path, most: usize, stop: &Stop) -> Result<String, String> { files::text_of(path, most, stop) }
/// The rows of a sheet or a CSV file, with the names of its sheets. Dates and numbers as such.
pub fn table_of(path: &Path, sheet: Option<&str>, stop: &Stop) -> Result<(Vec<String>, Vec<Vec<Json>>), String> { files::table_of(path, sheet, stop) }
/// A workbook from rows: header bold, columns as wide as they need, dates and numbers as such.
pub fn workbook(sheets: &[(String, Vec<Vec<Json>>)]) -> Result<Vec<u8>, String> { book::workbook(sheets) }
/// The same workbook with rows put after those of a sheet, or a sheet added. Everything else in it stays as it was; when that cannot be
/// promised, it says so and does nothing. What was worked out from the old rows alone is taken away: the program that opens it works it out.
pub fn workbook_with(old: &[u8], sheet: &str, rows: &[Vec<Json>], after: bool) -> Result<Vec<u8>, String> { book::workbook_with(old, sheet, rows, after) }
/// What is written to a workbook.
pub use book::Sheets;
/// The bytes of the workbook that `file` becomes when a script writes to it, decided in one place; nothing is written here. What stands in `file` now is looked
/// at, whatever its ending says:
/// - no such file, or an empty one: a new workbook. Never one with macros.
/// - [`Sheets::One`]: a sheet more. One that is there is only touched with `append` (rows after its own) or `over` (its rows for others): all else stays.
/// - [`Sheets::Rows`], [`Sheets::Each`]: the whole workbook, as long as one sheet at most is lost with it; more than one only with `over`, and one with
///   macros never. With `append` they go after the rows that are there.
///
/// Every error says how it can be done instead, in the words of a script: `{sheet: …}`, `{append: true}`, `{over: true}`.
pub fn workbook_at(file: &Path, what: &Sheets, append: bool, over: bool) -> Result<Vec<u8>, String> { book::workbook_at(file, what, append, over) }
/// What Windows knows of itself: `SELECT Name, FreeSpace FROM Win32_LogicalDisk`.
pub fn wmi(query: &str, stop: &Stop) -> Result<Vec<Json>, String> { sys::wmi(query, stop) }
/// Finds files by name and by what is in them, in Windows' own index.
pub fn search(words: &str, folder: Option<&Path>, most: usize, stop: &Stop) -> Result<Vec<std::path::PathBuf>, String> { sys::search(words, folder, most, stop) }
