//! Finds the browser that is on the computer and starts it: without a window, or with one for the person to sign in.
use crate::wire::{Event, Wire, lock};
use std::ffi::c_void;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wf_base::stop::Stop;
use wf_base::text::{from_wide, wide};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, PWSTR, w};

// SAFETY, where nothing else is said: a handle in a call is held by an `Owned` for longer than the call takes, a text ends with a zero, and what Windows writes into is ours and told with
// its size.

/// The browser's program file. Edge is part of Windows, but can be taken away. A profile stays with the one that made it, for the other
/// cannot read its sign-ins.
pub fn find(profile: &Path) -> Result<PathBuf, String> {
    // For trials with the other one.
    let wanted = std::env::var_os("WINDFALL_BROWSER").map(PathBuf::from).filter(|p| p.is_file());
    let edge = registered(w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\msedge.exe"));
    let chrome = registered(w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\chrome.exe"));
    let last = std::fs::read(profile.join("Last Browser")).map(|b| from_wide(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()).to_lowercase()).unwrap_or_default();
    let mut all: Vec<PathBuf> = if last.ends_with("chrome.exe") { [wanted, chrome, edge] } else { [wanted, edge, chrome] }.into_iter().flatten().collect();
    if all.is_empty() { return Err("This needs Microsoft Edge or Google Chrome, and neither is on this computer.".into()); }
    all.retain(|p| is_free(p, profile));
    all.into_iter().next().ok_or_else(|| "The rules that are set for the browser on this computer do not let Windfall have one of its own beside the person's.".into())
}
pub fn is_edge(program: &Path) -> bool { program.file_name().is_some_and(|n| n.eq_ignore_ascii_case("msedge.exe")) }
/// Whoever looks after the computer may have laid down that every browser uses one folder, whatever it is started with: ours would be the
/// person's own then. Or that it does not run without a window, or lets nobody speak to it.
fn is_free(program: &Path, profile: &Path) -> bool {
    let key = if is_edge(program) { w!("SOFTWARE\\Policies\\Microsoft\\Edge") } else { w!("SOFTWARE\\Policies\\Google\\Chrome") };
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().all(|root| {
        let has_folder = said(root, key, w!("UserDataDir")).is_some_and(|f| !Path::new(&f).as_os_str().eq_ignore_ascii_case(profile));
        let forbids = |name: PCWSTR| { let (mut v, mut n) = (1u32, 4u32); unsafe { RegGetValueW(root, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut c_void), Some(&mut n)) }.is_ok() && v == 0 };
        !has_folder && !forbids(w!("RemoteDebuggingAllowed")) && !forbids(w!("HeadlessModeEnabled"))
    })
}
fn registered(key: PCWSTR) -> Option<PathBuf> {
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().find_map(|root| said(root, key, PCWSTR::null()).map(|s| PathBuf::from(s.trim_matches('"'))).filter(|p| p.is_file()))
}
/// A text in the registry; an empty one when it is too long to be a path.
fn said(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of::<[u16; 1024]>() as u32;
    match unsafe { RegGetValueW(root, key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n)) } { ERROR_SUCCESS => Some(from_wide(&b)), ERROR_MORE_DATA => Some(String::new()), _ => None }
}

/// 159, of 159.0.4402.78.
fn version(program: &Path) -> Option<u32> {
    let name = wide(program.to_str()?);
    let at = PCWSTR(name.as_ptr());
    let n = unsafe { GetFileVersionInfoSizeW(at, None) };
    // As u32 so that it lies as Windows wants it.
    let mut b = vec![0u32; n as usize / 4 + 1];
    unsafe { GetFileVersionInfoW(at, None, n, b.as_mut_ptr() as *mut c_void) }.ok()?;
    let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
    let is_there = unsafe { VerQueryValueW(b.as_ptr() as *const c_void, w!("\\"), &mut p, &mut len) }.as_bool();
    if !is_there { return None; }
    fixed(&b, p, len).map(|v| v.dwFileVersionMS >> 16)
}
/// What Windows points to in `b`. The file may be anybody's, so it is only read where all of it lies in there, and wherever it begins.
fn fixed(b: &[u32], p: *const c_void, len: u32) -> Option<VS_FIXEDFILEINFO> {
    let size = size_of::<VS_FIXEDFILEINFO>();
    let (at, last) = ((p as usize).checked_sub(b.as_ptr() as usize)?, size_of_val(b).checked_sub(size)?);
    if at > last || (len as usize) < size { return None; }
    // SAFETY: all of it lies in `b`, as was just reckoned. It is nothing but numbers, and is read as if it could begin anywhere.
    Some(unsafe { (p as *const VS_FIXEDFILEINFO).read_unaligned() })
}

/// Held for as long as we have the profile. Windows lets go of it when we end, however that happens.
pub struct Hold { _file: File, pub profile: PathBuf, /** The one with the sign-ins, and not one beside it. */ pub is_first: bool }
/// Two of Windfall's workers cannot have the same profile open. The second one gets another beside it, without the sign-ins.
pub fn hold(profile: &Path) -> Result<Hold, String> {
    for n in 1..10 {
        let mut p = profile.as_os_str().to_owned();
        if n > 1 { p.push(format!("-{n}")); }
        let mut l = p.clone();
        l.push(".lock");
        let _ = std::fs::create_dir_all(&p);
        if let Ok(f) = std::fs::OpenOptions::new().create(true).write(true).truncate(false).share_mode(0).open(&l) { return Ok(Hold { _file: f, profile: p.into(), is_first: n == 1 }); }
    }
    Err("Windfall's own browser is being used by other work already".into())
}

/// Ends browsers that still hold the profile though nobody owns them any more. Only ours: the profile's folder stands on their command line.
pub fn end_leftovers(program: &Path, profile: &Path, stop: &Stop) {
    if !is_held(profile) { return; }
    let (Some(name), Some(folder)) = (program.file_name().and_then(|n| n.to_str()), profile.to_str()) else { return };
    let Ok(all) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return };
    let all = Owned(all);
    let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut goes_on = unsafe { Process32FirstW(all.0, &mut e) }.is_ok();
    while goes_on {
        if from_wide(&e.szExeFile).eq_ignore_ascii_case(name) && let Ok(p) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, e.th32ProcessID) } {
            let p = Owned(p);
            if command_line(p.0).is_some_and(|l| is_of(&l, folder)) { let _ = unsafe { TerminateProcess(p.0, 1) }; }
        }
        goes_on = unsafe { Process32NextW(all.0, &mut e) }.is_ok();
    }
    stop.until(Duration::from_secs(3), || (!is_held(profile)).then_some(()));
}
/// The browser keeps this file open for as long as it is there. When nobody does, there is nothing to look for.
pub fn is_held(profile: &Path) -> bool { matches!(std::fs::OpenOptions::new().read(true).share_mode(0).open(profile.join("lockfile")), Err(e) if e.kind() != std::io::ErrorKind::NotFound) }
fn command_line(p: HANDLE) -> Option<String> {
    let mut n = 0u32;
    // The answer is a UNICODE_STRING that points to the letters after it.
    let _ = unsafe { NtQueryInformationProcess(p, ProcessCommandLineInformation, std::ptr::null_mut(), 0, &mut n) };
    if n == 0 || n > 1 << 20 { return None; }
    let mut b = vec![0u64; n as usize / 8 + 1];
    unsafe { NtQueryInformationProcess(p, ProcessCommandLineInformation, b.as_mut_ptr() as *mut c_void, n, &mut n) }.ok().ok()?;
    let units: Vec<u16> = b.iter().flat_map(|q| (0..4).map(move |i| (q >> (16 * i)) as u16)).collect();
    let len = *units.first()? as usize / 2;
    units.get(8..8 + len).map(String::from_utf16_lossy)
}
/// Whether that profile, and not one whose name begins the same way, stands on it.
fn is_of(line: &str, folder: &str) -> bool {
    let (line, want) = (line.to_lowercase(), format!("--user-data-dir={}", folder.to_lowercase()));
    line.match_indices(&want).any(|(i, w)| line[i + w.len()..].chars().next().is_none_or(|c| c == '"' || c == ' ' || c == '\\' && line[i + w.len() + 1..].starts_with(['"', ' '])))
}

/// The person's own Downloads folder, wherever they have put it.
pub fn downloads() -> Option<PathBuf> {
    // SAFETY, of the three calls: the text is Windows' own. It ends with a zero, is copied, and is let go of once.
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) }.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s.map(PathBuf::from)
}

struct Owned(HANDLE);
// SAFETY: handles to processes and jobs may be used from any thread.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }

/// A browser that is running. It ends when this is let go of, also when we are ended ourselves: the last handle to its job goes with us.
pub struct Running { process: Owned, job: Owned }
impl Running {
    /// Ends it at once, with all it has started, and waits until its files are free.
    pub fn end(&self) { let _ = unsafe { TerminateJobObject(self.job.0, 1) }; self.ended(Duration::from_secs(3), None); }
    /// Waits for its end. None when it was stopped.
    pub fn ended(&self, most: Duration, stop: Option<&Stop>) -> Option<bool> {
        let ms = most.as_millis().min(u32::MAX as u128 - 1) as u32;
        let r = match stop { Some(s) => unsafe { WaitForMultipleObjects(&[self.process.0, s.event()], false, ms) }, None => unsafe { WaitForSingleObject(self.process.0, ms) } };
        if r == WAIT_OBJECT_0 { Some(true) } else if r == WAIT_TIMEOUT { Some(false) } else { None }
    }
}

/// What both ways of starting it have in common.
fn words(profile: &Path) -> Vec<String> {
    // Who the person is comes back the next time, also where a site wanted to forget it with the browser. The pages that were open do not.
    for d in ["Sessions", "Sessions_Encrypted", "EdgeSessions"] { let _ = std::fs::remove_dir_all(profile.join("Default").join(d)); }
    // Edge opens a page of its own about each file that comes, which here only costs time.
    let its = profile.join("Default").join("Preferences");
    if let Ok(mut p) = wf_base::files::read_json(&its).map(Option::unwrap_or_default) && p.at("browser.show_hub_popup_on_download_start").is_null() {
        let b = p.get("browser").clone().with("show_hub_popup_on_download_start", false);
        p.set("browser", b);
        let _ = std::fs::create_dir_all(its.parent().unwrap_or(profile)).and_then(|_| wf_base::files::write(&its, p.to_string().as_bytes()));
    }
    let mut w = vec![format!("--user-data-dir={}", profile.display())];
    w.extend(["--restore-last-session", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--disable-background-mode"].map(String::from));
    w
}
/// Our own, without a window. Each switch is there for a reason: it starts sooner, or a page nobody looks at goes on as if somebody did.
fn hidden_words(program: &Path, profile: &Path) -> Vec<String> {
    let mut w = words(profile);
    if let Some(v) = version(program) {
        // Many sites give the one without a window a page that does not work. It is the same browser, and says so.
        w.push(format!("--user-agent=Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{v}.0.0.0 Safari/537.36{}", if is_edge(program) { format!(" Edg/{v}.0.0.0") } else { String::new() }));
    }
    w.extend([
        "--headless=new", "--window-size=1280,1100", "--mute-audio", "--disable-extensions", "--disable-component-update", "--disable-background-networking", "--disable-default-apps", "--disable-breakpad",
        // Fewer programs to start: each costs a tenth of a second and up, and they are waited for one after the other.
        "--enable-features=NetworkServiceInProcess2",
        "--disable-features=StorageServiceOutOfProcess,msImplicitSignin,Translate,OptimizationHints,MediaRouter,GlobalMediaControls",
        "--disable-background-timer-throttling", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding", "--disable-hang-monitor", "--disable-prompt-on-repost", "--hide-scrollbars",
    ].map(String::from));
    w
}

/// Starts it, joined to us by two pipes that no other program can reach.
pub fn start(program: &Path, profile: &Path, wants: fn(&str) -> bool, take: impl Fn(&Arc<Wire>, Event) + Send + 'static) -> Result<(Running, Arc<Wire>), String> {
    let no = |e: std::io::Error| format!("the browser could not be started: {e}");
    let ((its_from, to), (from, its_to)) = (std::io::pipe().map_err(no)?, std::io::pipe().map_err(no)?);
    let (its_from, its_to) = (OwnedHandle::from(its_from), OwnedHandle::from(its_to));
    let mut w = hidden_words(program, profile);
    w.push("--remote-debugging-pipe".into());
    w.push(format!("--remote-debugging-io-pipes={},{}", its_from.as_raw_handle() as usize, its_to.as_raw_handle() as usize));
    // It comes up with the tab that the first page goes into.
    w.push("about:blank".into());
    let running = run(program, &w, &[&its_from, &its_to], false)?;
    drop((its_from, its_to));
    Ok((running, Wire::new(to, from, wants, take).map_err(no)?))
}
/// An ordinary window of the same profile, which we have no hand in.
pub fn start_shown(program: &Path, profile: &Path, address: &str) -> Result<Running, String> {
    let mut w = words(profile);
    w.extend(["--disable-features=msImplicitSignin".into(), "--new-window".into(), address.into()]);
    run(program, &w, &[], true)
}

/// As Windows' own rules for a command line have it.
fn quoted(word: &str) -> String {
    if !word.is_empty() && !word.contains([' ', '\t', '"']) { return word.into(); }
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in word.chars() {
        match c { '\\' => slashes += 1, '"' => { out.push_str(&"\\".repeat(slashes + 1)); slashes = 0; } _ => slashes = 0 }
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

fn run(program: &Path, words: &[String], goes_along: &[&OwnedHandle], is_shown: bool) -> Result<Running, String> {
    // What is made between these two lines by another thread of ours would inherit the pipes too.
    static ONE: Mutex<()> = Mutex::new(());
    let no = |e: windows::core::Error| format!("the browser could not be started: {}", e.message());
    let job = Owned(unsafe { CreateJobObjectW(None, PCWSTR::null()) }.map_err(no)?);
    let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &limit as *const _ as *const c_void, size_of_val(&limit) as u32) }.map_err(no)?;

    let handles: Vec<HANDLE> = goes_along.iter().map(|h| HANDLE(h.as_raw_handle())).collect();
    let mut size = 0;
    let _ = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut size) };
    // SAFETY, of the list: it has the room that Windows asked for, and is let go of by `_listed`. That and all that it points to live until the end of this function.
    let mut room = vec![0u64; size / 8 + 1];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr() as *mut c_void);
    unsafe { InitializeProcThreadAttributeList(Some(list), 2, None, &mut size) }.map_err(no)?;
    struct Listed(LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for Listed { fn drop(&mut self) { unsafe { DeleteProcThreadAttributeList(self.0) } } }
    let _listed = Listed(list);
    // It is in the job from its first moment, and these handles and nothing else go along.
    let jobs = [job.0];
    unsafe { UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST as usize, Some(jobs.as_ptr() as *const c_void), size_of_val(&jobs), None, None) }.map_err(no)?;
    if !handles.is_empty() { unsafe { UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(handles.as_ptr() as *const c_void), handles.len() * size_of::<HANDLE>(), None, None) }.map_err(no)?; }

    let mut line = wide(&std::iter::once(program.display().to_string()).chain(words.iter().cloned()).map(|w| quoted(&w)).collect::<Vec<_>>().join(" "));
    let name = wide(&program.display().to_string());
    let mut s = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
    s.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // The worker may be on a desktop that nobody sees. A window for the person belongs on theirs.
    let mut desktop = wide("WinSta0\\Default");
    if is_shown { s.StartupInfo.lpDesktop = PWSTR(desktop.as_mut_ptr()); }
    let mut made = PROCESS_INFORMATION::default();
    let one = lock(&ONE);
    let inherit = |on: bool| for h in &handles { let _ = unsafe { SetHandleInformation(*h, HANDLE_FLAG_INHERIT.0, if on { HANDLE_FLAG_INHERIT } else { HANDLE_FLAGS(0) }) }; };
    inherit(true);
    let r = unsafe { CreateProcessW(PCWSTR(name.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, !handles.is_empty(), EXTENDED_STARTUPINFO_PRESENT, None, PCWSTR::null(), &s.StartupInfo, &mut made) };
    inherit(false);
    drop(one);
    r.map_err(no)?;
    // SAFETY: Windows has just given them to us, and nobody else closes them.
    drop(unsafe { OwnedHandle::from_raw_handle(made.hThread.0) });
    Ok(Running { process: Owned(made.hProcess), job })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_come_through_as_they_are() {
        for (a, b) in [("--a", "--a"), ("--d=C:\\a b", "\"--d=C:\\a b\""), ("a b\\", "\"a b\\\\\""), ("a\"b", "\"a\\\"b\""), ("", "\"\"")] { assert_eq!(quoted(a), b); }
    }
    #[test]
    fn a_version_is_only_read_where_all_of_it_is() {
        let n = size_of::<VS_FIXEDFILEINFO>();
        let mut b = vec![0u32; n / 4 + 2];
        let bytes = b.as_mut_ptr() as *mut u8;
        // SAFETY: six bytes more than it is long from its beginning, in `b` as a whole.
        let its = unsafe { bytes.add(6) };
        unsafe { (its as *mut VS_FIXEDFILEINFO).write_unaligned(VS_FIXEDFILEINFO { dwFileVersionMS: 159 << 16, ..Default::default() }) };
        let read = |p: *const u8, len: usize| fixed(&b, p as *const c_void, len as u32).map(|v| v.dwFileVersionMS >> 16);
        assert_eq!(read(its, n), Some(159));
        assert_eq!([read(its, n - 1), read(its.wrapping_add(3), n), read(its.wrapping_sub(7), n), read(std::ptr::null(), n), read(usize::MAX as *const u8, n)], [None; 5]);
        assert_eq!(fixed(&b[..3], b.as_ptr() as *const c_void, n as u32).map(|v| v.dwFileVersionMS), None);
        // Those that are on this computer.
        for p in [w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\msedge.exe"), w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\chrome.exe")].into_iter().filter_map(registered) { let v = version(&p); println!("{} {v:?}", p.display()); assert!(v.is_some_and(|v| v > 100), "{p:?} {v:?}"); }
    }
    #[test]
    fn only_our_own_are_ended() {
        let f = r"C:\Users\a b\Windfall\browser";
        for l in [r#""C:\e.exe" "--user-data-dir=C:\Users\A b\Windfall\browser" --x"#, r"e.exe --user-data-dir=C:\Users\a b\Windfall\browser", r"e --user-data-dir=C:\Users\a b\Windfall\browser --x", r#"e "--user-data-dir=C:\Users\a b\Windfall\browser\" "#] { assert!(is_of(l, f), "{l}"); }
        for l in [r"e --user-data-dir=C:\Users\a b\Windfall\browser-2 --x", r"e --user-data-dir=C:\Users\a b\Windfall\browser\deeper", "e", r"e C:\Users\a b\Windfall\browser"] { assert!(!is_of(l, f), "{l}"); }
        assert!(command_line(unsafe { GetCurrentProcess() }).is_some_and(|l| l.contains("wf_web")));
    }
    #[test]
    fn one_that_was_left_behind_is_ended() {
        let d = std::env::temp_dir().join(format!("wf-web-left-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let Ok(program) = find(&d) else { return };
        let mut c = std::process::Command::new(&program).args(["--headless=new", "--no-first-run", "--remote-debugging-port=0", &format!("--user-data-dir={}", d.display()), "about:blank"]).spawn().unwrap();
        let is_there = Stop::new().until(Duration::from_secs(20), || is_held(&d).then_some(())).is_some();
        end_leftovers(&program, &d, &Stop::new());
        let is_gone = Stop::new().until(Duration::from_secs(5), || matches!(c.try_wait(), Ok(Some(_))).then_some(())).is_some();
        let _ = c.kill();
        assert!(is_there && is_gone && !is_held(&d), "{is_there} {is_gone}");
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn the_second_gets_a_profile_beside() {
        let d = std::env::temp_dir().join(format!("wf-web-hold-{}", std::process::id()));
        let (a, b) = (hold(&d).unwrap(), hold(&d).unwrap());
        assert!(a.is_first && !b.is_first && b.profile.to_string_lossy().ends_with("-2"));
        drop(a);
        assert!(hold(&d).unwrap().is_first);
        let beside = b.profile.clone();
        drop(b);
        // Nothing is left in the folder for what is passing.
        for p in [d, beside] { let mut l = p.clone().into_os_string(); l.push(".lock"); std::fs::remove_dir_all(p).unwrap(); std::fs::remove_file(l).unwrap(); }
    }
}
