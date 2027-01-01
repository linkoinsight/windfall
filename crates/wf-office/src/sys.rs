//! What Windows knows of itself (WMI), and of the files on it (its own index).
use crate::Any;
use crate::busy::{STOPPED, under};
use crate::com;
use crate::thing::{Origin, Thing};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use wf_base::json::Json;
use wf_base::stop::Stop;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Search::{CSearchManager, ISearchManager};
use windows::Win32::System::Threading::WaitForMultipleObjects;
use windows::Win32::System::Variant::*;
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, HSTRING, Interface, PCWSTR};

const LONGEST: Duration = Duration::from_secs(60);
const MOST: usize = 20_000;

pub fn wmi(query: &str, stop: &Stop) -> Result<Vec<Json>, String> {
    let q = query.trim();
    // `root\wmi: SELECT …` asks in another part of it than the usual one.
    let (space, q) = q.split_once(':').filter(|(s, _)| s.to_ascii_lowercase().starts_with("root") && !s.contains(' ')).map_or(("root\\cimv2", q), |(s, q)| (s, q.trim()));
    let first = q.split_ascii_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if !matches!(first.as_str(), "select" | "associators" | "references") { return Err("Ask as in: SELECT Name, FreeSpace FROM Win32_LogicalDisk WHERE DriveType = 3. Or first the place and a colon: root\\wmi: SELECT * FROM WmiMonitorID".into()); }
    if q.to_ascii_lowercase().contains("win32_product") && !q.to_ascii_lowercase().contains("win32_productf") { return Err("Asking for Win32_Product makes Windows check every program that is installed, and mend those it thinks are broken. Read them in the registry instead: Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall.".into()); }
    if stop.is_set() { return Err(STOPPED.into()); }
    // On a thread that may be left behind, should Windows not answer.
    let (tx, rx) = std::sync::mpsc::channel();
    let (done, there, own) = { let d = Stop::new(); (d.clone(), d, stop.clone()) };
    let (space, q) = (space.replace('/', "\\"), q.to_string());
    std::thread::Builder::new().name("office-wmi".into()).spawn(move || {
        let on = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _ = tx.send(ask(&space, &q, &own));
        there.set();
        if on { unsafe { CoUninitialize() }; }
    }).map_err(|e| e.to_string())?;
    let r = unsafe { WaitForMultipleObjects(&[done.event(), stop.event()], false, LONGEST.as_millis() as u32) };
    if stop.is_set() { return Err(STOPPED.into()); }
    if r != WAIT_OBJECT_0 { return Err("Windows did not answer within a minute.".into()); }
    rx.try_recv().map_err(|_| "Windows did not answer.".to_string())?
}

fn ask(space: &str, q: &str, stop: &Stop) -> Result<Vec<Json>, String> {
    let plain = |e: windows::core::Error| wf_base::text::one_line(&e.message(), 300);
    let find: IWbemLocator = unsafe { CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER) }.map_err(plain)?;
    let s = unsafe { find.ConnectServer(&BSTR::from(space), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None) }.map_err(|e| if e.code().0 as u32 == 0x8004_100E { format!("Windows has no part called {space} there.") } else { plain(e) })?;
    as_us(&s);
    let all = unsafe { s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) }.map_err(plain)?;
    as_us(&all);
    // With * most of what comes is empty, and says nothing.
    let every = q.split_ascii_whitespace().nth(1) == Some("*");
    let mut out = Vec::new();
    loop {
        let (mut some, mut n) = ([const { None }; 64], 0);
        let r = unsafe { all.Next(15, &mut some, &mut n) };
        for o in some.iter().flatten() { if stop.is_set() { break; } out.push(map(o, every, 0).map_err(plain)?); }
        if stop.is_set() { return Err(STOPPED.into()); }
        if out.len() >= MOST { break; }
        if r.0 == 0 { continue; }
        match r.0 as u32 {
            0x0004_0004 => {}
            0x8004_1010 | 0x8004_1002 => return Err(near(&s, q)),
            0x8004_1017 => return Err(told(&s, q)),
            0x8004_1003 => return Err("Windows tells that only to an administrator.".into()),
            _ if r.is_err() => return Err(format!("Windows says {}", wf_base::text::one_line(&r.message(), 300))),
            _ => break,
        }
    }
    Ok(out)
}
/// Windows wants to know who asks. This goes for one interface at a time, so for exactly the one that is used.
fn as_us<T: Interface>(i: &T) {
    let p = i.as_raw();
    let _ = unsafe { CoSetProxyBlanket(windows::core::IUnknown::from_raw_borrowed(&p), RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE) };
}
fn class(q: &str) -> String { let mut w = q.split_ascii_whitespace().skip_while(|w| !w.eq_ignore_ascii_case("from")); w.nth(1).unwrap_or("").trim_matches(|c: char| !(c.is_alphanumeric() || c == '_')).to_string() }
/// There is no such class: those that sound like it.
fn near(s: &IWbemServices, q: &str) -> String {
    let c = class(q);
    let bare = |n: &str| n.to_lowercase().trim_start_matches("win32_").to_string();
    let mut all: Vec<(usize, String)> = Vec::new();
    if let Ok(e) = unsafe { s.CreateClassEnum(&BSTR::new(), WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_DEEP.0 | WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0), None) } {
        as_us(&e);
        for _ in 0..100 {
            let (mut some, mut n) = ([const { None }; 64], 0);
            let r = unsafe { e.Next(1000, &mut some, &mut n) };
            for o in some.iter().flatten() { if let Some(Json::Str(name)) = value(o, "__CLASS", 0) { let (a, b) = (bare(&name), bare(&c)); let far = wf_base::text::distance(&a, &b) + if name.starts_with("Win32_") { 0 } else { 2 }; if !name.starts_with("__") && (far <= 4 || b.len() > 3 && a.contains(&b)) { all.push((far, name)); } } }
            if r.0 != 0 { break; }
        }
    }
    all.sort();
    format!("There is no class {c}.{}", if all.is_empty() { String::new() } else { format!(" Near it: {}", all.iter().take(12).map(|a| a.1.as_str()).collect::<Vec<_>>().join(", ")) })
}
/// Something in the question is wrong: what the class has.
fn told(s: &IWbemServices, q: &str) -> String {
    let c = class(q);
    let mut o = None;
    let names = match unsafe { s.GetObject(&BSTR::from(&c), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut o), None) } { Ok(()) => o.map(|o| names(&o)).unwrap_or_default(), Err(_) => return near(s, q) };
    format!("Windows does not understand the question: {q}. {c} has: {}", names.join(", "))
}
fn names(o: &IWbemClassObject) -> Vec<String> {
    let mut all = Vec::new();
    if unsafe { o.BeginEnumeration(WBEM_FLAG_NONSYSTEM_ONLY.0) }.is_ok() { loop { let mut n = BSTR::new(); if unsafe { o.Next(0, &mut n, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) }.is_err() || n.is_empty() || all.len() > 2000 { break; } all.push(com::text(&n)); } }
    all
}
fn map(o: &IWbemClassObject, every: bool, deep: u32) -> windows::core::Result<Json> {
    let all = names(o).into_iter().filter_map(|n| { let v = value(o, &n, deep)?; if every && v.is_null() { None } else { Some((n, v)) } }).collect();
    Ok(Json::Map(all))
}
fn value(o: &IWbemClassObject, name: &str, deep: u32) -> Option<Json> {
    let (mut v, mut kind) = (VARIANT::default(), 0);
    unsafe { o.Get(&HSTRING::from(name), 0, &mut v, Some(&mut kind), None) }.ok()?;
    let t = v.vt();
    if (t == VT_UNKNOWN || t == VT_DISPATCH) && deep < 4 { let u = windows::core::IUnknown::try_from(&v).ok()?; return map(&u.cast().ok()?, true, deep + 1).ok(); }
    let one = |a: Any| match a {
        Any::Bool(b) => Json::Bool(b), Any::Num(n) => crate::sheet::number(n),
        // Numbers of 64 bits come as text, and times in a way of their own.
        Any::Text(t) if matches!(kind & 0xFFF, 20 | 21) => t.parse().map(Json::Int).unwrap_or(Json::Str(t)),
        Any::Text(t) if kind & 0xFFF == 101 => Json::Str(moment(&t).unwrap_or(t)),
        Any::Text(t) => Json::Str(t), Any::Date(d) => wf_base::time::iso(d).map_or(Json::Null, Json::Str), _ => Json::Null,
    };
    Some(match com::from(&v, &Origin::default()).ok()? { Any::Table(rows) => Json::List(rows.into_iter().flatten().map(one).collect()), a => one(a) })
}
/// `20261230091500.500000+060`: the clock there, and how many minutes it is ahead of Greenwich.
fn moment(t: &str) -> Option<String> {
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<f64>().ok();
    let ahead = n(22, 25)? * if t.get(21..22)? == "-" { -1.0 } else if t.get(21..22)? == "+" { 1.0 } else { return None };
    wf_base::time::iso(wf_base::time::from_utc(n(0, 4)?, n(4, 6)?, n(6, 8)?, n(8, 10)?, n(10, 12)? - ahead, n(12, 14)?, (n(15, 21)? / 1000.0).floor()))
}

// ---- files

/// Whether Windows keeps an index of that folder at all.
fn is_indexed(folder: &Path) -> Option<bool> {
    unsafe {
        let m: ISearchManager = CoCreateInstance(&CSearchManager, None, CLSCTX_LOCAL_SERVER).ok()?;
        let scope = m.GetCatalog(windows::core::w!("SystemIndex")).ok()?.GetCrawlScopeManager().ok()?;
        scope.IncludedInCrawlScope(&HSTRING::from(address(folder))).ok().map(|b| b.as_bool())
    }
}
fn address(folder: &Path) -> String { format!("file:///{}\\", folder.to_string_lossy().trim_start_matches("\\\\?\\").trim_end_matches(['\\', '/']).replace('/', "\\")) }

pub fn search(words: &str, folder: Option<&Path>, most: usize, stop: &Stop) -> Result<Vec<PathBuf>, String> {
    let all: Vec<String> = words.split_whitespace().map(|w| w.chars().filter(|c| !"\"'()[]%;".contains(*c)).collect::<String>()).filter(|w| !w.is_empty()).take(12).collect();
    // `*.pdf` asks for a kind of file and not for a word.
    let (kinds, words): (Vec<String>, Vec<String>) = all.into_iter().partition(|w| (w.starts_with("*.") || w.starts_with('.')) && w.len() < 12 && w.rsplit('.').next().is_some_and(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric())));
    let words: Vec<String> = words.iter().map(|w| w.trim_matches('*').to_string()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() && kinds.is_empty() { return Err("There is no word to look for.".into()); }
    let most = most.clamp(1, 1000);
    let mut place = String::from(" AND System.ItemType <> 'Directory'");
    if !kinds.is_empty() { place += &format!(" AND ({})", kinds.iter().map(|k| format!("System.FileExtension = '.{}'", k.rsplit('.').next().unwrap_or(""))).collect::<Vec<_>>().join(" OR ")); }
    under(stop, || {
        if let Some(f) = folder {
            if !f.is_dir() { return Err(format!("There is no folder {}.", f.display())); }
            if is_indexed(f) == Some(false) { return Err(format!("Windows does not keep an index of {}. It has to be looked through file by file.", f.display())); }
            place += &format!(" AND SCOPE = '{}'", address(f).trim_end_matches('\\').replace("file:///", "file:").replace('\'', "''"));
        }
        let no = |e: String| if e == STOPPED { e } else { format!("Windows' index does not answer: {e}") };
        let (db, _) = Thing::open("ADODB.Connection").map_err(no)?;
        db.call("Open", vec![Any::Text("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into())], vec![]).map_err(no)?;
        let ask = |rule: &str, order: &str| -> Result<Vec<PathBuf>, String> {
            let q = format!("SELECT TOP {most} System.ItemPathDisplay FROM SystemIndex WHERE {rule}{place} ORDER BY {order} DESC");
            let Any::Thing(rows) = db.call("Execute", vec![Any::Text(q)], vec![]).map_err(no)? else { return Ok(Vec::new()) };
            if matches!(rows.get("EOF"), Ok(Any::Bool(true))) { return Ok(Vec::new()); }
            // One row for each column: that is how it gives them.
            let t = match rows.call("GetRows", vec![], vec![]) { Ok(Any::Table(t)) => t, Err(e) if !matches!(rows.get("EOF"), Ok(Any::Bool(true))) => return Err(no(e)), _ => return Ok(Vec::new()) };
            Ok(t.into_iter().flatten().filter_map(|v| if let Any::Text(p) = v { Some(PathBuf::from(p)) } else { None }).collect())
        };
        // Those with the words in their names first, the newest before the others; then those that have them inside; and only when there is
        // none at all those that have them in the middle of another word, for that takes thirty times as long.
        let begins = words.iter().map(|w| format!("\"{w}*\"")).collect::<Vec<_>>().join(" AND ");
        let mut found = ask(&if words.is_empty() { "System.ItemPathDisplay IS NOT NULL".into() } else { format!("CONTAINS(System.FileName, '{begins}')") }, "System.DateModified")?;
        if found.len() < most && !words.is_empty() { found.extend(ask(&format!("CONTAINS('{begins}')"), "System.Search.Rank")?); }
        if found.is_empty() && !words.is_empty() { found = ask(&words.iter().map(|w| format!("System.FileName LIKE '%{}%'", w.replace('_', "[_]"))).collect::<Vec<_>>().join(" AND "), "System.DateModified")?; }
        let _ = db.call("Close", vec![], vec![]);
        let mut seen = HashSet::new();
        found.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
        found.truncate(most);
        Ok(found)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_windows_knows() {
        let s = Stop::new();
        for _ in 0..3 { let at = std::time::Instant::now(); let r = wmi("SELECT Caption, BuildNumber, LastBootUpTime, TotalVisibleMemorySize, MUILanguages FROM Win32_OperatingSystem", &s).unwrap(); eprintln!("wmi {:.1} ms", at.elapsed().as_secs_f64() * 1000.0); let o = &r[0]; assert!(o.get("Caption").text().contains("Windows") && o.get("LastBootUpTime").text().ends_with('Z') && o.get("TotalVisibleMemorySize").int() > Some(1_000_000) && !o.get("MUILanguages").list().is_empty(), "{o}"); }
        let p = wmi(&format!("SELECT * FROM Win32_Process WHERE ProcessId = {}", std::process::id()), &s).unwrap();
        assert!(p.len() == 1 && p[0].get("Name").str().is_some() && p[0].get("WorkingSetSize").int().is_some());
        let e = wmi("SELECT * FROM Win32_LogicalDisc", &s).unwrap_err();
        assert!(e.contains("Win32_LogicalDisk"), "{e}");
        let e = wmi("SELECT Nam FROM Win32_LogicalDisk", &s).unwrap_err();
        assert!(e.contains("FreeSpace"), "{e}");
        assert!(wmi("DELETE FROM x", &s).is_err() && wmi("select * from Win32_Product", &s).is_err() && wmi("root\\nope: SELECT * FROM x", &s).unwrap_err().contains("root\\nope"));
        s.set();
        assert_eq!(wmi("SELECT * FROM Win32_Process", &s), Err(STOPPED.into()));
        assert_eq!((moment("20261230091500.500000+060").as_deref(), moment("å"), moment("20261230091500.500000")), (Some("2026-12-30T08:15:00.500Z"), None, None));
        let s = Stop::new();
        let (t, at) = (s.clone(), std::time::Instant::now());
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); t.set(); });
        // Slow on every computer: each file in Windows' folder.
        let r = wmi("SELECT * FROM CIM_DataFile", &s);
        eprintln!("stopped after {:?}", at.elapsed());
        assert!(r.is_err() && at.elapsed() < Duration::from_millis(400));
    }
}
