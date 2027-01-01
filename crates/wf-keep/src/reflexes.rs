//! What has been learned or saved, a file for each: macros\*.json.
use crate::{Back, Trouble, earlier};
use crate::disk::{Disk, at_of, by_time, of, put, sweep};
use crate::learn;
use crate::steps::{self, Slot, quoted};
use crate::words::{Said, Shape, Small, gaps_in, is_unspaced, small};
use std::path::{Path, PathBuf};
use wf_base::json::Json;
use wf_base::text::clean;
use wf_base::{files, obj, time};

/// Words and the script that did what they asked for. Those of 0.17 have steps and no script: they are read as the script that does the same.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reflex {
    pub id: String, /** "open {x}". Several only in a file of 0.17's; what is learned or saved here has one. */ pub words: Vec<String>,
    /// Runs as it stands, with the gaps as names it finds ([`Fit::with`]). A gap is a name JavaScript allows, each once; where the person or a file of 0.17 calls it
    /// something else ("{file name}") it is given one ("file_name"). What the assistant gave as a function is kept as it was written, and called:
    /// `(app => open(app))(x)`. Nothing is cut out of it, so nothing can be cut wrong.
    pub script: String,
    /// What the script calls them, in the order they stand in the words: "open {x}" with `app => open(app)` has the gap `x`.
    pub gaps: Vec<String>,
    /// Saved by the person, or learned from the assistant.
    pub is_saved: bool,
    /// What its words are made plain by. None in a file of 0.17's: then in each of the languages the person has chosen.
    pub language: Option<String>,
    /// Learned and not proven yet: it is offered to the assistant ([`Reflexes::fits`] says so) and does not run by itself.
    pub on_trial: bool,
    pub went_well: u32, pub failed_in_a_row: u32, pub made: f64, pub used: f64,
}
/// The whole sentence fits, and what stood in the gaps. The same words with two scripts fit nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit { pub reflex: Reflex, pub with: Vec<(String, String)> }

/// Learned ones there is room for. What the person has saved is not counted.
const MOST: usize = 200;
const WORDS: usize = 120;

/// What stood in the gaps, by name.
type With = Vec<(String, String)>;
struct Kept { reflex: Reflex, disk: Disk, /** Its words in one language, and what its gaps are called in the order they stand there. */ shapes: Vec<(Shape, Vec<String>)>, /** What 0.17 took for a gap that the words leave out. */ usual: With }
pub struct Reflexes { folder: PathBuf, languages: Vec<String>, theirs: Vec<&'static Small>, all: Vec<Kept>, /** As they stood in their files, so that one put back is what it was. */ gone: Vec<(Reflex, Json)> }

fn is_map(j: &Json) -> bool { matches!(j, Json::Map(_)) }

/// A name JavaScript allows and nothing else has: "file name" is file_name.
fn js_name(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut n: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '$' { c } else { '_' }).collect();
    if n.is_empty() || n.starts_with(|c: char| c.is_numeric()) { n.insert(0, '_'); }
    // Read as a name, and as nothing else.
    let is_name = |n: &str| matches!(wf_lang::parse(&format!("const {n} = 1; {n};")).as_deref(), Ok([_, _]));
    if !is_name(&n) && !is_name(&format!("{n}_")) { n = "_".into(); }
    while is_taken(&n) || !is_name(&n) { n.push('_'); }
    n
}
/// Whether a name stands in a script as a word of its own.
fn stands_in(script: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    script.match_indices(name).any(|(at, _)| !script.get(..at).unwrap_or("").ends_with(is_part) && !script.get(at + name.len()..).unwrap_or("").starts_with(is_part))
}

struct Seen { reflex: Reflex, shapes: Vec<(Shape, Vec<String>)>, usual: With, trouble: Option<Trouble> }
/// What a file says, written here or by 0.17. None when it is neither.
fn seen(doc: &Json, id: &str, languages: &[String]) -> Option<Seen> {
    let list = |name: &str| -> Vec<String> { of(doc, name).list().iter().filter_map(Json::str).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect() };
    let number = |name: &str| of(doc, name).int().and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    let mut words = list("voiceTriggers");
    if words.is_empty() { words.push(id.replace('-', " ")); }
    let made = at_of(of(doc, "createdAtUtc"));
    let mut r = Reflex { id: id.into(), words, made, used: at_of(of(doc, "usedAtUtc")), went_well: number("wentWell"), failed_in_a_row: number("failedInARow"), is_saved: true, ..Reflex::default() };
    let (mut usual, mut trouble, mut shapes) = (Vec::new(), None, Vec::new());
    let known = |l: &str| wf_words::known(l).map(str::to_string);
    if let Some(script) = of(doc, "script").str().filter(|s| !s.trim().is_empty()) {
        r.script = script.into();
        r.gaps = list("gaps");
        r.is_saved = of(doc, "saved").bool().unwrap_or(true);
        r.on_trial = of(doc, "onTrial").is_true() && !r.is_saved;
        r.language = known(of(doc, "language").text());
        for w in &r.words {
            let Some((plain, names)) = gaps_in(w) else { continue };
            if names.len() == r.gaps.len() { for l in r.language.iter().chain(languages.iter().filter(|_| r.language.is_none())) { shapes.push((Shape::of(&plain, l, r.is_saved), r.gaps.clone())); } }
        }
    } else {
        let steps = of(doc, "steps").list();
        if steps.is_empty() { return None; }
        let (mut slots, mut head, mut left_out): (Vec<Slot>, String, Vec<String>) = (Vec::new(), String::new(), Vec::new());
        for p in of(doc, "parameters").list() {
            let Some(name) = of(p, "name").str().filter(|n| !n.trim().is_empty()) else { continue };
            let js = js_name(name, |n| slots.iter().any(|s| s.js == n) || wf_lang::is_known(n) || steps::VERBS.contains(&n));
            let is_gap = r.words.iter().any(|w| gaps_in(&w.replace("{{", "{").replace("}}", "}")).is_some_and(|(_, names)| names.iter().any(|n| n.eq_ignore_ascii_case(name.trim()))));
            let is = of(p, "defaultValue").str();
            if is_gap { match is { Some(v) => usual.push((js.clone(), v.into())), None => left_out.push(js.clone()) } r.gaps.push(js.clone()); }
            else { head.push_str(&match is { Some(v) => format!("const {js} = {};\n", quoted(v)), None => format!("const {js} = ask({});\n", quoted(of(p, "description").str().filter(|d| !d.trim().is_empty()).unwrap_or(name))) }); }
            slots.push(Slot { name: name.into(), js });
        }
        r.script = match steps::script(steps, &slots, true) {
            Ok(s) => head + &s,
            // It stays in the list with why it cannot be run, and does nothing instead of half of it.
            Err(why) => { trouble = Some(format!("macros\\{id}.json has something that is not known here: {why}")); format!("throw new Error({})", quoted(&format!("this routine cannot be run: {why}"))) }
        };
        for w in &r.words {
            let w = w.replace("{{", "{").replace("}}", "}");
            let Some((plain, names)) = gaps_in(&w) else { continue };
            // Braces around something that is no parameter were left out of what was compared.
            let gaps: Option<Vec<String>> = names.iter().map(|n| slots.iter().find(|s| s.name.trim().eq_ignore_ascii_case(n)).map(|s| s.js.clone())).collect();
            let (plain, gaps) = gaps.map_or_else(|| (w.replace(['{', '}'], " "), Vec::new()), |g| (plain, g));
            if left_out.iter().any(|n| !gaps.contains(n)) { continue; }
            for l in languages { shapes.push((Shape::of(&plain, l, true), gaps.clone())); }
        }
    }
    Some(Seen { reflex: r, shapes, usual, trouble })
}

fn write(doc: &mut Json, r: &Reflex) {
    put(doc, "voiceTriggers", Json::from(r.words.as_slice()));
    put(doc, "script", r.script.as_str());
    put(doc, "gaps", Json::from(r.gaps.as_slice()));
    put(doc, "language", r.language.as_deref());
    put(doc, "saved", r.is_saved);
    put(doc, "onTrial", r.on_trial);
    put(doc, "createdAtUtc", time::iso(r.made));
    count(doc, r);
}
/// What changes with each time it runs. A routine of 0.17's stays one that 0.17 can run.
fn count(doc: &mut Json, r: &Reflex) {
    if of(doc, "onTrial").is_true() != r.on_trial { put(doc, "onTrial", r.on_trial); }
    put(doc, "wentWell", i64::from(r.went_well));
    put(doc, "failedInARow", i64::from(r.failed_in_a_row));
    if r.used > 0.0 { put(doc, "usedAtUtc", time::iso(r.used)); }
}

impl Reflexes {
    pub fn open(folder: &Path, languages: &[String]) -> (Reflexes, Vec<Trouble>) {
        let folder = folder.join("macros");
        sweep(&folder);
        let mut known: Vec<String> = Vec::new();
        for l in languages.iter().filter_map(|l| wf_words::known(l)) { if !known.iter().any(|k| k == l) { known.push(l.into()); } }
        if known.is_empty() { known.push("en".into()); }
        let theirs = known.iter().map(|l| small(l)).collect();
        let mut all = Reflexes { folder, languages: known, theirs, all: Vec::new(), gone: Vec::new() };
        let mut troubles = Vec::new();
        let read = match std::fs::read_dir(&all.folder) { Ok(r) => r, Err(e) => { if e.kind() != std::io::ErrorKind::NotFound { troubles.push(format!("the folder macros cannot be read: {e}")); } return (all, troubles); } };
        let paths: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).collect();
        for path in paths {
            let (disk, trouble) = Disk::open(path, false, is_map);
            troubles.extend(trouble);
            if let Some((kept, trouble)) = all.kept(disk) { troubles.extend(trouble); all.all.push(kept); }
        }
        (all, troubles)
    }
    fn kept(&self, disk: Disk) -> Option<(Kept, Option<Trouble>)> {
        let id = disk.path().file_stem()?.to_string_lossy().into_owned();
        let s = seen(disk.doc(), &id, &self.languages)?;
        Some((Kept { reflex: s.reflex, disk, shapes: s.shapes, usual: s.usual }, s.trouble))
    }
    /// The oldest first.
    pub fn all(&self) -> Vec<Reflex> { by_time(self.all.iter().map(|k| k.reflex.clone()).collect(), |r| r.made) }

    /// `said` is what was said, as it was heard or written: what stands in a gap keeps its capitals and signs ("C++", "50%"). What [`wf_words::plain`] has
    /// made of it fits as well. Under 1 ms with 500 of them.
    ///
    /// The whole sentence has to fit, and only what can be a name of something stands in a gap. The very words go before words with a gap, so that
    /// "open {x}" takes nothing from a routine called "open work"; two that fit alike with different scripts fit nothing.
    pub fn fits(&self, said: &str) -> Option<Fit> {
        if said.len() > 1000 { return None; }
        let mut heard: Vec<(&'static str, Said)> = Vec::new();
        for (s, _) in self.all.iter().flat_map(|k| &k.shapes) { if !heard.iter().any(|(l, _)| *l == s.language) { heard.push((s.language, Said::of(said, s.language))); } }
        let mut found: [Vec<(&Kept, With)>; 3] = Default::default();
        for k in &self.all {
            for (s, gaps) in &k.shapes {
                let Some((_, h)) = heard.iter().find(|(l, _)| *l == s.language) else { continue };
                let (rank, filled) = if s.is_said(h) { (0, Vec::new()) }
                    else if s.squeezed.as_ref().is_some_and(|q| is_named(q, h, small(s.language))) { (1, Vec::new()) }
                    else if gaps.is_empty() { continue }
                    else { let mut theirs = self.theirs.clone(); theirs.push(small(s.language)); match s.fills(h, &theirs) { Some(f) => (2, f), None => continue } };
                let mut with: With = gaps.iter().cloned().zip(filled).collect();
                for (n, v) in &k.usual { if !gaps.contains(n) { with.push((n.clone(), v.clone())); } }
                if let Some(f) = found.get_mut(rank) { f.push((k, with)); }
            }
        }
        let fit = found.into_iter().find(|f| !f.is_empty())?;
        let (first, with) = fit.first()?;
        if fit.iter().any(|(k, w)| k.reflex.script != first.reflex.script || w != with) { return None; }
        // The same twice: the one that may run.
        let best = fit.iter().min_by_key(|(k, _)| (k.reflex.on_trial, !k.reflex.is_saved))?;
        Some(Fit { reflex: best.0.reflex.clone(), with: best.1.clone() })
    }

    /// From the assistant: `words` with at most two gaps, `source` a function that takes them ([`wf_lang::ast::Func::source`]; read with wf-lang, never by
    /// looking for text in it). Refused with the reason, in a line the assistant understands, when a name in it that it does
    /// not make itself is neither `allowed` nor one the language has ([`wf_lang::is_known`]): what is not known is refused, not what is known to be bad, so no other name for
    /// `run` gets through; when a press is on a place in a picture (`click(120, 40)`, `click({x, y})`) or on a number, and
    /// the same for every name that presses, points or drags, also where it cannot be seen what it is pressed on; when `global`, `eval` or a member reached by a reckoned name could
    /// hide what is called; when it holds anything
    /// secret; when the words are under 4 letters (3 beside a gap: "åbn {x}"), have nothing fixed in them that says what to do, or when there are 200 learned ones that are all proven (else the oldest on trial makes room). `language` is what the words are
    /// made plain by. As many gaps in the words as the function takes: by name where they are the same names, else in the order they stand. The same words again with the same script proves it; with another script the
    /// new one takes the place of one on trial, and is refused where one is proven or was saved by the person. `allowed` is `wf_work::may_be_learned`, which
    /// knows all names.
    pub fn learn(&mut self, words: &str, language: &str, source: &str, allowed: &dyn Fn(&str) -> bool) -> Result<Reflex, String> {
        let words = clean(words, false).trim().to_string();
        let no = |why: &str| Err(format!("not learned: {why}"));
        if words.chars().count() > WORDS { return no(&format!("the words are longer than {WORDS} letters")); }
        let Some((plain, names)) = gaps_in(&words) else { return no("a gap is written {name}, with a name in it, and this one is not") };
        if names.len() > 2 { return no("two gaps are the most"); }
        let shape = Shape::of(&plain, language, false);
        let letters: usize = shape.pieces.iter().map(|p| if let crate::words::Piece::Word(w) = p { w.chars().map(|c| if is_unspaced(c) { 2 } else { 1 }).sum() } else { 0 }).sum();
        if letters < if names.is_empty() { 4 } else { 3 } { return no("the words that are always the same are too few letters, and would fit too much"); }
        if !shape.says_something() { return no("no word outside the gaps says what to do, so it would fit too much"); }
        if shape.gaps() != names.len() || !shape.is_split() { return no("between two gaps there has to be a word that is always the same"); }
        if wf_safe::holds_secret(&words) || wf_safe::holds_secret(source) { return no("it holds something that looks like a password, a code or a card number, and those are never written down"); }
        let (source, params, free) = learn::read(source, allowed).map_err(|why| format!("not learned: {why}"))?;
        if params.len() != names.len() { return no(&format!("the words have {} gaps and the function takes {}: one for each", names.len(), params.len())); }
        // A gap called as something the function uses would hide that from it.
        let mut gaps: Vec<String> = Vec::new();
        for n in &names { let js = js_name(n, |j| gaps.iter().any(|g| g == j) || free.iter().any(|f| f == j) || allowed(j) || wf_lang::is_known(j)); gaps.push(js); }
        let by_name: Option<Vec<&String>> = params.iter().map(|p| names.iter().position(|n| n == p).and_then(|i| gaps.get(i))).collect();
        let given = by_name.unwrap_or_else(|| gaps.iter().collect()).iter().map(|g| g.as_str()).collect::<Vec<_>>().join(", ");
        let script = format!("{}({source})({given})", if source.starts_with("async") { "await " } else { "" });
        if wf_lang::parse(&script).is_err() { return no("the function cannot be read when it stands between brackets"); }

        let now = time::now();
        let is_same = |a: &str, b: &str| a.split_whitespace().eq(b.split_whitespace());
        let there: Vec<usize> = self.all.iter().enumerate().filter(|(_, k)| k.shapes.iter().any(|(s, _)| s.pieces == shape.pieces)).map(|(i, _)| i).collect();
        if let Some(k) = there.iter().filter_map(|i| self.all.get(*i)).find(|k| k.reflex.is_saved) {
            return if is_same(&k.reflex.script, &script) { Ok(k.reflex.clone()) } else { no("the person has saved something of their own by those words") };
        }
        if let Some(i) = there.first().copied() && let Some(k) = self.all.get(i) {
            let mut r = k.reflex.clone();
            if is_same(&r.script, &script) { if !r.on_trial { return Ok(r); } r.on_trial = false; }
            else if r.on_trial { r = Reflex { id: r.id, words: vec![words], script, gaps, language: Some(shape.language.into()), on_trial: true, made: now, ..Reflex::default() }; }
            else { return no("something else is proven for those words already"); }
            return self.rewrite(i, r);
        }
        let learned: Vec<&Kept> = self.all.iter().filter(|k| !k.reflex.is_saved).collect();
        let oldest = learned.iter().filter(|k| k.reflex.on_trial).min_by(|a, b| a.reflex.made.total_cmp(&b.reflex.made)).map(|k| k.reflex.id.clone()).filter(|_| learned.len() >= MOST);
        if learned.len() >= MOST && oldest.is_none() { return no(&format!("{MOST} are learned already, and all of them are in use")); }
        let new = self.add(Reflex { id: self.id_for(&words), words: vec![words], script, gaps, language: Some(shape.language.into()), on_trial: true, made: now, ..Reflex::default() })?;
        // One that cannot be removed from the disk is not used here any more all the same.
        if let Some(id) = oldest { let _ = self.remove(&id); }
        Ok(new)
    }
    /// From the person: "save that as …". May hold anything but secrets, since the gate is in front of it when it runs. The name may hold gaps like the words of
    /// [`Reflexes::learn`], which the script finds under their names. As many as they like. What had that name is given back, for "undo" ([`Reflexes::remove`] the new one, then
    /// [`Reflexes::put_back`] the old).
    /// One that has other names as well keeps those.
    pub fn save(&mut self, name: &str, language: &str, script: &str) -> Result<(Reflex, Option<Reflex>), String> {
        let name = clean(name, false).trim().to_string();
        let no = |why: &str| Err(format!("not saved: {why}"));
        if name.chars().count() > WORDS { return no(&format!("the name is longer than {WORDS} letters")); }
        let Some((plain, names)) = gaps_in(&name) else { return no("a gap is written {name}, with a name in it, and this one is not") };
        let shape = Shape::of(&plain, language, true);
        if shape.pieces.is_empty() { return no("it needs a name"); }
        if !names.is_empty() && !shape.says_something() { return no("no word outside the gaps says what it is about, so it would fit too much"); }
        if names.len() > 4 || shape.gaps() != names.len() || !shape.is_split() { return no("between two gaps there has to be a word that is always the same, and four are the most"); }
        if script.trim().is_empty() { return no("there is nothing to do in it"); }
        if let Err(e) = wf_lang::parse(script) { return no(&format!("the script cannot be read: line {}: {}", e.line, e.why)); }
        if wf_safe::holds_secret(&name) || wf_safe::holds_secret(script) { return no("it holds something that looks like a password, a code or a card number, and those are never written down"); }
        let mut gaps: Vec<String> = Vec::new();
        for n in &names {
            let js = js_name(n, |j| gaps.iter().any(|g| g == j));
            if !stands_in(script, &js) { return no(&format!("the script does not use {js}, the gap {{{n}}} of the name")); }
            gaps.push(js);
        }
        let there: Vec<usize> = self.all.iter().enumerate().filter(|(_, k)| k.shapes.iter().any(|(s, _)| s.pieces == shape.pieces || k.reflex.is_saved && s.squeezed.is_some() && s.squeezed == shape.squeezed)).map(|(i, _)| i).collect();
        let theirs: Vec<usize> = there.iter().copied().filter(|i| self.all.get(*i).is_some_and(|k| k.reflex.is_saved)).collect();
        if let [a, b, ..] = theirs[..] && let (Some(a), Some(b)) = (self.all.get(a), self.all.get(b)) { return no(&format!("two have that name already, {} and {}: one of them has to go first", a.reflex.id, b.reflex.id)); }
        // What the person has saved before learned ones: that is the one they would want back.
        let old = theirs.first().or(there.first()).copied();
        let mut new = Reflex { id: String::new(), words: vec![name], script: script.into(), gaps, language: Some(shape.language.into()), is_saved: true, made: time::now(), ..Reflex::default() };
        let Some(i) = old else { new.id = self.id_for(new.words.first().map_or("", String::as_str)); return Ok((self.add(new)?, None)); };
        let Some(k) = self.all.get(i) else { return no("it is gone") };
        let was = (k.reflex.clone(), k.disk.doc().clone());
        let ids: Vec<String> = there.iter().filter(|j| **j != i).filter_map(|j| self.all.get(*j)).map(|k| k.reflex.id.clone()).collect();
        let others: Vec<Json> = of(k.disk.doc(), "voiceTriggers").list().iter().filter(|w| !w.str().is_some_and(|w| self.is_called(w, &shape))).cloned().collect();
        let saved = if was.0.is_saved && others.iter().any(|w| !w.text().trim().is_empty()) {
            new.id = self.id_for(new.words.first().map_or("", String::as_str));
            let new = self.add(new)?;
            if let Err(t) = self.call(i, others) { let _ = self.remove(&new.id); return Err(t); }
            new
        } else { new.id = was.0.id.clone(); self.rewrite(i, new)? };
        // Learned ones by the same words would be another script for them, and then neither fits.
        for id in ids { let _ = self.remove(&id); }
        let old = was.0.clone();
        self.remember(was);
        Ok((saved, Some(old)))
    }
    fn is_called(&self, words: &str, shape: &Shape) -> bool {
        let Some((plain, _)) = gaps_in(&words.replace("{{", "{").replace("}}", "}")) else { return false };
        self.languages.iter().map(String::as_str).chain([shape.language]).any(|l| { let s = Shape::of(&plain, l, true); s.pieces == shape.pieces || s.squeezed.is_some() && s.squeezed == shape.squeezed })
    }
    /// The same routine with other words.
    fn call(&mut self, i: usize, words: Vec<Json>) -> Result<(), Trouble> {
        let Some(k) = self.all.get_mut(i) else { return Ok(()) };
        k.disk.change(|doc| { put(doc, "voiceTriggers", Json::List(words)); Ok(()) })?;
        let k = self.all.remove(i);
        self.take_in(k.disk, Some(i)).map(|_| ())
    }
    fn remember(&mut self, was: (Reflex, Json)) { if self.gone.len() >= 50 { self.gone.remove(0); } self.gone.push(was); }
    /// The name of its file: the words in small letters with "-" for spaces, as 0.17 has them.
    fn id_for(&self, words: &str) -> String {
        let words: String = words.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
        let base = files::name_for(&words, 60).replace(' ', "-");
        let base = if base.starts_with('_') { format!("routine{}", base.trim_start_matches('_').split('-').fold(String::new(), |a, p| if p.is_empty() { a } else { a + "-" + p })) } else { base };
        (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| !self.path(id).exists() && !self.all.iter().any(|k| k.reflex.id.eq_ignore_ascii_case(id))).unwrap_or(base)
    }
    fn path(&self, id: &str) -> PathBuf { self.folder.join(format!("{id}.json")) }
    fn add(&mut self, r: Reflex) -> Result<Reflex, Trouble> {
        let (mut disk, trouble) = Disk::open(self.path(&r.id), false, is_map);
        if let Some(t) = trouble { return Err(t); }
        disk.change(|doc| { put(doc, "name", r.id.as_str()); write(doc, &r); Ok(()) })?;
        self.take_in(disk, None)
    }
    /// The same file with something else in it.
    fn rewrite(&mut self, i: usize, r: Reflex) -> Result<Reflex, Trouble> {
        let Some(k) = self.all.get_mut(i) else { return Err("it is gone".into()) };
        k.disk.change(|doc| { doc.remove("steps"); doc.remove("Steps"); doc.remove("parameters"); doc.remove("Parameters"); write(doc, &r); Ok(()) })?;
        let k = self.all.remove(i);
        self.take_in(k.disk, Some(i))
    }
    fn take_in(&mut self, disk: Disk, at: Option<usize>) -> Result<Reflex, Trouble> {
        let Some((k, _)) = self.kept(disk) else { return Err("what was written cannot be read again".into()) };
        let r = k.reflex.clone();
        self.all.insert(at.unwrap_or(self.all.len()).min(self.all.len()), k);
        Ok(r)
    }

    /// Proven after it went well once. Gone after failing twice in a row, or at once when the person took it back or stopped it (`blamed`):
    /// only those that were learned. One the person has saved stays, and only its failures are counted.
    pub fn went(&mut self, id: &str, well: bool, blamed: bool) -> Result<(), Trouble> {
        let Some(k) = self.all.iter_mut().find(|k| k.reflex.id == id) else { return Ok(()) };
        let was = (k.reflex.on_trial, k.reflex.failed_in_a_row, k.reflex.used);
        let r = &mut k.reflex;
        if well && !blamed { r.went_well = r.went_well.saturating_add(1); r.failed_in_a_row = 0; r.on_trial = false; } else { r.failed_in_a_row = r.failed_in_a_row.saturating_add(1); }
        if !r.is_saved && (blamed || r.failed_in_a_row >= 2) { return self.remove(id).map(|_| ()); }
        r.used = time::now();
        // How often it went well is worth no writing each time: only what changes what is done with it, and once a day.
        if (r.on_trial, r.failed_in_a_row) == (was.0, was.1) && (0.0..time::DAY).contains(&(r.used - was.2)) { return Ok(()); }
        let r = r.clone();
        k.disk.change(|doc| { count(doc, &r); Ok(()) })
    }
    pub fn remove(&mut self, id: &str) -> Result<Option<Reflex>, Trouble> {
        let Some(i) = self.all.iter().position(|k| k.reflex.id == id) else { return Ok(None) };
        let mut k = self.all.remove(i);
        // What somebody has written in the file by hand comes back as well.
        let _ = k.disk.look_again();
        let gone = std::fs::remove_file(k.disk.path());
        let was = (k.reflex.clone(), k.disk.doc().clone());
        match gone {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                let why = format!("macros\\{id}.json could not be removed: {e}");
                // What failed or was taken back does not run again, whatever stands on the disk.
                if k.reflex.is_saved { self.all.insert(i, k); }
                Err(why)
            }
            _ => { self.remember(was.clone()); Ok(Some(was.0)) }
        }
    }
    /// Whether somebody who says these words, with something in their gaps, says this.
    fn is_heard(&self, s: &Shape, words: &str) -> bool {
        let Some((plain, _)) = gaps_in(&words.replace("{{", "{").replace("}}", "}")) else { return false };
        let h = Said::of(&plain.replace("{gap}", "zebra"), s.language);
        s.is_said(&h) || s.squeezed.as_ref().is_some_and(|q| is_named(q, &h, small(s.language))) || s.gaps() > 0 && s.fills(&h, &self.theirs).is_some()
    }
    /// As it stood. What the person has saved by the same words since then stays, and this one is said with "(earlier)" after them, or before them when a
    /// gap stands last and would take it in: two by the same words would do nothing, neither of them. What was only learned by those words makes way for what the person has saved, as it does when they save it.
    pub fn put_back(&mut self, r: Reflex) -> Result<Back, Trouble> {
        let stood = self.gone.iter().rposition(|(g, _)| *g == r);
        let mut doc = stood.and_then(|i| self.gone.get(i)).map_or_else(|| { let mut d = obj! { "name": r.id.as_str() }; write(&mut d, &r); d }, |(_, d)| d.clone());
        // Its own self, when that is still there: under fewer names, or put back already.
        let mine = self.all.iter().position(|k| k.reflex.made == r.made && k.reflex.script == r.script && (k.reflex.id == r.id || r.made > 0.0));
        let is_mine = |i: usize| Some(i) == mine;
        let shapes = |w: &str| -> Vec<Shape> { let w = w.replace("{{", "{").replace("}}", "}"); let Some((plain, _)) = gaps_in(&w) else { return Vec::new() }; r.language.iter().chain(self.languages.iter().filter(|_| r.language.is_none())).map(|l| Shape::of(&plain, l, r.is_saved)).collect() };
        // Those that go by the same words now: written alike, or each is said by the other's words, whatever language each is in.
        let by = |w: &str| -> Vec<usize> {
            let mine = shapes(w);
            self.all.iter().enumerate().filter(|(i, k)| !is_mine(*i) && (k.shapes.iter().any(|(s, _)| mine.iter().any(|m| s.is_like(m)))
                || k.shapes.iter().any(|(s, _)| self.is_heard(s, w)) && k.reflex.words.iter().any(|o| mine.iter().any(|m| self.is_heard(m, o))))).map(|(i, _)| i).collect()
        };
        let is_theirs = |i: &usize| self.all.get(*i).is_some_and(|k| k.reflex.is_saved || !r.is_saved);
        if !r.words.is_empty() && r.words.iter().all(|w| by(w).iter().any(|i| is_theirs(i) && self.all.get(*i).is_some_and(|k| k.reflex.script == r.script && k.reflex.gaps == r.gaps))) { return Ok(Back::There); }
        let mut beside = None;
        let words: Vec<String> = r.words.iter().map(|w| if !by(w).iter().any(is_theirs) { w.clone() } else { let n = earlier(w, usize::MAX, w.trim_end().ends_with('}') && !w.trim_start().starts_with('{'), |n| !by(n).is_empty()); beside.get_or_insert_with(|| n.clone()); n }).collect();
        if mine.and_then(|i| self.all.get(i)).is_some_and(|k| k.reflex.words == words) { return Ok(Back::There); }
        let learned: Vec<String> = words.iter().flat_map(|w| by(w)).filter(|i| !is_theirs(i)).filter_map(|i| self.all.get(i)).map(|k| k.reflex.id.clone()).collect();
        if words != r.words { put(&mut doc, "voiceTriggers", Json::from(words.as_slice())); }
        match mine {
            Some(i) => { let Some(k) = self.all.get_mut(i) else { return Ok(Back::There) }; k.disk.change(|d| { *d = doc; Ok(()) })?; let k = self.all.remove(i); self.take_in(k.disk, Some(i))?; }
            None => {
                let is_free = !r.id.is_empty() && !r.id.contains(['\\', '/', ':', '.']) && !self.path(&r.id).exists() && !self.all.iter().any(|k| k.reflex.id.eq_ignore_ascii_case(&r.id));
                let id = if is_free { r.id.clone() } else { self.id_for(words.first().map_or("", String::as_str)) };
                // 0.17 may have called it by its file alone, and that is another now.
                if id != r.id { put(&mut doc, "name", id.as_str()); put(&mut doc, "voiceTriggers", Json::from(words.as_slice())); }
                let (mut disk, trouble) = Disk::open(self.path(&id), false, is_map);
                if let Some(t) = trouble { return Err(t); }
                disk.change(|d| { *d = doc; Ok(()) })?;
                self.take_in(disk, None)?;
            }
        }
        if let Some(i) = stood { self.gone.remove(i); }
        for id in learned { let _ = self.remove(&id); }
        Ok(beside.map_or(Back::Whole, Back::Beside))
    }
}

/// A name the person gave, said without its spaces and accents, or with "run", "start" or "open" before it as 0.17 let them.
fn is_named(name: &str, said: &Said, small: &Small) -> bool {
    said.squeezed == name || small.runs.iter().any(|r| said.squeezed.strip_suffix(name).is_some_and(|before| !before.is_empty() && before == r))
}
