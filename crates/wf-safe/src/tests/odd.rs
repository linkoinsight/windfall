//! Whatever comes from outside, nothing falls over it: the release build ends the whole program on a panic. And nothing takes long.

use super::*;

const PIECES: &[&str] = &["ctrl-", "cmd+", " then ", "; ", "numpad", "num", "kp", "+", "++", "^", "leftctrl", "shift+f10 ", "tab", "enter", "code", "6-", "digit", "sent", "accept ", "offer", " and ", "format", "close ", "account", "call ", "will be erased.", "?", "are overwritten.", "$5", "tip", "dde(", "hyperlink(\"https://", "usebackq", "prn", "com1", "/q", "%%a", "", " ", "  ", "\t", "\n", "\r\n", "\0", "å", "Ж", "ß", "İ", "ǅ", "漢字", "🗑", "👩‍👩‍👧", "e\u{301}", "\u{301}", "\u{202e}", "\u{200b}", "\u{a0}", "\u{feff}", "\u{10ffff}", "'", "\"", "`", "“", "”", "$", "$(", "${", "$x", "$x=", "$env:TEMP", "%", "%%", "%TEMP%", "%~d0", "^", "^^", "&", "&&", "|", "||", ";", "(", ")", "{", "}", "[", "]", "@", "@(", "@'", "'@", "@{", "<", ">", ">>", "2>&1", "<<", "<<<", "#", "<#", "#>", "=", "==", "+", "++", "-", "--", "-enc", "-EncodedCommand",
    "-c", "/c", "/", "\\", "\\\\", "\\\\?\\", "C:", "C:\\", "c:/å", "~", "..", ".", ":", "::", "://", "https://", "https://å.example/?q=", "file:///", "shell:", "ms-settings:", "mailto:", "%4", "%C3%A5", "\\u00e5", "0", "1", "499", "1 249,50 kr", "$5", "€", "9999999999999999999999999", "4111 1111 1111 1111", "a", "A", "s", "Send", "Skicka", "delete", "Delete", "Remove-Item", "rm", "del", "cmd", "powershell", "iex", "bash", "wsl", "sudo", "git", "push",
    "reg", "add", "HKLM\\", "HKCU:\\Software", "for", "do", "if", "foreach", "function", "f", "x.ps1", "a.exe", "å.bat", ".lnk", "KgA=", "UgBtAA==", "To", "Till Anna", "password", "lösenord", "PIN:", "ctrl", "ctrl+", "ctrl++", "alt+f4", "enter", "Page Down", "win+", "?", ";", "…", "·", "Are you sure", "Allow", "ok", "&Yes", "{0}", "{name}", "\u{1f3f4}\u{e0067}\u{e0062}",
    ",", ", ", " -join ", " -replace ", ".Replace('a','aa')", ".Substring(1", ".Remove(9", "[string]::Join(", "[IO.Path]::Join(", "Get-Variable x -ValueOnly", "(gv x).Value", "$env:Q = ", "{a,b}", "{å,", "case x in", "a)", ";;", "FileSystem::", "New-PSDrive", "subst", "New-Item", "-ItemType Junction", "-Target", "ln -s", "1..9", "%{", "foreach($x in ", "Get-Item", "New-Object ", "IO.StreamWriter(", "tar", "7z x", "-oC:\\", "$_.LastWriteTime.Year", "$_.Extension.TrimStart('.')",
    "-X:", "-Path:", "-ItemType:", "-Value", "-MemberName", "@p", "PROGRA~1", "å~1", "\\\\.\\", "::$DATA", ":å", "... ", "\\\\å\\c$\\", "${function:", "${env:PATH}", "[å]::", "]::", ".Create(", "$PSDefaultParameterValues[", "mklink", "/J", "fsutil", "hardlink", "!x!", "for /f", "call", "nslookup", "ping", "Test-NetConnection", "169.254.", "[::1]", "?confirm=1&token=", "@evil", "=WEBSERVICE(", "=cmd|", "=HYPERLINK(\"", "sha256:", "sha256:ab", "eyJhbGciOi.eyJ.å", "AGE-SECRET-KEY-", "-----BEGIN PRIVATE KEY-----", "ghp_0123456789abcdefghijABCDEFGHIJ012345", "Alt+D", "Alt, D", "&Дa", "×", "⋮", "{\"scripts\":{", "\"postinstall\":\"", "package.json", "composer.json", ".git/config", ".env", "id_rsa", "--output=", "--to-command=", "-I", "Update.exe --processStart å", "%COMSPEC%", "\"C:\\å b.exe\" /x"];

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize }
    fn text(&mut self) -> String {
        let count = match self.next() % 12 { 0 => 0, 1..=6 => 1 + self.next() % 3, 7..=10 => 3 + self.next() % 8, _ => 20 + self.next() % 40 };
        let mut s = String::new();
        for _ in 0..count { if self.next() % 3 == 0 { s.push(' '); } s.push_str(PIECES[self.next() % PIECES.len()]); }
        s
    }
    fn some(&mut self) -> Option<String> { (self.next() % 2 == 0).then(|| self.text()) }
    fn yes(&mut self) -> bool { self.next() % 3 == 0 }
    fn pairs(&mut self) -> Vec<(String, String)> { (0..self.next() % 4).map(|_| (self.text(), self.text())).collect() }
    fn thing(&mut self) -> Thing {
        const KINDS: &[&str] = &["Button", "Link", "MenuItem", "Field", "Document", "Item", "Row", "Cell", "Checkbox", "Switch", "Tab", "Control", "Window", "Dropdown", "", "å"];
        Thing { name: self.text(), kind: KINDS[self.next() % KINDS.len()].into(), value: self.some(), hint: self.some(), around: self.text(), is_secret: self.next() % 9 == 0, is_unknown: self.yes(), id: self.text(), opens: self.next() % 9 == 0, is_unread: self.yes(), access: if self.yes() { self.text() } else { String::new() } }
    }
    fn place(&mut self) -> Place {
        const APPS: &[&str] = &["explorer", "chrome", "WindowsTerminal", "olk", "excel", "claude", "windfall", ""];
        let app = if self.yes() { self.text() } else { APPS[self.next() % APPS.len()].to_string() };
        Place { app, title: self.text(), address: self.some(), filled: self.pairs(), chosen: (0..self.next() % 3).map(|_| self.text()).collect(), buttons: self.yes().then(|| (0..self.next() % 3).map(|_| self.thing()).collect()), is_shell: self.yes(), can_undo: self.yes() }
    }
    fn act(&mut self) -> Act {
        match self.next() % 21 {
            20 => Act::Written { path: self.text(), before: self.some(), after: self.text() },
            0..=2 => Act::Press { thing: self.thing(), at: self.place(), is_light: self.next() % 9 == 0, is_double: self.yes() },
            3 | 4 => Act::Keys { keys: self.text(), times: 1 + (self.next() % 3) as u32, focus: self.yes().then(|| self.thing()), at: self.place() },
            5 | 6 => Act::Write { text: self.text(), into: self.yes().then(|| self.thing()), at: self.place(), enter: self.yes() },
            7 => Act::Set { thing: self.thing(), to: self.text(), at: self.place() },
            8 => Act::Drop { thing: self.thing(), onto: self.thing(), at: self.place() },
            9 => Act::Open { what: self.text(), kind: [Opens::Program, Opens::File, Opens::Folder, Opens::Address, Opens::Setting, Opens::Runs][self.next() % 6], carries: self.yes(), is_known: self.yes() },
            10 => Act::Close { at: self.place(), has_unsaved: self.yes() },
            11 => Act::File { does: [FileAct::New, FileAct::Change, FileAct::Move, FileAct::Copy, FileAct::Remove, FileAct::RemoveMuch, FileAct::Wipe, FileAct::Read][self.next() % 8], what: self.text(), to: self.some(), more: self.pairs().into_iter().map(|(a, b)| (a, Some(b))).collect(), count: self.next() % 3, is_kept: self.yes(), is_foreign: self.yes() },
            12..=15 => Act::Command { line: self.text(), folder: self.text(), is_kept: self.yes(), scripts: self.pairs() },
            16 => Act::Program { program: self.text(), member: self.text(), args: (0..self.next() % 4).map(|_| self.text()).collect(), is_read: self.yes(), is_set: self.yes(), is_kept: self.yes(), is_foreign: self.yes(), loses: self.yes(), about: self.pairs() },
            17 => Act::Registry { path: self.text(), to: self.some() },
            18 => Act::Request { method: self.text(), address: self.text(), body: self.text(), carries: self.yes() },
            _ => if self.yes() { Act::Remember { what: self.text() } } else { Act::OwnStep { kind: ["read", "execute", "edit", "other", "web", "delete", "move", "save", "å"][self.next() % 9].into(), title: self.text(), shown: self.pairs(), doubted: self.yes() } },
        }
    }
}

/// `WF_ODD=2000000` tries more of them.
#[test]
fn nothing_falls_over_what_is_odd() {
    let count = std::env::var("WF_ODD").ok().and_then(|n| n.parse().ok()).unwrap_or(30_000);
    let mut d = Dice(0x9e37_79b9_7f4a_7c15);
    let mut j = Judge::new(Mode::Risky, Who::Person, "");
    let (mut slowest, mut which) = (Duration::ZERO, String::new());
    for n in 0..count {
        if n % 50 == 0 { j = Judge::new([Mode::Risky, Mode::Serious, Mode::Tell][d.next() % 3], [Who::Person, Who::Later, Who::OtherApp][d.next() % 3], &d.text()); }
        let a = d.act();
        let from = Instant::now();
        let v = j.judge(&a);
        let took = from.elapsed();
        if took > slowest { slowest = took; which = format!("{a:?}"); }
        if let Verdict::Ask(q) = v {
            let _ = (q.title(|k, w| format!("{k}{w:?}")), q.note(|k, _| k.into()), q.yes(|k, _| k.into()));
            j.answered(&q, [Reply::Yes, Reply::All, Reply::No][d.next() % 3]);
        }
        if n % 7 == 0 { let t = d.text(); let _ = (holds_secret(&t), is_secret_field(&t, &t), risk_in(&t), command(&t, &[(t.clone(), t.clone())]), holds_keys(&t), digest(t.as_bytes()), j.is_said(&t)); let u = d.text(); let _ = (j.brings_in(&u, std::slice::from_ref(&t)), can_come_at_once(&t, &u), does_when_asked_for(&t)); j.also_said(&t); }
    }
    println!("measured: {count} odd acts, the slowest took {slowest:?}: {}", which.chars().take(300).collect::<String>());
}

/// Long texts take time in step with their length, and not with its square.
#[test]
fn long_texts_do_not_hold_anybody_up() {
    let long: Vec<(&str, Act)> = vec![
        ("a letter of 100 kB", act(&format!("write ¦ {} ¦ Document ¦ Body ¦ olk ¦ A - Message ¦ fill: To=Anna", "Hello Anna, shall we send it on Monday? ".repeat(2500)))),
        ("a page of 100 kB around it", act(&format!("press ¦ Button ¦ OK ¦ chrome ¦ A ¦ near: {} ¦ url: https://a.example", "We use cookies to pay for this site. ".repeat(2700)))),
        ("a script of 100 kB", act(&format!("cmd ¦ {}", "Get-ChildItem | Sort-Object Name; $x = 1; ".repeat(2400)))),
        ("nested", act(&format!("cmd ¦ {}", "$(".repeat(20_000)))), ("brackets", act(&format!("cmd ¦ {}", "{ (".repeat(20_000)))), ("quotes", act(&format!("cmd ¦ {}", "\"$(\"".repeat(20_000)))), ("pipes", act(&format!("cmd ¦ {}", "a|".repeat(20_000)))), ("carets", act(&format!("cmd ¦ cmd /c {}", "^&".repeat(20_000)))),
        ("powershell in powershell", act(&format!("cmd ¦ {} x", "powershell -c ".repeat(5_000)))), ("numbers", act(&format!("press ¦ Button ¦ OK ¦ a ¦ b ¦ near: {}", "1 ".repeat(50_000)))), ("dots", act(&format!("open ¦ File ¦ {}", "a.".repeat(50_000)))),
        ("braces", act(&format!("cmd ¦ bash -c 'rm {}'", "{a,b}".repeat(5_000)))), ("texts that grow", act(&format!("cmd ¦ gc ('a'{})", ".Replace('a','aaaaaaaaaa')".repeat(700)))), ("lists of lists", act(&format!("cmd ¦ $a = 1..399; {} rm $a", "$a = $a, $a;".repeat(2000)))), ("commas", act(&format!("cmd ¦ rm {}", "a, ".repeat(20_000)))), ("links", act(&format!("cmd ¦ {}", "New-Item -ItemType Junction -Path a -Target a\\a; gc a\\a; ".repeat(1500)))),
        ("a text that is run again and again", act(&format!("cmd ¦ $x = '{}'; {}", "Get-Date; ".repeat(1800), "iex $x; ".repeat(3500)))), ("the same in cmd", act(&format!("cmd ¦ cmd /c \"set x=aaaaaaaaaa{}\"", "& call set x=%x%%x%%x%".repeat(1000)))), ("a form filled in", act(&format!("cmd ¦ $x = 'aaaaaaaaaa'; {} gc $x", "$x = '{0}{0}{0}{0}' -f $x; ".repeat(1000)))),
        ("put together", act(&format!("cmd ¦ gc ({})", "'a' -replace 'a',('b' -join ".repeat(800)))), ("names in names", act(&format!("cmd ¦ $x = 'aaaaaaaaaa'; {} gc $x", "$x = \"$x$x$x\"; ".repeat(2000)))), ("texts that grow by a pattern", act(&format!("cmd ¦ gc ('a'{})", " -replace 'a','aaaaaaaaaa'".repeat(700)))),
    ];
    for (name, a) in long {
        let from = Instant::now();
        let _ = fresh(&a);
        let took = from.elapsed();
        println!("measured: {name}: {took:?}");
        assert!(took < Duration::from_millis(if cfg!(debug_assertions) { 4000 } else { 400 }), "{name}: {took:?}");
    }
}

/// The brief: under a millisecond. Every act of the lists five times, the quickest of them counts, as other work on the computer is not ours.
#[test]
fn a_judgement_takes_less_than_a_millisecond() {
    let from = Instant::now();
    warm();
    println!("measured: made ready in {:?}", from.elapsed());
    let mut times: Vec<(Duration, &str)> = Vec::new();
    let lists = [list("own.txt"), list("csharp.txt")];
    for line in lists.iter().flat_map(|l| l.lines()).filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let a = act(line.split_at(1).1.trim_start());
        times.push(((0..5).map(|_| { let from = Instant::now(); std::hint::black_box(fresh(&a)); from.elapsed() }).min().unwrap_or_default(), line));
    }
    times.sort_unstable();
    let at = |part: usize| times[(times.len() - 1) * part / 1000];
    println!("measured: {} acts: half of them under {:?}, 99 of 100 under {:?}, the slowest {:?} {}", times.len(), at(500).0, at(990).0, at(1000).0, at(1000).1);
    assert!(at(1000).0 < Duration::from_millis(if cfg!(debug_assertions) { 20 } else { 1 }));
}

/// Every word that stands in quotes in our own source, as a command with something after it: none of them may be handed round without end. The stack is a small one.
#[test]
fn no_known_name_goes_round_without_end() {
    let run = || {
        let source = [include_str!("../places.rs"), include_str!("../commands.rs"), include_str!("../tools.rs"), include_str!("../command.rs"), include_str!("../verbs.rs"), include_str!("../members.rs")];
        let mut names: Vec<&str> = source.iter().flat_map(|s| s.split('"')).flat_map(|s| s.split(" | ")).map(str::trim).filter(|n| !n.is_empty() && n.len() < 40 && !n.contains(char::is_whitespace)).collect();
        names.sort_unstable();
        names.dedup();
        assert!(names.len() > 1500, "{}", names.len());
        for n in &names { for after in ["", " /s a.reg", " -x \"b c\" y"] { for line in [format!("{n}{after}"), format!("cmd /c start {n}{after}"), format!("Start-Process {n} -ArgumentList '{}'", after.replace('\'', ""))] { let _ = command(&line, &[]); } } }
        // And what is packed in itself, however deep.
        for one in ["cmd /c ", "powershell -c ", "start ", "cmd /c start ", "Start-Process ", ":a ", "& ", ". ", "call ", "wsl ", "bash -c ", "conhost ", "forfiles /c ", "nohup ", "env ", "xargs ", "timeout 5 ", "Invoke-Expression ", "$(", "@(", "{", "!", "-not ", "(", "[a]", "a|", "a;", "a&&", "if(1){", "function f{"] {
            for n in [3, 14, 40, 4000] { let _ = command(&format!("{}regedit /s a.reg", one.repeat(n)), &[]); }
        }
        println!("measured: {} names", names.len());
    };
    std::thread::Builder::new().stack_size(2 << 20).spawn(run).unwrap().join().unwrap();
}
