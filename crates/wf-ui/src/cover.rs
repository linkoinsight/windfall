//! What is shown when several things want to be. Everything that goes on is kept here, and one function says what of it is seen: a question covers all, an answer stays while
//! something passes in the line above it, and what was covered comes back with the time it had left. Nothing here knows about windows, so it can be tried without a screen.
use crate::md::{self, Block};
use crate::{Button, Card, Face, Question, Sign, Step};
use std::collections::VecDeque;

/// Seconds since the start.
pub type Clock = f64;
pub const DEAD: f64 = 0.6;
const FOREVER: f64 = f64::INFINITY;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Going { #[default] Rest, Listening { text: String, sure: usize, hint: String }, Working { doing: String, done: Vec<Step>, remark: String, whose_turn: String } }
#[derive(Debug, Clone, PartialEq)]
pub struct Line { pub sign: Sign, pub text: String, pub button: Option<Button>, pub until: Clock, /** Its time is over, and it stands where the word on how to write instead would be. */ pub rests: bool }
#[derive(Debug, Clone, PartialEq)]
pub struct Answer { pub card: Card, pub blocks: Vec<Block>, pub until: Clock, has_links: bool, serial: u64 }
#[derive(Debug, Clone, PartialEq)]
pub struct Asked { pub q: Question, /** Since when it can be read; none as long as something is over it. */ pub seen: Option<Clock>, left: f64, pub serial: u64 }
impl Asked {
    pub fn is_dead(&self, now: Clock) -> bool { self.seen.is_none_or(|s| now - s < DEAD) }
    /// How much is left before it answers itself with no.
    pub fn left(&self, now: Clock) -> f64 { self.left - self.seen.map_or(0.0, |s| (now - s).max(0.0)) }
}

#[derive(Default)]
pub struct Cover { pub going: Going, pub line: Option<Line>, pub answer: Option<Answer>, asked: VecDeque<Asked>, past: Vec<Card>, back: usize, /** The pointer is on it, or somebody is writing in it. */ held: bool, serial: u64, paused: Option<Clock>, said_new: bool }

impl Cover {
    pub fn question(&self) -> Option<&Asked> { self.asked.front() }

    pub fn show(&mut self, f: Face, now: Clock) {
        let listens_on = matches!((&f, &self.going), (Face::Listening { text, hint, .. }, Going::Listening { hint: was, .. }) if text.trim().is_empty() && hint == was);
        if !listens_on && self.line.as_ref().is_some_and(|l| l.rests) { self.line = None; }
        match f {
            Face::Rest => { self.going = Going::Rest; self.said_new = false; }
            Face::Listening { text, sure, hint } => {
                let has_words = !text.trim().is_empty();
                self.said_new |= has_words;
                // Somebody who speaks, or begins to be listened to, is done with what was said in passing. That it listens on after an answer takes nothing of the answer away.
                if has_words || self.going == Going::Rest { self.line = None; }
                self.going = Going::Listening { text, sure, hint };
            }
            Face::Working { doing, done, remark, whose_turn } => {
                // What they ask now takes the place of what they asked before. Work that began by itself leaves an answer be.
                if std::mem::take(&mut self.said_new) { self.put_away(); self.line = None; }
                self.going = Going::Working { doing, done, remark, whose_turn };
            }
            Face::Line { sign, text, button, seconds } => {
                let time = if seconds > 0.0 { seconds as f64 } else if button.is_some() { 20.0 } else {
                    // What was done is known by who asked for it, and a word of it is enough. An answer has to be read as well.
                    let to_read = text.chars().count() as f64 / 14.0;
                    if sign == Sign::Done { (1.5 + to_read).clamp(2.5, 12.0) } else { (3.0 + to_read).clamp(4.0, 12.0) }
                };
                // Said and answered before any work was seen: the answer to what they asked before makes way for this one too.
                if matches!(sign, Sign::None | Sign::Done | Sign::Unsure) && !text.is_empty() && std::mem::take(&mut self.said_new) { self.put_away(); }
                self.line = (!text.is_empty()).then_some(Line { sign, text, button, until: now + time, rests: false });
            }
            Face::Card(card) => { self.said_new = false; self.put_away(); if card != Card::default() { self.put_up(card, now); } self.back = 0; }
            Face::Question(q) => {
                self.serial += 1;
                let left = if q.seconds > 0.0 { q.seconds as f64 } else { 60.0 };
                let new = Asked { q, seen: None, left, serial: self.serial };
                // The same question in other words takes its place, and has to be read anew.
                if let Some(old) = self.asked.iter_mut().find(|a| !a.q.yes.id.is_empty() && a.q.yes.id == new.q.yes.id) { *old = new; } else { self.asked.push_back(new); }
                self.pause(now);
            }
        }
    }
    /// They have written something: the next work is an answer to that.
    pub fn wrote(&mut self) { self.said_new = true; }
    fn put_up(&mut self, card: Card, now: Clock) {
        let blocks = md::read(&card.text);
        let words = card.text.split_whitespace().count() + card.title.split_whitespace().count();
        let has_links = md::has_links(&blocks);
        let time = if card.seconds > 0.0 { card.seconds as f64 } else { (4.0 + 0.3 * words as f64).clamp(if has_links || !card.buttons.is_empty() { 40.0 } else if card.reply.is_some() { 20.0 } else { 6.0 }, 60.0) };
        self.serial += 1;
        self.answer = Some(Answer { card, blocks, until: now + time, has_links, serial: self.serial });
    }
    fn put_away(&mut self) {
        let Some(a) = self.answer.take() else { return };
        self.past.retain(|c| *c != a.card);
        self.past.push(a.card);
        if self.past.len() > 10 { self.past.remove(0); }
    }
    /// The answer before the one that is up, or the last there was. False when there is none.
    pub fn again(&mut self, now: Clock) -> bool {
        let n = self.past.len();
        if self.back >= n { self.back = 0; }
        if n == 0 { return false; }
        let card = self.past[n - 1 - self.back].clone();
        let is_up = self.answer.is_some();
        if is_up { self.back += 1; }
        self.answer = None;
        self.put_up(card, now);
        true
    }
    pub fn answer_id(&self) -> u64 { self.answer.as_ref().map_or(0, |a| a.serial) }

    /// The question that is up has been answered, whichever way.
    pub fn answered(&mut self, now: Clock) -> Option<Question> { let a = self.asked.pop_front()?; if self.asked.is_empty() { self.go_on(now); } Some(a.q) }
    /// The one with this yes or no is taken away without an answer.
    pub fn withdraw(&mut self, id: &str, now: Clock) { let n = self.asked.len(); self.asked.retain(|a| !id.is_empty() && a.q.yes.id != id && a.q.no.id != id); if n > 0 && self.asked.is_empty() { self.go_on(now); } }
    pub fn close_answer(&mut self) { self.put_away(); }
    pub fn close_line(&mut self) { self.line = None; }

    /// The question can be read now, or not any more: then its time stands still, and it is dead again when it comes back.
    pub fn seen(&mut self, yes: bool, now: Clock) { if let Some(a) = self.asked.front_mut() { match (yes, a.seen) { (true, None) => a.seen = Some(now), (false, Some(_)) => { a.left = a.left(now).max(15.0); a.seen = None; } _ => {} } } }
    pub fn hold(&mut self, yes: bool, now: Clock) {
        if self.held && !yes {
            // They have just looked at it: it does not go from under their eyes.
            if let Some(a) = &mut self.answer { a.until = a.until.max(now + if a.has_links { 30.0 } else { 3.0 }); }
            if let Some(l) = &mut self.line { l.until = l.until.max(now + 1.5); }
        }
        self.held = yes;
    }
    /// What lies under a question waits with the time it had.
    fn pause(&mut self, now: Clock) { if self.paused.is_none() { self.paused = Some(now); } }
    fn go_on(&mut self, now: Clock) {
        let Some(from) = self.paused.take() else { return };
        let by = (now - from).max(0.0);
        // What came while the question was up is new to them: all of its time is left.
        if let Some(a) = &mut self.answer { a.until += by; }
        if let Some(l) = &mut self.line { l.until += by; }
    }

    /// Takes away what has had its time. True for a question that got no answer: it is still there, and to be answered with no.
    pub fn tick(&mut self, now: Clock) -> bool {
        if let Some(a) = self.asked.front() { return a.seen.is_some() && a.left(now) <= 0.0; }
        if self.held { return false; }
        if self.line.as_ref().is_some_and(|l| l.until <= now) {
            // While it listens on, the last answer is worth more than a word on how to write instead: it stays until there is something new, with the sign that it listens, but never for long: others may see the screen.
            let is_alone = self.answer.is_none() && matches!(&self.going, Going::Listening { text, .. } if text.trim().is_empty());
            self.line = self.line.take().filter(|l| is_alone && !l.rests && l.button.is_none() && matches!(l.sign, Sign::None | Sign::Done | Sign::Unsure)).map(|l| Line { sign: Sign::None, until: now + 60.0, rests: true, ..l });
        }
        if self.answer.as_ref().is_some_and(|a| a.until <= now) { self.put_away(); }
        false
    }
    /// When something is to be done next, if nothing happens before that.
    pub fn next(&self, now: Clock) -> Option<Clock> {
        let t = if let Some(a) = self.asked.front() { match a.seen { None => now + 0.1, Some(s) if now < s + DEAD => s + DEAD, Some(_) => now + a.left(now).clamp(0.0, 0.5) } }
            else if self.held { FOREVER } else { self.line.as_ref().map_or(FOREVER, |l| l.until).min(self.answer.as_ref().map_or(FOREVER, |a| a.until)) };
        t.is_finite().then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(t: &str) -> Face { Face::Card(Card { title: t.into(), text: format!("{t} is this"), ..Default::default() }) }
    fn ask(id: &str) -> Face { Face::Question(Question { title: id.into(), yes: Button { id: format!("yes-{id}"), ..Default::default() }, no: Button { id: format!("no-{id}"), ..Default::default() }, ..Default::default() }) }
    fn line(t: &str, sign: Sign) -> Face { Face::Line { sign, text: t.into(), button: None, seconds: 0.0 } }
    fn work(t: &str) -> Face { Face::Working { doing: t.into(), done: vec![], remark: String::new(), whose_turn: String::new() } }
    fn title(c: &Cover) -> Option<&str> { c.answer.as_ref().map(|a| a.card.title.as_str()) }

    #[test]
    fn an_answer_a_question_covered_comes_back_whatever_was_answered() {
        let mut c = Cover::default();
        c.show(card("a"), 0.0);
        let until = c.answer.as_ref().unwrap().until;
        c.show(ask("1"), 1.0);
        c.seen(true, 1.0);
        assert!(!c.tick(50.0) && title(&c) == Some("a"), "kept under the question, though its time would be over");
        assert_eq!(c.answered(50.0).unwrap().yes.id, "yes-1");
        assert_eq!(c.answer.as_ref().unwrap().until, until + 49.0);
        c.show(ask("2"), 51.0);
        c.show(card("b"), 52.0);
        c.show(line("x", Sign::Done), 53.0);
        c.withdraw("no-2", 60.0);
        assert!(title(&c) == Some("b") && c.line.is_some() && c.question().is_none());
        c.tick(1000.0);
        assert!(c.asked.is_empty() && c.answer.is_none() && c.line.is_none() && c.going == Going::Rest);
    }
    #[test]
    fn nothing_said_in_passing_takes_an_answer_away() {
        let mut c = Cover::default();
        c.show(card("a"), 0.0);
        for f in [Face::Rest, line("Opened Paint", Sign::Done), work("by itself"), Face::Listening { text: "".into(), sure: 0, hint: "h".into() }] { c.show(f, 1.0); }
        assert_eq!(title(&c), Some("a"));
        // What they ask next does, and it can be had back.
        c.show(Face::Listening { text: "open".into(), sure: 4, hint: "".into() }, 2.0);
        c.show(work("Opening"), 2.0);
        assert!(title(&c).is_none() && c.again(3.0) && title(&c) == Some("a"));
        c.show(card("b"), 4.0);
        assert!(c.again(5.0) && title(&c) == Some("a"), "one before the one that is up");
        assert!(!Cover::default().again(0.0));
    }
    #[test]
    fn a_question_is_dead_until_it_can_be_read_and_waits_while_it_cannot() {
        let mut c = Cover::default();
        c.show(ask("1"), 0.0);
        c.show(ask("2"), 0.0);
        assert!(c.question().unwrap().is_dead(5.0), "nobody could see it yet");
        c.seen(true, 5.0);
        assert!(c.question().unwrap().is_dead(5.59) && !c.question().unwrap().is_dead(5.61));
        assert!(!c.tick(64.9) && c.tick(65.1));
        c.seen(false, 20.0);
        assert!(!c.tick(500.0) && c.question().unwrap().is_dead(500.0));
        c.seen(true, 500.0);
        assert!((c.question().unwrap().left(500.0) - 45.0).abs() < 0.01);
        assert_eq!(c.answered(501.0).unwrap().yes.id, "yes-1");
        assert!(c.question().unwrap().is_dead(501.0) && c.question().unwrap().q.yes.id == "yes-2", "the next is as new as the first was");
    }
    #[test]
    fn the_same_question_in_other_words_is_read_anew() {
        let mut c = Cover::default();
        c.show(ask("1"), 0.0);
        c.seen(true, 0.0);
        let Face::Question(mut q) = ask("1") else { return };
        q.title = "other".into();
        c.show(Face::Question(q), 10.0);
        assert!(c.question().is_some_and(|a| a.q.title == "other" && a.seen.is_none()));
        c.answered(11.0);
        assert!(c.question().is_none());
        // Without an id nothing can be told apart, so nothing is taken for the same.
        c.show(Face::Question(Question::default()), 0.0);
        c.show(Face::Question(Question::default()), 0.0);
        assert_eq!(c.asked.len(), 2);
        c.withdraw("x", 1.0);
        assert_eq!(c.asked.len(), 2);
    }
    #[test]
    fn goes_away_by_itself_but_never_from_under_the_pointer() {
        let mut c = Cover::default();
        c.show(line("Copied", Sign::Done), 0.0);
        assert_eq!(c.next(0.0), Some(2.5));
        c.show(line("It is 16:43, Friday 1 January in Tokyo.", Sign::Done), 0.0);
        assert!(c.next(0.0).is_some_and(|s| s > 4.0), "an answer stays as long as it takes to read");
        c.hold(true, 1.0);
        assert!(c.next(1.0).is_none() && { c.tick(100.0); c.line.is_some() });
        c.hold(false, 100.0);
        c.tick(101.0);
        assert!(c.line.is_some());
        c.tick(102.0);
        assert!(c.line.is_none() && c.next(102.0).is_none());
        c.show(Face::Line { sign: Sign::Paused, text: "Stopped".into(), button: None, seconds: f32::INFINITY }, 0.0);
        c.tick(1e9);
        assert!(c.line.is_some() && c.next(0.0).is_none());
    }
    #[test]
    fn a_short_answer_stays_while_it_listens_on() {
        let hears = |t: &str| Face::Listening { text: t.into(), sure: 0, hint: if t.is_empty() { "h".into() } else { String::new() } };
        // Asked aloud: what goes on is shown in between, or the answer was there before the sentence was over.
        for between in [vec![work("Thinking")], vec![]] {
            let mut c = Cover::default();
            for f in [hears(""), hears("what time is it in"), hears("what time is it in Tokyo")].into_iter().chain(between) { c.show(f, 0.0); }
            c.show(line("It is 00:42 in Tokyo.", Sign::None), 1.0);
            c.show(hears(""), 1.0);
            c.tick(4.0);
            assert_eq!(c.line.as_ref().map(|l| l.text.as_str()), Some("It is 00:42 in Tokyo."));
            // When its time is over it stays as long as it listens, and nothing has to be done for that.
            c.tick(20.0);
            c.show(hears(""), 20.0);
            assert!(c.line.as_ref().is_some_and(|l| l.rests && l.sign == Sign::None) && c.next(20.0) == Some(80.0));
            // The next words, work, or that it listens no more take it away at once.
            let held = Face::Listening { text: String::new(), sure: 0, hint: "Let go when you are done".into() };
            for next in [hears("and in"), held, work("Thinking"), Face::Rest, card("a")] {
                let mut d = Cover { line: c.line.clone(), going: c.going.clone(), ..Cover::default() };
                d.show(next.clone(), 21.0);
                assert!(d.line.is_none(), "{next:?}");
            }
            let mut d = Cover { line: c.line.clone(), going: c.going.clone(), ..Cover::default() };
            d.tick(81.0);
            assert!(d.line.is_none());
            // What is no answer, and what stands over a longer one, goes when its time is over.
            for (first, sign) in [(None, Sign::Trouble), (Some(card("a")), Sign::None)] {
                let mut d = Cover::default();
                for f in [hears("")].into_iter().chain(first) { d.show(f, 0.0); }
                d.show(line("Something", sign), 0.0);
                d.tick(14.0);
                assert!(d.line.is_none(), "{sign:?}");
            }
        }
    }
    #[test]
    fn a_short_answer_that_is_there_at_once_takes_the_place_of_the_long_one_before_it() {
        let hears = |t: &str| Face::Listening { text: t.into(), sure: 0, hint: String::new() };
        let long = || Face::Card(Card { text: "A lot about what is on the screen.".into(), ..Card::default() });
        let mut c = Cover::default();
        for f in [hears("what is this"), long(), line("Nothing to take back.", Sign::None)] { c.show(f, 0.0); }
        assert!(c.answer.is_some(), "what answers the words is not taken away by what comes by itself");
        for f in [hears(""), hears("and what time is it"), hears(""), line("It is 17:05.", Sign::None)] { c.show(f, 0.0); }
        assert!(c.answer.is_none() && c.line.is_some());
        assert!(c.again(1.0));
        // Nobody asked for what passes by itself, and a trouble is no answer: what they read stays.
        for (said, sign) in [(None, Sign::None), (None, Sign::Done), (Some("and what time is it"), Sign::Trouble)] {
            let mut c = Cover::default();
            for f in [hears("what is this"), work("Looking"), long(), hears("")].into_iter().chain(said.map(hears)) { c.show(f, 0.0); }
            c.show(line("Something", sign), 1.0);
            assert!(c.answer.is_some(), "{said:?} {sign:?}");
        }
    }
    #[test]
    fn a_line_that_lasts_does_not_stand_in_the_way_of_new_words() {
        let mut c = Cover::default();
        c.show(line("Trouble", Sign::Trouble), 0.0);
        c.show(Face::Listening { text: "".into(), sure: 0, hint: "h".into() }, 0.1);
        assert!(c.line.is_none());
    }
}
