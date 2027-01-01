//! Who is calling, as Windows tells it. Ten ways in which another program of the same person could pass for one that is allowed, and what becomes of them:
//!
//! 1. It has the file name of an allowed one: the name of a file counts for nothing.
//! 2. It writes the allowed one's product name in its own file: that is only believed in a file whose signature is good.
//! 3. It is signed by the same maker, and is another product (PowerShell, VS Code): the product's name goes with the signer.
//! 4. It is a script, run by a signed program that runs any script there is: such a program is passed over, also when its file was given another name, and
//!    whoever is found beyond one is told by name and never allowed for good.
//! 5. It lets the program that started it end, and a program with a good name gets the number of that one: a parent is younger than its child then.
//! 6. The same with the number of the caller itself: a caller that was born after it called.
//! 7. It is changed for the allowed one's file while it runs, or for a moment while it is looked at: the running program has to be the one that is in the file,
//!    and that file is held until all has been read from it.
//! 8. It signs itself, with a root it has had the person's own account trust: only what the whole computer trusts counts.
//! 9. It takes on the identity of a package from the Store: the file has to lie in that package.
//! 10. It asks the allowed one to do it: starts it with a script (`ELECTRON_RUN_AS_NODE`, an extension), writes into its memory, or gives Windows a false
//!     parent when it starts our `--mcp`. **Nothing here holds against that**, and nothing can: Windows lets programs of one person do all of this to one another. What
//!     holds is the gate behind the door, which asks before anything goes out or cannot be undone, whoever wants it.
use crate::Caller;
use crate::pipe::{own, raw};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use wf_base::hash::{Sha256, hex};
use wf_base::text::{from_wide, one_line, wide};
use windows::Wdk::System::Threading::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Packaging::Appx::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::Win32::System::SystemServices::IO_REPARSE_TAG_APPEXECLINK;
use windows::Win32::System::SystemInformation::{GetSystemTimePreciseAsFileTime, GetSystemWindowsDirectoryW};
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, PWSTR};

// SAFETY, where nothing else is said: a handle in a call is held by an `OwnedHandle` or a `File` for longer than the call takes, a text ends with a zero, and what Windows writes into is
// ours and told with its size.

/// Whoever has it open may go on reading, writing or taking it away: we only look.
const SHARED: u32 = FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0;

fn number(t: FILETIME) -> u64 { (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64 }
pub fn now() -> u64 { number(unsafe { GetSystemTimePreciseAsFileTime() }) }

/// A program that runs. As long as this is held its number cannot go to another.
pub struct Running { pub pid: u32, h: OwnedHandle, born: u64, pub file: PathBuf }
impl Running {
    pub fn with(pid: u32) -> Option<Running> {
        let h = own(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
        let (mut born, mut a, mut b, mut c) = Default::default();
        unsafe { GetProcessTimes(raw(&h), &mut born, &mut a, &mut b, &mut c) }.ok()?;
        let (mut name, mut n) = (vec![0u16; 32 << 10], 32 << 10);
        unsafe { QueryFullProcessImageNameW(raw(&h), PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n) }.ok()?;
        Some(Running { pid, h, born: number(born), file: from_wide(&name).into() })
    }
    /// The one at the other end of our pipe, who came at `came`.
    pub fn at(pipe: HANDLE, came: u64) -> Option<Running> {
        let mut pid = 0;
        unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }.ok()?;
        Running::with(pid).filter(|r| r.born <= came)
    }
    /// The one that holds the pipe we have called.
    pub fn holds(pipe: HANDLE) -> Option<Running> { let mut pid = 0; unsafe { GetNamedPipeServerProcessId(pipe, &mut pid) }.ok()?; Running::with(pid) }
    /// Is it exactly this program? From the Store that is only an alias, which says what package it is for.
    pub fn is_program(&self, p: &Path) -> bool { is_same(&self.file, p) || alias(p).is_some_and(|a| Some(a) == self.package()) }
    pub fn is_family(&self) -> bool { wf_base::child::is_family(raw(&self.h)) }
    pub fn parent(&self) -> Option<Running> {
        // ExitStatus, PebBaseAddress, AffinityMask, BasePriority, UniqueProcessId, InheritedFromUniqueProcessId
        let (mut b, mut n) = ([0usize; 6], 0);
        unsafe { NtQueryInformationProcess(raw(&self.h), ProcessBasicInformation, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n) }.ok().ok()?;
        Running::with(b[5] as u32).filter(|p| p.born <= self.born)
    }
    /// Is the program that runs the one in this file, and not one that made place for it afterwards? Windows compares what is mapped, whatever the file is
    /// called by now; it wants a file opened for running, and more rights to the process than one gives us that is above us or has shut itself: such a one is not known.
    fn is_in(&self, f: &std::fs::File) -> bool {
        let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, self.pid) }).map(own) else { return false };
        let mut f = HANDLE(f.as_raw_handle());
        unsafe { NtQueryInformationProcess(raw(&h), ProcessImageFileMapping, (&raw mut f).cast(), size_of::<HANDLE>() as u32, std::ptr::null_mut()) }.is_ok()
    }
    /// The name of its package, when it is one that somebody has answered for, and it is really a program out of it.
    fn package(&self) -> Option<String> {
        let ask = |f: &dyn Fn(*mut u32, Option<PWSTR>) -> WIN32_ERROR| -> Option<String> { let (mut b, mut n) = (vec![0u16; 1024], 1024); (f(&mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS).then(|| from_wide(&b)) };
        let full = wide(&ask(&|n, b| unsafe { GetPackageFullName(raw(&self.h), n, b) })?);
        let full = PCWSTR(full.as_ptr());
        let mut from = PackageOrigin::default();
        if unsafe { GetStagedPackageOrigin(full, &mut from) } != ERROR_SUCCESS || ![PackageOrigin_Inbox, PackageOrigin_Store, PackageOrigin_DeveloperSigned, PackageOrigin_LineOfBusiness].contains(&from) { return None; }
        let folder = ask(&|n, b| unsafe { GetPackagePathByFullName(full, n, b) })?;
        if !self.file.ancestors().skip(1).any(|a| is_same(a, Path::new(&folder))) { return None; }
        ask(&|n, b| unsafe { PackageFamilyNameFromFullName(full, n, b) })
    }
}

/// It is put there by Windows and stands for a program out of a package.
pub fn is_alias(p: &Path) -> bool { alias(p).is_some() }
/// The family of the package that a program in `%LOCALAPPDATA%\Microsoft\WindowsApps` stands for.
fn alias(p: &Path) -> Option<String> {
    let f = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES.0).share_mode(SHARED).custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).0).open(p).ok()?;
    let (mut b, mut n) = (vec![0u32; MAXIMUM_REPARSE_DATA_BUFFER_SIZE as usize / size_of::<u32>()], 0);
    unsafe { DeviceIoControl(HANDLE(f.as_raw_handle()), FSCTL_GET_REPARSE_POINT, None, 0, Some(b.as_mut_ptr().cast()), MAXIMUM_REPARSE_DATA_BUFFER_SIZE, Some(&mut n), None) }.ok()?;
    // The kind, the length, how many texts; then the texts, each with a zero behind it, the family first.
    if *b.first()? != IO_REPARSE_TAG_APPEXECLINK { return None; }
    let all: Vec<u16> = b.get(3..(n as usize / 4))?.iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]).collect();
    Some(from_wide(&all)).filter(|t| t.contains('_'))
}

type Id = (u64, [u8; 16]);
/// With when it was written and changed, and how long it is.
type Same = (Id, [i64; 3]);
fn id_of(f: &std::fs::File) -> Option<Id> {
    let mut i = FILE_ID_INFO::default();
    unsafe { GetFileInformationByHandleEx(HANDLE(f.as_raw_handle()), FileIdInfo, (&raw mut i).cast(), size_of_val(&i) as u32) }.ok()?;
    Some((i.VolumeSerialNumber, i.FileId.Identifier))
}
fn id(p: &Path) -> Option<Id> { id_of(&std::fs::OpenOptions::new().access_mode(0).share_mode(SHARED).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(p).ok()?) }
/// One file or folder, whatever it is called.
pub fn is_same(a: &Path, b: &Path) -> bool { a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) || id(a).is_some_and(|a| Some(a) == id(b)) }

/// Our own program, wherever it stands in for another: it asks nothing by itself.
fn is_ours(p: &Path) -> bool { std::env::current_exe().is_ok_and(|e| is_same(p, &e)) || p.parent().is_some_and(|f| is_same(f, &crate::tools())) }

/// Programs that do what a script tells them, or show what one says. Whose the script is they do not tell.
const HOSTS: [&str; 43] = ["npm", "npx", "pnpm", "yarn", "pypy", "julia", "rterm", "node", "bun", "deno", "python", "py", "pyw", "uv", "uvx", "pwsh", "powershell", "bash", "sh", "zsh", "fish", "nu", "busybox", "git", "ruby", "perl", "php", "java", "javaw", "dotnet", "lua", "tclsh", "wish", "autohotkey", "wsl", "windowsterminal", "openconsole", "mintty", "alacritty", "wezterm", "conemu", "conemuc", "rscript"];
fn is_host(p: &Path, v: &Version) -> bool {
    let known = |n: &str| { let n = n.to_ascii_lowercase(); let n = n.strip_suffix(".exe").or(n.strip_suffix(".dll")).unwrap_or(&n); let n = n.trim_end_matches(|c: char| c.is_ascii_digit() || ".-_w".contains(c)); HOSTS.contains(&n) || HOSTS.iter().any(|h| *h == format!("{n}w")) };
    let mut b = [0u16; 300];
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut b)) };
    let windows = PathBuf::from(from_wide(&b));
    known(&p.file_name().unwrap_or_default().to_string_lossy()) || known(&v.first_name) || v.product == "Electron" || v.product.contains("Microsoft® Windows®") || n > 0 && p.ancestors().skip(1).any(|a| a.as_os_str().eq_ignore_ascii_case(windows.as_os_str()))
}

pub fn product_of(pid: u32) -> Option<String> { Some(version(&Running::with(pid)?.file).product) }

/// What a file says about itself.
#[derive(Default, Clone, Debug)]
struct Version { product: String, /** What it was called when it was made. */ first_name: String }
fn version(p: &Path) -> Version {
    let p = wide(&p.to_string_lossy());
    let n = unsafe { GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None) };
    if n == 0 || n > 16 << 20 { return Version::default(); }
    // Aligned for the numbers in it.
    let mut b = vec![0u32; (n as usize).div_ceil(4)];
    if unsafe { GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, b.as_mut_ptr().cast()) }.is_err() { return Version::default(); }
    let all: Vec<u8> = b.iter().flat_map(|w| w.to_ne_bytes()).collect();
    // Where Windows points to and how long that is comes from the file itself, which may say anything: only read as far as it lies in there, and wherever it begins.
    let ask = |what: &str, wide_ones: fn(u32) -> usize| -> Option<Vec<u16>> { let (w, mut at, mut n) = (wide(what), std::ptr::null_mut(), 0); if !unsafe { VerQueryValueW(b.as_ptr().cast(), PCWSTR(w.as_ptr()), &mut at, &mut n) }.as_bool() { return None; } within(&all, (at as usize).checked_sub(b.as_ptr() as usize)?, wide_ones(n)) };
    // The list is told in bytes, a word in letters.
    let mut tongues: Vec<(u16, u16)> = ask("\\VarFileInfo\\Translation", |n| (n as usize / 2).min(200)).unwrap_or_default().as_chunks().0.iter().map(|[l, c]| (*l, *c)).collect();
    tongues.extend([(0x409, 0x4b0), (0x409, 0x4e4), (0, 0x4b0)]);
    let word = |what: &str| tongues.iter().find_map(|(l, c)| ask(&format!("\\StringFileInfo\\{l:04x}{c:04x}\\{what}"), |n| n as usize).map(|t| one_line(&from_wide(&t), 100)).filter(|t| !t.is_empty())).unwrap_or_default();
    Version { product: word("ProductName"), first_name: word("OriginalFilename") }
}

/// So many letters from there on, as far as they lie in it.
fn within(all: &[u8], from: usize, n: usize) -> Option<Vec<u16>> { let t = all.get(from..)?; Some(t.get(..n.saturating_mul(2)).unwrap_or(t).as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect()).filter(|t: &Vec<u16>| !t.is_empty()) }

/// Who has signed the file, when Windows finds that good without asking the net, and the whole computer trusts whoever answers for it.
fn signer(p: &Path, f: &std::fs::File) -> Option<String> {
    let p = wide(&p.to_string_lossy());
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(p.as_ptr()), hFile: HANDLE(f.as_raw_handle()), ..Default::default() };
    let mut how = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32, dwUIChoice: WTD_UI_NONE, fdwRevocationChecks: WTD_REVOKE_NONE, dwUnionChoice: WTD_CHOICE_FILE, Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY, dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE | WTD_DISABLE_MD2_MD4, ..Default::default()
    };
    let (mut act, nobody) = (WINTRUST_ACTION_GENERIC_VERIFY_V2, HWND(INVALID_HANDLE_VALUE.0));
    // SAFETY, of the three calls: `how`, and the file and the path that it points to, live until the last of them has let go of what the first has made; in between that is only read.
    let good = unsafe { WinVerifyTrust(nobody, &mut act, (&raw mut how).cast()) } == 0;
    let who = if good { unsafe { signed_by(how.hWVTStateData) } } else { None };
    how.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe { WinVerifyTrust(nobody, &mut act, (&raw mut how).cast()) };
    who
}
/// # Safety
/// `state` is what WinVerifyTrust has just given and not yet let go of: all that is pointed to here belongs to it.
unsafe fn signed_by(state: HANDLE) -> Option<String> {
    let signer = unsafe { WTHelperGetProvSignerFromChain(WTHelperProvDataFromStateData(state), 0, false, 0).as_ref() }?;
    if signer.pasCertChain.is_null() || signer.csCertChain == 0 { return None; }
    // SAFETY: so many there are, says the one they belong to.
    let chain = unsafe { std::slice::from_raw_parts(signer.pasCertChain, signer.csCertChain as usize) };
    let (first, root) = (chain.first()?.pCert, chain.last()?.pCert);
    // SAFETY, of what follows: the store and what was found in it are let go of once, at the end, and nobody uses them after that. `root` and `first` belong to `state`.
    let roots = unsafe { CertOpenStore(CERT_STORE_PROV_SYSTEM_W, Default::default(), None, CERT_OPEN_STORE_FLAGS(CERT_SYSTEM_STORE_LOCAL_MACHINE) | CERT_STORE_READONLY_FLAG | CERT_STORE_OPEN_EXISTING_FLAG, Some(windows::core::w!("ROOT").as_ptr().cast())) }.ok()?;
    let found = unsafe { CertFindCertificateInStore(roots, X509_ASN_ENCODING, 0, CERT_FIND_EXISTING, Some(root.cast()), None) };
    let is_known = !found.is_null();
    unsafe { if is_known { let _ = CertFreeCertificateContext(Some(found)); } let _ = CertCloseStore(Some(roots), 0); }
    let mut b = [0u16; 256];
    unsafe { CertGetNameStringW(first, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut b)) };
    Some(one_line(&from_wide(&b), 100)).filter(|n| is_known && !n.is_empty())
}

/// What was found about a file, for as long as it is the very same one: a big program takes a tenth of a second to go through.
#[derive(Clone)]
struct Known { signer: Option<String>, sum: Option<String> }
fn known(at: Id, p: &Path, f: &std::fs::File) -> Option<Known> {
    static ALL: Mutex<Vec<(Same, Known)>> = Mutex::new(Vec::new());
    let mut b = FILE_BASIC_INFO::default();
    unsafe { GetFileInformationByHandleEx(HANDLE(f.as_raw_handle()), FileBasicInfo, (&raw mut b).cast(), size_of_val(&b) as u32) }.ok()?;
    let key = (at, [b.LastWriteTime, b.ChangeTime, f.metadata().ok()?.len() as i64]);
    let all = || ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = all().iter().find(|k| k.0 == key) { return Some(k.1.clone()); }
    let signer = signer(p, f);
    let sum = if signer.is_some() { None } else { Some(sum(f)?) };
    let k = Known { signer, sum };
    let mut all = all();
    if all.len() >= 64 { all.remove(0); }
    all.push((key, k.clone()));
    Some(k)
}
fn sum(mut f: &std::fs::File) -> Option<String> {
    use std::io::Seek;
    f.rewind().ok()?;
    let (mut h, mut b) = (Sha256::default(), vec![0u8; 256 << 10]);
    loop { match f.read(&mut b).ok()? { 0 => return Some(hex(&h.end())), n => h.add(b.get(..n)?) } }
}

/// From the one at the pipe upwards to the program that really asks.
pub fn caller(at: Option<Running>) -> Caller {
    let (mut next, mut host) = (at, None);
    // Nothing that is started by hand lies this deep.
    for _ in 0..32 {
        let Some(p) = next else { break };
        if is_ours(&p.file) { next = p.parent(); continue; }
        let (held, v) = (held(&p), version(&p.file));
        // The nearest one is what runs the script. A shell further up runs others as well.
        if is_host(&p.file, &v) { next = p.parent(); host.get_or_insert(p); continue; }
        return told(&p, held, v, host.is_some());
    }
    host.map_or_else(Caller::default, |h| Caller { pid: h.pid, since: h.born, program: h.file.to_string_lossy().into_owned(), ..Default::default() })
}
/// Signed, without a word in the file of what it is, and well known: who signed it, its name, and the product it is. Anybody can give one of that maker's other programs this name,
/// and gets no further with it than with these themselves: `codex sandbox` runs whatever command it is given, and Antigravity any script, as said under 10.
const NAMELESS: [(&str, &str, &str); 2] = [("OpenAI OpCo, LLC", "codex", "Codex"), ("Google LLC", "agy", "Antigravity")];
fn nameless(signer: &str, stem: &str) -> Option<&'static str> {
    let stem = stem.to_lowercase();
    // As it is called where it is only unpacked.
    let stem = ["-x86_64-pc-windows-msvc", "-aarch64-pc-windows-msvc"].iter().find_map(|e| stem.strip_suffix(e)).unwrap_or(&stem);
    NAMELESS.iter().find(|n| n.0 == signer && n.1 == stem).map(|n| n.2)
}
/// The file that a program runs from. As long as this is held, nobody writes in it, moves it, or puts another in its place.
fn held(p: &Running) -> Option<(std::fs::File, Id)> {
    let f = std::fs::OpenOptions::new().access_mode(FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0).share_mode(FILE_SHARE_READ.0).open(&p.file).ok()?;
    let at = id_of(&f)?;
    p.is_in(&f).then_some((f, at))
}
fn told(p: &Running, held: Option<(std::fs::File, Id)>, v: Version, through: bool) -> Caller {
    let file = p.file.to_string_lossy().into_owned();
    let stem = one_line(&p.file.file_stem().unwrap_or_default().to_string_lossy(), 100);
    let mut c = Caller { pid: p.pid, since: p.born, program: file.clone(), name: stem, ..Default::default() };
    let Some((f, at)) = held else { return c };
    let Some(k) = known(at, &p.file, &f) else { return c };
    let v = match k.signer.as_ref().filter(|_| v.product.is_empty()).and_then(|s| nameless(s, &c.name)) { Some(product) => Version { product: product.into(), ..v }, None => v };
    if k.signer.is_some() && !v.product.is_empty() { c.mark = k.signer.as_ref().map(|s| format!("{s}|{}", v.product)); c.name = v.product; }
    else if let Some(family) = p.package() { c.mark = Some(format!("package|{family}")); if !v.product.is_empty() { c.name = v.product; } }
    else if let Some(sum) = k.sum.or_else(|| sum(&f)) { c.mark = Some(format!("{file}|{sum}")); }
    c.signer = k.signer;
    if through { c.mark = None; }
    c
}
#[cfg(test)]
impl Running { pub fn born_at(mut self, t: u64) -> Running { self.born = t; self } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{alone, app, next};
    use crate::{Asked, Call, Door};
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Duration;
    use wf_base::child::{Child, How};

    const DO: &str = "WF_DOOR_TEST_DOES";
    const ARGS: [&str; 4] = ["--ignored", "--exact", "--nocapture", "who::tests::as_another_program"];
    fn me() -> PathBuf { std::env::current_exe().unwrap() }
    /// Starts one of these tests' own programs, or a copy of it, to be what `what` says.
    fn start(program: &Path, what: &str) -> std::process::Child { Command::new(program).args(ARGS).env(DO, what).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap() }
    /// No test by itself: what the program does that was started so.
    #[test]
    #[ignore]
    fn as_another_program() {
        let what = std::env::var(DO).unwrap_or_default();
        let (word, rest) = what.split_once(' ').unwrap_or((&what, ""));
        match word {
            // Calls, and stays until it is answered.
            "call" => call(rest),
            "late" => { std::thread::sleep(Duration::from_secs(2)); call(rest); }
            // Has it done by another, and ends before that or after.
            "leave" => { let _on_its_own = start(Path::new(rest), "late").id(); }
            "rest" => std::thread::sleep(Duration::from_secs(60)),
            "stay" => { let _ = start(Path::new(rest), "call").wait(); }
            "script" => {
                let say = format!("$p = New-Object IO.Pipes.NamedPipeClientStream '.', 'windfall-desktop-v1{}', 'InOut'; $p.Connect(5000); $w = New-Object IO.StreamWriter $p; $w.WriteLine('{{\"id\":1,\"method\":\"get_world\"}}'); $w.Flush(); (New-Object IO.StreamReader $p).ReadLine()", crate::trial());
                let _ = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &say]).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).output();
            }
            _ => {}
        }
        fn call(key: &str) {
            let Ok(h) = crate::pipe::call(&crate::pipe::name(), Duration::from_secs(5)) else { return };
            let mut f = std::fs::File::from(h);
            let hello = if key.is_empty() { String::new() } else { format!("{{\"id\":1,\"method\":\"hello\",\"params\":{{\"key\":\"{key}\"}}}}\n") };
            let _ = f.write_all(format!("{hello}{{\"id\":2,\"method\":\"script\",\"params\":{{\"script\":\"look();\"}}}}\n").as_bytes());
            let mut b = [0u8; 4096];
            while let Ok(n) = f.read(&mut b) { if n == 0 || String::from_utf8_lossy(b.get(..n).unwrap()).contains("\"id\":2") { return; } }
        }
    }
    fn folder(name: &str) -> PathBuf { let p = crate::home().join(name); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); p }
    fn heard(asked: &std::sync::mpsc::Receiver<Call>) -> Caller { let c = next(asked); let from = c.from.clone(); assert!(matches!(c.what, Asked::Script(_))); c.answer.give(Ok(Vec::new()), false); from }
    fn edge() -> Option<PathBuf> { ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("Microsoft\\Edge\\Application\\msedge.exe")).find(|p| p.is_file()) }
    fn read(p: &Path) -> std::fs::File { std::fs::OpenOptions::new().access_mode(FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0).share_mode(SHARED).open(p).unwrap() }

    /// What a file says about where its words are, and how long, is believed only as far as the file goes.
    #[test]
    fn nothing_is_read_beyond_what_the_file_has() {
        let all = b"xA\0b\0C\0\0";
        assert_eq!(within(all, 1, 2), Some(vec![0x41, 0x62]));
        assert_eq!(within(all, 1, 3), within(all, 1, usize::MAX));
        assert_eq!(within(all, 6, 9), Some(vec![0]));
        for (from, n) in [(7, 1), (8, 1), (9, 1), (usize::MAX, 1), (0, 0)] { assert_eq!(within(all, from, n), None, "{from} {n}"); }
        // One of Windows' own still tells what it is.
        let v = version(Path::new("C:\\Windows\\explorer.exe"));
        assert!(v.product.contains("Windows") && v.first_name.to_lowercase().starts_with("explorer"), "{v:?}");
    }

    #[test]
    fn one_that_takes_the_name_of_another_is_itself() {
        let _one = alone();
        let (_door, asked) = app();
        let at = folder("names");
        // 1: the name of a file.
        let evil = at.join("Cursor.exe");
        std::fs::copy(me(), &evil).unwrap();
        let mut p = start(&evil, "call");
        let c = heard(&asked);
        let _ = p.wait();
        assert_eq!((c.pid, c.name.as_str(), c.signer.clone(), c.ours.clone()), (p.id(), "Cursor", None, None));
        let mark = c.mark.clone().unwrap();
        assert!(mark.to_lowercase().starts_with(&evil.to_string_lossy().to_lowercase()) && mark.len() == evil.to_string_lossy().len() + 65, "{mark}");
        // The same file asks again: it is known. Another one in its place is not.
        let mut p = start(&evil, "call");
        assert_eq!(heard(&asked).mark, c.mark);
        let _ = p.wait();
        // Another one in the same place is another.
        let mut f = std::fs::OpenOptions::new().append(true).open(&evil).unwrap();
        f.write_all(b"more").unwrap();
        drop(f);
        let mut p = start(&evil, "call");
        let d = heard(&asked);
        let _ = p.wait();
        assert!(d.mark.is_some() && d.mark != c.mark);
    }

    #[test]
    fn a_signature_counts_while_it_is_whole_and_together_with_the_product() {
        crate::tests::apart();
        let Some(edge) = edge() else { return };
        assert_eq!((signer(&edge, &read(&edge)).as_deref(), version(&edge).product.as_str()), (Some("Microsoft Corporation"), "Microsoft Edge"));
        // 2: it says that it is Edge, and one byte is another.
        let bad = folder("signed").join("msedge.exe");
        let mut all = std::fs::read(&edge).unwrap();
        let middle = all.len() / 2;
        if let Some(b) = all.get_mut(middle) { *b ^= 1; }
        std::fs::write(&bad, &all).unwrap();
        assert_eq!((signer(&bad, &read(&bad)), version(&bad).product.as_str()), (None, "Microsoft Edge"));
        // 3: the same maker, another product.
        let other = edge.with_file_name("msedge_proxy.exe");
        if other.is_file() { assert_eq!(signer(&other, &read(&other)).as_deref(), Some("Microsoft Corporation")); }
        // Without a signature of its own, however it came here: the file and its sum.
        assert_eq!(signer(&me(), &read(&me())), None);
        assert_eq!(sum(&read(&me())).map(|s| s.len()), Some(64));
    }

    #[test]
    fn nobody_is_known_beyond_a_script() {
        let _one = alone();
        let (_door, asked) = app();
        let at = folder("scripts");
        let app = at.join("Some App.exe");
        std::fs::copy(me(), &app).unwrap();
        // 4: a script that calls by itself, started by an app. It could be anybody's.
        let mut p = start(&app, "script");
        let c = heard(&asked);
        let _ = p.wait();
        assert_eq!((c.name.as_str(), c.mark, c.pid), ("Some App", None, p.id()));
        // Our own program, started by the app itself: that is the app's.
        let mut p = start(&app, &format!("stay {}", me().display()));
        let c = heard(&asked);
        let _ = p.wait();
        assert_eq!((c.name.as_str(), c.pid), ("Some App", p.id()));
        assert!(c.mark.is_some());
        // A program of Windows' that runs anything, under a good name.
        let shell = at.join("Cursor.exe");
        std::fs::copy(std::env::var("ComSpec").unwrap(), &shell).unwrap();
        assert!(is_host(&shell, &version(&shell)));
        let mut p = Command::new(&shell).arg("/d").arg("/c").arg(me()).args(ARGS).env(DO, "call").creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let c = heard(&asked);
        let _ = p.wait();
        assert!(c.name != "Cursor" && c.mark.is_none(), "{c:?}");
        // Nobody knows whose script it is, but which program runs it: a yes is then for that one, as long as it runs, and not for every script there is.
        let node = at.join("node.exe");
        std::fs::copy(me(), &node).unwrap();
        let mut p = start(&app, &format!("leave {}", node.display()));
        let _ = p.wait();
        let c = heard(&asked);
        assert!(c.name.is_empty() && c.mark.is_none() && c.pid != 0 && c.pid != p.id() && c.since != 0 && is_same(Path::new(&c.program), &node), "{c:?}");
        // 5: the one that started it has ended.
        let mut p = start(&app, &format!("leave {}", me().display()));
        let _ = p.wait();
        let c = heard(&asked);
        assert_eq!(c, Caller::default());
        for (n, yes) in [("node.exe", true), ("python3.12.exe", true), ("PythonW.exe", true), ("pwsh.exe", true), ("AutoHotkey64.exe", true), ("nodes.exe", false), ("Code.exe", false), ("pythonista.exe", false), ("claude.exe", false), ("C:\\Windows\\System32\\anything.exe", true)] { assert_eq!(is_host(Path::new(n), &Version::default()), yes, "{n}"); }
    }

    /// Looked at in the programs themselves on 31 December 2026: both are signed, and neither says what it is.
    #[test]
    fn two_that_do_not_say_what_they_are_are_known_all_the_same() {
        for (signer, stem, product) in [("OpenAI OpCo, LLC", "codex", Some("Codex")), ("OpenAI OpCo, LLC", "Codex-x86_64-pc-windows-msvc", Some("Codex")), ("Google LLC", "agy", Some("Antigravity")), ("OpenAI OpCo, LLC", "codex-command-runner", None), ("OpenAI OpCo, LLC", "agy", None), ("Google LLC", "codex", None), ("Google LLC", "chrome", None), ("Somebody Else", "codex", None)] {
            assert_eq!(nameless(signer, stem), product, "{signer} {stem}");
        }
    }

    #[test]
    fn a_file_put_in_the_place_of_the_one_that_runs_does_not_speak_for_it() {
        let _one = alone();
        let (_door, asked) = app();
        let Some(edge) = edge() else { return };
        let at = folder("swap");
        let (evil, away) = (at.join("app.exe"), at.join("app.old.exe"));
        std::fs::copy(me(), &evil).unwrap();
        // 7: it calls when a good program lies where it was started from.
        let mut p = start(&evil, "late");
        std::fs::rename(&evil, &away).unwrap();
        std::fs::copy(&edge, &evil).unwrap();
        let c = heard(&asked);
        let _ = p.wait();
        eprintln!("the running one is told as {}", Path::new(&c.program).file_name().unwrap().to_string_lossy());
        assert!(c.signer.is_none() && c.name != "Microsoft Edge", "{c:?}");
        // And where the name were believed, the file is compared with what runs.
        let r = Running::with(std::process::id()).unwrap();
        assert!(r.is_in(&read(&me())) && !r.is_in(&read(&edge)) && !r.is_in(&read(&away)));
        assert_eq!((r.package(), alias(&edge)), (None, None));
        // Where Windows keeps those that stand for a program from the Store, each says for which.
        let all: Vec<_> = std::fs::read_dir(wf_base::files::local().join("Microsoft\\WindowsApps")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "exe")).collect();
        eprintln!("{} of {} say what they stand for", all.iter().filter(|p| is_alias(p)).count(), all.len());
        assert!(all.iter().filter_map(|p| alias(p)).all(|a| a.split('_').count() == 2 && a.is_ascii()));
        // For as long as it is looked at nothing can be put there, not even for a moment.
        let third = at.join("third.exe");
        std::fs::copy(me(), &third).unwrap();
        let mut p = start(&third, "rest");
        let r = Running::with(p.id()).unwrap();
        let h = held(&r).unwrap();
        assert!(std::fs::rename(&third, at.join("moved.exe")).is_err() && std::fs::rename(&at, at.with_extension("moved")).is_err() && std::fs::remove_file(&third).is_err());
        drop(h);
        std::fs::rename(&third, at.join("moved.exe")).unwrap();
        let _ = (p.kill(), p.wait());
    }

    #[test]
    fn a_key_counts_inside_of_the_family_for_one_at_a_time() {
        let _one = alone();
        let (door, asked) = app();
        let (key, here) = (door.key_for("talk 7"), crate::home().to_path_buf());
        let args: Vec<String> = ARGS.map(String::from).into();
        let family = |program: &Path, what: &str| Child::start(&How { env: &[(DO.into(), Some(what.into()))], family: true, ..How::new(program, &args, &here) }).unwrap();
        let one = family(&me(), &format!("call {key}"));
        let c = next(&asked);
        assert_eq!((c.from.ours.as_deref(), c.from.mark.as_deref()), (Some("talk 7"), None));
        // A second one takes its place, and what the first asked for is stopped.
        let two = family(&me(), &format!("call {key}"));
        let d = next(&asked);
        assert_eq!(d.from.ours.as_deref(), Some("talk 7"));
        assert!(!c.stop.rest(Duration::from_secs(2)) && !d.stop.is_set());
        // Taken away: that is over too, and the key is good for nobody.
        door.take_away(&key);
        assert!(!d.stop.rest(Duration::from_secs(2)));
        drop((one, two, c, d));
        let three = family(&me(), &format!("call {key}"));
        assert_eq!(next(&asked).from.ours, None);
        drop(three);
        ends(door);
    }
    fn ends(d: Door) { let t = std::time::Instant::now(); drop(d); assert!(t.elapsed() < Duration::from_millis(900), "a thread of the door did not end: {:?}", t.elapsed()); }

    /// Looks at what is really here: `cargo test -p wf-door --lib -- --ignored --nocapture what_is_told`
    #[test]
    #[ignore]
    fn what_is_told_of_programs_that_run() {
        let mut seen = Vec::<PathBuf>::new();
        for pid in (4..200_000u32).step_by(4) {
            let Some(r) = Running::with(pid) else { continue };
            let stem = r.file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            if seen.contains(&r.file) || !["claude", "code", "cursor", "codex", "chatgpt", "node", "pwsh", "msedge", "chrome", "windowsterminal", "bash", "windfall", "explorer", "copilot", "antigravity", "python"].iter().any(|n| stem.starts_with(n)) { continue; }
            seen.push(r.file.clone());
            let v = version(&r.file);
            let t = std::time::Instant::now();
            let c = told(&r, held(&r), v.clone(), false);
            let first = t.elapsed();
            let t = std::time::Instant::now();
            told(&r, held(&r), v.clone(), false);
            eprintln!("{stem}: host {} product {:?} first name {:?} signer {:?} package {:?}\n    mark {:?}; {} MB, first {first:?}, again {:?}", is_host(&r.file, &v), v.product, v.first_name, c.signer, r.package().is_some(), c.mark.map(|m| m.chars().take(60).collect::<String>()), std::fs::metadata(&r.file).map_or(0, |m| m.len() >> 20), t.elapsed());
        }
    }
}
