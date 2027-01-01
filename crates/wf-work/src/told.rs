//! What the assistant is told after a script: what was done, what came of it, where it stopped, and what is on the screen now. Short, since
//! every word of it costs time, and complete, so that nothing has to be asked for.
use crate::line::Piece;
use crate::world::{World, blind, shut_out};
use std::time::Duration;
use wf_base::text::{cut, one_line};
use wf_hands::Seen;
use wf_lang::{Ended, Val};

pub struct Told { pub parts: Vec<Piece>, pub finished: bool, pub trouble: Option<String>, pub acts: u32 }

/// At most so much of what a script printed or came to. What is left out is said.
const MOST: usize = 30_000;

fn long(t: &str, most: usize) -> String {
    let n = t.chars().count();
    if n <= most { return t.to_string(); }
    let (head, tail) = (most * 3 / 4, most / 4);
    let start: String = t.chars().take(head).collect();
    let end: String = t.chars().skip(n - tail).collect();
    format!("{start}\n… {} letters left out: use slice() or a pattern to get at them …\n{end}", n - head - tail)
}

/// `sent` is what stood in the script, for telling what was not run; `prior` says that this comes after something else was told.
pub fn told(w: &World, e: &Ended) -> Told {
    let now = w.now.borrow();
    let finished = now.finished.clone();
    let failure = e.failure.as_ref().filter(|f| !(f.stopped && f.why.is_empty()));
    // The person has their answer: whatever stood after it and went wrong (something that could not be learned) is no reason to begin again.
    let clean = now.is_told;
    let mut out = String::new();
    let mut add = |s: &str| { if !s.is_empty() { if !out.is_empty() { out.push('\n'); } out.push_str(s); } };
    if !now.acts.is_empty() {
        let n = now.acts.len();
        let line = |a: &crate::world::Did| format!("- {}{}", one_line(&a.what, 300), match a.seen { Seen::Yes => "", Seen::Nothing => " [nothing was seen to come of it]", Seen::Unknown => " [not known whether it worked]" });
        add("done:");
        // Of very many the first and the last, and all that are in doubt.
        for (i, a) in now.acts.iter().enumerate() { if n <= 40 || i < 10 || i >= n - 15 || a.seen != Seen::Yes { add(&line(a)); } else if i == 10 { add(&format!("- … {} more that went well …", n - 25)); } }
    }
    if !now.printed.is_empty() { add(&format!("printed:\n{}", long(&now.printed.join("\n"), MOST))); }
    // The text of look() is the screen itself: it is not told a second time below.
    if !e.value.is_nothing() && finished.is_none() && (!matches!(e.value, Val::Bool(true)) || now.acts.is_empty() && now.printed.is_empty()) { let v = long(&shown(&e.value), MOST); add(&match &e.named { Some(n) => format!("{n} = {v}"), None => format!("result: {v}") }); }
    let mut trouble = None;
    if let Some(f) = failure {
        add(&format!("STOPPED at line {}: {}", f.line, f.why));
        if !f.left.trim().is_empty() { add(&format!("not run:\n{}", cut(f.left.trim(), 1500))); }
        trouble = Some(one_line(&f.why, 300));
    }
    // Said to be done, and something in it was not seen to work: the person has not been told, and it is looked at once more.
    if let (Some(t), false) = (&finished, clean) { add(&format!("NOT told the person yet: \"{}\", because {}. See to it, then call done() again", one_line(t, 200), if failure.is_some() { "it stopped" } else if now.pictures.is_empty() { "something above was not seen to work" } else { "you asked for a picture" })); }
    if clean { return Told { parts: vec![Piece::Text(if out.is_empty() { "done".into() } else { out })], finished: true, trouble: None, acts: now.acts.len() as u32 }; }
    let (on_screen, looked) = (now.on_screen, now.looked);
    let pictures = now.pictures.clone();
    let acts = now.acts.len() as u32;
    // A person who stopped it is not looked at over the shoulder afterwards.
    let stopped = failure.is_some_and(|f| f.stopped);
    drop(now);
    if on_screen && !stopped && !(looked && acts == 0) { add(&screen(w)); }
    if out.is_empty() { out.push_str("nothing came of it: the script ran, gave no value and did nothing"); }
    let mut parts = vec![Piece::Text(out)];
    parts.extend(pictures.into_iter().map(Piece::Picture));
    Told { parts, finished: false, trouble, acts }
}

/// The window in front as it is now: only what is new since it was told last, when that is shorter.
pub fn screen(w: &World) -> String {
    if let Some(s) = w.screen.shut_out() { return format!("now: {}", shut_out(s)); }
    let Some(front) = w.screen.front() else { return "now: only the desktop, no window is in front; look() tells what lies on it".into() };
    let stop = w.stop();
    match w.screen.scene(front.id, Duration::from_millis(1500), &stop) {
        Ok(s) => {
            let before = w.now_told(&s);
            let whole = s.told(9000);
            w.has_seen(&whole);
            match before.filter(|b| b.window.id == s.window.id) {
                Some(b) => { let new = s.told_since(&b, 9000); if new.len() < whole.len() { format!("now, changed since you last saw it:\n{new}") } else { format!("now:\n{whole}") } }
                None => format!("now:\n{whole}"),
            }
        }
        Err(b) => format!("now: the window \"{}\" is in front; {}", if matches!(b, wf_eyes::Blind::Private) { "(private)".into() } else { one_line(&front.title, 80) }, blind(&b)),
    }
}

/// Something to press, choose or fill in. A reading of the whole window does not tell what can be pressed, but what sort of thing it is.
fn is_used(c: &wf_eyes::Control) -> bool {
    use wf_eyes::Kind::*;
    let can = c.can;
    can.toggle || can.choose || can.set_value || can.set_number || can.expand || can.keyboard || matches!(c.kind, Button | Link | MenuItem | Tab | Tick | Radio | Switch | Field | Combo | Slider | Spinner | Date | ListItem | TreeItem)
}

/// What goes along with what the person said: what is open, and what the window in front holds, or what is new in it since
/// what the assistant was told last. The number is of how many controls there are to use.
pub fn context(w: &World, n: u64, since: &str, most: usize) -> (String, usize) {
    let mut out = String::new();
    let all = w.screen.windows();
    if !all.is_empty() {
        out.push_str("open windows, the front one first:\n");
        for x in all.iter().take(20) { out.push_str(&format!("- \"{}\" ({}{})\n", if x.is_private { "private".into() } else { one_line(&x.title, 100) }, x.app, match x.size { wf_eyes::Size::Minimised => ", minimized", _ => "" })); }
    }
    if let Some(t) = w.screen.marked_text().filter(|t| !t.trim().is_empty()) { w.has_marked_before(&t); out.push_str(&format!("marked text: {}\n", long(t.trim(), 2000))); }
    if let Some(s) = w.screen.shut_out() { out.push_str(shut_out(s)); return (out, usize::MAX); }
    if let Some(front) = w.screen.front() {
        let scene = w.screen.known().filter(|s| s.window.id == front.id).map_or_else(|| w.screen.scene(front.id, Duration::from_millis(700), &wf_base::stop::Stop::new()), Ok);
        match scene {
            Ok(s) => {
                let before = w.told_with(&format!("s{n}"), since, &s);
                let whole = s.told(most);
                w.has_read_before(&whole);
                let new = before.filter(|b| b.window.id == s.window.id).map(|b| s.told_since(&b, most)).filter(|n| n.len() < whole.len());
                match &new { Some(n) => { out.push_str("in front, changed since you last saw it:\n"); out.push_str(n); } None => { out.push_str("in front:\n"); out.push_str(&whole); } }
                return (out, s.controls.iter().filter(|c| is_used(c)).count());
            }
            // Where nothing may be seen a picture shows nothing either.
            Err(b @ (wf_eyes::Blind::Stuck | wf_eyes::Blind::Failed(_))) => { out.push_str(&format!("in front: {}", blind(&b))); return (out, 0); }
            Err(b) => out.push_str(&format!("in front: {}", blind(&b))),
        }
    }
    (out, usize::MAX)
}

/// What a script ended with, written out. Of an answer off the net what stands in it: that is what it was fetched for.
fn shown(v: &wf_lang::Val) -> String {
    if let wf_lang::Val::Object(o) = v && let Some(a) = o.as_any().downcast_ref::<crate::things::AnswerThing>() { return format!("{}\n{}", o.name(), a.body); }
    v.shown()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_texts_keep_both_ends() { let t: String = (0..1000).map(|i| char::from(b'a' + (i % 26) as u8)).collect(); let c = long(&t, 100); assert!(c.starts_with(&t[..75]) && c.ends_with(&t[975..]) && c.contains("900 letters left out")); assert_eq!(long("abc", 3), "abc"); }
}
