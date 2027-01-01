//! Shortcuts. The shell is asked on a thread of its own that is not waited for longer than it deserves: it may be held up by a drive that does not answer.
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::text::{from_wide, wide};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::{Interface, PCWSTR, Result};

// SAFETY, where nothing else is said: whoever calls these is on a thread that has COM (`asked`), what COM gives is let go of before the function ends, and a text ends with a zero
// and lives until the call is over.

/// With COM as the shell wants it. None when it did not come back in time.
pub(crate) fn asked<T: Send + 'static>(what: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, came) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().name("shell".into()).stack_size(512 << 10).spawn(move || {
        let is_in = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        let _ = tell.send(what());
        if is_in { unsafe { CoUninitialize() }; }
    }).ok()?;
    came.recv_timeout(Duration::from_secs(10)).ok()
}

/// Always a new one: what stood in an old one, such as a name for the taskbar that only 0.17 used, does not come along.
pub(crate) fn write(at: &Path, program: &Path) -> Result<()> {
    let (file, folder, to) = (wide(&program.to_string_lossy()), wide(&program.parent().unwrap_or(program).to_string_lossy()), wide(&at.to_string_lossy()));
    if let Some(p) = at.parent() { let _ = std::fs::create_dir_all(p); }
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(file.as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
        l.SetIconLocation(PCWSTR(file.as_ptr()), 0)?;
        l.cast::<IPersistFile>()?.Save(PCWSTR(to.as_ptr()), true)
    }
}
/// The program it stands for, as it is written there; nothing is looked for.
pub(crate) fn target(at: &Path) -> Option<PathBuf> {
    let from = wide(&at.to_string_lossy());
    let mut b = [0u16; 1024];
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(PCWSTR(from.as_ptr()), STGM_READ).ok()?;
        l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
    }
    Some(from_wide(&b)).filter(|s| !s.is_empty()).map(PathBuf::from)
}
/// Out of the taskbar and the Start menu, where somebody has pinned it, and then away.
pub(crate) fn remove(at: &Path) {
    let name = wide(&at.to_string_lossy());
    let _ = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(name.as_ptr()), None) }.and_then(|i| unsafe { CoCreateInstance::<_, IStartMenuPinnedList>(&StartMenuPin, None, CLSCTX_INPROC_SERVER)?.RemoveFromList(&i) });
    let _ = std::fs::remove_file(at);
}
/// Those in these folders whose program lies in one of `inside`, or is one of them.
pub(crate) fn into(folders: &[PathBuf], inside: &[PathBuf]) -> Vec<PathBuf> {
    folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flat_map(|d| d.flatten().map(|e| e.path()).take(2000))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter(|p| target(p).is_some_and(|t| inside.iter().any(|i| crate::is_at(&t, i)))).collect()
}
pub(crate) fn known(which: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        // The text is Windows' own: copied, and let go of once.
        let p = SHGetKnownFolderPath(which, KF_FLAG_DONT_VERIFY, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    }
}
