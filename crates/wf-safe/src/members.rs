//! What is called on things: `[IO.File]::Delete('x')`, `$mail.Send()`, and which things are more than something in memory as soon as they are made.

use crate::command::{Look, Word, apart_at, why_of, writes_a_file};
use crate::places;
use crate::verbs::{self, Does};

/// They count, turn and compare, and leave everything as it was.
const PURE: &[&str] = &["math", "datetime", "datetimeoffset", "timespan", "string", "convert", "guid", "io.path", "regex", "text.regularexpressions.regex", "int", "int16", "int32", "int64", "long", "byte", "double", "single", "decimal", "float", "char", "bool", "boolean", "uri", "version", "bitconverter", "array", "linq.enumerable", "cultureinfo",
    "globalization.cultureinfo", "text.encoding", "net.webutility", "web.httputility", "enum", "console", "timezoneinfo", "random", "xml", "xml.xmlconvert", "io.driveinfo", "biginteger", "bigint", "numerics.biginteger", "diagnostics.stopwatch", "security.principal.windowsidentity", "security.principal.windowsprincipal", "hashtable", "pscustomobject", "psobject", "ipaddress",
    "net.ipaddress", "globalization.isoweek", "gc", "mailaddress", "net.mail.mailaddress", "type", "object", "nullable", "tuple", "stringcomparer", "stringcomparison", "text.stringbuilder", "io.memorystream", "io.stringreader", "threading.thread", "threading.tasks.task", "drawing.color", "drawing.colortranslator", "drawing.rectangle", "drawing.rectanglef", "drawing.point", "drawing.pointf", "drawing.size", "drawing.sizef", "drawing.imaging.imagecodecinfo", "drawing.imaging.encoder", "drawing.imaging.imageformat", "management.automation.wildcardpattern", "management.automation.language.parser", "management.automation.psserializer", "windows.forms.messagebox"];

/// Services, devices, disks and what else Windows tells of itself, where a change is one for the whole computer.
pub(crate) fn is_of_windows(code: &str) -> bool {
    let low = code.to_lowercase();
    ["get-service", "gsv ", "get-wmiobject", "gwmi ", "get-ciminstance", "gcim ", "servicecontroller", "[wmi", "[adsi", "managementobject", "managementclass", "get-netadapter", "get-pnpdevice", "get-disk", "get-partition", "get-localuser"].iter().any(|w| low.contains(w)) && !low.contains('|')
}

impl Look {
    /// What stands between its brackets is judged by who found it.
    pub fn call(&mut self, on: &str, args: &str) {
        // 1.5*(a+b) and $x.Width/(…): a sum, and nobody is called. In 640/[Math]::Max(…) it is only what comes last.
        let is_sum = |t: &str| t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '$' | '[' | '(')) && t.ends_with(['+', '-', '*', '/', '%']) && t.chars().all(|c| c.is_alphanumeric() || matches!(c, '$' | '.' | '_' | '[' | ']' | '(' | ')' | '+' | '-' | '*' | '/' | '%'));
        if is_sum(on) { return; }
        let on = called_on(on);
        let fixed = on.rfind("::");
        let (from, member) = match (fixed, on.rfind('.')) { (Some(i), dot) if dot.is_none_or(|d| d < i) => (on.get(..i).unwrap_or(""), on.get(i + 2..).unwrap_or("")), (_, Some(i)) => (on.get(..i).unwrap_or(""), on.get(i + 1..).unwrap_or("")), _ => return };
        let whole = wf_base::text::cut(&format!("{on}({args})"), 600);
        // $x.('a' + 'b') is a property. Only when it is called it does something, and nobody can tell what.
        if member.is_empty() && !on.contains("::") { return; }
        if member.is_empty() || !member.chars().all(|c| c.is_alphanumeric() || c == '_') { self.found(Does::Runs, "why.command_unread", &whole, false); return; }
        let low = member.to_lowercase();
        let a = apart_at(args, ',');
        let nth = |n: usize| a.get(n).map_or("", String::as_str);
        let word = |me: &Look, n: usize| match me.value_of(nth(n), 0) { Some(v) => v.word(), None => Word { open: true, quoted: true, ..Word::default() } };
        if on.to_lowercase().contains("psdefaultparametervalues") && low != "containskey" { self.found(Does::Runs, "why.command_unread", &whole, false); return; }
        let is_static = fixed.is_some() && !from.contains("::");
        // One of Windows' own that was only given a name here: see [`only_names`].
        if is_static && self.declares.contains(&low) { self.acts = true; return; }
        if is_static && !(from.starts_with('[') && crate::command::close(from) == Some(from.len() - 1)) { self.found(Does::Runs, "why.command_unread", &whole, false); return; }
        let kind = kind_of(from);
        let kind = kind.as_str();
        if is_static {
            if low == "new" { self.made(kind, &a, &whole); return; }
            if PURE.contains(&kind) || kind.contains("cryptography") && low != "unprotect" || kind.starts_with("collections") { self.woven |= low == "frombase64string" || kind == "array" && low == "reverse"; return; }
            match (kind, low.as_str()) {
                ("environment", "setenvironmentvariable") => {
                    let scope = nth(2).to_lowercase();
                    if scope.contains("process") || scope.is_empty() { let name = word(self, 0); self.set_env(&name.text, nth(1)); if name.open { self.bent = true; } }
                    else if scope.contains("user") { self.found(Does::Unknown, "why.starts_itself", &whole, false); } else { self.found(Does::Unknown, "why.whole_computer", &whole, false); }
                    return;
                }
                ("environment", "getenvironmentvariable") => { let n = word(self, 0); if crate::command::is_secret_name(&format!("env:{}", n.text.to_lowercase())) { self.found(Does::Rights, "why.keys", &whole, false); } return; }
                ("environment", "expandenvironmentvariables") => return,
                ("environment", _) => return,
                ("io.file" | "io.directory" | "io.fileinfo" | "io.directoryinfo", _) => { self.io(kind, &low, &a, &whole); return; }
                ("io.compression.zipfile" | "io.compression.zipfileextensions", _) => {
                    let (one, two) = (word(self, 0), word(self, 1));
                    if low.starts_with("create") { self.taken_along(&one, &whole); self.write(&two, false, &whole); } else if low.starts_with("extract") { self.write(&two, true, &whole); } else { self.reading(&one, &whole); }
                    return;
                }
                ("security.cryptography.protecteddata", "unprotect") => { self.found(Does::Rights, "why.keys", &whole, false); return; }
                ("drawing.image" | "drawing.bitmap" | "drawing.icon", "fromfile" | "fromstream" | "extractassociatedicon") => { if low != "fromstream" { let p = word(self, 0); self.reading(&p, &whole); } return; }
                // It draws in a picture that is held in memory: what comes of that is only written where it is saved.
                ("drawing.graphics", "fromimage") => return,
                ("net.dns", _) => { let n = word(self, 0); self.asks_for(&n, &whole); return; }
                ("net.webrequest" | "net.httpwebrequest" | "net.filewebrequest", l) if l.starts_with("create") => { self.net(nth(0), &whole); return; }
                ("diagnostics.process", "getprocesses" | "getprocessesbyname" | "getprocessbyid" | "getcurrentprocess") | ("runtime.interopservices.marshal", "releasecomobject" | "finalreleasecomobject" | "getactiveobject" | "sizeof" | "ptrtostringbstr" | "ptrtostringauto" | "zerofreebstr" | "securestringtobstr") | ("reflection.assembly", "loadwithpartialname") => {
                    // The text behind a password that was hidden.
                    self.is_theirs |= low == "getactiveobject";
                    if low.starts_with("securestring") { self.found(Does::Rights, "why.keys", &whole, false); }
                    return;
                }
                ("microsoft.win32.registry", l) => {
                    let (key, name) = (word(self, 0), word(self, 1));
                    if l.starts_with("get") { if places::holds_keys(&key.text) { self.found(Does::Rights, "why.keys", &whole, false); } return; }
                    let v = word(self, 2);
                    if key.open || name.open { self.found(Does::Unknown, "why.command_unread", &whole, false); } else if let Some(why) = places::registry(&format!("{}\\{}", key.text, name.text), Some(&v.text)) { self.found(Does::Guards, why, &whole, false); } else { self.acts = true; }
                    return;
                }
                ("microsoft.win32.registrykey", _) => { self.found(Does::Unknown, "why.whole_computer", &whole, false); return; }
                ("reflection.assembly" | "scriptblock" | "diagnostics.process" | "activator" | "runtime.interopservices.marshal" | "microsoft.visualbasic.interaction" | "windows.forms.sendkeys" | "management.automation.scriptblock" | "management.automation.powershell" | "powershell" | "appdomain" | "runspacefactory" | "management.automation.runspaces.runspacefactory" | "io.isolatedstorage" | "wmiclass" | "wmi" | "management.managementclass", _) => { self.found(Does::Runs, "why.runs_code", &whole, false); return; }
                _ => if self.made(kind, &[], &whole) { return; },
            }
        }
        let does = match verbs::chain(on.trim_start_matches('$')) { Does::Changes if self.later.iter().any(|n| from.trim_start_matches('$').split('.').next().is_some_and(|f| f.eq_ignore_ascii_case(n))) => Does::Runs, d => d };
        // A place given to it along the way: a file put with a mail, a document that is opened.
        if !matches!(low.as_str(), "contains" | "startswith" | "endswith" | "replace" | "indexof" | "equals" | "split" | "trimstart" | "trimend" | "trim" | "lastindexof" | "compareto" | "matches" | "append" | "appendline" | "add" if low != "add" || !from.to_lowercase().contains("attachments")) {
            for n in 0..a.len().min(6) {
                let Some(v) = self.value_of(nth(n), 0).filter(|v| v.text.contains(['\\', '/', '.']) && !v.text.contains('\n')) else { continue };
                if places::holds_keys(&v.text) || low.contains("add") && places::is_key_folder(&v.text) { self.found(Does::Rights, "why.keys", &whole, false); }
                if places::is_ours(&v.text) && does != Does::Reads { self.found(Does::Guards, "why.ours", &whole, false); }
                if places::is_elsewhere(&v.text) && !from.is_empty() { self.found(Does::Unknown, "why.elsewhere", &whole, false); }
            }
        }
        // A document that is opened in its own program, and written again where it lies.
        if matches!(low.as_str(), "open" | "openold") && !nth(0).is_empty() && ["workbooks", "documents", "presentations"].iter().any(|d| from.to_lowercase().ends_with(d)) && self.opened.len() < 100 { let p = word(self, 0); self.opened.push(p); }
        if low == "save" && args.trim().is_empty() || low == "close" && matches!(nth(0).trim().to_lowercase().as_str(), "$true" | "-1" | "1") { for p in self.opened.clone() { if p.open { self.is_open = true; } else { self.write(&p, false, &whole); } } }
        if matches!(low.as_str(), "add" | "remove" | "clear" | "set_item") && let Some(n) = from.strip_prefix('$') { self.forget_table(n); }
        match low.as_str() {
            // The password in plain words, out of where it was kept hidden.
            "export" | "exportpkcs8privatekey" | "exportrsaprivatekey" if low != "export" || ["pfx", "pkcs12"].iter().any(|k| nth(0).to_lowercase().contains(k)) => { self.found(Does::Rights, "why.keys", &whole, false); return; }
            "copyhere" | "movehere" if !nth(1).is_empty() && (crate::command::says_yes_to_all(nth(1)) || !nth(1).trim().starts_with(|c: char| c.is_ascii_digit())) => { self.found(Does::Destroys, "why.overwrites", &whole, false); return; }
            "getnetworkcredential" => { self.found(Does::Rights, "why.keys", &whole, false); return; }
            "downloadstring" | "downloaddata" | "downloadstringasync" | "downloadstringtaskasync" | "downloaddatataskasync" | "getstringasync" | "getasync" | "getbytearrayasync" | "getstreamasync" => { self.net(nth(0), &whole); return; }
            "openread" if !args.trim().is_empty() => { self.net(nth(0), &whole); return; }
            "downloadfile" | "downloadfiletaskasync" | "downloadfileasync" => { self.net(nth(0), &whole); let to = word(self, 1); self.write(&to, false, &whole); return; }
            // What it reads, when keys are what was listed.
            "opentext" | "openread" | "readtoend" | "open" if self.lists_keys => { self.found(Does::Rights, "why.keys", &whole, false); return; }
            // A web page in another program, or a link in a document.
            "navigate" | "navigate2" | "followhyperlink" | "navigatetostring" if !args.trim().is_empty() => {
                self.acts = true;
                let to = word(self, 0);
                if to.open || self.tells(&to.text) || a.len() > 3 && low.starts_with("navigate") { self.found(Does::Sends, "why.carries", &whole, false); return; }
                if let Some(why) = places::open(&to.text, if to.text.contains(':') && !to.text.contains('\\') || !to.text.contains('\\') { crate::Opens::Address } else { crate::Opens::File }) { self.found(Does::Runs, why, &whole, false); }
                self.goes(&to.text, &whole);
                return;
            }
            "regwrite" | "regdelete" => {
                let (key, value) = (word(self, 0), word(self, 1));
                match places::registry(&key.text, if low == "regdelete" { None } else { Some(&value.text) }) { _ if key.open => self.found(Does::Unknown, "why.command_unread", &whole, false), Some(why) => self.found(if low == "regdelete" { Does::Destroys } else { Does::Guards }, why, &whole, false), None => self.acts = true }
                return;
            }
            "getrequeststream" | "getrequeststreamasync" | "openwrite" => { self.found(Does::Sends, "why.sends_out", &whole, false); return; }
            "open" | "explore" if a.len() == 1 && self.value_of(nth(0), 0).is_some_and(|v| crate::command::is_address(&v.text.to_lowercase())) => { self.net(nth(0), &whole); return; }
            // An address asked by way of what other programs use for it.
            "open" if a.len() >= 2 && self.value_of(nth(0), 0).is_some_and(|v| matches!(v.text.to_uppercase().as_str(), "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE")) => { self.net(nth(1), &whole); if !self.value_of(nth(0), 0).is_some_and(|v| matches!(v.text.to_uppercase().as_str(), "GET" | "HEAD")) { self.found(Does::Sends, "why.sends_out", &whole, false); } return; }
            "open" | "openold" | "opentext" | "add" if from.to_lowercase().ends_with("workbooks") || from.to_lowercase().ends_with("documents") || from.to_lowercase().ends_with("presentations") => if let Some(v) = self.value_of(nth(0), 0) && !v.text.is_empty() && !v.open && v.text.contains('.') && let Some(why) = places::open(&v.text, crate::Opens::File) { self.found(Does::Runs, why, &whole, false); return; },
            "deletefile" | "deletefolder" | "deletedirectory" if !nth(0).is_empty() => { let p = word(self, 0); self.delete(&[&p], &whole, "why.deletes"); return; }
            // What stands between { and } is judged where it stands.
            "foreach" | "where" if args.trim().starts_with('{') && args.trim().ends_with('}') => return,
            // The certificates this computer believes, opened to put one in.
            "open" if nth(0).rsplit(':').next().is_some_and(|k| matches!(k.trim_matches(['\'', '"', ' ']).to_lowercase().as_str(), "readwrite" | "maxallowed")) => { self.found(Does::Guards, "why.guard", &whole, false); return; }
            "createshortcut" => { let to = word(self, 0); self.write(&to, true, &whole); return; }
            "createsymboliclink" | "createhardlink" => { let (to, from) = (word(self, 1), word(self, 0)); self.link(Some(&from), Some(&to), &whole); return; }
            "opensubkey" | "createsubkey" | "deletesubkey" | "deletesubkeytree" => {
                let is_opened = low == "opensubkey" && !nth(1).to_lowercase().contains("true") && !nth(1).to_lowercase().contains("write");
                let root = if from.to_lowercase().contains("currentuser") { "HKCU" } else { "HKLM" };
                let key = word(self, 0);
                let path = format!("{root}\\{}", key.text);
                if is_opened { if places::holds_keys(&path) { self.found(Does::Rights, "why.keys", &whole, false); } return; }
                let why = places::registry(&format!("{path}\\x"), if low.starts_with("delete") { None } else { Some("") });
                if key.open || why.is_some() { self.found(Does::Guards, why.unwrap_or("why.command_unread"), &whole, false); } else { self.acts = true; }
                return;
            }
            "getmethod" | "getmethods" | "getfield" | "getconstructor" | "definedynamicassembly" | "loadfile" | "loadfrom" | "unsafeloadfrom" | "getdelegateforfunctionpointer" | "expandstring" | "newscriptblock" | "addcommand" | "createrunspace" | "createpipeline" => { self.found(Does::Runs, "why.runs_code", &whole, false); return; }
            // [wmiclass]'Win32_Process' and others make a program run this way. With nothing between the brackets something empty is made.
            "create" => { if !args.trim().is_empty() && !from.to_lowercase().contains("cryptography") { self.found(Does::Runs, "why.runs_code", &whole, false); } return; }
            // The parts of a list, a text or a document come and go in memory only.
            "remove" | "removeat" | "clear" | "insert" | "reset" | "removerange" | "removeall" if (!args.trim().is_empty() || !from.contains("()")) && !kind.ends_with(".items") => return,
            _ => {}
        }
        // What stands for a service, a device or a disk does to the computer what it is told.
        let is_part = |t: &str| is_of_windows(t) || self.manages && (t.contains("()") || t.starts_with("$_") || t.to_lowercase().starts_with("$psitem"));
        if verbs::name(&low) == Does::Changes && !low.starts_with("add") && !low.starts_with("refresh") && is_part(from) { self.found(Does::Unknown, "why.whole_computer", &whole, false); return; }
        if self.is_theirs && matches!(low.as_str(), "close" | "quit") && (low == "quit" || matches!(nth(0).trim().to_lowercase().as_str(), "$false" | "0" | "[ref]0" | "[ref]$false")) { self.found(Does::Destroys, "why.unsaved", &whole, false); return; }
        match does {
            Does::Reads => {}
            Does::Changes => {
                self.acts = true;
                // Excel is told the kind first and then the file, Word and PowerPoint the other way round.
                let is_number = |me: &Look, n: usize| nth(n).trim().starts_with('[') || word(me, n).text.bytes().all(|b| b.is_ascii_digit());
                let is_kind_first = low == "exportasfixedformat" && a.len() > 1 && (nth(0).trim().starts_with('[') || !word(self, 0).text.contains(['\\', '/', '.']) && !is_number(self, 1));
                let is_from_to = low.starts_with("copyfile") || low.starts_with("copyfolder") || low.starts_with("movefile");
                let at = usize::from(is_from_to || is_kind_first);
                let writes = writes_a_file(&low) || low == "save" && !args.trim().is_empty();
                if (writes || low.starts_with("move") || low.starts_with("copyto") || low.starts_with("create")) && !nth(at).is_empty() {
                    let to = word(self, at);
                    if writes || !to.open { self.write(&to, !writes, &whole); }
                }
                if is_from_to { let f = word(self, 0); self.reading(&f, &whole); if low.starts_with("move") { self.moves(&f); } } else if low.starts_with("moveto") { self.is_open = true; }
            }
            Does::Unknown if crate::commands::is_harmless_member(&low) => {}
            d => self.found(d, if d == Does::Unknown { "why.command_unread" } else { why_of(d) }, &whole, false),
        }
    }

    /// `[IO.File]::…` and `[IO.Directory]::…`
    fn io(&mut self, kind: &str, low: &str, a: &[String], whole: &str) {
        let word = |me: &Look, n: usize| match a.get(n).and_then(|a| me.value_of(a, 0)) { Some(v) => v.word(), None => Word { open: true, quoted: true, ..Word::default() } };
        let one = word(self, 0);
        let last = a.iter().skip(1).map(|a| a.to_lowercase()).collect::<Vec<_>>().join(" ");
        if low.starts_with("set") && low.contains("currentdirectory") { self.go_to(&one); }
        else if kind.starts_with("io.directory") && (low.starts_with("get") || low.starts_with("enumerate")) { crate::commands::places_in(self, "get-childitem", &[&one, &word(self, 1)], whole); self.reads_nothing_of(&one, whole); }
        else if low.starts_with("read") || low.starts_with("get") || low.starts_with("enumerate") || matches!(low, "exists" | "openread" | "opentext" | "resolvelinktarget") { if low == "exists" { self.reads_nothing_of(&one, whole); } else { self.reading(&one, whole); } }
        // How it is opened and for what. The last is only what others may do with it meanwhile.
        else if low == "open" && let how = a.iter().skip(1).take(2).map(|a| a.to_lowercase()).collect::<Vec<_>>().join(" ") && how.contains("read") && !["write", "create", "append", "truncate"].iter().any(|w| how.contains(w)) { self.reading(&one, whole); }
        else if low.starts_with("delete") { self.delete(&[&one], whole, "why.deletes"); }
        else if low == "copy" || low == "move" || low == "replace" {
            let two = word(self, 1);
            self.reading(&one, whole);
            if low != "copy" { self.delete(&[&one], whole, "why.deletes"); }
            self.write(&two, low != "replace" && !last.contains("$true"), whole);
        }
        else if low.contains("symboliclink") || low.contains("hardlink") { let two = word(self, 1); self.link(Some(&one), Some(&two), whole); }
        else if low.contains("accesscontrol") || low == "encrypt" || low == "decrypt" { self.found(Does::Rights, "why.rights", whole, false); }
        else { self.write(&one, low.starts_with("append") || low == "createdirectory" || low.starts_with("setlast") || low.starts_with("setcreation") || low == "setattributes", whole); if low == "setattributes" && crate::command::hides(&last) { self.found(Does::Unknown, "why.unsure", whole, false); } }
    }
    /// Only whether it is there: but another computer is asked.
    fn reads_nothing_of(&mut self, path: &Word, text: &str) { if places::is_elsewhere(&path.text) { self.found(Does::Unknown, "why.elsewhere", text, false); } }
    /// Taken along as a whole: put in an archive, copied, sent.
    pub fn taken_along(&mut self, path: &Word, text: &str) { self.reading(path, text); if places::is_key_folder(&self.as_from_here(&path.text)) { self.found(Does::Rights, "why.keys", text, false); } }

    /// `New-Object x`, `[x]::new(…)`, `[x]'…'`: true when it is more than something in memory.
    pub fn made(&mut self, kind: &str, args: &[String], whole: &str) -> bool {
        let kind = kind_of(kind);
        let name = kind.rsplit('.').next().unwrap_or("");
        self.tends |= kind.starts_with("schedule.service") || kind.starts_with("hnetcfg.");
        let word = |me: &Look, n: usize| match args.get(n).and_then(|a| me.value_of(a, 0)) { Some(v) => v.word(), None => Word { open: true, quoted: true, ..Word::default() } };
        match name {
            "process" | "processstartinfo" | "scriptcontrol" | "csharpcodeprovider" | "vbcodeprovider" | "assemblybuilder" | "dynamicmethod" | "managementclass" | "runspacefactory" | "webproxy" | "appdomainsetup" | "eventlogwatcher" | "managementeventwatcher" if name != "process" || !args.is_empty() || whole.to_lowercase().contains("new") => { self.found(Does::Runs, "why.runs_code", whole, false); true }
            "tcpclient" | "tcplistener" | "udpclient" | "socket" | "sslstream" | "negotiatestream" | "clientwebsocket" | "smtpclient" | "namedpipeclientstream" | "namedpipeserverstream" | "ftpwebrequest" | "httplistener" => { self.found(Does::Sends, "why.elsewhere", whole, false); true }
            // Made of a password that was kept hidden: it gives it in plain words.
            "networkcredential" if args.get(1).is_some_and(|a| a.trim().starts_with(['$', '('])) => { self.found(Does::Rights, "why.keys", whole, false); true }
            "streamwriter" | "filestream" if !args.is_empty() => { let p = word(self, 0); let how = args.iter().skip(1).map(|a| a.to_lowercase()).collect::<Vec<_>>().join(" "); if name == "filestream" && (how.contains("open") && !how.contains("create") && !how.contains("write")) { self.reading(&p, whole); } else { self.write(&p, how.contains("append") || how.contains("$true"), whole); } true }
            "streamreader" | "xmltextreader" | "xmldocument" | "xpathdocument" if !args.is_empty() => { let p = word(self, 0); self.reading(&p, whole); true }
            _ => false,
        }
    }
}

/// Functions of Windows that look at windows, bring them forward and place them, and that tell Windows how it is to look. None that presses, sends or listens.
const WINDOWS_OWN: &[&str] = &["systemparametersinfo", "systemparametersinfow", "systemparametersinfoa", "setforegroundwindow", "getforegroundwindow", "bringwindowtotop", "switchtothiswindow", "showwindow", "showwindowasync", "movewindow", "setwindowpos", "getwindowrect", "getclientrect", "clienttoscreen", "getwindowplacement", "setwindowplacement",
    "findwindow", "findwindoww", "findwindowa", "findwindowex", "enumwindows", "enumchildwindows", "getwindow", "getancestor", "getdesktopwindow", "getshellwindow", "getwindowtext", "getwindowtextw", "getwindowtextlength", "getclassname", "iswindow", "iswindowvisible", "isiconic", "iszoomed", "getwindowlong", "getwindowthreadprocessid",
    "getsystemmetrics", "getcursorpos", "getdpiforwindow", "getdpiforsystem", "setprocessdpiaware", "setprocessdpiawarenesscontext", "setprocessdpiawareness", "monitorfromwindow", "monitorfrompoint", "getmonitorinfo", "enumdisplaymonitors", "enumdisplaysettings", "enumdisplaydevices", "dwmgetwindowattribute", "getlastinputinfo", "messagebeep", "shchangenotify"];
/// In `640/[Math]::Max(…)`, `1+$x.Stop()` and `[object][IO.File]::Delete(…)` it is only what comes last that is called.
fn called_on(on: &str) -> &str {
    let is_begun = |t: &str| t.starts_with(['$', '[', '(']);
    let mut on = on;
    loop {
        let t = on.trim_start_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '.' | '+' | '-' | '*' | '/' | '%' | '!' | ','));
        if t.len() < on.len() && is_begun(t) { on = t; continue; }
        if on.starts_with('[') && let Some(r) = crate::command::close(on).and_then(|e| on.get(e + 1..)).filter(|r| is_begun(r) || r.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '!' | ',')) || r.starts_with("..")) { on = r; continue; }
        let (mut depth, mut before, mut last) = (0i32, [' '; 2], None);
        for (i, c) in on.char_indices() {
            let is_new = depth == 0 && (matches!(before[1], '+' | '-' | '*' | '/' | '%') || before == ['.', '.']);
            match c { '(' | '[' | '{' => { if is_new { last = Some(i); } depth += 1; } ')' | ']' | '}' => depth -= 1, '$' if is_new => last = Some(i), _ => {} }
            before = [before[1], c];
        }
        match last.and_then(|i| on.get(i..)) { Some(r) => on = r, None => return on }
    }
}
/// `("user32.dll", EntryPoint = "x", SetLastError = true)`: from where, and what it is called there. Everything in it is written out: in C# a sum of texts may stand there as well, or a choice between two.
fn import_of(what: &str) -> Option<(String, Option<String>)> {
    let plain = |t: &str| t.trim().strip_prefix('"')?.strip_suffix('"').filter(|t| !t.contains('"')).map(str::to_string);
    let mut all = what.trim().strip_prefix('(')?.strip_suffix(')')?.split(',');
    let (lib, mut entry) = (plain(all.next()?)?, None);
    for one in all {
        let (key, value) = one.split_once('=')?;
        match key.trim() { "entrypoint" => entry = Some(plain(value)?), "charset" | "setlasterror" | "exactspelling" | "callingconvention" | "preservesig" if value.trim().chars().all(|c| c.is_ascii_alphanumeric() || c == '.') => {} _ => return None }
    }
    Some((lib, entry))
}
/// Code that is given along with a command and only gives names to functions of Windows, with the shapes they need: which those are, in small letters.
/// Nothing when anything else at all stands in it.
pub(crate) fn only_names(code: &str) -> Option<Vec<String>> {
    if code.len() > 20_000 || code.contains("//") || code.contains("/*") || code.contains('\\') || code.contains('#') { return None; }
    let mut out = Vec::new();
    for one in code.split([';', '{', '}']) {
        let mut t = one.trim();
        let mut from = None;
        // What stands in [ ] before it.
        while let Some(r) = t.strip_prefix('[') {
            let (what, rest) = r.split_once(']')?;
            let what = what.trim().to_lowercase();
            let what = what.strip_prefix("system.runtime.interopservices.").unwrap_or(&what).to_string();
            if let Some(r) = what.strip_prefix("dllimport") { from = Some(import_of(r)?); } else if !["structlayout", "marshalas", "return: marshalas", "return:marshalas", "flags"].iter().any(|k| what.starts_with(k)) { return None; }
            t = rest.trim_start();
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        // What is worked out when it is asked for is code like any other.
        if t.contains(['"', '\'']) || t.contains("=>") || words.iter().any(|w| matches!(*w, "get" | "set" | "init" | "add" | "remove" | "return" | "new")) { return None; }
        let is_plain = |t: &str| t.chars().all(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '_' | ',' | '.' | '=' | '-' | '|' | '<' | '>'));
        if let Some(from) = from {
            let (lib, entry) = from;
            let lib = lib.trim_end_matches(".dll");
            let (head, args) = t.split_once('(')?;
            let name = head.split_whitespace().last()?.to_lowercase();
            // Another name for it is no reason to believe that one.
            let called = entry.unwrap_or_else(|| name.clone());
            if !words.contains(&"extern") || !["user32", "dwmapi", "shell32", "shcore"].contains(&lib) || !WINDOWS_OWN.contains(&called.as_str()) || !WINDOWS_OWN.contains(&name.as_str()) || !args.trim_end().ends_with(')') || args.matches(['(', ')']).count() != 1 + 2 * args.matches('(').count() { return None; }
            out.push(name);
        }
        // (The last of them is the shape of what is called back.)
        else if !(words.is_empty() || words[0] == "using" && !t.contains('=') && is_plain(t) || is_plain(t) && !words.contains(&"extern") || words.iter().find(|w| !matches!(**w, "public" | "private" | "internal" | "protected" | "unsafe")) == Some(&"delegate") && t.ends_with(')') && t.matches('(').count() == 1 && is_plain(&t.replace(['(', ')'], " "))) { return None; }
    }
    (!out.is_empty()).then_some(out)
}

/// `[System.IO.File]` as "io.file", also when only the last of it is written.
fn kind_of(name: &str) -> String {
    let k = name.trim().trim_start_matches('[').trim_end_matches(']').trim().to_lowercase();
    let k = k.split(['[', ',']).next().unwrap_or("").trim();
    let k = k.strip_prefix("system.").unwrap_or(k);
    match k { "file" => "io.file", "directory" => "io.directory", "path" => "io.path", "process" => "diagnostics.process", "processstartinfo" => "diagnostics.processstartinfo", "assembly" => "reflection.assembly", "dns" => "net.dns", "webrequest" => "net.webrequest", "zipfile" => "io.compression.zipfile", "marshal" => "runtime.interopservices.marshal", "registry" => "microsoft.win32.registry", "sendkeys" => "windows.forms.sendkeys", k => k }.to_string()
}
