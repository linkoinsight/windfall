//! The names of keys, as people, programs and models write them, and which key that is on the keyboard in use.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Which modifiers, one bit for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Mods(pub u8);
impl Mods {
    pub const CTRL: Mods = Mods(1);
    pub const SHIFT: Mods = Mods(2);
    pub const ALT: Mods = Mods(4);
    pub const WIN: Mods = Mods(8);
    pub const ALTGR: Mods = Mods(16);
    pub fn has(self, m: Mods) -> bool { self.0 & m.0 != 0 }
    pub fn and(self, m: Mods) -> Mods { Mods(self.0 | m.0) }
    pub fn is_none(self) -> bool { self.0 == 0 }
    /// In the order they are pressed. AltGr is the right Alt with the left Ctrl, on every keyboard that has it.
    pub fn keys(self) -> Vec<u16> {
        let mut out = Vec::new();
        for (m, k) in [(Mods::WIN, VK_LWIN), (Mods::CTRL, VK_LCONTROL), (Mods::ALTGR, VK_LCONTROL), (Mods::ALTGR, VK_RMENU), (Mods::ALT, VK_LMENU), (Mods::SHIFT, VK_LSHIFT)] { if self.has(m) && !out.contains(&k.0) { out.push(k.0); } }
        out
    }
    /// Which modifier a key is, left, right or neither.
    pub fn of(vk: u16) -> Mods {
        match VIRTUAL_KEY(vk) { VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Mods::CTRL, VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Mods::SHIFT, VK_MENU | VK_LMENU | VK_RMENU => Mods::ALT, VK_LWIN | VK_RWIN => Mods::WIN, _ => Mods(0) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key { /** A key by what it does, the same on every keyboard. */ Vk(u16), /** A sign, wherever this keyboard has it. */ Sign(char), /** Enter on the number pad: the same key to Windows, with another mark. */ PadEnter }

/// Modifiers and one key, or modifiers alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord { pub mods: Mods, pub key: Option<Key> }

const NAMES: &[(&str, u16)] = &[
    ("enter", 0x0D), ("return", 0x0D), ("esc", 0x1B), ("escape", 0x1B), ("tab", 0x09), ("space", 0x20), ("spacebar", 0x20), ("backspace", 0x08), ("back", 0x08), ("delete", 0x2E), ("del", 0x2E), ("insert", 0x2D), ("ins", 0x2D),
    ("home", 0x24), ("end", 0x23), ("pageup", 0x21), ("pgup", 0x21), ("prior", 0x21), ("pagedown", 0x22), ("pgdn", 0x22), ("pgdown", 0x22), ("next", 0x22),
    ("up", 0x26), ("arrowup", 0x26), ("uparrow", 0x26), ("down", 0x28), ("arrowdown", 0x28), ("downarrow", 0x28), ("left", 0x25), ("arrowleft", 0x25), ("leftarrow", 0x25), ("right", 0x27), ("arrowright", 0x27), ("rightarrow", 0x27),
    ("capslock", 0x14), ("caps", 0x14), ("numlock", 0x90), ("scrolllock", 0x91), ("printscreen", 0x2C), ("prtsc", 0x2C), ("prtscn", 0x2C), ("prtscr", 0x2C), ("snapshot", 0x2C), ("pause", 0x13), ("break", 0x13), ("pausebreak", 0x13), ("clear", 0x0C),
    ("apps", 0x5D), ("contextmenu", 0x5D), ("menukey", 0x5D), ("application", 0x5D),
    ("volumemute", 0xAD), ("mute", 0xAD), ("volumedown", 0xAE), ("volumeup", 0xAF), ("nexttrack", 0xB0), ("medianext", 0xB0), ("medianexttrack", 0xB0), ("previoustrack", 0xB1), ("prevtrack", 0xB1), ("mediaprevious", 0xB1), ("mediaprevioustrack", 0xB1), ("mediaprevtrack", 0xB1),
    ("mediastop", 0xB2), ("playpause", 0xB3), ("play/pause", 0xB3), ("play", 0xB3), ("mediaplaypause", 0xB3), ("browserback", 0xA6), ("browserforward", 0xA7), ("browserrefresh", 0xA8), ("browserstop", 0xA9), ("browsersearch", 0xAA), ("browserfavorites", 0xAB), ("browserhome", 0xAC), ("launchmail", 0xB4),
    ("multiply", 0x6A), ("numpadmultiply", 0x6A), ("numpad*", 0x6A), ("num*", 0x6A), ("add", 0x6B), ("numpadadd", 0x6B), ("numpad+", 0x6B), ("num+", 0x6B), ("subtract", 0x6D), ("numpadsubtract", 0x6D), ("numpad-", 0x6D), ("num-", 0x6D), ("decimal", 0x6E), ("numpaddecimal", 0x6E), ("numpad.", 0x6E), ("num.", 0x6E), ("divide", 0x6F), ("numpaddivide", 0x6F), ("numpad/", 0x6F), ("num/", 0x6F),
];
/// Names for signs that are awkward to write between two plus signs.
const SIGNS: &[(&str, char)] = &[
    ("plus", '+'), ("minus", '-'), ("hyphen", '-'), ("dash", '-'), ("equal", '='), ("equals", '='), ("period", '.'), ("dot", '.'), ("comma", ','), ("slash", '/'), ("backslash", '\\'), ("semicolon", ';'), ("colon", ':'), ("quote", '\''), ("apostrophe", '\''), ("doublequote", '"'), ("backquote", '`'), ("backtick", '`'), ("grave", '`'), ("tilde", '~'),
    ("bracketleft", '['), ("leftbracket", '['), ("bracketright", ']'), ("rightbracket", ']'), ("asterisk", '*'), ("hash", '#'), ("question", '?'), ("underscore", '_'), ("pipe", '|'), ("at", '@'),
];

fn modifier(name: &str) -> Option<Mods> {
    Some(match name {
        "ctrl" | "control" | "ctl" | "leftctrl" | "rightctrl" | "leftcontrol" | "rightcontrol" | "lctrl" | "rctrl" | "cmd" | "command" | "^" => Mods::CTRL,
        "shift" | "leftshift" | "rightshift" | "lshift" | "rshift" => Mods::SHIFT,
        "alt" | "menu" | "option" | "opt" | "leftalt" | "rightalt" | "lalt" | "ralt" => Mods::ALT,
        "win" | "windows" | "meta" | "super" | "windowskey" | "winkey" | "leftwin" | "rightwin" | "lwin" | "rwin" | "leftwindows" | "rightwindows" => Mods::WIN,
        "altgr" | "altgraph" => Mods::ALTGR,
        _ => return None,
    })
}

fn key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) { return Some(if c.is_ascii_alphanumeric() { Key::Vk(c.to_ascii_uppercase() as u16) } else { Key::Sign(c) }); }
    let plain: String = name.chars().filter(|c| !matches!(c, '_' | '-') || name.starts_with("num")).collect();
    let name = plain.as_str();
    if let Some((_, vk)) = NAMES.iter().find(|(n, _)| *n == name) { return Some(Key::Vk(*vk)); }
    if let Some((_, c)) = SIGNS.iter().find(|(n, _)| *n == name) { return Some(Key::Sign(*c)); }
    if matches!(name, "numpadenter" | "numenter" | "kpenter") { return Some(Key::PadEnter); }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)) { return Some(Key::Vk(0x6F + n)); }
    if let Some(n) = ["numpad", "num", "kp"].iter().find_map(|p| name.strip_prefix(p)).and_then(|n| n.parse::<u16>().ok()).filter(|n| *n < 10) { return Some(Key::Vk(0x60 + n)); }
    None
}

/// One chord without spaces in it: "ctrl+shift+s", "ctrl++", "f5", "ctrl-c".
fn chord(text: &str) -> Option<Chord> {
    if let Some(k) = key(text) { return Some(match modifier(text) { Some(m) => Chord { mods: m, key: None }, None => Chord { mods: Mods(0), key: Some(k) } }); }
    let mut out = Chord { mods: Mods(0), key: None };
    let mut rest = text;
    loop {
        // The plus key itself stands last, after the plus that ties it on: "ctrl++".
        let (part, more) = match rest.char_indices().skip(1).find(|(_, c)| *c == '+') { Some((i, _)) => (&rest[..i], Some(&rest[i + 1..])), None => (rest, None) };
        let (part, more) = match more { Some("") if key(rest).is_some() => (rest, None), Some("") => (part, None), more => (part, more) };
        if let Some(m) = modifier(part) { out.mods = out.mods.and(m); } else if out.key.is_none() { out.key = Some(key(part)?); } else { return None; }
        match more { Some(m) => rest = m, None => break }
    }
    // "ctrl+" at the end was a plus of its own.
    if out.key.is_none() && text.ends_with('+') { out.key = Some(Key::Sign('+')); }
    Some(out)
}

/// "ctrl+k ctrl+s", "page down", "Ctrl + Shift + Esc", "alt h b", "down down enter". The error says which part is no key.
pub fn parse(text: &str) -> Result<Vec<Chord>, String> {
    let mut plain = text.trim().to_lowercase();
    for (from, to) in [(" + ", "+"), (" +", "+"), ("+ ", "+"), (", ", " "), (" then ", " ")] {
        // "ctrl + +" keeps its last plus.
        if plain.len() > 2 { plain = plain.replace(from, to); }
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.is_empty() { return if text.contains(' ') { Ok(vec![Chord { mods: Mods(0), key: Some(Key::Vk(VK_SPACE.0)) }]) } else { Err("no key was named".into()) }; }
    let mut out: Vec<Chord> = Vec::new();
    // Modifiers that stand alone belong to what follows: "ctrl c".
    let mut held = Mods(0);
    let mut i = 0;
    while i < words.len() {
        // The longest name first: "page down" before "page".
        let found = (1..=3usize.min(words.len() - i)).rev().find_map(|n| chord(&words[i..i + n].concat()).map(|c| (n, c)))
            .or_else(|| words[i].contains('-').then(|| chord(&words[i].replace('-', "+"))).flatten().map(|c| (1, c)));
        let Some((n, mut c)) = found else { return Err(if words[i].contains('+') { format!("\"{}\" is not a key or shortcut", words[i]) } else { format!("there is no key called \"{}\"", words[i]) }) };
        if n > 1 && words[i..i + n].iter().all(|w| chord(w).is_some_and(|c| c.key.is_some())) && !NAMES.iter().any(|(name, _)| *name == words[i..i + n].concat()) {
            // "f1 2" is two keys and not F12.
            c = chord(words[i]).unwrap_or(c);
            c.mods = c.mods.and(held); held = Mods(0); out.push(c); i += 1;
            continue;
        }
        i += n;
        if c.key.is_none() && i < words.len() { held = held.and(c.mods); continue; }
        c.mods = c.mods.and(held);
        held = Mods(0);
        out.push(c);
    }
    Ok(out)
}

/// As it is told: "Ctrl+Shift+S".
pub fn shown(c: &Chord) -> String {
    let mut parts: Vec<String> = [(Mods::CTRL, "Ctrl"), (Mods::ALTGR, "AltGr"), (Mods::ALT, "Alt"), (Mods::SHIFT, "Shift"), (Mods::WIN, "Win")].iter().filter(|(m, _)| c.mods.has(*m)).map(|(_, n)| n.to_string()).collect();
    match c.key {
        Some(Key::Vk(v)) => parts.push(match v {
            0x30..=0x5A => char::from(v as u8).to_string(), 0x60..=0x69 => format!("Num{}", v - 0x60), 0x70..=0x87 => format!("F{}", v - 0x6F),
            v => NAMES.iter().find(|(_, k)| *k == v).map_or_else(|| format!("key {v:#x}"), |(n, _)| { let mut c = n.chars(); c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str()) }),
        }),
        Some(Key::Sign(s)) => parts.push(s.to_string()),
        Some(Key::PadEnter) => parts.push("NumEnter".into()),
        None => {}
    }
    parts.join("+")
}

/// Those with a twin on the number pad or on the other side: without the mark Shift is lost on them while Num Lock is on.
pub fn is_extended(vk: u16) -> bool { matches!(vk, 0x21..=0x28 | 0x2C..=0x2E | 0x5B..=0x5D | 0x6F | 0x90 | 0xA3 | 0xA5 | 0xA6..=0xB7) }

/// The key of this keyboard that writes the sign, with what must be held for it.
pub fn on_keyboard(c: char, layout: HKL) -> Option<(u16, Mods)> {
    let mut b = [0u16; 2];
    let [unit] = *c.encode_utf16(&mut b) else { return None };
    let r = unsafe { VkKeyScanExW(unit, layout) };
    let (vk, held) = ((r & 0xff) as u16, (r >> 8) as u8);
    if r == -1 || held & !7 != 0 { return None; }
    // Ctrl and Alt together are AltGr. A sign that needs Ctrl alone is a control character, which is something else.
    Some((vk, match held { 0 => Mods(0), 1 => Mods::SHIFT, 6 => Mods::ALTGR, 7 => Mods::ALTGR.and(Mods::SHIFT), _ => return None }))
}

/// Whether the key gives the sign at once. Keys for ^ ~ ' and the like often wait for the next letter and are written over it.
/// Asked without changing what the keyboard has kept (bit 2, Windows 10 1607 and newer).
pub fn writes(vk: u16, shift: bool, c: char, layout: HKL) -> bool {
    let (mut state, mut out) = ([0u8; 256], [0u16; 8]);
    if shift { for k in [VK_SHIFT, VK_LSHIFT] { if let Some(s) = state.get_mut(k.0 as usize) { *s = 0x80; } } }
    let n = unsafe { ToUnicodeEx(vk as u32, MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(layout)), &state, &mut out, 4, Some(layout)) };
    n == 1 && char::from_u32(out[0] as u32) == Some(c)
}
/// Chinese, Japanese, Korean and Vietnamese keyboards make other signs of the letters that are pressed.
pub fn composes(layout: HKL) -> bool { matches!(layout.0 as usize & 0x3ff, 0x04 | 0x11 | 0x12 | 0x2A) }

/// The key to press for a chord, with everything that must be held.
pub fn resolve(c: &Chord, layout: HKL) -> Result<(Mods, Option<(u16, bool)>), String> {
    Ok(match c.key {
        None => (c.mods, None),
        Some(Key::PadEnter) => (c.mods, Some((VK_RETURN.0, true))),
        // On a French keyboard the digits need Shift. As a shortcut it is the key that counts, alone it is the sign.
        Some(Key::Vk(v @ 0x30..=0x39)) if c.mods.is_none() => { let (vk, m) = on_keyboard(char::from(v as u8), layout).unwrap_or((v, Mods(0))); (m, Some((vk, false))) }
        Some(Key::Vk(v)) => (c.mods, Some((v, is_extended(v)))),
        Some(Key::Sign(s)) => { let (vk, m) = on_keyboard(s, layout).ok_or_else(|| format!("this keyboard has no key for \"{s}\""))?; (c.mods.and(m), Some((vk, false))) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn told(t: &str) -> String { match parse(t) { Ok(v) => v.iter().map(shown).collect::<Vec<_>>().join(" "), Err(e) => format!("! {e}") } }
    #[test]
    fn as_people_write_them() {
        for (a, b) in [
            ("ctrl+s", "Ctrl+S"), ("Shift + Del", "Shift+Delete"), ("Ctrl++", "Ctrl++"), ("ctrl + +", "Ctrl++"), ("Page Down", "Pageup".replace("up", "down").as_str()), ("+", "+"), ("Ctrl+K Ctrl+T", "Ctrl+K Ctrl+T"), ("Alt+H B", "Alt+H B"), ("ctrl c", "Ctrl+C"), ("Control-C", "Ctrl+C"), ("volume up", "Volumeup"), ("volume up volume up", "Volumeup Volumeup"),
            ("down down enter", "Down Down Enter"), ("win", "Win"), ("alt", "Alt"), ("win+left", "Win+Left"), ("windows + shift + s", "Shift+Win+S"), ("F12", "F12"), ("shift f10", "Shift+F10"), ("f1 2", "F1 2"), ("numpad 5", "Num5"), ("num enter", "NumEnter"), ("cmd+c", "Ctrl+C"), ("ctrl+/", "Ctrl+/"), ("alt+f4", "Alt+F4"), ("ctrl+alt+del", "Ctrl+Alt+Delete"),
            ("ctrl+page down", "Ctrl+Pagedown"), ("ctrl+minus", "Ctrl+-"), ("ctrl+-", "Ctrl+-"), ("å", "å"), ("altgr+e", "AltGr+E"), ("a b", "A B"), ("ctrl+shift+=", "Ctrl+Shift+="), ("ctrl+num+", "Ctrl+Multiply".replace("Multiply", "Add").as_str()), ("print screen", "Printscreen"), ("tab, tab, enter", "Tab Tab Enter"), ("page_up", "Pageup"), ("arrow-left", "Left"),
        ] { assert_eq!(told(a), b, "{a}"); }
        for t in ["hello", "ctrl+hello", "enter+a", "", "ctrl+", "Ctrl+Skift"] { let r = told(t); assert!(r.starts_with('!') || t == "ctrl+", "{t}: {r}"); }
        assert_eq!(told(" "), "Space");
    }
    #[test]
    fn signs_are_where_the_keyboard_has_them() {
        // Loading a keyboard is a change to the computer, if a small one, so it is only done on a test PC.
        if std::env::var_os("WINDFALL_SCREEN_TESTS").is_none() { eprintln!("skipped: loads keyboards"); return; }
        let load = |id| unsafe { LoadKeyboardLayoutW(id, KLF_NOTELLSHELL) }.unwrap();
        let (sv, us) = (load(windows::core::w!("0000041D")), load(windows::core::w!("00000409")));
        assert_eq!((on_keyboard('/', sv), on_keyboard('/', us)), (Some((0x37, Mods::SHIFT)), Some((0xBF, Mods(0)))));
        assert_eq!((on_keyboard('@', sv), on_keyboard('å', sv), on_keyboard('å', us), on_keyboard('😀', us)), (Some((0x32, Mods::ALTGR)), Some((0xDD, Mods(0))), None, None));
        let c = parse("ctrl+/").unwrap()[0];
        assert_eq!(resolve(&c, sv).unwrap(), (Mods::CTRL.and(Mods::SHIFT), Some((0x37, false))));
        assert_eq!(resolve(&parse("up").unwrap()[0], sv).unwrap(), (Mods(0), Some((0x26, true))));
        assert!(resolve(&parse("å").unwrap()[0], us).is_err());
    }
}
