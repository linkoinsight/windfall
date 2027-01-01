//! What the microphone and the speakers have in common: Windows' devices for sound.
use std::marker::PhantomData;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::core::{HSTRING, PWSTR, Result};

// SAFETY, where nothing else is said: whoever has something from here has a `Com` too, made before it on the same thread, so COM is there for as long as it is used. The windows crate
// counts who holds what, and a text is an `HSTRING`.

/// COM for this thread, until it is let go of. A thread that has it already in another way keeps that.
pub struct Com { ours: bool, _here: PhantomData<*const ()> }
impl Com { pub fn new() -> Com { Com { ours: unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok(), _here: PhantomData } } }
impl Drop for Com { fn drop(&mut self) { if self.ours { unsafe { CoUninitialize() }; } } }

/// Text that Windows gave away.
// SAFETY: called with a text that COM has given away, and that ends with a zero. It is copied and let go of once.
fn taken(p: PWSTR) -> String { let s = unsafe { p.to_string() }.unwrap_or_default(); unsafe { CoTaskMemFree(Some(p.0 as *const _)) }; s }
fn all_devices() -> Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) } }

pub struct Device { pub it: IMMDevice, pub id: String }
impl Device {
    fn of(it: IMMDevice) -> Result<Device> { let id = taken(unsafe { it.GetId() }?); Ok(Device { it, id }) }
    /// The chosen one while it is there, else the one that Windows uses.
    pub fn pick(flow: EDataFlow, which: Option<&str>) -> Result<Device> {
        let all = all_devices()?;
        if let Some(d) = which.and_then(|w| unsafe { all.GetDevice(&HSTRING::from(w)) }.ok()).filter(|d| unsafe { d.GetState() }.is_ok_and(|s| s == DEVICE_STATE_ACTIVE)) { return Device::of(d); }
        Device::of(unsafe { all.GetDefaultAudioEndpoint(flow, eConsole) }?)
    }
    pub fn all(flow: EDataFlow) -> Result<Vec<Device>> {
        let list = unsafe { all_devices()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }?;
        Ok((0..unsafe { list.GetCount() }?).filter_map(|i| Device::of(unsafe { list.Item(i) }.ok()?).ok()).collect())
    }
    pub fn name(&self) -> String {
        let Ok(mut v) = (unsafe { self.it.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)) }) else { return String::new() };
        let name = unsafe { PropVariantToStringAlloc(&v) }.map(taken).unwrap_or_default();
        let _ = unsafe { PropVariantClear(&mut v) };
        name
    }
    pub fn client<T: windows::core::Interface>(&self) -> Result<T> { unsafe { self.it.Activate(CLSCTX_INPROC_SERVER, None) } }
}
pub fn is_missing(e: &windows::core::Error) -> bool { [ERROR_NOT_FOUND.to_hresult(), AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENDPOINT_CREATE_FAILED].contains(&e.code()) }

/// One channel of floating point numbers. Windows changes it into what the device wants.
pub fn one_channel(rate: usize) -> WAVEFORMATEX { WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: rate as u32, nAvgBytesPerSec: rate as u32 * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 } }
pub const CONVERTED: u32 = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

/// This thread carries sound: it goes before what is only computing. It rests nearly all the time.
pub fn goes_first() { let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) }; }
