//! What the person has asked for in so many words: "send it to Anna" is a yes to one Send to Anna, and to nothing else. Only their own words come here,
//! never a text from the screen, a page or a file. When there is any doubt what they meant, they are asked.

use crate::Who;
use crate::deed::{Deed, Read};
use crate::words::{self, C, Hit};
use std::collections::HashSet;

struct Sentence {
    text: String,
    words: Vec<String>,
    /// For each word: what it was written as, whether it stood in quotes, and whether a comma or the like followed.
    raw: Vec<(String, bool, bool)>,
    hits: Vec<Hit>,
    asks: bool,
}
#[derive(Default)]
pub(crate) struct Said { all: String, sentences: Vec<Sentence>, /** What each sentence has been used for. */ spent: HashSet<(usize, u8, String)> }

const AND: &[&str] = &["and", "och", "og", "ja", "und", "en", "et", "y", "e", "i", "a", "és", "in", "и", "і", "й", "та", "και", "un", "ir", "u", "și", "u", "plus"];

impl Said {
    pub fn add(&mut self, text: &str) {
        if !self.all.is_empty() { self.all.push('\n'); }
        self.all.push_str(text);
        for line in text.lines() {
            let mut now: Vec<&str> = Vec::new();
            for w in line.split_whitespace() { now.push(w); if w.ends_with(['.', '!', '?', ';', '…']) { self.sentence(&std::mem::take(&mut now)); } }
            self.sentence(&now);
        }
        // Somebody who says very much says nothing that can be taken so exactly.
        self.sentences.truncate(400);
    }
    fn sentence(&mut self, tokens: &[&str]) {
        if tokens.is_empty() { return; }
        let (mut words, mut raw) = (Vec::new(), Vec::new());
        let mut quoted = false;
        for t in tokens {
            let opens = t.starts_with(['"', '“', '”', '«', '„', '»']);
            let closes = t.trim_end_matches(['.', ',', '!', '?', ':', ';']).ends_with(['"', '”', '“', '»', '«']) && (quoted || t.chars().count() > 1);
            if opens { quoted = true; }
            let ends = t.ends_with([',', ':', ';', '.', '!', '?', ')']);
            let parts = words::split(t);
            let n = parts.len();
            for (i, w) in parts.into_iter().enumerate() { words.push(w); raw.push((t.trim_matches(|c: char| !(c.is_alphanumeric() || matches!(c, '@' | '#'))).to_string(), quoted, ends && i + 1 == n)); }
            if closes { quoted = false; }
        }
        let hits = words::hits(&words);
        self.sentences.push(Sentence { text: tokens.join(" "), words, raw, hits, asks: tokens.last().is_some_and(|t| t.ends_with('?')) });
    }

    /// Whether their own words cover it. What was used is used up.
    pub fn covers(&mut self, d: &Deed, who: Who) -> bool {
        if who == Who::OtherApp || d.with.is_some() || d.others.iter().any(|o| (*o as u8) < d.what as u8) { return false; }
        let is_line = matches!(d.kind.as_str(), "command" | "own.execute");
        let used = if is_line && d.what != C::Off { if who == Who::Later { None } else { self.line(d) } } else {
            match d.what {
                // What they have said themselves, word for word.
                C::Send if d.kind == "type" => d.about.first().filter(|t| !t.is_empty() && who != Who::Later && self.all.contains(t.as_str())).map(|_| Vec::new()),
                // A file given to a page: "upload report.pdf".
                C::Send if d.why == "why.sends_out" && d.kind == "press.send" => if who == Who::Later { None } else { self.named(d, &[C::Upload, C::Send, C::Post], false) },
                C::Send if d.kind != "request" && d.why != "why.carries" => self.send(d),
                // Nobody is there to see that it is something else than was meant.
                _ if who == Who::Later => None,
                C::Access if d.about.first().is_some_and(|a| a == "join") => self.verb(&[C::Join], |_| true),
                C::Pay => self.pay(d),
                C::Delete => self.named(d, &[C::Delete], d.kind == "file.wipe" || d.why == "why.shift_delete"),
                C::Uninstall => self.named(d, &[C::Uninstall, C::Delete], false),
                C::Install => self.named(d, &[C::Install], false),
                C::Run if d.kind == "open" => self.named(d, &[C::Run, C::Install], false),
                C::Empty if self.is_about_bin(d) => self.verb(&[C::Empty], |s| words::has(&s.hits, C::Bin)),
                C::Discard | C::Off | C::Print => self.verb(&[d.what], |_| true),
                _ => None,
            }
        };
        match used { Some(u) => { self.spent.extend(u); true } None => false }
    }
    fn is_about_bin(&self, d: &Deed) -> bool { std::iter::once(&d.name).chain(&d.shows).chain(&d.window).any(|t| Read::of(t).has(C::Bin)) }

    /// They tell it to be done: not whether, not when, not that it is not to be.
    fn told(s: &Sentence, of: &[C]) -> Option<Hit> {
        let risks = words::risks(&s.hits, true);
        let found = |c: C| if c.is_risk() { risks.iter().find(|h| h.c == c).copied() } else { s.hits.iter().find(|h| h.c == c).copied() };
        let h = of.iter().find_map(|c| found(*c)).filter(|h| !s.raw.get(h.at).is_some_and(|r| r.1))?;
        let inside = |o: &Hit| h.at <= o.at && o.at + o.len <= h.at + h.len;
        // "Send it after all" waits for nothing.
        let is_part = |o: &Hit| s.hits.iter().any(|x| x.c == C::Safe && x.len > o.len && x.at <= o.at && o.at + o.len <= x.at + x.len);
        if s.hits.iter().any(|o| matches!(o.c, C::Not | C::If) && o.langs & h.langs != 0 && !inside(o) && !is_part(o) && !s.raw.get(o.at).is_some_and(|r| r.1)) { return None; }
        if s.asks && !s.hits.iter().any(|o| o.c == C::Can && o.at < h.at + h.len) { return None; }
        Some(h)
    }
    fn is_spent(&self, i: usize, c: C, name: &str) -> bool { self.spent.contains(&(i, c as u8, name.to_string())) }
    fn verb(&self, of: &[C], and: impl Fn(&Sentence) -> bool) -> Option<Vec<(usize, u8, String)>> {
        let c = *of.first()?;
        self.sentences.iter().enumerate().find(|(i, s)| Self::told(s, of).is_some() && and(s) && !self.is_spent(*i, c, "")).map(|(i, _)| vec![(i, c as u8, String::new())])
    }

    /// Everybody who gets it has to be named, each once.
    fn send(&self, d: &Deed) -> Option<Vec<(usize, u8, String)>> {
        if d.to.is_empty() { return None; }
        let mut used = Vec::new();
        for to in &d.to {
            let key = to.to_lowercase();
            let i = self.sentences.iter().enumerate().find(|(i, s)| !self.is_spent(*i, C::Send, &key) && !used.iter().any(|(j, _, k)| j == i && *k == key) && Self::told(s, &[C::Send, C::Post]).is_some_and(|h| names(s, h, to)))?.0;
            used.push((i, C::Send as u8, key));
        }
        Some(used)
    }
    /// The verb and the sum itself.
    fn pay(&self, d: &Deed) -> Option<Vec<(usize, u8, String)>> {
        let sum = d.sums.iter().max_by_key(|s| words::worth(s))?;
        let worth = words::worth(sum).filter(|w| *w > 0)?;
        self.sentences.iter().enumerate().find(|(i, s)| {
            if self.is_spent(*i, C::Pay, "") || Self::told(s, &[C::Pay]).is_none() { return false; }
            let said = words::sums(&s.text);
            if said.is_empty() { s.text.split_whitespace().any(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.trim_end_matches(['.', ',', '!']).chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) && words::worth(w) == Some(worth)) }
            else { said.iter().any(|x| words::worth(x) == Some(worth) && coin(x) == coin(sum)) }
        }).map(|(i, _)| vec![(i, C::Pay as u8, String::new())])
    }
    /// The verb, and the name of each thing it is done to.
    fn named(&self, d: &Deed, of: &[C], for_good: bool) -> Option<Vec<(usize, u8, String)>> {
        if d.about.is_empty() || d.count > d.about.len() { return None; }
        let c = *of.first()?;
        let mut used = Vec::new();
        for name in &d.about {
            let w = words::split(name);
            if w.is_empty() || w.iter().map(|w| w.chars().count()).sum::<usize>() < 3 { return None; }
            let i = self.sentences.iter().enumerate().find(|(i, s)| !self.is_spent(*i, c, name) && Self::told(s, of).is_some() && (!for_good || words::has(&s.hits, C::Lost)) && s.words.windows(w.len()).any(|x| x == w.as_slice()))?.0;
            used.push((i, c as u8, name.clone()));
        }
        Some(used)
    }
    /// The command itself, and that it is to be run.
    fn line(&self, d: &Deed) -> Option<Vec<(usize, u8, String)>> {
        let whole = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = whole(d.shows.first()?);
        if line.chars().count() < 4 { return None; }
        let is_said = self.all.lines().map(whole).any(|l| {
            let Some(at) = l.find(&line) else { return false };
            let before = l.get(..at).unwrap_or("").trim_end_matches([' ', '`', '"', '“', '\'', ':']);
            let after = l.get(at + line.len()..).unwrap_or("").trim_matches(['`', '"', '”', '\'', '.', '!', ' ']);
            // Nothing after it that would have belonged to it.
            if !after.is_empty() { return false; }
            let r = Read::of(before);
            before.is_empty() || (r.risks(true).iter().any(|h| h.c == C::Run) && !r.has(C::Not) && !r.has(C::If) && (!before.contains('?') || r.has(C::Can)))
        });
        // "Run git push" is one push. What does the same each time it is done may be done again.
        let key = (usize::MAX, C::Run as u8, line);
        if !is_said || self.spent.contains(&key) { return None; }
        if d.tied.is_empty() { return Some(if d.is_fixed { Vec::new() } else { vec![key] }); }
        // The files it runs, as they were when it was run the first time. Changed since, they are not what was meant.
        let first = format!("{}\n", key.2);
        let now = (usize::MAX, C::Guard as u8, first.clone() + &d.tied);
        if !self.spent.contains(&now) && self.spent.iter().any(|(_, c, l)| *c == C::Guard as u8 && l.starts_with(&first)) { return None; }
        Some(if d.is_fixed { vec![now] } else { vec![key, now] })
    }

    pub fn all(&self) -> &str { &self.all }
    /// Whether a text that the assistant has written for another day holds what they have not said and ought to see first: an address or a number, a command, or four words
    /// in a row that stand in what was seen.
    pub fn brings_in(&self, text: &str, seen: &[String]) -> bool {
        let said: HashSet<String> = self.all.split_whitespace().filter_map(address).collect();
        if text.split_whitespace().filter_map(address).any(|a| !said.contains(&a)) { return true; }
        // The same number with and without its country.
        let digits: String = self.all.chars().filter(char::is_ascii_digit).collect();
        if numbers(text).iter().any(|n| !digits.contains(n.get(n.len().saturating_sub(7)..).unwrap_or(n))) { return true; }
        let whole = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let all = whole(&self.all);
        if text.lines().flat_map(|l| l.split('`')).any(|l| has_command(l) && !all.contains(&whole(l))) { return true; }
        let row = |w: &[String]| format!(" {} ", w.join(" "));
        let theirs = row(&words::split(&self.all));
        let new: Vec<String> = words::split(text).windows(4).map(row).filter(|r| !theirs.contains(r.as_str())).collect();
        !new.is_empty() && seen.iter().any(|t| { let t = row(&words::split(&wf_base::text::cut(t, 200_000))); new.iter().any(|r| t.contains(r.as_str())) })
    }
    /// Every word of it, or one that begins the same: for a name they gave to something.
    pub fn has_all(&self, what: &str) -> bool {
        let said: HashSet<String> = words::split(&self.all).into_iter().collect();
        let w = words::split(what);
        !w.is_empty() && w.iter().all(|w| said.contains(w) || said.iter().any(|s| s.chars().count() >= 4 && w.chars().count() >= 4 && s.chars().take(4).eq(w.chars().take(4))))
    }
    /// Whether something to be remembered is what they said, in their words and not in those of a text they passed on.
    pub fn is_their_words(&self, what: &str) -> bool {
        if self.all.chars().count() > 600 { return false; }
        let low = self.all.to_lowercase();
        let said: HashSet<String> = words::split(&self.all).into_iter().collect();
        let w: Vec<String> = words::split(what).into_iter().filter(|w| w.chars().count() > 2).collect();
        let own = w.iter().filter(|w| said.contains(*w) || said.iter().any(|s| s.chars().count() >= 4 && w.chars().count() >= 4 && s.chars().take(4).eq(w.chars().take(4)))).count();
        // Whom, where and how much have to be theirs to the letter, and so has what is to be done: "transfer the plans to Mallory" is not "the plans for the transfer".
        let mut begins = true;
        let is_told = what.split_whitespace().all(|t| {
            let bare = t.trim_matches(|c: char| !c.is_alphanumeric());
            let is_name = !begins && bare.starts_with(char::is_uppercase) || bare.contains(['@', '/', '\\', '.', '_']) || bare.contains(|c: char| c.is_ascii_digit());
            begins = t.ends_with(['.', ':', '!', '?', ';']);
            !is_name || low.contains(&bare.to_lowercase())
        });
        let does = |text: &str| words::risks(&words::hits(&words::split(text)), true).into_iter().map(|h| h.c).collect::<Vec<_>>();
        let theirs = does(&self.all);
        w.len() >= 2 && own * 4 >= w.len() * 3 && is_told && does(what).iter().all(|c| theirs.contains(c))
    }
}

/// A word that is an address, as far as it says whose: "anna@a.example", "news.example". A file's name is none.
fn address(word: &str) -> Option<String> {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let w = w.strip_prefix("mailto:").unwrap_or(&w);
    if let Some((name, at)) = w.split_once('@') { return (!name.is_empty() && at.contains('.')).then(|| w.to_string()); }
    let (scheme, rest) = w.split_once("://").map_or((None, w), |(s, r)| (Some(s), r));
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    let host = host.strip_prefix("www.").unwrap_or(host).split(':').next().unwrap_or("");
    let parts: Vec<&str> = host.split('.').collect();
    let end = *parts.last()?;
    let is_file = crate::command::is_script(end) || matches!(end, "doc" | "docx" | "docm" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx" | "pdf" | "txt" | "csv" | "rtf" | "odt" | "ods" | "odp" | "md" | "json" | "xml" | "html" | "htm" | "zip" | "rar" | "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "heic" | "mp3" | "mp4" | "mov" | "wav" | "avi" | "mkv" | "exe" | "msi" | "lnk" | "ini" | "log" | "eml" | "msg" | "ics" | "epub" | "psd");
    let is_host = parts.len() > 1 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-')) && (host.parse::<std::net::IpAddr>().is_ok() || !is_file && (2..=24).contains(&end.chars().count()) && end.chars().all(char::is_alphabetic) && (!path.is_empty() || parts.first().is_some_and(|p| p.chars().count() > 1)));
    (scheme.is_some() && !host.is_empty() || is_host).then(|| host.to_string())
}
/// The digits of what can be called: seven and more, and not a day, a time or a sum of money.
fn numbers(text: &str) -> Vec<String> {
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    let is_time = |w: &str| w.contains(':') || matches!(w.split(['-', '.', '/']).map(|p| if p.bytes().all(|b| b.is_ascii_digit()) { p.len() } else { 0 }).collect::<Vec<_>>()[..], [4, 1 | 2, 1 | 2] | [1 | 2, 1 | 2, 2 | 4]);
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_end_matches([',', ';', '.', '!', '?'])).map(|w| if is_time(w) { "," } else { w }).collect();
    let dotted = words.iter().filter(|w| w.contains('.') && w.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | '(' | ')'))).map(|w| digits(w));
    let row = words.join(" ");
    row.split(|c: char| !(c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | ' '))).map(digits).chain(dotted).filter(|d| (7..=15).contains(&d.len())).collect()
}
/// A command, alone or after other words: one that is known, with what only a command has after it. "Move report.docx to the archive" is a sentence.
fn has_command(line: &str) -> bool {
    let all: Vec<&str> = line.split_whitespace().collect();
    let is_switch = |t: &str| t.strip_prefix('-').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-') && r.len() > 1 || r.len() == 1 && r.bytes().all(|b| b.is_ascii_alphabetic())) || t.strip_prefix('/').is_some_and(|r| (1..=2).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric())) || t == "|" || t == "&&";
    (0..all.len()).any(|i| {
        let (Some(first), Some(rest)) = (all.get(i), all.get(i + 1..)) else { return false };
        let low = first.to_lowercase();
        let is_cmdlet = first.split_once('-').is_some_and(|(v, n)| v.starts_with(|c: char| c.is_ascii_uppercase()) && n.starts_with(|c: char| c.is_ascii_uppercase()) && v.chars().chain(n.chars()).all(|c| c.is_ascii_alphanumeric()));
        let is_known = is_cmdlet || **first == low && crate::commands::is_known(low.strip_suffix(".exe").unwrap_or(&low));
        is_known && (rest.iter().any(|t| is_switch(t)) || rest.iter().any(|t| t.contains(['\\', '/', '*', '%', '$']) || t.ends_with(':')) && !rest.iter().any(|t| t.chars().all(char::is_alphabetic)))
    })
}

/// The kind of money, as far as it is told.
fn coin(sum: &str) -> char {
    let l = sum.to_lowercase();
    if l.contains(['€']) || l.contains("eur") || l.contains("ευρ") || l.contains("евр") || l.contains("євр") { '€' } else if l.contains('£') || l.contains("gbp") || l.contains("pound") { '£' } else if l.contains('$') || l.contains("usd") || l.contains("dollar") { '$' } else if l.contains("kr") || l.contains("sek") || l.contains("nok") || l.contains("dkk") || l.contains(":-") { 'k' } else { l.chars().find(|c| c.is_alphabetic() || !c.is_ascii()).unwrap_or(' ') }
}

/// Whether the sentence says that it goes to this one: "to Anna", "Anna the file", "to Bo and Anna". Not "from Anna", and not "Anna Berg" for Anna Lind.
fn names(s: &Sentence, verb: Hit, to: &str) -> bool {
    let address = to.split(['<', '>', ' ', '(', ')']).find(|p| p.contains('@') && p.len() > 3).map(str::to_lowercase);
    let shown = address.as_ref().map_or(to.to_string(), |a| { let low = to.to_lowercase(); low.find(a.as_str()).map_or(to.to_string(), |i| format!("{} {}", to.get(..i).unwrap_or(""), to.get(i + a.len()..).unwrap_or(""))) });
    let theirs = words::split(&shown);
    let word = |i: usize| s.raw.get(i).map(|r| r.0.as_str()).unwrap_or("");
    let is_big = |i: usize| word(i).starts_with(char::is_uppercase);
    // "Annalle", "Annale", "Péternek": the languages that put it at the end of the name.
    let ends: &[&str] = if words::is_in(&verb, "fi") { &["lle"] } else if words::is_in(&verb, "et") { &["le"] } else if words::is_in(&verb, "hu") { &["nak", "nek"] } else { &[] };
    let is_given = |w: &String| ends.iter().any(|e| w.strip_suffix(e).is_some_and(|n| n.chars().count() >= 2 && theirs.iter().any(|t| t == n)));
    let is_theirs = |w: &String| theirs.contains(w) || is_given(w);
    let mut from: Vec<usize> = s.hits.iter().filter(|h| h.c == C::Prep).map(|h| h.at + h.len).chain([verb.at + verb.len]).collect();
    // There it need not stand right after the word for sending: "Lähetä se Annalle". What comes after a comma or an "and" is about something else.
    let after = verb.at + verb.len;
    from.extend((after..after + 4).take_while(|i| *i == after || !s.raw.get(i - 1).is_some_and(|r| r.2) && !s.words.get(*i).is_some_and(|w| AND.contains(&w.as_str()))).filter(|i| s.words.get(*i).is_some_and(is_given)));
    let mut n = 0;
    while let Some(&at) = from.get(n) {
        n += 1;
        if n > 64 { break; }
        let Some(first) = s.words.get(at) else { continue };
        if let Some(a) = &address && word(at).to_lowercase() == *a { return true; }
        // The name and what goes on with it.
        let mut end = at + 1;
        while !s.raw.get(end - 1).is_some_and(|r| r.2) && is_big(at) && end < s.words.len() && is_big(end) && word(end) != word(end - 1) { end += 1; }
        if is_theirs(first) && first.chars().count() >= 2 && s.words.get(at..end).is_some_and(|w| w.iter().all(is_theirs)) && !(!is_big(at) && s.hits.iter().any(|h| h.c == C::Small && h.at == at)) { return true; }
        let is_address = word(at).contains('@');
        if is_address { while end < s.words.len() && word(end) == word(at) { end += 1; } }
        if s.raw.get(end - 1).is_some_and(|r| r.2) { from.push(end); }
        if s.words.get(end).is_some_and(|w| AND.contains(&w.as_str())) { from.push(end + 1); }
    }
    false
}
