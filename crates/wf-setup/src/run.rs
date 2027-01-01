//! Starting the next Windfall so that it lives on without us, and asking those that run to end.
use crate::is_at;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::text::wide;
use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle` for longer than the call takes, and what Windows writes into is ours and told with its size.
// The number of a process that is gone, or a window that is, gives an error and nothing worse.

/// In the surroundings of one that is started while its forerunner still lives: the number of that one, which [`crate::only_one`] lets end first.
pub(crate) const AFTER: &str = "WINDFALL_AFTER";
/// The event that says "I am well", for the one that waits: [`crate::is_well`].
pub(crate) const WELL: &str = "WINDFALL_WELL";

pub(crate) fn raw(h: &OwnedHandle) -> HANDLE { HANDLE(h.as_raw_handle()) }
// SAFETY: called with what Windows has just made for us and with nothing else, so nobody but us closes it.
pub(crate) fn own(h: HANDLE) -> OwnedHandle { unsafe { OwnedHandle::from_raw_handle(h.0) } }
pub(crate) fn is_over(h: HANDLE, wait: Duration) -> bool { unsafe { WaitForSingleObject(h, wait.as_millis() as u32) == WAIT_OBJECT_0 } }

/// As the C runtime of the other side reads it back.
fn quoted(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '"']) { return arg.into(); }
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in arg.chars() {
        if c == '\\' { slashes += 1; } else { if c == '"' { out.extend(std::iter::repeat_n('\\', slashes + 1)); } slashes = 0; }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out + "\""
}

/// Without anything of ours open in it but `gives`, in no folder of ours (that could not be taken away then), and outside of the job we may be in, where that is allowed.
/// What we ourselves were told by [`AFTER`] and [`WELL`] is not told on.
pub(crate) fn start(program: &Path, with: &[&str], tell: &[(&str, String)], gives: &[HANDLE]) -> Result<OwnedHandle, String> {
    let mut line = wide(&std::iter::once(format!("\"{}\"", program.display())).chain(with.iter().map(|a| quoted(a))).collect::<Vec<_>>().join(" "));
    let mut all: Vec<(String, String)> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).filter(|(k, _)| ![AFTER, WELL].contains(&k.as_str())).collect();
    // Windows keeps them in the order of their names, and expects that of us.
    for (k, v) in tell { let at = all.iter().position(|(n, _)| n.to_uppercase().as_str() > *k).unwrap_or(all.len()); all.insert(at, (k.to_string(), v.clone())); }
    let env: Vec<u16> = all.iter().flat_map(|(k, v)| wide(&format!("{k}={v}"))).chain([0]).collect();
    let folder = wide(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\".into()));
    let file = wide(&program.to_string_lossy());
    let failed = |e: windows::core::Error| format!("{} could not be started ({:#x})", program.file_name().unwrap_or_default().display(), e.code().0);
    let mut room = 0usize;
    let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut room) };
    let mut list = vec![0usize; room.div_ceil(size_of::<usize>()).max(1)];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
    let mut its = PROCESS_INFORMATION::default();
    // SAFETY: the list has the room that Windows asked for, and is let go of whether or not the program was started. It and what it points to (`gives`) live until then; so do the
    // texts, which all end with a zero. Of the two handles that come back each is closed once.
    unsafe {
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut room).map_err(failed)?;
        let mut made = if gives.is_empty() { Ok(()) } else { UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(gives.as_ptr().cast()), size_of_val(gives), None, None) };
        if made.is_ok() {
            let mut how = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
            how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // One of ours has no console anyway; one of Windows' own shows none.
            let kind = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW;
            for kind in [kind | CREATE_BREAKAWAY_FROM_JOB, kind] {
                made = CreateProcessW(PCWSTR(file.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, !gives.is_empty(), kind, Some(env.as_ptr().cast()), PCWSTR(folder.as_ptr()), &how.StartupInfo, &mut its);
                if made.as_ref().err().is_none_or(|e| e.code() != ERROR_ACCESS_DENIED.to_hresult()) { break; }
            }
        }
        DeleteProcThreadAttributeList(list);
        made.map_err(failed)?;
        let _ = CloseHandle(its.hThread);
    }
    Ok(own(its.hProcess))
}

pub(crate) struct Running { pub id: u32, pub file: PathBuf, process: OwnedHandle }
/// Those whose program lies in one of these folders, or is one of these files, without ourselves.
pub(crate) fn running_in(places: &[PathBuf]) -> Vec<Running> { running(&|_, f| places.iter().any(|p| is_at(f, p))) }
/// Signed in where we are: the same person may be so twice on one computer, and only what is here can be in our way.
pub(crate) fn is_beside_us(id: u32) -> bool {
    let of = |id: u32| { let mut s = 0; unsafe { ProcessIdToSessionId(id, &mut s) }.is_ok().then_some(s) };
    of(id).is_some_and(|s| Some(s) == of(std::process::id()))
}
/// Those of whom this is so, without ourselves.
pub(crate) fn running(is: &dyn Fn(u32, &Path) -> bool) -> Vec<Running> {
    let (mut ids, mut size) = (vec![0u32; 8192], 0u32);
    if unsafe { EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids[..]) as u32, &mut size) }.is_err() { return Vec::new(); }
    ids.truncate(size as usize / size_of::<u32>());
    let me = std::process::id();
    ids.into_iter().filter(|&id| id != 0 && id != me).filter_map(|id| {
        let process = own(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id) }.ok()?);
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        unsafe { QueryFullProcessImageNameW(raw(&process), PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.ok()?;
        let file = PathBuf::from(wf_base::text::from_wide(&b));
        is(id, &file).then_some(Running { id, file, process })
    }).collect()
}

pub(crate) fn is_gone_soon(r: &Running) -> bool { is_over(raw(&r.process), Duration::from_secs(3)) }

/// As Windows does it when it closes down: everybody who has a window hears that it is over, and may put away what they have.
fn say_goodbye(ids: &[u32]) {
    // SAFETY: EnumWindows hands on what it was given, the list below, and nobody else touches that before the call is over.
    unsafe extern "system" fn each(w: HWND, all: LPARAM) -> BOOL {
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(w, Some(&mut p)); (*(all.0 as *mut Vec<(HWND, u32)>)).push((w, p)); }
        true.into()
    }
    let mut all: Vec<(HWND, u32)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(std::ptr::from_mut(&mut all) as isize)) };
    let from = Instant::now();
    for (m, w) in [(WM_QUERYENDSESSION, 0), (WM_ENDSESSION, 1)] {
        for (h, _) in all.iter().filter(|(_, p)| ids.contains(p)) {
            if from.elapsed() > Duration::from_secs(4) { return; }
            unsafe { SendMessageTimeoutW(*h, m, WPARAM(w), LPARAM(ENDSESSION_CLOSEAPP as isize), SMTO_ABORTIFHUNG | SMTO_BLOCK, 1000, None) };
        }
    }
}
/// Asked first, given time to put away what they have, and ended when they do not. True when none of them is there any more.
pub(crate) fn end_all(those: &dyn Fn() -> Vec<Running>, ask: Option<&crate::one::Names>, patience: Duration) -> bool {
    let all = those();
    if all.is_empty() { return true; }
    let from = Instant::now();
    if !ask.is_some_and(|n| n.ask_to_end()) || !all.iter().all(|r| is_over(raw(&r.process), patience.saturating_sub(from.elapsed()) / 2)) { say_goodbye(&all.iter().map(|r| r.id).collect::<Vec<_>>()); }
    for r in &all { if !is_over(raw(&r.process), patience.saturating_sub(from.elapsed())) { let _ = unsafe { TerminateProcess(raw(&r.process), 1) }; } }
    // What they had started themselves may have come up meanwhile.
    for r in those() { let _ = unsafe { TerminateProcess(raw(&r.process), 1) }; is_over(raw(&r.process), Duration::from_secs(2)); }
    all.iter().all(|r| is_over(raw(&r.process), Duration::from_secs(2)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn arguments_as_the_other_side_reads_them() { assert_eq!(["a", "b c", "", r#"d"e"#, r"g h\"].map(super::quoted).join(" "), r#"a "b c" "" "d\"e" "g h\\""#); }
}
