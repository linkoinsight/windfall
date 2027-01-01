//! The few things the app asks of Windows itself.
use wf_base::text::wide;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

/// As if the person had opened it. Beside, since the program that opens it may take its time.
pub fn open(what: &str) {
    let what = wide(what);
    std::thread::spawn(move || {
        // SAFETY: both texts end with a zero and live until the call is over.
        let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), PCWSTR(what.as_ptr()), None, None, SW_SHOWNORMAL) };
        // Windows gives a number above 32 when it went well.
        if r.0 as usize <= 32 { wf_base::log::note("shell", format!("not opened: {}", r.0 as usize)); }
    });
}
/// Text on the clipboard, for them to paste. False when another program holds it. Waits a little, so not on the owner's thread.
pub fn to_clipboard(t: &str) -> bool {
    let t = wide(t);
    // SAFETY: the memory is ours until Windows has taken it, and it is as long as what is copied into it.
    unsafe {
        if !(0..20).any(|i| { if i > 0 { std::thread::sleep(std::time::Duration::from_millis(25)); } OpenClipboard(None).is_ok() }) { return false; }
        let is_done = (|| {
            EmptyClipboard().ok()?;
            let m = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2).ok()?;
            let to = GlobalLock(m).cast::<u16>();
            if to.is_null() { return None; }
            std::ptr::copy_nonoverlapping(t.as_ptr(), to, t.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0))).ok()
        })().is_some();
        let _ = CloseClipboard();
        is_done
    }
}
/// The sound the person has chosen for reminders.
// SAFETY: it is a name, and no sound out of our memory, that would have to stay while it is played.
pub fn ring_out() { let _ = unsafe { PlaySoundW(windows::core::w!("Notification.Reminder"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) }; }
