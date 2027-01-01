//! What this computer is and how it is doing, fetched when somebody asks and never otherwise.
use wf_base::json::Json;
use wf_base::obj;
use wf_base::stop::Stop;
use wf_base::text::{from_wide, plain_name, wide};
use windows::Win32::Foundation::POINT;
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SLIST};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::PCWSTR;

// SAFETY, of the calls in here: what Windows writes into is ours, and is told with its size or says itself how large it is; a text ends with a zero; and nothing is kept.

/// For the assistant, when the person has switched it off (`tellAboutComputer`).
pub const OFF: &str = "it is switched off that the assistant is told about this computer, by the person or because their settings could not be read, so nothing of it is read here. Do not look it up in another way either, such as wmi, reg or run. When it is what they asked about, tell them that, and that it can be switched on again: \"tellAboutComputer\" in config.json, in Windfall's folder";
const ABOUT: [&str; 9] = ["computer", "windows", "disks", "memory", "battery", "programs", "network", "sound", "person"];

/// Everything that is quick to know, or one part of it.
pub fn facts(about: Option<&str>, stop: &Stop) -> Result<Json, String> {
    let Some(about) = about else {
        // What asks other parts of Windows takes longer, and is only fetched by its name.
        let mut all = Json::map();
        for k in ["windows", "disks", "memory", "battery", "person"] { all.set(k, one(k, stop)?); }
        all.set("more", "facts(\"computer\"), facts(\"programs\"), facts(\"network\"), facts(\"sound\")");
        return Ok(all);
    };
    let p = plain_name(about);
    let k = match p.as_str() {
        "disk" | "drives" | "drive" | "storage" | "space" | "disk space" => "disks", "ram" => "memory", "power" => "battery", "processes" | "process" | "running" | "apps" | "startup" => "programs", "wifi" | "wi-fi" | "internet" | "ip" => "network",
        "audio" | "volume" | "speakers" | "microphone" => "sound", "user" | "language" | "time" => "person", "os" | "version" | "uptime" | "system" => "windows", "hardware" | "cpu" | "processor" | "gpu" | "pc" | "model" => "computer", p => p,
    };
    if !ABOUT.contains(&k) { return Err(format!("there are no facts about \"{about}\": ask about {}, or use wmi()", ABOUT.join(", "))); }
    one(k, stop)
}

fn one(k: &str, stop: &Stop) -> Result<Json, String> {
    let ask = |q: &str| wf_office::wmi(q, stop).map(Json::List);
    let first = |q: &str| wf_office::wmi(q, stop).map(|l| l.into_iter().next().unwrap_or_default());
    Ok(match k {
        "disks" => disks(),
        "memory" => { let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() }; unsafe { GlobalMemoryStatusEx(&mut m) }.map_err(|e| e.message())?; obj! { "totalGB": gb(m.ullTotalPhys), "freeGB": gb(m.ullAvailPhys), "usedPercent": m.dwMemoryLoad as i64 } }
        "battery" => {
            let mut p = SYSTEM_POWER_STATUS::default();
            unsafe { GetSystemPowerStatus(&mut p) }.map_err(|e| e.message())?;
            // 128: there is none. 255: not known.
            if p.BatteryFlag & 128 != 0 || p.BatteryFlag == 255 { obj! { "hasBattery": false, "pluggedIn": p.ACLineStatus == 1 } } else { obj! { "hasBattery": true, "percent": p.BatteryLifePercent as i64, "pluggedIn": p.ACLineStatus == 1, "charging": p.BatteryFlag & 8 != 0 }.with_some("minutesLeft", (p.BatteryLifeTime != u32::MAX).then_some(p.BatteryLifeTime as i64 / 60)) }
        }
        "windows" => {
            const KEY: &str = "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
            let v = wf_files::registry(KEY, None).unwrap_or_default();
            let g = |n: &str| v.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| if let Json::Str(s) = v { s.clone() } else { v.to_string() }).unwrap_or_default();
            let build: i64 = g("CurrentBuildNumber").parse().unwrap_or(0);
            // Windows 11 still calls itself 10 there.
            let name = if build >= 22_000 { g("ProductName").replace("Windows 10", "Windows 11") } else { g("ProductName") };
            obj! { "name": name, "version": g("DisplayVersion"), "build": format!("{build}.{}", g("UBR")), "hoursSinceStart": (unsafe { GetTickCount64() } / 360_000) as f64 / 10.0 }
        }
        "person" => obj! { "name": std::env::var("USERNAME").unwrap_or_default(), "computer": std::env::var("COMPUTERNAME").unwrap_or_default(), "language": wf_base::place::own(), "time": wf_base::time::stamp(wf_base::time::now()) },
        "computer" => obj! { "model": first("SELECT Manufacturer, Model FROM Win32_ComputerSystem")?, "processor": first("SELECT Name, NumberOfCores, NumberOfLogicalProcessors FROM Win32_Processor")?, "graphics": ask("SELECT Name, DriverVersion FROM Win32_VideoController")? },
        "programs" => ask("SELECT Name, ProcessId, WorkingSetSize FROM Win32_Process")?,
        "network" => ask("SELECT Description, IPAddress, DefaultIPGateway, DNSServerSearchOrder FROM Win32_NetworkAdapterConfiguration WHERE IPEnabled = TRUE")?,
        _ => ask("SELECT Name, Status FROM Win32_SoundDevice")?,
    })
}

/// What papers can be made with here: said from the start, so that nobody has to look for it each time.
pub fn makers() -> &'static str {
    static HERE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HERE.get_or_init(|| {
        // Beside: a folder where programs are looked for may lie on a computer that does not answer.
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tell.send(look_for_makers()); });
        told.recv_timeout(std::time::Duration::from_millis(400)).unwrap_or_default()
    })
}
fn look_for_makers() -> String {
    let has = |app: &str| wf_files::registry(&format!("HKLM\\SOFTWARE\\Classes\\{app}.Application\\CLSID"), None).is_ok();
    let office: Vec<&str> = ["Word", "Excel", "PowerPoint", "Outlook"].into_iter().filter(|a| has(a)).collect();
    let free = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(|p| std::path::Path::new(&p).join(r"LibreOffice\program\soffice.exe")).find(|p| p.is_file());
    // What lies in WindowsApps only opens the store.
    let python = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).filter(|p| !p.starts_with(r"\\") && !p.ends_with("WindowsApps")).map(|p| p.join("python.exe")).find(|p| p.is_file()));
    said_of(&office, free.as_deref(), python.is_some())
}
fn said_of(office: &[&str], free: Option<&std::path::Path>, has_python: bool) -> String {
    let mut t = match office { [] => "No Microsoft Office here.".to_string(), [one] => format!("{one} is here."), [all @ .., last] => format!("{} and {last} are here.", all.join(", ")) };
    if let Some(p) = free { t.push_str(&format!(" LibreOffice is: {}", p.display())); }
    t.push_str(if has_python { " Python is on the path." } else { " No Python." });
    t
}
fn gb(b: u64) -> f64 { (b as f64 / 1e9 * 10.0).round() / 10.0 }

fn disks() -> Json {
    let there = unsafe { GetLogicalDrives() };
    Json::List((0..26u8).filter(|i| there & (1 << i) != 0).filter_map(|i| {
        let root = format!("{}:\\", char::from(b'A' + i));
        let w = wide(&root);
        let at = PCWSTR(w.as_ptr());
        let kind = match unsafe { GetDriveTypeW(at) } { 2 => "removable", 3 => "fixed", 4 => "network", 5 => "disc", 6 => "memory", _ => return None };
        // A drive on the network that is not there can take half a minute to say so.
        if kind == "network" { return Some(obj! { "drive": &root[..2], "kind": kind }); }
        let (mut free, mut total) = (0u64, 0u64);
        unsafe { GetDiskFreeSpaceExW(at, Some(&mut free), Some(&mut total), None) }.ok()?;
        let mut name = [0u16; 64];
        let _ = unsafe { GetVolumeInformationW(at, Some(&mut name), None, None, None, None) };
        Some(obj! { "drive": &root[..2], "kind": kind, "name": from_wide(&name), "totalGB": gb(total), "freeGB": gb(free) })
    }).collect())
}

/// What stands between the values in a file of the person's Excel: a semicolon in Sweden, a comma in England.
pub fn list_separator() -> char { let mut b = [0u16; 8]; unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SLIST, Some(&mut b)) }; from_wide(&b).chars().next().unwrap_or(',') }

pub fn mouse() -> (i32, i32) { let mut p = POINT::default(); let _ = unsafe { GetCursorPos(&mut p) }; (p.x, p.y) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_papers_can_be_made_with() {
        assert_eq!(super::said_of(&[], None, false), "No Microsoft Office here. No Python.");
        assert_eq!(super::said_of(&["Word", "Excel", "PowerPoint"], Some(std::path::Path::new(r"C:\P\soffice.exe")), true), r"Word, Excel and PowerPoint are here. LibreOffice is: C:\P\soffice.exe Python is on the path.");
        let t = std::time::Instant::now();
        assert!(super::makers().contains("Python") && super::makers() == super::makers() && t.elapsed().as_millis() < 450, "{}", super::makers());
    }
    #[test]
    fn what_windows_says_itself() {
        let s = Stop::new();
        let d = facts(Some("disk space"), &s).unwrap();
        assert!(d.list().iter().any(|d| d.get("drive").str() == Some("C:") && d.get("totalGB").num().unwrap() > d.get("freeGB").num().unwrap()));
        assert!(facts(Some("ram"), &s).unwrap().get("totalGB").num().unwrap() > 1.0);
        assert!(facts(Some("battery"), &s).unwrap().has("hasBattery"));
        assert!(facts(Some("the weather"), &s).unwrap_err().contains("disks"));
        assert!([',', ';'].contains(&list_separator()));
    }
}
