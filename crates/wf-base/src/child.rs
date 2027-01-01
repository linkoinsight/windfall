//! Another program as it is spoken to: started without a window, with nothing of ours open in it, and in a job of its own, so that all it
//! starts ends with it, also when we ourselves are ended.
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, PCWSTR, PWSTR};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle` for longer than the call takes, and what Windows writes into is ours and told with its size.
// The number of a process that is gone, or a handle that is none, gives an error and nothing worse.

pub struct Child { process: OwnedHandle, job: OwnedHandle, pub input: Option<File>, pub output: Option<File>, pub errors: Option<File> }

pub struct How<'a> {
    pub program: &'a Path, pub args: &'a [String], pub folder: &'a Path,
    /// What it is told beside our own surroundings. None takes one away.
    pub env: &'a [(String, Option<String>)],
    /// Those of ours it must not see.
    pub without: &'a dyn Fn(&str) -> bool,
    /// With a window of its own, where somebody signs in. Then nothing is read from it.
    pub shown: bool,
    /// The desktop it works on, when that is another than ours: see [`Hidden`].
    pub desktop: Option<&'a str>,
    /// What it opens is the person's and lives on when it ends. Else everything it starts ends with it.
    pub opens_for_them: bool,
    /// One of those that may carry a key to our door: [`is_family`].
    pub family: bool,
}
impl<'a> How<'a> {
    pub fn new(program: &'a Path, args: &'a [String], folder: &'a Path) -> How<'a> { How { program, args, folder, env: &[], without: &|_| false, shown: false, desktop: None, opens_for_them: false, family: false } }
}

/// Every process of the family, and whatever those start, is in this job: a program in between may have ended long ago.
fn family() -> Option<HANDLE> {
    static JOB: OnceLock<Option<OwnedHandle>> = OnceLock::new();
    JOB.get_or_init(|| unsafe { CreateJobObjectW(None, PCWSTR::null()) }.ok().map(own)).as_ref().map(raw)
}
pub fn is_family(process: HANDLE) -> bool { let mut is = BOOL(0); family().is_some_and(|j| unsafe { IsProcessInJob(process, Some(j), &mut is) }.is_ok()) && is.as_bool() }

/// A desktop beside the person's: what opens there is never on their screen. Gone when the last who uses it is.
pub struct Hidden { desk: HDESK, pub name: String }
// SAFETY: a desktop is known to the whole process by its handle, which is only read here and closed once, by `Drop`.
unsafe impl Send for Hidden {}
unsafe impl Sync for Hidden {}
impl Hidden {
    pub fn new(name: &str) -> windows::core::Result<Hidden> {
        let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let desk = unsafe { CreateDesktopW(PCWSTR(w.as_ptr()), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), DESKTOP_ALL, None) }?;
        Ok(Hidden { desk, name: format!("WinSta0\\{name}") })
    }
}
const DESKTOP_ALL: u32 = 0x01FF | 0x000F_0000;
impl Drop for Hidden { fn drop(&mut self) { let _ = unsafe { CloseDesktop(self.desk) }; } }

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
        limit(raw(&job), if how.opens_for_them { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK } else { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE })?;
        let mut line = Vec::new();
        quote(&mut line, &how.program.as_os_str().encode_wide().collect::<Vec<_>>());
        for a in how.args { quote(&mut line, &a.encode_utf16().filter(|&c| c != 0).collect::<Vec<_>>()); }
        line.push(0);
        let (program, folder, env) = (wide(how.program.as_os_str()), wide(how.folder.as_os_str()), surroundings(how));
        let ends = if how.shown { None } else { Some((pipe(true)?, pipe(false)?, pipe(false)?)) };
        // Only these three are given on. Another program that is started at the same moment by another thread does not get them.
        let given: Vec<HANDLE> = ends.iter().flat_map(|(i, o, e)| [raw(&i.1), raw(&o.1), raw(&e.1)]).collect();
        let jobs: Vec<HANDLE> = if how.family { family().into_iter().chain([raw(&job)]).collect() } else { vec![raw(&job)] };
        let mut desktop: Vec<u16> = how.desktop.map(|d| d.encode_utf16().chain([0]).collect()).unwrap_or_default();
        let mut room = 0usize;
        let _ = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut room) };
        let mut list = vec![0usize; room.div_ceil(size_of::<usize>()).max(1)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
        let mut its = PROCESS_INFORMATION::default();
        // SAFETY: the list has the room that Windows asked for, and is let go of whether or not the program was started. It and what it points to (`jobs`, `given`) live until the
        // end of this function; so do the texts, which all end with a zero. Of the two handles that come back each is closed once.
        unsafe {
            InitializeProcThreadAttributeList(Some(list), 2, None, &mut room)?;
            let mut made = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST as usize, Some(jobs.as_ptr().cast()), size_of_val(&jobs[..]), None, None);
            if made.is_ok() && !given.is_empty() { made = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(given.as_ptr().cast()), size_of_val(&given[..]), None, None); }
            if made.is_ok() {
                let mut start = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
                start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                if let [i, o, e] = given[..] { start.StartupInfo.dwFlags = STARTF_USESTDHANDLES; (start.StartupInfo.hStdInput, start.StartupInfo.hStdOutput, start.StartupInfo.hStdError) = (i, o, e); }
                if !desktop.is_empty() { start.StartupInfo.lpDesktop = PWSTR(desktop.as_mut_ptr()); }
                let kind = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | if how.shown { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW };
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

    /// Ends it and all it has started. What has a window by then was opened for the person (a page, a document), and stays with them.
    pub fn end(&self) {
        let shown = with_windows();
        let its = self.members();
        if !its.iter().any(|p| shown.contains(p)) { let _ = unsafe { TerminateJobObject(raw(&self.job), 1) }; return; }
        let _ = limit(raw(&self.job), JOB_OBJECT_LIMIT(0));
        // Twice: one may have been started while the others ended.
        for _ in 0..2 {
            for p in self.members().into_iter().filter(|p| !shown.contains(p)) {
                if let Ok(h) = unsafe { OpenProcess(PROCESS_TERMINATE, false, p) } { let h = own(h); let _ = unsafe { TerminateProcess(raw(&h), 1) }; }
            }
        }
    }
}

fn limit(job: HANDLE, how: JOB_OBJECT_LIMIT) -> windows::core::Result<()> {
    let mut its = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    its.BasicLimitInformation.LimitFlags = how;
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
    use std::io::Write;
    #[test]
    fn it_ends_with_us_and_what_it_opened_for_the_person_does_not() {
        let cmd = std::path::PathBuf::from(std::env::var("ComSpec").unwrap_or_else(|_| "C:\\Windows\\System32\\cmd.exe".into()));
        let args: Vec<String> = ["/d", "/q"].map(String::from).into();
        let here = std::env::temp_dir();
        let desk = Hidden::new(&format!("wf-test-{}", std::process::id())).unwrap();
        for (opens, family) in [(false, true), (true, false)] {
            let mut c = Child::start(&How { opens_for_them: opens, family, desktop: Some(&desk.name), ..How::new(&cmd, &args, &here) }).unwrap();
            assert_eq!(is_family(c.process()), family);
            let (mut to, from) = (c.input.take().unwrap(), c.output.take().unwrap());
            // One below it says its number and stays.
            to.write_all(b"powershell -NoProfile -Command \"Start-Process ping -ArgumentList '-n','30','127.0.0.1' -PassThru | ForEach-Object Id\"\r\n").unwrap();
            let mut below = 0;
            let mut r = std::io::BufReader::new(from);
            let mut l = Vec::new();
            while below == 0 && std::io::BufRead::read_until(&mut r, b'\n', &mut l).is_ok_and(|n| n > 0) { below = String::from_utf8_lossy(&l).trim().rsplit('>').next().and_then(|n| n.trim().parse().ok()).unwrap_or(0); l.clear(); }
            let h = own(unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, below) }.unwrap());
            assert_eq!(is_family(raw(&h)), family);
            drop(c);
            assert_eq!(unsafe { WaitForSingleObject(raw(&h), 1500) } == WAIT_OBJECT_0, !opens, "opens for them: {opens}");
            let _ = unsafe { TerminateProcess(raw(&h), 0) };
        }
    }
    fn line(args: &[&str]) -> String { let mut l = Vec::new(); for a in args { quote(&mut l, &a.encode_utf16().collect::<Vec<_>>()); } String::from_utf16(&l).unwrap() }
    #[test]
    fn arguments_come_through_as_they_are() {
        assert_eq!(line(&["a", "b c", "", r#"d"e"#, r"f\", r"g h\", r#"\""#]), r#"a "b c" "" "d\"e" f\ "g h\\" "\\\"""#);
    }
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
