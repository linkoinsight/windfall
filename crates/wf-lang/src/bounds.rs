//! What a thread and a process have left. Both end the whole program when they run out, so they are looked at before.
use std::cell::Cell;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadStackLimits};

// SAFETY, of the calls in here: they write a few numbers into rooms of ours, whose sizes they are told or know.

/// The address below which no script may go on: half a megabyte is kept for what it calls, or a quarter where the whole is small.
fn floor() -> usize {
    thread_local! { static FLOOR: Cell<usize> = const { Cell::new(0) }; }
    FLOOR.with(|f| {
        if f.get() == 0 {
            let (mut low, mut high) = (0, 0);
            unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
            f.set(low + (high - low).div_ceil(4).min(512 << 10));
        }
        f.get()
    })
}
#[inline(always)]
pub fn stack_is_short() -> bool { let here = 0u8; (std::ptr::from_ref(&here) as usize) < floor() }

/// The memory that belongs to this process alone, in bytes.
pub fn memory() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb) };
    if ok.as_bool() { m.PrivateUsage } else { 0 }
}

/// How much more a script may take of what the computer has left: a program that asks Windows for more than there is ends at once.
pub fn free() -> usize {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() { return 128 << 20; }
    ((m.ullAvailPhys / 2).max(128 << 20)).min(m.ullAvailPageFile / 2) as usize
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_before_they_run_out() {
        fn down(n: u32) -> u32 { if super::stack_is_short() { n } else { std::hint::black_box(down(n + 1)) } }
        assert!(down(0) > 1000);
        let before = super::memory();
        let v = vec![1u8; 64 << 20];
        assert!(super::memory() >= before + (60 << 20), "{} {}", v.len(), before);
    }
}
