//! SHA-256, from Windows.
use windows::Win32::Security::Cryptography::*;

// SAFETY, where nothing else is said: the pieces go with their lengths. The memory of a sum is Windows' own, made in `default` and let go of once, in `Drop`. One that could not be
// made is zero, and Windows says no to that.

pub fn sha256(bytes: &[u8]) -> [u8; 32] { let mut out = [0u8; 32]; let s = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }; debug_assert!(s.is_ok()); out }
pub fn hex(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }

/// For what comes in pieces.
pub struct Sha256(BCRYPT_HASH_HANDLE);
// SAFETY: a sum belongs to no thread, and whoever adds to it has it for themselves (`&mut self`).
unsafe impl Send for Sha256 {}
impl Default for Sha256 { fn default() -> Self { let mut h = BCRYPT_HASH_HANDLE::default(); let _ = unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }; Sha256(h) } }
impl Sha256 {
    pub fn add(&mut self, b: &[u8]) { let _ = unsafe { BCryptHashData(self.0, b, 0) }; }
    pub fn end(self) -> [u8; 32] { let mut out = [0u8; 32]; let _ = unsafe { BCryptFinishHash(self.0, &mut out, 0) }; out }
}
impl Drop for Sha256 { fn drop(&mut self) { let _ = unsafe { BCryptDestroyHash(self.0) }; } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_sums() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut h = Sha256::default();
        h.add(b"a"); h.add(b"bc");
        assert_eq!(h.end(), sha256(b"abc"));
    }
}
