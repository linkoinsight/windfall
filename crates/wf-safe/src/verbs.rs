//! What a name in code does, by the verb in it: `DeleteFile`, `Remove-Item`, `mail.Send`, `gh release create`, a tool of another program's called `send_message`.
//! One table for all of them, so that no program needs a list of its own.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Does { /** Looks, counts, shows. */ Reads, /** Can be put back, or changes nothing that lasts. */ Changes, /** Nobody can tell from the name. */ Unknown, Prints, /** Reaches somebody, or another computer. */ Sends, Off, /** What was there is gone. */ Destroys, Installs, Guards, Rights, Runs, Pays }

const TABLE: &[(Does, &str)] = &[
    (Does::Pays, "pay buy purchase checkout order donate transfer charge subscribe refund bid"),
    (Does::Runs, "run exec execute shell shellexecute invoke eval evaluate launch spawn sendkeys createprocess winexec runas callbyname addcode addscript executestatement activatemenuitem selectmenuitem dde ddeexecute executeexcel4macro onaction runmacro registerxll loadlibrary injectjs executescript scheduletask ontime onkey onentry onload onopen onclose onsave ondoubleclick onsheetactivate onsheetdeactivate oncalculate onrepeat onundo ondata onwindow"),
    (Does::Rights, "grant revoke impersonate login logon authorize authenticate setpassword changepassword resetpassword protect unprotect unlock elevate share invite addmember setacl setaccesscontrol setowner takeown permission permissions password credential credentials acl"),
    (Does::Guards, "disableprotection automationsecurity setexecutionpolicy trust unblock firewall defender antivirus"),
    (Does::Installs, "install uninstall reinstall register unregister deploy sideload provision addin addins enablefeature"),
    (Does::Destroys, "delete remove erase wipe purge destroy drop truncate kill terminate format shred clear empty discard reset uninstallall expunge rmdir rm del unlink overwrite prune regdelete deletefile deletefolder deletepermanently trash"),
    (Does::Off, "shutdown servicestop servicestart stopservice startservice restartservice reboot restart logoff logout lockworkstation hibernate suspend poweroff"),
    (Does::Sends, "send sendmail sendandsave post publish submit upload push tweet reply_all dial call broadcast notify email mail respond forwardto transmit release merge comment announce fax sendmessage postmessage putfile sendforreview routedocument mailmerge sendfaxoverinternet"),
    (Does::Prints, "print printout printer printpages"),
    (Does::Changes, "set put add insert create new make append write edit update change modify rename move copy cut paste save saveas close quit exit open activate select unselect deselect sort filter autofilter autofit fill merge_cells unmerge group ungroup align indent outdent bold font hide unhide enable check uncheck expand collapse zoom scroll goto navigate navigate2 back forward gohome refresh reload recalculate calculate undo redo mark flag unflag categorize pin unpin replace split join combine concat attach detach start stop pause resume play next previous connect disconnect mount wait sleep begin end commit rollback import export convert compress expandarchive extract lock schedule accept decline reply replyall forward display draft duplicate clone link unlink_cells protectview arrange resize crop rotate flip draw store cache apply assign swap push_back pop shift unshift enqueue dequeue reverse init initialize load bind raise trigger on subscribe_event redim setvalue setformula settext clearformats clearfilter clearselection clearclipboard resetzoom type typetext typeparagraph typebackspace homekey endkey moveleft moveright moveup movedown movestart moveend minimize maximize minimizeall undominimizeall tile cascade explore collapse_range autocomplete subtotal consolidate texttocolumns removeduplicates deleterow cutcopymode addcomment insertcomment"),
    (Does::Reads, "forecast predict estimate classify get read list find search look query fetch show view describe count size length exists has is can contains compare test measure validate verify inspect info status stat peek preview to tostring tolist toarray parse format_string first last item items keys values where startswith endswith indexof lastindexof substring trim trimstart trimend lower upper tolower toupper equals gettype gethashcode max min sum average round floor ceiling abs sqrt pow log enumerate browse suggest explain help version diff history blame lookup retrieve summarize analyze check_status capture screenshot ask think translate download watch monitor detect resolve match matches ismatch restrict speak beep snapshot report count_of getnamespace getdefaultfolder getitemfromid"),
];

fn map() -> &'static std::collections::HashMap<&'static str, Does> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<&'static str, Does>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| { let mut m = std::collections::HashMap::with_capacity(700); for (d, words) in TABLE { for w in words.split(' ') { m.entry(w).or_insert(*d); } } m })
}
fn of(word: &str) -> Option<Does> { map().get(word).copied() }
pub fn warm() { map(); }
/// The whole name is one verb: `Send`, and not `SentOn` or `SendUsingAccount`.
pub fn is_verb(member: &str) -> bool { of(&member.to_lowercase()).is_some() }

/// By its name it only looks: "getText", "Count".
pub fn is_looked_at(member: &str) -> bool { name(member) == Does::Reads }
/// A name that only says what something is: "ActiveWorkbook", "Value2". One with a verb in it that does more than look is none.
pub fn is_noun(member: &str) -> bool { matches!(name(member), Does::Unknown | Does::Reads) && !is_verb(member) && !acts_later(member) }

/// What a member, a cmdlet or a tool does, by its name. The first verb in it decides, unless a later word is graver than looking:
/// `GetItem` looks, `get_and_delete` destroys, `CreateUserPassword` is about rights.
pub fn name(member: &str) -> Does {
    let joined: String = member.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    if let Some(d) = of(&joined) { return d; }
    let words: Vec<String> = crate::words::split_id(member).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let mut found: Vec<Does> = words.iter().map(|w| of(w).or_else(|| singular(w)).unwrap_or(Does::Unknown)).collect();
    // "ExportAsFixedFormat", "SetNumberFormat": the format is what is set, not a disk. "StartFormat" is another matter.
    if !matches!(words.first().map(String::as_str), None | Some("start" | "begin" | "do" | "quick" | "full")) { for (w, d) in words.iter().zip(&mut found).skip(1) { if w == "format" { *d = Does::Unknown; } } }
    // "GetDeletedItems", "ListPrinters": what is looked at may be called anything. "And" and "then" begin something new.
    let Some(first) = found.iter().position(|d| *d != Does::Unknown) else { return Does::Unknown };
    let head = found.get(first).copied().unwrap_or(Does::Unknown);
    if head == Does::Reads && first == 0 {
        let after = words.iter().position(|w| matches!(w.as_str(), "and" | "then" | "or")).unwrap_or(words.len());
        return found.split_off(after.min(found.len())).into_iter().filter(|d| *d > Does::Unknown).max().unwrap_or(Does::Reads);
    }
    found.into_iter().filter(|d| *d != Does::Unknown).max().unwrap_or(Does::Unknown)
}
/// `Session.GetDefaultFolder(6).Items(1).Delete`: the last name is what is done, and one on the way counts when it is something graver by itself, as in `Reply.Send`.
pub fn chain(member: &str) -> Does {
    let parts = parts(member);
    let Some((last, way)) = parts.split_last() else { return Does::Unknown };
    // To look for something in a text, and to put something else in its place, starts no program.
    if last.eq_ignore_ascii_case("execute") && way.last().is_some_and(|w| w.eq_ignore_ascii_case("find")) { return Does::Changes; }
    // A slide show is shown.
    if last.eq_ignore_ascii_case("run") && way.last().is_some_and(|w| w.to_lowercase().starts_with("slideshow")) { return Does::Changes; }
    let does = name(last);
    if does == Does::Changes && acts_later(member) { return Does::Runs; }
    // "Comment", "Permission" and "AddIns" are also things one may look at.
    let is_thing = |d: Does, w: &str| w == "comment" || does == Does::Reads && matches!(d, Does::Rights | Does::Guards | Does::Installs);
    way.iter().filter_map(|w| { let w = w.to_lowercase(); of(&w).filter(|d| *d > Does::Unknown && !is_thing(*d, &w)) }).fold(does, Does::max)
}
/// What is put in these does something by itself, later, with nobody there: the rules of a mailbox, code in a document, what sets a task going.
pub fn acts_later(member: &str) -> bool { parts(member).split_last().is_some_and(|(_, way)| way.iter().any(|w| ["rules", "rule", "getrules", "vbproject", "vbcomponents", "codemodule", "triggers", "trigger"].iter().any(|n| w.eq_ignore_ascii_case(n)))) }
/// A document that a program is given so stands outside of the window where what came off the net can do no harm: `Documents.Open`, `Workbooks.OpenText`, and
/// `Documents.Add` with one to begin from. That window itself is `ProtectedViewWindows.Open`.
pub fn opens_to_edit(member: &str) -> bool {
    let p = parts(member);
    let [.., of, does] = &p[..] else { return false };
    let (of, does) = (of.to_lowercase(), does.trim_start_matches('_').to_lowercase());
    matches!(of.as_str(), "documents" | "workbooks" | "presentations") && (does.starts_with("open") || does == "add")
}
/// The last name in it.
pub fn last(member: &str) -> String { parts(member).pop().unwrap_or_default() }
/// The names in it, without what stands in brackets.
fn parts(member: &str) -> Vec<String> {
    let mut depth = 0u32;
    let mut out = vec![String::new()];
    for c in member.chars().take(4000) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '.' | ':' if depth == 0 => out.push(String::new()),
            c if depth == 0 && !c.is_whitespace() => if let Some(l) = out.last_mut() { l.push(c); },
            _ => {}
        }
    }
    out.retain(|p| !p.is_empty());
    out
}
/// "sends", "deletes".
fn singular(w: &str) -> Option<Does> { w.strip_suffix('s').and_then(of).filter(|d| matches!(d, Does::Sends | Does::Destroys | Does::Runs | Does::Pays)) }

/// An SQL text that only looks. One statement, and nothing in it that writes.
pub fn is_looking_sql(text: &str) -> bool {
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
    matches!(words.first(), Some(&("select" | "show" | "describe" | "explain" | "with"))) && !low.trim().trim_end_matches(';').contains(';') &&
        !words.iter().any(|w| matches!(*w, "insert" | "update" | "delete" | "drop" | "alter" | "create" | "truncate" | "merge" | "exec" | "execute" | "into" | "grant" | "revoke" | "call" | "replace" | "xp_cmdshell" | "openrowset" | "shell"))
}

/// The statements of an SQL text, without what is only said about them.
fn statements(text: &str) -> Vec<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['-', '/', '#']) {
        out.push_str(rest.get(..at).unwrap_or(""));
        rest = rest.get(at..).unwrap_or("");
        if rest.starts_with("--") || rest.starts_with('#') { rest = rest.find('\n').and_then(|e| rest.get(e..)).unwrap_or(""); out.push(' '); }
        else if rest.starts_with("/*") { rest = rest.find("*/").and_then(|e| rest.get(e + 2..)).unwrap_or(""); out.push(' '); }
        else { out.push_str(rest.get(..1).unwrap_or("")); rest = rest.get(1..).unwrap_or(""); }
    }
    out.push_str(rest);
    out.split(';').map(|s| s.trim().trim_start_matches('(').to_lowercase()).filter(|s| !s.is_empty()).collect()
}
/// A text given to a tool as a question. `is_words`: it may as well be what somebody looks for, so it has to be SQL by more than how it begins: "delete old customers".
pub fn writes_in_sql(text: &str, is_words: bool) -> Option<Does> {
    statements(text).iter().find_map(|s| {
        // with x as (…) delete from y
        let s = if s.starts_with("with ") { ["delete ", "update ", "insert ", "merge "].iter().find_map(|k| s.match_indices(k).find(|(i, _)| s.get(..*i).is_some_and(|b| b.trim_end().ends_with(')'))).and_then(|(i, _)| s.get(i..))).unwrap_or(s) } else { s.as_str() };
        // explain analyze delete …, select * into b from a
        let s = s.strip_prefix("explain ").map_or(s, |r| r.trim_start().trim_start_matches("analyze ").trim_start_matches("(analyze) "));
        if s.starts_with("select ") && !is_words && s.split(['\'', '"']).step_by(2).any(|p| p.split_whitespace().any(|w| w == "into")) { return Some(Does::Unknown); }
        if !is_writing_sql(s) { return None; }
        let w: Vec<&str> = s.split_whitespace().collect();
        let at = |i: usize| w.get(i).copied().unwrap_or("");
        let is_sql = !is_words || match at(0) {
            "insert" | "replace" | "merge" => w.iter().take(4).any(|x| *x == "into"),
            "update" => w.contains(&"set") && s.contains('='),
            "delete" => at(1) == "from" && matches!(at(3), "" | "where" | "using" | "as" | "returning" | "limit" | "order"),
            "drop" | "alter" | "create" | "truncate" => matches!(at(1), "table" | "view" | "index" | "database" | "schema" | "user" | "role" | "procedure" | "function" | "trigger" | "column" | "login" | "sequence" | "or" | "unique" | "temp" | "temporary" | "materialized" | "external" | "extension"),
            "exec" | "execute" => at(1).contains(['_', '.', '[']),
            "grant" | "revoke" => w.contains(&"on") && (w.contains(&"to") || w.contains(&"from")),
            _ => s.contains('('),
        };
        is_sql.then_some(if matches!(at(0), "insert" | "create") { Does::Unknown } else { Does::Destroys })
    })
}

/// An SQL text that changes what is there, by how it begins.
pub fn is_writing_sql(text: &str) -> bool { text.split_whitespace().next().is_some_and(|w| ["insert", "update", "delete", "drop", "alter", "create", "truncate", "merge", "exec", "execute", "grant", "revoke", "replace", "call"].iter().any(|s| w.eq_ignore_ascii_case(s))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_verb_tells() {
        for (n, d) in [("Send", Does::Sends), ("DeleteFile", Does::Destroys), ("GetItem", Does::Reads), ("GetDeletedItems", Does::Reads), ("get_and_delete", Does::Destroys), ("ListPrinters", Does::Reads), ("ShellExecute", Does::Runs), ("Run", Does::Runs),
            ("Exec", Does::Runs), ("RegDelete", Does::Destroys), ("PrintOut", Does::Prints), ("SaveAs", Does::Changes), ("send_message", Does::Sends), ("createIssueComment", Does::Sends), ("InvokeVerb", Does::Runs), ("SendKeys", Does::Runs), ("Frobnicate", Does::Unknown),
            ("ClearFormats", Does::Changes), ("ReplyAll", Does::Changes), ("AutomationSecurity", Does::Guards), ("SetPassword", Does::Rights), ("trash_message", Does::Destroys), ("ExportAsFixedFormat", Does::Changes), ("QuickFormat", Does::Destroys), ("FormatVolume", Does::Destroys), ("AddComment", Does::Changes)] { assert_eq!(name(n), d, "{n}"); }
        for (n, d) in [("Session.GetDefaultFolder(6).Items(1).Delete", Does::Destroys), ("CurrentItem.Reply.Send", Does::Sends), ("GetFolder(\"\\a.b\").RegisterTaskDefinition", Does::Installs), ("Session.DefaultStore.GetRules.Save", Does::Runs), ("Content.Find.Execute", Does::Changes), ("ActiveDocument.Comments.Add", Does::Changes),
            ("Range(\"Send.Delete\").Value", Does::Unknown), ("AddIns.Count", Does::Reads), ("Delete().ToString", Does::Destroys), ("[IO.File]::Delete", Does::Destroys), ("", Does::Unknown), ("...", Does::Unknown), ("))((", Does::Unknown)] { assert_eq!(chain(n), d, "{n}"); }
        assert!(is_writing_sql(" delete from a") && !is_writing_sql("select 1") && !is_writing_sql(""));
        assert!(is_looking_sql("SELECT * FROM orders WHERE id = 1;") && !is_looking_sql("select 1; drop table x") && !is_looking_sql("SELECT * INTO b FROM a") && !is_looking_sql("DELETE FROM x"));
    }
}
