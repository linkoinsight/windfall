//! Other AI apps on this computer, and the one entry in their settings that lets them use Windfall. Where each keeps its tools was read in its own
//! documentation on 30 December 2026 (Zed: its source; how Claude Code locks its file: its program).
//!
//! Two things happen here, and only two. [`apps`] looks: it reads these files and writes nothing. [`link`] writes, and is called when the person presses for
//! it (the switch in the settings, the button on the first card, "Undo" beside what that did), for those that are linked already when Windfall has a new
//! version, and to take the entry out again when Windfall is removed. Nobody is ever linked without having been asked.
use crate::splice::{self, Field, No};
use crate::{home, note, tools};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::{files, obj, text};
use windows::Win32::System::Diagnostics::ToolHelp::*;

const ENTRY: &str = "windfall";
const FILE: &str = "Windfall.Mcp.exe";

/// Other AI apps on this computer that Windfall can be a tool of: those 0.17 knows, under the same ids, and what else is worth it. What is written there is
/// `tools\Windfall.Mcp.exe` in the data folder, which stays where it is when the program moves. One in which somebody has switched the entry off is not linked.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct App { pub id: String, pub name: String, pub is_here: bool, pub is_linked: bool, /** It is running, and only sees us after it was started again. */ pub runs: bool }

/// Where people's programs keep things. Tests have folders of their own.
struct Folders { person: PathBuf, roaming: PathBuf, local: PathBuf, set: fn(&str) -> Option<PathBuf> }
impl Folders {
    fn new() -> Folders {
        #[cfg(test)]
        { let at = home().join("person"); Folders { roaming: at.join("Roaming"), local: at.join("Local"), person: at, set: |_| None } }
        #[cfg(not(test))]
        { let of = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute()); let person = of("USERPROFILE").unwrap_or_default(); Folders { roaming: of("APPDATA").unwrap_or_else(|| person.join("AppData\\Roaming")), local: files::local(), person, set: |n| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute()) } }
    }
}

enum Form { Json(&'static [&'static str]), Toml(&'static [&'static str]) }
struct Known {
    id: &'static str, name: &'static str,
    file: fn(&Folders) -> PathBuf,
    /// Any of these there: the app is here.
    here: fn(&Folders) -> Vec<PathBuf>,
    form: Form,
    /// What it wants in the entry beside the program, as JSON or TOML.
    more: &'static [(&'static str, &'static str)],
    /// Its program and, where others have the same name, its product.
    runs: &'static [(&'static str, &'static str)],
    /// What it is known by at the door, where that was looked up in the program itself (31 December 2026). Nothing for one that runs in Node or was not looked at: it is asked about.
    marks: &'static [&'static str],
}
const SERVERS: Form = Form::Json(&["mcpServers", ENTRY]);

/// The one from the Store has a folder of its own, and does not see a change in the ordinary one once it has written there.
fn claude(f: &Folders) -> PathBuf {
    let usual = f.roaming.join("Claude");
    let name = "claude_desktop_config.json";
    let packed = std::fs::read_dir(f.local.join("Packages")).into_iter().flatten().flatten().find(|d| d.file_name().to_string_lossy().starts_with("Claude_")).map(|d| d.path().join("LocalCache\\Roaming\\Claude"));
    match packed { Some(p) if p.join(name).is_file() || !usual.join(name).is_file() => p.join(name), _ => usual.join(name) }
}
/// A folder that its owner may have put somewhere else.
fn or(f: &Folders, set: &str, usual: &str) -> PathBuf { (f.set)(set).unwrap_or_else(|| f.person.join(usual)) }

const ALL: [Known; 12] = [
    Known { id: "claude", name: "Claude", file: claude, here: |f| vec![claude(f).parent().unwrap_or(Path::new("")).to_path_buf()], form: SERVERS, more: &[], runs: &[("claude", "Claude")], marks: &["Anthropic, PBC|Claude"] },
    Known { id: "claude-code", name: "Claude Code", file: |f| (f.set)("CLAUDE_CONFIG_DIR").unwrap_or_else(|| f.person.clone()).join(".claude.json"), here: |f| vec![f.person.join(".claude.json"), or(f, "CLAUDE_CONFIG_DIR", ".claude")], form: SERVERS, more: &[("type", "\"stdio\"")], runs: &[("claude", "Claude Code")], marks: &["Anthropic, PBC|Claude Code"] },
    // It gives up after a minute otherwise, and a person may have a question to answer meanwhile.
    Known { id: "codex", name: "Codex & ChatGPT", file: |f| or(f, "CODEX_HOME", ".codex").join("config.toml"), here: |f| vec![or(f, "CODEX_HOME", ".codex")], form: Form::Toml(&["mcp_servers", ENTRY]), more: &[("tool_timeout_sec", "600")], runs: &[("codex", ""), ("chatgpt", "")], marks: &["OpenAI OpCo, LLC|Codex"] },
    Known { id: "cursor", name: "Cursor", file: |f| f.person.join(".cursor\\mcp.json"), here: |f| vec![f.person.join(".cursor")], form: SERVERS, more: &[("type", "\"stdio\"")], runs: &[("cursor", "")], marks: &["Anysphere, Inc.|Cursor"] },
    // One file for both: VS Code reads what Copilot's own program has been given. That makes its folder the first time it is used, and VS Code does not wait for it.
    Known { id: "copilot", name: "GitHub Copilot & VS Code", file: |f| or(f, "COPILOT_HOME", ".copilot").join("mcp-config.json"), here: |f| vec![or(f, "COPILOT_HOME", ".copilot"), f.roaming.join("Code")], form: SERVERS, more: &[("type", "\"stdio\""), ("tools", "[\"*\"]")], runs: &[("code", ""), ("copilot", "")], marks: &["Microsoft Corporation|Visual Studio Code", "GitHub, Inc.|GitHub Copilot CLI"] },
    Known { id: "antigravity", name: "Antigravity", file: |f| f.person.join(".gemini\\config\\mcp_config.json"), here: |f| vec![f.person.join(".gemini\\config"), f.roaming.join("Antigravity")], form: SERVERS, more: &[], runs: &[("antigravity", ""), ("agy", "")], marks: &["Google LLC|Antigravity"] },
    Known { id: "gemini", name: "Gemini CLI", file: |f| f.person.join(".gemini\\settings.json"), here: |f| vec![f.person.join(".gemini\\settings.json")], form: SERVERS, more: &[("timeout", "600000")], runs: &[], marks: &[] },
    Known { id: "windsurf", name: "Windsurf", file: |f| f.person.join(".codeium\\windsurf\\mcp_config.json"), here: |f| vec![f.person.join(".codeium\\windsurf")], form: SERVERS, more: &[], runs: &[("windsurf", "")], marks: &[] },
    Known { id: "devin", name: "Devin", file: |f| f.roaming.join("devin\\mcp_config.json"), here: |f| vec![f.roaming.join("devin")], form: SERVERS, more: &[], runs: &[("devin", "")], marks: &[] },
    Known { id: "zed", name: "Zed", file: |f| f.roaming.join("Zed\\settings.json"), here: |f| vec![f.roaming.join("Zed")], form: Form::Json(&["context_servers", ENTRY]), more: &[], runs: &[("zed", "")], marks: &[] },
    Known { id: "kiro", name: "Kiro", file: |f| f.person.join(".kiro\\settings\\mcp.json"), here: |f| vec![f.person.join(".kiro")], form: SERVERS, more: &[("requestTimeout", "600000")], runs: &[("kiro", "")], marks: &[] },
    Known { id: "lmstudio", name: "LM Studio", file: |f| f.person.join(".lmstudio\\mcp.json"), here: |f| vec![f.person.join(".lmstudio")], form: SERVERS, more: &[], runs: &[("lm studio", "")], marks: &[] },
];

fn program() -> PathBuf { tools().join(FILE) }
fn is_ours(command: &str) -> bool { command.replace('/', "\\").eq_ignore_ascii_case(&program().to_string_lossy()) }
/// Any Windfall, wherever it was before.
fn is_windfall(command: &str) -> bool { let c = command.replace('/', "\\"); let n = c.rsplit('\\').next().unwrap_or(""); n.eq_ignore_ascii_case(FILE) || n.eq_ignore_ascii_case("windfall.exe") || n.eq_ignore_ascii_case("windfall") }

/// What it is told to start, and whether that is switched on.
fn entry(k: &Known, t: &str) -> Option<(String, bool)> {
    match &k.form {
        Form::Json(path) => { let j = Json::parse_loose(t).ok()?; let e = path.iter().fold(&j, |j, p| j.get(p)); if e.is_null() { return None; } Some((e.get("command").text().into(), !e.get("disabled").is_true() && e.get("enabled").bool() != Some(false))) }
        Form::Toml(path) => splice::toml_has(t, path).then(|| (splice::toml_get(t, path, "command").unwrap_or_default(), splice::toml_get(t, path, "enabled").as_deref() != Some("false"))),
    }
}
/// Only UTF-8 is put back as it was: with its mark, when it has one.
fn read(p: &Path) -> Result<Option<(bool, String)>, String> {
    match std::fs::read(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(b) => { let (mark, b) = match b.strip_prefix(b"\xef\xbb\xbf") { Some(r) => (true, r.to_vec()), None => (false, b) }; String::from_utf8(b).map(|t| Some((mark, t))).map_err(|_| "it is no UTF-8".into()) }
    }
}

/// 0.17 gave Antigravity a folder of its own with rules for tools that are gone.
fn plugin(f: &Folders) -> PathBuf { f.person.join(".gemini\\config\\plugins\\windfall") }

/// And it is on until somebody switches it off there.
fn has_plugin(f: &Folders) -> bool {
    let is_off = || read(&f.person.join(".gemini\\config\\config.json")).ok().flatten().and_then(|(_, t)| Json::parse_loose(&t).ok()).is_some_and(|j| ["plugins", ENTRY, "enabled"].iter().fold(&j, |j, k| j.get(k)).bool() == Some(false));
    plugin(f).join("mcp_config.json").is_file() && !is_off()
}
fn is_linked(k: &Known, f: &Folders) -> bool { read(&(k.file)(f)).ok().flatten().and_then(|(_, t)| entry(k, &t)).is_some_and(|(c, on)| on && is_ours(&c)) || k.id == "antigravity" && has_plugin(f) }
/// What those are known by ([`crate::Caller::mark`]) that are linked now. In 0.17 whoever was linked came in without a question, and is not asked about when 0.18 takes over: only the
/// programs that the person had switched on there, each known by who signed it and what it is, and so no other that says it is one of them.
pub fn marks_of_linked() -> Vec<String> { let f = Folders::new(); ALL.iter().filter(|k| !k.marks.is_empty() && is_linked(k, &f)).flat_map(|k| k.marks).map(|m| m.to_string()).collect() }

/// What this one is known by at the door, as far as that is known for certain. Whoever links it has said yes to it, and is not asked about it there.
pub fn marks_of(id: &str) -> Vec<String> { ALL.iter().filter(|k| k.id == id).flat_map(|k| k.marks).map(|m| m.to_string()).collect() }

pub fn apps() -> Vec<App> {
    let (f, all) = (Folders::new(), running());
    ALL.iter().map(|k| {
        App { id: k.id.into(), name: k.name.into(), is_here: (k.here)(&f).iter().any(|p| p.exists()), is_linked: is_linked(k, &f), runs: k.runs.iter().any(|(stem, product)| all.iter().any(|(s, pid)| s == stem && (product.is_empty() || crate::who::product_of(*pid).as_deref() == Some(product)))) }
    }).collect()
}
/// The programs that run: what they are called, and their numbers.
fn running() -> Vec<(String, u32)> {
    let mut all = Vec::new();
    // SAFETY, of the three calls: the list is ours until the end of this function, and `p` says how large it is.
    let Ok(h) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map(crate::pipe::own) else { return all };
    let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(crate::pipe::raw(&h), &mut p) }.is_ok();
    while more { let n = text::from_wide(&p.szExeFile).to_lowercase(); all.push((n.strip_suffix(".exe").unwrap_or(&n).into(), p.th32ProcessID)); more = unsafe { Process32NextW(crate::pipe::raw(&h), &mut p) }.is_ok(); }
    all
}

/// Writes or takes away one entry in that app's own settings file, and nothing else in it; the file as it was is kept beside our data (`before\`). What cannot be read,
/// or holds an entry of that name that is somebody else's, is left as it is. An error is for the log and says so in English; the app tells it in the person's words.
/// Told again of one that is linked it only puts right what has changed: good for every one of [`apps`] that is linked, after an update.
pub fn link(id: &str, yes: bool) -> Result<(), String> {
    let k = ALL.iter().find(|k| k.id == id).ok_or(format!("no app is called \"{}\" here", text::one_line(id, 40)))?;
    let f = Folders::new();
    if yes && !program().is_file() { return Err(format!("{FILE} is not in its place, so {} was not told of it", k.name)); }
    let file = (k.file)(&f);
    // It may only point to where the person really keeps it.
    let file = if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) { std::fs::canonicalize(&file).map_err(|e| no(k, &e.to_string()))? } else { file };
    let r = { let _held = (id == "claude-code").then(|| Held::new(&file)).transpose().map_err(|e| no(k, &e))?; change(k, &file, yes).map_err(|e| no(k, &e)) };
    if r.is_ok() && id == "antigravity" { let old = plugin(&f); if old.join("mcp_config.json").is_file() { let to = home().join("before").join("antigravity-plugin"); let _ = std::fs::remove_dir_all(&to); let _ = std::fs::create_dir_all(home().join("before")); if let Err(e) = std::fs::rename(&old, &to) { note(&format!("0.17's folder in Antigravity could not be moved away: {e}")); } } }
    match &r { Ok(()) => note(&format!("{} {}", k.name, if yes { "has been told of Windfall" } else { "has been told to forget Windfall" })), Err(e) => note(e) }
    r
}
fn no(k: &Known, why: &str) -> String { format!("{}'s settings were left as they are: {why}", k.name) }

fn change(k: &Known, file: &Path, yes: bool) -> Result<(), String> {
    for _ in 0..5 {
        let was = read(file)?;
        let (mark, before) = was.clone().unwrap_or_default();
        let after = changed(k, &before, yes)?;
        if after == before { return Ok(()); }
        if let Some((mark, t)) = &was {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            files::write(&home().join("before").join(format!("{}-{}", k.id, name.trim_start_matches('.'))), &bytes(*mark, t)).map_err(|e| format!("they could not be kept as they were ({e})"))?;
        }
        // The app itself has written meanwhile: that must not be lost.
        if read(file)? != was { continue; }
        return files::write(file, &bytes(mark, &after)).map_err(|e| e.to_string());
    }
    Err("they are being written all the time: close it and try again".into())
}
fn bytes(mark: bool, t: &str) -> Vec<u8> { [if mark { "\u{feff}" } else { "" }, t].concat().into_bytes() }

/// The whole new text, looked over before anybody writes it: all else has to say the same as before.
fn changed(k: &Known, before: &str, yes: bool) -> Result<String, String> {
    let is_empty = before.trim().is_empty();
    if !yes && is_empty { return Ok(before.into()); }
    if let Form::Json(_) = k.form && !is_empty && !matches!(Json::parse_loose(before), Ok(Json::Map(_))) { return Err("they cannot be read as they stand".into()); }
    let there = entry(k, before);
    if let Some((c, _)) = &there && !is_windfall(c) { if !yes { return Ok(before.into()); } return Err("something else is called \"windfall\" there".into()); }
    let command = program().to_string_lossy().into_owned();
    let is_off = there.is_some_and(|(_, on)| !on);
    let fields = |command: String| -> Vec<Field> {
        let mut all = vec![("command", Some(command), false), ("args", Some("[]".into()), false)];
        if is_off { all.extend([("disabled", None, false), ("enabled", None, false)]); }
        all.extend(k.more.iter().map(|(n, v)| (*n, Some(v.to_string()), true)));
        all
    };
    let r: Result<String, No> = match (&k.form, yes) {
        (Form::Json(path), true) => splice::json_put(before, path, &fields(Json::from(command).to_string())),
        (Form::Json(path), false) => splice::json_take(before, path),
        (Form::Toml(path), true) => splice::toml_put(before, path, &fields(splice::toml_text(&command))),
        (Form::Toml(path), false) => splice::toml_take(before, path),
    };
    let after = r?;
    let is_right = match entry(k, &after) { Some((c, on)) => yes && on && is_ours(&c), None => !yes };
    let same = match &k.form { Form::Json(path) => without(before, path) == without(&after, path), Form::Toml(path) => { let rest = |t: &str| splice::toml_take(t, path).map(|t| t.trim_end().to_string()); matches!((rest(before), rest(&after)), (Ok(a), Ok(b)) if a == b) } };
    if is_right && same { Ok(after) } else { Err("the change did not come out right".into()) }
}
fn without(t: &str, path: &[&str]) -> Option<Json> {
    fn cut(j: &mut Json, path: &[&str]) { if let (Json::Map(m), Some((k, rest))) = (j, path.split_first()) { if rest.is_empty() { m.retain(|(n, _)| n != k); } else { for (n, v) in m.iter_mut() { if n == k { cut(v, rest); } } m.retain(|(n, v)| n != k || *v != Json::map()); } } }
    let mut j = if t.trim().is_empty() { Json::map() } else { Json::parse_loose(t).ok()? };
    cut(&mut j, path);
    Some(j)
}

/// Claude Code writes its file all the time, and holds this folder while it does. It reads the file again when it gets hold of it.
struct Held(PathBuf);
impl Held {
    fn new(file: &Path) -> Result<Held, String> {
        let mut at = file.as_os_str().to_owned();
        at.push(".lock");
        let (at, from) = (PathBuf::from(at), Instant::now());
        loop {
            match std::fs::create_dir(&at) {
                Ok(()) => return Ok(Held(at)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Left behind by one that has ended: it is touched every few seconds as long as somebody holds it.
                    if std::fs::metadata(&at).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(15)) { let _ = std::fs::remove_dir(&at); }
                    if from.elapsed() > Duration::from_secs(3) { return Err("they are being written right now: try again".into()); }
                    std::thread::sleep(Duration::from_millis(30));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
impl Drop for Held { fn drop(&mut self) { let _ = std::fs::remove_dir(&self.0); } }

/// What to paste into the settings of any other app that speaks MCP: a name, the program and its argument.
pub fn by_hand() -> String { obj! { "mcpServers": Json::map().with(ENTRY, obj! { "command": program().to_string_lossy().as_ref(), "args": Json::List(Vec::new()) }) }.pretty() }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// A person of our own, with nothing in their folders, and the tools in their place. One test has them at a time.
    fn person() -> (Folders, MutexGuard<'static, ()>) {
        static ONE: Mutex<()> = Mutex::new(());
        let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let f = Folders::new();
        assert!(f.person.starts_with(std::env::temp_dir()) && f.roaming.starts_with(&f.person), "never the settings of who sits here");
        let _ = std::fs::remove_dir_all(&f.person);
        std::fs::create_dir_all(&f.person).unwrap();
        std::fs::create_dir_all(tools()).unwrap();
        std::fs::write(program(), b"MZ").unwrap();
        (f, g)
    }
    fn known(id: &str) -> &'static Known { ALL.iter().find(|k| k.id == id).unwrap() }
    fn there(f: &Folders, id: &str, t: &str) -> PathBuf { let p = (known(id).file)(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, t).unwrap(); p }
    fn now(p: &Path) -> String { std::fs::read_to_string(p).unwrap() }
    fn is_linked(id: &str) -> bool { apps().into_iter().find(|a| a.id == id).unwrap().is_linked }
    /// The program as it stands in JSON.
    fn exe() -> String { Json::from(program().to_string_lossy().as_ref()).to_string() }

    /// Told, told again, told to forget: and then every byte is as it was.
    fn there_and_back(id: &str, before: &str) -> String {
        let (f, _g) = person();
        let p = there(&f, id, before);
        link(id, true).unwrap_or_else(|e| panic!("{id}: {e}\n{before}"));
        let told = now(&p);
        assert!(is_linked(id), "{told}");
        let kept = home().join("before").join(format!("{id}-{}", p.file_name().unwrap().to_string_lossy().trim_start_matches('.')));
        assert_eq!(now(&kept), before, "as it was, kept beside our data");
        let at = std::fs::metadata(&p).unwrap().modified().unwrap();
        link(id, true).unwrap();
        assert_eq!((now(&p), std::fs::metadata(&p).unwrap().modified().unwrap()), (told.clone(), at), "nothing to do and nothing written");
        link(id, false).unwrap();
        assert_eq!(now(&p), before, "{told}");
        assert!(!is_linked(id));
        told
    }

    #[test]
    fn real_settings_of_each_kind_and_every_other_byte_stays() {
        // Claude Desktop, as it writes them itself.
        let t = there_and_back("claude", "{\n  \"preferences\": {\n    \"coworkScheduledTasksEnabled\": true,\n    \"sidebarMode\": \"chat\"\n  },\n  \"mcpServers\": {\n    \"filesystem\": {\n      \"command\": \"npx\",\n      \"args\": [\n        \"-y\",\n        \"@modelcontextprotocol/server-filesystem\",\n        \"C:\\\\Users\\\\someone\\\\Desktop\"\n      ]\n    }\n  }\n}");
        assert!(t.contains(&format!("    }},\n    \"windfall\": {{\n      \"command\": {},\n      \"args\": []\n    }}\n  }}\n}}", exe())), "{t}");
        // Cursor: with tabs, remarks, a comma too many, Windows' line ends, and a key that is a secret.
        let t = there_and_back("cursor", "// my servers\r\n{\r\n\t\"mcpServers\": {\r\n\t\t// the one from work\r\n\t\t\"jira\": { \"url\": \"https://example.com/mcp\", \"headers\": { \"Authorization\": \"Bearer ${env:JIRA}\" } }, // not at home\r\n\t\t/* later:\r\n\t\t\"windfall\": { \"command\": \"nothing\" } */\r\n\t},\r\n}\r\n");
        assert!(t.contains("\r\n\t\t\"windfall\": {\r\n\t\t\t\"command\": ") && !t.replace("\r\n", "").contains('\n'), "{t}");
        // On one line, with nothing in it, with only a remark.
        for t in ["{\"mcpServers\":{\"a\":{\"command\":\"x\"}}}", "{ \"mcpServers\": { \"a\": { \"command\": \"x\" } } }", "{\n  \"mcpServers\": {}\n}\n", "{\"mcpServers\": {\"a\": 1 // one\n}}", "{\"mcpServers\": {\"a\": 1, // one\n}}", "{\n    \"mcpServers\": {\n        // none yet\n    }\n}"] { if t.contains("none yet") { continue; } there_and_back("cursor", t); }
        // Zed: settings with everything a person writes there, and the servers under another name.
        there_and_back("zed", "// Zed settings\n//\n// For information on how to configure Zed, see the Zed\n// documentation: https://zed.dev/docs/configuring-zed\n{\n  \"context_servers\": {\n    \"some\": {\n      \"command\": \"some-command\",\n      \"args\": [\"arg-1\", \"arg-2\"],\n      \"env\": {},\n    },\n  },\n  \"theme\": {\n    \"mode\": \"system\", // or light\n    \"light\": \"One Light\",\n  },\n  \"url\": \"http://a//b\",\n}\n");
        // Claude Code, with its folder held for a moment by itself.
        there_and_back("claude-code", "{\n  \"numStartups\": 12,\n  \"projects\": {\n    \"C:/work\": {\n      \"mcpServers\": {\n        \"windfall\": {\n          \"command\": \"other\"\n        }\n      },\n      \"history\": [\"{\", \"}\\\"\"]\n    }\n  },\n  \"mcpServers\": {\n    \"a\": {\n      \"type\": \"stdio\",\n      \"command\": \"b\"\n    }\n  },\n  \"userID\": \"0\"\n}");
        // Codex: tables, texts of several lines with brackets in them, lists over several lines.
        let t = there_and_back("codex", "model = \"gpt-6\"\nnotes = \"\"\"\n[mcp_servers.windfall]\ncommand = \"no\" \\\"\"\"\n\"\"\"\nwritable = [\n  \"a\", # ]\n  \"[b]\",\n]\n\n[mcp_servers.docs]\nurl = \"https://example.com/mcp\"\n\n[projects.'C:\\Users\\someone']\ntrust_level = \"trusted\"\n");
        assert!(t.ends_with(&format!("trust_level = \"trusted\"\n\n[mcp_servers.windfall]\ncommand = '{}'\nargs = []\ntool_timeout_sec = 600\n", program().display())), "{t}");
        there_and_back("codex", "[a]\r\nb = 1\r\n");
        for (id, t) in [("copilot", "{\n  \"mcpServers\": {\n    \"x\": {\n      \"type\": \"http\",\n      \"url\": \"https://example.com\",\n      \"tools\": [\"*\"]\n    }\n  }\n}\n"), ("gemini", "{\n  \"security\": {\"auth\": {\"selectedType\": \"oauth-personal\"}},\n  \"mcpServers\": {\"a\": {\"command\": \"b\"}}\n}"), ("antigravity", "{\"mcpServers\": {\"a\": {\"serverUrl\": \"b\"}}}"), ("windsurf", "{\"mcpServers\": {\"a\": {\"serverUrl\": \"b\"}}}"), ("devin", "{\"mcpServers\": {\"a\": {\"serverUrl\": \"b\"}}}"), ("kiro", "{\"mcpServers\": {\"a\": {\"command\": \"b\", \"disabled\": false}}}"), ("lmstudio", "{\n  \"mcpServers\": {\n    \"a\": {\n      \"url\": \"b\"\n    }\n  }\n}")] { there_and_back(id, t); }
    }

    #[test]
    fn a_file_that_is_not_there_or_empty_is_made() {
        for k in &ALL {
            for t in [None, Some(""), Some(" \r\n")] {
                let (f, _g) = person();
                let p = (k.file)(&f);
                if let Some(t) = t { there(&f, k.id, t); }
                link(k.id, false).unwrap();
                assert_eq!(p.is_file(), t.is_some());
                link(k.id, true).unwrap();
                assert!(is_linked(k.id), "{}: {}", k.id, now(&p));
                link(k.id, false).unwrap();
                assert!(!is_linked(k.id) && !now(&p).contains("Windfall"), "{}", now(&p));
            }
        }
        // Only the way there is missing, or it is written on one line.
        for t in ["{}", "{\"a\": 1}", "{\n  \"a\": 1 // x\n}", "{ \"a\": 1 // x\n}", "{\n  // nothing\n}", "{\n  \"mcpServers\": {\n    // none yet\n  }\n}", "\u{feff}{\n  \"a\": 1,\n}"] {
            let (f, _g) = person();
            let p = there(&f, "cursor", t);
            link("cursor", true).unwrap();
            assert!(is_linked("cursor"), "{}", now(&p));
            for left in ["// x", "// nothing", "// none yet", "\u{feff}", "\"a\": 1"] { assert_eq!(now(&p).contains(left), t.contains(left), "{}", now(&p)); }
            link("cursor", false).unwrap();
            assert!(!now(&p).contains("windfall"));
        }
    }

    #[test]
    fn what_cannot_be_read_or_is_not_ours_is_left_alone() {
        for (id, t, why) in [
            ("cursor", "{ \"mcpServers\": { ", "cannot be read"), ("cursor", "{ \"mcpServers\": [] }", "list of names"), ("cursor", "[1]", "cannot be read"), ("cursor", "{} {}", "cannot be read"), ("cursor", "hello", "cannot be read"),
            ("cursor", "{\"mcpServers\": {}, \"mcpServers\": {}}", "twice"), ("cursor", "{\"mcpServers\": {\"windfall\": {\"command\": \"C:\\\\else\\\\weather.exe\"}}}", "something else"), ("cursor", "{\"mcpServers\": {\"windfall\": {\"url\": \"https://example.com\"}}}", "something else"),
            ("codex", "[mcp_servers]\nwindfall = { command = 'windfall.exe' }\n", "another way"), ("codex", "mcp_servers.windfall.command = 'windfall.exe'\n", "another way"), ("codex", "mcp_servers = { a = { command = 'b' } }\n", "another way"), ("codex", "[mcp_servers.windfall]\ncommand = 'weather.exe'\n", "something else"),
        ] {
            let (f, _g) = person();
            let p = there(&f, id, t);
            let e = link(id, true).unwrap_err();
            assert!(e.contains(why) && e.contains("left as they are"), "{t}: {e}");
            assert_eq!(now(&p), t);
            let _ = link(id, false);
            assert_eq!(now(&p), t);
        }
        let (f, _g) = person();
        let p = there(&f, "cursor", "");
        let wide: Vec<u8> = "\u{feff}{}".encode_utf16().flat_map(u16::to_le_bytes).collect();
        std::fs::write(&p, &wide).unwrap();
        assert!(link("cursor", true).unwrap_err().contains("UTF-8"));
        assert_eq!(std::fs::read(&p).unwrap(), wide);
        // Somebody has it open for themselves alone.
        std::fs::write(&p, "{}").unwrap();
        let held = { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap() };
        assert!(link("cursor", true).is_err());
        drop(held);
        assert_eq!(now(&p), "{}");
        assert!(link("notepad", true).unwrap_err().contains("no app"));
        std::fs::remove_file(program()).unwrap();
        assert!(link("cursor", true).unwrap_err().contains("not in its place"));
    }

    #[test]
    fn what_the_person_has_set_in_our_entry_stays() {
        let (f, _g) = person();
        // An older Windfall, switched off, with a setting of theirs.
        let p = there(&f, "kiro", "{\n  \"mcpServers\": {\n    \"windfall\": {\n      \"command\": \"D:/old/Windfall.Mcp.exe\", // mine\n      \"disabled\": true,\n      \"autoApprove\": [\"windfall\"],\n      \"requestTimeout\": 5\n    }\n  }\n}\n");
        assert!(!is_linked("kiro"));
        link("kiro", true).unwrap();
        assert_eq!(now(&p), format!("{{\n  \"mcpServers\": {{\n    \"windfall\": {{\n      \"command\": {}, // mine\n      \"autoApprove\": [\"windfall\"],\n      \"requestTimeout\": 5,\n      \"args\": []\n    }}\n  }}\n}}\n", exe()));
        let p = there(&f, "codex", "[mcp_servers.windfall]\ncommand = \"D:\\\\old\\\\Windfall.Mcp.exe\"\nenabled = false # not now\nstartup_timeout_sec = 3\n\n[mcp_servers.windfall.env]\nA = \"b\"\n\n# about c\n[c]\nd = 1\n");
        assert!(!is_linked("codex"));
        link("codex", true).unwrap();
        assert!(is_linked("codex"));
        assert_eq!(now(&p), format!("[mcp_servers.windfall]\nargs = []\ntool_timeout_sec = 600\ncommand = '{}'\nstartup_timeout_sec = 3\n\n[mcp_servers.windfall.env]\nA = \"b\"\n\n# about c\n[c]\nd = 1\n", program().display()));
        link("codex", false).unwrap();
        assert_eq!(now(&p), "\n# about c\n[c]\nd = 1\n");
    }

    #[test]
    fn it_is_found_where_it_is_and_the_app_is_not_disturbed() {
        let (f, _g) = person();
        assert!(apps().iter().all(|a| !a.is_here && !a.is_linked));
        assert_eq!(apps().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["claude", "claude-code", "codex", "cursor", "copilot", "antigravity", "gemini", "windsurf", "devin", "zed", "kiro", "lmstudio"]);
        // VS Code is there, and Copilot has no folder yet.
        std::fs::create_dir_all(f.roaming.join("Code")).unwrap();
        assert!(apps().iter().all(|a| a.is_here == (a.id == "copilot")));
        link("copilot", true).unwrap();
        // Claude from the Store: its own folder, as soon as it has written there, or when there is no other.
        let (own, usual) = (f.local.join("Packages\\Claude_abc\\LocalCache\\Roaming\\Claude"), f.roaming.join("Claude"));
        assert_eq!(claude(&f).parent(), Some(usual.as_path()));
        std::fs::create_dir_all(&own).unwrap();
        assert_eq!(claude(&f).parent(), Some(own.as_path()));
        std::fs::create_dir_all(&usual).unwrap();
        std::fs::write(usual.join("claude_desktop_config.json"), "{}").unwrap();
        assert_eq!(claude(&f).parent(), Some(usual.as_path()));
        std::fs::write(own.join("claude_desktop_config.json"), "{}").unwrap();
        assert_eq!(claude(&f).parent(), Some(own.as_path()));
        // Claude Code holds its file: we wait, and give up when it is not let go. What nobody holds any more is no hindrance.
        let p = there(&f, "claude-code", "{}");
        let lock = PathBuf::from(format!("{}.lock", p.display()));
        std::fs::create_dir(&lock).unwrap();
        let l = lock.clone();
        let t = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(200)); std::fs::remove_dir(l).unwrap(); });
        link("claude-code", true).unwrap();
        t.join().unwrap();
        assert!(!lock.exists() && is_linked("claude-code"));
        std::fs::create_dir(&lock).unwrap();
        assert!(link("claude-code", false).unwrap_err().contains("right now"));
        assert!(is_linked("claude-code"));
        std::fs::remove_dir(&lock).unwrap();
        // 0.17's folder in Antigravity goes away, and is kept.
        let old = plugin(&f);
        std::fs::create_dir_all(old.join("rules")).unwrap();
        std::fs::write(old.join("mcp_config.json"), "{}").unwrap();
        assert!(is_linked("antigravity"));
        link("antigravity", true).unwrap();
        assert!(!old.exists() && is_linked("antigravity") && home().join("before\\antigravity-plugin\\rules").is_dir());
        link("antigravity", false).unwrap();
        assert!(!is_linked("antigravity"));
        assert_eq!(Json::parse(&by_hand()).unwrap().at("mcpServers.windfall.command").text(), program().to_string_lossy());
        let t = Instant::now();
        apps();
        eprintln!("looked at all of them in {:?}", t.elapsed());
    }

    /// As 0.17 has left them. Whoever was let in there is let in here, and nobody besides.
    #[test]
    fn those_that_0_17_linked_are_known_and_told_what_is_new() {
        let (f, _g) = person();
        assert!(marks_of_linked().is_empty());
        let exe = exe();
        // Codex' own program has written this one, without a time limit; and the one for all its servers is somebody else's.
        let codex = there(&f, "codex", &format!("model = \"gpt-6\"\n\n[mcp_servers.windfall]\ncommand = {exe}\n"));
        there(&f, "claude-code", &format!("{{\"mcpServers\":{{\"windfall\":{{\"type\":\"stdio\",\"command\":{exe},\"args\":[],\"env\":{{}}}}}}}}"));
        // Linked, and it runs in Node: that could be any script, so it is asked about.
        there(&f, "gemini", &format!("{{\"mcpServers\":{{\"windfall\":{{\"command\":{exe}}}}}}}"));
        // Here, with somebody else's entry of that name, and with ours switched off.
        there(&f, "cursor", "{\"mcpServers\":{\"windfall\":{\"command\":\"C:\\\\else\\\\weather.exe\"}}}");
        there(&f, "copilot", &format!("{{\"mcpServers\":{{\"windfall\":{{\"command\":{exe},\"disabled\":true}}}}}}"));
        assert_eq!(marks_of_linked(), ["Anthropic, PBC|Claude Code", "OpenAI OpCo, LLC|Codex"]);
        // The plugin in Antigravity counts for as long as it is not switched off there; and then it is not switched on behind their back.
        let old = plugin(&f);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("mcp_config.json"), format!("{{\"mcpServers\":{{\"windfall\":{{\"command\":{exe}}}}}}}")).unwrap();
        assert!(is_linked("antigravity") && marks_of_linked().contains(&"Google LLC|Antigravity".to_string()));
        let all = f.person.join(".gemini\\config\\config.json");
        std::fs::write(&all, "{\"plugins\":{\"windfall\":{\"enabled\":false}}}").unwrap();
        assert!(!is_linked("antigravity") && !marks_of_linked().contains(&"Google LLC|Antigravity".to_string()));
        std::fs::write(&all, "{\"plugins\":{\"windfall\":{\"enabled\":true}}}").unwrap();
        assert!(is_linked("antigravity"));
        for a in apps().iter().filter(|a| a.is_linked) { link(&a.id, true).unwrap(); }
        assert!(now(&codex).contains("tool_timeout_sec = 600") && is_linked("codex") && !old.exists(), "{}", now(&codex));
        // Cursor, and one file for two programs.
        let _ = std::fs::remove_dir_all(&f.person);
        for id in ["cursor", "copilot"] { there(&f, id, &format!("{{\"mcpServers\":{{\"windfall\":{{\"command\":{exe}}}}}}}")); }
        assert_eq!(marks_of_linked(), ["Anysphere, Inc.|Cursor", "Microsoft Corporation|Visual Studio Code", "GitHub, Inc.|GitHub Copilot CLI"]);
        // A mark is who signed it and what it is, never a file or a name alone.
        assert!(ALL.iter().flat_map(|k| k.marks).all(|m| m.split('|').count() == 2 && !m.contains('\\') && m.split('|').all(|p| !p.is_empty())));
    }

    #[test]
    fn nothing_of_somebody_elses_is_ever_lost_whatever_stands_there() {
        // Settings made up by the thousand, in every way they can be written.
        fn some(r: &mut u64, n: u64) -> u64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; *r % n }
        fn gap(r: &mut u64, o: &mut String, line: &str) { for _ in 0..some(r, 3) { match some(r, 7) { 0 => o.push(' '), 1 => o.push('\t'), 2 | 3 => o.push_str(line), 4 => { o.push_str("// a, \"b\": { // }"); o.push_str(line); } 5 => o.push_str("/* \" ] */"), _ => o.push_str("  ") } } }
        fn value(r: &mut u64, o: &mut String, line: &str, deep: u64) {
            match some(r, if deep > 3 { 5 } else { 9 }) {
                0 => o.push_str("true"), 1 => o.push_str("-1.5e3"), 2 => o.push_str("\"a\\\\\\\"}{\\u00e5 //\""), 3 => o.push_str("null"), 4 => o.push_str("\"å😀\""),
                5 => { o.push('['); let n = some(r, 3); for i in 0..n { gap(r, o, line); value(r, o, line, deep + 1); gap(r, o, line); if i + 1 < n || some(r, 4) == 0 { o.push(','); } } gap(r, o, line); o.push(']'); }
                _ => map(r, o, line, deep + 1, &[]),
            }
        }
        fn map(r: &mut u64, o: &mut String, line: &str, deep: u64, with: &[&str]) {
            o.push('{');
            let mut names: Vec<&str> = ["a", "b\\\"", "å", ""].into_iter().filter(|_| some(r, 2) == 0).collect();
            for w in with { let at = some(r, names.len() as u64 + 1) as usize; names.insert(at, w); }
            for (i, n) in names.iter().enumerate() {
                gap(r, o, line); o.push_str(&format!("\"{n}\"")); gap(r, o, line); o.push(':'); gap(r, o, line);
                if *n == "mcpServers" { map(r, o, line, 1, &[]); } else { value(r, o, line, deep); }
                gap(r, o, line);
                if i + 1 < names.len() || some(r, 3) == 0 { o.push(','); }
            }
            gap(r, o, line);
            o.push('}');
        }
        crate::tests::apart();
        let (mut r, k) = (0x9E37_79B9_7F4A_7C15u64, known("cursor"));
        let mut done = 0;
        for i in 0..20_000 {
            let line = if i % 2 == 0 { "\n" } else { "\r\n" };
            let mut t = String::new();
            gap(&mut r, &mut t, line);
            map(&mut r, &mut t, line, 0, if i % 5 == 0 { &[] } else { &["mcpServers"] });
            gap(&mut r, &mut t, line);
            let told = changed(k, &t, true).unwrap_or_else(|e| panic!("{e}: {t}"));
            assert_eq!(changed(k, &told, true).unwrap(), told);
            let back = changed(k, &told, false).unwrap_or_else(|e| panic!("{e}: {told}"));
            assert_eq!(without(&back, &["mcpServers", ENTRY]), without(&t, &["mcpServers", ENTRY]), "{t}\n----\n{told}\n----\n{back}");
            // Every remark is still there, both times.
            for x in [&told, &back] { assert_eq!((x.matches("// a, ").count(), x.matches("/* \" ] */").count()), (t.matches("// a, ").count(), t.matches("/* \" ] */").count()), "{t}\n----\n{x}"); }
            done += 1;
        }
        eprintln!("{done} settings changed there and back");
        // Broken ones: refused or right, never a fall.
        for i in 0..20_000 {
            let mut t = String::new();
            map(&mut r, &mut t, "\n", 0, &["mcpServers"]);
            let at = some(&mut r, t.len() as u64) as usize;
            let c: Vec<char> = t.chars().collect();
            let t: String = if i % 2 == 0 { c.iter().take(at.min(c.len())).collect() } else { c.iter().enumerate().filter(|(n, _)| *n != at).map(|(_, c)| *c).collect() };
            for id in ["cursor", "codex"] { for yes in [true, false] { let _ = changed(known(id), &t, yes); } }
        }
    }
}
