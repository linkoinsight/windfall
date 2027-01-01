//! From everything a program tells to what a person would say is in the window: in reading order, without empty boxes, each thing once.
use crate::bounded::Scrolls;
use crate::{Control, Kind, Page, Scroller, Tri};
use std::collections::HashMap;
use wf_base::text::{cut, plain_name};

/// One as it came.
pub(crate) struct Raw { pub control: Control, pub parent: Option<usize>, pub mark: Option<u64>, /** It has more in it than was taken. */ pub cut: bool, /** Bars, lines and grips: they and all in them are left out. */ pub is_trim: bool, pub scrolls: Scrolls, /** The page itself, and not one behind it or in it. */ pub is_the_page: bool }

/// What a number is worth giving to: something can be done with it.
pub(crate) fn is_used(k: Kind) -> bool { !matches!(k, Kind::Text | Kind::Picture | Kind::Group | Kind::Bar | Kind::Menu | Kind::Tip | Kind::Progress | Kind::ScrollBar | Kind::Window) }
pub(crate) fn is_box(k: Kind) -> bool { matches!(k, Kind::Group | Kind::Pane | Kind::Bar | Kind::Menu | Kind::Window | Kind::Document | Kind::Other | Kind::Tip) }
pub(crate) fn is_list(k: Kind) -> bool { matches!(k, Kind::List | Kind::Tree | Kind::Table) }
pub(crate) fn is_item(k: Kind) -> bool { matches!(k, Kind::ListItem | Kind::TreeItem | Kind::Row | Kind::Cell | Kind::MenuItem | Kind::Tab) }
pub(crate) fn is_field(k: Kind) -> bool { matches!(k, Kind::Field | Kind::Combo | Kind::Slider | Kind::Spinner | Kind::Date | Kind::Document) }
/// Letters of a font of signs, points and lines say nothing in words.
pub(crate) fn says_something(s: &str) -> bool { s.chars().any(|c| !c.is_whitespace() && !matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}' | '\u{2500}'..='\u{25ff}' | '\u{2022}' | '\u{b7}' | '|' | '-' | '\u{2013}' | '\u{2014}' | '_' | '.' | ',' | ';')) }
/// "Company.Program.Thing": what a programmer called it, and nobody else.
pub(crate) fn is_type_name(s: &str) -> bool { s.contains('.') && !s.contains(' ') && s.split('.').all(|p| p.chars().next().is_some_and(|c| c.is_uppercase() && c.is_alphabetic()) && p.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '+' | '`'))) && s.split('.').count() >= 2 }

/// Called what stands on it, when it does not say itself what it is called: how many texts of it, and how long they may be together.
pub(crate) const WORDS_ON_IT: (usize, usize) = (4, 200);
pub(crate) fn is_called_by_its_words(k: Kind, name: &str) -> bool { matches!(k, Kind::ListItem | Kind::TreeItem | Kind::Cell | Kind::Tab | Kind::Button | Kind::MenuItem) && (!says_something(name) || is_type_name(name)) }

/// What is told of, and whether something that is in sight may be missing.
#[derive(Default)]
pub(crate) struct Arranged { pub controls: Vec<Control>, pub marks: Vec<Option<u64>>, pub is_cut: bool, pub scrollers: Vec<Scroller>, /** Which of the controls each of those is, when it is told of. */ pub owners: Vec<Option<usize>>, pub page: Option<Page> }

/// `title` is what the window is called: boxes that only say it again are left out.
pub(crate) fn arrange(mut raws: Vec<Raw>, title: &str) -> Arranged {
    let many = raws.len();
    for (i, r) in raws.iter_mut().enumerate() { r.parent = r.parent.filter(|p| *p < i); }
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); many];
    let mut tops = Vec::new();
    for (i, r) in raws.iter().enumerate() { match r.parent { Some(p) => kids[p].push(i), None => tops.push(i) } }
    let whole: Vec<(crate::WinId, crate::Rect)> = tops.iter().map(|t| (raws[*t].control.window, raws[*t].control.rect)).collect();
    let mut raws: Vec<Option<Raw>> = raws.into_iter().map(Some).collect();
    let is_cut = (0..many).any(|i| raws[i].as_ref().is_some_and(|r| r.cut && !r.is_trim) && kids[i].last().and_then(|k| raws[*k].as_ref()).is_none_or(|k| !k.control.state.is_out_of_sight));
    let texts_in = |raws: &[Option<Raw>], of: usize| -> Vec<String> {
        let (mut todo, mut found) = (vec![of], Vec::new());
        while let Some(i) = todo.pop() {
            if found.len() >= WORDS_ON_IT.0 { break; }
            for k in kids[i].iter().rev() { todo.push(*k); }
            if i != of && let Some(r) = &raws[i] && r.control.kind == Kind::Text && says_something(&r.control.name) && !found.contains(&r.control.name) { found.push(r.control.name.clone()); }
        }
        found
    };

    // First what each is, seen from what it lies in.
    for i in 0..many {
        let around = raws[i].as_ref().and_then(|r| r.parent).and_then(|p| raws[p].as_ref()).map(|p| p.control.kind);
        // Not every program calls a row in a table a row.
        if around == Some(Kind::Table) && raws[i].as_ref().is_some_and(|r| matches!(r.control.kind, Kind::Other | Kind::Group | Kind::Pane)) && kids[i].iter().filter(|k| raws[**k].as_ref().is_some_and(|r| matches!(r.control.kind, Kind::Row | Kind::Cell | Kind::Field | Kind::Text))).count() > 1 && let Some(r) = &mut raws[i] { r.control.kind = Kind::Row; }
        let has_items = kids[i].iter().filter(|k| raws[**k].as_ref().is_some_and(|r| r.control.kind == Kind::Row)).count();
        // The columns of a list that shows details are told of as fields.
        if around == Some(Kind::ListItem) && raws[i].as_ref().is_some_and(|r| r.control.kind == Kind::Field) && raws[i].as_ref().and_then(|r| r.parent).is_some_and(|p| kids[p].iter().filter(|k| raws[**k].as_ref().is_some_and(|r| matches!(r.control.kind, Kind::Field | Kind::Cell))).count() > 1) && let Some(r) = &mut raws[i] { r.control.kind = Kind::Cell; }
        let mut held = None;
        if let Some(r) = &raws[i] && matches!(r.control.kind, Kind::Combo | Kind::Spinner) && r.control.value.as_deref().unwrap_or("").is_empty() { held = kids[i].iter().filter_map(|k| raws[*k].as_ref()).find(|k| k.control.kind == Kind::Field).and_then(|k| k.control.value.clone()).filter(|v| !v.is_empty()).or_else(|| texts_in(&raws, i).into_iter().find(|t| *t != r.control.name)); }
        let nameless = raws[i].as_ref().is_some_and(|r| is_called_by_its_words(r.control.kind, &r.control.name));
        let inner = if nameless { texts_in(&raws, i) } else { Vec::new() };
        let Some(r) = &mut raws[i] else { continue };
        if r.control.kind == Kind::Row && (around == Some(Kind::Row) || has_items == 0 && kids[i].is_empty() && around.is_none_or(|a| a != Kind::List && r.control.value.is_some())) { r.control.kind = Kind::Cell; }
        if held.is_some() { r.control.value = held; }
        // A list that shows things and not words calls them by their type. What stands on them is what they are called.
        if !inner.is_empty() { r.control.name = cut(&inner.join(", "), WORDS_ON_IT.1); }
    }

    let mut out: Vec<(Control, Option<u64>, bool)> = Vec::with_capacity(many);
    let (mut scrollers, mut page): (Vec<(Scroller, Option<usize>)>, Option<Page>) = (Vec::new(), None);
    enum Step { See(usize, Option<u32>, u16), EndOfScroller(usize), EndOfPage }
    // Backwards on the pile, so that the first comes off first. With each goes what it lies in, of those that were kept, and how deep.
    let mut pile: Vec<Step> = tops.iter().rev().map(|t| Step::See(*t, None, 0)).collect();
    while let Some(step) = pile.pop() {
        let (i, inside, depth) = match step {
            Step::See(i, inside, depth) => (i, inside, depth),
            Step::EndOfScroller(s) => { if let Some(s) = scrollers.get_mut(s) { s.0.to = out.len(); } continue; }
            Step::EndOfPage => { if let Some(p) = &mut page { p.to = out.len(); } continue; }
        };
        let Some(r) = raws[i].take() else { continue };
        if r.is_trim { continue; }
        let mut c = r.control;
        if r.is_the_page { page = Some(Page { address: c.value.clone(), title: c.name.clone(), from: out.len(), to: out.len(), is_there: has_something(&kids, i) || c.value.as_deref() == Some(BLANK) }); pile.push(Step::EndOfPage); }
        // One that is as good as closed is no use to anybody.
        let scrolls = (r.scrolls.down || r.scrolls.across) && !c.state.is_out_of_sight && c.rect.w >= 30 && c.rect.h >= 30;
        if scrolls { c.can.scroll = true; pile.push(Step::EndOfScroller(scrollers.len())); scrollers.push((Scroller { control: c.clone(), from: out.len(), to: out.len(), down: r.scrolls.down, across: r.scrolls.across }, None)); }
        let has_kids = !kids[i].is_empty();
        let near = inside.and_then(|p| out.get(p as usize)).map(|p| (p.0.kind, p.0.name.as_str()));
        let is_top = r.parent.is_none();
        let hidden = c.state.is_out_of_sight;
        let named = says_something(&c.name);
        // A figure that happens to stand in the title as well may be the very thing that is looked for.
        let again = named && (title.contains(c.name.as_str()) && c.name.chars().filter(|c| c.is_alphabetic()).count() >= 4 || std::iter::successors(inside, |p| out.get(*p as usize).and_then(|p| p.0.parent)).take(6).filter_map(|p| out.get(p as usize)).any(|p| p.0.name == c.name || !is_box(p.0.kind) && !is_list(p.0.kind) && p.0.name.contains(c.name.as_str())));
        let holds = c.value.as_deref().is_some_and(|v| !v.is_empty());
        let nowhere = !hidden && (c.rect.w <= 1 || c.rect.h <= 1);
        let mut close = false;
        let keep = match c.kind {
            _ if is_top && (has_kids || c.window == 0) => false,
            Kind::Text => named && !hidden && !nowhere && !again,
            Kind::Picture => named && !hidden && !nowhere && !again && near.is_none_or(|n| is_box(n.0) || is_list(n.0)),
            Kind::Progress => !hidden && !nowhere,
            Kind::ScrollBar => { close = true; false }
            Kind::Combo | Kind::Spinner => { if !kids[i].iter().any(|k| raws[*k].as_ref().is_some_and(|r| is_list(r.control.kind))) { close = true; } (named || !hidden) && !nowhere }
            // Buttons that belong to the thing itself: the arrow of a drop-down list.
            Kind::Button if matches!(near, Some((Kind::Combo | Kind::Spinner | Kind::Slider | Kind::Button, _))) => { close = true; false }
            // The same thing once more, as the part of it that is pressed.
            _ if named && is_used(c.kind) && near.is_some_and(|n| n.1 == c.name && is_used(n.0) && !is_list(n.0) && !matches!(n.0, Kind::ListItem | Kind::TreeItem | Kind::Row | Kind::Other | Kind::Pane)) => false,
            Kind::Field if matches!(near, Some((Kind::Combo | Kind::Spinner, _))) => { close = true; false }
            Kind::Document => !hidden && !nowhere && (c.can.set_value || c.state.is_secret || !has_kids && (holds || c.can.keyboard) && !is_page(&c)),
            Kind::Pane | Kind::Other => !nowhere && !hidden && (holds && !has_kids || c.kind == Kind::Other && (named && !again || c.can.keyboard && holds) || !has_kids && named && !again && c.rect.w >= 16 && c.rect.h >= 10),
            Kind::Group | Kind::Bar | Kind::Menu | Kind::Window | Kind::Tip => !hidden && named && !again && (has_kids || c.kind == Kind::Tip || !nowhere),
            k if is_list(k) => !hidden && (has_kids || !nowhere),
            // The first column says what the row is called.
            Kind::Cell => (named || c.value.is_some()) && !nowhere && !(holds && near.is_some_and(|n| n.0 == Kind::ListItem && Some(n.1) == c.value.as_deref())),
            _ => (named || !hidden) && !nowhere,
        };
        let mut to = (inside, depth);
        if keep {
            if hidden && !named { continue; }
            c.parent = inside; c.depth = depth;
            to = (Some(out.len() as u32), depth.saturating_add(1));
            if scrolls && let Some(s) = scrollers.last_mut() { (s.0.from, s.1) = (out.len() + 1, Some(out.len())); }
            // Only what is needed to know that there are more.
            if !r.cut && is_list(c.kind) { c.count = c.count.filter(|n| *n as usize > kids[i].len()); }
            out.push((c, r.mark, has_kids));
        }
        if !close { for k in kids[i].iter().rev() { pile.push(Step::See(*k, to.0, to.1)); } }
    }
    label(&mut out);
    let mut gone = needless(&out, &whole);
    // What lies over a window is sometimes told of by that window too.
    let last = out.last().map_or(0, |o| o.0.window);
    let on_top: Vec<(Kind, String, crate::Rect)> = out.iter().filter(|o| o.0.window != last).map(|o| (o.0.kind, o.0.name.clone(), o.0.rect)).collect();
    if !on_top.is_empty() { for (i, o) in out.iter().enumerate() { if o.0.window == last && !o.0.name.is_empty() && on_top.iter().any(|t| t.0 == o.0.kind && t.1 == o.0.name && (t.2.x - o.0.rect.x).abs() < 4 && (t.2.y - o.0.rect.y).abs() < 4) { gone[i] = true; } } }
    // The others close up.
    let mut place = vec![0u32; out.len()];
    let mut n = 0;
    for (i, p) in place.iter_mut().enumerate() { *p = n; if !gone[i] { n += 1; } }
    let parents: Vec<Option<u32>> = out.iter().map(|o| { let mut p = o.0.parent; while let Some(at) = p { if !gone.get(at as usize).copied().unwrap_or(false) { break; } p = out.get(at as usize).and_then(|o| o.0.parent); } p }).collect();
    let mut a = Arranged { controls: Vec::with_capacity(n as usize), marks: Vec::with_capacity(n as usize), is_cut, scrollers: Vec::with_capacity(scrollers.len()), owners: Vec::with_capacity(scrollers.len()), page };
    let moved = |i: usize| place.get(i).copied().unwrap_or(n) as usize;
    for (mut s, own) in scrollers {
        (s.from, s.to) = (moved(s.from), moved(s.to));
        // Many a list says that it can be scrolled, and so does the box in it that does it. The outer one has a name.
        if a.scrollers.last().is_some_and(|l| l.from == s.from && l.to == s.to && l.control.rect.has(s.control.rect.middle().0, s.control.rect.middle().1) && s.control.rect.w * 10 >= l.control.rect.w * 8 && s.control.rect.h * 10 >= l.control.rect.h * 8) { continue; }
        a.scrollers.push(s);
        a.owners.push(own.filter(|o| gone.get(*o) == Some(&false)).map(moved));
    }
    if let Some(p) = &mut a.page { (p.from, p.to) = (moved(p.from), moved(p.to)); }
    for (i, (mut c, mark, _)) in out.into_iter().enumerate() {
        if gone[i] { continue; }
        c.parent = parents[i].and_then(|p| place.get(p as usize).copied());
        c.depth = c.parent.and_then(|p| a.controls.get(p as usize)).map_or(0, |p| p.depth.saturating_add(1));
        a.controls.push(c); a.marks.push(mark);
    }
    a
}
fn has_something(kids: &[Vec<usize>], i: usize) -> bool { kids.get(i).is_some_and(|k| !k.is_empty()) }
pub(crate) const BLANK: &str = "about:blank";
/// What a browser calls a page holds an address.
pub(crate) fn is_page(c: &Control) -> bool { c.kind == Kind::Document && c.value.as_deref().is_some_and(|v| v.contains("://") || v.starts_with("about:") || v.starts_with("data:")) }

/// Boxes with nothing in them, what says only what the thing in it says, and texts that only say what the field beside them is called.
/// `whole` is where each window lies.
fn needless(out: &[(Control, Option<u64>, bool)], whole: &[(crate::WinId, crate::Rect)]) -> Vec<bool> {
    let mut gone = vec![false; out.len()];
    // How many lie right in each, and one of them.
    let mut in_it: Vec<(u32, usize)> = vec![(0, 0); out.len()];
    for i in (0..out.len()).rev() {
        let (c, _, had) = &out[i];
        let (many, one) = in_it[i];
        let only = (many == 1).then(|| &out[one].0);
        let is_same = only.is_some_and(|o| plain_name(&o.name) == plain_name(&c.name));
        gone[i] = match c.kind {
            Kind::Group | Kind::Bar | Kind::Menu | Kind::Window | Kind::Other => many == 0 && *had && c.value.is_none() && !c.can.keyboard || is_same,
            // Rows whose only sense is the link or the button in them, and then the list of such rows.
            Kind::ListItem | Kind::TreeItem | Kind::Cell => c.state.chosen != Some(true) && is_same && only.is_some_and(|o| matches!(o.kind, Kind::Link | Kind::Button | Kind::Tick | Kind::Radio | Kind::Switch)),
            Kind::List => c.name.is_empty() && c.count.is_none() && many > 0 && !(i + 1..out.len()).take_while(|j| out[*j].0.depth > c.depth).any(|j| !gone[j] && matches!(out[j].0.kind, Kind::ListItem | Kind::Row | Kind::TreeItem) && !gone[j]),
            _ => false,
        };
        if let Some(p) = c.parent.and_then(|p| in_it.get_mut(p as usize)) { if !gone[i] { *p = (p.0 + 1, i); } else if many > 0 { *p = (p.0 + many, one); } }
    }
    for i in 0..out.len() {
        let c = &out[i].0;
        if !matches!(c.kind, Kind::Field | Kind::Combo | Kind::Slider | Kind::Spinner | Kind::Date | Kind::Tick | Kind::Radio | Kind::Switch | Kind::Button | Kind::List | Kind::Document | Kind::Table | Kind::Tree | Kind::Link) || c.name.is_empty() { continue; }
        let same = plain_name(&c.name);
        for (j, o) in out.iter().enumerate().skip(i.saturating_sub(3)).take(5) { if j != i && o.0.kind == Kind::Text && !gone[j] && (o.0.name == c.name || plain_name(&o.0.name) == same) { gone[j] = true; break; } }
    }
    // The three buttons at the top that every window has, where a program draws them itself.
    for i in 2..out.len() {
        let (a, b, c) = (&out[i - 2].0, &out[i - 1].0, &out[i].0);
        if [a, b, c].iter().all(|x| x.kind == Kind::Button && x.parent == c.parent && x.window == c.window && (x.rect.y - c.rect.y).abs() < 6) && a.rect.right() <= b.rect.x + 4 && b.rect.right() <= c.rect.x + 4 && c.rect.x - a.rect.x < 240 {
            // Right in the corner of the window. A row of three further down is something else.
            if whole.iter().any(|w| w.0 == c.window && (c.rect.y - w.1.y).abs() <= 16 && (c.rect.right() - w.1.right()).abs() <= 16) { gone[i] = true; gone[i - 1] = true; gone[i - 2] = true; break; }
        }
    }
    gone
}
/// Letters of the ways of writing that go from right to left: Hebrew, Arabic and those beside them, and the forms of them that are kept apart.
fn is_from_the_right(text: &str) -> bool { text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')) }
/// A field without a name is called what stands beside it or right over it.
fn label(cs: &mut [(Control, Option<u64>, bool)]) {
    for i in 0..cs.len() {
        let Some((c, ..)) = cs.get(i) else { continue };
        if !c.name.is_empty() || !(is_field(c.kind) || matches!(c.kind, Kind::Tick | Kind::Radio | Kind::Switch)) || c.state.is_out_of_sight { continue; }
        let (r, after) = (c.rect, matches!(c.kind, Kind::Tick | Kind::Radio));
        let is_mirrored = crate::win::is_mirrored(crate::win::hwnd(c.window));
        let best = cs.iter().map(|t| &t.0).skip(i.saturating_sub(12)).take(24).filter(|t| t.kind == Kind::Text && t.window == c.window && t.name.chars().count() <= 80).filter_map(|t| {
            let level = (t.rect.y + t.rect.h / 2 - r.y - r.h / 2).abs() <= (r.h.min(60) / 2).max(8);
            // Where it is read from the right all of it is the other way round. A program that was not turned with its words has them where others do.
            let (left, right, turned) = (r.x - t.rect.right(), t.rect.x - r.right(), is_mirrored || is_from_the_right(&t.name));
            let (before, behind, edge) = if turned { (right, left, t.rect.right() - r.right()) } else { (left, right, t.rect.x - r.x) };
            if level && before >= -4 { (before < 260).then_some((before, t)) }
            else if level && after && behind >= -4 { (behind < 60).then_some((behind, t)) }
            else if level && turned && !is_mirrored && behind >= -4 { (behind < 260).then_some((behind + 300, t)) }
            else if !after && t.rect.bottom() <= r.y + 4 && edge.abs() < 30 { let far = r.y - t.rect.bottom(); (far < 30).then_some((far + 20, t)) }
            else { None }
        }).min_by_key(|b| b.0).map(|b| b.1.name.trim_end_matches([':', '*', ' ']).to_string());
        if let (Some(b), Some((c, ..))) = (best, cs.get_mut(i)) { c.name = b; }
    }
}

// ---- numbers

/// A number belongs to one control for as long as Windfall runs, and is never used for another. The first one is a random one, so that what a
/// model remembers from before a restart is unknown and not wrong.
pub(crate) struct Numbers { next: u32, known: HashMap<(isize, u64), (u32, u32)>, round: u32 }
impl Numbers {
    pub fn new() -> Numbers {
        use std::hash::{BuildHasher, Hasher};
        Numbers { next: (std::hash::RandomState::new().build_hasher().finish() % 8) as u32 * 100 + 101, known: HashMap::new(), round: 0 }
    }
    /// For all of one reading at once, so that two that cannot be told apart get one each.
    pub fn give(&mut self, controls: &mut [Control], marks: &[Option<u64>]) {
        self.round = self.round.wrapping_add(1);
        for (i, c) in controls.iter_mut().enumerate() {
            // Words out of a picture have nothing but themselves to be known by.
            if &*c.made_by == crate::words::PICTURE { let mark = mix(3, c.name.as_bytes()); c.n = self.of(c, Some(mark), true); }
            else if is_used(c.kind) { c.n = self.of(c, marks.get(i).copied().flatten(), true); }
        }
        if self.known.len() > 6000 {
            let mut rounds: Vec<u32> = self.known.values().map(|v| v.1).collect();
            rounds.sort_unstable();
            let oldest = rounds.get(rounds.len() / 4).copied().unwrap_or(0);
            let now = self.round;
            self.known.retain(|_, v| v.1 > oldest || v.1 == now);
        }
    }
    /// For one alone.
    pub fn one(&mut self, c: &Control, mark: Option<u64>) -> u32 { if is_used(c.kind) { self.of(c, mark, false) } else { 0 } }
    fn of(&mut self, c: &Control, mark: Option<u64>, in_a_row: bool) -> u32 {
        let Some(mark) = mark else { return self.new_one() };
        let mut key = mix(mark, c.kind.name().as_bytes());
        // Lists use the same control for another row when they are scrolled. Fields may show their text as their name.
        if is_item(c.kind) { key = mix(key, c.name.as_bytes()); }
        for twin in 0..200u8 {
            let k = (c.window, if twin == 0 { key } else { mix(key, &[twin]) });
            match self.known.get_mut(&k) {
                Some(v) if in_a_row && v.1 == self.round => continue,
                Some(v) => { v.1 = self.round; return v.0; }
                None => { let n = self.new_one(); self.known.insert(k, (n, self.round)); return n; }
            }
        }
        self.new_one()
    }
    fn new_one(&mut self) -> u32 { let n = self.next; self.next = self.next.checked_add(1).unwrap_or(101); n }
}
pub(crate) fn mix(h: u64, b: &[u8]) -> u64 { b.iter().fold(h ^ 0x9e37_79b9_7f4a_7c15, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3)) }

/// As a word: for a list of what is on.
pub(crate) fn tick(t: Tri) -> &'static str { match t { Tri::No => "unticked", Tri::Yes => "ticked", Tri::Partly => "partly ticked" } }

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Can, Rect, State};
    pub(crate) fn control(kind: Kind, name: &str, rect: (i32, i32, i32, i32)) -> Control {
        Control { n: 0, kind, name: name.into(), value: None, hint: None, state: State::default(), can: Can::default(), rect: Rect::new(rect.0, rect.1, rect.2, rect.3), window: 9, depth: 0, parent: None, made_by: "Test".into(), class: "".into(), auto_id: "".into(), count: None, range: None, element: None }
    }
    pub(crate) fn raw(parent: i32, kind: Kind, name: &str, rect: (i32, i32, i32, i32)) -> Raw { Raw { control: control(kind, name, rect), parent: usize::try_from(parent).ok(), mark: None, cut: false, is_trim: false, scrolls: Scrolls::default(), is_the_page: false } }
    fn seen(a: &Arranged) -> Vec<String> { a.controls.iter().map(|c| format!("{}{} {:?}{}", " ".repeat(c.depth as usize), c.kind.name(), c.name, c.value.as_ref().map_or(String::new(), |v| format!("={v}")))).collect() }

    #[test]
    fn boxes_go_and_names_are_said_once() {
        let mut field = raw(2, Kind::Field, "", (100, 40, 200, 20));
        field.control.value = Some("Anna".into());
        let a = arrange(vec![
            raw(-1, Kind::Window, "Form", (0, 0, 500, 500)),
            raw(0, Kind::Pane, "", (0, 0, 500, 500)),
            raw(1, Kind::Group, "", (0, 0, 500, 500)),
            raw(2, Kind::Text, "Name:", (10, 42, 60, 16)), field,
            raw(0, Kind::Group, "Choices", (0, 100, 500, 100)), raw(5, Kind::Tick, "Wrap", (0, 100, 50, 20)), raw(5, Kind::Text, "Wrap", (20, 100, 50, 20)),
            raw(0, Kind::Group, "Empty", (0, 200, 500, 100)), raw(8, Kind::Text, "\u{e700}", (0, 200, 10, 10)),
            raw(0, Kind::Button, "Save", (0, 300, 50, 20)), raw(10, Kind::Text, "Save", (0, 300, 50, 20)), raw(0, Kind::Button, "Nowhere", (0, 0, 0, 0)),
        ], "Form - Program");
        assert_eq!(seen(&a), ["Field \"Name\"=Anna", "Group \"Choices\"", " Checkbox \"Wrap\"", "Button \"Save\""]);
        assert!(!a.is_cut);
    }
    #[test]
    fn the_three_signs_of_every_window_go_and_no_others() {
        let three = |y: i32, names: [&str; 3]| arrange(vec![raw(-1, Kind::Window, "w", (100, 50, 800, 600)), raw(0, Kind::Button, "File", (110, y, 40, 30)), raw(0, Kind::Button, names[0], (750, y, 46, 30)), raw(0, Kind::Button, names[1], (796, y, 46, 30)), raw(0, Kind::Button, names[2], (842, y, 46, 30))], "w");
        assert_eq!(seen(&three(52, ["Minimize", "Maximize", "Close"])), ["Button \"File\""]);
        assert_eq!(three(90, ["News", "Sign in", "Settings"]).controls.len(), 4);
        let a = arrange(vec![raw(-1, Kind::Window, "Level 12 - Game", (0, 0, 500, 500)), raw(0, Kind::Text, "12", (0, 50, 20, 20)), raw(0, Kind::Text, "Level", (0, 90, 60, 20))], "Level 12 - Game");
        assert_eq!(seen(&a), ["Text \"12\""]);
    }
    #[test]
    fn things_are_called_what_stands_on_them() {
        let mut list = raw(0, Kind::List, "", (0, 0, 100, 100));
        list.cut = true; list.control.count = Some(500);
        let mut hidden = raw(1, Kind::ListItem, "Zebra", (0, 0, 0, 0));
        hidden.control.state.is_out_of_sight = true;
        let a = arrange(vec![raw(-1, Kind::Window, "w", (0, 0, 500, 500)), list, raw(1, Kind::ListItem, "Shop.Models.Order", (0, 0, 100, 20)), raw(2, Kind::Text, "Order 5", (0, 0, 50, 20)), raw(2, Kind::Text, "Open", (50, 0, 50, 20)), hidden,
            raw(0, Kind::Combo, "Size", (0, 100, 100, 20)), raw(6, Kind::Field, "", (0, 100, 80, 20)), raw(6, Kind::Button, "Open", (80, 100, 20, 20))], "w");
        assert_eq!(seen(&a), ["List \"\"", " Item \"Order 5, Open\"", " Item \"Zebra\"", "Dropdown \"Size\""]);
        assert_eq!(a.controls[0].count, Some(500));
        assert!(!a.is_cut, "what is out of sight does not count as missing");
    }
    #[test]
    fn what_scrolls_and_the_page_say_what_lies_in_them() {
        let scrolled = |mut r: Raw, down, across| { r.scrolls = Scrolls { down, across }; r };
        let mut page = raw(0, Kind::Document, "Shop", (0, 80, 800, 520));
        page.is_the_page = true; page.control.value = Some("https://shop.example/a".into());
        let a = arrange(vec![raw(-1, Kind::Window, "Shop - Browser", (0, 0, 800, 600)),
            raw(0, Kind::Button, "Reload", (0, 0, 50, 30)), scrolled(page, true, false),
            raw(2, Kind::Button, "Buy", (10, 90, 50, 30)),
            // The list says so, and the box in it that does it as well.
            scrolled(raw(2, Kind::List, "Goods", (10, 130, 300, 200)), true, false), scrolled(raw(4, Kind::Pane, "", (12, 132, 280, 196)), true, false), raw(5, Kind::ListItem, "Pears", (12, 132, 280, 20)), raw(5, Kind::ListItem, "Nuts", (12, 152, 280, 20)),
            scrolled(raw(2, Kind::Pane, "", (400, 130, 300, 200)), true, true), raw(8, Kind::Link, "Help", (400, 130, 50, 20)),
            // As good as closed.
            scrolled(raw(2, Kind::Pane, "", (400, 400, 300, 3)), true, false),
            raw(0, Kind::Button, "Down here", (0, 610, 50, 30))], "Shop - Browser");
        assert_eq!(seen(&a), ["Button \"Reload\"", "Button \"Buy\"", "List \"Goods\"", " Item \"Pears\"", " Item \"Nuts\"", "Link \"Help\"", "Button \"Down here\""]);
        let shop = a;
        let a = &shop;
        let names = |from: usize, to: usize| shop.controls[from..to].iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        assert_eq!(a.scrollers.iter().map(|s| (s.control.kind, names(s.from, s.to), s.down, s.across)).collect::<Vec<_>>(), [(Kind::Document, vec!["Buy", "Goods", "Pears", "Nuts", "Help"], true, false), (Kind::List, vec!["Pears", "Nuts"], true, false), (Kind::Pane, vec!["Help"], true, true)]);
        assert_eq!(a.owners, [None, Some(2), None]);
        // Two of the same kind in the same place, one of them empty and not told of; and one that is, right before one that is not.
        let place = (0, 0, 300, 300);
        let a = arrange(vec![raw(-1, Kind::Window, "w", (0, 0, 800, 600)), scrolled(raw(0, Kind::Pane, "", place), true, false), scrolled(raw(0, Kind::Pane, "Orders", place), true, false), scrolled(raw(0, Kind::Pane, "", place), true, false), raw(3, Kind::Button, "Go", (0, 0, 40, 20))], "w");
        assert_eq!(a.scrollers.iter().zip(&a.owners).map(|(s, o)| (s.from, s.to, *o)).collect::<Vec<_>>(), [(0, 0, None), (1, 1, Some(0)), (1, 2, None)]);
        let p = shop.page.as_ref().unwrap();
        let blank = |value: &str| { let mut page = raw(0, Kind::Document, "", (0, 80, 800, 520)); page.is_the_page = true; page.control.value = Some(value.into()); arrange(vec![raw(-1, Kind::Window, "w", (0, 0, 800, 600)), page], "w").page.unwrap().is_there };
        assert!(blank("about:blank") && !blank("https://shop.example/a"), "there is nothing more to come of an empty one");
        assert!(p.is_there && p.title == "Shop" && names(p.from, p.to) == ["Buy", "Goods", "Pears", "Nuts", "Help"], "{p:?}");
    }
    #[test]
    fn where_it_is_read_from_the_right_the_label_stands_to_the_right() {
        let form = |words: [&str; 4], at: fn(i32, i32) -> i32| arrange(vec![raw(-1, Kind::Window, "w", (0, 0, 600, 500)),
            raw(0, Kind::Text, words[0], (at(20, 80), 42, 80, 16)), raw(0, Kind::Field, "", (at(110, 150), 40, 150, 20)), raw(0, Kind::Text, words[1], (at(300, 80), 42, 80, 16)), raw(0, Kind::Field, "", (at(390, 150), 40, 150, 20)),
            raw(0, Kind::Tick, "", (at(20, 14), 80, 14, 14)), raw(0, Kind::Text, words[2], (at(38, 80), 80, 80, 16)),
            raw(0, Kind::Text, words[3], (at(20, 80), 120, 80, 16)), raw(0, Kind::Field, "", (at(20, 300), 140, 300, 20))], "w").controls.into_iter().filter(|c| is_used(c.kind)).map(|c| c.name).collect::<Vec<_>>();
        let usual: fn(i32, i32) -> i32 = |x, _| x;
        let turned: fn(i32, i32) -> i32 = |x, w| 600 - x - w;
        for words in [["Name:", "Town:", "Send it", "Remarks"], ["\u{5e9}\u{5dd}:", "\u{5e2}\u{5d9}\u{5e8}:", "\u{5dc}\u{5e9}\u{5dc}\u{5d5}\u{5d7}", "\u{5d4}\u{5e2}\u{5e8}\u{5d5}\u{5ea}"], ["\u{627}\u{633}\u{645}", "\u{645}\u{62f}\u{64a}\u{646}\u{629}", "\u{625}\u{631}\u{633}\u{627}\u{644}", "\u{645}\u{644}\u{627}\u{62d}\u{638}\u{629}"]] {
            let want: Vec<&str> = words.iter().map(|w| w.trim_end_matches(':')).collect();
            assert_eq!(form(words, if is_from_the_right(words[0]) { turned } else { usual }), want);
        }
        // Not turned with its words: a word to the left is better than none.
        let a = arrange(vec![raw(-1, Kind::Window, "w", (0, 0, 600, 500)), raw(0, Kind::Text, "\u{5e9}\u{5dd}", (20, 42, 80, 16)), raw(0, Kind::Field, "", (110, 40, 150, 20))], "w");
        assert_eq!(seen(&a), ["Field \"\u{5e9}\u{5dd}\""]);
        assert!(is_from_the_right("\u{fee1}") && !is_from_the_right("Name \u{5e9}") && !is_from_the_right("12:") && is_from_the_right("1. \u{5e9}"));
    }
    #[test]
    fn numbers_stay_and_are_never_used_twice() {
        let mut n = Numbers::new();
        let row = |name: &str| control(Kind::ListItem, name, (0, 0, 10, 10));
        let mut a = vec![row("a"), row("b"), row("same"), row("same"), control(Kind::Text, "t", (0, 0, 1, 1))];
        let marks = [Some(1), Some(2), Some(3), Some(3), Some(4)];
        n.give(&mut a, &marks);
        let first: Vec<u32> = a.iter().map(|c| c.n).collect();
        assert!(first[0] > 100 && first[0] <= 801 && first[2] != first[3] && first[4] == 0, "{first:?}");
        n.give(&mut a, &marks);
        assert_eq!(first, a.iter().map(|c| c.n).collect::<Vec<_>>());
        let mut b = vec![row("c"), row("b")];
        n.give(&mut b, &marks[..2]);
        assert!(!first.contains(&b[0].n) && b[1].n == first[1], "the same control with another row is another");
        for round in 0..9000u64 { n.give(&mut [row("x")], &[Some(100 + round)]); }
        assert!(n.known.len() <= 6001);
    }
}
