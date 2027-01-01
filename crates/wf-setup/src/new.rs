//! Whether there is a new version, and fetching it. Nothing that comes from the net is believed before its signature or its sum is right.
use crate::put::{NEXT, patiently_until, sum_of};
use crate::{Here, New, Places, is_after, version_parts};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::child::{Child, How};
use wf_base::json::Json;
use wf_base::net;
use wf_base::stop::Stop;
use wf_base::text::wide;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::PCWSTR;

/// The public half of the key that new versions are signed with: base64 of x and y, 64 bytes, as `node tools/sign.mjs new <file>` prints it. The other half is
/// in no repository: docs/RELEASING.md. Whoever loses it can never again send a new version to those who have this one.
pub const KEY: &str = "3XikdUcsWDDQe9HeiqpUHONvjRC7e45h/WFsLKvu3FMugUD59kkLIfu6iiqygRSRx54i5xidfuGjn+/FJQKXSg==";
/// More than any version of ours will ever be.
const MOST: u64 = 200 << 20;

pub(crate) fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().trim_end_matches('=');
    let (mut out, mut have, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0u32);
    for c in text.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        have = have << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((have >> bits) as u8); have &= (1 << bits) - 1; }
    }
    Some(out)
}

struct Key(BCRYPT_KEY_HANDLE);
impl Drop for Key { fn drop(&mut self) { let _ = unsafe { BCryptDestroyKey(self.0) }; } }
/// Windows looks whether the point lies on the curve.
fn key_of(key: &str) -> Option<Key> {
    let k = from_base64(key).filter(|k| k.len() == 64)?;
    let mut blob = [BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes(), 32u32.to_le_bytes()].concat();
    blob.extend(&k);
    let mut h = Key(BCRYPT_KEY_HANDLE::default());
    unsafe { BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut h.0, &blob, 0) }.is_ok().then_some(h)
}
/// ECDSA P-256 over the SHA-256 of these very bytes, by Windows' own hand.
pub(crate) fn is_signed(bytes: &[u8], signature: &str, key: &str) -> bool {
    let (Some(s), Some(h)) = (from_base64(signature).filter(|s| s.len() == 64), key_of(key)) else { return false };
    unsafe { BCryptVerifySignature(h.0, None, &wf_base::hash::sha256(bytes), &s, BCRYPT_FLAGS(0)) }.is_ok()
}

pub(crate) type Get<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;
fn by_https(url: &str, stop: &Stop) -> Result<Vec<u8>, String> {
    if !is_https(url) { return Err("only https is asked".into()); }
    let a = net::fetch(&net::Request::get(url).header("Cache-Control", "no-cache"), 64 << 10, stop).map_err(|t| t.why)?;
    if !is_https(&a.url) { return Err("it was sent on to an address that is not https".into()); }
    Ok(a.body)
}
fn is_https(url: &str) -> bool { url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) }

impl Places {
    /// See [`crate::look_for_new`].
    pub fn look_for_new(&self, at: &str, channel: &str, stop: &Stop) -> Result<Option<New>, String> { self.look(at, channel, &|url| by_https(url, stop)) }
    #[doc(hidden)]
    pub fn look(&self, at: &str, channel: &str, get: Get) -> Result<Option<New>, String> {
        if self.here() != Here::Installed { return Ok(None); }
        if self.key.is_empty() { return Err("this build has no key to believe a new version by".into()); }
        if channel.is_empty() || !channel.bytes().all(|c| c.is_ascii_lowercase()) { return Err("there is no such channel".into()); }
        let word = format!("{}/{channel}.json", at.trim_end_matches('/'));
        let (bytes, signature) = (get(&word)?, get(&format!("{word}.sig"))?);
        // Before a word of it is read.
        if !is_signed(&bytes, &String::from_utf8_lossy(&signature), &self.key) { return Err("the word about new versions is not signed by us".into()); }
        let j = Json::parse(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let n = New { version: j.get("version").text().into(), channel: j.get("channel").text().into(), from: j.get("url").text().into(), bytes: j.get("bytes").int().and_then(|n| u64::try_from(n).ok()).unwrap_or(0), sum: j.get("sha256").text().to_ascii_lowercase() };
        if n.channel != channel { return Err("it speaks of another channel".into()); }
        if version_parts(&n.version).is_none() || !is_https(&n.from) || n.bytes == 0 || n.bytes > MOST || n.sum.len() != 64 || !n.sum.bytes().all(|c| c.is_ascii_hexdigit()) { return Err("it does not say what it should".into()); }
        Ok((is_after(&n.version, &self.version) && !self.was_bad(&n.version)).then_some(n))
    }

    /// See [`crate::fetch`].
    pub fn fetch(&self, n: &New, stop: &Stop) -> Result<PathBuf, String> { if !is_https(&n.from) { return Err("only https is asked".into()); } self.fetch_any(n, stop) }
    #[doc(hidden)]
    pub fn fetch_any(&self, n: &New, stop: &Stop) -> Result<PathBuf, String> {
        let to = self.file(NEXT);
        // It was fetched before, and there has been no good moment for it since.
        if !std::fs::metadata(&to).is_ok_and(|m| m.len() == n.bytes) || sum_of(&to).ok().as_ref() != Some(&n.sum) {
            // Never the last of the disk: three times as much stays free.
            if free_at(&self.program).is_some_and(|f| f < n.bytes.saturating_mul(4) + (20 << 20)) { return Err("there is too little room on the disk".into()); }
            let whole = net::download(&n.from, &to, Some(&n.sum), stop, &mut |have, _| have <= n.bytes);
            if let Err(t) = whole {
                let part = self.program.join(format!("{NEXT}.part"));
                if std::fs::metadata(&part).is_ok_and(|m| m.len() > n.bytes) { let _ = std::fs::remove_file(&part); }
                return Err(t.why);
            }
            // What was renamed may still lie in the memory only.
            std::fs::File::options().write(true).open(&to).and_then(|f| f.sync_all()).map_err(|e| format!("it could not be written: {e}"))?;
        }
        match self.try_out(&to, &n.version, stop) {
            Ok(()) => Ok(to),
            // Out of time or stopped says nothing about it. Everything else will be so the next time too, and would be fetched again every few hours.
            Err((is_its_fault, why)) => { if is_its_fault { let _ = std::fs::remove_file(&to); let _ = self.mark_bad(&n.version); } Err(why) }
        }
    }
    fn try_out(&self, file: &Path, version: &str, stop: &Stop) -> Result<(), (bool, String)> {
        let args = ["--are-you-well".to_string()];
        // A virus scanner that looks it over first holds it for a moment, and one that takes it away does so for good.
        let mut c = patiently_until(stop, || Child::start(&How::new(file, &args, &self.program)).map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))).map_err(|e| (matches!(e.raw_os_error(), Some(2 | 193 | 216 | 225 | 226)), format!("it could not be started: {e}")))?;
        let (tell, came) = std::sync::mpsc::sync_channel(1);
        if let Some(out) = c.output.take() { let _ = std::thread::Builder::new().name("well".into()).stack_size(64 << 10).spawn(move || { let mut b = Vec::new(); let _ = out.take(200).read_to_end(&mut b); let _ = tell.send(b); }); }
        let code = stop.until(Duration::from_secs(30), || c.code(Duration::ZERO)).ok_or_else(|| (false, if stop.is_set() { "it was stopped" } else { "it did not answer in time" }.to_string()))?;
        let said = came.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
        if code != 0 || String::from_utf8_lossy(&said).trim() != version { return Err((true, format!("it is not well (it ended with {code:#x})"))); }
        Ok(())
    }
}
fn free_at(folder: &Path) -> Option<u64> {
    let (f, mut free) = (wide(&folder.to_string_lossy()), 0u64);
    unsafe { GetDiskFreeSpaceExW(PCWSTR(f.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Registry;
    // Made with tools/sign.mjs and a pair of keys that nobody uses.
    const TRIAL: &str = "hnayPQ4OLDpKbGmztWvLuPPTSXA3gjG6nKTth29BT8MJOrM/U9OwlvaVshJP0QfcS9SIIpiLBZMOp62AAk4glw==";
    const OTHER: &str = "shk1zTQdPvn5Rth6RLpF/xf8MuA6txToGMix2U36Kjbfoz8oE/ziEZwDxu+FoOpUrn+9oOVhMgIkXWXvcLcP/g==";
    const WORDS: &[(&str, &str, &str)] = &[
    ("right", r#"{"version":"0.18.10","url":"https://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "ohW2VSTRkMk+tJtUyEMymJg/ZFotQmzzKFqMl1xFaXNsNiZboMEKoNps3UbkqWmpLkt3rowSg4RpVjZaIBjq0Q=="),
    ("same", r#"{"version":"0.18.9","url":"https://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "aWpP2+Qn75c9ufmK3pgfwozUtjMexXuWlgWAk1nu6kPhsd2ni68ayDL7qsnwV6LVbWIR5oYUCUVm+/X4sCcHig=="),
    ("older", r#"{"version":"0.18.8","url":"https://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "a5lujebwi0HoYodxS/q+vRMN5gnVHaWMvxzJRPPFYgiaHDDGCwRBf1KrPTzC0Z+fPUn5Lm4P+ad7F0nPO5QUSQ=="),
    ("http", r#"{"version":"0.18.10","url":"http://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "KU/WKVr27vyQJMMDG3O8goRMoi902WVomB0AbHehCLcndMdMPezuuxPMI7JCI8JXpADy/ikLgSVDHO7KHhA4mA=="),
    ("sum", r#"{"version":"0.18.10","url":"https://example.org/a.exe","bytes":5,"sha256":"xy","channel":"stable"}"#, "89YhHTfSB1z+lv+7b+H2GMIgdv70a2ysyikmyJAdPno/fBlUvv6UGpRP43cMNTJbwyvqIDTeEaWJXKcK4aUP+w=="),
    ("large", r#"{"version":"0.18.10","url":"https://example.org/a.exe","bytes":1000000000000,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "bi76ZDVvye9IDWLF9iYGROy7kslWWz7yC8OhwPPpkVEEMHhPBz6GZctDTpigNfZ1RG/jbjskKB833/I+u7iUtg=="),
    ("less", r#"{"version":"0.18.10","url":"https://example.org/a.exe","bytes":-5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "ubdS3z1KqyBOD/fgfF4eWQnLdfVZhUMJqi8EQzT5FZFgaU7xuQhAch/cYDBV0hbrzZHJpeZL9YJgHT1IoDJUZA=="),
    ("word", r#"{"version":"0.19.0-beta","url":"https://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "AUSLNgFJEAl2PTVoz+PBiYruwXB3CjgkCZDQUosqY94NCtGtqrvgS5JRMhZIe4L7X5u04dUCReg4F4OFpYLTfQ=="),
    ("list", r#"[1]"#, "KllX70TjnAQLyDjU8oaAUUMXCq71n492eGcyWXoXHPPDbJNobbFHqKe5n2erijlJoo7g+nD2ChcsjXEOEZNN0w=="),
    ("forged", r#"{"version":"0.18.10","url":"https://example.org/a.exe","bytes":5,"sha256":"abababababababababababababababababababababababababababababababab","channel":"stable"}"#, "vIP2SGAxcWVqQ2YpUcA62Fw5zGGNJS/CkfA3Wvt4fjlJTkfBPqCH8m38jG0Vxl21Yu5UTCaUUSfen42WqcvubQ=="),
    ];
    fn it(name: &str) -> (&'static str, &'static str) { WORDS.iter().find(|w| w.0 == name).map(|w| (w.1, w.2)).unwrap() }

    /// Without it nobody would ever be offered a new version, and nothing but this test would say so.
    #[test]
    fn this_build_has_a_key_to_believe_a_new_version_by() { assert!(key_of(KEY).is_some() && KEY != TRIAL && KEY != OTHER); }

    #[test]
    fn only_what_is_signed_by_us() {
        let (word, sign) = it("right");
        assert!(is_signed(word.as_bytes(), sign, TRIAL) && is_signed(word.as_bytes(), &format!("{sign}\r\n"), TRIAL));
        assert!(!is_signed(word.as_bytes(), sign, OTHER) && !is_signed(it("forged").0.as_bytes(), it("forged").1, TRIAL));
        // Not one bit of the word, of the signature or of the key may be another.
        for i in 0..word.len() { let mut w = word.as_bytes().to_vec(); w[i] ^= 1; assert!(!is_signed(&w, sign, TRIAL), "byte {i}"); }
        let to = |b: &[u8]| { const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; b.chunks(3).flat_map(|c| { let n = c.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)) << (8 * (3 - c.len())); (0..=c.len()).map(move |i| L[(n >> (18 - 6 * i) & 63) as usize] as char) }).collect::<String>() };
        assert_eq!(to(&from_base64(sign).unwrap()), sign.trim_end_matches('='));
        for i in 0..64 { let mut s = from_base64(sign).unwrap(); s[i] ^= 0x10; assert!(!is_signed(word.as_bytes(), &to(&s), TRIAL)); let mut k = from_base64(TRIAL).unwrap(); k[i] ^= 0x10; assert!(!is_signed(word.as_bytes(), sign, &to(&k))); }
        let nothing = "A".repeat(86);
        for s in ["", "=", "AAAA", "not base64!", "å", &nothing, &sign[..80]] { assert!(!is_signed(word.as_bytes(), s, TRIAL) && !is_signed(word.as_bytes(), sign, s), "{s}"); }
        // What is well known to be the end of many: a signature of nothing but zeros, and the point that lies nowhere.
        assert!(!is_signed(b"", &nothing, &nothing));
    }

    #[test]
    fn a_new_version_is_newer_signed_and_whole() {
        let d = std::env::temp_dir().join(format!("wf-setup-new-{}", std::process::id()));
        std::fs::create_dir_all(d.join("p")).unwrap();
        let p = Places { program: d.join("p"), old: d.join("o"), data: d.join("d"), shell: Some(d.clone()), registry: Registry::in_file(&d.join("hive.dat")).unwrap(), mark: "x".into(), me: d.join("p").join("Windfall.exe"), version: "0.18.9".into(), key: TRIAL.into(), patience: Duration::ZERO };
        std::fs::write(&p.me, b"x").unwrap();
        let look = |p: &Places, name: &str, channel: &str| p.look("https://example.org/", channel, &|url| { let (w, s) = it(name); assert!(url.starts_with(&format!("https://example.org/{channel}.json"))); Ok(if url.ends_with(".sig") { s } else { w }.into()) });
        let n = look(&p, "right", "stable").unwrap().unwrap();
        assert_eq!((n.version.as_str(), n.from.as_str(), n.bytes, n.sum.len()), ("0.18.10", "https://example.org/a.exe", 5, 64));
        for name in ["same", "older"] { assert!(look(&p, name, "stable").unwrap().is_none(), "{name}"); }
        for name in ["http", "sum", "large", "less", "word", "list", "forged"] { assert!(look(&p, name, "stable").is_err(), "{name}"); }
        // What is signed for one channel is nothing in another, and a channel is a word.
        assert!(look(&p, "right", "early").is_err() && look(&p, "right", "").is_err() && look(&p, "right", "../x").is_err());
        assert!(p.look("https://example.org", "stable", &|_| Err("no net".into())).is_err() && by_https("http://example.org/stable.json", &Stop::new()).is_err() && p.fetch(&New { from: "http://example.org/x".into(), ..n.clone() }, &Stop::new()).is_err());
        // One that did not stand here is none, the one after it is.
        p.mark_bad("0.18.10").unwrap();
        assert!(look(&p, "right", "stable").unwrap().is_none());
        assert!(look(&Places { key: OTHER.into(), ..p.clone() }, "right", "stable").is_err() && look(&Places { key: String::new(), ..p.clone() }, "right", "stable").is_err());
        assert!(look(&Places { me: d.join("elsewhere.exe"), ..p.clone() }, "right", "stable").unwrap().is_none());
        drop(p);
        let _ = std::fs::remove_dir_all(d);
    }
}
