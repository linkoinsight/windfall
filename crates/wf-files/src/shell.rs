//! Commands, in a PowerShell that is kept warm. It is Windows' own (5.1), which is on every computer; what a newer one takes less to start is
//! nothing once it stands ready. Everything that a command starts is in one job, and ends with the command, except a program with a window.
use crate::{disk, paths, registry};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wf_base::rights::OnlyMe;
use wf_base::stop::Stop;
use wf_base::text::wide;
use windows::Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS, ProcessBasicInformation};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GWL_STYLE, GetClassNameW, GetShellWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible, WS_CAPTION};
use windows::core::{BOOL, PCWSTR, PWSTR};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle`, a `File` or a `Job` for longer than the call takes, a text ends with a zero, and what Windows writes
// into is ours and told with its size. The number of a process that is gone, or a window that is, gives an error and nothing worse.

/// What is to be run, and for how long at most.
pub struct Command<'a> { pub line: &'a str, /** Else the person's own folder. */ pub folder: Option<&'a Path>, /** Without a sign of life: no word, no work, no window. */ pub quiet: Duration, /** In all. */ pub most: Duration, /** For what the line gives it to read. */ pub input: Option<&'a [u8]> }
#[derive(Debug, Clone, Default)]
pub struct Ran { pub out: String, /** That of the last program; 1 when there was none and something went wrong. */ pub code: i32, /** Ended because the time was over. */ pub late: bool, /** It opened a window, and that is still there. */ pub shows: bool }

/// So many commands, then a new one: what has gathered in it goes with it.
const COMMANDS: u32 = 60;
/// How long PowerShell may take to start, on a computer that is busy with starting itself.
const START: Duration = Duration::from_secs(20);
const HOST: &str = include_str!("shell.ps1");
/// Much more than anybody reads. What is in the middle goes.
const HEAD: usize = 1 << 20;
const TAIL: usize = 3 << 20;

enum Said { /** As it is, a line. */ Text(String), /** And one that goes on. */ Start(String), /** A line of what PowerShell lays out, tables mostly. */ Block(String), /** Past PowerShell, straight from a program. */ Raw(Vec<u8>), /** That something went wrong. */ Error(String), Done { /** Of the last program. */ code: Option<i32>, /** The line has an exit of its own. */ is_file: bool, is_strange: bool }, Ready }

struct Job(OwnedHandle);
fn handle(h: &impl AsRawHandle) -> HANDLE { HANDLE(h.as_raw_handle()) }
// SAFETY: called with what Windows has just made for us and with nothing else, so nobody but us closes it.
fn owned(h: HANDLE) -> OwnedHandle { unsafe { OwnedHandle::from_raw_handle(h.0) } }
impl Job {
    fn new() -> windows::core::Result<Job> { let j = Job(owned(unsafe { CreateJobObjectW(None, PCWSTR::null()) }?)); j.ends_with_us(true)?; Ok(j) }
    fn ends_with_us(&self, yes: bool) -> windows::core::Result<()> {
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if yes { l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE; }
        unsafe { SetInformationJobObject(handle(&self.0), JobObjectExtendedLimitInformation, (&raw const l).cast(), size_of_val(&l) as u32) }
    }
    fn processes(&self) -> Vec<u32> {
        let mut b = vec![0usize; 1026];
        if unsafe { QueryInformationJobObject(Some(handle(&self.0)), JobObjectBasicProcessIdList, b.as_mut_ptr().cast(), (b.len() * size_of::<usize>()) as u32, None) }.is_err_and(|e| e.code() != ERROR_MORE_DATA.to_hresult()) { return Vec::new(); }
        // Two numbers of four bytes, and then the processes.
        let n = (b[0] as u64 >> 32) as usize;
        b[1..].iter().take(n).map(|&id| id as u32).collect()
    }
    /// How much all of them have worked, read and written.
    fn work(&self) -> u64 {
        let mut i = JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION::default();
        if unsafe { QueryInformationJobObject(Some(handle(&self.0)), JobObjectBasicAndIoAccountingInformation, (&raw mut i).cast(), size_of_val(&i) as u32, None) }.is_err() { return 0; }
        // In one number: a ten thousandth of a second, or a thousand letters.
        ((i.BasicInfo.TotalUserTime + i.BasicInfo.TotalKernelTime) as u64 / 1000).wrapping_add((i.IoInfo.ReadTransferCount + i.IoInfo.WriteTransferCount) >> 10).wrapping_add(i.BasicInfo.TotalProcesses as u64 * 1000)
    }
    /// At once, and nothing that has a window is let be.
    fn end(&self) { let _ = unsafe { TerminateJobObject(handle(&self.0), 1) }; }
}
fn end(id: u32) { if let Ok(h) = unsafe { OpenProcess(PROCESS_TERMINATE, false, id) } { let h = owned(h); let _ = unsafe { TerminateProcess(handle(&h), 1) }; } }

/// Which of these have a window that can be seen; or any at all, as what waits beside the clock has, but for those that Windows gives everybody.
fn with_window(of: &[u32], or_unseen: bool) -> Vec<u32> {
    struct Look<'a> { of: &'a [u32], or_unseen: bool, found: Vec<u32> }
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        // SAFETY: EnumWindows hands on what it was given, the `Look` below, and nobody else touches that before the call is over.
        let l = unsafe { &mut *(l.0 as *mut Look) };
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(w, Some(&mut id)) };
        if l.of.contains(&id) && !l.found.contains(&id) && (unsafe { IsWindowVisible(w) }.as_bool() || l.or_unseen && !is_for_typing(w)) { l.found.push(id); }
        BOOL(1)
    }
    fn is_for_typing(w: HWND) -> bool { let mut b = [0u16; 32]; let n = unsafe { GetClassNameW(w, &mut b) }; matches!(String::from_utf16_lossy(b.get(..n.max(0) as usize).unwrap_or(&[])).as_str(), "IME" | "MSCTFIME UI") }
    let mut l = Look { of, or_unseen, found: Vec::new() };
    if !of.is_empty() { let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut l) as isize)) }; }
    l.found
}
/// Who started it, whether or not that one is still there.
fn parent(id: u32) -> Option<u32> {
    let h = owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?);
    // PROCESS_BASIC_INFORMATION: six numbers as large as a pointer, and the last is this.
    let (mut b, mut n) = ([0usize; 6], 0);
    unsafe { NtQueryInformationProcess(handle(&h), ProcessBasicInformation, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n) }.is_ok().then_some(b[5] as u32)
}
/// Services live by themselves, in the first session, and most of them tell nothing about themselves to somebody who is no administrator.
fn is_service(id: u32) -> bool { let mut session = 1; match unsafe { ProcessIdToSessionId(id, &mut session) } { Ok(()) => session == 0, Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult() } }
/// Those of `all` that belong to one of `to`: itself, or started by it. A browser is one with a window and ten without.
fn family(all: &[u32], to: &[u32]) -> Vec<u32> {
    let by: Vec<(u32, u32)> = all.iter().map(|&p| (p, parent(p).unwrap_or(0))).collect();
    let mut found = to.to_vec();
    loop { let more: Vec<u32> = by.iter().filter(|(p, by)| found.contains(by) && !found.contains(p)).map(|x| x.0).collect(); if more.is_empty() { return found; } found.extend(more); }
}
/// What a person would call a window: seen, and with a title bar. And whose it is.
fn windows() -> Vec<(isize, u32)> {
    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        // SAFETY: EnumWindows hands on what it was given, the list below, and nobody else touches that before the call is over.
        let all = unsafe { &mut *(l.0 as *mut Vec<(isize, u32)>) };
        let mut id = 0;
        if unsafe { IsWindowVisible(w).as_bool() && GetWindowLongPtrW(w, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 && GetWindowThreadProcessId(w, Some(&mut id)) != 0 } { all.push((w.0 as isize, id)); }
        BOOL(1)
    }
    let mut all = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut all) as isize)) };
    all
}
/// A window that Windows opened, for whoever asked: programs from its store and its own settings are begun by a service and shown by one program
/// for all of them, and folders are shown by the desktop. None of that is in a job of ours, and all of it may have been running for long.
/// One that the person opened in the same moment looks no different.
fn is_by_windows(w: isize, id: u32) -> bool {
    // Somebody may be working here while the tests run.
    #[cfg(test)]
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { return false; }
    let (mut desktop, mut hidden) = (0, 0u32);
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut desktop)) };
    // One that is made ready for later is there and is not shown.
    let _ = unsafe { DwmGetWindowAttribute(HWND(w as _), DWMWA_CLOAKED, (&raw mut hidden).cast(), size_of::<u32>() as u32) };
    hidden == 0 && (id == desktop || parent(id).is_some_and(is_service))
}
/// Whether a program is made to have windows, and not to be run in a console.
fn is_made_for_windows(id: u32) -> bool {
    // Where a program says where its "PE\0\0" lies; how far after that the kind of windows it wants stands (24 for the first head, 68 into the second,
    // for 32 and 64 bits alike); and the kind that is no console.
    const HEAD_AT: usize = 0x3C;
    const KIND_AT: usize = 24 + 68;
    const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
    let look = || -> Option<bool> {
        let mut b = Vec::new();
        File::open(disk::raw(&disk::program(id)?)).ok()?.take(4096).read_to_end(&mut b).ok()?;
        let at = |i: usize, n: usize| b.get(i..i + n);
        let head = u32::from_le_bytes(at(HEAD_AT, 4)?.try_into().ok()?) as usize;
        (at(head, 4)? == b"PE\0\0").then_some(u16::from_le_bytes(at(head + KIND_AT, 2)?.try_into().ok()?) == IMAGE_SUBSYSTEM_WINDOWS_GUI)
    };
    look().unwrap_or(false)
}
/// ProcessConsoleHostProcess in phnt, the collected headers of Windows' inner parts; Microsoft's own do not name it. Where it is not known we get an
/// error and no wrong answer, and then a console counts as Windows' own.
const CONSOLE_HOST: PROCESSINFOCLASS = PROCESSINFOCLASS(49);
/// The program that shows the console of this one.
fn console(id: u32) -> Option<u32> {
    let h = owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?);
    let (mut c, mut n) = (0usize, 0u32);
    unsafe { NtQueryInformationProcess(handle(&h), CONSOLE_HOST, (&raw mut c).cast(), size_of::<usize>() as u32, &mut n) }.ok().ok()?;
    // The lowest bits are marks.
    Some(c as u32 & !3).filter(|c| *c != 0)
}
/// Whether that is somebody else than Windows' own, a terminal, which has no window that could be found by this one's number.
fn is_in_terminal(id: u32) -> bool {
    console(id).and_then(disk::program).and_then(|p| Some(p.file_name()?.to_string_lossy().eq_ignore_ascii_case("OpenConsole.exe"))).unwrap_or(false)
}

struct Host { process: OwnedHandle, job: Job, ask: File, said: Receiver<Said>, /** Itself and its console. */ own: Vec<u32>, commands: u32, is_ready: bool }
impl Host {
    fn new(stop: &Stop) -> Result<Host, String> {
        let name = format!("windfall-{}", disk::new_name(32));
        // Used one way only. But one that can do both is the only kind that can be told to wait later on.
        // Nobody but this person can open it, and only once; and further down we look whether it is the PowerShell that we started.
        let ask = {
            let n = wide(&format!(r"\\.\pipe\{name}"));
            let mine = OnlyMe::new().map_err(|e| format!("no pipe: {}", e.message()))?;
            let h = unsafe { CreateNamedPipeW(PCWSTR(n.as_ptr()), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 1 << 16, 1 << 16, 0, Some(mine.attributes())) };
            if h == INVALID_HANDLE_VALUE { return Err(format!("no pipe: {}", std::io::Error::last_os_error())); }
            unsafe { File::from_raw_handle(h.0) }
        };
        let (process, id, job, out) = begin(&format!("$pipe = '{name}'\n{HOST}")).map_err(|e| format!("PowerShell did not start: {}", e.message()))?;
        // So many at most: a program that writes faster than it is read waits. The thread goes when the other end is closed, or nobody takes it.
        let (give, said) = sync_channel(256);
        let mark = format!("\0{name}").into_bytes();
        let _ = std::thread::Builder::new().name("files-said".into()).spawn(move || read_said(out, &mark, &give));
        let from = Instant::now();
        // Asked again and again, for a wait would not hear of a PowerShell that ended before it answered.
        while let Err(e) = unsafe { ConnectNamedPipe(handle(&ask), None) } {
            if e.code() == ERROR_PIPE_CONNECTED.to_hresult() { break; }
            if e.code() != ERROR_PIPE_LISTENING.to_hresult() || from.elapsed() > START || is_over(&process) {
                let why = std::iter::from_fn(|| said.recv_timeout(Duration::from_millis(5)).ok()).filter_map(|s| if let Said::Raw(b) = s { Some(decoded(&b)) } else { None }).collect::<String>();
                return Err(format!("PowerShell does not answer: {}", wf_base::text::one_line(if why.is_empty() { e.message() } else { why }.as_str(), 300)));
            }
            if !stop.rest(Duration::from_millis(3)) { return Err("stopped".into()); }
        }
        let mut who = 0;
        if unsafe { GetNamedPipeClientProcessId(handle(&ask), &mut who) }.is_err() || who != id { return Err("somebody else answered in the place of PowerShell".into()); }
        unsafe { SetNamedPipeHandleState(handle(&ask), Some(&PIPE_WAIT), None, None) }.map_err(|e| e.message())?;
        Ok(Host { process, job, ask, said, own: Vec::new(), commands: 0, is_ready: false })
    }
    /// Waits until it can take a command.
    fn is_ready(&mut self, stop: &Stop, most: Duration) -> bool {
        let from = Instant::now();
        while !self.is_ready {
            match self.said.recv_timeout(Duration::from_millis(4)) { Ok(Said::Ready) => { self.is_ready = true; if self.own.is_empty() { self.own = self.job.processes(); } } Err(RecvTimeoutError::Disconnected) => return false, _ => {} }
            if stop.is_set() || from.elapsed() > most { return self.is_ready; }
        }
        true
    }
    fn is_over(&self) -> bool { is_over(&self.process) }
    fn exit_code(&self) -> Option<i32> { if !self.is_over() { return None; } let mut c = 0; unsafe { GetExitCodeProcess(handle(&self.process), &mut c) }.ok()?; Some(c as i32) }
}
fn is_over(process: &OwnedHandle) -> bool { unsafe { WaitForSingleObject(handle(process), 0) == WAIT_OBJECT_0 } }

/// Without a window, in a job of its own, with nothing of ours but the end of a pipe to write to.
fn begin(script: &str) -> windows::core::Result<(OwnedHandle, u32, Job, File)> {
    let job = Job::new()?;
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    unsafe { CreatePipe(&mut read, &mut write, None, 1 << 16) }?;
    let (read, write) = (unsafe { File::from_raw_handle(read.0) }, owned(write));
    let nul = std::fs::OpenOptions::new().read(true).write(true).open("NUL").map_err(|_| windows::core::Error::from_thread())?;
    let given = [handle(&write), handle(&nul)];
    for h in given { unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?; }
    let jobs = [handle(&job.0)];
    let mut size = 0;
    let _ = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut size) };
    // SAFETY, of the list: it has the room that Windows asked for, and is let go of whether or not the program was started. All that it points to lives until the end of this function.
    let mut room = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
    unsafe { InitializeProcThreadAttributeList(Some(list), 2, None, &mut size) }?;
    let mut info = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
    info.StartupInfo = STARTUPINFOW { cb: size_of::<STARTUPINFOEXW>() as u32, dwFlags: STARTF_USESTDHANDLES, hStdInput: given[1], hStdOutput: given[0], hStdError: given[0], ..Default::default() };
    let program = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut line = wide(&format!("\"{}\" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -Command {}", program.display(), quoted(script)));
    let (program, folder, mut env) = (disk::unmarked(&program), disk::unmarked(&std::env::temp_dir()), environment());
    let mut p = PROCESS_INFORMATION::default();
    let begun = unsafe {
        UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(given.as_ptr().cast()), size_of_val(&given), None, None)
            .and_then(|()| UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST as usize, Some(jobs.as_ptr().cast()), size_of_val(&jobs), None, None))
            .and_then(|()| CreateProcessW(PCWSTR(program.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT, Some(env.as_mut_ptr().cast()), PCWSTR(folder.as_ptr()), &raw const info.StartupInfo, &mut p))
    };
    unsafe { DeleteProcThreadAttributeList(list) };
    begun?;
    drop(owned(p.hThread));
    Ok((owned(p.hProcess), p.dwProcessId, job, read))
}
/// As one word of a command line, the way Windows takes it apart again.
fn quoted(s: &str) -> String {
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in s.chars() { match c { '\\' => { slashes += 1; continue; } '"' => out.push_str(&"\\".repeat(slashes * 2 + 1)), _ => out.push_str(&"\\".repeat(slashes)) } slashes = 0; out.push(c); }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// The variables that a program would get that is started now, and not when we were: something may have been installed since.
fn fresh() -> Vec<(String, String)> {
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token) }.is_err() { return Vec::new(); }
    let token = owned(token);
    let mut block = std::ptr::null_mut();
    if unsafe { CreateEnvironmentBlock(&mut block, Some(handle(&token)), false) }.is_err() || block.is_null() { return Vec::new(); }
    let mut all = Vec::new();
    let mut p = block.cast::<u16>().cast_const();
    // SAFETY: it is Windows' own piece of memory, only read, and let go of once, at the end.
    // One text after the other, each with a zero at its end, and an empty one at the end of all.
    loop {
        let n = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        if n == 0 { break; }
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        if let Some((k, v)) = s.get(1..).and_then(|r| r.find('=')).map(|i| s.split_at(i + 1)) { all.push((k.to_string(), v[1..].to_string())); }
        p = unsafe { p.add(n + 1) };
    }
    let _ = unsafe { DestroyEnvironmentBlock(block) };
    all
}
/// As it is now, and then what only we were given.
fn path(new: &[(String, String)]) -> String {
    let ours = std::env::var("PATH").unwrap_or_default();
    let mut all: Vec<&str> = Vec::new();
    for p in new.iter().find(|(k, _)| k.eq_ignore_ascii_case("PATH")).map_or("", |x| x.1.as_str()).split(';').chain(ours.split(';')) { if !p.is_empty() && !all.iter().any(|a| a.trim_end_matches('\\').eq_ignore_ascii_case(p.trim_end_matches('\\'))) { all.push(p); } }
    all.join(";")
}
/// Ours, and those that have come since, with the path as it is now. What writes for programs is asked for UTF-8.
fn environment() -> Vec<u16> {
    let mut all: std::collections::BTreeMap<String, (String, String)> = std::env::vars_os().filter_map(|(k, v)| Some((k.to_str()?.to_string(), v.to_str()?.to_string()))).map(|(k, v)| (k.to_uppercase(), (k, v))).collect();
    let new = fresh();
    all.insert("PATH".into(), ("Path".into(), path(&new)));
    for (k, v) in new { all.entry(k.to_uppercase()).or_insert((k, v)); }
    // A program of a known name is never one that was put into the folder: cmd would take that first.
    for (k, v) in [("NODEFAULTCURRENTDIRECTORYINEXEPATH", "1"), ("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8"), ("WSL_UTF8", "1"), ("NO_COLOR", "1"), ("DOTNET_CLI_UI_LANGUAGE", "en")] { all.entry(k.into()).or_insert_with(|| (k.into(), v.into())); }
    // What another PowerShell has set for itself does not fit this one.
    all.remove("PSMODULEPATH");
    all.values().flat_map(|(k, v)| format!("{k}={v}\0").encode_utf16().collect::<Vec<_>>()).chain([0]).collect()
}

/// What programs write for themselves and, between it, what PowerShell says: the mark, a letter for what it is, the text and a zero. All of it comes
/// by the same way, so it is in the order in which it was said.
fn read_said(mut from: File, mark: &[u8], give: &SyncSender<Said>) {
    let (mut b, mut kept, mut looked, mut many, mut last) = (vec![0u8; 1 << 16], Vec::<u8>::new(), 0, 0, Instant::now());
    while let Ok(n) = from.read(&mut b) {
        if n == 0 { break; }
        kept.extend_from_slice(b.get(..n).unwrap_or(&[]));
        // Many small pieces: to wake for each of them would cost both sides more than what is in them.
        many = if n < 4096 && last.elapsed() < Duration::from_millis(1) { many + 1 } else { 0 };
        if many > 8 { std::thread::sleep(Duration::from_micros(500)); }
        last = Instant::now();
        let mut at = 0;
        loop {
            let rest = kept.get(at..).unwrap_or(&[]);
            if let Some(said) = rest.strip_prefix(mark) {
                let Some(end) = said.get(looked..).and_then(|s| s.iter().position(|&c| c == 0)).map(|i| i + looked) else { looked = said.len(); break; };
                looked = 0;
                at += mark.len() + end + 1;
                if let Some(s) = said.get(..end).and_then(one) && give.send(s).is_err() { return; }
                continue;
            }
            // Up to the next mark, or to what may become one when the rest of it is here.
            let end = rest.iter().enumerate().find(|(i, c)| **c == 0 && { let r = &rest[*i..]; r.starts_with(mark) || mark.starts_with(r) }).map_or(rest.len(), |x| x.0);
            if end == 0 { break; }
            if give.send(Said::Raw(rest.get(..end).unwrap_or(&[]).to_vec())).is_err() { return; }
            at += end;
        }
        kept.drain(..at);
    }
}
fn one(b: &[u8]) -> Option<Said> {
    let (kind, b) = b.split_first()?;
    let s = || String::from_utf8_lossy(b).into_owned();
    Some(match kind {
        b'r' => Said::Ready,
        b'd' => { let s = s(); let mut p = s.split(' '); Said::Done { code: p.next()?.parse().ok(), is_file: p.next()? == "1", is_strange: p.next()? == "1" } }
        b'o' => Said::Block(s()), b'n' => Said::Start(s()), b'e' => Said::Error(s()), _ => Said::Text(s()),
    })
}
/// Two bytes for each letter: said with a mark, or every second one is a zero.
fn is_two(b: &[u8]) -> bool { b.starts_with(b"\xFF\xFE") || b.len() > 3 && b.iter().skip(1).step_by(2).filter(|&&c| c == 0).count() * 3 > b.len() }
fn two(b: &[u8]) -> String { String::from_utf16_lossy(&b.strip_prefix(b"\xFF\xFE").unwrap_or(b).as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()) }
/// Whatever it was written in.
fn decoded(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)) && !s.contains('\0') { return s.into(); }
    if is_two(b) { return two(b); }
    // Cut in the middle of a letter, or not UTF-8 at all.
    if std::str::from_utf8(b).is_err_and(|e| e.error_len().is_none()) { return String::from_utf8_lossy(b).trim_end_matches('\u{FFFD}').into(); }
    let mut w = vec![0u16; b.len() + 1];
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w)) };
    String::from_utf16_lossy(w.get(..n.max(0) as usize).unwrap_or(&[]))
}
/// Without colours, and of a line that was written over again and again only what stood there last.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    let mut line = 0;
    while let Some(x) = c.next() {
        match x {
            '\u{1B}' => match c.next() {
                Some('[') => for x in c.by_ref() { if ('@'..='~').contains(&x) { break; } },
                Some(']') => { while let Some(x) = c.next() { if x == '\u{7}' { break; } if x == '\u{1B}' { c.next(); break; } } }
                _ => {}
            },
            '\r' => match c.peek() { Some('\n' | '\r') | None => {} _ => out.truncate(line) },
            '\n' => { out.push('\n'); line = out.len(); }
            '\u{8}' => { if out.len() > line { out.pop(); } }
            '\0' | '\u{7}' => {}
            x => out.push(x),
        }
    }
    out
}
/// A table as PowerShell lays it out for a wide screen, without the empty room between its columns.
fn narrow(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let lines: Vec<&str> = s.lines().map(str::trim_end).collect();
    for part in lines.split(|l| l.is_empty()).filter(|p| !p.is_empty()) {
        if !out.is_empty() { out.push('\n'); }
        let rows: Vec<Vec<char>> = part.iter().map(|l| l.chars().collect()).collect();
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        let is_table = rows.iter().any(|r| r.contains(&'-') && r.iter().all(|c| matches!(c, '-' | ' ')));
        let mut keep = vec![true; wide];
        if is_table { let mut run = 0; for (i, k) in keep.iter_mut().enumerate() { if rows.iter().all(|r| r.get(i).is_none_or(|c| *c == ' ')) { run += 1; *k = run <= 2; } else { run = 0; } } }
        for r in &rows { let l: String = r.iter().zip(&keep).filter(|(_, k)| **k).map(|(c, _)| *c).collect(); out.push_str(l.trim_end()); out.push('\n'); }
    }
    out
}

struct Out<'a> { head: String, tail: String, left_out: usize, /** Of what came raw: a line that is not all there. */ half: Vec<u8>, /** Two bytes for each letter. */ is_two: bool, /** Lines laid out by PowerShell, until the last of them is there. */ block: String, each: &'a mut dyn FnMut(&str) }
impl<'a> Out<'a> {
    fn new(each: &'a mut dyn FnMut(&str)) -> Out<'a> { Out { head: String::new(), tail: String::new(), left_out: 0, half: Vec::new(), is_two: false, block: String::new(), each } }
    fn add(&mut self, s: &str) { if !s.is_empty() { (self.each)(s); self.keep(s); } }
    fn keep(&mut self, s: &str) {
        if self.left_out == 0 && self.tail.is_empty() && self.head.len() + s.len() <= HEAD { self.head.push_str(s); return; }
        self.tail.push_str(s);
        if self.tail.len() > TAIL * 2 { let cut = (self.tail.len() - TAIL..self.tail.len()).find(|&i| self.tail.is_char_boundary(i)).unwrap_or(0); self.left_out += cut; self.tail.drain(..cut); }
    }
    fn all(mut self) -> String { self.settle(); self.raw(true); if self.left_out > 0 { self.head.push_str(&format!("\n[… {} letters left out …]\n", self.left_out)); } self.head.push_str(&self.tail); self.head }
    fn take(&mut self, s: Said) { if !matches!(s, Said::Block(_)) { self.settle(); } if !matches!(s, Said::Raw(_)) { self.raw(true); self.is_two = false; } match s { Said::Text(t) | Said::Error(t) => { let mut t = plain(&t); t.push('\n'); self.add(&t); } Said::Start(t) => { let t = plain(&t); self.add(&t); } Said::Block(t) => { let mut t = plain(&t); t.push('\n'); (self.each)(&t); self.block.push_str(&t); if self.block.len() > HEAD { self.settle(); } } Said::Raw(b) => { self.half.extend_from_slice(&b); self.raw(false); } _ => {} } }
    /// Line by line, for only a whole line tells what it is written in and what is left of it in the end.
    fn raw(&mut self, is_end: bool) {
        let b = &self.half;
        self.is_two |= is_two(b);
        let line = if self.is_two { b.as_chunks::<2>().0.iter().rposition(|c| c == b"\n\0").map(|i| i * 2 + 2) } else { b.iter().rposition(|&c| c == b'\n').map(|i| i + 1) };
        let end = if is_end { b.len() } else if line.is_none() && b.len() > 1 << 16 { if self.is_two { b.len() & !1 } else { std::str::from_utf8(b).err().filter(|e| e.error_len().is_none()).map_or(b.len(), |e| e.valid_up_to()) } } else { line.unwrap_or(0) };
        if end == 0 { return; }
        let rest = self.half.split_off(end);
        let b = std::mem::replace(&mut self.half, rest);
        let s = if self.is_two { two(&b) } else { decoded(&b) };
        self.add(&plain(&s));
    }
    fn settle(&mut self) { if !self.block.is_empty() { let b = narrow(&std::mem::take(&mut self.block)); self.keep(&b); } }
}

#[derive(Default)]
struct Pool { idle: Option<Host>, is_making: bool, /** Where it cannot be had it is not waited for again and again. */ not_before: Option<Instant> }
static POOL: Mutex<Pool> = Mutex::new(Pool { idle: None, is_making: false, not_before: None });
fn pool() -> std::sync::MutexGuard<'static, Pool> { POOL.lock().unwrap_or_else(|e| e.into_inner()) }
/// Makes one ready in the background unless there is one, so that the first command does not wait either.
pub fn get_ready() {
    { let mut p = pool(); if p.idle.is_some() || p.is_making || p.not_before.is_some_and(|t| t > Instant::now()) { return; } p.is_making = true; }
    let begun = std::thread::Builder::new().name("files-shell".into()).spawn(|| {
        let from = Instant::now();
        let h = Host::new(&Stop::new());
        let mut p = pool();
        p.is_making = false;
        match h { Ok(h) => p.idle = Some(h), Err(e) => { p.not_before = Some(Instant::now() + pause(from.elapsed() >= START)); wf_base::log::note("files", format!("no warm PowerShell: {e}")); } }
    });
    if begun.is_err() { pool().is_making = false; }
}
/// Until the next try: a computer that was too busy may not be so for long, but one that does not let it be will not change its mind.
fn pause(was_slow: bool) -> Duration { Duration::from_secs(if was_slow { 30 } else { 300 }) }
/// What it wrote last may come a little after its end; but a program that it left behind can keep the way open for ever.
fn rest<T>(said: &Receiver<T>, stop: &Stop, mut take: impl FnMut(T)) {
    let mut last = Instant::now();
    while !stop.is_set() && last.elapsed() < Duration::from_millis(500) { match said.recv_timeout(Duration::from_millis(10)) { Ok(s) => { last = Instant::now(); take(s); } Err(RecvTimeoutError::Disconnected) => return, Err(_) => {} } }
}
/// A program that Windows ended, or that did not get as far as to begin, says nothing about it itself.
fn fell(code: i32) -> Option<String> { ((code as u32) >> 28 == 0xC).then(|| format!("error: PowerShell ended by itself ({:#X}), so this may not have been done", code as u32)) }
/// One that is ready, or will be soon.
fn take(stop: &Stop) -> Option<Host> {
    loop {
        get_ready();
        let mut h = loop { { let mut p = pool(); if let Some(h) = p.idle.take() { break h; } if !p.is_making { return None; } } if !stop.rest(Duration::from_millis(2)) { return None; } };
        let is_new = h.commands == 0;
        if h.is_ready(stop, if is_new { START } else { Duration::from_secs(2) }) { return Some(h); }
        if stop.is_set() { give(h); return None; }
        // One that worked before is cleared away, and the next one tried. One that never did is not.
        if is_new { pool().not_before = Some(Instant::now() + pause(true)); return None; }
    }
}
fn give(h: Host) { if !h.is_over() { let mut p = pool(); if p.idle.is_none() { p.idle = Some(h); } } }

/// A line with an exit of its own is run from a file by the warm one, and where the firm has said that only signed ones may be run, or none, that
/// goes before everything that we could ask for. (about_Execution_Policies, about_Group_Policy_Settings.)
fn may_run_files(get: impl Fn(&str, &str) -> Option<String>) -> bool {
    let of = |root: &str| { let v = |name: &str| get(&format!(r"{root}\Software\Policies\Microsoft\Windows\PowerShell"), name); (v("EnableScripts"), v("ExecutionPolicy")) };
    // What is said for the computer goes before what is said for the person.
    ["HKLM", "HKCU"].iter().map(|r| of(r)).find(|x| x.0.is_some()).is_none_or(|(on, which)| on.as_deref() != Some("0") && !which.is_some_and(|w| w.eq_ignore_ascii_case("AllSigned") || w.eq_ignore_ascii_case("Restricted")))
}
/// Text comes back as UTF-8 whatever the command wrote, all of it in the order in which it came, and goes to `each` as it comes. Nothing of one
/// command is found by the next: no variable, no folder, no error. No window is ever shown that the command did not ask for.
pub fn run(c: &Command, stop: &Stop, each: &mut dyn FnMut(&str)) -> Result<Ran, String> {
    if stop.is_set() { return Err("stopped".into()); }
    let folder = c.folder.map_or_else(paths::home, Path::to_path_buf);
    if !folder.is_dir() { return Err(format!("there is no folder {}", folder.display())); }
    let given = c.input.map(decoded);
    let mut out = Out::new(each);
    let by_itself = c.line.to_ascii_lowercase().contains("exit") && !may_run_files(|key, name| registry::get(key, name).ok().flatten().map(|v| registry::as_text(&v)));
    if by_itself { return cold(c, &folder, stop, out); }
    let Some(mut h) = take(stop) else { return if stop.is_set() { Err("stopped".into()) } else { cold(c, &folder, stop, out) } };
    let path = path(&fresh());
    let mut b = Vec::new();
    for s in [c.line, &folder.to_string_lossy(), &path] { put(&mut b, s); }
    b.push(given.is_some() as u8);
    put(&mut b, given.as_deref().unwrap_or(""));
    // What is long is read while it is written.
    let mut to = h.ask.try_clone().map_err(|e| e.to_string())?;
    let _ = std::thread::Builder::new().name("files-ask".into()).spawn(move || { let _ = to.write_all(&b); });
    h.is_ready = false;
    h.commands += 1;
    let (from, mut last_sign, mut work, mut looked, had) = (Instant::now(), Instant::now(), h.job.work(), Instant::now(), windows());
    let (mut done, mut is_bad, mut late) = (None, false, false);
    loop {
        match h.said.recv_timeout(Duration::from_millis(5)) {
            // A line that says itself with what it ends is right about it.
            Ok(Said::Done { code, is_file, is_strange }) => done = Some((code.filter(|c| *c != 0 || is_file).unwrap_or(is_bad as i32), is_strange)),
            Ok(Said::Ready) => {}
            Ok(s) => { is_bad |= matches!(s, Said::Error(_)); last_sign = Instant::now(); out.take(s); }
            // It ended itself, and that is its answer.
            Err(RecvTimeoutError::Disconnected) => { stop.rest(Duration::from_millis(5)); if done.is_none() && let Some(c) = h.exit_code() { if let Some(s) = fell(c) { out.take(Said::Error(s)); } done = Some((c, true)); break; } }
            Err(RecvTimeoutError::Timeout) => {}
        }
        // A window of PowerShell's own (Out-GridView) would go with it, so it is waited for until it is closed.
        if done.is_some() && with_window(&h.own, false).is_empty() { break; }
        if stop.is_set() { let_be(&h, true); drop(h); get_ready(); return Err("stopped".into()); }
        if done.is_none() && let Some(c) = h.exit_code() { rest(&h.said, stop, |s| out.take(s)); if let Some(s) = fell(c) { out.take(Said::Error(s)); } done = Some((c, true)); break; }
        if looked.elapsed() > Duration::from_millis(500) {
            let (now, time) = (h.job.work(), looked.elapsed().as_millis() as u64);
            if now.wrapping_sub(work) > time / 2 || !with_window(&h.job.processes(), false).is_empty() { last_sign = Instant::now(); }
            (looked, work) = (Instant::now(), now);
        }
        if from.elapsed() > c.most || last_sign.elapsed() > c.quiet { late = true; break; }
    }
    if late { while let Ok(s) = h.said.try_recv() { out.take(s); } let shows = let_be(&h, true); drop(h); get_ready(); return Ok(Ran { out: out.all(), code: -1, late, shows }); }
    let (code, is_strange) = done.unwrap_or((-1, true));
    let stays = let_be(&h, false);
    // A program that the person starts in the meantime has another beginning.
    let shows = stays || windows().iter().any(|&(w, id)| !had.iter().any(|h| h.0 == w) && is_by_windows(w, id));
    if stays || is_strange || h.commands >= COMMANDS { drop(h); } else { give(h); }
    get_ready();
    Ok(Ran { out: out.all(), code, late, shows })
}
fn put(b: &mut Vec<u8>, s: &str) { let mut n = s.len(); while n > 0x7F { b.push(n as u8 | 0x80); n >>= 7; } b.push(n as u8); b.extend_from_slice(s.as_bytes()); }

/// Ends what is still there of a command, but not what the person can see. Tells whether there is such a thing; then this PowerShell goes too, for
/// what is in its job would go with it.
fn let_be(h: &Host, is_over: bool) -> bool {
    let all: Vec<u32> = h.job.processes().into_iter().filter(|p| !h.own.contains(p)).collect();
    if all.is_empty() { return false; }
    let mut shown = with_window(&all, false);
    shown.extend(all.iter().filter(|p| is_in_terminal(**p)));
    let shown = family(&all, &shown);
    // They count as programs with windows too, also where nobody sees one.
    let consoles: Vec<u32> = all.iter().filter_map(|&p| console(p)).collect();
    let (stay, go): (Vec<u32>, Vec<u32>) = all.into_iter().partition(|p| shown.contains(p) || !is_over && !consoles.contains(p) && is_made_for_windows(*p));
    if stay.is_empty() { if is_over { h.job.end(); } else { for p in go { end(p); } } return false; }
    let _ = h.job.ends_with_us(false);
    for p in go.iter().chain(&h.own) { end(*p); }
    // One that was started a moment ago may still be on its way to its window. One that never gets there goes like the rest.
    let waiting: Vec<(u32, OwnedHandle)> = stay.iter().filter(|p| !shown.contains(p)).filter_map(|&p| Some((p, owned(unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, p) }.ok()?)))).collect();
    if !waiting.is_empty() {
        let _ = std::thread::Builder::new().name("files-window".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            // As long as they are held their numbers go to nobody else.
            let all: Vec<u32> = waiting.iter().map(|x| x.0).collect();
            let stay = family(&all, &with_window(&all, true));
            for (p, h) in &waiting { if !stay.contains(p) { let _ = unsafe { TerminateProcess(handle(h), 1) }; } }
        });
    }
    true
}

/// Where the warm one cannot be had (a computer that lets PowerShell do only the simplest things): one that is started for this alone.
fn cold(c: &Command, folder: &Path, stop: &Stop, mut out: Out) -> Result<Ran, String> {
    let given = match c.input { Some(b) => { let p = std::env::temp_dir().join(format!("wf-{}.txt", disk::new_name(32))); std::fs::write(&p, b).map_err(|e| e.to_string())?; Some(p) } None => None };
    let quote = |p: &Path| p.to_string_lossy().replace('\'', "''");
    // A zero first: then it has begun with it.
    let line = format!("Write-Host -NoNewline ([char]0); Set-Location -LiteralPath '{}'; {}{}", quote(folder), given.as_deref().map(|p| format!("Get-Content -LiteralPath '{}' -Raw -Encoding UTF8 | ", quote(p))).unwrap_or_default(), c.line);
    let (process, _, job, mut raw) = begin(&line).map_err(|e| format!("PowerShell did not start: {}", e.message()))?;
    let (give, said) = sync_channel(64);
    let _ = std::thread::Builder::new().name("files-raw".into()).spawn(move || { let mut b = vec![0u8; 1 << 16]; while let Ok(n) = raw.read(&mut b) { if n == 0 || give.send(b[..n].to_vec()).is_err() { break; } } });
    let (from, mut last_sign, mut work) = (Instant::now(), Instant::now(), 0);
    let (mut late, mut has_begun, mut is_silent) = (false, false, true);
    let mut take = |mut b: Vec<u8>| {
        if !has_begun && let Some(i) = b.iter().position(|&c| c == 0) { b.remove(i); has_begun = true; }
        if !b.is_empty() { is_silent = false; out.take(Said::Raw(b)); }
    };
    loop {
        match said.recv_timeout(Duration::from_millis(5)) { Ok(b) => { last_sign = Instant::now(); take(b); continue; } Err(RecvTimeoutError::Disconnected) => { if !stop.rest(Duration::from_millis(1)) { break; } } Err(_) => {} }
        if stop.is_set() { break; }
        if unsafe { WaitForSingleObject(handle(&process), 0) } == WAIT_OBJECT_0 { rest(&said, stop, &mut take); break; }
        let now = job.work();
        if now != work { work = now; last_sign = Instant::now(); }
        if from.elapsed() > c.most || last_sign.elapsed() > c.quiet { late = true; break; }
    }
    let mut code = 0;
    let _ = unsafe { GetExitCodeProcess(handle(&process), &mut code) };
    if let Some(p) = given { let _ = std::fs::remove_file(p); }
    let shows = !with_window(&job.processes(), false).is_empty();
    if shows { let _ = job.ends_with_us(false); } else { job.end(); }
    if stop.is_set() { return Err("stopped".into()); }
    // Not a word, not even ours.
    if !has_begun && is_silent { return Err(if late { "PowerShell did not get going, so nothing was run".into() } else { format!("PowerShell ended before it began ({code:#X}), so nothing was run") }); }
    if !late && let Some(s) = fell(code as i32) { out.take(Said::Error(s)); }
    Ok(Ran { out: out.all(), code: if late { -1 } else { code as i32 }, late, shows })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::Folder;
    /// There is only one that is warm, and what is measured here must not wait for the others.
    static TURN: Mutex<()> = Mutex::new(());
    fn turn() -> std::sync::MutexGuard<'static, ()> { crate::tests::apart(); TURN.lock().unwrap_or_else(|e| e.into_inner()) }
    pub(crate) fn alone<T>(f: impl FnOnce() -> T) -> T { let _t = turn(); f() }
    pub(crate) fn end_it(id: u32) { end(id); }
    pub(crate) fn titled() -> Vec<(isize, u32)> { windows() }
    pub(crate) fn has_window(id: u32) -> bool { !with_window(&[id], false).is_empty() }
    pub(crate) fn make_sparse(f: &File) { let mut n = 0; unsafe { windows::Win32::System::IO::DeviceIoControl(handle(f), windows::Win32::System::Ioctl::FSCTL_SET_SPARSE, None, 0, None, 0, Some(&mut n), None) }.unwrap(); }
    /// Every window that can be seen, with its kind and its program.
    pub(crate) fn all_windows() -> Vec<(isize, String, String)> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL { if unsafe { IsWindowVisible(w) }.as_bool() { unsafe { &mut *(l.0 as *mut Vec<HWND>) }.push(w); } BOOL(1) }
        let mut all: Vec<HWND> = Vec::new();
        let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut all) as isize)) };
        all.into_iter().map(|w| { let (mut b, mut id) = ([0u16; 64], 0); let n = unsafe { GetClassNameW(w, &mut b) }; unsafe { GetWindowThreadProcessId(w, Some(&mut id)) }; (w.0 as isize, String::from_utf16_lossy(&b[..n.max(0) as usize]), disk::program(id).map(|p| p.display().to_string()).unwrap_or_default()) }).collect()
    }
    fn long<'a>(line: &'a str) -> Command<'a> { Command { line, folder: None, quiet: Duration::from_secs(60), most: Duration::from_secs(120), input: None } }
    fn does(line: &str) -> Ran { run(&long(line), &Stop::new(), &mut |_| {}).unwrap() }
    fn says(line: &str) -> String { does(line).out.trim().replace("\r\n", "\n") }
    pub(crate) fn is_there(id: u32) -> bool { unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.is_ok_and(|h| !is_over(&owned(h))) }

    #[test]
    fn what_it_says_and_with_which_number() {
        let _t = turn();
        for (line, out, code) in [
            ("'a'; 1; $null; ''; 'b'", "a\n1\n\nb", 0), ("cmd /c 'echo hi& exit 7'", "hi", 7), ("cmd /c 'exit 7'; 'x'", "x", 7), ("cmd /c 'exit 7'; cmd /c 'exit 0'", "", 0),
            ("exit 5", "", 5), ("'one'; if ($true) { exit 6 }; 'two'", "one", 6), ("cmd /c 'exit 3'; exit 0", "", 0), ("cmd /c 'exit 3'; exit $LASTEXITCODE", "", 3), ("function f { exit 9 }; f", "", 9),
            ("throw 'no way'", "error: no way", 1), ("Write-Error 'e'; 'on'", "error: e\non", 1), ("Get-Item C:/wf-nope -ErrorAction SilentlyContinue; 'on'", "on", 0), ("try { throw 'x' } catch { 'caught' }", "caught", 0),
            ("[Environment]::Exit(12)", "", 12), ("'back again'", "back again", 0),
            // Everything in its order, whoever says it.
            ("'a'; cmd /c 'echo b& echo c 1>&2'; Write-Host d; [Console]::Out.WriteLine('e'); Write-Warning f; cmd /c 'echo g'", "a\nb\nc \nd\ne\nwarning: f\ng", 0),
            ("Write-Host -NoNewline a; Write-Host b; $x = & { Write-Host in; 5 }; \"x=$x\"; 'z' | Out-Host; Out-Host -InputObject y", "ab\nin\nx=5\nz\ny", 0),
            // What a program says as an error is no error of the script, as in a console.
            ("$ErrorActionPreference = 'Stop'; cmd /c 'echo w 1>&2'; $x = cmd /c 'echo q 1>&2& echo in'; \"x=$x\"; Get-Item C:/wf-nope; 'never'", "w \nq \nx=in\nerror: Cannot find path 'C:\\wf-nope' because it does not exist.", 1),
            ("'line 1'\nGet-Item C:/wf-nope", "line 1\nerror: Cannot find path 'C:\\wf-nope' because it does not exist. (line 2: Get-Item C:/wf-nope)", 1),
            // Nobody is there to answer.
            ("cmd /c 'set /p x=? & echo no answer'", "? no answer", 0), ("Clear-Host; 'on'", "on", 0),
            ("[pscustomobject]@{A=1;B='x'}, [pscustomobject]@{A=22;B='y'}", "A B\n- -\n1 x\n22 y", 0),
        ] {
            let r = does(line);
            let got: Vec<&str> = r.out.trim_end().lines().map(str::trim_end).collect();
            let want: Vec<&str> = out.lines().map(str::trim_end).collect();
            // The table is laid out with one room before the numbers; only its lines matter here.
            let (got, want): (Vec<String>, Vec<String>) = if line.contains("pscustom") { let f = |v: &[&str]| v.iter().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect(); (f(&got), f(&want)) } else { (got.iter().map(|s| s.to_string()).collect(), want.iter().map(|s| s.to_string()).collect()) };
            assert_eq!((got, r.code, r.late, r.shows), (want, code, false, false), "{line}");
        }
        assert!(says("Read-Host x").starts_with("error: "));
        assert!(says("if (1 {").starts_with("error: "));
    }
    #[test]
    fn every_way_to_write_letters() {
        let _t = turn();
        let d = Folder::new("letters");
        let text = "åäö ÅÄÖ é ß ñ";
        let all = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let mut oem = vec![0u8; 64];
        let n = unsafe { windows::Win32::Globalization::WideCharToMultiByte(CP_OEMCP, 0, &all(text), Some(&mut oem), None, None) };
        oem.truncate(n as usize);
        let utf16: Vec<u8> = all(text).iter().flat_map(|c| c.to_le_bytes()).collect();
        for (name, bytes) in [("utf8", text.as_bytes().to_vec()), ("utf8-mark", [b"\xEF\xBB\xBF", text.as_bytes()].concat()), ("utf16-mark", [&b"\xFF\xFE"[..], &utf16].concat()), ("utf16", utf16.clone()), ("oem", oem)] {
            std::fs::write(d.path(name), &bytes).unwrap();
            // As a program that writes its bytes as they are.
            assert_eq!(says(&format!("cmd /c type '{}'", d.path(name).display())), text, "{name}");
        }
        assert_eq!(says("'åäö € 日本 😀'; cmd /c 'echo åäö € 日本'; $x = cmd /c 'echo åäö €'; $x; [Console]::Out.WriteLine('åäö €'); 'åäö €' | cmd /c more"), "åäö € 日本 😀\nåäö € 日本\nåäö €\nåäö €\nåäö €");
        // It comes in pieces, cut anywhere, and lines that are written over again.
        let (mut said, mut all) = (Vec::new(), Vec::new());
        for (name, bytes, cut) in [("utf16", [&b"\xFF\xFE"[..], &utf16, b"\r\0\n\0", &utf16].concat(), 3), ("utf8", format!("{text}\r\n10%\r20%\r{text}\n").into_bytes(), 5), ("no line", "€".repeat(100_000).into_bytes(), 1000)] {
            let mut each = |s: &str| said.push(s.to_string());
            let mut o = Out::new(&mut each);
            for b in bytes.chunks(cut) { o.take(Said::Raw(b.to_vec())); }
            all.push((name, o.all()));
        }
        assert_eq!(all, [("utf16", format!("{text}\n{text}")), ("utf8", format!("{text}\n{text}\n")), ("no line", "€".repeat(100_000))]);
        assert_eq!(said.concat(), all.iter().map(|a| a.1.as_str()).collect::<String>());
        assert_eq!(says("[char]27 + '[31mred' + [char]27 + '[0m'; \"50%`r100%\""), "red\n100%");
    }
    #[test]
    fn nothing_leaks_into_the_next() {
        let _t = turn();
        let d = Folder::new("leaks");
        does("$x = 5; $global:g = 6; Set-Location C:\\Windows; $env:WF_LEAK = 'yes'; $env:Path = 'C:\\'; [Environment]::CurrentDirectory = 'C:\\Windows'; function leak { 1 }; Set-Alias wfzz Get-Item; $ErrorActionPreference = 'Stop'; $OFS = '-'; [Console]::OutputEncoding = [Text.Encoding]::GetEncoding(850); Set-StrictMode -Version 2; Remove-Item Env:USERNAME; Get-Item C:/wf-nope");
        assert_eq!(says("\"$x|$g|$env:WF_LEAK|$(Test-Path Function:leak)|$(Test-Path Alias:wfzz)|$ErrorActionPreference|$($error.Count)|$LASTEXITCODE|$(1,2)|$([Console]::OutputEncoding.CodePage)|$($env:USERNAME.Length -gt 0)|$($env:Path.Length -gt 20)\"; (Get-Location).Path -eq $HOME; [Environment]::CurrentDirectory -eq $HOME"), "|||False|False|Continue|0||1 2|65001|True|True\nTrue\nTrue");
        // Something it has added to PowerShell for good goes with that PowerShell.
        let id = says("$PID");
        does("Add-Type 'public class WfLeak { public static int One() { return 1; } }'; [WfLeak]::One()");
        assert_ne!(id, says("$PID"));
        assert_eq!(says("[bool]('WfLeak' -as [type])"), "False");
        // Its folder, with every letter that a name may have; a place that is none is told of.
        std::fs::create_dir_all(d.path("it's [a] $b")).unwrap();
        let p = d.path("it's [a] $b");
        let r = run(&Command { folder: Some(&p), ..long("(Get-Location).ProviderPath; cmd /c cd; 'x' > made.txt") }, &Stop::new(), &mut |_| {}).unwrap();
        assert_eq!(r.out.lines().map(Path::new).collect::<Vec<_>>(), [p.as_path(); 2]);
        assert!(p.join("made.txt").is_file());
        // And it has left it when it says that it is done.
        for i in 0..20 { let p = d.path(&format!("folder {i}")); std::fs::create_dir(&p).unwrap(); run(&Command { folder: Some(&p), ..long("'x'") }, &Stop::new(), &mut |_| {}).unwrap(); std::fs::remove_dir(&p).unwrap(); }
        assert!(run(&Command { folder: Some(&d.path("none")), ..long("1") }, &Stop::new(), &mut |_| {}).unwrap_err().contains("no folder"));
    }
    #[test]
    fn what_is_given_and_what_comes_while_it_runs() {
        let _t = turn();
        let given = "första\nandra 日本\n".repeat(20_000);
        for line in ["findstr /c:andra", "$input | findstr /c:andra", "findstr /c:andra; exit $LASTEXITCODE"] {
            let r = run(&Command { input: Some(given.as_bytes()), ..long(line) }, &Stop::new(), &mut |_| {}).unwrap();
            assert_eq!((r.out.lines().count(), r.out.lines().next(), r.code), (20_000, Some("andra 日本"), 0), "{line}");
        }
        let mut came = Vec::new();
        let from = Instant::now();
        let r = run(&long("'one'; Start-Sleep -Milliseconds 700; 'two'; cmd /c 'echo three'; Start-Sleep -Milliseconds 700"), &Stop::new(), &mut |s| came.push((s.trim().to_string(), from.elapsed()))).unwrap();
        assert_eq!((r.out.as_str(), came.iter().map(|c| c.0.as_str()).collect::<Vec<_>>()), ("one\ntwo\nthree\n", vec!["one", "two", "three"]));
        let all = from.elapsed();
        assert!(came[1].1 - came[0].1 > Duration::from_millis(600) && all - came[2].1 > Duration::from_millis(600), "{came:?} {all:?}");
        // Much more than anybody reads: the beginning and the end are there.
        let r = does("$l = 'x' * 1000; [Console]::Out.WriteLine('first'); 1..12000 | % { [Console]::Out.WriteLine($l) }; 'last'");
        assert!(r.out.starts_with("first\n") && r.out.ends_with("last\n") && r.out.contains("letters left out") && r.out.len() < HEAD + 2 * TAIL + 100, "{}", r.out.len());
    }
    #[test]
    fn a_stop_is_heard_and_everything_ends_with_it() {
        let _t = turn();
        does("1");
        for line in ["Start-Sleep 60", "ping -n 60 127.0.0.1", "while ($true) { }", "cmd /c \"for /l %i in (1,0,2) do @echo %i\"", "'x'; exit (Start-Sleep 60)"] {
            let (stop, other) = (Stop::new(), Stop::new());
            let (s, o) = (stop.clone(), other.clone());
            let t = std::thread::spawn(move || { o.rest(Duration::from_secs(30)); wf_base::stop::rest(Duration::from_millis(300)); s.set(); Instant::now() });
            let mut ids = Vec::new();
            let line = format!("$PID; {line}");
            let e = run(&long(&line), &stop, &mut |s| if ids.is_empty() { ids.extend(s.trim().parse::<u32>()); other.set(); }).unwrap_err();
            let took = t.join().unwrap().elapsed();
            println!("stopped after {took:?}: {line}");
            assert_eq!(e, "stopped");
            // On a computer that is very busy a turn may be long in coming.
            assert!(took < Duration::from_millis(60), "{took:?} {line}");
            assert!(Stop::new().until(Duration::from_secs(3), || (!is_there(ids[0])).then_some(())).is_some(), "{line}");
        }
        // What it left running goes when it is done, and nobody waits for it.
        let r = does("$p = Start-Process ping -ArgumentList '-n 100 127.0.0.1' -WindowStyle Hidden -PassThru; $p.Id; cmd /c 'start /b ping -n 100 127.0.0.1 >nul'; 'on'");
        let id: u32 = r.out.lines().next().unwrap().trim().parse().unwrap();
        // On GitHub's computers windows of others come and go meanwhile, and one of those may be taken for its own.
        if r.shows && std::env::var_os("CI").is_some() { println!("a window came up beside it: not looked at"); return; }
        assert!(r.out.contains("on") && !r.shows, "{r:?}");
        assert!(Stop::new().until(Duration::from_secs(3), || (!is_there(id)).then_some(())).is_some());
        assert_eq!(says("'still here'"), "still here");
    }
    #[test]
    fn time_is_over() {
        let _t = turn();
        does("1");
        let t = Instant::now();
        let r = run(&Command { quiet: Duration::from_millis(1500), ..long("'begun'; Start-Sleep 60") }, &Stop::new(), &mut |_| {}).unwrap();
        assert!(r.late && r.out == "begun\n" && t.elapsed() < Duration::from_secs(8), "{r:?} {:?}", t.elapsed());
        // It works, or speaks: that is a sign of life, however long it takes; but not for ever.
        for line in ["$t = Get-Date; while (((Get-Date) - $t).TotalSeconds -lt 4) { }; 'done'", "1..8 | % { Start-Sleep -Milliseconds 500; '.' }; 'done'"] {
            let r = run(&Command { quiet: Duration::from_millis(2500), ..long(line) }, &Stop::new(), &mut |_| {}).unwrap();
            assert!(!r.late && r.out.ends_with("done\n"), "{r:?}");
        }
        let r = run(&Command { most: Duration::from_secs(2), ..long("while ($true) { }") }, &Stop::new(), &mut |_| {}).unwrap();
        assert!(r.late && r.code != 0);
    }
    #[test]
    fn without_a_warm_one() {
        let _t = turn();
        let d = Folder::new("cold");
        let go = |line: &str, input: Option<&[u8]>| cold(&Command { input, ..long(line) }, &d.0, &Stop::new(), Out::new(&mut |_| {})).unwrap();
        let r = go("'åäö €'; cmd /c 'echo åäö'; cmd /c cd; exit 5", None);
        assert_eq!((r.code, r.out.lines().last().map(PathBuf::from)), (5, Some(d.0.clone())), "{r:?}");
        assert!(r.out.contains("åäö"), "{r:?}");
        assert_eq!(go("findstr b", Some(b"a\nb\n")).out.trim(), "b");
    }
    #[test]
    fn where_only_signed_ones_may_be_run() {
        let may = |all: &[(&str, &str, &str)]| may_run_files(|key, name| all.iter().find(|(r, n, _)| key.starts_with(r) && name == *n).map(|x| x.2.to_string()));
        assert!(may(&[]) && may(&[("HKLM", "EnableScripts", "1"), ("HKLM", "ExecutionPolicy", "RemoteSigned"), ("HKCU", "EnableScripts", "0")]));
        assert!(!may(&[("HKLM", "EnableScripts", "0")]) && !may(&[("HKCU", "EnableScripts", "1"), ("HKCU", "ExecutionPolicy", "AllSigned")]));
        assert_eq!(crate::registry::get(r"HKCU\Software\Policies\Microsoft\Windows\PowerShell\wf-nope", "EnableScripts"), Ok(None));
    }
    /// cargo test --release -p wf-files how_long -- --ignored --nocapture
    #[test]
    #[ignore = "only for looking where the time goes"]
    fn how_long() {
        let _t = turn();
        let t = |name: &str, f: &mut dyn FnMut()| { let mut all: Vec<f64> = (0..21).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).collect(); all.sort_by(f64::total_cmp); println!("{name}: middle {:.3} ms, slowest {:.3}", all[10], all[20]); };
        t("the variables of now", &mut || { fresh(); });
        t("the windows there are", &mut || { windows(); });
        let mut h = Host::new(&Stop::new()).unwrap();
        assert!(h.is_ready(&Stop::new(), START));
        t("what is in the job", &mut || { h.job.processes(); });
        t("how much it worked", &mut || { h.job.work(); });
        t("what it leaves", &mut || { let_be(&h, false); });
        // From inside: what each part of the answer takes.
        let line = "'x'";
        for _ in 0..12 {
            wf_base::stop::rest(Duration::from_millis(400));
            let mut b = Vec::new();
            for s in [line, "C:\\", &path(&fresh())] { put(&mut b, s); }
            b.push(0); put(&mut b, "");
            let from = Instant::now();
            (&h.ask).write_all(&b).unwrap();
            let mut all = String::new();
            loop { let s = h.said.recv().unwrap(); let ms = from.elapsed().as_secs_f64() * 1000.0; match s { Said::Text(t) => all += &format!("{t} {ms:.1}, "), Said::Done { .. } => all += &format!("done {ms:.1}, "), Said::Ready => { println!("{all}ready {ms:.1}"); break; } _ => {} } }
        }
    }
    #[test]
    fn taken_apart_and_put_together() {
        assert_eq!(quoted(r#"a "b" \"c\"#), r#""a \"b\" \\\"c\\""#);
        assert_eq!(plain("a\u{1b}[31mb\u{1b}[0m\u{1b}]0;title\u{7}c\r\n10%\r20%\nabc\u{8}d"), "abc\n20%\nabd");
        assert_eq!(narrow("\nName          Length\n----          ------\na.exe         1\nåäö.exe       22\n\n"), "Name     Length\n----     ------\na.exe    1\nåäö.exe  22\n");
        assert_eq!(narrow("one   two\n"), "one   two\n");
        // A mark that comes in pieces, and a zero that is none.
        let (r, w) = std::io::pipe().unwrap();
        let (give, take) = sync_channel(100);
        let t = std::thread::spawn(move || read_said(File::from(OwnedHandle::from(r)), b"\0mark", &give));
        let mut w = w;
        for p in [&b"raw\0ma"[..], b"rktHello", b" you\0more\0m", b"x\0markd5 1 0\0\0markd 0 1\0\0markr\0"] { w.write_all(p).unwrap(); std::thread::sleep(Duration::from_millis(30)); }
        drop(w);
        t.join().unwrap();
        let mut all = String::new();
        for s in take { all += &match s { Said::Raw(b) => format!("[{}]", String::from_utf8(b).unwrap().replace('\0', "0")), Said::Text(t) => format!("T{t}"), Said::Done { code, is_file, is_strange } => format!("D{code:?}{is_file}{is_strange}"), Said::Ready => "R".into(), _ => "?".into() }; }
        assert_eq!(all, "[raw]THello you[more][0mx]DSome(5)truefalseDNonefalsetrueR");
    }
}
