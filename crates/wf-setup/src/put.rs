//! Putting it in its place, and back. What lies where after each step stands in the table in `lib.rs`.
use crate::run::{AFTER, WELL, is_over, own, raw, start};
use crate::{Here, New, Only, Places, Starts, is_after, is_at, is_in, link, run, same};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use wf_base::hash::{Sha256, hex};
use wf_base::json::Json;
use wf_base::settings::Settings;
use wf_base::stop::Stop;
use wf_base::{files, log};
use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, TerminateProcess, WaitForMultipleObjects};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_Startup, FOLDERID_UserPinned};

pub(crate) const NOW: &str = "Windfall.exe";
pub(crate) const BEFORE: &str = "Windfall.before.exe";
pub(crate) const NEXT: &str = "Windfall.new.exe";
const BAD: &str = "Windfall.bad.exe";
/// The version before with its sum, and those that did not stand here.
const NOTE: &str = "setup.json";
/// One byte for each start that has not ended well yet.
const BEGUN: &str = "begun";
pub(crate) const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
pub(crate) const OLD_NAME: &str = "Windfall.Desktop";

/// In trials the program ends here, as it would when the power goes.
#[cfg(debug_assertions)]
pub(crate) fn step(name: &str) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEEN: AtomicU32 = AtomicU32::new(0);
    // "kept*2" is the second time it comes by.
    let Ok(at) = std::env::var("WF_END_AT") else { return };
    let (at, times) = at.split_once('*').map_or((at.as_str(), 1), |(a, n)| (a, n.parse().unwrap_or(1)));
    if at == name && SEEN.fetch_add(1, Ordering::SeqCst) + 1 == times { unsafe { let _ = TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 99); } }
}
#[cfg(not(debug_assertions))]
pub(crate) fn step(_: &str) {}

/// A virus scanner, a backup or the search holds a new file for a moment. That passes: about three seconds in all.
pub(crate) fn patiently<T>(what: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> { patiently_until(&Stop::new(), what) }
pub(crate) fn patiently_until<T>(stop: &Stop, mut what: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for wait in [10, 30, 60, 100, 200, 400, 800, 1200] {
        match what() { Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145)) => { stop.rest(Duration::from_millis(wait)); if stop.is_set() { return Err(e); } } r => return r }
    }
    what()
}
pub(crate) fn sum_of(file: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut b) = (fs::File::open(file)?, Sha256::default(), vec![0u8; 256 << 10]);
    loop { match f.read(&mut b)? { 0 => return Ok(hex(&h.end())), n => h.add(b.get(..n).unwrap_or_default()) } }
}
/// Byte by byte, so that the mark of the web does not come along, and on the disk before it is believed.
pub(crate) fn copy(from: &Path, to: &Path, each: &mut dyn FnMut(f32)) -> std::io::Result<()> {
    let mut f = fs::File::open(from)?;
    let all = f.metadata()?.len().max(1);
    let done = (|| {
        let (mut t, mut b, mut n) = (fs::File::create(to)?, vec![0u8; 256 << 10], 0u64);
        loop { let got = f.read(&mut b)?; if got == 0 { break; } t.write_all(b.get(..got).unwrap_or_default())?; n += got as u64; each(n as f32 / all as f32); }
        t.sync_all()
    })();
    if done.is_err() { let _ = fs::remove_file(to); }
    done
}
/// What lies in our folder belongs to the next one, or to nobody any more, from the moment this one gives it away: a clock of this process that runs out while it still waits
/// for the new one would else take the way back, and after removing it would write the entry again. Held while something is done there, so that two threads never do.
static GIVEN_AWAY: Mutex<bool> = Mutex::new(false);
fn mine() -> Option<MutexGuard<'static, bool>> { let g = GIVEN_AWAY.lock().unwrap_or_else(PoisonError::into_inner); (!*g).then_some(g) }
pub(crate) fn give_away() { *GIVEN_AWAY.lock().unwrap_or_else(PoisonError::into_inner) = true; }

fn remove(file: &Path) -> std::io::Result<()> { match fs::remove_file(file) { Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), r => r } }
/// Away, or at least out of the way when it runs: what is called `….gone` is taken away another time.
fn clear(file: &Path) -> std::io::Result<()> {
    if remove(file).is_ok() { return Ok(()); }
    let mut to = file.as_os_str().to_owned();
    to.push(format!(".{}.gone", wf_base::time::now() as u64));
    patiently(|| fs::rename(file, &to))
}

impl Places {
    pub(crate) fn file(&self, name: &str) -> PathBuf { self.program.join(name) }
    /// The one that every shortcut and entry leads to.
    pub fn now(&self) -> PathBuf { self.file(NOW) }
    /// See [`crate::installed`].
    pub fn installed(&self) -> Option<String> { self.now().is_file().then(|| self.registry.text(&self.entry(), "DisplayVersion")).flatten() }
    pub(crate) fn is_in_place(&self) -> bool { same(&self.me, &self.now()) }
    fn menu(&self) -> Option<PathBuf> { match &self.shell { Some(d) => Some(d.join("menu")), None => link::known(&FOLDERID_Programs) } }
    /// Everywhere a shortcut to us may stand.
    fn linked(&self) -> Vec<PathBuf> {
        match &self.shell {
            Some(d) => ["menu", "desktop", "pinned"].map(|n| d.join(n)).into(),
            None => [FOLDERID_Programs, FOLDERID_Desktop, FOLDERID_Startup].iter().filter_map(link::known).chain(link::known(&FOLDERID_UserPinned).into_iter().flat_map(|p| [p.join("TaskBar"), p.join("StartMenu")])).collect(),
        }
    }
    fn entry(&self) -> String { format!("{UNINSTALL}\\Windfall{}", self.mark) }
    fn old_entry(&self) -> String { format!("{UNINSTALL}\\{OLD_NAME}{}", self.mark) }
    fn name(&self) -> String { format!("Windfall{}", self.mark) }

    // ---- what is noted

    fn note(&self) -> Json { files::read_json(&self.file(NOTE)).ok().flatten().filter(|j| matches!(j, Json::Map(_))).unwrap_or_else(Json::map) }
    fn write_note(&self, j: &Json) -> Result<(), String> { files::write_json(&self.file(NOTE), j).map_err(|e| format!("it could not be noted: {e}")) }
    /// Whether this version was here and did not stand.
    pub(crate) fn was_bad(&self, version: &str) -> bool { self.note().get("bad").list().iter().any(|v| v.text() == version) }
    pub(crate) fn mark_bad(&self, version: &str) -> Result<(), String> {
        let mut j = self.note();
        let mut bad: Vec<Json> = j.get("bad").list().iter().filter(|v| v.text() != version && is_after(v.text(), &self.version)).cloned().collect();
        bad.push(Json::from(version));
        j.set("bad", Json::List(bad));
        self.write_note(&j)
    }
    fn begun(&self) -> u64 { fs::metadata(self.file(BEGUN)).map_or(0, |m| m.len()) }
    /// So few bytes that they find room on a full disk too.
    fn set_begun(&self, n: usize) { if n == 0 { let _ = remove(&self.file(BEGUN)); } else { let _ = fs::write(self.file(BEGUN), vec![b'x'; n]); } }

    // ---- the one step

    /// `from` takes the place of the one there is, which stays under the name `keep`. The place is never empty: it is one renaming, and Windows allows it over a program that
    /// runs when that has a second name.
    fn swap(&self, from: &Path, keep: &str) -> Result<(), String> {
        let (now, keep) = (self.now(), self.file(keep));
        let there = now.exists();
        if there {
            clear(&keep).and_then(|()| patiently(|| fs::hard_link(&now, &keep))).map_err(|e| format!("the one before could not be kept: {e}"))?;
            step("kept");
        }
        patiently(|| fs::rename(from, &now)).map_err(|e| { if there { let _ = remove(&keep); } format!("it could not be put in its place: {e}") })?;
        step("in place");
        Ok(())
    }

    // ---- a new version

    /// See [`crate::put_in_place`].
    pub fn put_in_place(&self, only: Only, n: &New, new: &Path, with: &[&str]) -> Result<(), String> {
        give_away();
        let (now, me) = (self.now(), std::process::id().to_string());
        let ready = (|| {
            if !self.is_in_place() { return Err("only the installed one is replaced".to_string()); }
            let sum = sum_of(new).map_err(|e| format!("the new one cannot be read: {e}"))?;
            if !sum.eq_ignore_ascii_case(&n.sum) { let _ = remove(new); return Err("the new one has been changed since it was fetched".into()); }
            let mine = sum_of(&now).map_err(|e| format!("this one cannot be read: {e}"))?;
            self.set_begun(0);
            self.write_note(&self.note().with("before", Json::map().with("version", self.version.as_str()).with("sum", mine)))?;
            step("noted");
            self.swap(new, BEFORE)
        })();
        drop(only);
        let why = match ready {
            // Nothing has been changed, and the person has a Windfall that runs.
            Err(e) => e,
            Ok(()) => {
                let Err((why, is_sure)) = self.watch(&now, with) else { return Ok(()) };
                // A computer that is busy, or a virus scanner that reads every new program for seconds: one that was only too slow gets a second chance.
                if is_sure || self.note().get("slow").text() == n.version { let _ = self.mark_bad(&n.version); } else { let _ = self.write_note(&self.note().with("slow", n.version.as_str())); }
                step("marked");
                match self.back() { Ok(()) => why, Err(e) => { self.set_begun(2); format!("{why}; and {e}") } }
            }
        };
        log::note("setup", format!("{} did not take over: {why}", n.version));
        start(&now, with, &[(AFTER, me)], &[]).map_err(|e| format!("{why}; {e}"))?;
        Err(why)
    }
    /// Starts it and waits until it says that it is well. Else why not, and whether that is its own fault.
    fn watch(&self, program: &Path, with: &[&str]) -> Result<(), (String, bool)> {
        let given = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
        let well = own(unsafe { CreateEventW(Some(&given), true, false, None) }.map_err(|e| (e.to_string(), false))?);
        let p = start(program, with, &[(WELL, (raw(&well).0 as usize).to_string())], &[raw(&well)]).map_err(|e| (e, true))?;
        step("started");
        let end = unsafe { WaitForMultipleObjects(&[raw(&well), raw(&p)], false, self.patience.as_millis() as u32) };
        if end == WAIT_OBJECT_0 { return Ok(()); }
        let _ = unsafe { TerminateProcess(raw(&p), 1) };
        is_over(raw(&p), Duration::from_secs(3));
        Err(if end == WAIT_TIMEOUT { ("it never said that it was well".into(), false) } else { ("it ended at once".into(), true) })
    }
    fn back(&self) -> Result<(), String> {
        let before = self.file(BEFORE);
        let was = self.note().get("before").get("sum").text().to_string();
        if sum_of(&before).ok().is_none_or(|s| s != was) { return Err("the one before is not whole".into()); }
        self.swap(&before, BAD)?;
        self.set_begun(0);
        let mut j = self.note();
        j.remove("before");
        let _ = self.write_note(&j);
        Ok(())
    }

    /// See [`crate::is_well`].
    pub fn is_well(&self) {
        if let Some(h) = std::env::var(WELL).ok().and_then(|v| v.parse::<usize>().ok()).filter(|&h| h != 0) {
            let h = windows::Win32::Foundation::HANDLE(h as *mut _);
            // Not on to those that we start.
            unsafe { let _ = SetEvent(h); let _ = windows::Win32::Foundation::SetHandleInformation(h, 1, windows::Win32::Foundation::HANDLE_FLAGS(0)); std::env::remove_var(WELL); }
        }
        let Some(_mine) = mine() else { return };
        if self.here() == Here::Store || self.is_in_place() { self.tools(); }
        if self.is_in_place() { self.settle(); }
    }
    /// See [`crate::stays_well`].
    pub fn stays_well(&self) {
        let Some(_mine) = mine() else { return };
        if !self.is_in_place() { return; }
        let mut j = self.note();
        let bad: Vec<Json> = j.get("bad").list().iter().filter(|v| is_after(v.text(), &self.version)).cloned().collect();
        if j.has("before") || j.get("bad").list().len() != bad.len() {
            j.remove("before");
            j.remove("slow");
            if bad.is_empty() { j.remove("bad"); } else { j.set("bad", Json::List(bad)); }
            if j.entries().is_empty() { let _ = remove(&self.file(NOTE)); } else { let _ = self.write_note(&j); }
        }
        // The note goes before the file does: a file nobody knows of is taken away, a note about none could mislead.
        self.set_begun(0);
        for f in [BEFORE, BAD] { let _ = remove(&self.file(f)); }
        for e in fs::read_dir(&self.program).into_iter().flatten().flatten() { let n = e.file_name(); let n = n.to_string_lossy(); if n.ends_with(".gone") || n.ends_with(".tmp") { let _ = remove(&e.path()); } }
        self.settle();
        self.tools();
        self.take_leftovers_away();
    }
    /// See [`crate::went_back`].
    pub fn went_back(&self) -> bool {
        // One look at the disk, and in all but the first minutes after an update that is all.
        if !self.file(BEFORE).exists() || !self.is_in_place() { return false; }
        let j = self.note();
        let version = j.get("before").get("version").text();
        if version.is_empty() || version == self.version { return false; }
        let n = self.begun();
        if n < 2 { self.set_begun(n as usize + 1); return false; }
        let _ = self.mark_bad(&self.version);
        step("marked");
        if let Err(e) = self.back() {
            // Not tried at every start for ever.
            log::note("setup", format!("could not go back to {version}: {e}"));
            self.set_begun(0);
            let _ = remove(&self.file(BEFORE));
            return false;
        }
        give_away();
        log::note("setup", format!("{} fell over twice, back to {version}", self.version));
        let with: Vec<String> = std::env::args().skip(1).collect();
        start(&self.now(), &with.iter().map(String::as_str).collect::<Vec<_>>(), &[(AFTER, std::process::id().to_string())], &[]).is_ok()
    }
    /// See [`crate::left`].
    pub fn left(&self) {
        // Windows may be closing down: it is not waited for a thread that is busy there. One start that counts too much does no harm.
        if let Ok(given) = GIVEN_AWAY.try_lock() && !*given && self.is_in_place() { self.set_begun(0); }
    }

    // ---- installing

    /// See [`crate::install`].
    pub fn install(&self, each: &mut dyn FnMut(f32)) -> Result<PathBuf, String> {
        match self.here() { Here::Store => return Err("the Store looks after this one".into()), Here::Trial if self.mark.is_empty() => return Err("a build is not installed: start it from another folder".into()), _ => {} }
        let (now, next) = (self.now(), self.file(NEXT));
        let is_first = !now.exists() && !self.old.is_dir();
        // Somebody who has switched it off in the one before means it.
        let starts = if is_first { Starts::On } else { self.with_windows() };
        let mut back: Vec<Box<dyn FnOnce() + '_>> = Vec::new();
        let mut ran = None;
        let done = (|| {
            if !self.is_in_place() {
                fs::create_dir_all(&self.program).map_err(|e| format!("no folder could be made: {e}"))?;
                patiently(|| copy(&self.me, &next, &mut |f| each(f * 0.7))).map_err(|e| format!("it could not be copied: {e}"))?;
                let sum = sum_of(&next).map_err(|e| e.to_string())?;
                if sum_of(&self.me).ok().as_ref() != Some(&sum) { return Err("the copy is not whole".to_string()); }
                step("copied");
                let was = sum_of(&now).ok();
                let (places, names) = (self.old_parts().into_iter().chain([self.program.clone()]).collect::<Vec<_>>(), crate::one::Names::new(&self.mark));
                let those = || run::running(&|id, f| places.iter().any(|p| is_at(f, p)) || self.is_before(id, f));
                ran = those().into_iter().map(|r| r.file).find(|f| f.file_name().is_some_and(|n| n.eq_ignore_ascii_case(NOW)));
                run::end_all(&those, Some(&names), self.patience.min(Duration::from_secs(8)));
                step("ended");
                // Whoever still holds the name would send the new one away as soon as it starts. (Moving out of 0.17's place we hold it ourselves.)
                if self.here() != Here::OldPlace && !names.is_free() {
                    names.ask_to_end();
                    if Stop::new().until(Duration::from_secs(5), || names.is_free().then_some(())).is_none() { return Err("another Windfall runs and does not end, perhaps as administrator".into()); }
                }
                if was.as_ref() == Some(&sum) { let _ = remove(&next); } else {
                    let version = self.registry.text(&self.entry(), "DisplayVersion").unwrap_or_default();
                    self.set_begun(0);
                    match &was { Some(s) => self.write_note(&self.note().with("before", Json::map().with("version", version).with("sum", s.as_str())))?, None => { let _ = remove(&self.file(NOTE)); } }
                    self.swap(&next, BEFORE)?;
                    back.push(Box::new(move || if was.is_some() { let _ = self.swap(&self.file(BEFORE), BAD); let _ = remove(&self.file(BAD)); } else { let _ = remove(&self.now()); }));
                }
            }
            each(0.75);
            self.tools();
            step("tools");
            let link = self.menu().ok_or("Windows did not say where the Start menu is")?.join(format!("{}.lnk", self.name()));
            let was = fs::read(&link).ok();
            let at = link.clone();
            back.push(Box::new(move || { let _ = match was { Some(b) => fs::write(&at, b), None => remove(&at) }; }));
            let to = now.clone();
            link::asked(move || link::write(&link, &to)).ok_or("the Start menu did not answer")?.map_err(|e| format!("no shortcut could be made: {e}"))?;
            step("shortcut");
            each(0.85);
            let was = self.registry.values(&self.entry());
            back.push(Box::new(move || self.registry.put_back(&self.entry(), &was)));
            self.write_entry()?;
            step("entry");
            let was = self.registry.text(RUN, &self.name());
            back.push(Box::new(move || { let _ = match was { Some(v) => self.registry.set_text(RUN, &self.name(), &v), None => self.registry.remove(RUN, &self.name()) }; }));
            // Where it is not allowed, the settings show that it is off.
            if starts != Starts::Off && let Err(e) = self.run_with_windows() { log::note("setup", format!("not started with Windows: {e}")); }
            step("starts");
            each(0.95);
            Ok(())
        })();
        if let Err(e) = done {
            let _ = remove(&next);
            for b in back.into_iter().rev() { b(); }
            if is_first { let _ = remove(&self.file(NOTE)); let _ = fs::remove_dir(&self.program); }
            if let Some(ran) = ran { let _ = start(&ran, &["--quietly"], &[], &[]); }
            log::note("setup", format!("not installed: {e}"));
            return Err(e);
        }
        drop(back);
        self.take_old_away();
        each(1.0);
        Ok(now)
    }

    fn write_entry(&self) -> Result<(), String> {
        let (r, k, now) = (&self.registry, self.entry(), self.now());
        let size: u64 = [now.clone(), self.tool()].iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum();
        let c = wf_base::time::local(wf_base::time::now()).unwrap_or(wf_base::time::Clock { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0, milli: 0, weekday: 0 });
        if r.text(&k, "InstallDate").is_none() { r.set_text(&k, "InstallDate", &format!("{:04}{:02}{:02}", c.year, c.month, c.day))?; }
        for (name, value) in [
            ("DisplayName", self.name()), ("DisplayVersion", self.version.clone()), ("Publisher", "Linko Insight".into()), ("DisplayIcon", format!("{},0", now.display())),
            ("InstallLocation", self.program.display().to_string()), ("UninstallString", format!("\"{}\" --uninstall", now.display())), ("QuietUninstallString", format!("\"{}\" --uninstall --quiet", now.display())),
            ("URLInfoAbout", "https://github.com/linkoinsight/windfall".into()),
        ] { r.set_text(&k, name, &value)?; }
        for (name, value) in [("EstimatedSize", u32::try_from(size.div_ceil(1024)).unwrap_or(u32::MAX)), ("NoModify", 1), ("NoRepair", 1)] { r.set_number(&k, name, value)?; }
        Ok(())
    }
    /// What an update or an installation that was broken off has left to do.
    fn settle(&self) {
        let (r, k) = (&self.registry, self.entry());
        let is_whole = r.values(&k).is_some();
        if r.text(&k, "DisplayVersion").as_deref() != Some(&self.version) || r.text(&k, "InstallLocation").is_none_or(|p| !same(Path::new(&p), &self.program)) { let _ = self.write_entry(); }
        if !is_whole && let Some(m) = self.menu() { let (at, to) = (m.join(format!("{}.lnk", self.name())), self.now()); link::asked(move || link::write(&at, &to)); }
        if r.text(RUN, &self.name()).is_some_and(|v| !v.to_lowercase().contains(&self.now().to_string_lossy().to_lowercase())) { let _ = self.run_with_windows(); }
        self.take_old_away();
    }

    // ---- 0.17

    /// What its installer has put on the disk. The folder that has its name is its own; in one that the person chose may lie things of theirs.
    pub(crate) fn old_parts(&self) -> Vec<PathBuf> {
        if self.old.file_name().is_some_and(|n| n.to_string_lossy().starts_with(OLD_NAME)) { return vec![self.old.clone()]; }
        // Ours is not among them, if it was the very folder that ours goes to.
        ["current", "packages", "Update.exe", NOW].map(|n| self.old.join(n)).into_iter().filter(|p| !same(p, &self.now())).collect()
    }
    pub(crate) fn remove_old(&self) -> std::io::Result<()> {
        for p in self.old_parts() { if p.is_dir() { patiently(|| fs::remove_dir_all(&p))?; } else { patiently(|| remove(&p))?; } }
        // Only when nothing else lies in it.
        let _ = fs::remove_dir(&self.old);
        Ok(())
    }
    /// A Windfall before 0.18 on this screen, from whatever folder, also one it was only unpacked to: known by its name and by what lies beside it. In a trial only one of that trial.
    fn is_before(&self, id: u32, file: &Path) -> bool {
        let is_ours_to_close = match &self.shell { Some(d) => d.parent().is_some_and(|d| is_in(file, d)), None => self.mark.is_empty() };
        is_ours_to_close && file.file_name().is_some_and(|n| n.eq_ignore_ascii_case(NOW)) && run::is_beside_us(id) && file.with_file_name("Windfall.Core.dll").is_file()
    }
    /// See [`crate::only_one`]. True when there was one.
    pub(crate) fn end_those_before(&self) -> bool {
        let those = || run::running(&|id, f| self.is_before(id, f));
        let there_are = !those().is_empty();
        if there_are { log::note("setup", "0.17 still ran and is closed"); run::end_all(&those, None, Duration::from_secs(8)); }
        there_are
    }
    /// What 0.17 fetched for itself and nobody asks for any more: Node, what it spoke to two assistants through (up to 690 MB together), and how long things took. By the names it
    /// gave them, so that what somebody else has put there stays, and nothing that the person's own command for an assistant leads to.
    fn take_leftovers_away(&self) {
        // At nearly every start there is nothing of it, and then nobody goes through all that runs on the computer.
        if !["task-timings.jsonl", "node", "adapters"].iter().any(|n| self.data.join(n).exists()) { return; }
        if self.old_parts().iter().any(|p| p.exists()) || !run::running(&|id, f| self.is_before(id, f)).is_empty() { return; }
        let _ = remove(&self.data.join("task-timings.jsonl"));
        let is_node = |n: &str| n.starts_with("node-v") && ["-win-x64", "-win-x64.zip", "-win-x64.new"].iter().any(|e| n.ends_with(e));
        let is_adapter = |n: &str| ["claude-agent-acp@", "codex-acp@"].iter().any(|a| n.strip_prefix(a).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())));
        let theirs = Settings::open(self.data.join("config.json"));
        // Nobody knows whether they have chosen one of these themselves: another time.
        if theirs.was_broken() { return; }
        let command = theirs.text("assistantCommand").unwrap_or_default().replace('/', "\\").to_lowercase();
        for (dir, is) in [("node", &is_node as &dyn Fn(&str) -> bool), ("adapters", &is_adapter)] {
            let dir = self.data.join(dir);
            let Ok(all) = fs::read_dir(&dir) else { continue };
            if command.contains(&dir.to_string_lossy().replace('/', "\\").to_lowercase()) { continue; }
            for e in all.flatten().filter(|e| is(&e.file_name().to_string_lossy())) {
                let r = if e.file_type().is_ok_and(|t| t.is_dir()) { fs::remove_dir_all(e.path()) } else { remove(&e.path()) };
                if let Err(e) = r { log::note("setup", format!("what 0.17 had fetched is not all gone yet: {e}")); }
            }
            let _ = fs::remove_dir(&dir);
        }
    }
    /// Its program, its entry and its shortcuts. What it kept for the person lies in the data folder, and is not touched.
    fn take_old_away(&self) {
        let (old, r) = (&self.old, &self.registry);
        if self.old_parts().iter().any(|p| is_at(&self.me, p)) || !self.now().exists() || (!old.is_dir() && r.values(&self.old_entry()).is_none()) { return; }
        // Its updater, which may have started us, ends by itself in a moment.
        if run::running_in(std::slice::from_ref(old)).iter().any(|p| p.file.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Update.exe")) && !run::is_gone_soon(p)) { return; }
        let (folders, inside, to) = (self.linked(), self.old_parts(), self.now());
        run::end_all(&|| run::running_in(&inside), None, Duration::from_secs(5));
        link::asked(move || for l in link::into(&folders, &inside) { let _ = link::write(&l, &to); });
        if r.text(RUN, &self.name()).is_some_and(|v| v.to_lowercase().contains(&old.to_string_lossy().to_lowercase())) { let _ = self.run_with_windows(); }
        let _ = r.remove_key(&self.old_entry());
        if old.is_dir() && let Err(e) = self.remove_old() { log::note("setup", format!("the old one is not all gone yet: {e}")); }
        // What its installer has written of itself elsewhere. The folder may be that of other programs too.
        if self.shell.is_none() {
            let _ = fs::remove_dir_all(std::env::temp_dir().join(format!("velopack_{OLD_NAME}")));
            let logs = files::local().join("velopack");
            let _ = remove(&logs.join(format!("velopack_{OLD_NAME}.log")));
            let _ = fs::remove_dir(&logs);
        }
    }

    // ---- what other apps start

    pub(crate) fn tool(&self) -> PathBuf { self.data.join("tools").join("Windfall.Mcp.exe") }
    /// The same program under the name that stands in the settings of other apps. One of them may be running it, for days.
    fn tools(&self) {
        let (at, dir) = (self.tool(), self.data.join("tools"));
        // 0.17's own reads there what it has to start. It may live on in an app for days, so it is told before anything can go wrong with the rest.
        let (told, now) = (dir.join("windfall.txt"), if self.here() == Here::Store { crate::program() } else { self.now() });
        if fs::read(&told).is_ok_and(|t| t != now.to_string_lossy().as_bytes()) && let Err(e) = patiently(|| files::write(&told, now.to_string_lossy().as_bytes())) { log::note("setup", format!("0.17's tool was not told where Windfall is: {e}")); }
        let is = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
        if is(&at) != is(&self.me) {
            let next = dir.join("Windfall.Mcp.tmp");
            let put = (|| {
                fs::create_dir_all(&dir)?;
                copy(&self.me, &next, &mut |_| ())?;
                fs::File::options().write(true).open(&next)?.set_modified(fs::metadata(&self.me)?.modified()?)?;
                if at.exists() && fs::rename(&next, &at).is_err() { patiently(|| fs::hard_link(&at, dir.join(format!("Windfall.Mcp.{}.gone", wf_base::time::now() as u64))))?; }
                if next.exists() { patiently(|| fs::rename(&next, &at))?; }
                std::io::Result::Ok(())
            })();
            if let Err(e) = put { log::note("setup", format!("the tool for other apps stays the old one: {e}")); let _ = remove(&next); return; }
        }
        // First the programs: while one of them runs, what it may still want to load stays.
        let all: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| *p != at && p.file_name().is_some_and(|n| n != "windfall.txt")).collect();
        let is_free = all.iter().filter(|p| p.extension().is_some_and(|e| e == "gone")).all(|p| remove(p).is_ok());
        if !is_free { return; }
        for p in all { if p.is_dir() { let _ = fs::remove_dir_all(&p); } else { let _ = remove(&p); } }
        for d in ["tools.new", "tools.old"] { let _ = fs::remove_dir_all(self.data.join(d)); }
    }

    // ---- with Windows

    /// See [`crate::with_windows`].
    pub fn with_windows(&self) -> Starts {
        if self.here() == Here::Store { return crate::store::starts(None); }
        // An odd first number is one that has been switched off in Windows' own settings.
        if self.registry.text(RUN, &self.name()).is_none() { Starts::Off } else if self.registry.bytes(APPROVED, &self.name()).and_then(|b| b.first().copied()).is_some_and(|b| b & 1 == 1) { Starts::OffInWindows } else { Starts::On }
    }
    fn run_with_windows(&self) -> Result<(), String> { self.registry.set_text(RUN, &self.name(), &format!("\"{}\" --quietly", self.now().display())) }
    /// See [`crate::set_with_windows`].
    pub fn set_with_windows(&self, on: bool) -> Result<Starts, String> {
        match self.here() {
            Here::Store => return Ok(crate::store::starts(Some(on))),
            Here::Trial if self.mark.is_empty() => return Err("a build does not start with Windows".into()),
            _ => {}
        }
        // What Windows' own switch says stays as it is.
        if on { self.run_with_windows()?; } else { self.registry.remove(RUN, &self.name())?; }
        Ok(self.with_windows())
    }
    pub(crate) fn no_start(&self) -> Result<(), String> { self.registry.remove(RUN, &self.name())?; if self.registry.bytes(APPROVED, &self.name()).is_some() { self.registry.remove(APPROVED, &self.name())?; } Ok(()) }

    // ---- for taking it away

    pub(crate) fn no_entries(&self) -> Result<(), String> {
        let (folders, inside) = (self.linked(), self.old_parts().into_iter().chain([self.program.clone(), self.data.join("tools")]).collect::<Vec<_>>());
        link::asked(move || for l in link::into(&folders, &inside) { link::remove(&l); });
        self.no_start().and(self.registry.remove_key(&self.old_entry())).and(self.registry.remove_key(&self.entry()))
    }
}
