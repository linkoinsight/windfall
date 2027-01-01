//! How an assistant reaches our tool when it can only be given one as a program to start: it starts ours ([`through`]), and that is nothing but
//! a pipe to the Windfall that is running. What is a tool and what comes of it is known there alone.
//!
//! The pipe has a name nobody can guess, is there for this user on this computer only, and is opened with a word that only the assistant was
//! given. So no other program can have Windfall do something through it.
use crate::child::{LONGEST, lines};
use crate::pieces::{chance, note};
use crate::talk::Core;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use wf_base::hash::hex;
use wf_base::json::Json;
use wf_base::rights::OnlyMe;
use wf_base::stop::Stop;
use wf_base::text::wide;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
use windows::core::PCWSTR;

// SAFETY, where nothing else is said: a handle is owned from the moment Windows has given it, by us alone, and for longer than the call it is used in; a text ends with a zero.

/// Under this name the address stands among the surroundings of the program that is started.
pub const ADDRESS: &str = "WINDFALL_DOOR";
/// So many at once: an assistant can start one for each talk, and one more to have a look.
const MOST: u32 = 8;

/// One end of the pipe. Every wait on it ends when the stop is set.
#[derive(Clone)]
struct Pipe { h: Arc<OwnedHandle>, stop: Stop, until: Option<Instant> }
impl Pipe {
    fn raw(&self) -> HANDLE { HANDLE(self.h.as_raw_handle()) }
    // SAFETY: `o`, and the room that `begin` has lent, may not go before Windows has let go of them. Where `begin` fails nothing goes on; else GetOverlappedResult is always asked, and
    // waits for the end, broken off or not. So by the time this function is left they are ours alone again.
    fn run(&self, begin: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>) -> io::Result<usize> {
        let event = unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None).map_err(io::Error::other)?.0) };
        let mut o = OVERLAPPED { hEvent: HANDLE(event.as_raw_handle()), ..Default::default() };
        match begin(self.raw(), &mut o) {
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => return Ok(0),
            Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => return Err(io::Error::from_raw_os_error(e.code().0 & 0xFFFF)),
            _ => {}
        }
        let time = self.until.map_or(INFINITE, |u| u.saturating_duration_since(Instant::now()).as_millis() as u32);
        let mut n = 0;
        unsafe {
            if WaitForMultipleObjects(&[o.hEvent, self.stop.event()], false, time) != WAIT_OBJECT_0 { let _ = CancelIoEx(self.raw(), Some(&o)); }
            // Waits until Windows no longer writes in what was lent to it. After the line before, that is at once.
            GetOverlappedResult(self.raw(), &o, &mut n, true)
        }.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        Ok(n as usize)
    }
}
impl Read for Pipe {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.run(|h, o| unsafe { ReadFile(h, Some(b), None, Some(o)) }) { Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE.0 as i32) => Ok(0), r => r }
    }
}
impl Write for Pipe {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.run(|h, o| unsafe { WriteFile(h, Some(b), None, Some(o)) }) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

fn path(name: &str) -> Vec<u16> { wide(&format!(r"\\.\pipe\windfall-door-{name}")) }

/// A place where one caller can come in.
fn place(name: &str, is_first: bool, stop: &Stop) -> windows::core::Result<Pipe> {
    // The name can be seen by every program: this person only, and nothing that a browser or a reader of documents has shut in.
    let mine = OnlyMe::new()?;
    let mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if is_first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    let h = unsafe { CreateNamedPipeW(PCWSTR(path(name).as_ptr()), mode, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, MOST, 64 << 10, 64 << 10, 0, Some(mine.attributes())) };
    if h == INVALID_HANDLE_VALUE { return Err(windows::core::Error::from_thread()); }
    Ok(Pipe { h: Arc::new(unsafe { OwnedHandle::from_raw_handle(h.0) }), stop: stop.clone(), until: None })
}

/// Where to come in, and with which word. `open` lets everybody in who knows both, until the talk is over.
pub(crate) struct Address { name: String, word: String }
impl Address {
    pub fn new() -> Address { Address { name: hex(&chance::<16>()), word: hex(&chance::<32>()) } }
    pub fn text(&self) -> String { format!("{}/{}", self.name, self.word) }

    pub fn open(self, core: &Arc<Core>) -> Result<(), String> {
        let (core, stop) = (Arc::downgrade(core), core.over.clone());
        let mut next = place(&self.name, true, &stop).map_err(|e| e.message())?;
        let made = std::thread::Builder::new().name("brain-door".into()).stack_size(256 << 10).spawn(move || {
            let mut number = 0u64;
            while !stop.is_set() {
                if next.run(|h, o| unsafe { ConnectNamedPipe(h, Some(o)) }).is_err() {
                    // Somebody came and was gone again, or all is over.
                    if !stop.rest(Duration::from_millis(20)) { break; }
                    match place(&self.name, false, &stop) { Ok(p) => next = p, Err(_) => { if !stop.rest(Duration::from_millis(500)) { break; } } }
                    continue;
                }
                number += 1;
                let (guest, core, word, me) = (next, core.clone(), self.word.clone(), number);
                let _ = std::thread::Builder::new().name("brain-guest".into()).stack_size(256 << 10).spawn(move || if let Some(core) = core.upgrade() { let_in(guest, &core, &word, me) });
                next = loop { match place(&self.name, false, &stop) { Ok(p) => break p, Err(_) => if !stop.rest(Duration::from_millis(200)) { return } } };
            }
        });
        made.map(|_| ()).map_err(|e| e.to_string())
    }
}

fn let_in(mut guest: Pipe, core: &Arc<Core>, word: &str, me: u64) {
    // The word comes first, and soon. It is read a byte at a time, so that nothing of what follows is taken with it.
    guest.until = Some(Instant::now() + Duration::from_secs(5));
    let (mut said, mut b) = (Vec::new(), [0u8; 1]);
    while said.len() <= word.len() { match guest.read(&mut b) { Ok(1) if b[0] != b'\n' => said.push(b[0]), Ok(1) => break, _ => return } }
    if said != word.as_bytes() { note("somebody knocked at the door without the word"); return; }
    guest.until = None;
    let (to, answers) = channel::<String>();
    core.guest(me, Some(to));
    let mut back = guest.clone();
    let _ = std::thread::Builder::new().name("brain-guest".into()).stack_size(128 << 10).spawn(move || for a in answers { if back.write_all(a.as_bytes()).and_then(|()| back.write_all(b"\n")).is_err() { break; } });
    lines(guest, LONGEST, &mut |l| if let Some(j) = l.and_then(|l| Json::parse(&String::from_utf8_lossy(l)).ok()) { core.with(|t, o| t.at_door(me, Some(j), o)); });
    core.guest(me, None);
    core.with(|t, o| t.at_door(me, None, o));
}

/// What the program does when an assistant has started it as its tool: passes on what is said, both ways, until one side is gone.
/// The code to end with. Nothing is shown and nothing is kept.
pub fn through() -> i32 {
    let Some((name, word)) = std::env::var(ADDRESS).ok().and_then(|a| a.split_once('/').map(|(n, w)| (n.to_string(), w.to_string()))).filter(|(n, _)| n.bytes().all(|b| b.is_ascii_hexdigit())) else { eprintln!("Windfall is not there: this is started by Windfall's own assistants only."); return 2 };
    let (path, from, stop) = (path(&name), Instant::now(), Stop::new());
    let h = loop {
        match unsafe { CreateFileW(PCWSTR(path.as_ptr()), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) } {
            Ok(h) => break unsafe { OwnedHandle::from_raw_handle(h.0) },
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && from.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => { eprintln!("Windfall is no longer there."); return 1; }
        }
    };
    let mut pipe = Pipe { h: Arc::new(h), stop, until: None };
    if pipe.write_all(format!("{word}\n").as_bytes()).is_err() { return 1; }
    let mut there = pipe.clone();
    let made = std::thread::Builder::new().name("in".into()).spawn(move || {
        let _ = copy(&mut io::stdin().lock(), &mut there);
        // What was asked last is still answered.
        there.stop.rest(Duration::from_secs(2));
        std::process::exit(0);
    });
    if made.is_err() { return 1; }
    let _ = copy(&mut pipe, &mut io::stdout().lock());
    0
}
/// Every piece is passed on as it comes.
fn copy(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut b = vec![0u8; 64 << 10];
    loop { let n = from.read(&mut b)?; if n == 0 { return Ok(()); } to.write_all(b.get(..n).unwrap_or_default())?; to.flush()?; }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// What an assistant starts: this same program once more. What the test program writes itself before that is no JSON, and is passed over.
    #[test]
    #[ignore = "is started by the others"]
    fn caller() { if std::env::var_os(ADDRESS).is_some() { std::process::exit(through()); } }
    /// What Windows itself says of the pipe: a program that is trusted less than we are neither writes in it nor reads from it, and nobody else has any right to it.
    #[test]
    fn it_is_for_this_person_and_not_for_what_is_shut_in() {
        use windows::Win32::Security::Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT};
        use windows::Win32::Security::{DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
        let p = place(&format!("test-{}", hex(&chance::<8>())), true, &Stop::new()).unwrap();
        let (mut about, mut words) = (PSECURITY_DESCRIPTOR::default(), windows::core::PWSTR::null());
        let what = DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
        // SAFETY: the pipe is held by `p`. Windows gives two pieces of memory of its own, each of which is let go of once.
        let said = unsafe {
            GetSecurityInfo(p.raw(), SE_KERNEL_OBJECT, what, None, None, None, None, Some(&mut about)).ok().unwrap();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(about, SDDL_REVISION_1, what, &mut words, None).unwrap();
            let said = words.to_string().unwrap();
            LocalFree(Some(HLOCAL(words.0.cast())));
            LocalFree(Some(HLOCAL(about.0)));
            said
        };
        assert!(said.contains("(ML;;NWNR;;;ME)") && said.matches("(A;").count() == 1 && { let me = wf_base::rights::person().unwrap(); said.contains(&me) || me.ends_with("-500") && said.contains(";;;LA)") }, "{said}"); // LA: how Windows writes the administrator it was set up with
    }
    pub fn command() -> Vec<String> { std::iter::once(std::env::current_exe().unwrap().to_string_lossy().into_owned()).chain(["door::tests::caller", "--exact", "--nocapture", "--ignored"].map(String::from)).collect() }
}
