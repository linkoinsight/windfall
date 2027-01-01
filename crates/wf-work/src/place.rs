//! What the judge is told of the place where something is done: what stands in the form, what is marked, which buttons a box has. From the last
//! reading as long as nothing has changed since; read anew when a question is about to come of it, so that the person is asked about what stands there now.
use crate::world::World;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use wf_eyes::{Control, Kind, Of, Scene, Window};
use wf_safe::{Place, Thing};

/// Windows in which a line is run at Enter, whatever program shows them.
const TERMINALS: [&str; 2] = ["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass"];
/// A box of Windows' own kind.
const BOX: &str = "#32770";

/// Whether it only unfolds or does something as well a reading of the whole window does not tell of these: the thing itself has to be asked.
pub(crate) fn may_do_both(c: &Control) -> bool { c.can.expand && matches!(c.kind, Kind::Button | Kind::MenuItem) }
pub(crate) fn thing_of(c: &Control) -> Thing {
    Thing { name: c.name.clone(), kind: c.kind.name().into(), value: c.value.clone(), hint: c.hint.clone(), is_secret: c.state.is_secret, id: c.auto_id.to_string(), opens: c.can.expand && !c.can.press && !c.can.toggle && !may_do_both(c), ..Thing::default() }
}

/// What stands on the last line of a terminal, after what the terminal has written there itself.
fn line_of(text: &str) -> String {
    let last = text.lines().rev().map(str::trim_end).find(|l| !l.trim().is_empty()).unwrap_or("");
    for mark in ["> ", "$ ", "# ", "% "] { if let Some((_, l)) = last.split_once(mark) { return l.trim().into(); } }
    if last.ends_with(['>', '$', '#', '%']) { String::new() } else { last.trim().into() }
}

/// The same with what stands around it: "Next" and "Yes" are only known by that.
fn in_scene(s: &Scene, c: &Control) -> Thing {
    let i = s.controls.iter().position(|o| o.kind == c.kind && o.rect == c.rect && o.name == c.name);
    Thing { around: i.map(|i| wf_hands::around(s, i)).unwrap_or_default(), ..thing_of(c) }
}

impl World {
    /// What has the keyboard, with what stands around it as far as the window was read.
    pub(crate) fn thing_in(&self, w: Option<&Window>, c: &Control) -> Thing {
        match w.map(|w| self.scene_of(w, false)) { Some((Some(s), true)) => in_scene(&s, c), _ => thing_of(c) }
    }
    /// The window as it was read, and whether that is how it is now.
    fn scene_of(&self, w: &Window, anew: bool) -> (Option<Arc<Scene>>, bool) {
        if let Some(s) = self.screen.known().filter(|s| s.window.id == w.id) { return (Some(s), true); }
        if anew && let Ok(s) = self.screen.scene(w.id, Duration::from_millis(1200), &self.stop()) { return (Some(s), true); }
        (self.now.borrow().scene.clone().filter(|s| s.window.id == w.id && s.window.title == w.title), false)
    }
    pub(crate) fn place_of(&self, w: &Window, anew: bool) -> Place {
        let (s, is_now) = self.scene_of(w, anew);
        let mut p = Place { app: w.app.clone(), title: w.title.clone(), address: s.as_ref().and_then(|s| s.address.clone()), is_shell: TERMINALS.contains(&w.class.as_str()), ..Place::default() };
        if p.is_shell { if anew && let Ok(t) = self.screen.text(Of::Window(w.id), 200_000, &self.stop()) { p.filled = vec![("line".into(), line_of(&t))]; } return p; }
        // What stood in the form a while ago may be somebody else's address by now.
        let Some(s) = s.filter(|_| is_now) else { return p };
        let is_address = |v: &str| p.address.as_ref().is_some_and(|a| a.contains(v.trim()) || v.contains(a.as_str()));
        p.filled = s.controls.iter().filter(|c| matches!(c.kind, Kind::Field | Kind::Combo) && !c.state.is_secret && !c.name.trim().is_empty()).filter_map(|c| c.value.clone().filter(|v| !v.trim().is_empty() && !is_address(v)).map(|v| (c.name.clone(), v))).take(30).collect();
        p.chosen = s.controls.iter().filter(|c| c.state.chosen == Some(true) && matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Row) && !c.name.trim().is_empty()).map(|c| c.name.clone()).take(300).collect();
        let buttons: Vec<&Control> = s.controls.iter().filter(|c| c.kind == Kind::Button && !c.name.trim().is_empty()).collect();
        if w.class == BOX || w.owner.is_some() && buttons.len() <= 6 && s.controls.len() < 40 { p.buttons = Some(buttons.iter().map(|c| in_scene(&s, c)).collect()); }
        // The box under Win+R: one field, and "OK", "Cancel" and "Browse".
        p.is_shell = w.class == BOX && w.app.eq_ignore_ascii_case("explorer") && buttons.len() == 3 && s.controls.iter().filter(|c| matches!(c.kind, Kind::Field | Kind::Combo)).map(|c| &c.name).collect::<std::collections::HashSet<_>>().len() == 1;
        if p.is_shell && p.filled.is_empty() { p.filled = vec![("line".into(), String::new())]; }
        p
    }
    /// The same for keys and what is typed: with the keyboard in a document or a cell, ctrl+z brings back what is done.
    pub(crate) fn place_with(&self, w: &Window, focus: Option<&Control>, anew: bool) -> Place {
        let mut p = self.place_of(w, anew);
        p.can_undo = p.address.is_none() && !p.is_shell && match focus {
            Some(c) => matches!(c.kind, Kind::Document | Kind::Cell) && !c.state.is_read_only,
            // Some of these tell nothing of what is in them. In their own window, and not in a box of theirs, the keyboard is in the document.
            None => w.owner.is_none() && w.class != BOX && p.buttons.is_none() && is_for_documents(&w.app),
        };
        p
    }
}

impl World {
    /// For what is only written and not sent: in a field too, ctrl+z brings back what stood there.
    pub(crate) fn place_to_write(&self, w: &Window, focus: Option<&Control>, anew: bool) -> Place {
        let mut p = self.place_with(w, focus, anew);
        p.can_undo |= !p.is_shell && focus.is_some_and(|c| matches!(c.kind, Kind::Field | Kind::Document | Kind::Cell) && !c.state.is_read_only && !c.state.is_secret);
        p
    }
}

pub(crate) fn is_terminal(w: &Window) -> bool { TERMINALS.contains(&w.class.as_str()) }
/// Programs whose own window is a document that is written, reckoned or drawn in, and where ctrl+z brings back what was done.
fn is_for_documents(app: &str) -> bool {
    let a = app.to_lowercase();
    let a = a.trim_end_matches(".exe").trim_end_matches(".bin");
    ["notepad", "wordpad", "write", "soffice", "swriter", "scalc", "simpress", "sdraw", "smath", "winword", "excel", "powerpnt", "onenote", "notepad++", "sublime_text", "mspaint", "paintdotnet", "photoshop", "illustrator", "indesign", "krita", "inkscape", "scribus", "focuswriter", "scrivener", "wps", "et", "wpp"].contains(&a) || a.starts_with("gimp")
}

/// Keys that send, delete or press something: for these the window is read before they are judged, and not only when a question comes of it.
pub(crate) fn may_matter(keys: &str) -> bool {
    let k = keys.to_lowercase();
    k.split([' ', '+']).any(|p| matches!(p, "enter" | "return" | "delete" | "del" | "backspace" | "space" | "alt")) || k.trim().chars().count() == 1
}

/// Keys that only go somewhere, mark something or show something else: there is nothing of theirs to undo. Anything else may have changed what is there.
pub(crate) fn only_moves(keys: &str) -> bool {
    let one = |k: &str| {
        let mut all: Vec<&str> = k.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
        let Some(last) = all.pop() else { return true };
        let last = last.replace(['_', '-', ' '], "");
        let moves = matches!(&*last, "up" | "down" | "left" | "right" | "arrowup" | "arrowdown" | "arrowleft" | "arrowright" | "home" | "end" | "pageup" | "pagedown" | "pgup" | "pgdn" | "tab" | "esc" | "escape" | "f1" | "f3" | "f5" | "f6" | "f11" | "printscreen" | "prtsc");
        let is = |m: &str| all.contains(&m);
        if is("win") || is("windows") || is("meta") || matches!(&*last, "win" | "windows" | "ctrl" | "control" | "shift" | "alt") { return true; }
        if is("alt") { return matches!(&*last, "tab" | "esc" | "escape") && !is("ctrl"); }
        moves || (is("ctrl") || is("control")) && !is("shift") && matches!(&*last, "a" | "c" | "f" | "g" | "insert" | "0")
    };
    let k = keys.to_lowercase();
    // "page down" is one key, "ctrl+k ctrl+c" are two.
    let k = ["page up", "page down", "print screen", "arrow up", "arrow down", "arrow left", "arrow right"].iter().fold(k, |k, n| k.replace(n, &n.replace(' ', "")));
    k.replace(" +", "+").replace("+ ", "+").split_whitespace().all(one)
}
/// The files a command runs whose contents the judge has not seen. A large one is told by its digest: then a yes is for those very bytes. One that cannot be read is
/// left out, and the judge asks for it.
pub(crate) fn scripts_of(names: &[String], folder: &Path) -> Vec<(String, String)> {
    names.iter().filter_map(|n| { let b = std::fs::read(in_folder(n, folder)?).ok()?; Some((n.clone(), if b.len() < 400_000 { wf_base::files::text_of(&b) } else { wf_safe::digest(&b) })) }).collect()
}
/// The folder in which everything lies that a name with a `*` in it can mean.
pub(crate) fn before_the_star(p: PathBuf) -> PathBuf {
    if !p.to_string_lossy().contains(['*', '?', '[']) { return p; }
    let mut at = PathBuf::new();
    for c in p.components() {
        let n = c.as_os_str().to_string_lossy();
        // "Photos [2024]" is a name when there is one that is called so.
        if n.contains(['*', '?']) || n.contains('[') && !at.join(c).exists() { break; }
        at.push(c);
    }
    at
}
/// What a command prints goes to the assistant: what is called a key or a password there ("$env:", "set") goes without its value.
pub(crate) fn without_keys(out: &str) -> String {
    const MARKS: &[&str] = &["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "PWD", "PASSPHRASE", "CREDENTIAL", "CREDENTIALS", "PAT"];
    if !MARKS.iter().any(|m| out.contains(m)) { return out.into(); }
    let mut all: Vec<String> = Vec::new();
    for l in out.split('\n') {
        let (body, end) = match l.strip_suffix('\r') { Some(b) => (b, "\r"), None => (l, "") };
        let name: String = body.trim_start().chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect();
        let rest = &body.trim_start()[name.len()..];
        let value = rest.trim_start_matches([' ', '\t', '=', ':']);
        // As the surroundings are listed: a name in capitals, then "=" or room, then the value.
        let is_one = name.len() > 2 && name.split('_').any(|w| MARKS.contains(&w)) && !value.trim().is_empty() && (rest.starts_with('=') || rest.starts_with("  ") || rest.starts_with(": "));
        all.push(if is_one { format!("{}(hidden: a key){end}", &body[..body.len() - value.len()]) } else { l.into() });
    }
    all.join("\n")
}
pub(crate) fn in_folder(p: &str, folder: &Path) -> Option<PathBuf> {
    let p = p.trim().trim_matches(['"', '\'']);
    if p.is_empty() { return None; }
    if p.contains(':') || p.starts_with(['\\', '/', '~', '%', '$']) { wf_files::whole_path(p).ok() } else { Some(folder.join(p.trim_start_matches(".\\").trim_start_matches("./"))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_line_in_a_terminal() {
        for (t, l) in [("Windows PowerShell\nPS C:\\Users\\x> Remove-Item a.txt\n\n", "Remove-Item a.txt"), ("PS C:\\x>\n", ""), ("me@pc:~$ ls -la", "ls -la"), ("C:\\x>", ""), ("Are you sure (Y/N)?", "Are you sure (Y/N)?"), ("", "")] { assert_eq!(line_of(t), l, "{t:?}"); }
    }
    #[test]
    fn keys_that_matter() {
        for k in ["enter", "ctrl+enter", "alt+s", "Delete", "shift+delete", "y", "tab enter"] { assert!(may_matter(k), "{k}"); }
        for k in ["ctrl+c", "ctrl+s", "tab", "down", "escape", "ctrl+shift+end"] { assert!(!may_matter(k), "{k}"); }
    }
    #[test]
    fn keys_are_not_told_on() {
        for (out, want) in [
            ("GITHUB_TOKEN=ghp_abc\r\nPATH=C:\\x", "GITHUB_TOKEN=(hidden: a key)\r\nPATH=C:\\x"), ("OPENAI_API_KEY                 sk-123", "OPENAI_API_KEY                 (hidden: a key)"),
            ("KEYBOARD=sv", "KEYBOARD=sv"), ("The KEY is under the mat", "The KEY is under the mat"), ("KEY VALUE", "KEY VALUE"), ("AWS_SECRET_ACCESS_KEY=", "AWS_SECRET_ACCESS_KEY="), ("å TOKEN=1", "å TOKEN=1"),
        ] { assert_eq!(without_keys(out), want); }
    }
    #[test]
    fn names_with_a_star() {
        for (p, want) in [("C:\\a\\b.txt", "C:\\a\\b.txt"), ("C:\\a\\log-*.txt", "C:\\a"), ("C:\\a\\2026-??\\x\\b.txt", "C:\\a"), ("C:\\a\\IMG_[0-9].jpg", "C:\\a")] { assert_eq!(before_the_star(p.into()), PathBuf::from(want)); }
        // A folder that is called so does not make it the whole disk.
        let d = std::env::temp_dir().join(format!("wf-star-{} [2024]", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (p, want) in [("new.txt", "new.txt"), ("*.txt", ""), ("photo [1].jpg", "")] { assert_eq!(before_the_star(d.join(p)), d.join(want), "{p}"); }
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn a_path_in_a_command() {
        let f = Path::new("C:\\work");
        assert_eq!(in_folder(".\\a.ps1", f), Some("C:\\work\\a.ps1".into()));
        assert_eq!(in_folder("\"C:\\x\\b.ps1\"", f), Some("C:\\x\\b.ps1".into()));
        assert_eq!(in_folder("", f), None);
    }
}
