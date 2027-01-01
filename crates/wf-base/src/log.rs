//! What happened inside, for whoever has to find a fault. Never what somebody said, wrote or has on the screen.
use crate::{files, time};
use std::io::Write;
use std::sync::Mutex;

static FILE: Mutex<()> = Mutex::new(());
const MOST: u64 = 1 << 20;

pub fn note(area: &str, what: impl AsRef<str>) {
    let line = format!("{} {area}: {}\n", time::stamp(time::now()), crate::text::one_line(what.as_ref(), 600));
    if cfg!(debug_assertions) { eprint!("{line}"); }
    let _one = FILE.lock();
    let path = files::home().join("windfall.log");
    // The older half goes when it is full.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MOST) { let _ = std::fs::rename(&path, path.with_extension("old.log")); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) { let _ = f.write_all(line.as_bytes()); }
}

/// Says how long something took when it is over.
pub struct Took { area: &'static str, what: &'static str, from: std::time::Instant }
pub fn took(area: &'static str, what: &'static str) -> Took { Took { area, what, from: std::time::Instant::now() } }
impl Drop for Took { fn drop(&mut self) { if cfg!(debug_assertions) || std::env::var_os("WINDFALL_TIMES").is_some() { note(self.area, format!("{} took {:.1} ms", self.what, self.from.elapsed().as_secs_f64() * 1000.0)); } } }
