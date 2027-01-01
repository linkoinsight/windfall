//! Everything is tried in folders of its own under the folder for temporary files, or under WF_KEEP_TESTS.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use wf_base::json::Json;

mod activity;
mod disk;
mod fits;
mod jobs;
mod later;
mod learn;
mod memory;
mod random;
mod reflexes;
mod undo;

/// A folder that is gone when the test is.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new() -> Folder {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::var_os("WF_KEEP_TESTS").map_or_else(std::env::temp_dir, PathBuf::from).join(format!("wf-keep-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
    pub fn has(&self, name: &str) -> bool { self.0.join(name).exists() }
    pub fn text(&self, name: &str) -> String { std::fs::read_to_string(self.0.join(name)).unwrap_or_default() }
    pub fn json(&self, name: &str) -> Json { Json::parse(&self.text(name)).unwrap() }
    pub fn put(&self, name: &str, text: impl AsRef<[u8]>) { let p = self.0.join(name); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); }
    pub fn names(&self) -> Vec<String> { let mut n: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); n.sort(); n }
}
impl std::ops::Deref for Folder { type Target = Path; fn deref(&self) -> &Path { &self.0 } }
impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

pub fn svs(all: &[&str]) -> Vec<String> { all.iter().map(|s| s.to_string()).collect() }

/// As `wf_work::may_be_learned` has them, with some of the other names it knows for them.
pub fn may(n: &str) -> bool {
    ["look", "windows", "find", "findAll", "has", "text", "pointed", "selection", "waitFor", "open", "click", "doubleClick", "rightClick", "set", "check", "uncheck", "type", "key", "hover", "scroll", "place", "focus", "close", "maximize", "minimize", "exists", "facts", "say", "show", "done", "rest", "press", "tap", "fill", "launch", "start"].contains(&n)
}
