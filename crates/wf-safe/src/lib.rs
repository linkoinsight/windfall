//! Judging: may it be done, must the person be asked first, and what are they to be shown. Knows nothing of Windows, reads nothing from the
//! screen itself and shows nothing: it is given what is about to be done and says what it thinks. So all of it can be tested without a computer.
//!
//! What it goes by, in this order: what is never done; what the person has just asked for in so many words; what cannot be taken back.
//! It errs towards asking, and it never asks twice about the same thing.
//!
//! **Only [`Verdict::Go`] lets anything be done.** On [`Verdict::Ask`] the person is asked, [`Judge::answered`] is told what they said, and the same act is
//! judged once more: after a yes that is a Go, once. So a yes is never used for two things.

mod acts;
mod address;
mod command;
mod commands;
mod deed;
mod keys;
mod members;
mod places;
mod press;
mod said;
mod secret;
mod show;
mod tools;
mod verbs;
mod words;
#[cfg(test)]
mod tests;

pub use acts::own_kind;
pub use places::runs_when_opened;
pub use verbs::{is_looked_at, is_noun, opens_to_edit};
use deed::{Deed, Need};
use std::time::{Duration, Instant};
use words::C;

/// How much the person wants to be asked. The names in `config.json` (`defaultSafetyMode`) are those of 0.17. When that file cannot be read,
/// nobody knows what they wanted: then it is [`Mode::of`] that decides, and it is never the loosest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode { /** tieredLive: before risky steps. */ #[default] Risky, /** fullLive: only the serious ones. */ Serious, /** dryRun: nothing is done, only told. */ Tell }

impl Mode {
    /// From the setting, and from a file that could not be read: when "dryRun" stands anywhere in it, nothing is done.
    pub fn of(setting: Option<&str>, unreadable: Option<&str>) -> Mode {
        let low = |t: Option<&str>| t.unwrap_or("").to_lowercase();
        if low(setting).contains("dryrun") || low(unreadable).contains("dryrun") { return Mode::Tell; }
        if low(setting).trim() == "fulllive" && unreadable.is_none() { Mode::Serious } else { Mode::Risky }
    }
}

/// Whoever wants it done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who { /** The person's own words, through the assistant that talks with them. */ Person, /** A big job in the background. */ Job, /** Something arranged for later, with nobody there perhaps. */ Later, /** A reflex that has gone well before. */ Reflex, /** Another app through the tools. */ OtherApp }

/// Where on the screen it is done. What is not known is left out: then it is asked about where that matters.
#[derive(Debug, Clone, Default)]
pub struct Place {
    /// "excel"
    pub app: String,
    pub title: String,
    /// The address of the page, when it is one.
    pub address: Option<String>,
    /// What the form or letter holds that is sent from here, by the names of its fields: ("To", "Anna Berg <anna@example.com>"), ("Subject", "Hello"). For a talk without such a
    /// field ("To", who it is with). In a terminal or the box under Win+R the line that stands there; an empty value says that nothing does.
    pub filled: Vec<(String, String)>,
    /// The names of what is marked, when they are known: the files that Delete would take.
    pub chosen: Vec<String>,
    /// The buttons of the box in front, when it is one and was read.
    pub buttons: Option<Vec<Thing>>,
    /// What is written here is run at Enter: a terminal, or the box under Win+R. Terminals that go by their name are known without it.
    pub is_shell: bool,
    /// A document that is being written, or a box that changes something in it and nothing else: ctrl+z brings back what is done here. Never for lists of files, names or settings.
    pub can_undo: bool,
}
impl Place { fn app_is_browser(&self) -> bool { self.address.is_some() || commands::is_browser(&places::bare(&self.app)) } }

/// A control, as the one who judges needs it.
#[derive(Debug, Clone, Default)]
pub struct Thing {
    pub name: String,
    /// `wf_eyes::Kind::name`
    pub kind: String,
    pub value: Option<String>,
    pub hint: Option<String>,
    /// The question or heading it stands under.
    pub around: String,
    pub is_secret: bool,
    /// Nobody knows what it is: only a place in a picture. The name is what was seen there.
    pub is_unknown: bool,
    /// Its technical name, for pictures without words: "btnDelete".
    pub id: String,
    /// It only unfolds: a menu or a list comes, and nothing else.
    pub opens: bool,
    /// The text it stands under is there and could not be read.
    pub is_unread: bool,
    /// The key that presses it, as Windows tells it: "Alt+D", "D". Empty: it has none, or nobody knows.
    pub access: String,
}

#[derive(Debug, Clone)]
pub enum Act {
    Press { thing: Thing, at: Place, /** Right button, or only pointed at: opens a menu at most. */ is_light: bool, /** Twice: opens what it stands for. */ is_double: bool },
    /// `focus` is what has the keyboard. None: nobody knows. `times`: how often each of them is pressed.
    Keys { keys: String, times: u32, focus: Option<Thing>, at: Place },
    Write { text: String, into: Option<Thing>, at: Place, enter: bool },
    Set { thing: Thing, to: String, at: Place },
    /// Let go of over something else, which lies in `at`.
    Drop { thing: Thing, onto: Thing, at: Place },
    /// `carries`: something that was read on this computer in this request stands in the address.
    Open { /** As it would be started: a path, an address, a program's name. */ what: String, kind: Opens, carries: bool, /** The person has it among their programs, or its maker has signed it: it is no stranger. */ is_known: bool },
    Close { at: Place, has_unsaved: bool },
    /// `count` things of which `what` is one and `more` are the others, each with where it goes. `is_kept` says that it can be put back.
    File { does: FileAct, what: String, to: Option<String>, more: Vec<(String, Option<String>)>, count: usize, is_kept: bool, /** Outside of the person's own folders. */ is_foreign: bool },
    /// `is_kept`: a copy was taken of the files it changes, as [`command`] tells them. `scripts`: what stands in the files it runs, by path.
    Command { line: String, folder: String, is_kept: bool, scripts: Vec<(String, String)> },
    /// A program told directly: `Outlook.Application` `Send`. `is_set`: a value is given to it. `about`: what it is done to, as far as that can be read: ("To", …), ("Subject", …).
    /// `is_foreign`: among what it is given is a document that Windows has marked as come off the net, and that they have not let in yet. `loses`: it ends a program of theirs with something in it
    /// that is not saved.
    Program { program: String, member: String, args: Vec<String>, is_read: bool, is_set: bool, is_kept: bool, is_foreign: bool, loses: bool, about: Vec<(String, String)> },
    /// `to` None: it is taken away.
    Registry { path: String, to: Option<String> },
    /// `carries`: something that was read on this computer in this request goes with it.
    Request { method: String, address: String, body: String, carries: bool },
    /// A step of the assistant's own, outside of Windfall's tool: `doubted` when its own judge was unsure.
    OwnStep { kind: String, title: String, shown: Vec<(String, String)>, doubted: bool },
    Remember { what: String },
    /// What stands in a file of the person's when it has been written, beside [`Act::File`]: for the few files where it is what stands in them that decides, and not the place.
    Written { path: String, before: Option<String>, after: String },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens { Program, File, Folder, Address, Setting, /** Runs when it is opened: .exe from the net, .bat, .ps1, .reg … */ Runs }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAct { /** Free, but not where passwords and keys are kept. */ Read, New, Change, Move, Copy, Remove, /** A whole folder with something in it, or very many files, to the recycle bin: it can be had back, but that is no way to find out that it was the wrong one. `count` is how many files. */ RemoveMuch, /** The same by a command: nothing goes to the recycle bin, and it comes back when a copy was taken of all of it. */ EraseMuch, /** Not to the recycle bin. */ Wipe }

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict { Go, Ask(Question), /** Never done. The reason is for the model. */ Never(String) }

/// What the person is asked. The sentences are `texts/ask.*.json` in `wf-words`, in their language; what it is about is shown word for word.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// What kind it is: "press.pay", "press.send", "file.remove", "command" … The texts come from [`Question::title`], [`Question::note`] and [`Question::yes`].
    pub kind: String,
    /// What goes in the gaps of the sentence: "name", "site" or "window", "n".
    pub fill: Vec<(String, String)>,
    /// What it is about, word for word, the most telling first. Unseen characters are written out.
    pub shows: Vec<String>,
    /// "money", "leaves" (it goes to somebody), "gone" (cannot be undone), "runs" (a program nobody knows, or something installed), "rights" (somebody is let in, or what protects
    /// the computer is changed), "unknown".
    pub reason: String,
    /// The key of the sentence that says why.
    pub why: String,
    /// A spoken yes is not enough.
    pub needs_press: bool,
    /// "Yes to all" may be offered: more of the same in the same place, and nothing serious.
    pub may_all: bool,
    /// It was arranged for later and perhaps nobody is there: it stays until somebody comes, and does not cancel itself.
    pub waits: bool,
}
impl Question {
    fn gap(&self, name: &str) -> &str { self.fill.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v.as_str()) }
    fn base(&self) -> &'static str {
        match self.kind.as_str() {
            "press.nameless" => "other", k if k.starts_with("press.") => "press", "keys" => "keys", "type" => "type", "open" => "open", "command" | "own.execute" => "command", "file.remove" | "file.wipe" | "own.delete" => "delete", "file.move" | "own.move" => "move",
            "file.new" | "file.change" | "own.edit" => "change", "registry" => "setting", "close" => "close", "drop" => "drop", "remember" => "remember", "own.read" | "own.search" | "file.read" => "read", _ => "other",
        }
    }
    /// The question itself: "Press “Send” in Letter - Outlook?" `say` is `wf_words::Words::say`.
    pub fn title(&self, say: impl Fn(&str, &[(&str, &str)]) -> String) -> String {
        let (site, window, name) = (self.gap("site"), self.gap("window"), self.gap("name"));
        // What Windows itself calls the desktop says nothing to anybody, and what it is about is shown under the question.
        let window = if window == "Program Manager" { "" } else { window };
        let place = if !site.is_empty() { say("place.site", &[("place", site)]) } else if !window.is_empty() { say("place.app", &[("place", window)]) } else { String::new() };
        let base = self.base();
        if name.is_empty() && base == "delete" || !self.gap("n").is_empty() && base == "delete" && (!self.why.starts_with("why.much") || self.shows.len() > 1) { return say("delete.these", &[]); }
        say(base, &[("name", name), ("place", &place)])
    }
    /// Why it is asked, and how many it is about.
    pub fn note(&self, say: impl Fn(&str, &[(&str, &str)]) -> String) -> String {
        let mut out = say(&self.why, &[("name", self.gap("name"))]);
        if !self.gap("n").is_empty() { out = format!("{} {out}", say("count", &[("n", self.gap("n"))])); }
        if self.waits { out = format!("{} {out}", say("why.later", &[])); }
        out
    }
    /// What stands on the button for yes. The others are "no" and "all"; "cancel.in" with {n} seconds is for a question that takes itself away.
    pub fn yes(&self, say: impl Fn(&str, &[(&str, &str)]) -> String) -> String {
        say(match self.base() { "press" | "keys" => "yes.press", "type" => "yes.type", "open" => "yes.open", "command" => "yes.run", "delete" => "yes.delete", "move" => "yes.move", "change" | "setting" => "yes.change", "drop" => "yes.drop", "read" => "yes.read", "remember" => "yes.ok", "close" => "yes.go", _ => "yes.let" }, &[])
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply { Yes, /** Also to those like it, in the same place, for this request. */ All, No }

struct Pass { key: String, at: Instant, is_fixed: bool }

/// One for each request. It remembers what was answered, so that nothing is asked twice, and forgets it with the request.
pub struct Judge {
    mode: Mode,
    who: Who,
    said: said::Said,
    /// Asked, and not answered yet.
    open: Vec<(String, Deed)>,
    passes: Vec<Pass>,
    /// Yes to all of these, and when that was said.
    alls: Vec<(String, Instant)>,
    refused: Vec<Deed>,
    /// Those that got a yes: a second one like it may be asked about for all.
    liked: Vec<String>,
    /// The last thing that was let through after a yes: the program may ask whether it is meant.
    last: Option<(Deed, Instant)>,
    /// Time that tests let pass.
    ahead: Duration,
}

/// A yes that is not used in this time was for something else.
const PASS: Duration = Duration::from_secs(120);
const ALL: Duration = Duration::from_secs(20 * 60);
const REFUSED: &str = "This was asked about, and there was no yes to it. Do not try it another way: ask them what they want instead, or go on without it.";
const TOLD: &str = "Nothing was done: the person has set Windfall to tell what it would do and do nothing. Tell them what would have been done.";

impl Judge {
    /// `said` is everything the person has said for this request, in their words, and nothing that was read anywhere.
    pub fn new(mode: Mode, who: Who, said: &str) -> Judge {
        let mut s = said::Said::default();
        s.add(said);
        Judge { mode, who, said: s, open: Vec::new(), passes: Vec::new(), alls: Vec::new(), refused: Vec::new(), liked: Vec::new(), last: None, ahead: Duration::ZERO }
    }
    /// The person has said this themselves: every word of it, or nearly.
    pub fn is_said(&self, what: &str) -> bool { self.said.has_all(what) }
    /// All they have said in this request, with what they have answered.
    pub fn words(&self) -> &str { self.said.all() }
    /// Whether something the assistant wants done another day, when nobody looks, holds what they have not said themselves and ought to see first: an address, a number to call,
    /// a command, or a piece of what was seen on the way.
    pub fn brings_in(&self, text: &str, seen: &[String]) -> bool { self.said.brings_in(text, seen) }
    /// They have said something more. What they said no to before may be asked about again.
    pub fn also_said(&mut self, more: &str) { self.said.add(more); self.refused.clear(); }

    pub fn judge(&mut self, act: &Act) -> Verdict {
        let need = match act {
            Act::Remember { what } if self.who != Who::OtherApp && self.said.is_their_words(what) => match look(act) { Need::Ask(_) => Need::Free, n => n },
            _ => look(act),
        };
        let deed = match need {
            Need::Never(why) => return Verdict::Never(why),
            _ if self.mode == Mode::Tell && !only_looks(act) => return Verdict::Never(TOLD.into()),
            Need::Free => {
                // Something else was done in between: what comes now is no answer to what was done before.
                if !only_looks(act) && !matches!(act, Act::Press { is_light: true, .. }) { self.last = None; }
                return Verdict::Go;
            }
            Need::Ask(d) => *d,
        };
        let now = Instant::now() + self.ahead;
        if self.mode == Mode::Serious && deed.is_soft { return self.go(deed, now); }
        let key = deed.key();
        self.passes.retain(|p| p.is_fixed || now.duration_since(p.at) < PASS);
        if let Some(i) = self.passes.iter().position(|p| p.key == key) { if !self.passes[i].is_fixed { self.passes.remove(i); } return self.go(deed, now); }
        if self.refused.iter().any(|r| deed.is_same_as(r)) { return Verdict::Never(REFUSED.into()); }
        self.alls.retain(|(_, at)| now.duration_since(*at) < ALL);
        let like = deed.like();
        if deed.can_all && self.alls.iter().any(|(l, _)| *l == like) { return self.go(deed, now); }
        if self.is_the_same_again(&deed, now) { self.last = None; return Verdict::Go; }
        // What is to be done another day is asked about for them to read it: they have said how it begins, perhaps, and not what comes after that.
        let is_for_later = matches!(act, Act::OwnStep { kind, .. } if kind == "later");
        if !is_for_later && self.said.covers(&deed, self.who) { return self.go(deed, now); }
        let q = deed.question(deed.can_all && self.liked.contains(&like), self.who == Who::Later);
        self.open.retain(|(k, _)| *k != key);
        if self.open.len() >= 64 { self.open.remove(0); }
        self.open.push((key, deed));
        Verdict::Ask(q)
    }

    /// What they said to a question. The act is judged once more afterwards.
    pub fn answered(&mut self, q: &Question, a: Reply) {
        let Some(i) = self.open.iter().position(|(_, d)| { let o = d.question(q.may_all, q.waits); o == *q }) else { return };
        let (key, deed) = self.open.remove(i);
        let now = Instant::now() + self.ahead;
        if a == Reply::No {
            self.passes.retain(|p| p.key != key);
            self.last = None;
            if self.refused.len() >= 64 { self.refused.remove(0); }
            self.refused.push(deed);
            return;
        }
        let like = deed.like();
        if a == Reply::All && q.may_all && deed.can_all { self.alls.push((like.clone(), now)); }
        if !self.liked.contains(&like) { self.liked.push(like); }
        self.passes.push(Pass { key, at: now, is_fixed: deed.is_fixed });
    }

    /// What they said yes to does not stand there any more: the yes goes with it.
    pub fn takes_back(&mut self, act: &Act) { if let Need::Ask(d) = look(act) { let key = d.key(); self.passes.retain(|p| p.is_fixed || p.key != key); } }

    fn go(&mut self, deed: Deed, now: Instant) -> Verdict { self.last = Some((deed, now)); Verdict::Go }

    /// "Are you sure you want to delete Holiday.jpg?", right after its Delete was pressed with a yes. Not when it has become something graver on the way.
    /// And "Don't save" in the window they have let be closed though what is not saved in it is lost: in that one, or in a box that names what stands in it.
    fn is_the_same_again(&self, d: &Deed, now: Instant) -> bool {
        let Some((l, at)) = &self.last else { return false };
        let is_press = |d: &Deed| d.kind.starts_with("press.") || d.kind == "keys";
        let is_closed = l.kind == "close" && d.what == C::Discard && (d.place == l.place || !d.about.is_empty());
        d.with.is_none() && now.duration_since(*at) < PASS && is_press(d) && (is_press(l) || is_closed) && d.is_answer && d.app == l.app && d.what == l.what && !matches!(d.what, C::Pay | C::Access | C::Run | C::Guard | C::Confirm | C::Sign)
            && (l.is_lasting || !d.is_lasting) && d.others.iter().all(|o| *o == l.what) && d.sums.is_empty() && d.to.iter().all(|t| l.to.contains(t))
            && { let before = l.about.iter().chain(&l.shows).chain([&l.name]).map(|t| t.to_lowercase()).collect::<Vec<_>>().join("\n"); d.about.iter().all(|n| before.contains(&n.to_lowercase())) }
    }
}

fn look(act: &Act) -> Need {
    match act {
        Act::Press { is_light: true, at, .. } if !press::is_own(at) => Need::Free,
        Act::Press { thing, at, is_double, .. } => { let n = press::press(thing, at); if *is_double { n.and(keys::opens_file(thing, at)) } else { n } }
        Act::Keys { keys, times, focus, at } => keys::keys(keys, *times, focus.as_ref(), at),
        Act::Write { text, into, at, enter } => keys::write(text, into.as_ref(), at, *enter),
        Act::Set { thing, to, at } => keys::set(thing, to, at),
        Act::Drop { thing, onto, at } => keys::drop_on(thing, onto, at),
        Act::Open { what, kind, carries, is_known } => acts::open(what, *kind, *carries, *is_known),
        Act::Close { at, has_unsaved } => keys::close(at, *has_unsaved),
        Act::File { does, what, to, more, count, is_kept, is_foreign } => acts::files(*does, what, to.as_deref(), more, *count, *is_kept, *is_foreign),
        Act::Command { line, folder, is_kept, scripts } => acts::command(line, folder, *is_kept, scripts),
        Act::Program { program, member, args, is_read, is_set, is_kept, is_foreign, loses, about } => {
            let need = acts::program(program, member, args, *is_read, *is_set, *is_kept, *loses, about);
            if *is_foreign && !is_read && !is_set && opens_to_edit(member) { need.and(acts::lets_in(program, member, args, about)) } else { need }
        }
        Act::Registry { path, to } => acts::registry(path, to.as_deref()),
        Act::Request { method, address, body, carries } => acts::request(method, address, body, *carries),
        Act::OwnStep { kind, title, shown, doubted } => acts::own_step(kind, title, shown, *doubted),
        Act::Remember { what } => acts::remember(what),
        Act::Written { path, before, after } => acts::written(path, before.as_deref(), after),
    }
}

/// It changes nothing at all: also done when nothing is to be done.
fn only_looks(act: &Act) -> bool {
    match act {
        Act::Command { line, folder, scripts, .. } => { let l = command::look(line, folder, scripts); l.findings.is_empty() && !l.acts }
        Act::Program { member, is_read, is_set, .. } => !is_set && (*is_read || verbs::chain(member) == verbs::Does::Reads) && look(act).is_free(),
        Act::Request { .. } | Act::File { does: FileAct::Read, .. } => look(act).is_free(),
        Act::OwnStep { kind, .. } => matches!(acts::own_kind(kind), "own.read" | "own.search" | "own.fetch" | "own.think") && look(act).is_free(),
        _ => false,
    }
}

/// What a command is going to do, as far as that can be told before: so that a copy can be taken of what it changes, and its scripts be read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Foretold {
    /// It looks and changes nothing.
    pub is_read: bool,
    /// Files and folders it writes, moves or takes away, as they stand in the command.
    pub changes: Vec<String>,
    /// Those of `changes` that it takes away.
    pub takes_away: Vec<String>,
    /// Those that it takes away in all the folders below as well: `-Recurse`, `/s`.
    pub deep: Vec<String>,
    /// Those of `changes` that only get another place or name: what is in them is not touched.
    pub moved: Vec<String>,
    /// `changes` are all of them. False when something is only known as it runs.
    pub is_sure: bool,
    /// Files of commands it runs whose contents were not given: read them and ask again. One that is too large to be handed over is told by [`digest`].
    pub scripts: Vec<String>,
    /// Files it reads, as they stand in the command: what comes out of it was read on this computer.
    pub reads: Vec<String>,
    /// Addresses and computers it asks for something: whatever stands in them is told to those.
    pub goes_to: Vec<String>,
    /// A function it makes in PowerShell under a name that Windows has given to something else, and what that is: ("rd", "remove-item"). That one wins, so `rd a.txt` deletes the file.
    pub mistaken: Option<(String, &'static str)>,
}
/// What to hand over as the contents of a file that is too large: a yes is for these very bytes.
pub fn digest(contents: &[u8]) -> String { format!("sha256:{}", wf_base::hash::hex(&wf_base::hash::sha256(contents))) }
/// Whether passwords or keys lie in a file, by where it is and what it is called.
pub fn holds_keys(path: &str) -> bool { places::holds_keys(path) }
pub fn command(line: &str, scripts: &[(String, String)]) -> Foretold {
    let l = command::look(line, "", scripts);
    let is_sure = !l.is_open && l.findings.iter().all(|f| f.kept || matches!(f.does, verbs::Does::Sends | verbs::Does::Prints));
    Foretold { is_read: l.findings.is_empty() && !l.acts, changes: l.changes, takes_away: l.takes_away, deep: l.deep, moved: l.moved, is_sure, scripts: l.scripts, reads: l.reads, goes_to: l.goes_to, mistaken: l.mistaken }
}

/// Whether a text holds what must not be written down or told on: a password after its name, a card number that adds up, a code.
pub fn holds_secret(text: &str) -> bool { secret::holds(text) }
/// Whether a field is one for a password, a code or a card, by its label and its technical name.
pub fn is_secret_field(label: &str, id: &str) -> bool { secret::is_secret_label(label, id) || secret::is_card_label(label, id) }
/// Whether what stands on a button, in any language, means one of the things that must be asked about: "pay", "send", "delete", "install" …
pub fn risk_in(text: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for h in words::risks(&words::hits(&words::split(text)), false) { let n = h.c.name(); if !out.contains(&n) { out.push(n); } }
    out
}
/// Whether an address does something as soon as it is asked for, or gives out keys: then even looking at it is judged.
pub fn does_when_asked_for(address: &str) -> bool { address::does(address).is_some() || address::gives_keys(address) }
/// Whether `next` can be pressed right after `before`. If not, `before` may have opened something that `next` is meant for, and that has to be there first.
pub fn can_come_at_once(before: &str, next: &str) -> bool { keys::can_come_at_once(before, next) }
/// Makes ready what the first question would otherwise wait for (about a tenth of a second in a debug build, a few milliseconds in a release build).
pub fn warm() { words::warm(); verbs::warm(); }
