//! The registry: read, and written so that it can be put back.
use wf_base::json::Json;
use wf_base::text::{from_wide, wide};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, LPARAM, WIN32_ERROR, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
use windows::core::{PCWSTR, PWSTR};

struct Open(HKEY);
impl Drop for Open { fn drop(&mut self) { let _ = unsafe { RegCloseKey(self.0) }; } }

/// A value as it lies there: its kind and its bytes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Value { pub kind: u32, pub bytes: Vec<u8> }

/// "HKCU\\Software\\…", "HKEY_CURRENT_USER\\…", "HKCU:\\…", "Computer\\HKEY_…", "Registry::HKEY_…".
fn root(path: &str) -> Result<(HKEY, &'static str, String), String> {
    let p = path.trim().trim_matches('"').replace('/', "\\");
    let low = p.to_ascii_lowercase();
    let skip = ["registry::", "microsoft.powershell.core\\registry::", "computer\\"].iter().find(|s| low.starts_with(**s)).map_or(0, |s| s.len());
    let (first, rest) = p[skip..].split_once('\\').unwrap_or((&p[skip..], ""));
    let (key, name) = match first.trim_end_matches(':').to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => (HKEY_CURRENT_USER, "HKCU"), "HKLM" | "HKEY_LOCAL_MACHINE" => (HKEY_LOCAL_MACHINE, "HKLM"), "HKCR" | "HKEY_CLASSES_ROOT" => (HKEY_CLASSES_ROOT, "HKCR"),
        "HKU" | "HKEY_USERS" => (HKEY_USERS, "HKU"), "HKCC" | "HKEY_CURRENT_CONFIG" => (HKEY_CURRENT_CONFIG, "HKCC"), _ => return Err(format!("{path} is not in the registry: it begins with HKCU, HKLM, HKCR, HKU or HKCC")),
    };
    Ok((key, name, rest.split('\\').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\\")))
}
/// How it is written down: one way for each place.
pub(crate) fn plain(path: &str) -> Result<String, String> { root(path).map(|(_, r, p)| format!("{r}\\{p}").trim_end_matches('\\').to_string()) }
fn why(e: WIN32_ERROR, path: &str) -> String { match e.0 { 2 | 3 => format!("{path} is not in the registry"), 5 => format!("Windows does not allow it for {path}: that needs an administrator"), _ => format!("{path}: {}", windows::core::Error::from_hresult(e.to_hresult()).message()) } }
fn open(path: &str, rights: REG_SAM_FLAGS) -> Result<Open, (WIN32_ERROR, String)> {
    let (key, _, rest) = root(path).map_err(|e| (ERROR_FILE_NOT_FOUND, e))?;
    let (rest, mut h) = (wide(&rest), HKEY::default());
    match unsafe { RegOpenKeyExW(key, PCWSTR(rest.as_ptr()), None, rights | KEY_WOW64_64KEY, &mut h) } { ERROR_SUCCESS => Ok(Open(h)), e => Err((e, why(e, path))) }
}

fn from_bytes(b: &[u8]) -> Vec<u16> { b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect() }
fn as_json(v: &Value) -> Json {
    let text = || from_wide(&from_bytes(&v.bytes));
    match (REG_VALUE_TYPE(v.kind), v.bytes.as_slice()) {
        (REG_SZ | REG_EXPAND_SZ | REG_LINK, _) => text().into(),
        (REG_DWORD, &[a, b, c, d, ..]) => (u32::from_le_bytes([a, b, c, d])).into(),
        (REG_DWORD_BIG_ENDIAN, &[a, b, c, d, ..]) => (u32::from_be_bytes([a, b, c, d])).into(),
        (REG_QWORD, &[a, b, c, d, e, f, g, h, ..]) => i64::from_le_bytes([a, b, c, d, e, f, g, h]).into(),
        (REG_MULTI_SZ, b) => Json::List(from_bytes(b).split(|c| *c == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf16_lossy(s).into()).collect()),
        (_, b) => format!("hex:{}", wf_base::hash::hex(b)).into(),
    }
}
pub(crate) fn as_text(v: &Value) -> String { let j = as_json(v); j.str().map_or_else(|| j.to_string(), Into::into) }
fn unhex(s: &str) -> Option<Vec<u8>> { let s: Vec<u8> = s.bytes().filter(|b| !matches!(b, b',' | b' ')).collect(); if s.len() % 2 == 1 { return None; } s.chunks(2).map(|c| std::str::from_utf8(c).ok().and_then(|c| u8::from_str_radix(c, 16).ok())).collect() }
/// The kind that is there already is kept when the value fits it. `hex:01ff` is bytes, a list is several texts.
pub(crate) fn from_json(j: &Json, had: Option<u32>) -> Result<Value, String> {
    let had = had.map(REG_VALUE_TYPE);
    let text = |s: &str| wide(s).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let number = |n: i64| match had {
        Some(REG_QWORD) => Value { kind: REG_QWORD.0, bytes: n.to_le_bytes().into() },
        Some(k @ (REG_SZ | REG_EXPAND_SZ)) => Value { kind: k.0, bytes: text(&n.to_string()) },
        _ => match u32::try_from(n).or_else(|_| i32::try_from(n).map(|n| n as u32)) { Ok(n) => Value { kind: REG_DWORD.0, bytes: n.to_le_bytes().into() }, Err(_) => Value { kind: REG_QWORD.0, bytes: n.to_le_bytes().into() } },
    };
    Ok(match j {
        Json::Bool(b) => number(*b as i64),
        Json::Int(_) | Json::Num(_) => match j.int() { Some(n) => number(n), None => Value { kind: REG_SZ.0, bytes: text(&j.to_string()) } },
        Json::Str(s) if s.starts_with("hex:") => Value { kind: had.filter(|k| !matches!(*k, REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ)).unwrap_or(REG_BINARY).0, bytes: unhex(&s[4..]).ok_or("after hex: come pairs of 0-9 and a-f")? },
        // A number that is written as a text stays a number where one is.
        Json::Str(s) if matches!(had, Some(REG_DWORD | REG_QWORD)) && s.trim().parse::<i64>().is_ok() => number(s.trim().parse().unwrap_or(0)),
        Json::Str(s) => Value { kind: match had { Some(k @ (REG_SZ | REG_EXPAND_SZ)) => k, _ if s.matches('%').count() > 1 => REG_EXPAND_SZ, _ => REG_SZ }.0, bytes: text(s) },
        Json::List(l) if l.iter().all(|x| x.str().is_some_and(|s| !s.is_empty())) => Value { kind: REG_MULTI_SZ.0, bytes: l.iter().flat_map(|x| text(x.text())).chain([0, 0]).collect() },
        _ => return Err("a value in the registry is a text, a number, a list of texts, or \"hex:01ff\"".into()),
    })
}

/// None when there is no such value, or no such key.
pub(crate) fn get(path: &str, name: &str) -> Result<Option<Value>, String> {
    let k = match open(path, KEY_READ) { Ok(k) => k, Err((ERROR_FILE_NOT_FOUND, e)) => { root(path)?; let _ = e; return Ok(None) } Err((_, e)) => return Err(e) };
    let name = wide(name);
    let mut b = vec![0u8; 256];
    loop {
        let (mut kind, mut n) = (REG_VALUE_TYPE(0), b.len() as u32);
        match unsafe { RegQueryValueExW(k.0, PCWSTR(name.as_ptr()), None, Some(&mut kind), Some(b.as_mut_ptr()), Some(&mut n)) } {
            ERROR_SUCCESS => { b.truncate(n as usize); return Ok(Some(Value { kind: kind.0, bytes: b })); }
            ERROR_MORE_DATA => b.resize((n as usize).max(b.len() * 2), 0),
            ERROR_FILE_NOT_FOUND => return Ok(None),
            e => return Err(why(e, path)),
        }
    }
}
/// The programs that are open look at such a setting only when they are told that it is another now. Each kind has its own word for it, and nobody is waited for.
fn tell_windows(path: &str) {
    let low = path.to_lowercase();
    let of_person = low.starts_with("hkcu") || low.starts_with("hkey_current_user");
    let word = if low.ends_with("\\themes\\personalize") || low.contains("\\dwm") { "ImmersiveColorSet" } else if low.ends_with("\\environment") { "Environment" } else if low.ends_with("\\international") { "intl" } else if low.contains("\\explorer\\") { "TraySettings" } else if low.contains("\\policies\\") { "Policy" } else if of_person && low.contains("\\control panel\\") { low.rsplit('\\').next().unwrap_or_default() } else { return };
    let w = wide(word);
    std::thread::spawn(move || unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None) });
}
/// The keys that were not there are made. None takes the value away.
pub(crate) fn put(path: &str, name: &str, value: Option<&Value>) -> Result<(), String> {
    let n = wide(name);
    let done = match value {
        None => { let k = open(path, KEY_SET_VALUE).map_err(|(_, e)| e)?; unsafe { RegDeleteValueW(k.0, PCWSTR(n.as_ptr())) } }
        Some(v) => {
            let (key, _, rest) = root(path)?;
            let (rest, mut h) = (wide(&rest), HKEY::default());
            let made = unsafe { RegCreateKeyExW(key, PCWSTR(rest.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE | KEY_WOW64_64KEY, None, &mut h, None) };
            if made != ERROR_SUCCESS { return Err(why(made, path)); }
            let k = Open(h);
            unsafe { RegSetValueExW(k.0, PCWSTR(n.as_ptr()), None, REG_VALUE_TYPE(v.kind), Some(&v.bytes)) }
        }
    };
    if done == ERROR_SUCCESS || (done == ERROR_FILE_NOT_FOUND && value.is_none()) { tell_windows(path); Ok(()) } else { Err(why(done, path)) }
}
/// The keys on the way to this one that are not there, the uppermost first.
pub(crate) fn missing(path: &str) -> Vec<String> {
    let Ok(p) = plain(path) else { return Vec::new() };
    let mut all: Vec<String> = p.match_indices('\\').map(|(i, _)| p[..i].to_string()).skip(1).chain([p.clone()]).filter(|k| matches!(open(k, KEY_READ), Err((ERROR_FILE_NOT_FOUND, _)))).collect();
    all.sort_by_key(String::len);
    all
}
/// Takes a key away when nothing is in it.
pub(crate) fn drop_empty(path: &str) {
    let is_empty = open(path, KEY_READ).is_ok_and(|k| {
        let (mut keys, mut values) = (1u32, 1u32);
        (unsafe { RegQueryInfoKeyW(k.0, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None) }) == ERROR_SUCCESS && keys + values == 0
    });
    if let (true, Ok((key, _, rest))) = (is_empty, root(path)) && !rest.is_empty() { let rest = wide(&rest); let _ = unsafe { RegDeleteKeyExW(key, PCWSTR(rest.as_ptr()), KEY_WOW64_64KEY.0, None) }; }
}

/// "HKCU\\Software\\…". Values as text or number, several texts as a list, bytes as "hex:01ff". The unnamed one is called "". Without a name all of
/// them, and after them the keys below, with a \ at the end and null as their value.
pub fn registry(path: &str, name: Option<&str>) -> Result<Vec<(String, Json)>, String> {
    if let Some(n) = name {
        let n = if n.eq_ignore_ascii_case("(default)") { "" } else { n };
        let v = get(path, n)?.ok_or_else(|| match open(path, KEY_READ) { Err((_, e)) => e, Ok(_) => format!("{path} has no value called {}", if n.is_empty() { "(Default)" } else { n }) })?;
        return Ok(vec![(n.into(), as_json(&v))]);
    }
    let k = open(path, KEY_READ).map_err(|(_, e)| e)?;
    let mut all = Vec::new();
    let (mut n, mut b) = (vec![0u16; 16_384], vec![0u8; 1 << 12]);
    for i in 0.. {
        let e = loop {
            let (mut len, mut kind, mut size) = (n.len() as u32, 0u32, b.len() as u32);
            match unsafe { RegEnumValueW(k.0, i, Some(PWSTR(n.as_mut_ptr())), &mut len, None, Some(&mut kind), Some(b.as_mut_ptr()), Some(&mut size)) } {
                ERROR_MORE_DATA if b.len() < 64 << 20 => b.resize((size as usize).max(b.len() * 2), 0),
                ERROR_SUCCESS => { all.push((String::from_utf16_lossy(n.get(..len as usize).unwrap_or(&[])), as_json(&Value { kind, bytes: b.get(..size as usize).unwrap_or(&[]).to_vec() }))); break ERROR_SUCCESS; }
                e => break e,
            }
        };
        if e != ERROR_SUCCESS { if e != ERROR_NO_MORE_ITEMS { return Err(why(e, path)); } break; }
    }
    for i in 0.. {
        let mut len = n.len() as u32;
        if (unsafe { RegEnumKeyExW(k.0, i, Some(PWSTR(n.as_mut_ptr())), &mut len, None, None, None, None) }) != ERROR_SUCCESS { break; }
        all.push((String::from_utf16_lossy(n.get(..len as usize).unwrap_or(&[])) + "\\", Json::Null));
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_and_reading() {
        for p in ["HKLM\\SOFTWARE\\Microsoft", "HKEY_LOCAL_MACHINE/SOFTWARE/Microsoft/", "hklm:\\software\\\\microsoft", "Computer\\HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft", "Registry::HKLM\\Software\\Microsoft"] { assert!(plain(p).unwrap().eq_ignore_ascii_case("HKLM\\SOFTWARE\\Microsoft"), "{p}"); }
        assert!(plain("C:\\x").is_err());
        let all = registry(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", None).unwrap();
        assert!(all.iter().any(|(n, v)| n == "CurrentMajorVersionNumber" && v.int() == Some(10)) && all.iter().any(|(n, v)| n == "ProfileList\\" && v.is_null()));
        assert!(registry(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", Some("CurrentBuild")).unwrap()[0].1.text().parse::<u32>().unwrap() > 20000);
        assert!(registry(r"HKCU\No\Such\Key", None).unwrap_err().contains("not in the registry") && registry(r"HKCU\Software", Some("no such value")).unwrap_err().contains("no value called"));
        assert_eq!(get(r"HKCU\No\Such\Key", "x"), Ok(None));
        assert!(get("nonsense", "x").is_err());
        assert_eq!(missing(r"HKCU\Software\No\Such"), [r"HKCU\Software\No", r"HKCU\Software\No\Such"]);
    }
    #[test]
    fn kinds_are_kept_when_they_fit() {
        let v = |j: Json, had| from_json(&j, had).unwrap();
        let (sz, ex, bin, dw, multi, qw) = (REG_SZ.0, REG_EXPAND_SZ.0, REG_BINARY.0, REG_DWORD.0, REG_MULTI_SZ.0, REG_QWORD.0);
        assert_eq!((v(1.into(), None).kind, v(1.into(), Some(qw)).kind, v(1.into(), Some(sz)).kind, v((1i64 << 40).into(), None).kind, v("1".into(), Some(dw)).kind, v("%A%\\b".into(), None).kind), (dw, qw, sz, qw, dw, ex));
        for (j, kind) in [("å".into(), sz), (wf_base::arr!["a", "b"], multi), ("hex:01ff".into(), bin), (7.into(), dw), ((-1i64).into(), dw)] { let x = v(j.clone(), None); assert_eq!(x.kind, kind); if kind != dw || j.int() == Some(7) { assert_eq!(as_json(&x), j); } }
        assert!(from_json(&"hex:0".into(), None).is_err() && from_json(&Json::map(), None).is_err() && from_json(&"hex:åä".into(), None).is_err());
    }
}
