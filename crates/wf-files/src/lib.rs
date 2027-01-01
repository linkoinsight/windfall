//! Files and commands: done without the screen, and always so that they can be taken back.
//!
//! A [`Keep`] goes with one request. Everything that changes a file, a folder or a value in the registry goes through it: what was there is noted and
//! kept before it is changed, and [`undo`] puts it back later on, also after the program was ended in the middle. What is no longer as the request left
//! it is somebody's later work and is left alone.
// Two things may stand on one line here, and one "if" after another is no forgotten "else".
#![allow(clippy::possible_missing_else)]
mod back;
mod bin;
mod disk;
mod keep;
mod list;
mod named;
mod notes;
mod paths;
mod registry;
mod shell;
mod watch;

use std::path::{Path, PathBuf};

pub use back::{Why, undo};
pub use disk::is_far;
pub use keep::{Keep, NotKept, Seen};
pub use list::{By, is_foreign, list, list_by, meant};
pub use named::named_in;
pub use notes::{clear_titles, kept, tidy, tidy_but};
pub use paths::{known, own_folders, whole_path};
pub use registry::registry;
pub use shell::{Command, Ran, get_ready, run};
pub use watch::{Bare, hold_files};

/// Whether it lies in this folder, or is it. Both as Windows writes them.
pub fn is_within(path: &Path, folder: &Path) -> bool { disk::is_in(path, folder) }

#[derive(Debug, Clone, Default)]
pub struct Entry { pub path: PathBuf, pub name: String, /** Without the dot, small letters; empty for a folder. */ pub ext: String, pub is_folder: bool, pub size: u64, /** Milliseconds since 1970. */ pub changed: f64, pub made: f64, /** To read it means to fetch it first. */ pub only_in_cloud: bool }

#[derive(Debug, Clone, PartialEq)]
pub enum Changed { New(PathBuf), Other(PathBuf), Moved(PathBuf, PathBuf), Gone(PathBuf), /** A value in the registry. */ Value(String), /** Something in a window, as wf-hands gave it: it is only told of, not put back. */ Screen(String) }

/// What one request changed, and what is there to undo it.
#[derive(Debug, Clone)]
pub struct Kept { pub id: String, pub title: String, /** Milliseconds since 1970. */ pub at: f64, pub changes: Vec<Changed>, /** Changed too, but nothing is known of how to put it back: a thousand of them at most. */ pub left: Vec<Changed>, pub more_left: usize, /** Something may have changed that nobody saw. */ pub is_blind: bool }

#[cfg(test)]
mod model;
#[cfg(test)]
mod screen;
#[cfg(test)]
mod trials;
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    /// What goes wrong is written into the log, and that must not be the person's own. (On Windows this may be done beside other threads.)
    pub(crate) fn apart() { static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| { if std::env::var_os("WINDFALL_HOME").is_none() { unsafe { std::env::set_var("WINDFALL_HOME", std::env::temp_dir().join("wf-files-home")) }; } wf_base::files::home(); }); }
    /// A folder of a test's own, gone with it.
    pub(crate) struct Folder(pub PathBuf);
    impl Folder {
        pub fn new(name: &str) -> Folder { apart(); let p = std::env::temp_dir().canonicalize().unwrap().join(format!("wf-files-{name}-{}", std::process::id())); let p = crate::disk::plain(&p); let _ = crate::disk::delete_all(&p); std::fs::create_dir_all(&p).unwrap(); Folder(p) }
        pub fn path(&self, name: &str) -> PathBuf { self.0.join(name.replace('/', "\\")) }
        pub fn file(&self, name: &str, text: &str) -> PathBuf { let p = self.path(name); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, text).unwrap(); p }
        /// A folder that is another one, which anybody may make.
        pub fn junction(&self, name: &str, to: &Path) { let r = std::process::Command::new("cmd").args(["/d", "/c", "mklink", "/J"]).arg(self.path(name)).arg(to).output().unwrap(); assert!(r.status.success(), "{r:?}"); }
    }
    impl Drop for Folder { fn drop(&mut self) { if self.0.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wf-files-")) { let _ = crate::disk::delete_all(&self.0); } } }
}
