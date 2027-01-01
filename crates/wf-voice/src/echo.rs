//! Takes our own voice out of what the microphone hears. We know what goes out; what comes back of it, how late and with which reflections, is learnt while
//! we speak: a Kalman filter for each frequency (Enzner and Vary 2006, in parts for a long echo), which by itself learns fast while only we are heard and hardly
//! at all while somebody speaks over us. What is left because speakers bend the sound is then turned down where it is ours.
use std::collections::VecDeque;

/// One step is 16 ms, and the filter reaches 256 ms back: from there on a room is quiet enough.
const N: usize = 256;
const PARTS: usize = 16;
const BINS: usize = N + 1;
/// Our own reckoning of when a sound is heard can be a little late.
const MARGIN: i64 = 320;
#[derive(Clone, Copy, Default)]
struct C { r: f32, i: f32 }
impl C { fn power(self) -> f32 { self.r * self.r + self.i * self.i } }

pub struct Echo {
    fft: Fft,
    /** What went out, and at which sample of the common time it begins. */ sent: VecDeque<f32>, sent_from: i64,
    /** Heard and not yet worked on, and where that begins. */ wait: Vec<f32>, wait_from: i64,
    /** The last steps of what went out, newest first. */ x: VecDeque<Vec<C>>, /** The room as it is known, how unsure that is, and what is heard beside us. */ h: Vec<Vec<C>>, p: Vec<Vec<f32>>, beside: Vec<f32>,
    /** For the second part, smoothed: what is left, what was taken away, and how much of the one is in the other. */ left: Vec<f32>, ours: Vec<f32>, both: Vec<f32>, both_ours: Vec<f32>, gain: Vec<f32>, tail: [Vec<f32>; 3], before: Vec<f32>,
    /** How loud it is before and after, lately, and how much was left of ours alone in the last seconds: 1 is all of it. */ whole: f32, rest: f32, lately: f32,
    pub off: bool,
}
impl Default for Echo { fn default() -> Echo { Echo::new() } }
impl Echo {
    pub fn new() -> Echo {
        let row = || vec![C::default(); BINS];
        Echo { fft: Fft::new(), sent: VecDeque::new(), sent_from: 0, wait: Vec::new(), wait_from: 0, x: (0..PARTS).map(|_| row()).collect(), h: (0..PARTS).map(|_| row()).collect(), p: (0..PARTS).map(|i| vec![0.2 * 0.85f32.powi(i as i32); BINS]).collect(), beside: vec![0.0; BINS],
            left: vec![0.0; BINS], ours: vec![0.0; BINS], both: vec![0.0; BINS], both_ours: vec![0.0; BINS], gain: vec![1.0; BINS], tail: std::array::from_fn(|_| vec![0.0; N]), before: vec![0.0; N], whole: 0.0, rest: 0.0, lately: 1.0, off: false }
    }
    /// What goes out, in 16 kHz, from this sample of the common time on.
    pub fn sent(&mut self, at: i64, x: &[f32]) {
        let end = self.sent_from + self.sent.len() as i64;
        if self.sent.is_empty() || at > end + 16_000 { self.sent.clear(); self.sent_from = at; }
        // Reckoned a little otherwise each time, but it is one sound.
        else if at > end + 480 { self.sent.extend(std::iter::repeat_n(0.0, (at - end) as usize)); }
        self.sent.extend(x);
        let more = self.sent.len().saturating_sub(16_000 * 4);
        self.sent.drain(..more);
        self.sent_from += more as i64;
    }
    /// It was cut off: from here on nothing went out.
    pub fn cut(&mut self, at: i64) { self.sent.truncate((at - self.sent_from).max(0) as usize); }
    /// Whether something of ours can be in what is heard now.
    pub fn is_on(&self, at: i64) -> bool { !self.off && !self.sent.is_empty() && at < self.sent_from + (self.sent.len() + N * PARTS) as i64 }

    /// How much of what is heard is somebody else, 0 to 1. None while that cannot be said: nothing is known of the room yet, or it is not to be learnt (what goes
    /// through the air as radio first comes later than we look back). Measured in five made-up rooms: of ours 0.00 to 0.08, of somebody as loud as we 0.8,
    /// at half that 0.5, at a quarter 0.2.
    pub fn theirs(&self) -> Option<f32> { (self.lately < 0.15).then(|| (self.rest / self.whole.max(1e-9)).min(1.0)) }

    /// The same sound without our voice, at most 32 ms later. With nothing of ours in the air it is given back as it is.
    pub fn clean(&mut self, at: i64, x: &[f32]) -> Vec<f32> {
        if self.wait.is_empty() {
            if !self.is_on(at) { return x.to_vec(); }
            self.wait_from = at;
        }
        self.wait.extend_from_slice(x);
        let mut out = Vec::with_capacity(x.len() + N);
        let mut done = 0;
        while let Some(d) = self.wait.get(done..done + N) {
            let d = d.to_vec();
            let from = self.wait_from + done as i64 + MARGIN - self.sent_from;
            let new: Vec<f32> = (from..from + N as i64).map(|i| usize::try_from(i).ok().and_then(|i| self.sent.get(i)).copied().unwrap_or(0.0)).collect();
            let clean = self.step(&new, &d);
            let l = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>() / N as f32;
            // It rises faster than it falls, so that the end of a word, which is a little late, does not look like somebody.
            let (whole, rest) = (l(&d) - self.whole, l(&clean) - self.rest);
            self.whole += if whole > 0.0 { 0.25 } else { 0.08 } * whole;
            self.rest += if rest > 0.0 { 0.15 } else { 0.1 } * rest;
            if l(&new) > 1e-5 { self.lately += 0.01 * ((self.rest / self.whole.max(1e-9)).min(1.0) - self.lately); }
            out.extend(clean);
            done += N;
        }
        self.wait.drain(..done);
        self.wait_from += done as i64;
        if !self.is_on(self.wait_from) { out.append(&mut self.wait); self.quiet(); }
        out
    }
    /// What was learnt of the room stays for the next time.
    fn quiet(&mut self) { for x in &mut self.x { x.fill(C::default()); } self.before.fill(0.0); for t in &mut self.tail { t.fill(0.0); } self.gain.fill(1.0); for p in &mut self.p { for v in p { *v = v.max(0.05); } } }

    fn step(&mut self, new: &[f32], d: &[f32]) -> Vec<f32> {
        let (fft, bins) = (&self.fft, 0..BINS);
        let mut row = self.x.pop_back().unwrap_or_default();
        fft.forward(&self.before, new, &mut row);
        self.before.copy_from_slice(new);
        self.x.push_front(row);
        let mut y = vec![C::default(); BINS];
        for (x, h) in self.x.iter().zip(&self.h) { for k in bins.clone() { y[k].r += x[k].r * h[k].r - x[k].i * h[k].i; y[k].i += x[k].r * h[k].i + x[k].i * h[k].r; } }
        let ours = fft.back(&y);
        let e: Vec<f32> = d.iter().zip(&ours[N..]).map(|(d, y)| d - y).collect();
        let mut spectrum = vec![C::default(); BINS];
        fft.forward(&[0.0; N], &e, &mut spectrum);

        // How sure it is of each frequency says how much it learns from what is left.
        let mut sum = vec![1e-6f32; BINS];
        for (x, p) in self.x.iter().zip(&self.p) { for k in bins.clone() { sum[k] += 0.5 * p[k] * x[k].power(); } }
        for k in bins.clone() { self.beside[k] = 0.8 * self.beside[k] + 0.2 * spectrum[k].power(); sum[k] += self.beside[k]; }
        for ((x, h), p) in self.x.iter().zip(&mut self.h).zip(&mut self.p) {
            for k in bins.clone() {
                let m = p[k] / sum[k];
                let e = spectrum[k];
                h[k].r += m * (x[k].r * e.r + x[k].i * e.i);
                h[k].i += m * (x[k].r * e.i - x[k].i * e.r);
                p[k] = (0.998 * (1.0 - 0.5 * m * x[k].power()).max(0.0) * p[k] + 0.002 * h[k].power()).clamp(1e-7, 10.0);
            }
            // Each part answers for its own 16 ms only.
            let mut t = fft.back(h);
            t[N..].fill(0.0);
            fft.forward(&t[..N], &t[N..], h);
        }
        self.turn_down(&e, &ours[N..])
    }
    /// The second part. How loudly what is left rises and falls together with what was taken away tells how much of it is still ours.
    fn turn_down(&mut self, e: &[f32], y: &[f32]) -> Vec<f32> {
        // Steps that lie half over each other, faded in and out.
        let faded = |x: &mut Vec<f32>| for (i, v) in x.iter_mut().enumerate() { *v *= (std::f32::consts::PI * (i as f32 + 0.5) / (2 * N) as f32).sin(); };
        let fft = &self.fft;
        let [es, ys] = &mut [(0, e), (1, y)].map(|(i, new)| { let mut w = [&self.tail[i][..], new].concat(); faded(&mut w); let mut s = Vec::new(); fft.forward(&w[..N], &w[N..], &mut s); s });
        self.tail[0].copy_from_slice(e);
        self.tail[1].copy_from_slice(y);
        for k in 0..BINS {
            let (pe, py) = (es[k].power(), ys[k].power());
            let (de, dy) = (pe - self.left[k], py - self.ours[k]);
            self.left[k] += 0.1 * de;
            self.ours[k] += 0.1 * dy;
            self.both[k] = 0.97 * self.both[k] + 0.03 * de * dy;
            self.both_ours[k] = 0.97 * self.both_ours[k] + 0.03 * dy * dy;
            let share = (self.both[k] / (self.both_ours[k] + 1e-9)).clamp(0.0, 1.0);
            let still = 4.0 * share * py.max(self.ours[k]);
            let g = (1.0 - still / (pe + 1e-9)).max(0.02).sqrt();
            // Up at once, for somebody may begin to speak; down a little slower.
            self.gain[k] = if g > self.gain[k] { g } else { 0.6 * self.gain[k] + 0.4 * g };
            es[k].r *= self.gain[k];
            es[k].i *= self.gain[k];
        }
        let mut out = self.fft.back(es);
        faded(&mut out);
        for (v, over) in out.iter_mut().zip(&self.tail[2]) { *v += over; }
        self.tail[2] = out.split_off(N);
        out
    }
}

/// Of 2 N numbers, real ones on one side.
struct Fft { turn: Vec<C>, place: Vec<u16> }
impl Fft {
    fn new() -> Fft {
        let n = 2 * N;
        let bits = n.trailing_zeros();
        Fft { turn: (0..N).map(|i| { let a = -std::f32::consts::TAU * i as f32 / n as f32; C { r: a.cos(), i: a.sin() } }).collect(), place: (0..n).map(|i| ((i as u32).reverse_bits() >> (32 - bits)) as u16).collect() }
    }
    fn run(&self, b: &mut [C]) {
        for (i, j) in self.place.iter().enumerate() { let j = *j as usize; if i < j { b.swap(i, j); } }
        let mut half = 1;
        while half < 2 * N {
            for group in b.chunks_exact_mut(2 * half) {
                let (low, high) = group.split_at_mut(half);
                for (k, (l, h)) in low.iter_mut().zip(high).enumerate() {
                    let w = self.turn[k * (N / half)];
                    let t = C { r: h.r * w.r - h.i * w.i, i: h.r * w.i + h.i * w.r };
                    (*h, *l) = (C { r: l.r - t.r, i: l.i - t.i }, C { r: l.r + t.r, i: l.i + t.i });
                }
            }
            half *= 2;
        }
    }
    fn forward(&self, a: &[f32], b: &[f32], out: &mut Vec<C>) {
        let mut all: Vec<C> = a.iter().chain(b).map(|r| C { r: *r, i: 0.0 }).collect();
        all.resize(2 * N, C::default());
        self.run(&mut all);
        out.clear();
        out.extend_from_slice(&all[..BINS]);
    }
    fn back(&self, x: &[C]) -> Vec<f32> {
        // Turned over it is the same way as there.
        let mut all: Vec<C> = (0..2 * N).map(|k| if k <= N { C { r: x[k].r, i: -x[k].i } } else { let m = x[2 * N - k]; C { r: m.r, i: m.i } }).collect();
        self.run(&mut all);
        all.iter().map(|c| c.r / (2 * N) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::Room;
    use crate::sound::loud;
    /// Something like a voice: tones that come and go, over a hiss that does too.
    fn voice(seed: u32, n: usize) -> Vec<f32> {
        let mut s = seed;
        let mut r = move || { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (s >> 8) as f32 / (1 << 23) as f32 - 1.0 };
        let (mut on, mut hz, mut a, mut out) = (0.0f32, 120.0f32, 0.0f32, Vec::with_capacity(n));
        for i in 0..n {
            if i % 1600 == 0 { on = (r() * 1.6).clamp(0.0, 1.0); hz = 150.0 + 60.0 * r(); }
            a += 0.002 * (on - a);
            let t = i as f32 / 16_000.0;
            out.push(a * (0.12 * (1..12).map(|k| (std::f32::consts::TAU * hz * k as f32 * t).sin() / k as f32).sum::<f32>() + 0.08 * r()));
        }
        out
    }
    fn room(x: &[f32], gain: f32, late_ms: usize, bend: f32) -> Vec<f32> { let mut r = Room::new(gain, late_ms, bend); r.sent(0, x); (0..x.len() as i64).map(|i| r.heard(i)).collect() }
    fn through(e: &mut Echo, ours: &[f32], heard: &[f32]) -> Vec<f32> {
        // Told 40 ms before it sounds, and in the uneven pieces in which it comes.
        e.sent(0, &ours[..640]);
        let (mut i, mut out) = (0, Vec::new());
        for n in [160, 480, 7, 320, 512].into_iter().cycle() {
            let to = (i + n).min(heard.len());
            if (i + 640) < ours.len() { e.sent(i as i64 + 640, &ours[i + 640..(to + 640).min(ours.len())]); }
            out.extend(e.clean(i as i64, &heard[i..to]));
            i = to;
            if i == heard.len() { return out; }
        }
        out
    }
    fn less(a: &[f32], b: &[f32]) -> f32 { 20.0 * (loud(a) / loud(b).max(1e-7)).log10() }
    #[test]
    fn our_own_voice_goes_and_theirs_stays() {
        let (ours, theirs) = (voice(3, 16_000 * 8), voice(77, 16_000 * 2));
        for (gain, late, bend) in [(0.5, 60, 0.5), (0.2, 20, 2.0), (1.0, 120, 2.0), (0.5, 170, 1.0)] {
            let mut heard = room(&ours, gain, late, bend);
            let alone = heard.clone();
            for (h, t) in heard[16_000 * 6..].iter_mut().zip(&theirs) { *h += t; }
            for off in [false, true] {
                let mut e = Echo { off, ..Echo::new() };
                let out = through(&mut e, &ours, &heard);
                assert!(out.len().abs_diff(heard.len()) <= N);
                let gone = less(&alone[16_000 * 3..16_000 * 6], &out[16_000 * 3..16_000 * 6]);
                // Without the filter nothing goes: then this test would not hold.
                if off { assert!(gone < 1.0); continue; }
                assert!(gone > 14.0, "{gain} {late} {bend}: only {gone} dB of ours went");
                let lag = N;
                let off: Vec<f32> = out[16_000 * 6 + lag..].iter().zip(&theirs).map(|(o, t)| o - t).collect();
                let good = less(&theirs[..off.len()], &off);
                assert!(good > 6.0, "{gain} {late} {bend}: theirs is only {good} dB over what was done to it");
            }
        }
    }
    #[test]
    fn with_nothing_of_ours_in_the_air_it_does_nothing() {
        let (mut e, x) = (Echo::new(), voice(4, 5000));
        assert_eq!(e.clean(0, &x), x);
        e.sent(10_000, &x);
        assert!(e.is_on(12_000) && !e.is_on(30_000));
        assert_eq!(e.clean(40_000, &x), x);
        // Cut off: what was still to come was never heard.
        e.sent(50_000, &x);
        e.cut(50_100);
        assert!(!e.is_on(55_000));
        // Whatever comes, in whatever order, it does not fall.
        for at in [i64::from(i32::MIN), 0, 1 << 40, 50_050] { e.sent(at, &x[..300]); let _ = e.clean(at, &x[..700]); }
        assert!(e.clean(50_060, &[f32::MAX, 0.0, -1.0]).len() <= 1024);
    }
}
