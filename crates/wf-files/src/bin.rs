//! The recycle bin, asked in Windows' own way and without a word to the person. What Windows would delete for good instead is not touched.
use crate::disk::{self, Key};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::{E_ABORT, E_FAIL};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, PCWSTR, Ref, Result};

/// Where it went, in the order they were asked for. `Err` None: there is no bin for it, and it is still where it was.
pub(crate) type Went = std::result::Result<PathBuf, Option<std::io::Error>>;
struct Ask { paths: Vec<PathBuf>, stop: Stop, give: SyncSender<Vec<Went>> }

type Seen = Arc<Mutex<Vec<(PathBuf, Went)>>>;
struct Sink { seen: Seen, stop: Stop }
windows::core::implement_decl! { impl Sink as Sink_Impl: [IFileOperationProgressSink] }
fn path_of(i: Ref<IShellItem>) -> Option<PathBuf> {
    let p = unsafe { i.as_ref()?.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s.map(PathBuf::from)
}
impl Sink { fn tell(&self, p: Option<PathBuf>, went: Went) { if let (Some(p), Ok(mut s)) = (p, self.seen.lock()) { s.push((p, went)); } } }
impl IFileOperationProgressSink_Impl for Sink_Impl {
    /// The one place where it can be seen that it would be deleted for good, before it is.
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        if self.stop.is_set() { return Err(E_ABORT.into()); }
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 { return Ok(()); }
        self.tell(path_of(item), Err(None));
        Err(E_ABORT.into())
    }
    fn PostDeleteItem(&self, _: u32, item: Ref<IShellItem>, how: HRESULT, now: Ref<IShellItem>) -> Result<()> {
        let went = if how.is_err() { Err(Some(disk::error(how.into()))) } else { path_of(now).ok_or_else(|| Some(disk::error(E_FAIL.into()))) };
        self.tell(path_of(item), went);
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { if self.stop.is_set() { Err(E_ABORT.into()) } else { Ok(()) } }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}

fn send(paths: &[PathBuf], stop: &Stop) -> Vec<Went> {
    let seen: Seen = Arc::default();
    let all = || -> Result<()> {
        let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }?;
        // Without the last, "page.htm" would take the folder "page_files" along.
        unsafe { op.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE | FOF_NO_CONNECTED_ELEMENTS) }?;
        let sink: IFileOperationProgressSink = Sink { seen: seen.clone(), stop: stop.clone() }.into();
        for p in paths {
            // The shell takes no path that is marked as long.
            let w = disk::unmarked(p);
            let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }?;
            unsafe { op.DeleteItem(&item, &sink) }?;
        }
        unsafe { op.PerformOperations() }
    };
    let done = all();
    let seen = std::mem::take(&mut *seen.lock().unwrap_or_else(|e| e.into_inner()));
    let mut by_path: std::collections::HashMap<String, Went> = seen.into_iter().map(|(p, w)| (disk::fold(&p), w)).collect();
    paths.iter().map(|p| match by_path.remove(&disk::fold(p)) {
        Some(w) => w,
        None if disk::at(p).is_ok_and(|f| f.is_some()) => Err(Some(match &done { Err(e) if !stop.is_set() && e.code() != E_ABORT => disk::error(e.clone()), _ => disk::stopped() })),
        // It is gone, and nobody was told where to: looked for by the one who asked.
        None => Ok(PathBuf::new()),
    }).collect()
}

/// Windows wants this done on a thread of its own kind. It is kept, for the first time costs the most.
fn asker() -> Sender<Ask> {
    let (give, take): (Sender<Ask>, Receiver<Ask>) = channel();
    let _ = std::thread::Builder::new().name("files-bin".into()).spawn(move || {
        let is_in = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        while let Ok(a) = take.recv() { let _ = a.give.send(send(&a.paths, &a.stop)); }
        if is_in { unsafe { CoUninitialize() }; }
    });
    give
}
/// How much the bin of this disk holds at most. What is larger Windows deletes for good, and its look before it does (PreDeleteItem) says nothing of
/// it; being asked to warn, it opens a dialog. So it is worked out here: what the person has set, and else what Windows takes by itself.
fn room(p: &Path) -> Option<u64> {
    let w = disk::unmarked(p);
    let (mut top, mut name) = ([0u16; 512], [0u16; 64]);
    unsafe { GetVolumePathNameW(PCWSTR(w.as_ptr()), &mut top) }.ok()?;
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(top.as_ptr()), &mut name) }.ok()?;
    let name = wf_base::text::from_wide(&name);
    let id = name.get(name.find('{')?..=name.find('}')?)?;
    let number = |key: &str, name: &str| crate::registry::registry(key, Some(name)).ok().and_then(|v| v.first()?.1.num());
    if ["HKCU", "HKLM"].iter().any(|r| number(&format!(r"{r}\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer"), "NoRecycleFiles").is_some_and(|n| n != 0.0)) { return Some(0); }
    let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
    if number(&key, "NukeOnDelete").is_some_and(|n| n != 0.0) { return Some(0); }
    if let Some(n) = number(&key, "MaxCapacity") { return Some((n.max(0.0) as u64) << 20); }
    let mut all = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(top.as_ptr()), None, Some(&mut all), None) }.ok()?;
    let first = all.min(40 << 30);
    Some(first / 10 + (all - first) / 20)
}
/// Which of them there is room for. Together not more than half of it, for what was put there first goes when it is full.
fn fits(paths: &[PathBuf], stop: &Stop) -> Vec<bool> {
    static SENT: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
    let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut rooms: Vec<(u32, u64)> = Vec::new();
    paths.iter().map(|p| {
        let Ok(Some(f)) = disk::at(p) else { return true };
        let size = if f.is_folder && !f.is_link { match disk::all_in(p, 200_000, stop) { Ok(Some(all)) => all.iter().map(|i| i.size.max(0) as u64).fold(0, u64::saturating_add), _ => return false } } else { f.size.max(0) as u64 };
        let drive = f.key.drive;
        let room = match rooms.iter().find(|r| r.0 == drive) { Some(r) => r.1, None => { let r = room(p).unwrap_or(0); rooms.push((drive, r)); r } };
        let i = sent.iter().position(|s| s.0 == drive).unwrap_or_else(|| { sent.push((drive, 0)); sent.len() - 1 });
        let is_so = room > 0 && sent[i].1.saturating_add(size) <= room / 2;
        if is_so { sent[i].1 += size; }
        is_so
    }).collect()
}
/// To the recycle bin, as one thing. Comes back within 20 ms of a stop; then what is not told of has to be looked for.
pub(crate) fn put(paths: &[PathBuf], stop: &Stop) -> Vec<Went> {
    if paths.is_empty() { return Vec::new(); }
    // The bin of the one who works at this computer is not filled with what tests throw away.
    #[cfg(test)]
    if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() || paths.iter().any(|p| disk::is_other(p)) { return paths.iter().map(|_| Err(None)).collect(); }
    let fit = fits(paths, stop);
    if fit.contains(&false) {
        let some: Vec<PathBuf> = paths.iter().zip(&fit).filter(|(_, f)| **f).map(|(p, _)| p.clone()).collect();
        let mut went = put_now(&some, stop).into_iter();
        return fit.iter().map(|f| if *f { went.next().unwrap_or(Err(None)) } else { Err(None) }).collect();
    }
    put_now(paths, stop)
}
fn put_now(paths: &[PathBuf], stop: &Stop) -> Vec<Went> {
    static ASKER: Mutex<Option<Sender<Ask>>> = Mutex::new(None);
    if paths.is_empty() { return Vec::new(); }
    let (give, take) = sync_channel(1);
    let ask = Ask { paths: paths.to_vec(), stop: stop.clone(), give };
    {
        let mut a = ASKER.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(back) = a.get_or_insert_with(asker).send(ask) { let new = asker(); let _ = new.send(back.0); *a = Some(new); }
    }
    let until = Instant::now() + Duration::from_secs(60) + Duration::from_millis(50) * paths.len() as u32;
    let lost = |why: fn() -> std::io::Error| paths.iter().map(|p| if disk::at(p).is_ok_and(|f| f.is_some()) { Err(Some(why())) } else { Ok(PathBuf::new()) }).collect();
    let mut stopped_at = None;
    loop {
        match take.recv_timeout(Duration::from_millis(4)) { Ok(v) => return v, Err(RecvTimeoutError::Disconnected) => return lost(|| disk::error(E_FAIL.into())), Err(_) => {} }
        if stop.is_set() && stopped_at.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(12) || Instant::now() > until {
            // It hangs on something: the next one gets a new thread.
            *ASKER.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return if stop.is_set() { lost(disk::stopped) } else { lost(|| std::io::Error::from_raw_os_error(1460)) };
        }
    }
}

/// The folder that is the bin of this disk for this person.
fn folders(of: &Path) -> Vec<PathBuf> {
    let s = of.to_string_lossy();
    let Some(drive) = s.get(..2).filter(|d| d.ends_with(':')) else { return Vec::new() };
    let top = PathBuf::from(format!("{drive}\\$Recycle.Bin"));
    // One for each person; the others cannot be looked into.
    std::fs::read_dir(disk::raw(&top)).map(|d| d.filter_map(|e| e.ok()).map(|e| top.join(e.file_name())).collect()).unwrap_or_default()
}
/// Something that went there without anybody being told as what: known by its number.
pub(crate) fn find(was: &Path, key: Key) -> Option<PathBuf> {
    for f in folders(was) {
        let mut hit = None;
        let ext = was.extension().map(|e| e.to_string_lossy().to_lowercase());
        let _ = disk::lines(&f, &mut Vec::new(), &mut |l| {
            let p = f.join(String::from_utf16_lossy(l.name));
            let is_so = String::from_utf16_lossy(l.name).starts_with("$R") && p.extension().map(|e| e.to_string_lossy().to_lowercase()) == ext && disk::at(&p).is_ok_and(|a| a.is_some_and(|a| a.key == key));
            if is_so { hit = Some(p); }
            hit.is_none()
        });
        if hit.is_some() { return hit; }
    }
    None
}
/// It has been taken out again: Windows' note of where it came from goes too.
pub(crate) fn is_out(now: &Path) {
    if let Some(n) = now.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| n.starts_with("$R") && crate::notes::is_in_bin(now)) { let _ = disk::delete(&now.with_file_name(format!("$I{}", &n[2..]))); }
}
/// Explorer does not always see for itself what has come back: with 45 files at once the desktop went on looking empty. So it is told to look.
pub(crate) fn look_again<'a>(folders: impl Iterator<Item = &'a Path>) {
    let mut told = std::collections::HashSet::new();
    for f in folders { if told.insert(disk::fold(f)) { let w = disk::unmarked(f); unsafe { SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW, Some(w.as_ptr().cast()), None) }; } }
    // The desktop only listens to its own name, which is the empty one.
    if !told.is_empty() { let desk = [0u16; 1]; unsafe { SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_IDLIST, Some(desk.as_ptr().cast()), None) }; }
}
