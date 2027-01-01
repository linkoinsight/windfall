//! Plays a talk that was kept (`tests/data`): what the assistant wrote then is given to the driver now, and the driver has to write the same
//! kind of lines at the same places. So everything is tried without any assistant.
use crate::Event;
use crate::talk::{Out, Tongue};
use std::collections::VecDeque;
use wf_base::json::Json;

pub type Act<'a> = Box<dyn FnMut(&mut dyn Tongue, &mut Out) + 'a>;
pub type On<'a> = &'a mut dyn FnMut(&Event, &mut dyn Tongue, &mut Out);

pub struct Player<'a> { pub tongue: Box<dyn Tongue>, pub told: Vec<Event>, pub written: VecDeque<Json>, pub gave_up: bool, /** What was said to those who came in through the door. */ pub door: Vec<Json>, on: On<'a>, names: Vec<(String, String)> }
impl<'a> Player<'a> {
    pub fn new(tongue: Box<dyn Tongue>, on: On<'a>) -> Self { let mut p = Player { tongue, told: Vec::new(), written: VecDeque::new(), gave_up: false, door: Vec::new(), on, names: Vec::new() }; p.act(&mut |t, o| t.begin(o)); p }
    pub fn act(&mut self, f: &mut dyn FnMut(&mut dyn Tongue, &mut Out)) {
        let mut o = Out::default();
        f(&mut *self.tongue, &mut o);
        self.take(o);
    }
    fn take(&mut self, o: Out) {
        self.written.extend(o.lines.iter().map(|l| { assert!(!l.contains('\n')); Json::parse(l).unwrap() }));
        self.gave_up |= o.give_up;
        self.door.extend(o.door.into_iter().map(|(_, j)| j));
        for e in o.events {
            let mut next = Out::default();
            (self.on)(&e, &mut *self.tongue, &mut next);
            self.told.push(e);
            self.take(next);
        }
    }
    pub fn hear(&mut self, line: &str) { let j = Json::parse(line).unwrap_or_else(|e| panic!("{e}: {line}")); self.act(&mut |t, o| t.heard(j.clone(), o)); }

    /// `acts` are done one after the other, each when the kept talk has the app write something and nothing is waiting to be written.
    pub fn play(&mut self, kept: &str, acts: Vec<Act>) {
        let mut acts = VecDeque::from(acts);
        for (n, line) in kept.lines().enumerate() {
            if let Some(line) = line.strip_prefix("< ") {
                let line = self.names.iter().fold(line.to_string(), |l, (theirs, ours)| l.replace(&format!("\"{theirs}\""), &format!("\"{ours}\"")));
                self.hear(&line);
            } else if let Some(line) = line.strip_prefix("! ") {
                let j = Json::parse(line).unwrap();
                self.act(&mut |t, o| t.at_door(1, Some(j.clone()), o));
            } else if line == "~" {
                let until = self.tongue.until().expect("it waits for nothing");
                std::thread::sleep(until.saturating_duration_since(std::time::Instant::now()));
                self.act(&mut |t, o| t.late(o));
            } else if let Some(line) = line.strip_prefix("> ") {
                let kept = Json::parse(line).unwrap();
                while self.written.is_empty() { let Some(mut a) = acts.pop_front() else { panic!("line {}: nothing more is written, but the kept talk has {line}", n + 1) }; self.act(&mut *a); }
                let ours = self.written.pop_front().unwrap();
                assert_eq!(kind(&ours), kind(&kept), "line {}", n + 1);
                for k in ["request_id", "uuid"] { if let (Some(t), Some(o)) = (kept.get(k).str(), ours.get(k).str()) && t != o { self.names.push((t.into(), o.into())); } }
            }
        }
        assert!(acts.is_empty(), "{} acts were not done", acts.len());
        assert!(self.written.is_empty(), "written, but not in the kept talk: {}", self.written[0]);
    }
}
fn kind(j: &Json) -> String { ["type", "method", "priority", "request.subtype", "response.subtype", "response.response.continue", "response.response.behavior"].iter().map(|k| { let v = j.at(k); if v.is_null() { String::new() } else { format!("{k}={v} ") } }).collect() }
/// One line for each thing that was told, short enough to compare.
pub fn in_short(told: &[Event]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for e in told {
        let s = match e {
            Event::Ready { .. } => "ready".into(), Event::Thinks => "thinks".into(),
            Event::Says(t) => match all.last_mut() { Some(l) if l.starts_with("says ") => { l.push_str(t); continue; } _ => format!("says {t}") },
            Event::Script { piece, .. } => match all.last_mut() { Some(l) if l.starts_with("script ") => { l.push_str(piece); continue; } _ => format!("script {piece}") },
            Event::ScriptEnd { whole, .. } => format!("whole {whole}"), Event::ScriptLost { .. } => "lost".into(),
            Event::Step { kind, title, state, .. } => format!("step {kind} {title} {state:?}"), Event::May { kind, title, doubted, .. } => format!("may {kind} {title} {doubted}"),
            Event::Over { cost, by_us } => format!("over by_us={by_us} rounds={}", cost.rounds), Event::Failed(w, t) => format!("failed {w:?} {t}"),
            Event::Plan(_) => continue, Event::Gone => "gone".into(),
        };
        all.push(s);
    }
    all
}
pub fn say(text: &'static str) -> Act<'static> { Box::new(move |t, o| t.send(crate::Message { text: text.into(), ..Default::default() }, o).unwrap()) }
/// Answers every script; the last one with `last`.
pub fn answers(last: bool) -> impl FnMut(&Event, &mut dyn Tongue, &mut Out) { move |e, t, o| if let Event::ScriptEnd { id, .. } = e { t.answer(id, vec![crate::Part::Text("All steps done.".into())], last, o).unwrap(); } }
