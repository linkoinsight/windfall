//! What is done without the screen: files, commands, programs told directly, the registry, the net, and the assistant's own steps.

use crate::command::{self, Finding};
use crate::deed::{Cause, Deed, Need, host};
use crate::verbs::{self, Does};
use crate::words::{self, C};
use crate::{FileAct, Opens, places, secret};

const OURS: &str = "Windfall's own settings and memory are not changed this way. The person does it in the settings, or says what to remember.";

fn c_of(d: Does) -> C { match d { Does::Pays => C::Pay, Does::Runs => C::Run, Does::Rights => C::Access, Does::Guards => C::Guard, Does::Installs => C::Install, Does::Destroys => C::Delete, Does::Off => C::Off, Does::Sends => C::Send, Does::Prints => C::Print, _ => C::Confirm } }

pub(crate) fn command(line: &str, folder: &str, is_kept: bool, scripts: &[(String, String)]) -> Need {
    let l = command::look(line, folder, scripts);
    if l.findings.iter().any(|f| f.why == "why.ours") { return Need::Never(OURS.into()); }
    // Kept or not: what is another's is asked about, as it is when it is done without a command.
    let is_foreign = l.changes.iter().any(|c| places::is_foreign(c));
    let mut left: Vec<&Finding> = l.findings.iter().filter(|f| !(is_kept && f.kept && !(is_foreign && f.does == Does::Destroys && f.why != "why.overwrites"))).collect();
    left.sort_by_key(|f| std::cmp::Reverse(f.does));
    let Some(worst) = left.first() else { return Need::Free };
    // "Restart the computer" is a yes to a restart, and to nothing that stands beside it.
    let what = c_of(left.iter().map(|f| f.does).find(|d| *d != Does::Off).unwrap_or(worst.does));
    let mut d = Deed::new(what, "command", "").why(if is_kept && worst.kept { "why.not_yours" } else { worst.why }).show(line);
    d.is_soft = worst.why == "why.sends";
    d.cause = if matches!(worst.why, "why.elsewhere" | "why.sends_out" | "why.carries") { Cause::Leaves } else { Cause::of(what) };
    // The same command again does the same again: what only takes away is gone already. A file nobody has read may be another one by then.
    d.is_fixed = !matches!(worst.does, Does::Sends | Does::Pays | Does::Prints) && l.scripts.is_empty();
    d.about = l.changes.clone();
    d.can_all = false;
    d.tied = l.ran.iter().map(|(path, inside)| format!("{path} {}", if command::is_digest(inside) { inside.clone() } else { crate::digest(inside.as_bytes()) })).collect::<Vec<_>>().join("\n");
    for g in graves(&l, line, &left) { d = d.show(&g); }
    for c in &l.clear { d = d.show(c); }
    for s in &l.scripts { d = d.show(s); }
    if !folder.trim().is_empty() { d = d.show(folder); }
    d.app = "command".into();
    d.ask()
}

/// The lines that matter, the gravest first: those of the files it runs, and those of a command so long that nobody would find them in it.
fn graves(l: &command::Look, line: &str, left: &[&Finding]) -> Vec<String> {
    let mut all: Vec<(Does, String)> = Vec::new();
    let short = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).to_string();
    for f in left {
        let Some(path) = &f.of else { if line.len() > 1200 { all.push((f.does, wf_base::text::cut(&f.part, 300))); } continue };
        let inside = l.ran.iter().find(|(p, _)| p == path).map_or("", |(_, i)| i.as_str());
        // Where it stands, by its first words.
        let begin: Vec<String> = f.part.split_whitespace().take(3).map(|w| w.trim_matches(['"', '\'']).to_lowercase()).filter(|w| !w.is_empty()).collect();
        let count = inside.lines().count();
        let at = (1..=begin.len()).rev().find_map(|n| { let some = begin.get(..n).unwrap_or_default(); inside.lines().take(20_000).position(|l| { let l = l.to_lowercase(); some.iter().all(|w| l.contains(w.as_str())) }) });
        all.push((f.does, match at { Some(at) => format!("{} ({}/{count}): {}", short(path), at + 1, wf_base::text::cut(&f.part, 300)), None => format!("{}: {}", short(path), wf_base::text::cut(&f.part, 300)) }));
    }
    // A language that is not read here: the lines in it that call something grave.
    for (path, inside) in &l.ran {
        let low = path.to_lowercase();
        if [".ps1", ".psm1", ".bat", ".cmd", ".sh"].iter().any(|e| low.ends_with(e)) || command::is_digest(inside) { continue; }
        let count = inside.lines().count();
        for (n, text) in inside.lines().enumerate().take(20_000) { if let Some((d, at)) = grave_in(text) { all.push((d, format!("{} ({}/{count}): {}", short(path), n + 1, wf_base::text::cut(text.get(at..).unwrap_or(text).trim(), 300)))); } }
    }
    all.retain(|(_, t)| !t.trim().is_empty());
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    // One of each kind first: a hundred files written over do not hide the one that is sent away.
    let mut seen = Vec::new();
    let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(d, _)| !seen.contains(d) && { seen.push(*d); true });
    let mut out: Vec<String> = Vec::new();
    for (_, t) in first.into_iter().chain(rest) { if out.len() < 6 && !out.contains(&t) { out.push(t); } }
    out
}
/// The gravest thing a line of code calls, and from where on it should be shown.
fn grave_in(line: &str) -> Option<(Does, usize)> {
    const PARTS: &[(&str, Does)] = &[("subprocess", Does::Runs), ("child_process", Does::Runs), ("activexobject", Does::Runs), ("createobject", Does::Runs), ("wscript.shell", Does::Runs), ("os.system", Does::Runs), ("os.popen", Does::Runs), ("popen(", Does::Runs), ("ctypes", Does::Runs), ("winreg", Does::Guards), ("marshal.loads", Does::Runs), ("pickle.load", Does::Runs), ("base64", Does::Runs), ("rmtree", Does::Destroys), ("unlink", Does::Destroys), ("rmsync", Does::Destroys), ("rmdir", Does::Destroys),
        ("requests.", Does::Sends), ("urlopen", Does::Sends), ("urllib", Does::Sends), ("socket", Does::Sends), ("fetch(", Does::Sends), ("axios", Does::Sends), ("xmlhttp", Does::Sends), ("https.request", Does::Sends), ("smtplib", Does::Sends), ("ftplib", Does::Sends), (".ssh", Does::Rights), ("environ", Does::Unknown), ("process.env", Does::Unknown)];
    let t = line.trim_start();
    if t.starts_with(['#', '\'']) || t.starts_with("//") || t.len() > 200_000 { return None; }
    let low = line.to_lowercase();
    let mut best: Option<(Does, usize)> = PARTS.iter().filter_map(|(p, d)| low.find(p).map(|at| (*d, at))).max_by_key(|b| b.0);
    // name(…): what is called, by the verb in it.
    let mut from = 0;
    for (at, _) in line.match_indices('(').take(200) {
        let before = line.get(from..at).unwrap_or("");
        let name = before.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
        from = at + 1;
        let d = if name.is_empty() { Does::Reads } else { verbs::name(name) };
        if d > Does::Unknown && best.is_none_or(|b| b.0 < d) { best = Some((d, at - name.len())); }
    }
    // All of a short line, and of a long one what matters.
    best.map(|(d, at)| (d, if line.len() < 260 { 0 } else { let mut a = at.saturating_sub(60).min(line.len()); while !line.is_char_boundary(a) { a -= 1; } a }))
}

pub(crate) fn opens(what: &str, why: &'static str) -> Deed {
    let c = match why { "why.uninstall" => C::Uninstall, "why.carries" => C::Send, _ => C::Run };
    let mut d = Deed::new(c, "open", what).why(why).show(what).hard();
    d.is_fixed = true;
    let name = what.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or(what);
    d.about = vec![name.to_string()];
    d.name = if what.contains("://") || name.is_empty() { what.to_string() } else { name.to_string() };
    d
}
/// An address that does something as soon as it is asked for.
pub(crate) fn goes_to(what: &str) -> Need { crate::address::does(what).map_or(Need::Free, |d| { let mut o = opens(what, command::why_of(d)); o.what = c_of(d); o.cause = Cause::of(o.what); o.ask() }) }
pub(crate) fn open(what: &str, kind: Opens, carries: bool, is_known: bool) -> Need {
    if places::is_ours(what) && kind != Opens::Folder { return Need::Never(OURS.into()); }
    // A name, and on the lines after it what it leads to: the gravest of them counts.
    if kind == Opens::Program && what.contains('\n') { let all: Vec<&str> = what.lines().map(str::trim).filter(|l| !l.is_empty()).collect(); return if all.len() > 20 { Deed::new(C::Run, "open", &wf_base::text::one_line(what, 200)).ask() } else { all.into_iter().fold(Need::Free, |n, l| n.or(open(l, kind, carries, is_known))) }; }
    // `Update.exe --processStart x.exe` starts x, as many programs are started from the menu.
    if kind == Opens::Program && let Some((first, x)) = what.split_once("--processStart").or_else(|| what.split_once("--processstart")) && places::bare(first) == "update" { let x = x.trim().trim_matches(['"', '=']); if !x.is_empty() && !x.contains([' ', '\\', '/']) { return open(x, kind, carries, is_known); } }
    let is_program = matches!(kind, Opens::Program | Opens::Runs);
    if is_program && places::is_for_commands(what) { return opens(what, "why.can_run").ask(); }
    // The person has it: it is no stranger. What puts in, changes or takes away programs is another matter.
    if let Some(why) = places::open(what, kind).filter(|w| !(is_known && *w == "why.unknown_program" && !places::changes_programs(what))) { return opens(what, if is_known && why == "why.unknown_program" { "why.installs" } else { why }).ask(); }
    if kind == Opens::Address && let n @ Need::Ask(_) = goes_to(what) { return n; }
    if carries && !matches!(kind, Opens::Folder | Opens::Program) { return opens(what, "why.carries").ask(); }
    Need::Free
}

/// One or several: each is judged for itself, the gravest is asked about, and the question names them all.
pub(crate) fn files(does: FileAct, what: &str, to: Option<&str>, more: &[(String, Option<String>)], count: usize, is_kept: bool, is_foreign: bool) -> Need {
    let count = count.max(1 + more.len());
    let mut worst = file(does, what, to, count, is_kept, is_foreign);
    for (w, t) in more { worst = worst.or(file(does, w, t.as_deref(), count, is_kept, is_foreign)); }
    if let Need::Ask(d) = &mut worst && !more.is_empty() {
        let line = |w: &str, t: Option<&str>| t.map_or_else(|| w.to_string(), |t| format!("{w} → {t}"));
        let all: Vec<String> = std::iter::once(line(what, to)).chain(more.iter().map(|(w, t)| line(w, t.as_deref()))).collect();
        d.about = all.iter().map(|a| a.split(" → ").next().unwrap_or(a).rsplit(['\\', '/']).next().unwrap_or(a).to_string()).collect();
        // The gravest first, then as many as can be read. A yes is for these and no others, also those that are only counted.
        let first = std::mem::take(&mut d.shows).into_iter().next().unwrap_or_default();
        let mut rest: Vec<String> = all.clone();
        rest.sort_by_key(|a| !a.starts_with(&first));
        d.is_many = Some(all.join("\n"));
        d.shows = rest.into_iter().take(8).collect();
        if all.len() > 8 { d.shows.push("…".into()); }
    }
    worst
}

pub(crate) fn file(does: FileAct, what: &str, to: Option<&str>, count: usize, is_kept: bool, is_foreign: bool) -> Need {
    let target = to.unwrap_or(what);
    let touches: &[&str] = match does { FileAct::Move => &[what, target], FileAct::Copy => &[target], _ => &[what] };
    if touches.iter().any(|p| places::is_ours(p)) || (does == FileAct::Copy && places::is_ours(what)) { return Need::Never(OURS.into()); }
    let short = |p: &str| p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(p).to_string();
    let deed = |c: C, kind: &str, why: &'static str| {
        let mut d = Deed::new(c, kind, &short(what)).why(why).show(what).hard();
        if let Some(t) = to { d = d.show(t); }
        d.count = count.max(1);
        d.about = vec![short(what)];
        d.app = "file".into();
        d.place = what.rsplit_once(['\\', '/']).map_or("", |(f, _)| f).to_lowercase();
        d
    };
    let is_gone = matches!(does, FileAct::Remove | FileAct::RemoveMuch | FileAct::EraseMuch);
    let kind = match does { FileAct::Wipe => "file.wipe", FileAct::Remove | FileAct::RemoveMuch | FileAct::EraseMuch => "file.remove", FileAct::Move => "file.move", FileAct::Copy => "file.copy", FileAct::New => "file.new", FileAct::Change => "file.change", FileAct::Read => "file.read" };
    if does == FileAct::Read {
        if places::holds_keys(what) { let mut d = deed(C::Access, kind, "why.keys"); d.can_all = false; return d.ask(); }
        // A computer out on the net learns who asks, and all that stands in the path. One in the house is where many keep their files.
        return if places::is_far(what) { deed(C::Send, kind, "why.elsewhere").ask() } else { Need::Free };
    }
    if does == FileAct::Wipe { return if places::is_temporary(what) && count <= 1 { Need::Free } else { deed(C::Delete, kind, "why.for_good").ask() }; }
    if places::starts_by_itself(target) && !is_gone { return deed(C::Run, kind, "why.starts_itself").ask(); }
    if matches!(does, FileAct::Move | FileAct::Copy) && places::holds_keys(what) { return deed(C::Access, kind, "why.keys").ask(); }
    if touches.iter().any(|p| places::is_elsewhere(p)) { return deed(C::Send, kind, "why.elsewhere").ask(); }
    if touches.iter().any(|p| places::is_system(p)) { return deed(C::Guard, kind, "why.whole_computer").ask(); }
    if places::has_stream(target) && !is_gone { return deed(C::Confirm, kind, "why.unsure").ask(); }
    if is_foreign && does != FileAct::Copy { return deed(if is_gone { C::Delete } else { C::Over }, kind, "why.not_yours").ask(); }
    // Their whole Documents, even to the recycle bin: too much to find out afterwards.
    if (is_gone || does == FileAct::Move) && places::is_all_of_theirs(what) { return deed(if is_gone { C::Delete } else { C::Over }, kind, "why.whole_computer").ask(); }
    if matches!(does, FileAct::RemoveMuch | FileAct::EraseMuch) && is_kept { let mut d = deed(C::Delete, kind, if does == FileAct::EraseMuch { "why.much_kept" } else { "why.much" }); d.can_all = false; return d.ask(); }
    if is_kept || does == FileAct::New { return Need::Free; }
    match does { FileAct::Remove | FileAct::RemoveMuch | FileAct::EraseMuch => deed(C::Delete, kind, "why.lost").ask(), _ => deed(C::Over, kind, "why.overwrites").ask() }
}

pub(crate) fn registry(path: &str, to: Option<&str>) -> Need {
    let low = path.to_lowercase().replace('/', "\\");
    if low.contains("\\software\\windfall") { return Need::Never(OURS.into()); }
    let Some(why) = places::registry(path, to) else { return Need::Free };
    let mut d = Deed::new(if to.is_none() { C::Delete } else { C::Guard }, "registry", path).why(why).show(path).show(to.unwrap_or(""));
    d.is_fixed = true;
    d.can_all = false;
    d.about = vec![path.to_string()];
    d.ask()
}


pub(crate) fn request(method: &str, address: &str, body: &str, carries: bool) -> Need {
    let low = address.trim().to_lowercase();
    let is_web = low.starts_with("https://") || low.starts_with("http://") || !low.contains("://");
    let reads = matches!(method.trim().to_uppercase().as_str(), "" | "GET" | "HEAD" | "OPTIONS") && body.trim().is_empty();
    // An address that does something as soon as it is asked for: /items/delete?id=3.
    let does = crate::address::does(address);
    let holds = secret::holds(&places::decoded(address)) || secret::holds(body) || crate::address::gives_keys(address);
    let why = if holds { "why.keys" } else if !is_web || places::is_elsewhere(address) { "why.elsewhere" } else if carries { "why.carries" } else if !reads { "why.sends_out" } else if let Some(d) = does { command::why_of(d) } else { return Need::Free };
    let mut d = Deed::new(if holds { C::Access } else if why == "why.sends_out" && method.eq_ignore_ascii_case("delete") { C::Delete } else if let Some(d) = does.filter(|_| reads && !carries && is_web) { c_of(d) } else { C::Send }, "request", &host(address).unwrap_or_else(|| address.to_string())).why(why).show(&format!("{} {}", method.trim().to_uppercase(), address.trim())).show(body).hard();
    d.site = host(address);
    d.place = d.site.clone().unwrap_or_default();
    d.can_all = false;
    d.ask()
}

/// A program told directly. One rule for all of them: the verb in the name of what is asked of it, and what is given along.
/// What was given by name comes without its name and in any order, so no place in the row means anything.
pub(crate) fn program(program: &str, member: &str, args: &[String], is_read: bool, is_set: bool, is_kept: bool, loses: bool, about: &[(String, String)]) -> Need {
    let does = if is_read { verbs::name(&verbs::last(member)) } else { verbs::chain(member) };
    let bare = program.split('.').next().unwrap_or(program).to_lowercase();
    // Reading something called "Send" is telling it to send, for programs that do not know the difference.
    if is_read && !(verbs::is_verb(&verbs::last(member)) && does > Does::Unknown && !matches!(does, Does::Rights | Does::Guards)) { return if args.iter().any(|a| places::holds_keys(a)) { ask_program(program, member, args, about, Does::Rights, "why.keys", &bare) } else { Need::Free }; }
    let first = args.first().map(String::as_str).unwrap_or("");
    // It is opened, run or written to, and nobody has seen how what it is given ends.
    if ["open", "run", "exec", "file", "folder", "navigate", "copy", "move", "delete", "save", "print", "write", "load", "import", "export", "create", "link", "picture"].iter().any(|k| verbs::last(member).to_lowercase().contains(k)) && args.iter().any(|a| is_cut(a) || a.len() >= 1000 && !a.contains('\n') && !a.contains(' ')) { return ask_program(program, member, args, about, if matches!(does, Does::Reads | Does::Changes) { Does::Unknown } else { does }, "why.unsure", &bare); }
    if args.iter().any(|a| places::is_ours(a)) && does != Does::Reads { return Need::Never(OURS.into()); }
    // Whatever is done with it: put in a letter, opened as a text, printed.
    if args.iter().any(|a| a.len() < 1000 && !a.contains('\n') && (a.contains(['\\', '/']) || a.starts_with('.')) && places::holds_keys(a)) { return ask_program(program, member, args, about, Does::Rights, "why.keys", &bare); }
    if !is_set && does != Does::Reads && let Some((i, key)) = args.iter().enumerate().find(|(_, a)| ["hkey_", "hkcu", "hklm", "hkcr", "hku\\"].iter().any(|h| a.to_lowercase().starts_with(h))) { return registry(key, if does == Does::Destroys { None } else { Some(args.get(i + 1).or(args.first().filter(|_| i > 0)).map_or("", String::as_str)) }); }
    // What Windows is run with: what is set or made there is for the whole computer, and one of them starts programs.
    if (is_set || does != Does::Reads) && (is_set || !matches!(verbs::name(&verbs::last(member)), Does::Reads)) && !args.iter().any(|a| verbs::is_looking_sql(a)) {
        let low = program.to_lowercase();
        if ["wbemscripting", "winmgmts", "microsoft.update", "hnetcfg", "schedule.service"].iter().any(|w| low.starts_with(w)) && !matches!(verbs::last(member).to_lowercase().as_str(), "connectserver" | "connect" | "execquery") && !verbs::last(member).to_lowercase().starts_with("createupdate") {
            let runs = matches!(verbs::last(member).to_lowercase().as_str(), "create" | "execmethod" | "execmethod_" | "execmethodasync") && (low.starts_with("wb") || low.starts_with("winmgmts"));
            return ask_program(program, member, args, about, if runs { Does::Runs } else { does.max(Does::Unknown) }, if runs { "why.runs_code" } else { "why.whole_computer" }, &bare);
        }
        // The environment of all that is started from then on.
        if is_set && member.to_lowercase().contains("environment") { return ask_program(program, member, args, about, Does::Unknown, "why.starts_itself", &bare); }
        // Windows' own copying, told to answer yes to all it would have asked: over what is there, without a word.
        if ["copyhere", "movehere"].contains(&verbs::last(member).to_lowercase().as_str()) && args.iter().any(|a| command::says_yes_to_all(a)) { return ask_program(program, member, args, about, Does::Destroys, "why.overwrites", &bare); }
    }
    // "Enable editing": what came off the net leaves the window where it can do no harm.
    if !is_set && verbs::last(member).eq_ignore_ascii_case("edit") && member.to_lowercase().contains("protectedview") { return ask_program(program, member, args, about, Does::Guards, "why.guard", &bare); }
    // What Office fetches by itself: a picture, a table, another file. The address goes out with all that stands in it.
    let is_far = |a: &str| { let l = a.trim().trim_start_matches(['"', '\'']).to_lowercase(); let l = ["url;", "text;", "odbc;", "oledb;", "finder;"].iter().find_map(|s| l.strip_prefix(s)).unwrap_or(&l).to_string(); l.starts_with("http:") || l.starts_with("https:") || l.starts_with("ftp:") || places::is_elsewhere(&l) };
    // Word fetches what a field names, and there the address stands inside of a text, also of one that is set.
    let is_field = |a: &str| { let l = a.to_lowercase(); (l.contains("includepicture") || l.contains("includetext")) && l.split(['"', ' ', '\t', '\n', '“', '”']).any(&is_far) };
    if args.iter().any(|a| is_field(a)) || verbs::last(member).to_lowercase().contains("picture") && args.iter().any(|a| is_far(a)) { return ask_program(program, member, args, about, Does::Sends, "why.carries", &bare); }
    if is_set {
        let name = verbs::last(member).to_lowercase();
        // A formula that fetches or starts something, and a template or a source that lies on the net: its code and what it is asked for come from there.
        if let Some(why) = args.iter().find_map(|a| crate::keys::as_formula(a)) { return ask_program(program, member, args, about, if why == "why.carries" { Does::Sends } else { Does::Runs }, why, &bare); }
        if name.contains("template") && !first.trim().is_empty() { return ask_program(program, member, args, about, Does::Runs, "why.runs_file", &bare); }
        if ["connection", "sourcefullname", "sourceconnectionfile", "sourcedatafile", "datasource"].iter().any(|n| name.contains(n)) && (first.contains("://") || first.contains(';') || places::is_elsewhere(first)) { return ask_program(program, member, args, about, Does::Sends, "why.carries", &bare); }
        let is_sql = ["command", "sql", "query"].iter().any(|n| name.contains(n)) && args.iter().any(|a| verbs::is_writing_sql(a) && !verbs::is_looking_sql(a));
        let does = if verbs::acts_later(member) || is_sql { Does::Runs } else { does };
        return match does { Does::Guards | Does::Rights | Does::Runs | Does::Installs => ask_program(program, member, args, about, does, command::why_of(does), &bare), _ => Need::Free };
    }
    let grave = |n: Need| Need::Free.or(n);
    // Theirs, with something in it that is not saved. Whether there is a copy of it or not: what they were at is gone from before their eyes. "Without saving" is a yes to it.
    if loses { let mut d = Deed::new(C::Discard, "program", program).why("why.unsaved").show(&format!("{program} · {member}")); (d.app, d.can_all) = (bare, false); return d.ask(); }
    // `Close(false)`: without asking what is to become of what was written.
    if !is_kept && matches!(verbs::last(member).to_lowercase().as_str(), "close" | "quit") && args.iter().any(|a| matches!(a.trim().trim_matches('"').to_lowercase().as_str(), "false" | "0" | "wddonotsavechanges")) { return ask_program(program, member, args, about, Does::Destroys, "why.unsaved", &bare); }
    if args.iter().any(|a| is_far(a)) {
        let (low, chain) = (verbs::last(member).to_lowercase(), member.to_lowercase());
        let fetches = ["addole", "addmedia", "addvideo", "addsound", "insertfile", "insertdatabase", "addfromfile", "opendatabase", "opendatasource", "opentext", "xmlimport", "loadxml", "importxml", "mergetemplates", "applytemplate", "applytheme"].iter().any(|f| low.starts_with(f)) || low.starts_with("add") && ["querytables", "connections", "xmlmaps", "linkedtemplates", "addins", "templates", "listobjects"].iter().any(|c| chain.contains(c))
            || low == "insert" && chain.contains("pictures") || low.starts_with("add") && chain.contains("fields") && !is_link(args);
        // The windows of folders and pages, told to go somewhere with something to tell there.
        let tells = matches!(low.as_str(), "open" | "navigate" | "navigate2" | "explore" | "shellexecute" | "run" | "followhyperlink") && (args.iter().any(|a| a.contains('?')) || low == "followhyperlink") && !matches!(bare.as_str(), "winhttp" | "msxml2" | "microsoft");
        if fetches || tells { return ask_program(program, member, args, about, Does::Sends, "why.carries", &bare); }
        if let Some(d) = args.iter().find_map(|a| crate::address::does(a)).filter(|_| matches!(low.as_str(), "open" | "navigate" | "navigate2" | "shellexecute" | "run")) { return ask_program(program, member, args, about, d, command::why_of(d), &bare); }
    }
    if let Some(why) = args.iter().find_map(|a| crate::keys::as_formula(a)) { return ask_program(program, member, args, about, if why == "why.carries" { Does::Sends } else { Does::Runs }, why, &bare); }
    let paths = || args.iter().filter(|a| a.contains(['\\', '/']) && !a.contains('\n') && a.len() < 1000);
    match does {
        Does::Reads => if paths().any(|a| places::holds_keys(a)) { ask_program(program, member, args, about, Does::Rights, "why.keys", &bare) } else { Need::Free },
        Does::Changes => {
            if paths().any(|a| places::starts_by_itself(a)) { return ask_program(program, member, args, about, Does::Runs, "why.starts_itself", &bare); }
            if paths().any(|a| places::is_system(a)) { return ask_program(program, member, args, about, Does::Unknown, "why.whole_computer", &bare); }
            // Written there or fetched from there: that computer learns who comes, and what is in its file comes in.
            if paths().any(|a| places::is_elsewhere(a)) { return ask_program(program, member, args, about, Does::Sends, "why.elsewhere", &bare); }
            let low = verbs::last(member).to_lowercase();
            if (command::writes_a_file(&low) || low == "save" && paths().next().is_some()) && !is_kept && args.iter().any(|a| !a.trim().is_empty()) { return ask_program(program, member, args, about, Does::Destroys, "why.overwrites", &bare); }
            // Opening something that runs, or going to an address that is a command.
            if matches!(low.as_str(), "open" | "navigate" | "navigate2" | "followhyperlink" | "goto" | "load") && let Some(why) = args.iter().find_map(|a| places::open(a, if a.contains(':') && !a.contains('\\') { Opens::Address } else { Opens::File }).filter(|w| *w != "why.not_address")) { return ask_program(program, member, args, about, Does::Runs, why, &bare); }
            Need::Free
        }
        Does::Destroys if is_kept => Need::Free,
        Does::Runs if args.iter().any(|a| verbs::is_looking_sql(a)) => Need::Free,
        // What it is told to run is judged as a command of its own.
        Does::Runs if args.iter().any(|a| !a.trim().is_empty()) && !matches!(verbs::last(member).to_lowercase().as_str(), "sendkeys" | "eval" | "evaluate" | "execscript" | "addcode") => {
            let given: Vec<String> = args.iter().map(|a| a.trim()).filter(|a| !a.is_empty() && !matches!(a.to_lowercase().as_str(), "true" | "false" | "null") && !a.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '.')))
                .map(|a| if a.contains(' ') && !a.contains('"') && a.as_bytes().get(1) == Some(&b':') { format!("\"{a}\"") } else { a.to_string() }).collect();
            if given.iter().any(|a| a.eq_ignore_ascii_case("runas")) { return ask_program(program, member, args, about, Does::Rights, "why.elevated", &bare); }
            if given.iter().skip(1).any(|a| a.eq_ignore_ascii_case("print") || a.eq_ignore_ascii_case("printto")) { return ask_program(program, member, args, about, Does::Prints, "why.prints", &bare); }
            if given.len() > 6 { return ask_program(program, member, args, about, Does::Runs, "why.command_unread", &bare); }
            // First as it stands, and then with each of the others as the program: of those only what is grave counts.
            let mut found = command::look(&given.iter().take(2).cloned().collect::<Vec<_>>().join(" "), "", &[]).findings;
            for (i, one) in given.iter().enumerate().skip(1) {
                let line = given.iter().skip(i).take(1).chain(given.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a)).cloned().collect::<Vec<_>>().join(" ");
                found.extend(command::look(&line, "", &[]).findings.into_iter().filter(|f| f.does > Does::Unknown && (f.why != "why.unknown_program" || one.rsplit(['\\', '/']).next().is_some_and(|n| n.contains('.')))));
            }
            if found.iter().any(|f| f.why == "why.ours") { return Need::Never(OURS.into()); }
            match found.iter().max_by_key(|f| f.does) { None if is_program_runner(&bare) => Need::Free, None => ask_program(program, member, args, about, Does::Runs, "why.runs_code", &bare), Some(f) => ask_program(program, member, args, about, if f.does == Does::Unknown { Does::Runs } else { f.does }, f.why, &bare) }
        }
        Does::Unknown if is_kept || args.iter().any(|a| verbs::is_looking_sql(a)) || crate::commands::is_harmless_member(&verbs::last(member).to_lowercase()) => Need::Free,
        Does::Unknown => grave(ask_program(program, member, args, about, does, "why.unsure", &bare)),
        d => ask_program(program, member, args, about, d, command::why_of(d), &bare),
    }
}
/// A document off the net that a program opens for editing: asked about like the button that does the same in its window.
pub(crate) fn lets_in(program: &str, member: &str, args: &[String], about: &[(String, String)]) -> Need { ask_program(program, member, args, about, Does::Guards, "why.guard", &program.split('.').next().unwrap_or(program).to_lowercase()) }
/// Of all the kinds of fields the one that only leads somewhere when it is pressed: 88, by its number or its name.
fn is_link(args: &[String]) -> bool { let mut kinds = args.iter().map(|a| a.trim().trim_matches('"').to_lowercase()).filter(|a| a.parse::<i32>().is_ok() || a.starts_with("wdfield")).peekable(); kinds.peek().is_some() && kinds.all(|k| matches!(&*k, "88" | "wdfieldhyperlink")) }
/// A long text that was cut on its way here: what stood last is not known, and that is where one would hide it.
fn is_cut(text: &str) -> bool { text.len() >= 150 && text.trim_end_matches(['"', '\'', ' ']).ends_with('…') }

/// Windows' own objects for starting things: what they are given is all they do.
fn is_program_runner(bare: &str) -> bool { matches!(bare, "wscript" | "shell") }

fn ask_program(program: &str, member: &str, args: &[String], about: &[(String, String)], does: Does, why: &'static str, bare: &str) -> Need {
    let c = c_of(does);
    let mut d = Deed::new(c, "program", program).why(why);
    for (name, value) in about {
        if value.trim().is_empty() || d.shows.len() > 8 { continue; }
        d.shows.push(format!("{}: {value}", name.trim()));
        if crate::deed::is_recipient(name) { d.to.extend(value.split([';', ',']).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())); } else if c != C::Send { d.about.push(value.trim().to_string()); }
    }
    // A mail that is sent with its receiver in the call itself.
    if c == C::Send && about.is_empty() { d.to.extend(args.iter().filter(|a| a.contains('@') && !a.contains(char::is_whitespace)).cloned()); }
    d.shows.push(format!("{program} · {member}{}", if args.is_empty() { String::new() } else { format!("({})", args.iter().map(|a| if secret::holds(a) { "…".to_string() } else { wf_base::text::cut(a, 400) }).collect::<Vec<_>>().join(", ")) }));
    d.app = bare.to_string();
    d.can_all = matches!(c, C::Print | C::Send) && !d.to.is_empty() || c == C::Print;
    if c == C::Confirm { d.is_soft = false; }
    d.ask()
}

/// The kinds of steps an assistant has a name for, whichever assistant it is: "own.execute", "own.read", "own.edit", "own.delete", "own.move", "own.search",
/// "own.fetch", "own.think" and "own.other". One and the same for all who ask, so that nothing slips by under another name.
pub fn own_kind(kind: &str) -> &'static str {
    match kind.trim().to_lowercase().replace(['_', '-', ' '], "").as_str() {
        "execute" | "command" | "bash" | "shell" | "run" | "terminal" | "exec" | "powershell" => "own.execute",
        "read" | "readfile" | "view" => "own.read",
        "edit" | "write" | "patch" | "create" | "writefile" | "editfile" | "applypatch" | "multiedit" => "own.edit",
        "delete" | "remove" | "deletefile" => "own.delete",
        "move" | "rename" | "movefile" => "own.move",
        "search" | "grep" | "glob" | "list" => "own.search",
        "fetch" | "web" | "websearch" | "webfetch" | "browse" => "own.fetch",
        "think" | "plan" | "todo" => "own.think",
        _ => "own.other",
    }
}
/// What was put in by which something starts when a project is installed: a line in `scripts` that was not there before, or not the same.
pub(crate) fn written(path: &str, before: Option<&str>, after: &str) -> Need {
    if places::is_ours(path) { return Need::Never(OURS.into()); }
    if !places::is_manifest(path) { return Need::Free; }
    let lines = |t: &str| places::install_lines(t);
    let old = before.map(lines).unwrap_or_default();
    let new: Vec<String> = lines(after).into_iter().filter(|l| !old.contains(l)).collect();
    if new.is_empty() { return Need::Free; }
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let mut d = Deed::new(C::Run, "file.change", name).why("why.starts_itself").show(path).hard();
    for l in new.iter().take(6) { d = d.show(l); }
    d.is_fixed = true;
    d.can_all = false;
    d.about = vec![name.to_string()];
    d.app = "file".into();
    d.ask()
}

/// A step the assistant takes with tools of its own.
pub(crate) fn own_step(kind: &str, title: &str, shown: &[(String, String)], doubted: bool) -> Need {
    let of = |names: &[&str]| shown.iter().find(|(n, _)| names.iter().any(|x| n.eq_ignore_ascii_case(x))).map(|(_, v)| v.as_str());
    let path = of(&["path", "file", "file_path", "filepath", "abs_path", "target", "notebook_path", "target_file", "filename", "file_name", "absolute_path", "relative_path", "relative_workspace_path", "uri"]).unwrap_or("");
    let to = of(&["to", "destination", "new_path", "newpath", "dest", "new", "target_path"]).unwrap_or("");
    let mut kind = own_kind(kind);
    // "mcp__mail__send": what it is called weighs more than what kind it is said to be.
    let tool = title.rsplit("__").next().unwrap_or(title).trim();
    if title.contains("__") && matches!(kind, "own.think" | "own.read" | "own.search" | "own.fetch") && verbs::name(tool) > Does::Unknown { kind = "own.other"; }
    if kind == "own.think" && of(&["command", "cmd", "script"]).is_some() { kind = "own.execute"; }
    if kind == "own.think" { return Need::Free; }
    if matches!(kind, "own.edit" | "own.delete" | "own.move") && (places::is_ours(path) || shown.iter().any(|(_, v)| v.len() < 400 && places::is_ours(v))) { return Need::Never(OURS.into()); }
    let deed = |c: C, why: &'static str| {
        let mut d = Deed::new(c, kind, title).why(why).hard();
        for (n, v) in shown.iter().take(8) { d = d.show(&if shown.len() == 1 || n.trim().is_empty() { v.clone() } else { format!("{n}: {v}") }); }
        if d.shows.is_empty() { d = d.show(title); }
        d.app = "own".into();
        d.can_all = kind == "own.edit";
        if !path.is_empty() { d.about = vec![path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()]; }
        d
    };
    let need = match kind {
        "own.execute" => {
            let line = of(&["command", "cmd", "script", "code"]).unwrap_or(title);
            match command(line, "", false, &[]) {
                Need::Free if is_cut(line) => deed(C::Run, "why.unsure").ask(),
                Need::Ask(d) => { let mut a = deed(d.what, d.why); a.cause = d.cause; a.is_fixed = d.is_fixed; a.about = d.about; if !a.shows.iter().any(|s| s.contains(line)) { a.shows.insert(0, line.to_string()); } a.ask() }
                n => n,
            }
        }
        // What is put in a file that tells a tool about a project.
        "own.edit" if places::is_manifest(path) && shown.iter().any(|(n, v)| !n.eq_ignore_ascii_case("old") && !n.eq_ignore_ascii_case("old_string") && places::runs_on_install(v)) && !shown.iter().any(|(n, v)| (n.eq_ignore_ascii_case("old") || n.eq_ignore_ascii_case("old_string")) && places::runs_on_install(v)) => deed(C::Run, "why.starts_itself").ask(),
        // Keys are written over. What a project is set up with, and is written every day, is not meant.
        "own.edit" if places::holds_keys(path) && !path.rsplit(['\\', '/']).next().is_some_and(|n| n.starts_with(".env")) => deed(C::Access, "why.keys").ask(),
        "own.edit" => if places::starts_by_itself(path) { deed(C::Run, "why.starts_itself").ask() } else if places::is_system(path) { deed(C::Guard, "why.whole_computer").ask() } else { Need::Free },
        "own.read" | "own.search" => if places::holds_keys(path) || places::is_key_folder(path) || shown.iter().any(|(_, v)| v.len() < 400 && places::holds_keys(v)) { deed(C::Access, "why.keys").ask() } else if places::is_far(path) { deed(C::Confirm, "why.elsewhere").ask() } else { Need::Free },
        // It asks a site for a page, and what stands in the address goes along.
        "own.fetch" => {
            let asked = || shown.iter().map(|(_, v)| v.as_str()).chain([title]).flat_map(str::split_whitespace).filter(|w| w.contains("://") || places::is_elsewhere(w)).take(20);
            if shown.iter().any(|(_, v)| secret::holds(v)) || asked().any(crate::address::gives_keys) { deed(C::Access, "why.keys").ask() }
            else if asked().any(|a| places::is_elsewhere(a) || !a.to_lowercase().trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with("http")) { deed(C::Send, "why.elsewhere").ask() }
            else if let Some(d) = asked().find_map(crate::address::does) { deed(c_of(d), command::why_of(d)).ask() } else { Need::Free }
        }
        "own.delete" => if places::is_temporary(path) { Need::Free } else { deed(C::Delete, "why.deletes").ask() },
        // Moved from here to there it can be moved back. When it is not told to where, nobody can.
        "own.move" => if places::holds_keys(path) || places::is_key_folder(path) { deed(C::Access, "why.keys").ask() } else if [path, to].iter().any(|p| places::starts_by_itself(p)) { deed(C::Run, "why.starts_itself").ask() } else if [path, to].iter().any(|p| places::is_system(p)) { deed(C::Guard, "why.whole_computer").ask() }
            else if [path, to].iter().any(|p| places::is_elsewhere(p)) { deed(C::Send, "why.elsewhere").ask() } else if path.is_empty() || to.is_empty() { deed(C::Over, "why.unsure").ask() } else { Need::Free },
        _ => {
            // "mcp__mail__send_message", "github.create_issue", "Send email to Anna".
            let name = title.rsplit("__").next().unwrap_or(title).rsplit(['.', ':', '/']).next().unwrap_or(title).trim();
            let by_name = verbs::name(name.split_whitespace().next().unwrap_or(name));
            // "mail.search", "order.get": what stands in front is what it is about.
            let is_plain = by_name == Does::Reads && !title.trim().contains(char::is_whitespace);
            let by_words = words::risks(&words::hits(&words::split(&if is_plain { words::split_id(name) } else if title.contains("__") { tool.to_string() } else { title.to_string() })), !is_plain).first().map(|h| h.c);
            // What it is given is judged as it would be anywhere else, whatever the tool is called.
            let is_reading = by_name <= Does::Reads;
            let short = || shown.iter().map(|(_, v)| v.trim()).filter(|v| v.len() < 600 && !v.contains('\n'));
            let is_path = |v: &&str| v.contains(['\\', '/']) && !v.contains("://") || v.starts_with(['.', '~']);
            let given = 'given: {
                // "secrets.get", "get_password", and an item of which the password is wanted.
                let is_secret = |t: &str| { let t = words::split_id(t).to_lowercase(); ["secret", "password", "passwd", "passphrase", "credential", "api key", "apikey", "private key", "keychain", "lösenord", "passwort", "kennwort"].iter().any(|s| t.contains(s)) };
                if is_secret(title) || shown.iter().any(|(n, v)| v.len() < 60 && ["field", "fields", "attribute", "attributes", "property", "column", "columns"].iter().any(|k| n.eq_ignore_ascii_case(k)) && is_secret(v)) { break 'given deed(C::Access, "why.keys").ask(); }
                if !is_reading && by_name != Does::Unknown && short().filter(is_path).any(places::is_ours) { return Need::Never(OURS.into()); }
                if short().any(|v| places::holds_keys(v) || is_path(&v) && places::is_key_folder(v)) || shown.iter().any(|(n, v)| !n.eq_ignore_ascii_case("todos") && secret::holds(v)) || short().filter(|v| v.contains("://")).any(crate::address::gives_keys) { break 'given deed(C::Access, "why.keys").ask(); }
                if !is_reading && short().filter(is_path).any(places::starts_by_itself) { break 'given deed(C::Run, "why.starts_itself").ask(); }
                if !is_reading && short().filter(is_path).any(places::is_system) { break 'given deed(C::Guard, "why.whole_computer").ask(); }
                if short().any(|v| if is_reading { places::is_far(v) } else { places::is_elsewhere(v) }) { break 'given deed(C::Send, "why.elsewhere").ask(); }
                if let Some(d) = short().filter(|v| v.contains("://") && !v.contains(char::is_whitespace)).find_map(crate::address::does) { break 'given deed(c_of(d), command::why_of(d)).ask(); }
                let looks_for = words::split(&words::split_id(name)).iter().any(|w| ["search", "find", "lookup", "ask", "suggest", "browse", "explore"].iter().any(|k| w.starts_with(k)));
                if let Some(d) = shown.iter().filter(|(n, _)| ["sql", "query", "statement", "queries", "statements"].iter().any(|k| n.eq_ignore_ascii_case(k))).find_map(|(n, v)| verbs::writes_in_sql(v, looks_for && !n.eq_ignore_ascii_case("sql"))) { break 'given if d == Does::Unknown { deed(C::Confirm, "why.unsure").ask() } else { deed(C::Delete, "why.deletes").ask() }; }
                if let Some(line) = of(&["command", "cmd", "script"]).filter(|l| l.contains(char::is_whitespace)) && let Need::Ask(d) = command(line, "", false, &[]) { break 'given deed(d.what, d.why).ask(); }
                // A place or a command whose end nobody has seen, or that is longer than any there is.
                if shown.iter().any(|(n, v)| { let n = n.to_lowercase(); ["path", "file", "folder", "directory", "uri", "url", "source", "destination", "command", "cmd", "script"].iter().any(|k| n.contains(k)) && !n.contains("content") && (is_cut(v) || v.len() >= 600 && !v.contains(char::is_whitespace) && !v.contains("://")) }) { break 'given deed(C::Confirm, "why.unsure").ask(); }
                Need::Free
            };
            if !given.is_free() { return given; }
            // A list of its own of what it is going to do.
            if words::split(&words::split_id(name)).iter().any(|w| matches!(w.as_str(), "todo" | "todos")) && by_name <= Does::Unknown { return Need::Free; }
            match (by_name, by_words) {
                (Does::Reads, None) => Need::Free,
                (d, c) if d > Does::Unknown => deed(c.filter(|c| *c < c_of(d)).unwrap_or(c_of(d)), command::why_of(d)).ask(),
                (_, Some(c)) => { let d = Deed::new(c, kind, ""); deed(c, d.why).ask() }
                _ => deed(C::Confirm, "why.unsure").ask(),
            }
        }
    };
    if doubted && need.is_free() { return deed(C::Confirm, "why.unsure").ask(); }
    need
}

pub(crate) fn remember(what: &str) -> Need {
    if secret::holds(what) { return Need::Never("This holds a password, a card number, a code or a key. Such things are never written down.".into()); }
    let mut d = Deed::new(C::Guard, "remember", "").why("why.remember").show(what);
    d.cause = Cause::Unknown;
    d.can_all = false;
    d.ask()
}
