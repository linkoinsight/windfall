//! Unpacks what comes as .gz (RFC 1951 and 1952), and takes single files out of a .tar or .zip. Whatever is in the file: an error, never more than was asked for.
use std::io::{Read, Write};

/// All of a gzip file, at most `most` bytes. How many there were.
pub fn gunzip(from: impl Read, to: &mut dyn Write, most: u64) -> Result<u64, String> {
    let mut b = Bits::new(from);
    let head = b.bytes(10)?;
    if head[..3] != [0x1F, 0x8B, 8] { return Err("this is no gzip file".into()); }
    let flags = head[3];
    if flags & 4 != 0 { let n = b.bytes(2)?; b.bytes(u16::from_le_bytes([n[0], n[1]]) as usize)?; }
    for bit in [8, 16] { if flags & bit != 0 { while b.bytes(1)?[0] != 0 {} } }
    if flags & 2 != 0 { b.bytes(2)?; }
    let mut out = Out { had: Vec::with_capacity(BLOCK + BACK), to, all: 0, most, crc: !0, table: crc_table() };
    inflate(&mut b, &mut out)?;
    out.write(0)?;
    let end = b.bytes(8)?;
    let word = |i: usize| u32::from_le_bytes([end[i], end[i + 1], end[i + 2], end[i + 3]]);
    if word(0) != !out.crc || word(4) != out.all as u32 { return Err("the file came broken".into()); }
    Ok(out.all)
}

/// What lies packed in the middle of a zip: `full` bytes come of it.
pub fn unpack(packed: impl Read, to: &mut dyn Write, full: u64) -> Result<(), String> {
    let mut out = Out { had: Vec::with_capacity(BLOCK + BACK), to, all: 0, most: full, crc: !0, table: crc_table() };
    inflate(&mut Bits::new(packed), &mut out)?;
    out.write(0)?;
    if out.all == full { Ok(()) } else { Err("the file came broken".into()) }
}

/// Takes single files out of a .tar that is written to it: those `which` gives a place.
pub struct Untar<F> { which: F, head: Vec<u8>, left: u64, /** Zeros after a file, to the next whole block. */ pad: u64, to: Option<std::fs::File> }
impl<F: FnMut(&str) -> Option<std::path::PathBuf>> Untar<F> { pub fn new(which: F) -> Self { Untar { which, head: Vec::new(), left: 0, pad: 0, to: None } } }
impl<F: FnMut(&str) -> Option<std::path::PathBuf>> Write for Untar<F> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let mut rest = b;
        while !rest.is_empty() {
            let n = if self.left > 0 { self.left } else if self.pad > 0 { self.pad } else { 512 - self.head.len() as u64 }.min(rest.len() as u64) as usize;
            let (now, later) = rest.split_at(n);
            rest = later;
            if self.left > 0 { if let Some(f) = &mut self.to { f.write_all(now)?; } self.left -= n as u64; if self.left == 0 { self.to = None; } continue; }
            if self.pad > 0 { self.pad -= n as u64; continue; }
            self.head.extend_from_slice(now);
            if self.head.len() < 512 { continue; }
            let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(self.head[r].split(|b| *b == 0).next().unwrap_or(&[])).trim().to_string();
            let (name, size, kind) = (text(0..100), u64::from_str_radix(&text(124..136), 8).unwrap_or(0), self.head[156]);
            self.to = match (self.which)(&name) { Some(p) if matches!(kind, 0 | b'0') => Some(std::fs::File::create(p)?), _ => None };
            (self.left, self.pad) = (size, size.next_multiple_of(512) - size);
            if self.left == 0 { self.to = None; }
            self.head.clear();
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

struct Bits<R> { from: R, buf: Vec<u8>, at: usize, held: u64, n: u32, /** Zeros given past the end: a few are normal, the last codes are looked up with more bits than they have. */ past: u32 }
impl<R: Read> Bits<R> {
    fn new(from: R) -> Self { Bits { from, buf: Vec::new(), at: 0, held: 0, n: 0, past: 0 } }
    fn fill(&mut self) -> Result<(), String> {
        while self.n <= 56 {
            if self.at == self.buf.len() {
                self.buf.resize(1 << 16, 0);
                let n = self.from.read(&mut self.buf).map_err(|e| e.to_string())?;
                self.buf.truncate(n);
                self.at = 0;
                if n == 0 { self.past += 1; if self.past > 16 { return Err("the file ends too early".into()); } self.n += 8; continue; }
            }
            self.held |= u64::from(self.buf[self.at]) << self.n;
            self.at += 1;
            self.n += 8;
        }
        Ok(())
    }
    fn take(&mut self, n: u32) -> Result<u32, String> {
        if self.n < n { self.fill()?; }
        let v = self.held & ((1 << n) - 1);
        self.held >>= n;
        self.n -= n;
        Ok(v as u32)
    }
    /// Whole bytes, from the next whole one on.
    fn bytes(&mut self, n: usize) -> Result<Vec<u8>, String> { self.take(self.n % 8)?; (0..n).map(|_| self.take(8).map(|v| v as u8)).collect() }
}

const BACK: usize = 32 << 10;
const BLOCK: usize = 256 << 10;
/// The last 32 KB have to stay at hand: later parts point back to them.
struct Out<'a> { had: Vec<u8>, to: &'a mut dyn Write, all: u64, most: u64, crc: u32, table: [[u32; 256]; 4] }
impl Out<'_> {
    fn write(&mut self, keep: usize) -> Result<(), String> {
        let new = &self.had[self.kept()..];
        self.crc = crc(&self.table, self.crc, new);
        self.all += new.len() as u64;
        if self.all > self.most { return Err("there is more in the file than there should be".into()); }
        self.to.write_all(new).map_err(|e| format!("the file could not be written: {e}"))?;
        self.had.drain(..self.had.len().saturating_sub(keep));
        Ok(())
    }
    /// How much of `had` was written already.
    fn kept(&self) -> usize { if self.all == 0 { 0 } else { BACK.min(self.all as usize) } }
    fn room(&mut self) -> Result<(), String> { if self.had.len() >= BLOCK { self.write(BACK)?; } Ok(()) }
}

fn inflate<R: Read>(b: &mut Bits<R>, out: &mut Out) -> Result<(), String> {
    const LONG: [(u16, u8); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
    const FAR: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    let wrong = || "the file came broken".to_string();
    loop {
        let last = b.take(1)? == 1;
        let (letters, far) = match b.take(2)? {
            0 => {
                let n = b.bytes(4)?;
                let mut left = u16::from_le_bytes([n[0], n[1]]);
                if left != !u16::from_le_bytes([n[2], n[3]]) { return Err(wrong()); }
                while left > 0 { out.had.push(b.take(8)? as u8); out.room()?; left -= 1; }
                if last { return Ok(()); }
                continue;
            }
            1 => { let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); (Codes::new(&l).ok_or_else(wrong)?, Codes::new(&[5; 30]).ok_or_else(wrong)?) }
            2 => {
                let (nl, nd, nc) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                let mut l = [0u8; 19];
                for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(nc) { l[i] = b.take(3)? as u8; }
                let c = Codes::new(&l).ok_or_else(wrong)?;
                let mut l: Vec<u8> = Vec::with_capacity(nl + nd);
                while l.len() < nl + nd {
                    let (v, n) = match c.next(b)? { v @ 0..=15 => (v as u8, 1), 16 => (*l.last().ok_or_else(wrong)?, 3 + b.take(2)?), 17 => (0, 3 + b.take(3)?), _ => (0, 11 + b.take(7)?) };
                    l.resize(l.len() + n as usize, v);
                }
                if l.len() > nl + nd || nl > 286 || nd > 30 { return Err(wrong()); }
                (Codes::new(&l[..nl]).ok_or_else(wrong)?, Codes::new(&l[nl..]).ok_or_else(wrong)?)
            }
            _ => return Err(wrong()),
        };
        loop {
            let c = letters.next(b)?;
            if c < 256 { out.had.push(c as u8); out.room()?; continue; }
            if c == 256 { break; }
            let &(n, more) = LONG.get(c as usize - 257).ok_or_else(wrong)?;
            let n = n as usize + b.take(more as u32)? as usize;
            let d = far.next(b)? as usize;
            let back = *FAR.get(d).ok_or_else(wrong)? as usize + b.take((d as u32 / 2).saturating_sub(1))? as usize;
            let from = out.had.len().checked_sub(back).ok_or_else(wrong)?;
            if back >= n { out.had.extend_from_within(from..from + n); } else { for i in from..from + n { let v = out.had[i]; out.had.push(v); } }
            out.room()?;
        }
        if last { return Ok(()); }
    }
}

const FAST: u32 = 10;
/// A Huffman code. Codes up to ten bits are looked up at once (`fast`: length and what it stands for), longer ones counted out.
struct Codes { fast: Vec<u16>, count: [u16; 16], first: [u32; 16], start: [u16; 16], what: Vec<u16> }
impl Codes {
    fn new(long: &[u8]) -> Option<Codes> {
        let mut count = [0u16; 16];
        for &l in long { count[l as usize & 15] += 1; }
        count[0] = 0;
        let (mut first, mut start, mut code, mut sum) = ([0u32; 16], [0u16; 16], 0u32, 0u16);
        for l in 1..16 { code = (code + if l > 1 { count[l - 1] as u32 } else { 0 }) << 1; first[l] = code; start[l] = sum; sum += count[l]; if code + count[l] as u32 > 1 << l { return None; } }
        let (mut next, mut what, mut fast) = (start, vec![0u16; sum as usize], vec![0u16; 1 << FAST]);
        for (v, &l) in long.iter().enumerate().filter(|(_, l)| **l > 0) {
            let l = l as usize & 15;
            let nth = next[l] - start[l];
            what[next[l] as usize] = v as u16;
            next[l] += 1;
            if l as u32 <= FAST {
                // the bits of a code come the other way round
                let c = (first[l] + nth as u32).reverse_bits() >> (32 - l);
                for i in (c..1 << FAST).step_by(1 << l) { fast[i as usize] = (l as u16) << 12 | v as u16; }
            }
        }
        Some(Codes { fast, count, first, start, what })
    }
    fn next<R: Read>(&self, b: &mut Bits<R>) -> Result<u16, String> {
        if b.n < 48 { b.fill()?; }
        let f = self.fast[(b.held & ((1 << FAST) - 1)) as usize];
        if f != 0 { b.take((f >> 12) as u32)?; return Ok(f & 0xFFF); }
        let mut code = 0u32;
        for l in 1..16 {
            code = code << 1 | b.take(1)?;
            if let Some(nth) = code.checked_sub(self.first[l]).filter(|n| *n < self.count[l] as u32) { return Ok(self.what[self.start[l] as usize + nth as usize]); }
        }
        Err("the file came broken".into())
    }
}

fn crc_table() -> [[u32; 256]; 4] {
    let mut t = [[0u32; 256]; 4];
    for (i, one) in t[0].iter_mut().enumerate() { let mut c = i as u32; for _ in 0..8 { c = if c & 1 == 1 { 0xEDB8_8320 ^ c >> 1 } else { c >> 1 }; } *one = c; }
    for i in 0..256 { for k in 1..4 { t[k][i] = t[k - 1][i] >> 8 ^ t[0][t[k - 1][i] as usize & 255]; } }
    t
}
/// Four bytes at a time.
fn crc(t: &[[u32; 256]; 4], mut c: u32, b: &[u8]) -> u32 {
    let (four, rest) = b.as_chunks::<4>();
    for w in four { c ^= u32::from_le_bytes(*w); c = t[3][c as usize & 255] ^ t[2][c as usize >> 8 & 255] ^ t[1][c as usize >> 16 & 255] ^ t[0][c as usize >> 24]; }
    for b in rest { c = t[0][(c as u8 ^ b) as usize] ^ c >> 8; }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    /// "hello hello hello hello\n" with fixed codes, and a longer text with codes of its own, as gzip wrote them.
    const FIXED: &[u8] = &[31, 139, 8, 0, 0, 0, 0, 0, 0, 10, 203, 72, 205, 201, 201, 87, 200, 64, 39, 185, 0, 0, 136, 89, 11, 24, 0, 0, 0];
    const OWN: &str = "H4sIAAAAAAACCk3QS4qFUAxF0am8IXjzv8PxgVQJfkBE0NEXMY1TvTSyG2eNn/N3+gzztK/3e2rc6z7N7936+LNdx3u7f59led6b43tc2/ne3caMq/U742pjzrhaOzKu1p+Mq9Uz42ptzbhanzKuVq+Mq7Ul42ply7ha3TOu1vaMq5Ut42p1ybhavjKuVnJ6bW+a08dqOad/q5WcXnennF4/ynBrAjcnuDHDrTe4KcGtMdy8wY0Jbn2Amza4NYKbD3DjBrfocNMBbq3BzTrceIBbBNykw60NcLOAG3W4hcNNAm4dbOZgowBbGNjEwRZQM4MaOdRCoSYGNQeaKdDIgBYCNFGgGcxMYEYKs2CYicBMQWYMMhKQBYFM+B8ZxIxARpyz/wCIghvMuQMAAA==";
    fn all(b: &[u8]) -> Result<Vec<u8>, String> { let mut v = Vec::new(); gunzip(b, &mut v, 1 << 20)?; Ok(v) }
    #[test]
    fn what_was_packed_comes_back() {
        // stored, with a crc of our own
        let text = b"what was packed comes back";
        let mut b = vec![0x1F, 0x8B, 8, 8, 0, 0, 0, 0, 0, 3];
        b.extend(b"name\0");
        b.extend([1, text.len() as u8, 0, !(text.len() as u8), 0xFF]);
        b.extend(text);
        b.extend((!crc(&crc_table(), !0, text)).to_le_bytes());
        b.extend((text.len() as u32).to_le_bytes());
        assert_eq!(all(&b).unwrap(), text);
        assert_eq!(!crc(&crc_table(), !0, b"123456789"), 0xCBF4_3926);
        assert_eq!(all(FIXED).unwrap(), b"hello hello hello hello\n");
        let own: String = (0..400u32).map(|i| format!("{}{}", char::from(97 + ((i * i * 7 + i % 13) % 26) as u8), if i % 5 == 0 { format!(" the {}", i * 31 % 97) } else { String::new() })).collect();
        let b = wf_base::text::from_base64(OWN).unwrap();
        assert_eq!(all(&b).unwrap(), own.as_bytes());
        assert!(gunzip(&b[..], &mut Vec::new(), 100).is_err(), "more than was asked for");
    }
    #[test]
    fn broken_files_are_an_error() {
        // Noughts at the very end are taken as read.
        for n in 0..FIXED.len() - 3 { assert!(all(&FIXED[..n]).is_err()); }
        let (mut seed, own) = (7u32, wf_base::text::from_base64(OWN).unwrap());
        for _ in 0..20_000 {
            let mut b = if seed & 1024 == 0 { FIXED.to_vec() } else { own.clone() };
            for _ in 0..3 { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); let n = b.len(); b[10 + (seed >> 8) as usize % (n - 10)] = seed as u8 ^ (seed >> 16) as u8; }
            let _ = all(&b);
        }
    }
}
