//! The faces of the leaf, as trees of rows and columns. The line at the top is always there; an answer or a question unfolds below it.
use crate::cover::{Asked, Clock, Cover, Going};
use crate::gfx::{Gfx, R, Words};
use crate::kit::*;
use crate::look::{Ink, Look};
use crate::mark::Mark;
use crate::{Button, Labels, Sign};
use std::rc::Rc;

/// Everything is counted from these: one line is as high as a pill is round.
pub const HIGH: f32 = 38.0;
pub const ROUND: f32 = 19.0;
pub const WIDE: f32 = 440.0;
/// Where the sign stands in the line.
pub const SIGN: f32 = 18.0;
pub const SIGN_AT: f32 = 13.0;

pub const YES: &str = "yes";
pub const NO: &str = "no";
pub const BODY: &str = "body";
pub const REPLY: &str = "reply";

/// How the capsule looks as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shape { pub w: f32, pub h: f32, /** None when a sign is drawn with the rest. */ pub sign: Option<Mark>, pub sign_at: (f32, f32), pub sign_size: f32, pub is_serious: bool, pub is_asking: bool, pub radius: f32 }

pub struct Writing<'a> { pub hint: &'a str, pub is_empty: bool }
pub struct Show<'a> { pub cover: &'a Cover, pub labels: &'a Labels, pub now: Clock, pub writing: Option<Writing<'a>>, pub keep_leaf: bool, /** What is being made in the background. */ pub behind: &'a str, pub picture: Option<Rc<Pic>>, pub copied: bool, /** They said yes, but not as it is asked for. */ pub reminds: bool }

pub fn button(b: &Button, i: Id, act: Act, k: Look3) -> Node {
    let (skin, ink) = match k {
        Look3::Strong => (Skin { fill: Ink::Strong, over: Ink::StrongOver, press: Ink::StrongOver, radius: 7.0, ..Default::default() }, Ink::OnStrong),
        Look3::First => (Skin { fill: Ink::Leaf, over: Ink::LeafOver, press: Ink::LeafOver, radius: 7.0, ..Default::default() }, Ink::OnLeaf),
        Look3::Plain => (Skin { fill: Ink::Wash, over: Ink::Over, press: Ink::Press, edge: Ink::Rim, radius: 7.0, ..Default::default() }, Ink::Text),
        Look3::Care => (Skin { fill: Ink::CareWash, over: Ink::CareRim, press: Ink::CareWash, edge: Ink::CareRim, radius: 7.0, ..Default::default() }, Ink::Care),
        Look3::Grave => (Skin { fill: Ink::GraveWash, over: Ink::GraveRim, press: Ink::GraveWash, edge: Ink::GraveRim, radius: 7.0, ..Default::default() }, Ink::Grave),
    };
    row(vec![text(b.text.clone(), 14.0, ink).middle().words(|w| if !matches!(k, Look3::Plain) { w.weight = crate::gfx::Weight::Half })]).along(Side::Middle).pad(14.0, 5.0, 14.0, 7.0).min(80.0, 32.0).on(i, act, Role::Button, b.text.clone()).skin(skin)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look3 { Strong, First, Plain, Care, Grave }

/// A small round button with one of Windows' signs.
pub fn round(sign: char, i: Id, act: Act, name: &str) -> Node { row(vec![glyph(sign, if sign == '\u{E8BB}' { 9.5 } else { 13.0 }, Ink::Soft)]).along(Side::Middle).min(28.0, 28.0).on(i, act, Role::Button, name).tip(name).skin(Skin { over: Ink::Over, press: Ink::Press, radius: 14.0, ..Default::default() }) }
fn stop(labels: &Labels) -> Node { row(vec![space(9.0, 9.0).fill(Ink::Text, 2.0)]).along(Side::Middle).min(28.0, 28.0).on(id("stop"), Act::Stop, Role::Button, labels.stop.clone()).tip(labels.stop.clone()).skin(Skin { fill: Ink::Wash, over: Ink::Over, press: Ink::Press, edge: Ink::Rim, radius: 14.0, ..Default::default() }) }
/// On the line, buttons are round at the ends as it is.
fn small(b: &Button) -> Node { row(vec![text(b.text.clone(), 13.0, if b.is_first { Ink::OnLeaf } else { Ink::Text }).words(|w| if b.is_first { w.weight = crate::gfx::Weight::Half })]).along(Side::Middle).pad(12.0, 3.0, 12.0, 5.0).min(0.0, 26.0).on(sub(id("line"), &b.id), Act::Tell(crate::Did::Button(b.id.clone())), Role::Button, b.text.clone()).skin(if b.is_first { Skin { fill: Ink::Leaf, over: Ink::LeafOver, press: Ink::LeafOver, radius: 13.0, ..Default::default() } } else { Skin { fill: Ink::Wash, over: Ink::Over, press: Ink::Press, edge: Ink::Rim, radius: 13.0, ..Default::default() } }) }

/// What a hidden sign could disguise is written out, so that what is asked about is exactly what will be done.
pub fn as_written(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() { if c == '\n' || !c.is_control() && !wf_base::text::is_unseen(c) { out.push(c) } else { out += &format!("\\u{{{:X}}}", c as u32) } }
    out
}

/// The last whole words that fit, for what is heard: what was said just now is what they look for.
pub fn tail(g: &Gfx, look: &Look, t: &str, sure: usize, width: f32) -> (String, usize) {
    let t = t.trim_start();
    let wide = |s: &str| g.set(&Words { text: s.into(), size: 14.0 * look.text, most: 1, ..Default::default() }, 1e4, look).map_or(0.0, |s| s.w);
    if wide(t) <= width { return (t.to_string(), sure); }
    let starts: Vec<usize> = t.char_indices().zip(t.chars().skip(1)).filter(|((_, a), b)| a.is_whitespace() && !b.is_whitespace()).map(|((i, a), _)| i + a.len_utf8()).collect();
    // The first beginning from which the rest fits.
    let n = starts.partition_point(|&i| wide(&t[i..]) > width);
    let from = starts.get(n).or(starts.last()).copied().unwrap_or(0);
    (t[from..].to_string(), sure.saturating_sub(t[..from].chars().count()))
}

pub fn build(s: &Show, g: &Gfx, look: &Look) -> Option<(Node, Shape)> {
    let f = look.text;
    if let Some(a) = s.cover.question() { return Some(question(a, s, look)); }
    let labels = s.labels;
    let wide = WIDE * f.min(1.35);
    let answer = s.cover.answer.as_ref();
    let mut sign = if s.behind.is_empty() { Mark::Leaf } else { Mark::Behind };
    let sign_w = SIGN * f.min(1.4);
    // What stands below has its sign under the sign, and its words under the words.
    let beside = |m: Node, t: Node| row(vec![row(vec![m]).along(Side::Middle).min(sign_w, 0.0), t.grow()]).gap(10.0).pad(SIGN_AT, 0.0, 16.0, 0.0);
    let mut below: Vec<Node> = Vec::new();
    let mut right: Vec<Node> = Vec::new();
    let is_working = matches!(s.cover.going, Going::Working { .. });
    // The line: what was just said, else what goes on, else what the answer is about.
    let mut line: Option<Node> = None;
    let mut is_alone = false;
    if let Some(l) = &s.cover.line {
        // An answer stays while it listens on, and that it does is always seen.
        sign = if l.sign == Sign::None && matches!(s.cover.going, Going::Listening { .. }) { Mark::Bars } else { l.sign.into() };
        line = Some(text(l.text.clone(), 14.0, Ink::Text).most(if answer.is_some() { 1 } else { 4 }).id(id("said")));
        if let Some(b) = &l.button { right.push(small(b)); }
        if l.rests && s.writing.is_none() { right.push(round('\u{E765}', id("write"), Act::Write, &labels.write_instead)); }
        if answer.is_none() && !is_working && (l.button.is_some() || l.until.is_infinite()) { right.push(round('\u{E8BB}', id("line-close"), Act::Clear, &labels.close)); }
    } else {
        match &s.cover.going {
            Going::Listening { text: t, sure, hint } => {
                sign = Mark::Bars;
                let heard = !t.trim().is_empty();
                line = Some(if heard {
                    let (t, sure) = tail(g, look, t, *sure, wide - 70.0);
                    let (from, to) = (t.chars().take(sure).map(char::len_utf16).sum::<usize>() as u32, t.encode_utf16().count() as u32);
                    text(t, 14.0, Ink::Text).most(1).runs(vec![crate::gfx::Run { from, to, ink: Some(Ink::Soft), ..Default::default() }]).id(id("heard"))
                } else { text(hint.clone(), 14.0, Ink::Soft).most(1).id(id("heard")) });
                if !heard && s.writing.is_none() { right.push(round('\u{E765}', id("write"), Act::Write, &labels.write_instead)); }
            }
            Going::Working { doing, done, remark, whose_turn } => {
                sign = Mark::Ring;
                line = Some(text(doing.clone(), 14.0, Ink::Text).half().most(if answer.is_some() { 1 } else { 2 }).id(id("doing")));
                if answer.is_none() {
                    let n = done.len();
                    for (i, d) in done.iter().rev().take(3).enumerate() {
                        let m = match d.sign { Sign::None => Mark::Tick, v => v.into() };
                        below.push(beside(mark(m, 12.0 * f.min(1.4)), text(d.text.clone(), 13.0, if i == 0 { Ink::Soft } else { Ink::Faint }).most(1)).id(sub(id("step"), &(n - i).to_string())));
                    }
                    if !remark.is_empty() { below.push(text(wf_base::text::clean(remark, true), 13.0, Ink::Text).most(5).pad(SIGN_AT + sign_w + 10.0, if n > 0 { 4.0 } else { 0.0 }, 16.0, 0.0).id(id("remark"))); }
                    if !whose_turn.is_empty() { below.push(beside(glyph('\u{E7C9}', 11.0, Ink::Faint), text(whose_turn.clone(), 12.0, Ink::Soft).most(2)).pad(SIGN_AT, if remark.is_empty() && n == 0 { 0.0 } else { 5.0 }, 16.0, 0.0).id(id("turn"))); }
                }
            }
            Going::Rest => {}
        }
        if is_working { right.push(stop(labels)); }
    }
    if is_working && s.cover.line.is_some() { right.push(stop(labels)); }
    let is_busy = line.is_some();
    if let Some(a) = answer {
        if line.is_none() { line = Some(text(a.card.title.clone(), 13.0, Ink::Soft).most(1).id(id("title")).say(Role::Heading, a.card.title.clone())); }
        if !is_busy && !a.card.text.is_empty() { right.push(round(if s.copied { '\u{E73E}' } else { '\u{E8C8}' }, id("copy"), Act::Copy(crate::md::plain(&a.blocks)), if s.copied { &labels.copied } else { &labels.copy })); }
        right.push(round('\u{E8BB}', id("close"), Act::Close, &labels.close));
        let mut inside = crate::md::nodes(&a.blocks, sub(id(BODY), &s.cover.answer_id().to_string()), &labels.copy, f);
        if let Some(p) = &s.picture { inside.push(Node { kind: Kind::Picture(p.clone()), ..Default::default() }.max(0.0, 260.0).say(Role::Picture, a.card.title.clone())); }
        below.push(col(inside).gap(9.0).pad(16.0, 2.0, 16.0, 4.0).scrolls(id(BODY)));
        if !a.card.buttons.is_empty() { below.push(row(a.card.buttons.iter().map(|b| button(b, sub(id("card"), &b.id), Act::Tell(crate::Did::Button(b.id.clone())), if b.is_first { Look3::First } else { Look3::Plain })).collect()).flows().gap(8.0).along(Side::End).pad(16.0, 10.0, 12.0, 0.0)); }
    }
    let is_writing_alone = s.writing.is_some() && answer.is_none() && line.is_none();
    if let Some(w) = &s.writing {
        if is_writing_alone { line = Some(field(w, labels, f).across(Side::End).pad(0.0, -5.0, -10.0, -5.0)); }
        else { below.push(well(w, labels, f)); }
    }
    let line = match line { Some(l) => l, None if s.keep_leaf => { is_alone = true; space(0.0, 20.0 * f) } None => return None };

    let is_card = answer.is_some() || s.writing.is_some();
    let has_right = !right.is_empty();
    let head_h = 20.0 * f + 18.0;
    if is_alone {
        let n = row(vec![space(sign_w, 0.0)]).along(Side::Middle).min(head_h, head_h).on(id("leaf"), Act::Leaf, Role::Button, if s.behind.is_empty() { "Windfall" } else { s.behind }).tip(s.behind);
        // With a ring round it the leaf has the whole of the round face.
        let size = if sign == Mark::Behind { (head_h * 0.72).round() } else { sign_w };
        return Some((n, Shape { w: head_h, h: head_h, radius: head_h / 2.0, sign: Some(sign), sign_at: ((head_h - size) / 2.0, (head_h - size) / 2.0), sign_size: size, ..Default::default() }));
    }
    let head = row(vec![space(sign_w, 0.0), if is_card || !below.is_empty() || matches!(s.cover.going, Going::Listening { .. }) && s.cover.line.is_none() { line.grow() } else { line }, row(right).gap(4.0)]).gap(10.0).pad(SIGN_AT, 9.0, if has_right { 5.0 } else if is_writing_alone { 15.0 } else { 17.0 }, 9.0);
    // What is round has its own room above and below, so the words keep their line.
    let mut head = Node { min_h: head_h, ..head };
    if has_right { head.pad[1] = 5.0; head.pad[3] = 5.0; }
    if matches!(s.cover.going, Going::Listening { .. }) && answer.is_none() && s.writing.is_none() && s.cover.line.as_ref().is_none_or(|l| l.rests) { head = head.on(id("leaf"), Act::Leaf, Role::Status, ""); if let Some(say) = &mut head.say { say.name = match &s.cover.going { _ if s.cover.line.is_some() => s.cover.line.as_ref().map(|l| l.text.clone()).unwrap_or_default(), Going::Listening { text, hint, .. } => if text.is_empty() { hint.clone() } else { text.clone() }, _ => String::new() }; } }
    let has_below = !below.is_empty();
    let is_open = answer.is_some() || s.writing.is_some() && !is_writing_alone;
    let mut kids = vec![head];
    if is_open && s.writing.is_some() && !is_writing_alone && let Some(l) = below.last_mut() { *l = col(vec![std::mem::take(l)]).pad(12.0, 6.0, 12.0, 0.0); }
    kids.push(col(below).gap(if answer.is_some() { 0.0 } else { 3.0 }).pad(0.0, 0.0, 0.0, if has_below { if answer.is_some() { 12.0 } else { 13.0 } } else { 0.0 }));
    let n = col(kids);
    let kit = Kit { g, look, scale: 1.0, fields: &NoFields, moves: &Moves::default(), scrolls: &Default::default(), hands: Hands::default() };
    let w = if is_card { wide } else if matches!(s.cover.going, Going::Listening { .. }) && s.cover.line.is_none() {
        // Grows in steps, not with every letter.
        let (w, _) = kit.measure(&mut { let mut c = n.clone(); if let Some(l) = c.kids[0].kids.get_mut(1) { l.grow = 0.0; } c }, wide);
        (w / 48.0).ceil() * 48.0
    } else { kit.measure(&mut n.clone(), wide).0.ceil() };
    let w = w.clamp(head_h, wide);
    Some((n, Shape { w, h: 0.0, radius: if answer.is_some() || is_open { 16.0 } else { 0.0 }, sign: Some(sign), sign_at: (SIGN_AT, (head_h - sign_w) / 2.0), sign_size: sign_w, ..Default::default() }))
}

/// Where it is written, and what sends it.
fn field(w: &Writing, labels: &Labels, f: f32) -> Node {
    let is_on = !w.is_empty;
    // Beside the last line of what is written, however large the letters are.
    row(vec![
        row(vec![Node { kind: Kind::Field, ..Default::default() }.id(id(REPLY)).say(Role::Edit, w.hint).grow()]).pad(0.0, 4.0, 0.0, 4.0).grow(),
        row(vec![row(vec![glyph('\u{E724}', 13.0, if is_on { Ink::OnLeaf } else { Ink::Faint })]).along(Side::Middle).min(28.0, 28.0).on(id("send"), Act::Send, Role::Button, labels.send.clone()).tip(labels.send.clone()).with(|s| s.is_off = !is_on).skin(if is_on { Skin { fill: Ink::Leaf, over: Ink::LeafOver, press: Ink::LeafOver, radius: 14.0, ..Default::default() } } else { Skin { radius: 14.0, ..Default::default() } })]).across(Side::Middle).min(28.0, 20.0 * f + 8.0),
    ]).gap(6.0)
}
fn well(w: &Writing, labels: &Labels, f: f32) -> Node { field(w, labels, f).across(Side::End).pad(12.0, 4.0, 4.0, 4.0).fill(Ink::Well, 18.0).edge(Ink::Rim).id(id("well")) }

fn question(a: &Asked, s: &Show, look: &Look) -> (Node, Shape) {
    let (q, f) = (&a.q, look.text);
    let dead = a.is_dead(s.now);
    let wide = WIDE * f.min(1.35);
    let mut kids = vec![row(vec![
        col(vec![mark(if q.is_serious { Mark::Grave } else { Mark::Care }, 22.0 * f.min(1.4))]).pad(0.0, 1.0 + 11.0 * (f - f.min(1.4)), 0.0, 0.0),
        text(q.title.clone(), 16.0, Ink::Text).half().most(6).grow().id(id("ask")).say(Role::Heading, q.title.clone()),
    ]).gap(12.0).across(Side::Start).pad(16.0, 16.0, 18.0, 0.0)];
    let mut body: Vec<Node> = Vec::new();
    if !q.about.is_empty() {
        let is_one = q.about.len() == 1;
        let lines = q.about.iter().enumerate().map(|(i, t)| { let t = as_written(t); let size = if q.is_exact { 13.5 } else if i == 0 { 16.0 } else { 14.0 }; text(t, size, Ink::Text).words(|w| { w.is_code = q.is_exact; if q.is_exact { w.line = 20.0 } else if i == 0 && !is_one { w.weight = crate::gfx::Weight::Half } }).id(sub(id("about"), &i.to_string())) }).collect();
        body.push(col(lines).gap(3.0).pad(14.0, 9.0, 14.0, 11.0).fill(Ink::Well, 9.0).edge(Ink::Line));
    }
    if let Some(p) = &s.picture { body.push(Node { kind: Kind::Picture(p.clone()), ..Default::default() }.max(0.0, 240.0).say(Role::Picture, q.title.clone())); }
    if !q.note.is_empty() { body.push(text(q.note.clone(), 13.0, if q.is_serious { Ink::Grave } else { Ink::Soft }).id(id("why"))); }
    if !q.hint.is_empty() {
        let ink = match (s.reminds, q.is_serious) { (false, _) => Ink::Soft, (_, true) => Ink::Grave, _ => Ink::Care };
        body.push(row(vec![glyph('\u{E720}', 13.0, ink), text(q.hint.clone(), 13.0, ink).words(|w| if s.reminds { w.weight = crate::gfx::Weight::Half }).grow().id(id("hint"))]).gap(7.0));
    }
    let body = col(body).gap(10.0).pad(16.0, 12.0, 16.0, 14.0);
    // Everything that is asked about can be read, however much it is: the buttons stay where they are.
    kids.push(Node { grow: 0.0, ..body }.scrolls(id("asked")));
    // Whoever cannot speak now answers in writing.
    if let Some(w) = &s.writing { kids.push(col(vec![well(w, s.labels, look.text)]).pad(12.0, 0.0, 12.0, 12.0)); }
    let yes = button(&q.yes, id(YES), if dead { Act::No } else { Act::Yes }, if q.is_serious { Look3::Grave } else { Look3::Care }).grow().say(Role::Button, q.yes.text.clone()).with(|s| s.is_off = dead).faint(dead);
    let no = button(&q.no, id(NO), Act::No_, Look3::Strong).grow();
    let mut all = vec![yes];
    for m in &q.more { all.push(button(m, sub(id("more"), &m.id), if dead { Act::No } else { Act::More(m.id.clone()) }, Look3::Plain).grow().say(Role::Button, m.text.clone()).with(|s| s.is_off = dead).faint(dead)); }
    all.push(no);
    let is_long = all.iter().any(|b| matches!(&b.kids[0].kind, Kind::Text(w) if w.text.chars().count() as f32 * 7.6 * f + 30.0 > (wide - 32.0) / (q.more.len() + 2) as f32));
    let foot = if is_long { all.reverse(); col(all.into_iter().map(|b| Node { grow: 0.0, ..b }).collect()).gap(6.0) } else { row(all).gap(8.0) };
    kids.push(Node { kind: Kind::Line, ..Default::default() });
    kids.push(foot.pad(16.0, 14.0, 16.0, 16.0).fill(Ink::Foot, 0.0));
    (col(kids), Shape { w: wide, h: 0.0, is_serious: q.is_serious, is_asking: true, radius: 16.0, ..Default::default() })
}

/// Lays it out, and makes what scrolls as small as the screen asks for.
pub fn fit(n: &mut Node, shape: &mut Shape, room: f32, kit: &Kit) {
    let (_, h) = kit.lay(n, 0.0, 0.0, shape.w, None);
    if h > room { let over = h - room; let long = n.kids.iter_mut().flat_map(|k| if k.scrolls { vec![k] } else { k.kids.iter_mut().filter(|x| x.scrolls).collect() }).next(); if let Some(s) = long { s.max_h = (s.size.1 - over).max(60.0); } }
    // A wide answer is 400 high at most: longer than that is read by scrolling, not by going down the whole screen.
    let (_, h) = kit.lay(n, 0.0, 0.0, shape.w, None);
    shape.h = if h > 0.0 { h } else { HIGH };
    // One line is round at the ends. What is higher keeps the corners of a card.
    if shape.radius <= 0.0 { shape.radius = if shape.h < (20.0 * kit.look.text + 18.0) * 1.3 { shape.h / 2.0 } else { 19.0 }; }
    if kit.look.is_rtl { shape.sign_at.0 = shape.w - shape.sign_at.0 - shape.sign_size; }
    kit.put(n, R::new(0.0, 0.0, shape.w, shape.h));
}
