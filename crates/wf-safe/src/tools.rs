//! Programs with words of their own after them (`git status`, `docker rm`), and those that fetch from the net and send to it.

use crate::command::{Lang, Look, Word};
use crate::commands::Words;
use crate::verbs::Does;
use crate::{places, secret};

/// Fetching from the net is free when nothing goes with it that was made here.
pub(crate) fn web(me: &mut Look, w: &Words, text: &str, lang: Lang) {
    me.acts = true;
    me.mark_net();
    let is_curl = lang != Lang::Ps || w.low.iter().any(|a| a.starts_with("--")) || w.all.iter().any(|a| matches!(a.text.as_str(), "-sSL" | "-fsSL" | "-L" | "-X" | "-F" | "-T" | "-o" | "-O" | "-sL" | "-s" | "-d" | "-H" | "-k" | "-I" | "-D" | "-b" | "-c" | "-K"));
    let mut gives = false;
    let mut runs = false;
    let mut to: Vec<Word> = Vec::new();
    let mut asked: Vec<Word> = Vec::new();
    // What else goes out with it: headers, names, where it came from.
    let mut along: Vec<Word> = Vec::new();
    let mut other = false;
    if is_curl {
        let mut folder: Option<Word> = None;
        let mut is_named_there = false;
        let mut i = 0;
        while let Some(a) = w.all.get(i) {
            i += 1;
            let t = a.text.as_str();
            if a.quoted && !t.starts_with('-') || !t.starts_with('-') || t == "-" { asked.push((*a).clone()); continue; }
            // `-oX`, `-o X`, `--output=X`, `--output X`; and -sSLo X, where the last of several letters takes one.
            let (name, value) = if let Some(l) = t.strip_prefix("--") { l.split_once('=').map_or((l, None), |(n, v)| (n, Some(v.to_string()))) } else {
                let at = t.char_indices().skip(1).find(|(_, c)| "AbcCdDeEFhHKmoPQrtTuUwxXyYz".contains(*c));
                match at { Some((n, c)) => { let e = n + c.len_utf8(); (t.get(n..e).unwrap_or(""), t.get(e..).filter(|r| !r.is_empty()).map(str::to_string)) } None => (t.get(1..).unwrap_or(""), None) }
            };
            is_named_there |= !t.starts_with("--") && t.contains('O') && value.is_none() || matches!(name, "remote-name" | "remote-name-all");
            let mut next = || { let v = value.clone().map(|v| Word { text: v, open: a.open, ..Word::default() }).or_else(|| w.all.get(i).map(|n| (*n).clone())); if value.is_none() { i += 1; } v };
            match name {
                "d" | "F" | "T" | "K" | "b" | "u" | "E" | "Q" | "t" => { gives = true; if value.is_none() { i += 1; } }
                "X" | "request" | "method" => gives |= !next().is_some_and(|v| matches!(v.text.to_uppercase().as_str(), "GET" | "HEAD")),
                n if ["data", "form", "json", "upload", "post", "body", "config", "cookie", "user", "cert", "key", "quote", "mail", "netrc", "proxy-user", "oauth2", "aws-sigv4", "negotiate", "ntlm", "delegation", "password", "http-user", "http-password", "http-passwd", "load-cookies", "variable", "expand", "url-query", "input-file", "telnet-option", "pubkey", "pass"].iter().any(|s| n.starts_with(s)) && !matches!(n, "cookie-jar" | "user-agent" | "keepalive-time" | "keep-session-cookies") => { gives = true; if value.is_none() && w.all.get(i).is_some_and(|n| !n.text.starts_with('-') && !n.text.contains("://")) { i += 1; } }
                "n" if lang != Lang::Cmd || t.len() == 2 => gives = true,
                // wget: a line of its settings, or a program that is asked for the password.
                "e" | "execute" if name == "execute" || !next().is_some_and(|v| v.text.contains("://")) => runs = true,
                "use-askpass" | "libcurl" | "engine" => runs = true,
                "H" | "header" | "A" | "user-agent" | "referer" | "U" => if let Some(v) = next() { along.push(v); },
                "o" | "output" | "OutFile" | "output-document" | "D" | "dump-header" | "c" | "cookie-jar" | "save-cookies" | "trace" | "trace-ascii" | "stderr" | "etag-save" | "hsts" | "alt-svc" | "output-file" | "append-output" | "warc-file" | "rejected-log" => if let Some(v) = next().filter(|v| !matches!(v.text.as_str(), "-" | "%")) { to.push(v); },
                "output-dir" | "P" | "directory-prefix" => folder = next(),
                "w" | "write-out" => if let Some(v) = next() {
                    if v.text.starts_with('@') { me.reading(&Word { text: v.text.trim_start_matches('@').to_string(), ..v.clone() }, text); }
                    runs |= v.text.contains("%output{");
                },
                "x" | "proxy" | "preproxy" | "socks4" | "socks5" | "socks5-hostname" | "socks4a" | "resolve" | "connect-to" | "doh-url" | "dns-servers" | "unix-socket" | "abstract-unix-socket" => { other = true; if value.is_none() { i += 1; } }
                "url" => if let Some(v) = next() { asked.push(v); },
                "C" | "h" | "m" | "r" | "y" | "Y" | "z" | "max-time" | "connect-timeout" | "retry" | "retry-delay" | "retry-max-time" | "range" | "max-redirs" | "limit-rate" | "continue-at" | "cacert" | "capath" | "ciphers" | "interface" | "tls-max" | "timeout" | "tries" | "wait" | "quota" | "accept" | "reject" | "domains" | "level" if value.is_none() => i += 1,
                _ => {}
            }
        }
        if is_named_there { for a in &asked { let name = a.text.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string(); to.push(Word { text: folder.as_ref().map_or(name.clone(), |f| format!("{}\\{name}", f.text)), open: a.open || folder.as_ref().is_some_and(|f| f.open), ..Word::default() }); } }
        else if let Some(f) = folder { to.push(f); }
    } else {
        gives = ["body", "infile", "form", "usedefaultcredentials", "credential", "certificate", "certificatethumbprint", "authentication", "token", "proxycredential", "custommethod"].iter().any(|f| w.flag(f)) || w.after("method").is_some_and(|m| m.open || !matches!(m.text.to_lowercase().as_str(), "get" | "head")) || w.after("transfertype").is_some_and(|t| t.text.to_lowercase().starts_with("upload"));
        other = w.after("proxy").is_some();
        to.extend(w.after("outfile").or_else(|| w.after("destination")).cloned());
        along.extend(["headers", "useragent"].iter().filter_map(|f| w.after(f)).cloned());
        let mut skip = false;
        for (a, l) in w.all.iter().zip(&w.low) {
            if std::mem::take(&mut skip) { continue; }
            if !a.quoted && let Some(f) = l.strip_prefix('-') { skip = !(f.len() > 1 && ["uri", "source"].iter().any(|n| n.starts_with(f))) && !["usebasicparsing", "passthru", "usedefaultcredentials", "disablekeepalive", "resume", "skipcertificatecheck", "allowunencryptedauthentication", "followrellink", "asynchronous", "verbose", "force", "skiphttperrorcheck", "skipheadervalidation"].iter().any(|n| f.len() > 1 && n.starts_with(f)); continue; }
            if !to.iter().any(|t| t.text == a.text) { asked.push((*a).clone()); }
        }
    }
    let is_told = |me: &Look, v: &Word| match v.text.as_str() { "@()" => !v.named, t if v.open => me.is_fixed_table(t), t => !me.tells(t) };
    if runs { me.found(Does::Runs, "why.runs_code", text, false); }
    if gives { me.found(Does::Sends, "why.sends_out", text, false); }
    else if asked.iter().any(|a| a.open && !a.told || me.tells(&a.text)) || !along.iter().all(|a| is_told(me, a)) { me.found(Does::Sends, "why.carries", text, false); }
    if along.iter().any(|a| secret::holds(&a.text)) { me.found(Does::Rights, "why.keys", text, false); }
    if other || asked.iter().any(|a| a.text.to_lowercase().starts_with("file:") || places::is_elsewhere(&a.text)) { me.found(Does::Unknown, "why.elsewhere", text, false); }
    for a in asked.iter().filter(|a| !a.open || a.told).take(20) { match me.one_by_one(&a.text) { Some(all) => for one in all { if a.told && (one.to_lowercase().starts_with("file:") || places::is_elsewhere(&one)) { me.found(Does::Unknown, "why.elsewhere", text, false); } me.goes(&one, text); }, None => me.found(Does::Sends, "why.carries", text, false) } }
    for p in &to { if !p.text.is_empty() { me.write(p, false, text); } }
}

/// Programs that only show something, and browsers: what they are given is opened, and some of what they are told makes them do something else.
pub(crate) fn begun_with(me: &mut Look, name: &str, args: &[&Word], text: &str) {
    let is_browser = crate::commands::is_browser(name);
    // How the window looks, and which of the person's own it is.
    const LOOKS: &[&str] = &["new-window", "new-tab", "incognito", "inprivate", "private-window", "private", "guest", "app", "app-id", "profile-directory", "p", "start-maximized", "start-fullscreen", "kiosk", "window-size", "window-position", "lang", "force-dark-mode", "version", "v", "h", "help", "headless", "disable-gpu", "virtual-time-budget", "hide-scrollbars", "dump-dom", "timeout", "width", "height", "search", "url", "no-first-run", "no-default-browser-check", "print-to-pdf-no-header", "no-pdf-header-footer", "force-device-scale-factor", "default-background-color", "disable-background-networking", "noerrdialogs", "disable-infobars", "disable-notifications", "mute-audio", "autoplay-policy"];
    let opened = |me: &mut Look, a: &Word| {
        let low = a.text.to_lowercase();
        if crate::command::is_address(&low) && (a.open && !a.told || me.tells(&a.text)) { me.found(Does::Sends, "why.carries", text, false); return; }
        if a.open && !a.told { if is_browser { me.found(Does::Sends, "why.carries", text, false); } else { me.reading(a, text); } return; }
        let Some(all) = me.one_by_one(&a.text) else { me.found(Does::Unknown, "why.command_unread", text, false); return };
        for one in all {
            let low = one.to_lowercase();
            let is_path = one.get(1..).is_some_and(|r| r.starts_with(':')) || one.contains('\\');
            let kind = if is_path || !is_browser { crate::Opens::File } else { crate::Opens::Address };
            // Something in the folder one stands in: "a.pdf".
            let is_page = is_path || low.contains([':', '/']) || !crate::places::runs_when_opened(&one);
            // A page of the person's own shows itself, also when a program would run it.
            let why = if low.starts_with("data:") || low.starts_with("javascript:") { Some("why.runs_code") } else if is_browser && is_path && !places::is_elsewhere(&one) || !is_page { None } else { places::open(&one, kind).filter(|w| *w != "why.not_address") };
            if let Some(why) = why { me.found(Does::Runs, why, text, false); }
            if crate::command::is_address(&low) { me.goes(&one, text); }
        }
    };
    for a in args {
        // `-ArgumentList "--new-window https://…"`: several in one.
        let many: Vec<Word> = if a.quoted && a.text.trim_start().starts_with('-') && a.text.contains(' ') { a.text.split_whitespace().map(|t| Word { text: t.to_string(), ..(*a).clone() }).collect() } else { vec![(*a).clone()] };
        for a in &many {
            let is_switch = a.text.starts_with('-') && a.text.len() > 1;
            if is_browser && is_switch {
                let whole = a.text.trim_start_matches('-');
                let (key, value) = whole.split_once('=').map_or((whole, None), |(k, v)| (k, Some(v)));
                let key = key.to_lowercase();
                if matches!(key.as_str(), "print-to-pdf" | "screenshot") { let to = Word { text: value.map_or(if key == "screenshot" { "screenshot.png" } else { "output.pdf" }, |v| v).trim_matches('"').to_string(), ..a.clone() }; me.write(&to, false, text); }
                else if a.open && value.is_none() && !a.told || !LOOKS.contains(&key.as_str()) && !START_PROCESS.contains(&key.as_str()) { me.found(Does::Guards, "why.guard", text, false); }
                else if let Some(v) = value.filter(|_| matches!(key.as_str(), "app" | "url")) { let to = Word { text: v.trim_matches('"').to_string(), ..a.clone() }; opened(me, &to); }
            } else if !is_switch && !(a.text.starts_with('/') && a.text.len() <= 3) && (is_browser || crate::command::is_address(&a.text.to_lowercase()) || a.text.contains(['\\', '.'])) { opened(me, a); }
        }
    }
}
/// Whether a program that shows files is only told how to look, and which files: nothing that makes it write, run or send something.
pub(crate) fn is_how_it_looks(me: &mut Look, name: &str, args: &[&Word]) -> bool {
    const HOW: &[&str] = &["fullscreen", "full-screen", "fs", "loop", "repeat", "no-loop", "no-repeat", "random", "play-and-exit", "play-and-pause", "play-and-stop", "no-video-title-show", "qt-minimal-view", "no-qt-privacy-ask", "started-from-file", "one-instance", "no-one-instance", "new-instance", "new-window", "reuse-window", "start-time", "stop-time", "run-time", "volume", "rate", "speed", "start", "end", "page", "zoom", "presentation", "slideshow", "start-maximized", "maximized", "minimized", "windowed", "norestore", "nologo", "no-splash", "nosplash", "nofirststartwizard", "nolockcheck", "nodefault", "view", "show", "writer", "calc", "draw", "impress", "read-only", "readonly", "ro", "goto", "line", "mail", "addressbook", "calendar"];
    // `thunderbird -compose "to='…',attachment='…'"` opens a letter that nobody has sent: to send it is asked about.
    let mut is_letter = false;
    for a in args {
        if a.open && !a.told { return false; }
        let Some(all) = me.one_by_one(&a.text) else { return false };
        for one in all {
            let one = one.trim();
            // What stands between blanks is a word of its own to the program, whatever it was one of here. (With \" nobody knows where one ends.)
            if one.contains("\\\"") || is_unclear(one) { return false; }
            // (What the command gives as one, the program gets as one. What `Start-Process` is given it puts in one line, with nothing around it.)
            let many = if me.is_in_line || one.contains('"') { crate::commands::apart(one) } else { vec![Word { text: one.to_string(), quoted: true, ..Word::default() }] };
            let is_told = |w: &Word| w.text.trim_start().starts_with([':', '/']) || w.text.trim_start().starts_with('-') && w.text != "-";
            if is_letter && !many.iter().any(is_told) { is_letter = false; continue; }
            for w in many {
                let low = w.text.trim().to_lowercase();
                if std::mem::take(&mut is_letter) && !is_told(&w) { continue; }
                if name == "thunderbird" && matches!(low.as_str(), "-compose" | "--compose") { is_letter = true; continue; }
                // `:sout=…` is for the file before it, in VLC.
                if low.starts_with(':') { return false; }
                // From the net, or with macros in it.
                if crate::command::is_address(&low) || ["docm", "dotm", "xlsm", "xltm", "xlam", "xlsb", "pptm", "potm", "ppsm", "ppam", "sldm", "xll", "iqy", "slk"].iter().any(|e| low.rsplit_once('.').is_some_and(|(_, end)| end.starts_with(e))) { return false; }
                if low == "-" || !low.starts_with(['-', '/']) { continue; }
                // `/s` shows a presentation, `/n` opens a window of its own, `/r` only reads. (`/m` runs a macro, `/p` and `/t` print.)
                if matches!(low.as_str(), "/s" | "/n" | "/e" | "/r" | "/w" | "/q" | "/x") { continue; }
                let (key, value) = low.trim_start_matches('-').split_once('=').map_or((low.trim_start_matches('-').to_string(), ""), |(k, v)| (k.to_string(), v));
                if !(HOW.contains(&key.as_str()) || START_PROCESS.contains(&key.as_str())) || !value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '%')) { return false; }
            }
        }
    }
    true
}
/// Where a word ends in it nobody can tell from here: a quote that is not closed, or one with a \ before it and blanks beside it.
fn is_unclear(t: &str) -> bool { t.replace("\\\"", "").matches('"').count() % 2 == 1 || t.contains("\\\\\"") || t.contains(char::is_whitespace) && (t.contains("\\\"") || t.ends_with('\\')) }
/// LibreOffice: without a window it reads what it is given and writes the same with another ending. With one it opens it.
pub(crate) fn office(me: &mut Look, w: &Words, text: &str) {
    // Several in one text, or a name with blanks in it.
    let is_many = |t: &str| t.trim().contains(char::is_whitespace) && { let all = crate::commands::apart(t); all.iter().any(|w| w.text.starts_with('-') && w.text != "-" || w.text.find(':').is_some_and(|i| i != 1)) };
    for a in w.all { let all = if a.open && a.told { me.one_by_one(&a.text).unwrap_or_default() } else { vec![a.text.clone()] }; if all.iter().any(|t| is_unclear(t) || a.open && a.told && is_many(t)) { me.found(Does::Runs, "why.can_run", text, false); return; } }
    let in_line = me.is_in_line;
    let all: Vec<Word> = w.all.iter().flat_map(|a| if !a.open && (in_line || a.text.contains('"')) && is_many(&a.text) { crate::commands::apart(&a.text) } else { vec![Word { text: a.text.trim_matches('"').to_string(), ..(*a).clone() }] }).collect();
    let (mut to, mut into, mut files) = (None, None, Vec::new());
    let mut rest = all.iter();
    me.acts = true;
    while let Some(a) = rest.next() {
        let low = a.text.to_lowercase();
        let Some(key) = low.strip_prefix('-') else {
            // macro:///x and vnd.sun.star.script:x run something.
            if low.starts_with("macro:") || low.starts_with("vnd.") || low.starts_with("private:") { me.found(Does::Runs, "why.runs_code", text, false); return; }
            // An address it opens by itself, and what stands in it goes out.
            if low.find(':').is_some_and(|i| i != 1) { me.found(Does::Runs, "why.can_run", text, false); return; }
            files.push(a);
            continue;
        };
        match key.trim_start_matches('-') {
            "convert-to" => to = rest.next(),
            "outdir" => into = rest.next(),
            "infilter" => { rest.next(); }
            k if k.starts_with("infilter=") => {}
            "headless" | "invisible" | "minimized" | "norestore" | "nologo" | "nolockcheck" | "nodefault" | "nofirststartwizard" | "writer" | "calc" | "draw" | "impress" | "math" | "view" | "show" | "quickstart=no" | "version" | "help" => {}
            // It also prints, takes orders over the net, and runs what is in a file.
            "p" | "pt" => { me.found(Does::Prints, "why.prints", text, false); return; }
            _ => { me.found(Does::Runs, "why.can_run", text, false); return; }
        }
    }
    for f in &files { if places::open(&f.text, crate::Opens::File).is_some() { me.found(Does::Runs, "why.runs_file", text, false); } me.reading(f, text); }
    let Some(to) = to else { if files.iter().any(|f| f.open && !f.told) { me.found(Does::Runs, "why.can_run", text, false); } return };
    let ending = to.text.split(':').next().unwrap_or("").to_lowercase();
    if to.open || ending.is_empty() || !ending.chars().all(|c| c.is_ascii_alphanumeric()) { me.found(Does::Unknown, "why.command_unread", text, false); return; }
    for f in &files {
        let name = f.text.rsplit(['\\', '/']).next().unwrap_or("");
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let name = Word { text: format!("{stem}.{ending}"), open: f.open, told: f.told, ..Word::default() };
        let at = match into { Some(d) => Word { text: format!("{}\\{}", d.text.trim_end_matches(['\\', '/']), name.text), open: d.open || name.open, told: (!d.open || d.told) && (!name.open || name.told), ..Word::default() }, None => name };
        me.write(&at, false, text);
    }
}
/// What `Start-Process` itself is told.
const START_PROCESS: &[&str] = &["argumentlist", "args", "filepath", "wait", "passthru", "windowstyle", "verb", "workingdirectory", "nonewwindow"];

/// Pictures, films and documents made into others. What is read stands first or after -i, and what is written stands last or after -o.
pub(crate) fn converts(me: &mut Look, name: &str, w: &Words, text: &str) {
    me.acts = true;
    let starts = |of: &[&str]| w.low.iter().any(|a| of.iter().any(|s| a.starts_with(s)));
    // They also run other programs, take orders from a file, and send what they make to a server.
    let runs = match name { "pandoc" => starts(&["--filter", "-f=", "--lua-filter", "-l", "--pdf-engine", "--defaults", "-d", "--template", "--extract-media"]) || w.all.iter().any(|a| a.text.starts_with("-F")), "magick" | "mogrify" => w.low.iter().any(|a| a.starts_with('@') || ["msl:", "mvg:", "ephemeral:", "vid:", "win:", "x:", "show:", "text:@", "label:@", "caption:@", "pango:@"].iter().any(|s| a.starts_with(s)) || a == "-script" || a == "-write"), "ffmpeg" => starts(&["-filter_script", "-filter_complex_script", "-/", "-report", "-dump_attachment", "-attach", "-f=tee"]) || w.low.iter().any(|a| a == "tee" || a.contains("movie=") || a.starts_with("concat:") || a.contains('|')), _ => false };
    if runs { me.found(Does::Runs, "why.runs_code", text, false); return; }
    let mut own: Vec<&Word> = Vec::new();
    let mut to: Vec<&Word> = Vec::new();
    let mut from: Vec<&Word> = Vec::new();
    let mut before = "";
    for (a, l) in w.all.iter().zip(&w.low) {
        if !a.quoted && l.starts_with('-') && l.len() > 1 { before = l; continue; }
        match before {
            "-i" if name == "ffmpeg" => from.push(a), "-o" | "--output" => to.push(a),
            "" | "-y" | "-n" | "-an" | "-vn" | "-sn" | "-dn" | "-hide_banner" | "-nostdin" | "-nostats" | "-stats" | "-shortest" | "-s" | "--standalone" | "--toc" | "--linearize" | "--decrypt" | "-layout" | "-raw" | "-png" | "-jpeg" | "-lossless" | "-all" | "-auto-orient" | "-strip" | "-flip" | "-flop" | "-negate" | "-trim" | "-normalize" | "+repage" | "-append" | "+append" => own.push(a),
            _ => {}
        }
        before = "";
    }
    // `-o=x`, `--output=x`
    for a in w.all { if let Some(p) = a.text.strip_prefix("--output=") { me.write(&Word { text: p.to_string(), open: a.open, ..Word::default() }, false, text); } }
    if name == "magick" && matches!(w.at(0), "identify" | "compare" | "-version" | "-list") || name == "pdfinfo" { me.acts = false; for p in own { me.reading(p, text); } return; }
    if name == "mogrify" || name == "magick" && w.at(0) == "mogrify" {
        // Each is written in its own place, or beside it with another ending, or in another folder.
        let after = |f: &str| w.low.iter().position(|l| l == f).and_then(|i| w.all.get(i + 1)).copied();
        let (into, kind) = (after("-path"), after("-format"));
        let mut all: Vec<&Word> = own.into_iter().skip(usize::from(name == "magick")).collect();
        if let Some(l) = w.all.last().copied().filter(|l| !l.text.starts_with('-')) && !all.iter().any(|o| std::ptr::eq(*o, l)) { all.push(l); }
        for p in all {
            let (folder, file) = p.text.rsplit_once(['\\', '/']).map_or((None, p.text.as_str()), |(f, n)| (Some(f), n));
            let file = kind.map_or_else(|| file.to_string(), |k| format!("{}.{}", file.rsplit_once('.').map_or(file, |(s, _)| s), k.text));
            let text_of = into.map(|d| d.text.trim_end_matches(['\\', '/'])).or(folder).map_or_else(|| file.clone(), |f| format!("{f}\\{file}"));
            me.write(&Word { text: if into.is_some() || kind.is_some() { text_of } else { p.text.clone() }, open: p.open || into.is_some_and(|d| d.open) || kind.is_some_and(|k| k.open), told: false, ..(*p).clone() }, false, text);
        }
        return;
    }
    // What stands last is written, whatever was said before it.
    if to.is_empty() && !matches!(name, "pandoc" | "cwebp" | "dwebp") && let Some(l) = w.all.last().copied().filter(|l| !l.text.starts_with('-')) && (own.len() > 1 || !from.is_empty() || !own.iter().any(|o| std::ptr::eq(*o, l))) { own.retain(|o| !std::ptr::eq(*o, l)); to.push(l); }
    if name == "ffmpeg" { to.append(&mut own); }
    from.append(&mut own);
    for p in from { if p.text.contains("://") { me.net(&crate::command::shown(p), text); } else { me.reading(p, text); } }
    for p in to { if p.text.contains("://") { me.found(Does::Sends, "why.sends_out", text, false); } else if p.text != "-" { me.write(&Word { text: numbered(&p.text), ..(*p).clone() }, matches!(name, "pdfimages" | "pdftoppm" | "tesseract"), text); } }
}

/// `bild_%04d.png`: one after another, with a number in the name.
fn numbered(name: &str) -> String {
    let (mut out, mut rest) = (String::new(), name);
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix('d') { Some(r) => { out.push('*'); rest = r; } None => { out.push('%'); rest = after; } }
    }
    out + rest
}
/// Settings of git's for one command that only change how things look.
fn is_only_looks(setting: &str) -> bool { let k = setting.split('=').next().unwrap_or("").to_lowercase(); ["color.", "user.", "i18n.", "log.", "advice.", "column.", "status.", "diff.renames", "diff.algorithm", "diff.context", "core.quotepath", "core.longpaths", "core.autocrlf", "core.safecrlf", "core.eol", "core.precomposeunicode", "init.defaultbranch", "pull.rebase", "pull.ff", "push.default", "fetch.prune", "merge.conflictstyle", "http.postbuffer", "commit.gpgsign", "tag.gpgsign", "gc.auto", "format.pretty", "blame."].iter().any(|s| k.starts_with(s)) || k == "core.pager" && matches!(setting.split_once('=').map(|(_, v)| v), Some("cat" | "")) }

fn git(me: &mut Look, w: &Words, text: &str) {
    let ask = |me: &mut Look, d: Does, why: &'static str| me.found(d, why, text, false);
    let all = w.all;
    // `git -C folder -c a=b`, and then what is to be done.
    let mut at = 0;
    while let Some(a) = all.get(at).filter(|a| a.text.starts_with('-')) {
        at += 1;
        match a.text.as_str() {
            "-c" | "--config-env" => { if a.text != "-c" || !all.get(at).is_some_and(|k| !k.open && is_only_looks(&k.text)) { ask(me, Does::Runs, "why.command_unread"); } at += 1; }
            "-C" | "--git-dir" | "--work-tree" | "--namespace" => at += 1,
            t if t.starts_with("--exec-path=") || t.starts_with("--config-env") => ask(me, Does::Runs, "why.command_unread"),
            _ => {}
        }
    }
    let one = w.at(at);
    let rest = all.get(at + 1..).unwrap_or_default();
    let low = w.low.get(at + 1..).unwrap_or_default();
    let any = |of: &[&str]| rest.iter().any(|a| of.contains(&a.text.as_str()));
    let begins = |of: &[&str]| low.iter().any(|a| of.iter().any(|s| a.starts_with(s)));
    // One letter among several after one line: -fdx.
    let has = |c: char| rest.iter().any(|a| !a.quoted && a.text.starts_with('-') && !a.text.starts_with("--") && a.text.contains(c));
    let own: Vec<&Word> = rest.iter().copied().filter(|a| a.quoted || !a.text.starts_with('-')).collect();
    let two = own.first().map(|a| a.text.to_lowercase()).unwrap_or_default();
    let two = two.as_str();
    let force = begins(&["--force", "--hard", "--delete", "--mirror", "--prune", "--discard-changes"]) || has('D') || has('f') && one != "log" || has('d') && matches!(one, "push" | "branch" | "tag");
    // Another program is run by way of it.
    if low.iter().any(|a| ["--upload-pack", "--receive-pack", "--exec", "--open-files-in-pager", "--ext-diff", "--textconv", "--template"].iter().any(|s| a.starts_with(s)) || a.contains("ext::") || a.contains("fd::") || a.contains("://-")) { ask(me, Does::Runs, "why.command_unread"); }
    if one == "grep" && has('O') || one == "clone" && has('u') || one == "rebase" && has('x') { ask(me, Does::Runs, "why.command_unread"); }
    if matches!(one, "clone" | "init" | "submodule") { for (i, a) in rest.iter().enumerate() { let k = match a.text.as_str() { "-c" | "--config" => rest.get(i + 1).map(|k| k.text.as_str()), t => t.strip_prefix("--config=") }; if k.is_some_and(|k| !is_only_looks(k)) { ask(me, Does::Runs, "why.command_unread"); } } }
    // What it says is put in a file.
    for (i, a) in rest.iter().enumerate() {
        let is_archive = matches!(one, "archive" | "format-patch" | "bundle") && matches!(a.text.as_str(), "-o" | "--output-directory");
        if a.text == "--output" || is_archive { if let Some(p) = rest.get(i + 1) { me.write(p, one == "format-patch", text); } } else if let Some(p) = a.text.strip_prefix("--output=") { me.write(&Word { text: p.to_string(), open: a.open, ..Word::default() }, false, text); }
    }
    match one {
        "push" => if force || own.iter().any(|a| a.text.starts_with(['+', ':'])) { ask(me, Does::Destroys, "why.for_good") } else { ask(me, Does::Sends, "why.sends") },
        "checkout" | "switch" | "restore" | "stash" | "worktree" | "tag" | "branch" | "remote" | "submodule" | "notes" => {
            me.acts |= !two.is_empty() && !matches!(two, "list" | "show" | "get-url" | "status" | "summary") || matches!(one, "stash") && two.is_empty();
            // `git checkout a.txt` takes back what was written in it since: it is a file, and no branch.
            let is_file = |a: &Word| a.text.rsplit(['/', '\\']).next().and_then(|n| n.rsplit_once('.')).is_some_and(|(n, e)| !n.is_empty() && (1..=5).contains(&e.len()) && e.starts_with(|c: char| c.is_ascii_alphabetic()));
            let gone = force || (one == "checkout" && (any(&["--", "."]) || own.iter().any(|a| is_file(a)) && !has('b'))) || (one == "restore" && !(any(&["--staged", "-S"]) && !any(&["--worktree", "-W"]))) || matches!(two, "drop" | "clear" | "remove" | "rm" | "prune");
            if gone { ask(me, Does::Destroys, "why.deletes"); }
            if one == "submodule" && !two.is_empty() && !matches!(two, "status" | "summary") { ask(me, Does::Runs, "why.command_unread"); }
        }
        "reset" => { me.acts = true; if force || any(&["--merge", "--keep"]) { ask(me, Does::Destroys, "why.deletes"); } }
        "clean" => if !has('n') && !any(&["--dry-run"]) { ask(me, Does::Destroys, "why.deletes") },
        "config" => {
            let old = !matches!(two, "set" | "unset" | "get" | "list" | "edit" | "rename-section" | "remove-section");
            let sets = if old { own.len() > 1 && !begins(&["--get", "--list"]) && !any(&["-l"]) || begins(&["--unset", "--add", "--replace-all", "--rename-section", "--remove-section", "--edit"]) || any(&["-e"]) } else { !matches!(two, "get" | "list") };
            if !sets { return; }
            me.acts = true;
            let key = if old { two.to_string() } else { own.get(1).map(|a| a.text.to_lowercase()).unwrap_or_default() };
            if own.iter().any(|a| a.open) || !is_only_looks(&key) || begins(&["--file"]) || any(&["-f", "--edit", "-e"]) { ask(me, Does::Unknown, "why.command_unread"); }
        }
        "clone" | "fetch" | "pull" | "ls-remote" => {
            me.acts |= one != "ls-remote";
            // Whom it asks, and what that computer learns by it.
            for a in &own { if a.text.contains("://") || a.text.contains('@') && a.text.contains(':') { if a.open || me.tells(&a.text) { ask(me, Does::Sends, "why.carries"); } else { me.goes(&a.text, text); } } }
            if own.first().is_some_and(|a| a.open && !a.text.contains("://")) { ask(me, Does::Sends, "why.carries"); }
        }
        "bisect" => { me.acts = true; if two == "run" { ask(me, Does::Runs, "why.runs_code"); } }
        "rebase" => { me.acts = true; }
        "reflog" => if matches!(two, "expire" | "delete" | "drop") { ask(me, Does::Destroys, "why.for_good") },
        "gc" => { me.acts = true; if begins(&["--prune=now", "--prune=all"]) { ask(me, Does::Destroys, "why.for_good"); } }
        "apply" | "am" => { me.acts = true; if any(&["--unsafe-paths"]) { ask(me, Does::Unknown, "why.unsure"); } }
        "add" | "commit" | "merge" | "cherry-pick" | "revert" | "init" | "mv" | "format-patch" | "archive" | "bundle" | "update-index" => me.acts = true,
        "rm" => ask(me, Does::Destroys, "why.deletes"),
        "status" | "log" | "diff" | "show" | "blame" | "grep" | "shortlog" | "describe" | "rev-parse" | "rev-list" | "ls-files" | "ls-tree" | "cat-file" | "name-rev" | "merge-base" | "for-each-ref" | "count-objects" | "whatchanged" | "check-ignore" | "check-attr" | "var" | "version" | "help" | "" | "annotate" | "cherry" | "range-diff" | "symbolic-ref" | "show-ref" | "show-branch" | "verify-commit" | "verify-tag" | "fsck" | "hash-object" | "diff-tree" | "diff-index" | "diff-files" | "patch-id" | "column" | "stripspace" => {}
        _ => ask(me, Does::Unknown, "why.unsure"),
    }
}

/// What one of these words does, whichever tool it is said to.
fn does(name: &str, s: &str) -> Option<(Does, &'static str)> {
    Some(match s {
        // The code of the project is run when it is built, looked through or tested.
        "check" | "clippy" | "doc" | "rustdoc" | "test" | "build" | "bench" | "run" | "run-script" | "package" | "fix" | "miri" | "t" | "r" | "b" | "c" | "d" | "expand" | "nextest" | "publish" if name == "cargo" && s != "publish" => (Does::Runs, "why.runs_code"),
        "locate-project" | "pkgid" | "read-manifest" | "verify-project" | "metadata" if name == "cargo" => (Does::Reads, ""),
        "check" | "debug" | "index" | "inspect" if matches!(name, "pip" | "pip3") => (Does::Reads, ""),
        "download" | "wheel" if matches!(name, "pip" | "pip3") => (Does::Runs, "why.runs_code"),
        "pack" | "publish" | "format" | "msbuild" | "vstest" | "watch" if name == "dotnet" => (Does::Runs, "why.runs_code"),
        "pack" | "version" | "rebuild" | "start" | "stop" | "restart" if matches!(name, "npm" | "pnpm" | "yarn" | "bun") => (Does::Runs, "why.runs_code"),
        "vet" | "generate" | "tool" | "test" | "run" | "build" if name == "go" => (Does::Runs, "why.runs_code"),
        "get" | "install" if name == "go" => (Does::Installs, "why.installs"),
        "checkout" | "clone" | "browse" | "develop" if matches!(name, "gh" | "glab") => (Does::Changes, ""),
        "plan" | "validate" | "output" | "providers" if name == "terraform" => (Does::Reads, ""),
        "list" | "ls" | "status" | "show" | "search" | "info" | "view" | "describe" | "get" | "inspect" | "help" | "version" | "outdated" | "why" | "audit" | "log" | "logs" | "diff" | "ps" | "images" | "top" | "stats" | "whoami" | "doctor" | "env" | "root" | "prefix" | "ping" | "freeze" | "check-updates" | "sources" | "cat" | "tree" | "metadata" | "features" | "devices" | "history" | "port" | "home" | "bin" | "explain" | "cluster-info" | "is-active" | "is-enabled" | "list-units" | "policy" | "hash" | "export" | "locale" | "about" | "size" | "tags" | "checks" | "doc" | "config" | "current-context" | "get-contexts" | "locals" | "events" | "wait" | "bugs" | "docs" | "repo" | "fund" | "licenses" | "file" | "active" | "installed" | "validate" | "df" | "du" => (Does::Reads, ""),
        "pull" | "fetch" | "download" | "cache" | "init" | "new" | "stop" | "start" | "pause" | "unpause" | "open" | "completion" | "fmt" | "format" | "lock" | "vendor" | "tag" | "rename" | "copy" | "cp" | "sync" | "use-context" | "tidy" | "generate-lockfile" | "default" | "save"
            if !(matches!(s, "sync" | "copy" | "cp") && matches!(name, "rclone" | "aws" | "gcloud" | "az")) && !(matches!(s, "start" | "stop") && matches!(name, "systemctl" | "service" | "az" | "aws" | "gcloud")) => (Does::Changes, ""),
        "install" | "i" | "add" | "ci" | "upgrade" | "update" | "up" | "import" | "restore" | "self-update" | "dist-upgrade" | "use" | "create" if s != "create" || matches!(name, "npm" | "pnpm" | "yarn" | "bun" | "composer") => (Does::Installs, "why.installs"),
        "uninstall" | "remove" | "rm" | "delete" | "del" | "destroy" | "prune" | "purge" | "unlink" | "rmi" | "kill" | "down" | "clean" | "autoremove" | "drop" | "erase" => (Does::Destroys, if matches!(s, "uninstall" | "autoremove") || matches!(name, "winget" | "choco" | "scoop" | "npm" | "pnpm" | "yarn" | "pip" | "pip3" | "pipx" | "apt" | "apt-get" | "brew") { "why.uninstall" } else { "why.deletes" }),
        "push" | "publish" | "deploy" | "release" | "send" | "upload" | "create" | "merge" | "comment" | "close" | "reopen" | "edit" | "review" | "apply" | "submit" | "transfer" | "sync" | "copy" | "cp" | "invite" | "share" | "unpublish" | "deprecate" | "ship" => (Does::Sends, "why.sends"),
        "login" | "logout" | "auth" | "token" | "owner" | "access" | "adduser" | "configure" | "secret" | "secrets" | "tunnel" | "serve-web" => (Does::Rights, "why.rights"),
        "run" | "exec" | "test" | "build" | "bench" | "check" | "watch" | "x" | "dlx" | "shell" | "serve" | "dev" | "generate" | "bundle" | "compile" | "script" | "restart" | "enable" | "disable" | "reload" | "start" | "stop" | "rerun" => (Does::Runs, "why.runs_code"),
        _ => return None,
    })
}
/// Things and no deeds: the word after them tells what is done.
const THINGS: &[&str] = &["container", "image", "volume", "network", "context", "system", "builder", "buildx", "manifest", "plugin", "compose", "pr", "mr", "issue", "repo", "release", "workflow", "variable", "label", "gist", "project", "secret", "secrets", "auth", "extension", "alias", "ruleset", "org", "codespace", "toolchain", "target", "component", "override", "tool", "nuget", "source", "pin", "settings", "package", "packages", "mod", "work", "config", "cache", "account", "group", "node", "service", "stack", "swarm", "env", "bucket", "ci", "list", "rollout", "self", "python", "state", "workspace"];

/// One table of verbs for all tools with words of their own.
pub(crate) fn tool(me: &mut Look, name: &str, w: &Words, text: &str) {
    if name == "git" { git(me, w, text); return; }
    let ask = |me: &mut Look, d: Does, why: &'static str| me.found(d, why, text, false);
    let starts = |of: &[&str]| w.low.iter().any(|a| of.iter().any(|s| a.starts_with(s)));
    match name {
        "code" | "code-insiders" | "cursor" => {
            if starts(&["--install-extension", "--update-extensions"]) { ask(me, Does::Installs, "why.installs"); } else if starts(&["--uninstall-extension"]) { ask(me, Does::Installs, "why.uninstall"); }
            else if matches!(w.at(0), "tunnel" | "serve-web" | "agent") || starts(&["--extensions-dir", "--user-data-dir", "--extensiondevelopmentpath", "--extensiontestspath", "--inspect", "--remote-debugging", "--gpu-launcher", "--renderer-cmd-prefix", "--utility-cmd-prefix", "--no-sandbox", "--proxy-", "--add-mcp", "--disable-workspace-trust"]) { ask(me, Does::Runs, "why.runs_code"); }
            else if !starts(&["--list-extensions", "--version", "--status"]) { me.acts = true; for p in w.own() { if places::is_elsewhere(&p.text) { ask(me, Does::Unknown, "why.elsewhere"); } } }
            return;
        }
        "claude" | "codex" | "gemini" => { ask(me, Does::Runs, "why.runs_code"); return; }
        "rustc" => { if !w.any(&["--version", "-vv", "-v", "--print"]) { ask(me, Does::Runs, "why.runs_code"); } return; }
        _ => {}
    }
    // Up to three words that are no options: `gh pr list`, `docker image rm`.
    let mut words: Vec<&str> = Vec::new();
    let mut skip = false;
    for (l, a) in w.low.iter().zip(w.all) {
        if std::mem::take(&mut skip) { continue; }
        if !a.quoted && l.starts_with('-') { skip = matches!(l.as_str(), "--config" | "--manifest-path" | "--target-dir" | "--prefix" | "--context" | "--namespace" | "--kubeconfig" | "--host" | "--repo" | "--profile" | "--region" | "--project" | "--subscription" | "--userconfig" | "-n" | "--cwd" | "--dir") && !l.contains('='); continue; }
        // cargo +nightly
        if l.starts_with('+') && words.is_empty() { continue; }
        words.push(l);
        if words.len() == 3 { break; }
    }
    let nth = |n: usize| words.get(n).copied().unwrap_or("");
    let (one, two, three) = (nth(0), nth(1), nth(2));
    let force = starts(&["--force", "--hard", "--delete", "--purge", "--prune", "--mirror"]);
    // Settings for one command that make another program run.
    if name == "cargo" && starts(&["--config", "-zunstable", "-zscript"]) || matches!(name, "npm" | "pnpm" | "yarn") && starts(&["--script-shell", "--node-options", "--userconfig", "--globalconfig"]) || name == "go" && starts(&["-toolexec", "-vettool", "-exec"]) { ask(me, Does::Runs, "why.runs_code"); return; }
    // The keys of a service, in clear.
    let is_key = |s: &str| ["secret", "password", "access-key", "access-token", "get-token", "print-access", "credential", "decrypt", "private-key", "login-profile", "authorization-token"].iter().any(|k| s.contains(k));
    if name == "kubectl" && (matches!(one, "get" | "describe") && words.iter().skip(1).any(|t| t.split([',', '/']).any(|t| matches!(t, "secret" | "secrets"))) && !(one == "get" && !starts(&["-o", "--output", "--template", "-w"])) || one == "config" && starts(&["--raw"]))
        || matches!(name, "gh" | "glab") && one == "auth" && (two == "token" || starts(&["--show-token", "-t"])) || matches!(name, "az" | "aws" | "gcloud") && words.iter().any(|t| is_key(t)) || name == "op" && matches!(one, "read" | "item" | "get" | "document" | "inject" | "run") || name == "dotnet" && one == "user-secrets" { ask(me, Does::Rights, "why.keys"); return; }
    if name == "gh" && one == "api" { if w.all.iter().any(|a| matches!(a.text.as_str(), "-X" | "--method" | "-f" | "-F" | "--input" | "--field" | "--raw-field") || a.text.starts_with("-X") || a.text.starts_with("--method=") || a.text.starts_with("--input=") || a.text.starts_with("--field=")) { ask(me, Does::Sends, "why.sends_out"); } else if w.all.iter().any(|a| a.open) { ask(me, Does::Sends, "why.carries"); } return; }
    // Nothing but what begins with a line: it tells something about itself, or does what it does when nothing is said.
    if one.is_empty() {
        if matches!(name, "yarn" | "bundle") { ask(me, Does::Installs, "why.installs"); }
        else if name == "vercel" || w.low.iter().any(|a| a.starts_with('-') && !matches!(a.as_str(), "-v" | "-h" | "-?") && !["version", "help", "list", "info", "status"].iter().any(|s| a.contains(s))) { ask(me, if name == "vercel" { Does::Sends } else { Does::Unknown }, if name == "vercel" { "why.sends" } else { "why.unsure" }); }
        return;
    }
    // A list of what could be upgraded, and the same with something to do it to.
    if one == "upgrade" && name == "winget" && w.low.len() == 1 { return; }
    // `npm run` alone tells what there is. `npm init` makes a file, `npm init x` runs x.
    let is_node = matches!(name, "npm" | "pnpm" | "yarn" | "bun");
    if is_node && matches!(one, "run" | "run-script") && two.is_empty() { return; }
    if is_node && matches!(one, "init" | "audit" | "version") { if two.is_empty() { me.acts |= one == "init"; } else { ask(me, if one == "version" { Does::Runs } else { Does::Installs }, if one == "version" { "why.runs_code" } else { "why.installs" }); } return; }
    if name == "go" && one == "env" { if w.any(&["-w", "-u"]) { ask(me, Does::Unknown, "why.command_unread"); } return; }
    if name == "go" && one == "fmt" || name == "cargo" && one == "fmt" { me.acts |= !w.any(&["--check"]); return; }
    let of = |s: &str| does(name, s);
    let is_thing = |s: &str| THINGS.contains(&s) || s == "run" && matches!(name, "gh" | "glab") || matches!(name, "az" | "aws" | "gcloud") && of(s).is_none();
    let found = if !is_thing(one) { of(one) } else if two.is_empty() { Some(of(one).filter(|d| d.0 != Does::Rights || matches!(one, "login" | "logout")).unwrap_or((Does::Reads, ""))) }
        else if is_thing(two) && !three.is_empty() { of(three).or_else(|| of(two).filter(|_| two == "list")) } else { of(two).or_else(|| matches!(name, "aws").then(|| ["describe-", "list-", "get-", "head-"].iter().any(|p| two.starts_with(p)).then_some((Does::Reads, ""))).flatten()).or_else(|| of(one).filter(|d| d.0 > Does::Unknown)) };
    // Where it puts what it has found.
    for (i, l) in w.low.iter().enumerate() {
        let to = if matches!(l.as_str(), "-o" | "--output" | "--output-file" | "--out" | "--dir" | "--destination" | "--download-directory" | "-d") && matches!(name, "winget" | "gh" | "docker" | "podman" | "dotnet" | "pip" | "pip3" | "go" | "helm" | "az") { w.all.get(i + 1).map(|p| (*p).clone()) } else { l.strip_prefix("--output=").and_then(|_| w.all.get(i)).map(|a| Word { text: a.text.get(9..).unwrap_or("").to_string(), ..(*a).clone() }) };
        if let Some(p) = to && (p.text.contains(['\\', '/']) || p.text.contains('.') && !p.text.contains(['{', '='])) { me.write(&p, false, text); }
    }
    match found {
        Some((Does::Reads, _)) if !force => {}
        Some((Does::Changes, _)) if !force => me.acts = true,
        Some((d, why)) => ask(me, if d < Does::Unknown { Does::Destroys } else { d }, if why.is_empty() { "why.deletes" } else { why }),
        None => ask(me, Does::Unknown, "why.unsure"),
    }
}
