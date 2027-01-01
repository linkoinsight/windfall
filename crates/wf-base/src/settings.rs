//! What the person has chosen: `config.json`, the same file as before 0.18. Keys nobody here knows are left as they are.
use crate::files;
use crate::json::Json;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// So long it is waited for when another program holds it at the start. Without it nobody knows what the person wants kept private.
const WAITS: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Settings { inner: Arc<RwLock<Inner>> }
struct Inner { path: PathBuf, all: Json, /** It is there and could not be read. A copy is kept, and nothing is lost by writing. */ broken: bool }

impl Settings {
    pub fn open(path: PathBuf) -> Settings {
        let (all, broken) = match files::read_json_within(&path, WAITS) { Ok(Some(j @ Json::Map(_))) => (j, false), Ok(None) => (Json::map(), false), _ => (Json::map(), true) };
        if broken { let mut to = path.as_os_str().to_owned(); to.push(".unreadable"); let _ = std::fs::copy(&path, PathBuf::from(to)); }
        Settings { inner: Arc::new(RwLock::new(Inner { path, all, broken })) }
    }
    /// The person's own.
    pub fn of_person() -> Settings { Settings::open(files::home().join("config.json")) }
    pub fn was_broken(&self) -> bool { self.inner.read().unwrap().broken }

    /// In whatever capitals it was written by hand: 0.17 took no notice of them, and of two the last one counted.
    pub fn get(&self, key: &str) -> Json { self.inner.read().unwrap().all.entries().iter().rfind(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone()).unwrap_or_default() }
    pub fn text(&self, key: &str) -> Option<String> { self.get(key).str().map(str::to_string).filter(|s| !s.trim().is_empty()) }
    pub fn is(&self, key: &str, or: bool) -> bool { self.get(key).bool().unwrap_or(or) }
    pub fn number(&self, key: &str, or: i64, least: i64, most: i64) -> i64 { self.get(key).num().map_or(or, |n| n as i64).clamp(least, most) }
    pub fn list(&self, key: &str) -> Vec<String> { self.get(key).list().iter().filter_map(|j| j.str().map(str::to_string)).collect() }

    /// Changes one and writes it at once. Null takes it away. What somebody else has written meanwhile stays.
    pub fn set(&self, key: &str, value: impl Into<Json>) -> std::io::Result<()> {
        let mut i = self.inner.write().unwrap();
        match std::fs::read(&i.path) {
            // Held since the start, and nobody here knows what stands in it: that would be lost.
            Err(e) if i.broken && e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            r => if let Ok(Some(j @ Json::Map(_))) = files::json_of(r) { i.all = j; },
        }
        let value = value.into();
        // Where it stands already, however it is written there: another one beside it would say something else.
        if let Json::Map(all) = &mut i.all {
            if value.is_null() { all.retain(|(k, _)| !k.eq_ignore_ascii_case(key)); }
            else if let Some((_, v)) = all.iter_mut().rfind(|(k, _)| k.eq_ignore_ascii_case(key)) { *v = value; }
            else { all.push((key.into(), value)); }
        }
        files::write_json(&i.path, &i.all)?;
        i.broken = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_is_changed_and_the_others_stay() {
        let d = std::env::temp_dir().join(format!("wf-settings-{}", std::process::id()));
        let f = d.join("config.json");
        files::write(&f, br#"{ "hotkey": "Ctrl+Space", /* mine */ "somethingNew": {"a": 1}, "endSessionAfterSeconds": 5000 }"#).unwrap();
        let s = Settings::open(f.clone());
        assert_eq!((s.text("hotkey").as_deref(), s.is("enableVoiceSession", true), s.number("endSessionAfterSeconds", 30, 5, 600)), (Some("Ctrl+Space"), true, 600));
        s.set("hotkey", "Alt+F9").unwrap();
        s.set("somethingNew", Json::Null).unwrap();
        s.clone().set("assistant", "claude").unwrap();
        assert_eq!(Settings::open(f.clone()).get("hotkey").text(), "Alt+F9");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{\n  \"hotkey\": \"Alt+F9\",\n  \"endSessionAfterSeconds\": 5000,\n  \"assistant\": \"claude\"\n}\n");
        files::write(&f, b"{ oh no").unwrap();
        let s = Settings::open(f.clone());
        assert!(s.was_broken() && d.join("config.json.unreadable").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    /// 0.17 took no notice of them, and the private lists can only be written by hand.
    #[test]
    fn a_name_counts_in_whatever_capitals_it_was_written() {
        let d = std::env::temp_dir().join(format!("wf-settings-capitals-{}", std::process::id()));
        let f = d.join("config.json");
        files::write(&f, br#"{ "PrivacyExcludeProcesses": ["mydiary"], "HotKey": "Alt+F9", "ofNobody": 1, "Microphone": "a", "microphone": "b" }"#).unwrap();
        let s = Settings::open(f.clone());
        // Of two the last one counts, as it did there.
        assert_eq!((s.list("privacyExcludeProcesses"), s.text("hotkey").as_deref(), s.text("microphone").as_deref(), s.text("MICROPHONE").as_deref()), (vec!["mydiary".to_string()], Some("Alt+F9"), Some("b"), Some("b")));
        // Changed where it stands and taken away whole: a second one beside it would say something else.
        s.set("hotkey", "Ctrl+Space").unwrap();
        s.set("microphone", Json::Null).unwrap();
        s.set("assistant", "claude").unwrap();
        assert_eq!((s.text("hotkey").as_deref(), s.text("microphone")), (Some("Ctrl+Space"), None));
        assert_eq!(files::read_json(&f).unwrap().unwrap().to_string(), r#"{"PrivacyExcludeProcesses":["mydiary"],"HotKey":"Ctrl+Space","ofNobody":1,"assistant":"claude"}"#);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn one_that_is_held_at_the_start_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("wf-settings-held-{}", std::process::id()));
        let f = d.join("config.json");
        files::write(&f, br#"{ "defaultSafetyMode": "dryRun" }"#).unwrap();
        // As a virus scanner does: nobody else may read it meanwhile.
        let hold = |ms, others| { let h = std::fs::OpenOptions::new().read(true).share_mode(others).open(&f).unwrap(); std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(ms)); drop(h); }) };
        let held = hold(400, 0);
        let s = Settings::open(f.clone());
        assert_eq!((s.text("defaultSafetyMode").as_deref(), s.was_broken()), (Some("dryRun"), false));
        held.join().unwrap();
        // Longer than anybody waits for, by one that lets another file be put in its place (4): nothing is, for nobody here has read it, and it is known as soon as it can be.
        let held = hold(3000, 4);
        let s = Settings::open(f.clone());
        assert!(s.was_broken() && s.set("lastVersion", "1").is_err());
        held.join().unwrap();
        s.set("lastVersion", "1").unwrap();
        assert_eq!((s.text("defaultSafetyMode").as_deref(), s.was_broken()), (Some("dryRun"), false));
        std::fs::remove_dir_all(d).unwrap();
    }
}
