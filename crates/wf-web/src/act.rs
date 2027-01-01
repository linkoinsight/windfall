//! Doing something on a page, the way a person would: with the mouse and the keyboard of the browser itself, never with the person's.
//! Each waits until what it is about is there and usable, does it, and comes back when what it caused has come to rest.
use crate::page::{Known, Page, Place, STOPPED, address_of, answer, js};
use crate::tabs::{ASKS_FILE, Frame, Got as Has};
use crate::told::plain;
use crate::wire::{Asked, Bell, lock};
use crate::{Asks, Item, Live, Told, locked};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::text::{cut, plain_name};
use wf_base::obj;

/// How long something is waited for that is there and cannot be used yet.
const READY: Duration = Duration::from_secs(4);
const SHORT: Duration = Duration::from_secs(5);
const SHOWN: &str = "only the person fills it in. show() lets them do it";

/// How something is pressed.
#[derive(Debug, Clone, Default)]
pub struct Click { /** 0 is once. */ pub times: u32, pub right: bool, pub middle: bool, /** Held meanwhile: "ctrl", "shift", "alt". */ pub with: Vec<String>, pub hold: Option<Duration> }

/// What an act has come to. As text it is what a model is told.
#[derive(Debug, Clone, Default)]
pub struct Done {
    /// What was done: `Pressed Button "Save"`.
    pub what: String,
    /// Whether it was seen to work. False when nothing at all has changed; None when something has, and nothing that can be read.
    pub seen: Option<bool>,
    /// What is different on the page, as [`Told::told_since`] has it.
    pub change: String,
    /// What was there before, for whoever wants to take it back: the text of a field, "true" or "false" of a tick box.
    pub before: Option<String>,
    /// The page as it is now.
    pub now: Arc<Told>,
}
impl std::fmt::Display for Done { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "{}.\n{}", self.what, self.change) } }

/// What the work itself knows of how it went.
#[derive(Default)]
struct Did { what: String, before: Option<String>, seen: Option<bool>, also: Option<String>, /** It is meant to move the page. */ moves: bool }
fn did(what: String) -> Did { Did { what, ..Default::default() } }

/// Where something can be pressed: in its own frame, and in the tab.
#[derive(Clone)]
struct Spot { frame: Frame, local: i64, x: f64, y: f64, at: (f64, f64), name: String }
/// What stands in the way.
enum Hindered { Gone, By(String) }
impl From<String> for Hindered { fn from(s: String) -> Self { Hindered::By(s) } }

struct Doing<'a> { page: &'a Page, live: Arc<Live>, known: Arc<Known>, session: String, stop: &'a Stop, since: Instant, /** How often each part had changed before. */ counts: Vec<(u32, i64)> }

fn called(i: &Item) -> String { if i.name.is_empty() { format!("{} number {}", i.kind, i.n) } else { format!("{} \"{}\"", i.kind, plain(&i.name, 80)) } }
/// The same text, as far as anybody could tell who looks at it.
fn same(a: &str, b: &str) -> bool { let f = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" "); f(a) == f(b) }
/// The same but for the signs a field puts in by itself: "1234,5" and "1 234,50 kr" are not, "12345678" and "1234 5678" are.
fn alike(a: &str, b: &str) -> bool { let f = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>(); f(a) == f(b) && !f(a).is_empty() }
/// Whether a name is still the one that was judged. What counts or shows the time in it may have gone on.
fn is_still(now: &str, then: &str) -> bool { let f = |s: &str| plain_name(&s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>()); now.is_empty() || then.is_empty() || f(now) == f(then) }
fn is_yes(value: &str) -> Option<bool> {
    match plain_name(value).as_str() { "true" | "on" | "yes" | "1" | "checked" | "ticked" => Some(true), "false" | "off" | "no" | "0" | "unchecked" | "unticked" | "" => Some(false), _ => None }
}
/// Which of the choices is meant: the whole of it, else its beginning in whole words.
fn choice(all: &[(i64, String, bool)], wanted: &str) -> Result<Option<usize>, Vec<usize>> {
    let said = plain_name(wanted);
    if said.is_empty() { return Ok(None); }
    let of = |f: &dyn Fn(&str) -> bool| all.iter().enumerate().filter(|(_, o)| !o.2 && f(&plain_name(&o.1))).map(|(i, _)| i).collect::<Vec<_>>();
    if let Some(i) = of(&|s| s == said).first() { return Ok(Some(*i)); }
    let starts = of(&|s| s.strip_prefix(said.as_str()).is_some_and(|r| !r.starts_with(char::is_alphanumeric)));
    match starts.as_slice() { [] => Ok(None), [i] => Ok(Some(*i)), _ => Err(starts) }
}
fn some_of<'a>(all: impl Iterator<Item = &'a str>, count: usize) -> String {
    let l: Vec<String> = all.take(25).map(|s| plain(s, 60)).collect();
    format!("{}{}", l.join(", "), if count > l.len() { format!(" and {} more", count - l.len()) } else { String::new() })
}

// ---- keys

#[derive(Debug, Clone, PartialEq)]
struct Key { key: String, code: String, vk: u32, text: Option<String>, with: i64 }
const ALT: i64 = 1;
const CTRL: i64 = 2;
const META: i64 = 4;
const SHIFT: i64 = 8;

fn modifier(s: &str) -> Option<i64> { Some(match s.trim().to_lowercase().as_str() { "ctrl" | "control" | "strg" => CTRL, "shift" => SHIFT, "alt" => ALT, "win" | "meta" | "cmd" | "super" => META, _ => return None }) }
fn modifiers(with: &[String]) -> Result<i64, String> { with.iter().flat_map(|w| w.split('+')).try_fold(0, |a, w| modifier(w).map(|m| a | m).ok_or_else(|| format!("\"{}\" is no key that can be held", cut(w, 20)))) }

/// One that writes a character. What it is called on this keyboard or that does not matter to a page.
fn letter(c: char, with: i64) -> Key {
    let (vk, code) = match c.to_ascii_uppercase() { u @ 'A'..='Z' => (u as u32, format!("Key{u}")), u @ '0'..='9' => (u as u32, format!("Digit{u}")), ' ' => (32, "Space".into()), _ => (0, String::new()) };
    let c = if with & SHIFT != 0 { c.to_uppercase().next().unwrap_or(c) } else { c };
    Key { key: c.to_string(), code, vk, text: (with & (CTRL | ALT | META) == 0).then(|| c.to_string()), with: if c.is_uppercase() { with | SHIFT } else { with } }
}
/// "ctrl+s", "ctrl+k ctrl+s", "Page Down".
fn keys_of(said: &str) -> Result<Vec<Key>, String> {
    let mut s = format!(" {} ", said.trim().to_lowercase());
    for (a, b) in [("page down", "pagedown"), ("page up", "pageup"), ("arrow ", "arrow"), ("left arrow", "arrowleft"), ("right arrow", "arrowright"), ("up arrow", "arrowup"), ("down arrow", "arrowdown"), (" + ", "+")] { s = s.replace(a, b); }
    let mut all = Vec::new();
    for part in s.split_whitespace() {
        let (mut with, mut rest) = (0, part);
        while let Some((m, r)) = rest.split_once('+') && !r.is_empty() && let Some(m) = modifier(m) { with |= m; rest = r; }
        let named = |key: &str, vk: u32, text: Option<&str>| Key { key: key.into(), code: key.into(), vk, text: text.filter(|_| with & (CTRL | ALT | META) == 0).map(String::from), with };
        let mut chars = rest.chars();
        all.push(match rest.trim_start_matches("arrow") {
            _ if chars.next().is_some() && chars.next().is_none() => letter(rest.chars().next().unwrap_or(' '), with),
            "enter" | "return" => named("Enter", 13, Some("\r")), "tab" => named("Tab", 9, None), "escape" | "esc" => named("Escape", 27, None), "space" => letter(' ', with), "backspace" => named("Backspace", 8, None), "delete" | "del" => named("Delete", 46, None), "insert" | "ins" => named("Insert", 45, None),
            "home" => named("Home", 36, None), "end" => named("End", 35, None), "pageup" | "pgup" => named("PageUp", 33, None), "pagedown" | "pgdn" => named("PageDown", 34, None),
            "left" => named("ArrowLeft", 37, None), "up" => named("ArrowUp", 38, None), "right" => named("ArrowRight", 39, None), "down" => named("ArrowDown", 40, None),
            f if f.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (1..=12).contains(&n)) => { let n: u32 = f[1..].parse().unwrap_or(1); named(&format!("F{n}"), 111 + n, None) }
            _ => return Err(format!("\"{}\" is no key. Keys are written like \"ctrl+s\", \"Enter\" or \"Page Down\". set() writes a text in a field.", cut(part, 30))),
        });
    }
    if all.is_empty() { return Err("Say which key.".into()); }
    if all.len() > 20 { return Err("Those are too many keys at once. set() writes a text in a field.".into()); }
    Ok(all)
}
fn is_clipboard(k: &Key) -> bool { k.with & CTRL != 0 && matches!(k.key.to_lowercase().as_str(), "c" | "x" | "v" | "insert") || k.with & SHIFT != 0 && matches!(k.key.as_str(), "Insert" | "Delete") }

impl Doing<'_> {
    // ---- asking

    fn has_box(&self) -> bool { self.page.top(&self.live, |t| t.asks.is_some()).unwrap_or(true) }
    /// None when the page has put up a box meanwhile, or has closed: then nothing more is answered.
    fn wait(&self, a: Asked, bell: &Arc<Bell>, most: Duration) -> Result<Option<Json>, String> {
        let _ears = self.live.wire.listen(bell);
        let end = Instant::now() + most;
        loop {
            if let Some(got) = a.now() { return match got { Ok(j) => Ok(Some(j)), Err(_) if self.has_box() => Ok(None), Err(e) => Err(e.into()) }; }
            if self.stop.is_set() { return Err(STOPPED.into()); }
            if self.has_box() { return Ok(None); }
            let now = Instant::now();
            if now >= end { return Err("The page does not answer: it is busy with something.".into()); }
            bell.wait(end - now, self.stop);
        }
    }
    fn eval(&self, f: &Frame, code: &str, most: Duration) -> Result<Json, String> {
        let bell = Bell::new();
        let got = self.wait(self.live.ask(f, code, &bell)?, &bell, most)?;
        Ok(match got { Some(j) => answer(Ok(j))?, None => Json::Null })
    }
    fn send(&self, method: &str, with: Json) -> Result<(), String> {
        let bell = Bell::new();
        self.wait(self.live.wire.ask_on(method, with, Some(&self.session), &bell)?, &bell, SHORT).map(|_| ())
    }
    fn post(&self, method: &str, with: Json) { self.live.wire.post(method, with, Some(&self.session)); }

    // ---- reaching

    /// Waits until it can be used, and says where it is. One that has been drawn anew is found again by what it was.
    fn reach(&mut self, i: &Item, for_keys: bool) -> Result<Spot, String> {
        let mut n = i.n;
        for _ in 0..3 {
            let place = self.page.place(n);
            if let Some(Place::In { frame, serial, local, .. }) = place && let Some(f) = self.page.frame(&self.live, &frame, serial) {
                match self.reach_in(&f, local, &i.name, &called(i), for_keys) { Ok(s) => return Ok(s), Err(Hindered::By(why)) => return Err(why), Err(Hindered::Gone) => {} }
            }
            if n == 0 { return Err(format!("{} is only text, and cannot be used.", called(i))); }
            let k = self.page.fresh(&self.live, self.stop)?;
            let mut all: Vec<Item> = Vec::new();
            for o in k.told.items.iter().filter(|o| o.n > 0 && o.n != n && o.kind == i.kind && is_still(&o.name, &i.name) && o.name.is_empty() == i.name.is_empty()) { all.push(self.page.about(&self.live, o.clone(), self.stop)?); if all.len() > 8 { break; } }
            // What was judged was this one in this place, so it has to stand in the same words.
            if !i.around.is_empty() { all.retain(|o| is_still(&cut(&o.around, 300), &cut(&i.around, 300)) || o.around.contains(&i.around)); }
            let [one] = all.as_slice() else { return Err(format!("{} is no longer there: the page has changed. Look at it again.", called(i))) };
            n = one.n;
        }
        Err(format!("{} is drawn anew all the time.", called(i)))
    }
    fn reach_in(&mut self, f: &Frame, local: i64, name: &str, called: &str, for_keys: bool) -> Result<Spot, Hindered> {
        // From the outside in, for one in a page within the page.
        let path = self.path_of(f);
        for (n, _) in path.match_indices('.').chain([(path.len(), "")]).filter(|_| !path.is_empty()) {
            let its = &path[..n];
            if self.known.paths.contains_key(its) && let Some((_, around)) = self.around(its) { self.eval(&around, &format!("windfall.showFrame({})", js(its)), SHORT)?; }
        }
        let got = self.eval(f, &format!("windfall.ready({local},{},{for_keys})", READY.as_millis()), READY + SHORT)?;
        if got.is_null() { return Err(Hindered::By("The page has put up a box, which has to be answered first.".into())); }
        let its = got.get("name").text().to_string();
        match got.get("why").text() {
            "" => {}
            "gone" => return Err(Hindered::Gone),
            "off" => return Err(Hindered::By(format!("{called} is switched off."))),
            "moving" => return Err(Hindered::By(format!("{called} does not stand still."))),
            "covered" => { let by = got.get("by").text(); return Err(Hindered::By(if by.is_empty() { format!("{called} cannot be reached: something lies over it.") } else { format!("\"{}\" lies over {called}. That has to go first.", plain(by, 80)) })); }
            _ => return Err(Hindered::By(format!("{called} is there and cannot be seen. Something may have to be opened first."))),
        }
        if !is_still(&its, name) && got.get("kind").text() != "Text" { return Err(Hindered::By(format!("{called} is now called \"{}\". Look at the page again.", plain(&its, 80)))); }
        let (x, y) = (got.get("x").num().unwrap_or(-1.0), got.get("y").num().unwrap_or(-1.0));
        let at = if for_keys { (x, y) } else { self.in_tab(f, (x, y), called, true)? };
        Ok(Spot { frame: f.clone(), local, x, y, at, name: its })
    }
    fn path_of(&self, f: &Frame) -> String { self.known.paths.iter().find(|(_, o)| o.serial == f.serial).map(|(p, _)| p.clone()).unwrap_or_default() }
    /// The page that this one stands in and that is spoken to by itself.
    fn around(&self, path: &str) -> Option<(String, Frame)> { self.known.paths.iter().filter(|(p, _)| path != **p && (p.is_empty() || path.starts_with(&format!("{p}.")))).max_by_key(|(p, _)| p.len()).map(|(p, f)| (p.clone(), f.clone())) }
    /// From a place in a page within the page to that in the tab, with what may lie over it there.
    fn in_tab(&self, f: &Frame, mut at: (f64, f64), called: &str, show: bool) -> Result<(f64, f64), Hindered> {
        let mut path = self.path_of(f);
        while !path.is_empty() {
            let Some((above, around)) = self.around(&path) else { break };
            let got = self.eval(&around, &format!("windfall.frameAt({},{},{},{show})", js(&path), at.0, at.1), SHORT)?;
            let (Some(x), Some(y)) = (got.get("x").num(), got.get("y").num()) else { return Err(Hindered::Gone) };
            if !got.get("on").is_true() { return Err(Hindered::By(format!("\"{}\" lies over {called}. That has to go first.", plain(got.get("by").text(), 80)))); }
            (at, path) = ((x, y), above);
        }
        Ok(at)
    }
    /// The middle of it as it lies now, without moving anything.
    fn where_now(&self, i: &Item) -> Result<(f64, f64), String> {
        let gone = || format!("{} is no longer there.", called(i));
        let Some(Place::In { frame, serial, local, .. }) = self.page.place(i.n) else { return Err(gone()) };
        let f = self.page.frame(&self.live, &frame, serial).ok_or_else(gone)?;
        let got = self.eval(&f, &format!("windfall.placeOf({local})"), SHORT)?;
        let (Some(x), Some(y)) = (got.get("x").num(), got.get("y").num()) else { return Err(gone()) };
        self.in_tab(&f, (x, y), &called(i), false).map_err(|h| match h { Hindered::By(w) => w, Hindered::Gone => gone() })
    }
    /// From here on what changes is what was done.
    fn begin(&mut self, f: &Frame) -> Result<(), String> {
        let main = self.known.paths.get("").cloned();
        let mut counts = Vec::new();
        for f in std::iter::once(f).chain(main.iter().filter(|m| m.serial != f.serial)) { counts.push((f.serial, self.eval(f, "windfall.begin()", SHORT)?.int().unwrap_or(0))); }
        self.counts = counts;
        self.since = Instant::now();
        Ok(())
    }

    // ---- the mouse

    fn mouse(&self, kind: &str, at: (f64, f64), button: &str, count: u32, with: i64) -> Json {
        let held = match button { "left" => 1, "right" => 2, "middle" => 4, _ => 0 };
        obj! { "type": kind, "x": at.0, "y": at.1, "button": button, "buttons": if kind == "mouseReleased" { 0 } else { held }, "clickCount": count, "modifiers": with }
    }
    /// Moves the pointer there. Something may open under it then, so it is looked once more what lies there.
    fn go_to(&mut self, i: Option<&Item>, mut s: Spot) -> Result<Spot, String> {
        for _ in 0..3 {
            self.send("Input.dispatchMouseEvent", self.mouse("mouseMoved", s.at, "none", 0, 0))?;
            let hits = self.eval(&s.frame, &format!("windfall.hits({},{},{})", s.local, s.x, s.y), SHORT)?;
            if hits.is_null() || hits.is_true() { return Ok(s); }
            s = match i { Some(i) => self.reach(i, false)?, None => match self.reach_in(&s.frame.clone(), s.local, &s.name.clone(), &format!("\"{}\"", plain(&s.name, 80)), false) { Ok(s) => s, Err(Hindered::By(why)) => return Err(why), Err(Hindered::Gone) => return Err(format!("\"{}\" is no longer there.", plain(&s.name, 80))) } };
        }
        Err(format!("\"{}\" goes away or is covered as soon as the pointer comes near it.", plain(&s.name, 80)))
    }
    fn press(&mut self, i: Option<&Item>, s: Spot, how: &Click) -> Result<Spot, String> {
        let with = modifiers(&how.with)?;
        let button = if how.right { "right" } else if how.middle { "middle" } else { "left" };
        let s = self.go_to(i, s)?;
        self.begin(&s.frame)?;
        for n in 1..=how.times.clamp(1, 20) {
            // Beyond a triple click there is only more of the same.
            let n = (n - 1) % 3 + 1;
            self.post("Input.dispatchMouseEvent", self.mouse("mousePressed", s.at, button, n, with));
            let was_stopped = how.hold.is_some_and(|h| !self.stop.rest(h.min(Duration::from_secs(20))));
            // Let go of in any case.
            if was_stopped { self.post("Input.dispatchMouseEvent", self.mouse("mouseReleased", s.at, button, n, with)); return Err(STOPPED.into()); }
            self.send("Input.dispatchMouseEvent", self.mouse("mouseReleased", s.at, button, n, with))?;
            if self.has_box() { break; }
        }
        Ok(s)
    }

    // ---- the keyboard

    fn keys(&self, all: &[Key]) -> Result<(), String> {
        for (n, k) in all.iter().enumerate() {
            let event = |kind: &str| obj! { "type": kind, "key": k.key.as_str(), "code": k.code.as_str(), "windowsVirtualKeyCode": k.vk, "nativeVirtualKeyCode": k.vk, "modifiers": k.with };
            self.post("Input.dispatchKeyEvent", match &k.text { Some(t) => event("keyDown").with("text", t.as_str()).with("unmodifiedText", t.as_str()), None => event("rawKeyDown") });
            // The answer to the last is the answer to all.
            if n + 1 == all.len() { self.send("Input.dispatchKeyEvent", event("keyUp"))?; } else { self.post("Input.dispatchKeyEvent", event("keyUp")); }
        }
        Ok(())
    }
    fn insert(&self, text: &str) -> Result<(), String> { if text.is_empty() { Ok(()) } else { self.send("Input.insertText", obj! { "text": text }) } }
    /// The last letter comes from the keyboard, for pages that listen to that and not to the text.
    fn type_in(&self, text: &str) -> Result<(), String> {
        let last = text.chars().next_back().filter(|c| c.is_alphanumeric() && (*c as u32) < 0x250);
        self.insert(last.map_or(text, |c| &text[..text.len() - c.len_utf8()]))?;
        last.map_or(Ok(()), |c| self.keys(&[letter(c, 0)]))
    }
    /// The keyboard to it, with all that is in it marked.
    fn focus(&mut self, i: Option<&Item>, s: &Spot) -> Result<(), String> {
        let code = format!("windfall.select({})", s.local);
        let is_main = self.known.paths.get("").is_some_and(|m| m.serial == s.frame.serial);
        // A page within the page gets the keyboard only by being pressed.
        if is_main && self.eval(&s.frame, &code, SHORT)?.is_true() { return Ok(()); }
        let s = self.reach_in(&s.frame.clone(), s.local, "", &format!("\"{}\"", plain(&s.name, 80)), false).map_err(|h| match h { Hindered::By(w) => w, Hindered::Gone => format!("\"{}\" is no longer there.", plain(&s.name, 80)) })?;
        let s = self.press(i, s, &Click::default())?;
        match self.eval(&s.frame, &code, SHORT)? { j if j.is_null() || j.is_true() => Ok(()), _ => Err(format!("\"{}\" does not take the keyboard.", plain(&s.name, 80))) }
    }

    // ---- setting

    fn value(&self, s: &Spot) -> Result<Json, String> { self.eval(&s.frame, &format!("windfall.value({})", s.local), SHORT) }
    /// Writes in a field and says what it holds then.
    fn write(&mut self, i: &Item, s: &Spot, text: &str, is_editor: bool) -> Result<String, String> {
        let mut held = String::new();
        for by_keys in [false, true] {
            self.focus(Some(i), s)?;
            if self.has_box() { return Ok(held); }
            if !by_keys { self.begin(&s.frame)?; }
            let erase = Key { key: "Delete".into(), code: "Delete".into(), vk: 46, text: None, with: 0 };
            if text.is_empty() { self.keys(&[erase])?; }
            else if by_keys {
                self.keys(&[erase])?;
                for c in text.chars().take(3000) {
                    if self.stop.is_set() { return Err(STOPPED.into()); }
                    if c == '\n' { self.keys(&[Key { key: "Enter".into(), code: "Enter".into(), vk: 13, text: Some("\r".into()), with: SHIFT }])?; } else if (c as u32) < 0x1_0000 { self.keys(&[letter(c, 0)])?; } else { self.insert(c.encode_utf8(&mut [0; 4]))?; }
                }
            }
            else if is_editor && text.contains('\n') {
                if !self.eval(&s.frame, &format!("windfall.paste({},{})", s.local, js(text)), SHORT)?.is_true() {
                    // Enter alone sends the message in many of them.
                    let next = Key { key: "Enter".into(), code: "Enter".into(), vk: 13, text: Some("\r".into()), with: SHIFT };
                    for (n, l) in text.lines().enumerate() { if n > 0 { self.keys(std::slice::from_ref(&next))?; } self.insert(l)?; }
                }
            }
            else if is_editor { self.insert(text)?; } else { self.type_in(text)?; }
            // Some take it in a moment later.
            for _ in 0..6 {
                let got = self.value(s)?;
                if got.is_null() { return Ok(held); }
                held = got.get("value").text().to_string();
                if same(&held, text) { return Ok(held); }
                if !self.stop.rest(Duration::from_millis(30)) { return Err(STOPPED.into()); }
            }
            if alike(&held, text) { return Ok(held); }
        }
        Ok(held)
    }

    /// The choices that have come up, when they have.
    fn options(&self, s: &Spot, most: Duration) -> Result<Vec<(i64, String, bool)>, String> {
        let end = Instant::now() + most;
        let mut before = 0;
        loop {
            let got = self.eval(&s.frame, &format!("windfall.options({})", s.local), SHORT)?;
            let all: Vec<(i64, String, bool)> = got.list().iter().filter_map(|o| { let o = o.list(); Some((o.first()?.int()?, o.get(1)?.text().to_string(), o.get(2)?.int() == Some(1))) }).collect();
            // Twice as many as before is all there are.
            if !all.is_empty() && all.len() == before || Instant::now() >= end { return Ok(all); }
            before = all.len();
            if !self.stop.rest(Duration::from_millis(40)) { return Err(STOPPED.into()); }
        }
    }
    /// Presses the choice that is meant in a list that has come up. The names of what there is when it is not among them.
    fn choose(&mut self, s: &Spot, wanted: &str, can_type: bool) -> Result<String, String> {
        let mut all = self.options(s, Duration::from_millis(1500))?;
        let mut seen: Vec<String> = Vec::new();
        for round in 0..60 {
            for o in &all { if !seen.contains(&o.1) { seen.push(o.1.clone()); } }
            match choice(&all, wanted) {
                Ok(Some(n)) => {
                    let (local, name, _) = all.swap_remove(n);
                    let at = self.reach_in(&s.frame, local, &name, &format!("\"{}\"", plain(&name, 80)), false).map_err(|h| match h { Hindered::By(w) => w, Hindered::Gone => format!("The choice \"{}\" went away.", plain(&name, 80)) })?;
                    self.press(None, at, &Click::default())?;
                    return Ok(name);
                }
                Err(several) => { let some = some_of(several.iter().filter_map(|n| all.get(*n)).map(|o| o.1.as_str()), several.len()); self.keys(&keys_of("escape")?)?; return Err(format!("\"{}\" could be several of the choices: {some}.", plain(wanted, 60))); }
                Ok(None) => {}
            }
            // One that lets itself be searched; else further down in the list, which may only hold what is seen of it.
            if round == 0 && can_type && self.eval(&s.frame, "windfall.focused()", SHORT)?.at("item").list().get(1).map(Json::text) == Some("Field") { self.type_in(wanted)?; if !self.stop.rest(Duration::from_millis(250)) { return Err(STOPPED.into()); } }
            else if !self.eval(&s.frame, &format!("windfall.further({})", all.last().map_or(0, |o| o.0)), SHORT)?.is_true() { break; }
            all = self.options(s, Duration::from_millis(500))?;
        }
        Err(if seen.is_empty() { String::new() } else { some_of(seen.iter().map(String::as_str), seen.len()) })
    }
    /// One that only the keyboard moves, as sliders are that a page has made itself.
    fn slide(&mut self, i: &Item, s: &Spot, wanted: f64) -> Result<String, String> {
        self.focus(Some(i), s)?;
        self.begin(&s.frame)?;
        let now = |d: &Self| -> Result<f64, String> { d.eval(&s.frame, &format!("+windfall.element({}).getAttribute('aria-valuenow')", s.local), SHORT)?.num().ok_or_else(|| format!("{} does not say where it stands.", called(i))) };
        let (more, less) = (keys_of("right")?, keys_of("left")?);
        let mut at = now(self)?;
        let mut step = 0.0f64;
        for _ in 0..12 {
            if (at - wanted).abs() < 1e-9 || step > 0.0 && (at - wanted).abs() < step / 2.0 { break; }
            if self.stop.is_set() { return Err(STOPPED.into()); }
            let times = if step > 0.0 { ((wanted - at).abs() / step).round().clamp(1.0, 400.0) as usize } else { 1 };
            let key = if wanted > at { &more } else { &less };
            self.keys(&vec![key[0].clone(); times])?;
            let after = now(self)?;
            if after == at { break; }
            step = ((after - at) / times as f64).abs();
            at = after;
        }
        Ok(if at.fract() == 0.0 { format!("{at:.0}") } else { at.to_string() })
    }

    fn set(&mut self, i: &Item, value: &str, enter: bool) -> Result<Did, String> {
        let s = self.reach(i, true)?;
        let mut how = self.eval(&s.frame, &format!("windfall.howSet({})", s.local), SHORT)?;
        let mut s = s;
        if how.get("how").text() == "inner" { s.local = how.get("inner").int().unwrap_or(0); how = self.eval(&s.frame, &format!("windfall.howSet({})", s.local), SHORT)?; }
        let before = how.get("value").str().map(String::from);
        let what = |v: &str| format!("Set {} to \"{}\"", called(i), plain(v, 120));
        // Judged by its name as well, which page.js does not do.
        if i.is_secret || how.get("how").text() == "secret" { return Err(format!("{} is secret: {SHOWN}.", called(i))); }
        let mut d = match how.get("how").text() {
            "gone" => return Err(format!("{} is no longer there.", called(i))),
            "off" => return Err(format!("{} is switched off.", called(i))),
            "fixed" => return Err(format!("{} can only be read. The page fills it in itself, or a button beside it does.", called(i))),
            "file" => return Err(format!("{} takes files: upload() gives it one.", called(i))),
            "select" => {
                self.begin(&s.frame)?;
                let got = self.eval(&s.frame, &format!("windfall.pick({},{})", s.local, js(value)), SHORT)?;
                match got.get("why").text() { "" => {} "gone" => return Err(format!("{} is no longer there.", called(i))), why => { let l = got.get("choices").list(); return Err(format!("{} has no \"{}\"{}: {}.", called(i), plain(value, 60), if why == "several" { ", but several that begin so" } else { ". It has" }, some_of(l.iter().map(Json::text), got.get("all").int().unwrap_or(0).max(l.len() as i64) as usize))); } }
                Did { what: what(got.get("chosen").str().unwrap_or(value)), before, seen: Some(true), also: None, moves: false }
            }
            "date" | "range" | "color" => {
                let v = value.trim().replace(' ', if how.get("like").text().contains('T') { "T" } else { "" });
                self.focus(Some(i), &s)?;
                self.begin(&s.frame)?;
                let got = self.eval(&s.frame, &format!("windfall.put({},{})", s.local, js(&v)), SHORT)?;
                if let Some(why) = got.get("why").str() { return Err(if why == "gone" { format!("{} is no longer there.", called(i)) } else { format!("{} does not take \"{}\". It is written like {}.", called(i), plain(value, 60), match how.get("like").text() { "" => "#1a2b3c", l => l }) }); }
                let now = got.get("value").text();
                Did { what: what(now), before, seen: Some(now == v || now.starts_with(&v) || v.parse::<f64>().is_ok_and(|a| now.parse::<f64>().is_ok_and(|b| (a - b).abs() < 1e-9)) || v.ends_with('%')), also: None, moves: false }
            }
            "tick" => {
                let want = is_yes(value).ok_or_else(|| format!("{} is ticked or not: say true or false.", called(i)))?;
                let is = |d: &Self| -> Result<bool, String> { Ok(d.value(&s)?.get("ticked").is_true()) };
                let was = how.get("ticked").is_true();
                let word = |b| if b { "on" } else { "off" };
                if was == want { Did { what: format!("{} is {} already", called(i), word(was)), before: Some(was.to_string()), seen: Some(true), also: None, moves: false } }
                else if how.get("kind").text() == "Radio" { if !want { return Err(format!("{} cannot be taken back by itself: choose another one instead.", called(i))); } self.tick(i)?; Did { what: format!("Chose {}", called(i)), before: Some("false".into()), seen: is(self).ok(), also: None, moves: false } }
                else {
                    self.tick(i)?;
                    let mut now = is(self)?;
                    // One that is partly on goes to one of the two first; one that takes its time gets it.
                    for _ in 0..12 {
                        if now == want || self.has_box() { break; }
                        if !self.stop.rest(Duration::from_millis(50)) { return Err(STOPPED.into()); }
                        now = is(self)?;
                    }
                    Did { what: format!("Turned {} {}", called(i), word(now)), before: Some(was.to_string()), seen: Some(now == want || self.has_box()), also: (now != want && !self.has_box()).then(|| "It has not taken it.".into()), moves: false }
                }
            }
            "slider" => {
                let wanted: f64 = value.trim().trim_end_matches('%').trim().replace(',', ".").parse().map_err(|_| format!("{} takes a number.", called(i)))?;
                let now = self.slide(i, &s, wanted)?;
                let is = now.parse::<f64>().is_ok_and(|n| (n - wanted).abs() < 1e-6);
                Did { what: what(&now), before, seen: Some(is), also: (!is).then(|| "It does not stand anywhere nearer to that.".into()), moves: false }
            }
            "drop" => {
                if before.as_deref().is_some_and(|b| plain_name(b) == plain_name(value)) { Did { what: format!("{} is \"{}\" already", called(i), plain(value, 80)), before, seen: Some(true), also: None, moves: false } }
                else {
                    let at = self.reach(i, false)?;
                    let at = self.press(Some(i), at, &Click::default())?;
                    let got = self.choose(&at, value, true).map_err(|e| { let _ = keys_of("escape").and_then(|k| self.keys(&k)); if e.is_empty() { format!("{} opened no list to choose from. Look at the page.", called(i)) } else if e.ends_with('.') { e } else { format!("{} has no \"{}\". It has: {e}.", called(i), plain(value, 60)) } })?;
                    Did { what: what(&got), before, seen: None, also: None, moves: false }
                }
            }
            h @ ("text" | "combo" | "editor") => {
                let now = self.write(i, &s, value, h == "editor")?;
                let is = same(&now, value) || alike(&now, value);
                let mut also = (!is).then(|| format!("It holds \"{}\" now.", plain(&now, 200)));
                let mut now = now;
                if is && h == "combo" && !enter && !value.is_empty() {
                    let all = self.options(&s, Duration::from_millis(900))?;
                    // A search is not made by choosing what others have searched for.
                    if how.get("search").is_true() || all.is_empty() { if !all.is_empty() { also = Some(format!("It proposes: {}.", some_of(all.iter().map(|o| o.1.as_str()), all.len()))); } }
                    else { match choice(&all, value) { Ok(Some(_)) => now = self.choose(&s, value, false)?, _ => also = Some(format!("It is not chosen yet. There is: {}.", some_of(all.iter().map(|o| o.1.as_str()), all.len()))) } }
                }
                Did { what: if now.is_empty() { format!("Emptied {}", called(i)) } else { what(&now) }, before, seen: Some(is), also, moves: false }
            }
            _ => return Err(format!("{} holds nothing that can be set. It can be pressed.", called(i))),
        };
        if enter && d.seen != Some(false) && !self.has_box() {
            self.focus_only(&s)?;
            self.keys(&keys_of("enter")?)?;
            d.what.push_str(", and pressed Enter");
            d.seen = None;
        }
        Ok(d)
    }
    fn focus_only(&self, s: &Spot) -> Result<(), String> { self.eval(&s.frame, &format!("windfall.focus({})", s.local), SHORT).map(|_| ()) }
    fn tick(&mut self, i: &Item) -> Result<(), String> { let at = self.reach(i, false)?; self.press(Some(i), at, &Click::default()).map(|_| ()) }
}

impl Page {
    /// Does it, waits until what it caused has come to rest, and tells what is different.
    fn act(&self, stop: &Stop, work: impl FnOnce(&mut Doing) -> Result<Did, String>) -> Result<Done, String> {
        let _one = locked(&self.p.one, stop)?;
        let (live, known) = self.current(stop)?;
        let session = self.top(&live, |t| t.session.clone()).ok_or("The page has closed.")?;
        let mut d = Doing { page: self, live, known, session, stop, since: Instant::now(), counts: Vec::new() };
        let began = Instant::now();
        lock(&d.live.book).may_fetch(&self.root(), began + Duration::from_secs(20), 5);
        let did = work(&mut d)?;
        let (live, before) = (d.live.clone(), d.known.clone());
        self.settle(&live, d.since, Some(&d.counts), stop)?;
        // "Nothing has happened" is a hard word, and some things only take a moment more to begin: a file, a new tab, a slow answer.
        let is_quiet = |d: &Doing| self.top(&live, |t| t.target == before.target && t.asks.is_none() && t.away.is_none() && t.notes.is_empty()).unwrap_or(false) && !lock(&live.book).has_file(&self.root(), began)
            && d.counts.iter().all(|(serial, n)| self.top(&live, |t| t.frames.iter().find(|f| f.serial == *serial).cloned()).flatten().is_some_and(|f| live.eval(&f, "windfall.changes", SHORT, stop).is_ok_and(|v| v.int() == Some(*n))));
        if did.seen.is_none() && !did.moves && self.until(&live, Duration::from_millis(700), stop, || (!is_quiet(&d)).then_some(()))?.is_some() { self.settle(&live, d.since, Some(&d.counts), stop)?; }
        // What was asked for is waited for: a file is there when it is whole.
        let coming = self.until(&live, Duration::from_secs(12), stop, || (!lock(&live.book).files.iter().any(|f| f.at >= began && f.state == Has::Coming && f.root == self.root())).then_some(()))?.is_none();
        let k = self.read(&live, stop)?;
        let (new, gone) = k.told.difference(&before.told);
        let has_moved = did.moves && k.told.screen != before.told.screen;
        let is_another = has_moved || k.target != before.target || !k.told.notes.is_empty() || k.told.title != before.told.title || k.told.address != before.told.address || k.told.asks != before.told.asks || k.told.layer != before.told.layer || new.iter().chain(&gone).any(|l| !is_only_time(l));
        let has_changed = is_another || !new.is_empty() || !gone.is_empty() || !is_quiet(&d);
        let mut change = match did.also { Some(a) => a + "\n", None => String::new() };
        if coming { change.push_str("A file is still on its way.\n"); }
        if has_moved { change.push_str(&format!("Screen {} of {} is seen now.\n", k.told.screen.0, k.told.screen.1)); }
        if is_another { change.push_str(&k.told.told_since(&before.told, 6000)); }
        else if did.seen != Some(true) { change.push_str(if has_changed { "Nothing that can be read on the page is different." } else { "Nothing on the page has changed." }); }
        Ok(Done { what: did.what, seen: did.seen.or(if is_another { Some(true) } else if has_changed { None } else { Some(false) }), change: change.trim_end().into(), before: did.before, now: k.told.clone() })
    }
    /// A box of the browser's own is answered by its own way: nothing else on the page answers.
    fn answer_box(&self, yes: bool, stop: &Stop) -> Result<Done, String> {
        let words = lock(&self.p.answer).clone();
        self.act(stop, |d| {
            let kind = self.top(&d.live, |t| t.asks.as_ref().map(|a| a.kind.clone())).flatten().ok_or("The box is no longer there.")?;
            let mut with = obj! { "accept": yes };
            if yes && kind == "prompt" { with.set("promptText", words.as_str()); }
            d.since = Instant::now();
            d.live.wire.call("Page.handleJavaScriptDialog", with, Some(&d.session), SHORT, stop)?;
            self.until(&d.live, SHORT, stop, || (!d.has_box()).then_some(()))?;
            Ok(Did { seen: Some(true), ..did(format!("Answered the box with {}", if yes { "OK" } else { "Cancel" })) })
        })
    }

    pub fn click(&self, i: &Item, how: &Click, stop: &Stop) -> Result<Done, String> {
        match self.place(i.n) { Some(Place::Yes) => return self.answer_box(true, stop), Some(Place::No) => return self.answer_box(false, stop), Some(Place::Field) => return Err("The answer of the box is written with set().".into()), _ => {} }
        // Its list would open where nothing of ours can reach it.
        if i.kind == "Dropdown" && !i.choices.is_empty() && !how.right { return Err(format!("{} is a list, and set() chooses in it: {}.", called(i), some_of(i.choices.iter().map(String::as_str), i.count))); }
        if let Some(a) = &i.address { *lock(&self.p.wanted) = a.clone(); }
        self.act(stop, |d| {
            let s = d.reach(i, false)?;
            d.press(Some(i), s, how)?;
            let as_ = if how.hold.is_some() { "Held" } else if how.right { "Right-clicked" } else if how.times == 2 { "Double-clicked" } else { "Pressed" };
            Ok(did(format!("{as_} {}", called(i))))
        })
    }
    /// Whatever kind of field it is, to that value, and reads it back: a text, "true" or "false", one of the choices, a date as 2026-12-24.
    pub fn set(&self, i: &Item, value: &str, enter: bool, stop: &Stop) -> Result<Done, String> {
        if let Some(Place::Field) = self.place(i.n) {
            let before = std::mem::replace(&mut *lock(&self.p.answer), value.into());
            *lock(&self.p.known) = None;
            if enter { return self.answer_box(true, stop).map(|d| Done { before: Some(before), ..d }); }
            let live = self.live(stop)?;
            return Ok(Done { what: format!("Set {} to \"{}\"", called(i), plain(value, 120)), seen: Some(true), change: String::new(), before: Some(before), now: self.read(&live, stop)?.told.clone() });
        }
        self.act(stop, |d| d.set(i, value, enter))
    }
    /// Writes where the keyboard is.
    pub fn type_text(&self, text: &str, enter: bool, stop: &Stop) -> Result<Done, String> {
        self.act(stop, |d| {
            let Some(i) = self.focus_in(&d.live, &d.known, stop)? else { return Err("Nothing on the page has the keyboard. set() writes in a field.".into()) };
            if i.is_secret { return Err(format!("{} is secret: {SHOWN}.", called(&i))); }
            let f = d.known.paths.get("").cloned().ok_or("The page cannot be used now.")?;
            d.begin(&f)?;
            d.type_in(text)?;
            if enter { d.keys(&keys_of("enter")?)?; }
            Ok(did(format!("Typed \"{}\" in {}{}", plain(text, 120), called(&i), if enter { ", and pressed Enter" } else { "" })))
        })
    }
    /// "ctrl+s", "Enter", "ctrl+k ctrl+s".
    pub fn key(&self, keys: &str, stop: &Stop) -> Result<Done, String> {
        let all = keys_of(keys)?;
        if all.iter().any(is_clipboard) { return Err("The clipboard is the person's, and is not used here. text() and look() read, and set() writes.".into()); }
        let has_box = { let live = self.live(stop)?; self.top(&live, |t| t.asks.is_some()).unwrap_or(false) };
        if has_box { return match all[0].key.as_str() { "Enter" => self.answer_box(true, stop), "Escape" => self.answer_box(false, stop), _ => Err("A box is open: answer it first.".into()) }; }
        self.act(stop, |d| {
            let on = self.focus_in(&d.live, &d.known, stop)?;
            if let Some(i) = &on && i.is_secret && !all.iter().all(|k| matches!(k.key.as_str(), "Tab" | "Escape")) { return Err(format!("{} is secret: {SHOWN}.", called(i))); }
            let f = d.known.paths.get("").cloned().ok_or("The page cannot be used now.")?;
            d.begin(&f)?;
            d.keys(&all)?;
            Ok(Did { moves: true, ..did(format!("Pressed {}{}", plain(keys, 60), on.map(|i| format!(" in {}", called(&i))).unwrap_or_default())) })
        })
    }
    /// The pointer onto it, and it stays there.
    pub fn hover(&self, i: &Item, stop: &Stop) -> Result<Done, String> {
        self.act(stop, |d| { let s = d.reach(i, false)?; let f = s.frame.clone(); d.begin(&f)?; d.go_to(Some(i), s)?; Ok(did(format!("Pointed at {}", called(i)))) })
    }
    pub fn drag(&self, from: &Item, to: &Item, stop: &Stop) -> Result<Done, String> {
        self.act(stop, |d| {
            // First where it goes, so that both can be seen at the end.
            d.reach(to, false)?;
            let a = d.reach(from, false)?;
            let a = d.go_to(Some(from), a)?;
            let f = a.frame.clone();
            d.begin(&f)?;
            // The browser would hand it to Windows, and with that to the person's own mouse.
            d.send("Input.setInterceptDrags", obj! { "enabled": true })?;
            let to_there = || -> Result<(), String> {
                d.send("Input.dispatchMouseEvent", d.mouse("mousePressed", a.at, "left", 1, 0))?;
                for n in 1..=4 { d.send("Input.dispatchMouseEvent", d.mouse("mouseMoved", (a.at.0 + 3.0 * n as f64, a.at.1 + 2.0 * n as f64), "left", 0, 0))?; }
                // What was started may have moved everything.
                let b = d.where_now(to)?;
                for n in 1..=8 { let t = n as f64 / 8.0; d.send("Input.dispatchMouseEvent", d.mouse("mouseMoved", (a.at.0 + (b.0 - a.at.0) * t, a.at.1 + (b.1 - a.at.1) * t), "left", 0, 0))?; }
                let dragged = lock(&d.live.book).tabs.iter_mut().find(|t| t.session == d.session).and_then(|t| t.dragged.take());
                if let Some(data) = dragged {
                    for kind in ["dragEnter", "dragOver", "dragOver", "drop"] { d.send("Input.dispatchDragEvent", obj! { "type": kind, "x": b.0, "y": b.1, "data": data.clone() })?; }
                }
                d.send("Input.dispatchMouseEvent", d.mouse("mouseReleased", b, "left", 1, 0))
            };
            let done = to_there();
            // Let go of in any case.
            if done.is_err() { d.post("Input.dispatchMouseEvent", d.mouse("mouseReleased", a.at, "left", 1, 0)); }
            d.post("Input.setInterceptDrags", obj! { "enabled": false });
            done?;
            Ok(did(format!("Dragged {} to {}", called(from), called(to))))
        })
    }
    /// So many screens down, or up when it is less than nothing. With `to` it is that part of the page that scrolls; 0 screens brings it into view.
    pub fn scroll(&self, to: Option<&Item>, screens: f64, stop: &Stop) -> Result<Done, String> {
        self.act(stop, |d| {
            let (f, local) = match to {
                Some(i) => match self.place(i.n) { Some(Place::In { frame, serial, local, .. }) if let Some(f) = self.frame(&d.live, &frame, serial) => (f, local), _ => return Err(format!("{} is no longer there. Look at the page again.", called(i))) },
                None => (d.known.paths.get("").cloned().ok_or("The page cannot be used now.")?, 0),
            };
            d.begin(&f)?;
            let screens = if screens.is_finite() { screens } else { 1000.0f64.copysign(screens) };
            let got = d.eval(&f, &format!("windfall.scroll({local},{screens},{})", screens == 0.0), SHORT)?;
            if got.get("why").text() == "gone" { return Err("That is no longer there. Look at the page again.".into()); }
            let moved = got.get("moved").is_true();
            let (at, all) = (got.get("at").int().unwrap_or(1), got.get("all").int());
            let what = if screens == 0.0 { format!("Scrolled to {}", to.map(called).unwrap_or_default()) } else if !moved { format!("There is nothing further {}", if screens > 0.0 { "down" } else { "up" }) } else { format!("Scrolled {}, to screen {at}{}", if screens > 0.0 { "down" } else { "up" }, all.map(|a| format!(" of {a}")).unwrap_or_default()) };
            Ok(Did { what, seen: Some(moved), ..Default::default() })
        })
    }

    /// Another address in the same page.
    pub fn go(&self, address: &str, stop: &Stop) -> Result<(), String> {
        let to = address_of(address)?;
        let _one = locked(&self.p.one, stop)?;
        *lock(&self.p.wanted) = to.clone();
        let had = lock(&self.p.address).clone();
        *lock(&self.p.address) = to.clone();
        // One that is not there any more is opened at the new address at once.
        let opened = Instant::now();
        let live = self.live(stop)?;
        let is_new = self.top(&live, |t| t.born >= opened).unwrap_or(true);
        if is_new { return Ok(()); }
        let since = Instant::now();
        self.navigate(&live, &to, since)?;
        self.arrive(&live, since, stop).inspect_err(|_| *lock(&self.p.address) = had)
    }
    /// To the page before. In a tab that the page has opened it closes that.
    pub fn back(&self, stop: &Stop) -> Result<(), String> {
        let _one = locked(&self.p.one, stop)?;
        let live = self.live(stop)?;
        let (target, session) = self.top(&live, |t| (t.target.clone(), t.session.clone())).ok_or("The page has closed.")?;
        let since = Instant::now();
        if target != self.root() && lock(&live.book).tabs.iter().any(|t| t.target == self.root()) {
            live.wire.call("Target.closeTarget", obj! { "targetId": target.as_str() }, None, SHORT, stop)?;
            self.until(&live, SHORT, stop, || lock(&live.book).tab(&target).is_none().then_some(()))?;
            return self.settle(&live, since, Some(&[]), stop);
        }
        let h = live.wire.call("Page.getNavigationHistory", Json::Null, Some(&session), SHORT, stop)?;
        let before = h.get("currentIndex").int().filter(|n| *n > 0).and_then(|n| h.get("entries").list().get(n as usize - 1)).filter(|e| e.get("url").text() != "about:blank").ok_or("There is no page before this one.")?;
        if let Some(t) = lock(&live.book).tab(&target) { (t.away, t.is_sent, t.failed) = (Some(since), true, None); }
        live.wire.post("Page.navigateToHistoryEntry", obj! { "entryId": before.get("id").int().unwrap_or(0) }, Some(&session));
        self.arrive(&live, since, stop)
    }

    /// Files for a field that takes them, or for a button that asks for them.
    pub fn upload(&self, i: &Item, files: &[PathBuf], stop: &Stop) -> Result<Done, String> {
        if files.is_empty() { return Err("Say which file.".into()); }
        if let Some(f) = files.iter().find(|f| !f.is_file()) { return Err(format!("There is no file {}", f.display())); }
        let paths: Vec<PathBuf> = files.iter().map(|f| std::path::absolute(f).unwrap_or_else(|_| f.clone())).collect();
        self.act(stop, |d| {
            let list = Json::List(paths.iter().map(|p| p.to_string_lossy().as_ref().into()).collect());
            let mut with = obj! { "files": list };
            let place = self.place(i.n);
            let session;
            let its = match &place { Some(Place::In { frame, serial, local, .. }) => self.frame(&d.live, frame, *serial).map(|f| (f, *local)), _ => None };
            let (f, local) = its.ok_or_else(|| format!("{} is no longer there. Look at the page again.", called(i)))?;
            let several = match d.eval(&f, &format!("windfall.takesFiles({local})"), SHORT)?.int() {
                Some(n) if n > 0 => {
                    d.begin(&f)?;
                    let world = f.world.unwrap_or(0);
                    let e = d.live.wire.call("Runtime.evaluate", obj! { "expression": format!("windfall.element({local})"), "contextId": world }, Some(&f.session), SHORT, stop)?;
                    with.set("objectId", e.at("result.objectId").text());
                    session = f.session.clone();
                    n > 1
                }
                _ => {
                    if let Some(t) = lock(&d.live.book).tabs.iter_mut().find(|t| t.session == d.session) { t.chooser = None; }
                    let s = d.reach(i, false)?;
                    d.press(Some(i), s, &Click::default())?;
                    let got = self.until(&d.live, Duration::from_secs(4), stop, || self.top(&d.live, |t| t.chooser.clone()).flatten())?;
                    let (on, node, several) = got.ok_or_else(|| format!("{} was pressed and asked for no file.", called(i)))?;
                    if let Some(t) = lock(&d.live.book).tabs.iter_mut().find(|t| t.session == d.session) { t.notes.retain(|n| n != ASKS_FILE); }
                    with.set("backendNodeId", node);
                    session = on;
                    several
                }
            };
            if paths.len() > 1 && !several { return Err(format!("{} takes one file at a time.", called(i))); }
            d.live.wire.call("DOM.setFileInputFiles", with, Some(&session), Duration::from_secs(20), stop)?;
            Ok(Did { what: format!("Gave {} {}", called(i), paths.iter().filter_map(|p| p.file_name()).map(|n| format!("\"{}\"", n.to_string_lossy())).collect::<Vec<_>>().join(", ")), seen: Some(true), ..Default::default() })
        })
    }

    /// Shows the page in a window so that the person can sign in, and takes it back when they have closed it. True when it asks for nothing any more.
    pub fn show(&self, stop: &Stop) -> Result<bool, String> {
        let _one = locked(&self.p.one, stop)?;
        let asks = lock(&self.p.known).as_ref().and_then(|k| k.told.asks);
        // Where one wanted to go sends one on to the sign-in by itself, and back afterwards. A sign-in page alone often knows no way back.
        let wanted = lock(&self.p.wanted).clone();
        let to = if asks == Some(Asks::SignIn) && !wanted.is_empty() { wanted } else { self.address() };
        self.web()?.show(&to, stop)?;
        self.forget();
        *lock(&self.p.address) = to;
        self.begin(stop)?;
        let (_, k) = self.current(stop)?;
        Ok(!matches!(k.told.asks, Some(Asks::SignIn | Asks::Person)))
    }
}
/// A clock that goes on says nothing about what was done. A field that holds a time does.
fn is_only_time(line: &str) -> bool {
    let b = line.as_bytes();
    !line.contains("] ") && b.windows(4).any(|w| w[0].is_ascii_digit() && w[1] == b':' && w[2].is_ascii_digit() && w[3].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_as_they_are_said() {
        let of = |s: &str| keys_of(s).map(|l| l.iter().map(|k| format!("{}:{}{}", k.with, k.key, if k.text.is_some() { "t" } else { "" })).collect::<Vec<_>>().join(" ")).unwrap_or_else(|_| "no".into());
        for (a, b) in [("Enter", "0:Entert"), ("ctrl+s", "2:s"), ("Ctrl + Shift + Page Down", "10:PageDown"), ("ctrl+k ctrl+s", "2:k 2:s"), ("a", "0:at"), ("shift+a", "8:At"), ("ctrl++", "2:+"), ("+", "0:+t"), ("arrow up", "0:ArrowUp"), ("left arrow", "0:ArrowLeft"), ("F12", "0:F12"), ("Escape", "0:Escape"), ("space", "0: t"), ("hello", "no"), ("", "no"), ("f13", "no"), ("ctrl+", "no"), ("å", "0:åt"), ("alt+enter", "1:Enter")] { assert_eq!(of(a), b, "{a}"); }
        for (s, is) in [("ctrl+c", true), ("ctrl+V", true), ("shift+insert", true), ("ctrl+a", false), ("c", false)] { assert_eq!(keys_of(s).unwrap().iter().any(is_clipboard), is, "{s}"); }
    }
    #[test]
    fn choices_are_whole_or_begin_so() {
        let all: Vec<(i64, String, bool)> = ["Sweden", "Swedish krona", "Swedish crown", "Norway (NOK)", "Off"].iter().enumerate().map(|(i, s)| (i as i64, s.to_string(), i == 4)).collect();
        assert_eq!((choice(&all, "sweden"), choice(&all, "norway"), choice(&all, "Swed"), choice(&all, "off")), (Ok(Some(0)), Ok(Some(3)), Ok(None), Ok(None)));
        assert_eq!(choice(&all, "swedish"), Err(vec![1, 2]));
    }
    #[test]
    fn what_counts_as_the_same() {
        assert!(same("a  b\n c", "a b c") && !same("a", "b") && alike("1234 5678", "12345678") && !alike("", "") && !alike("12", "123"));
        assert!(is_still("Basket (3)", "Basket (2)") && !is_still("Delete", "Save") && is_still("", "Save"));
        assert!(is_only_time("Now 12:04:33") && !is_only_time("[3] Date \"From\": \"18:30\"") && !is_only_time("Basket: 3"));
    }
}
