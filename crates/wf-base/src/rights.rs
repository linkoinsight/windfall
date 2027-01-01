//! Who sits here, and what only they may open. A pipe has a name that every program on the computer can see, and without this Windows lets everybody
//! read from it.
use crate::text::{from_wide, wide};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, PWSTR, Result};

/// The signed-in person, by the number Windows has for them.
pub fn person() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: Windows writes one handle into `token`. It is ours alone from then on, so it may be owned and closed.
    let token = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?; OwnedHandle::from_raw_handle(token.0) };
    // As large as the largest there is, and aligned for the pointer it begins with.
    let (mut b, mut n) = ([0usize; 32], 0);
    let mut sid = PWSTR::null();
    // SAFETY: the room is `b` and its size goes with it. What Windows has written there is a TOKEN_USER, and the SID it points to lies in `b` too, which lives
    // until the end. `sid` is a text with a zero at its end that belongs to us: read once, let go of once.
    unsafe {
        GetTokenInformation(HANDLE(token.as_raw_handle()), TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n)?;
        ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut sid)?;
        let who = from_wide(sid.as_wide());
        LocalFree(Some(HLOCAL(sid.0.cast())));
        Ok(who)
    }
}

/// That person and nobody else, and nobody who is trusted less than we are (what a browser or a reader of documents has shut in).
pub struct OnlyMe(SECURITY_ATTRIBUTES);
impl OnlyMe {
    pub fn new() -> Result<OnlyMe> {
        // GA: everything, for this one person; P: nothing comes from elsewhere. NWNR: no writing and no reading from below ME, a program of the usual kind.
        let (all, mut d) = (wide(&format!("D:P(A;;GA;;;{})S:(ML;;NWNR;;;ME)", person()?)), PSECURITY_DESCRIPTOR::default());
        // SAFETY: the text ends with a zero. What comes back is a piece of memory of its own, which `Drop` lets go of.
        unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(all.as_ptr()), SDDL_REVISION_1, &mut d, None) }?;
        Ok(OnlyMe(SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() }))
    }
    /// For whatever is made with it. What it points to is there as long as this is.
    pub fn attributes(&self) -> &SECURITY_ATTRIBUTES { &self.0 }
}
// SAFETY: made in `new` by a function that says it is to be let go of like this, and nobody else has it.
impl Drop for OnlyMe { fn drop(&mut self) { unsafe { LocalFree(Some(HLOCAL(self.0.lpSecurityDescriptor))) }; } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE};
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{DuplicateTokenEx, ImpersonateLoggedOnUser, PSID, RevertToSelf, SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_MANDATORY_LABEL, TokenImpersonation, TokenIntegrityLevel};
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::*;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    fn a_pipe(name: &str, only: Option<&OnlyMe>) -> OwnedHandle {
        let path = wide(name);
        // SAFETY: `path` and `only` live longer than the call, and the handle is ours.
        unsafe { let h = CreateNamedPipeW(PCWSTR(path.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, only.map(|o| o.attributes() as *const _)); assert!(!h.is_invalid()); OwnedHandle::from_raw_handle(h.0) }
    }
    fn open(name: &str, how: u32) -> Result<()> {
        let path = wide(name);
        // SAFETY: `path` lives longer than the call, and the handle is ours.
        unsafe { CreateFileW(PCWSTR(path.as_ptr()), how, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).map(|h| drop(OwnedHandle::from_raw_handle(h.0))) }
    }
    /// As a program is that a browser has shut in: the same person, but of low trust. On a thread of its own, which ends with it.
    fn trusted_less<T: Send>(work: impl FnOnce() -> T + Send) -> T {
        std::thread::scope(|s| s.spawn(|| {
            let (mut mine, mut low, mut sid, text) = (HANDLE::default(), HANDLE::default(), PSID::default(), wide("S-1-16-4096"));
            // SAFETY: every pointer is to something in here that lives until the end. Both handles are ours, and closed once; the number is let go of once.
            unsafe {
                OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE | TOKEN_QUERY, &mut mine).unwrap();
                let mine = OwnedHandle::from_raw_handle(mine.0);
                DuplicateTokenEx(HANDLE(mine.as_raw_handle()), TOKEN_QUERY | TOKEN_IMPERSONATE | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT, None, SecurityImpersonation, TokenImpersonation, &mut low).unwrap();
                let low = OwnedHandle::from_raw_handle(low.0);
                ConvertStringSidToSidW(PCWSTR(text.as_ptr()), &mut sid).unwrap();
                // 0x20: SE_GROUP_INTEGRITY.
                let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0x20 } };
                let r = SetTokenInformation(HANDLE(low.as_raw_handle()), TokenIntegrityLevel, (&raw const label).cast(), size_of_val(&label) as u32);
                LocalFree(Some(HLOCAL(sid.0)));
                r.unwrap();
                ImpersonateLoggedOnUser(HANDLE(low.as_raw_handle())).unwrap();
            }
            let t = work();
            // SAFETY: it only gives this thread its own rights again.
            unsafe { RevertToSelf() }.unwrap();
            t
        }).join().unwrap())
    }

    /// The first half is what Windows does by itself, and what `OnlyMe` is there against.
    #[test]
    fn who_is_trusted_less_may_not_even_read() {
        let (any, only) = (format!(r"\\.\pipe\windfall-test-{}-any", std::process::id()), format!(r"\\.\pipe\windfall-test-{}-only", std::process::id()));
        let _any = a_pipe(&any, None);
        trusted_less(|| open(&any, GENERIC_READ.0)).unwrap();
        let mine = OnlyMe::new().unwrap();
        let _only = a_pipe(&only, Some(&mine));
        for how in [GENERIC_READ.0, GENERIC_WRITE.0, GENERIC_READ.0 | GENERIC_WRITE.0] { assert_eq!(trusted_less(|| open(&only, how)).unwrap_err().code(), ERROR_ACCESS_DENIED.to_hresult(), "{how:x}"); }
        // It was free all the time: we ourselves are let in.
        open(&only, GENERIC_READ.0 | GENERIC_WRITE.0).unwrap();
    }

    /// As `wf-files` waits for its PowerShell: a program that we start is this person too, and is let in.
    #[test]
    fn who_we_start_is_let_in() {
        assert!(person().unwrap().starts_with("S-1-5-"));
        let name = format!("windfall-test-{}-rights", std::process::id());
        let mine = OnlyMe::new().unwrap();
        let pipe = a_pipe(&format!(r"\\.\pipe\{name}"), Some(&mine));
        let say = format!("$p = New-Object IO.Pipes.NamedPipeClientStream '.', '{name}', 'In'; $p.Connect(10000); 'in'");
        let r = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &say]).creation_flags(CREATE_NO_WINDOW.0).stdin(std::process::Stdio::null()).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&r.stdout).trim(), "in", "{}", String::from_utf8_lossy(&r.stderr));
        drop(pipe);
    }
}
