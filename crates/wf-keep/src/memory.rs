//! What the person has told: memory.json.
use crate::{Back, Trouble, earlier};
use crate::disk::{Disk, at_of, of, put, sweep};
use std::path::Path;
use wf_base::json::Json;
use wf_base::text::{clean, one_line};
use wf_base::{obj, time};
use wf_words::plain;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fact { pub about: String, pub text: String, pub at: f64 }

const MOST: usize = 50;
const TEXT: usize = 200;
const ABOUT: usize = 60;

/// At most 50, 200 letters each; the oldest makes room.
pub struct Memory { disk: Disk, /** As they stood in the file, so that one put back is what it was, with what only another version knows. */ gone: Vec<(Fact, Vec<(bool, Json)>)> }

fn is_mine(j: &Json) -> bool { matches!(j, Json::Map(_)) && matches!(of(j, "facts"), Json::Null | Json::List(_)) && matches!(of(j, "siteShortcuts"), Json::Null | Json::Map(_)) }
fn fact(j: &Json) -> Option<Fact> {
    let text = of(j, "value").str()?.trim();
    (!text.is_empty()).then(|| Fact { about: of(j, "key").text().trim().into(), text: text.into(), at: at_of(of(j, "updatedAtUtc")) })
}
/// The oldest first. A site 0.17 was taught stands twice there, and once here.
fn facts(doc: &Json) -> Vec<Fact> {
    let told: Vec<Fact> = of(doc, "facts").list().iter().filter_map(fact).collect();
    let sites = of(doc, "siteShortcuts").entries().iter().filter(|(n, u)| !u.text().trim().is_empty() && !told.iter().any(|f| is_same(&f.about, n)));
    let mut all: Vec<Fact> = sites.map(|(n, u)| Fact { about: n.trim().into(), text: u.text().trim().into(), at: 0.0 }).collect();
    all.extend(told);
    all
}
/// "Anna's address" and "annas address!" are the same thing. "C++" and "C#" are not, nor are two signs without a letter.
fn is_same(a: &str, b: &str) -> bool { let bare = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>(); let x = bare(a); if x.is_empty() { !a.trim().is_empty() && a.trim() == b.trim() } else { x == bare(b) && signs(a) == signs(b) } }
/// The + and # that belong to the letter before them.
fn signs(t: &str) -> String { let mut last = ' '; t.chars().filter(|c| { let is = matches!(c, '+' | '#') && (last.is_alphanumeric() || last == *c); if is || !matches!(c, '+' | '#') { last = *c; } is }).collect() }

/// Takes it out of both places it may stand in, and gives what stood there.
fn take(doc: &mut Json, f: &Fact) -> Vec<(bool, Json)> {
    let mut gone = Vec::new();
    if let Json::List(mut l) = of(doc, "facts").clone() && let Some(i) = l.iter().position(|j| fact(j).as_ref() == Some(f)) { gone.push((false, l.remove(i))); put(doc, "facts", Json::List(l)); }
    if let Json::Map(mut m) = of(doc, "siteShortcuts").clone() && let Some(i) = m.iter().position(|(n, _)| is_same(n, &f.about)) { let (n, u) = m.remove(i); gone.push((true, obj! { "name": n, "url": u })); put(doc, "siteShortcuts", Json::Map(m)); }
    gone
}
/// Among the others by its age.
fn add(doc: &mut Json, f: &Fact, raw: Json) {
    let mut l = of(doc, "facts").list().to_vec();
    let i = l.iter().position(|j| at_of(of(j, "updatedAtUtc")) > f.at).unwrap_or(l.len());
    l.insert(i, raw);
    put(doc, "facts", Json::List(l));
}
fn raw(f: &Fact) -> Json { obj! { "key": f.about.as_str(), "value": f.text.as_str(), "updatedAtUtc": time::iso(f.at) } }

impl Memory {
    pub fn open(folder: &Path) -> (Memory, Vec<Trouble>) {
        sweep(folder);
        let (disk, trouble) = Disk::open(folder.join("memory.json"), true, is_mine);
        (Memory { disk, gone: Vec::new() }, trouble.into_iter().collect())
    }
    /// The oldest first.
    pub fn all(&self) -> Vec<Fact> { facts(self.disk.doc()) }

    /// `about` is what the assistant has called it ("Anna's address"; `key` in the file) and may be empty: nothing is ever guessed. It takes the place of
    /// what stood about the same (compared as [`wf_words::plain`] makes it), or of the very same text, and gives what stood there, or the oldest when that
    /// made room (for "undo": [`Memory::take_away`] the new one, that one and no other, and [`Memory::put_back`] the old). An error
    /// for the assistant to read when the text is longer than 200 letters or `about` than 60 ("say it shorter") or holds a password, a code or a card number (wf-safe's
    /// `holds_secret`, over both together).
    pub fn keep(&mut self, about: &str, text: &str, language: &str) -> Result<(Fact, Option<Fact>), Trouble> {
        let line = |t: &str| clean(t, false).split_whitespace().collect::<Vec<_>>().join(" ");
        let (about, text) = (line(about), line(text));
        if text.is_empty() { return Err("there is nothing to remember: say what in the text".into()); }
        let (n, m) = (text.chars().count(), about.chars().count());
        if n > TEXT { return Err(format!("not kept: the text is {n} letters, and {TEXT} is the most. Say it shorter, or keep it as two")); }
        if m > ABOUT { return Err(format!("not kept: what it is about is {m} letters, and {ABOUT} is the most. Say it shorter")); }
        if wf_safe::holds_secret(&format!("{about}: {text}")) { return Err("not kept: it looks like a password, a code or a card number, and those are never written down".into()); }
        let f = Fact { about, text, at: time::now() };
        let name = plain(&f.about, language);
        let (old, gone) = self.disk.change(|doc| {
            let all = facts(doc);
            let same = all.iter().find(|o| is_same(&o.about, &f.about) || !name.is_empty() && plain(&o.about, language) == name && signs(&o.about) == signs(&f.about)).or_else(|| all.iter().find(|o| o.text == f.text));
            // A file of a version that keeps more is not cut down to what this one keeps.
            let old = same.or(all.first().filter(|_| all.len() >= MOST)).cloned();
            let gone = old.as_ref().map(|o| take(doc, o));
            add(doc, &Fact { at: f64::MAX, ..f.clone() }, raw(&f));
            Ok((old, gone))
        })?;
        if let (Some(o), Some(g)) = (&old, gone) { self.remember(o.clone(), g); }
        Ok((f, old))
    }
    fn remember(&mut self, f: Fact, as_it_stood: Vec<(bool, Json)>) { if self.gone.len() >= MOST { self.gone.remove(0); } self.gone.push((f, as_it_stood)); }

    /// Those that hold every word of these, as whole words made plain ([`wf_words::plain`] in this language), in what they are about or in the text, given back for "undo". Fewer than three letters fit nothing;
    /// more than five facts at once are an error that lists them.
    pub fn forget(&mut self, words: &str, language: &str) -> Result<Vec<Fact>, Trouble> {
        let words = plain(words, language);
        // A sign of Chinese or Japanese says as much as two letters.
        if words.chars().filter(|c| c.is_alphanumeric()).map(|c| if crate::words::is_unspaced(c) { 2 } else { 1 }).sum::<usize>() < 3 { return Ok(Vec::new()); }
        let holds = |f: &Fact| {
            let text = format!("{} {}", plain(&f.about, language), plain(&f.text, language));
            words.split_whitespace().all(|w| if w.chars().any(crate::words::is_unspaced) { text.contains(w) } else { text.split_whitespace().any(|t| t == w) })
        };
        let gone = self.disk.change(|doc| {
            let fit: Vec<Fact> = facts(doc).into_iter().filter(holds).collect();
            if fit.len() > 5 { return Err(format!("{} things fit those words. Say more exactly which: {}", fit.len(), fit.iter().map(|f| if f.about.is_empty() { one_line(&f.text, 60) } else { f.about.clone() }).collect::<Vec<_>>().join("; "))); }
            Ok(fit.into_iter().map(|f| { let g = take(doc, &f); (f, g) }).collect::<Vec<_>>())
        })?;
        let facts = gone.iter().map(|(f, _)| f.clone()).collect();
        for (f, g) in gone { self.remember(f, g); }
        Ok(facts)
    }
    /// This one and no other: from the list in the settings, or because it was kept a moment ago and they want it undone.
    pub fn take_away(&mut self, f: &Fact) -> Result<bool, Trouble> {
        let g = self.disk.change(|doc| Ok(if facts(doc).contains(f) { take(doc, f) } else { Vec::new() }))?;
        let was = !g.is_empty();
        if was { self.remember(f.clone(), g); }
        Ok(was)
    }
    /// As it stood, where it stood. What has been told about the same by now stays, and this one is then about "… (earlier)": two lines about the
    /// same would tell the assistant one thing and the other.
    pub fn put_back(&mut self, f: Fact) -> Result<Back, Trouble> {
        let stood = self.gone.iter().rev().find(|(g, _)| *g == f).map(|(_, r)| r.clone());
        let back = self.disk.change(|doc| {
            let all = facts(doc);
            // Said again since, or put back already, under whichever name.
            if all.iter().any(|o| o.text == f.text && (o.about == f.about || is_same(&o.about, &f.about) || f.at > 0.0 && o.at == f.at)) { return Ok(Back::There); }
            let about = if all.iter().any(|o| is_same(&o.about, &f.about)) { earlier(&f.about, ABOUT, false, |n| all.iter().any(|o| is_same(&o.about, n))) } else { f.about.clone() };
            for (is_site, mut j) in stood.unwrap_or_else(|| vec![(false, raw(&f))]) {
                if is_site { let mut m = of(doc, "siteShortcuts").entries().to_vec(); m.push((if about == f.about { j.get("name").text().into() } else { about.clone() }, j.get("url").clone())); put(doc, "siteShortcuts", Json::Map(m)); }
                else { if about != f.about { put(&mut j, "key", about.as_str()); } add(doc, &f, j); }
            }
            Ok(if about == f.about { Back::Whole } else { Back::Beside(about) })
        })?;
        self.gone.retain(|(g, _)| *g != f);
        Ok(back)
    }
    /// As the assistant is told of it: a line for each, the oldest first, and when it was told. Empty when there is nothing.
    pub fn told(&self) -> String {
        let line = |t: &str| one_line(t, TEXT + 1).replace('"', "”");
        self.all().iter().map(|f| {
            let when = time::utc(f.at).filter(|_| f.at > 0.0).map_or_else(String::new, |c| format!(" ({:04}-{:02})", c.year, c.month));
            if f.about.is_empty() { format!("- {}{when}\n", line(&f.text)) } else { format!("- {}: {}{when}\n", line(&f.about), line(&f.text)) }
        }).collect()
    }
}
