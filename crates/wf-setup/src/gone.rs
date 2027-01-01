//! Going away without leaving anything.
//!
//! Windows does not let the file of a running program go, whatever name it has. So the last of it is done by a small copy of ourselves beside the folder, that
//! waits for our end, takes our file away, and is taken away itself by Windows: its file was opened to be deleted when that opening is closed, before it was started,
//! and the last who has it open is one of Windows' own programs, which ends two seconds after the copy has ended. (Closed any earlier, while the copy's end is still being
//! worked through, Windows leaves the file for good.) No command line that deletes files: virus scanners take that for what malware does.
use crate::Places;
use crate::put::{copy, patiently};
use crate::run::{end_all, is_over, own, raw, running_in, start};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::text::wide;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
use windows::core::PCWSTR;

// SAFETY, where nothing else is said: a handle in a call is owned (`own`) for longer than the call takes, a text ends with a zero, and a number goes with its size.

pub(crate) const GONE: &str = "--gone";
const OURS: &str = "Windfall-gone-";
const LAST: &str = "Windfall-last-";

/// Of the data: the files with settings and what was told (`….json`) and the routines stay, for those who come back. Everything else can be fetched again or is
/// nobody's business afterwards.
fn stays(name: &str) -> bool { let n = name.to_lowercase(); n == "macros" || n.ends_with(".json") }

impl Places {
    /// See [`crate::remove`].
    pub fn remove(&self, all: bool) -> Result<(), String> {
        crate::put::give_away();
        let places: Vec<PathBuf> = [self.program.clone(), self.data.join("tools")].into_iter().chain(self.old_parts()).filter(|f| f.exists()).collect();
        end_all(&|| running_in(&places), Some(&crate::one::Names::new(&self.mark)), Duration::from_secs(8));
        let _ = std::env::set_current_dir(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\".into()));
        let mut why = self.no_entries().err();
        self.remove_data(all);
        let _ = self.remove_old();
        if self.program.is_dir() && let Err(e) = self.remove_program() { why = why.or(Some(e)); }
        why.map_or(Ok(()), Err)
    }
    pub(crate) fn remove_data(&self, all: bool) {
        // Somebody may have given a trial a folder in which other things lie too.
        if ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "SystemRoot", "ProgramFiles"].iter().filter_map(std::env::var_os).any(|p| crate::is_in(Path::new(&p), &self.data) || crate::same(Path::new(&p), &self.data)) { return; }
        for e in fs::read_dir(&self.data).into_iter().flatten().flatten() {
            if !all && stays(&e.file_name().to_string_lossy()) { continue; }
            // Only the link to it, where somebody has laid it elsewhere.
            let is_folder = e.file_type().is_ok_and(|t| t.is_dir());
            let _ = patiently(|| if is_folder { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()).or_else(|_| fs::remove_dir(e.path())) });
        }
        // Only when nothing is left in it.
        let _ = fs::remove_dir(&self.data);
    }
    fn remove_program(&self) -> Result<(), String> {
        let beside = self.program.parent().ok_or("the folder lies nowhere")?;
        let mine = beside.join(format!("{OURS}{}.exe", std::process::id()));
        let runs = crate::is_in(&self.me, &self.program);
        if runs { patiently(|| fs::rename(&self.me, &mine)).map_err(|e| format!("the program could not be moved out of its folder: {e}"))?; }
        crate::put::step("moved");
        let folder = patiently(|| fs::remove_dir_all(&self.program)).map_err(|e| format!("its folder could not be taken away: {e}"));
        if runs && let Err(e) = last(beside, &mine) {
            // Windows' own cleaning takes away what lies there and nobody uses.
            let _ = fs::rename(&mine, std::env::temp_dir().join(format!("{OURS}{}.tmp", std::process::id())));
            return Err(e);
        }
        folder
    }
}

fn last(beside: &Path, mine: &Path) -> Result<(), String> {
    let file = beside.join(format!("{LAST}{}.exe", std::process::id()));
    copy(mine, &file, &mut |_| ()).map_err(|e| format!("what takes away the last could not be made: {e}"))?;
    let name = wide(&file.to_string_lossy());
    let done = (|| {
        let h = patiently(|| unsafe { CreateFileW(PCWSTR(name.as_ptr()), DELETE.0 | SYNCHRONIZE.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_DELETE_ON_CLOSE, None) }.map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))).map(own).map_err(|e| e.to_string())?;
        // The name goes at once, also when a virus scanner has the file open for minutes, as some do with every program that is new to them. Where Windows is too old for that, it goes with the last of them.
        let how = FILE_DISPOSITION_FLAG_DELETE.0 | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0 | FILE_DISPOSITION_FLAG_ON_CLOSE.0;
        let _ = unsafe { SetFileInformationByHandle(raw(&h), FileDispositionInfoEx, std::ptr::from_ref(&how).cast(), size_of_val(&how) as u32) };
        unsafe { SetHandleInformation(raw(&h), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }.map_err(|e| e.to_string())?;
        start(&file, &[GONE, &std::process::id().to_string(), &mine.to_string_lossy(), &(raw(&h).0 as usize).to_string()], &[], &[raw(&h)])
    })();
    if done.is_err() { let _ = fs::remove_file(&file); }
    done.map(|_| ())
}
/// What the copy does: only for the file of one that has just gone, beside itself.
pub(crate) fn gone(args: &[String]) -> i32 {
    let (Some(id), Some(file), Ok(me)) = (args.first().and_then(|a| a.parse::<u32>().ok()), args.get(1).map(PathBuf::from), std::env::current_exe()) else { return 2 };
    let name = |p: &Path, with: &str| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(with));
    if !name(&file, OURS) || !name(&me, LAST) || file.parent() != me.parent() { return 2; }
    // Somebody may still be reading that it is gone.
    if let Ok(p) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.map(own) { is_over(raw(&p), Duration::from_secs(3600)); }
    let is_gone = (0..10).any(|_| patiently(|| fs::remove_file(&file)).is_ok() || !file.exists());
    // It waits, and has our own file open longer than we live.
    if let Some(h) = args.get(2).and_then(|a| a.parse::<usize>().ok()).filter(|&h| h != 0) {
        let wait = Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("timeout.exe");
        let _ = start(&wait, &["/t", "3", "/nobreak"], &[], &[HANDLE(h as *mut _)]);
    }
    i32::from(!is_gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_takes_away_nothing_it_was_not_made_for() {
        let f = std::env::temp_dir().join(format!("wf-not-ours-{}.exe", std::process::id()));
        fs::write(&f, b"mine").unwrap();
        assert_eq!((gone(&["1".into(), f.to_string_lossy().into_owned()]), gone(&[]), gone(&["x".into(), "y".into()])), (2, 2, 2));
        assert!(f.exists());
        fs::remove_file(f).unwrap();
        assert_eq!(["config.json", "macros", "job.line.json", "windfall.log", "models", "chatgpt.key", "audit.jsonl", "config.json.unreadable"].map(stays), [true, true, true, false, false, false, false, false]);
    }
}
