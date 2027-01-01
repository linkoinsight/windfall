//! The files of the old Office and of Outlook: a small disk of its own in one file, with folders and streams.
use crate::zip::{u16_at, u32_at, u64_at};
use std::collections::HashSet;

pub const MARK: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// Numbers from here on are not places: the end of a chain, a free one, one that holds the chains.
const NO: u32 = 0xFFFF_FFFA;

pub struct Entry { pub name: String, left: u32, right: u32, child: u32, start: u32, len: u64, pub is_folder: bool }
pub struct Old<'a> { b: &'a [u8], shift: u32, next: Vec<u32>, small: Vec<u8>, small_next: Vec<u32>, small_shift: u32, below: u64, pub all: Vec<Entry> }

impl<'a> Old<'a> {
    pub fn open(b: &'a [u8]) -> Option<Old<'a>> {
        if !b.starts_with(MARK) { return None; }
        let (shift, small_shift) = (u16_at(b, 30)? as u32, u16_at(b, 32)? as u32);
        if !matches!(shift, 9 | 12) || !(4..=9).contains(&small_shift) { return None; }
        let mut o = Old { b, shift, next: Vec::new(), small: Vec::new(), small_next: Vec::new(), small_shift, below: u32_at(b, 56)? as u64, all: Vec::new() };
        // Where the chains are: the first 109 stand in the head, the others in blocks of their own, one leading to the next.
        let mut chains: Vec<u32> = (0..109).filter_map(|i| u32_at(b, 76 + i * 4)).collect();
        let (mut more, mut left) = (u32_at(b, 68)?, b.len() >> shift);
        while more < NO && left > 0 {
            let s = o.block(more);
            let n = s.len() / 4;
            if n < 2 { break; }
            chains.extend((0..n - 1).filter_map(|i| u32_at(s, i * 4)));
            more = u32_at(s, (n - 1) * 4)?;
            left -= 1;
        }
        let blocks = (b.len() >> shift) + 1;
        for c in chains.into_iter().filter(|c| *c < NO) { if o.next.len() > blocks { break; } let s = o.block(c); let had = o.next.len(); o.next.extend((0..s.len() / 4).filter_map(|i| u32_at(s, i * 4))); if o.next.len() == had { break; } }
        let folder = o.chain(u32_at(b, 48)?, u64::MAX);
        for e in folder.as_chunks::<128>().0.iter().take(100_000) {
            let n = (u16_at(e, 64)? as usize).saturating_sub(2).min(62);
            let name = crate::text::utf16(&e[..n]);
            o.all.push(Entry { name, is_folder: matches!(e[66], 1 | 5), left: u32_at(e, 68)?, right: u32_at(e, 72)?, child: u32_at(e, 76)?, start: u32_at(e, 116)?, len: if shift == 9 { u32_at(e, 120)? as u64 } else { u64_at(e, 120)? } });
        }
        let small_next = o.chain(u32_at(b, 60)?, u64::MAX);
        o.small_next = small_next.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let root = o.all.first()?;
        o.small = o.chain(root.start, root.len);
        Some(o)
    }
    fn block(&self, n: u32) -> &'a [u8] { let at = (n as usize + 1) << self.shift; self.b.get(at.min(self.b.len())..(at + (1 << self.shift)).min(self.b.len())).unwrap_or_default() }
    /// One that leads back into itself ends when it is longer than the file.
    fn chain(&self, mut at: u32, len: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while at < NO && (out.len() as u64) < len && out.len() <= self.b.len() { let s = self.block(at); if s.is_empty() { break; } out.extend_from_slice(s); at = self.next.get(at as usize).copied().unwrap_or(NO); }
        out.truncate(usize::try_from(len).unwrap_or(usize::MAX));
        out
    }
    pub fn read(&self, i: usize) -> Vec<u8> {
        let Some(e) = self.all.get(i).filter(|e| !e.is_folder) else { return Vec::new() };
        if e.len >= self.below { return self.chain(e.start, e.len); }
        let (mut out, mut at, size) = (Vec::new(), e.start, 1usize << self.small_shift);
        while at < NO && (out.len() as u64) < e.len { let from = at as usize * size; let Some(s) = self.small.get(from..self.small.len().min(from + size)).filter(|s| !s.is_empty()) else { break }; out.extend_from_slice(s); at = self.small_next.get(at as usize).copied().unwrap_or(NO); }
        out.truncate(e.len as usize);
        out
    }
    /// What is in a folder. The first of all is the outermost one.
    pub fn inside(&self, folder: usize) -> Vec<usize> {
        let (mut out, mut seen, mut todo) = (Vec::new(), HashSet::new(), vec![self.all.get(folder).map_or(NO, |e| e.child)]);
        while let Some(i) = todo.pop() { if i < NO && seen.insert(i) && let Some(e) = self.all.get(i as usize) { out.push(i as usize); todo.extend([e.left, e.right]); } }
        out
    }
    /// A document or slides that open only with a password: both say so near their beginning.
    pub fn is_locked(&self) -> bool {
        let part = |n| self.find(0, n).map(|i| self.read(i));
        part("WordDocument").is_some_and(|d| u16_at(&d, 10).is_some_and(|f| f & 0x100 != 0)) || part("Current User").is_some_and(|d| u32_at(&d, 12) == Some(0xF3D1_C4DF))
    }
    pub fn find(&self, folder: usize, name: &str) -> Option<usize> { self.inside(folder).into_iter().find(|i| self.all[*i].name.eq_ignore_ascii_case(name)) }
}

/// Makes one, for tests: streams in folders, all of them long enough to stand in blocks of their own.
#[cfg(test)]
pub fn made(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    // Every entry hangs to the right of the one before it.
    struct E { name: String, kind: u8, right: u32, child: u32, start: u32, len: u32 }
    const END: u32 = 0xFFFF_FFFE;
    let mut all = vec![E { name: "Root Entry".into(), kind: 5, right: !0, child: !0, start: END, len: 0 }];
    let (mut blocks, mut next): (Vec<u8>, Vec<u32>) = (Vec::new(), Vec::new());
    for (path, data) in parts {
        let mut at = 0usize;
        let steps: Vec<&str> = path.split('/').collect();
        for (k, step) in steps.iter().enumerate() {
            let mut i = all[at].child;
            while i != !0 && all[i as usize].name != *step { i = all[i as usize].right; }
            if i == !0 { let right = all[at].child; all.push(E { name: step.to_string(), kind: 1, right, child: !0, start: END, len: 0 }); i = all.len() as u32 - 1; all[at].child = i; }
            at = i as usize;
            if k + 1 == steps.len() {
                let mut d = data.clone();
                d.resize(d.len().max(1).next_multiple_of(512), 0);
                let from = next.len() as u32;
                for j in 0..(d.len() / 512) as u32 { next.push(from + j + 1); }
                *next.last_mut().unwrap() = END;
                blocks.extend(d);
                (all[at].kind, all[at].start, all[at].len) = (2, from, data.len() as u32);
            }
        }
    }
    let folder = next.len() as u32;
    for e in &all {
        let mut b = vec![0u8; 128];
        for (i, c) in e.name.encode_utf16().enumerate() { b[i * 2..i * 2 + 2].copy_from_slice(&c.to_le_bytes()); }
        b[64..66].copy_from_slice(&((e.name.len() as u16 + 1) * 2).to_le_bytes());
        b[66] = e.kind;
        for (at, v) in [(68, !0u32), (72, e.right), (76, e.child), (116, e.start), (120, e.len)] { b[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
        blocks.extend(b);
    }
    blocks.resize(blocks.len().next_multiple_of(512), 0);
    while (next.len() + 1) * 512 <= blocks.len() { next.push(next.len() as u32 + 1); }
    *next.last_mut().unwrap() = END;
    let chains = next.len().div_ceil(127) as u32;
    let first = next.len() as u32;
    next.extend((0..chains).map(|_| 0xFFFF_FFFDu32));
    next.resize(chains as usize * 128, !0);
    let mut out = vec![0u8; 512];
    out[..8].copy_from_slice(MARK);
    for (at, v) in [(26, 3u16), (28, 0xFFFE), (30, 9), (32, 6)] { out[at..at + 2].copy_from_slice(&v.to_le_bytes()); }
    for (at, v) in [(44, chains), (48, folder), (56, 0), (60, END), (68, END)] { out[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
    for i in 0..109 { out[76 + i * 4..80 + i * 4].copy_from_slice(&if (i as u32) < chains { first + i as u32 } else { !0 }.to_le_bytes()); }
    out.extend(blocks);
    out.extend(next.iter().flat_map(|n| n.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_and_streams() {
        let long: Vec<u8> = (0..70_000u32).map(|i| i as u8).collect();
        let b = made(&[("one", b"1".to_vec()), ("folder/two", long.clone()), ("folder/deeper/three", b"333".to_vec())]);
        let o = Old::open(&b).unwrap();
        let folder = o.find(0, "FOLDER").unwrap();
        assert!(o.all[folder].is_folder && o.read(o.find(0, "one").unwrap()) == b"1" && o.read(o.find(folder, "two").unwrap()) == long);
        assert_eq!(o.read(o.find(o.find(folder, "deeper").unwrap(), "three").unwrap()), b"333");
        // Broken in every place that says where something is.
        for i in (0..b.len()).filter(|i| *i < 512 || *i > 71_000).step_by(3) { for v in [0, 1, 0xFF] { let mut c = b.clone(); c[i] = v; if let Some(o) = Old::open(&c) { for k in 0..o.all.len().min(20) { o.read(k); o.inside(k); } } } }
        for n in (0..b.len()).step_by(777) { if let Some(o) = Old::open(&b[..n]) { for k in 0..o.all.len() { o.read(k); o.inside(k); } } }
    }
}
