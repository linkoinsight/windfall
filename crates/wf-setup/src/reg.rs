//! The person's part of the registry, or in a trial a file of its own that nobody else sees.
use std::path::Path;
use std::sync::Arc;
use wf_base::text::{from_wide, wide};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::*;
use windows::core::PCWSTR;

// SAFETY, where nothing else is said: a key is held by a `Root` for longer than the call takes, a text ends with a zero, and a room is told with its size.

struct Root { key: HKEY, is_own: bool }
// SAFETY: a key may be used from any thread. It is closed once, by the last who holds it, and only when we have opened it.
unsafe impl Send for Root {}
unsafe impl Sync for Root {}
impl Drop for Root { fn drop(&mut self) { if self.is_own { let _ = unsafe { RegCloseKey(self.key) }; } } }

#[derive(Clone)]
pub struct Registry(Arc<Root>);
/// Name, kind and bytes, as they stand there.
pub(crate) type Value = (String, u32, Vec<u8>);

fn told(e: WIN32_ERROR) -> Result<(), String> { if e == ERROR_SUCCESS { Ok(()) } else { Err(format!("the registry said no ({})", e.0)) } }
fn gone(e: WIN32_ERROR) -> Result<(), String> { if e == ERROR_FILE_NOT_FOUND { Ok(()) } else { told(e) } }

impl Registry {
    pub fn of_person() -> Registry { Registry(Arc::new(Root { key: HKEY_CURRENT_USER, is_own: false })) }
    /// Nothing in here is in the real one, and it can only be reached through this.
    pub fn in_file(file: &Path) -> Result<Registry, String> {
        let (f, mut key) = (wide(&file.to_string_lossy()), HKEY::default());
        told(unsafe { RegLoadAppKeyW(PCWSTR(f.as_ptr()), &mut key, KEY_ALL_ACCESS.0, 0, None) })?;
        Ok(Registry(Arc::new(Root { key, is_own: true })))
    }

    fn read(&self, key: &str, name: &str, kinds: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
        let (k, n) = (wide(key), wide(name));
        let mut b = vec![0u8; 512];
        // It may have grown between two looks.
        for _ in 0..4 {
            let mut size = b.len() as u32;
            match unsafe { RegGetValueW(self.0.key, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), kinds, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) } {
                ERROR_SUCCESS => { b.truncate(size as usize); return Some(b); }
                ERROR_MORE_DATA => b.resize((size as usize).max(b.len() * 2), 0),
                _ => return None,
            }
        }
        None
    }
    pub fn text(&self, key: &str, name: &str) -> Option<String> { self.read(key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND).map(|b| from_wide(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())) }
    pub fn bytes(&self, key: &str, name: &str) -> Option<Vec<u8>> { self.read(key, name, RRF_RT_REG_BINARY) }

    fn set(&self, key: &str, name: &str, kind: u32, b: &[u8]) -> Result<(), String> {
        let (k, n) = (wide(key), wide(name));
        told(unsafe { RegSetKeyValueW(self.0.key, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), kind, Some(b.as_ptr().cast()), b.len() as u32) })
    }
    pub fn set_text(&self, key: &str, name: &str, value: &str) -> Result<(), String> { self.set(key, name, REG_SZ.0, &wide(value).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>()) }
    pub fn set_number(&self, key: &str, name: &str, value: u32) -> Result<(), String> { self.set(key, name, REG_DWORD.0, &value.to_le_bytes()) }
    #[doc(hidden)]
    pub fn set_bytes(&self, key: &str, name: &str, value: &[u8]) -> Result<(), String> { self.set(key, name, REG_BINARY.0, value) }
    /// What is not there is gone already.
    pub fn remove(&self, key: &str, name: &str) -> Result<(), String> { let (k, n) = (wide(key), wide(name)); gone(unsafe { RegDeleteKeyValueW(self.0.key, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr())) }) }
    /// A key and all that is below it.
    pub fn remove_key(&self, key: &str) -> Result<(), String> { let k = wide(key); gone(unsafe { RegDeleteTreeW(self.0.key, PCWSTR(k.as_ptr())) }) }

    /// All values of a key, or None when there is no such key.
    pub(crate) fn values(&self, key: &str) -> Option<Vec<Value>> {
        let (k, mut open) = (wide(key), HKEY::default());
        if unsafe { RegOpenKeyExW(self.0.key, PCWSTR(k.as_ptr()), None, KEY_QUERY_VALUE, &mut open) } != ERROR_SUCCESS { return None; }
        let open = Root { key: open, is_own: true };
        let mut all = Vec::new();
        for i in 0..200 {
            let (mut name, mut n) = ([0u16; 256], 256u32);
            let (mut b, mut size, mut kind) = (vec![0u8; 4096], 4096u32, 0u32);
            if unsafe { RegEnumValueW(open.key, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut n, None, Some(&mut kind), Some(b.as_mut_ptr()), Some(&mut size)) } != ERROR_SUCCESS { break; }
            b.truncate(size as usize);
            all.push((from_wide(&name), kind, b));
        }
        Some(all)
    }
    /// As it was when [`Registry::values`] was asked.
    pub(crate) fn put_back(&self, key: &str, was: &Option<Vec<Value>>) {
        let _ = self.remove_key(key);
        for (name, kind, b) in was.iter().flatten() { let _ = self.set(key, name, *kind, b); }
    }
}
