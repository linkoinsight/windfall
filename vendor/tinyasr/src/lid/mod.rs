// Changed for Windfall: see ../../../README.md.
//! Which language is spoken (tinylid): Whisper-tiny's encoder, attention pooling and a linear head over 78 languages and "other", weights in 4 bits.
//! Heard on the thread that asks, or on those of [`crate::Threads::with`].

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

use crate::kernels::{Linear, Packed, Quant, Weight, gelu_inplace, gemm, gemm_attn_qk, gemm_attn_wv, layer_norm_inplace, ln, softmax_inplace};
use crate::par;
use crate::pool::{clear, give};

/// Sample rate `predict` expects.
const SAMPLE_RATE: u32 = 16_000;
const N_FFT: usize = 400;
const HOP: usize = 160;
const N_BINS: usize = N_FFT / 2 + 1;
const MAX_SAMPLES: usize = 30 * SAMPLE_RATE as usize;
const MAX_POS: usize = MAX_SAMPLES / HOP / 2; // 1500 encoder frames (50 per second)

struct Layer {
    ln1: (Vec<f32>, Vec<f32>),
    qkv: Linear, // fused [q * (1/sqrt(dh)); k; v] (3d x d)
    o: Linear,
    ln2: (Vec<f32>, Vec<f32>),
    fc1: Linear,
    fc2: Linear,
}

/// A loaded model. Immutable after loading, so one instance can serve concurrent `predict` calls.
pub struct Model {
    n_mels: usize,
    d: usize,
    heads: usize,
    langs: Vec<String>,
    sisters: Vec<Vec<usize>>, // per language: its close languages (see `restrict`)
    mel_filters: Packed, // n_mels x N_BINS
    fft: Fft400,         // 400-point Hann-windowed FFT (16 x 25 Cooley-Tukey)
    pos: Vec<f32>,       // MAX_POS x d sinusoids
    conv1: Linear,
    conv2: Linear,
    layers: Vec<Layer>,
    ln_out: (Vec<f32>, Vec<f32>),
    pool: Vec<f32>,
    pool_b: Vec<f32>,
    norm: (Vec<f32>, Vec<f32>),
    head: Linear,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], &'static str> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or("model file truncated")?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<usize, &'static str> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }

    fn f32s(&mut self, n: usize) -> Result<Vec<f32>, &'static str> {
        Ok(self.take(n.checked_mul(4).ok_or("model file truncated")?)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect())
    }

    /// A tensor as written by export_rust.py: f32, or 4-bit with an fp16 scale per `group` weights.
    fn mat(&mut self, rows: usize, cols: usize) -> Result<Vec<f32>, &'static str> {
        let kind = self.u8()?;
        if self.u32()? != rows || self.u32()? != cols {
            return Err("unexpected tensor shape");
        }
        let n = rows.checked_mul(cols).ok_or("unexpected tensor shape")?;
        let data = match kind {
            0 => self.f32s(n)?,
            1 => {
                let group = self.u32()?;
                if group == 0 || n % group != 0 || n % 2 != 0 {
                    return Err("bad quantization group");
                }
                let scales: Vec<f32> = self
                    .take(n / group * 2)?
                    .chunks_exact(2)
                    .map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]])))
                    .collect();
                let packed = self.take(n / 2)?;
                (0..n).map(|i| (((packed[i / 2] >> (4 * (i % 2))) & 15) as f32 - 8.0) * scales[i / group]).collect()
            }
            _ => return Err("unknown tensor kind"),
        };
        Ok(data)
    }

    /// Load a linear weight (rows x cols): keeps INT4 weights quantized (`Quant`) when group divides cols and is a
    /// multiple of 16, else packs as f32.
    #[cold]
    fn weight(&mut self, rows: usize, cols: usize) -> Result<Weight, &'static str> {
        let kind = self.u8()?;
        if self.u32()? != rows || self.u32()? != cols {
            return Err("unexpected tensor shape");
        }
        let n = rows.checked_mul(cols).ok_or("unexpected tensor shape")?;
        match kind {
            0 => Ok(Weight::F32(Packed::from_rows(&self.f32s(n)?, rows, cols))),
            1 => {
                let group = self.u32()?;
                if group == 0 || n % group != 0 || n % 2 != 0 {
                    return Err("bad quantization group");
                }
                let scales: Vec<f32> = self
                    .take(n / group * 2)?
                    .chunks_exact(2)
                    .map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]])))
                    .collect();
                let packed = self.take(n / 2)?;
                if cols % group == 0 && group % 16 == 0 {
                    let gpr = cols / group;
                    let q = Quant::new(
                        rows,
                        cols,
                        group,
                        true,
                        |j, kk| {
                            let i = j * cols + kk;
                            let b = packed[i / 2];
                            (if i % 2 == 0 { b & 15 } else { b >> 4 }) as i8 - 8
                        },
                        |j, c| scales[j * gpr + c],
                    );
                    Ok(Weight::Int(q))
                } else {
                    let data: Vec<f32> = (0..n).map(|i| (((packed[i / 2] >> (4 * (i % 2))) & 15) as f32 - 8.0) * scales[i / group]).collect();
                    Ok(Weight::F32(Packed::from_rows(&data, rows, cols)))
                }
            }
            _ => Err("unknown tensor kind"),
        }
    }

    fn linear(&mut self, rows: usize, cols: usize, bias: bool) -> Result<Linear, &'static str> {
        let w = self.weight(rows, cols)?;
        let b = if bias { Some(self.vec(rows)?) } else { None };
        Ok(Linear { w, b })
    }

    /// Read `q` (d x d), `q_b` (d), `k` (d x d, no bias), `v` (d x d), `v_b` (d),
    /// baking `q_scale = 1/sqrt(dh)` into `q` and fusing all three into one (3d x d) `Linear`.
    #[cold]
    fn linear_qkv(&mut self, d: usize, q_scale: f32) -> Result<Linear, &'static str> {
        let read_raw = |r: &mut Self| -> Result<(u8, usize, Vec<f32>, &'a [u8], Vec<f32>), &'static str> {
            let kind = r.u8()?;
            if r.u32()? != d || r.u32()? != d {
                return Err("unexpected tensor shape");
            }
            let n = d.checked_mul(d).ok_or("unexpected tensor shape")?;
            match kind {
                0 => Ok((0, 0, Vec::new(), &[], r.f32s(n)?)),
                1 => {
                    let group = r.u32()?;
                    if group == 0 || n % group != 0 || n % 2 != 0 {
                        return Err("bad quantization group");
                    }
                    let scales: Vec<f32> = r
                        .take(n / group * 2)?
                        .chunks_exact(2)
                        .map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]])))
                        .collect();
                    let packed = r.take(n / 2)?;
                    Ok((1, group, scales, packed, Vec::new()))
                }
                _ => Err("unknown tensor kind"),
            }
        };
        let (k0, g0, mut s0, p0, mut f0) = read_raw(self)?;
        let q_b = self.vec(d)?;
        let (k1, g1, s1, p1, f1) = read_raw(self)?;
        let (k2, g2, s2, p2, f2) = read_raw(self)?;
        let v_b = self.vec(d)?;
        // Bake q_scale into q weights and q_b.
        s0.iter_mut().for_each(|v| *v *= q_scale);
        f0.iter_mut().for_each(|v| *v *= q_scale);
        let mut bias = vec![0.0f32; 3 * d];
        for i in 0..d {
            bias[i] = q_b[i] * q_scale;
        }
        bias[2 * d..].copy_from_slice(&v_b);
        let w = if k0 == 1 && k1 == 1 && k2 == 1 && g0 == g1 && g0 == g2 && d % g0 == 0 && g0 % 16 == 0 {
            let gpr = d / g0;
            let q = Quant::new(
                3 * d,
                d,
                g0,
                true,
                |j, kk| {
                    let (pk, jj) = if j < d {
                        (p0, j)
                    } else if j < 2 * d {
                        (p1, j - d)
                    } else {
                        (p2, j - 2 * d)
                    };
                    let i = jj * d + kk;
                    let b = pk[i / 2];
                    (if i % 2 == 0 { b & 15 } else { b >> 4 }) as i8 - 8
                },
                |j, c| {
                    if j < d {
                        s0[j * gpr + c]
                    } else if j < 2 * d {
                        s1[(j - d) * gpr + c]
                    } else {
                        s2[(j - 2 * d) * gpr + c]
                    }
                },
            );
            Weight::Int(q)
        } else {
            let n = d * d;
            let mut data = Vec::with_capacity(3 * n);
            for (kind, g, sc, pk, fl) in [(k0, g0, &s0, p0, &f0), (k1, g1, &s1, p1, &f1), (k2, g2, &s2, p2, &f2)] {
                if kind == 0 {
                    data.extend_from_slice(fl);
                } else {
                    data.extend((0..n).map(|i| (((pk[i / 2] >> (4 * (i % 2))) & 15) as f32 - 8.0) * sc[i / g]));
                }
            }
            Weight::F32(Packed::from_rows(&data, 3 * d, d))
        };
        Ok(Linear { w, b: Some(bias) })
    }

    fn vec(&mut self, n: usize) -> Result<Vec<f32>, &'static str> {
        self.mat(n, 1)
    }
}

fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match exp {
        0 if man == 0 => sign,
        0 => {
            // subnormal: renormalize
            let (mut e, mut m) = (127 - 15 + 1, man);
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3ff) << 13)
        }
        31 => sign | 0x7f80_0000 | (man << 13),
        _ => sign | ((exp + 127 - 15) << 23) | (man << 13),
    };
    f32::from_bits(bits)
}

impl Model {
    /// Parse a model file produced by `export_rust.py`.
    #[cold]
    pub fn from_bytes(buf: &[u8]) -> Result<Model, &'static str> {
        let mut r = Reader { buf, pos: 0 };
        if r.take(4)? != b"TLID" || r.u32()? != 1 {
            return Err("not a tinylid v1 model file");
        }
        let (n_mels, d, heads, n_layers, n_langs) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        if heads == 0 || d < 4 || d % heads != 0 || d % 2 != 0 || n_langs == 0 || n_layers > 64 || !(1..=1024).contains(&n_mels) || d > 8192 || n_langs > 4096 {
            return Err("bad model header");
        }
        let ffn = (0..n_layers).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?;
        if ffn.iter().any(|&f| f > 65536) {
            return Err("bad model header");
        }
        // A code may carry its close languages after a NUL ("uk\0ru"): older runtimes hand codes out NUL-terminated
        // (C ABI, wasm), so they still see "uk" and the file stays loadable everywhere.
        let mut langs = Vec::with_capacity(n_langs);
        let mut sister_names = Vec::with_capacity(n_langs);
        for _ in 0..n_langs {
            let len = r.u8()? as usize;
            let raw = String::from_utf8(r.take(len)?.to_vec()).map_err(|_| "bad language code")?;
            let (code, rest) = raw.split_once('\0').unwrap_or((&raw, ""));
            langs.push(String::from(renamed(code)));
            sister_names.push(rest.split(',').filter(|c| !c.is_empty()).map(|c| String::from(renamed(c))).collect::<Vec<_>>());
        }
        let sisters = resolve_sisters(&langs, &sister_names);
        let mel_filters = Packed::from_rows(&r.f32s(n_mels * N_BINS)?, n_mels, N_BINS); // n_mels <= 1024: no overflow
        let conv1 = r.linear(d, n_mels * 3, true)?;
        let conv2 = r.linear(d, d * 3, true)?;
        let q_scale = 1.0 / ((d / heads) as f32).sqrt();
        let mut layers = Vec::with_capacity(n_layers);
        for &f in &ffn {
            layers.push(Layer {
                ln1: (r.vec(d)?, r.vec(d)?),
                qkv: r.linear_qkv(d, q_scale)?,
                o: r.linear(d, d, true)?,
                ln2: (r.vec(d)?, r.vec(d)?),
                fc1: r.linear(f, d, true)?,
                fc2: r.linear(d, f, true)?,
            });
        }
        let ln_out = (r.vec(d)?, r.vec(d)?);
        let pool = r.mat(1, d)?;
        let pool_b = r.vec(1)?;
        let norm = (r.vec(d)?, r.vec(d)?);
        let head = r.linear(n_langs, d, true)?;
        if r.pos != buf.len() {
            return Err("trailing bytes in model file");
        }
        Ok(Model {
            n_mels,
            d,
            heads,
            langs,
            sisters,
            mel_filters,
            fft: Fft400::new(),
            pos: sinusoids(MAX_POS, d),
            conv1,
            conv2,
            layers,
            ln_out,
            pool,
            pool_b,
            norm,
            head,
        })
    }

    /// Language codes (ISO 639-1 where one exists), in the order of `predict`'s output.
    pub fn languages(&self) -> &[String] {
        &self.langs
    }

    /// How likely each language is, for one channel at 16 kHz. Only the first 30 s are heard.
    pub fn predict(&self, audio: &[f32]) -> Vec<f32> {
        let n = audio.len().min(MAX_SAMPLES);
        // whole frames of the encoder (2 mel hops = 20 ms); at least one
        let padded = n.div_ceil(2 * HOP).max(1) * 2 * HOP;
        let mut x = vec![0.0; padded];
        x.iter_mut().zip(audio).for_each(|(x, a)| *x = if a.is_finite() { *a } else { 0.0 });
        let mel = self.log_mel(&x);
        let valid = (n / (2 * HOP)).clamp(1, padded / (2 * HOP));
        let probs = self.classify(&mel, padded / HOP, valid);
        give(mel);
        clear();
        probs
    }

    /// How likely each of `allowed` is, in their order; they come to 1 together with what went to none of them. A language that is not allowed
    /// counts for its likeliest close one that is (Ukrainian for Russian, where only Russian is spoken).
    pub fn among(&self, probs: &[f32], allowed: &[&str]) -> Vec<f32> {
        let p = restrict_probs(&self.langs, &self.sisters, probs, allowed);
        allowed.iter().map(|a| self.langs.iter().zip(&p).filter(|(l, _)| allows(a, l)).map(|(_, p)| *p).fold(0.0, f32::max)).collect()
    }

    /// Whisper log-mel: (frames x n_mels), frames = audio.len() / HOP.
    fn log_mel(&self, audio: &[f32]) -> Vec<f32> {
        let frames = audio.len() / HOP;
        let last = audio.len() as isize - 1;
        let mut power = crate::pool::any(frames * N_BINS);
        par::chunks_mut(&mut power, 64 * N_BINS, frames * 8_000, |blk, out| {
            let t0 = blk * 64;
            let mut win = [0.0f32; N_FFT];
            for (j, prow) in out.chunks_exact_mut(N_BINS).enumerate() {
                let t = t0 + j;
                let start = (t * HOP) as isize - (N_FFT / 2) as isize;
                if start >= 0 && (start as usize + N_FFT) <= audio.len() {
                    let s0 = start as usize;
                    win.copy_from_slice(&audio[s0..s0 + N_FFT]);
                } else {
                    for (k, v) in win.iter_mut().enumerate() {
                        let mut i = start + k as isize;
                        if i < 0 {
                            i = -i;
                        }
                        if i > last {
                            i = 2 * last - i;
                        }
                        *v = audio[i.clamp(0, last) as usize];
                    }
                }
                self.fft.power(&win, prow);
            }
        });
        let mut mel = gemm(&power, frames, &self.mel_filters, None);
        give(power);
        let mut max = f32::MIN;
        let log10_e = core::f32::consts::LOG10_E;
        for v in mel.iter_mut() {
            *v = ln(v.max(1e-10)) * log10_e;
            if *v > max {
                max = *v;
            }
        }
        for v in mel.iter_mut() {
            *v = (v.max(max - 8.0) + 4.0) / 4.0;
        }
        mel
    }

    fn classify(&self, mel: &[f32], frames: usize, valid: usize) -> Vec<f32> {
        let d = self.d;
        // conv1 (k=3, pad 1) + GELU, as a matmul over [mel channel][tap] columns
        let col = im2col(mel, frames, self.n_mels, frames, 1);
        let mut h = self.conv1.apply(&col, frames);
        give(col);
        gelu_inplace(&mut h);
        // conv2 (k=3, stride 2, pad 1) + GELU + positions
        let t = frames / 2;
        let col = im2col(&h, frames, d, t, 2);
        give(h);
        let mut x = self.conv2.apply(&col, t);
        give(col);
        gelu_inplace(&mut x);
        for (v, p) in x.iter_mut().zip(&self.pos) {
            *v += p;
        }
        for (i, layer) in self.layers.iter().enumerate() {
            // pooling reads only the first `valid` frames: the last layer computes just those rows
            let rows = if i + 1 == self.layers.len() { valid } else { t };
            let next = self.layer(&x, t, rows, layer);
            give(x);
            x = next;
        }
        layer_norm(&mut x, d, &self.ln_out.0, &self.ln_out.1);

        // attention pooling over the frames that saw real audio
        let mut score: Vec<f32> =
            x.chunks_exact(d).take(valid).map(|r| dot(r, &self.pool) + self.pool_b[0]).collect();
        softmax(&mut score);
        let mut pooled = vec![0.0; d];
        for (r, w) in x.chunks_exact(d).zip(&score) {
            pooled.iter_mut().zip(r).for_each(|(p, v)| *p += w * v);
        }
        give(x);
        layer_norm(&mut pooled, d, &self.norm.0, &self.norm.1);
        let mut probs = self.head.apply(&pooled, 1);
        softmax(&mut probs);
        probs
    }

    /// Pre-LN transformer layer (Whisper encoder) over x (t x d). Returns the first `rows` output
    /// rows only (all t rows still serve as keys/values).
    fn layer(&self, x: &[f32], t: usize, rows: usize, l: &Layer) -> Vec<f32> {
        let (d, heads) = (self.d, self.heads);
        let dh = d / heads;
        let mut h = x.to_vec();
        layer_norm(&mut h, d, &l.ln1.0, &l.ln1.1);
        let qkv = l.qkv.apply(&h, t);
        give(h);

        // the heads: independent, each on one thread
        let heads_out = par::map(heads, 2 * rows * t * dh * heads, |hd| {
            let col0 = hd * dh;
            let mut qh = crate::pool::any(rows * dh);
            for i in 0..rows {
                qh[i * dh..(i + 1) * dh].copy_from_slice(&qkv[i * 3 * d + col0..i * 3 * d + col0 + dh]);
            }
            let mut att = gemm_attn_qk(&qh, rows, &qkv, t, dh, 3 * d, d + col0);
            give(qh);
            att.chunks_exact_mut(t).for_each(softmax);
            let out = gemm_attn_wv(&att, rows, t, &qkv, dh, 3 * d, 2 * d + col0);
            give(att);
            out
        });
        give(qkv);
        let mut ctx = crate::pool::any(rows * d);
        for (hd, out) in heads_out.iter().enumerate() {
            let cols = hd * dh..(hd + 1) * dh;
            for i in 0..rows {
                ctx[i * d..][cols.clone()].copy_from_slice(&out[i * dh..(i + 1) * dh]);
            }
        }
        for out in heads_out {
            give(out);
        }
        let mut x: Vec<f32> = x[..rows * d].to_vec();
        let o = l.o.apply(&ctx, rows);
        give(ctx);
        x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
        give(o);

        let mut h = x.clone();
        layer_norm(&mut h, d, &l.ln2.0, &l.ln2.1);
        let mut f = l.fc1.apply(&h, rows);
        give(h);
        gelu_inplace(&mut f);
        let o = l.fc2.apply(&f, rows);
        give(f);
        x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
        give(o);
        x
    }
}

/// Rows of [channel][tap] for a k=3, pad=1 convolution over time-major input (frames x ch).
fn im2col(x: &[f32], frames: usize, ch: usize, out_frames: usize, stride: usize) -> Vec<f32> {
    let mut col = vec![0.0; out_frames * ch * 3];
    for (t, row) in col.chunks_exact_mut(ch * 3).enumerate() {
        for j in 0..3 {
            let src = (t * stride + j) as isize - 1;
            if src < 0 || src as usize >= frames {
                continue;
            }
            let s = &x[src as usize * ch..(src as usize + 1) * ch];
            for (i, v) in s.iter().enumerate() {
                row[i * 3 + j] = *v;
            }
        }
    }
    col
}

/// 400-point real-input Hann-windowed FFT via 16 x 25 Cooley-Tukey (25 = 5 x 5).
struct Fft400 {
    hann: [f32; N_FFT],
    tw16: [(f32, f32); 8],
    tw25: [(f32, f32); 25],
    tw400: [(f32, f32); N_FFT],
}

impl Fft400 {
    fn new() -> Self {
        let mut hann = [0.0f32; N_FFT];
        for n in 0..N_FFT {
            hann[n] = (0.5 - 0.5 * (2.0 * PI * n as f64 / N_FFT as f64).cos()) as f32;
        }
        let mut tw16 = [(0.0f32, 0.0f32); 8];
        for k in 0..8 {
            let a = -2.0 * PI * k as f64 / 16.0;
            tw16[k] = (a.cos() as f32, a.sin() as f32);
        }
        let mut tw25 = [(0.0f32, 0.0f32); 25];
        for k in 0..25 {
            let a = -2.0 * PI * k as f64 / 25.0;
            tw25[k] = (a.cos() as f32, a.sin() as f32);
        }
        let mut tw400 = [(0.0f32, 0.0f32); N_FFT];
        for k in 0..N_FFT {
            let a = -2.0 * PI * k as f64 / N_FFT as f64;
            tw400[k] = (a.cos() as f32, a.sin() as f32);
        }
        Self { hann, tw16, tw25, tw400 }
    }

    #[inline(always)]
    fn fft5(r: &mut [f32; 5], i: &mut [f32; 5]) {
        const C1: f32 = 0.309_017; // cos(2pi/5)
        const S1: f32 = 0.951_056_5; // sin(2pi/5)
        const C2: f32 = -0.809_017; // cos(4pi/5)
        const S2: f32 = 0.587_785_24; // sin(4pi/5)
        let (t1r, t1i) = (r[1] + r[4], i[1] + i[4]);
        let (t2r, t2i) = (r[2] + r[3], i[2] + i[3]);
        let (t3r, t3i) = (r[1] - r[4], i[1] - i[4]);
        let (t4r, t4i) = (r[2] - r[3], i[2] - i[3]);
        let (r0, i0) = (r[0], i[0]);
        r[0] = r0 + t1r + t2r;
        i[0] = i0 + t1i + t2i;
        let (m1r, m1i) = (r0 + C1 * t1r + C2 * t2r, i0 + C1 * t1i + C2 * t2i);
        let (m2r, m2i) = (r0 + C2 * t1r + C1 * t2r, i0 + C2 * t1i + C1 * t2i);
        let (s1r, s1i) = (S1 * t3i + S2 * t4i, -(S1 * t3r + S2 * t4r));
        let (s2r, s2i) = (S2 * t3i - S1 * t4i, -(S2 * t3r - S1 * t4r));
        r[1] = m1r + s1r;
        i[1] = m1i + s1i;
        r[4] = m1r - s1r;
        i[4] = m1i - s1i;
        r[2] = m2r + s2r;
        i[2] = m2i + s2i;
        r[3] = m2r - s2r;
        i[3] = m2i - s2i;
    }

    fn power(&self, x: &[f32; N_FFT], out: &mut [f32]) {
        const BITREV16: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
        // Stage 1: 25 x 16-point radix-2 FFTs over n = 25*n1 + n2, then twiddle by W_400^(k1*n2).
        let mut gr = [[0.0f32; 25]; 16];
        let mut gi = [[0.0f32; 25]; 16];
        for n2 in 0..25 {
            let mut rr = [0.0f32; 16];
            let mut ii = [0.0f32; 16];
            for n1 in 0..16 {
                let idx = 25 * n1 + n2;
                rr[BITREV16[n1]] = x[idx] * self.hann[idx];
            }
            for s in (0..16).step_by(2) {
                let (a, b) = (rr[s], rr[s + 1]);
                rr[s] = a + b;
                rr[s + 1] = a - b;
            }
            let mut len = 4;
            while len <= 16 {
                let half = len / 2;
                let step = 16 / len;
                for s in (0..16).step_by(len) {
                    for k in 0..half {
                        let (c, d) = self.tw16[k * step];
                        let (a, b) = (s + k, s + k + half);
                        let (xr, xi) = (rr[b] * c - ii[b] * d, rr[b] * d + ii[b] * c);
                        rr[b] = rr[a] - xr;
                        ii[b] = ii[a] - xi;
                        rr[a] += xr;
                        ii[a] += xi;
                    }
                }
                len <<= 1;
            }
            for k1 in 0..16 {
                let (c, d) = self.tw400[(k1 * n2) % N_FFT];
                gr[k1][n2] = rr[k1] * c - ii[k1] * d;
                gi[k1][n2] = rr[k1] * d + ii[k1] * c;
            }
        }
        // Stage 2: 16 x 25-point (5 x 5) FFTs; output bin k = 16*k2 + k1 for k < N_BINS (201).
        for k1 in 0..16 {
            let (ar, ai) = (&gr[k1], &gi[k1]);
            let mut tr = [[0.0f32; 5]; 5];
            let mut ti = [[0.0f32; 5]; 5];
            // 5 x 5-pt FFTs along m1 (stride 5)
            for m2 in 0..5 {
                let mut r = [ar[m2], ar[5 + m2], ar[10 + m2], ar[15 + m2], ar[20 + m2]];
                let mut i = [ai[m2], ai[5 + m2], ai[10 + m2], ai[15 + m2], ai[20 + m2]];
                Self::fft5(&mut r, &mut i);
                for q1 in 0..5 {
                    let (c, d) = self.tw25[(q1 * m2) % 25];
                    tr[q1][m2] = r[q1] * c - i[q1] * d;
                    ti[q1][m2] = r[q1] * d + i[q1] * c;
                }
            }
            // 5 x 5-pt FFTs along m2
            for q1 in 0..5 {
                Self::fft5(&mut tr[q1], &mut ti[q1]);
                for q2 in 0..5 {
                    let k2 = 5 * q2 + q1;
                    let k = 16 * k2 + k1;
                    if k < N_BINS {
                        out[k] = tr[q1][q2] * tr[q1][q2] + ti[q1][q2] * ti[q1][q2];
                    }
                }
            }
        }
    }
}

/// Whisper's fixed sinusoidal positions: [sin | cos].
fn sinusoids(len: usize, d: usize) -> Vec<f32> {
    let half = d / 2;
    let inc = (10000f64).ln() / (half - 1) as f64;
    let mut p = vec![0.0; len * d];
    for t in 0..len {
        for i in 0..half {
            let a = t as f64 * (-inc * i as f64).exp();
            p[t * d + i] = a.sin() as f32;
            p[t * d + half + i] = a.cos() as f32;
        }
    }
    p
}

/// Close-language groups for model files that carry none (written before the groups were stored in the file).
const DEFAULT_GROUPS: &[&[&str]] = &[
    &["uk", "ru", "be"],
    &["id", "ms"],
    &["bs", "hr", "sr"],
    &["cs", "sk"],
    &["da", "no", "nb", "nn"],
    &["hi", "ur", "mr"],
    &["bg", "mk"],
    &["zh", "yue"],
    &["th", "lo"],
];

fn resolve_sisters(langs: &[String], names: &[Vec<String>]) -> Vec<Vec<usize>> {
    let index = |c: &str| langs.iter().position(|l| l.eq_ignore_ascii_case(c));
    if names.iter().any(|n| !n.is_empty()) {
        return names.iter().enumerate().map(|(i, n)| n.iter().filter_map(|c| index(c)).filter(|&j| j != i).collect()).collect();
    }
    let mut out = vec![Vec::new(); langs.len()];
    for g in DEFAULT_GROUPS {
        let members: Vec<usize> = g.iter().filter_map(|c| index(c)).collect();
        for &i in &members {
            out[i].extend(members.iter().copied().filter(|&j| j != i));
        }
    }
    out
}

fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

/// Codes model files carry that tinyasr's models name otherwise: Kurdish's two languages are variants of one
/// ("ku-Sorani", "ku-Kurmanji"), as in ku.tzf.
fn renamed(code: &str) -> &str {
    match code {
        "ckb" => "ku-Sorani",
        "kmr" => "ku-Kurmanji",
        c => c,
    }
}

/// `allowed` names model language `lang`: the same code, its base ("ku" allows "ku-Sorani"), or a variant of it
/// ("uz-Cyrl" allows "uz"); case-insensitively.
fn allows(allowed: &str, lang: &str) -> bool {
    allowed.eq_ignore_ascii_case(lang)
        || base(allowed).eq_ignore_ascii_case(lang)
        || (base(allowed).len() == allowed.len() && allowed.eq_ignore_ascii_case(base(lang)))
}

fn restrict_probs(langs: &[String], sisters: &[Vec<usize>], probs: &[f32], allowed: &[&str]) -> Vec<f32> {
    let n = probs.len().min(langs.len());
    let ok: Vec<bool> = (0..n).map(|i| allowed.iter().any(|a| allows(a, &langs[i]))).collect();
    if !ok.iter().any(|&b| b) {
        return probs.to_vec();
    }
    let other = langs.iter().position(|l| l == "other").filter(|&o| o < n);
    let mut out = vec![0.0f32; probs.len()];
    for i in 0..n {
        if ok[i] || Some(i) == other {
            out[i] += probs[i];
            continue;
        }
        let best = sisters.get(i).into_iter().flatten().copied().filter(|&j| j < n && ok[j]).max_by(|&a, &b| probs[a].total_cmp(&probs[b]));
        if let Some(j) = best.or(other) {
            out[j] += probs[i];
        }
    }
    let sum: f32 = out.iter().sum();
    if sum > 0.0 {
        out.iter_mut().for_each(|v| *v /= sum);
    }
    out
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let k = a.len().min(b.len());
    let k8 = k / 8 * 8;
    let (x, y) = (&a[..k8], &b[..k8]);
    let mut acc = [0f32; 8];
    for c in 0..k8 / 8 {
        for l in 0..8 {
            acc[l] += x[c * 8 + l] * y[c * 8 + l];
        }
    }
    acc.iter().sum::<f32>() + (k8..k).map(|p| a[p] * b[p]).sum::<f32>()
}

/// LayerNorm (eps 1e-5) over each row of length d, in place.
fn layer_norm(x: &mut [f32], d: usize, w: &[f32], b: &[f32]) {
    layer_norm_inplace(x, d, w, b);
}

fn softmax(x: &mut [f32]) {
    softmax_inplace(x);
}

#[cfg(test)]
mod restrict_tests {
    use super::*;

    #[test]
    fn kurdish_codes() {
        assert_eq!(renamed("ckb"), "ku-Sorani");
        assert_eq!(renamed("kmr"), "ku-Kurmanji");
        let langs: Vec<String> = ["ku-Sorani", "ku-Kurmanji", "uz", "other"].iter().map(|s| s.to_string()).collect();
        let sisters = vec![Vec::new(); 4];
        let p = restrict_probs(&langs, &sisters, &[0.3, 0.3, 0.2, 0.2], &["ku"]);
        assert!(p[0] > 0.29 && p[1] > 0.29 && p[2] == 0.0); // uz: to "other"
        let p = restrict_probs(&langs, &sisters, &[0.3, 0.3, 0.2, 0.2], &["ku-Sorani", "uz-Cyrl"]);
        assert!(p[0] > 0.0 && p[1] == 0.0 && p[2] > 0.0);
    }

    fn langs(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| String::from(*s)).collect()
    }

    #[test]
    fn sister_takes_the_mass() {
        let l = langs(&["en", "ru", "uk", "other"]);
        let s = resolve_sisters(&l, &vec![Vec::new(); 4]);
        let p = [0.1, 0.2, 0.6, 0.1];
        let r = restrict_probs(&l, &s, &p, &["ru", "en"]);
        assert!((r[1] - 0.8).abs() < 1e-6 && r[2] == 0.0, "{r:?}");
        let both = restrict_probs(&l, &s, &p, &["ru", "uk", "en"]);
        assert!((both[2] - 0.6).abs() < 1e-6);
    }

    #[test]
    fn unrelated_goes_to_other_and_empty_list_is_unchanged() {
        let l = langs(&["en", "fr", "de", "other"]);
        let s = resolve_sisters(&l, &vec![Vec::new(); 4]);
        let p = [0.2, 0.5, 0.2, 0.1];
        let r = restrict_probs(&l, &s, &p, &["en", "de"]);
        assert!((r[3] - 0.6).abs() < 1e-6 && r[1] == 0.0, "{r:?}");
        assert_eq!(restrict_probs(&l, &s, &p, &[]), p.to_vec());
        assert_eq!(restrict_probs(&l, &s, &p, &["xx"]), p.to_vec());
    }

    #[test]
    fn embedded_groups_and_subtags() {
        let l = langs(&["id", "ms", "uz"]);
        let names = vec![vec![String::from("ms")], vec![String::from("id")], Vec::new()];
        let s = resolve_sisters(&l, &names);
        let r = restrict_probs(&l, &s, &[0.3, 0.6, 0.1], &["ID", "uz-Cyrl"]);
        assert!((r[0] - 0.9).abs() < 1e-6 && (r[2] - 0.1).abs() < 1e-6, "{r:?}");
    }
}
