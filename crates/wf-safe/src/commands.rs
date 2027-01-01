//! The commands that are known, and what they do with these words after them. One that is not here is asked about.

use crate::command::{Fed, Lang, Look, Word, shown};
use crate::places;
use crate::verbs::{self, Does};

const ALIASES: &[(&str, &str)] = &[
    ("gci", "get-childitem"), ("ls", "get-childitem"), ("dir", "get-childitem"), ("gc", "get-content"), ("cat", "get-content"), ("type", "get-content"), ("gi", "get-item"), ("gp", "get-itemproperty"), ("gpv", "get-itempropertyvalue"), ("gm", "get-member"), ("gps", "get-process"), ("ps", "get-process"),
    ("gsv", "get-service"), ("gv", "get-variable"), ("gal", "get-alias"), ("gcm", "get-command"), ("gdr", "get-psdrive"), ("gl", "get-location"), ("pwd", "get-location"), ("gu", "get-unique"), ("gjb", "get-job"), ("gmo", "get-module"), ("gwmi", "get-wmiobject"), ("gcim", "get-ciminstance"), ("gcb", "get-clipboard"),
    ("h", "get-history"), ("history", "get-history"), ("ghy", "get-history"), ("gtz", "get-timezone"), ("gin", "get-computerinfo"), ("man", "get-help"), ("help", "get-help"), ("select", "select-object"), ("sls", "select-string"), ("where", "where-object"), ("?", "where-object"), ("%", "foreach-object"), ("foreach", "foreach-object"),
    ("sort", "sort-object"), ("group", "group-object"), ("measure", "measure-object"), ("compare", "compare-object"), ("diff", "compare-object"), ("ft", "format-table"), ("fl", "format-list"), ("fw", "format-wide"), ("fhx", "format-hex"), ("ogv", "out-gridview"), ("oh", "out-host"), ("lp", "out-printer"), ("tee", "tee-object"),
    ("echo", "write-output"), ("write", "write-output"), ("cls", "clear-host"), ("clear", "clear-host"), ("clc", "clear-content"), ("cli", "clear-item"), ("clp", "clear-itemproperty"), ("clv", "clear-variable"), ("clhy", "clear-history"), ("cd", "set-location"), ("chdir", "set-location"), ("sl", "set-location"),
    ("pushd", "push-location"), ("popd", "pop-location"), ("sc", "set-content"), ("ac", "add-content"), ("si", "set-item"), ("sp", "set-itemproperty"), ("sv", "set-variable"), ("set", "set-variable"), ("sal", "set-alias"), ("nal", "new-alias"), ("scb", "set-clipboard"), ("stz", "set-timezone"), ("ni", "new-item"),
    ("md", "mkdir"), ("nv", "new-variable"), ("ndr", "new-psdrive"), ("mount", "new-psdrive"), ("nmo", "new-module"), ("nsn", "new-pssession"), ("ri", "remove-item"), ("rm", "remove-item"), ("del", "remove-item"), ("erase", "remove-item"), ("rd", "remove-item"), ("rmdir", "remove-item"), ("rp", "remove-itemproperty"),
    ("rv", "remove-variable"), ("rdr", "remove-psdrive"), ("rmo", "remove-module"), ("rjb", "remove-job"), ("rsn", "remove-pssession"), ("mi", "move-item"), ("mv", "move-item"), ("move", "move-item"), ("mp", "move-itemproperty"), ("cp", "copy-item"), ("copy", "copy-item"), ("cpi", "copy-item"), ("cpp", "copy-itemproperty"),
    ("ren", "rename-item"), ("rename", "rename-item"), ("rni", "rename-item"), ("rnp", "rename-itemproperty"), ("rvpa", "resolve-path"), ("cvpa", "convert-path"), ("saps", "start-process"), ("start", "start-process"), ("sasv", "start-service"), ("sajb", "start-job"), ("sleep", "start-sleep"), ("kill", "stop-process"),
    ("spps", "stop-process"), ("spsv", "stop-service"), ("spjb", "stop-job"), ("ii", "invoke-item"), ("iex", "invoke-expression"), ("icm", "invoke-command"), ("iwr", "invoke-webrequest"), ("wget", "invoke-webrequest"), ("curl", "invoke-webrequest"), ("irm", "invoke-restmethod"), ("iwmi", "invoke-wmimethod"), ("icim", "invoke-cimmethod"),
    ("r", "invoke-history"), ("ihy", "invoke-history"), ("ipmo", "import-module"), ("ipcsv", "import-csv"), ("ipal", "import-alias"), ("epcsv", "export-csv"), ("epal", "export-alias"), ("etsn", "enter-pssession"), ("exsn", "exit-pssession"), ("wjb", "wait-job"), ("rcjb", "receive-job"), ("asnp", "add-pssnapin"),
    ("shcm", "show-command"), ("trcm", "trace-command"), ("rwmi", "remove-wmiobject"), ("swmi", "set-wmiinstance"), ("ncim", "new-ciminstance"), ("rcim", "remove-ciminstance"), ("scim", "set-ciminstance"),
];
pub(crate) fn alias(name: &str) -> Option<&'static str> { ALIASES.iter().find(|(a, _)| *a == name).map(|(_, n)| *n) }
/// What a short name of PowerShell stands for, when it wins over a function that is called the same. "rename" is none, it stands in the list for what is meant; and "help" is a function itself.
pub(crate) fn wins(name: &str) -> Option<&'static str> { alias(name).filter(|_| !matches!(name, "rename" | "help")) }
pub(crate) fn is_browser(name: &str) -> bool { matches!(name, "chrome" | "msedge" | "edge" | "firefox" | "brave" | "opera" | "vivaldi" | "arc") }

/// They look, whatever stands after them.
const LOOK: &[&str] = &["whoami", "hostname", "systeminfo", "tasklist", "netstat", "getmac", "driverquery", "ver", "find", "findstr", "more", "tree", "fc", "comp", "vol", "chcp", "query", "quser", "qwinsta", "gpresult", "where", "timeout", "choice",
    "get-childitem", "grep", "egrep", "fgrep", "rg", "ag", "awk", "head", "tail", "wc", "uniq", "cut", "tr", "stat", "file", "du", "df", "uname", "id", "date", "uptime", "free", "top", "htop", "lscpu", "lsblk", "less", "which", "whereis", "whatis", "basename", "dirname", "realpath", "readlink", "seq", "sha256sum", "md5sum", "cksum",
    "nl", "od", "hexdump", "xxd", "strings", "cmp", "jq", "yq", "column", "fold", "rev", "tac", "printf", "yes", "ls", "cat", "echo", "pwd", "cd", "ps", "pgrep", "lsof", "ss", "true", "false", "sleep", "clear", "man", "apropos", "locale", "tput", "printenv", "groups", "users", "who", "w", "last", "cal", "bc", "expr", "sort", "diff", "tokei", "cloc", "ffprobe", "mediainfo", "nvidia-smi", "nvcc", "javac.exe"];
/// They have words of their own after them: `git status`, `winget list`.
const TOOLS: &[&str] = &["git", "gh", "glab", "docker", "podman", "kubectl", "helm", "npm", "pnpm", "yarn", "bun", "pip", "pip3", "pipx", "uv", "poetry", "conda", "cargo", "rustup", "rustc", "dotnet", "nuget", "go", "winget", "choco", "scoop", "az", "aws", "gcloud", "terraform", "vercel", "netlify", "code", "code-insiders", "cursor", "adb", "flutter", "dart", "mvn", "gradle", "composer", "gem", "bundle", "wt", "ollama", "claude", "codex", "gemini", "apt", "apt-get", "brew", "snap", "dnf", "yum", "pacman", "systemctl", "journalctl", "service", "nvm", "fnm", "volta", "firebase", "heroku", "wrangler", "supabase", "op", "rclone", "restic"];
/// They run what they are given.
const RUNNERS: &[&str] = &["python", "python3", "py", "pythonw", "node", "deno", "ruby", "perl", "php", "java", "javaw", "lua", "rscript", "r.exe", "wscript", "cscript", "mshta", "rundll32", "regsvr32", "installutil", "regasm", "regsvcs", "msbuild", "make", "cmake", "ninja", "npx", "pnpx", "bunx", "uvx", "ts-node", "tsx", "osascript", "expect", "cmstp", "odbcconf", "forfiles", "pcalua", "presentationhost", "ie4uinit", "hh", "awk.exe"];

pub(crate) fn is_tool(name: &str) -> bool { TOOLS.contains(&name) || RUNNERS.contains(&name) || matches!(name, "curl" | "tar" | "7z" | "robocopy" | "xcopy" | "taskkill" | "ssh" | "scp" | "soffice" | "swriter" | "scalc" | "simpress" | "sdraw" | "libreoffice") }

/// The name of a command, by whatever name.
pub(crate) fn is_known(name: &str) -> bool { is_tool(name) || alias(name).is_some() || [LOOK, LISTS, TALKS, OWN, SEARCHES].iter().any(|l| l.contains(&name)) || matches!(name, "cmd" | "powershell" | "pwsh" | "bash" | "sh" | "wsl" | "shutdown" | "format" | "reg" | "net" | "schtasks" | "certutil" | "bitsadmin" | "msiexec" | "icacls" | "takeown" | "attrib") }

/// Members that Office, Windows and .NET have and that no verb tells about.
pub(crate) fn is_harmless_member(low: &str) -> bool {
    const M: &[&str] = &["range", "cells", "sheets", "worksheets", "workbooks", "documents", "presentations", "slides", "shapes", "paragraphs", "columns", "rows", "tables", "charts", "folders", "namespace", "getnamespace", "property", "method", "elapsed", "nextdouble", "computehash", "padleft", "padright", "normalize", "appendformat",
        "appendline", "tofiletime", "touniversaltime", "tolocaltime", "toshortdatestring", "tolongdatestring", "tochararray", "isnullorempty", "isnullorwhitespace", "movenext", "getenumerator", "dispose", "flush", "releasecomobject", "selectsinglenode", "selectnodes", "createelement", "appendchild", "loadxml", "offset", "resize", "entirerow",
        "entirecolumn", "specialcells", "intersect", "union", "hyperlinks", "comments", "names", "styles", "sections", "bookmarks", "pagesetup", "usedrange", "pivottables", "listobjects", "controls", "windows", "expandenvironmentstrings", "regread", "popup", "specialfolders", "environment", "drives", "getspecialfolder", "buildpath",
        "getabsolutepathname", "parsename", "self", "verbs", "adddays", "addhours", "addminutes", "addseconds", "addmonths", "addyears", "invariant", "subtract", "divide", "multiply", "negate", "compareto", "copyto", "attributes", "childnodes", "ascii", "utf8", "unicode", "default", "current"];
    M.contains(&low)
}

pub(crate) struct Words<'a> { pub all: &'a [&'a Word], pub low: Vec<String> }
impl<'a> Words<'a> {
    pub fn at(&self, n: usize) -> &str { self.low.get(n).map_or("", String::as_str) }
    pub fn any(&self, of: &[&str]) -> bool { self.low.iter().any(|w| of.contains(&w.as_str())) }
    /// A parameter of PowerShell's, also cut short: -Recurse, -rec, -r. Not one that is told to be off: -Recurse:$false.
    pub fn flag(&self, whole: &str) -> bool { self.find(whole).is_some_and(|i| !self.all.get(i + 1).is_some_and(|w| w.bound && matches!(w.text.to_lowercase().as_str(), "$false" | "0" | "$null"))) }
    pub fn find(&self, whole: &str) -> Option<usize> { self.all.iter().zip(&self.low).position(|(w, l)| !w.quoted && l.strip_prefix('-').map(|f| f.split(':').next().unwrap_or(f)).is_some_and(|f| !f.is_empty() && whole.starts_with(f) && (f.len() >= 2 || whole.len() < 4 || matches!(whole, "recurse" | "assemblyname" | "command" | "method" | "body" | "uri" | "path" | "verb" | "name" | "membername" | "server" | "inputobject")))) }
    /// What stands after a parameter.
    pub fn after(&self, whole: &str) -> Option<&'a Word> { self.find(whole).and_then(|i| self.all.get(i + 1)).copied() }
    /// The words that are no parameters.
    pub fn plain(&self) -> Vec<&'a Word> { self.all.iter().filter(|w| w.quoted || !w.text.starts_with('-') || w.text == "-").copied().collect() }
    /// The words that stand for themselves: not those after a parameter that takes one.
    pub fn own(&self) -> Vec<&'a Word> {
        const TAKES: &[&str] = &["filter", "include", "exclude", "encoding", "itemtype", "type", "value", "erroraction", "ea", "newname", "destination", "delimiter", "stream", "credential", "depth", "first", "last", "property", "warningaction", "errorvariable", "outvariable", "inputobject", "width", "tail", "totalcount", "propertytype", "tosession", "fromsession", "membername", "argumentlist", "pattern", "context", "target", "scope", "description", "option", "ov", "ev", "pv", "wv", "pipelinevariable", "outbuffer", "ob", "informationaction", "root", "psprovider", "compressionlevel"];
        let mut out = Vec::new();
        let (mut skip, mut is_off) = (false, false);
        for (w, l) in self.all.iter().zip(&self.low) {
            if w.more && is_off { continue; }
            is_off = std::mem::take(&mut skip);
            if is_off { continue; }
            if !w.quoted && let Some(f) = l.strip_prefix('-') { skip = !f.contains(':') && f.len() > 1 && TAKES.iter().any(|t| t.starts_with(f)) && f != "recurse" && f != "force"; continue; }
            // `del /f /q x`
            if !w.quoted && l.len() <= 3 && l.starts_with('/') { continue; }
            out.push(*w);
        }
        out
    }
    /// The one after the first that stands for itself, or the one after -Destination.
    pub fn target(&self) -> Option<&'a Word> { self.after("destination").or_else(|| self.nth(1)) }
    /// The nth that stands for itself, where `a, b` is one.
    pub fn nth(&self, n: usize) -> Option<&'a Word> { self.own().into_iter().filter(|w| !w.more).nth(n) }
    /// All of `a, b`, by the first of them.
    pub fn with(&self, first: &Word) -> Vec<&'a Word> { self.all.iter().position(|w| std::ptr::eq(*w, first)).map_or_else(Vec::new, |at| self.all.iter().skip(at).enumerate().take_while(|(i, w)| *i == 0 || w.more).map(|(_, w)| *w).collect()) }
    /// The place it is about.
    fn place(&self) -> Option<&'a Word> { self.after("filepath").or_else(|| self.after("path")).or_else(|| self.after("literalpath")).or_else(|| self.after("lp")).or_else(|| self.after("pspath")).or_else(|| self.own().first().copied()) }
    /// All the places it is about.
    fn places(&self) -> Vec<&'a Word> { self.place().map_or_else(Vec::new, |p| self.with(p)) }
    fn is_all_known(&self) -> bool { !self.all.iter().any(|w| w.open) }
}

fn is_registry(p: &str) -> bool { let p = p.to_lowercase(); ["hkcu", "hklm", "hkcr", "hku", "hkcc", "hkey_", "registry::"].iter().any(|s| p.starts_with(s)) }

/// `-Path:C:\a` is two things written as one.
fn parted(args: &[&Word]) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::with_capacity(args.len() + 2);
    let mut waits = false;
    for w in args {
        if std::mem::take(&mut waits) { out.push(Word { bound: true, ..(*w).clone() }); continue; }
        let name = w.text.strip_prefix('-').and_then(|r| r.split_once(':')).filter(|(n, _)| !w.quoted && !n.is_empty() && n.chars().all(char::is_alphanumeric));
        let Some((n, v)) = name else { out.push((*w).clone()); continue };
        out.push(Word { text: format!("-{n}"), ..Word::default() });
        if v.is_empty() { waits = true; } else { out.push(Word { text: v.to_string(), bound: true, quoted: false, value: false, ..(*w).clone() }); }
    }
    out
}

/// They show names, sizes and dates, and nothing of what stands in the files.
const LISTS: &[&str] = &["get-childitem", "get-item", "test-path", "resolve-path", "convert-path", "split-path", "get-acl", "get-filehash", "set-location", "push-location", "cd", "chdir", "pushd", "ls", "tree", "stat", "file", "du", "basename", "dirname", "realpath", "readlink", "where", "which", "whereis", "attrib", "explorer", "find", "sha256sum", "md5sum", "cksum", "wc", "invoke-item", "start-process", "code", "code-insiders", "cursor"];
/// What stands after them is only a text, or something in the pipe.
const TALKS: &[&str] = &["write-output", "write-host", "write-verbose", "write-warning", "write-error", "write-information", "write-debug", "write-progress", "echo", "printf", "where-object", "select-object", "sort-object", "group-object", "measure-object", "format-table", "format-list", "format-wide", "format-custom", "convertto-json", "convertfrom-json", "convertto-csv", "convertfrom-csv", "new-object", "add-member", "get-command", "get-help", "get-alias", "get-member", "set-variable", "new-variable", "get-variable", "add-type", "get-process", "get-service", "get-ciminstance", "get-wmiobject", "get-winevent", "set-alias", "new-alias", "expr", "invoke-expression", "foreach-object", "man", "whatis", "apropos", "set-clipboard"];
/// They look at the places given to them by themselves, one by one: from where, and to where.
const OWN: &[&str] = &["copy-item", "move-item", "rename-item", "new-item", "set-content", "add-content", "out-file", "tee-object", "remove-item", "clear-content", "rm", "rmdir", "del", "unlink", "shred", "cp", "mv", "ln", "install", "mkdir", "touch", "tee", "xcopy", "robocopy", "mklink", "expand-archive", "compress-archive", "export-csv", "export-clixml", "get-content", "select-string", "import-csv", "import-clixml", "start-transcript", "new-psdrive", "chmod", "sed", "invoke-webrequest", "invoke-restmethod", "npm", "pnpm", "yarn", "docker", "podman"];
/// The first word after them is what they look for.
const SEARCHES: &[&str] = &["select-string", "findstr", "find", "grep", "egrep", "fgrep", "rg", "ag", "awk", "sed", "jq", "yq"];
/// Parts of git that show what stands in a file.
const GIT_SHOWS: &[&str] = &["diff", "show", "grep", "blame", "cat-file", "annotate", "archive", "hash-object", "log"];

/// What can be told of a command by the places it is given, whichever command it is: keys, another computer, and what is Windfall's own.
pub(crate) fn places_in(me: &mut Look, name: &str, args: &[&Word], text: &str) {
    if TALKS.contains(&name) { return; }
    let (lists, own) = (LISTS.contains(&name), OWN.contains(&name));
    let git = (name == "git").then(|| args.iter().any(|w| GIT_SHOWS.contains(&w.text.as_str())));
    let mut is_pattern = SEARCHES.contains(&name) && !args.iter().any(|w| w.text.len() > 2 && "-pattern".starts_with(&w.text.to_lowercase()));
    let mut skip = false;
    for w in args {
        if std::mem::take(&mut skip) { continue; }
        let t = w.text.as_str();
        if t.len() > 600 || t.contains('\n') { continue; }
        let is_flag = !w.quoted && t.starts_with('-') || t.len() <= 3 && t.starts_with('/');
        if SEARCHES.contains(&name) && is_flag && t.len() > 2 && "-pattern".starts_with(&t.to_lowercase()) { skip = true; continue; }
        if !is_flag && std::mem::take(&mut is_pattern) { continue; }
        // -o:x, --file=x, @x, HEAD:x and -Tx also name a place.
        let mut all: Vec<&str> = Vec::with_capacity(3);
        if !is_flag { all.push(t); }
        if let Some((_, v)) = t.split_once('=') { all.push(v.trim_start_matches('@')); }
        if (is_flag || t.starts_with('/') || git.is_some()) && let Some((k, v)) = t.split_once(':') && k.len() > 1 && !v.starts_with("//") { all.push(v); }
        if let Some(r) = t.strip_prefix('@') { all.push(r); }
        if is_flag && !t.starts_with("--") && t.len() > 4 && !name.contains('-') { all.push(t.get(2..).unwrap_or("").trim_start_matches('@')); }
        for p in all {
            if p.is_empty() { continue; }
            let is_out = if lists || matches!(name, "get-content" | "select-string" | "import-csv" | "copy-item" | "cp") { places::is_far(p) || places::is_elsewhere(p) && w.open } else { places::is_elsewhere(p) };
            if is_out || places::is_device(p) && !p.to_lowercase().ends_with("nul") { me.found(Does::Unknown, "why.elsewhere", text, false); }
            let at = me.as_from_here(p);
            let seen = places::seen(&at);
            if seen.is_ours && !lists && !matches!(name, "get-content" | "select-string" | "findstr" | "find" | "more" | "cat" | "head" | "tail" | "grep" | "type") { me.found(Does::Guards, "why.ours", text, false); }
            if !(seen.holds_keys || seen.is_key_folder) { continue; }
            if lists { me.lists_keys = true; } else if !own && git != Some(false) { me.found(Does::Rights, "why.keys", text, false); }
        }
    }
}

/// Cmdlets that only tell what they would do when they are asked to.
fn only_tells(name: &str, w: &Words) -> bool { w.low.iter().zip(w.all).any(|(l, a)| !a.quoted && matches!(l.as_str(), "-whatif" | "-wi")) && w.flag("whatif") && (ALIASES.iter().any(|(_, n)| *n == name && n.contains('-')) || matches!(name, "stop-computer" | "restart-computer" | "stop-service" | "restart-service" | "clear-recyclebin")) && !matches!(name, "invoke-expression" | "foreach-object") }

pub(crate) fn judge(me: &mut Look, name: &str, args: &[&Word], text: &str, lang: Lang, fed: Fed, depth: u32) {
    let is_cmdlet = lang != Lang::Sh && name.split_once('-').is_some_and(|(v, n)| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphabetic()) && n.chars().all(|c| c.is_alphanumeric() || c == '-'));
    let split = if is_cmdlet && args.iter().any(|w| !w.quoted && w.text.starts_with('-') && w.text.contains(':')) { parted(args) } else { Vec::new() };
    let split: Vec<&Word> = split.iter().collect();
    let args = if split.is_empty() { args } else { &split };
    let w = Words { all: args, low: args.iter().map(|a| a.text.to_lowercase()).collect() };
    if places::is_shell(name) && !(name == "wt" && args.is_empty()) { shell(me, name, &w, text, fed, depth); return; }
    // Everybody has these two ways of asking what a program can.
    if args.len() == 1 && matches!(w.at(0), "--version" | "--help" | "-?" | "/?" | "-version" | "-help") && !RUNNERS.contains(&name) { return; }
    if is_cmdlet && only_tells(name, &w) { return; }
    places_in(me, name, args, text);
    // A name that is given what comes out of it is another one from here on.
    if is_cmdlet { for f in ["outvariable", "ov", "pipelinevariable", "pv", "errorvariable", "ev"] { if let Some(v) = w.after(f) { me.forget(v.text.trim_start_matches('+')); } } }
    // Another computer is told who the person is.
    if is_cmdlet && !matches!(name, "test-connection" | "test-netconnection" | "invoke-command") && let Some(c) = w.after("computername").or_else(|| w.after("cn")).or_else(|| w.after("cimsession")) && !matches!(c.text.to_lowercase().as_str(), "." | "localhost" | "$env:computername" | "127.0.0.1") { me.found(Does::Unknown, "why.elsewhere", text, false); }
    if is_cmdlet && let Some((verb, noun)) = name.split_once('-') && cmdlet(me, verb, noun, &w, text, lang, fed, depth) { return; }
    native(me, name, &w, text, lang, fed, depth);
}

fn cmdlet(me: &mut Look, verb: &str, noun: &str, w: &Words, text: &str, lang: Lang, fed: Fed, depth: u32) -> bool {
    let looks = matches!(verb, "get" | "test" | "measure" | "select" | "where" | "sort" | "group" | "compare" | "find" | "search" | "show" | "convertto" | "convertfrom" | "convert" | "join" | "split" | "resolve" | "write" | "read" | "trace" | "wait" | "watch" | "receive" | "use" | "exit" | "pop" | "push" | "assert" | "confirm");
    // What is kept beside a file, under a name of its own: also the mark that it came from the net.
    if !looks && matches!(noun, "content" | "item") && let Some(s) = w.after("stream").filter(|s| s.open || !matches!(s.text.trim_start_matches(':').to_lowercase().as_str(), "$data" | "")) {
        if s.text.to_lowercase().contains("zone") { me.found(Does::Guards, "why.guard", text, false); } else { me.found(Does::Unknown, "why.unsure", text, false); }
    }
    if matches!(verb, "select" | "format") && noun != "string" && w.plain().iter().any(|p| crate::command::is_secret_member(&p.text)) { me.found(Does::Rights, "why.keys", text, false); }
    match (verb, noun) {
        ("push", n) if n != "location" => { me.found(Does::Sends, "why.sends", text, false); }
        ("write", "eventlog") => me.acts = true,
        ("get", "service" | "wmiobject" | "ciminstance" | "netadapter" | "pnpdevice" | "disk" | "partition" | "localuser") => me.manages = true,
        ("get", "childitem" | "item") => {
            for p in w.own() { if crate::command::is_secret_name(&p.text.to_lowercase().replace(['\\', '/', '*'], "")) { me.found(Does::Rights, "why.keys", text, false); } }
            // All of what the person has, from the top: the folders for keys are among it, unless only some kind of file is meant.
            let kinds: Vec<&Word> = ["filter", "include"].iter().filter_map(|f| w.after(f)).flat_map(|k| w.with(k)).collect();
            if kinds.iter().any(|k| places::holds_keys(&k.text) || places::holds_keys(&format!("~\\{}", k.text))) { me.lists_keys = true; }
            let here = Word { text: ".".into(), ..Word::default() };
            let from = w.own().first().copied().unwrap_or(&here);
            if (w.flag("recurse") || w.flag("depth")) && kinds.is_empty() && { let at = me.as_from_here(&from.text); places::is_all_of_theirs(&at) || places::is_system(&at) } { me.lists_keys = true; }
            // Files that are named, and not all there is in a folder.
            if !w.flag("recurse") && !w.flag("depth") && kinds.is_empty() { let own = w.own(); if noun == "item" || own.iter().all(|p| p.text.rsplit(['\\', '/']).next().is_some_and(|n| n.contains('.') && n.contains(char::is_alphanumeric))) { me.hands_files(&own); } }
        }
        ("get", "content" | "itemproperty" | "itempropertyvalue") | ("select", "string") | ("import", "csv" | "clixml" | "localizeddata" | "powershelldatafile" | "excel") => {
            let own = w.own();
            let paths: Vec<&Word> = if verb == "select" { match w.after("path").or_else(|| w.after("literalpath")) { Some(p) => w.with(p), None if w.flag("pattern") => own, None => { let first = w.nth(0).map_or(1, |p| w.with(p).len()); own.into_iter().skip(first).collect() } } } else { own };
            for p in &paths { if crate::command::is_secret_name(&p.text.to_lowercase().replace(['\\', '/'], "")) { me.found(Does::Rights, "why.keys", text, false); } me.reading(p, text); }
            if paths.is_empty() && fed.piped { let from_pipe = Word { open: true, ..Word::default() }; me.reading(&from_pipe, text); for h in std::mem::take(&mut me.handed) { me.reading(&Word { text: h, quoted: true, ..Word::default() }, text); } }
        }
        ("get", "filehash" | "acl") | ("test", "path") => {}
        ("resolve", "dnsname") | ("test", "netconnection" | "connection") => {
            let server = w.after("server");
            let source = w.after("source");
            for h in w.own() { if !server.is_some_and(|s| std::ptr::eq(s, h)) && !source.is_some_and(|s| std::ptr::eq(s, h)) && !h.text.chars().all(|c| c.is_ascii_digit()) { me.asks_for(h, text); } }
            if fed.piped && w.own().is_empty() { let from_pipe = Word { open: true, ..Word::default() }; me.asks_for(&from_pipe, text); }
            if server.is_some_and(|s| s.open || s.text.parse::<std::net::IpAddr>().is_err()) { me.found(Does::Sends, "why.elsewhere", text, false); }
        }
        ("get", "storedcredential" | "secret" | "vaultsecret" | "localadminpassword" | "lapsadpassword") => me.found(Does::Rights, "why.keys", text, false),
        ("convertfrom", "securestring") if w.flag("asplaintext") => me.found(Does::Rights, "why.keys", text, false),
        ("format", "table" | "list" | "wide" | "custom" | "hex") | ("out", "null" | "host" | "string" | "gridview" | "default") => {}
        ("out", "printer") => me.found(Does::Prints, "why.prints", text, false),
        ("out", "file") | ("tee", "object") | ("export", "csv" | "clixml" | "alias" | "startlayout" | "excel" | "formatdata" | "powershelldatafile") | ("set", "content") | ("add", "content") => {
            if verb == "tee" && w.flag("variable") { return true; }
            let append = verb == "add" || w.flag("append") || w.flag("noclobber");
            let all = w.places();
            if all.is_empty() { me.found(Does::Unknown, "why.command_unread", text, false); }
            for p in all { if in_the_shell(&p.text) { let value = w.after("value").or_else(|| w.nth(1)); put_in_the_shell(me, p, value, text, depth); } else if is_registry(&p.text) { me.found(Does::Unknown, "why.whole_computer", text, false); } else { me.write(p, append, text); } }
        }
        ("foreach", "object") => {
            // `% Delete` calls the member with that name on each, in whichever way it is written.
            let own = w.own();
            let Some(m) = w.after("membername").or_else(|| own.first().copied()).filter(|m| m.text != "{}") else { return true };
            if m.open || !m.text.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) { me.found(Does::Runs, "why.command_unread", text, false); return true; }
            let has_args = w.flag("argumentlist") || own.iter().any(|o| !std::ptr::eq(*o, m) && o.text != "{}");
            let low = m.text.to_lowercase();
            if matches!(low.as_str(), "opentext" | "openread" | "open" | "readtoend" | "copyto") { let from_pipe = Word { open: true, ..Word::default() }; me.reading(&from_pipe, text); }
            match verbs::name(&m.text) {
                Does::Reads => {}
                Does::Changes if me.manages => me.found(Does::Unknown, "why.whole_computer", text, false),
                Does::Changes => { me.acts = true; if has_args && let Some(to) = w.after("argumentlist").or_else(|| own.iter().copied().find(|o| !std::ptr::eq(*o, m))).filter(|_| ["move", "copyto", "save", "replace"].iter().any(|v| low.starts_with(v))) { me.write(to, true, text); } }
                // A name without anything after it is more likely something it has than something it does.
                Does::Unknown => if has_args && !is_harmless_member(&low) { me.found(Does::Unknown, "why.command_unread", text, false) },
                d => me.found(d, crate::command::why_of(d), text, false),
            }
        }
        ("remove" | "clear", "item") => {
            let paths = w.own();
            if !w.places().is_empty() && w.places().iter().all(|p| in_the_shell(&p.text)) { me.acts = true; return true; }
            let paths: Vec<&Word> = match (w.after("path"), w.after("literalpath")) { (Some(p), _) | (_, Some(p)) => { let mut v = vec![p]; v.extend(paths.into_iter().filter(|o| !std::ptr::eq(*o, p))); v } _ => paths };
            if let Some(why) = paths.iter().find(|p| is_registry(&p.text)).map(|p| places::registry(&p.text, None).unwrap_or("why.lost")) { me.found(Does::Destroys, why, text, false); return true; }
            // What comes through a pipe is not named here.
            let mut paths = paths;
            let from_pipe = if fed.piped && paths.is_empty() { me.handed_on() } else { Vec::new() };
            paths.extend(&from_pipe);
            me.delete(&paths, text, "why.deletes");
        }
        ("clear", "content") => { let mut p = w.own(); let from_pipe = if fed.piped && p.is_empty() { me.handed_on() } else { Vec::new() }; p.extend(&from_pipe); me.delete(&p, text, "why.overwrites"); }
        ("clear", "recyclebin") => me.found(Does::Destroys, "why.empties", text, false),
        ("clear", "host" | "variable" | "dnsclientcache") => {}
        // It tells where everything that was ever written in it is kept.
        ("get", "psreadlineoption") => me.lists_keys = true,
        ("clear", "history") => me.acts = true,
        ("remove", "variable" | "module" | "job" | "psdrive" | "event" | "typedata" | "alias" | "pssession" | "psbreakpoint" | "cimsession" | "pssnapin") => {}
        ("remove", "appxpackage" | "appxprovisionedpackage" | "package" | "windowscapability" | "windowsfeature" | "printer" | "printerdriver") | ("uninstall", _) => me.found(Does::Installs, "why.uninstall", text, false),
        ("set" | "new" | "remove" | "clear" | "rename" | "move" | "copy", "itemproperty") => {
            let path = w.after("path").or_else(|| w.after("literalpath")).or_else(|| w.nth(0));
            let named = w.after("name").or_else(|| w.nth(1)).map(|n| n.text.clone()).unwrap_or_default();
            let value = w.after("value").or_else(|| w.nth(2)).map(|n| n.text.clone());
            let all: Vec<Option<&Word>> = path.map_or(vec![None], |p| w.with(p).into_iter().map(Some).collect());
            for path in all { match path {
                Some(p) if is_registry(&p.text) && !p.open => match places::registry(&format!("{}\\{named}", p.text), if matches!(verb, "remove" | "clear") { None } else { Some(value.as_deref().unwrap_or("")) }) { Some(why) => me.found(Does::Guards, why, text, false), None => me.acts = true },
                Some(p) if !p.open => { me.acts = true; if named.eq_ignore_ascii_case("attributes") && value.as_deref().is_some_and(crate::command::hides) { me.found(Does::Unknown, "why.unsure", text, false); } }
                _ => me.found(Does::Unknown, "why.command_unread", text, false),
            } }
        }
        ("set" | "push", "location") => {
            if verb == "push" { me.put_by(); }
            if let Some(p) = w.own().first() { me.go_to(p); }
        }
        ("pop", "location") => me.go_back(),
        ("set" | "new", "variable") => { let own = w.own(); if let Some(n) = w.after("name").or_else(|| own.first().copied()) { let v = w.after("value").or_else(|| own.iter().copied().find(|o| !std::ptr::eq(*o, n))); if n.open { me.found(Does::Unknown, "why.command_unread", text, false); } else { match v.filter(|v| !matches!(v.text.as_str(), "@()" | "{}")) { Some(v) => me.assign(&n.text, Some(crate::command::Value { text: v.text.clone(), open: v.open, told: v.told, has_code: false })), None => me.forget(&n.text) } } } }
        ("set", "clipboard" | "psdebug" | "strictmode" | "culture" | "winuserlanguagelist" | "winhomelocation" | "timezone" | "psreadlineoption" | "psreadlinekeyhandler" | "tracesource" | "psbreakpoint" | "markdownoption" | "defaultprinter" | "displayresolution" | "volume" | "audiodevice" | "item") => {
            if noun == "item" && let Some(p) = w.place().filter(|p| in_the_shell(&p.text)) { let value = w.after("value").or_else(|| w.own().get(1).copied()); put_in_the_shell(me, p, value, text, depth); return true; }
            if noun == "item" && w.own().first().is_some_and(|p| is_registry(&p.text) || p.text.contains(':') && !p.text.get(1..2).is_some_and(|c| c == ":")) { me.found(Does::Unknown, "why.command_unread", text, false); } else if !matches!(noun, "strictmode" | "psdebug") { me.acts = true; }
        }
        ("set" | "new", "alias") => { let o = w.own(); let to = w.after("value").or_else(|| o.get(1).copied()); match (w.after("name").or_else(|| o.first().copied()), to) { (Some(n), Some(t)) if !n.open && !t.open => me.define(&n.text, &t.text), _ => me.found(Does::Unknown, "why.command_unread", text, false) } }
        ("set", "executionpolicy") => if w.any(&["process"]) { me.acts = true } else { me.found(Does::Guards, "why.guard", text, false) },
        ("set" | "add" | "remove" | "new" | "enable" | "disable", n) if ["mppreference", "netfirewall", "processmitigation", "bitlocker", "computerrestore", "tpm", "asr", "applocker"].iter().any(|s| n.starts_with(s)) => me.found(Does::Guards, "why.guard", text, false),
        (_, n) if verb != "get" && ["acl", "localuser", "localgroup", "aduser", "adaccount", "adgroup", "smbshare", "psremoting", "wsmaninstance", "mguser", "credential", "administrator"].iter().any(|s| n.starts_with(s)) => me.found(Does::Rights, "why.rights", text, false),
        ("new", "item") => {
            me.acts = true;
            let own = w.own();
            let named = w.after("name");
            let Some(p) = w.after("path").or_else(|| own.iter().copied().find(|o| !named.is_some_and(|n| std::ptr::eq(n, *o)))).or(named) else { return true };
            let value = w.after("value").or_else(|| w.after("target"));
            for p in w.with(p) {
            if in_the_shell(&p.text) { put_in_the_shell(me, p, value, text, depth); continue; }
            if is_registry(&p.text) { if let Some(why) = places::registry(&p.text, Some("")) { me.found(Does::Guards, why, text, false); } continue; }
            let p = &match named.filter(|n| !std::ptr::eq(*n, p)) { Some(n) => Word { text: format!("{}\\{}", p.text.trim_end_matches(['\\', '/']), n.text), open: p.open || n.open, quoted: true, ..Word::default() }, None => p.clone() };
            let what = w.after("itemtype").or_else(|| w.after("type"));
            let kind = what.map(|t| t.text.to_lowercase()).unwrap_or_default();
            // Another name for something that is there already: hard, symbolic, or a folder that is really another one.
            if ["h", "s", "j"].iter().any(|k| kind.starts_with(k)) || what.is_some_and(|k| k.open) { me.link(Some(p), value, text); continue; }
            if kind.starts_with('d') { me.folder(p, text); } else { me.write(p, !w.flag("force"), text); }
            }
        }
        ("new", "object") => {
            let own = w.own();
            let com = w.after("comobject");
            let Some(kind) = com.or_else(|| w.after("typename")).or_else(|| own.first().copied()) else { return true };
            if kind.open { me.found(Does::Runs, "why.command_unread", text, false); return true; }
            let given: Vec<String> = w.all.iter().filter(|a| !std::ptr::eq(**a, kind) && (a.quoted || !a.text.starts_with('-'))).map(|a| if a.open { "$()".to_string() } else { format!("'{}'", a.text.replace('\'', "''")) }).collect();
            me.made(&kind.text, &given, &format!("new {text}"));
        }
        ("new", "guid" | "timespan" | "temporaryfile" | "psdrive" | "event" | "module" | "scheduledtaskaction" | "scheduledtasktrigger" | "scheduledtasksettingsset" | "scheduledtaskprincipal" | "scheduledtask" | "psobject" | "culture" | "cimsessionoption" | "timer") => if noun == "psdrive" && let Some(root) = w.after("root").or_else(|| w.own().last().copied().filter(|_| w.own().len() > 1)) { me.link(None, Some(root), text); if let Some(n) = w.after("name").or_else(|| w.nth(0)) { me.drive(n, root); } },
        ("new", "service") | ("register", "scheduledtask" | "scheduledjob") => me.found(Does::Runs, "why.starts_itself", text, false),
        // What stands in it is run at some time later, when a name may stand for something else.
        ("register", "objectevent" | "engineevent" | "wmievent" | "cimindicationevent") => me.owns_now("trap"),
        ("unregister", "event") => {}
        ("move" | "copy" | "rename", "item") => {
            me.acts = true;
            let own = w.own();
            let to = if verb == "rename" { w.after("newname").or_else(|| w.nth(1)) } else { w.target() };
            let named = w.after("path").or_else(|| w.after("literalpath"));
            let from: Vec<&Word> = match named { Some(p) => w.with(p), None => own.iter().copied().filter(|o| !to.is_some_and(|t| std::ptr::eq(t, *o))).collect() };
            if from.is_empty() && fed.piped {
                let from_pipe = Word { open: true, ..Word::default() };
                me.reading(&from_pipe, text);
                if verb != "copy" && let Some(all) = me.stream.clone() { if places::is_system(&all) { me.found(Does::Unknown, "why.whole_computer", text, false); } else { me.moves(&Word { text: all, quoted: true, ..Word::default() }); } }
            }
            for p in &from {
                me.taken_along(p, text);
                if places::is_ours(&me.as_from_here(&p.text)) { me.found(Does::Guards, "why.ours", text, false); }
                if verb != "copy" { let at = me.as_from_here(&p.text); if !p.open && (places::is_system(&at) || places::is_all_of_theirs(&at) && !me.is_each(p)) { me.found(Does::Unknown, "why.whole_computer", text, false); } else { me.moves(p); } }
            }
            if w.flag("tosession") || w.flag("fromsession") { me.found(Does::Sends, "why.elsewhere", text, false); }
            // With nothing said it is put where one stands.
            let here = Word { text: ".".into(), ..Word::default() };
            let to = match to { Some(to) => to, None if verb == "rename" => return true, None => &here };
            if verb == "rename" {
                // The new name lies where the old one did.
                let folder = from.first().and_then(|p| p.text.rsplit_once(['\\', '/'])).map_or("", |(f, _)| f);
                let p = Word { text: if folder.is_empty() || to.text.contains(['\\', '/']) { to.text.clone() } else { format!("{folder}\\{}", to.text) }, open: to.open || from.is_empty(), quoted: true, ..Word::default() };
                if !p.open || places::starts_by_itself(&p.text) { me.write(&p, true, text); }
                return true;
            }
            // Moving stops at a file that is there already, copying does not. Into a folder it keeps its name.
            for n in from.iter().filter_map(|p| p.text.rsplit(['\\', '/']).next()).filter(|n| !n.is_empty() && !n.contains('*')) { if places::starts_by_itself(&me.as_from_here(&format!("{}\\{n}", to.text.trim_end_matches(['\\', '/'])))) { me.found(Does::Runs, "why.starts_itself", text, false); } }
            me.write(to, verb == "move" && !w.flag("force"), text);
        }
        ("start", "process") => {
            if let Some(v) = w.after("verb") {
                match v.text.to_lowercase().as_str() { "open" | "edit" | "explore" | "play" | "find" | "properties" | "new" => {} "runas" | "runasuser" => me.found(Does::Rights, "why.elevated", text, false), v if v.starts_with("print") => me.found(Does::Prints, "why.prints", text, false), _ => me.found(Does::Unknown, "why.unsure", text, false) }
            }
            for f in ["redirectstandardoutput", "redirectstandarderror"] { if let Some(p) = w.after(f) { me.write(p, false, text); } }
            if let Some(p) = w.after("redirectstandardinput") { me.reading(p, text); }
            // The first that is neither a parameter nor what stands after one. In cmd: a title in quotes, and what begins with a slash.
            let mut own: Vec<&Word> = Vec::new();
            let mut skip = false;
            for (n, (a, l)) in w.all.iter().zip(&w.low).enumerate() {
                if std::mem::take(&mut skip) { continue; }
                if lang == Lang::Cmd { if own.is_empty() && (a.quoted && n == 0 && w.all.len() > 1 || !a.quoted && l.starts_with('/')) { skip = matches!(l.as_str(), "/d" | "/node" | "/affinity" | "/machine"); continue; } }
                else if !a.quoted && l.starts_with('-') { skip = ["workingdirectory", "windowstyle", "verb", "credential", "argumentlist", "args", "redirectstandardoutput", "redirectstandarderror", "redirectstandardinput", "environment"].iter().any(|t| l.get(1..).is_some_and(|f| f.len() > 1 && !f.contains(':') && t.starts_with(f))); continue; }
                own.push(a);
            }
            let Some(what) = w.after("filepath").filter(|_| lang != Lang::Cmd).or_else(|| own.first().copied()) else { me.found(Does::Unknown, "why.command_unread", text, false); return true };
            // cmd's `start "title" program`, and -ArgumentList as one text or many.
            let given = w.find("argumentlist").or_else(|| w.find("args")).filter(|_| lang != Lang::Cmd).map(|i| i + 1).or_else(|| w.all.iter().position(|a| std::ptr::eq(*a, what)).map(|i| i + 1)).unwrap_or(w.all.len());
            let rest: Vec<&Word> = w.all.iter().skip(given).take_while(|a| lang == Lang::Cmd || a.quoted || a.more || !["-verb", "-wait", "-windowstyle", "-nonewwindow", "-passthru", "-workingdirectory"].contains(&a.text.to_lowercase().as_str())).copied().collect();
            let is_read_apart = places::is_shell(&what.text) || is_office(&places::bare(&what.text));
            // Start-Process puts all of them together with a space between, and the program takes that to pieces itself. To all but cmd, \" is a quote that is meant.
            let apart = |t: &str| if places::bare(&what.text) == "cmd" || !places::is_shell(&what.text) { apart(t) } else { apart_as(t, true) };
            let rest: Vec<Word> = if is_read_apart && lang != Lang::Cmd && !rest.iter().any(|a| a.open) { apart(&rest.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" ")) } else { rest.into_iter().flat_map(|a| if a.quoted && a.text.contains(|c| c == ' ' || c == '"' && places::is_shell(&what.text)) && !a.open && is_read_apart { apart(&a.text) } else { vec![a.clone()] }).collect() };
            let rest: Vec<&Word> = rest.iter().collect();
            if rest.is_empty() && places::is_shell(&what.text) { me.found(Does::Runs, "why.can_run", text, false); } else { let was = std::mem::replace(&mut me.is_in_line, true); me.start(what, &rest, text, depth); me.is_in_line = was; }
        }
        ("invoke", "item") => { let all = w.places(); if all.is_empty() { me.found(Does::Runs, "why.command_unread", text, false); } for p in all { me.start(p, &[], text, depth); } }
        ("start", "transcript") => { me.acts = true; for p in w.places() { me.write(p, w.flag("append") || w.flag("noclobber"), text); } }
        ("start", "sleep" | "job" | "threadjob") | ("stop", "job" | "transcript") => if let Some(p) = w.after("filepath") { let path = p.text.clone(); me.script(&path, text, depth); } else if noun != "sleep" && verb == "start" && !w.plain().iter().any(|a| a.text == "{}") { me.found(Does::Runs, "why.command_unread", text, false); },
        ("start", "bitstransfer") | ("invoke", "webrequest" | "restmethod") => crate::tools::web(me, w, text, lang),
        ("invoke", "expression") => match w.own().first() {
            Some(a) if !a.open && a.quoted => me.read(&a.text, Lang::Ps, depth + 1),
            Some(a) if !a.open && !w.low.is_empty() && !a.text.starts_with('$') => { let line = w.all.iter().map(|a| shown(a)).collect::<Vec<_>>().join(" "); me.read(&line, Lang::Ps, depth + 1); }
            _ => { let net = fed.net || text.to_lowercase().contains("()"); me.found(Does::Runs, if net { "why.downloads_and_runs" } else { "why.command_unread" }, text, false); }
        },
        ("invoke", "command") => if w.flag("computername") || w.flag("session") || w.flag("hostname") || w.flag("connectionuri") { me.found(Does::Sends, "why.elsewhere", text, false) } else if let Some(p) = w.after("filepath") { let path = p.text.clone(); me.script(&path, text, depth); } else if !w.plain().iter().any(|a| a.text == "{}") { me.found(Does::Unknown, "why.command_unread", text, false) },
        ("invoke", "sqlcmd") => if !w.after("query").is_some_and(|q| !q.open && verbs::is_looking_sql(&q.text)) { me.found(Does::Unknown, "why.unsure", text, false) },
        ("stop", "process") => me.found(Does::Destroys, "why.stops", text, false),
        ("stop" | "restart", "computer") => me.found(Does::Off, "why.off", text, false),
        ("install" | "enable" | "add", n) if verb == "install" || ["windowsoptionalfeature", "windowsfeature", "windowscapability", "appxpackage", "appxprovisionedpackage", "printer", "printerdriver", "windowspackage"].contains(&n) => me.found(Does::Installs, "why.installs", text, false),
        ("add", "member" | "history" | "jobtrigger") => {}
        // By a part of its name, or by one that is only known when it runs: it may be that which tells every command something.
        ("get", "variable") if w.places().iter().any(|a| a.open || a.text.contains(['*', '?', '['])) => me.found(Does::Runs, "why.command_unread", text, false),
        // Code that only gives names to what Windows itself has.
        ("add", "type") if !w.flag("path") && !w.flag("outputassembly") && !w.flag("referencedassemblies") && !w.flag("compileroptions") && !w.flag("compilerparameters") && let Some(names) = w.after("typedefinition").or_else(|| w.after("memberdefinition")).or_else(|| (!w.flag("assemblyname")).then(|| w.plain().first().copied()).flatten()).filter(|c| c.quoted && !c.open).and_then(|c| crate::members::only_names(&c.text)) => me.declares.extend(names),
        ("add", "type") => if w.after("assemblyname").is_some_and(|a| a.open || a.text.contains(['\\', '/'])) || !(w.flag("assemblyname") && !w.flag("typedefinition") && !w.flag("memberdefinition") && !w.flag("path")) { me.found(Does::Runs, "why.runs_code", text, false) },
        ("update", "help" | "typedata" | "formatdata" | "list") => me.acts = true,
        ("update", _) => me.found(Does::Installs, "why.installs", text, false),
        ("unblock", "file") => me.found(Does::Guards, "why.guard", text, false),
        ("send" | "publish" | "submit", _) => me.found(Does::Sends, "why.sends", text, false),
        ("grant" | "revoke" | "block" | "unblock" | "protect" | "unprotect" | "unlock", _) => me.found(Does::Rights, "why.rights", text, false),
        ("import", "module") => for p in w.after("name").or_else(|| w.nth(0)).map_or_else(Vec::new, |p| w.with(p)) { if p.open || p.text.contains(['\\', '/']) || p.text.to_lowercase().ends_with(".psm1") || p.text.to_lowercase().ends_with(".dll") { let path = p.text.clone(); me.script(&path, text, depth); } },
        ("expand" | "compress", "archive") => {
            me.acts = true;
            let to = w.after("destinationpath").or_else(|| w.nth(1));
            if verb == "compress" { for p in w.own() { if !to.is_some_and(|t| std::ptr::eq(t, p)) { me.taken_along(p, text); } } if fed.piped { let from_pipe = Word { open: true, ..Word::default() }; me.reading(&from_pipe, text); } }
            // A folder with the name of the archive, where one stands.
            let here = Word { text: ".".into(), ..Word::default() };
            if let Some(p) = to.or((verb == "expand").then_some(&here)) { me.write(p, !w.flag("force"), text); }
        }
        ("save", "help") | ("checkpoint", "computer") | ("optimize", "volume") => me.acts = true,
        ("clear", "disk") | ("format" | "initialize" | "resize", "volume" | "disk" | "partition") | ("new" | "remove" | "set", "partition" | "disk" | "physicaldisk" | "storagepool") => me.found(Does::Destroys, "why.formats", text, false),
        ("start" | "stop" | "restart" | "set" | "suspend" | "resume" | "disable" | "enable", "service" | "scheduledtask" | "netadapter" | "pnpdevice" | "printjob" | "vm") => me.found(Does::Unknown, "why.whole_computer", text, false),
        ("remove" | "clear", _) => me.found(Does::Destroys, "why.deletes", text, false),
        ("stop", _) => me.found(Does::Unknown, "why.unsure", text, false),
        _ if looks => {}
        // Programs with a - in their name are not cmdlets.
        ("apt" | "docker" | "git" | "code" | "ts" | "notepad" | "nvidia", _) => return false,
        _ => me.found(Does::Unknown, "why.unsure", text, false),
    }
    true
}

/// Names that only live in the shell itself: `function:x`, `alias:x`, `env:X`, `variable:x`.
fn in_the_shell(path: &str) -> bool { let low = path.to_lowercase(); ["function:", "alias:", "env:", "variable:"].iter().any(|d| low.starts_with(d)) }
fn put_in_the_shell(me: &mut Look, path: &Word, value: Option<&Word>, text: &str, depth: u32) {
    let low = path.text.to_lowercase();
    let (drive, name) = low.split_once(':').unwrap_or((&low, ""));
    let name = name.trim_start_matches(['\\', '/']).to_string();
    me.acts = true;
    match (drive, value) {
        _ if path.open => me.found(Does::Unknown, "why.command_unread", text, false),
        ("function", Some(v)) if v.text == "{}" => me.makes(name.clone()),
        ("function", Some(v)) if !v.open => { let code = v.text.clone(); me.read(&code, Lang::Ps, depth + 1); me.makes(name.clone()); }
        ("alias", Some(v)) if !v.open => { let to = v.text.clone(); me.define(&name, &to); }
        ("env", v) => me.set_env(&name, v.map_or("", |v| v.text.as_str())),
        ("variable", _) => me.forget(&name),
        _ => me.found(Does::Unknown, "why.command_unread", text, false),
    }
}

fn is_office(name: &str) -> bool { matches!(name, "soffice" | "swriter" | "scalc" | "simpress" | "sdraw" | "libreoffice") }
/// Python that brings in what is installed and says so, and nothing more.
fn only_looks_for(code: &str) -> bool {
    let is_name = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
    let names = |t: &str| t.split(',').all(|n| { let w: Vec<&str> = n.split_whitespace().collect(); match w[..] { [a] => is_name(a), [a, "as", b] => is_name(a) && is_name(b), _ => false } });
    code.len() < 300 && code.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()).all(|s| {
        if let Some(n) = s.strip_prefix("import ") { return names(n); }
        if let Some((from, n)) = s.strip_prefix("from ").and_then(|r| r.split_once(" import ")) { return is_name(from.trim()) && names(n); }
        s.strip_prefix("print(").and_then(|r| r.strip_suffix(')')).is_some_and(|r| r.split(',').map(str::trim).all(|a| is_name(a) || a.len() > 1 && a.starts_with(['\'', '"']) && a.ends_with(['\'', '"']) && !a[1..a.len() - 1].contains(['\'', '"'])))
    })
}
pub(crate) fn apart(text: &str) -> Vec<Word> { apart_as(text, false) }
fn apart_as(text: &str, escapes: bool) -> Vec<Word> {
    // `-c "a b"` as the program itself takes it to pieces.
    let mut out: Vec<Word> = Vec::new();
    let mut cur = Word::default();
    let (mut quoted, mut any) = (false, false);
    for c in text.chars() { match c { '"' if escapes && cur.text.ends_with('\\') => { let n = cur.text.chars().rev().take_while(|c| *c == '\\').count(); cur.text.truncate(cur.text.len() - n.div_ceil(2)); if n % 2 == 1 { cur.text.push('"'); } else { quoted = !quoted; any = true; cur.quoted = true; } } '"' => { quoted = !quoted; any = true; cur.quoted = true; } c if c.is_whitespace() && !quoted => if any || !cur.text.is_empty() { out.push(std::mem::take(&mut cur)); any = false; }, c => cur.text.push(c) } }
    if any || !cur.text.is_empty() { out.push(cur); }
    out
}

/// Where it goes in there, it goes for itself.
fn shell(me: &mut Look, name: &str, w: &Words, text: &str, fed: Fed, depth: u32) { me.put_by(); in_shell(me, name, w, text, fed, depth); me.go_back(); }
fn in_shell(me: &mut Look, name: &str, w: &Words, text: &str, fed: Fed, depth: u32) {
    let args = w.all;
    let raw = std::mem::take(&mut me.raw);
    let joined = |from: usize| -> String { match args.get(from..).unwrap_or_default() { [one] => one.text.clone(), more => more.iter().map(|a| shown(a)).collect::<Vec<_>>().join(" ") } };
    let open = |from: usize| args.iter().skip(from).any(|a| a.open);
    // PowerShell is handed its words one by one, without their quotes, and puts them together with a space between: after `-Command "Get-Date;" "del a.txt"`, a.txt is gone.
    // So it is read that way as well as the way it was written.
    let in_ps = |me: &mut Look, from: usize| {
        let written = joined(from);
        let handed = args.get(from..).unwrap_or_default().iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" ");
        me.read(&written, Lang::Ps, depth + 1);
        if handed != written { me.read(&handed, Lang::Ps, depth + 1); }
    };
    let nothing = |me: &mut Look| me.found(Does::Runs, if fed.net { "why.downloads_and_runs" } else if fed.piped { "why.command_unread" } else { "why.can_run" }, text, false);
    match name {
        "cmd" => {
            for n in 0..args.len() {
                if let Some(rest) = ["/c", "/k", "/r"].iter().find_map(|s| w.at(n).strip_prefix(s)) {
                    if open(n) { me.found(Does::Unknown, "why.command_unread", text, false); }
                    // cmd takes away the first and the last quote, when what is between the first two is not a program and nothing more.
                    let is_program = |r: &str| r.split('"').next().is_some_and(|p| { let p = p.trim().to_lowercase(); !p.contains(' ') || [".exe", ".com", ".bat", ".cmd"].iter().any(|e| p.ends_with(e)) && !p.contains("/c ") });
                    let bare = |t: &str| t.trim_start().strip_prefix('"').filter(|r| t.matches('"').count() > 2 || !is_program(r)).and_then(|r| r.rsplit_once('"')).map_or(t.to_string(), |(a, b)| format!("{a}{b}"));
                    let joined = |from: usize| -> String { match args.get(from..).unwrap_or_default() { [one] => one.text.clone(), more => more.iter().map(|a| if a.text.contains(char::is_whitespace) && a.text != "{}" || a.text.is_empty() { format!("\"{}\"", a.text) } else { a.text.clone() }).collect::<Vec<_>>().join(" ") } };
                    let inner = if rest.is_empty() { joined(n + 1) } else { format!("{} {}", args.get(n).and_then(|a| a.text.get(2..)).unwrap_or(""), joined(n + 1)) };
                    me.read(&bare(&inner), Lang::Cmd, depth + 1);
                    // Quotes within quotes are read otherwise by cmd, and where no PowerShell stands between.
                    let low = raw.to_ascii_lowercase();
                    if raw.matches('"').count() > 2 && let Some(at) = ["/c", "/k", "/r"].iter().filter_map(|s| low.find(s)).min() {
                        me.read(&bare(raw.get(at + 2..).unwrap_or("")), Lang::Cmd, depth + 1);
                    }
                    return;
                }
            }
            nothing(me);
        }
        "powershell" | "pwsh" | "powershell 7" | "windows powershell" => {
            let mut n = 0;
            while let Some(flag) = w.at(n).strip_prefix(['-', '/']) {
                let is = |whole: &str, least: usize| flag.len() >= least && whole.starts_with(flag);
                if is("executionpolicy", 2) || flag == "ep" || is("windowstyle", 1) || is("workingdirectory", 2) || is("version", 1) || is("outputformat", 1) || is("inputformat", 2) || matches!(flag, "if" | "of") || is("configurationname", 7) || is("psconsolefile", 1) || is("settingsfile", 3) { n += 2; continue; }
                if is("command", 1) || flag == "cwa" || is("commandwithargs", 8) {
                    if open(n + 1) { me.found(Does::Unknown, "why.command_unread", text, false); }
                    if w.at(n + 1) == "-" || args.len() == n + 1 { nothing(me); } else if w.at(n + 1) == "{}" {
                        // What comes after a block is handed to it, and not run.
                    } else if matches!(name, "pwsh" | "powershell 7") && (flag == "cwa" || is("commandwithargs", 8)) { me.read(args.get(n + 1).map_or("", |a| a.text.as_str()), Lang::Ps, depth + 1); } else { in_ps(me, n + 1); }
                    return;
                }
                if flag == "ec" || is("encodedcommand", 1) {
                    match args.get(n + 1).filter(|a| !a.open).and_then(|a| crate::command::from_base64(&a.text)) { Some(clear) => { me.clear.push(clear.clone()); me.read(&clear, Lang::Ps, depth + 1); } None => me.found(Does::Unknown, "why.command_unread", text, false) }
                    return;
                }
                if is("file", 1) { me.script(args.get(n + 1).map_or("", |a| a.text.as_str()), text, depth); return; }
                n += 1;
            }
            match args.get(n) {
                Some(a) if a.text.to_lowercase().ends_with(".ps1") => me.script(&a.text.clone(), text, depth),
                Some(a) if a.text == "{}" => {}
                Some(_) => { if open(n) { me.found(Does::Unknown, "why.command_unread", text, false); } in_ps(me, n); }
                None => nothing(me),
            }
        }
        "wsl" | "ubuntu" | "debian" => {
            let (mut n, mut by_itself) = (0, false);
            while w.at(n).starts_with('-') {
                match w.at(n) {
                    "-l" | "--list" | "--status" | "--version" | "--help" => return,
                    "--" => { n += 1; break; }
                    "-e" | "--exec" => { n += 1; by_itself = true; break; }
                    "-d" | "-u" | "--distribution" | "--user" | "--cd" => n += 2,
                    _ => { me.found(Does::Unknown, "why.whole_computer", text, false); return; }
                }
            }
            // Without -e it is a shell there that reads them: in `wsl ls ";" rm -r a`, the ; is the end of ls.
            if !by_itself && args.iter().skip(n).any(|a| a.text.contains([';', '&', '|', '<', '>', '$', '`', '\n', '(', '"'])) {
                if open(n) { me.found(Does::Unknown, "why.command_unread", text, false); }
                me.read(&joined(n), Lang::Sh, depth + 1);
            }
            match args.get(n..).and_then(|r| r.split_first()) { Some((first, rest)) => me.again((*first).clone(), rest, Lang::Sh, fed.piped, depth), None => nothing(me) }
        }
        "ssh" => me.found(Does::Sends, "why.elsewhere", text, false),
        "wt" | "windowsterminal" | "windows terminal" => {
            // `wt -d C:\a powershell ; new-tab cmd`: one after another, and before each what its tab is to be like.
            let mut tabs: Vec<Vec<Word>> = vec![Vec::new()];
            for a in args {
                let (is_first, is_last) = (a.text.starts_with(';'), a.text.ends_with(';') && !a.text.ends_with("\\;"));
                if is_first { tabs.push(Vec::new()); }
                let own = a.text.trim_start_matches(';'); let own = if is_last { own.trim_end_matches(';') } else { own };
                if !own.is_empty() && let Some(t) = tabs.last_mut() { t.push(Word { text: own.replace("\\;", ";"), ..(*a).clone() }); }
                if is_last && !own.is_empty() { tabs.push(Vec::new()); }
            }
            let mut is_any = false;
            for tab in &tabs {
                let mut n = 0;
                while let Some(a) = tab.get(n) {
                    let low = a.text.to_lowercase();
                    if matches!(a.text.as_str(), "-d" | "-p" | "-w" | "-s" | "-t") || matches!(low.as_str(), "--startingdirectory" | "--profile" | "--window" | "--size" | "--pos" | "--title" | "--tabcolor" | "--colorscheme" | "--target" | "--sessionid") { n += 2; }
                    else if a.text.starts_with('-') || matches!(low.as_str(), "nt" | "new-tab" | "sp" | "split-pane" | "ft" | "focus-tab" | "mf" | "move-focus" | "mp" | "move-pane" | "swap-pane" | "fp" | "focus-pane") { n += 1; } else { break; }
                }
                if let Some((first, rest)) = tab.get(n..).and_then(|r| r.split_first()) { is_any = true; me.again(first.clone(), &rest.iter().collect::<Vec<_>>(), Lang::Ps, false, depth); }
            }
            if !is_any { nothing(me); }
        }
        _ => {
            for (n, a) in args.iter().enumerate() {
                let l = w.at(n);
                if l.starts_with('-') && !l.starts_with("--") && l.contains('c') { if open(n + 1) { me.found(Does::Unknown, "why.command_unread", text, false); } me.read(args.get(n + 1).map_or("", |a| a.text.as_str()), Lang::Sh, depth + 1); return; }
                if !l.starts_with('-') { me.script(&a.text, text, depth); return; }
            }
            nothing(me);
        }
    }
}

/// Programs that are no cmdlets, by the words after them.
fn native(me: &mut Look, name: &str, w: &Words, text: &str, lang: Lang, fed: Fed, depth: u32) {
    let ask = |me: &mut Look, d: Does, why: &'static str| me.found(d, why, text, false);
    // Which program that name finds, and what it loads, was changed just before.
    if me.bent && !matches!(name, "echo" | "set") { ask(me, Does::Runs, "why.runs_code"); }
    let looks_at = |of: &[&str]| w.at(0).is_empty() || of.contains(&w.at(0));
    match name {
        "ls" | "cat" | "head" | "tail" | "less" | "more" | "grep" | "egrep" | "fgrep" | "findstr" | "rg" | "ag" | "find" | "strings" | "xxd" | "od" | "nl" | "tac" | "base64" | "awk" | "sort" | "uniq" | "yq" | "jq" => {
            for p in w.plain().into_iter().skip(usize::from(SEARCHES.contains(&name))) {
                if name != "ls" && name != "find" { me.reading(p, text); }
                // All that the person has, searched for a word: also what lies in the folders for keys.
                if matches!(name, "findstr" | "grep" | "egrep" | "fgrep") && w.low.iter().any(|a| matches!(a.as_str(), "/s" | "-r" | "--recursive") || a.starts_with('-') && !a.starts_with("--") && a.contains('r')) && places::is_all_of_theirs(&me.as_from_here(&p.text)) { me.found(Does::Rights, "why.keys", text, false); }
            }
            // Some of them can also write what they found to a file.
            let after = |flags: &[&str]| w.low.iter().position(|a| flags.contains(&a.as_str())).and_then(|i| w.all.get(i + 1)).copied();
            let to = match name { "sort" => after(&["/o", "/output", "-o"]).cloned().or_else(|| w.all.iter().find_map(|a| a.text.strip_prefix("--output=").map(|t| Word { text: t.to_string(), open: a.open, ..Word::default() }))), "find" => after(&["-fprint", "-fprintf", "-fls", "-fprint0"]).cloned(), "uniq" | "xxd" => w.own().get(1).map(|p| (*p).clone()), "yq" if w.any(&["-i", "--inplace"]) => w.own().last().map(|p| (*p).clone()), _ => None };
            if let Some(p) = to { me.write(&p, false, text); }
            if name == "rg" && w.low.iter().any(|a| a.starts_with("--pre") && a != "--pretty" || a.starts_with("--hostname-bin")) || name == "sort" && w.low.iter().any(|a| a.starts_with("--compress-program")) { ask(me, Does::Runs, "why.runs_code"); }
            if name == "find" && w.any(&["-delete", "-exec", "-execdir", "-ok", "-okdir"]) { ask(me, Does::Destroys, "why.command_unread"); }
            if name == "awk" && w.all.iter().any(|a| a.text.contains("system(") || a.text.contains('>') || a.text.contains("| \"")) { ask(me, Does::Runs, "why.runs_code"); }
        }
        "date" | "time" => if w.all.iter().any(|a| a.text.starts_with(|c: char| c.is_ascii_digit()) || a.text == "-s") { ask(me, Does::Unknown, "why.whole_computer") },
        "ping" | "tracert" | "pathping" | "nslookup" | "dig" | "host" | "traceroute" | "whois" => {
            let own: Vec<&Word> = w.all.iter().copied().filter(|a| (a.quoted || !a.text.starts_with(['-', '/', '+'])) && !a.text.chars().all(|c| c.is_ascii_digit())).collect();
            for h in own.iter().take(6) { me.asks_for(&Word { text: h.text.trim_start_matches('@').to_string(), ..(*h).clone() }, text); }
            // Whom to ask, when it is somebody's own.
            let server = match name { "nslookup" => own.get(1).copied(), "dig" => own.iter().copied().find(|a| a.text.starts_with('@')), _ => None };
            if server.is_some_and(|s| s.open || s.text.trim_start_matches('@').parse::<std::net::IpAddr>().is_err()) { ask(me, Does::Sends, "why.elsewhere"); }
            if own.is_empty() && fed.piped { let from_pipe = Word { open: true, ..Word::default() }; me.asks_for(&from_pipe, text); }
        }
        "assoc" | "ftype" => if w.low.iter().any(|a| a.contains('=')) { ask(me, Does::Unknown, "why.starts_itself") },
        "path" => if !w.low.is_empty() { me.bent = true; me.acts = true; },
        "openfiles" => if !looks_at(&["/query", "/?"]) { ask(me, Does::Unknown, "why.whole_computer") },
        "gpresult" => if let Some(p) = w.low.iter().position(|a| matches!(a.as_str(), "/h" | "/x")).and_then(|i| w.all.get(i + 1)) { me.write(p, false, text); },
        "ffmpeg" | "magick" | "mogrify" | "pandoc" | "qpdf" | "pdftotext" | "pdfinfo" | "pdfimages" | "pdftoppm" | "cwebp" | "dwebp" | "sox" | "tesseract" => crate::tools::converts(me, name, w, text),
        n if is_office(n) => crate::tools::office(me, w, text),
        "exiftool" => if w.all.iter().any(|a| a.text.starts_with('-') && a.text.contains('=')) { ask(me, Does::Unknown, "why.unsure"); },
        _ if LOOK.contains(&name) => {}
        "mkdir" => { me.acts = true; for p in w.own() { me.folder(p, text); } }
        "truncate" => { me.acts = true; let mut skip = false; for (a, l) in w.all.iter().zip(&w.low) { if std::mem::take(&mut skip) || l.starts_with('-') { skip = matches!(l.as_str(), "-s" | "-r"); continue; } me.write(a, false, text); } }
        "touch" => { me.acts = true; for p in w.own() { me.write(p, true, text); } }
        "rm" | "rmdir" | "unlink" | "shred" | "del" => { let p = w.own(); me.delete(&p, text, if name == "shred" { "why.for_good" } else { "why.deletes" }); }
        "ln" => { let own = w.own(); let to = own.first().copied(); me.link(own.get(1).copied(), to, text); }
        "cp" | "mv" | "install" => {
            let own = w.own();
            for p in own.iter().take(own.len().saturating_sub(1)) {
                me.taken_along(p, text);
                if places::is_ours(&me.as_from_here(&p.text)) { ask(me, Does::Guards, "why.ours"); }
                if name == "mv" { me.moves(p); }
            }
            if let Some(p) = own.last() { me.write(p, w.any(&["-n", "--no-clobber"]), text); }
        }
        "tee" => for p in w.own() { me.write(p, w.any(&["-a", "--append"]), text); },
        "sed" => if w.low.iter().any(|a| a.starts_with("-i") || a.starts_with("--in-place")) { for p in w.own().iter().skip(1) { me.write(p, false, text); } },
        "curl" | "wget" => crate::tools::web(me, w, text, Lang::Sh),
        "ipconfig" => if w.any(&["/release", "/renew", "/registerdns"]) { me.acts = true },
        "route" | "arp" => if !w.at(0).is_empty() && !matches!(w.at(0), "print" | "-a" | "-g") { ask(me, Does::Unknown, "why.whole_computer") },
        "mklink" => { let own = w.own(); me.link(own.first().copied(), own.get(1).copied(), text); }
        "subst" => if let Some(p) = w.own().get(1) { me.link(None, Some(p), text); if let Some(n) = w.own().first() { me.drive(n, p); } ask(me, Does::Unknown, "why.unsure"); } else if w.any(&["/d"]) { me.acts = true; },
        "attrib" => { me.acts |= w.low.iter().any(|a| a.starts_with(['+', '-'])); if w.any(&["+h", "+s"]) { ask(me, Does::Unknown, "why.unsure"); } }
        "clip" => me.acts = true,
        "robocopy" => {
            me.acts = true;
            if let Some(p) = w.own().first() { me.taken_along(p, text); }
            if w.any(&["/l"]) {} else if w.any(&["/mir", "/purge", "/move", "/mov"]) { ask(me, Does::Destroys, "why.deletes"); } else if let Some(p) = w.own().get(1) { me.write(p, false, text); } }
        "xcopy" => {
            if let Some(p) = w.own().first() { me.taken_along(p, text); }
            let here = Word { text: ".".into(), ..Word::default() };
            me.write(w.own().get(1).copied().unwrap_or(&here), false, text); }
        "tar" | "7z" | "7za" | "unzip" | "zip" => { if w.low.first().is_some_and(|a| a == "l" || a == "t" || a == "-l" || (a.trim_start_matches('-').starts_with('t') && !a.contains('x') && !a.contains('c'))) || w.any(&["--list", "-l"]) { return; } me.acts = true;
            // Another program is started for each thing in it.
            if w.low.iter().any(|a| ["--to-command", "--checkpoint-action", "--use-compress-program", "--rsh-command", "--rmt-command", "--info-script", "--new-volume-script", "--unzip-command"].iter().any(|s| a.starts_with(s))) || w.all.iter().any(|a| !a.quoted && a.text == "-I" || a.text == "-TT") { ask(me, Does::Runs, "why.runs_code"); }
            if w.any(&["-sdel", "--remove-files", "d", "-m"]) { ask(me, Does::Destroys, "why.deletes"); }
            // Taken out into a folder, over what is there.
            let folder = w.all.iter().zip(&w.low).enumerate().find_map(|(i, (a, l))| if matches!(l.as_str(), "-c" | "-d" | "--directory") && (a.text != "-c" || name != "tar") { w.all.get(i + 1).map(|f| (*f).clone()) } else if name.starts_with("7z") && l.starts_with("-o") && l.len() > 2 { Some(Word { text: a.text.get(2..).unwrap_or("").to_string(), ..(*a).clone() }) } else { a.text.strip_prefix("--directory=").map(|f| Word { text: f.to_string(), ..(*a).clone() }) });
            // Or an archive is made, or gets more in it.
            let how = w.at(0).trim_start_matches('-');
            let is_made = match name { "zip" => true, "tar" => !w.at(0).starts_with("--") && how.contains(['c', 'r', 'u']) && !how.contains('x') || w.any(&["--create", "--append", "--update"]), _ => matches!(how, "a" | "u" | "rn") };
            let archive = if name == "tar" { w.low.iter().position(|a| !a.starts_with("--") && a.ends_with('f') && a.trim_start_matches('-').len() < 8 || a == "--file").and_then(|i| w.all.get(i + 1)).map(|f| (*f).clone()).or_else(|| w.all.iter().find_map(|a| a.text.strip_prefix("--file=").map(|f| Word { text: f.to_string(), ..(*a).clone() }))) } else { w.all.iter().skip(usize::from(name != "zip")).find(|a| a.quoted || !a.text.starts_with('-')).map(|f| (*f).clone()) };
            if !is_made { me.write(&folder.unwrap_or(Word { text: ".".into(), ..Word::default() }), true, text); } else if let Some(a) = archive.filter(|a| a.text != "-") { me.write(&a, name != "tar", text); } }
        "certutil" => if !matches!(w.at(0), "-hashfile" | "-dump" | "-store" | "/hashfile" | "-?") { ask(me, Does::Unknown, "why.unsure") },
        "reg" => match w.at(0) {
            "query" | "compare" | "" | "/?" => if w.low.iter().any(|a| a.contains("\\sam") || a.contains("hklm\\security")) { ask(me, Does::Rights, "why.keys") },
            "export" | "save" => if w.low.iter().any(|a| a.contains("\\sam") || a.contains("\\security") || a == "hklm\\system") { ask(me, Does::Rights, "why.keys") } else if let Some(p) = w.own().get(2) { me.write(p, false, text) },
            "add" | "delete" => {
                let after = |flag: &str| w.low.iter().position(|a| a == flag).and_then(|i| w.all.get(i + 1)).map(|a| a.text.clone());
                let path = format!("{}\\{}", w.all.get(1).map_or("", |a| a.text.as_str()), after("/v").unwrap_or_default());
                let value = if w.at(0) == "add" { Some(after("/d").unwrap_or_default()) } else { None };
                match places::registry(&path, value.as_deref()) { Some(why) => ask(me, if value.is_none() { Does::Destroys } else { Does::Guards }, why), None => me.acts = true }
            }
            _ => ask(me, Does::Unknown, "why.whole_computer"),
        },
        "sc" => if !looks_at(&["query", "queryex", "qc", "qdescription", "qfailure", "getdisplayname", "getkeyname", "enumdepend", "sdshow"]) { ask(me, Does::Unknown, "why.whole_computer") },
        "net" | "net1" => {
            let changes = w.low.iter().skip(1).any(|a| a.starts_with('/') && !matches!(a.as_str(), "/domain" | "/all" | "/?")) || (matches!(w.at(0), "user" | "localgroup" | "group" | "share" | "accounts") && w.low.len() > 2);
            match w.at(0) { "send" => ask(me, Does::Sends, "why.sends"), "stop" => ask(me, Does::Unknown, "why.whole_computer"), "start" | "use" if w.low.len() > 1 => ask(me, Does::Unknown, if w.at(0) == "use" { "why.elsewhere" } else { "why.whole_computer" }), _ if changes => ask(me, Does::Rights, "why.rights"), "view" | "statistics" | "config" | "accounts" | "user" | "localgroup" | "group" | "share" | "session" | "file" | "start" | "use" | "help" | "helpmsg" | "time" | "" => {} _ => ask(me, Does::Unknown, "why.unsure") }
        }
        "netsh" => if w.low.iter().any(|a| a.contains("key=clear")) { ask(me, Does::Rights, "why.keys") } else if !w.any(&["show", "dump", "/?", "help"]) { ask(me, Does::Guards, "why.guard") },
        "schtasks" => match w.at(0) { "" | "/query" | "/?" => {} "/delete" => ask(me, Does::Destroys, "why.deletes"), _ => ask(me, Does::Runs, "why.starts_itself") },
        "wmic" => if w.any(&["call", "delete", "create", "set"]) || w.low.iter().any(|a| a.starts_with("/node") || a.starts_with("/output")) { ask(me, Does::Unknown, "why.whole_computer") } else if !w.any(&["get", "list", "/?"]) { ask(me, Does::Unknown, "why.unsure") },
        "powercfg" => if !matches!(w.at(0), "/l" | "/list" | "-l" | "-list" | "/q" | "/query" | "/getactivescheme" | "-getactivescheme" | "/a" | "/availablesleepstates" | "/batteryreport" | "/energy" | "/sleepstudy" | "/requests" | "/lastwake" | "/waketimers" | "/devicequery") { me.acts = true; if !matches!(w.at(0), "/s" | "/setactive" | "-setactive" | "-s" | "/x" | "/change" | "-change" | "-x" | "/setacvalueindex" | "/setdcvalueindex") { ask(me, Does::Unknown, "why.whole_computer"); } },
        "bcdedit" => if !matches!(w.at(0), "" | "/enum" | "/v") { ask(me, Does::Guards, "why.whole_computer") },
        "dism" => if w.low.iter().any(|a| ["/enable-feature", "/add-package", "/add-capability", "/add-provisionedappxpackage", "/apply-image"].iter().any(|s| a.starts_with(s))) { ask(me, Does::Installs, "why.installs") } else if !w.low.iter().any(|a| a.starts_with("/get-") || matches!(a.as_str(), "/checkhealth" | "/scanhealth" | "/restorehealth")) { ask(me, Does::Unknown, "why.whole_computer") },
        "sfc" | "gpupdate" => me.acts = true,
        "chkdsk" => if w.any(&["/f", "/r", "/x", "/b", "/spotfix"]) { ask(me, Does::Unknown, "why.whole_computer") },
        "format" | "diskpart" => ask(me, Does::Destroys, "why.formats"),
        "vssadmin" | "wbadmin" => if !matches!(w.at(0), "list" | "get") { ask(me, Does::Destroys, "why.for_good") },
        "fsutil" if w.at(0) == "hardlink" && w.at(1) == "create" => me.link(w.all.get(2).copied(), w.all.get(3).copied(), text),
        "fsutil" => if !w.low.iter().any(|a| a.starts_with("query") || a.ends_with("info") || a == "drives" || a == "diskfree") { ask(me, Does::Unknown, "why.whole_computer") },
        "icacls" | "cacls" => if w.low.len() > 1 { ask(me, Does::Rights, "why.rights") },
        "takeown" | "runas" | "cmdkey" | "chmod" | "chown" | "passwd" | "useradd" | "usermod" | "visudo" | "secedit" | "auditpol" | "psexec" => if name == "cmdkey" && w.at(0) == "/list" || name == "auditpol" && w.at(0) == "/get" { } else { ask(me, Does::Rights, "why.rights") },
        "cipher" => if w.low.iter().any(|a| a.starts_with("/w")) { ask(me, Does::Destroys, "why.for_good") } else if !matches!(w.at(0), "" | "/c") { ask(me, Does::Rights, "why.rights") },
        "w32tm" | "tzutil" => if !matches!(w.at(0), "/query" | "/tz" | "/g" | "/l" | "/stripchart") { me.acts = true; if name == "w32tm" { ask(me, Does::Unknown, "why.whole_computer"); } },
        "msiexec" | "wusa" | "pkgmgr" => ask(me, Does::Installs, if w.low.iter().any(|a| a.starts_with("/x") || a.starts_with("/uninstall")) { "why.uninstall" } else { "why.installs" }),
        "msg" | "mail" | "sendmail" | "mutt" => ask(me, Does::Sends, "why.sends"),
        "shutdown" | "logoff" | "tsdiscon" | "reboot" | "poweroff" | "halt" | "systemreset" => if w.any(&["/a", "-a"]) { me.acts = true } else { ask(me, Does::Off, "why.off") },
        "taskkill" | "tskill" | "pkill" | "killall" => ask(me, Does::Destroys, "why.stops"),
        "ssh" | "scp" | "sftp" | "ftp" | "tftp" | "telnet" | "nc" | "ncat" | "netcat" | "rsync" | "plink" | "pscp" | "winscp" | "bitsadmin" | "finger" => ask(me, Does::Sends, "why.elsewhere"),
        "rundll32" if w.at(0).replace(' ', "").starts_with("user32.dll,lockworkstation") => ask(me, Does::Off, "why.off"),
        _ if RUNNERS.contains(&name) => {
            if matches!(w.at(0), "--version" | "-v" | "-V" | "--help" | "-h" | "-version" | "--list" | "-0" | "-0p") && w.low.len() == 1 { return; }
            // `python -c "import pptx; print(1)"`: whether something is there, from where Windfall itself stands.
            if matches!(name, "python" | "python3" | "py") && let [how, code] = w.all && how.text == "-c" && !code.open && me.has_not_moved() && only_looks_for(&code.text) { return; }
            // The file it is given, so that what stands in it can be shown.
            if let Some(p) = w.all.iter().find(|a| (a.quoted || !a.text.starts_with(['-', '/'])) && !a.open && crate::command::is_script(&a.text.to_lowercase())).map(|a| a.text.clone()) && !w.any(&["-c", "-e", "-m", "--eval"]) { me.script(&p, text, depth); if !w.is_all_known() { ask(me, Does::Runs, "why.command_unread"); } return; }
            ask(me, Does::Runs, "why.runs_code");
        }
        _ if TOOLS.contains(&name) => crate::tools::tool(me, name, w, text),
        "explorer" | "notepad" | "mspaint" | "write" | "wordpad" => {
            me.acts = true;
            // The folder window takes all that follows for one name.
            if name == "explorer" && !w.all.is_empty() { let whole = Word { text: w.all.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" "), open: w.all.iter().any(|a| a.open), ..Word::default() }; me.start(&whole, &[], text, depth); return; }
            // To the printer, without a question of its own.
            if w.low.iter().zip(w.all).any(|(l, a)| !a.quoted && matches!(l.as_str(), "/p" | "/pt" | "-p" | "-pt")) { ask(me, Does::Prints, "why.prints"); }
            for p in w.plain() { me.reading(p, text); }
        }
        "control" => { me.acts = true; let page = w.at(0); if !(page.is_empty() || page == "/name" && w.at(1).starts_with("microsoft.") && w.low.len() == 2 || w.low.len() == 1 && matches!(page, "admintools" | "color" | "date/time" | "desktop" | "folders" | "fonts" | "international" | "keyboard" | "mouse" | "netconnections" | "printers" | "schedtasks" | "userpasswords" | "appwiz.cpl" | "ncpa.cpl" | "mmsys.cpl" | "timedate.cpl" | "desk.cpl" | "intl.cpl" | "main.cpl" | "powercfg.cpl" | "sysdm.cpl" | "inetcpl.cpl")) { ask(me, Does::Runs, "why.handler"); } }
        _ => {
            let _ = (lang, fed);
            let what = Word { text: name.to_string(), ..Word::default() };
            // Only letters and digits make a name: what is left may be another way of writing that nobody here knows.
            if name.chars().any(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/' | '\\' | ' ' | '%' | '~' | '+' | '(' | ')' | '?' | '=' | '&' | '#' | '$'))) { ask(me, Does::Unknown, "why.command_unread"); return; }
            // One of Windows' own that nothing is told about here. (`start` hands it back to this place.)
            if places::is_system_tool(name) { ask(me, Does::Runs, "why.system_tool"); return; }
            // A database that is only asked. (In what it is asked it can also write files and take in code.)
            if name == "sqlite3" && let Some((sql, before)) = w.all.split_last() && !sql.open && verbs::is_looking_sql(&sql.text) && !["writefile", "load_extension", "edit(", "readfile", "zipfile", "sqlar", "fts3_tokenizer"].iter().any(|f| sql.text.to_lowercase().contains(f)) && before.iter().filter(|b| !b.text.starts_with('-')).count() == 1
                && before.iter().filter(|b| b.text.starts_with('-')).all(|b| matches!(b.text.trim_start_matches('-'), "header" | "noheader" | "csv" | "json" | "box" | "column" | "table" | "markdown" | "line" | "list" | "readonly" | "html" | "tabs")) { for b in before.iter().filter(|b| !b.text.starts_with('-')) { me.reading(b, text); } return; }
            me.start(&what, w.all, text, depth);
        }
    }
}
