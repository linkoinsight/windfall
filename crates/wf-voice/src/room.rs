//! For tests only, and not in the program that people get: a small loudspeaker in a room, so that what we say comes back into the microphone.
use crate::sound::{RATE, Rate};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

/// Lets through the middle of the band only, bends it where it is loud, and gives it back late and with reflections that die away.
pub struct Room { gain: f32, late: i64, bend: f32, low: f32, high: f32, before: f32, air: Vec<f32>, from: i64, back: Vec<(i64, f32)> }
impl Room {
    pub fn new(gain: f32, late_ms: usize, bend: f32) -> Room {
        let mut s = 5u32;
        let mut r = || { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (s >> 8) as f32 / (1 << 23) as f32 - 1.0 };
        let back = std::iter::once((0, 1.0)).chain((1..50).map(|i| { let at = i * 45 + (r().abs() * 40.0) as i64; (at, 0.6 * r() * (-3.0 * at as f32 / 2250.0).exp()) })).collect();
        Room { gain, late: late_ms as i64 * RATE as i64 / 1000, bend, low: 0.0, high: 0.0, before: 0.0, air: Vec::new(), from: 0, back }
    }
    /// Sounds from this sample on.
    pub fn sent(&mut self, at: i64, x: &[f32]) {
        if self.air.is_empty() { self.from = at; }
        self.air.resize((at - self.from).clamp(0, 1 << 24) as usize, 0.0);
        for v in x { self.high = 0.93 * (self.high + v - self.before); self.before = *v; self.low += 0.75 * (self.high - self.low); self.air.push((self.low * self.bend).tanh() / self.bend); }
    }
    pub fn heard(&self, at: i64) -> f32 { self.back.iter().filter_map(|(late, a)| Some(self.air.get(usize::try_from(at - self.from - self.late - late).ok()?)? * a)).sum::<f32>() * self.gain }
}

/// Between the two sound files: "<how loud> <how late, ms> <how bent> [raw]", with the last word our own filter does nothing.
struct Between { room: Room, start: Instant, at: i64, down: Rate }
static IT: LazyLock<Option<Mutex<Between>>> = LazyLock::new(|| {
    let all = std::env::var("WINDFALL_EAR_ROOM").ok()?;
    let mut n = all.split(' ').map_while(|n| n.parse::<f32>().ok());
    Some(Mutex::new(Between { room: Room::new(n.next()?, n.next()? as usize, n.next()?), start: Instant::now(), at: 0, down: Rate::new(crate::out::RATE, RATE) }))
});
pub fn is_raw() -> bool { std::env::var("WINDFALL_EAR_ROOM").is_ok_and(|a| a.ends_with("raw")) }
fn place(b: &Between, t: Instant) -> i64 { (t.saturating_duration_since(b.start).as_secs_f64() * RATE as f64) as i64 }
pub fn goes_out(t: Instant, x: &[f32]) {
    let Some(mut b) = IT.as_ref().map(|b| b.lock().unwrap_or_else(PoisonError::into_inner)) else { return };
    let at = place(&b, t);
    if (at - b.at).abs() > 160 { b.at = at; }
    let y = b.down.add(x);
    let at = b.at;
    b.room.sent(at, &y);
    b.at += y.len() as i64;
}
pub fn comes_in(t: Instant, x: &mut [f32]) {
    let Some(b) = IT.as_ref().map(|b| b.lock().unwrap_or_else(PoisonError::into_inner)) else { return };
    let at = place(&b, t);
    for (i, v) in x.iter_mut().enumerate() { *v += b.room.heard(at + i as i64); }
}
