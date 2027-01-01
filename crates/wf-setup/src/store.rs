//! What Windows has for a program from the Store.
use crate::{Starts, link};
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::core::{HSTRING, PWSTR};

/// Our own package and no other: one that another app from the Store has started (an assistant, for one) is told the name of that app.
pub(crate) fn is_ours() -> bool {
    let (mut n, mut b) = (256u32, [0u16; 256]);
    // SAFETY: it is told how many letters there is room for, and writes none when the name would not fit.
    unsafe { GetCurrentPackageFullName(&mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS && wf_base::text::from_wide(&b).starts_with("UseWindfall.Windfall_") }
}
/// The task that stands in the package's manifest; changed first when that is asked. Where the person has switched it off in Windows, Windows does not let us.
pub(crate) fn starts(change: Option<bool>) -> Starts {
    let its = move || {
        let t = StartupTask::GetAsync(&HSTRING::from("Windfall"))?.join()?;
        match change { Some(true) => t.RequestEnableAsync()?.join(), Some(false) => { t.Disable()?; t.State() } None => t.State() }
    };
    match link::asked(its) { Some(Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)) => Starts::On, Some(Ok(StartupTaskState::DisabledByUser | StartupTaskState::DisabledByPolicy)) => Starts::OffInWindows, _ => Starts::Off }
}
