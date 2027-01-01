//! Files that only Windows or another program on it knows how to read. Their code runs in a process of its own, which is ended when it does
//! not answer: nothing it does can harm the one that asks.
use crate::text::Out;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use wf_base::stop::Stop;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::IndexServer::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::WaitForMultipleObjects;
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
use windows::core::{GUID, HSTRING, IUnknown, Interface};

/// So long one file may take.
const LONGEST: u32 = 20_000;
/// What one of them may use before Windows says no.
const MEMORY: usize = 1 << 30;

struct Reader { process: Child, to: ChildStdin, from: ChildStdout }
/// One is kept warm. When it is in use, another asker starts its own.
static WARM: Mutex<Option<Reader>> = Mutex::new(None);
/// The program to start, when it is not this one: for tests.
static PROGRAM: Mutex<Option<PathBuf>> = Mutex::new(None);
pub fn started_with(program: PathBuf) { *PROGRAM.lock().unwrap_or_else(|e| e.into_inner()) = Some(program); if let Some(mut r) = WARM.lock().unwrap_or_else(|e| e.into_inner()).take() { let _ = r.process.kill(); } }

/// Every reader is in it, and it closes with us: none of them is left behind.
fn job() -> Option<HANDLE> {
    static JOB: OnceLock<isize> = OnceLock::new();
    let h = *JOB.get_or_init(|| unsafe {
        let Ok(j) = CreateJobObjectW(None, None) else { return 0 };
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        l.ProcessMemoryLimit = MEMORY;
        let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &raw const l as _, size_of_val(&l) as u32);
        // It has no business with the windows, the clipboard or the settings of the person.
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: JOB_OBJECT_UILIMIT_READCLIPBOARD | JOB_OBJECT_UILIMIT_WRITECLIPBOARD | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS | JOB_OBJECT_UILIMIT_EXITWINDOWS | JOB_OBJECT_UILIMIT_DESKTOP | JOB_OBJECT_UILIMIT_GLOBALATOMS };
        let _ = SetInformationJobObject(j, JobObjectBasicUIRestrictions, &raw const ui as _, size_of_val(&ui) as u32);
        j.0 as isize
    });
    (h != 0).then_some(HANDLE(h as _))
}
fn start() -> Result<Reader, String> {
    let other = PROGRAM.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let program = match other { Some(p) => p, None => std::env::current_exe().map_err(|e| e.to_string())? };
    // Without a black window.
    let mut process = Command::new(program).arg("--reader").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("The reader could not be started: {e}"))?;
    if let Some(j) = job() { let _ = unsafe { AssignProcessToJobObject(j, HANDLE(process.as_raw_handle())) }; }
    match (process.stdin.take(), process.stdout.take()) { (Some(to), Some(from)) => Ok(Reader { process, to, from }), _ => Err("The reader could not be started.".into()) }
}

/// The text of a file as the reader that belongs to that ending finds it.
pub fn ask(path: &Path, ending: &str, most: usize, stop: &Stop) -> Result<String, String> {
    let full = std::path::absolute(path).map_err(|e| e.to_string())?;
    let question = format!("{most}\n{ending}\n{}", full.to_str().ok_or("The name of the file has a letter in it that does not exist.")?);
    // One that was kept warm may have ended in the meantime. A new one has not.
    for _ in 0..2 {
        let warm = WARM.lock().unwrap_or_else(|e| e.into_inner()).take();
        let was_warm = warm.is_some();
        let mut r = match warm { Some(r) => r, None => start()? };
        if send(&mut r.to, question.as_bytes()).is_err() { let _ = r.process.kill(); if was_warm { continue; } return Err("The reader ended.".into()); }
        let (done, there) = { let d = Stop::new(); (d.clone(), d) };
        let (tx, rx) = std::sync::mpsc::channel();
        let Reader { mut process, to, mut from } = r;
        // This thread ends at the latest when the process does.
        std::thread::Builder::new().name("office-reader".into()).spawn(move || { let a = receive(&mut from); let _ = tx.send((a, from)); there.set(); }).map_err(|e| e.to_string())?;
        let w = unsafe { WaitForMultipleObjects(&[done.event(), stop.event()], false, LONGEST) };
        if stop.is_set() || w != WAIT_OBJECT_0 { let _ = process.kill(); return Err(if stop.is_set() { crate::busy::STOPPED.into() } else { "The reader for this kind of file did not answer and was ended.".into() }); }
        match rx.try_recv() {
            Ok((Some(a), from)) => {
                *WARM.lock().unwrap_or_else(|e| e.into_inner()) = Some(Reader { process, to, from });
                let t = String::from_utf8_lossy(a.get(1..).unwrap_or_default()).into_owned();
                return if a.first() == Some(&1) { Ok(t) } else { Err(t) };
            }
            _ => { let _ = process.kill(); if !was_warm { return Err("The reader for this kind of file broke down over it.".into()); } }
        }
    }
    Err("The reader for this kind of file broke down over it.".into())
}

fn send(to: &mut impl Write, b: &[u8]) -> std::io::Result<()> { to.write_all(&(b.len() as u32).to_le_bytes())?; to.write_all(b)?; to.flush() }
fn receive(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut n = [0u8; 4];
    from.read_exact(&mut n).ok()?;
    let mut b = Vec::new();
    let n = u32::from_le_bytes(n) as u64;
    from.take(n).read_to_end(&mut b).ok()?;
    (b.len() as u64 == n).then_some(b)
}

// ---- in the process of its own

/// The side that runs in the helper process: answers until nobody asks any more.
pub fn main() -> i32 {
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX) };
    crate::com::ready();
    let (mut from, mut to) = (std::io::stdin().lock(), std::io::stdout().lock());
    while let Some(q) = receive(&mut from) {
        let q = String::from_utf8_lossy(&q);
        let mut q = q.splitn(3, '\n');
        let (most, ending, path) = (q.next().and_then(|n| n.parse().ok()).unwrap_or(100_000), q.next().unwrap_or(""), q.next().unwrap_or(""));
        let a = match text(path, ending, most) { Ok(t) => [&[1], t.as_bytes()].concat(), Err(e) => [&[0], e.as_bytes()].concat() };
        if send(&mut to, &a).is_err() { return 1; }
    }
    0
}
pub fn text(path: &str, ending: &str, most: usize) -> Result<String, String> {
    let said = |e: windows::core::Error| wf_base::text::one_line(&e.message(), 200);
    let f = filter(path, ending).map_err(said)?;
    let mut flags = 0;
    let how = IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_HYPHENS.0 | IFILTER_INIT_CANON_SPACES.0 | IFILTER_INIT_HARD_LINE_BREAKS.0 | IFILTER_INIT_APPLY_INDEX_ATTRIBUTES.0;
    let r = unsafe { f.Init(how as u32, &[], &mut flags) };
    if r < 0 { return Err(format!("The reader for it says {r:#x}")); }
    let stop = Stop::new();
    let mut out = Out::new(most, &stop);
    let mut c = STAT_CHUNK::default();
    let mut bad = 0;
    while !out.is_full() {
        let r = unsafe { f.GetChunk(&mut c) };
        // The end, or a part of another kind inside that nobody here reads.
        if r == FILTER_E_END_OF_CHUNKS.0 { break; }
        if r < 0 { bad += 1; if bad > 100 { break; } continue; }
        if c.flags.0 & CHUNK_TEXT.0 == 0 { continue; }
        match c.breakType { CHUNK_NO_BREAK => {} CHUNK_EOW | CHUNK_EOS => out.blank(), _ => out.fresh() }
        loop {
            let mut b = [0u16; 4096];
            let mut n = b.len() as u32 - 1;
            let r = unsafe { f.GetText(&mut n, windows::core::PWSTR(b.as_mut_ptr())) };
            if r < 0 || out.is_full() { break; }
            out.add(&String::from_utf16_lossy(b.get(..n as usize).unwrap_or_default()).replace(['\r', '\u{2029}', '\u{b}'], "\n").replace('\0', ""));
            if r == FILTER_S_LAST_TEXT.0 { break; }
        }
    }
    Ok(out.end())
}

fn value(key: &str) -> Option<String> { crate::start::in_registry(key).filter(|v| !v.is_empty()) }
/// By the ending the file should have, and not the one it has. Many of them take only a stream, and Windows' own way of finding them does not
/// know what to do with these: the one for PDF is among them.
fn filter(path: &str, ending: &str) -> windows::core::Result<IFilter> {
    const KIND: &str = "{89BCB740-6119-101A-BCB7-00DD010655AF}";
    let handler = value(&format!(".{ending}\\PersistentHandler")).or_else(|| value(&format!("{}\\CLSID", value(&format!(".{ending}"))?)).and_then(|c| value(&format!("CLSID\\{c}\\PersistentHandler"))));
    let known = handler.and_then(|h| value(&format!("CLSID\\{h}\\PersistentAddinsRegistered\\{KIND}"))).and_then(|c| unsafe { CLSIDFromString(&HSTRING::from(c)) }.ok());
    if let Some(c) = known && let Ok(f) = made(&c, path) { return Ok(f); }
    let mut p = std::ptr::null_mut();
    unsafe { LoadIFilter(&HSTRING::from(path), None::<&IUnknown>, &mut p)?; Ok(IFilter::from_raw(p)) }
}
fn made(c: &GUID, path: &str) -> windows::core::Result<IFilter> {
    unsafe {
        let f: IFilter = CoCreateInstance(c, None, CLSCTX_INPROC_SERVER)?;
        let name = HSTRING::from(path);
        let stream = || SHCreateStreamOnFileEx(&name, (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None::<&IStream>);
        if let Ok(i) = f.cast::<IInitializeWithStream>() { i.Initialize(&stream()?, STGM_READ.0)?; }
        else if let Ok(i) = f.cast::<IPersistFile>() && i.Load(&name, STGM_READ | STGM_SHARE_DENY_NONE).is_ok() {}
        else if let Ok(i) = f.cast::<IInitializeWithFile>() { i.Initialize(&name, STGM_READ.0)?; }
        else { f.cast::<IPersistStream>()?.Load(&stream()?)?; }
        Ok(f)
    }
}
