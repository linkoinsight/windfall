//! The clipboard: read, set, and borrowed for a paste so that nobody notices. What was there comes back whole, or it is not borrowed at all.
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use wf_base::{stop::Stop, text::{from_wide, wide}};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{DeleteEnhMetaFile, GetEnhMetaFileBits, HENHMETAFILE, SetEnhMetaFileBits};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const TEXT: u32 = 13;
const DIB: u32 = 8;
const DIB5: u32 = 17;
const FILES: u32 = 15;
const METAFILE: u32 = 14;

fn format(name: PCWSTR) -> u32 { unsafe { RegisterClipboardFormatW(name) } }
/// Whoever sets one of these does not want it read by programs that watch the clipboard: password managers do. All hold the number 0.
fn marks() -> [u32; 3] { static M: OnceLock<[u32; 3]> = OnceLock::new(); *M.get_or_init(|| [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")].map(format)) }
fn name_of(f: u32) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClipboardFormatNameW(f, &mut b) }; from_wide(&b[..n.max(0) as usize]) }
/// Changes each time anybody puts something there.
pub fn turn() -> u32 { unsafe { GetClipboardSequenceNumber() } }

/// The clipboard while it is ours to read or fill. One program has it at a time, mostly for less than a millisecond.
struct Open;
impl Drop for Open { fn drop(&mut self) { let _ = unsafe { CloseClipboard() }; } }
fn open(by: Option<HWND>, stop: &Stop) -> Option<Open> { stop.until(Duration::from_millis(400), || unsafe { OpenClipboard(by) }.is_ok().then_some(Open)) }

/// The bytes of a format. Windows keeps the memory, and it is only there while the clipboard is open.
fn bytes(f: u32, _o: &Open) -> Option<Vec<u8>> {
    let h = unsafe { GetClipboardData(f) }.ok()?;
    if f == METAFILE {
        let m = HENHMETAFILE(h.0);
        let mut b = vec![0u8; unsafe { GetEnhMetaFileBits(m, None) } as usize];
        return (!b.is_empty() && unsafe { GetEnhMetaFileBits(m, Some(&mut b)) } as usize == b.len()).then_some(b);
    }
    let g = HGLOBAL(h.0);
    let n = unsafe { GlobalSize(g) };
    let p = unsafe { GlobalLock(g) };
    if p.is_null() { return None; }
    // SAFETY: the block is locked and n bytes long, as Windows says itself.
    let b = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) }.to_vec();
    let _ = unsafe { GlobalUnlock(g) };
    Some(b)
}
fn put(f: u32, b: &[u8], _o: &Open) -> bool {
    if f == METAFILE {
        let m = unsafe { SetEnhMetaFileBits(b) };
        if m.is_invalid() { return false; }
        let ok = unsafe { SetClipboardData(f, Some(HANDLE(m.0))) }.is_ok();
        if !ok { let _ = unsafe { DeleteEnhMetaFile(Some(m)) }; }
        return ok;
    }
    let Ok(g) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, b.len().max(1)) }) else { return false };
    let p = unsafe { GlobalLock(g) };
    if p.is_null() { let _ = unsafe { GlobalFree(Some(g)) }; return false; }
    // SAFETY: a new block of at least that many bytes, locked, and nobody else knows of it yet.
    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), p.cast::<u8>(), b.len()) };
    let _ = unsafe { GlobalUnlock(g) };
    // Given to Windows, it is Windows' to free.
    let ok = unsafe { SetClipboardData(f, Some(HANDLE(g.0))) }.is_ok();
    if !ok { let _ = unsafe { GlobalFree(Some(g)) }; }
    ok
}
/// Not to stand in the person's history, nor on their other computers. The first of the marks would keep us from reading it too.
fn no_history(o: &Open) { for m in &marks()[1..] { put(*m, &[0; 4], o); } }
fn text_bytes(t: &str) -> Vec<u8> { wide(t).iter().flat_map(|u| u.to_le_bytes()).collect() }

/// The text on it. None when there is none, and when whoever put it there has marked it as not for others: a password.
pub fn text(stop: &Stop) -> Option<String> {
    if unsafe { IsClipboardFormatAvailable(TEXT) }.is_err() { return None; }
    let hidden = [marks()[0], format(w!("Clipboard Viewer Ignore"))].iter().any(|f| unsafe { IsClipboardFormatAvailable(*f) }.is_ok());
    if hidden { return None; }
    let o = open(None, stop)?;
    let b = bytes(TEXT, &o)?;
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    Some(from_wide(&units))
}
/// As if the person had copied it: it is in their history too.
pub fn set(t: &str, stop: &Stop) -> bool { open(None, stop).is_some_and(|o| unsafe { EmptyClipboard() }.is_ok() && put(TEXT, &text_bytes(t), &o)) }

/// Which formats have to be kept so that Windows can make all the others of them. None when something there cannot be copied: half of what
/// was copied is not what was copied.
fn worth(all: &[(u32, String)]) -> Option<Vec<u32>> {
    let has = |f: u32| all.iter().any(|(x, _)| *x == f);
    let mut out = Vec::new();
    for (f, name) in all {
        match *f {
            // Made by Windows of the text, of the picture and of the drawing.
            1 | 7 | 16 if has(TEXT) => {}
            2 | 9 if has(DIB) || has(DIB5) => {}
            // The first of the two is the one that was put there.
            DIB | DIB5 if out.contains(&DIB) || out.contains(&DIB5) => {}
            3 if has(METAFILE) => {}
            2 | 3 | 9 | 0x80..=0x8E | 0x200..=0x3FF => return None,
            f if marks().contains(&f) => {}
            f if f >= 0xC000 => match name.as_str() {
                // Mean something only to the program that put them there, or to OLE while it lives.
                "DataObject" | "Ole Private Data" | "Object Descriptor" | "Link Source" | "Link Source Descriptor" | "Embed Source" | "Embedded Object" | "Native" | "OwnerLink" | "System.String" => {}
                // Files that are nowhere yet (an attachment, a file on another computer): only whoever copied them can hand them over.
                "FileGroupDescriptorW" | "FileGroupDescriptor" | "FileContents" => if !has(FILES) { return None; },
                _ => out.push(f),
            },
            f => out.push(f),
        }
    }
    Some(out)
}

type Kept = Vec<(u32, Vec<u8>)>;
fn keep(o: &Open) -> Option<Kept> {
    let mut all = Vec::new();
    let mut f = 0;
    loop { f = unsafe { EnumClipboardFormats(f) }; if f == 0 || all.len() > 200 { break; } all.push((f, if f >= 0xC000 { name_of(f) } else { String::new() })); }
    let mut out = Vec::new();
    let mut size = 0;
    for f in worth(&all)? {
        // A format of a program's own that it cannot make after all is no loss. One of Windows' is.
        match bytes(f, o) { Some(b) => { size += b.len(); out.push((f, b)); } None if f >= 0xC000 => {} None => return None }
        if size > 400 << 20 { return None; }
    }
    (all.is_empty() || !out.is_empty()).then_some(out)
}

/// Our text on the clipboard, given only when somebody asks for it: so it is known that it was fetched, and what was there can go back at once.
pub struct Loan { fetched: Receiver<()>, back: Option<std::thread::JoinHandle<()>>, thread: u32, was_fetched: bool }
impl Loan {
    /// Waits until a program has fetched the text.
    pub fn is_fetched(&mut self, most: Duration, stop: &Stop) -> bool { if !self.was_fetched { self.was_fetched = stop.until(most, || self.fetched.try_recv().ok()).is_some(); } self.was_fetched }
}
impl Drop for Loan {
    /// What was there is put back, unless somebody has copied something since: then that is theirs, and stays.
    fn drop(&mut self) { let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }; if let Some(t) = self.back.take() { let until = std::time::Instant::now(); while !t.is_finished() && until.elapsed() < Duration::from_millis(700) { wf_base::stop::rest(Duration::from_millis(1)); } } }
}

struct Lent { text: Vec<u8>, tell: std::sync::mpsc::Sender<()> }
thread_local! { static LENT: std::cell::RefCell<Option<Lent>> = const { std::cell::RefCell::new(None) }; }
unsafe extern "system" fn lender(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // The clipboard is already open for whoever asks. It must not be opened here.
        WM_RENDERFORMAT if wp.0 as u32 == TEXT => { LENT.with(|x| if let Some(x) = &*x.borrow() { put(TEXT, &x.text, &std::mem::ManuallyDrop::new(Open)); let _ = x.tell.send(()); }); LRESULT(0) }
        _ => unsafe { DefWindowProcW(h, m, wp, l) },
    }
}

/// None when the clipboard is in use, or holds what could not be put back. It is then as it was.
/// `whole` is for a window that shows another computer: what carries the clipboard there is one of the programs that watch it, and it comes for the text
/// when it likes. So the text is there at once and may be seen, and nobody says when it was fetched.
pub fn borrow(t: &str, whole: bool, stop: &Stop) -> Option<Loan> {
    // Lent already, by another of us: what is on it now is not the person's, and has to go back first.
    let is_ours = || unsafe { GetClipboardOwner() }.is_ok_and(|o| { let mut b = [0u16; 32]; let n = unsafe { GetClassNameW(o, &mut b) }; from_wide(&b[..n.clamp(0, 32) as usize]) == "wf-clipboard" });
    stop.until(Duration::from_millis(1500), || (!is_ours()).then_some(()))?;
    // Who copied last may have to hand it over now. If it hangs, everybody who wants the clipboard would hang with it.
    if let Ok(o) = unsafe { GetClipboardOwner() } && !o.is_invalid() && unsafe { SendMessageTimeoutW(o, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None) }.0 == 0 { return None; }
    let (ok, is_ok) = channel::<Option<u32>>();
    let (tell, fetched) = channel::<()>();
    let (lent, stop2) = (Lent { text: text_bytes(t), tell }, stop.clone());
    let back = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
        let class = w!("wf-clipboard");
        // SAFETY: a window nobody sees, of a class of our own, used by this thread alone.
        let win = unsafe {
            let here: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(lender), hInstance: here, lpszClassName: class, ..Default::default() });
            CreateWindowExW(WINDOW_EX_STYLE(0), class, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(here), None)
        };
        let Ok(win) = win else { let _ = ok.send(None); return };
        LENT.with(|x| *x.borrow_mut() = Some(lent));
        let kept = (|| {
            let o = open(Some(win), &stop2)?;
            let kept = keep(&o)?;
            let hidden = unsafe { IsClipboardFormatAvailable(marks()[0]) }.is_ok();
            unsafe { EmptyClipboard() }.ok()?;
            if whole {
                no_history(&o);
                if !LENT.with(|x| x.borrow().as_ref().is_some_and(|l| put(TEXT, &l.text, &o))) { return None; }
                return Some((kept, hidden));
            }
            for m in marks() { put(m, &[0; 4], &o); }
            // No data yet: whoever wants it asks this window for it. The answer is an empty handle, which the crate takes for a failure.
            let _ = unsafe { SetClipboardData(TEXT, None) };
            Some((kept, hidden))
        })();
        let Some((kept, hidden)) = kept else { let _ = unsafe { DestroyWindow(win) }; let _ = ok.send(None); return };
        let ours = turn();
        if ok.send(Some(unsafe { windows::Win32::System::Threading::GetCurrentThreadId() })).is_ok() {
            let mut m = MSG::default();
            while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 { unsafe { DispatchMessageW(&m) }; }
        }
        // Handing over the text counts as a change of its own on some versions of Windows, but the owner stays the same.
        // Looked at with the clipboard in hand: whatever the person copies before that is theirs and stays, and after it nobody can.
        if let Some(o) = open(Some(win), &Stop::new()) && (turn() == ours || unsafe { GetClipboardOwner() }.is_ok_and(|o| o == win)) && unsafe { EmptyClipboard() }.is_ok() {
            for (f, b) in &kept { put(*f, b, &o); }
            // They did not copy it just now, so it is not to stand in their history once more.
            if !kept.is_empty() { no_history(&o); if hidden { put(marks()[0], &[0; 4], &o); } }
        }
        let _ = unsafe { DestroyWindow(win) };
    }).ok()?;
    let thread = is_ok.recv_timeout(Duration::from_millis(1500)).ok().flatten()?;
    Some(Loan { fetched, back: Some(back), thread, was_fetched: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(all: &[(u32, &str)]) -> Option<Vec<u32>> { worth(&all.iter().map(|(f, n)| (*f, n.to_string())).collect::<Vec<_>>()) }
    #[test]
    fn what_has_to_be_kept() {
        assert_eq!(f(&[(13, ""), (16, ""), (1, ""), (7, "")]), Some(vec![13]));
        assert_eq!(f(&[(49161, "DataObject"), (49500, "HTML Format"), (13, ""), (1, "")]), Some(vec![49500, 13]));
        assert_eq!(f(&[(2, ""), (8, ""), (17, "")]), Some(vec![8]));
        assert_eq!(f(&[(17, ""), (8, ""), (2, "")]), Some(vec![17]));
        assert_eq!(f(&[(15, ""), (49700, "FileGroupDescriptorW")]), Some(vec![15]));
        assert_eq!(f(&[(49700, "FileGroupDescriptorW"), (49701, "FileContents")]), None, "files that are nowhere yet");
        assert_eq!((f(&[(0x81, "")]), f(&[(13, ""), (0x205, "")]), f(&[])), (None, None, Some(vec![])));
    }
}
