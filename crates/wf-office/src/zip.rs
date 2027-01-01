//! Zip files, as far as documents use them: read piece by piece, however large or broken the file is, and written.
use std::borrow::Cow;
use std::fs::File;
use std::os::windows::fs::FileExt;
use wf_base::stop::Stop;

/// So much of one part is unpacked at most. A few thousand bytes can be made to unpack to thousands of millions.
pub const MOST: usize = 256 << 20;
const MOST_PARTS: usize = 100_000;

pub enum Source<'a> { Bytes(&'a [u8]), File(File, u64) }
impl Source<'_> {
    pub fn len(&self) -> u64 { match self { Source::Bytes(b) => b.len() as u64, Source::File(_, n) => *n } }
    /// Less than asked for when it ends before.
    pub fn get(&self, at: u64, len: usize) -> Cow<'_, [u8]> {
        let len = (self.len().saturating_sub(at)).min(len as u64) as usize;
        match self {
            Source::Bytes(b) => Cow::Borrowed(b.get(at.min(b.len() as u64) as usize..).and_then(|b| b.get(..len)).unwrap_or_default()),
            Source::File(f, _) => {
                let mut b = vec![0; len];
                let mut n = 0;
                while n < len { match f.seek_read(&mut b[n..], at + n as u64) { Ok(0) | Err(_) => break, Ok(k) => n += k } }
                b.truncate(n);
                Cow::Owned(b)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Part { pub name: String, pub method: u16, pub flags: u16, pub crc: u32, pub packed: u64, pub size: u64, at: u64, /** When it was last changed, as the old numbers say it: the time and the day where it was packed. */ pub clock: (u16, u16), /** The same in milliseconds since 1970, where it is told. */ pub when: Option<f64> }
pub struct Zip<'a> { from: Source<'a>, pub parts: Vec<Part>, /** All that its list tells of could be read. */ pub is_whole: bool }

/// A name is in UTF-8 when it says so or plainly is; else in the letters of the old command line, as Windows itself packs them.
fn name_of(b: &[u8], flags: u16) -> String {
    match std::str::from_utf8(b) { Ok(s) => s.into(), Err(_) if flags & 0x800 != 0 => String::from_utf8_lossy(b).into(), Err(_) => crate::text::decode(windows::Win32::Globalization::CP_OEMCP, b) }
}
pub fn u16_at(b: &[u8], i: usize) -> Option<u16> { Some(u16::from_le_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?)) }
pub fn u32_at(b: &[u8], i: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?)) }
pub fn u64_at(b: &[u8], i: usize) -> Option<u64> { Some(u64::from_le_bytes(b.get(i..i.checked_add(8)?)?.try_into().ok()?)) }

impl<'a> Zip<'a> {
    pub fn open(from: Source<'a>) -> Option<Zip<'a>> {
        let total = from.len();
        let tail_at = total.saturating_sub(65_557);
        let tail = from.get(tail_at, 65_557).into_owned();
        let end = (0..tail.len().checked_sub(21)?).rev().find(|i| tail[*i..].starts_with(b"PK\x05\x06"))?;
        let (mut count, mut size, mut at) = (u16_at(&tail, end + 10)? as u64, u32_at(&tail, end + 12)? as u64, u32_at(&tail, end + 16)? as u64);
        if count == 0xFFFF || size == 0xFFFF_FFFF || at == 0xFFFF_FFFF {
            // Larger than the old numbers can say: the long ones stand before.
            let far = end.checked_sub(20).filter(|i| tail[*i..].starts_with(b"PK\x06\x07")).and_then(|i| u64_at(&tail, i + 8)).map(|a| from.get(a, 56));
            if let Some(f) = far.filter(|f| f.starts_with(b"PK\x06\x06")) { (count, size, at) = (u64_at(&f, 32)?, u64_at(&f, 40)?, u64_at(&f, 48)?); }
        }
        // Something may stand before the zip (a program that unpacks itself): then all its places are off by as much.
        let list_at = (tail_at + end as u64).checked_sub(size).filter(|l| *l != at && !from.get(at, 4).starts_with(b"PK\x01\x02")).unwrap_or(at);
        let off = list_at.wrapping_sub(at);
        let list = from.get(list_at, size.min(64 << 20) as usize).into_owned();
        let (mut parts, mut i) = (Vec::with_capacity(count.min(4096) as usize), 0);
        while parts.len() < MOST_PARTS && list.get(i..).is_some_and(|l| l.starts_with(b"PK\x01\x02")) {
            let (name_len, extra_len, note_len) = (u16_at(&list, i + 28)? as usize, u16_at(&list, i + 30)? as usize, u16_at(&list, i + 32)? as usize);
            let Some(name) = list.get(i + 46..i + 46 + name_len) else { break };
            let mut p = Part { name: name_of(name, u16_at(&list, i + 8)?).replace('\\', "/"), clock: (u16_at(&list, i + 12)?, u16_at(&list, i + 14)?), when: None, flags: u16_at(&list, i + 8)?, method: u16_at(&list, i + 10)?, crc: u32_at(&list, i + 16)?, packed: u32_at(&list, i + 20)? as u64, size: u32_at(&list, i + 24)? as u64, at: u32_at(&list, i + 42)? as u64 };
            let mut extra = list.get(i + 46 + name_len..i + 46 + name_len + extra_len).unwrap_or_default();
            while extra.len() >= 4 {
                let n = u16_at(extra, 2)? as usize;
                match u16_at(extra, 0)? {
                    1 => { let mut k = 4; for v in [&mut p.size, &mut p.packed, &mut p.at] { if *v == 0xFFFF_FFFF && let Some(x) = u64_at(extra, k) { *v = x; k += 8; } } }
                    // Seconds since 1970, or what Windows counts in: its hundreds of nanoseconds since 1601.
                    0x5455 if n >= 5 && extra.get(4).is_some_and(|f| f & 1 != 0) => if let Some(s) = u32_at(extra, 5) { p.when = Some(s as i32 as f64 * 1000.0); },
                    0x000A if n >= 32 && u16_at(extra, 8) == Some(1) => if let Some(w) = u64_at(extra, 12).filter(|w| *w > 0) { p.when = Some(w as f64 / 10_000.0 - 11_644_473_600_000.0); },
                    _ => {}
                }
                extra = extra.get(4 + n..).unwrap_or_default();
            }
            p.at = p.at.wrapping_add(off);
            parts.push(p);
            i += 46 + name_len + extra_len + note_len;
        }
        let is_whole = parts.len() as u64 == count;
        Some(Zip { from, parts, is_whole })
    }
    pub fn part(&self, name: &str) -> Option<&Part> { let name = name.trim_start_matches('/'); self.parts.iter().find(|p| p.name.trim_start_matches('/').eq_ignore_ascii_case(name)) }
    pub fn has(&self, name: &str) -> bool { self.part(name).is_some() }
    /// Its bytes as they lie in the file.
    pub fn packed(&self, p: &Part) -> Option<Cow<'_, [u8]>> {
        let head = self.from.get(p.at, 30);
        if !head.starts_with(b"PK\x03\x04") { return None; }
        let at = p.at.checked_add(30 + u16_at(&head, 26)? as u64 + u16_at(&head, 28)? as u64)?;
        Some(self.from.get(at, usize::try_from(p.packed).ok()?))
    }
    /// What is in it, or as much of that as was whole. None when it is not there, or packed in a way no document is.
    pub fn read(&self, name: &str, stop: &Stop) -> Option<Vec<u8>> {
        let p = self.part(name)?;
        // The first bit: locked with a password.
        if p.flags & 1 != 0 { return None; }
        let b = self.packed(p)?;
        match p.method { 0 => Some(b.into_owned()), 8 => Some(inflate(&b, p.size.min(MOST as u64) as usize, MOST, stop).0), _ => None }
    }
    /// The same as text.
    pub fn text(&self, name: &str, stop: &Stop) -> Option<String> {
        let b = self.read(name, stop)?;
        Some(match b { b if b.starts_with(&[0xEF, 0xBB, 0xBF]) || b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) => wf_base::files::text_of(&b), b => String::from_utf8(b).unwrap_or_else(|e| wf_base::files::text_of(e.as_bytes())) })
    }
}

// ---- unpacking

struct Bits<'a> { b: &'a [u8], at: usize, hold: u64, n: u32 }
impl Bits<'_> {
    /// At least 56 bits, with noughts after the end.
    #[inline(always)]
    fn fill(&mut self) {
        if let Some(w) = self.b.get(self.at..self.at + 8) {
            self.hold |= u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]]) << self.n;
            let k = (63 - self.n) >> 3;
            self.at += k as usize;
            self.n += k * 8;
        } else { while self.n <= 55 { self.hold |= (self.b.get(self.at).copied().unwrap_or(0) as u64) << self.n; self.at += 1; self.n += 8; } }
    }
    #[inline(always)]
    fn take(&mut self, n: u32) -> usize { let v = self.hold & ((1u64 << n) - 1); self.hold >>= n; self.n -= n; v as usize }
    fn is_over(&self) -> bool { self.at as i64 - (self.n / 8) as i64 > self.b.len() as i64 }
}

const FAST: u32 = 10;
struct Codes { fast: Vec<u16>, count: [u16; 16], symbols: Vec<u16> }
impl Codes {
    fn new(lengths: &[u8]) -> Option<Codes> {
        let mut c = Codes { fast: vec![0; 1 << FAST], count: [0; 16], symbols: vec![0; lengths.len()] };
        for l in lengths { c.count[*l as usize & 15] += 1; }
        c.count[0] = 0;
        let (mut left, mut at, mut next, mut code) = (1i32, [0u16; 16], [0u32; 16], 0u32);
        for i in 1..16 { left = (left << 1) - c.count[i] as i32; if left < 0 { return None; } at[i] = at[i - 1] + c.count[i - 1]; code = (code + c.count[i - 1] as u32) << 1; next[i] = code; }
        for (s, l) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            let l = *l as usize & 15;
            c.symbols[at[l] as usize] = s as u16;
            at[l] += 1;
            if l as u32 <= FAST {
                let first = (next[l].reverse_bits() >> (32 - l as u32)) as usize;
                for k in (first..1 << FAST).step_by(1 << l) { c.fast[k] = (s as u16) << 4 | l as u16; }
            }
            next[l] += 1;
        }
        Some(c)
    }
    #[inline(always)]
    fn next(&self, b: &mut Bits) -> Option<usize> {
        let f = self.fast[(b.hold & ((1 << FAST) - 1)) as usize];
        if f != 0 { b.take(f as u32 & 15); return Some((f >> 4) as usize); }
        self.long(b)
    }
    #[cold]
    fn long(&self, b: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= (b.hold >> (l - 1) & 1) as i32;
            let n = self.count[l] as i32;
            if code - n < first { b.take(l as u32); return self.symbols.get((index + code - first) as usize).map(|s| *s as usize); }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

const LEN: [(u16, u8); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
const FAR: [(u16, u8); 30] = [(1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13)];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// What it unpacks to, or the beginning of it, and whether that is all: broken, too large and stopped give what there was.
pub fn inflate(b: &[u8], hint: usize, most: usize, stop: &Stop) -> (Vec<u8>, bool) {
    let mut out = Vec::with_capacity(hint.min(most).min(b.len().saturating_mul(1100)));
    let whole = unpack(b, &mut out, stop, &mut |o| o.len() <= most).is_some();
    (out, whole)
}
/// Handed on piece by piece, so that it takes no more room than two million bytes, however large it is. False when it is broken, stopped, or `each` says no.
pub fn inflate_to(b: &[u8], stop: &Stop, each: &mut dyn FnMut(&[u8]) -> bool) -> bool {
    let mut out = Vec::with_capacity((2 << 20).min(b.len().saturating_mul(4) + 1024));
    let whole = unpack(b, &mut out, stop, &mut |o| {
        // As much as can be meant by "so far back" stays.
        let Some(n) = o.len().checked_sub(32_768).filter(|n| *n >= 1 << 20) else { return true };
        if !each(&o[..n]) { return false; }
        o.copy_within(n.., 0);
        o.truncate(32_768);
        true
    }).is_some();
    whole && each(&out)
}
/// `full` is asked after each million bytes or so whether it may go on, and may take away what is more than 32,768 bytes back.
fn unpack(b: &[u8], out: &mut Vec<u8>, stop: &Stop, full: &mut dyn FnMut(&mut Vec<u8>) -> bool) -> Option<()> {
    let mut b = Bits { b, at: 0, hold: 0, n: 0 };
    loop {
        b.fill();
        let (last, kind) = (b.take(1), b.take(2));
        if kind == 0 {
            b.take(b.n % 8);
            b.fill();
            let (len, not) = (b.take(16), b.take(16));
            if len != !not & 0xFFFF { return None; }
            let from = b.at - (b.n / 8) as usize;
            let some = b.b.get(from..)?;
            out.extend_from_slice(&some[..len.min(some.len())]);
            if some.len() < len || !full(out) || stop.is_set() { return None; }
            (b.at, b.hold, b.n) = (from + len, 0, 0);
        } else {
            let (lits, fars) = match kind {
                1 => { let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); (Codes::new(&l)?, Codes::new(&[5; 30])?) }
                2 => {
                    let (nl, nd, nc) = (b.take(5) + 257, b.take(5) + 1, b.take(4) + 4);
                    let mut c = [0u8; 19];
                    for o in &ORDER[..nc] { b.fill(); c[*o] = b.take(3) as u8; }
                    let codes = Codes::new(&c)?;
                    let (mut l, mut i) = ([0u8; 320], 0);
                    while i < nl + nd {
                        b.fill();
                        let (v, n) = match codes.next(&mut b)? { s @ 0..16 => (s as u8, 1), 16 => (if i == 0 { return None } else { l[i - 1] }, 3 + b.take(2)), 17 => (0, 3 + b.take(3)), _ => (0, 11 + b.take(7)) };
                        if i + n > nl + nd { return None; }
                        l[i..i + n].fill(v);
                        i += n;
                    }
                    (Codes::new(&l[..nl])?, Codes::new(&l[nl..nl + nd])?)
                }
                _ => return None,
            };
            let mut look = out.len() + (1 << 20);
            loop {
                b.fill();
                let mut s = lits.next(&mut b)?;
                // Three plain letters are done with what was filled in once.
                if s < 256 { out.push(s as u8); s = lits.next(&mut b)?; }
                if s < 256 { out.push(s as u8); s = lits.next(&mut b)?; b.fill(); }
                if s < 256 { out.push(s as u8); }
                else if s == 256 { break; }
                else {
                    let (base, more) = *LEN.get(s - 257)?;
                    let len = base as usize + b.take(more as u32);
                    b.fill();
                    let (base, more) = *FAR.get(fars.next(&mut b)?)?;
                    let far = base as usize + b.take(more as u32);
                    let from = out.len().checked_sub(far)?;
                    if far >= len { out.extend_from_within(from..from + len); } else { out.reserve(len); for i in from..from + len { let c = out[i]; out.push(c); } }
                }
                if out.len() > look { if !full(out) || stop.is_set() || b.is_over() { return None; } look = out.len() + (1 << 20); }
            }
        }
        if b.is_over() { return None; }
        if last == 1 { return Some(()); }
    }
}
/// With the two bytes before it that PDF puts there.
pub fn inflate_zlib(b: &[u8], most: usize, stop: &Stop) -> Vec<u8> {
    let headed = b.len() > 2 && b[0] & 15 == 8 && (b[0] as u16 * 256 + b[1] as u16).is_multiple_of(31);
    let (out, whole) = inflate(if headed { &b[2..] } else { b }, b.len().saturating_mul(4), most, stop);
    if whole || !out.is_empty() || headed { out } else { inflate(b.get(2..).unwrap_or_default(), b.len().saturating_mul(4), most, stop).0 }
}

// ---- packing

/// The first is for one byte; each of the others for one that has so many more after it, so that eight are done at once.
static CRC: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 { let mut c = i as u32; let mut k = 0; while k < 8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; k += 1; } t[0][i] = c; i += 1; }
    let mut k = 1;
    while k < 8 { let mut i = 0; while i < 256 { let c = t[k - 1][i]; t[k][i] = t[0][(c & 255) as usize] ^ (c >> 8); i += 1; } k += 1; }
    t
};
pub fn crc32(b: &[u8]) -> u32 { crc_on(0, b) }
/// Goes on from the sum of what came before.
pub fn crc_on(before: u32, b: &[u8]) -> u32 {
    let (eights, rest) = b.as_chunks::<8>();
    let mut c = !before;
    for e in eights {
        let (a, z) = (u32::from_le_bytes([e[0], e[1], e[2], e[3]]) ^ c, u32::from_le_bytes([e[4], e[5], e[6], e[7]]));
        c = (0..4).fold(0, |s, i| s ^ CRC[7 - i][(a >> (8 * i) & 255) as usize] ^ CRC[3 - i][(z >> (8 * i) & 255) as usize]);
    }
    !rest.iter().fold(c, |c, x| CRC[0][((c ^ *x as u32) & 255) as usize] ^ (c >> 8))
}
/// The sum of two pieces that lie one after the other, out of the sums of both and the length of the second: they can be made side by side.
pub fn crc_joined(a: u32, b: u32, len: u64) -> u32 {
    // Numbers here are polynomials with the highest bit for 1; that of a byte more is x to the eighth.
    let times = |a: u32, mut b: u32| (0..32).fold(0, |p, i| { let p = if a >> (31 - i) & 1 != 0 { p ^ b } else { p }; b = if b & 1 != 0 { b >> 1 ^ 0xEDB8_8320 } else { b >> 1 }; p });
    let (mut by, mut one, mut n) = (1 << 31, 1 << 23, len);
    while n > 0 { if n & 1 != 0 { by = times(by, one); } one = times(one, one); n >>= 1; }
    times(by, a) ^ b
}

struct Pen { out: Vec<u8>, hold: u64, n: u32 }
impl Pen {
    fn put(&mut self, v: u32, n: u32) { self.hold |= (v as u64) << self.n; self.n += n; while self.n >= 8 { self.out.push(self.hold as u8); self.hold >>= 8; self.n -= 8; } }
}
/// The lengths of the best codes for things that come so often, none longer than `most`.
fn lengths(often: &[u32], most: u8) -> Vec<u8> {
    use std::cmp::Reverse;
    let mut often: Vec<u32> = often.to_vec();
    loop {
        let mut heap: std::collections::BinaryHeap<Reverse<(u64, usize)>> = often.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| Reverse((*n as u64, i))).collect();
        let mut len = vec![0u8; often.len()];
        if heap.len() < 2 { for r in heap { len[r.0.1] = 1; } return len; }
        let mut up = vec![0usize; often.len()];
        while heap.len() > 1 && let (Some(a), Some(b)) = (heap.pop(), heap.pop()) { let n = up.len(); up[a.0.1] = n; up[b.0.1] = n; up.push(0); heap.push(Reverse((a.0.0 + b.0.0, n))); }
        let mut deep = vec![0u8; up.len()];
        for i in (0..up.len() - 1).rev() { if up[i] != 0 { deep[i] = deep[up[i]].saturating_add(1); } }
        len.copy_from_slice(&deep[..often.len()]);
        if len.iter().all(|l| *l <= most) { return len; }
        // Too deep: the rare ones are taken for less rare.
        for n in often.iter_mut().filter(|n| **n > 0) { *n = (*n >> 2) + 1; }
    }
}
fn codes(len: &[u8]) -> Vec<u32> {
    let mut count = [0u32; 16];
    for l in len { count[*l as usize & 15] += 1; }
    count[0] = 0;
    let (mut next, mut code) = ([0u32; 16], 0);
    for i in 1..16 { code = (code + count[i - 1]) << 1; next[i] = code; }
    len.iter().map(|l| if *l == 0 { 0 } else { let c = next[*l as usize & 15]; next[*l as usize & 15] += 1; c.reverse_bits() >> (32 - *l as u32) }).collect()
}
fn band(all: &[(u16, u8)], v: usize) -> usize { all.partition_point(|b| b.0 as usize <= v).saturating_sub(1) }

pub fn deflate(b: &[u8]) -> Vec<u8> { deflate_piece(b, 0, true) }
/// What stands from `from` on; what is before it is only looked back at. Pieces packed side by side make one whole when they are put one after the other
/// and only the last one says so.
pub fn deflate_piece(b: &[u8], from: usize, is_last: bool) -> Vec<u8> {
    const WINDOW: usize = 32_768;
    const NONE: u32 = u32::MAX;
    let mut pen = Pen { out: Vec::with_capacity((b.len() - from) / 6 + 64), hold: 0, n: 0 };
    let (mut head, mut before) = (vec![NONE; 1 << 15], vec![NONE; WINDOW]);
    let hash = |i: usize| (u32::from_le_bytes([b[i], b[i + 1], b[i + 2], 0]).wrapping_mul(0x9E37_79B1) >> 17) as usize;
    let mut i = from;
    for k in from.saturating_sub(WINDOW)..from { if k + 3 <= b.len() { let h = hash(k); before[k % WINDOW] = head[h]; head[h] = k as u32; } }
    loop {
        // Letters as they are; what was there before as its length and how far back.
        let mut words: Vec<(u16, u16)> = Vec::with_capacity(1 << 15);
        while i < b.len() && words.len() < 60_000 {
            let (mut len, mut far) = (0, 0);
            if i + 3 <= b.len() {
                let (mut at, mut tries) = (head[hash(i)], 24);
                while at != NONE && i - (at as usize) < WINDOW && tries > 0 {
                    let (a, most) = (at as usize, (b.len() - i).min(258));
                    if len == 0 || len < most && b[a + len] == b[i + len] { let n = (0..most).take_while(|k| b[a + k] == b[i + k]).count(); if n > len { (len, far) = (n, i - a); if n >= 200 { break; } } }
                    let next = before[a % WINDOW];
                    // The room of one that was long ago has been given to a newer one.
                    if next != NONE && next >= at { break; }
                    at = next;
                    tries -= 1;
                }
            }
            let n = if len >= 3 { words.push((len as u16, far as u16)); len } else { words.push((0, b[i] as u16)); 1 };
            for k in i..i + n { if k + 3 <= b.len() { let h = hash(k); before[k % WINDOW] = head[h]; head[h] = k as u32; } }
            i += n;
        }
        let is_end = i >= b.len();
        let last = is_end && is_last;
        let (mut often, mut often_far) = ([0u32; 286], [0u32; 30]);
        often[256] = 1;
        for (len, v) in &words { if *len == 0 { often[*v as usize] += 1; } else { often[257 + band(&LEN, *len as usize)] += 1; often_far[band(&FAR, *v as usize)] += 1; } }
        if often_far.iter().all(|n| *n == 0) { often_far[0] = 1; }
        let (ll, lf) = (lengths(&often, 15), lengths(&often_far, 15));
        let all: Vec<u8> = ll.iter().chain(&lf).copied().collect();
        // The lengths themselves, with runs of noughts taken together.
        let (mut small, mut k) = (Vec::<(u8, u32, u32)>::new(), 0);
        while k < all.len() {
            let run = all[k..].iter().take_while(|x| **x == 0).count().min(138);
            if run >= 11 { small.push((18, run as u32 - 11, 7)); k += run; } else if run >= 3 { small.push((17, run as u32 - 3, 3)); k += run; } else { small.push((all[k], 0, 0)); k += 1; }
        }
        let mut often_small = [0u32; 19];
        for s in &small { often_small[s.0 as usize] += 1; }
        let ls = lengths(&often_small, 7);
        let cs = codes(&ls);
        for (v, n) in [(last as u32, 1), (2, 2), (286 - 257, 5), (30 - 1, 5), (19 - 4, 4)] { pen.put(v, n); }
        for o in ORDER { pen.put(ls[o] as u32, 3); }
        for (s, more, n) in small { pen.put(cs[s as usize], ls[s as usize] as u32); pen.put(more, n); }
        let (cl, cf) = (codes(&ll), codes(&lf));
        for (len, v) in words {
            if len == 0 { pen.put(cl[v as usize], ll[v as usize] as u32); continue; }
            let k = band(&LEN, len as usize);
            pen.put(cl[257 + k], ll[257 + k] as u32); pen.put((len - LEN[k].0) as u32, LEN[k].1 as u32);
            let k = band(&FAR, v as usize);
            pen.put(cf[k], lf[k] as u32); pen.put((v - FAR[k].0) as u32, FAR[k].1 as u32);
        }
        pen.put(cl[256], ll[256] as u32);
        if is_end { break; }
    }
    // An empty block of plain bytes in between brings the next piece to the beginning of a byte.
    if !is_last { pen.put(0, 3); }
    if pen.n > 0 { pen.put(0, 8 - pen.n); }
    if !is_last { pen.out.extend([0, 0, 0xFF, 0xFF]); }
    pen.out
}
/// The same for what does not get smaller: as it is.
pub fn plain_piece(b: &[u8], is_last: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len() + b.len() / 60_000 * 5 + 10);
    let n = b.len().div_ceil(65_535).max(1);
    for (i, c) in b.chunks(65_535).chain(b.is_empty().then_some(b)).enumerate() { out.push((is_last && i + 1 == n) as u8); out.extend((c.len() as u16).to_le_bytes()); out.extend((!(c.len() as u16)).to_le_bytes()); out.extend(c); }
    out
}

/// A zip being written, part after part.
#[derive(Default)]
pub struct Making { out: Vec<u8>, list: Vec<u8>, count: u16 }
impl Making {
    pub fn add(&mut self, name: &str, b: &[u8]) { let packed = deflate(b); let (method, data) = if packed.len() < b.len() { (8, &packed[..]) } else { (0, b) }; self.put(name, method, crc32(b), b.len() as u32, data); }
    /// A part of another zip, as it lies there.
    pub fn copy(&mut self, from: &Zip, p: &Part) -> Option<()> { if p.flags & 1 != 0 || p.size > u32::MAX as u64 { return None; } let b = from.packed(p).filter(|b| b.len() as u64 == p.packed)?; self.put(&p.name, p.method, p.crc, p.size as u32, &b); Some(()) }
    fn put(&mut self, name: &str, method: u16, crc: u32, size: u32, data: &[u8]) {
        let at = self.out.len() as u32;
        let mut head = Vec::with_capacity(30);
        // Made with version 2.0; the name is UTF-8; the first of January 1980, as Office writes it.
        for v in [20u16, 0x0800, method, 0, 0x21] { head.extend(v.to_le_bytes()); }
        for v in [crc, data.len() as u32, size] { head.extend(v.to_le_bytes()); }
        head.extend((name.len() as u16).to_le_bytes()); head.extend(0u16.to_le_bytes());
        self.out.extend(b"PK\x03\x04"); self.out.extend(&head); self.out.extend(name.as_bytes()); self.out.extend(data);
        self.list.extend(b"PK\x01\x02\x14\x00"); self.list.extend(&head); self.list.extend([0; 10]); self.list.extend(at.to_le_bytes()); self.list.extend(name.as_bytes());
        self.count += 1;
    }
    pub fn end(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        self.out.extend(&self.list);
        self.out.extend(b"PK\x05\x06\0\0\0\0"); self.out.extend(self.count.to_le_bytes()); self.out.extend(self.count.to_le_bytes());
        self.out.extend((self.list.len() as u32).to_le_bytes()); self.out.extend(at.to_le_bytes()); self.out.extend([0, 0]);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noise(n: usize, of: u32, mut s: u32) -> Vec<u8> { (0..n).map(|_| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s % of) as u8 + 60 }).collect() }
    #[test]
    fn packed_and_unpacked() {
        let xml = "<row r=\"12\"><c r=\"A12\"><v>4711.25</v></c><c r=\"B12\" t=\"s\"><v>87</v></c></row>\n".repeat(9000);
        for b in [&b""[..], b"a", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", xml.as_bytes(), &noise(200_000, 190, 7), &noise(300_000, 4, 9)] {
            let p = deflate(b);
            let (u, whole) = inflate(&p, b.len(), MOST, &Stop::new());
            assert!(whole && u == b, "{} bytes to {} and back to {}", b.len(), p.len(), u.len());
        }
        assert!(deflate(xml.as_bytes()).len() < xml.len() / 50);
    }
    #[test]
    fn in_pieces() {
        let text = "Lorem ipsum dolor sit amet, 4711 kronor och 25 öre. ".repeat(9000).into_bytes();
        for b in [text, noise(700_000, 190, 3), noise(90_000, 3, 5), b"ab".to_vec()] {
            for size in [1usize << 16, 100_000, 1 << 20] {
                let (mut packed, mut sum, n) = (Vec::new(), 0, b.len().div_ceil(size));
                for i in 0..n {
                    let (at, end) = (i * size, (i * size + size).min(b.len()));
                    let start = at.saturating_sub(32_768);
                    if i % 3 == 2 { packed.extend(plain_piece(&b[at..end], i + 1 == n)); } else { packed.extend(deflate_piece(&b[start..end], at - start, i + 1 == n)); }
                    sum = crc_joined(sum, crc32(&b[at..end]), (end - at) as u64);
                }
                assert_eq!(sum, crc32(&b));
                assert!(inflate(&packed, 0, MOST, &Stop::new()) == (b.clone(), true));
                let (mut out, mut on) = (Vec::new(), 0);
                assert!(inflate_to(&packed, &Stop::new(), &mut |p| { on = crc_on(on, p); out.extend_from_slice(p); true }) && out == b && on == sum);
            }
        }
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!((plain_piece(b"", true), inflate(&plain_piece(b"", true), 0, 9, &Stop::new())), (vec![1, 0, 0, 255, 255], (vec![], true)));
    }
    #[test]
    fn zips_there_and_back() {
        let mut m = Making::default();
        m.add("a/å.xml", b"<a/>"); m.add("b.txt", &[b'x'; 5000]);
        let z = m.end();
        let z = Zip::open(Source::Bytes(&z)).unwrap();
        assert_eq!((z.read("A/å.xml", &Stop::new()).unwrap(), z.read("/b.txt", &Stop::new()).unwrap().len(), z.read("c", &Stop::new())), (b"<a/>".to_vec(), 5000, None));
        // With something before it.
        let mut m = Making::default();
        m.add("x", b"1");
        let mut all = b"#!stub".to_vec();
        all.extend(m.end());
        assert_eq!(Zip::open(Source::Bytes(&all)).unwrap().read("x", &Stop::new()).unwrap(), b"1");
    }
    #[test]
    fn broken_and_hostile() {
        // A bomb gives what was asked for at most, and says that it is not all.
        let bomb = deflate(&vec![0u8; 20 << 20]);
        assert!(bomb.len() < 40_000);
        let (some, whole) = inflate(&bomb, usize::MAX, 1 << 20, &Stop::new());
        assert!(!whole && some.len() < 4 << 20);
        let mut m = Making::default();
        m.add("x", b"<a>some text some text some text</a>");
        let good = m.end();
        for i in 0..good.len() {
            for v in [0u8, 1, 0x7F, 0xFF] { let mut b = good.clone(); b[i] = v; if let Some(z) = Zip::open(Source::Bytes(&b)) { for p in &z.parts { let _ = z.read(&p.name, &Stop::new()); } } }
            let _ = Zip::open(Source::Bytes(&good[..i]));
        }
        for s in 1..400 {
            let _ = inflate(&noise(300, 195, s), 0, 1 << 20, &Stop::new());
            let mut p = deflate(b"the quick brown fox jumps over the quick brown dog, the quick brown fox");
            let n = p.len();
            p[s as usize % n] ^= 1 << (s % 8);
            let _ = inflate(&p, 0, 1 << 20, &Stop::new());
        }
        assert_eq!(inflate(&[], 0, 100, &Stop::new()), (vec![], false));
    }
}
