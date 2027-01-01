//! Sound as numbers: files, rates, loudness.
use std::path::Path;

/// 16 kHz, one channel: what every model here wants.
pub const RATE: usize = 16_000;

/// A WAV file of whatever kind, as 16 kHz with one channel.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (x, rate) = of_wav(&b).ok_or("it is no WAV file that can be read")?;
    Ok(to_rate(&x, rate, RATE))
}
pub(crate) fn of_wav(b: &[u8]) -> Option<(Vec<f32>, usize)> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" { return None; }
    let word = |i: usize| b.get(i..i + 2).map(|w| u16::from_le_bytes([w[0], w[1]]));
    let long = |i: usize| b.get(i..i + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize);
    let (mut i, mut kind, mut channels, mut rate, mut bits) = (12, 1, 1, RATE, 16);
    loop {
        let (id, n) = (b.get(i..i + 4)?, long(i + 4)?);
        if id == b"fmt " { (kind, channels, rate, bits) = (word(i + 8)?, word(i + 10)?.max(1) as usize, long(i + 12)?.max(1), word(i + 22)?); }
        if id == b"data" {
            let d = b.get(i + 8..(i + 8).saturating_add(n).min(b.len()))?;
            let one: Vec<f32> = match (kind, bits) {
                (_, 16) => d.as_chunks::<2>().0.iter().map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0).collect(),
                (_, 24) => d.as_chunks::<3>().0.iter().map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) as f64 / 2147483648.0) as f32).collect(),
                (3, 32) | (0xFFFE, 32) => d.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect(),
                _ => return None,
            };
            return Some((one.chunks(channels).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect(), rate));
        }
        i = i.checked_add(8)?.checked_add(n)?.checked_add(n & 1)?;
    }
}
/// As 16-bit PCM.
pub fn write_wav(path: &Path, x: &[f32], rate: usize) -> std::io::Result<()> {
    let n = (x.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + x.len() * 2);
    for p in [b"RIFF".as_slice(), &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &(rate as u32).to_le_bytes(), &(rate as u32 * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()] { b.extend_from_slice(p); }
    for s in x { b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
    std::fs::write(path, b)
}

/// To another rate at once, for whole pieces of sound.
pub fn to_rate(x: &[f32], from: usize, to: usize) -> Vec<f32> { if from == to { return x.to_vec(); } let mut r = Rate::new(from, to); let mut out = r.add(x); out.extend(r.end()); out }

/// Changes the rate of sound that comes in pieces, with a windowed sinc: what is too high for the new rate is taken away first, or it
/// would come back as noise in the middle of the voice.
pub struct Rate { step: f64, /** How far out the filter reaches, in samples that come in. */ reach: usize, table: Vec<f32>, had: Vec<f32>, at: f64 }
const FINE: usize = 64;
impl Rate {
    pub fn new(from: usize, to: usize) -> Rate {
        let (from, to) = (from.max(1) as f64, to.max(1) as f64);
        let low = (to / from).min(1.0) * 0.95;
        let reach = (16.0 / low).ceil() as usize;
        let table = (0..=reach * FINE).map(|i| {
            let x = i as f64 / FINE as f64;
            let (a, w) = (std::f64::consts::PI * x * low, 0.5 + 0.5 * (std::f64::consts::PI * x / reach as f64).cos());
            (low * w * if a < 1e-9 { 1.0 } else { a.sin() / a }) as f32
        }).collect();
        Rate { step: from / to, reach, table, had: vec![0.0; reach], at: reach as f64 }
    }
    pub fn add(&mut self, x: &[f32]) -> Vec<f32> {
        self.had.extend_from_slice(x);
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 1);
        while (self.at as usize) + self.reach < self.had.len() {
            let (i, part) = (self.at as usize, self.at.fract());
            let near = |d: f64| { let p = d * FINE as f64; let k = p as usize; match (self.table.get(k), self.table.get(k + 1)) { (Some(a), Some(b)) => a + (b - a) * p.fract() as f32, _ => 0.0 } };
            let from = i + 1 - self.reach;
            out.push(self.had[from..=i + self.reach].iter().enumerate().map(|(k, v)| v * near(((from + k) as f64 - i as f64 - part).abs())).sum());
            self.at += self.step;
        }
        let gone = (self.at as usize).saturating_sub(self.reach).min(self.had.len());
        self.had.drain(..gone);
        self.at -= gone as f64;
        out
    }
    /// What is still inside.
    pub fn end(&mut self) -> Vec<f32> { let quiet = vec![0.0; self.reach]; self.add(&quiet) }
}
/// The mean loudness, 0 to 1.
pub fn loud(x: &[f32]) -> f32 { if x.is_empty() { 0.0 } else { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() } }

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hz: f64, rate: usize, n: usize) -> Vec<f32> { (0..n).map(|i| (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin() as f32 * 0.5).collect() }
    #[test]
    fn another_rate_keeps_the_voice_and_takes_away_what_is_too_high() {
        for from in [44_100, 48_000, 8_000, 96_000] {
            let (x, want) = (tone(440.0, from, from), tone(440.0, RATE, RATE));
            // In pieces of every size, as a microphone gives them.
            let mut r = Rate::new(from, RATE);
            let mut out = Vec::new();
            for (i, p) in x.chunks(441).enumerate() { let (a, b) = p.split_at(i % p.len()); out.extend(r.add(a)); out.extend(r.add(b)); }
            out.extend(r.end());
            assert!(out.len().abs_diff(RATE) < 40, "{from}: {}", out.len());
            let off = out[200..15_000].iter().zip(&want[200..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(off < 0.02, "{from}: {off}");
        }
        assert!(loud(&to_rate(&tone(11_000.0, 48_000, 48_000), 48_000, RATE)[200..15_000]) < 0.004);
    }
    #[test]
    fn files_come_back_as_they_went_and_broken_ones_do_no_harm() {
        let p = std::env::temp_dir().join(format!("wf-voice-{}.wav", std::process::id()));
        let x = tone(300.0, RATE, 5000);
        write_wav(&p, &x, RATE).unwrap();
        assert!(read_wav(&p).unwrap().iter().zip(&x).all(|(a, b)| (a - b).abs() < 0.0002));
        let whole = std::fs::read(&p).unwrap();
        for n in [0, 3, 11, 13, 20, 43, 44, 45, 300] { let _ = of_wav(&whole[..n]); }
        let mut huge = whole.clone();
        huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(of_wav(&huge).unwrap().0.len(), 5000);
        std::fs::remove_file(p).unwrap();
    }
}
