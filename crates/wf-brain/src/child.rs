//! Another program as it is spoken to: started without a window, with nothing of ours open in it, and in a job of its own, so that all it
//! starts ends with it, also when we ourselves are ended.
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SW_SHOWMINNOACTIVE};
use windows::core::{BOOL, PCWSTR, PWSTR};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle` for longer than the call takes, and what Windows writes into is ours and told with its size.
// The number of a process that is gone, or a handle that is none, gives an error and nothing worse.

pub struct Child { process: OwnedHandle, job: OwnedHandle, pub input: Option<File>, pub output: Option<File>, pub errors: Option<File> }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size { Small, Full }
pub struct How<'a> {
    pub program: &'a Path, pub args: &'a [String], pub folder: &'a Path,
    /// What it is told beside our own surroundings. None takes one away.
    pub env: &'a [(String, Option<String>)],
    /// Those of ours it must not see.
    pub without: &'a dyn Fn(&str) -> bool,
    /// With a window of its own, where somebody signs in. Then nothing is read from it. Small: it waits in the taskbar, and nobody has to see it.
    pub shown: Option<Size>,
}

fn raw(h: &OwnedHandle) -> HANDLE { HANDLE(h.as_raw_handle()) }
// SAFETY: called with what Windows has just made for us and with nothing else, so nobody but us closes it.
fn own(h: HANDLE) -> OwnedHandle { unsafe { OwnedHandle::from_raw_handle(h.0) } }
fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain([0]).collect() }

/// Both ends of a pipe: ours, and the one the other program is given.
fn pipe(theirs_reads: bool) -> windows::core::Result<(OwnedHandle, OwnedHandle)> {
    let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
    unsafe { CreatePipe(&mut r, &mut w, None, 256 << 10) }?;
    let (r, w) = (own(r), own(w));
    let (ours, theirs) = if theirs_reads { (w, r) } else { (r, w) };
    unsafe { SetHandleInformation(raw(&theirs), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    Ok((ours, theirs))
}

/// One argument as the C runtime of the other side reads it back.
fn quote(line: &mut Vec<u16>, arg: &[u16]) {
    if !line.is_empty() { line.push(b' ' as u16); }
    if !arg.is_empty() && !arg.iter().any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'\n' as u16 || c == b'"' as u16) { line.extend(arg); return; }
    line.push(b'"' as u16);
    let mut slashes = 0;
    for &c in arg {
        if c == b'\\' as u16 { slashes += 1; } else {
            if c == b'"' as u16 { line.extend(std::iter::repeat_n(b'\\' as u16, slashes + 1)); }
            slashes = 0;
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(b'\\' as u16, slashes));
    line.push(b'"' as u16);
}

fn surroundings(how: &How) -> Vec<u16> {
    let mut all: Vec<(String, String)> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).filter(|(k, _)| !(how.without)(&k.to_uppercase())).collect();
    for (k, v) in how.env {
        all.retain(|(have, _)| !have.eq_ignore_ascii_case(k));
        if let Some(v) = v { all.push((k.clone(), v.clone())); }
    }
    all.sort_by_key(|(k, _)| k.to_uppercase());
    let mut block: Vec<u16> = all.iter().flat_map(|(k, v)| format!("{k}={v}").encode_utf16().chain([0]).collect::<Vec<_>>()).collect();
    block.push(0);
    block
}

impl Child {
    pub fn start(how: &How) -> windows::core::Result<Child> {
        let job = own(unsafe { CreateJobObjectW(None, PCWSTR::null()) }?);
        keep_until_we_end(raw(&job), true)?;
        let mut line = Vec::new();
        quote(&mut line, &how.program.as_os_str().encode_wide().collect::<Vec<_>>());
        for a in how.args { quote(&mut line, &a.encode_utf16().filter(|&c| c != 0).collect::<Vec<_>>()); }
        line.push(0);
        let (program, folder, env) = (wide(how.program.as_os_str()), wide(how.folder.as_os_str()), surroundings(how));
        let ends = if how.shown.is_some() { None } else { Some((pipe(true)?, pipe(false)?, pipe(false)?)) };
        // Only these three are given on. Another program that is started at the same moment by another thread does not get them.
        let given: Vec<HANDLE> = ends.iter().flat_map(|(i, o, e)| [raw(&i.1), raw(&o.1), raw(&e.1)]).collect();
        let jobs = [raw(&job)];
        let mut room = 0usize;
        let _ = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut room) };
        let mut list = vec![0usize; room.div_ceil(size_of::<usize>()).max(1)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
        let mut its = PROCESS_INFORMATION::default();
        // SAFETY: the list has the room that Windows asked for, and is let go of whether or not the program was started. It and what it points to (`jobs`, `given`) live until the
        // end of this function; so do the texts, which all end with a zero. Of the two handles that come back each is closed once.
        unsafe {
            InitializeProcThreadAttributeList(Some(list), 2, None, &mut room)?;
            let mut made = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST as usize, Some(jobs.as_ptr().cast()), size_of_val(&jobs), None, None);
            if made.is_ok() && !given.is_empty() { made = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(given.as_ptr().cast()), size_of_val(&given[..]), None, None); }
            if made.is_ok() {
                let mut start = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
                start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                if let [i, o, e] = given[..] { start.StartupInfo.dwFlags = STARTF_USESTDHANDLES; (start.StartupInfo.hStdInput, start.StartupInfo.hStdOutput, start.StartupInfo.hStdError) = (i, o, e); }
                if how.shown == Some(Size::Small) { start.StartupInfo.dwFlags |= STARTF_USESHOWWINDOW; start.StartupInfo.wShowWindow = SW_SHOWMINNOACTIVE.0 as u16; }
                let kind = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | if how.shown.is_some() { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW };
                made = CreateProcessW(PCWSTR(program.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, !given.is_empty(), kind, Some(env.as_ptr().cast()), PCWSTR(folder.as_ptr()), &start.StartupInfo, &mut its);
            }
            DeleteProcThreadAttributeList(list);
            made?;
            let _ = CloseHandle(its.hThread);
        }
        let (mut input, mut output, mut errors) = (None, None, None);
        if let Some((i, o, e)) = ends { (input, output, errors) = (Some(File::from(i.0)), Some(File::from(o.0)), Some(File::from(e.0))); }
        Ok(Child { process: own(its.hProcess), job, input, output, errors })
    }

    pub fn process(&self) -> HANDLE { raw(&self.process) }
    /// What it ended with, or None while it goes on.
    pub fn code(&self, wait: Duration) -> Option<u32> {
        if unsafe { WaitForSingleObject(self.process(), wait.as_millis() as u32) } != WAIT_OBJECT_0 { return None; }
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.process(), &mut code) }.ok()?;
        Some(code)
    }
    fn members(&self) -> Vec<u32> {
        // The two counts, and then the numbers: as many as there is room for.
        let mut b = vec![0usize; 1 + 512];
        if unsafe { QueryInformationJobObject(Some(raw(&self.job)), JobObjectBasicProcessIdList, b.as_mut_ptr().cast(), size_of_val(&b[..]) as u32, None) }.is_err() { return Vec::new(); }
        let n = (b[0] >> 32).min(512);
        b[1..].iter().take(n).map(|&p| p as u32).collect()
    }

    /// Ends it and all it has started. What has a window by then was opened for the person (a page, a document), and stays with them. Itself it
    /// never stays: the window that shows its words is Windows' own, and is called its.
    pub fn end(&self) {
        let me = unsafe { GetProcessId(self.process()) };
        let shown: Vec<u32> = with_windows().into_iter().filter(|p| *p != me).collect();
        let its = self.members();
        if !its.iter().any(|p| shown.contains(p)) { let _ = unsafe { TerminateJobObject(raw(&self.job), 1) }; return; }
        let _ = keep_until_we_end(raw(&self.job), false);
        // Twice: one may have been started while the others ended.
        for _ in 0..2 {
            for p in self.members().into_iter().filter(|p| !shown.contains(p)) {
                let Ok(h) = (unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, p) }) else { continue };
                // The number may be another's by now.
                let (h, mut is_its) = (own(h), BOOL::default());
                if unsafe { IsProcessInJob(raw(&h), Some(raw(&self.job)), &mut is_its) }.is_ok() && is_its.as_bool() { let _ = unsafe { TerminateProcess(raw(&h), 1) }; }
            }
        }
    }
}

fn keep_until_we_end(job: HANDLE, all_end: bool) -> windows::core::Result<()> {
    let mut its = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    if all_end { its.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE; }
    unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&its).cast(), size_of_val(&its) as u32) }
}

/// The processes that have a window somebody can see. Windows answers this itself; no program is asked.
fn with_windows() -> Vec<u32> {
    // SAFETY: EnumWindows hands on what it was given, the list below, and nobody else touches that before the call is over.
    unsafe extern "system" fn each(w: HWND, all: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(w) }.as_bool() {
            let mut p = 0;
            unsafe { GetWindowThreadProcessId(w, Some(&mut p)); (*(all.0 as *mut Vec<u32>)).push(p); }
        }
        true.into()
    }
    let mut all: Vec<u32> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(std::ptr::from_mut(&mut all) as isize)) };
    all
}

/// Longer than any true line, a picture in it included. What is longer is passed over and not kept.
pub const LONGEST: usize = 32 << 20;

/// Gives each line as it comes, until the other side ends or breaks off. None stands for one that was too long.
pub fn lines(mut from: impl Read, longest: usize, each: &mut dyn FnMut(Option<&[u8]>)) {
    let (mut have, mut chunk, mut passing) = (Vec::new(), vec![0u8; 64 << 10], false);
    loop {
        let n = match from.read(&mut chunk) { Ok(0) => break, Ok(n) => n.min(chunk.len()), Err(e) if e.kind() == io::ErrorKind::Interrupted => continue, Err(_) => break };
        let mut rest = &chunk[..n];
        while let Some(i) = rest.iter().position(|&b| b == b'\n') {
            let line = &rest[..i];
            rest = &rest[i + 1..];
            if std::mem::take(&mut passing) || have.len() + line.len() > longest { have = Vec::new(); each(None); } else if have.is_empty() { each(Some(line)); } else {
                have.extend_from_slice(line);
                each(Some(&have));
                if have.capacity() > 1 << 20 { have = Vec::new(); } else { have.clear(); }
            }
        }
        if passing { continue; }
        if have.len() + rest.len() > longest { have = Vec::new(); passing = true; } else { have.extend_from_slice(rest); }
    }
    if passing { each(None); } else if !have.is_empty() { each(Some(&have)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(args: &[&str]) -> String { let mut l = Vec::new(); for a in args { quote(&mut l, &a.encode_utf16().collect::<Vec<_>>()); } String::from_utf16(&l).unwrap() }
    #[test]
    fn arguments_come_through_as_they_are() {
        assert_eq!(line(&["a", "b c", "", r#"d"e"#, r"f\", r"g h\", r#"\""#]), r#"a "b c" "" "d\"e" f\ "g h\\" "\\\"""#);
    }
    /// A script is started too, from a folder with a space in its name, and hears what it is told.
    #[test]
    fn a_script_in_a_folder_with_a_space() {
        let d = std::env::temp_dir().join(format!("wf child {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("it.cmd"), "@echo {%1 %2 %WF_CHILD%}\r\n@set /p x=\r\n@echo %x%\r\n@exit 7").unwrap();
        let mut c = Child::start(&How { program: &d.join("it.cmd"), args: &["agent".into(), "stdio".into()], folder: &d, env: &[("WF_CHILD".into(), Some("a b".into()))], without: &|_| false, shown: None }).unwrap();
        io::Write::write_all(&mut c.input.take().unwrap(), b"said\r\n").unwrap();
        let mut all = String::new();
        c.output.take().unwrap().read_to_string(&mut all).unwrap();
        assert_eq!((all.lines().collect::<Vec<_>>(), c.code(Duration::from_secs(5))), (vec!["{agent stdio a b}", "said"], Some(7)));
        let _ = std::fs::remove_dir_all(d);
    }
    /// Shows windows: only where that is meant.
    #[test]
    fn a_window_for_its_words_does_not_keep_it_and_a_window_of_the_persons_stays() {
        if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none_or(|v| v != "1") { return; }
        let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        // It starts something with a window, and stays.
        let c = Child::start(&How { program: &windows.join("cmd.exe"), args: &["/c".into(), "start winver & timeout 60".into()], folder: &std::env::temp_dir(), env: &[], without: &|_| false, shown: Some(Size::Full) }).unwrap();
        let own = unsafe { GetProcessId(c.process()) };
        let from = std::time::Instant::now();
        let theirs = loop {
            let shown = with_windows();
            let its: Vec<u32> = c.members().into_iter().filter(|p| *p != own && shown.contains(p)).collect();
            if !its.is_empty() { break its; }
            assert!(from.elapsed() < Duration::from_secs(20), "nothing was shown: {:?}", c.members());
            std::thread::sleep(Duration::from_millis(100));
        };
        std::thread::sleep(Duration::from_secs(1));
        c.end();
        assert!(c.code(Duration::from_secs(5)).is_some(), "it is still there");
        std::thread::sleep(Duration::from_millis(500));
        let left = c.members();
        assert_eq!(left, theirs);
        for p in left { let h = own_process(p); let _ = unsafe { TerminateProcess(raw(&h), 0) }; }
    }
    fn own_process(p: u32) -> OwnedHandle { own(unsafe { OpenProcess(PROCESS_TERMINATE, false, p) }.unwrap()) }
    #[test]
    fn lines_in_any_pieces_and_too_long_ones() {
        struct Bits<'a>(&'a [u8], usize);
        impl Read for Bits<'_> { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { let n = self.1.min(self.0.len()).min(b.len()); b[..n].copy_from_slice(&self.0[..n]); self.0 = &self.0[n..]; Ok(n) } }
        for size in [1, 3, 7, 1000] {
            let mut got = Vec::new();
            lines(Bits(b"one\n\ntwo\r\n0123456789012345\nthree\nno end", size), 12, &mut |l| got.push(l.map(|l| String::from_utf8_lossy(l).into_owned())));
            assert_eq!(got, ["one", "", "two\r"].map(|s| Some(s.to_string())).into_iter().chain([None, Some("three".into()), Some("no end".into())]).collect::<Vec<_>>(), "{size}");
        }
    }
}
