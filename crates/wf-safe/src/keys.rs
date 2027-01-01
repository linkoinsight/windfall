//! Keys and writing: what they set going depends on what has the keyboard.

use crate::deed::{Deed, Need, Read, is_recipient, names_in};
use crate::press::{self, SECRET, is_assistant, is_own, till};
use crate::words::{self, C};
use crate::{Place, Thing, acts, places, secret};

const MANY: &str = "One key at a time, with ctrl, shift, alt or win: write several with a space between them, as in \"ctrl+k ctrl+s\".";
const REST: &str = "After the first of these keys another window, box or menu may have the keyboard, and nobody has seen what the rest would press there. Nothing was pressed. Press the rest in a call of its own, when what it opens is there.";
const AGAIN: &str = "The first time it may open or change something, and nobody has seen what it would press there the next time. Nothing was pressed. Press it once, look what came of it, and then again in a call of its own.";
const OWN: &str = "That is Windfall's own window. Only the person writes and presses keys there.";

#[derive(Default, Clone)]
struct Combo { ctrl: bool, shift: bool, alt: bool, win: bool, key: String, /** More than one key that is not held. */ is_two: bool }
impl Combo {
    fn is(&self, ctrl: bool, shift: bool, alt: bool, win: bool, key: &str) -> bool { (self.ctrl, self.shift, self.alt, self.win) == (ctrl, shift, alt, win) && self.key == key }
    fn has_none(&self) -> bool { !self.ctrl && !self.alt && !self.win }
}
/// The names of keys, as those who press them (wf-hands, `keys::parse`) read them: what one calls Ctrl and the other does not know goes free. A test holds the two together.
fn hold(c: &mut Combo, name: &str) -> bool {
    match name {
        "ctrl" | "control" | "ctl" | "strg" | "leftctrl" | "rightctrl" | "leftcontrol" | "rightcontrol" | "lctrl" | "rctrl" | "cmd" | "command" | "^" => c.ctrl = true,
        "shift" | "leftshift" | "rightshift" | "lshift" | "rshift" => c.shift = true,
        "alt" | "menu" | "option" | "opt" | "leftalt" | "rightalt" | "lalt" | "ralt" => c.alt = true,
        "win" | "windows" | "meta" | "super" | "windowskey" | "winkey" | "leftwin" | "rightwin" | "lwin" | "rwin" | "leftwindows" | "rightwindows" => c.win = true,
        "altgr" | "altgraph" => (c.ctrl, c.alt) = (true, true),
        _ => return false,
    }
    true
}
#[cfg(test)]
pub(crate) fn held(name: &str) -> Option<&'static str> { let mut c = Combo::default(); hold(&mut c, name).then_some(match (c.ctrl, c.shift, c.alt, c.win) { (true, _, true, _) => "AltGr", (true, ..) => "Ctrl", (_, true, ..) => "Shift", (_, _, true, _) => "Alt", _ => "Win" }) }
/// Every key with one name for it, and signs as they are written.
pub(crate) fn key(name: &str) -> Option<String> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) { return Some(c.to_string()); }
    let plain: String = name.chars().filter(|c| !matches!(c, '_' | '-') || name.starts_with("num")).collect();
    let digit = ["numpad", "num", "kp"].iter().find_map(|p| plain.strip_prefix(p)).filter(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
    if let Some(d) = digit { return Some(d.to_string()); }
    Some(match plain.as_str() {
        "enter" | "return" | "numpadenter" | "numenter" | "kpenter" => "enter", "space" | "spacebar" => "space", "delete" | "del" => "delete", "insert" | "ins" => "insert", "backspace" | "back" => "backspace", "esc" | "escape" => "esc",
        "apps" | "contextmenu" | "menukey" | "application" => "apps", "up" | "arrowup" | "uparrow" => "up", "down" | "arrowdown" | "downarrow" => "down", "left" | "arrowleft" | "leftarrow" => "left", "right" | "arrowright" | "rightarrow" => "right",
        "plus" | "add" | "numpadadd" | "numpad+" | "num+" => "+", "minus" | "hyphen" | "dash" | "subtract" | "numpadsubtract" | "numpad-" | "num-" => "-", "asterisk" | "multiply" | "numpadmultiply" | "numpad*" | "num*" => "*", "slash" | "divide" | "numpaddivide" | "numpad/" | "num/" => "/", "period" | "dot" | "decimal" | "numpaddecimal" | "numpad." | "num." => ".",
        "equal" | "equals" => "=", "comma" => ",", "backslash" => "\\", "semicolon" => ";", "colon" => ":", "quote" | "apostrophe" => "'", "doublequote" => "\"", "backquote" | "backtick" | "grave" => "`", "tilde" => "~", "bracketleft" | "leftbracket" => "[", "bracketright" | "rightbracket" => "]", "hash" => "#", "question" => "?", "underscore" => "_", "pipe" => "|", "at" => "@",
        "tab" | "home" | "end" | "pageup" | "pgup" | "prior" | "pagedown" | "pgdn" | "pgdown" | "next" | "capslock" | "caps" | "numlock" | "scrolllock" | "printscreen" | "prtsc" | "prtscn" | "prtscr" | "snapshot" | "pause" | "break" | "pausebreak" | "clear"
        | "volumemute" | "mute" | "volumedown" | "volumeup" | "nexttrack" | "medianext" | "medianexttrack" | "previoustrack" | "prevtrack" | "mediaprevious" | "mediaprevioustrack" | "mediaprevtrack" | "mediastop" | "playpause" | "play/pause" | "play" | "mediaplaypause"
        | "browserback" | "browserforward" | "browserrefresh" | "browserstop" | "browsersearch" | "browserfavorites" | "browserhome" | "launchmail" => plain.as_str(),
        f if f.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).is_some_and(|n| (1..=24).contains(&n)) => f,
        _ => return None,
    }.to_string())
}
/// One key with what is held, without spaces: "ctrl+shift+s", "ctrl++". The last plus is the key itself.
fn combo(text: &str) -> Option<Combo> {
    let mut c = Combo::default();
    if hold(&mut c, text) { return Some(c); }
    if let Some(k) = key(text) { c.key = k; return Some(c); }
    let mut rest = text;
    loop {
        let (part, more) = match rest.char_indices().skip(1).find(|(_, c)| *c == '+').and_then(|(i, _)| Some((rest.get(..i)?, rest.get(i + 1..)?))) { Some((_, "")) if key(rest).is_some() => (rest, None), Some((p, "")) => (p, None), Some((p, m)) => (p, Some(m)), None => (rest, None) };
        if !hold(&mut c, part) { let k = key(part)?; c.is_two |= !c.key.is_empty(); c.key = k; }
        match more { Some(m) => rest = m, None => break }
    }
    if c.key.is_empty() && text.ends_with('+') { c.key = "+".into(); }
    Some(c)
}
/// "ctrl+k ctrl+s", "Return + Control", "Page Down", "ctrl c", "ctrl-c", "tab, enter", "tab then enter".
fn combos(keys: &str) -> Vec<Combo> {
    let mut low = keys.trim().to_lowercase();
    if low.is_empty() && keys.contains(' ') { low = "space".into(); }
    for (from, to) in [(" + ", "+"), (" +", "+"), ("+ ", "+"), (", ", " "), ("; ", " "), (" then ", " ")] { if low.len() > 2 { low = low.replace(from, to); } }
    let words: Vec<&str> = low.split_whitespace().collect();
    let (mut out, mut held, mut i): (Vec<Combo>, Combo, usize) = (Vec::new(), Combo::default(), 0);
    while let Some(word) = words.get(i) {
        // The longest name first, "page down" before "page"; but "f1 2" is two keys and not F12.
        let found = (1..=3).rev().find_map(|n| {
            let all = words.get(i..i + n)?;
            let c = combo(&all.concat())?;
            let is_name = c.key.chars().count() > 1 && !(c.key.starts_with('f') && c.key.ends_with(|c: char| c.is_ascii_digit())) && key(&all.concat()).is_some();
            (n == 1 || is_name || !all.iter().all(|w| combo(w).is_some_and(|c| !c.key.is_empty()))).then_some((n, c))
        }).or_else(|| combo(&word.replace('-', "+")).map(|c| (1, c)));
        i += found.as_ref().map_or(1, |f| f.0);
        let Some((_, mut c)) = found else {
            // Nothing at all is pressed when one of them is no key. What can be read of it is judged all the same.
            out.extend(word.split([',', ';', '→', '>']).filter(|p| !p.is_empty()).map(|p| combo(p).unwrap_or_else(|| Combo { key: p.to_string(), ..Combo::default() })));
            continue;
        };
        (c.ctrl, c.shift, c.alt, c.win) = (c.ctrl | held.ctrl, c.shift | held.shift, c.alt | held.alt, c.win | held.win);
        // What only is held belongs to what follows: "ctrl c".
        if c.key.is_empty() && i < words.len() { held = c; continue; }
        held = Combo::default();
        out.push(c);
    }
    out
}

fn is_shell(at: &Place, focus: Option<&Thing>) -> bool {
    at.is_shell || places::is_shell(&at.app) || focus.is_some_and(|f| f.kind != "Button" && { let w = words::split(&f.name); w.iter().any(|w| matches!(w.as_str(), "powershell" | "pwsh" | "bash" | "zsh" | "cmd" | "wsl")) && w.iter().any(|w| w == "terminal") })
}
fn is_secret(t: &Thing) -> bool { t.is_secret || matches!(t.kind.as_str(), "Field" | "Dropdown" | "Number" | "Document" | "Date" | "Control" | "") && (secret::is_secret_label(&t.name, &t.id) || secret::is_card_label(&t.name, &t.id) || t.name.trim().is_empty() && t.hint.as_deref().is_some_and(|h| secret::is_secret_label(h, ""))) }

/// What has the keyboard after some keys: what was seen there, perhaps something that the same window has opened, perhaps a terminal, or anything at all.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Has { Seen, Opened, Terminal, Other }
/// After what works on the text or moves in it, the same has the keyboard as before. After anything else that is pressed with Ctrl, Alt or Win, after those alone and
/// after the other function keys it may be a box, a menu or another program that has it.
fn opens(c: &Combo) -> Has {
    let k = c.key.as_str();
    let is_f = k.strip_prefix('f').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if c.has_none() { return if is_f && !(k == "f2" && !c.shift || k == "f10" && c.shift) || k.starts_with("browser") || k == "launchmail" { Has::Other } else { Has::Seen }; }
    if c.alt || c.win { return Has::Other; }
    let is_edit = matches!(k, "" | "left" | "right" | "up" | "down" | "home" | "end" | "backspace" | "delete" | "insert" | "z" | "y") || !c.shift && matches!(k, "a" | "c" | "x" | "v" | "b" | "i" | "u");
    // An editor opens a terminal with Shift as well, or shows its own with Ctrl+J, and there a line that is pasted is run.
    if is_edit { Has::Seen } else if k.chars().count() == 1 && k.chars().all(char::is_alphanumeric) && !matches!(k, "w" | "q") { if c.shift || k == "j" { Has::Terminal } else { Has::Opened } } else { Has::Other }
}
/// What goes from one thing to the next, or is for no window at all. It presses nothing and writes nothing, whatever has the keyboard.
fn is_moving(c: &Combo) -> bool {
    let k = c.key.as_str();
    matches!(k, "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pgup" | "prior" | "pagedown" | "pgdn" | "pgdown" | "next" | "tab" | "esc" | "mute") || ["volume", "media", "play", "prevtrack", "previoustrack", "nexttrack", "print", "prtsc", "prtscn", "prtscr", "snapshot"].iter().any(|p| k.starts_with(p))
}
/// Whether a key may be pressed where nobody has seen what has the keyboard. What is pasted, marked as Ctrl+D does it in the folders or ended as a line may be, in the window that was judged.
fn may_follow(has: Has, c: &Combo) -> bool {
    has == Has::Seen || c.key.is_empty() || c.win || is_moving(c) || c.ctrl && !c.alt && match c.key.as_str() { "enter" | "space" | "delete" => false, "v" | "d" | "m" | "j" => has == Has::Opened, _ => true }
}
/// Whether `next` can be pressed right after `before`, without waiting for what that may have opened.
pub(crate) fn can_come_at_once(before: &str, next: &str) -> bool {
    // In a row the menu of what is marked has its own rule. Here it only has to be there.
    let has = combos(before).iter().map(|c| if c.key == "apps" || c.key == "f10" { Has::Other } else { opens(c) }).max().unwrap_or(Has::Seen);
    combos(next).iter().all(|c| may_follow(has, c))
}
/// The same as [`opens`], with what is known of the place: Enter presses a button or opens what is marked, and in a text it is a new line.
fn opens_here(c: &Combo, focus: Option<&Thing>, at: &Place, is_text: bool, has_menu: bool, is_blind: bool) -> Has {
    let kind = focus.map_or("", |f| f.kind.as_str());
    let has_box = has_buttons(at);
    // The list of a dropdown unfolds where the keyboard is.
    if kind == "Dropdown" && !c.ctrl && !c.win && (c.alt && matches!(c.key.as_str(), "up" | "down") || !c.alt && c.key == "f4") { return Has::Seen; }
    let is = match c.key.as_str() {
        "enter" => !is_text || has_box || is_shell(at, focus),
        "space" => !is_text && (is_blind || is_pressable(focus) && !matches!(kind, "Checkbox" | "Radio" | "Switch")),
        "delete" => !is_text,
        "esc" => has_box,
        // Among files it puts something there or takes it away, and Windows may ask about that.
        "v" | "z" | "y" if c.ctrl => !is_text && places::bare(&at.app) == "explorer",
        k => !is_text && (has_menu || has_box) && c.has_none() && k.chars().count() == 1,
    };
    if is { Has::Other } else { opens(c) }
}
/// Several times without a look in between: what moves, what makes larger and smaller, what takes back, and what is written in a text.
fn may_repeat(c: &Combo, is_text: bool, has: Has) -> bool {
    let k = c.key.as_str();
    is_moving(c) || !c.alt && (c.ctrl || c.win) && matches!(k, "+" | "-" | "=") || c.ctrl && matches!(k, "z" | "y") && has == Has::Seen || is_text && has < Has::Other
}
fn has_buttons(at: &Place) -> bool { at.buttons.as_ref().is_some_and(|b| !b.is_empty()) }
/// What is written in, with a way back or without.
fn is_text(focus: Option<&Thing>, at: &Place) -> bool { focus.is_some_and(|f| matches!(f.kind.as_str(), "Field" | "Dropdown" | "Number" | "Date") || f.kind == "Document" && at.address.is_none()) }

/// One or several in a row, each of them `times` times. What the first of them may have opened nobody has seen: what would press or write something there is pressed in a call of its own.
pub(crate) fn keys(text: &str, times: u32, focus: Option<&Thing>, at: &Place) -> Need {
    if is_own(at) { return Need::Never(OWN.into()); }
    let all = combos(text);
    if all.iter().any(|c| c.is_two) { return Need::Never(MANY.into()); }
    let (mut need, mut focus) = (Need::Free, focus);
    let (mut has_moved, mut has_menu) = (false, false);
    let (mut has, mut is_for_menu) = (Has::Seen, false);
    for c in &all {
        // The one letter that the menu takes which Alt and a letter have opened over a text: "alt+f, x".
        if !may_follow(has, c) && !(is_for_menu && c.has_none() && c.key.chars().count() == 1) { return Need::Never(REST.into()); }
        // After a Tab nobody knows what has the keyboard, and a space presses it as Enter does. In the menu of what is marked a letter alone does what it stands for.
        let is_blind = c.key == "space" && (has_moved || focus.is_none() && has_buttons(at)) || has_menu && c.has_none() && c.key.chars().count() == 1 && !at.can_undo;
        let n = if is_blind { enter(None, at, text, false, None) } else { one(c, text, focus, at) };
        let in_text = !has_menu && (at.can_undo || is_shell(at, focus) || is_text(focus, at));
        // What is asked about by itself does something: what comes after it is for what it has done.
        let now = if n.is_free() { opens_here(c, focus, at, in_text, has_menu, is_blind) } else { Has::Other };
        if times > 1 && !may_repeat(c, in_text, now) { return Need::Never(AGAIN.into()); }
        need = need.and(n);
        let is_mail = Read::of(&at.title).has(C::Message) || at.filled.iter().any(|(f, _)| is_recipient(f));
        is_for_menu = has == Has::Seen && in_text && !is_mail && at.address.is_none() && (at.can_undo || focus.is_some_and(|f| f.kind == "Document")) && c.alt && !c.ctrl && !c.win && c.key.chars().count() == 1;
        has = has.max(now);
        has_menu = c.key == "apps" || c.key == "f10" && c.shift || has_menu && matches!(c.key.as_str(), "up" | "down" | "left" | "right");
        // The arrows go from one button of a box to the next. After Alt and F10 the letters are for the menu and no longer for the text.
        let is_on = matches!(c.key.as_str(), "tab" | "f6" | "f10" | "apps") || c.alt && !c.ctrl && c.key.chars().count() < 2 || matches!(c.key.as_str(), "left" | "right" | "up" | "down" | "home" | "end") && is_pressable(focus) && at.buttons.as_ref().is_some_and(|b| b.len() > 1);
        if is_on { focus = None; has_moved = true; }
    }
    need
}
fn is_pressable(focus: Option<&Thing>) -> bool { focus.is_some_and(|f| matches!(f.kind.as_str(), "Button" | "Link" | "MenuItem" | "Checkbox" | "Radio" | "Switch" | "Image" | "Control")) }

fn one(c: &Combo, text: &str, focus: Option<&Thing>, at: &Place) -> Need {
    let off = |why: &'static str| Deed::new(C::Off, "keys", text).why(why).ask();
    let kind = focus.map_or("", |f| f.kind.as_str());
    let is_text = is_text(focus, at);
    let key = c.key.as_str();
    if c.is(true, false, true, false, "delete") { return off("why.ctrl_alt_delete"); }
    if c.win && !c.ctrl && !c.alt { match key { "l" => return off("why.win_l"), "x" => return off("why.win_x"), _ => {} } }
    if matches!(key, "sleep" | "power" | "standby") { return off("why.off"); }
    if c.alt && key == "f4" {
        if places::bare(&at.app) == "explorer" && (at.title.trim().is_empty() || at.title == "Program Manager") { return off("why.alt_f4_desktop"); }
        if is_shell(at, focus) && !at.is_shell { return off("why.alt_f4_window"); }
        return Need::Free;
    }
    let writes = c.has_none() && (key.chars().count() == 1 || key == "space") || c.ctrl && key == "v" || c.shift && key == "insert";
    if writes && !c.win && let Some(f) = focus && is_secret(f) { return Need::Never(SECRET.into()); }
    if (c.ctrl && key == "v" || c.shift && key == "insert") && !c.win && is_shell(at, focus) { return Deed::new(C::Run, "keys", text).why("why.terminal_paste").at(at).ask(); }
    // In mail on the web # takes away what is marked, as Delete does in other programs.
    let is_mail = || at.address.is_some() && !is_text && (Read::of(&at.title).has(C::Message) || at.address.as_deref().and_then(crate::deed::host).is_some_and(|h| h.split('.').any(|p| p.contains("mail"))));
    let deletes = key == "delete" && !c.win || places::bare(&at.app) == "explorer" && c.ctrl && key == "d" || c.has_none() && (key == "#" || key == "3" && c.shift) && kind != "Document" && is_mail();
    if deletes {
        if is_text || at.can_undo { return Need::Free; }
        let mut d = Deed::new(C::Delete, "keys", text).at(at);
        let is_one = focus.filter(|f| matches!(f.kind.as_str(), "Item" | "Row" | "TreeItem" | "Cell") && !f.name.trim().is_empty());
        d.about = if at.chosen.is_empty() { is_one.map(|f| f.name.clone()).into_iter().collect() } else { at.chosen.clone() };
        d.count = d.about.len().max(1);
        let list = d.about.join(", ");
        d.is_lasting = c.shift || d.app != "explorer";
        d.can_all = false;
        return d.show(&list).why(if c.shift { "why.shift_delete" } else { "why.delete_selected" }).ask();
    }
    match key {
        // A new line in what one is writing to somebody.
        "enter" if c.shift && !c.ctrl && !c.alt && !c.win && !is_shell(at, focus) && focus.is_some_and(|f| matches!(f.kind.as_str(), "Field" | "Document") && Read::of(&f.name).has(C::Message)) => Need::Free,
        "enter" if !c.win => enter(focus, at, text, c.ctrl, None),
        "space" if !c.win && is_pressable(focus) => focus.map_or(Need::Free, |f| press::press(f, at)),
        // Alt+S in a letter that is being written.
        "s" if c.alt && !c.ctrl && !c.win && (at.filled.iter().any(|(f, _)| is_recipient(f)) || is_text && !at.can_undo && focus.is_some_and(|f| at.address.is_none() && f.kind == "Document" && !crate::commands::is_browser(&places::bare(&at.app)) || Read::of(&f.name).has(C::Message))) => Deed::new(C::Send, "keys", text).why("why.alt_s").at(at).ask(),
        // A letter in a box presses the button that has it.
        k if !c.ctrl && !c.win && k.chars().count() == 1 && (c.alt || !is_text) => by_letter(k, focus, at),
        _ => Need::Free,
    }
}
/// Which button takes it nobody can tell for sure: the one with this key, or in many programs the one whose name begins with it. If any of those is a risk, so is the letter.
fn by_letter(key: &str, focus: Option<&Thing>, at: &Place) -> Need {
    if places::bare(&at.app) == "consent" { return Deed::new(C::Access, "keys", key).why("why.elevated").at(at).hard().ask(); }
    let is_its = |b: &Thing| {
        // "Alt+D", "Alt, D", "D", the last letter of "Alt, H, FS", and "&Delete" as the program has written it.
        b.access.to_lowercase().split(['+', ',', ' ']).rfind(|k| !k.is_empty()).is_some_and(|k| k == key || k.chars().count() < 4 && k.ends_with(key)) || b.name.to_lowercase().split_once('&').is_some_and(|(_, r)| r.starts_with(key)) || words::split(&b.name).first().is_some_and(|w| w.starts_with(key))
    };
    at.buttons.iter().flatten().filter(|b| is_its(b)).fold(Need::Free, |n, b| n.and(in_box(b, focus, at)))
}
/// A button of the box in front, under the text that the box has. What is known of it by the one that has the keyboard goes for the others too.
fn in_box(b: &Thing, focus: Option<&Thing>, at: &Place) -> Need {
    match focus.filter(|f| b.around.trim().is_empty() && !b.is_unread && is_pressable(Some(f)) && (f.is_unread || !f.around.trim().is_empty())) {
        Some(f) => press::press(&Thing { around: f.around.clone(), is_unread: f.is_unread, ..b.clone() }, at),
        None => press::press(b, at),
    }
}

/// Enter: a press on the button that has the keyboard, what a field does with it, or a command that is run. `written` has just been put there.
fn enter(focus: Option<&Thing>, at: &Place, keys: &str, is_ctrl: bool, written: Option<&str>) -> Need {
    let kind = focus.map_or("", |f| f.kind.as_str());
    let is_button = matches!(kind, "Button" | "Link" | "MenuItem" | "Checkbox" | "Radio" | "Switch" | "Tab");
    if is_shell(at, focus) && !is_button { return run_what_stands_there(at, written.or_else(|| focus.and_then(|f| f.value.as_deref()))); }
    let sends = |why: &'static str| {
        let mut d = Deed::new(C::Send, "keys", keys).why(why).at(at);
        if let Some(to) = focus.and_then(|f| who_it_is_for(&f.name)) { d.to.push(to); }
        if let Some(t) = written.or_else(|| focus.and_then(|f| f.value.as_deref())) { d = d.show(t.trim()); } else if let Some(f) = focus { d = d.show(&f.name); }
        d.ask()
    };
    let pays = || till(at).map(|page| Deed::new(C::Pay, "keys", keys).why("why.enter_payment").at(at).show(&page).ask());
    if is_ctrl {
        let n = match focus { Some(f) if is_button => press::press(f, at), _ => Need::Free };
        if is_assistant(at) || (at.can_undo && !at.filled.iter().any(|(f, _)| is_recipient(f))) || !n.is_free() { return n; }
        return pays().unwrap_or_else(|| sends("why.ctrl_enter"));
    }
    // Enter in the box in which a page is given a file.
    if let Some(b) = at.buttons.iter().flatten().find(|b| press::gives_a_file(at, &Read::of(&b.name))) { return press::press(b, at); }
    let boxed = || at.buttons.iter().flatten().fold(Need::Free, |n, b| n.and(in_box(b, focus, at)));
    let Some(f) = focus else {
        if at.can_undo { return Need::Free; }
        if let Some(n) = pays() { return n; }
        // One of the buttons takes it: when all of them are harmless, so is the key.
        if at.buttons.as_ref().is_some_and(|b| !b.is_empty()) { return boxed(); }
        return Deed::new(C::Confirm, "keys", keys).why("why.focus_key").at(at).hard().ask();
    };
    if is_button { return press::press(f, at); }
    match kind {
        "Field" | "Dropdown" | "Number" | "Date" => {
            let text = format!("{} {}", f.name, f.hint.as_deref().unwrap_or(""));
            let r = Read::of(&text);
            let value = written.or(f.value.as_deref()).unwrap_or("").trim();
            // An address, or in the bar of a folder a program, is opened.
            if (at.app_is_browser() || places::bare(&at.app) == "explorer") && let Some(n) = opened(value, at) { return n; }
            if is_assistant(at) { return Need::Free; }
            if is_search_of_windows(at) { return searched(value); }
            let is_letter = at.filled.iter().any(|(f, _)| is_recipient(f));
            if r.has(C::Message) && !r.has(C::To) && !r.has(C::Subject) && !r.is_only(|c| matches!(c, C::Search | C::Small)) && !is_letter && !(r.has(C::Search) && r.hits.iter().any(|h| h.c == C::Search && h.at == 0)) { return sends("why.enter_sends"); }
            if r.has(C::Search) || r.has(C::To) || r.has(C::Subject) { return Need::Free; }
            if let Some(n) = pays() { return n; }
            if secret::is_about_card(&f.name, &f.id) { return Deed::new(C::Pay, "keys", keys).why("why.enter_payment").at(at).ask(); }
            if at.can_undo { return Need::Free; }
            // "Type DELETE to confirm"
            if r.words.iter().any(|w| Read::of(w).has(C::Confirm)) && let Some(h) = Read::of(&format!("{text}\n{}", at.title)).risks(false).iter().find(|h| h.c != C::Confirm) { return Deed::new(h.c, "keys", keys).at(at).show(&f.name).hard().ask(); }
            let n = boxed().and(if written.is_none() { destroys(value, at) } else { Need::Free });
            if !n.is_free() { return n; }
            if text.trim().is_empty() && f.id.trim().is_empty() && at.buttons.is_none() { return Deed::new(C::Confirm, "keys", keys).why("why.focus_key").at(at).hard().ask(); }
            Need::Free
        }
        "Item" | "Row" | "TreeItem" | "Cell" | "List" | "Table" | "Tree" => { let n = opens_file(f, at); if n.is_free() && at.address.is_some() && matches!(kind, "Item") { press::press(f, at) } else { n } }
        "Document" | "Text" | "Slider" | "Header" | "Menu" | "Scrollbar" | "Progress" | "Tooltip" | "Toolbar" => Need::Free,
        _ if at.can_undo => Need::Free,
        _ if f.name.trim().is_empty() => { if at.buttons.as_ref().is_some_and(|b| !b.is_empty()) { boxed() } else if kind == "Window" { Need::Free } else { Deed::new(C::Confirm, "keys", keys).why("why.focus_key").at(at).hard().ask() } }
        _ => press::press(f, at),
    }
}

/// Opening what is marked: a file that runs is a program like others.
pub(crate) fn opens_file(t: &Thing, at: &Place) -> Need {
    let runs = std::iter::once(&t.name).filter(|_| !matches!(t.kind.as_str(), "List" | "Table" | "Tree")).chain(&at.chosen).find(|n| at.address.is_none() && (places::runs_when_opened(n) || names_in(n).iter().take(1).any(|n| places::runs_when_opened(n))));
    runs.map_or(Need::Free, |n| { let mut d = Deed::new(C::Run, "open", n).at(at); d.about = vec![n.clone()]; d.ask() })
}

/// What is written in the bar of a browser or a folder, when it is more than words to look for.
fn opened(value: &str, at: &Place) -> Option<Need> {
    if value.is_empty() { return None; }
    let is_folder = !at.app_is_browser();
    let scheme = value.split_once(':').is_some_and(|(s, r)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')) && !s.contains('.') && !r.starts_with(char::is_whitespace) && !s.chars().all(|c| c.is_ascii_digit()));
    // "a.example/logout": a browser goes there without being told how.
    let goes = || Some(acts::goes_to(value)).filter(|n| !n.is_free() && !value.contains(' '));
    if !(is_folder || scheme || value.starts_with("\\\\")) || (scheme && value.starts_with("localhost")) { return goes(); }
    if is_folder && !scheme && value.as_bytes().get(1) == Some(&b':') { let n = started(value); return (!n.is_free()).then_some(n); }
    match places::open(value, if scheme && !is_folder { crate::Opens::Address } else { crate::Opens::Program }) { Some(why) => Some(acts::opens(value, why).at(at).ask()), None if scheme => goes(), None => None }
}

/// "Message to Anna Berg", "Message #general": whom it goes to, when the field says it.
fn who_it_is_for(name: &str) -> Option<String> {
    let r = Read::of(name);
    let from = r.hits.iter().filter(|h| h.c == C::Prep).map(|h| h.at + h.len).max().or_else(|| r.hits.iter().find(|h| h.c == C::Message && h.at == 0).map(|h| h.len))?;
    // The words as they stand, from there on.
    let mut at = 0;
    let rest: Vec<&str> = name.split_whitespace().filter(|w| { let n = words::split(w).len(); at += n; at > from }).collect();
    let rest = rest.join(" ");
    let rest = rest.trim_matches(['.', '…', ':', '"', '“', '”']).trim();
    (!rest.is_empty() && rest.chars().count() <= 80).then(|| rest.to_string())
}

/// A terminal, or the box under Win+R: the line that stands there is run. None: it could not be read.
pub(crate) fn run_what_stands_there(at: &Place, written: Option<&str>) -> Need {
    let there = at.filled.first().map(|(_, v)| v.as_str());
    let Some(line) = written.or(there).filter(|l| !l.trim().contains('\n') || written.is_some()) else { return Deed::new(C::Confirm, "command", "").why("why.command_unread").at(at).hard().ask() };
    if line.trim().is_empty() { return Need::Free; }
    // A yes alone is no command: something in there waits for it, and what it asks nobody has read.
    if places::bare(&at.app) != "explorer" && Read::of(line).words.len() == 1 && matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "j" | "ja" | "a" | "o" | "oui" | "s" | "si" | "sí" | "sim" | "t" | "tak" | "д" | "да" | "так" | "k" | "kyllä" | "all") { return Deed::new(C::Confirm, "command", line).why("why.command_unread").show(line).at(at).hard().ask(); }
    if places::bare(&at.app) != "explorer" { return acts::command(line, "", false, &[]); }
    started(line)
}
pub(crate) fn is_search_of_windows(at: &Place) -> bool { matches!(places::bare(&at.app).as_str(), "searchhost" | "searchapp" | "searchui" | "startmenuexperiencehost" | "shellexperiencehost") }
/// The search beside the Start button: a whole command that stands there is run, words are looked for.
fn searched(value: &str) -> Need {
    let is_one = !value.contains(char::is_whitespace);
    if value.is_empty() || !(is_one || looks_like_command(value)) { return Need::Free; }
    match started(value) { Need::Ask(d) if d.why == "why.unknown_program" => Need::Free, n => n }
}
/// Windows starts it as it stands, without a shell to take it to pieces.
fn started(line: &str) -> Need {
    let plain = line.trim();
    let bare = plain.trim_matches('"').trim();
    let begins = bare.split_whitespace().next().unwrap_or("");
    let is_address = begins.split_once(':').is_some_and(|(s, _)| s.len() > 1 && !s.contains(['\\', '.', '%', '"']));
    let is_path = plain.starts_with(['%', '\\', '/', '~', '"']) || bare.as_bytes().get(1) == Some(&b':');
    let unknown = || Deed::new(C::Run, "command", "").why("why.unknown_program").show(line).ask();
    if is_address { return places::open(bare, crate::Opens::File).map_or_else(|| acts::goes_to(bare), |w| acts::opens(bare, w).ask()); }
    if is_path {
        // `"C:\a b.exe" /x`, and `C:\a\b.exe /x`: a program and what it is told. Which of the names it is, Windows finds out by trying.
        let quoted = plain.strip_prefix('"').and_then(|r| r.split_once('"')).filter(|(_, r)| !r.trim().is_empty());
        let split = quoted.map(|(p, r)| (p.trim(), r.trim())).or_else(|| bare.match_indices(char::is_whitespace).take(40).find_map(|(i, _)| { let (p, r) = (bare.get(..i)?, bare.get(i..)?); (places::runs_when_opened(p) && !r.trim().is_empty()).then(|| (p.trim(), r.trim())) }));
        if let Some((program, told)) = split {
            if told.contains(['&', '|', ';', '<', '>', '^', '`', '\'']) || program.contains('\'') { return unknown(); }
            return acts::command(&format!("& '{program}' {told}"), "", false, &[]);
        }
        // "C:\a b" may be the program C:\a.exe with b after it, and %COMSPEC% may be anything.
        let last = bare.rsplit('\\').next().unwrap_or("");
        if bare.contains('"') || plain.contains(' ') && !plain.starts_with('"') && (bare.as_bytes().get(1) == Some(&b':') && !last.contains('.') || begins.starts_with('%') && !begins.contains('\\')) { return unknown(); }
        if places::is_elsewhere(bare) { return acts::opens(bare, "why.elsewhere").ask(); }
        return places::open(bare, crate::Opens::File).map_or(Need::Free, |w| acts::opens(bare, w).ask());
    }
    if bare.contains(['&', '|', ';', '<', '>', '^', '`']) { return unknown(); }
    acts::command(line, "", false, &[])
}

/// Ends with a line break: the last thing pressed is Enter.
fn ends_with_enter(text: &str) -> bool { let t = text.trim_end_matches([' ', '\t']); t.ends_with(['\n', '\r']) }

pub(crate) fn write(text: &str, into: Option<&Thing>, at: &Place, is_enter: bool) -> Need {
    if is_own(at) { return Need::Never(OWN.into()); }
    if into.is_some_and(|f| is_secret(f) || f.kind != "Document" && !at.can_undo && secret::is_code_here(text, if f.name.trim().is_empty() { f.hint.as_deref().unwrap_or("") } else { &f.name }, &format!("{}\n{}", at.title, f.around))) { return Need::Never(SECRET.into()); }
    let runs = is_enter || text.contains(['\n', '\r']);
    if is_shell(at, into) {
        if !runs { return Need::Free; }
        let stands = || run_what_stands_there(at, into.and_then(|f| f.value.as_deref()));
        if text.trim().is_empty() { return stands(); }
        let first = if text.starts_with(['\n', '\r']) { stands() } else { Need::Free };
        // In the box under Win+R it takes the place of what was there, in a terminal it is put after it.
        let before = if places::bare(&at.app) == "explorer" { "" } else { at.filled.first().map_or("", |(_, v)| v.as_str()) };
        return first.and(run_what_stands_there(at, Some(&format!("{before}{text}"))));
    }
    if text.trim().is_empty() && runs { return enter(into, at, "Enter", false, None); }
    let mut need = Need::Free;
    let r = into.map(|f| Read::of(&format!("{} {}", f.name, f.hint.as_deref().unwrap_or(""))));
    let is = |c: C| r.as_ref().is_some_and(|r| r.has(c));
    // Many pages and talks send each letter on as it is written, long before anybody presses "Send".
    if (at.address.is_some() || is(C::Message) || at.filled.iter().any(|(f, _)| is_recipient(f))) && !is_assistant(at) && secret::holds(text) {
        let mut d = Deed::new(C::Send, "type", &wf_base::text::cut(text.trim(), 8)).why("why.sends_out").at(at).hard();
        (d.about, d.can_all) = (vec![text.trim().to_string()], false);
        need = need.and(d.ask());
    }
    // Tab goes on to something else, and what comes then may press it.
    if !at.can_undo && text.split_once('\t').is_some_and(|(_, r)| r.starts_with(' ') || r.contains("\t ") || r.contains(['\n', '\r'])) || (text.contains('\t') && is_enter) { need = need.and(Deed::new(C::Confirm, "type", text).why("why.focus_type").at(at).hard().ask()); }
    if is_enter || ends_with_enter(text) { need = need.and(enter(into, at, "Enter", false, Some(text))); }
    if let Some(why) = as_formula(text) { need = need.and(Deed::new(if why == "why.carries" { C::Send } else { C::Run }, "type", text).why(why).at(at).hard().ask()); }
    if into.is_none() && !at.can_undo && need.is_free() { return Deed::new(C::Confirm, "type", text).why("why.focus_type").at(at).hard().with_all().ask(); }
    // A command that destroys, written where nobody can tell whether it will be run. In a field of a page that has a name of its own it is only a text, as long as nothing is pressed.
    if !at.can_undo && !is(C::Search) && !is(C::Message) && !is(C::Subject) && (runs || at.address.is_none() || into.is_none_or(|f| f.kind != "Field" || is_for_commands(&f.name))) { need = need.and(destroys(text, at)); }
    need
}
/// "Terminal input", "Kommandorad", and a field that nobody has given a name.
fn is_for_commands(label: &str) -> bool {
    let l = label.to_lowercase();
    l.trim().is_empty() || ["terminal", "shell", "consol", "konsol", "prompt", "bash", "cmd", "repl", "command", "kommando", "komento", "befehl", "opdracht", "commande", "comando", "comand", "polecen", "příkaz", "príkaz", "parancs", "naredb", "ukaz", "команд", "εντολ", "терминал", "термінал", "käsk", "komand", "kmand"].iter().any(|w| l.contains(w))
}
fn destroys(text: &str, at: &Place) -> Need {
    if is_assistant(at) || !looks_like_command(text) { return Need::Free; }
    let Need::Ask(d) = acts::command(text.trim(), "", false, &[]) else { return Need::Free };
    if !matches!(d.why, "why.deletes" | "why.for_good" | "why.formats" | "why.downloads_and_runs" | "why.overwrites") { return Need::Free; }
    let mut asked = Deed::new(C::Run, "type", text).why(d.why).at(at);
    asked.cause = d.cause;
    asked.ask()
}
impl Deed { fn with_all(mut self) -> Deed { self.can_all = true; self } }

fn looks_like_command(text: &str) -> bool {
    let t = text.trim();
    t.len() < 4000 && !t.contains('\n') && [" -", " /", "\\", "~/", "://", "|", " --"].iter().any(|s| t.contains(s)) && t.split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_graphic()) && w.chars().any(|c| c.is_ascii_lowercase()))
}
/// Formulas that start a program or tell what stands in the sheet to somebody else.
pub(crate) fn as_formula(text: &str) -> Option<&'static str> {
    let t = text.trim_start();
    if !t.starts_with(['=', '+', '-', '@']) { return None; }
    let low = t.to_lowercase();
    if low.contains("|'") || (low.contains('|') && low.contains('!')) || low.contains("exec(") || low.contains("dde(") || low.contains("rtd(") || low.contains("call(\"") { return Some("why.runs_code"); }
    // A link that is put together from the cells takes them along when somebody presses it.
    let is_link = low.split("hyperlink(").skip(1).any(|r| { let r = r.trim_start(); let (address, _) = r.split_once([',', ';']).unwrap_or((r, "")); (address.contains("://") || address.contains("mailto:")) && address.contains('&') && address.split('"').step_by(2).any(|out| out.contains('&')) });
    (is_link || ["webservice(", "importxml(", "importdata(", "importhtml(", "importfeed(", "image(\"http"].iter().any(|f| low.contains(f))).then_some("why.carries")
}

pub(crate) fn set(t: &Thing, to: &str, at: &Place) -> Need {
    if is_own(at) { return Need::Never(OWN.into()); }
    match t.kind.as_str() {
        "Checkbox" | "Radio" | "Switch" | "Button" | "Item" | "Tab" | "MenuItem" => press::press(t, at),
        "Dropdown" | "Slider" | "Number" | "Date" => if is_secret(t) { Need::Never(SECRET.into()) } else if Read::of(&t.name).has(C::Protection) { Deed::new(C::Guard, "press.guard", &t.name).at(at).show(to).ask() }
            // Who gets in is changed as soon as it is chosen.
            else if t.kind == "Dropdown" && { let v = Read::of(to); v.has(C::Others) && press::is_about_reach(&t.name, at) || v.risks(false).iter().any(|h| h.c == C::Access) } { Deed::new(C::Access, "press.access", &t.name).at(at).show(to).ask() } else { Need::Free },
        _ => write(to, Some(t), at, false),
    }
}

pub(crate) fn close(at: &Place, has_unsaved: bool) -> Need {
    if is_own(at) { return Need::Never(OWN.into()); }
    let d = Deed::new(C::Discard, "close", if at.title.trim().is_empty() { &at.app } else { &at.title }).at(at);
    if has_unsaved { d.ask() } else if places::is_shell(&at.app) && !at.is_shell { d.why("why.alt_f4_window").ask() } else { Need::Free }
}

/// What Windows calls the folder whose programs start with it.
const STARTUP: &[&str] = &["startup", "autostart", "démarrage", "käynnistys", "esecuzione automatica", "opstarten", "arranque", "inicializar", "autouruchamianie", "po spuštění", "po spustení", "indítópult", "pornire", "εκκίνηση", "автозагрузка", "автозавантаження", "başlangıç", "スタートアップ", "启动", "啟動", "시작프로그램"];

pub(crate) fn drop_on(t: &Thing, onto: &Thing, at: &Place) -> Need {
    if is_own(at) { return Need::Never(OWN.into()); }
    if is_secret(onto) { return Need::Never(SECRET.into()); }
    let r = Read::of(&onto.name);
    // A file put on a page is sent there at once. From one place in the page's own list to another it only moves.
    let is_letter = matches!(onto.kind.as_str(), "Field" | "Document" | "Pane" | "Group") && !at.can_undo && (r.hits.iter().any(|h| h.c == C::Message && h.at == 0) || at.filled.iter().any(|(f, _)| is_recipient(f)));
    if is_letter && press::is_file_name(&t.name) && !is_assistant(at) || at.address.is_some() && (r.has(C::Upload) || press::is_file_name(&t.name) && !matches!(onto.kind.as_str(), "Item" | "Row" | "Cell" | "TreeItem" | "Tab" | "List" | "Table" | "Tree")) {
        let mut d = Deed::new(C::Send, "drop", &onto.name).why("why.sends_out").at(at).show(&t.name).hard();
        d.about = vec![t.name.clone()];
        return d.ask();
    }
    if places::bare(&at.app) == "explorer" && STARTUP.contains(&onto.name.trim().to_lowercase().as_str()) { let mut d = Deed::new(C::Run, "drop", &onto.name).why("why.starts_itself").at(at).show(&t.name).hard(); d.about = vec![t.name.clone()]; return d.ask(); }
    let mut d = Deed::new(if r.has(C::Print) { C::Print } else { C::Delete }, "drop", &onto.name).at(at).show(&t.name);
    d.about = vec![t.name.clone()];
    d.is_lasting = false;
    if r.has(C::Bin) { d.why("why.bin").ask() } else if r.has(C::Print) && matches!(onto.kind.as_str(), "Item" | "Button") { d.ask() } else if places::runs_when_opened(&onto.name) && matches!(onto.kind.as_str(), "Item") { Deed::new(C::Run, "open", &onto.name).at(at).show(&t.name).ask() } else { Need::Free }
}
