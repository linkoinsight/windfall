//! The microphone, by Windows' own way to it (WASAPI), or a sound file in its place.
use crate::Ill;
use crate::device::{CONVERTED, Com, Device, goes_first, is_missing, one_channel};
use crate::sound::{RATE, read_wav};
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::log::note;
use wf_base::stop::Stop;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
use windows::core::{HSTRING, Result};

pub enum Came { Sound(Vec<f32>), Ill(Ill), Well }
/// Open until it is let go of.
pub struct Mic { stop: Stop }
impl Drop for Mic { fn drop(&mut self) { self.stop.set(); } }

/// `which` is the chosen one; without it, and while it is not there, the one that Windows uses. What comes is told from a thread of its own.
pub fn open(which: Option<String>, tell: impl Fn(Came) + Send + 'static) -> Mic {
    let stop = Stop::new();
    let (its, file) = (stop.clone(), std::env::var_os("WINDFALL_EAR_IN"));
    let _ = std::thread::Builder::new().name("microphone".into()).spawn(move || { goes_first(); match file { Some(f) => of_file(Path::new(&f), &its, &tell), None => live(which.as_deref(), &its, &tell) } });
    Mic { stop }
}
pub fn all() -> Vec<(String, String)> {
    let _com = Com::new();
    Device::all(eCapture).unwrap_or_default().into_iter().map(|d| { let name = d.name(); (d.id, name) }).collect()
}

fn of_file(file: &Path, stop: &Stop, tell: &dyn Fn(Came)) {
    let x = match read_wav(file) { Ok(x) => x, Err(why) => { note("voice", format!("the sound file in place of a microphone: {why}")); return tell(Came::Ill(Ill::NoMicrophone)); } };
    let (start, mut at) = (Instant::now(), 0);
    loop {
        if (start.elapsed().as_secs_f64() * RATE as f64) as usize >= at + RATE / 100 {
            // After its end nearly quiet: only a dead one gives nothing at all.
            #[allow(unused_mut)]
            let mut now: Vec<f32> = (at..at + RATE / 100).map(|i| x.get(i).copied().unwrap_or(if i % 2 == 0 { 3e-5 } else { -3e-5 })).collect();
            #[cfg(debug_assertions)]
            crate::room::comes_in(start + Duration::from_secs_f64(at as f64 / RATE as f64), &mut now);
            tell(Came::Sound(now));
            at += RATE / 100;
        } else if !stop.rest(Duration::from_millis(3)) { return; }
    }
}

fn live(which: Option<&str>, stop: &Stop, tell: &dyn Fn(Came)) {
    let _com = Com::new();
    // When it was lost. Before it was there at all somebody waits for it, and hears at once that it is not.
    let (mut told, mut lost) = (None, None::<Instant>);
    while !stop.is_set() {
        let began = Instant::now();
        let r = Open::new(which).and_then(|o| { let r = o.hear(which, stop, tell, &mut told); if lost.is_none() || began.elapsed() > Duration::from_secs(2) { lost = Some(Instant::now()); } r });
        let Err(e) = r else { continue };
        let ill = if e.code() == E_ACCESSDENIED { Ill::NotAllowed } else if is_missing(&e) { Ill::NoMicrophone } else { Ill::Other };
        // One that is changed is there again in a moment: nobody has to know.
        if told != Some(ill) && lost.is_none_or(|l| l.elapsed() > Duration::from_secs(1)) { note("voice", format!("no microphone: {:#010x}", e.code().0)); told = Some(ill); tell(Came::Ill(ill)); }
        stop.rest(Duration::from_millis(if lost.is_some_and(|l| l.elapsed() < Duration::from_secs(5)) { 200 } else { 1000 }));
    }
}

struct Open { id: String, client: IAudioClient, from: IAudioCaptureClient, event: HANDLE, /** Whether it is switched off in Windows or on itself. */ volume: Option<IAudioEndpointVolume> }
impl Drop for Open { fn drop(&mut self) { let _ = unsafe { self.client.Stop() }; let _ = unsafe { CloseHandle(self.event) }; } }
impl Open {
    fn new(which: Option<&str>) -> Result<Open> {
        let device = Device::pick(eCapture, which)?;
        let client: IAudioClient2 = device.client()?;
        // With what Windows and the maker of the microphone do for speech. As a call ("Communications") the echo would go too, but then Windows turns down
        // the person's music each time.
        let how = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: AudioCategory_Speech, ..Default::default() };
        let _ = unsafe { client.SetClientProperties(&how) };
        // A fifth of a second lies in Windows when this thread is held up.
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERTED, 2_000_000, 0, &one_channel(RATE), None) }?;
        // Where Windows takes the echo away itself, it has to know which speakers it comes from.
        if let (Ok(echo), Ok(speakers)) = (unsafe { client.GetService::<IAcousticEchoCancellationControl>() }, Device::pick(eRender, None)) { let _ = unsafe { echo.SetEchoCancellationRenderEndpoint(&HSTRING::from(&speakers.id)) }; }
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        let from = unsafe { client.SetEventHandle(event).and_then(|_| client.GetService()) };
        let from = match from { Ok(f) => f, Err(e) => { let _ = unsafe { CloseHandle(event) }; return Err(e); } };
        let open = Open { id: device.id.clone(), client: client.into(), from, event, volume: device.client().ok() };
        unsafe { open.client.Start() }?;
        Ok(open)
    }
    /// Until it is to stop or another one is to be used (Ok), or until it is gone.
    fn hear(&self, which: Option<&str>, stop: &Stop, tell: &dyn Fn(Came), told: &mut Option<Ill>) -> Result<()> {
        let (mut looked, mut came, mut nothing, mut mute) = (Instant::now(), Instant::now(), 0usize, false);
        loop {
            unsafe { WaitForMultipleObjects(&[stop.event(), self.event], false, 300) };
            if stop.is_set() { return Ok(()); }
            while unsafe { self.from.GetNextPacketSize() }? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
                unsafe { self.from.GetBuffer(&mut p, &mut n, &mut flags, None, None) }?;
                // SAFETY: it was asked for one channel of f32, so `n` pieces are `n` numbers, and they are ours until ReleaseBuffer.
                let x = if p.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 { vec![0.0; n as usize] } else { unsafe { std::slice::from_raw_parts(p as *const f32, n as usize) }.iter().map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }).collect() };
                unsafe { self.from.ReleaseBuffer(n) }?;
                came = Instant::now();
                nothing = if x.iter().all(|v| *v == 0.0) { nothing + x.len() } else { 0 };
                // Some take away all noise and give true nothing between two words, so it takes a while to be sure.
                let ill = (mute || nothing > 3 * RATE).then_some(Ill::Mute);
                if ill != *told { tell(ill.map_or(Came::Well, Came::Ill)); *told = ill; }
                tell(Came::Sound(x));
            }
            if came.elapsed() > Duration::from_secs(2) { return Err(AUDCLNT_E_DEVICE_INVALIDATED.into()); }
            // Asking once a second is less than being told of everything that happens to every device.
            if looked.elapsed() > Duration::from_secs(1) {
                looked = Instant::now();
                mute = self.volume.as_ref().is_some_and(|v| unsafe { v.GetMute() }.is_ok_and(|m| m.as_bool()));
                if Device::pick(eCapture, which)?.id != self.id { return Ok(()); }
            }
        }
    }
}
