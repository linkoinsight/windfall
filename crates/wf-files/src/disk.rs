//! Files as Windows knows them: by their number, so that one is known again wherever it has been moved to. Nothing here opens what is in a
//! file unless its name says so, for that would fetch it from the cloud.
use std::ffi::{OsString, c_void};
use std::fs::{File, OpenOptions};
use std::io::{Error, Result};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use wf_base::stop::Stop;
use windows::Wdk::Storage::FileSystem::{FILE_INFORMATION_CLASS, NtQueryInformationFile};
use windows::Win32::Foundation::{CloseHandle, ERROR_CLOUD_FILE_NOT_UNDER_SYNC_ROOT, HANDLE};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelSynchronousIo, DeviceIoControl, IO_STATUS_BLOCK};
use windows::Win32::System::Ioctl::{FSCTL_GET_REPARSE_POINT, FSCTL_SET_REPARSE_POINT};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Threading::*;
use windows::core::{HRESULT, PCWSTR, PWSTR, s, w};

/// Offline, or comes from the cloud when it is opened or read.
const AWAY: u32 = FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;
const BACKSLASH: u16 = b'\\' as u16;

/// With the mark that lets a path be longer than 260 characters and end in a dot. For Windows only: never shown, never written down.
pub(crate) fn raw(p: &Path) -> PathBuf {
    let w: Vec<u16> = p.as_os_str().encode_wide().map(|c| if c == b'/' as u16 { BACKSLASH } else { c }).collect();
    let at = |i: usize| w.get(i).copied().unwrap_or(0);
    let mark = |s: &str, rest: &[u16]| PathBuf::from(OsString::from_wide(&s.encode_utf16().chain(rest.iter().copied()).collect::<Vec<_>>()));
    if at(0) == BACKSLASH && at(1) == BACKSLASH { if matches!(at(2), 0x3F | 0x2E) && at(3) == BACKSLASH { PathBuf::from(OsString::from_wide(&w)) } else { mark(r"\\?\UNC\", w.get(2..).unwrap_or(&[])) } }
    else if at(1) == b':' as u16 { mark(r"\\?\", &w) } else { PathBuf::from(OsString::from_wide(&w)) }
}
/// The other way: as people write it.
pub(crate) fn plain(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if let Some(r) = s.strip_prefix(r"\\?\UNC\") { PathBuf::from(format!(r"\\{r}")) } else if let Some(r) = s.strip_prefix(r"\\?\") { PathBuf::from(r) } else { p.into() }
}
/// For Windows' own calls: marked, and with an end.
pub(crate) fn wide(p: &Path) -> Vec<u16> { raw(p).as_os_str().encode_wide().chain([0]).collect() }
/// For the shell, which does not know the mark.
pub(crate) fn unmarked(p: &Path) -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() }
pub(crate) fn error(e: windows::core::Error) -> Error { let h = e.code().0 as u32; Error::from_raw_os_error(if h >> 16 == 0x8007 { h & 0xFFFF } else { h } as i32) }
pub(crate) fn code(e: &Error) -> u32 { e.raw_os_error().unwrap_or(0) as u32 }

/// The same place for Windows, which takes "Photos" and "photos" for one.
pub(crate) fn same(a: &Path, b: &Path) -> bool { let (a, b): (Vec<u16>, Vec<u16>) = (a.as_os_str().encode_wide().collect(), b.as_os_str().encode_wide().collect()); (unsafe { CompareStringOrdinal(&a, &b, true) }) == CSTR_EQUAL }
/// Itself, or somewhere below it.
pub(crate) fn is_in(path: &Path, folder: &Path) -> bool {
    let (p, f): (Vec<u16>, Vec<u16>) = (path.as_os_str().encode_wide().collect(), folder.as_os_str().encode_wide().collect());
    let f = f.strip_suffix(&[BACKSLASH]).unwrap_or(&f);
    p.len() >= f.len() && (p.len() == f.len() || p[f.len()] == BACKSLASH) && (unsafe { CompareStringOrdinal(&p[..f.len()], f, true) }) == CSTR_EQUAL
}
/// `path` as it is called when `from`, which it lies in, is called `to`.
pub(crate) fn moved_along(path: &Path, from: &Path, to: &Path) -> PathBuf {
    let rest: Vec<u16> = path.as_os_str().encode_wide().skip(from.as_os_str().encode_wide().count()).collect();
    let mut all = to.as_os_str().to_owned();
    all.push(OsString::from_wide(&rest));
    PathBuf::from(all)
}
/// For looking up a path where capitals do not count.
pub(crate) fn fold(p: &Path) -> String { p.to_string_lossy().to_lowercase() }

/// What Windows knows a file or a folder by. It stays when that is moved or gets another name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Key { pub drive: u32, pub id: i64 }
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Found { pub key: Key, pub is_folder: bool, /** Points to somewhere else. */ pub is_link: bool, pub size: i64, /** As Windows counts: 100 ns since 1601. */ pub written: i64, pub attributes: u32, pub links: u32 }
impl Found {
    pub fn is_away(&self) -> bool { is_away(self.attributes) }
    pub fn is_read_only(&self) -> bool { !self.is_folder && self.attributes & FILE_ATTRIBUTE_READONLY.0 != 0 }
    /// Neither written in nor another one.
    pub fn is_as(&self, size: i64, written: i64) -> bool { self.is_folder || (self.size, self.written) == (size, written) }
}
pub(crate) fn is_away(attributes: u32) -> bool { attributes & AWAY != 0 }
/// A tag that stands for another place. Files in the cloud have one that does not.
pub(crate) fn is_link(attributes: u32, tag: u32) -> bool { attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && tag & 0x2000_0000 != 0 }

/// To ask about it, not to read it. Never follows a link.
pub(crate) fn hold(p: &Path) -> Result<File> { open(p, FILE_READ_ATTRIBUTES.0, FILE_FLAG_OPEN_REPARSE_POINT.0) }
pub(crate) fn open(p: &Path, access: u32, flags: u32) -> Result<File> { OpenOptions::new().access_mode(access).share_mode(7).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | flags).open(raw(p)) }
pub(crate) fn handle(f: &File) -> HANDLE { HANDLE(f.as_raw_handle()) }

pub(crate) fn about(f: &File) -> Result<Found> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle(f), &mut i) }.map_err(error)?;
    let two = |high: u32, low: u32| ((high as u64) << 32 | low as u64) as i64;
    let mut found = Found { key: Key { drive: i.dwVolumeSerialNumber, id: two(i.nFileIndexHigh, i.nFileIndexLow) }, is_folder: i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0, is_link: false, size: two(i.nFileSizeHigh, i.nFileSizeLow), written: two(i.ftLastWriteTime.dwHighDateTime, i.ftLastWriteTime.dwLowDateTime), attributes: i.dwFileAttributes, links: i.nNumberOfLinks };
    if found.attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        let mut t = FILE_ATTRIBUTE_TAG_INFO::default();
        // What cannot be told is taken for a link: that is never gone into.
        found.is_link = unsafe { GetFileInformationByHandleEx(handle(f), FileAttributeTagInfo, (&raw mut t).cast(), size_of_val(&t) as u32) }.is_err() || is_link(t.FileAttributes, t.ReparseTag);
    }
    #[cfg(test)]
    if let Ok(p) = path_of(f) { if is_other(&p) { found.key.drive ^= 1; } if is_fat(&p) { found.key.id = by_place(&p); } }
    Ok(found)
}
/// In the tests the other disk of a folder "wf-files-fat…" gives its files numbers as FAT does: from where in which folder they stand. (Microsoft on
/// BY_HANDLE_FILE_INFORMATION: "the file ID is generated from the first cluster of the containing directory and the byte offset within the directory".)
#[cfg(test)]
pub(crate) fn is_fat(p: &Path) -> bool { is_other(p) && p.components().any(|c| c.as_os_str().to_string_lossy().starts_with("wf-files-fat")) }
#[cfg(test)]
fn by_place(p: &Path) -> i64 {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    if let Some(up) = p.parent().and_then(|up| open(up, FILE_READ_ATTRIBUTES.0, 0).ok()) { let _ = unsafe { GetFileInformationByHandle(handle(&up), &mut i) }; }
    let h = wf_base::hash::sha256(format!("{} {} {}", i.nFileIndexHigh, i.nFileIndexLow, fold(Path::new(p.file_name().unwrap_or_default()))).as_bytes());
    i64::from_le_bytes(h[..8].try_into().unwrap()) & i64::MAX
}
/// A computer has often only one disk to try things on: in the tests what lies in a folder of this name passes for another one.
#[cfg(test)]
pub(crate) fn is_other(p: &Path) -> bool { p.components().any(|c| c.as_os_str() == "other disk") }
/// What is at that place now. None when nothing is; an error when that cannot be told.
pub(crate) fn at(p: &Path) -> Result<Option<Found>> {
    match hold(p) {
        Ok(f) => about(&f).map(Some),
        Err(e) if code(&e) == 2 => Ok(None),
        // The way there is missing: a folder that is not made yet, or the whole disk. Of what lies on a stick in somebody's pocket nobody can say that it is gone.
        Err(e) if code(&e) == 3 => if away(p).is_some() { Err(Error::from_raw_os_error(21)) } else { Ok(None) },
        Err(e) => Err(e),
    }
}
/// Where a path begins: "E:\" or "\\pc\share\". Read from the path itself, for Windows can only be asked about a disk that is there.
pub(crate) fn root_of(p: &Path) -> Option<PathBuf> {
    use std::path::{Component, Prefix};
    // In the tests a folder of this name is a disk of its own, which can be taken out by giving it another one, and keeps the time as badly as a stick.
    #[cfg(test)]
    if is_stick(p) { return p.ancestors().filter(|a| a.file_name().is_some_and(|n| n == "stick")).last().map(Path::to_path_buf); }
    let Some(Component::Prefix(first)) = p.components().next() else { return None };
    match first.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(PathBuf::from(format!("{}:\\", d as char))),
        Prefix::UNC(pc, share) | Prefix::VerbatimUNC(pc, share) => { let mut r = OsString::from(r"\\"); for part in [pc, share] { r.push(part); r.push("\\"); } Some(r.into()) }
        _ => None,
    }
}
#[cfg(test)]
pub(crate) fn is_stick(p: &Path) -> bool { p.components().any(|c| c.as_os_str() == "stick") }
/// Its root, when that is not there now: the stick was taken out, or the other computer is off. One that may only not be looked at is there.
pub(crate) fn away(p: &Path) -> Option<PathBuf> {
    let is_gone = |r: &Path| unsafe { GetFileAttributesW(PCWSTR(wide(r).as_ptr())) } == INVALID_FILE_ATTRIBUTES && code(&Error::last_os_error()) != 5;
    // A computer that is switched off lets one wait for half a minute.
    root_of(p).filter(|r| if is_far(p) { let r = r.clone(); aside(&Stop::new(), Duration::from_secs(3), move |_| is_gone(&r)).unwrap_or(true) } else { is_gone(r) })
}
/// The disk by its number that a place is on, also when there is nothing at that place.
pub(crate) fn drive_of(p: &Path) -> Option<u32> { p.ancestors().skip(1).filter(|a| !a.as_os_str().is_empty()).find_map(|a| open(a, FILE_READ_ATTRIBUTES.0, 0).ok()).and_then(|f| about(&f).ok()).map(|f| f.key.drive) }
/// By its number, wherever it is on the disk that `near` is on.
pub(crate) fn by_number(near: &File, id: i64, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Result<File> {
    let id = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id } };
    unsafe { OpenFileById(handle(near), &id, access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAG_BACKUP_SEMANTICS | flags) }.map(|h| unsafe { File::from_raw_handle(h.0) }).map_err(error)
}
/// When anything about it was last changed, also its name or a mark; the clock by which Windows notes that.
pub(crate) fn touched(f: &File) -> i64 { let mut i = FILE_BASIC_INFO::default(); let _ = unsafe { GetFileInformationByHandleEx(handle(f), FileBasicInfo, (&raw mut i).cast(), size_of_val(&i) as u32) }; i.ChangeTime }
pub(crate) fn clock() -> i64 { let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() }; ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as i64 }
/// A disk of Windows' own kind, and not what some program shows as one.
pub(crate) fn is_ntfs(f: &File) -> bool {
    #[cfg(test)]
    if path_of(f).is_ok_and(|p| is_stick(&p) || is_fat(&p)) { return false; }
    let mut n = [0u16; 32];
    unsafe { GetVolumeInformationByHandleW(handle(f), None, None, None, None, Some(&mut n)) }.is_ok() && wf_base::text::from_wide(&n) == "NTFS"
}
/// What Windows says of the folder around it that a program keeps in step with a cloud: nothing wrong when there is one. It has to be asked, for it
/// hides the marks of such files from every program that is not its own (measured: the folder itself and what is in it look like any other).
pub(crate) fn cloud_of(p: &Path) -> std::result::Result<(), HRESULT> {
    type Ask = unsafe extern "system" fn(PCWSTR, i32, *mut c_void, u32, *mut u32) -> HRESULT;
    static ASK: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    let none = ERROR_CLOUD_FILE_NOT_UNDER_SYNC_ROOT.to_hresult();
    let ask = ASK.get_or_init(|| {
        let f = unsafe { GetProcAddress(LoadLibraryExW(w!("cldapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, s!("CfGetSyncRootInfoByPath")) }?;
        // As it is written down in cfapi.h.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(f) })
    }).ok_or(none)?;
    // One that is there, and whose name is no longer than it may be.
    let at = p.ancestors().map(unmarked).find(|a| a.len() < 260 && unsafe { GetFileAttributesW(PCWSTR(a.as_ptr())) } != INVALID_FILE_ATTRIBUTES).ok_or(none)?;
    let (mut id, mut n) = (0i64, 0);
    unsafe { ask(PCWSTR(at.as_ptr()), 0, (&raw mut id).cast(), size_of_val(&id) as u32, &mut n) }.ok().map_err(|e| e.code())
}
pub(crate) fn is_in_cloud(p: &Path) -> bool {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"].iter().filter_map(std::env::var_os).any(|o| !o.is_empty() && is_in(p, Path::new(&o))) || cloud_of(p).is_ok()
}
/// A second name goes, and nothing else about the file is changed, for the first one has the same marks.
pub(crate) fn unlink(p: &Path) -> Result<()> {
    let f = open(p, DELETE.0, FILE_FLAG_OPEN_REPARSE_POINT.0)?;
    let how = FILE_DISPOSITION_INFO_EX { Flags: FILE_DISPOSITION_INFO_EX_FLAGS(FILE_DISPOSITION_FLAG_DELETE.0 | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0 | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0) };
    unsafe { SetFileInformationByHandle(handle(&f), FileDispositionInfoEx, (&raw const how).cast(), size_of_val(&how) as u32) }.map_err(error)
}
/// The file or folder behind a link.
pub(crate) fn behind(p: &Path) -> Result<PathBuf> {
    path_of(&open(p, FILE_READ_ATTRIBUTES.0, 0)?)
}
/// With the name it has there: "a" is "A" to Windows, and "LONGNA~1" a name too, but nothing should come back under those.
pub(crate) fn named(p: &Path) -> PathBuf { hold(p).and_then(|f| path_of(&f)).ok().and_then(|real| real.file_name().filter(|n| Some(*n) != p.file_name()).map(|n| p.with_file_name(n))).unwrap_or_else(|| p.into()) }
/// What it is called now.
pub(crate) fn path_of(f: &File) -> Result<PathBuf> {
    let mut b = vec![0u16; 32_768];
    match unsafe { GetFinalPathNameByHandleW(handle(f), &mut b, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize { 0 => Err(Error::last_os_error()), n if n < b.len() => Ok(plain(Path::new(&OsString::from_wide(&b[..n])))), _ => Err(Error::from_raw_os_error(206)) }
}

/// The folder that this whole disk hangs in: its letter, or a folder of another disk.
pub(crate) fn top_of(p: &Path) -> Option<PathBuf> {
    let mut top = [0u16; 512];
    unsafe { GetVolumePathNameW(PCWSTR(wide(p).as_ptr()), &mut top) }.ok()?;
    Some(PathBuf::from(wf_base::text::from_wide(&top)))
}
/// On another computer. The letter tells it: to ask Windows for the disk of a whole path opens every folder on the way, a millisecond each time.
pub fn is_far(p: &Path) -> bool {
    let r = raw(p);
    let s = r.to_string_lossy();
    if s.starts_with(r"\\?\UNC\") { return true; }
    let Some(letter) = s.strip_prefix(r"\\?\").and_then(|s| s.get(..2)).filter(|l| l.ends_with(':')) else { return false };
    unsafe { GetDriveTypeW(&windows::core::HSTRING::from(format!("{letter}\\"))) == 4 }
}

/// One line of what is in a folder.
pub(crate) struct Line<'a> { pub name: &'a [u16], pub attributes: u32, pub is_link: bool, pub size: i64, pub written: i64, pub made: i64, /** Its number, when that was asked for and the disk has them, else 0. */ pub id: i64 }
impl Line<'_> {
    pub fn is_folder(&self) -> bool { self.attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 }
    pub fn is_hidden(&self) -> bool { self.attributes & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 }
}
/// All that is in a folder, many at a time and without opening any of it: 100,000 in 30 ms. `each` says whether to go on. `room` is used again
/// from folder to folder.
pub(crate) fn lines(folder: &Path, room: &mut Vec<u64>, each: &mut dyn FnMut(Line) -> bool) -> Result<()> { lines_as(folder, false, room, each) }
/// With their numbers. (There is a question for these that tells the short names too, and takes five times as long.)
pub(crate) fn numbered(folder: &Path, each: &mut dyn FnMut(Line) -> bool) -> Result<()> { match lines_as(folder, true, &mut Vec::new(), each) { Err(e) if matches!(code(&e), 1 | 50 | 87) => lines_as(folder, false, &mut Vec::new(), each), r => r } }
fn lines_as(folder: &Path, is_numbered: bool, room: &mut Vec<u64>, each: &mut dyn FnMut(Line) -> bool) -> Result<()> {
    room.resize(1 << 13, 0);
    let f = open(folder, FILE_LIST_DIRECTORY.0, 0)?;
    let size = room.len() * 8;
    // Both begin alike, and differ from the kind of link on.
    let (class, least, name_at) = if is_numbered { (FileIdExtdDirectoryInfo, size_of::<FILE_ID_EXTD_DIR_INFO>(), std::mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName)) } else { (FileFullDirectoryInfo, size_of::<FILE_FULL_DIR_INFO>(), std::mem::offset_of!(FILE_FULL_DIR_INFO, FileName)) };
    loop {
        if let Err(e) = unsafe { GetFileInformationByHandleEx(handle(&f), class, room.as_mut_ptr().cast(), size as u32) } { let e = error(e); return if matches!(code(&e), 18 | 2) { Ok(()) } else { Err(e) }; }
        let mut from = 0;
        while from + least <= size {
            // Windows puts each at a multiple of eight, and the room is made of such.
            let (i, name, link, id) = unsafe {
                let p = room.as_ptr().cast::<u8>().add(from);
                let i = &*p.cast::<FILE_FULL_DIR_INFO>();
                let (link, id) = if is_numbered { let i = &*p.cast::<FILE_ID_EXTD_DIR_INFO>(); (i.ReparsePointTag, i.FileId.Identifier) } else { (i.EaSize, [0; 16]) };
                (i, std::slice::from_raw_parts(p.add(name_at).cast::<u16>(), (i.FileNameLength as usize).min(size - from - name_at) / 2), link, id.first_chunk().map_or(0, |b| i64::from_le_bytes(*b)))
            };
            if !matches!(name, [0x2E] | [0x2E, 0x2E]) && !each(Line { name, attributes: i.FileAttributes, is_link: is_link(i.FileAttributes, link), size: i.EndOfFile, written: i.LastWriteTime, made: i.CreationTime, id }) { return Ok(()); }
            if i.NextEntryOffset == 0 { break; }
            from += i.NextEntryOffset as usize;
        }
    }
}

/// Something in a folder, as far below it as it may be.
#[derive(Debug, Clone)]
pub(crate) struct Inside { pub path: PathBuf, pub is_folder: bool, pub is_link: bool, pub size: i64, pub written: i64 }
/// Everything below a folder, those above before those below. A link is told of and not gone into. None when there is more than `most`, or it
/// was stopped: half of it would tell something else.
pub(crate) fn all_in(folder: &Path, most: usize, stop: &Stop) -> Result<Option<Vec<Inside>>> {
    let (mut all, mut room, mut i) = (Vec::<Inside>::new(), Vec::new(), 0);
    let mut next = Some(folder.to_path_buf());
    while let Some(at) = next {
        let mut is_whole = true;
        lines(&at, &mut room, &mut |l| { is_whole = all.len() < most && !stop.is_set(); if is_whole { all.push(Inside { path: at.join(OsString::from_wide(l.name)), is_folder: l.is_folder(), is_link: l.is_link, size: l.size, written: l.written }); } is_whole })?;
        if !is_whole { return Ok(None); }
        while i < all.len() && (!all[i].is_folder || all[i].is_link) { i += 1; }
        next = all.get(i).map(|x| x.path.clone());
        i += 1;
    }
    Ok(Some(all))
}
/// One text for a file, or for a folder and all that is in it: another one as soon as any of that is. The same as in 0.17.
pub(crate) fn print<'a>(top: &Path, of: impl Iterator<Item = (&'a Path, bool, i64, i64)>) -> String {
    let skip = top.as_os_str().encode_wide().count();
    let mut l: Vec<Vec<u16>> = of.map(|(p, is_folder, size, written)| p.as_os_str().encode_wide().skip(skip).chain(if is_folder { "|".to_string() } else { format!("|{size}|{written}") }.encode_utf16()).collect()).collect();
    l.sort_unstable();
    wf_base::hash::hex(&wf_base::hash::sha256(String::from_utf16_lossy(&l.join(&(b'\n' as u16))).as_bytes())).to_uppercase()
}
/// So much of a file is summed up whole. Of a larger one it is how long it is, and what stands in the first and the last megabyte.
const SUMMED: u64 = 64 << 20;
const AN_END: usize = 1 << 20;
/// What is in a file, to know it again: its size and its time are not enough, for the clock of files may stand still, on a stick for two seconds.
/// With it the file as it was when that was read. None for what is no file, or is not here but in the cloud.
pub(crate) fn sum_at(p: &Path) -> Result<Option<(Found, String)>> {
    use std::os::windows::fs::FileExt;
    let f = open(p, FILE_GENERIC_READ.0, (FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN).0)?;
    let a = about(&f)?;
    if a.is_folder || a.is_link || a.is_away() { return Ok(None); }
    let (size, mut sum) = (a.size.max(0) as u64, wf_base::hash::Sha256::default());
    let mut room = vec![0u8; size.min(AN_END as u64) as usize];
    let mut part = |mut from: u64, to: u64, sum: &mut wf_base::hash::Sha256| -> Result<()> {
        while from < to { let most = room.len().min((to - from) as usize); let n = f.seek_read(&mut room[..most], from)?; if n == 0 { return Err(changed()); } sum.add(&room[..n]); from += n as u64; }
        Ok(())
    };
    if size <= SUMMED { part(0, size, &mut sum)?; } else { sum.add(&size.to_le_bytes()); part(0, AN_END as u64, &mut sum)?; part(size - AN_END as u64, size, &mut sum)?; }
    Ok(Some((a, wf_base::hash::hex(&sum.end()[..16]))))
}
pub(crate) fn sum_of(p: &Path) -> Option<String> { sum_at(p).ok().flatten().map(|(_, s)| s) }
/// The same for what is about to be written, which need not be read again for it.
pub(crate) fn sum_in(b: &[u8]) -> String {
    let mut sum = wf_base::hash::Sha256::default();
    if b.len() as u64 <= SUMMED { sum.add(b); } else { sum.add(&(b.len() as u64).to_le_bytes()); sum.add(&b[..AN_END]); sum.add(&b[b.len() - AN_END..]); }
    wf_base::hash::hex(&sum.end()[..16])
}
/// One for all the files in a folder. None when there are more than a thousand, or they are larger together than one file may be.
pub(crate) fn sum_below(folder: &Path, stop: &Stop) -> Option<String> {
    let mut all = all_in(folder, 1000, stop).ok()??;
    all.retain(|i| !i.is_folder && !i.is_link);
    if all.iter().map(|i| i.size.max(0) as u64).fold(0, u64::saturating_add) > SUMMED { return None; }
    all.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let mut sum = wf_base::hash::Sha256::default();
    for i in &all { sum.add(i.path.strip_prefix(folder).unwrap_or(&i.path).as_os_str().as_encoded_bytes()); sum.add(sum_at(&i.path).ok()??.1.as_bytes()); }
    Some(wf_base::hash::hex(&sum.end()[..16]))
}
/// Whether the clock of the files there is so coarse that somebody can write in one twice at the same time: on a stick it goes on every two seconds.
pub(crate) fn is_coarse(p: &Path) -> bool { hold(p).is_ok_and(|f| !is_ntfs(&f)) }
/// How long it is as Windows counts it, which is not as it lies in memory: there "å" is two, and here it is one.
pub(crate) fn long(p: &Path) -> usize { p.as_os_str().encode_wide().count() }
/// The print of what is there now. None when that cannot be told, or it is too much.
pub(crate) fn print_of(p: &Path, stop: &Stop) -> Option<String> { print_up_to(p, 200_000, stop) }
fn print_up_to(p: &Path, most: usize, stop: &Stop) -> Option<String> {
    let top = at(p).ok()??;
    let inside = if top.is_folder && !top.is_link { all_in(p, most, stop).ok()?? } else { Vec::new() };
    Some(print(p, std::iter::once((p, top.is_folder, top.size, top.written)).chain(inside.iter().map(|i| (i.path.as_path(), i.is_folder, i.size, i.written)))))
}

/// As good as without an end.
pub(crate) const LONG: Duration = Duration::from_secs(1 << 20);
/// Does on a thread of its own what may take long (another computer, the cloud, a big file) and comes back within 20 ms of a stop, or when
/// `most` is over. What is left behind is told to give up what it is waiting for. None when it did not get to an end.
pub(crate) fn aside<T: Send + 'static>(stop: &Stop, most: Duration, f: impl FnOnce(&AtomicBool) -> T + Send + 'static) -> Option<T> {
    let (give, take) = std::sync::mpsc::sync_channel(1);
    let up = Arc::new(AtomicBool::new(false));
    let its = up.clone();
    let from = std::time::Instant::now();
    let thread = std::thread::Builder::new().name("files".into()).spawn(move || { let _ = give.send(f(&its)); }).ok()?;
    loop {
        match take.recv_timeout(Duration::from_millis(5)) { Ok(v) => return Some(v), Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None, Err(_) => {} }
        if stop.is_set() || from.elapsed() > most {
            up.store(true, Ordering::SeqCst);
            let _ = unsafe { CancelSynchronousIo(HANDLE(thread.as_raw_handle())) };
            return take.recv_timeout(Duration::from_millis(8)).ok();
        }
    }
}
pub(crate) fn stopped() -> Error { Error::from_raw_os_error(1223) }

/// A new file with the same in it, its times and its marks. Nothing is written over. What is only half there after a stop is taken away.
pub(crate) fn copy(from: &Path, to: &Path, stop: &Stop) -> Result<()> {
    if stop.is_set() { return Err(stopped()); }
    let f = at(from)?.ok_or_else(|| Error::from_raw_os_error(2))?;
    if f.size < 4 << 20 && !f.is_away() && !is_far(from) && !is_far(to) { return copy_now(from, to, &AtomicBool::new(false)); }
    let (from, to) = (from.to_path_buf(), to.to_path_buf());
    aside(stop, LONG, move |up| copy_now(&from, &to, up)).unwrap_or_else(|| Err(stopped()))
}
pub(crate) fn copy_now(from: &Path, to: &Path, up: &AtomicBool) -> Result<()> {
    unsafe extern "system" fn on(_: i64, _: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, up: *const core::ffi::c_void) -> COPYPROGRESSROUTINE_PROGRESS {
        // Outlives the call, which it was given to.
        if unsafe { &*up.cast::<AtomicBool>() }.load(Ordering::SeqCst) { PROGRESS_CANCEL } else { PROGRESS_CONTINUE }
    }
    unsafe { CopyFileExW(PCWSTR(wide(from).as_ptr()), PCWSTR(wide(to).as_ptr()), Some(on), Some((up as *const AtomicBool).cast()), None, COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_COPY_SYMLINK) }.map_err(error)
}
/// The link itself, and not what it points to.
fn copy_link(from: &Path, to: &Path, is_folder: bool) -> Result<()> {
    let f = hold(from)?;
    let (mut b, mut n) = (vec![0u64; 2048], 0u32);
    unsafe { DeviceIoControl(handle(&f), FSCTL_GET_REPARSE_POINT, None, 0, Some(b.as_mut_ptr().cast()), 16_384, Some(&mut n), None) }.map_err(error)?;
    if is_folder { std::fs::create_dir(raw(to))?; } else { OpenOptions::new().write(true).create_new(true).open(raw(to))?; }
    let set = open(to, FILE_WRITE_ATTRIBUTES.0, FILE_FLAG_OPEN_REPARSE_POINT.0).and_then(|t| unsafe { DeviceIoControl(handle(&t), FSCTL_SET_REPARSE_POINT, Some(b.as_ptr().cast()), n, None, 0, None, None) }.map_err(error));
    set.inspect_err(|_| { let _ = delete(to); })
}
fn room_for(bytes: i64, to: &Path) -> Result<()> {
    let mut free = 0u64;
    let up = to.parent().unwrap_or(to);
    // One that cannot tell is tried.
    if unsafe { GetDiskFreeSpaceExW(PCWSTR(wide(up).as_ptr()), Some(&mut free), None, None) }.is_ok() && (bytes.max(0) as u64) + (1 << 20) > free { return Err(Error::from_raw_os_error(112)); }
    Ok(())
}
/// A file, a link, or a folder with all that is in it: whole, or not at all. Nothing is written over. Gives the print of what was copied, as it was
/// just before: see [`clear`].
pub(crate) fn copy_all(from: &Path, to: &Path, stop: &Stop) -> Result<String> {
    let one = |i: &mut Inside| -> Result<()> {
        let to = moved_along(&i.path, from, to);
        if stop.is_set() { return Err(stopped()); }
        if i.is_link { return copy_link(&i.path, &to, i.is_folder); }
        if i.is_folder { return std::fs::create_dir(raw(&to)); }
        // A folder does not always know how large and how old what is in it is.
        let f = at(&i.path)?.ok_or_else(changed)?;
        (i.size, i.written) = (f.size, f.written);
        copy(&i.path, &to, stop)?;
        // Seen to be whole before the original may go.
        if at(&to)?.is_some_and(|c| c.size == i.size) { Ok(()) } else { Err(if at(&i.path)?.is_some_and(|f| f.is_as(i.size, i.written)) { Error::from_raw_os_error(23) } else { changed() }) }
    };
    let all = || -> Result<String> {
        let f = at(from)?.ok_or_else(|| Error::from_raw_os_error(2))?;
        let mut every = vec![Inside { path: from.into(), is_folder: f.is_folder, is_link: f.is_link, size: f.size, written: f.written }];
        if f.is_folder && !f.is_link { every.extend(all_in(from, usize::MAX, stop)?.ok_or_else(stopped)?); }
        room_for(every.iter().map(|i| i.size).sum::<i64>(), to)?;
        for i in &mut every { one(i)?; }
        Ok(print(from, every.iter().map(|i| (i.path.as_path(), i.is_folder, i.size, i.written))))
    };
    if at(to)?.is_some() { return Err(Error::from_raw_os_error(183)); }
    all().inspect_err(|_| { let _ = delete_all(to); })
}
/// Somebody else has worked in it, and that would be lost.
pub(crate) fn changed() -> Error { Error::from_raw_os_error(1006) }
/// What has been copied goes, for good: out of its place at one stroke, so that there is never half of it. But only when it is still what was copied.
/// Else it stays where it is, with what somebody has done in it since.
pub(crate) fn clear(from: &Path, copied: &str, away: &Path, stop: &Stop) -> Result<()> {
    // Nobody who writes has it open, and nobody can begin to.
    let held = patiently(stop, || OpenOptions::new().access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0).share_mode(5).custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0).open(raw(from)))?;
    patiently(stop, || rename(from, away))?;
    if print_up_to(away, usize::MAX, &Stop::new()).as_deref() != Some(copied) { let _ = patiently(&Stop::new(), || rename(away, from)); return Err(changed()); }
    if let Err(e) = delete_all(away) { wf_base::log::note("files", format!("what was moved to another disk could not be taken away whole: code {}", code(&e))); }
    drop(held);
    Ok(())
}
/// To another place, also on another disk: then it is copied whole before the original goes. Tells whether it is another file now.
pub(crate) fn take_to(from: &Path, to: &Path, stop: &Stop) -> Result<bool> {
    match patiently(stop, || rename(from, to)) {
        Err(e) if code(&e) == 17 => {
            let tmp = beside(to);
            let copied = copy_all(from, &tmp, stop)?;
            rename(&tmp, to).inspect_err(|_| { let _ = delete_all(&tmp); })?;
            // When it cannot go, it is the copy that goes.
            clear(from, &copied, &beside(from), stop).inspect_err(|_| { let _ = delete_all(to); })?;
            Ok(true)
        }
        r => r.map(|()| false),
    }
}
/// Somebody who looks at a file for a moment (a virus scanner, an index) holds it. That passes.
pub(crate) fn patiently<T>(stop: &Stop, mut f: impl FnMut() -> Result<T>) -> Result<T> {
    for ms in [3, 10, 30, 80, 160] { match f() { Err(e) if matches!(code(&e), 5 | 32 | 33 | 1175) => if !stop.rest(Duration::from_millis(ms)) { return Err(stopped()); }, r => return r } }
    f()
}
/// Another name or place on the same disk. Error 183 when something is there, 17 when it is another disk.
pub(crate) fn rename(from: &Path, to: &Path) -> Result<()> {
    #[cfg(test)]
    if is_other(from) != is_other(to) { return Err(Error::from_raw_os_error(17)); }
    unsafe { MoveFileExW(PCWSTR(wide(from).as_ptr()), PCWSTR(wide(to).as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(error)
}
/// Puts `new` in the place of the file `old`, whose rights, day of making and what else hangs on it stay. The old one gets the name `out` on the same
/// disk: Windows would use one of its own else, and leave that lying when it is broken off.
pub(crate) fn replace(old: &Path, new: &Path, out: &Path) -> Result<()> {
    let (o, n, b) = (wide(old), wide(new), wide(out));
    unsafe { ReplaceFileW(PCWSTR(o.as_ptr()), PCWSTR(n.as_ptr()), PCWSTR(b.as_ptr()), REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS, None, None) }.map_err(error).or_else(|e| {
        // Broken off between the two names.
        if at(old)?.is_none() && at(out)?.is_some() { return rename(new, old).inspect_err(|_| { let _ = rename(out, old); }); }
        // Not every disk can do that.
        if !matches!(code(&e), 1 | 50 | 87) { return Err(e); }
        rename(old, out)?;
        rename(new, old).inspect_err(|_| { let _ = rename(out, old); })
    })
}
/// The same where the old one is not kept, for there is a copy of it: `f` is what that was made of. What somebody has written in it since stays.
pub(crate) fn replace_known(old: &Path, new: &Path, out: &Path, f: &Found, stop: &Stop) -> Result<()> {
    patiently(stop, || replace(old, new, out))?;
    if at(out).ok().flatten().is_none_or(|o| o.is_as(f.size, f.written)) { let _ = delete(out); return Ok(()); }
    replace(old, out, new)?;
    Err(changed())
}
/// To write in it where it lies. From here on nobody else does, and it is still as it was found.
pub(crate) fn to_write(p: &Path, f: &Found) -> Result<File> {
    let w = OpenOptions::new().write(true).share_mode(1).open(raw(p))?;
    if about(&w)?.is_as(f.size, f.written) { Ok(w) } else { Err(changed()) }
}
/// A second name for the same file, on the same disk: a copy that takes no time and no room as long as the file is not written in.
pub(crate) fn link(from: &Path, to: &Path) -> Result<()> {
    #[cfg(test)]
    if is_other(from) != is_other(to) { return Err(Error::from_raw_os_error(17)); }
    unsafe { CreateHardLinkW(PCWSTR(wide(to).as_ptr()), PCWSTR(wide(from).as_ptr()), None) }.map_err(error)
}
pub(crate) fn mark(p: &Path, attributes: u32) -> Result<()> { unsafe { SetFileAttributesW(PCWSTR(wide(p).as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(attributes)) }.map_err(error) }
/// For good, also when it is read-only. A link goes, never what it points to; a folder only when it is empty.
pub(crate) fn delete(p: &Path) -> Result<()> {
    let Some(f) = at(p)? else { return Ok(()) };
    // The mark is that of the file, which may have another name.
    if !f.is_folder && unlink(p).is_ok() { return Ok(()); }
    if f.attributes & FILE_ATTRIBUTE_READONLY.0 != 0 { let _ = mark(p, f.attributes & !FILE_ATTRIBUTE_READONLY.0); }
    if f.is_folder { std::fs::remove_dir(raw(p)) } else { std::fs::remove_file(raw(p)) }
}
/// A folder of our own and everything in it, for good. Those below go first; a link in it goes, never what it points to.
pub(crate) fn delete_all(p: &Path) -> Result<()> {
    let Some(f) = at(p)? else { return Ok(()) };
    if f.is_folder && !f.is_link { for i in all_in(p, usize::MAX, &Stop::new())?.unwrap_or_default().iter().rev() { delete(&i.path)?; } }
    delete(p)
}

/// The programs that have it open now, by name. Told by Windows for the one file, so it costs nothing to ask.
pub(crate) fn who_has(p: &Path) -> Vec<String> {
    const USED_BY: FILE_INFORMATION_CLASS = FILE_INFORMATION_CLASS(47);
    let Ok(f) = hold(p) else { return Vec::new() };
    let (mut b, mut s) = ([0usize; 128], IO_STATUS_BLOCK::default());
    if unsafe { NtQueryInformationFile(handle(&f), &mut s, b.as_mut_ptr().cast(), size_of_val(&b) as u32, USED_BY) }.is_err() { return Vec::new(); }
    let mut all: Vec<String> = b[1..].iter().take((b[0] as u32) as usize).filter(|&&id| id as u32 != std::process::id()).filter_map(|&id| program(id as u32)).filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
    all.sort_unstable();
    all.dedup();
    all
}
/// The file of a running program.
pub(crate) fn program(id: u32) -> Option<PathBuf> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?;
    let (mut b, mut n) = ([0u16; 1024], 1024u32);
    let r = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) };
    let _ = unsafe { CloseHandle(h) };
    r.ok()?;
    Some(PathBuf::from(OsString::from_wide(b.get(..n as usize)?)))
}

/// Why it did not go, for the one who wrote the script: what is the matter and how to go on.
pub(crate) fn told(e: &Error, p: &Path) -> String {
    let name = p.display();
    match code(e) {
        2 | 3 => format!("{name} is not there"),
        5 | 32 | 33 | 1224 => match who_has(p) { w if !w.is_empty() => format!("{name} is open in {}: close it there first", w.join(" and ")), _ if code(e) == 5 => format!("Windows does not allow it for {name}: it needs an administrator, or something in it is open in a program"), _ => format!("{name} is open in another program") },
        15 | 21 | 53 | 55 | 64 | 67 | 121 | 1231 | 1167 => format!("the disk or computer that {name} is on does not answer"),
        17 => format!("{name} is on another disk"),
        19 => format!("the disk that {name} is on cannot be written to"),
        39 | 112 => format!("there is no room left on the disk for {name}"),
        80 | 183 => format!("there is already something called {name}"),
        123 | 161 => format!("Windows does not take this as a name: {name}"),
        145 => format!("{name} is not empty"),
        206 | 111 => format!("the name is too long: {name}"),
        223 => format!("{name} is too large for the disk"),
        225 | 226 => format!("the virus guard of this computer stopped it: {name}"),
        358..=404 => format!("{name} is only in the cloud and could not be fetched (code {})", code(e)),
        1006 => format!("somebody else changed {name} at that very moment, and that is kept: look at it again"),
        1223 | 995 | 1235 => "stopped".into(),
        c if c != 0 => format!("{name}: {} (code {c})", e.to_string().split(" (os error").next().unwrap_or("").trim_end_matches('.')),
        _ => format!("{name}: {e}"),
    }
}

/// So many letters and digits that nobody has used before.
pub(crate) fn new_name(letters: usize) -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::hash::RandomState::new().build_hasher();
    h.write_u64(N.fetch_add(1, Ordering::Relaxed));
    let seed = format!("{} {} {:?}", h.finish(), std::process::id(), std::time::SystemTime::now());
    wf_base::hash::hex(&wf_base::hash::sha256(seed.as_bytes())).chars().take(letters).collect()
}
/// A name in the same folder for what is on its way there. OneDrive leaves these alone.
pub(crate) fn beside(p: &Path) -> PathBuf { p.with_file_name(format!("~{}.tmp", new_name(12))) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    #[test]
    fn paths_for_windows() {
        for (a, b) in [(r"C:\a\b.", r"\\?\C:\a\b."), ("C:/a/b", r"\\?\C:\a\b"), (r"\\pc\share\x", r"\\?\UNC\pc\share\x"), (r"\\?\C:\a", r"\\?\C:\a")] { assert_eq!(raw(Path::new(a)), PathBuf::from(b)); }
        assert_eq!((plain(Path::new(r"\\?\UNC\pc\x")), plain(Path::new(r"\\?\C:\x"))), (r"\\pc\x".into(), r"C:\x".into()));
        let p = Path::new;
        assert!(same(p(r"C:\ÅÄÖ"), p(r"c:\åäö")) && !same(p("a"), p("b")));
        assert!(is_in(p(r"C:\a\b"), p(r"c:\A")) && is_in(p(r"C:\a"), p(r"C:\a")) && is_in(p(r"C:\a"), p(r"C:\")) && !is_in(p(r"C:\ab"), p(r"C:\a")));
        assert_eq!(moved_along(p(r"C:\a\b\c"), p(r"C:\a"), p(r"D:\x")), PathBuf::from(r"D:\x\b\c"));
    }
    #[test]
    fn known_again_and_replaced_at_one_stroke() {
        let d = Folder::new("disk");
        let (a, b, c) = (d.file("a.txt", "one"), d.path("b.txt"), d.file("c.txt", "three"));
        let was = at(&a).unwrap().unwrap();
        rename(&a, &b).unwrap();
        let now = at(&b).unwrap().unwrap();
        assert!(at(&a).unwrap().is_none() && (was.key, was.size, was.written) == (now.key, now.size, now.written));
        assert_eq!(code(&rename(&b, &c).unwrap_err()), 183);
        let three = at(&c).unwrap().unwrap();
        replace(&b, &c, &a).unwrap();
        let now = at(&b).unwrap().unwrap();
        // What is noted before it is done holds afterwards.
        assert_eq!((now.key, now.size, now.written), (three.key, three.size, three.written));
        assert_eq!((std::fs::read(&b).unwrap(), std::fs::read(&a).unwrap(), at(&a).unwrap().unwrap().key), (b"three".to_vec(), b"one".to_vec(), was.key));
    }
    #[test]
    fn a_print_is_the_one_of_0_17() {
        // SHA-256 of "|3|5", and of "\\a.txt|1|2\n\\b|\n|" for a folder.
        let t = |s: &str| wf_base::hash::hex(&wf_base::hash::sha256(s.as_bytes())).to_uppercase();
        let p = Path::new;
        assert_eq!(print(p(r"C:\x"), [(p(r"C:\x"), false, 3, 5)].into_iter()), t("|3|5"));
        assert_eq!(print(p(r"C:\x"), [(p(r"C:\x"), true, 0, 9), (p(r"C:\x\b"), true, 0, 9), (p(r"C:\x\a.txt"), false, 1, 2)].into_iter()), t("\\a.txt|1|2\n\\b|\n|"));
    }
    #[test]
    fn long_paths_and_odd_ends() {
        let d = Folder::new("long");
        let mut p = d.path("deep");
        for _ in 0..8 { p = p.join("a folder with a rather long name, forty letters"); }
        std::fs::create_dir_all(raw(&p)).unwrap();
        let (f, dot) = (p.join("x.txt"), p.join("ends with a dot."));
        std::fs::write(raw(&f), "x").unwrap();
        std::fs::write(raw(&dot), "y").unwrap();
        assert!(f.as_os_str().len() > 350 && at(&f).unwrap().is_some() && at(&dot).unwrap().is_some());
        copy(&f, &p.join("z.txt"), &Stop::new()).unwrap();
        assert_eq!(all_in(&p, 100, &Stop::new()).unwrap().unwrap().len(), 3);
        assert!(all_in(&p, 2, &Stop::new()).unwrap().is_none());
        delete_all(&d.path("deep")).unwrap();
        assert!(at(&d.path("deep")).unwrap().is_none());
    }
    #[test]
    fn who_has_it_open() {
        let d = Folder::new("who");
        let f = d.file("x", "x");
        assert!(who_has(&f).is_empty());
        let held = OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        let e = std::fs::read(&f).unwrap_err();
        assert!(told(&e, &f).contains("is open in another program"), "{}", told(&e, &f));
        drop(held);
    }
    #[test]
    fn a_stop_ends_what_is_done_aside() {
        let s = Stop::new();
        let other = s.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); other.set(); });
        let t = std::time::Instant::now();
        assert!(aside(&s, LONG, |_| std::thread::sleep(Duration::from_secs(3))).is_none());
        assert!(t.elapsed() < Duration::from_millis(80), "{:?}", t.elapsed());
        assert_eq!((aside(&Stop::new(), LONG, |_| 5), aside(&Stop::new(), Duration::from_millis(20), |_| std::thread::sleep(Duration::from_secs(1)))), (Some(5), None));
    }
}
