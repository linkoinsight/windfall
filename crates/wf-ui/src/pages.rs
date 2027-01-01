//! What stands in the window and on the installer's page, as trees. Nothing here knows of windows, so all of it can be drawn and tried without a screen.
use crate::face::{Look3, button};
use crate::kit::*;
use crate::look::{Ink, Look};
use crate::mark::Mark;
use crate::*;
use std::collections::HashSet;
use wf_base::text::words;

pub const FIND: &str = "find";
/// The title bar, and what is inside of a card.
pub const BAR: f32 = 48.0;
const WIDEST: f32 = 820.0;

#[derive(Default)]
pub struct State { pub panes: Vec<Pane>, pub open: String, pub find: String, pub folds: HashSet<Id>, /** The row that waits for keys, and those that are held now. */ pub keys: Option<(String, String)>, /** The row whose list is open. */ pub list: Id, /** What is looked for in long lists, by row. */ pub finds: std::collections::HashMap<Id, String>, pub is_big: bool, pub is_active: bool }

pub fn row_id(r: &str) -> Id { sub(id("row"), r) }
pub fn field_id(r: &str) -> Id { sub(id("field"), r) }

/// What a row can be found by.
fn says(p: &Pane, r: &Row) -> Vec<String> {
    let mut t = format!("{} {} {} {} {}", p.title, r.title, r.note, r.words, r.under);
    match &r.control {
        Control::Choice { options, .. } => for (_, o) in options { t += " "; t += o; },
        Control::Many { options, .. } => for o in options { t += " "; t += &o.title; },
        Control::Buttons(b) => for o in b { t += " "; t += &o.text; },
        _ => {}
    }
    words(&t)
}
/// Every word they wrote begins some word there; in lists, the line has it.
pub fn is_found(have: &[String], look_for: &[String]) -> bool { look_for.iter().all(|w| have.iter().any(|h| h.starts_with(w.as_str()) || w.chars().count() >= 4 && h.contains(w.as_str()))) }

fn caption(sign: char, name: &str, i: &str, is_close: bool, w: f32) -> Node { row(vec![glyph(sign, 10.0, if is_close { Ink::OnShut } else { Ink::Text })]).along(Side::Middle).min(w, BAR).max(w, BAR).on(id(i), match i { "min" => Act::Minimize, "max" => Act::Maximize, _ => Act::CloseWindow }, Role::Button, name).skin(if is_close { Skin { over: Ink::Shut, press: Ink::Shut, ..Default::default() } } else { Skin { over: Ink::Over, press: Ink::Press, ..Default::default() } }) }
/// The three names Windows itself uses for its buttons.
pub struct Names { pub least: String, pub most: String, pub back: String, pub close: String }

fn field(i: Id, name: &str, sign: Option<char>) -> Node {
    let f = Node { kind: Kind::Field, ..Default::default() }.id(i).say(if sign.is_some() { Role::Search } else { Role::Edit }, name).grow();
    let mut kids = vec![f];
    if let Some(c) = sign { kids.insert(0, glyph(c, 13.0, Ink::Soft)); }
    row(kids).gap(8.0).pad(if sign.is_some() { 10.0 } else { 11.0 }, 5.0, 10.0, 6.0).min(0.0, 32.0).id(sub(i, "box")).skin(Skin { fill: Ink::Well, edge: Ink::Rim, foot: Ink::WellEdge, radius: 5.0, ..Default::default() })
}

pub fn window(s: &State, l: &Labels, n: &Names, look: &Look, w: f32, h: f32) -> Node {
    let f = look.text;
    let is_narrow = w < 520.0 + 240.0 * f.min(1.6);
    let nav_w = if is_narrow { 56.0 } else { 232.0 * f.min(1.5) };
    let buttons = row(vec![caption('\u{E921}', &n.least, "min", false, 46.0), caption(if s.is_big { '\u{E923}' } else { '\u{E922}' }, if s.is_big { &n.back } else { &n.most }, "max", false, 46.0), caption('\u{E8BB}', &n.close, "shut", true, 46.0)]);
    let name = row(vec![Node { kind: Kind::Icon, ..Default::default() }.min(18.0, 18.0).max(18.0, 18.0), if is_narrow { space(0.0, 0.0) } else { text("Windfall", 12.0, if s.is_active { Ink::Text } else { Ink::Faint }).most(1) }]).gap(12.0).pad(19.0, 0.0, 0.0, 0.0).min(nav_w, BAR);
    let mut search = field(id(FIND), &l.find, Some('\u{E721}')).max(420.0, 0.0);
    if f > 1.3 { (search.pad[1], search.pad[3]) = (2.0, 2.0); }
    let bar = row(vec![name, row(vec![Node { grow: 0.0, ..search }]).along(Side::Middle).pad(12.0, 0.0, 12.0, 0.0).grow(), buttons]).min(0.0, BAR);
    let look_for = words(&s.find);
    let is_finding = !look_for.is_empty();
    let nav = s.panes.iter().map(|p| {
        let on = !is_finding && p.id == s.open;
        let inside = vec![
            space(3.0, 16.0).fill(if on { Ink::Leaf } else { Ink::No }, 1.5),
            glyph(p.glyph.unwrap_or('\u{E713}'), 16.0, if on { Ink::Text } else { Ink::Soft }),
            if is_narrow { space(0.0, 0.0) } else { text(p.title.clone(), 14.0, Ink::Text).most(1).grow() },
            if p.rows.iter().any(|r| r.is_new) { dot() } else { Node::default() },
        ];
        row(inside).gap(11.0).pad(0.0, 6.0, 12.0, 8.0).min(0.0, 36.0).on(sub(id("pane"), &p.id), Act::Pane(p.id.clone()), Role::Tab, p.title.clone()).with(|s| s.chosen = Some(on)).tip(if is_narrow { p.title.clone() } else { String::new() }).skin(Skin { fill: if on { Ink::Over } else { Ink::No }, over: if on { Ink::Press } else { Ink::Over }, press: Ink::Press, radius: 5.0, ..Default::default() })
    }).collect();
    let nav = col(nav).gap(4.0).pad(8.0, 4.0, 8.0, 8.0).scrolls(id("nav")).min(nav_w, 0.0).max(nav_w, 0.0);
    let mut inside: Vec<Node> = Vec::new();
    if is_finding {
        for p in &s.panes {
            let found: Vec<&Row> = p.rows.iter().filter(|r| is_found(&says(p, r), &look_for)).collect();
            if found.is_empty() { continue; }
            inside.push(text(p.title.clone(), 14.0, Ink::Text).half().pad(2.0, if inside.is_empty() { 4.0 } else { 18.0 }, 0.0, 4.0).id(sub(id("found"), &p.id)).say(Role::Heading, p.title.clone()));
            for r in found { inside.push(card(s, l, look, r)); }
        }
        if inside.is_empty() { inside.push(col(vec![glyph('\u{E721}', 28.0, Ink::Faint), text(l.nothing.clone(), 14.0, Ink::Soft).middle()]).across(Side::Middle).gap(12.0).pad(0.0, 90.0, 0.0, 0.0)); }
    } else if let Some(p) = s.panes.iter().find(|p| p.id == s.open).or(s.panes.first()) {
        inside.push(text(p.title.clone(), 28.0, Ink::Text).half().pad(2.0, 4.0, 0.0, 14.0).id(id("title")).say(Role::Heading, p.title.clone()));
        let mut told: Vec<&str> = Vec::new();
        for r in &p.rows {
            if r.under.is_empty() { inside.push(card(s, l, look, r)); continue; }
            if told.contains(&r.under.as_str()) { continue; }
            told.push(&r.under);
            let i = sub(sub(id("under"), &p.id), &r.under);
            let is_open = s.folds.contains(&i);
            let group: Vec<&Row> = p.rows.iter().filter(|x| x.under == r.under).collect();
            inside.push(row(vec![text(r.under.clone(), 14.0, Ink::Text).half().grow(), if group.iter().any(|r| r.is_new) { dot() } else { Node::default() }, glyph(if is_open { '\u{E70E}' } else { '\u{E70D}' }, 12.0, Ink::Soft)]).gap(10.0).pad(16.0, 12.0, 14.0, 14.0).on(i, Act::Fold(i), Role::Button, r.under.clone()).with(|s| s.open = Some(is_open)).skin(CARD_OVER));
            if is_open { inside.extend(group.into_iter().map(|r| card(s, l, look, r).pad_more(14.0))); }
        }
    }
    let content = col(vec![col(inside).gap(4.0).max(WIDEST, 0.0).wide().pad(28.0, 8.0, 28.0, 36.0)]).across(Side::Middle).scrolls(id("content")).grow();
    let body = row(vec![nav, content]).across(Side::Fill).grow().max(0.0, h - BAR);
    col(vec![bar, body])
}
const CARD: Skin = Skin { fill: Ink::Card, over: Ink::No, press: Ink::No, edge: Ink::Line, radius: 7.0, foot: Ink::No };
const CARD_OVER: Skin = Skin { over: Ink::Over, press: Ink::Press, ..CARD };
fn dot() -> Node { space(7.0, 7.0).fill(Ink::Leaf, 3.5) }

/// One row: what it is and what it does to the left, and what it is set to at the right, or below when that is long.
fn card(s: &State, l: &Labels, look: &Look, r: &Row) -> Node {
    let i = row_id(&r.id);
    let f = look.text;
    let mut head = vec![text(r.title.clone(), 14.0, Ink::Text).id(sub(i, "title"))];
    if r.is_new { head.push(dot()); }
    let mut said = if r.title.is_empty() && !r.is_new { Vec::new() } else { vec![row(head).gap(8.0)] };
    if !r.note.is_empty() { said.push(text(r.note.clone(), 12.0, Ink::Soft).id(sub(i, "note"))); }
    let said = col(said).gap(1.0).across(Side::Start);
    let has_words = !(r.title.is_empty() && r.note.is_empty());
    let line = |right: Node| row(vec![said.clone().grow(), right]).gap(20.0).stack(190.0);
    let set = |v: Value| Act::Tell(Did::Set { row: r.id.clone(), value: v });
    let whole = |inside: Node| inside.pad(16.0, 11.0, 16.0, 13.0).min(0.0, 58.0).skin(CARD).id(i);
    match &r.control {
        Control::None => whole(said),
        Control::Switch(on) => line(Node { kind: Kind::Switch(*on), ..Default::default() }.min(40.0, 24.0).id(i)).pad(16.0, 11.0, 16.0, 13.0).min(0.0, 58.0).on(i, set(Value::On(!on)), Role::Switch, r.title.clone()).with(|x| (x.on, x.help) = (Some(*on), r.note.clone())).skin(CARD_OVER),
        Control::Choice { options, chosen } => {
            let now = options.iter().find(|o| o.0 == *chosen).map(|o| o.1.clone()).unwrap_or_default();
            let i = sub(i, "list");
            // As wide as the longest of them, so that it does not change with what is chosen.
            let wide = (options.iter().map(|o| o.1.chars().count()).max().unwrap_or(0) as f32 * 7.6 + 48.0).clamp(130.0, 290.0) * f.min(1.35);
            whole(line(row(vec![text(now.clone(), 14.0, Ink::Text).most(1).grow(), glyph('\u{E70D}', 11.0, Ink::Soft)]).gap(8.0).pad(12.0, 5.0, 10.0, 7.0).min(wide, 32.0).max(wide, 0.0).on(i, Act::Open(i), Role::Combo, r.title.clone()).with(|x| (x.value, x.open, x.help) = (now, Some(s.list == i), r.note.clone())).skin(Skin { fill: Ink::Wash, over: Ink::Over, press: Ink::Press, edge: Ink::Rim, radius: 5.0, ..Default::default() })))
        }
        Control::Many { options, find } => {
            let fi = field_id(&r.id);
            let mut all = if has_words { vec![said] } else { Vec::new() };
            all.push(picks(options, s.finds.get(&fi).map_or("", |f| f.as_str()), fi, i, find, l, |v| Did::Set { row: r.id.clone(), value: Value::Ticked(v) }, 6.5, f).pad(0.0, 8.0, 0.0, 0.0));
            whole(col(all))
        }
        Control::Text { .. } => whole(line(field(field_id(&r.id), if r.title.is_empty() { &r.words } else { &r.title }, None).min(250.0 * f.min(1.3), 32.0).max(250.0 * f.min(1.3), 0.0))),
        Control::Keys(k) => {
            let waits = s.keys.as_ref().filter(|w| w.0 == r.id);
            let shown = waits.map_or(k.as_str(), |w| w.1.as_str());
            let caps = |k: &str| row(k.split('+').filter(|k| !k.trim().is_empty()).map(|k| row(vec![text(k.trim(), 12.0, if waits.is_some() { Ink::Leaf } else { Ink::Text }).half()]).along(Side::Middle).pad(8.0, 3.0, 8.0, 5.0).min(26.0, 26.0).skin(Skin { fill: Ink::Well, edge: Ink::Rim, foot: Ink::WellEdge, radius: 5.0, ..Default::default() })).collect()).gap(5.0);
            let inside = if waits.is_some() && shown.is_empty() { text(l.press_keys.clone(), 13.0, Ink::Leaf) } else { caps(shown) };
            let ki = sub(i, "keys");
            whole(line(row(vec![inside, glyph('\u{E70F}', 13.0, Ink::Soft)]).gap(10.0).pad(6.0, 4.0, 10.0, 4.0).min(0.0, 36.0).on(ki, Act::Keys(r.id.clone()), Role::Button, r.title.clone()).with(|x| x.value = k.clone()).skin(Skin { fill: if waits.is_some() { Ink::LeafWash } else { Ink::No }, over: Ink::Over, press: Ink::Press, radius: 6.0, ..Default::default() })))
        }
        Control::Buttons(b) => whole(line(row(b.iter().map(|b| button(b, sub(sub(i, "button"), &b.id), Act::Tell(Did::RowButton { row: r.id.clone(), item: None, button: b.id.clone() }), if b.is_first { Look3::First } else { Look3::Plain })).collect()).gap(8.0).flows().along(Side::End))),
        Control::Progress(v) => whole(line(col(vec![Node { kind: Kind::Bar(Some(*v)), ..Default::default() }.id(sub(i, "bar")).say(Role::Bar, r.title.clone()).with(|x| x.part = Some(*v))]).min(180.0, 0.0).max(180.0, 0.0))),
        Control::Items(items) => {
            let mut all = Vec::new();
            for (n, it) in items.iter().enumerate() {
                if n > 0 { all.push(col(vec![Node { kind: Kind::Line, ..Default::default() }]).pad(8.0, 0.0, 8.0, 0.0)); }
                all.push(item(s, r, it, items, f));
            }
            // The colour under the pointer reaches a little outside of the words.
            let list = col(all).pad(8.0, 5.0, 8.0, 6.0).skin(CARD).id(i);
            if !has_words { return list; }
            // What a list is about stands above it, as in Windows' own settings.
            let mut head = vec![text(r.title.clone(), 14.0, Ink::Text).half().id(sub(i, "title")).say(Role::Heading, r.title.clone())];
            if r.is_new { head.push(dot()); }
            let mut v = vec![row(head).gap(8.0)];
            if !r.note.is_empty() { v.push(text(r.note.clone(), 12.0, Ink::Soft).id(sub(i, "note"))); }
            col(vec![col(v).gap(1.0).across(Side::Start).pad(2.0, 14.0, 0.0, 7.0), list])
        }
    }
}
fn item(s: &State, r: &Row, it: &Item, all: &[Item], f: f32) -> Node {
    let i = sub(sub(row_id(&r.id), "item"), &it.id);
    let is_open = s.folds.contains(&i);
    let mut said = vec![text(it.title.clone(), 14.0, Ink::Text).id(sub(i, "t"))];
    if !it.note.is_empty() { said.push(text(it.note.clone(), 12.0, Ink::Soft).id(sub(i, "n"))); }
    if is_open { said.push(text(it.more.clone(), 12.0, Ink::Soft).words(|w| w.line = 18.0).id(sub(i, "m")).pad(0.0, 6.0, 0.0, 2.0)); }
    // What one of them has, all leave room for, so that their words stand in one line.
    let has = |f: fn(&Item) -> bool| all.iter().any(f);
    let size = 14.0 * f.min(1.4);
    let sign = if !has(|i| i.sign != Sign::None) { Node::default() } else { col(vec![if it.sign == Sign::None { space(size, size) } else { mark(Mark::from(it.sign), size) }]).pad(0.0, 3.0 * f, 0.0, 0.0) };
    // The buttons stand in the middle of the words they belong to, but do not move when more is unfolded.
    let (words, press) = (20.0 * f + if it.note.is_empty() { 0.0 } else { 1.0 + 16.0 * f }, (18.0 * f + 8.0).max(28.0));
    let (down, press_down) = if it.buttons.is_empty() && it.more.is_empty() { (0.0, 0.0) } else { (((press - words) / 2.0).max(0.0), ((words - press) / 2.0).max(0.0)) };
    let mut line = vec![if has(|i| !i.when.is_empty()) { text(it.when.clone(), 12.0, Ink::Soft).words(|w| w.is_counting = true).pad(0.0, 2.0 * f, 0.0, 0.0).min(40.0 * f, 0.0) } else { Node::default() }, sign, col(said).gap(1.0).across(Side::Start).grow()];
    if !it.buttons.is_empty() { line.push(row(it.buttons.iter().map(|b| quiet(b, sub(sub(i, "b"), &b.id), Act::Tell(Did::RowButton { row: r.id.clone(), item: Some(it.id.clone()), button: b.id.clone() }))).collect()).gap(4.0).pad(0.0, press_down, 0.0, 0.0)); }
    if has(|i| !i.more.is_empty()) { line.push(if it.more.is_empty() { space(16.0, 28.0) } else { row(vec![glyph(if is_open { '\u{E70E}' } else { '\u{E70D}' }, 11.0, Ink::Soft)]).min(16.0, press).along(Side::Middle).pad(0.0, press_down, 0.0, 0.0) }); }
    let n = row(line).gap(12.0).across(Side::Start).pad(8.0, 8.0 + down, 8.0, 9.0 + down);
    let n = if it.more.is_empty() { n.id(i).say(Role::Item, it.title.clone()) } else { n.on(i, Act::Fold(i), Role::Item, it.title.clone()).with(|x| x.open = Some(is_open)).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 6.0, ..Default::default() }) };
    n.with(|x| x.help = [it.when.as_str(), it.note.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(", "))
}
/// A button in a list: only its words, in the colour of what can be pressed, until the pointer is on it.
fn quiet(b: &Button, i: Id, a: Act) -> Node { row(vec![text(b.text.clone(), 13.0, Ink::Leaf).words(|w| if b.is_first { w.weight = crate::gfx::Weight::Half })]).along(Side::Middle).pad(10.0, 3.0, 10.0, 5.0).min(0.0, 28.0).on(i, a, Role::Button, b.text.clone()).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 5.0, ..Default::default() }) }

/// Things to tick. When there are many, a field finds them, and those that are ticked stand first.
pub fn picks(all: &[Pick], find: &str, fi: Id, base: Id, hint: &str, l: &Labels, tell: impl Fn(Vec<String>) -> Did, most: f32, look_text: f32) -> Node {
    let look_for = words(find);
    let is_long = all.len() as f32 > most;
    let shown: Vec<&Pick> = all.iter().filter(|p| look_for.is_empty() || is_found(&words(&format!("{} {} {}", p.title, p.note, p.id)), &look_for)).collect();
    let line = |p: &Pick| {
        let i = sub(sub(base, "pick"), &p.id);
        let after: Vec<String> = all.iter().filter(|o| if o.id == p.id { !p.on } else { o.on }).map(|o| o.id.clone()).collect();
        row(vec![Node { kind: Kind::Tick(p.on), ..Default::default() }.min(20.0, 20.0).id(i), text(p.title.clone(), 14.0, Ink::Text).pad(0.0, 0.0, 0.0, 1.0), text(p.note.clone(), 12.0, Ink::Soft).pad(0.0, 1.0, 0.0, 0.0).most(1).grow()]).gap(10.0).pad(8.0, 6.0, 8.0, 6.0).min(0.0, 34.0).on(i, Act::Tell(tell(after)), Role::Tick, p.title.clone()).with(|s| (s.on, s.help) = (Some(p.on), p.note.clone())).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 5.0, ..Default::default() })
    };
    let mut lines: Vec<Node> = shown.iter().map(|p| line(p)).collect();
    if lines.is_empty() { lines.push(text(l.nothing.clone(), 13.0, Ink::Soft).pad(8.0, 8.0, 8.0, 10.0)); }
    let list = col(lines);
    if !is_long { return list.pad(-8.0, 0.0, -8.0, 0.0); }
    col(vec![field(fi, hint, Some('\u{E721}')), list.pad(0.0, 4.0, 6.0, 4.0).scrolls(sub(base, "picks")).max(0.0, most * line_height(look_text) + 4.0)]).gap(6.0)
}
impl Node { fn pad_more(mut self, by: f32) -> Node { self.pad[0] += by; self } }

/// The installer: what it is, the languages, one button. The same page tells how far it has come and what went wrong.
/// `h`: how high the page is.
/// With as many languages as there is room for, and half of one more, so that it is seen that it goes on.
pub fn setup(s: &Setup, l: &Labels, n: &Names, find: &str, kit: &Kit, w: f32, h: f32) -> Node {
    let page = |lines: f32| setup_with(s, l, n, find, kit.look, h, lines);
    let mut least = page(3.5);
    // Laid out for its own sake, so nothing of where things are is touched.
    let (moves, scrolls) = (Moves::default(), std::cell::RefCell::default());
    Kit { moves: &moves, scrolls: &scrolls, ..*kit }.lay(&mut least, 0.0, 0.0, w, None);
    page(3.5 + ((h - least.at.h) / line_height(kit.look.text)).floor().clamp(0.0, 4.0))
}
fn line_height(f: f32) -> f32 { 34.0 * f.min(1.6) }
fn setup_with(s: &Setup, l: &Labels, n: &Names, find: &str, look: &Look, h: f32, lines: f32) -> Node {
    let f = look.text;
    let is_going = s.progress.is_some();
    let bar = row(vec![space(0.0, 0.0).grow(), caption('\u{E921}', &n.least, "min", false, 46.0), caption('\u{E8BB}', &n.close, "shut", true, 46.0)]).min(0.0, BAR);
    // With large text the words need the room more than the leaf does.
    let leaf = 76.0 / f.min(1.6);
    let mut all = vec![
        col(vec![Node { kind: Kind::Icon, ..Default::default() }.min(leaf, leaf).max(leaf, leaf)]).across(Side::Middle).pad(0.0, 0.0, 0.0, 10.0),
        text(s.title.clone(), 28.0, Ink::Text).half().middle().id(id("title")).say(Role::Heading, s.title.clone()),
        text(s.text.clone(), 14.0, Ink::Soft).middle().pad(12.0, 4.0, 12.0, 0.0).id(id("text")),
    ];
    if !s.languages.is_empty() {
        let list = picks(&s.languages, find, id(FIND), id("languages"), &s.find, l, Did::Languages, lines, f);
        all.push(space(0.0, 18.0));
        all.push(list.faint(is_going).pad_box(12.0).skin(CARD));
    }
    let mut low = Vec::new();
    if let Some(t) = &s.trouble { low.push(row(vec![mark(Mark::Wrong, 18.0), text(t.clone(), 13.0, Ink::Text).grow().id(id("trouble")).say(Role::Status, t.clone())]).gap(10.0).across(Side::Start).pad(12.0, 10.0, 12.0, 11.0).fill(Ink::GraveWash, 7.0).edge(Ink::GraveRim)); }
    let foot = match s.progress {
        Some(v) => col(vec![row(vec![text(s.total.clone(), 13.0, Ink::Soft).words(|w| w.is_counting = true).grow().id(id("total")).say(Role::Status, s.total.clone())]), Node { kind: Kind::Bar(Some(v)), ..Default::default() }.id(id("progress")).say(Role::Bar, s.total.clone()).with(|x| x.part = Some(v))]).gap(8.0).along(Side::Middle).min(0.0, 40.0),
        None => row(vec![text(s.total.clone(), 13.0, Ink::Soft).words(|w| w.is_counting = true).grow().id(id("total")), row(vec![text(s.button.text.clone(), 15.0, Ink::OnLeaf).half()]).along(Side::Middle).pad(28.0, 8.0, 28.0, 10.0).min(150.0, 40.0).on(id("go"), Act::Tell(Did::Button(s.button.id.clone())), Role::Button, s.button.text.clone()).skin(Skin { fill: Ink::Leaf, over: Ink::LeafOver, press: Ink::LeafOver, radius: 7.0, ..Default::default() })]).gap(16.0).min(0.0, 40.0),
    };
    low.push(foot);
    col(vec![bar, col(all).pad(44.0, 0.0, 44.0, 12.0).scrolls(id("page")).grow(), col(low).gap(12.0).pad(44.0, 12.0, 44.0, if f > 1.3 || h < 600.0 { 24.0 } else { 36.0 })])
}
impl Node { fn pad_box(mut self, by: f32) -> Node { let p = self.pad; self.pad = [p[0] + by, p[1] + by, p[2] + by, p[3] + by]; self } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_setting_is_found_by_any_of_its_words() {
        let p = Pane { title: "Voice".into(), ..Default::default() };
        let r = Row { title: "Read answers aloud".into(), note: "In a natural voice".into(), words: "speech sound".into(), control: Control::Choice { options: vec![("a".into(), "Quietly".into())], chosen: "a".into() }, ..Default::default() };
        let have = says(&p, &r);
        for t in ["read", "ALOUD answ", "natural", "speech", "quiet", "voice loud"] { assert!(is_found(&have, &words(t)), "{t}"); }
        for t in ["silent", "read nothing", "oud x"] { assert!(!is_found(&have, &words(t)), "{t}"); }
    }
}
