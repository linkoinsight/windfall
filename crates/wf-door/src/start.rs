//! Starts Windfall so that it stands on its own: not with what the client has in its environment, and not in the group of processes that ends with
//! the client. The Explorer is asked to do it, as when somebody presses its icon.
use crate::pipe::own;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::text::wide;
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, Interface, PCWSTR, PWSTR, Result};

const QUIETLY: &str = "--quietly";

pub fn quietly(program: &Path) -> std::result::Result<(), String> {
    if !program.is_file() && who_knows(program) { return Err(format!("Windfall is not there any more ({}). Ask the person to install it again.", program.file_name().unwrap_or_default().to_string_lossy())); }
    // A trial is told by its environment what it is, and the Explorer does not hand that on.
    if std::env::var_os("WINDFALL_HOME").is_none() && crate::trial().is_empty() {
        let (its, from) = (program.to_path_buf(), Instant::now());
        if let Ok(asked) = std::thread::Builder::new().name("start".into()).spawn(move || by_explorer(&its).is_ok()) {
            // An Explorer that hangs is not waited for.
            while !asked.is_finished() && from.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(5)); }
            if asked.is_finished() && asked.join().unwrap_or(false) { return Ok(()); }
        }
    }
    // Begun from inside an app from the Store it would live in that app's folders and find nothing of its own.
    if unsafe { GetCurrentPackageFullName(&mut 0, None) } != APPMODEL_ERROR_NO_PACKAGE && !crate::who::is_alias(program) { return Err("Windfall is not running. Ask the person to open Windfall from the Start menu.".into()); }
    by_ourselves(program, CREATE_BREAKAWAY_FROM_JOB).or_else(|_| by_ourselves(program, Default::default())).map_err(|e| format!("Windfall could not be started: {}. Ask the person to open Windfall from the Start menu.", e.message().trim()))
}
/// From the Store the program is only an alias, which is no file to look into and starts all the same.
fn who_knows(p: &Path) -> bool { std::fs::symlink_metadata(p).is_err() }

fn by_explorer(program: &Path) -> Result<()> {
    // SAFETY, of all in here: this thread has COM from this line to the last but one, and whatever is asked for in the closure is let go of when that ends, before COM is.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
    let r = (|| {
        let all: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER) }?;
        let (nothing, mut w) = (VARIANT::default(), 0);
        let desk = unsafe { all.FindWindowSW(&nothing, &nothing, SWC_DESKTOP, &mut w, SWFO_NEEDDISPATCH) }?;
        let browser: IShellBrowser = unsafe { desk.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser) }?;
        let view: IDispatch = unsafe { browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND) }?;
        let shell: IShellDispatch2 = unsafe { view.cast::<IShellFolderViewDual>()?.Application() }?.cast()?;
        unsafe { shell.ShellExecute(&BSTR::from(&*program.to_string_lossy()), &VARIANT::from(QUIETLY), &nothing, &nothing, &VARIANT::from(SW_SHOWNORMAL.0)) }
    })();
    unsafe { CoUninitialize() };
    r
}

/// Nothing of ours is open in it: the client waits for the end of what it reads from.
fn by_ourselves(program: &Path, more: PROCESS_CREATION_FLAGS) -> Result<()> {
    let (name, mut line) = (wide(&program.to_string_lossy()), wide(&format!("\"{}\" {QUIETLY}", program.to_string_lossy())));
    let (start, mut its) = (STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() }, PROCESS_INFORMATION::default());
    // SAFETY: the texts end with a zero, `start` says how large it is, and all of it lives until the call is over. Both handles that come back are ours to close.
    unsafe { CreateProcessW(PCWSTR(name.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | more, None, PCWSTR::null(), &start, &mut its) }?;
    drop((own(its.hProcess), own(its.hThread)));
    Ok(())
}
