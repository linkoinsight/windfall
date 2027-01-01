//! Which assistants there are, where they lie on this computer, and how the person gets one and signs in. Only looked for, never started,
//! and what they keep of a sign-in is never read: that it is there is enough.
use crate::{Kin, Why};
use crate::child::{Child, How, Size};
use crate::pieces::{is_of_an_editor, person};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::files::local;
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::text::{one_line, wide};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows::Win32::System::Registry::*;
use windows::core::PCWSTR;

struct Known {
    id: &'static str, name: &'static str, maker: &'static str,
    /// Names it goes by as a program, and what each is started with.
    commands: &'static [(&'static str, &'static [&'static str])],
    /// What winget calls it.
    winget: Option<&'static str>,
    /// What it is started with to sign in, in a window of its own. It asks by itself where this is empty.
    sign_in: &'static [&'static str],
    writes_openly: bool, sees: bool, tells_use: bool, can_be_steered: bool,
}
const fn plain(id: &'static str, name: &'static str, maker: &'static str, commands: &'static [(&'static str, &'static [&'static str])]) -> Known {
    Known { id, name, maker, commands, winget: None, sign_in: &[], writes_openly: false, sees: false, tells_use: false, can_be_steered: false }
}
/// In the order they are taken when nobody has chosen: the quickest first, as we measured them.
const ALL: [Known; 13] = [
    Known { winget: Some("Anthropic.ClaudeCode"), sign_in: &["auth", "login"], writes_openly: true, sees: true, tells_use: true, can_be_steered: true, ..plain("claude", "Claude", "Anthropic", &[("claude", &[])]) },
    // No program: it is asked over the net.
    Known { writes_openly: true, sees: true, ..plain(crate::CHATGPT, "ChatGPT", "OpenAI", &[]) },
    // Winget gives a program its short name by a link, and only an administrator or a developer may make one. For all others it keeps the name it was packed with.
    Known { winget: Some("OpenAI.Codex"), sign_in: &["login"], sees: true, tells_use: true, can_be_steered: true, ..plain("codex", "ChatGPT (Codex)", "OpenAI", &[("codex", &["app-server"]), ("codex-x86_64-pc-windows-msvc", &["app-server"]), ("codex-aarch64-pc-windows-msvc", &["app-server"])]) },
    Known { winget: Some("Google.AntigravityCLI"), sees: true, ..plain("antigravity", "Gemini (Antigravity)", "Google", &[("agy", &["acp"])]) },
    Known { winget: Some("GitHub.Copilot"), sign_in: &["login"], ..plain("copilot", "GitHub Copilot", "GitHub", &[("copilot", &["--acp", "--stdio"])]) },
    // Cursor became Grok Build on 30 November 2026.
    plain("cursor", "Grok Build (Cursor)", "xAI", &[("grok", &["agent", "stdio"]), ("cursor-agent", &["acp"])]),
    plain("gemini", "Gemini CLI", "Google", &[("gemini", &["--acp"])]),
    plain("goose", "Goose", "Block", &[("goose", &["acp"])]),
    plain("opencode", "OpenCode", "SST", &[("opencode", &["acp"])]),
    plain("qwen", "Qwen Code", "Alibaba", &[("qwen", &["--acp"])]),
    plain("kimi", "Kimi", "Moonshot AI", &[("kimi", &["acp"])]),
    plain("cline", "Cline", "Cline", &[("cline", &["--acp"])]),
    plain("vibe", "Mistral Vibe", "Mistral AI", &[("vibe-acp", &[])]),
];

pub fn known(own_command: Option<&str>) -> Vec<Kin> {
    let folders = folders();
    let there = Lying::look(&folders);
    let mut all: Vec<Kin> = ALL.iter().map(|k| {
        let found = k.commands.iter().find_map(|(name, args)| there.find(name).map(|p| (p, args)));
        // Also for one that is not here yet: then it is what it will be started with.
        let (program, args) = found.map_or_else(|| (None, k.commands.first().map_or(&[][..], |c| c.1)), |(p, a)| (Some(p), *a));
        let args = args.iter().map(|a| a.to_string()).collect();
        // Only the program itself and the newest of an editor's copies are compared: asking a file for its version costs more than finding it.
        let (program, version) = if k.id == "claude" { newer(program, claude_of_an_editor()) } else { let v = program.as_deref().and_then(|p| version_beside(p).or_else(|| file_version(p).map(|v| in_words(&v)))); (program, v) };
        let is_here = program.is_some() || k.id == crate::CHATGPT;
        Kin { id: k.id.into(), name: k.name.into(), maker: k.maker.into(), program, args, version, signed_in: if is_here { signed_in(k.id) } else { None }, can_get: k.winget.is_some(), has_us: is_here && has_us(k.id), writes_openly: k.writes_openly, sees: k.sees, tells_use: k.tells_use, can_be_steered: k.can_be_steered }
    }).collect();
    all.sort_by_key(|k| !can_be_used(k));
    if let Some(own) = own_command.and_then(|c| of_their_own(c, &there)) { all.insert(0, own); }
    all
}

fn can_be_used(k: &Kin) -> bool { k.program.is_some() || k.id == crate::CHATGPT && k.signed_in == Some(true) }
pub fn best(all: &[Kin]) -> Option<&Kin> {
    let rank = |k: &Kin| match k.signed_in { Some(true) => 0, None => 1, Some(false) => 2 };
    all.iter().filter(|k| can_be_used(k)).min_by_key(|k| (k.id != "own", rank(k)))
}

/// A command line of the person's own: spaces part the words, quotation marks keep them together.
fn split(command: &str) -> Vec<String> {
    let (mut parts, mut part, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in command.trim().chars() {
        match c {
            '"' => { quoted = !quoted; any = true; }
            ' ' if !quoted => { if any || !part.is_empty() { parts.push(std::mem::take(&mut part)); } any = false; }
            c => part.push(c),
        }
    }
    if any || !part.is_empty() { parts.push(part); }
    parts
}
fn of_their_own(command: &str, there: &Lying) -> Option<Kin> {
    let mut parts = split(command);
    if parts.is_empty() { return None; }
    let first = parts.remove(0);
    let path = Path::new(&first);
    let program = if path.is_absolute() { path.is_file().then(|| path.to_path_buf()) } else { there.find(&first) };
    let name = path.file_stem().map_or(first.clone(), |s| s.to_string_lossy().into_owned());
    // Only the name of one we know: then it is started as we would.
    if parts.is_empty() && let Some((_, a)) = ALL.iter().flat_map(|k| k.commands).find(|(n, _)| n.eq_ignore_ascii_case(&name)) { parts = a.iter().map(|a| a.to_string()).collect(); }
    Some(Kin { id: "own".into(), name: one_line(&name, 60), program, args: parts, ..Kin::default() })
}

/// All programs in some folders, by the name they are started with. Each folder is read once: that is quicker than asking for every name.
struct Lying { by_name: HashMap<String, PathBuf> }
impl Lying {
    fn look(folders: &[PathBuf]) -> Lying {
        let mut by_name = HashMap::new();
        for f in folders {
            let Ok(all) = std::fs::read_dir(f) else { continue };
            let mut here: Vec<(u8, String, PathBuf)> = all.flatten().filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                let (stem, end) = name.rsplit_once('.')?;
                let rank = match end { "exe" => 0, "cmd" => 1, "bat" => 2, _ => return None };
                Some((rank, stem.to_string(), e.path()))
            }).collect();
            here.sort();
            for (_, stem, path) in here { by_name.entry(stem).or_insert(path); }
        }
        Lying { by_name }
    }
    fn find(&self, name: &str) -> Option<PathBuf> {
        let name = name.to_lowercase();
        let stem = [".exe", ".cmd", ".bat"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(&name);
        self.by_name.get(stem).cloned()
    }
}

/// Where programs lie: what Windows itself goes through, as it was when we were started and as it is now, and where the installers of these
/// put them, since a program does not always hear of a new place.
fn folders() -> Vec<PathBuf> {
    let (home, roaming) = (person(), std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default());
    let mut all: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for (root, key) in [(HKEY_CURRENT_USER, "Environment"), (HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")] { if let Some(p) = registry(root, key, "Path") { all.extend(std::env::split_paths(&p)); } }
    for f in [".gemini/bin", ".local/bin", ".bun/bin", ".opencode/bin", ".cargo/bin", ".volta/bin", "scoop/shims"] { all.push(home.join(f.replace('/', "\\"))); }
    for f in ["pnpm", "cursor-agent", "agy/bin", "Microsoft/WinGet/Links", "Microsoft/WindowsApps", "Programs/Goose"] { all.push(local().join(f.replace('/', "\\"))); }
    all.push(roaming.join("npm"));
    if let Some(p) = std::env::var_os("ProgramFiles") { all.push(PathBuf::from(p).join("nodejs")); }
    let windows = std::env::var_os("SystemRoot").map(|w| PathBuf::from(w).to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    all.retain(|f| {
        let t = f.to_string_lossy().trim_matches('"').replace('/', "\\").trim_end_matches('\\').to_lowercase();
        // "." would be whichever folder we happen to be in. Windows' own has thousands of files and none of these. A computer that is not there
        // is waited for. And an editor puts something with the name of Copilot there that only offers to install it.
        let last = t.rsplit('\\').next().unwrap_or("");
        t.as_bytes().get(1) == Some(&b':') && !(!windows.is_empty() && (t == windows || t.starts_with(&format!("{windows}\\")))) && last != "copilot-shim" && last != "copilotcli" && !is_far(&t) && seen.insert(t)
    });
    all
}
// SAFETY: the text ends with a zero. 4 is DRIVE_REMOTE.
fn is_far(path: &str) -> bool { let root = wide(&path.chars().take(2).chain(['\\']).collect::<String>()); unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == 4 } }

fn registry(root: HKEY, key: &str, value: &str) -> Option<std::ffi::OsString> {
    let (key, value) = (wide(key), wide(value));
    // As long as Windows lets it be.
    let mut b = vec![0u16; 32_768];
    let mut size = size_of_val(&b[..]) as u32;
    // SAFETY: the texts end with a zero, and the room is told with its size, in bytes.
    unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) }.is_ok().then(|| std::os::windows::ffi::OsStringExt::from_wide(b.iter().copied().take_while(|&c| c != 0).collect::<Vec<_>>().as_slice()))
}

/// Claude Code comes with its extension for editors made like VS Code, and is nowhere else for those who only have that.
fn claude_of_an_editor() -> Option<(PathBuf, Vec<u32>)> {
    let editors = std::fs::read_dir(person()).ok()?.flatten().filter(|e| e.file_name().as_encoded_bytes().starts_with(b"."));
    editors.filter_map(|e| std::fs::read_dir(e.path().join("extensions")).ok()).flat_map(|d| d.flatten()).filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let version = numbers(name.strip_prefix("anthropic.claude-code-")?.split('-').next()?)?;
        let program = e.path().join("resources").join("native-binary").join("claude.exe");
        program.is_file().then_some((program, version))
    }).max_by(|a, b| a.1.cmp(&b.1))
}
fn numbers(version: &str) -> Option<Vec<u32>> { version.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>().filter(|v| v.len() >= 2) }
fn in_words(v: &[u32]) -> String { v.iter().map(u32::to_string).collect::<Vec<_>>().join(".") }

/// The one the person has put in themselves, unless it is older than what the editor brought.
fn newer(own: Option<PathBuf>, editors: Option<(PathBuf, Vec<u32>)>) -> (Option<PathBuf>, Option<String>) {
    let of_own = own.as_deref().and_then(file_version);
    match (own, editors) {
        (Some(o), Some((e, v))) => if of_own.as_ref().is_some_and(|w| *w < v) { (Some(e), Some(in_words(&v))) } else { (Some(o), of_own.map(|w| in_words(&w))) },
        (Some(o), None) => (Some(o), of_own.map(|w| in_words(&w))),
        (None, Some((e, v))) => (Some(e), Some(in_words(&v))),
        (None, None) => (None, None),
    }
}
/// What the program says of itself.
fn file_version(p: &Path) -> Option<Vec<u32>> {
    let name = wide(&real(p, &[]).ok()?.0.to_string_lossy());
    // SAFETY: the room is as large as Windows asked for, and as u64 it lies as the numbers in it want to. `its` points into it, and is looked at only when there is as much as is read.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(name.as_ptr()), None);
        if size == 0 || size > 1 << 20 { return None; }
        let mut b = vec![0u64; size.div_ceil(8) as usize];
        GetFileVersionInfoW(PCWSTR(name.as_ptr()), None, size, b.as_mut_ptr().cast()).ok()?;
        let (mut its, mut n, root) = (std::ptr::null_mut(), 0, wide("\\"));
        if !VerQueryValueW(b.as_ptr().cast(), PCWSTR(root.as_ptr()), &mut its, &mut n).as_bool() || (n as usize) < size_of::<VS_FIXEDFILEINFO>() || its.is_null() { return None; }
        let i = *(its as *const VS_FIXEDFILEINFO);
        Some(vec![i.dwFileVersionMS >> 16, i.dwFileVersionMS & 0xFFFF, i.dwFileVersionLS >> 16]).filter(|v| v.iter().any(|&n| n > 0))
    }
}
/// What a small file beside the program says, where its maker puts one there.
fn version_beside(p: &Path) -> Option<String> { wf_base::files::read_json(&p.with_file_name("codex-package.json")).ok()??.get("version").str().map(|v| one_line(v, 40)) }

fn exists(p: PathBuf) -> bool { std::fs::metadata(p).is_ok_and(|m| m.len() > 2) }
fn has_env(names: &[&str]) -> bool { names.iter().any(|n| std::env::var_os(n).is_some_and(|v| !v.is_empty())) }
fn signed_in(id: &str) -> Option<bool> {
    match id {
        "claude" => {
            let config = crate::claude::config_folder();
            if exists(config.join(".credentials.json")) || has_env(&["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"]) { return Some(true); }
            let set = wf_base::files::read_json(&config.join("settings.json")).ok().flatten().unwrap_or_default();
            // Who signs in by a key or a company's own way has said so here. Whether it still holds, only Claude knows.
            if set.has("apiKeyHelper") || set.get("env").entries().iter().any(|(k, _)| k.starts_with("ANTHROPIC_") || k.starts_with("CLAUDE_CODE_USE_")) { None } else { Some(false) }
        }
        crate::CHATGPT => Some(crate::chatgpt::is_signed_in()),
        "codex" => {
            let config = codex_folder();
            if exists(config.join("auth.json")) { return Some(true); }
            // It can keep it with Windows instead.
            if wf_base::files::read_text(&config.join("config.toml")).is_ok_and(|t| t.contains("cli_auth_credentials_store") || t.contains("model_provider")) { None } else { Some(false) }
        }
        _ => None,
    }
}
fn codex_folder() -> PathBuf { std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()).map_or_else(|| person().join(".codex"), PathBuf::from) }

/// Whether the person has made Windfall one of its own tools.
fn has_us(id: &str) -> bool {
    let home = person();
    let named = |p: PathBuf| {
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > 32 << 20) { return false; }
        let Ok(t) = wf_base::files::read_text(&p) else { return false };
        // Some are large, with a whole history in them. Most need no reading.
        t.contains("\"windfall") && Json::parse_loose(&t).is_ok_and(|j| ["mcpServers", "mcp"].iter().any(|k| j.get(k).entries().iter().any(|(n, _)| is_our_name(n))))
    };
    match id {
        "claude" => { let c = crate::claude::config_folder(); named(home.join(".claude.json")) || named(c.join(".claude.json")) || named(c.join("settings.json")) }
        "codex" => servers_of_codex().iter().any(|n| is_our_name(n)),
        "antigravity" => home.join(".gemini/config/plugins/windfall").is_dir() || named(home.join(".gemini/config/mcp_config.json")),
        "gemini" => named(home.join(".gemini/settings.json")),
        "cursor" => named(home.join(".cursor/mcp.json")),
        "copilot" => named(home.join(".copilot/mcp-config.json")),
        "opencode" => named(home.join(".config/opencode/opencode.json")),
        "qwen" => named(home.join(".qwen/settings.json")),
        _ => false,
    }
}
/// The names of the servers the person has given Codex.
pub(crate) fn servers_of_codex() -> Vec<String> {
    let mut all: Vec<String> = wf_base::files::read_text(&codex_folder().join("config.toml")).map(|t| names_of_servers(&t)).unwrap_or_default();
    all.dedup();
    all
}
fn names_of_servers(toml: &str) -> Vec<String> {
    toml.lines().filter_map(|l| l.trim().strip_prefix("[mcp_servers.")).map(|n| match n.strip_prefix(['"', '\'']) { Some(q) => q.split(['"', '\'']).next(), None => n.split([']', '.']).next() }.unwrap_or("").trim().to_string()).filter(|n| !n.is_empty()).collect()
}
pub(crate) fn is_our_name(n: &str) -> bool { let n = n.to_lowercase(); n == "windfall" || n.starts_with("windfall-") }

/// What has to be started for a program. What Node's own installer puts there is a script that starts another program, and between it and us
/// would stand Windows' old command line, which reads words in its own way. So what the script starts is started.
pub(crate) fn real(program: &Path, args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let is_script = program.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if !is_script { return Ok((program.to_path_buf(), args.to_vec())); }
    let folder = program.parent().unwrap_or(Path::new(""));
    if let Some(does) = std::fs::metadata(program).ok().filter(|m| m.len() < 64 << 10).and_then(|_| wf_base::files::read_text(program).ok()).and_then(|t| what_a_script_starts(&t)) {
        let does = folder.join(does);
        if does.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && does.is_file() { return Ok((does, args.to_vec())); }
        if does.is_file() {
            let node = [folder.join("node.exe")].into_iter().find(|n| n.is_file()).or_else(|| Lying::look(&folders()).find("node").filter(|n| n.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))).ok_or("It needs Node, and that is not on this computer.")?;
            return Ok((node, std::iter::once(does.to_string_lossy().into_owned()).chain(args.iter().cloned()).collect()));
        }
    }
    // Any other script. Nothing may be in the words that the command line reads as something else.
    if args.iter().any(|a| a.contains(['"', '%', '!', '^', '&', '|', '<', '>', '(', ')', '\n', '\r'])) { return Err("It is a script, and what it is to be started with has signs in it that Windows would misread.".into()); }
    Ok((program.to_path_buf(), args.to_vec()))
}
/// The last thing in it that is named from its own folder and is a program or a script of Node's.
fn what_a_script_starts(text: &str) -> Option<PathBuf> {
    text.split('"').filter_map(|p| ["%dp0%\\", "%~dp0\\", "%~dp0"].iter().find_map(|s| p.strip_prefix(s))).rfind(|p| {
        let p = p.to_lowercase();
        [".js", ".cjs", ".mjs", ".exe"].iter().any(|e| p.ends_with(e)) && !p.ends_with("node.exe") && !p.contains('%')
    }).map(PathBuf::from)
}

/// Winget's own numbers for "it is there already" and "there is nothing newer".
const THERE_ALREADY: [u32; 3] = [0x8A15_002B, 0x8A15_0061, 0x8A15_010D];
/// And for what did not come over the net, or not whole.
const NOT_COME: [u32; 3] = [0x8A15_0008, 0x8A15_0086, 0x8A15_0107];

/// Whether it was the net that failed, where the same can be tried again, or winget would not. Windows' own numbers for the net begin at 12000, and may come through as they are.
fn why_not(code: u32, is_cut_off: bool) -> Why { if is_cut_off || NOT_COME.contains(&code) || (0x8007_2EE0..0x8007_2F90).contains(&code) { Why::Offline } else { Why::NotThere } }

pub fn get(id: &str, each: &mut dyn FnMut(f32), stop: &Stop) -> Result<(), (Why, String)> {
    let not = |t: String| (Why::NotThere, t);
    let k = ALL.iter().find(|k| k.id == id).ok_or_else(|| not("Windfall does not know that assistant.".into()))?;
    let package = k.winget.ok_or_else(|| not(format!("{} has to be fetched from its maker's own page.", k.name)))?;
    let winget = Lying::look(&[local().join("Microsoft/WindowsApps")]).find("winget").or_else(|| Lying::look(&folders()).find("winget")).ok_or_else(|| not("Windows' own installer (winget) is not on this computer. It comes with \"App Installer\" from the Microsoft Store.".into()))?;
    let args = ["install", "--id", package, "--exact", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"].map(String::from);
    let mut child = Child::start(&How { program: &winget, args: &args, folder: &std::env::temp_dir(), env: &[], without: &is_of_an_editor, shown: None }).map_err(|e| not(format!("Windows' own installer did not start: {}", e.message())))?;
    drop(child.input.take());
    let (tell, heard) = std::sync::mpsc::channel::<String>();
    for from in [child.output.take(), child.errors.take()].into_iter().flatten() {
        let tell = tell.clone();
        let _ = std::thread::Builder::new().name("get".into()).stack_size(256 << 10).spawn(move || {
            use std::io::Read;
            let (mut from, mut b) = (from, vec![0u8; 4096]);
            while let Ok(n) = from.read(&mut b) { if n == 0 || tell.send(String::from_utf8_lossy(b.get(..n).unwrap_or_default()).into_owned()).is_err() { break; } }
        });
    }
    drop(tell);
    let (from, mut done, mut last) = (Instant::now(), 0f32, String::new());
    each(0.0);
    let code = loop {
        if stop.is_set() { child.end(); return Err(not("It was stopped.".into())); }
        if let Some(c) = child.code(Duration::ZERO) { break c; }
        while let Ok(t) = heard.try_recv() {
            // It says how far it is only when it fetches. The rest, and all of it where nothing is said, goes by the time.
            if let Some(p) = percent(&t) { done = done.max(p * 0.8); }
            if let Some(l) = t.lines().map(str::trim).rfind(|l| l.chars().filter(|c| c.is_alphabetic()).count() > 8) { last = one_line(l, 200); }
        }
        let by_time = 0.9 * (1.0 - (-from.elapsed().as_secs_f32() / 60.0).exp());
        if by_time.max(done) > done + 0.005 { done = by_time.max(done); each(done); }
        if from.elapsed() > Duration::from_secs(1800) { child.end(); return Err(not("It took longer than half an hour and was given up.".into())); }
        if !stop.rest(Duration::from_millis(100)) { continue; }
    };
    child.end();
    if code != 0 && !THERE_ALREADY.contains(&code) { return Err((why_not(code, wf_base::net::is_cut_off()), format!("{} could not be fetched (0x{code:08X}). {last}", k.name))); }
    if !known(None).iter().any(|k| k.id == id && k.program.is_some()) { return Err(not(format!("Windows says that {} is there, and it is not to be found.", k.name))); }
    each(1.0);
    Ok(())
}
/// "47 %" or "12.5 MB / 50 MB", the last of them.
fn percent(t: &str) -> Option<f32> {
    let number = |t: &str| t.trim().trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace()).rsplit(|c: char| c != '.' && !c.is_ascii_digit()).next()?.parse::<f32>().ok();
    if let Some(i) = t.rfind('%') { return number(t.get(..i)?).map(|n| (n / 100.0).clamp(0.0, 1.0)); }
    let (a, b) = t.lines().rfind(|l| l.contains(" / "))?.rsplit_once(" / ")?;
    let of = |t: &str| { let u = t.trim(); let size = if u.ends_with("GB") { 1e3 } else if u.ends_with("KB") { 1e-3 } else { 1.0 }; number(u).map(|n| n * size) };
    Some((of(a)? / of(b).filter(|b| *b > 0.0)?).clamp(0.0, 1.0))
}

pub fn sign_out(k: &Kin, stop: &Stop) -> Result<(), String> { if k.id == crate::CHATGPT { crate::chatgpt::Plan::of_the_person().sign_out(stop) } else { Err(format!("Sign out of {} in its own way.", k.name)) } }
pub fn sign_in(k: &Kin, stop: &Stop) -> Result<(), String> {
    if k.id == crate::CHATGPT { return crate::chatgpt::Plan::of_the_person().sign_in(stop); }
    let program = k.program.as_deref().ok_or_else(|| format!("{} is not on this computer.", k.name))?;
    let how = ALL.iter().find(|a| a.id == k.id).ok_or_else(|| format!("Sign in to {} in its own way.", k.name))?;
    let (program, args) = real(program, &how.sign_in.iter().map(|a| a.to_string()).collect::<Vec<_>>())?;
    let was = when_signed_in(&k.id);
    // In a window of its own, since what it says there is between it and the person. These two open the browser by themselves, and everything is done there.
    let size = if matches!(k.id.as_str(), "claude" | "codex") { Size::Small } else { Size::Full };
    let without = |n: &str| is_of_an_editor(n) || n == "CLAUDECODE" || n.starts_with("CLAUDE_CODE_");
    let child = Child::start(&How { program: &program, args: &args, folder: &person(), env: &[], without: &without, shown: Some(size) }).map_err(|e| format!("{} did not start: {}", k.name, e.message()))?;
    let result = loop {
        if stop.is_set() { break Err("It was stopped.".into()); }
        let now = when_signed_in(&k.id);
        if let Some(code) = child.code(Duration::ZERO) {
            break if signed_in(&k.id) == Some(false) || code != 0 && now == was { Err(format!("{} was closed before anybody was signed in.", k.name)) } else { Ok(()) };
        }
        // It has just written it down. Some stay open after that.
        if now.is_some() && now != was { stop.rest(Duration::from_secs(2)); break Ok(()); }
        stop.rest(Duration::from_millis(300));
    };
    // The page it opened stays with the person.
    child.end();
    result
}
fn when_signed_in(id: &str) -> Option<std::time::SystemTime> {
    let file = match id { "claude" => crate::claude::config_folder().join(".credentials.json"), "codex" => codex_folder().join("auth.json"), _ => return None };
    std::fs::metadata(file).ok().filter(|m| m.len() > 2)?.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_of_their_own() {
        assert_eq!(split(r#"  "C:\Program Files\a b.exe"  --acp "" x"y z" "#), [r"C:\Program Files\a b.exe", "--acp", "", "xy z"]);
        let me = std::env::current_exe().unwrap();
        let k = known(Some(&format!("\"{}\" --acp", me.display())));
        assert_eq!((k[0].id.as_str(), k[0].program.as_deref(), &k[0].args[..]), ("own", Some(me.as_path()), &["--acp".to_string()][..]));
        assert_eq!(best(&k).map(|k| k.id.as_str()), Some("own"));
        assert_eq!(known(Some("there-is-no-such-program-here --x"))[0].program, None);
        assert_eq!((&known(Some("opencode"))[0].args[..], &known(Some("opencode acp --pure"))[0].args[..]), (&["acp".to_string()][..], &["acp".to_string(), "--pure".into()][..]));
    }
    #[test]
    fn servers_in_a_settings_file() { assert_eq!(names_of_servers("model = 1\n[mcp_servers.windfall]\ncommand = 'x'\n  [mcp_servers.windfall.env]\n[mcp_servers.\"a.b c\"]\n#[mcp_servers.no]\n[mcp_servers]"), ["windfall", "windfall", "a.b c"]); }
    #[test]
    fn what_scripts_start() {
        let npm = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n)\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@maker\\it\\bin\\it.js\" %*\r\n";
        assert_eq!(what_a_script_starts(npm), Some(r"node_modules\@maker\it\bin\it.js".into()));
        assert_eq!(what_a_script_starts("@\"%~dp0\\..\\it\\it.exe\" %*"), Some(r"..\it\it.exe".into()));
        assert_eq!(what_a_script_starts("@echo hello"), None);
    }
    #[test]
    fn a_script_is_seen_through() {
        let d = std::env::temp_dir().join(format!("wf-kinds-{}", std::process::id()));
        std::fs::create_dir_all(d.join("lib")).unwrap();
        std::fs::write(d.join("lib/it.exe"), "x").unwrap();
        std::fs::write(d.join("it.cmd"), "@\"%~dp0\\lib\\it.exe\" %*").unwrap();
        std::fs::write(d.join("other.cmd"), "@echo hello").unwrap();
        let there = Lying::look(std::slice::from_ref(&d));
        assert_eq!((there.find("IT"), there.find("it.cmd"), there.find("lib")), (Some(d.join("it.cmd")), Some(d.join("it.cmd")), None));
        assert_eq!(real(&d.join("it.cmd"), &["acp".into()]).unwrap(), (d.join("lib\\it.exe"), vec!["acp".to_string()]));
        assert!(real(&d.join("other.cmd"), &["a&b".into()]).is_err() && real(&d.join("other.cmd"), &["acp".into()]).is_ok());
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn how_far_it_is() {
        assert_eq!((percent("  ████▒▒  47%"), percent("  12.5 MB / 50.0 MB\r"), percent("512 KB / 1.00 MB"), percent("Starting")), (Some(0.47), Some(0.25), Some(0.512), None));
        assert!(numbers("2.1.358") > numbers("2.1.99") && numbers("x").is_none());
    }
    #[test]
    fn a_net_that_is_away_is_told_from_a_winget_that_will_not() {
        // Nothing came; nothing in it; "requires internet connectivity"; a name that nobody knows, as Windows says it.
        for code in [0x8A15_0008, 0x8A15_0086, 0x8A15_0107, 0x8007_2EE7] { assert_eq!(why_not(code, false), Why::Offline, "{code:08X}"); }
        // Closed by whoever runs the computer; the installer said no; the list of packages is broken, which is the net only when there is none.
        for code in [0x8A15_003A, 0x8A15_010F, 1, 0x8A15_000F] { assert_eq!((why_not(code, false), why_not(code, true)), (Why::NotThere, Why::Offline), "{code:08X}"); }
    }
    #[test]
    fn nobody_is_asked_and_it_is_quick() {
        known(None);
        let from = Instant::now();
        let all = known(None);
        println!("{:?} for {} of {}", from.elapsed(), all.iter().filter(|k| k.program.is_some()).count(), all.len());
        assert_eq!(all.len(), ALL.len());
        assert!(all.iter().is_sorted_by_key(|k| !can_be_used(k)));
        assert_eq!(best(&[]).map(|k| &k.id), None);
    }
}
