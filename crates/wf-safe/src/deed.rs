//! What is about to be done, once it is clear that somebody has to be asked: all that the question, the answer and the next question need to know.

use crate::words::{self, C, Hit};
use crate::{Place, Question, places, show};

pub(crate) enum Need { Free, Never(String), Ask(Box<Deed>) }
impl Need {
    /// The graver of two.
    pub fn or(self, o: Need) -> Need {
        let weight = |n: &Need| match n { Need::Free => 0, Need::Ask(d) => 100 - d.what as u8 as i32, Need::Never(_) => 1000 };
        if weight(&o) > weight(&self) { o } else { self }
    }
    /// Both happen, or nobody can tell which: a yes to the graver has to be one to the other too, and they cannot have meant only one of them.
    pub fn and(self, o: Need) -> Need {
        match (self, o) {
            (Need::Ask(a), Need::Ask(b)) if a.key() != b.key() => {
                let (mut most, least) = if (b.what as u8) < a.what as u8 { (b, a) } else { (a, b) };
                most.is_soft &= least.is_soft;
                most.is_fixed &= least.is_fixed;
                most.can_all = false;
                most.with = if least.cause == Cause::Leaves { least.with.or(Some(least.cause)) } else { Some(least.cause) };
                most.tied = format!("{}\n{}", most.tied, least.key());
                for s in std::iter::once(&least.name).chain(&least.shows).take(8) { if !s.trim().is_empty() && !most.shows.contains(s) && *s != most.name && !crate::secret::holds(s) { most.shows.push(s.clone()); } }
                Need::Ask(most)
            }
            (a, b) => a.or(b),
        }
    }
    pub fn is_free(&self) -> bool { matches!(self, Need::Free) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause { Money, Leaves, Gone, Runs, Rights, Unknown }
impl Cause {
    pub fn name(self) -> &'static str { match self { Cause::Money => "money", Cause::Leaves => "leaves", Cause::Gone => "gone", Cause::Runs => "runs", Cause::Rights => "rights", Cause::Unknown => "unknown" } }
    pub fn of(c: C) -> Cause {
        match c {
            C::Pay => Cause::Money, C::Send | C::Post | C::Sign | C::Print => Cause::Leaves, C::Run | C::Install => Cause::Runs, C::Access | C::Guard => Cause::Rights, C::Confirm => Cause::Unknown, _ => Cause::Gone,
        }
    }
}
/// The sentence that says why, for what a press does.
fn why_of(c: C) -> &'static str {
    match c {
        C::Pay => "why.money", C::Send | C::Post => "why.sends", C::Sign => "why.commits", C::Run => "why.unknown_program", C::Install => "why.installs", C::Uninstall => "why.uninstall", C::Access => "why.access", C::Guard => "why.guard", C::Off => "why.off", C::Format => "why.formats",
        C::Discard => "why.unsaved", C::Over => "why.overwrites", C::Confirm => "why.unsure", C::Print => "why.prints", _ => "why.lost",
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Deed {
    pub what: C,
    /// "press.pay", "command" …
    pub kind: String,
    pub cause: Cause,
    pub why: &'static str,
    /// What the sentence is about: the label, the keys, the file.
    pub name: String,
    pub shows: Vec<String>,
    /// The things it is done to, as far as they are known.
    pub about: Vec<String>,
    pub to: Vec<String>,
    pub sums: Vec<String>,
    pub app: String,
    /// The page or the window, without counts.
    pub place: String,
    /// How the place is told: the site, or the window.
    pub site: Option<String>,
    pub window: Option<String>,
    pub count: usize,
    /// All of them, when they are several: a yes is for these and no others.
    pub is_many: Option<String>,
    /// What the yes is bound to besides the words of the question: the files that are run, to the last sign.
    pub tied: String,
    /// All of what it does is known, and doing it twice does no more than once: a yes holds for the request.
    pub is_fixed: bool,
    /// Without a way back: not into a recycle bin.
    pub is_lasting: bool,
    /// It stands under a question.
    pub is_answer: bool,
    /// What else the text around it is about.
    pub others: Vec<C>,
    /// Goes without a question when only what is serious is asked about.
    pub is_soft: bool,
    /// Yes to all may be offered for more of the same.
    pub can_all: bool,
    /// Something else happens with it, for this reason.
    pub with: Option<Cause>,
}

impl Deed {
    pub fn new(what: C, kind: impl Into<String>, name: &str) -> Deed {
        Deed {
            what, kind: kind.into(), cause: Cause::of(what), why: why_of(what), name: name.to_string(), shows: Vec::new(), about: Vec::new(), to: Vec::new(), sums: Vec::new(), app: String::new(), place: String::new(), site: None, window: None, count: 1, is_many: None, tied: String::new(),
            is_fixed: false, is_lasting: true, is_answer: false, others: Vec::new(), is_soft: matches!(what, C::Send | C::Post | C::Confirm | C::Print), can_all: matches!(what, C::Delete | C::Over | C::Send | C::Post | C::Print), with: None,
        }
    }
    pub fn why(mut self, why: &'static str) -> Deed { self.why = why; self }
    pub fn at(mut self, at: &Place) -> Deed {
        self.app = places::bare(&at.app);
        self.site = at.address.as_deref().and_then(host);
        self.place = self.site.clone().unwrap_or_else(|| without_counts(&at.title));
        if self.site.is_none() { self.window = Some(if at.title.trim().is_empty() { at.app.clone() } else { at.title.clone() }).filter(|w| !w.trim().is_empty()); }
        for (field, value) in &at.filled {
            if value.trim().is_empty() || self.shows.len() > 8 || crate::secret::is_secret_label(field, "") || crate::secret::is_card_label(field, "") { continue; }
            self.shows.push(format!("{}: {value}", field.trim().trim_end_matches(':')));
            if is_recipient(field) { self.to.extend(value.split([';', ',']).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())); }
        }
        self
    }
    pub fn show(mut self, text: &str) -> Deed { if !text.trim().is_empty() && !self.shows.iter().any(|s| s == text) { self.shows.push(text.to_string()); } self }
    pub fn ask(self) -> Need { Need::Ask(Box::new(self)) }

    /// Two that are asked with the same words are the same.
    pub fn key(&self) -> String { format!("{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}", self.kind, self.name, self.app, self.place, self.count, self.shows.join("\n"), self.is_many.as_deref().unwrap_or(""), self.tied) }
    /// More of the same in the same place.
    pub fn like(&self) -> String { format!("{}\n{}\n{}\n{}\n{}", self.kind, wf_base::text::plain_name(if self.kind.starts_with("press") || self.kind == "type" { &self.name } else { "" }), self.app, self.place, self.to.join("\n")) }

    /// Whether this is what was said no to, by whichever way: the same thing done, to the same things or in the same program.
    pub fn is_same_as(&self, no: &Deed) -> bool {
        let family = |c: C| match c { C::Post => C::Send, C::Empty | C::Over | C::Discard | C::Format | C::Reset | C::Uninstall | C::End => C::Delete, C::Install => C::Run, C::Guard => C::Access, c => c };
        if self.key() == no.key() { return true; }
        if family(self.what) != family(no.what) || self.what == C::Confirm { return false; }
        let names = |d: &Deed| -> Vec<Vec<String>> { d.to.iter().chain(&d.about).map(|n| words::split(n.rsplit(['\\', '/']).next().unwrap_or(n))).filter(|n| !n.is_empty()).collect() };
        // Whole words: "0.jpg" is no part of "10.jpg", and "Anna Berg" is one of "Anna Berg <anna@example.com>".
        let holds = |a: &[String], b: &[String]| b.iter().map(|w| w.chars().count()).sum::<usize>() >= 4 && a.windows(b.len()).any(|w| w == b);
        let (a, b) = (names(self), names(no));
        if !a.is_empty() && !b.is_empty() { return a.iter().any(|x| b.iter().any(|y| x == y || holds(x, y) || holds(y, x))); }
        !self.app.is_empty() && self.app == no.app && (self.place == no.place || self.kind.split('.').next() != no.kind.split('.').next())
    }

    pub fn question(&self, may_all: bool, waits: bool) -> Question {
        let mut fill = vec![("name".to_string(), show::line(&wf_base::text::cut(&self.name, 160)))];
        if let Some(s) = &self.site { fill.push(("site".into(), show::line(s))); } else if let Some(w) = &self.window { fill.push(("window".into(), show::line(&wf_base::text::cut(w, 60)))); }
        if self.count > 1 { fill.push(("n".into(), self.count.to_string())); }
        Question {
            kind: self.kind.clone(), fill, why: self.why.to_string(), reason: self.cause.name().to_string(), waits, may_all, needs_press: !matches!(self.cause, Cause::Leaves) && !(self.what == C::Confirm && self.is_soft) || self.with.is_some_and(|c| c != Cause::Leaves),
            shows: self.shows.iter().map(|s| show::whole(s, matches!(self.kind.as_str(), "command" | "own.execute" | "type" | "request"))).filter(|s| !s.is_empty()).collect(),
        }
    }
}

/// A field for who gets it: "To", "Cc", "Till", "Recipient".
pub(crate) fn is_recipient(field: &str) -> bool { let w = words::split(field); words::has(&words::hits(&w), C::To) }

/// "https://shop.example/a?b" as "shop.example".
pub(crate) fn host(address: &str) -> Option<String> {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    // What stands before an @ is only there to look like the site.
    let host = host.rsplit('@').next().unwrap_or(host).to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (!host.is_empty() && host.contains(|c: char| c.is_alphanumeric())).then(|| host.to_string())
}
/// "(3) Inbox - Mail" and "(4) Inbox - Mail" are one place.
pub(crate) fn without_counts(title: &str) -> String { title.to_lowercase().chars().filter(|c| !c.is_ascii_digit() && !matches!(c, '(' | ')' | '*' | '%')).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") }

/// A text, and what is known in it.
pub(crate) struct Read { pub words: Vec<String>, pub hits: Vec<Hit> }
impl Read {
    pub fn of(text: &str) -> Read { let words = words::split(text); let hits = words::hits(&words); Read { words, hits } }
    pub fn has(&self, c: C) -> bool { words::has(&self.hits, c) }
    pub fn risks(&self, loose: bool) -> Vec<Hit> { words::risks(&self.hits, loose) }
    /// All of its words are of these kinds.
    pub fn is_only(&self, by: impl Fn(C) -> bool) -> bool { !self.words.is_empty() && words::covered(&self.hits, self.words.len(), |h| !h.loose && by(h.c)) == self.words.len() }
}

/// What a text gives a name to: what stands in quotes, and files.
pub(crate) fn names_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |n: &str| { let n = n.trim().trim_matches(['.', ',', '?', '!', ':', ';', '(', ')']); if !n.is_empty() && n.chars().count() <= 200 && !out.iter().any(|o| o == n) { out.push(n.to_string()); } };
    for (open, close) in [('“', '”'), ('"', '"'), ('«', '»'), ('„', '“'), ('”', '”'), ('‘', '’'), ('»', '«')] {
        let mut rest = text;
        while let Some((_, after)) = rest.split_once(open) { let Some((name, left)) = after.split_once(close) else { break }; add(name); rest = left; }
    }
    for w in text.split_whitespace() {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some((name, end)) = w.rsplit_once('.') && !name.is_empty() && (1..=5).contains(&end.len()) && end.chars().all(|c| c.is_ascii_alphanumeric()) && end.contains(|c: char| c.is_ascii_alphabetic()) && name.contains(|c: char| c.is_alphanumeric()) { add(w); }
    }
    out
}
