//! The speakers, or a sound file in their place. What is to be heard waits here, and is thrown away at once when it is to be quiet.
use crate::device::{CONVERTED, Com, Device, goes_first, one_channel};
use crate::sound::write_wav;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_base::log::note;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::core::Result;

pub const RATE: usize = 44_100;
/// So much lies ready in Windows: little, for what lies there is still heard; and enough for this thread to come late once.
const AHEAD: usize = RATE * 40 / 1000;
pub enum Played { /** The first sound of what is said goes out. */ Begins, /** These words from now on. */ Words(String), /** What goes out, and when it is about to be heard. */ Sound(Instant, Vec<f32>), Over }

#[derive(Default)]
struct Waits { /** One for each time it was told to be quiet: what was made before does not count any more. */ turn: u64, pieces: VecDeque<(String, Vec<f32>)>, ended: bool, warm: bool, quiet: bool }
pub struct Out { waits: Mutex<Waits>, wake: HANDLE }
// SAFETY: an event may be set and waited for from any thread, and this one is never closed: there is one `Out`, for as long as the program runs. The rest of it is behind a lock.
unsafe impl Send for Out {}
unsafe impl Sync for Out {}
impl Out {
    pub fn start(tell: impl Fn(Played) + Send + 'static) -> Arc<Out> {
        let out = Arc::new(Out { waits: Mutex::default(), wake: unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default() });
        let (its, file) = (out.clone(), std::env::var_os("WINDFALL_EAR_OUT").map(PathBuf::from));
        let _ = std::thread::Builder::new().name("speakers".into()).spawn(move || {
            goes_first();
            let _com = Com::new();
            loop {
                unsafe { WaitForSingleObject(its.wake, 60_000) };
                if !{ let mut w = its.waits(); std::mem::take(&mut w.warm) || !w.pieces.is_empty() } { continue; }
                let done = match &file { Some(f) => Paper::new(f.clone()).and_then(|p| its.run(p, &tell)), None => Live::new().and_then(|l| its.run(l, &tell)) };
                let Err(e) = done else { continue };
                // The one that was used has gone, and there may be another. With none at all nothing is said.
                note("voice", format!("the speakers: {:#010x}", e.code().0));
                if Device::pick(eRender, None).is_err() { let mut w = its.waits(); w.pieces.clear(); w.ended = false; } else { std::thread::sleep(Duration::from_millis(200)); its.wake(); }
                tell(Played::Over);
            }
        });
        out
    }
    fn waits(&self) -> MutexGuard<'_, Waits> { self.waits.lock().unwrap_or_else(PoisonError::into_inner) }
    fn wake(&self) { let _ = unsafe { SetEvent(self.wake) }; }
    pub fn turn(&self) -> u64 { self.waits().turn }
    /// Something will be said soon: opening them takes a moment.
    pub fn warm(&self) { self.waits().warm = true; self.wake(); }
    pub fn play(&self, turn: u64, words: String, sound: Vec<f32>) { let mut w = self.waits(); if w.turn == turn { w.pieces.push_back((words, sound)); w.ended = false; drop(w); self.wake(); } }
    /// Nothing more follows.
    pub fn end(&self, turn: u64) { let mut w = self.waits(); if w.turn == turn { w.ended = true; } }
    pub fn hush(&self) { let mut w = self.waits(); w.turn += 1; w.pieces.clear(); (w.ended, w.warm, w.quiet) = (true, false, true); drop(w); self.wake(); }

    fn run(&self, mut to: impl Speakers, tell: &dyn Fn(Played)) -> Result<()> {
        self.waits().quiet = false;
        let (mut now, mut speaking, mut idle) = ((Vec::new(), 0usize), false, Instant::now());
        loop {
            to.wait(self.wake)?;
            let room = to.room()?;
            let mut block = Vec::with_capacity(room);
            let mut words = Vec::new();
            let ended = {
                let mut w = self.waits();
                if std::mem::take(&mut w.quiet) {
                    drop(w);
                    to.hush()?;
                    if speaking { tell(Played::Over); }
                    return Ok(());
                }
                while block.len() < room {
                    if now.1 >= now.0.len() { match w.pieces.pop_front() { Some((t, s)) => { words.push(t); now = (s, 0); } None => break } }
                    let n = (room - block.len()).min(now.0.len() - now.1);
                    block.extend_from_slice(&now.0[now.1..now.1 + n]);
                    now.1 += n;
                }
                w.ended
            };
            if !block.is_empty() && !speaking { speaking = true; tell(Played::Begins); }
            for t in words { tell(Played::Words(t)); }
            let when = Instant::now() + to.late();
            if !block.is_empty() { idle = Instant::now(); tell(Played::Sound(when, block.clone())); }
            block.resize(room, 0.0);
            to.write(&block)?;
            // Heard to its end, and nothing more comes, or not for a while.
            if speaking && idle.elapsed() > to.late().max(Duration::from_millis(60)) + Duration::from_millis(if ended { 0 } else { 1500 }) { speaking = false; to.over(); tell(Played::Over); }
            if !speaking && idle.elapsed() > Duration::from_secs(3) { return Ok(()); }
        }
    }
}

trait Speakers {
    /// Until there may be room, or `other` is set.
    fn wait(&mut self, other: HANDLE) -> Result<()>;
    fn room(&mut self) -> Result<usize>;
    fn write(&mut self, x: &[f32]) -> Result<()>;
    /// How long until what is written now is heard.
    fn late(&self) -> Duration;
    fn hush(&mut self) -> Result<()>;
    fn over(&self) {}
}

struct Live { id: String, client: IAudioClient, to: IAudioRenderClient, event: HANDLE, padding: usize, latency: Duration, looked: Instant }
impl Drop for Live { fn drop(&mut self) { let _ = unsafe { self.client.Stop() }; let _ = unsafe { CloseHandle(self.event) }; } }
impl Live {
    fn new() -> Result<Live> {
        let device = Device::pick(eRender, None)?;
        let client: IAudioClient2 = device.client()?;
        let how = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: AudioCategory_Speech, ..Default::default() };
        let _ = unsafe { client.SetClientProperties(&how) };
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, CONVERTED, 1_000_000, 0, &one_channel(RATE), None) }?;
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        let to = match unsafe { client.SetEventHandle(event).and_then(|_| client.GetService()) } { Ok(t) => t, Err(e) => { let _ = unsafe { CloseHandle(event) }; return Err(e); } };
        let latency = Duration::from_nanos(unsafe { client.GetStreamLatency() }.unwrap_or(0).max(0) as u64 * 100);
        let live = Live { id: device.id.clone(), client: client.into(), to, event, padding: 0, latency, looked: Instant::now() };
        live.put(&[0.0; AHEAD])?;
        unsafe { live.client.Start() }?;
        Ok(live)
    }
    fn put(&self, x: &[f32]) -> Result<()> {
        if x.is_empty() { return Ok(()); }
        let p = unsafe { self.to.GetBuffer(x.len() as u32) }?;
        // SAFETY: room for just as many pieces was asked for, and each is one f32.
        if !p.is_null() { unsafe { std::ptr::copy_nonoverlapping(x.as_ptr(), p.cast(), x.len()) }; }
        unsafe { self.to.ReleaseBuffer(x.len() as u32, 0) }
    }
}
impl Speakers for Live {
    fn wait(&mut self, other: HANDLE) -> Result<()> {
        unsafe { WaitForMultipleObjects(&[other, self.event], false, 200) };
        // Another one is used now: what waits goes there.
        if self.looked.elapsed() > Duration::from_secs(1) { self.looked = Instant::now(); if Device::pick(eRender, None)?.id != self.id { return Err(AUDCLNT_E_DEVICE_INVALIDATED.into()); } }
        Ok(())
    }
    fn room(&mut self) -> Result<usize> { self.padding = unsafe { self.client.GetCurrentPadding() }? as usize; Ok(AHEAD.saturating_sub(self.padding)) }
    fn write(&mut self, x: &[f32]) -> Result<()> { self.put(x)?; self.padding += x.len(); Ok(()) }
    fn late(&self) -> Duration { self.latency + Duration::from_secs_f32(self.padding as f32 / RATE as f32) }
    fn hush(&mut self) -> Result<()> { unsafe { self.client.Stop() } }
}

/// Goes at the pace of real ones. The file is whole each time something is over.
struct Paper { file: PathBuf, start: Instant, all: Vec<f32> }
impl Paper { fn new(file: PathBuf) -> Result<Paper> { Ok(Paper { file, start: Instant::now(), all: Vec::new() }) } }
impl Speakers for Paper {
    fn wait(&mut self, other: HANDLE) -> Result<()> { unsafe { WaitForSingleObject(other, 5) }; Ok(()) }
    fn room(&mut self) -> Result<usize> { Ok(((self.start.elapsed().as_secs_f64() * RATE as f64) as usize + AHEAD).saturating_sub(self.all.len())) }
    fn write(&mut self, x: &[f32]) -> Result<()> {
        #[cfg(debug_assertions)]
        crate::room::goes_out(self.start + Duration::from_secs_f64(self.all.len() as f64 / RATE as f64), x);
        self.all.extend_from_slice(x);
        Ok(())
    }
    fn late(&self) -> Duration { Duration::from_secs_f32(AHEAD as f32 / RATE as f32) }
    fn hush(&mut self) -> Result<()> { let heard = (self.start.elapsed().as_secs_f64() * RATE as f64) as usize; self.all.truncate(heard); self.over(); Ok(()) }
    fn over(&self) { let _ = write_wav(&self.file, &self.all, RATE); }
}
