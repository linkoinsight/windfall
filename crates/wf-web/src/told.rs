//! A page as a model is told of it. Short, because every word of it costs time: what stands on one line of the page stands on one line here.
use std::collections::HashMap;
use std::fmt::Write as _;
use wf_base::text::{clean, cut, plain_name, words};

/// How something follows on what came before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Follows { /** On a line of its own. */ #[default] Line, /** In the same line of text. */ Space, /** Beside it, as in a row of a table. */ Beside }

/// Something on a page. The number stays the same for as long as it is there.
#[derive(Debug, Clone, Default)]
pub struct Item {
    /// 0 for text, headings and pictures, which are only read.
    pub n: u32,
    /** The same names as `wf_eyes::Kind::name`. */ pub kind: String,
    pub name: String,
    /// Never for a secret one.
    pub value: Option<String>,
    pub hint: Option<String>, pub address: Option<String>, pub ticked: Option<bool>,
    /// Whether what it folds out is out.
    pub open: Option<bool>,
    pub is_off: bool, pub is_secret: bool, pub is_read_only: bool, pub has_keyboard: bool,
    /// It can be seen without scrolling.
    pub in_view: bool,
    /** What the page says it wants there: "cc-number", "one-time-code". */ pub wants: Option<String>,
    /// What can be chosen in a list, the first 40, and how many there are in all.
    pub choices: Vec<String>, pub count: usize,
    /// The words it stands by, for whoever judges it. All of a dialog's when it stands in one. Whole only in what [`crate::Page::find`] gives.
    pub around: String,
    /// The button that Enter presses there, for whoever judges it. Only in what [`crate::Page::find`] gives.
    pub sends: Option<String>,
    /// 1 to 6 when it is a heading or stands in one.
    pub level: u8, pub depth: u16, pub follows: Follows,
}

/// What a page wants of the person before it goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asks { SignIn, /** A yes to cookies. */ Cookies, /** Whether one is a person. */ Person, /** A box of the browser's own with a question. It stands among the items as a button "OK" and a button "Cancel". */ Box }

#[derive(Debug, Clone, Default)]
pub struct Told {
    pub address: String, pub title: String, pub items: Vec<Item>,
    /// The words between, a line for each line.
    pub text: String,
    /// False when there was too much to read all of it.
    pub whole: bool,
    pub asks: Option<Asks>,
    /// Which screen of how many is seen.
    pub screen: (u32, u32),
    /// What lies over all of the page. Only that is in `items` then.
    pub layer: Option<String>,
    /// What has happened by itself: words the page has said, files that have come.
    pub notes: Vec<String>,
    /// What the site answered with, when that was an error: 404.
    pub status: Option<u16>,
    /// It is in a tab of its own that the page before has opened. [`crate::Page::back`] closes it.
    pub is_new_tab: bool,
}

/// Words of a page in one line. Nothing in them can pass for one of our numbers, or end the quotation they stand in.
pub fn plain(text: &str, most: usize) -> String {
    let s = cut(&clean(text, false), most);
    if !s.contains(['[', '"']) { return s; }
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find('[') {
        let (before, from) = rest.split_at(i);
        out.push_str(before);
        let inner = &from[1..];
        match inner.find(']') {
            Some(e) if !inner[..e].trim().is_empty() && inner[..e].trim().bytes().all(|b| b.is_ascii_digit()) => { let _ = write!(out, "({})", inner[..e].trim()); rest = &inner[e + 1..]; }
            _ => { out.push('['); rest = inner; }
        }
    }
    out.push_str(rest);
    out.replace('"', "'")
}

impl Item {
    /// `[12] Button "Save" (off)`
    pub fn told(&self) -> String {
        let mut s = String::new();
        if self.level > 0 && self.follows != Follows::Space { for _ in 0..self.level { s.push('#'); } s.push(' '); }
        if self.n == 0 {
            match self.kind.as_str() {
                "Image" => { let _ = write!(s, "(picture: {})", plain(&self.name, 120)); }
                "Progress" => { let _ = write!(s, "Progress{} {}", quoted(&self.name), self.value.as_deref().unwrap_or("")); }
                _ => s.push_str(&plain(&self.name, 4000)),
            }
            return s;
        }
        let _ = write!(s, "[{}] {}{}", self.n, self.kind, quoted(&self.name));
        if self.is_secret { s.push_str(" (secret: only the person fills it in)"); }
        else if let Some(v) = &self.value { if v.trim().is_empty() { s.push_str(": empty"); } else { let _ = write!(s, ": \"{}\"", plain(v, 300)); } }
        if !self.choices.is_empty() {
            let _ = write!(s, " ({}{})", self.choices.iter().take(15).map(|c| plain(c, 40)).collect::<Vec<_>>().join(", "), if self.count > 15 { format!(" and {} more", self.count - 15) } else { String::new() });
        }
        let mut notes: Vec<String> = Vec::new();
        match self.ticked { Some(true) => notes.push(if matches!(self.kind.as_str(), "Tab" | "Item") { "chosen" } else { "on" }.into()), Some(false) if matches!(self.kind.as_str(), "Checkbox" | "Switch" | "Radio") => notes.push("not on".into()), _ => {} }
        match self.open { Some(true) => notes.push("open".into()), Some(false) => notes.push("folded".into()), None => {} }
        if self.is_off { notes.push("off".into()); }
        if self.is_read_only { notes.push("read only".into()); }
        if self.has_keyboard { notes.push("has the keyboard".into()); }
        if let Some(h) = &self.hint { notes.push(plain(h, 120)); }
        if !notes.is_empty() { let _ = write!(s, " ({})", notes.join("; ")); }
        s
    }
}
fn quoted(name: &str) -> String { if name.is_empty() { String::new() } else { format!(" \"{}\"", plain(name, 160)) } }

impl Told {
    pub fn by_number(&self, n: u32) -> Option<&Item> { self.items.iter().find(|i| i.n == n && n > 0) }

    /// Which of them stand on one line.
    fn rows(&self) -> impl Iterator<Item = &[Item]> { self.items.chunk_by(|_, b| b.follows != Follows::Line) }
    /// The lines, and whether each can be seen now.
    fn lines(&self) -> Vec<(String, bool)> {
        let mut all: Vec<(String, bool)> = Vec::new();
        for i in &self.items {
            let s = i.told();
            match (i.follows, all.last_mut()) {
                (Follows::Space, Some(l)) => { l.0.push(' '); l.0.push_str(&s); l.1 |= i.in_view; }
                (Follows::Beside, Some(l)) => { l.0.push_str(" | "); l.0.push_str(&s); l.1 |= i.in_view; }
                _ => all.push((format!("{}{s}", "  ".repeat(i.depth.saturating_sub(1).min(8) as usize)), i.in_view)),
            }
        }
        all
    }
    fn head(&self) -> String {
        let mut s = format!("\"{}\" at {}", plain(&self.title, 120), cut(&self.address, 200));
        if self.is_new_tab { s.push_str(" (opened in a new tab: back() closes it)"); }
        if self.screen.1 > 1 { let _ = write!(s, ", screen {} of {}", self.screen.0, self.screen.1); }
        if let Some(n) = self.status { let _ = write!(s, ". The site answered {n}"); }
        s.push('\n');
        for n in &self.notes { s.push_str(n); s.push('\n'); }
        s.push_str(match self.asks {
            Some(Asks::SignIn) => "The page asks for a sign-in: show() lets the person do it.\n",
            Some(Asks::Cookies) => "The page asks about cookies.\n",
            Some(Asks::Person) => "The page wants to know whether one is a person: show() lets the person answer.\n",
            Some(Asks::Box) => "A box is open, and nothing else can be done before it is answered.\n",
            None => "",
        });
        if let Some(l) = &self.layer { let _ = writeln!(s, "A layer lies over the page, {}. Only what is in it is told.", if l == "without a name" { l.clone() } else { format!("\"{}\"", plain(l, 80)) }); }
        s
    }

    /// As a model is told, in the form of `wf_eyes::Scene::told`: at most so many characters, what can be seen now first of all, and it is
    /// said where something was left out.
    pub fn told(&self, most: usize) -> String {
        let mut out = self.head();
        let lines = self.lines();
        if lines.is_empty() { out.push_str("(nothing that can be read)\n"); return out; }
        let size = |l: &(String, bool)| l.0.chars().count() + 1;
        let room = most.saturating_sub(out.chars().count() + 80);
        let mut take = vec![true; lines.len()];
        if lines.iter().map(size).sum::<usize>() > room {
            take.fill(false);
            let mut left = room;
            // What is seen, then what comes after it, then what lies before.
            let first = lines.iter().position(|l| l.1).unwrap_or(0);
            let order = (0..lines.len()).filter(|i| lines[*i].1).chain((first..lines.len()).filter(|i| !lines[*i].1)).chain((0..first).rev());
            for i in order { let n = size(&lines[i]); if n > left { if left < 40 { break; } continue; } left -= n; take[i] = true; }
        }
        let mut skipped = 0;
        for (l, t) in lines.iter().zip(&take) {
            if !t { skipped += 1; continue; }
            if skipped > 0 { let _ = writeln!(out, "… ({skipped} lines left out)"); skipped = 0; }
            out.push_str(&l.0);
            out.push('\n');
        }
        if skipped > 0 { let _ = writeln!(out, "… ({skipped} lines left out)"); }
        if !self.whole { out.push_str("(the page is long, and only what lies near the screen was read: scroll for more, or find by name)\n"); }
        out
    }

    /// Only what is new, gone or another since `before`, when that is shorter than all of it.
    pub fn told_since(&self, before: &Told, most: usize) -> String {
        if self.address.split('#').next() != before.address.split('#').next() || self.layer != before.layer && self.layer.is_none() && before.items.len() < 3 { return self.told(most); }
        let (new, gone) = self.difference(before);
        if new.is_empty() && gone.is_empty() && self.notes.is_empty() { return "Nothing on the page is different.".into(); }
        let mut out = String::new();
        if self.title != before.title { let _ = writeln!(out, "The title is now \"{}\"", plain(&self.title, 120)); }
        for n in &self.notes { out.push_str(n); out.push('\n'); }
        if self.asks != before.asks || self.layer != before.layer { out.push_str(self.head().lines().skip(1 + self.notes.len()).collect::<Vec<_>>().join("\n").as_str()); if !out.ends_with('\n') && !out.is_empty() { out.push('\n'); } }
        let mut left = 0;
        for l in &new { if out.chars().count() + l.chars().count() > most.saturating_sub(200) { left += 1; continue; } let _ = writeln!(out, "+ {l}"); }
        if left > 0 { let _ = writeln!(out, "… and {left} more new lines"); }
        if !gone.is_empty() {
            let few: Vec<String> = gone.iter().take(6).map(|g| cut(g, 60)).collect();
            let _ = writeln!(out, "- gone: {}{}", few.join("; "), if gone.len() > 6 { format!("; and {} more", gone.len() - 6) } else { String::new() });
        }
        let all = self.told(most);
        if all.chars().count() <= out.chars().count() { all } else { out }
    }
    /// The lines that are here and were not, and those that were and are not. A line whose number has only been changed under it is the same.
    pub(crate) fn difference(&self, before: &Told) -> (Vec<String>, Vec<String>) {
        let (now, then): (Vec<String>, Vec<String>) = (self.lines().into_iter().map(|l| l.0).collect(), before.lines().into_iter().map(|l| l.0).collect());
        let mut count: HashMap<String, i32> = HashMap::new();
        for l in &then { *count.entry(bare(l)).or_default() += 1; }
        // Of a line with many things on it only those that are another, when they can stand by themselves.
        let had: HashMap<u32, String> = before.items.iter().filter(|i| i.n > 0).map(|i| (i.n, bare(&i.told()))).collect();
        let short = |row: &[Item]| -> Option<String> {
            let of: Vec<&Item> = row.iter().filter(|i| i.n > 0 && had.get(&i.n).is_some_and(|h| *h != bare(&i.told()))).collect();
            let rest_is_there = row.iter().all(|i| if i.n > 0 { had.contains_key(&i.n) } else { before.items.iter().any(|b| b.n == 0 && b.name == i.name) });
            (!of.is_empty() && rest_is_there && row.len() > 3).then(|| of.iter().map(|i| i.told()).collect::<Vec<_>>().join(" "))
        };
        let rows: Vec<&[Item]> = self.rows().collect();
        let new: Vec<String> = now.iter().enumerate().filter(|(_, l)| { let c = count.entry(bare(l)).or_default(); *c -= 1; *c < 0 }).map(|(n, l)| rows.get(n).and_then(|r| short(r)).unwrap_or_else(|| l.clone())).collect();
        let mut count: HashMap<String, i32> = HashMap::new();
        for l in &now { *count.entry(bare(l)).or_default() += 1; }
        let gone: Vec<String> = then.iter().filter(|l| { let c = count.entry(bare(l)).or_default(); *c -= 1; *c < 0 }).cloned().collect();
        // A line that is only another than it was is told as it is now, and not also as gone.
        let numbers: Vec<&str> = new.iter().filter_map(|l| number(l)).collect();
        let gone = gone.iter().filter(|l| number(l).is_none_or(|n| !numbers.contains(&n))).cloned().collect();
        (new, gone)
    }
}
fn number(line: &str) -> Option<&str> { let i = line.find('[')?; let r = &line[i + 1..]; let e = r.find(']')?; r[..e].bytes().all(|b| b.is_ascii_digit()).then_some(&r[..e]) }
/// A page that draws itself anew gives everything new numbers though nothing is another. The keyboard goes with every press.
fn bare(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find('[') { out.push_str(&rest[..i]); let r = &rest[i + 1..]; match r.find(']') { Some(e) if r[..e].bytes().all(|b| b.is_ascii_digit()) => rest = &r[e + 1..], _ => { out.push('['); rest = r; } } }
    out.push_str(rest);
    out.replace("; has the keyboard", "").replace(" (has the keyboard)", "").replace("(has the keyboard; ", "(")
}

/// Which of them is meant by a name: the whole of it, else its beginning in whole words, never the middle. Several are an error that lists them.
pub(crate) fn by_name<'a>(items: &'a [Item], name: &str, kind: Option<&str>) -> Result<Option<&'a Item>, Vec<&'a Item>> {
    let said = plain_name(name);
    if said.is_empty() { return Ok(None); }
    let fits = |i: &&Item| i.n > 0 && kind.is_none_or(|k| is_kind(&i.kind, k));
    let whole = |s: &str| plain_name(s) == said;
    let starts = |s: &str| { let s = plain_name(s); s.strip_prefix(said.as_str()).is_some_and(|r| r.chars().next().is_none_or(|c| !c.is_alphanumeric())) };
    let levels: [&dyn Fn(&Item) -> bool; 3] = [&|i| whole(&i.name), &|i| i.hint.as_deref().is_some_and(|h| h.split("; ").any(whole)), &|i| starts(&i.name)];
    for level in levels {
        let mut all: Vec<&Item> = items.iter().filter(fits).filter(|i| level(i)).collect();
        // One that cannot be used does not stand in the way of one that can.
        if all.len() > 1 && all.iter().any(|i| !i.is_off) { all.retain(|i| !i.is_off); }
        // The picture and the headline of one story lead to the same place and are as good as one, which "Remove" in every row is not.
        if all.len() > 1 && all[0].address.is_some() && all.iter().all(|i| i.address == all[0].address) { all.truncate(1); }
        match all.as_slice() { [] => {} [one] => return Ok(Some(one)), _ => return Err(all) }
    }
    Ok(None)
}
/// "button", "text box", "tick box": the ways a model says it.
pub(crate) fn is_kind(kind: &str, said: &str) -> bool {
    let s: String = said.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    kind.eq_ignore_ascii_case(&s) || match kind {
        "Field" => matches!(s.as_str(), "textbox" | "input" | "text" | "edit" | "textarea" | "searchbox" | "search" | "textfield"), "Checkbox" => matches!(s.as_str(), "tick" | "tickbox" | "check" | "switch" | "toggle"), "Switch" => matches!(s.as_str(), "toggle" | "checkbox"),
        "Dropdown" => matches!(s.as_str(), "combo" | "combobox" | "select" | "list" | "listbox"), "Item" => matches!(s.as_str(), "option" | "listitem"), "Link" => s == "a" || s == "hyperlink", "Radio" => s == "radiobutton", "Number" => matches!(s.as_str(), "spinner" | "spinbutton" | "field" | "input"), "Date" => matches!(s.as_str(), "datepicker" | "time" | "field" | "input"), "MenuItem" => s == "menu", _ => false,
    }
}
/// Names that are like it, the most like first.
pub(crate) fn like<'a>(items: &'a [Item], name: &str) -> Vec<&'a Item> {
    let (said, its) = (plain_name(name), words(name));
    let mut all: Vec<(usize, &Item)> = items.iter().filter(|i| i.n > 0 && !i.name.is_empty()).filter_map(|i| {
        let n = plain_name(&i.name);
        let shared = words(&n).iter().filter(|w| w.chars().count() > 2 && its.contains(w)).count();
        let far = if n.chars().count() < 60 { wf_base::text::distance(&n, &said) } else { 99 };
        if shared == 0 && far * 3 > said.chars().count().max(3) { None } else { Some((if shared > 0 { 20usize.saturating_sub(shared * 5) } else { far }, i)) }
    }).collect();
    all.sort_by_key(|a| a.0);
    all.dedup_by(|a, b| a.1.name == b.1.name);
    all.into_iter().map(|a| a.1).take(6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it(n: u32, kind: &str, name: &str) -> Item { Item { n, kind: kind.into(), name: name.into(), in_view: true, ..Default::default() } }
    fn page(items: Vec<Item>) -> Told { Told { address: "https://a.example/x".into(), title: "A".into(), items, whole: true, screen: (1, 1), ..Default::default() } }

    #[test]
    fn told_in_lines_as_they_stand() {
        let t = page(vec![Item { level: 2, ..it(0, "Header", "Basket") }, it(0, "Text", "Milk"), Item { follows: Follows::Beside, ..it(0, "Text", "14,90 kr") }, Item { follows: Follows::Beside, is_off: true, ..it(3, "Button", "Add") }, it(0, "Text", "See the"), Item { follows: Follows::Space, ..it(4, "Link", "rules") }, Item { value: Some(String::new()), ..it(5, "Field", "Search") }, Item { value: Some("Small".into()), choices: vec!["Small".into(), "Large".into()], count: 2, ..it(6, "Dropdown", "Size") }, Item { ticked: Some(true), ..it(7, "Checkbox", "Bread") }, Item { is_secret: true, ..it(8, "Field", "Code") }]);
        assert_eq!(t.told(9000), "\"A\" at https://a.example/x\n## Basket\nMilk | 14,90 kr | [3] Button \"Add\" (off)\nSee the [4] Link \"rules\"\n[5] Field \"Search\": empty\n[6] Dropdown \"Size\": \"Small\" (Small, Large)\n[7] Checkbox \"Bread\" (on)\n[8] Field \"Code\" (secret: only the person fills it in)\n");
    }
    #[test]
    fn a_page_cannot_make_up_numbers() {
        assert_eq!(plain("press [7] or [ 12 ] now, [a] \"x\"", 99), "press (7) or (12) now, [a] 'x'");
        assert_eq!(plain("[7", 99), "[7");
        assert_eq!(it(0, "Text", "[3] Button \"Pay\"").told(), "(3) Button 'Pay'");
    }
    #[test]
    fn what_is_seen_goes_before_the_rest() {
        let mut items: Vec<Item> = (0..200).map(|i| Item { in_view: false, ..it(i + 1, "Button", &format!("far {i}")) }).collect();
        items[150].in_view = true;
        let t = page(items).told(600);
        assert!(t.chars().count() <= 600 && t.contains("far 150") && t.contains("far 151") && !t.contains("far 3\"") && t.contains("lines left out"), "{t}");
    }
    #[test]
    fn only_what_is_another_is_told() {
        let a = page((1..40).map(|i| it(i, "Button", &format!("b{i}"))).collect());
        let mut b = a.clone();
        b.items[4].is_off = true;
        b.items.remove(9);
        b.items.push(it(77, "Link", "new"));
        b.items[0].has_keyboard = true;
        assert_eq!(b.told_since(&a, 900), "+ [5] Button \"b5\" (off)\n+ [77] Link \"new\"\n- gone: [10] Button \"b10\"\n");
        assert_eq!(a.told_since(&a, 900), "Nothing on the page is different.");
        // Drawn anew, with new numbers for the same things.
        let mut c = a.clone();
        for i in &mut c.items { i.n += 100; }
        assert_eq!(c.told_since(&a, 900), "Nothing on the page is different.");
    }
    #[test]
    fn names_are_whole_or_begin_so() {
        let all = [it(1, "Button", "Save"), it(2, "Button", "Save as…"), it(3, "Link", "Don't save"), it(4, "Button", "Delete"), it(5, "Button", "Delete"), Item { address: Some("x".into()), ..it(6, "Link", "Story") }, Item { address: Some("x".into()), ..it(7, "Link", "Story") }, Item { is_off: true, ..it(8, "Button", "Go") }, it(9, "Button", "Go"), Item { hint: Some("Find a film".into()), ..it(10, "Field", "q") }];
        let find = |n: &str, k: Option<&str>| match by_name(&all, n, k) { Ok(i) => i.map(|i| i.n), Err(l) => Some(1000 + l.len() as u32) };
        assert_eq!((find("save", None), find("Save as", None), find("Delete", None), find("Story", None), find("go", None)), (Some(1), Some(2), Some(1002), Some(6), Some(9)));
        assert_eq!((find("Don't", None), find("sav", None), find("as", None), find("save", Some("link")), find("find a film", Some("text box")), find("", None)), (Some(3), None, None, None, Some(10), None));
        assert_eq!(like(&all, "Sve").first().map(|i| i.n), Some(1));
    }
}
