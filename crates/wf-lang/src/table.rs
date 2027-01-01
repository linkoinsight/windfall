//! Keys and values in the order they came, found again at once however many they are.
use crate::value::Val;
use std::cell::Cell;
use std::rc::Rc;

pub trait Key: 'static {
    fn mark(&self) -> u64;
    fn is(&self, other: &Self) -> bool;
    /// A key that is a whole number stands before all others in an object, by its size.
    fn number(&self) -> Option<u32> { None }
}

fn hash(b: &[u8]) -> u64 {
    let (parts, rest) = b.as_chunks::<8>();
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    let h = parts.iter().chain([&last]).fold(b.len() as u64, |h, p| (h.rotate_left(5) ^ u64::from_le_bytes(*p)).wrapping_mul(0x517c_c1b7_2722_0a95));
    h ^ (h << 32)
}

/// "0", "7", "2026" and not "07" or "-1".
pub fn whole(s: &str) -> Option<u32> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 10 || !b[0].is_ascii_digit() || (b[0] == b'0' && b.len() > 1) { return None; }
    s.parse().ok().filter(|n| *n < u32::MAX)
}

impl Key for Rc<str> {
    fn mark(&self) -> u64 { hash(self.as_bytes()) }
    fn is(&self, other: &Self) -> bool { Rc::ptr_eq(self, other) || **self == **other }
    fn number(&self) -> Option<u32> { whole(self) }
}
impl Key for Val {
    fn mark(&self) -> u64 {
        match self {
            Val::Str(s) => hash(s.as_bytes()), Val::Num(n) => hash(&(if *n == 0.0 { 0.0 } else { *n }).to_bits().to_le_bytes()), Val::Bool(b) => 1 + *b as u64, Val::Null => 3, Val::Undefined => 4,
            Val::List(p) => p.as_ptr() as u64 >> 4, Val::Map(p) => p.as_ptr() as u64 >> 4, Val::Set(p) | Val::Dict(p) => p.as_ptr() as u64 >> 4, Val::Date(p) => p.as_ptr() as u64 >> 4, Val::Func(p) => Rc::as_ptr(p) as u64 >> 4, _ => 5,
        }
    }
    fn is(&self, other: &Self) -> bool { self.same_key(other) }
}

pub struct Table<K: Key> {
    /// What was taken away leaves a hole, so that the places of the others stay.
    all: Vec<Option<(K, Val)>>, holes: usize,
    /// Below the place from 1, above half of the key's mark: so most keys that are others need not be looked at.
    slots: Vec<u64>,
    /// Whether keys that are numbers have to be put first when they are gone through.
    mixed: bool, words: bool, largest: u32,
    /// How many go through it by place at this moment: no hole may be closed then.
    pub(crate) busy: Cell<u32>,
    /// Object.freeze: nothing in it is changed any more.
    pub(crate) frozen: bool,
}
impl<K: Key> Default for Table<K> { fn default() -> Self { Table { all: Vec::new(), holes: 0, slots: Vec::new(), mixed: false, words: false, largest: 0, busy: Cell::new(0), frozen: false } } }
impl<K: Key + Clone> Clone for Table<K> { fn clone(&self) -> Self { Table { all: self.all.clone(), slots: self.slots.clone(), busy: Cell::new(0), frozen: false, ..*self } } }
impl<K: Key> Drop for Table<K> { fn drop(&mut self) { crate::value::bury(&mut self.all); } }

impl<K: Key> Table<K> {
    pub fn with_room(n: usize) -> Self { let mut t = Table::default(); t.all = Vec::with_capacity(n); t }
    pub fn len(&self) -> usize { self.all.len() - self.holes }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn clear(&mut self) { if self.busy.get() > 0 { self.all.iter_mut().for_each(|v| *v = None); self.holes = self.all.len(); } else { *self = Table::default(); } }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &Val)> {
        // The number of a key, or the largest when it is a word, and after it the place.
        let mut order = Vec::new();
        if self.mixed { order.extend(self.all.iter().enumerate().map(|(i, v)| (v.as_ref().and_then(|(k, _)| k.number()).unwrap_or(u32::MAX) as u64) << 32 | i as u64)); order.sort_unstable(); }
        (0..self.all.len()).filter_map(move |i| self.all[order.get(i).map_or(i, |i| *i as u32 as usize)].as_ref()).map(|(k, v)| (k, v))
    }
    /// What stands at a place, for going through it while it changes: None after the last, Some(None) for a hole.
    pub fn at_place(&self, i: usize) -> Option<Option<(&K, &Val)>> { self.all.get(i).map(|v| v.as_ref().map(|(k, v)| (k, v))) }

    fn place(&self, mark: impl FnOnce() -> u64, is: impl Fn(&K) -> bool) -> Option<usize> {
        let here = |i: usize| self.all[i].as_ref().is_some_and(|(k, _)| is(k));
        if self.slots.is_empty() { return (0..self.all.len()).find(|i| here(*i)); }
        let (mask, mark) = (self.slots.len() - 1, mark() >> 32);
        let mut i = mark as usize & mask;
        loop { match self.slots[i] { 0 => return None, n if n >> 32 == mark && here(n as u32 as usize - 1) => return Some(n as u32 as usize - 1), _ => i = (i + 1) & mask } }
    }
    fn note(slots: &mut [u64], entry: u64) {
        let mask = slots.len() - 1;
        let mut i = (entry >> 32) as usize & mask;
        while slots[i] != 0 { i = (i + 1) & mask; }
        slots[i] = entry;
    }
    fn entry(mark: u64, n: usize) -> u64 { mark >> 32 << 32 | (n as u64 + 1) }
    fn index(&mut self) {
        let mut entries = std::mem::take(&mut self.slots);
        if self.holes * 2 > self.all.len() && self.busy.get() == 0 { self.all.retain(Option::is_some); self.holes = 0; entries.clear(); }
        if self.all.len() <= 8 { return; }
        self.slots.resize((self.all.len() * 2).next_power_of_two(), 0);
        if entries.is_empty() { entries.extend(self.all.iter().enumerate().filter_map(|(n, v)| v.as_ref().map(|(k, _)| Self::entry(k.mark(), n)))); }
        for e in entries { if e != 0 { Self::note(&mut self.slots, e); } }
    }

    pub fn get(&self, k: &K) -> Option<&Val> { let i = self.place(|| k.mark(), |x| x.is(k))?; self.all[i].as_ref().map(|(_, v)| v) }
    pub fn has(&self, k: &K) -> bool { self.get(k).is_some() }
    pub fn get_mut(&mut self, k: &K) -> Option<&mut Val> { let i = self.place(|| k.mark(), |x| x.is(k))?; self.all[i].as_mut().map(|(_, v)| v) }
    pub fn set(&mut self, k: K, v: Val) {
        if let Some(old) = self.get_mut(&k) { *old = v; return; }
        self.push(k, v);
    }
    fn push(&mut self, k: K, v: Val) {
        let mark = if self.slots.is_empty() { 0 } else { k.mark() };
        match k.number() { Some(n) => { self.mixed |= self.words || self.largest > n; self.largest = self.largest.max(n); } None => self.words = true }
        self.all.push(Some((k, v)));
        if self.slots.is_empty() { if self.all.len() > 8 { self.index(); } } else { Self::note(&mut self.slots, Self::entry(mark, self.all.len() - 1)); if self.all.len() * 4 > self.slots.len() * 3 { self.index(); } }
    }
    pub fn remove(&mut self, k: &K) -> bool {
        let Some(i) = self.place(|| k.mark(), |x| x.is(k)) else { return false };
        if self.slots.is_empty() && self.busy.get() == 0 { self.all.remove(i); } else { self.all[i] = None; self.holes += 1; if self.holes > 32 && self.holes * 2 > self.all.len() && self.busy.get() == 0 { self.index(); } }
        true
    }
}

impl Table<Rc<str>> {
    pub fn by(&self, k: &str) -> Option<&Val> { let i = self.place(|| hash(k.as_bytes()), |x| **x == *k)?; self.all[i].as_ref().map(|(_, v)| v) }
    /// The one that was put in first of all that are the same, so that they can be told apart by where they are.
    pub fn one(&mut self, k: &str) -> Rc<str> {
        if let Some(i) = self.place(|| hash(k.as_bytes()), |x| **x == *k) && let Some((k, _)) = &self.all[i] { return k.clone(); }
        let k: Rc<str> = k.into();
        self.push(k.clone(), Val::Undefined);
        k
    }
}
impl<K: Key> FromIterator<(K, Val)> for Table<K> { fn from_iter<I: IntoIterator<Item = (K, Val)>>(all: I) -> Self { let all = all.into_iter(); let mut t = Table::with_room(all.size_hint().0.min(1 << 16)); for (k, v) in all { t.set(k, v); } t } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn found_again_in_the_order_they_came() {
        let mut t: Table<Rc<str>> = Table::default();
        for i in 0..5000 { t.set(format!("k{}", i % 2500).into(), Val::from(i)); }
        assert_eq!((t.len(), t.by("k7").map(|v| v.num()), t.by("k2500").is_none()), (2500, Some(2507.0), true));
        assert!(t.remove(&"k0".into()) && !t.remove(&"k0".into()));
        assert_eq!((&**t.iter().next().unwrap().0, t.by("k2499").map(|v| v.num()), t.len()), ("k1", Some(4999.0), 2499));
        for i in 1..2499 { assert!(t.remove(&format!("k{i}").into())); }
        assert_eq!((t.len(), t.iter().count(), t.by("k2499").map(|v| v.num())), (1, 1, Some(4999.0)));
        let mut s: Table<Val> = Table::default();
        for v in [Val::Num(f64::NAN), Val::Num(f64::NAN), Val::Num(0.0), Val::Num(-0.0), Val::from("0"), Val::Null, Val::Undefined, Val::list(vec![]), Val::list(vec![])] { s.set(v, Val::Undefined); }
        assert_eq!(s.len(), 7);
    }
    #[test]
    fn numbers_stand_first_by_their_size() {
        for (put, want) in [("b 2 a 1", "1 2 b a"), ("1 2 3", "1 2 3"), ("3 1 2", "1 2 3"), ("x 07 7 -1 1.5", "7 x 07 -1 1.5"), ("a 1", "1 a"), ("1 a 2", "1 2 a"), ("4294967295 1", "1 4294967295")] {
            let t: Table<Rc<str>> = put.split(' ').map(|k| (k.into(), Val::Null)).collect();
            assert_eq!(t.iter().map(|(k, _)| &**k).collect::<Vec<_>>().join(" "), want, "{put}");
        }
    }
}
