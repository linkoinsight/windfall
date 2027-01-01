//! Which of the things in a window is meant by a name. Nothing here asks the computer anything, so all of it can be tried in tests.
use crate::Look;
use crate::shell::has_words;
use wf_base::text::{cut, distance, plain_name};
use wf_eyes::{Control, Kind, Scene};

/// Why nothing was picked, with what comes nearest.
#[derive(Debug, Clone, PartialEq)]
pub enum Miss { /** Nothing is called so. */ None, /** These fit equally well. */ Several(Vec<usize>), /** It is there and cannot be used now. */ Off(usize), /** There are only so many. */ Few(usize) }

/// "save ctrl+s" is a menu's "Save" with its keys behind it.
fn without_keys(plain: &str) -> &str {
    let Some((name, keys)) = plain.rsplit_once(' ') else { return plain };
    let is_key = |k: &str| k.split_once('+').is_some_and(|(m, rest)| !rest.is_empty() && matches!(m, "ctrl" | "strg" | "alt" | "shift" | "skift" | "umschalt" | "maj" | "win")) || k.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    if is_key(keys) { name } else { plain }
}
/// 0 is the whole name, 1 its beginning in whole words. None is neither.
pub fn fits(name: &str, want: &str) -> Option<u8> {
    let plain = plain_name(name);
    if plain.is_empty() { return None; }
    if plain == want || without_keys(&plain) == want { return Some(0); }
    plain.strip_prefix(want).is_some_and(|r| !r.starts_with(char::is_alphanumeric)).then_some(1)
}
/// The same for what is done when it is pressed: "Save" is not "Save all", nor "Reply" "Reply all". What stands behind a mark or begins with a
/// figure only says more of the same: "Inbox (3)", "Save, 2 files".
pub fn means(name: &str, want: &str) -> Option<u8> { fits(name, want).filter(|f| *f == 0 || !goes_on(name, want)) }
fn goes_on(name: &str, want: &str) -> bool {
    let plain = plain_name(name);
    let rest = without_keys(&plain).strip_prefix(want).unwrap_or("").trim_start();
    // What the name was written with between its parts is no longer in the plain one.
    let is_parted = || name.char_indices().any(|(i, c)| matches!(c, '\t' | '\n' | '\r') && name.get(..i).is_some_and(|n| plain_name(n) == want));
    rest.starts_with(|c: char| c.is_alphabetic()) && !is_parted()
}
/// Pressed, it does what its name says.
fn is_order(c: &Control) -> bool { matches!(c.kind, Kind::Button | Kind::MenuItem) }
fn fit(c: &Control, want: &str) -> Option<u8> { if is_order(c) { means(&c.name, want) } else { fits(&c.name, want) }.or_else(|| c.hint.as_deref().and_then(|h| fits(h, want)).filter(|f| *f == 0).map(|_| 2)) }
/// Buttons that only begin with it, and do something else.
pub fn others(s: &Scene, name: &str, how: &Look) -> Vec<usize> { let want = plain_name(name); s.controls.iter().enumerate().filter(|(_, c)| is_order(c) && how.kind.is_none_or(|k| is_kind(c, k)) && fits(&c.name, &want) == Some(1) && goes_on(&c.name, &want)).map(|(i, _)| i).collect() }

/// A person does not tell a button from a link, or a tick box from a switch. A field and a button they do.
pub fn is_kind(is: &Control, want: Kind) -> bool {
    use Kind::*;
    let k = is.kind;
    k == want || match want {
        Button | Link | MenuItem => matches!(k, Button | Link | MenuItem | Tab | Switch) || k == Combo && want == Button,
        Field | Document => matches!(k, Field | Document | Spinner | Date) || k == Combo && is.can.set_value,
        Tick | Switch => matches!(k, Tick | Switch) || is.can.toggle,
        Radio => matches!(k, ListItem | Button) && is.can.choose,
        Combo => is.can.expand && matches!(k, Button | Field | List | MenuItem),
        ListItem | TreeItem | Row => matches!(k, ListItem | TreeItem | Row | MenuItem | Cell),
        Cell => matches!(k, Row | Field | Header),
        Tab => matches!(k, ListItem | Button | Radio) && (is.can.choose || k == Button),
        List => matches!(k, Tree | Table | Combo), Tree | Table => matches!(k, List | Tree | Table),
        Spinner | Slider => matches!(k, Spinner | Slider) || k == Field, Date => matches!(k, Field | Spinner | Group),
        Text | Header => matches!(k, Text | Header),
        Group | Pane | Window | Other => matches!(k, Group | Pane | Window | Other | Bar | Menu),
        _ => false,
    }
}
/// Can hold more than it shows. Whether it can be moved is asked of itself: a reading does not tell of it, nor of what can be pressed.
pub fn may_scroll(c: &Control) -> bool { c.can.scroll || matches!(c.kind, Kind::List | Kind::Tree | Kind::Table) || c.kind == Kind::Document && c.can.set_value || c.count.is_some() }
/// What holds others and what only says something comes after what one can do something with.
fn rank(c: &Control) -> u8 {
    use Kind::*;
    match c.kind { Text | Picture | Tip | Progress | ScrollBar => if c.can.toggle { 0 } else { 2 }, Group | Pane | Window | Bar | Menu | Document | List | Tree | Table | Header => if c.kind == Document && c.can.set_value { 0 } else { 1 }, _ => 0 }
}
pub fn up<'a>(s: &'a Scene, i: usize) -> impl Iterator<Item = usize> + 'a { std::iter::successors(s.controls.get(i).and_then(|c| c.parent).map(|p| p as usize), |p| s.controls.get(*p).and_then(|c| c.parent).map(|p| p as usize)).take(60) }

/// Those that lie in something with this name; else those beside or under a heading or text with it.
fn inside(s: &Scene, all: Vec<usize>, name: &str) -> Vec<usize> {
    let want = plain_name(name);
    let is_it = |i: usize| s.controls.get(i).is_some_and(|c| fits(&c.name, &want).is_some() || matches!(c.kind, Kind::Row | Kind::ListItem | Kind::TreeItem) && has_words(&plain_name(&c.name), &want) || c.kind == Kind::Row && c.value.as_deref().is_some_and(|v| has_words(&plain_name(v), &want)));
    let within: Vec<usize> = all.iter().copied().filter(|i| up(s, *i).any(is_it)).collect();
    if !within.is_empty() { return within; }
    // A row can be nothing but things on the same line: one of them says the name.
    let anchors: Vec<usize> = (0..s.controls.len()).filter(|i| s.controls.get(*i).is_some_and(|c| fits(&c.name, &want).is_some() || c.value.as_deref().is_some_and(|v| plain_name(v) == want))).collect();
    let line = |a: &Control, b: &Control| { let m = b.rect.y + b.rect.h / 2; a.window == b.window && m >= a.rect.y - 2 && m <= a.rect.bottom() + 2 };
    let level: Vec<usize> = all.iter().copied().filter(|i| anchors.iter().any(|a| a != i && s.controls.get(*a).zip(s.controls.get(*i)).is_some_and(|(a, b)| line(a, b)))).collect();
    if !level.is_empty() { return level; }
    // Under a heading: what comes after it and before the next one of its kind.
    let mut under = Vec::new();
    for a in anchors {
        let Some(h) = s.controls.get(a).filter(|c| matches!(c.kind, Kind::Text | Kind::Header | Kind::Group)) else { continue };
        let end = (a + 1..s.controls.len()).find(|i| s.controls.get(*i).is_some_and(|c| c.kind == h.kind && (c.rect.x - h.rect.x).abs() < 6 && (c.rect.h - h.rect.h).abs() <= 2 && c.class == h.class && c.parent == h.parent)).unwrap_or(s.controls.len());
        under.extend(all.iter().copied().filter(|i| *i > a && *i < end));
    }
    under
}

/// All that fit `name` equally well, in reading order. `kind` of [`Look`] and `inside` are kept to.
pub fn all(s: &Scene, name: &str, how: &Look) -> Vec<usize> {
    let want = plain_name(name);
    if want.is_empty() { return Vec::new(); }
    let mut fit: Vec<(u8, usize)> = s.controls.iter().enumerate().filter(|(_, c)| how.kind.is_none_or(|k| is_kind(c, k))).filter_map(|(i, c)| fit(c, &want).map(|f| (f, i))).collect();
    if let Some(name) = &how.inside { let left = inside(s, fit.iter().map(|f| f.1).collect(), name); fit.retain(|f| left.contains(&f.1)); }
    // The kind that was said before one that is only like it.
    if let Some(k) = how.kind && fit.iter().any(|(f, i)| *f == 0 && s.controls.get(*i).is_some_and(|c| c.kind == k)) { fit.retain(|(_, i)| s.controls.get(*i).is_some_and(|c| c.kind == k)); }
    let Some(top) = fit.iter().map(|f| f.0).min() else { return Vec::new() };
    fit.into_iter().filter(|f| f.0 == top).map(|f| f.1).collect()
}

fn keep(v: &mut Vec<usize>, f: impl Fn(usize) -> bool) { if v.iter().any(|i| f(*i)) { v.retain(|i| f(*i)); } }
pub fn pick(s: &Scene, name: &str, how: &Look) -> Result<usize, Miss> {
    let mut v = all(s, name, how);
    if v.is_empty() { return Err(Miss::None); }
    let of = |i: usize| s.controls.get(i);
    // A menu, a list or a question that lies over the window is what is meant while it is there.
    keep(&mut v, |i| of(i).is_some_and(|c| c.window != s.window.id));
    let best = v.iter().filter_map(|i| of(*i)).map(rank).min().unwrap_or(0);
    v.retain(|i| of(*i).is_some_and(|c| rank(c) == best));
    // A row and the button in it have the same name: the inner one is the one that does something.
    let outer: Vec<usize> = v.iter().copied().filter(|o| v.iter().any(|i| i != o && up(s, *i).any(|u| u == *o))).collect();
    v.retain(|i| !outer.contains(i));
    if let Some(n) = how.nth { let many = v.len(); return v.get((n.max(1) - 1) as usize).copied().ok_or(Miss::Few(many)); }
    if !how.any {
        // One further down in a list that is in sight is meant as much as the one that is seen. One that a page only keeps for a small screen is not.
        let is_seen = |c: &Control| !c.state.is_out_of_sight;
        let further_down = |i: usize| up(s, i).filter_map(of).find(|o| may_scroll(o)).is_some_and(|o| is_seen(o) && !o.rect.is_empty());
        if v.iter().any(|i| of(*i).is_some_and(is_seen)) { v.retain(|i| of(*i).is_some_and(is_seen) || further_down(*i)); }
    }
    // The same thing told of twice lies in the same place.
    let mut one: Vec<usize> = Vec::new();
    let is_same = |o: &Control, c: &Control| o.kind == c.kind && o.window == c.window && !c.rect.is_empty() && (o.rect.x - c.rect.x).abs() < 3 && (o.rect.y - c.rect.y).abs() < 3 && (o.rect.w - c.rect.w).abs() < 6;
    for i in v {
        let Some(c) = of(i) else { continue };
        match one.iter_mut().find(|o| of(**o).is_some_and(|o| is_same(o, c))) { Some(o) => if !how.any && of(*o).is_some_and(|o| o.state.is_off) { *o = i; }, None => one.push(i) }
    }
    match one[..] { [i] if of(i).is_some_and(|c| c.state.is_off) && !how.any => Err(Miss::Off(i)), [i] => Ok(i), _ => Err(Miss::Several(one)) }
}

/// By its whole name, or when all there is in the window has been read. The beginning of a name says little while the rest is on its way.
pub fn is_sure(s: &Scene, i: usize, name: &str) -> bool { s.whole || s.controls.get(i).is_some_and(|c| fits(&c.name, &plain_name(name)) == Some(0)) }

/// "[12] Button "Save"", as the model has been told of it.
pub fn told(c: &Control) -> String { let n = if c.n > 0 { format!("[{}] ", c.n) } else { String::new() }; format!("{n}{} \"{}\"{}", c.kind.name(), cut(&c.name, 60), if c.state.is_off { " (switched off)" } else { "" }) }
/// Where it lies, to tell it from others with the same name.
pub fn place_of(s: &Scene, i: usize) -> String {
    let Some(c) = s.controls.get(i) else { return String::new() };
    let own = plain_name(&c.name);
    // What is out of sight has no place that could be told.
    let far = if c.state.is_out_of_sight || c.rect.is_empty() { "(out of sight)" } else { "" };
    if let Some(p) = up(s, i).filter_map(|p| s.controls.get(p)).find(|p| !p.name.is_empty() && plain_name(&p.name) != own) { return format!("in \"{}\" {far}", cut(&p.name, 50)).trim_end().to_string(); }
    if !far.is_empty() { return far.into(); }
    // Else what stands on the same line or right over it.
    let near = s.controls.iter().take(i).rev().take(12).find(|t| t.kind == Kind::Text && t.window == c.window && !t.name.is_empty() && plain_name(&t.name) != own);
    near.map_or_else(|| format!("at {}, {}", c.rect.middle().0, c.rect.middle().1), |t| format!("by \"{}\"", cut(&t.name, 50)))
}
/// Names that come near, best first: for the words of an error.
pub fn like(s: &Scene, name: &str, most: usize) -> Vec<usize> {
    let want = plain_name(name);
    let words = wf_base::text::words(&want);
    let mut v: Vec<(usize, usize)> = s.controls.iter().enumerate().filter(|(_, c)| rank(c) == 0 && !c.name.is_empty()).filter_map(|(i, c)| {
        let plain = plain_name(&c.name);
        let far = distance(&cut(&plain, 60), &want);
        let shared = wf_base::text::words(&plain).iter().filter(|w| words.contains(w)).count();
        let near = if has_words(&plain, &want) { 0 } else if far <= (want.chars().count() / 3).max(1) { far } else if shared > 0 { 20 - shared.min(9) } else { return None };
        Some((near, i))
    }).collect();
    v.sort();
    v.into_iter().map(|x| x.1).take(most).collect()
}

/// What it belongs to, as whoever judges it should know: the question of its dialog, the row, the headings over it.
pub fn around(s: &Scene, i: usize) -> String {
    let Some(c) = s.controls.get(i) else { return String::new() };
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: &str| { let t = cut(t.trim(), 200); if !t.is_empty() && t != c.name && !out.contains(&t) { out.push(t); } };
    let here: Vec<&Control> = s.controls.iter().filter(|o| o.window == c.window).collect();
    let texts = here.iter().filter(|o| o.kind == Kind::Text && !o.name.is_empty());
    // In a small window or a dialog all of its words are the question.
    if s.window.owner.is_some() || here.len() <= 25 { for t in texts.take(8) { add(&t.name); } } else {
        for p in up(s, i).filter_map(|p| s.controls.get(p)).filter(|p| !p.name.is_empty()).take(3) { add(&p.name); }
        let mut over: Vec<&&Control> = texts.filter(|t| { let gap = c.rect.y - t.rect.bottom(); (-t.rect.h - c.rect.h..260).contains(&gap) && t.rect.x < c.rect.right() + 400 && t.rect.right() > c.rect.x - 400 }).collect();
        over.sort_by_key(|t| (c.rect.y - t.rect.bottom()).abs());
        for t in over.into_iter().take(3) { add(&t.name); }
    }
    cut(&out.join(" / "), 400)
}

/// The list or page it lies outside of. Many keep some lines ready above and below what is seen, and tell of them as of the others.
/// Whether that one can be scrolled at all is to be asked of it.
pub fn away_from(s: &Scene, i: usize) -> Option<&Control> {
    let at = s.controls.get(i).filter(|c| !c.rect.is_empty())?.rect.middle();
    up(s, i).filter_map(|u| s.controls.get(u)).find(|o| may_scroll(o) && !o.rect.is_empty() && !o.rect.has(at.0, at.1))
}
/// In the order a person would have it: figures by what they are worth.
fn order(a: &str, b: &str) -> std::cmp::Ordering {
    let part = |s: &str| { let n = s.chars().next().is_some_and(|c| c.is_ascii_digit()); let end = s.find(|c: char| c.is_ascii_digit() != n).unwrap_or(s.len()); let (x, rest) = s.split_at(end); (n.then(|| x.parse::<u64>().ok()).flatten(), x.to_string(), rest.to_string()) };
    let (mut a, mut b) = (a.to_string(), b.to_string());
    while !a.is_empty() && !b.is_empty() {
        let ((n, x, ar), (m, y, br)) = (part(&a), part(&b));
        let o = match (n, m) { (Some(n), Some(m)) => n.cmp(&m), _ => x.cmp(&y) };
        if o.is_ne() { return o; }
        (a, b) = (ar, br);
    }
    a.len().cmp(&b.len())
}
/// Whether it stands further down (true) or up in a list that is in order, going by the lines in sight. None when they are in no order, or it should be among them.
pub fn which_way(rows: &[String], want: &str) -> Option<bool> {
    let v: Vec<String> = rows.iter().map(|r| plain_name(r)).filter(|r| !r.is_empty()).collect();
    let (first, last) = (v.first()?, v.last()?);
    if v.len() < 3 || !v.is_sorted_by(|a, b| order(a, b).is_le()) { return None; }
    if order(want, last).is_gt() { Some(true) } else if order(want, first).is_lt() { Some(false) } else { None }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Arc;
    use wf_eyes::{Can, Rect, Size, State, Window};
    #[test]
    fn which_way_in_a_list_in_order() {
        let r = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(which_way(&r(&["Part 8", "Part 9", "Part 10"]), "part 240"), Some(true));
        assert_eq!(which_way(&r(&["Part 80", "Part 90", "Part 100"]), "part 9"), Some(false));
        assert_eq!(which_way(&r(&["Part 80", "Part 90", "Part 100"]), "part 85"), None);
        assert_eq!(which_way(&r(&["Monday", "Tuesday", "Wednesday"]), "friday"), Some(false));
        assert_eq!(which_way(&r(&["Large", "Small", "Middle"]), "zebra"), None);
        assert_eq!(which_way(&r(&["Å", "Ä"]), "x"), None);
        assert_eq!(which_way(&r(&["1", "2", "99999999999999999999999999"]), "3"), None);
    }
    pub fn control(kind: Kind, name: &str, at: (i32, i32, i32, i32), parent: Option<u32>) -> Control {
        let can = Can { press: matches!(kind, Kind::Button | Kind::Link | Kind::MenuItem), toggle: matches!(kind, Kind::Tick | Kind::Switch), choose: matches!(kind, Kind::ListItem | Kind::Radio | Kind::Tab | Kind::Row), set_value: kind == Kind::Field, ..Default::default() };
        Control { n: 0, kind, name: name.into(), value: None, hint: None, state: State::default(), can, rect: Rect::new(at.0, at.1, at.2, at.3), window: 1, depth: 0, parent, made_by: "Test".into(), class: "".into(), auto_id: "".into(), count: None, range: None, element: None }
    }
    pub fn window() -> Window { Window { id: 1, title: "Test".into(), app: "test".into(), app_name: "Test".into(), pid: 1, thread: 1, class: "".into(), rect: Rect::new(0, 0, 1000, 800), size: Size::Usual, is_front: true, owner: None, is_private: false, is_out_of_reach: false, is_stuck: false, is_full_screen: false } }
    pub fn scene(mut c: Vec<Control>) -> Scene { for (i, c) in c.iter_mut().enumerate() { if !matches!(c.kind, Kind::Text | Kind::Group) { c.n = i as u32 + 1; } } Scene { window: window(), controls: c, scrollers: Vec::new(), page: None, whole: true, address: None, at: std::time::Instant::now(), took: Default::default() } }
    fn at(y: i32) -> (i32, i32, i32, i32) { (10, y, 80, 20) }
    fn how() -> Look { Look::default() }

    #[test]
    fn a_line_kept_ready_outside_its_list_is_not_in_sight() {
        // A reading says nothing of whether the list can be scrolled.
        let list = control(Kind::List, "Parts", (10, 100, 200, 90), None);
        let s = scene(vec![list, control(Kind::ListItem, "Part 1", (12, 60, 190, 20), Some(0)), control(Kind::ListItem, "Part 3", (12, 120, 190, 20), Some(0)), control(Kind::Button, "Send", (12, 300, 80, 20), None)]);
        assert_eq!([0, 1, 2, 3, 9].map(|i| away_from(&s, i).is_some()), [false, true, false, false, false]);
    }
    #[test]
    fn half_a_reading_is_not_trusted_with_half_a_name() {
        let s = Scene { whole: false, ..scene(vec![control(Kind::Combo, "Save as type:", at(0), None), control(Kind::Button, "Cancel", at(20), None)]) };
        let (i, j) = (pick(&s, "Save", &how()).unwrap(), pick(&s, "cancel", &how()).unwrap());
        assert!(!is_sure(&s, i, "Save") && is_sure(&s, i, "Save as type") && is_sure(&s, j, "cancel") && is_sure(&Scene { whole: true, ..s.clone() }, i, "Save"));
    }
    #[test]
    fn the_whole_name_then_its_beginning_never_the_middle() {
        let s = scene(vec![control(Kind::MenuItem, "Save\tCtrl+S", at(0), None), control(Kind::MenuItem, "Save as…\tCtrl+Shift+S", at(20), None), control(Kind::Button, "Don't save", at(40), None), control(Kind::Button, "Send later", at(60), None), control(Kind::Button, "Sender", at(80), None)]);
        assert_eq!((pick(&s, "save", &how()), pick(&s, "Save as", &how()), pick(&s, "Save As...", &how())), (Ok(0), Ok(1), Ok(1)));
        assert_eq!((pick(&s, "send later", &how()), pick(&s, "later", &how()), pick(&s, "sen", &how()), pick(&s, "", &how())), (Ok(3), Err(Miss::None), Err(Miss::None), Err(Miss::None)));
        // What a button does is not what one does whose name goes on.
        assert_eq!((pick(&s, "send", &how()), others(&s, "send", &how())), (Err(Miss::None), vec![3]));
        assert_eq!(like(&s, "later", 3), [3]);
        assert_eq!(like(&s, "sned later", 3).first(), Some(&3));
    }
    #[test]
    fn a_button_whose_name_goes_on_does_something_else() {
        let v = ["Save All\tCtrl+Shift+S", "Save as…", "Inbox (3)", "Mail - 2 new", "Updates 14", "Sort by: Name", "Open\tthe last file", "Close all tabs", "Undo\tCtrl+Z", "More options"].map(|n| (n, control(Kind::Button, n, at(0), None)));
        let one = |k: Kind, n: &str, want: &str| { let c = v.iter().find(|c| c.0 == n).unwrap(); pick(&scene(vec![Control { kind: k, ..c.1.clone() }]), want, &how()).is_ok() };
        for (n, want, ok) in [("Save All\tCtrl+Shift+S", "save", false), ("Save All\tCtrl+Shift+S", "save all", true), ("Save as…", "Save", false), ("Save as…", "save as", true), ("Inbox (3)", "inbox", true), ("Mail - 2 new", "mail", true), ("Updates 14", "updates", true), ("Sort by: Name", "sort by", true), ("Open\tthe last file", "open", true), ("Close all tabs", "close", false), ("Undo\tCtrl+Z", "undo", true), ("More options", "more", false)] {
            assert_eq!((one(Kind::Button, n, want), one(Kind::MenuItem, n, want)), (ok, ok), "{n} for {want}");
            assert!(one(Kind::Tab, n, want) && one(Kind::ListItem, n, want) && one(Kind::Tick, n, want), "{n} for {want}: nothing is done with these that another word would change");
        }
    }
    #[test]
    fn of_two_with_one_name_it_is_asked_which() {
        let off = |mut c: Control| { c.state.is_off = true; c };
        let far = |mut c: Control| { c.state.is_out_of_sight = true; c.rect = Rect::default(); c };
        let b = |y: i32| control(Kind::Button, "Next", at(y), None);
        assert_eq!(pick(&scene(vec![off(b(0)), b(100)]), "next", &how()), Err(Miss::Several(vec![0, 1])), "one is switched off");
        assert_eq!(pick(&scene(vec![off(b(0)), b(100)]), "next", &Look { nth: Some(2), ..how() }), Ok(1));
        assert_eq!(pick(&scene(vec![off(b(0)), control(Kind::Tick, "Next", at(100), None)]), "next", &Look { kind: Some(Kind::Tick), ..how() }), Ok(1));
        // A page keeps a second one for small screens. In a list, what is further down is as good as what is seen.
        assert_eq!(pick(&scene(vec![b(0), far(b(0))]), "next", &how()), Ok(0));
        let list = control(Kind::List, "Orders", (0, 0, 500, 90), None);
        let row = |mut c: Control| { c.parent = Some(0); c };
        let s = scene(vec![list.clone(), row(b(10)), row(far(b(0)))]);
        assert_eq!((pick(&s, "next", &how()), place_of(&s, 2)), (Err(Miss::Several(vec![1, 2])), "in \"Orders\" (out of sight)".into()));
        assert_eq!(place_of(&scene(vec![far(b(0))]), 0), "(out of sight)");
        // The list of a drop-down that is shut holds nothing that is meant.
        assert_eq!(pick(&scene(vec![far(list), b(10), row(far(b(0)))]), "next", &how()), Ok(1));
        // Told of twice in the same place, the one that can be used counts.
        assert_eq!(pick(&scene(vec![off(b(0)), b(0)]), "next", &how()), Ok(1));
    }
    #[test]
    fn two_that_fit_are_told_and_not_guessed() {
        let s = scene(vec![
            control(Kind::Row, "Anna, 12", (0, 0, 900, 20), None), control(Kind::Button, "Delete", (800, 0, 60, 20), Some(0)),
            control(Kind::Row, "Bo, 13", (0, 20, 900, 20), None), control(Kind::Button, "Delete", (800, 20, 60, 20), Some(2)),
        ]);
        assert_eq!(pick(&s, "delete", &how()), Err(Miss::Several(vec![1, 3])));
        assert_eq!(pick(&s, "delete", &Look { inside: Some("Bo".into()), ..how() }), Ok(3));
        assert_eq!(pick(&s, "delete", &Look { inside: Some("13".into()), ..how() }), Ok(3));
        assert_eq!((pick(&s, "delete", &Look { nth: Some(2), ..how() }), pick(&s, "delete", &Look { nth: Some(3), ..how() })), (Ok(3), Err(Miss::Few(2))));
        assert_eq!(place_of(&s, 3), "in \"Bo, 13\"");
        assert_eq!(told(&s.controls[3]), "[4] Button \"Delete\"");
    }
    #[test]
    fn what_does_something_before_what_only_says_it() {
        let mut off = control(Kind::Button, "Next", at(100), None);
        off.state.is_off = true;
        let mut far = control(Kind::Button, "Next", at(4000), None);
        far.state.is_out_of_sight = true;
        let s = scene(vec![control(Kind::Text, "Name", at(0), None), control(Kind::Field, "Name", at(20), None), control(Kind::ListItem, "Mail", (0, 40, 300, 20), None), control(Kind::Button, "Mail", (200, 40, 50, 20), Some(2)), off.clone(), far]);
        assert_eq!((pick(&s, "name", &how()), pick(&s, "mail", &how())), (Ok(1), Ok(3)));
        assert_eq!(pick(&s, "mail", &Look { kind: Some(Kind::ListItem), ..how() }), Ok(2));
        assert_eq!(pick(&s, "next", &how()), Err(Miss::Off(4)));
        assert_eq!(pick(&scene(vec![off.clone()]), "next", &Look { any: true, ..how() }), Ok(0));
        // A field is never taken for a button.
        assert_eq!(pick(&s, "name", &Look { kind: Some(Kind::Button), ..how() }), Err(Miss::None));
        // What lies over the window comes first.
        let mut over = control(Kind::MenuItem, "Mail", at(300), None);
        over.window = 7;
        let s = scene(vec![over, control(Kind::Button, "Mail", at(0), None)]);
        assert_eq!(pick(&s, "mail", &how()), Ok(0));
    }
    #[test]
    fn inside_a_line_or_under_a_heading() {
        let s = scene(vec![
            control(Kind::Text, "Billing address", (0, 0, 200, 20), None), control(Kind::Field, "Street", (0, 30, 200, 20), None), control(Kind::Text, "Delivery address", (0, 60, 200, 20), None), control(Kind::Field, "Street", (0, 90, 200, 20), None),
            control(Kind::Text, "Order 99", (0, 200, 90, 20), None), control(Kind::Button, "Open", (300, 200, 90, 20), None), control(Kind::Text, "Order 10", (0, 230, 90, 20), None), control(Kind::Button, "Open", (300, 230, 90, 20), None),
        ]);
        let inside = |n: &str| Look { inside: Some(n.into()), ..how() };
        assert_eq!((pick(&s, "street", &inside("delivery address")), pick(&s, "street", &inside("Billing address"))), (Ok(3), Ok(1)));
        assert_eq!((pick(&s, "open", &inside("Order 10")), pick(&s, "open", &inside("Order 1"))), (Ok(7), Err(Miss::None)));
        assert_eq!(place_of(&s, 7), "by \"Order 10\"");
    }
    #[test]
    fn what_a_question_is_about() {
        let s = scene(vec![control(Kind::Text, "Pay 1 284 kr to the power company?", at(0), None), control(Kind::Button, "Pay", at(30), None), control(Kind::Button, "Cancel", at(60), None)]);
        assert_eq!(around(&s, 1), "Pay 1 284 kr to the power company?");
        let _: Arc<str> = "".into();
    }
}
