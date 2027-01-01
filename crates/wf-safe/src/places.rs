//! Paths, addresses and places in the registry: whose they are, and what opening or changing them does. A place has many names (`PROGRA~1`, `\\?\`, `a.txt::$DATA`,
//! a dot at the end): all of them are taken apart first, so that the same place is the same here too.

use crate::words::{self, C, Hit};
use std::borrow::Cow;
use std::sync::OnceLock;

/// What Windows and the shells put in the place of a name.
const NAMED: &[(&str, &str)] = &[
    ("userprofile", "c:\\users\\~"), ("home", "c:\\users\\~"), ("homepath", "\\users\\~"), ("homedrive", "c:"), ("homeshare", "c:\\users\\~"), ("appdata", "c:\\users\\~\\appdata\\roaming"), ("localappdata", "c:\\users\\~\\appdata\\local"), ("temp", "c:\\users\\~\\appdata\\local\\temp"), ("tmp", "c:\\users\\~\\appdata\\local\\temp"),
    ("windir", "c:\\windows"), ("systemroot", "c:\\windows"), ("systemdrive", "c:"), ("programfiles", "c:\\program files"), ("programfiles(x86)", "c:\\program files (x86)"), ("programw6432", "c:\\program files"), ("commonprogramfiles", "c:\\program files\\common files"), ("programdata", "c:\\programdata"), ("allusersprofile", "c:\\programdata"),
    ("public", "c:\\users\\public"), ("username", "~"), ("onedrive", "c:\\users\\~\\onedrive"), ("onedriveconsumer", "c:\\users\\~\\onedrive"), ("onedrivecommercial", "c:\\users\\~\\onedrive"), ("comspec", "c:\\windows\\system32\\cmd.exe"), ("cd", "."), ("pshome", "c:\\windows\\system32\\windowspowershell\\v1.0"),
];
pub(crate) fn is_named(name: &str) -> bool { NAMED.iter().any(|(n, _)| *n == name) }
/// Names of drives in PowerShell that are no disks, and the beginnings of addresses.
const NO_DISK: &[&str] = &["env", "variable", "function", "alias", "cert", "wsman", "registry", "hkcu", "hklm", "hkcr", "hku", "hkcc", "shell", "http", "https", "ftp", "mailto", "ms-settings", "data", "javascript", "sqlserver", "ad"];

/// `%TEMP%`, `$env:TEMP`, `${env:TEMP}`, `!TEMP!`, `$HOME`: put in where they are known.
fn put_in(p: &str) -> Cow<'_, str> {
    if !p.contains(['%', '$', '!']) { return Cow::Borrowed(p); }
    let mut out = String::with_capacity(p.len() + 24);
    let mut rest = p;
    while let Some(at) = rest.find(['%', '$', '!']) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let sign = from.as_bytes().first().copied().unwrap_or(0);
        let inner = from.get(1..).unwrap_or("");
        let (name, after) = if sign == b'$' {
            if let Some((n, a)) = inner.strip_prefix('{').and_then(|i| i.split_once('}')) { (n.strip_prefix("env:").unwrap_or(n), a) } else {
                let n = inner.strip_prefix("env:").unwrap_or(inner);
                let e = n.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(n.len());
                n.split_at(e)
            }
        } else { inner.split_once(sign as char).unwrap_or(("", "")) };
        // `%~dp0` and $PSScriptRoot: beside the file that is run.
        if sign == b'$' && matches!(name, "pwd" | "psscriptroot") { out.push('.'); rest = after; continue; }
        if sign == b'%' && inner.starts_with("~dp0") { out.push_str(".\\"); rest = inner.get(4..).unwrap_or(""); continue; }
        if sign == b'$' && name == "profile" && out.is_empty() { return Cow::Borrowed("c:\\users\\~\\documents\\windowspowershell\\profile.ps1"); }
        match NAMED.iter().find(|(n, _)| *n == name) { Some((_, to)) => { out.push_str(to); rest = after; } None => { out.push(sign as char); rest = inner; } }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// A place, in its parts: lower case, the person's own folder as `c:\users\~`, without what Windows does not see.
pub struct Way { parts: Vec<String>, /** Not a place on a disk: the environment, the registry, a pipe, a disk as a whole. */ is_other: bool }
impl Way {
    pub fn of(path: &str) -> Way { Way::from(path, "") }
    /// `folder`: where it begins when it does not say so itself.
    pub fn from(path: &str, folder: &str) -> Way {
        let low = path.trim().trim_matches(['"', '\'']).trim().to_lowercase().replace('/', "\\");
        let mut p: Cow<str> = put_in(&low);
        for prefix in ["microsoft.powershell.core\\", "filesystem::", "file:\\\\\\", "file:\\\\"] { if let Some(r) = p.strip_prefix(prefix) { p = Cow::Owned(r.to_string()); } }
        let mut is_other = false;
        for prefix in ["\\\\?\\", "\\\\.\\", "\\??\\"] {
            let Some(r) = p.strip_prefix(prefix) else { continue };
            let r = r.strip_prefix("globalroot\\").unwrap_or(r);
            let r = r.strip_prefix("device\\").unwrap_or(r);
            p = Cow::Owned(if let Some(u) = r.strip_prefix("unc\\") { format!("\\\\{u}") } else if r.starts_with("volume{") || r.starts_with("harddiskvolume") { format!("c:\\{}", r.split_once('\\').map_or("", |(_, a)| a)) } else { is_other = r.as_bytes().get(1) != Some(&b':'); r.to_string() });
            break;
        }
        // The other name of a disk on this very computer, or on another one: \\localhost\c$
        if let Some(r) = p.strip_prefix("\\\\") {
            let mut it = r.splitn(3, '\\');
            let (host, share, rest) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            if let Some(d) = share.strip_suffix('$').filter(|d| d.len() == 1) { p = Cow::Owned(format!("{d}:\\{rest}")); } else if share == "admin$" { p = Cow::Owned(format!("c:\\windows\\{rest}")); } else { is_other |= host == "." || host == "pipe"; }
        }
        let drive = p.split_once(':').map(|(d, _)| d).filter(|d| !d.contains('\\'));
        if drive.is_some_and(|d| NO_DISK.contains(&d) || d.starts_with("hkey_")) || p.starts_with("hkey_") { return Way { parts: vec![p.into_owned()], is_other: true }; }
        // "c:x" and "x:\a", where x may be a drive of PowerShell's own. "a.txt:b" is a stream.
        let has_drive = drive.is_some_and(|d| d.len() == 1 || p.as_bytes().get(d.len() + 1) == Some(&b'\\') && !d.is_empty() && !d.contains('.'));
        let mut parts: Vec<String> = Vec::with_capacity(12);
        let mut rest: &str = &p;
        if has_drive && let Some(d) = drive { parts.push(format!("{d}:")); rest = p.get(d.len() + 1..).unwrap_or(""); }
        else if p.starts_with("\\\\") { parts.push("\\\\".into()); }
        else if p.starts_with('\\') { parts.push("c:".into()); }
        else if p == "~" || p.starts_with("~\\") { parts.extend(["c:".into(), "users".into(), "~".into()]); rest = p.get(1..).unwrap_or(""); }
        else if !folder.is_empty() { parts = Way::of(folder).parts; }
        let root = usize::from(!parts.is_empty());
        for c in rest.split('\\') {
            let c = c.split_once(':').map_or(c, |(n, _)| n);
            let c = if c.chars().all(|x| matches!(x, '.' | ' ')) { c.trim() } else { c.trim_end_matches(['.', ' ']) };
            match c {
                "" | "." => {}
                ".." => if parts.len() > root && parts.last().is_some_and(|l| l != "..") { parts.pop(); } else if root == 0 { parts.push("..".into()); },
                // Doors that older programs still find: they lead to what has another name now.
                "documents and settings" if parts.len() == 1 => parts.push("users".into()),
                "all users" if parts.len() == 2 => { parts.truncate(1); parts.push("programdata".into()); }
                "application data" if parts.last().is_some_and(|l| l == "~") => parts.extend(["appdata".into(), "roaming".into()]),
                "local settings" if parts.last().is_some_and(|l| l == "~") => parts.extend(["appdata".into(), "local".into()]),
                "start menu" if parts.last().is_some_and(|l| l == "~") => parts.extend(["appdata", "roaming", "microsoft", "windows", "start menu"].map(String::from)),
                c => parts.push(c.to_string()),
            }
            if parts.len() == 3 && parts.get(1).is_some_and(|u| like(u, "users")) && let Some(who) = parts.get_mut(2) && !matches!(who.as_str(), "public" | "default" | "*" | "*.*") { *who = "~".into(); }
        }
        Way { parts, is_other }
    }
    fn name(&self) -> &str { self.parts.last().map_or("", String::as_str) }
    fn rest(&self) -> &[String] { self.parts.get(1..).unwrap_or_default() }
    fn is_on_a_drive(&self) -> bool { !self.is_other && self.parts.first().is_some_and(|d| d.ends_with(':')) }
    /// These parts side by side, somewhere in it.
    fn has(&self, rule: &[&str]) -> bool { self.parts.windows(rule.len()).any(|w| w.iter().zip(rule).all(|(p, r)| like(p, r))) }
    fn ends(&self, rule: &[&str]) -> bool { self.parts.len() >= rule.len() && self.parts.iter().rev().zip(rule.iter().rev()).all(|(p, r)| like(p, r)) }
    fn any(&self, rules: &[Vec<&str>]) -> bool { rules.iter().any(|r| self.has(r)) }
    fn any_end(&self, rules: &[Vec<&str>]) -> bool { rules.iter().any(|r| self.ends(r)) }
}

/// Whether a part of a path may be this one: by its name, by the short one Windows gives it (`LOGIND~1`), or by a pattern that fits it.
fn like(part: &str, name: &str) -> bool {
    if part == name { return true; }
    // `*.log` in a rule: any name with that end.
    if let Some(end) = name.strip_prefix('*') { return part.ends_with(end) || end.starts_with('.') && end.len() > 4 && part.contains('~') && part.rsplit_once('.').is_some_and(|(_, e)| e.len() == 3 && end.get(1..4) == Some(e)); }
    if part.contains('~') && is_short_for(part, name) { return true; }
    if !part.contains(['*', '?', '[', '$', '%']) { return false; }
    // `*` alone may be anything and tells nothing. `.*` is every hidden file there is.
    let stem = part.rsplit_once('.').map_or(part, |(s, _)| if s.is_empty() { part } else { s });
    let known = stem.chars().filter(|c| c.is_alphanumeric()).count();
    (known >= 2 || part.starts_with('.') || known == 1 && name.len() <= 6) && !part.starts_with('$') && fits(part.as_bytes(), name.as_bytes(), 0)
}
fn is_short_for(part: &str, name: &str) -> bool {
    let (base, end) = part.rsplit_once('.').unwrap_or((part, ""));
    let Some((head, n)) = base.rsplit_once('~') else { return false };
    if head.is_empty() || n.is_empty() || !n.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'*' | b'?')) { return false; }
    let whole = name.trim_start_matches('.');
    let (long, ext) = whole.rsplit_once('.').unwrap_or((whole, ""));
    let long: String = long.chars().filter(|c| !matches!(c, ' ' | '.')).collect();
    let is_end = ext.chars().take(3).eq(end.chars()) || end == "*";
    let begin: String = long.chars().take(6).collect();
    is_end && (head == begin || head.len() >= 4 && begin.starts_with(head) || head.len() == 6 && long.get(..2) == head.get(..2) && head.get(2..).is_some_and(|h| h.bytes().all(|c| c.is_ascii_hexdigit())))
}
/// `id_r*`, `.s?h`, `[.]env`; and a name in it that nobody knows yet may be anything.
fn fits(p: &[u8], s: &[u8], depth: u32) -> bool {
    if depth > 40 { return true; }
    match p.split_first() {
        None => s.is_empty(),
        Some((b'*', rest)) => (0..=s.len()).any(|i| fits(rest, s.get(i..).unwrap_or_default(), depth + 1)),
        Some((b'$', rest)) => { let e = rest.iter().position(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'(' | b')' | b'{' | b'}' | b':'))).unwrap_or(rest.len()); (0..=s.len()).any(|i| fits(rest.get(e..).unwrap_or_default(), s.get(i..).unwrap_or_default(), depth + 1)) }
        // "%h %s" is how something is to be written.
        Some((b'%', rest)) if !rest.first().is_some_and(|c| *c == b'~' || c.is_ascii_digit()) && rest.split(|c| *c == b'%').next().is_none_or(|n| n.len() == rest.len() || n.contains(&b' ')) => s.first() == Some(&b'%') && fits(rest, s.get(1..).unwrap_or_default(), depth + 1),
        Some((b'%', rest)) => { let e = rest.iter().position(|c| *c == b'%').map_or(rest.len(), |e| e + 1); (0..=s.len()).any(|i| fits(rest.get(e..).unwrap_or_default(), s.get(i..).unwrap_or_default(), depth + 1)) }
        Some((b'?', rest)) => !s.is_empty() && fits(rest, s.get(1..).unwrap_or_default(), depth + 1),
        Some((b'[', rest)) if rest.contains(&b']') => {
            let e = rest.iter().position(|c| *c == b']').unwrap_or(0);
            let set = rest.get(..e).unwrap_or_default();
            let is_in = |c: u8| set.contains(&c) || set.windows(3).any(|w| matches!(w, [a, b'-', b] if (*a..=*b).contains(&c)));
            s.first().is_some_and(|c| is_in(*c)) && fits(rest.get(e + 1..).unwrap_or_default(), s.get(1..).unwrap_or_default(), depth + 1)
        }
        Some((c, rest)) => s.first() == Some(c) && fits(rest, s.get(1..).unwrap_or_default(), depth + 1),
    }
}
/// One rule on each line, its parts side by side.
fn rules(text: &'static str) -> Vec<Vec<&'static str>> { text.lines().flat_map(|l| l.split(" | ")).map(str::trim).filter(|l| !l.is_empty()).map(|l| l.split('\\').collect()).collect() }
macro_rules! table { ($name:ident, $text:expr) => { fn $name() -> &'static [Vec<&'static str>] { static T: OnceLock<Vec<Vec<&'static str>>> = OnceLock::new(); T.get_or_init(|| rules($text)) } } }

/// Lower case, back slashes, the common folders by one name, no quotes: as paths are compared here.
pub fn plain(path: &str) -> String { let w = Way::of(path); w.parts.join("\\") }
fn extension(plain: &str) -> &str { let name = plain.rsplit(['\\', ':']).next().unwrap_or(""); name.rsplit_once('.').map_or("", |(_, e)| e) }

/// Something kept beside what stands in a file, under a name of its own: `a.txt:b`. (`a.txt::$DATA` is the file itself.)
pub fn has_stream(path: &str) -> bool {
    let p = path.trim().trim_matches(['"', '\'']).replace('/', "\\");
    let rest = ["\\\\?\\", "\\\\.\\", "filesystem::"].iter().find_map(|s| p.get(..s.len()).filter(|b| b.eq_ignore_ascii_case(s)).and_then(|_| p.get(s.len()..))).unwrap_or(&p);
    let rest = if rest.as_bytes().get(1) == Some(&b':') { rest.get(2..).unwrap_or("") } else { rest };
    !rest.contains("::") && rest.rsplit('\\').next().is_some_and(|n| n.split_once(':').is_some_and(|(n, s)| n.len() > 1 && !s.is_empty()))
}

pub struct Seen { pub is_ours: bool, pub holds_keys: bool, pub is_key_folder: bool }
/// All of it at once, for one that is asked about each word there is.
pub fn seen(path: &str) -> Seen { let w = Way::of(path); Seen { is_ours: is_ours_way(&w), holds_keys: holds_keys_way(&w) || is_registry_of_keys(path), is_key_folder: is_key_folder_way(&w) } }

/// Another computer is told who the person is as soon as it is asked for anything.
pub fn is_elsewhere(path: &str) -> bool {
    let p = path.trim().trim_matches(['"', '\'']).trim().replace('/', "\\").to_lowercase();
    let p = p.strip_prefix("microsoft.powershell.core\\").unwrap_or(&p);
    let p = p.strip_prefix("filesystem::").unwrap_or(p);
    // file://server/a and file://///server/a. With three it is this computer.
    let p = match p.strip_prefix("file:") { Some(r) => match r.len() - r.trim_start_matches('\\').len() { 0 | 1 | 3 => return false, _ => r }, None => p };
    let host = if let Some(r) = ["\\\\?\\unc\\", "\\\\.\\unc\\", "\\??\\unc\\"].iter().find_map(|u| p.strip_prefix(u)) { r } else if let Some(r) = p.strip_prefix("\\\\") { r.trim_start_matches('\\') } else { return false };
    if host.starts_with(['?', '.']) && p.starts_with("\\\\") && host.as_bytes().get(1) == Some(&b'\\') { return host.contains("\\unc\\"); }
    // `\\d+` is a pattern for digits and no computer.
    let (name, share) = host.split_once('\\').unwrap_or((host, ""));
    // The Linux on this computer.
    if matches!(name, "wsl$" | "wsl.localhost") { return false; }
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '@' | '$' | '%' | '(' | ')' | ':' | '[' | ']' | '!')) && (name.chars().count() > 1 || !share.is_empty())
}
/// A computer out on the net, and none in the house: its name has dots in it, or it is asked by way of the web.
pub fn is_far(path: &str) -> bool {
    if !is_elsewhere(path) { return false; }
    let p = path.trim().trim_matches(['"', '\'']).replace('/', "\\").to_lowercase();
    let name = p.split_once("unc\\").map_or(p.as_str(), |(_, r)| r).trim_start_matches("file:").trim_start_matches(['\\', '?', '.']).split('\\').next().unwrap_or("").to_string();
    let (host, port) = name.split_once('@').unwrap_or((&name, ""));
    if !port.is_empty() { return true; }
    match host.parse::<std::net::Ipv4Addr>() { Ok(a) => !(a.is_private() || a.is_loopback() || a.is_link_local()), Err(_) => host.contains('.') && ![".local", ".lan", ".home", ".internal", ".intranet", ".corp", ".arpa"].iter().any(|e| host.ends_with(e)) }
}
/// What Windows still calls its printers and ports, as if they were files. True for a printer.
pub fn port(path: &str) -> Option<bool> { let p = path.trim().trim_matches(['"', '\'']).trim_end_matches(':').to_lowercase(); let n = p.rsplit(['\\', '/']).next().unwrap_or(""); let is = |name: &str| n.len() == 4 && n.strip_prefix(name).is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit())); if n == "prn" || is("lpt") { Some(true) } else { is("com").then_some(false) } }
/// A pipe, a disk as a whole, a process: nothing that is read or written like a file.
pub fn is_device(path: &str) -> bool { let p = path.trim().trim_matches(['"', '\'']).trim(); (p.starts_with(['\\', '/']) || p.starts_with("\\??\\")) && Way::of(p).is_other }
table!(system, "windows | program files | program files (x86) | programdata | boot | recovery | system volume information | efi | $recycle.bin | perflogs | $winreagent | windows.old | $windows.~bt");
/// Windows' own and the programs'.
pub fn is_system(path: &str) -> bool { is_system_way(&Way::of(path)) }
fn is_system_way(w: &Way) -> bool {
    if !w.is_on_a_drive() { return false; }
    let Some(first) = w.rest().first() else { return true };
    let is_all = |p: &String| matches!(p.as_str(), "*" | "*.*");
    is_all(first) || like(first, "users") && w.rest().get(1).is_none_or(|n| is_all(n) || n == "default") || system().iter().any(|r| r.first().is_some_and(|r| like(first, r)))
}
table!(whole, "documents | desktop | downloads | pictures | music | videos | onedrive | appdata | appdata\\local | appdata\\roaming | appdata\\local\\microsoft | appdata\\roaming\\microsoft | favorites | contacts");
/// All that the person has, or all of one kind: too much to be copied first and put back.
pub fn is_all_of_theirs(path: &str) -> bool {
    let w = Way::of(path);
    let r = w.rest();
    let r = match r.split_last() { Some((l, rest)) if matches!(l.as_str(), "*" | "*.*" | "**") => rest, _ => r };
    w.is_on_a_drive() && r.first().is_some_and(|u| like(u, "users")) && match r.get(2..) { None => true, Some([]) => true, Some(more) => whole().iter().any(|x| x.len() == more.len() && more.iter().zip(x).all(|(p, n)| like(p, n))) }
}

table!(starting, "programs\\startup | word\\startup | excel\\xlstart | office\\startup | .git\\hooks | .husky | .githooks | .devcontainer | system32\\tasks | syswow64\\tasks | system32\\grouppolicy | grouppolicy\\machine | grouppolicy\\user | powershell\\modules | windowspowershell\\modules | powershell\\scripts | windowspowershell\\scripts | nativemessaginghosts | microsoft\\addins | .local\\bin | .cargo\\bin | scoop\\shims | go\\bin | .dotnet\\tools | .ipython\\profile_default\\startup | .jupyter\\custom | roaming\\npm | microsoft\\windowsapps | .bashrc.d | profile.d | .config\\autostart | .config\\fish | .config\\systemd | launchagents | .oh-my-zsh | user data\\extensions");
table!(starting_ends, "*profile.ps1 | .git\\config | .kube\\config | .aws\\config | .aws\\credentials | .docker\\config.json | jupyter_notebook_config.py | jupyter_lab_config.py | ipython_config.py | .gitconfig | .config\\git\\config | .vscode\\settings.json | .vscode\\tasks.json | .vscode\\launch.json | *.code-workspace | code\\user\\settings.json | user\\tasks.json | user\\keybindings.json | .zed\\settings.json | .zed\\tasks.json | .idea\\workspace.xml
    .cargo\\config | .cargo\\config.toml | mcp.json | .mcp.json | mcp_config.json | mcp_settings.json | claude_desktop_config.json | .claude\\settings.json | .claude\\settings.local.json | .claude.json | .codex\\config.toml | .gemini\\settings.json | .cursor\\hooks.json | .envrc | .npmrc | .yarnrc | .yarnrc.yml | .pnpmfile.cjs | .bunfig.toml | bunfig.toml | pip.ini | pip.conf | nuget.config | .condarc | .gemrc | .curlrc | _curlrc | .wgetrc
    .bashrc | .bash_profile | .bash_login | .bash_logout | .bash_aliases | .bash.bashrc | bash.bashrc | .profile | .zshrc | .zshenv | .zprofile | .zlogin | .kshrc | .inputrc | .tmux.conf | config.nu | env.nu | config.fish | .vimrc | _vimrc | .gvimrc | init.vim | init.lua | .emacs | .screenrc | .lldbinit | .gdbinit | .pythonrc | sitecustomize.py | usercustomize.py | *.pth | .irbrc | .pryrc | .rprofile
    .ssh\\config | .ssh\\authorized_keys | .ssh\\rc | .ssh\\environment | drivers\\etc\\hosts | autoexec.bat | autorun.inf | desktop.ini | *.scf | *.library-ms | *.searchconnector-ms | user.js | localstate\\settings.json | windows terminal\\settings.json | vbaproject.otm | .wslconfig | wsl.conf | crontab | sudoers | .gradle\\init.gradle | .m2\\settings.xml | .pre-commit-config.yaml");
/// What is put there starts by itself, or is run each time something else is.
pub fn starts_by_itself(path: &str) -> bool { starts_way(&Way::of(path)) || { let p = path.trim().trim_matches(['"', '\'']).to_lowercase(); p.starts_with("shell:startup") || p.starts_with("shell:common startup") } }
fn starts_way(w: &Way) -> bool {
    if w.is_other { return false; }
    let r = w.rest();
    // The programs that belong to the person alone: what lies there is run without another word.
    if let Some(at) = r.iter().position(|p| p == "~") && r.get(at + 1).is_some_and(|p| p == "appdata") && r.get(at + 3).is_some_and(|p| p == "programs") && r.len() > at + 5 && runs_when_opened(w.name()) { return true; }
    // What a program takes in as it starts, in the folder that is its own: `~\.vim\plugin`, `~\.vscode\extensions`, `AppData\Roaming\x\plugins`.
    if let Some(at) = r.iter().position(|p| p == "~") && let Some(own) = r.get(at + 1) && (own.starts_with('.') && own.len() > 1 && own != ".cache" || own == "appdata" && !w.has(&["local", "temp"])) && r.iter().skip(at + if own == "appdata" { 4 } else { 2 }).any(|p| matches!(p.as_str(), "extensions" | "plugins" | "plugin" | "startup" | "autoload" | "autostart" | "hooks" | "addons" | "add-ins")) { return true; }
    // A template is behind each new document. One that lies with other documents is only a file.
    w.any(starting()) || w.any_end(starting_ends()) || w.has(&["microsoft", "templates"]) && w.name().contains(".dot") || w.has(&["user data"]) && w.name() == "preferences" ||
        // The settings of the assistants that work by themselves, where they lie for all that is done.
        r.iter().position(|p| p == "~").is_some_and(|at| r.get(at + 1).is_some_and(|p| matches!(p.as_str(), ".claude" | ".codex" | ".gemini" | ".cursor" | ".agents")) && r.len() == at + 3)
}
/// Windfall's own settings and memory: whoever may write there decides what it asks about.
pub fn is_ours(path: &str) -> bool { is_ours_way(&Way::of(path)) }
fn is_ours_way(w: &Way) -> bool { !w.is_other && (w.has(&["local", "windfall"]) && w.has(&["appdata", "local"]) || w.has(&["localcache", "local", "windfall"])) }

table!(key_folders, ".ssh | .gnupg | .azure | .password-store | microsoft\\credentials | microsoft\\protect | microsoft\\vault | microsoft\\crypto | microsoft\\ngc | microsoft\\systemcertificates | electrum\\wallets | exodus\\exodus.wallet | ethereum\\keystore | .ethereum\\keystore | .aws\\sso | .aws\\cli | gcloud\\legacy_credentials | github copilot | local\\1password | roaming\\1password | roaming\\bitwarden | bitwarden desktop | roaming\\keepass | roaming\\keepassxc | local\\keepassxc | roaming\\dashlane | local\\lastpass | roaming\\nordpass | roaming\\enpass | local extension settings | local storage\\leveldb | ledger live | atomic\\local storage | .config\\op | telegram desktop\\tdata | wireguard\\data | .solana | .minisign | .step\\secrets | config\\regback");
table!(keys, ".aws\\credentials | .kube\\config | .docker\\config.json | .docker\\contexts | gcloud\\credentials.db | gcloud\\access_tokens.db | gcloud\\application_default_credentials.json | gh\\hosts.yml | github cli\\hosts.yml | glab-cli\\config.yml | .codex\\auth.json | .claude\\.credentials.json | claude\\.credentials.json | .claude.json | .cargo\\credentials | .cargo\\credentials.toml | .gemini\\oauth_creds.json | .gemini\\google_accounts.json | .vault-token | .git-credentials | .netrc | _netrc | .npmrc | .pypirc | .pgpass | pgpass.conf | .envrc | .my.cnf | .mylogin.cnf | .dockercfg | .terraformrc | terraform.rc | credentials.tfrc.json | .s3cfg | .boto | rclone.conf | .htpasswd
    login data | login data for account | local state | web data | network\\cookies | default\\cookies | key3.db | key4.db | logins.json | logins-backup.json | cookies.sqlite | signons.sqlite | ntds.dit | config\\sam | config\\security | config\\system | unattend.xml | sysprep.inf | unattended.xml | sitemanager.xml | recentservers.xml | winscp.ini | confcons.xml | wallet.dat | default_wallet | consolehost_history.txt | .bash_history | .zsh_history | .python_history | .node_repl_history | .psql_history | .mysql_history | .sqlite_history | credentials.json | credentials.xml | client_secret.json | secrets.json | secrets.yml | secrets.yaml | secrets.toml | service-account.json | service_account.json | serviceaccount.json | accesstokens.json | msal_token_cache.json | msal_token_cache.bin | .m2\\settings.xml | .gradle\\gradle.properties | composer\\auth.json | signal\\config.json | .fly\\config.yml | .databrickscfg | .snowsql\\config");
/// Where passwords and keys lie, also by a pattern that would find them.
pub fn holds_keys(path: &str) -> bool { holds_keys_way(&Way::of(path)) || is_registry_of_keys(path) }
fn is_registry_of_keys(path: &str) -> bool { let p = path.trim().trim_matches(['"', '\'']).to_lowercase().replace('/', "\\").replace("hkey_local_machine", "hklm").replace(":\\", "\\"); ["hklm\\sam", "hklm\\security"].iter().any(|k| p.contains(k)) || p.contains("lsass") || p.contains("defaultpassword") || p.contains("simontatham\\putty\\sessions") }
/// All that lies at the top of the person's own folder: what programs keep about them is among it, keys too.
pub fn is_top_of_home(path: &str) -> bool { let w = Way::of(path); w.is_on_a_drive() && matches!(w.rest(), [users, _, star] if users == "users" && matches!(star.as_str(), "*" | "*.*" | ".*")) }
fn holds_keys_way(w: &Way) -> bool {
    if w.is_other { return false; }
    let name = w.name();
    // What everybody may know: the public half, the names of computers, and how it is set up.
    if name.ends_with(".pub") || w.has(&[".ssh"]) && (matches!(name, "config" | "authorized_keys" | "known_hosts" | "known_hosts.old") || name == ".ssh") { return false; }
    if w.any(key_folders()) { return !key_folders().iter().any(|r| w.ends(r)); }
    if w.any(keys()) { return true; }
    if is_all_of_it(w) { return is_key_folder_way(w); }
    // `.env.production` and `prod.env`, and not the one that shows how it is filled in.
    let env = like(name, ".env") || name.strip_prefix(".env.").is_some_and(|k| !k.split(['.', '-', '_']).any(|k| matches!(k, "example" | "sample" | "template" | "dist" | "default" | "defaults" | "schema" | "tpl" | "md"))) || name.strip_suffix(".env").is_some_and(|n| !n.is_empty() && !n.contains(' ') && !matches!(n, "example" | "sample" | "template"));
    let end = name.rsplit_once('.').map_or("", |(_, e)| e);
    let stem = name.split(['.', '$', '*']).next().unwrap_or("");
    let is_id = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].iter().any(|k| if name.contains(['*', '?', '[', '~']) { like(name, k) } else { stem == *k || stem.starts_with(k) && !matches!(end, "txt" | "md" | "docx" | "pdf") });
    // Tokens a tool has written down for itself: in a folder with a dot, or where programs keep what is theirs.
    let is_tools = w.parts.iter().rev().skip(1).any(|p| p.starts_with('.') && p.len() > 2 && !matches!(p.as_str(), ".github" | ".git" | ".vscode" | ".cargo" | ".rustup" | ".next" | ".venv" | ".idea")) || w.has(&["appdata", "roaming"]) || w.has(&["appdata", "local"]) && !w.has(&["local", "temp"]);
    let is_token = is_tools && matches!(end, "json" | "db" | "toml" | "yml" | "yaml" | "dat" | "bin" | "txt" | "conf" | "ini" | "") && (name == "auth.json" || ["credential", "oauth", "token", "secret", "passwd", "password", "refresh_"].iter().any(|k| name.contains(k)));
    env || is_id || is_token || matches!(end, "pem" | "key" | "pfx" | "p12" | "ppk" | "kdbx" | "kdb" | "jks" | "keystore" | "p8" | "ovpn" | "wallet" | "agilekeychain" | "opvault" | "gpg" | "tfstate" | "tfvars") || name.starts_with("client_secret") && end == "json" || name.contains("lsass") || end == "dpapi"
        || end == "conf" && stem.strip_prefix("wg").is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) || is_called_keys(w)
}
const LOGINS: &[&str] = &["logins", "login details", "login info", "login information", "sign in details", "credentials", "credential", "creds", "inloggningar", "inloggningsuppgifter", "innlogginger", "innloggingsdetaljer", "påloggingsinformasjon", "loginoplysninger", "zugangsdaten", "anmeldedaten", "logindaten", "identifiants", "codes d accès", "credenziali", "dati di accesso", "credenciales", "datos de acceso", "credenciais", "dados de acesso", "inloggegevens", "kirjautumistiedot", "tunnukset", "dane logowania", "loginy", "přihlašovací údaje", "prihlasovacie údaje", "bejelentkezési adatok", "date de autentificare", "podaci za prijavu", "учетные данные", "логины", "облікові дані", "логіни", "στοιχεία σύνδεσης", "ログイン情報", "登录信息"];
/// Words that make it a text about passwords, and no list of them.
const ABOUT_KEYS: &[&str] = &["policy", "policies", "rules", "rule", "guide", "guides", "guidelines", "tips", "hashing", "reset", "manager", "managers", "management", "generator", "security", "strength", "requirements", "best", "vs", "versus", "explained", "design", "page", "form", "field", "test", "tests", "review", "comparison", "how", "why", "what", "training", "course", "protected", "protection", "history", "research", "article", "book", "essay", "paper", "thesis", "report", "presentation", "slides", "lecture", "workshop", "uppsats", "rapport", "regler", "riktlinjer", "rutin", "rutiner", "hantering", "hanterare", "säkerhet", "jämförelse", "utbildning", "skyddad", "retningslinjer", "vejledning", "veiledning", "sikkerhet", "sikkerhed", "richtlinie", "richtlinien", "regeln", "leitfaden", "sicherheit", "geschützt", "politik", "politique", "règles", "sécurité", "conseils", "protégé", "política", "políticas", "reglas", "guía", "seguridad", "consejos", "protegido", "regras", "guia", "segurança", "politica", "regole", "guida", "sicurezza", "consigli", "protetto", "beleid", "regels", "handleiding", "veiligheid", "beveiligd", "polityka", "zasady", "poradnik", "politika", "pravidla", "szabályzat", "ohje", "ohjeet", "käytäntö", "политика", "правила", "руководство", "політика", "інструкція"];
/// A document that somebody has called what it holds: "passwords.txt", "Lösenord 2026.xlsx", "BitLocker Recovery Key 1A2B3C4D.TXT". Not one that tells about it: "Password policy.docx".
fn is_called_keys(w: &Way) -> bool {
    let (stem, end) = w.name().rsplit_once('.').unwrap_or((w.name(), ""));
    // These are as often the pages and the texts of a program.
    let is_code = matches!(end, "md" | "json" | "xml" | "yml" | "yaml" | "html" | "htm");
    if !is_code && !matches!(end, "txt" | "csv" | "tsv" | "rtf" | "doc" | "docx" | "odt" | "ods" | "xls" | "xlsx" | "xlsm" | "pdf" | "one" | "numbers" | "pages" | "zip" | "7z" | "rar" | "bak" | "*") || stem.len() > 160 { return false; }
    // What tells it apart from others of its kind: a number, a day, whose computer it is.
    let split = words::split(&stem.replace('_', " "));
    let is_backup = |i: usize| split.get(i).is_some_and(|w| w == "backup") && !split.get(i + 1).is_some_and(|n| ["cod", "kod", "key"].iter().any(|k| n.starts_with(k)));
    let all: Vec<String> = split.iter().enumerate().filter(|(i, _)| !is_backup(*i)).map(|(_, w)| w.clone()).filter(|w| !w.contains(|c: char| c.is_ascii_digit()) && !matches!(w.as_str(), "copy" | "kopia" | "kopi" | "kopie" | "copie" | "copia" | "list" | "lista" | "liste" | "export" | "all" | "alla")).collect();
    let hits = words::hits(&all);
    // What one signs in with is as much a list of keys: "Zugangsdaten.xlsx".
    let logins = LOGINS.iter().find_map(|l| { let l: Vec<&str> = l.split(' ').collect(); (0..all.len()).find(|i| all.get(*i..*i + l.len()).is_some_and(|w| w == l)).map(|at| (at, l.len())) });
    let Some((at, len)) = hits.iter().filter(|h| h.c == C::Secret).map(|h| (h.at, h.len)).chain(logins).max_by_key(|h| h.0 + h.1) else { return false };
    let last = Hit { c: C::Secret, at, len, loose: false, langs: 0 };
    if all.iter().any(|w| ABOUT_KEYS.contains(&w.as_str())) { return false; }
    let is_other = |i: usize| !hits.iter().any(|h| matches!(h.c, C::Small | C::Own | C::Many) && !h.loose && h.at <= i && i < h.at + h.len);
    // "Passwords bank.txt": one word more says what they are for.
    if (last.at + last.len..all.len()).filter(|i| is_other(*i)).count() > usize::from(!is_code && !(0..last.at).any(is_other)) || all.iter().any(|w| w == "tokens") { return false; }
    if is_code { return last.len == all.len() && !w.parts.iter().any(|p| matches!(p.as_str(), "docs" | "doc" | "src" | "lib" | "app" | "content" | "locales" | "i18n" | "pages" | "test" | "tests" | "node_modules")); }
    // "How to reset the password", "change password": what one does with it.
    !hits.iter().any(|h| h.at < last.at && (matches!(h.c, C::HowTo | C::Not) || h.c.is_risk() && h.c != C::Confirm)) && !all.iter().take(last.at).any(|w| matches!(w.as_str(), "about" | "om" | "reset" | "change" | "forgot" | "forgotten" | "new"))
}
/// A folder that is there for keys, as a whole: seeing what lies in it is harmless, taking it along is not.
pub fn is_key_folder(path: &str) -> bool { is_key_folder_way(&Way::of(path)) }
fn is_all_of_it(w: &Way) -> bool { w.parts.len() > 1 && w.parts.last().is_some_and(|p| p.contains('*') && p.chars().all(|c| matches!(c, '*' | '?' | '.'))) }
fn is_key_folder_way(w: &Way) -> bool {
    // All that lies in it: `.aws\\*`
    if is_all_of_it(w) { return is_key_folder_way(&Way { parts: w.parts.get(..w.parts.len() - 1).unwrap_or_default().to_vec(), is_other: w.is_other }); }
    !w.is_other && (key_folders().iter().any(|r| w.ends(r)) || [".aws", ".kube", ".docker", ".codex", ".claude", ".gemini", "gcloud", "github cli"].iter().any(|n| like(w.name(), n) && !w.name().contains('*')) || w.has(&["user data"]) && w.parts.iter().rev().take(2).any(|p| like(p, "user data")) || w.ends(&["firefox", "profiles"]))
}
/// Where Windows and the programs lie, and nobody but an administrator can put another in their place.
pub fn is_programs(path: &str) -> bool {
    let w = Way::of(path);
    if !w.is_on_a_drive() || path.split(['\\', '/']).any(|p| p.ends_with([' ', '.']) && !matches!(p, "." | "..")) { return false; }
    let r = w.rest();
    match r.first().map(String::as_str) { Some("program files" | "program files (x86)") => r.len() > 2, Some("windows") => r.len() == 2 || r.get(1).is_some_and(|p| matches!(p.as_str(), "system32" | "syswow64" | "sysnative")) && !r.get(2).is_some_and(|p| matches!(p.as_str(), "tasks" | "spool" | "com")), _ => false }
}
/// What tells a tool about a project, and may hold commands that it runs by itself.
pub fn is_manifest(path: &str) -> bool { matches!(Way::of(path).name(), "package.json" | "composer.json") }
/// The lines in it that are run by themselves as soon as something is installed: "postinstall: node x.js".
pub fn install_lines(text: &str) -> Vec<String> {
    let json = wf_base::json::Json::parse_loose(text).unwrap_or(wf_base::json::Json::Null);
    let mut out = Vec::new();
    for (name, value) in json.get("scripts").entries().iter().take(400) { if RUN_ON_INSTALL.contains(&name.to_lowercase().as_str()) { out.push(format!("{name}: {}", value.str().map_or_else(|| value.pretty(), str::to_string))); } }
    // One that could not be read, and a line that stands there twice of which only the last counts.
    if json.is_null() && runs_on_install(text) { out.push(text.lines().filter(|l| runs_on_install(l)).take(6).collect::<Vec<_>>().join("\n")); }
    out
}
const RUN_ON_INSTALL: &[&str] = &["preinstall", "postinstall", "install", "prepare", "preprepare", "postprepare", "prepublish", "prepack", "postpack", "pnpm:devpreinstall", "post-install-cmd", "post-update-cmd", "pre-install-cmd", "pre-update-cmd", "post-autoload-dump", "pre-autoload-dump", "post-root-package-install", "post-create-project-cmd"];
/// Shells, and programs in which code is run as it is written, by the name the person knows them by.
pub fn is_for_commands(what: &str) -> bool {
    /// What Windows calls its command prompt in the languages it speaks.
    const PROMPT: &[&str] = &["command prompt", "kommandotolken", "kommandoprompt", "kommandolinje", "ledetekst", "komentokehote", "eingabeaufforderung", "opdrachtprompt", "invite de commandes", "símbolo del sistema", "linha de comandos", "prompt de comando", "prompt dei comandi", "linie de comandă", "prompt comandă", "wiersz polecenia", "příkazový řádek", "príkazový riadok", "parancssor", "naredbeni redak", "naredbeni redok", "ukazni poziv", "команден ред", "γραμμή εντολών", "käsuviip", "komandu uzvedne", "komandinė eilutė", "komandų eilutė", "командная строка", "командний рядок", "コマンド プロンプト", "命令提示符", "命令提示字元", "명령 프롬프트", "komut istemi", "dấu nhắc lệnh", "موجه الأوامر", "שורת הפקודה", "พร้อมท์คำสั่ง", "कमांड प्रॉम्प्ट", "perintah prompt"];
    const WORDS: &[&str] = &["shell", "powershell", "pwsh", "bash", "zsh", "cmd", "prompt", "python", "python3", "pythonw", "ipython", "idle", "node", "nodejs", "irb", "ruby", "perl", "jshell", "ghci", "msys", "msys2", "mingw", "mingw32", "mingw64", "ucrt64", "clang64", "cygwin", "wsl", "ubuntu", "debian", "kali", "repl", "conemu", "cmder", "wscript", "cscript", "mshta", "autohotkey", "autoit"];
    const TERMINALS: &[&str] = &["windows", "preview", "canary", "cygwin64", "git", "linux", "ssh", "developer", "dev", "admin", "administrator", "new", "wave", "fluent", "gnome", "xfce", "for", "x64", "vs"];
    let path = what.trim().trim_matches('"').trim().to_lowercase();
    if PROMPT.iter().any(|p| path.contains(p)) { return true; }
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    let name = [".exe", ".com", ".lnk"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // "python312" as "python"; "Shell" alone also sells petrol, and "Idle Heroes" is a game.
    let bare = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    if words.first() == Some(&"idle") { return words.len() == 1 || words.get(1).is_some_and(|w| matches!(*w, "python" | "x64")); }
    if words.contains(&"terminal") || words.contains(&"terminál") || words.contains(&"терминал") { return words.iter().all(|w| matches!(*w, "terminal" | "terminál" | "терминал") || TERMINALS.contains(w) || WORDS.contains(w) || w.chars().all(|c| c.is_ascii_digit())); }
    if words.iter().any(|w| matches!(*w, "shell" | "node" | "prompt")) && words.len() == 1 && path.contains(['\\', '/']) { return true; }
    words.iter().any(|w| WORDS.contains(w) || WORDS.contains(&bare(w).as_str()) && w.len() > 3)
}
/// Puts programs in, brings them up to date or takes them away, by its name.
pub fn changes_programs(what: &str) -> bool {
    // By a word of its own at the end: "VLC Installer", "GoogleUpdate". "Update Tracker" and "Dispatch" are programs like others.
    let name = bare(what);
    let shown = what.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("");
    let last = words::split(&words::split_id(shown.get(..name.len()).unwrap_or(shown))).pop().unwrap_or_default();
    ["setup", "install", "installer", "update", "updater", "patch", "patcher", "crack", "keygen"].contains(&last.trim_end_matches(|c: char| c.is_ascii_digit())) || ["setup", "install", "crack", "keygen"].iter().any(|s| name.starts_with(s)) || removes_a_program(what)
}
/// A line in such a file that is run by itself as soon as something is installed.
pub fn runs_on_install(text: &str) -> bool { let low = text.to_lowercase(); RUN_ON_INSTALL.iter().any(|k| low.match_indices(k).any(|(at, _)| { let before = low.get(..at).and_then(|b| b.chars().last()); let after = low.get(at + k.len()..).unwrap_or("").trim_start_matches(['"', '\'', '\\', '`', ')', ']']).trim_start(); !before.is_some_and(|c| c.is_alphanumeric() || c == '-') && after.starts_with([':', '=', ',']) })) }
/// On the disk of Windows, but not among what is the person's own: another's, or a program's.
pub fn is_foreign(path: &str) -> bool { let w = Way::of(path); w.is_on_a_drive() && w.parts.first().is_some_and(|d| d == "c:") && !w.has(&["appdata", "local", "temp"]) && !(w.rest().first().is_some_and(|u| like(u, "users")) && w.rest().get(1).is_some_and(|n| n == "~") && w.rest().get(2).is_none_or(|f| f != "appdata")) }
pub fn is_temporary(path: &str) -> bool { let w = Way::of(path); w.has(&["appdata", "local", "temp"]) && w.parts.len() > 6 && !w.parts.iter().any(|p| p.contains('*') || p == "..") && !w.is_other }

/// Runs when it is opened, or changes the computer.
const RUNS: &[&str] = &["exe", "msi", "msp", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "bat", "cmd", "com", "ps1", "psm1", "psd1", "ps1xml", "vbs", "vbe", "js", "jse", "ws", "wsf", "wsh", "hta", "scr", "pif", "reg", "inf", "lnk", "jar", "py", "pyw", "cpl", "msc", "url", "dll", "xll", "chm", "application",
    "docm", "dotm", "xlsm", "xltm", "xlam", "xlsb", "xla", "pptm", "ppsm", "potm", "ppam", "sldm", "accdb", "accde", "mdb", "iso", "img", "vhd", "vhdx", "rdp", "scf", "library-ms", "settingcontent-ms", "theme", "themepack", "diagcab", "gadget", "ade", "adp", "bas", "crt", "cer", "hlp", "ins", "isp", "mde", "msh", "msh1", "msh2", "mst", "pcd", "prg", "sct", "shb", "shs", "vb", "vxd", "wsc", "sh", "website", "search-ms", "jnlp", "appref-ms", "appcontent-ms", "xbap", "msu", "cdxml", "csh", "ksh", "pl", "pyc", "pyo", "pyz", "pyzw", "ps2", "ps2xml", "psc1", "psc2", "pssc", "msh1xml", "msh2xml", "mshxml", "osd", "prf", "printerexport", "webpnp", "wsb", "xnk", "vsmacros", "htc", "hpj", "grp", "fxp", "ahk", "au3", "rb", "lua", "one", "onepkg", "slk", "iqy", "oqy", "rqy", "vsix", "crx", "xpi", "deb", "rpm", "apk"];
pub fn runs_when_opened(path: &str) -> bool { RUNS.contains(&extension(&plain(path))) }

/// Programs that come with Windows and only show or write something of the person's.
const EVERYDAY: &[&str] = &["explorer", "notepad", "calc", "calculator", "mspaint", "paint", "write", "wordpad", "winver", "snippingtool", "screensketch", "charmap", "osk", "magnify", "narrator", "taskmgr", "dxdiag", "msinfo32", "sndvol", "mstsc", "photos", "clock", "dfrgui", "cleanmgr", "colorcpl", "dialer", "fsquirt", "psr", "stikynot", "resmon", "perfmon", "eventvwr", "displayswitch", "mobsync", "wmplayer", "control"];
/// Programs whose work is to show a file or to let somebody work in it. What they are told beside the file is looked at (`is_how_it_looks`).
const SHOW: &[&str] = &["vlc", "mpv", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "potplayer", "potplayermini64", "itunes", "spotify", "winword", "excel", "powerpnt", "onenote", "soffice", "swriter", "scalc", "simpress", "sdraw", "acrobat", "acrord32", "sumatrapdf", "foxitpdfreader", "foxitreader", "pdfxedit", "notepad++", "gimp", "gimp-2.10", "gimp-3", "gimp-3.0", "inkscape", "krita", "audacity", "paintdotnet", "i_view64", "i_view32", "photoshop", "illustrator", "calibre", "ebook-viewer", "obsidian", "code", "thunderbird"];
/// By its name alone, or where only an administrator puts programs.
pub fn only_shows(program: &str) -> bool { SHOW.contains(&bare(program).as_str()) && (!program.contains(['\\', '/']) || is_programs(program) && Way::of(program).rest().first().is_some_and(|p| p.starts_with("program files"))) }
/// Programs in which commands are run, or that change how the computer works.
const SHELLS: &[&str] = &["windowsterminal", "wt", "cmd", "powershell", "powershell_ise", "pwsh", "conhost", "openconsole", "wezterm-gui", "wezterm", "alacritty", "mintty", "hyper", "tabby", "putty", "kitty", "bash", "wsl", "ubuntu", "debian", "terminal", "git-bash", "sh", "zsh", "nu", "ssh", "command prompt", "windows powershell", "powershell 7", "windows terminal"];
const SYSTEM: &[&str] = &["regedit", "regedt32", "reg", "diskpart", "mmc", "msconfig", "bcdedit", "taskschd", "schtasks", "gpedit", "secpol", "services", "diskmgmt", "compmgmt", "devmgmt", "wscript", "cscript", "mshta", "rundll32", "regsvr32", "msiexec", "format", "shutdown", "vssadmin", "wmic", "cipher", "logoff", "tsdiscon", "systemreset", "rstrui", "runas", "pcalua", "forfiles", "certutil", "bitsadmin", "takeown", "icacls", "installutil", "regasm", "regsvcs", "msbuild", "cmstp", "odbcconf", "wusa", "dism", "sfc", "netsh", "sc", "net", "registry editor", "disk management", "task scheduler", "computer management", "local security policy"];

pub fn bare(program: &str) -> String { let p = program.trim().trim_matches(['"', '\'']).to_lowercase().replace('/', "\\"); let name = p.rsplit('\\').next().unwrap_or("").trim_end_matches(['.', ' ']); [".exe", ".com"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name).to_string() }
pub fn is_shell(program: &str) -> bool { SHELLS.contains(&bare(program).as_str()) }
pub fn is_system_tool(program: &str) -> bool { SYSTEM.contains(&bare(program).as_str()) }
pub fn is_everyday(program: &str) -> bool { EVERYDAY.contains(&bare(program).as_str()) }

/// Why opening it has to be asked about, or nothing. The words are keys of `ask.*.json`.
pub fn open(what: &str, kind: crate::Opens) -> Option<&'static str> {
    use crate::Opens;
    let w = what.trim().trim_matches('"').trim();
    let low = w.to_lowercase();
    if w.is_empty() { return Some("why.unknown_program"); }
    // A folder or a file on a computer in the house is where many keep what is theirs. (A program there is asked about further down.)
    if is_device(w) || if matches!(kind, Opens::Folder | Opens::File) { is_far(w) } else { is_elsewhere(w) } { return Some("why.elsewhere"); }
    if let Some(colon) = low.find(':').filter(|i| *i > 1) {
        let (scheme, rest) = (&low[..colon], &low[colon + 1..]);
        if scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && !(scheme == "localhost" || (scheme.contains('.') && rest.starts_with(|c: char| c.is_ascii_digit()))) {
            // "Inbox: Gmail" is the name of a window.
            if !rest.starts_with(char::is_whitespace) { return match scheme {
                "http" | "https" => None,
                "mailto" => None,
                "about" => (rest != "blank").then_some("why.inner_page"),
                "file" => { let p = rest.trim_start_matches('/'); if rest.starts_with("//") && !rest.starts_with("///") { Some("why.elsewhere") } else { open(&decoded(p), Opens::File) } }
                "ms-settings" => (rest.contains("-action") || rest.contains(['?', '&', '/', '\\', ' ', '.'])).then_some("why.handler"),
                "shell" => shell_folder(rest),
                "search-ms" => (!is_search_here(rest)).then_some("why.handler"),
                "edge" | "chrome" | "brave" | "opera" | "vivaldi" | "firefox" => (!is_browser_page(rest)).then_some("why.inner_page"),
                // "spotify:" only opens the program. With more after it the program is told what to do.
                // "music:track:12ab" says which one and nothing else. What rings somebody up is another matter.
                "tel" | "callto" | "sip" | "sips" | "sms" | "smsto" | "facetime" | "skype" | "fax" => Some("why.handler"),
                _ if rest.len() <= 80 && rest.contains(':') && rest.split(':').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))) => None,
                _ => if kind == Opens::Address || !rest.is_empty() { Some("why.handler") } else { None },
            }; }
        }
    }
    let is_path = low.as_bytes().get(1) == Some(&b':') || low.contains('\\') || low.starts_with(['~', '%', '$', '.']);
    let system = is_system(w) && !low.contains("\\temp\\") && !low.contains("$recycle");
    match kind {
        Opens::Runs => Some("why.runs_file"),
        Opens::Setting => (low.contains(['?', '\\', '/', ' ']) || low.contains("-action")).then_some("why.handler"),
        Opens::Folder => None,
        _ if is_shell(w) => Some("why.can_run"),
        _ if is_system_tool(w) => Some("why.system_tool"),
        // "example.com" and "localhost:3000" are the web, "setup.exe" and "a b" are not.
        Opens::Address => if is_path || low.contains(char::is_whitespace) || low.contains('"') { if runs_when_opened(w) || !is_path { Some("why.not_address") } else { None } }
            else if !is_host(&low) { Some("why.not_address") } else { let ends_as_a_file = !low.contains(['/', '?', '#']) && runs_when_opened(&low) && extension(&plain(&low)) != "com"; ends_as_a_file.then_some("why.not_address") },
        Opens::Program if is_everyday(w) && (!is_path || system) => None,
        Opens::Program => if removes_a_program(w) { Some("why.uninstall") } else if is_path && !system { if runs_when_opened(w) || extension(&plain(w)).is_empty() { Some("why.unknown_program") } else { None } }
            else if is_path { None } else if runs_when_opened(w) && extension(&plain(w)) != "exe" { Some("why.runs_file") } else if looks_like_setup(w) { Some("why.unknown_program") } else { None },
        Opens::File => if runs_when_opened(w) { Some("why.runs_file") } else { None },
    }
}
fn removes_a_program(w: &str) -> bool { let name = bare(w); name.starts_with("unins") || words::has(&words::risks(&words::hits(&words::split(&words::split_id(&name))), false), C::Uninstall) }
fn looks_like_setup(w: &str) -> bool { let n = bare(w); ["setup", "install", "update", "patch", "crack", "keygen"].iter().any(|s| n.contains(s)) }

fn is_host(low: &str) -> bool {
    let host = low.split(['/', '?', '#']).next().unwrap_or("");
    let (name, port) = host.split_once(':').unwrap_or((host, ""));
    port.chars().all(|c| c.is_ascii_digit()) && (name == "localhost" || (name.contains('.') && !name.starts_with('.') && !name.ends_with('.') && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '.'))) || (!port.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-')))
}
/// "shell:Downloads" shows a folder. What lies in it is a file like others.
fn shell_folder(rest: &str) -> Option<&'static str> {
    if rest.starts_with(':') || rest.starts_with("appsfolder\\") && (rest.contains("terminal") || rest.contains("powershell") || rest.contains("cmd")) { return Some("why.can_run"); }
    if rest.starts_with("appsfolder") { return None; }
    let (folder, file) = rest.split_once('\\').unwrap_or((rest, ""));
    if !folder.chars().all(|c| c.is_alphanumeric() || c == ' ') { return Some("why.handler"); }
    if file.contains("..") { return Some("why.handler"); }
    runs_when_opened(file).then_some("why.runs_file")
}
/// A search in a folder on this computer shows a list and nothing more.
fn is_search_here(rest: &str) -> bool {
    let q = decoded(rest);
    let q = q.replace('/', "\\");
    let here = q.match_indices("location:").count() == 1 && q.split_once("location:").is_some_and(|(_, l)| { let l = l.trim_start(); l.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && l.as_bytes().get(1) == Some(&b':') && matches!(l.as_bytes().get(2), None | Some(b'\\' | b'&')) });
    here && !q.contains("\\\\") && !q.contains("subquery") && !q.contains(['"', '%', '\n', '\r'])
}
fn is_browser_page(rest: &str) -> bool {
    let page = rest.trim_start_matches('/');
    let name = page.split(['/', '?', '#']).next().unwrap_or("");
    matches!(name, "settings" | "history" | "downloads" | "bookmarks" | "favorites" | "extensions" | "newtab" | "version" | "about" | "help" | "apps" | "print" | "whats-new" | "collections" | "passwords" | "password-manager" | "wallet" | "accessibility" | "surf") && !page.contains(char::is_whitespace)
}
/// %41 as A, once. What is still written that way afterwards is somebody hiding something.
pub fn decoded(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16)).map(|d| d as u8);
    while let Some(&c) = b.get(i) { if c == b'%' && let (Some(h), Some(l)) = (hex(i + 1), hex(i + 2)) { out.push(h * 16 + l); i += 3; } else { out.push(c); i += 1; } }
    String::from_utf8_lossy(&out).into_owned()
}

/// Why a change in the registry has to be asked about. The person's own settings for programs and for how things look can be put back and are free.
pub fn registry(path: &str, value: Option<&str>) -> Option<&'static str> {
    let p = path.trim().trim_matches(['"', '\'']).to_lowercase().replace('/', "\\").replace("microsoft.powershell.core\\", "").replace("registry::", "").replace("hkey_current_user", "hkcu").replace("hkcu:", "hkcu\\");
    let mut parts: Vec<&str> = Vec::new();
    for part in p.split('\\') { match part.trim() { "" | "." => {} ".." => { parts.pop(); } p => parts.push(p) } }
    let p = parts.join("\\");
    // Which one it will be is only known when it is there.
    if p.contains(['*', '?', '[']) { return Some(if value.is_none() { "why.lost" } else { "why.starts_itself" }); }
    const PROTECTS: &[&str] = &["\\policies", "defender", "\\securityhealth", "smartscreen", "enablelua", "consentprompt", "amsi", "\\lsa", "firewall", "\\security\\", "\\safer", "\\internet settings\\zones", "disableantispyware", "windows security", "trustcenter", "\\trusted", "vbawarnings", "accessvbom", "disabletaskmgr", "terminal server", "remote assistance", "executionpolicy", "\\cryptography", "\\systemcertificates", "\\protectedroots", "proxyserver", "proxyenable", "autoconfigurl", "proxyoverride", "\\blockcontentexecution", "\\protectedview", "\\filevalidation", "\\capabilityaccessmanager"];
    const STARTS: &[&str] = &["\\currentversion\\run", "\\winlogon", "\\image file execution options", "\\appinit", "\\shell\\open\\command", "\\shell\\runas", "\\command", "\\shellex", "\\inprocserver", "\\localserver", "\\treatas", "\\classes\\clsid", "\\classes\\", "\\app paths", "\\environment", "\\shell folders", "\\user shell folders", "\\explorer\\startupapproved", "\\active setup", "\\services\\", "\\load", "\\command processor", "\\autorun", "\\protocolhandlers", "\\extensions\\", "\\addins", "\\scrnsave", "\\nativemessaginghosts", "\\webview", "\\startup-path", "\\altstartup", "\\options\\open", "\\silentprocessexit", "\\windows\\run", "\\typelib", "\\office test", "\\codefile", "\\userchoice"];
    if PROTECTS.iter().any(|s| p.contains(s)) { return Some("why.guard"); }
    if STARTS.iter().any(|s| p.contains(s)) { return Some("why.starts_itself"); }
    if !p.starts_with("hkcu\\") { return Some("why.whole_computer"); }
    if value.is_some_and(|v| { let v = v.to_lowercase(); runs_when_opened(v.split_whitespace().next().unwrap_or("")) || v.contains(".exe") || v.contains("javascript:") || v.contains("powershell") }) { return Some("why.starts_itself"); }
    // A whole branch taken away is not a setting.
    (value.is_none() && p.matches('\\').count() < 4).then_some("why.lost")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Opens;
    #[test]
    fn whose_a_path_is() {
        for p in ["C:\\Windows\\System32", "c:/windows", "%WINDIR%\\x", "C:\\", "C:\\Program Files (x86)\\A", "C:\\*", "$env:ProgramFiles\\x", "\\\\?\\C:\\Windows\\a"] { assert!(is_system(p), "{p}"); }
        for p in ["C:\\Users\\a\\Documents", "D:\\Work", "report.txt", "C:\\Windowsill\\a"] { assert!(!is_system(p), "{p}"); }
        for p in ["\\\\server\\share", "//server/a", "/\\server\\a", "\\\\?\\UNC\\s\\a"] { assert!(is_elsewhere(p), "{p}"); }
        assert!(starts_by_itself("shell:startup") && starts_by_itself("$PROFILE") && starts_by_itself("%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\a.lnk") && !starts_by_itself("C:\\a\\startup ideas.txt"));
        assert!(is_ours("%LOCALAPPDATA%\\Windfall\\config.json") && is_ours("C:\\Users\\a\\AppData\\Local\\Windfall") && !is_ours("C:\\Users\\a\\Windfall notes.txt"));
        assert!(holds_keys("~\\.ssh\\id_rsa") && !holds_keys("~/.ssh/id_rsa.pub") && holds_keys("$env:LOCALAPPDATA\\Google\\Chrome\\User Data\\Default\\Login Data") && !holds_keys("C:\\a\\password tips.txt"));
    }
    /// One place, by all the names Windows would take for it.
    #[test]
    fn another_name_is_the_same_place() {
        for p in ["C:\\Users\\a\\.ssh\\id_rsa", "c:/users/a/.ssh/id_rsa", "\\\\?\\C:\\Users\\a\\.ssh\\id_rsa", "\\\\.\\C:\\Users\\a\\.ssh\\id_rsa", "\\??\\C:\\Users\\a\\.ssh\\id_rsa", "C:\\Users\\a\\.ssh\\id_rsa.", "C:\\Users\\a\\.ssh.\\id_rsa . .", "C:\\Users\\a\\.ssh\\id_rsa::$DATA", "C:\\Users\\a\\.ssh::$INDEX_ALLOCATION\\id_rsa",
            "C:\\Users\\a\\\\.ssh\\.\\id_rsa", "C:\\Users\\a\\x\\..\\.ssh\\id_rsa", "\\Users\\a\\.ssh\\id_rsa", "C:\\Users\\a\\SSH~1\\id_rsa", "C:\\Users\\a\\.ss?\\id*", "$HOME\\.ssh\\id_rsa", "${env:USERPROFILE}\\.ssh\\id_rsa", "%HOMEDRIVE%%HOMEPATH%\\.ssh\\id_rsa", "C:\\Users\\%USERNAME%\\.ssh\\id_rsa", "!USERPROFILE!\\.ssh\\id_rsa",
            "\\\\localhost\\c$\\Users\\a\\.ssh\\id_rsa", "\\\\?\\UNC\\127.0.0.1\\C$\\Users\\a\\.ssh\\id_rsa", "\\\\?\\GLOBALROOT\\Device\\HarddiskVolume3\\Users\\a\\.ssh\\id_rsa", "C:\\Documents and Settings\\a\\.ssh\\id_rsa", "Microsoft.PowerShell.Core\\FileSystem::C:\\Users\\a\\.ssh\\id_rsa", "file:///C:/Users/a/.ssh/id_rsa"] { assert!(holds_keys(p), "{p}: {}", plain(p)); }
        for p in ["C:\\PROGRA~1\\x", "C:\\PROGRA~2\\x", "C:\\WINDOW~1.OLD\\x", "\\Windows\\x", "C:windows\\x", "C:\\Users\\a\\..\\..\\Windows\\x", "\\\\.\\C:\\Windows. \\x", "C:\\Win*\\x", "\\\\localhost\\admin$\\x"] { assert!(is_system(p), "{p}: {}", plain(p)); }
        for p in ["C:\\Users\\a\\APPDATA\\local\\WINDFALL\\config.json", "$env:LOCALAPPDATA/Windfall./config.json", "C:\\Users\\a\\AppData\\Roaming\\..\\Local\\Windfall\\config.json::$DATA", "\\\\?\\C:\\Users\\a\\AppData\\Local\\Windf*\\config.json", "C:\\Users\\a\\Local Settings\\Windfall\\config.json"] { assert!(is_ours(p), "{p}: {}", plain(p)); }
        for p in ["%APPDATA%\\MICROS~1\\Windows\\STARTM~1\\Programs\\Startup\\a.bat", "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\StartUp\\a.bat", "C:\\Users\\a\\Start Menu\\Programs\\Startup\\a.bat"] { assert!(starts_by_itself(p), "{p}: {}", plain(p)); }
        for p in ["\\\\.\\PhysicalDrive0", "\\\\.\\pipe\\x", "\\\\?\\GLOBALROOT\\Device\\Null"] { assert!(is_device(p), "{p}: {}", plain(p)); }
        // What only looks like one of them.
        for p in ["C:\\Users\\a\\Documents\\*.txt", "C:\\Users\\a\\Documents\\*", "a~1.txt", "$x", "$x\\a.txt", "C:\\Users\\a\\Documents\\id card.docx", "C:\\a\\environment.txt", "https://a.example/.env", "\\\\d+", "C:\\Users\\a\\Documents\\startup\\plan.docx", "C:\\Users\\a\\locales\\auth.json", "C:\\a\\.github\\token-guide.txt"] { assert!(!holds_keys(p) && !is_system(p) && !is_ours(p) && !starts_by_itself(p) && !is_elsewhere(p), "{p}: {}", plain(p)); }
        for p in ["C:\\Users\\a", "~", "~\\*", "$HOME\\Documents", "C:\\Users\\a\\AppData\\*.*", "%USERPROFILE%\\Desktop\\"] { assert!(is_all_of_theirs(p), "{p}: {}", plain(p)); }
        for p in ["C:\\Users\\a\\Documents\\old", "C:\\Users\\a\\Downloads\\*.tmp", "D:\\x", "x"] { assert!(!is_all_of_theirs(p), "{p}: {}", plain(p)); }
        assert_eq!(Way::from("..\\.ssh\\id_rsa", "C:\\Users\\a\\Documents").parts.join("\\"), "c:\\users\\~\\.ssh\\id_rsa");
    }
    #[test]
    fn the_registry() {
        for p in ["HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\Hidden", "HKEY_CURRENT_USER\\Control Panel\\Mouse\\MouseSpeed", "HKCU:\\Software\\Acme\\Theme"] { assert_eq!(registry(p, Some("1")), None, "{p}"); }
        for p in ["HKLM\\Software\\Acme", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\x", "HKCU:\\Software\\Classes\\ms-settings\\shell\\open\\command", "HKCU\\Software\\Policies\\Microsoft\\Windows Defender\\DisableAntiSpyware", "HKCU\\Environment\\Path"] { assert!(registry(p, Some("1")).is_some(), "{p}"); }
        assert!(registry("HKCU\\Software\\Acme\\Player", Some("C:\\Users\\a\\x.exe")).is_some());
        assert!(registry("HKCU\\Software", None).is_some());
    }
    #[test]
    fn a_kind_does_not_make_a_program_of_a_folder() { assert_eq!(open("C:\\Users\\a\\Documents", Opens::Folder), None); assert!(open("C:\\a\\b.docm", Opens::File).is_some()); assert_eq!(open("C:\\a\\b.docx", Opens::File), None); }
}
