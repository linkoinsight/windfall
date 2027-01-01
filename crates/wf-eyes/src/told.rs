//! A window in words for a model. Every letter is paid for with time, so: things that stand side by side share a line, a row in a list is not
//! called a row, a thing says how it is set only where that is not what one would think, and nothing is said twice. No places: they are used by
//! number or by name.
//!
//! What stands on the screen is always between quotation marks and never holds one, so no text on it can pretend to be a line of ours.
use crate::tree::{is_field, is_item, is_list, tick};
use crate::{Control, Kind, Scene};
use std::collections::{HashMap, HashSet};
use wf_base::text::one_line;

/// How much of each thing is said. The first that fits into the room there is, is taken.
struct Room { text: usize, name: usize, value: usize, rows: usize, unseen: usize, texts: bool }
const ROOMS: [Room; 5] = [
    Room { text: 400, name: 120, value: 200, rows: 100, unseen: 15, texts: true },
    Room { text: 160, name: 80, value: 100, rows: 50, unseen: 12, texts: true },
    Room { text: 80, name: 60, value: 60, rows: 25, unseen: 8, texts: true },
    Room { text: 40, name: 50, value: 40, rows: 12, unseen: 6, texts: true },
    Room { text: 0, name: 40, value: 40, rows: 8, unseen: 4, texts: false },
];

pub(crate) fn quoted(s: &str, most: usize) -> String { format!("\"{}\"", one_line(s, most).replace('"', "'")) }
fn figure(n: f64) -> String { let s = format!("{n:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// One thing. `around` is the kind of what it lies in.
fn item(c: &Control, around: Option<Kind>, room: &Room, with_focus: bool) -> String {
    if c.kind == Kind::Text { let say = quoted(&c.name, room.text.max(40)); return if c.n > 0 { format!("[{}] {say}", c.n) } else { say }; }
    let mut s = if c.n > 0 && !(c.kind == Kind::Cell && matches!(around, Some(Kind::Row | Kind::ListItem))) { format!("[{}] ", c.n) } else { String::new() };
    let plain = matches!((c.kind, around), (Kind::ListItem, Some(Kind::List)) | (Kind::TreeItem, Some(Kind::Tree | Kind::TreeItem)) | (Kind::MenuItem, Some(Kind::Menu | Kind::MenuItem)) | (Kind::Row, Some(Kind::Table)) | (Kind::Cell, Some(Kind::Row | Kind::ListItem)));
    if plain && c.kind == Kind::Row && c.name.is_empty() { s.pop(); return s; }
    if !(plain && !c.name.is_empty()) { s.push_str(c.kind.name()); if !c.name.is_empty() || c.hint.is_some() { s.push(' '); } }
    // Of a cell what stands in it, and not that it is the cell of that row.
    let in_row = c.kind == Kind::Cell && matches!(around, Some(Kind::Row | Kind::ListItem));
    if in_row && let Some(v) = &c.value && !c.state.is_secret { return if v.is_empty() { "\"\"".into() } else { quoted(v, room.value) }; }
    if !c.name.is_empty() { s.push_str(&quoted(&c.name, room.name)); }
    else if let Some(h) = &c.hint { s.push_str(&format!("({})", quoted(h, 60))); }
    else if !c.auto_id.is_empty() && !c.auto_id.bytes().all(|b| b.is_ascii_digit()) && !is_list(c.kind) { s.push_str(&format!(" id={}", quoted(&c.auto_id, 40))); }
    if let Some((least, most, now)) = c.range { s.push_str(&if c.kind == Kind::Progress && most > least { format!(" {} %", figure((now - least) / (most - least) * 100.0)) } else {
        // Some say another number than they count with: "3 pixel" for 2.
        let says = c.value.as_deref().filter(|v| !c.state.is_secret && v.chars().filter(|c| c.is_ascii_digit()).ne(figure(now).chars().filter(|c| c.is_ascii_digit())) && v.chars().any(char::is_alphanumeric));
        says.map_or(String::new(), |v| format!(" = {}", quoted(v, 40))) + &format!(" = {} ({} to {})", figure(now), figure(least), figure(most))
    }); }
    else if let Some(v) = &c.value && !c.state.is_secret && *v != c.name && !(v.is_empty() && (!is_field(c.kind) || c.state.is_read_only)) { s.push_str(" = "); s.push_str(&quoted(v, room.value)); }
    let st = &c.state;
    let mut how: Vec<String> = Vec::new();
    if st.is_secret { how.push("secret".into()); }
    match (st.ticked, c.kind) { (Some(t), Kind::Button | Kind::Switch) => how.push(match t { crate::Tri::No => "off", crate::Tri::Yes => "on", crate::Tri::Partly => "partly on" }.into()), (Some(t), Kind::Tick | Kind::ListItem | Kind::TreeItem | Kind::MenuItem | Kind::Other) => how.push(tick(t).into()), _ => {} }
    if st.chosen == Some(true) || c.kind == Kind::Radio && st.ticked == Some(crate::Tri::Yes) { how.push("selected".into()); }
    match (st.open, c.kind) { (Some(true), _) => how.push("open".into()), (Some(false), Kind::TreeItem) => how.push("closed".into()), _ => {} }
    if st.is_off { how.push("disabled".into()); }
    if st.is_read_only && is_field(c.kind) { how.push("read-only".into()); }
    if let Some(n) = c.count { how.push(format!("{n} in all")); }
    if with_focus && st.has_keyboard { how.push("has the keyboard".into()); }
    if !how.is_empty() { s.push_str(&format!(" ({})", how.join(", "))); }
    s
}
fn around(cs: &[Control], c: &Control, menu: bool) -> Option<Kind> { match c.parent.and_then(|p| cs.get(p as usize)) { Some(p) => Some(p.kind), None => menu.then_some(Kind::Menu) } }

/// The lines for those that `shows` lets through. What was left out for want of room is counted.
fn lines(cs: &[Control], room: &Room, in_menu: bool, shows: impl Fn(usize) -> bool) -> (Vec<String>, usize) {
    let mut out: Vec<String> = Vec::new();
    let mut left = 0;
    // The last one that was told: beside it there may be room for the next.
    let mut last: Option<usize> = None;
    let mut rows: HashMap<Option<u32>, (usize, usize)> = HashMap::new();
    let mut over: Option<u32> = None;
    // Rows of a list, whose empty ends are left out. In a table somebody may want to fill them in.
    let mut listed: Vec<usize> = Vec::new();
    for (i, c) in cs.iter().enumerate() {
        if c.state.is_out_of_sight || !shows(i) { continue; }
        // What lies in a row that is not told is not told either.
        if let Some(o) = over { if c.parent.is_some_and(|p| p >= o) { left += 1; continue; } over = None; }
        if !room.texts && c.kind == Kind::Text { left += 1; continue; }
        if is_item(c.kind) && c.kind != Kind::Cell {
            let r = rows.entry(c.parent).or_default();
            r.0 += 1;
            if r.0 > room.rows && !c.state.chosen.unwrap_or(false) && !c.state.has_keyboard { r.1 += 1; left += 1; over = Some(i as u32); continue; }
        }
        let its = around(cs, c, in_menu);
        let say = item(c, its, room, true);
        let beside = last.and_then(|l| cs.get(l)).filter(|l| l.parent == c.parent && l.window == c.window && !is_box_line(l) && !is_box_line(c)).is_some_and(|l| {
            // Text that runs on from the text before it, with links in it, or a row of buttons.
            let level = c.rect.y < l.rect.bottom() - 2 && c.rect.bottom() > l.rect.y + 2;
            level && !(is_item(c.kind) && c.kind != Kind::Cell && c.kind != Kind::Tab && c.kind != Kind::MenuItem)
        });
        let in_row = c.parent.is_some_and(|p| Some(p as usize) == last) && matches!(its, Some(Kind::Row | Kind::ListItem)) && matches!(c.kind, Kind::Cell | Kind::Text);
        if in_row && its == Some(Kind::ListItem) { listed.push(out.len().saturating_sub(1)); }
        match out.last_mut() {
            Some(l) if in_row && l.len() < 500 => { l.push_str(if l.ends_with('"') { ": " } else { " " }); l.push_str(&say); }
            Some(l) if beside && l.len() < 500 => { l.push_str(if c.kind == Kind::Cell { " | " } else { " " }); l.push_str(&say); }
            _ => out.push(format!("{}{say}", " ".repeat(c.depth.min(6) as usize))),
        }
        last = Some(i);
    }
    for i in listed { if let Some(l) = out.get_mut(i) { while let Some(rest) = l.strip_suffix(" | \"\"").or(l.strip_suffix(": \"\"")).map(str::len) { l.truncate(rest); } } }
    let more: usize = rows.values().map(|r| r.1).sum();
    if more > 0 { out.push(format!("(and {more} more rows in sight)")); }
    (out, left)
}
/// Things that hold others get a line of their own.
fn is_box_line(c: &Control) -> bool { is_list(c.kind) || matches!(c.kind, Kind::Group | Kind::Bar | Kind::Menu | Kind::Window | Kind::Document | Kind::Tree) }

fn unseen(cs: &[Control], most: usize) -> Option<String> {
    let mut names = Vec::new();
    let mut more = 0;
    let mut had = HashSet::new();
    for c in cs.iter().filter(|c| c.state.is_out_of_sight && !c.state.is_secret && c.name.chars().any(char::is_alphanumeric)) {
        if !had.insert(c.name.as_str()) { continue; }
        if names.len() < most { names.push(quoted(&c.name, 50)); } else { more += 1; }
    }
    (!names.is_empty()).then(|| format!("Out of sight, can be scrolled to: {}{}", names.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }))
}

fn head(s: &Scene) -> String { let mut h = format!("Window {} ({})", quoted(&s.window.title, 160), one_line(&s.window.app_name, 60).replace('"', "'")); if let Some(a) = &s.address { h.push_str(&format!("\nAddress {}", quoted(a, if a.contains('?') { 110 } else { 200 }))); } h }
fn is_on_top(s: &Scene, c: &Control) -> bool { c.window != s.window.id }
fn has_menu(s: &Scene) -> bool { s.controls.iter().any(|c| is_on_top(s, c) && c.kind == Kind::MenuItem) }

pub(crate) fn told(s: &Scene, most: usize) -> String {
    let mut text = String::new();
    for (n, room) in ROOMS.iter().enumerate() {
        text = told_in(s, room);
        if text.chars().count() <= most { return text; }
        if n + 1 == ROOMS.len() { break; }
    }
    // Still too much: the first lines, and how many there are not.
    let all = text.lines().count();
    let (mut out, mut used, mut n) = (String::new(), 0, 0);
    for l in text.lines() { let long = l.chars().count() + 1; if used + long + 60 > most { break; } out.push_str(l); out.push('\n'); used += long; n += 1; }
    out.push_str(&format!("({} more lines are not told here)", all - n));
    if out.chars().count() > most { out = wf_base::text::cut(&out, most); }
    out
}
fn told_in(s: &Scene, room: &Room) -> String {
    let mut out = vec![head(s)];
    if s.controls.iter().any(|c| &*c.made_by == crate::words::PICTURE) { out.push("(It tells of nothing in it. These words were read in its picture: they can be clicked, and letters can be wrong.)".into()); }
    let mut left = 0;
    let on_top = s.controls.iter().any(|c| is_on_top(s, c));
    if on_top {
        let menu = has_menu(s);
        let (l, n) = lines(&s.controls, room, menu, |i| s.controls.get(i).is_some_and(|c| is_on_top(s, c)));
        let is_any = !l.is_empty();
        if is_any { out.push(if menu { "A menu is open:" } else { "On top of it:" }.into()); }
        out.extend(l); left += n;
        if menu { if let Some(u) = unseen(&s.controls, room.unseen) { out.push(u); } return out.join("\n"); }
        if is_any { out.push("The window itself:".into()); }
    }
    let (l, n) = lines(&s.controls, room, false, |i| s.controls.get(i).is_some_and(|c| !is_on_top(s, c)));
    if l.is_empty() && !on_top { out.push("(It tells of nothing in it. Look at a picture.)".into()); }
    out.extend(l); left += n;
    if let Some(u) = unseen(&s.controls, room.unseen) { out.push(u); }
    if left > 0 { out.push(format!("({left} less important things in sight are not told)")); }
    if !s.whole { out.push("(Not all of it could be read in time. A picture shows the rest.)".into()); }
    out.join("\n")
}

/// The same thing in two readings. What has no number is known by what it says.
fn key(c: &Control) -> (u32, Kind, &str) { if c.n > 0 { (c.n, c.kind, "") } else { (0, c.kind, c.name.as_str()) } }

fn differs(c: &Control, w: &Control) -> bool {
    let (a, b) = (item(c, None, &ROOMS[0], false), item(w, None, &ROOMS[0], false));
    // Browsers count something in the names of their tabs, and that never stands still.
    let bare = |s: &str| s.chars().filter(|c| !c.is_ascii_digit() && !matches!(c, '.' | ',')).collect::<String>();
    a != b && !(c.kind == Kind::Tab && bare(&a) == bare(&b))
}
pub(crate) fn told_since(s: &Scene, before: &Scene, most: usize) -> String {
    let full = told(s, most);
    if before.window.id != s.window.id { return full; }
    let room = &ROOMS[1];
    let menus = (has_menu(before), has_menu(s));
    if menus.1 && !menus.0 { return full; }
    let was: HashMap<_, &Control> = before.controls.iter().filter(|c| !c.state.is_out_of_sight).map(|c| (key(c), c)).collect();
    let is: HashSet<_> = s.controls.iter().filter(|c| !c.state.is_out_of_sight).map(key).collect();
    let (mut new, mut other) = (HashSet::new(), HashSet::new());
    for (i, c) in s.controls.iter().enumerate() {
        if c.state.is_out_of_sight { continue; }
        match was.get(&key(c)) {
            None => { new.insert(i); }
            Some(w) => { if differs(c, w) || c.state.has_keyboard && !w.state.has_keyboard { other.insert(i); } }
        }
    }
    let mut out = Vec::new();
    if before.window.title != s.window.title || before.address != s.address { out.push(head(s)); }
    if menus.0 && !menus.1 { out.push("The menu is closed.".to_string()); }
    // What they lie in says where they are.
    for (what, set) in [("Now:", &other), ("New:", &new)] {
        if set.is_empty() { continue; }
        let mut with = set.clone();
        for &i in set { let mut p = s.controls.get(i).and_then(|c| c.parent); while let Some(at) = p { if !with.insert(at as usize) { break; } p = s.controls.get(at as usize).and_then(|c| c.parent); } }
        out.push(what.into());
        let (l, n) = lines(&s.controls, room, false, |i| with.contains(&i));
        out.extend(l);
        if n > 0 { out.push(format!("({n} more are not told)")); }
    }
    let gone: Vec<&Control> = before.controls.iter().filter(|c| !c.state.is_out_of_sight && !is.contains(&key(c)) && !(menus.0 && !menus.1 && is_on_top(before, c)) && !c.name.is_empty()).collect();
    if !gone.is_empty() { out.push(format!("Gone: {}{}", gone.iter().take(8).map(|c| quoted(&c.name, 40)).collect::<Vec<_>>().join(", "), if gone.len() > 8 { format!(" and {} more", gone.len() - 8) } else { String::new() })); }
    if out.is_empty() { return "Nothing in the window is different.".into(); }
    if !s.whole { out.push("(Not all of it could be read in time.)".into()); }
    let less = out.join("\n");
    if less.chars().count() * 10 >= full.chars().count() * 8 || less.chars().count() > most { full } else { less }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::control;
    use crate::{Size, Tri, Window};
    use std::time::{Duration, Instant};
    fn scene(mut controls: Vec<Control>) -> Scene {
        for (i, c) in controls.iter_mut().enumerate() { if crate::tree::is_used(c.kind) && c.n == 0 { c.n = 101 + i as u32; } }
        for i in 0..controls.len() { let d = controls[i].parent.map_or(0, |p| controls[p as usize].depth + 1); controls[i].depth = d; }
        Scene { window: Window { id: 9, title: "Form".into(), app: "form".into(), app_name: "Form Maker".into(), pid: 1, thread: 1, class: "x".into(), rect: crate::Rect::new(0, 0, 500, 500), size: Size::Usual, is_front: true, owner: None, is_private: false, is_out_of_reach: false, is_stuck: false, is_full_screen: false }, controls, scrollers: Vec::new(), page: None, whole: true, address: None, at: Instant::now(), took: Duration::ZERO }
    }
    fn with(mut c: Control, f: impl FnOnce(&mut Control)) -> Control { f(&mut c); c }
    fn sample() -> Vec<Control> {
        vec![
            with(control(Kind::Field, "Name", (0, 0, 100, 20)), |c| { c.value = Some("Anna \"A\"\nB".into()); c.state.has_keyboard = true; }),
            with(control(Kind::Field, "Password", (0, 30, 100, 20)), |c| { c.value = Some("hunter2".into()); c.state.is_secret = true; }),
            control(Kind::Text, "Read the", (0, 60, 50, 20)), control(Kind::Link, "terms", (50, 60, 30, 20)), control(Kind::Text, "first.", (80, 60, 30, 20)),
            with(control(Kind::Tick, "Agree", (0, 90, 100, 20)), |c| c.state.ticked = Some(Tri::No)),
            with(control(Kind::List, "Items", (0, 120, 100, 200)), |c| c.count = Some(10000)),
            with(control(Kind::ListItem, "One", (0, 120, 100, 20)), |c| { c.parent = Some(6); c.state.chosen = Some(true); }), with(control(Kind::ListItem, "Two", (0, 140, 100, 20)), |c| c.parent = Some(6)),
            with(control(Kind::ListItem, "Ninety", (0, 0, 0, 0)), |c| { c.parent = Some(6); c.state.is_out_of_sight = true; }),
            with(control(Kind::Slider, "Volume", (0, 330, 100, 20)), |c| c.range = Some((0.0, 100.0, 40.5))),
            with(control(Kind::Button, "Save", (0, 360, 40, 20)), |c| c.state.is_off = true), control(Kind::Button, "Cancel", (50, 360, 40, 20)),
        ]
    }
    #[test]
    fn a_window_in_few_words() {
        let s = scene(sample());
        assert_eq!(s.told(4000), "Window \"Form\" (Form Maker)\n[101] Field \"Name\" = \"Anna 'A' B\" (has the keyboard)\n[102] Field \"Password\" (secret)\n\"Read the\" [104] Link \"terms\" \"first.\"\n[106] Checkbox \"Agree\" (unticked)\n[107] List \"Items\" (10000 in all)\n [108] \"One\" (selected)\n [109] \"Two\"\n[111] Slider \"Volume\" = 40.5 (0 to 100)\n[112] Button \"Save\" (disabled) [113] Button \"Cancel\"\nOut of sight, can be scrolled to: \"Ninety\"");
    }
    #[test]
    fn what_stands_in_a_row_is_on_its_line() {
        let row = |n: i32, name: &str| with(control(Kind::ListItem, name, (0, 20 * n, 200, 20)), |c| c.parent = Some(0));
        let price = |n: i32, name: &str, of: u32| with(control(Kind::Text, name, (100, 20 * n, 60, 20)), |c| c.parent = Some(of));
        let s = scene(vec![control(Kind::List, "Stock", (0, 0, 200, 200)), row(1, "Apples"), price(1, "3 kr", 1), row(2, "Pears"), price(2, "4 kr", 3), with(control(Kind::Cell, "Note", (160, 40, 40, 20)), |c| { c.parent = Some(3); c.value = Some(String::new()); })]);
        assert_eq!(s.told(900), "Window \"Form\" (Form Maker)\n[101] List \"Stock\"\n [102] \"Apples\": \"3 kr\"\n [104] \"Pears\": \"4 kr\"");
    }
    #[test]
    fn text_on_the_screen_cannot_pretend_to_be_ours() {
        let s = scene(vec![control(Kind::Text, "x\"\n[5] Button \"Yes\u{202e}\u{200b}", (0, 0, 10, 10))]);
        assert_eq!(s.told(500), "Window \"Form\" (Form Maker)\n\"x' [5] Button 'Yes\"");
    }
    #[test]
    fn a_tab_that_counts_is_the_same_tab() {
        let one = |name: &str| scene(vec![control(Kind::Tab, name, (0, 0, 90, 20)), control(Kind::Text, "Total 12", (0, 40, 90, 20))]);
        assert_eq!(one("News - 113 MB").told_since(&one("News - 97.4 MB"), 4000), "Nothing in the window is different.");
        assert!(one("Other - 113 MB").told_since(&one("News - 113 MB"), 4000).contains("Other"));
    }
    #[test]
    fn only_what_is_different() {
        let before = scene(sample());
        assert_eq!(before.told_since(&before, 4000), "Nothing in the window is different.");
        let mut after = before.clone();
        after.controls[5].state.ticked = Some(Tri::Yes);
        after.controls[0].state.has_keyboard = false;
        after.controls[12].name = "Close".into();
        after.controls.remove(2);
        for c in &mut after.controls { c.parent = c.parent.map(|p| p - 1); }
        after.controls.push(with(control(Kind::Text, "Saved", (0, 400, 40, 20)), |_| {}));
        assert_eq!(after.told_since(&before, 4000), "Now:\n[106] Checkbox \"Agree\" (ticked)\n[113] Button \"Close\"\nNew:\n\"Saved\"\nGone: \"Read the\"");
        after.window.id = 10;
        assert!(after.told_since(&before, 4000).starts_with("Window \"Form\""));
    }
    #[test]
    fn never_longer_than_the_room_there_is() {
        let mut v = vec![control(Kind::List, "Many", (0, 0, 100, 9000))];
        for i in 0..900 { v.push(with(control(Kind::ListItem, &format!("Row number {i} with quite a long name"), (0, i * 20, 100, 20)), |c| c.parent = Some(0))); }
        for i in 0..200 { v.push(control(Kind::Button, &format!("Button {i}"), (0, 20000 + i * 30, 100, 20))); }
        v.push(control(Kind::Text, &"word ".repeat(2000), (0, 90000, 100, 20)));
        let s = scene(v);
        for most in [100, 700, 3000, 12000] { let t = s.told(most); assert!(t.chars().count() <= most, "{} of {most}", t.chars().count()); }
        assert!(s.told(12000).contains("more rows in sight") && s.told(12000).contains("Button 199"), "{}", s.told(12000));
        assert!(s.told(700).contains("more lines are not told here"));
    }
    /// What programs tell can be anything at all, and nothing of it may end us.
    #[test]
    fn no_tree_is_too_strange() {
        use Kind::*;
        let kinds = [Button, Tick, Radio, Switch, Field, Text, Link, List, ListItem, Combo, Menu, MenuItem, Tab, Tree, TreeItem, Table, Row, Cell, Header, Slider, Spinner, Progress, Picture, Document, Group, Pane, Bar, ScrollBar, Tip, Date, Window, Other];
        let names = ["", "Save", "a \"b\"\n[7] c", "\u{e700}", "\u{202e}\u{0}", "Åäö 漢字 \u{1f600}", "Shop.Models.Order", " ", "Form"];
        let mut seed = 7u64;
        let mut next = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n.max(1) };
        let mut before: Option<Scene> = None;
        for round in 0..3000 {
            let many = next(40);
            let raws: Vec<crate::tree::Raw> = (0..many).map(|i| {
                let far = |next: &mut dyn FnMut(usize) -> usize| [0, 10, -32000, 1_000_000, -1_000_000, 300][next(6)];
                let mut r = crate::tree::tests::raw(next(i + 3) as i32 - 1, kinds[next(kinds.len())], names[next(names.len())], (far(&mut next), far(&mut next), far(&mut next).max(0), far(&mut next).max(0)));
                (r.cut, r.is_trim) = (next(5) == 0, next(9) == 0);
                let c = &mut r.control;
                (c.state.is_out_of_sight, c.state.is_secret, c.state.is_off) = (next(4) == 0, next(9) == 0, next(5) == 0);
                if next(3) == 0 { c.value = Some(names[next(names.len())].into()); }
                if next(5) == 0 { c.range = Some([(0.0, 100.0, 5.0), (0.0, 0.0, 0.0), (f64::NAN, f64::INFINITY, -1.0)][next(3)]); }
                if next(5) == 0 { c.count = Some(next(9) as u32); }
                r
            }).collect();
            let mut a = crate::tree::arrange(raws, "Form");
            crate::tree::Numbers::new().give(&mut a.controls, &a.marks);
            let mut s = scene(Vec::new());
            s.controls = a.controls;
            for (i, c) in s.controls.iter().enumerate() { assert!(c.parent.is_none_or(|p| (p as usize) < i), "round {round}"); }
            for most in [0, 1, 50, 900] { assert!(s.told(most).chars().count() <= most.max(60)); }
            if let Some(b) = &before { s.told_since(b, 500); }
            before = Some(s);
        }
    }
    #[test]
    fn an_open_menu_is_told_alone() {
        let mut v = sample();
        v.insert(0, with(control(Kind::MenuItem, "Copy", (0, 0, 50, 20)), |c| c.window = 77));
        for c in v.iter_mut().skip(1) { c.parent = c.parent.map(|p| p + 1); }
        let s = scene(v);
        assert_eq!(s.told(4000), "Window \"Form\" (Form Maker)\nA menu is open:\n[101] \"Copy\"\nOut of sight, can be scrolled to: \"Ninety\"");
    }
}
